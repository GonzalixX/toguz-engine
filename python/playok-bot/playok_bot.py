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
CREATE_WAIT_S = 5.0  # --create: how long a step waits for the server's echo
CHAT_GUARD_S = 1.5  # after a disclosure, wait this long for a "cannot use chat" answer before start
AUTO_TKN_WAIT_S = 3.0  # --auto: how long to wait for the game's .tkn before leaving its table
START_ALERT_S = 20.0  # --create: alert this often while start was pressed and no game began
INVITE_EVERY_S = 60.0  # --create --invite: repeat the invitation until the nick sits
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
        # --opening: agreed line (canonical TKN) played without the engine while the game follows it.
        self.opening: list[str] = getattr(args, "opening", None) or []
        self.job: Job | None = None  # the search in flight
        self.outbox: Outbox | None = None
        self.need_newgame = False  # tell the engine `newgame` before the next search
        self.written: set[tuple[int, int]] = set()
        self.games = 0
        self.lobby: dict[int, tuple[int, tuple[str, str], str]] = {}
        self.tried: set[int] = set()
        self.announced: set[str] = set()
        self.done = False  # --games reached: pump() returns
        self.chat_refused = False  # opponents already told we are a program
        self.join_target: tuple[int, str, float] | None = None  # (table, stage, since) for --join-waiting
        # --create: stage machine start -> wait73 -> private -> sit -> play (table K from the server's 73)
        self.create_stage = "start" if getattr(args, "create", False) else None
        self.create_k: int | None = None
        self.create_since = 0.0
        self.create_echo: set[str] = set()
        self.create_settings: dict[str, int] = {}  # keys of PlayOK's table settings frame (89)
        self.last_invite: float | None = None
        self.games_played = 0  # games seen to finish at the created table
        self.was_finished = False
        self.opp_seated = False
        self.opp_epoch = 0  # counts the times the opponent sat down
        self.pressed_key: tuple[int, int] | None = None  # (games played, opp_epoch) of the last start press
        self.pressed_at = 0.0
        self.announced_create = False
        self.announced_key: tuple[int, int] | None = None  # public mode: sitting the disclosure was made for
        self.announced_at = 0.0
        self.chat_info_printed = False
        # --auto: seek (join a waiting player) -> host (public table of our own) -> back to seek
        self.auto_mode: str | None = None  # None until the login, then "seek" | "host" | "stopped"
        self.auto_since = 0.0  # when the current seek began
        self.host_since: float | None = None  # when we last saw our own table busy (or sat down)
        self.auto_games = 0  # finished games over the whole session
        self.auto_was_finished = False
        self.auto_leave_pending = False
        self.auto_finish_at = 0.0
        self.start_due: int | None = None  # --join-waiting: table whose start press waits for the chat guard
        self.tracker.on_reset = self._on_reset
        args.log_dir.mkdir(parents=True, exist_ok=True)
        stamp = time.strftime("%Y%m%d-%H%M%S")
        self.stamp = stamp
        self.jsonl = open(args.log_dir / f"session-{stamp}.jsonl", "a", encoding="utf-8")

    @property
    def auto(self) -> bool:
        """``--auto``: seek a waiting player, else host a public table, in a cycle."""
        return bool(getattr(self.args, "auto", False))

    @property
    def public(self) -> bool:
        """``--create --public`` (or ``--auto``): strangers may sit; the disclosure is
        mandatory unless ``--disclosure-optional``."""
        return bool(getattr(self.args, "public", False)) or self.auto

    def _seeking(self) -> bool:
        """Whether the ``--join-waiting`` machinery is active."""
        return bool(getattr(self.args, "join_waiting", False)) or (self.auto and self.auto_mode == "seek")

    @property
    def strict_disclosure(self) -> bool:
        """Default: a refused chat ends public play. ``--disclosure-optional`` lifts it."""
        return not getattr(self.args, "disclosure_optional", False)

    def _note_chat_refused(self) -> None:
        """``--disclosure-optional``: say once that we play on without the disclosure."""
        if not self.chat_info_printed:
            self.chat_info_printed = True
            print("chat refused for this account; playing without disclosure, as PlayOK's owners allow", flush=True)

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

    def _poll_request(self, allow_new: bool = True) -> None:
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
        if self.outbox is not None or not allow_new:
            return
        tr = self.tracker
        if tr.awaiting_sync(time.monotonic()):
            return  # the history / this turn's clocks are about to arrive
        req = tr.would_play() if self.observer else tr.next_request()
        if req is None:
            return
        agreed = pl.opening_move(self.opening, req.moves) if self.opening else None
        if agreed is not None:
            # Same gates as an engine move (approve_send, outbox), no search.
            print(f"ply {req.ply}: agreed opening move {agreed}", flush=True)
            self._handle_result(Job(req, req.turn_started or time.monotonic()), agreed, None)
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
            print(f"[{'spectate' if tr.spectate is not None else 'dry-run'}] ply {req.ply}: would play {move}", flush=True)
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
        if st is None or tr.table is None or not st.moves or tr.halted or st.ours is not True:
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
        if st is not None and self.tracker.table is not None and st.moves and st.ours is True:
            if (self.tracker.table, len(st.moves)) not in self.written:
                self.write_tkn()

    def write_tkn(self) -> Path | None:
        """Writes the current table's game as ``.tkn`` in the log dir."""
        tr = self.tracker
        st = tr.state
        if st is None or tr.table is None or not st.moves:
            return None
        if st.ours is not True:
            print(f"ALERT: refusing to write table {tr.table}'s game as .tkn: it is not ours (seen before we sat down)", flush=True)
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

    def _announce(self, k: int) -> bool:
        """Tells the table we are a program. The start press follows once the chat guard
        passed with no "cannot use chat" answer (``--join-waiting``)."""
        if self.chat_refused and not self.strict_disclosure:
            self._note_chat_refused()  # the chat will refuse again: do not ask
            self.announced_at = float("-inf")
            self.start_due = k
            return True
        if not self._send_frame([81, k], [self.args.announce or ANNOUNCE]):
            return False
        st = self.tracker.state
        if st is not None and st.nicks and self.tracker.seat is not None:
            self.announced.add(st.nicks[1 - self.tracker.seat])
        self.announced_at = time.monotonic()
        self.start_due = k
        print(f"table {k}: announced that we are a program", flush=True)
        return True

    def _leave_table(self, k: int | None, why: str, *, stand: bool = False) -> bool:
        """The only way out of a table: refused (with an ALERT) while a game of ours is in
        progress there, so a real game is never abandoned. ``stand`` also stands up first."""
        tr = self.tracker
        if k is None:
            return False
        if tr.in_progress(tr.tables.get(k)):
            print(f"ALERT: not leaving table {k} ({why}): a game of ours is in progress", flush=True)
            return False
        if stand and tr.seat is not None:
            self._send_frame([84, k, tr.seat])
        self._send_frame([73, k])
        return True

    def _chat_refused_stop(self, k: int | None, what: str) -> None:
        """The account cannot chat, so strangers cannot be told this is a program: stand up,
        leave the table and stop playing strangers."""
        tr = self.tracker
        print(
            f"ALERT: {what}: this account cannot use chat, so opponents cannot be told that "
            "it is a program. Standing up, leaving the table and not playing strangers.",
            flush=True,
        )
        if k is not None and not self._leave_table(k, what, stand=True):
            return
        self.start_due = None
        if self.auto:
            self.auto_mode = "stopped"

    def _join_waiting(self) -> None:
        """``--join-waiting``: take the free seat at a table where one player waits, tell
        them in the table chat that we are a program, press start; give up on a table
        after ``--wait-start`` seconds without a game and try another."""
        if not self._seeking() or self.tracker.spectate is not None:
            return
        now = time.monotonic()
        tr = self.tracker
        st = tr.state
        if self.join_target is not None:
            k, stage, since = self.join_target
            if self.chat_refused and not self.strict_disclosure:
                self._note_chat_refused()
            elif self.chat_refused and not tr.own_game_in_progress():
                # Never play someone who cannot be told that we are a program.
                self._chat_refused_stop(k, f"chat refused at table {k}")
                self.join_target = None
                self.args.join_waiting = False
                return
            if self.start_due == k and time.monotonic() - self.announced_at >= CHAT_GUARD_S:
                self._send_frame([85, k])
                self.start_due = None
                print(f"table {k}: pressed start", flush=True)
            if stage == "entered" and now - since > 1.5:
                status, nicks, _tc = self.lobby.get(k, (0, ("", ""), ""))
                free = 0 if not nicks[0] else 1
                self._send_frame([83, k, free])
                self.join_target = (k, "sat", now)
            elif stage == "sat" and tr.table == k and tr.seat is not None:
                if self._announce(k):
                    self.join_target = (k, "waiting", now)
            elif stage == "waiting" and tr.own_game_in_progress():
                self.join_target = (k, "playing", now)
            elif stage in ("sat", "waiting") and (st is None or st.ours is not True) and now - since > self.args.wait_start:
                if self._leave_table(k, "wait-start timeout"):
                    print(f"no game at table {k} after {self.args.wait_start:.0f} s; leaving", flush=True)
                    self.join_target = None
                else:
                    self.join_target = (k, "playing", now)
            elif stage == "waiting" and st is not None and st.nicks:
                opponent = st.nicks[1 - tr.seat] if tr.seat is not None else ""
                if opponent and opponent not in self.announced:
                    self._announce(k)  # someone new sat down at our table
            return
        if not tr.nick or tr.own_game_in_progress():
            return
        for k, waiting, tc in self._seek_candidates():
            self.tried.add(k)
            print(f"joining table {k} ({tc}) where {waiting} waits", flush=True)
            self._send_frame([72, k])
            self.join_target = (k, "entered", now)
            return

    def _seek_candidates(self) -> list[tuple[int, str, str]]:
        """Untried tables where exactly one player waits: ``(table, waiting nick, time control)``."""
        out = []
        for k, (status, nicks, tc) in sorted(self.lobby.items()):
            seated = [n for n in nicks if n]
            if k in self.tried or status == 5 or len(seated) != 1 or not tc or self.tracker.nick in nicks:
                continue
            out.append((k, seated[0], tc))
        return out

    # ------------------------------------------------------------------ --auto

    def _reset_create_state(self) -> None:
        self.create_stage = None
        self.create_k = None
        self.create_since = 0.0
        self.create_echo.clear()
        self.create_settings.clear()
        self.last_invite = None
        self.games_played = 0
        self.was_finished = False
        self.opp_seated = False
        self.opp_epoch = 0
        self.pressed_key = None
        self.pressed_at = 0.0
        self.announced_key = None
        self.announced_at = 0.0
        self.announced_create = False
        self.host_since = None

    def _auto_to_seek(self, now: float) -> None:
        self._reset_create_state()
        self.auto_mode = "seek"
        self.auto_since = now
        self.join_target = None
        self.start_due = None
        self.tried.clear()
        print("auto: looking for a table where a player waits", flush=True)

    def _auto_to_host(self, now: float) -> None:
        self._reset_create_state()
        self.auto_mode = "host"
        self.join_target = None
        self.start_due = None
        self.create_stage = "start"
        print("auto: no table to join; creating a public table and waiting for an opponent", flush=True)

    def _auto_leave(self, k: int | None, why: str) -> bool:
        """Leaves table ``k`` unless a game of ours is in progress there."""
        return self._leave_table(k, why)

    def _auto_flow(self) -> None:
        """``--auto``: look for an open table first (``--seek`` s, or until every candidate was
        tried), then host a public table (``--host-wait`` s without an opponent), then seek
        again. After each finished game the cycle restarts. ``--games`` counts games over the
        whole session (0 = until Ctrl-C)."""
        a = self.args
        tr = self.tracker
        if not self.auto or self.auto_mode == "stopped" or not tr.nick:
            return
        now = time.monotonic()
        if self.auto_mode is None:
            self._auto_to_seek(now)
        st = tr.state
        if st is not None and st.ours is True and st.finished and (st.moves or st.started):
            if not self.auto_was_finished:
                self.auto_was_finished = True
                self.auto_games += 1
                self.auto_leave_pending = True
                self.auto_finish_at = now
                print(f"auto: game {self.auto_games} finished", flush=True)
        else:
            self.auto_was_finished = False  # nothing finished, or only a foreign game's closing state
        if self.auto_leave_pending and st is not None:
            written = (tr.table, len(st.moves)) in self.written
            if not written and now - self.auto_finish_at < AUTO_TKN_WAIT_S:
                return  # let the .tkn (it needs PlayOK's game id, op 95) be written first
            self.auto_leave_pending = False
            if not self._auto_leave(tr.table, "game finished"):
                return
            if a.games and self.auto_games >= a.games:
                self.auto_mode = "stopped"
                self._reset_create_state()
                self.join_target = None
                print(f"auto: {self.auto_games} games played; stopping", flush=True)
                self.done = True
                return
            self._auto_to_seek(now)
            return
        if self.auto_mode == "seek":
            if self.join_target is None:
                exhausted = bool(self.tried) and not self._seek_candidates()
                if now - self.auto_since >= a.seek or exhausted:
                    self._auto_to_host(now)
        elif self.auto_mode == "host" and self.create_stage == "play" and tr.table == self.create_k:
            if self.host_since is None:
                self.host_since = now
            opponent = bool(st and st.nicks and tr.seat is not None and st.nicks[1 - tr.seat])
            in_game = tr.own_game_in_progress()
            if opponent or in_game:
                self.host_since = now
            elif now - self.host_since >= a.host_wait:
                if self._auto_leave(self.create_k, "host-wait timeout"):
                    print(f"auto: nobody sat at table {self.create_k} in {a.host_wait:.0f} s; left it", flush=True)
                    self._auto_to_seek(now)
                else:
                    self.host_since = now

    def _note_create_echo(self, frame) -> None:
        """Takes our new table's number from the first 73 after ``[71]`` and records
        the echoes that confirm privacy and time control."""
        if frame.op == 73 and self.create_stage == "wait73" and self.create_k is None and frame.table is not None:
            self.create_k = frame.table
            return
        if frame.table is None or frame.table != self.create_k:
            return
        if frame.op == 89:
            # Settings frame: s names the keys, i[2:] their values in the same order
            # (the first key may be "op:<nick>").
            keys, vals = list(frame.s), frame.i[2:]
            if keys and keys[0].startswith("op:"):
                keys, vals = keys[1:], vals[1:]
            self.create_settings.update(zip(keys, vals))
            if self.create_settings.get("ttype") == 2:
                self.create_echo.add("private")
        want = self._want_tc()
        if want is None:
            return
        shown = frame.op in (70, 73) and bool(frame.s) and self._tc_text_equals(frame.s[0], want)
        if shown or (self.create_settings.get("tg"), self.create_settings.get("tm")) == (want[0], want[1]):
            self.create_echo.add("tc")

    def _want_tc(self) -> tuple[int, int] | None:
        """``--tc`` as (base minutes, increment seconds), or ``None`` without ``--tc``."""
        if not getattr(self.args, "tc", None):
            return None
        base_ms, inc_ms = pl.parse_time_control(self.args.tc)
        return base_ms // 60_000, inc_ms // 1000

    @staticmethod
    def _tc_text_equals(text: str, want: tuple[int, int]) -> bool:
        try:
            base_ms, inc_ms = pl.parse_time_control(text)
        except pl.ProtocolError:
            return False
        return (base_ms // 60_000, inc_ms // 1000) == want

    def _seat(self) -> int:
        return self.args.seat if self.args.seat is not None else 0

    def _create_flow(self) -> None:
        """``--create``: make a private table, set its time control, sit, invite the
        opponent (``--invite``, repeated every ``INVITE_EVERY_S``) and press start once
        they are seated, and again after each finished game while fewer than ``--games``
        were played. PlayOK starts a game only when both players pressed start."""
        a = self.args
        tr = self.tracker
        stage = self.create_stage
        now = time.monotonic()
        if stage is None or stage == "stopped" or not tr.nick:
            return
        k = self.create_k
        cur = tr.state
        in_game = tr.in_progress(cur)
        if self.public and self.chat_refused and not self.strict_disclosure:
            self._note_chat_refused()
        elif self.public and self.chat_refused and not in_game:  # never stand up in the middle of a game
            self._chat_refused_stop(k, "chat refused")
            self.create_stage = "stopped"
            return
        if stage == "start":
            if self._send_frame([71]):
                print("creating a table", flush=True)
                self.create_stage, self.create_since = "wait73", now
        elif stage == "wait73":
            if k is not None:
                self.create_stage, self.create_since = "private", now
            elif now - self.create_since > CREATE_WAIT_S:
                self.create_since = now
                print("ALERT: no table frame (73) after creating a table", flush=True)
        elif stage == "private" and k is not None:
            if self.public:  # public table: no ttype frame, strangers may sit
                self.create_stage, self.create_since = "private_wait", now
            elif self._send_frame([82, k, 2], ["ttype"]):
                self.create_stage, self.create_since = "private_wait", now
        elif stage == "private_wait" and k is not None:
            if self.public or "private" in self.create_echo or now - self.create_since > CREATE_WAIT_S:
                if not self.public and "private" not in self.create_echo:
                    print(f"ALERT: no echo that table {k} is private", flush=True)
                want = self._want_tc()
                if want is not None:
                    self.create_stage, self.create_since = "tg", now
                elif self._send_frame([83, k, self._seat()]):
                    self.create_stage, self.create_since = "sit", now
        elif stage == "tg" and k is not None:
            # The client's selects: V(a, key, value) = send([82, K, value], [key]); tg = base
            # minutes, tm = increment seconds (not echoed live so far: confirmed below).
            want = self._want_tc()
            if self._send_frame([82, k, want[0]], ["tg"]) and self._send_frame([82, k, want[1]], ["tm"]):
                self.create_stage, self.create_since = "tc_wait", now
        elif stage == "tc_wait" and k is not None:
            if "tc" in self.create_echo:
                self.create_stage = "tc_done"
            elif now - self.create_since > CREATE_WAIT_S:
                print(
                    f"ALERT: time control not confirmed: set it to {a.tc} in PlayOK's table settings "
                    "in the Chrome window",
                    flush=True,
                )
                self.create_stage = "tc_done" if a.no_tc_wait else "tc_manual"
        elif stage == "tc_manual" and k is not None and "tc" in self.create_echo:
            print(f"table {k}: time control {a.tc} confirmed", flush=True)
            self.create_stage = "tc_done"
        if self.create_stage == "tc_done" and k is not None:
            if self._send_frame([83, k, self._seat()]):
                self.create_stage, self.create_since = "sit", now
        stage = self.create_stage
        if stage == "sit" and k is not None:
            if tr.table == k and tr.seat is not None:
                self.create_stage = "play"
            elif now - self.create_since > CREATE_WAIT_S:
                print(f"ALERT: not seated at table {k} after {CREATE_WAIT_S:.0f} s; sending the seat request again", flush=True)
                self._send_frame([83, k, self._seat()])
                self.create_since = now
        if self.create_stage == "play" and k is not None and tr.table == k:
            self._create_play(k, now)

    def _create_play(self, k: int, now: float) -> None:
        a = self.args
        tr = self.tracker
        st = tr.state
        if st is None or st.nicks is None or tr.seat is None:
            return
        if self.auto and st.ours is True and st.finished and (st.moves or st.started):
            return  # --auto leaves the table after a game: no new start press
        opponent = st.nicks[1 - tr.seat]
        invited = a.invite is not None and opponent.lower() == a.invite.lower()
        if a.invite and not invited and (self.last_invite is None or now - self.last_invite >= INVITE_EVERY_S):
            self.last_invite = now
            self._send_frame([95, k, 0], [a.invite])
            print(f"table {k}: invited {a.invite}", flush=True)
        own_finished = st.ours is True and st.finished and bool(st.moves or st.started)
        if own_finished and not self.was_finished:
            self.games_played += 1  # a game that ended before any move still counts
        self.was_finished = own_finished
        played = self.games_played
        seated = bool(opponent) and (not a.invite or invited)
        if seated and not self.opp_seated:
            self.opp_epoch += 1  # the opponent (re)sat down: a new start press is due
        self.opp_seated = seated
        limit = 0 if self.auto else a.games  # --auto counts games over the whole session
        if limit and played >= limit and (self.tracker.table, len(st.moves)) in self.written:
            self.done = True  # --games reached: the session ends once the last .tkn is out
        if not seated or (limit and played >= limit):
            return
        key = (played, self.opp_epoch)
        if tr.in_progress(st):
            return
        known_refused = self.chat_refused and not self.strict_disclosure
        if self.public and self.announced_key != key and known_refused:
            self.announced_key, self.announced_at = key, float("-inf")  # nothing to ask of a closed chat
        if self.public and self.announced_key != key:
            # The disclosure goes first, for every sitting and every game (mandatory unless
            # --disclosure-optional and the chat is refused).
            if self._send_frame([81, k], [a.announce or ANNOUNCE]):
                self.announced_key, self.announced_at = key, now
                print(f"table {k}: announced that we are a program", flush=True)
            return
        if self.public and not known_refused and now - self.announced_at < CHAT_GUARD_S:
            return  # a "cannot use chat" answer may still be on its way
        if self.pressed_key != key:
            if not self.public and a.announce and not self.announced_create:
                self.announced_create = True
                self._send_frame([81, k], [a.announce])
            self._send_frame([85, k])
            self.pressed_key, self.pressed_at = key, now
            print(f"table {k}: pressed start (game {played + 1} of {limit or 'unlimited'})", flush=True)
        elif now - self.pressed_at >= START_ALERT_S:
            # Never a blind repeat: [85, K] may toggle the press. Ask for a manual one.
            self.pressed_at = now
            print(
                f"ALERT: table {k}: both seated and start pressed, but no game started: "
                "press start in PlayOK's window",
                flush=True,
            )

    def _process_frame(self, direction: str, ts: float, text: str) -> None:
        self._log_frame(direction, ts, text)
        if direction != "in":
            return
        frame = pl.decode_frame(text)
        if frame is None:
            return
        self._note_lobby(frame)
        if self.create_stage is not None:
            self._note_create_echo(frame)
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
            # Only aborts here: a new request waits until the queue is drained, since a
            # later queued frame (a 91, a 90) may change the position or the clocks.
            self._safe(self._poll_request, False)
            self._safe(self._maybe_write_tkn)
        self._safe(self._drain_results)
        self._safe(self._flush_outbox)
        self._safe(self._poll_request)  # the ply waits for a free engine, with fresh clocks
        self._safe(self._maybe_write_tkn)
        self._safe(self._auto_flow)
        self._safe(self._join_waiting)
        self._safe(self._create_flow)

    def pump(self) -> None:
        """Main loop: runs until Ctrl-C, or until ``--games`` games were played."""
        alerted = 0
        while not (self.done and self.job is None and self.outbox is None):
            self.page.wait_for_timeout(50)
            self.step()
            for alert in self.tracker.alerts[alerted:]:
                print(f"ALERT: {alert}", flush=True)
            alerted = len(self.tracker.alerts)


def enter_table(page, args: argparse.Namespace) -> None:
    """``--spectate K`` / ``--join K``: enter the table (the lobby's ``>>`` button sends
    ``[72, K]``); with ``--join`` also take the seat (``[83, K, seat]``), say ``--announce``
    in the table chat when given (for tables arranged in advance with the opponent's
    consent) and press start (``[85, K]``; both players must)."""
    def send(ints: list, strs: list | None = None) -> None:
        msg = {"i": ints} if not strs else {"i": ints, "s": strs}
        page.evaluate(SEND_JS, json.dumps(msg, separators=(",", ":")))

    if args.spectate is not None:
        send([72, args.spectate])
        return
    send([72, args.join])
    page.wait_for_timeout(1_500)
    send([83, args.join, args.seat if args.seat is not None else 1])
    page.wait_for_timeout(1_000)
    if args.announce:
        send([81, args.join], [args.announce])
    send([85, args.join])


def validate_args(p: argparse.ArgumentParser, args: argparse.Namespace) -> None:
    """Rejects option combinations that make no sense (exits through ``p.error``)."""
    if args.auto:
        for flag, bad in (("--create", args.create), ("--public", args.public), ("--join", args.join is not None),
                          ("--join-waiting", args.join_waiting), ("--spectate", args.spectate is not None),
                          ("--dry-run", args.dry_run), ("--invite", args.invite is not None)):
            if bad:
                p.error(f"--auto cannot be combined with {flag}")
        if args.seek < 0 or args.host_wait <= 0:
            p.error("--seek must be >= 0 and --host-wait > 0")
        if args.games < 0:
            p.error("--games must be at least 0 (0 = until Ctrl-C)")
    elif args.create:
        for flag, bad in (("--join", args.join is not None), ("--join-waiting", args.join_waiting),
                          ("--spectate", args.spectate is not None), ("--dry-run", args.dry_run)):
            if bad:
                p.error(f"--create cannot be combined with {flag}")
    else:
        for flag, bad in (("--invite", args.invite is not None), ("--tc", args.tc is not None),
                          ("--no-tc-wait", args.no_tc_wait)):
            if bad:
                p.error(f"{flag} needs --create or --auto")
    if getattr(args, "opening", None) is not None and (args.auto or args.public or args.join_waiting):
        p.error("--opening is a line agreed with the opponent: not with --auto, --public or --join-waiting (strangers)")
    if args.public and not args.create:
        p.error("--public needs --create")
    if args.public and args.invite is not None:
        p.error("--public cannot be combined with --invite")
    if args.disclosure_optional and not (args.public or args.join_waiting or args.auto):
        p.error("--disclosure-optional needs --create --public, --join-waiting or --auto")
    if (args.public or args.join_waiting or args.auto) and args.guest and not args.disclosure_optional:
        p.error("--guest cannot chat, so it cannot be used with --public, --join-waiting or --auto unless "
                "--disclosure-optional is given (PlayOK's owners allowed play without a disclosure)")
    if not args.auto and args.games < (0 if args.public else 1):
        p.error("--games must be at least 1 (0 = until Ctrl-C only with --public)")


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(description="Play Togyzkumalak on playok.com with tk-engine (consensual games only)")
    p.add_argument("--nick", default="", help="the logged-in PlayOK nick (its seat is the one we play); default: read from the login frame")
    p.add_argument("--join", type=int, metavar="K", help="enter table K and take a seat (as the seat buttons in PlayOK's UI do)")
    p.add_argument("--seat", type=int, choices=(0, 1), default=None, help="seat taken with --join (default 1) or --create (default 0)")
    p.add_argument("--create", action="store_true", help="create a private table, set --tc, sit, invite --invite and press start when they sit")
    p.add_argument("--tc", default=None, metavar="TC", help="time control of the created table, e.g. 10m+5s (--create)")
    p.add_argument("--no-tc-wait", action="store_true", help="--create: do not wait for the time control to be confirmed before sitting")
    p.add_argument("--public", action="store_true", help="--create: leave the table public; any opponent may sit, is told in the chat that this is a program, then start is pressed")
    p.add_argument("--disclosure-optional", action="store_true", help="PlayOK's owners allowed bot play without a chat disclosure (2026-10-17): announce if the chat works, play anyway if it is refused")
    p.add_argument("--auto", action="store_true", help="seek an open table where one player waits (--seek s), else host a public table (--host-wait s), and repeat after each game")
    p.add_argument("--seek", type=float, default=60.0, help="--auto: seconds to look for a table to join before hosting one")
    p.add_argument("--host-wait", type=float, default=300.0, help="--auto: seconds to wait at our own table for an opponent before seeking again")
    p.add_argument("--invite", default=None, metavar="NICK", help="invite NICK to the created table every 60 s until they sit (--create)")
    p.add_argument("--games", type=int, default=1, help="games to play (at the created table with --create; over the whole session with --auto); 0 = until Ctrl-C (--public and --auto only)")
    p.add_argument("--join-waiting", action="store_true", help="take the free seat at a table where one player waits, announce that we are a program, press start")
    p.add_argument("--announce", default=None, help="table-chat message: sent on sitting down with --join-waiting (default text), with --create only when given")
    p.add_argument("--wait-start", type=float, default=120.0, help="seconds to wait for the game to start before trying another table")
    p.add_argument("--opening", default=None, metavar="LINE",
                   help="opening agreed with the opponent: both sides' moves from the start, e.g. '6 9 5' (pits) or "
                        "'65 98 55'; our moves of the line are played without the engine in every game while the "
                        "game follows it, then the engine takes over")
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
    validate_args(p, args)
    if args.opening is not None:
        try:
            args.opening = pl.parse_opening(args.opening)
        except pl.ProtocolError as exc:
            p.error(f"--opening: {exc}")
        print(f"agreed opening: {' '.join(args.opening)}", flush=True)
    if args.tc:
        try:
            base_ms, inc_ms = pl.parse_time_control(args.tc)
        except pl.ProtocolError as exc:
            p.error(str(exc))
        if base_ms % 60_000 or inc_ms % 1000:
            p.error("--tc needs whole minutes and whole seconds, e.g. 10m+5s")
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
        # What the site's own start/guest buttons set before loading the game client. Without
        # them the landing page's START opens the client in a new tab, which the bot never sees.
        cookies = [("kbexp", "0"), ("kbeta", "tg")] + ([("kguest", "1")] if args.guest else [])
        ctx.add_cookies([
            {"name": name, "value": value, "domain": ".playok.com", "path": "/"}
            for name, value in cookies
        ])
        page.goto(URL)
        # Still on the landing page: press START the way the site does, but in this tab
        # (gstart reloads in place when window.name is the game id instead of opening a tab).
        page.evaluate("() => { if (typeof gstart === 'function') { window.name = 'tg'; gstart('tg', 0); } }")
        if args.spectate is not None or args.join is not None:
            page.wait_for_function("window.__tkws && window.__tkws.readyState === 1", timeout=60_000)
            page.wait_for_timeout(2_000)
            enter_table(page, args)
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
