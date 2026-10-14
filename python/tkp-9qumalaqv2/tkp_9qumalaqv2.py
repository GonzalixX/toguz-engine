"""TKP engine (``docs/tkp-protocol.md``) in front of the external 9Qumalaqv2.

The external engine (crate ``togyzkumalaq-engine``, no licence; its code is
never copied here) is driven through its ``serve`` mode: after ``ready`` it
takes ``position <pos>`` (adds the position to its repetition history,
replies ``ready``), ``newgame`` (clears its transposition table and history,
replies ``ready``) and ``go time <ms> pos <pos> nobook`` (replies
``bestmove <0..8> score ...``, ``terminal <result>`` or ``error ...``).

This adapter is the TKP side the arena talks to. It keeps a ``tk-core``
compatible position (``kazakh_rules``, the pure-Python port of ``tk-core``
shared with ``python/alphazero-bridge`` and ``python/playstrategy-bot``; it
is imported by path, not copied), translates it into the external
``w0..w8/b0..b8/kw,kb/tw,tb/side`` string, forwards the search and
translates ``bestmove`` back into our two-digit notation. Only time budgets
are meaningful: ``go movetime`` and ``go wtime/btime`` (same
``min(remaining/20 + inc/2, remaining - 30)`` rule as ``tk-engine``). The
opening book is always off (``nobook``).

stdout carries protocol lines only; diagnostics go to stderr.
"""

from __future__ import annotations

import argparse
import io
import os
import queue
import subprocess
import sys
import threading
import time
import traceback
from pathlib import Path

# One source of truth for the Python side: the bridge's rules file, by path
# (neither project is a package; a uv path dependency would pull torch in).
_BRIDGE = Path(__file__).resolve().parents[1] / "alphazero-bridge"
if str(_BRIDGE) not in sys.path:
    sys.path.insert(0, str(_BRIDGE))

import kazakh_rules as kr  # noqa: E402  (path set up above)

ENGINE_NAME = "9Qumalaqv2 (serve adapter)"
ENGINE_AUTHOR = "external engine: 9Qumalaqv2 authors; adapter: toguz"
DEFAULT_THREADS = 1
DEFAULT_MARGIN_MS = 0  # shaved off every budget; measured in USAGE.md
DEFAULT_HASH_MB = 1024  # the external default (TT_SIZE_MB)
MAX_THREADS = 256
MAX_HASH_MB = 65536
STARTUP_TIMEOUT_S = 120.0
GRACE_S = 10.0
EXTERNAL_TERMINAL_MARKER = "info string external-terminal"


class ExternalError(RuntimeError):
    """The external engine died, timed out or broke its protocol."""


# --------------------------------------------------------------------------
# Position translation


def encode_position(pos: kr.Position) -> str:
    """Our position as the external ``w0..w8/b0..b8/kw,kb/tw,tb/side`` string.

    Both rows are in sowing order in both programs (index 0 is the first pit
    sown from). The tuzdik of colour ``c`` is its 0-based pit inside the
    rival's row, ``-1`` when absent (ours: 1-based, ``0`` when absent). Side
    is ``0`` for White (the player who moves first) and ``1`` for Black.
    """
    p = kr.PITS_PER_SIDE
    return "/".join(
        (
            ",".join(str(v) for v in pos.pits[:p]),
            ",".join(str(v) for v in pos.pits[p:]),
            f"{pos.kazan[0]},{pos.kazan[1]}",
            f"{pos.tuzdik[0] - 1},{pos.tuzdik[1] - 1}",
            "0" if pos.side == kr.WHITE else "1",
        )
    )


def decode_position(text: str, ply: int = 0) -> kr.Position:
    """Inverse of :func:`encode_position` (the external format has no move
    counter, so ``ply`` is supplied by the caller)."""
    parts = text.split("/")
    if len(parts) != 5:
        raise kr.NotationError(f"expected 5 '/'-separated parts, found {len(parts)}")
    try:
        white = [int(v) for v in parts[0].split(",")]
        black = [int(v) for v in parts[1].split(",")]
        kazan = [int(v) for v in parts[2].split(",")]
        tuzdik = [int(v) + 1 for v in parts[3].split(",")]
        side = int(parts[4])
    except ValueError as exc:
        raise kr.NotationError(f"non-numeric field: {exc}") from None
    if len(white) != 9 or len(black) != 9 or len(kazan) != 2 or len(tuzdik) != 2:
        raise kr.NotationError("wrong array lengths")
    if side not in (0, 1):
        raise kr.NotationError(f"bad side {side}")
    try:
        return kr.Position(white + black, kazan, tuzdik, kr.WHITE if side == 0 else kr.BLACK, ply)
    except ValueError as exc:
        raise kr.NotationError(str(exc)) from None


