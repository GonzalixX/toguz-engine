"""Session scheduling with a fake page and a fake engine (no browser)."""

import argparse
import json
import threading
import time

import pytest

import playok_bot as pb
import playok_logic as pl
from tkrules import Position

K = 101


class FakePage:
    """Records sends; ``fail`` = how many evaluate calls fail before one works."""

    def __init__(self, fail=0, raises=False):
        self.fail = fail
        self.raises = raises
        self.sent = []
        self.calls = 0

    def wait_for_timeout(self, ms):
        time.sleep(ms / 1000)

    def evaluate(self, js, arg=None):
        self.calls += 1
        if self.fail > 0:
            self.fail -= 1
            if self.raises:
                raise RuntimeError("page closed")
            return False
        self.sent.append(arg)
        return True


def legal_first(moves):
    pos, _ = pl.replay(list(moves))
    return pos.move_to_notation(pos.legal_moves()[0])


class FakeEngine:
    alive = True

    def __init__(self, block_first=False):
        self.gate = threading.Event()
        if not block_first:
            self.gate.set()
        self.calls = []
        self.kw = []
        self.stops = 0
        self.ignore_stops = 0  # first N stops are swallowed (lost race)
        self.quits = 0
        self.newgames = 0
        self.fail_next = 0

    def bestmove(self, moves, **kw):
        self.calls.append(tuple(moves))
        self.kw.append(kw)
        if self.fail_next > 0:
            self.fail_next -= 1
            raise RuntimeError("engine crashed")
        self.gate.wait(5)
        return legal_first(moves)

    def stop(self):
        self.stops += 1
        if self.stops > self.ignore_stops:
            self.gate.set()

    def new_game(self):
        self.newgames += 1

    def quit(self, timeout=1.0):
        self.quits += 1


def make(tmp_path, engine, page=None, nick="Me", spectate=None, dry_run=False):
    args = argparse.Namespace(nick=nick, spectate=spectate, latency_ms=0, log_dir=tmp_path, dry_run=dry_run)
    return pb.Session(args, page or FakePage(), lambda: engine)


def feed(s, i, strings=None):
    d = {"i": i}
    if strings is not None:
        d["s"] = strings
    s.frames.put(("in", time.time(), json.dumps(d)))


def clocks90(turn=0, table=K):
    return [90, table, 7, turn, 8, 3, 0, 1, 1915, -1, 2, 1, 2, 0, 600, 0, 600]


def run_until(s, cond, timeout=5):
    end = time.time() + timeout
    while time.time() < end:
        s.step()
        if cond():
            return
        time.sleep(0.02)
    raise AssertionError("condition not reached")


def seat_me(s):
    feed(s, [73, K], ["10m+2s", "Me", "Opp"])
    feed(s, clocks90(0))


def test_obsolete_search_is_stopped_and_the_ply_is_played_afterwards(tmp_path):
    eng = FakeEngine(block_first=True)
    page = FakePage()
    s = make(tmp_path, eng, page)
    seat_me(s)
    run_until(s, lambda: eng.calls)  # ply 0 search is running (blocked)
    assert page.sent == []
    # A new history (our turn again, at ply 2) makes that search obsolete.
    pos, idx = Position.initial(), []
    moves = []
    for ply in range(2):
        m = pos.legal_moves()[0]
        moves.append(pos.move_to_notation(m))
        pos = pos.play(m)
    idx = [pl.server_index(p % 2, int(mv[0])) for p, mv in enumerate(moves)]
    feed(s, [91, K, *idx], moves)
    run_until(s, lambda: page.sent)
    assert eng.stops >= 1
    assert eng.calls[-1] == tuple(moves)
    frame = json.loads(page.sent[0])["i"]
    assert frame[:3] == [92, K, 1]
    want = legal_first(moves)
    assert frame[3] == int(want[0]) - 1
    assert len(page.sent) == 1  # the abandoned ply-0 move was never sent
    assert eng.quits == 0  # an abandoned search does not drop the engine


def test_ply_waits_for_a_free_engine_instead_of_being_dropped(tmp_path):
    """A request made while a (still valid) search runs for another ply of the
    same table is not lost: it is handed out once the engine is free."""
    eng = FakeEngine(block_first=False)
    page = FakePage()
    s = make(tmp_path, eng, page)
    seat_me(s)
    run_until(s, lambda: page.sent)
    assert len(page.sent) == 1
    # opponent replies; our turn again
    first = legal_first([])
    pos, _ = pl.replay([first])
    reply = pos.move_to_notation(pos.legal_moves()[0])
    feed(s, [92, K, pl.server_index(0, int(first[0]))], [first])
    feed(s, [92, K, pl.server_index(1, int(reply[0]))], [reply])
    run_until(s, lambda: len(page.sent) == 2)
    assert eng.calls[-1] == (first, reply)


