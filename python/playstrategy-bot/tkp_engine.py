"""Minimal TKP client (ADR 0013, ``docs/tkp-protocol.md``) over a subprocess.

Speaks the subset of TKP a live game needs: handshake, ``setoption``,
``newgame``, ``position startpos moves ...`` and ``go`` with the real clocks
(``wtime``/``btime``/``winc``/``binc``), reading until ``bestmove``. The
engine owns time management (``clock_budget_trivial``: ``min(remaining/20 +
inc/2, remaining - 30 ms)``); the bot only tells it the truth about the
clocks, minus a network margin.

The reader runs in its own thread so a wedged engine cannot hang the game
thread forever: every wait has a deadline and a dead process is reported as
``EngineError`` instead of an endless ``readline``.
"""

from __future__ import annotations

import logging
import queue
import subprocess
import threading
import time
from collections.abc import Sequence

log = logging.getLogger("tkp")


class EngineError(RuntimeError):
    """The engine died, timed out or answered something TKP does not allow."""


# Options added after the first engines the bot may still run: sent only when
# the engine advertises them.
NEWER_OPTIONS = frozenset({"LongNetFile"})


class TkpEngine:
    """One ``tk-engine`` process (or anything speaking TKP)."""

    def __init__(
        self,
        cmd: Sequence[str],
        options: dict[str, str] | None = None,
        startup_timeout: float = 60.0,
        grace_s: float = 30.0,
    ) -> None:
        self.cmd = list(cmd)
        self.grace_s = grace_s
        self._lines: queue.Queue[str | None] = queue.Queue()
        self.name = "?"
        self.available_options: list[str] = []
        self.last_info: str = ""
        self.dead = False
        self._write_lock = threading.Lock()
        self._stop_requested = threading.Event()
        try:
            self._proc = subprocess.Popen(
                self.cmd,
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=None,  # inherit: the engine's own diagnostics stay visible
                text=True,
                encoding="ascii",
                errors="replace",
                bufsize=1,
            )
        except OSError as exc:
            raise EngineError(f"cannot start {self.cmd[0]}: {exc}") from exc
        self._reader = threading.Thread(target=self._pump, name="tkp-reader", daemon=True)
        self._reader.start()
        self._handshake(startup_timeout)
        for name, value in (options or {}).items():
            # An engine built before an option existed (`LongNetFile`) must
            # not be sent it: it would only answer with an error line.
            if name in NEWER_OPTIONS and name not in self.available_options:
                log.info("engine does not advertise %s; not sending it", name)
                continue
            self.set_option(name, value)
        self.wait_ready(startup_timeout)

    # ------------------------------------------------------------- plumbing

    def _pump(self) -> None:
        assert self._proc.stdout is not None
        for line in self._proc.stdout:
            self._lines.put(line.rstrip("\r\n"))
        self._lines.put(None)

    def _send(self, text: str) -> None:
        if self._proc.poll() is not None or self._proc.stdin is None:
            raise EngineError(f"engine exited with code {self._proc.returncode}")
        log.debug(">> %s", text)
        try:
            with self._write_lock:
                self._proc.stdin.write(text + "\n")
                self._proc.stdin.flush()
        except (OSError, ValueError) as exc:
            raise EngineError(f"cannot write to the engine: {exc}") from exc

    def _read(self, deadline: float) -> str:
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise EngineError("timed out waiting for the engine")
        try:
            line = self._lines.get(timeout=remaining)
        except queue.Empty as exc:
            raise EngineError("timed out waiting for the engine") from exc
        if line is None:
            raise EngineError(f"engine closed its output (exit code {self._proc.poll()})")
        log.debug("<< %s", line)
        return line

    def _read_until(self, head: str, timeout: float) -> str:
        """Reads lines until one starts with ``head``; returns that line."""
        deadline = time.monotonic() + timeout
        while True:
            line = self._read(deadline)
            if line.startswith(head):
                return line
            self._note(line)

    def _note(self, line: str) -> None:
        if line.startswith("info string"):
            log.info("engine: %s", line[len("info string") :].strip())
        elif line.startswith("info "):
            self.last_info = line
        elif line.startswith("option name "):
            self.available_options.append(line.split()[2])
        elif line.startswith("id name "):
            self.name = line[len("id name ") :].strip()

    # ------------------------------------------------------------- protocol

    def _handshake(self, timeout: float) -> None:
        self._send("tkp")
        self._read_until("tkpok", timeout)

    def set_option(self, name: str, value: str) -> None:
        self._send(f"setoption name {name} value {value}")

    def wait_ready(self, timeout: float = 60.0) -> None:
        self._send("isready")
        self._read_until("readyok", timeout)

    def new_game(self) -> None:
        self._send("newgame")
        self.wait_ready()

    def stop(self) -> None:
        """Sends ``stop`` from another thread. If a search is running, the
        engine answers ``bestmove`` from its last completed iteration, so
        ``bestmove`` returns quickly (the caller discards the move). A ``stop``
        to an idle engine is ignored, and one that lands before a ``bestmove``
        call begins is cleared by that call: a caller that must be sure the
        search ends calls ``stop`` again until ``bestmove`` has returned."""
        self._stop_requested.set()
        try:
            self._send("stop")
        except EngineError:
            pass

    @property
    def alive(self) -> bool:
        """Whether the process is still usable (not dead, not exited)."""
        return not self.dead and self._proc.poll() is None

    def bestmove(
        self,
        moves: Sequence[str],
        *,
        wtime_ms: int | None = None,
        btime_ms: int | None = None,
        winc_ms: int = 0,
        binc_ms: int = 0,
        movetime_ms: int | None = None,
    ) -> str | None:
        """Searches the position after ``moves`` (two-digit TKN, from the
        initial position) and returns the engine's move, or ``None`` for
        ``bestmove none`` (position already over).

        The deadline comes from the clock of whoever is to move (white moves
        first, so an even number of played moves means it is white's turn),
        plus ``grace_s`` of slack for process/pipe overhead. If it is missed,
        ``stop`` is sent and the engine gets up to 5 s to answer; either way
        the move is discarded and ``EngineError`` is raised, because by then
        it is late for the caller to use. A process that still does not
        answer is killed and marked ``dead``.
        """
        self._stop_requested.clear()
        position = "position startpos"
        if moves:
            position += " moves " + " ".join(moves)
        self._send(position)
        if movetime_ms is not None:
            go = f"go movetime {movetime_ms}"
            budget = movetime_ms
        else:
            if wtime_ms is None or btime_ms is None:
                raise ValueError("either movetime_ms or both clocks are required")
            go = f"go wtime {wtime_ms} btime {btime_ms} winc {winc_ms} binc {binc_ms}"
            budget = wtime_ms if len(moves) % 2 == 0 else btime_ms
        self.last_info = ""
        self._send(go)
        if self._stop_requested.is_set():
            self._send("stop")  # stop() raced ahead of this go
        try:
            line = self._read_until("bestmove", budget / 1000.0 + self.grace_s)
        except EngineError:
            try:
                self._send("stop")
                self._read_until("bestmove", 5.0)
            except EngineError:
                pass
            else:
                raise EngineError("search timed out") from None
            self._proc.kill()
            self.dead = True
            raise EngineError("search timed out") from None
        parts = line.split()
        if len(parts) < 2:
            raise EngineError(f"malformed bestmove: {line!r}")
        return None if parts[1] == "none" else parts[1]

    def quit(self, timeout: float = 5.0) -> None:
        try:
            self._send("quit")
        except EngineError:
            pass
        try:
            self._proc.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            self._proc.kill()
        # A process that died on its own (crash, killed after a timed-out
        # search) can leave its pipes in a state where Python's own
        # finalizer raises when it gets around to closing them; closing
        # them here, ignoring any error, keeps that out of the caller's way.
        for pipe in (self._proc.stdin, self._proc.stdout):
            try:
                if pipe is not None:
                    pipe.close()
            except OSError:
                pass

    def __enter__(self) -> "TkpEngine":
        return self

    def __exit__(self, *exc: object) -> None:
        self.quit()
