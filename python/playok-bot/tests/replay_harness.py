"""Replay harness: recorded PlayOK frames through a ``Session`` with no browser.

``fixtures/*.jsonl`` are anonymised raw logs (``{"t", "dir", "frame"}``). The
harness feeds incoming frames to a real ``playok_bot.Session`` through a fake
page (records every frame sent with ``SEND_JS``) and a scripted engine, on a
fake clock that only moves when the test says so.
"""

from __future__ import annotations

import argparse
import json
import time
from pathlib import Path

import playok_bot as pb
import playok_logic as pl

FIXTURES = Path(__file__).resolve().parent / "fixtures"


def load_fixture(name: str) -> list[tuple[float, str, str]]:
    """``(t, dir, frame text)`` of a fixture, in file order."""
    rows = []
    for line in (FIXTURES / name).read_text(encoding="utf-8").splitlines():
        d = json.loads(line)
        rows.append((d["t"], d["dir"], d["frame"]))
    return rows


def frame_text(ints: list[int], strs: list[str] | None = None) -> str:
    """A frame as PlayOK writes it."""
    d: dict = {"i": ints}
    if strs is not None:
        d["s"] = strs
    return json.dumps(d, separators=(",", ":"))


class FakeClock:
    """Stands in for the ``time`` module inside ``playok_bot`` and ``playok_logic``."""

    def __init__(self) -> None:
        self.now = 1000.0

    def monotonic(self) -> float:
        return self.now

    def time(self) -> float:
        return self.now

    def strftime(self, fmt: str) -> str:
        return time.strftime(fmt)

    def sleep(self, s: float) -> None:
        time.sleep(s)

    def advance(self, seconds: float) -> None:
        """Moves the clock forward."""
        self.now += seconds


class RecordingPage:
    """Fake Playwright page: ``evaluate`` records the frame sent and succeeds."""

    def __init__(self) -> None:
        self.sent: list[str] = []
        self.refuse_ops: set[int] = set()  # frames with these opcodes are refused (socket not ready)

    def wait_for_timeout(self, ms: float) -> None:
        time.sleep(ms / 1000)

    def evaluate(self, js: str, arg: str | None = None) -> bool:
        assert js == pb.SEND_JS
        if json.loads(arg)["i"][0] in self.refuse_ops:
            return False
        self.sent.append(arg)
        return True

    def sent_ints(self, op: int) -> list[list[int]]:
        """``i`` of every recorded frame with this opcode."""
        out = [json.loads(t)["i"] for t in self.sent]
        return [i for i in out if i and i[0] == op]


class ScriptedEngine:
    """Same interface ``Session`` uses from ``TkpEngine``. ``script`` maps the
    number of moves played so far to the move to answer; ``think_s`` advances
    the fake clock during a search."""

    alive = True

    def __init__(self, clock: FakeClock, script: dict[int, str] | None = None, think_s: float = 0.0) -> None:
        self.clock = clock
        self.script = script if script is not None else {}
        self.think_s = think_s
        self.calls: list[tuple[str, ...]] = []
        self.kw: list[dict] = []
        self.at: list[float] = []  # fake clock when each search started
        self.stops = 0
        self.quits = 0
        self.newgames = 0

    def bestmove(self, moves, **kw) -> str:
        self.calls.append(tuple(moves))
        self.kw.append(kw)
        self.at.append(self.clock.now)
        if len(moves) not in self.script:
            raise RuntimeError(f"no scripted move for ply {len(moves)}")
        self.clock.advance(self.think_s)
        return self.script[len(moves)]

    def stop(self) -> None:
        self.stops += 1

    def new_game(self) -> None:
        self.newgames += 1

    def quit(self, timeout: float = 1.0) -> None:
        self.quits += 1


class Replay:
    """A ``Session`` wired to the fakes, plus helpers to feed frames and pump it."""

    def __init__(self, monkeypatch, tmp_path: Path, script: dict[int, str] | None = None,
                 nick: str = "", think_s: float = 0.0, latency_ms: int = 300, **extra) -> None:
        self.clock = FakeClock()
        monkeypatch.setattr(pb, "time", self.clock)
        monkeypatch.setattr(pl, "time", self.clock)
        self.page = RecordingPage()
        self.engine = ScriptedEngine(self.clock, script, think_s)
        opts = dict(nick=nick, spectate=None, latency_ms=latency_ms, log_dir=tmp_path,
                    dry_run=False, join_waiting=False)
        opts.update(extra)
        args = argparse.Namespace(**opts)
        self.session = pb.Session(args, self.page, lambda: self.engine)
        self.latency_ms = latency_ms
        self.log_dir = tmp_path
        self.last_move_frame_at = self.clock.now  # arrival of the last 91/92

    def inject(self, text: str) -> None:
        """Queues one incoming frame, stamped with the fake clock."""
        self.session.frames.put(("in", self.clock.time(), text))
        fr = pl.decode_frame(text)
        if fr is not None and fr.op in (pl.OP_HISTORY, pl.OP_MOVE):
            self.last_move_frame_at = self.clock.now

    def settle(self, cond=None, timeout: float = 5.0) -> bool:
        """Steps the session (real waiting for the engine thread, fake clock
        frozen) until ``cond()`` or until the engine and outbox are idle."""
        end = time.perf_counter() + timeout
        quiet = 0
        while time.perf_counter() < end:
            self.session.step()
            if cond is not None and cond():
                return True
            idle = self.session.job is None and self.session.outbox is None and self.session.frames.empty()
            quiet = quiet + 1 if idle else 0
            if cond is None and quiet >= 3:
                return True
            time.sleep(0.005)
        return cond is None

    @property
    def tracker(self) -> pl.GameTracker:
        return self.session.tracker

    def alerts(self) -> list[str]:
        return list(self.tracker.alerts)