# --------------------------------------------------------------------------
# The external process


class External:
    """One ``togyzkumalaq-engine serve`` process."""

    def __init__(self, cmd: list[str], cwd: str | None, env: dict[str, str]) -> None:
        self.cmd = cmd
        self._lines: queue.Queue[str | None] = queue.Queue()
        try:
            self._proc = subprocess.Popen(
                cmd,
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=None,
                cwd=cwd,
                env=env,
                text=True,
                encoding="utf-8",
                errors="replace",
                bufsize=1,
            )
        except OSError as exc:
            raise ExternalError(f"cannot start {cmd[0]}: {exc}") from exc
        threading.Thread(target=self._pump, name="ext9q-reader", daemon=True).start()
        self.expect("ready", STARTUP_TIMEOUT_S)

    @property
    def alive(self) -> bool:
        """Whether the process is still running."""
        return self._proc.poll() is None

    def _pump(self) -> None:
        assert self._proc.stdout is not None
        for line in self._proc.stdout:
            self._lines.put(line.rstrip("\r\n"))
        self._lines.put(None)

    def send(self, text: str) -> None:
        if self._proc.poll() is not None or self._proc.stdin is None:
            raise ExternalError(f"external engine exited with code {self._proc.returncode}")
        try:
            self._proc.stdin.write(text + "\n")
            self._proc.stdin.flush()
        except (OSError, ValueError) as exc:
            raise ExternalError(f"cannot write to the external engine: {exc}") from exc

    def read(self, timeout: float) -> str:
        try:
            line = self._lines.get(timeout=max(timeout, 0.001))
        except queue.Empty:
            raise ExternalError("timed out waiting for the external engine") from None
        if line is None:
            raise ExternalError(f"external engine closed its output (exit code {self._proc.poll()})")
        return line

    def expect(self, head: str, timeout: float) -> str:
        """Next non-empty line, which must start with ``head``."""
        deadline = time.monotonic() + timeout
        while True:
            line = self.read(deadline - time.monotonic()).strip()
            if not line:
                continue
            if line.split()[0] == head:
                return line
            raise ExternalError(f"expected {head!r}, got {line!r}")

    def request(self, text: str, head: str, timeout: float) -> str:
        """Sends ``text`` and waits for a reply starting with ``head``."""
        self.send(text)
        return self.expect(head, timeout)

    def go(self, text: str, timeout: float) -> list[str]:
        """Sends a ``go`` and returns the first reply split into tokens."""
        self.send(text)
        deadline = time.monotonic() + timeout
        while True:
            line = self.read(deadline - time.monotonic()).strip()
            if line:
                return line.split()

    def close(self) -> None:
        """Asks the process to quit, killing it if it does not."""
        try:
            self.send("quit")
        except ExternalError:
            pass
        try:
            self._proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            self._proc.kill()
        for pipe in (self._proc.stdin, self._proc.stdout):
            try:
                if pipe is not None:
                    pipe.close()
            except OSError:
                pass


# --------------------------------------------------------------------------
# The TKP server


