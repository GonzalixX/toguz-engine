"""PlayOK Togyzkumalak bot: a real Chrome window, our engine over TKP.

The bot never handles credentials: Gonza logs in by hand in the window the
first time (persistent profile), and creates/joins the table in PlayOK's UI.
Only consensual private games. See ``USAGE.md``.

Thin Playwright layer: every WebSocket frame is mirrored to Python, logged to
JSONL and fed to ``playok_logic.GameTracker``; engine searches run in a worker
thread and the chosen move is sent through the page's own socket.
"""

from __future__ import annotations

import argparse
import json
import logging
import os
import queue
import sys
import threading
import time
from dataclasses import dataclass
from pathlib import Path

import playok_logic as pl
from tkp_options import build_options

REPO = Path(__file__).resolve().parents[2]
HERE = Path(__file__).resolve().parent
EXE = "tk-engine.exe" if os.name == "nt" else "tk-engine"
DEFAULT_ENGINE = REPO / "target" / "release" / EXE
DEFAULT_NET = REPO / "data" / "nets" / "kazakh" / "fb311c-gen20.safetensors"
DEFAULT_BOOK = REPO / "data" / "books" / "kazakh-fb311c-gen20.tkb"
DEFAULT_TB = REPO / "data" / "tablebases" / "kazakh"
DEFAULT_LONG_NET = REPO / "data" / "nets" / "kazakh" / "fb36-res3.safetensors"
DEFAULT_LOG_DIR = REPO / "data" / "games" / "playok"
DEFAULT_PROFILE = Path(os.environ.get("LOCALAPPDATA", str(Path.home() / ".cache"))) / "toguz-playok-profile"
URL = "https://www.playok.com/en/togyzkumalak/"

log = logging.getLogger("playok-bot")

# Runs before the page scripts: wraps the WebSocket so every frame is mirrored
# to Python (``__pyframe``) and the live socket stays in ``window.__tkws``.
INIT_SCRIPT = """
(() => {
  const Native = window.WebSocket;
  function Wrapped(url, protocols) {
    const ws = protocols === undefined ? new Native(url) : new Native(url, protocols);
    window.__tkws = ws;
    const send = ws.send.bind(ws);
    ws.send = (data) => { try { window.__pyframe('out', String(data)); } catch (e) {} return send(data); };
    ws.addEventListener('message', (ev) => {
      if (typeof ev.data === 'string') { try { window.__pyframe('in', ev.data); } catch (e) {} }
    });
    return ws;
  }
  Wrapped.prototype = Native.prototype;
  for (const k of ['CONNECTING', 'OPEN', 'CLOSING', 'CLOSED']) Wrapped[k] = Native[k];
  window.WebSocket = Wrapped;
})();
"""


SEND_JS = (
    "(t) => { const ws = window.__tkws;"
    " if (ws && ws.readyState === 1) { ws.send(t); return true; } return false; }"
)
ANNOUNCE = (
    "Hi! I am a computer program (a Togyzkumalak engine under test). "
    "If you prefer a human opponent, feel free to leave."
)
RETRY_SEND_S = 0.25  # pause between resends of a move the socket refused
ALERT_EVERY_S = 5.0
STOP_REPEAT_S = 0.25  # repeat `stop` this often while an abandoned search still runs


@dataclass
class Job:
    """One engine search (one ply)."""

    req: pl.MoveRequest
    started: float  # monotonic, when our turn began
    aborted: bool = False
    last_stop: float = 0.0  # monotonic time of the last ``stop`` sent for this job


class Abandoned(Exception):
    """The search was abandoned because its position is no longer the table's."""


@dataclass
class Outbox:
    """A move the engine chose and the rules approved, not yet on the wire."""

    req: pl.MoveRequest
    move: str
    frame: str
    next_try: float = 0.0
    last_alert: float = 0.0