def test_failed_socket_send_is_retried_once_the_socket_is_ready(tmp_path):
    eng = FakeEngine()
    page = FakePage(fail=3)
    s = make(tmp_path, eng, page)
    seat_me(s)
    run_until(s, lambda: page.sent)
    assert page.calls == 4 and len(page.sent) == 1
    assert s.outbox is None
    # never sent twice
    for _ in range(5):
        s.step()
        time.sleep(0.02)
    assert len(page.sent) == 1


def test_evaluate_exception_is_retried_too(tmp_path):
    page = FakePage(fail=1, raises=True)
    s = make(tmp_path, FakeEngine(), page)
    seat_me(s)
    run_until(s, lambda: page.sent)
    assert len(page.sent) == 1


def test_unsent_move_is_dropped_if_the_position_changed(tmp_path):
    page = FakePage(fail=10_000)
    s = make(tmp_path, FakeEngine(), page)
    seat_me(s)
    run_until(s, lambda: s.outbox is not None)
    feed(s, [92, K, 6], ["76"])
    run_until(s, lambda: s.outbox is None)
    assert page.sent == []


def test_a_failing_frame_never_ends_the_loop(tmp_path, capsys):
    s = make(tmp_path, FakeEngine())
    boom = {"n": 0}
    orig = s.tracker.on_frame

    def flaky(frame, now=None):
        boom["n"] += 1
        if boom["n"] == 1:
            raise RuntimeError("bug")
        return orig(frame, now=now)

    s.tracker.on_frame = flaky
    feed(s, [73, K], ["10m+2s", "Me", "Opp"])
    feed(s, [73, K], ["10m+2s", "Me", "Opp"])
    s.step()
    assert s.tracker.table == K
    assert "ALERT" in capsys.readouterr().out


def test_engine_failures_retry_then_last_attempt_with_short_movetime(tmp_path):
    eng = FakeEngine()
    eng.fail_next = 2
    page = FakePage()
    s = make(tmp_path, eng, page)
    seat_me(s)
    run_until(s, lambda: page.sent)
    assert len(eng.calls) == 3
    assert "movetime_ms" in eng.kw[2] and eng.kw[2]["movetime_ms"] <= 2000
    assert "movetime_ms" not in eng.kw[0]


def test_elapsed_turn_time_is_subtracted_before_each_attempt(tmp_path):
    eng = FakeEngine()
    s = make(tmp_path, eng)
    job = pb.Job(
        pl.MoveRequest(table=K, ply=0, moves=(), wtime_ms=10_000, btime_ms=10_000, winc_ms=0, binc_ms=0, mask=None),
        time.monotonic() - 3.0,
    )
    s._search(job)
    assert eng.kw[0]["wtime_ms"] <= 7_100 and eng.kw[0]["btime_ms"] == 10_000


def test_newgame_is_sent_to_the_engine_after_a_rematch(tmp_path):
    eng = FakeEngine()
    page = FakePage()
    s = make(tmp_path, eng, page)
    seat_me(s)
    run_until(s, lambda: page.sent)
    assert eng.newgames == 0
    feed(s, [92, K, 6], ["76"])
    feed(s, [91, K], [])  # fewer moves than we hold: a new game
    feed(s, clocks90(0))
    run_until(s, lambda: len(page.sent) == 2)
    assert eng.newgames == 1


def test_observer_aborts_obsolete_search_and_reports_latest(tmp_path, capsys):
    eng = FakeEngine(block_first=True)
    s = make(tmp_path, eng, spectate=K, dry_run=True)
    feed(s, [73, K], ["10m+2s", "A", "B"])
    feed(s, clocks90(0))
    run_until(s, lambda: eng.calls)
    first = legal_first([])
    feed(s, [92, K, pl.server_index(0, int(first[0]))], [first])
    run_until(s, lambda: len(eng.calls) == 2)
    assert eng.stops >= 1 and eng.calls[1] == (first,)


def test_lost_stop_is_repeated_until_the_search_returns(tmp_path, monkeypatch):
    monkeypatch.setattr(pb, "STOP_REPEAT_S", 0.05)
    eng = FakeEngine(block_first=True)
    eng.ignore_stops = 3
    s = make(tmp_path, eng, spectate=K, dry_run=True)
    feed(s, [73, K], ["10m+2s", "A", "B"])
    feed(s, clocks90(0))
    run_until(s, lambda: eng.calls)
    first = legal_first([])
    feed(s, [92, K, pl.server_index(0, int(first[0]))], [first])
    run_until(s, lambda: len(eng.calls) == 2)
    assert eng.stops >= 4 and eng.quits == 0


def test_job_clock_starts_when_the_ply_began(tmp_path):
    eng = FakeEngine()
    s = make(tmp_path, eng)
    old = time.time() - 3.0  # the 90 that began our turn arrived 3 s ago
    s.frames.put(("in", old, json.dumps({"i": [73, K], "s": ["10m+2s", "Me", "Opp"]})))
    s.frames.put(("in", old, json.dumps({"i": clocks90(0)})))
    run_until(s, lambda: eng.kw)
    assert eng.kw[0]["wtime_ms"] <= 600_000 - 800 - 2_000