class Adapter:
    """TKP engine state machine; ``handle`` takes one command line."""

    def __init__(
        self,
        out,
        engine: str | None,
        engine_args: list[str],
        cwd: str | None,
        margin_ms: int = DEFAULT_MARGIN_MS,
        check_assets: bool = True,
    ) -> None:
        self.out = out
        self.engine = engine
        self.engine_args = engine_args
        self.cwd = cwd
        self.margin_ms = margin_ms
        self.assets_checked = check_assets
        self.threads = DEFAULT_THREADS
        self.hash_mb = DEFAULT_HASH_MB
        self.pos = kr.Position.initial()
        self.path: list[kr.Position] = [self.pos.copy()]
        self.ext: External | None = None
        # Position strings the external engine holds in its repetition history.
        self.known: list[str] = []
        self.go_responded = False
        self.external_terminals = 0
        self.external_fallbacks = 0
        # The position after our last `bestmove`: the arena resends a bare
        # `position tkfen` each move, which is a child of it.
        self.after: kr.Position | None = None
        self.summarised = False

    # ------------------------------------------------------------ output

    def send(self, line: str) -> None:
        self.out.write(line + "\n")
        self.out.flush()

    def error(self, text: str) -> None:
        self.send(f"info string error: {text}")

    def bestmove(self, text: str) -> None:
        self.send(f"bestmove {text}")
        self.go_responded = True

    @staticmethod
    def diag(text: str) -> None:
        print(text, file=sys.stderr, flush=True)

    # ---------------------------------------------------------- external

    def check_assets(self) -> None:
        """Fails loudly (``info string error``, so the arena's handshake
        fails, and a copy on stderr) when the external engine would silently
        run without its network or tablebase: it loads them next to its
        binary or from the working directory."""
        dirs = [Path(self.cwd) if self.cwd else Path.cwd()]
        if self.engine:
            dirs.append(Path(self.engine).resolve().parent)
        for name, what in (("nnue_weights.bin", "network"), ("egtb.bin", "endgame tablebase")):
            if not any((d / name).is_file() for d in dirs):
                text = f"{name} not found ({what} would be off); use --cwd <9Qumalaqv2>/engine"
                self.error(text)
                self.diag(f"info string error: {text}")

    def ensure_external(self) -> External:
        """The running external engine, (re)started with the current options."""
        if self.ext is not None and self.ext.alive:
            return self.ext
        self.restart_external()
        if not self.engine:
            raise ExternalError("no external engine configured (--engine PATH)")
        env = dict(os.environ)
        env["ENGINE_THREADS"] = str(self.threads)
        env["TT_SIZE_MB"] = str(self.hash_mb)
        self.ext = External([self.engine, *self.engine_args, "serve"], self.cwd, env)
        if self.assets_checked:
            self.check_assets()
        return self.ext

    def restart_external(self) -> None:
        """Drops the external process; the next use starts a fresh one."""
        if self.ext is not None:
            self.ext.close()
            self.ext = None
        self.known = []

    def sync_history(self, ext: External) -> str:
        """Brings the external repetition history up to the current position
        (``position`` per unseen position; ``newgame`` first when what it
        holds is not a prefix of our path). Returns the current position."""
        wanted = [encode_position(p) for p in self.path]
        if self.known != wanted[: len(self.known)]:
            ext.request("newgame", "ready", STARTUP_TIMEOUT_S)
            self.known = []
        for text in wanted[len(self.known) :]:
            ext.request(f"position {text}", "ready", STARTUP_TIMEOUT_S)
            self.known.append(text)
        return wanted[-1]

    def summary(self) -> None:
        """Prints the per-process marker counts to stderr, once."""
        if not self.summarised:
            self.summarised = True
            self.diag(
                f"info string 9q-summary terminals={self.external_terminals} "
                f"fallbacks={self.external_fallbacks}"
            )

    def fallback(self, pos: kr.Position, legal: list[int], reason: str) -> None:
        """Answers the first legal move after an external failure, marking it
        on stderr (the arena drops stdout lines once a legal move follows)."""
        self.external_fallbacks += 1
        self.diag(f"info string external-fallback {reason}")
        self.restart_external()
        self.reply_move(pos, legal[0])

    def reply_move(self, pos: kr.Position, move: int) -> None:
        self.after = pos.play(move)
        self.bestmove(pos.move_to_notation(move))

    # ---------------------------------------------------------- commands

    def handle(self, line: str) -> bool:
        """Processes one command line; returns ``False`` on ``quit``."""
        tokens = line.split()
        if not tokens:
            return True
        head = tokens[0]
        if head == "tkp":
            self.cmd_tkp()
        elif head == "isready":
            try:
                self.ensure_external()
            except ExternalError as exc:
                self.error(str(exc))
            self.send("readyok")
        elif head == "newgame":
            self.pos = kr.Position.initial()
            self.path = [self.pos.copy()]
            self.after = None
            if self.ext is not None:
                try:
                    self.ext.request("newgame", "ready", STARTUP_TIMEOUT_S)
                    self.known = []
                except ExternalError as exc:
                    self.error(str(exc))
                    self.restart_external()
        elif head == "setoption":
            self.cmd_setoption(line)
        elif head == "position":
            self.cmd_position(tokens[1:])
        elif head == "go":
            self.cmd_go(tokens[1:])
        elif head == "stop":
            pass  # searches are synchronous: nothing is running by now
        elif head == "quit":
            self.summary()
            self.restart_external()
            return False
        else:
            self.error(f"unknown command {head!r}")
        return True

    def cmd_tkp(self) -> None:
        self.send(f"id name {ENGINE_NAME}")
        self.send(f"id author {ENGINE_AUTHOR}")
        self.send("option name Ruleset type combo default kazakh var kazakh")
        self.send(f"option name Threads type spin default {DEFAULT_THREADS} min 1 max {MAX_THREADS}")
        self.send(f"option name Hash type spin default {DEFAULT_HASH_MB} min 1 max {MAX_HASH_MB}")
        self.send("tkpok")

    def cmd_setoption(self, line: str) -> None:
        tokens = line.split()
        if len(tokens) < 3 or tokens[1] != "name":
            self.error("expected 'setoption name <N> value <V>'")
            return
        if "value" in tokens[3:]:
            v_at = tokens.index("value", 3)
            name, value = " ".join(tokens[2:v_at]), " ".join(tokens[v_at + 1 :])
        else:
            name, value = " ".join(tokens[2:]), ""
        key = name.lower()
        if key == "ruleset":
            if value.lower() != "kazakh":
                self.error(f'unsupported ruleset "{value}" (only kazakh)')
            return
        if key in ("threads", "hash"):
            hi = MAX_THREADS if key == "threads" else MAX_HASH_MB
            try:
                v = int(value)
            except ValueError:
                self.error(f"option {name}: {value!r} is not an integer")
                return
            if not 1 <= v <= hi:
                self.error(f"option {name}: {v} outside 1..{hi}")
                return
            if key == "threads":
                changed, self.threads = v != self.threads, v
            else:
                changed, self.hash_mb = v != self.hash_mb, v
            if changed:
                self.restart_external()  # both are read once, at process start
            return
        self.error(f"unknown option {name!r}")

    def cmd_position(self, args: list[str]) -> None:
        if not args:
            self.error("position needs startpos or tkfen")
            return
        if args[0] == "startpos":
            pos, rest = kr.Position.initial(), args[1:]
        elif args[0] == "tkfen":
            if len(args) < 8:
                self.error("tkfen needs 7 fields")
                return
            try:
                pos = kr.Position.from_tkfen(" ".join(args[1:8]))
            except kr.NotationError as exc:
                self.error(f"bad tkfen: {exc}")
                return
            rest = args[8:]
        else:
            self.error(f"position: unknown keyword {args[0]!r}")
            return
        if rest and rest[0] != "moves":
            self.error(f"position: unexpected {rest[0]!r}")
            return
        path = [pos.copy()]
        for text in rest[1:]:
            if pos.is_terminal() is not None:
                self.error(f"move {text} after the end of the game")
                return
            try:
                move = pos.parse_move(text)
            except kr.NotationError as exc:
                self.error(f"illegal move {text}: {exc}")
                return
            pos = pos.play(move)
            path.append(pos.copy())
        if len(path) == 1 and self.after is not None and self.extends_last_game(pos):
            # A bare position after the opponent's reply: keep the game going.
            path = [*self.path, self.after, pos]
        self.after = None
        self.pos, self.path = pos, path

    def extends_last_game(self, pos: kr.Position) -> bool:
        """Whether ``pos`` is a child of the position after our last move
        (pits, kazans, tuzdiks and side; the ply is ignored)."""
        after = self.after
        assert after is not None
        if after.is_terminal() is not None:
            return False
        key = (pos.pits, pos.kazan, pos.tuzdik, pos.side)
        return any(
            (c.pits, c.kazan, c.tuzdik, c.side) == key
            for c in (after.play(m) for m in after.legal_moves())
        )

    def budget_ms(self, params: dict[str, int], side: int) -> int | None:
        """Milliseconds to give the external engine, or ``None`` without a clock."""
        if "movetime" in params:
            return max(1, params["movetime"] - self.margin_ms)
        remaining = params.get("wtime" if side == kr.WHITE else "btime")
        if remaining is None:
            return None
        inc = params.get("winc" if side == kr.WHITE else "binc", 0)
        return max(1, min(remaining // 20 + inc // 2, remaining - 30) - self.margin_ms)

    def cmd_go(self, args: list[str]) -> None:
        self.go_responded = False
        params: dict[str, int] = {}
        i = 0
        while i < len(args):
            tok = args[i]
            if tok in ("movetime", "nodes", "depth", "wtime", "btime", "winc", "binc") and i + 1 < len(args):
                try:
                    params[tok] = int(args[i + 1])
                except ValueError:
                    self.error(f"go: bad value for {tok}")
                    self.bestmove("none")
                    return
                i += 2
            else:
                i += 1
        pos = self.pos
        legal = pos.legal_moves()
        if pos.is_terminal() is not None or not legal:
            self.bestmove("none")
            return
        budget = self.budget_ms(params, pos.side)
        if budget is None:
            self.error(
                "go needs a time budget: movetime <ms> or wtime/btime <ms> "
                "(nodes, depth and infinite are not supported)"
            )
            self.bestmove("none")
            return
        if "nodes" in params or "depth" in params:
            self.send("info string nodes/depth ignored: 9Qumalaqv2 is driven by time only")

        try:
            ext = self.ensure_external()
            current = self.sync_history(ext)
            reply = ext.go(f"go time {budget} pos {current} nobook", budget / 1000.0 + GRACE_S)
        except ExternalError as exc:
            self.error(str(exc))
            # A move is better than a forfeit.
            self.fallback(pos, legal, str(exc))
            return

        move = legal[0]
        info = ""
        if reply[0] == "bestmove" and len(reply) >= 2 and reply[1].isdigit() and int(reply[1]) in legal:
            move = int(reply[1])
            fields = dict(zip(reply[2::2], reply[3::2]))
            info = (
                f"info depth {fields.get('depth', 0)} nodes {fields.get('nodes', 0)} "
                f"time {fields.get('time', 0)} nps {fields.get('nps', 0)} "
                f"score {fields.get('score', 0)} pv {pos.move_to_notation(move)}"
            )
        elif reply[0] == "terminal":
            # Their game ends as soon as any row is empty; ours when the side to
            # move has no move. Our referee rules: play the first legal move.
            # (Nothing is pushed into their history for it.)
            self.external_terminals += 1
            self.diag(EXTERNAL_TERMINAL_MARKER + " " + " ".join(reply[1:]))
            self.reply_move(pos, move)
            return
        else:
            reason = f"unexpected reply from the external engine: {' '.join(reply)}"
            self.error(reason)
            self.fallback(pos, legal, reason)
            return
        self.send(info)
        self.known.append(encode_position(pos.play(move)))  # `go` pushes the child
        self.reply_move(pos, move)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="TKP adapter for the external 9Qumalaqv2 engine (serve mode)")
    parser.add_argument("--engine", required=True, help="path to the togyzkumalaq-engine binary")
    parser.add_argument(
        "--engine-arg", action="append", default=[], help="extra argument placed before 'serve' (repeatable)"
    )
    parser.add_argument("--cwd", default=None, help="working directory of the engine (its engine/ directory)")
    parser.add_argument(
        "--margin-ms", type=int, default=DEFAULT_MARGIN_MS, help="milliseconds shaved off every budget"
    )
    args = parser.parse_args(argv)

    out = io.TextIOWrapper(sys.stdout.buffer, encoding="ascii", errors="replace", newline="\n")
    sys.stdout = sys.stderr  # stray prints stay off the protocol channel
    adapter = Adapter(out, args.engine, args.engine_arg, args.cwd, args.margin_ms)
    stdin = io.TextIOWrapper(sys.stdin.buffer, encoding="utf-8", errors="replace")
    for line in stdin:
        try:
            if not adapter.handle(line.strip()):
                break
        except Exception as exc:  # never die mid-session on a single command
            traceback.print_exc(file=sys.stderr)
            adapter.error(f"internal: {exc!r}")
            if line.split()[:1] == ["go"] and not adapter.go_responded:
                adapter.bestmove("none")
    adapter.summary()
    adapter.restart_external()
    return 0


if __name__ == "__main__":
    sys.exit(main())