class Session:
    """One bot run: frame queue, tracker, engine worker, game files."""

    def __init__(self, args: argparse.Namespace, page, engine_factory) -> None:
        self.args = args
        self.page = page
        self.tracker = pl.GameTracker(args.nick, spectate=args.spectate, latency_ms=args.latency_ms)
        self.frames: queue.Queue[tuple[str, float, str]] = queue.Queue()
        self.results: queue.Queue[tuple[Job, str | None, str | None]] = queue.Queue()
        self.engine_factory = engine_factory
        self.engine = None
        self.job: Job | None = None  # the search in flight
        self.outbox: Outbox | None = None
        self.need_newgame = False  # tell the engine `newgame` before the next search
        self.written: set[tuple[int, int]] = set()
        self.games = 0
        self.lobby: dict[int, tuple[int, tuple[str, str], str]] = {}
        self.tried: set[int] = set()
        self.announced: set[str] = set()
        self.chat_refused = False  # opponents already told we are a program
        self.join_target: tuple[int, str, float] | None = None  # (table, stage, since) for --join-waiting
        self.tracker.on_reset = self._on_reset
        args.log_dir.mkdir(parents=True, exist_ok=True)
        stamp = time.strftime("%Y%m%d-%H%M%S")
        self.stamp = stamp
        self.jsonl = open(args.log_dir / f"session-{stamp}.jsonl", "a", encoding="utf-8")

    @property
    def observer(self) -> bool:
        """Spectating or dry run: engine moves are only printed."""
        return self.tracker.spectate is not None or self.args.dry_run

    # called from the Playwright dispatcher: only enqueue
    def on_binding(self, _source, direction: str, text: str) -> None:
        """``expose_binding`` target: mirrors one frame to Python."""
        self.frames.put((direction, time.time(), text))

    def _log_frame(self, direction: str, ts: float, text: str) -> None:
        self.jsonl.write(json.dumps({"t": ts, "dir": direction, "frame": text}) + "\n")
        self.jsonl.flush()

    def _safe(self, fn, *args) -> None:
        """Runs ``fn``; any failure is logged and alerted, never fatal."""
        try:
            fn(*args)
        except Exception as exc:  # noqa: BLE001 - nothing may end the session mid-game
            log.exception("error in %s", getattr(fn, "__name__", fn))
            print(f"ALERT: {getattr(fn, '__name__', 'step')} failed: {exc!r}; continuing", flush=True)

    # ----------------------------------------------------------- engine side

    def _drop_engine(self) -> None:
        eng, self.engine = self.engine, None
        if eng is not None:
            try:
                eng.quit(timeout=1.0)
            except Exception:  # noqa: BLE001 - already broken
                pass

    @staticmethod
    def _own_clock_ms(req: pl.MoveRequest, job: Job) -> int:
        """Our clock (the mover's) minus what this turn already consumed."""
        elapsed = int((time.monotonic() - job.started) * 1000)
        own = req.wtime_ms if req.ply % 2 == 0 else req.btime_ms
        return max(1, own - elapsed)

    def _search(self, job: Job, *, movetime_ms: int | None = None) -> str | None:
        req = job.req
        if self.engine is None or not self.engine.alive:
            self.engine = self.engine_factory()
        if job.aborted:
            raise Abandoned()
        if self.need_newgame:
            self.need_newgame = False
            self.engine.new_game()
        if movetime_ms is not None:
            return self.engine.bestmove(req.moves, movetime_ms=movetime_ms)
        elapsed = int((time.monotonic() - job.started) * 1000)
        w, b = req.wtime_ms, req.btime_ms
        if req.ply % 2 == 0:
            w = max(1, w - elapsed)
        else:
            b = max(1, b - elapsed)
        return self.engine.bestmove(req.moves, wtime_ms=w, btime_ms=b, winc_ms=req.winc_ms, binc_ms=req.binc_ms)

    def _engine_job(self, job: Job) -> None:
        err: str | None = None
        for attempt in (1, 2):
            try:
                self.results.put((job, self._search(job), None))
                return
            except Abandoned:
                self.results.put((job, None, "abandoned"))
                return
            except Exception as exc:  # noqa: BLE001 - alert, never play blindly
                err = f"engine failure (attempt {attempt}): {exc}"
                print(f"ALERT: {err}", flush=True)
                self._drop_engine()
                if job.aborted:
                    self.results.put((job, None, "abandoned"))
                    return
        # Last attempt: a fresh engine and a short fixed search; never give up the ply.
        try:
            mt = max(50, min(2000, self._own_clock_ms(job.req, job) // 20))
            self.results.put((job, self._search(job, movetime_ms=mt), None))
            return
        except Abandoned:
            self.results.put((job, None, "abandoned"))
            return
        except Exception as exc:  # noqa: BLE001
            err = f"engine failure (last attempt): {exc}"
            print(f"ALERT: {err}", flush=True)
            self._drop_engine()
        self.results.put((job, None, err))

    def _obsolete(self, job: Job) -> bool:
        st = self.tracker.state
        return (
            st is None
            or self.tracker.table != job.req.table
            or st.finished
            or tuple(st.moves) != job.req.moves
        )

    def _abort(self, job: Job) -> None:
        """Abandons a search whose position is no longer the table's."""
        job.aborted = True
        self._stop_engine(job)
        print(f"search for ply {job.req.ply} abandoned (position changed)", flush=True)

    def _stop_engine(self, job: Job) -> None:
        eng = self.engine
        job.last_stop = time.monotonic()
        if eng is not None:
            eng.stop()

    def _poll_request(self) -> None:
        """Starts the search for the current ply if the engine is free; abandons
        an obsolete one. A ply is never dropped: ``next_request`` only marks
        it requested at the moment it is handed out here."""
        job = self.job
        if job is not None:
            if not job.aborted and self._obsolete(job):
                self._abort(job)
            elif job.aborted and time.monotonic() - job.last_stop >= STOP_REPEAT_S:
                # An early stop can be swallowed by an idle or just-starting
                # engine: repeat it until the search has returned.
                self._stop_engine(job)
            return
        if self.outbox is not None:
            return
        tr = self.tracker
        req = tr.would_play() if self.observer else tr.next_request()
        if req is None:
            return
        self.job = Job(req, req.turn_started or time.monotonic())
        threading.Thread(target=self._engine_job, args=(self.job,), daemon=True).start()

    def _drain_results(self) -> None:
        """Handles finished searches."""
        while True:
            try:
                job, move, err = self.results.get_nowait()
            except queue.Empty:
                return
            self.job = None
            if job.aborted or self._obsolete(job):
                print(f"result for ply {job.req.ply} discarded (position changed)", flush=True)
                continue
            self._handle_result(job, move, err)

    def _handle_result(self, job: Job, move: str | None, err: str | None) -> None:
        req = job.req
        if err or move is None:
            print(f"ALERT: no move for ply {req.ply} ({err or 'bestmove none'}); NOT playing anything", flush=True)
            return
        tr = self.tracker
        if self.observer:
            print(f"[{'spectate' if tr.spectate is not None else 'dry-run'}] ply {req.ply}: engine would play {move}", flush=True)
            return
        hole = tr.approve_send(req, move)
        if hole is None:
            print(f"ALERT: move {move} not sent: {tr.halted or tr.alerts[-1:]}", flush=True)
            return
        ds = int((time.monotonic() - job.started) * 10)
        self.outbox = Outbox(req, move, pl.encode_move_frame(req.table, hole, ds))
        self._flush_outbox()

    def _flush_outbox(self) -> None:
        """Puts the approved move on the wire; retries until the socket takes
        it, as long as the position is still the one it was computed for."""
        ob = self.outbox
        if ob is None:
            return
        st = self.tracker.state
        if st is None or st.finished or tuple(st.moves) != ob.req.moves:
            print(f"ALERT: move {ob.move} for ply {ob.req.ply} dropped (position changed)", flush=True)
            self.outbox = None
            return
        now = time.monotonic()
        if now < ob.next_try:
            return
        try:
            ok = bool(self.page.evaluate(SEND_JS, ob.frame))
        except Exception as exc:  # noqa: BLE001
            ok = False
            log.warning("send failed: %r", exc)
        if ok:
            print(f"sent ply {ob.req.ply}: {ob.move} -> {ob.frame}", flush=True)
            self.outbox = None
            return
        ob.next_try = now + RETRY_SEND_S
        if now - ob.last_alert >= ALERT_EVERY_S:
            ob.last_alert = now
            print(f"ALERT: socket not ready, move {ob.move} for ply {ob.req.ply} will be resent", flush=True)

    # ------------------------------------------------------------ game files

    def _on_reset(self) -> None:
        """Rematch / table switch: write the finished game, new engine game."""
        self._write_if_new()
        self.need_newgame = True

    def _maybe_write_tkn(self) -> None:
        tr = self.tracker
        st = tr.state
        if st is None or tr.table is None or not st.moves or tr.halted:
            return
        key = (tr.table, len(st.moves))
        # Written once PlayOK closed the game (90 with no side to move) and its
        # archive id (op 95) arrived; exit and rematch write it anyway.
        if key in self.written or not st.finished or st.game_id is None:
            return
        self.write_tkn()

    def _write_if_new(self) -> None:
        """Write the current game unless already written."""
        st = self.tracker.state
        if st is not None and self.tracker.table is not None and st.moves:
            if (self.tracker.table, len(st.moves)) not in self.written:
                self.write_tkn()

    def write_tkn(self) -> Path | None:
        """Writes the current table's game as ``.tkn`` in the log dir."""
        tr = self.tracker
        st = tr.state
        if st is None or tr.table is None or not st.moves:
            return None
        try:
            text = pl.render_tkn(tr.table, st, tr.result_hint)
        except pl.ProtocolError as exc:
            print(f"ALERT: cannot write tkn: {exc}", flush=True)
            return None
        self.games += 1
        path = self.args.log_dir / f"playok-{tr.table}-{self.stamp}-g{self.games}-{len(st.moves)}.tkn"
        path.write_text(text, encoding="utf-8")
        self.written.add((tr.table, len(st.moves)))
        print(f"game written to {path}", flush=True)
        return path

    # ------------------------------------------------------------------ loop

    def _note_lobby(self, frame) -> None:
        """Keeps ``self.lobby`` = {table: (status, (nick0, nick1), time control)} from the
        lobby snapshot (op 71: groups of four ints K, status, seat flags, and three
        strings tc, nick0, nick1 per table) and table broadcasts (op 70/73)."""
        if frame.op == 71:
            ints, strs = frame.i[3:], frame.s
            for n in range(min(len(ints) // 4, len(strs) // 3)):
                k, status = ints[4 * n], ints[4 * n + 1]
                self.lobby[k] = (status, (strs[3 * n + 1], strs[3 * n + 2]), strs[3 * n])
        elif frame.op in (70, 73) and frame.table is not None and len(frame.s) >= 3 and len(frame.i) >= 3:
            self.lobby[frame.table] = (frame.i[2], (frame.s[1], frame.s[2]), frame.s[0])

    def _send_frame(self, ints: list, strs: list | None = None) -> bool:
        msg = {"i": ints} if not strs else {"i": ints, "s": strs}
        return bool(self.page.evaluate(SEND_JS, json.dumps(msg, separators=(",", ":"))))

    def _announce(self, k: int) -> None:
        """Tells the table we are a program, then presses start."""
        st = self.tracker.state
        if st is not None and st.nicks and self.tracker.seat is not None:
            self.announced.add(st.nicks[1 - self.tracker.seat])
        self._send_frame([81, k], [self.args.announce])
        self._send_frame([85, k])
        print(f"table {k}: announced that we are a program and pressed start", flush=True)

    def _join_waiting(self) -> None:
        """``--join-waiting``: take the free seat at a table where one player waits, tell
        them in the table chat that we are a program, press start; give up on a table
        after ``--wait-start`` seconds without a game and try another."""
        if not self.args.join_waiting or self.tracker.spectate is not None:
            return
        now = time.monotonic()
        tr = self.tracker
        st = tr.state
        if self.join_target is not None:
            k, stage, since = self.join_target
            if self.chat_refused and (st is None or not st.moves):
                # Never play someone who cannot be told that we are a program.
                print(f"ALERT: chat refused at table {k}; leaving and no longer joining tables", flush=True)
                self._send_frame([73, k])
                self.join_target = None
                self.args.join_waiting = False
                return
            if stage == "entered" and now - since > 1.5:
                status, nicks, _tc = self.lobby.get(k, (0, ("", ""), ""))
                free = 0 if not nicks[0] else 1
                self._send_frame([83, k, free])
                self.join_target = (k, "sat", now)
            elif stage == "sat" and tr.table == k and tr.seat is not None:
                self._announce(k)
                self.join_target = (k, "waiting", now)
            elif stage == "waiting" and st is not None and st.nicks:
                opponent = st.nicks[1 - tr.seat] if tr.seat is not None else ""
                if opponent and opponent not in self.announced:
                    self._announce(k)  # someone new sat down at our table
            elif stage in ("sat", "waiting") and (st is None or not st.moves) and now - since > self.args.wait_start:
                print(f"no game at table {k} after {self.args.wait_start:.0f} s; leaving", flush=True)
                self._send_frame([73, k])
                self.join_target = None
            elif stage == "waiting" and st is not None and st.moves:
                self.join_target = (k, "playing", now)
            return
        if not tr.nick or (st is not None and st.moves and not st.finished):
            return
        for k, (status, nicks, tc) in sorted(self.lobby.items()):
            seated = [n for n in nicks if n]
            if k in self.tried or status == 5 or len(seated) != 1 or not tc or tr.nick in nicks:
                continue
            self.tried.add(k)
            print(f"joining table {k} ({tc}) where {seated[0]} waits", flush=True)
            self._send_frame([72, k])
            self.join_target = (k, "entered", now)
            return

    def _process_frame(self, direction: str, ts: float, text: str) -> None:
        self._log_frame(direction, ts, text)
        if direction != "in":
            return
        frame = pl.decode_frame(text)
        if frame is None:
            return
        self._note_lobby(frame)
        if frame.op == 81 and any("cannot use chat" in t for t in frame.s):
            self.chat_refused = True  # e.g. a guest: the opponent cannot be told we are a program
        arrived = time.monotonic() - max(0.0, time.time() - ts)  # monotonic arrival
        for ev in self.tracker.on_frame(frame, now=arrived):
            print(ev, flush=True)

    def step(self) -> None:
        """One pump iteration (after the 50 ms wait): frames, results, sends,
        requests. Every part is isolated: a failure never stops the loop."""
        while True:
            try:
                item = self.frames.get_nowait()
            except queue.Empty:
                break
            self._safe(self._process_frame, *item)
            self._safe(self._poll_request)
            self._safe(self._maybe_write_tkn)
        self._safe(self._drain_results)
        self._safe(self._flush_outbox)
        self._safe(self._poll_request)  # the ply waits for a free engine, with fresh clocks
        self._safe(self._maybe_write_tkn)
        self._safe(self._join_waiting)

    def pump(self) -> None:
        """Main loop: runs until Ctrl-C."""
        alerted = 0
        while True:
            self.page.wait_for_timeout(50)
            self.step()
            for alert in self.tracker.alerts[alerted:]:
                print(f"ALERT: {alert}", flush=True)
            alerted = len(self.tracker.alerts)


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(description="Play Togyzkumalak on playok.com with tk-engine (consensual games only)")
    p.add_argument("--nick", default="", help="the logged-in PlayOK nick (its seat is the one we play); default: read from the login frame")
    p.add_argument("--join", type=int, metavar="K", help="enter table K and take a seat (as the seat buttons in PlayOK's UI do)")
    p.add_argument("--seat", type=int, choices=(0, 1), default=1, help="seat taken with --join (default 1)")
    p.add_argument("--join-waiting", action="store_true", help="take the free seat at a table where one player waits, announce that we are a program, press start")
    p.add_argument("--announce", default=ANNOUNCE, help="table-chat message sent on sitting down (--join-waiting)")
    p.add_argument("--wait-start", type=float, default=120.0, help="seconds to wait for the game to start before trying another table")
    p.add_argument("--dry-run", action="store_true", help="compute and log moves, never send")
    p.add_argument("--spectate", type=int, metavar="K", help="observe table K without a seat (calibration)")
    p.add_argument("--guest", action="store_true", help="enter PlayOK as a guest (no login; for --spectate calibration)")
    p.add_argument("--profile", type=Path, default=DEFAULT_PROFILE, help="persistent Chrome profile directory")
    p.add_argument("--log-dir", type=Path, default=DEFAULT_LOG_DIR)
    p.add_argument("--engine", default=str(DEFAULT_ENGINE))
    p.add_argument("--net", default=str(DEFAULT_NET), help="NetFile; '' for the classic searcher")
    p.add_argument("--book", default=str(DEFAULT_BOOK), help="BookFile; '' for none")
    p.add_argument("--tb", default=str(DEFAULT_TB) if DEFAULT_TB.is_dir() else "", help="TbPath; '' for none")
    p.add_argument("--long-net", default=str(DEFAULT_LONG_NET) if DEFAULT_LONG_NET.is_file() else "", help="LongNetFile; '' for none")
    p.add_argument("--repetition-draw", action="store_true", help="RepetitionDraw=true (default false)")
    p.add_argument("--threads", type=int, default=0, help="engine Threads (0 = engine auto)")
    p.add_argument("--tree-mb", type=int, default=0, help="engine TreeMB (0 = engine auto)")
    p.add_argument("--latency-ms", type=int, default=300, help="taken off our own clock for browser/network latency")
    p.add_argument("--opt", action="append", metavar="Name=Value", help="extra TKP option")
    p.add_argument("-v", "--verbose", action="store_true")
    args = p.parse_args(argv)
    logging.basicConfig(level=logging.DEBUG if args.verbose else logging.INFO, format="%(asctime)s %(name)s %(message)s")

    from playwright.sync_api import sync_playwright  # browser layer only

    from tkp_engine import TkpEngine

    options = build_options(args)
    engine_path = args.engine

    def factory() -> TkpEngine:
        eng = TkpEngine([engine_path], options, grace_s=1.0)
        eng.new_game()
        return eng

    args.profile.mkdir(parents=True, exist_ok=True)
    with sync_playwright() as pw:
        ctx = pw.chromium.launch_persistent_context(str(args.profile), channel="chrome", headless=False, no_viewport=True)
        page = ctx.pages[0] if ctx.pages else ctx.new_page()
        session = Session(args, page, factory)
        page.expose_binding("__pyframe", session.on_binding)
        ctx.add_init_script(INIT_SCRIPT)
        if args.guest:
            # What the site's own "guest" button sets before reloading into the game client.
            ctx.add_cookies([
                {"name": name, "value": value, "domain": ".playok.com", "path": "/"}
                for name, value in (("kguest", "1"), ("kbexp", "0"), ("kbeta", "tg"))
            ])
        page.goto(URL)
        table = args.spectate if args.spectate is not None else args.join
        if table is not None:
            page.wait_for_function("window.__tkws && window.__tkws.readyState === 1", timeout=60_000)
            page.wait_for_timeout(2_000)
            # Enter table K (the lobby's ">>" button sends the same frame).
            page.evaluate("k => window.__tkws.send(JSON.stringify({i: [72, k]}))", table)
            if args.join is not None:
                page.wait_for_timeout(1_500)
                # Take a seat (PlayOK's seat button: [83, K, pos]).
                page.evaluate("a => window.__tkws.send(JSON.stringify({i: [83, a[0], a[1]]}))", [args.join, args.seat])
        print(
            "Chrome is open on PlayOK. If you are not logged in, log in in that window now "
            f"(the bot never touches passwords). Playing as {args.nick or '(nick from login)'!r}"
            + (f", spectating table {args.spectate}" if args.spectate is not None else "")
            + (" [dry run]" if args.dry_run else "")
            + ". Create/join the table and press start in PlayOK's UI. Ctrl-C to stop.",
            flush=True,
        )
        try:
            session.pump()
        except KeyboardInterrupt:
            pass
        finally:
            session._safe(session._write_if_new)
            session.jsonl.close()
            if session.engine is not None:
                session.engine.quit()
            ctx.close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
