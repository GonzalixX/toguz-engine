"""Pure protocol and game logic for the PlayOK bot (no browser, no network).

PlayOK has no API: its page talks JSON frames ``{"i": [ints], "s": [strings]}``
over a WebSocket. This module decodes those frames and tracks one table; the
Playwright layer in ``playok_bot.py`` only feeds frames in and sends frames out.
Protocol facts were observed live on 2026-10-16 (client ``tg.js?264``).
"""

from __future__ import annotations

import json
import logging
import re
import sys
import time
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path

_PSBOT = Path(__file__).resolve().parents[1] / "playstrategy-bot"
if str(_PSBOT) not in sys.path:
    sys.path.insert(0, str(_PSBOT))

from tkn_out import game_to_tkn  # noqa: E402,F401  (shared TKN writer)
from tkrules import NotationError, Position  # noqa: E402  (path set up above)

log = logging.getLogger("playok")

# Table events (``i[1]`` = table number).
OP_LOGIN_ACK = 18
OP_TABLE_INFO = 73
OP_TABLE_BROADCAST = 70
OP_CLOCKS = 90
OP_HISTORY = 91
OP_MOVE = 92
OP_CHAT = 81
OP_GAME_ID = 95

MAX_THINK_DS = 32767
# After a move or a history, the server's ``90`` with the fresh clocks follows within
# milliseconds: a request waits this long for it before using older clocks.
CLOCK_GRACE_S = 0.3


class ProtocolError(ValueError):
    """A frame or a move does not match what the rules or the protocol allow."""


# ------------------------------------------------------------------ frames


@dataclass(frozen=True)
class Frame:
    """One decoded frame: integer list and (possibly empty) string list."""

    i: list[int]
    s: list[str]

    @property
    def op(self) -> int:
        """The opcode, ``i[0]`` (``-1`` for an empty frame)."""
        return self.i[0] if self.i else -1

    @property
    def table(self) -> int | None:
        """The table number, ``i[1]``, when the frame has one."""
        return self.i[1] if len(self.i) > 1 else None


def decode_frame(text: str) -> Frame | None:
    """Decodes a JSON text frame; ``None`` when it is not a PlayOK frame."""
    try:
        obj = json.loads(text)
    except (ValueError, TypeError):
        return None
    if not isinstance(obj, dict) or not isinstance(obj.get("i"), list):
        return None
    ints = obj["i"]
    if not all(isinstance(v, int) and not isinstance(v, bool) for v in ints):
        return None
    strings = obj.get("s", [])
    if not isinstance(strings, list):
        return None
    return Frame(list(ints), [str(v) for v in strings])


def encode_move_frame(table: int, hole: int, think_ds: int) -> str:
    """The frame the page itself sends for a move: ``[92, K, 1, hole, ds]``."""
    ds = max(0, min(MAX_THINK_DS, int(think_ds)))
    return json.dumps({"i": [OP_MOVE, table, 1, hole, ds]}, separators=(",", ":"))


# ------------------------------------------------------------ time control

_TC = re.compile(
    r"(?:(\d+)h)?(?:(\d+)m)?(?:(\d+)s)?(?:\+(?:(\d+)m)?(?:(\d+)s?)?)?"
)


def parse_time_control(text: str) -> tuple[int, int]:
    """``"10m+2s"`` -> ``(base_ms, increment_ms)``. ``"3m"``, ``"30s"``,
    ``"1h"``, ``"5m+3s"`` and bare ``"10+2"`` (minutes + seconds) are accepted."""
    t = re.sub(r"\s+", "", text.lower())
    m = re.fullmatch(r"(\d+)(?:\+(\d+))?", t)
    if m:
        return int(m.group(1)) * 60_000, int(m.group(2) or 0) * 1000
    m = _TC.fullmatch(t)
    if not t or m is None:
        raise ProtocolError(f"unparsable time control {text!r}")
    h, mi, s, im, isec = (int(g) if g else 0 for g in m.groups())
    base = ((h * 60 + mi) * 60 + s) * 1000
    inc = (im * 60 + isec) * 1000
    if base == 0:
        raise ProtocolError(f"unparsable time control {text!r}")
    return base, inc


# ---------------------------------------------------------------- notation

_PAREN = re.compile(r"\(([^)]*)\)")


def strip_move(text: str) -> str:
    """Removes the capture annotation (``"76(10)"`` -> ``"76"``) and
    normalises the tuzdik marker PlayOK writes as ``X`` to our lowercase
    ``x`` (``"44X"`` -> ``"44x"``)."""
    return _PAREN.sub("", text).strip().replace("X", "x")


def kazan_annotation(text: str) -> int | None:
    """The ``(n)`` of ``"94(36)"``: the mover's kazan total after the move."""
    m = _PAREN.search(text)
    return int(m.group(1)) if m and m.group(1).isdigit() else None


def seat_of_ply(ply: int, white_seat: int) -> int:
    """Seat that makes the move number ``ply`` (0-based). Colours alternate
    between games at a table, so White's seat is per game (``white_seat``)."""
    return white_seat ^ (ply % 2)


def server_index(seat: int, pit: int) -> int:
    """Board index in incoming ``92``/``91`` frames: seat 0 -> pit-1 (0..8),
    seat 1 -> pit+9 (10..18)."""
    return pit - 1 if seat == 0 else pit + 9


def legal_mask(holes: list[int]) -> int:
    """Bitset of holes (bit h = hole h)."""
    mask = 0
    for h in holes:
        mask |= 1 << h
    return mask


def engine_move_to_hole(move: str) -> int:
    """``"76"`` / ``"36x"`` -> outgoing hole index 0-8 (first digit - 1)."""
    digits = move.strip().rstrip("xX")
    if len(digits) != 2 or not digits.isdigit() or not 1 <= int(digits[0]) <= 9:
        raise ProtocolError(f"bad engine move {move!r}")
    return int(digits[0]) - 1


def check_against_mask(hole: int, mask: int | None) -> bool:
    """Whether ``hole`` is allowed by the server's mask (``None`` = no mask)."""
    return mask is None or bool(mask >> hole & 1)


def replay(moves: list[str]) -> tuple[Position, list[str]]:
    """Replays server moves with our rules. Returns the final position and the
    canonical TKN moves (``x`` exactly where tk-core writes it). Raises
    ``ProtocolError`` on any move our rules do not accept."""
    pos = Position.initial()
    out: list[str] = []
    for n, raw in enumerate(moves, 1):
        text = strip_move(raw)
        try:
            idx = pos.parse_move(text)
            out.append(pos.move_to_notation(idx))
            pos = pos.play(idx)
        except NotationError as exc:
            raise ProtocolError(f"ply {n}: {raw!r} rejected by our rules: {exc}") from exc
    return pos, out


def parse_opening(text: str) -> list[str]:
    """Reads an opening line agreed with the opponent: the moves of both sides
    from the initial position, in order, separated by spaces or commas. Each
    move is either a pit number 1-9 of the side to move (``"6 9 5"``) or
    two-digit notation (``"65 98 55"``). Returns the canonical TKN moves;
    raises ``ProtocolError`` on an empty line or any move our rules reject."""
    pos = Position.initial()
    out: list[str] = []
    for n, tok in enumerate((t for t in re.split(r"[\s,]+", text.strip()) if t), 1):
        try:
            if len(tok) == 1 and tok in "123456789":
                idx = int(tok) - 1
                if idx not in pos.legal_moves():
                    raise NotationError(f"pit {tok} cannot be played")
            else:
                idx = pos.parse_move(tok)
        except NotationError as exc:
            raise ProtocolError(f"opening move {n} {tok!r} rejected by our rules: {exc}") from exc
        if pos.is_terminal() is not None:
            raise ProtocolError(f"opening move {n} {tok!r}: the game is already over")
        out.append(pos.move_to_notation(idx))
        pos = pos.play(idx)
    if not out:
        raise ProtocolError("empty opening line")
    return out


def opening_move(opening: list[str], moves: tuple[str, ...] | list[str]) -> str | None:
    """The agreed move for the ply after ``moves`` while the game still follows
    ``opening`` (canonical TKN, from :func:`parse_opening`); ``None`` once the
    line is exhausted or either side left it."""
    if len(moves) >= len(opening):
        return None
    try:
        _, played = replay(list(moves))
    except ProtocolError:
        return None
    return opening[len(played)] if played == opening[: len(played)] else None


# ----------------------------------------------------------------- tracker


@dataclass
class Clocks:
    """Latest ``90`` frame: side to move, kazans and clocks in seconds. A
    player's clock is updated when that player moves (not live)."""

    turn: int
    kazan: tuple[int, int]
    seconds: tuple[int, int]
    mask: int | None = None


def decode_clocks(frame: Frame) -> Clocks:
    """Decodes a ``90`` frame: ``i[3]`` = side to move after the update, the
    last four ints = (kazan0, clock0, kazan1, clock1). The legal-hole mask
    (``5, mask`` pair) is a best-effort cross-check only."""
    i = frame.i
    if frame.op != OP_CLOCKS or len(i) < 8:
        raise ProtocolError(f"not a clocks frame: {i}")
    k0, c0, k1, c1 = i[-4:]
    mask = None
    middle = i[4:-4]
    for p in range(len(middle) - 1):
        if middle[p] == 5 and 0 < middle[p + 1] < 512:
            mask = middle[p + 1]
            break
    return Clocks(turn=i[3], kazan=(k0, k1), seconds=(c0, c1), mask=mask)


@dataclass(frozen=True)
class MoveRequest:
    """Everything needed to ask the engine for the move of one ply."""

    table: int
    ply: int
    moves: tuple[str, ...]
    wtime_ms: int
    btime_ms: int
    winc_ms: int
    binc_ms: int
    mask: int | None
    turn_started: float = 0.0  # monotonic arrival of the frame that began this ply


@dataclass
class TableState:
    """What we know about one table."""

    time_control: str | None = None
    tc: tuple[int, int] = (600_000, 0)  # (base_ms, increment_ms), parsed on op 73
    nicks: tuple[str, str] | None = None
    moves: list[str] = field(default_factory=list)
    clocks: Clocks | None = None
    clocks_after_ply: int = -1  # len(moves) when the last 90 arrived
    finished: bool = False
    started: bool = False  # a 90 with a side to move was seen (the game began)
    white_seat: int | None = None  # seat holding White in the current game
    game_id: str | None = None  # PlayOK archive id (op 95), e.g. "tg0000002"
    final_kazans: tuple[int, int] | None = None  # by seat, from the closing 90
    history_seen: bool = False  # a 91 arrived for the current game
    # Whether the current game at this table is OURS: we were seated when we saw it
    # begin (a 90 with a side to move and no moves) or when its history/first move
    # arrived. ``None`` until a game is seen; ``False`` for a *foreign* game: the
    # previous game's history and closing state PlayOK sends when we enter a table
    # (incident 2026-10-17). A foreign game is never counted, written or acted on.
    ours: bool | None = None


class GameTracker:
    """Tracks the table where ``nick`` sits (or ``spectate``) from frames."""

    def __init__(self, nick: str, *, spectate: int | None = None, latency_ms: int = 300) -> None:
        self.nick = nick
        self.spectate = spectate
        # PlayOK shows whole seconds: half a second more on top of the latency.
        self.latency_ms = latency_ms + 500
        self.tables: dict[int, TableState] = {}
        self.table: int | None = spectate
        self.seat: int | None = None
        self.halted: str | None = None  # set on a consistency failure
        self.requested_ply: int = -1  # never ask twice for a ply
        self.sent_ply: int = -1  # never send twice for a ply
        self.alerts: list[str] = []
        self.result_hint: str | None = None
        self.ply_time: float | None = None  # arrival of the frame that began the current ply
        # Called (no arguments) just before a rematch clears the table, so the
        # finished game can be written first.
        self.on_reset: Callable[[], None] | None = None

    def _state(self, table: int) -> TableState:
        return self.tables.setdefault(table, TableState())

    @property
    def state(self) -> TableState | None:
        """State of the tracked table, if one was selected."""
        return None if self.table is None else self.tables.get(self.table)

    def _seated_at(self, k: int) -> bool:
        """Whether a game state arriving now at table ``k`` is ours: we sit at ``k``
        (the tracker's table with a seat), or we are only spectating (every game is
        then the one observed)."""
        return self.spectate is not None or (k == self.table and self.seat is not None)

    @staticmethod
    def in_progress(st: TableState | None) -> bool:
        """Whether ``st`` is a game of ours that has started and not finished. Leaving
        the table is never allowed while this holds."""
        return st is not None and st.ours is True and not st.finished and (st.started or bool(st.moves))

    def own_game_in_progress(self) -> bool:
        """:meth:`in_progress` for the tracked table."""
        return self.in_progress(self.state)

    def halt(self, reason: str) -> None:
        """Stops all sending for good and records the alert."""
        if self.halted is None:
            self.halted = reason
            self.alerts.append(reason)
            log.error("HALT: %s", reason)

    # -- frame intake

    def on_frame(self, frame: Frame, now: float | None = None) -> list[str]:
        """Feeds one incoming frame (``now``: its monotonic arrival time).
        Returns human-readable events (for logs)."""
        events: list[str] = []
        now = time.monotonic() if now is None else now
        k = frame.table
        if frame.op == OP_LOGIN_ACK and frame.s and not self.nick:
            # The server's login acknowledgement names our own nick (a guest's is assigned here).
            self.nick = frame.s[0]
            events.append(f"logged in as {self.nick}")
        if frame.op in (OP_TABLE_INFO, OP_TABLE_BROADCAST) and k is not None and len(frame.s) >= 3:
            st = self._state(k)
            st.time_control = frame.s[0]
            if frame.s[0]:  # lobby broadcasts may carry an empty time control
                try:
                    st.tc = parse_time_control(frame.s[0])
                except ProtocolError as exc:
                    st.tc = (st.tc[0], 0)
                    self.alerts.append(f"table {k}: {exc}; using no increment")
            st.nicks = (frame.s[1], frame.s[2])
            lowered = [n.lower() for n in st.nicks]
            if self.spectate is None and self.nick and self.nick.lower() in lowered:
                seat = lowered.index(self.nick.lower())
                cur = self.state
                # A broadcast (70) is often the only confirmation of our own seat;
                # any switch is refused while a game is in progress.
                if k != self.table and cur is not None and cur.ours is True and cur.moves and not cur.finished:
                    self.alerts.append(f"refusing to switch to table {k}: game at table {self.table} is not finished")
                elif k != self.table:
                    if self.table is not None and self.on_reset is not None:
                        self.on_reset()  # write the game we are leaving
                    self.table = k
                    self.requested_ply = -1
                    self.sent_ply = -1
                    self.result_hint = None
                    self.ply_time = None
                    events.append(f"seated at table {k} seat {seat} tc={st.time_control}")
                    self.seat = seat
                elif seat != self.seat:
                    events.append(f"seat changed at table {k}: {self.seat} -> {seat}")
                    self.seat = seat
            elif (self.spectate is None and self.nick and k == self.table and self.seat is not None
                    and not self.in_progress(self.state)):
                # We stood up (or left): the seat is no longer ours, so what the table
                # sends next (e.g. the previous game's history) is foreign.
                events.append(f"no longer seated at table {k}")
                self.seat = None
        elif frame.op == OP_HISTORY and k is not None:
            st = self._state(k)
            raw = list(frame.s)
            indices = list(frame.i[2:])
            white_seat: int | None = 0
            placeholder = bool(raw) and raw[0].strip() == "-"
            if placeholder:
                # Seat 1 is White: the seat-0 slot of the first move is a
                # placeholder ("-" / -1).
                white_seat = 1
                raw = raw[1:]
                indices = indices[1:] if indices and indices[0] == -1 else indices
            moves = [strip_move(m) for m in raw]
            if st.moves and len(moves) < len(st.moves):
                events.append(self._reset_table(k, f"rematch at table {k} (history {len(moves)} < {len(st.moves)} moves)"))
            if not raw and not placeholder:
                white_seat = None  # nobody has moved: wait for the 90
            same_game = moves == st.moves
            st.moves = moves
            if st.ours is None and moves:
                st.ours = self._seated_at(k)
                if not st.ours:
                    events.append(f"foreign game history at table {k} ({len(moves)} moves): not ours, ignored")
            st.history_seen = True
            st.white_seat = white_seat
            st.finished = st.finished and same_game  # a resync keeps "over"
            if k == self.table:
                self.requested_ply = -1
                self.sent_ply = -1
            if k == self.table:
                self.ply_time = now
            events.append(f"history table {k}: {len(st.moves)} moves, white seat {white_seat}")
            self._verify_indices(k, indices, st.moves)
            self._verify(k)
        elif frame.op == OP_MOVE and k is not None and k == self.table and frame.s:
            st = self._state(k)
            raw = frame.s[0]
            move = strip_move(raw)
            ply = len(st.moves)
            if st.ours is None:
                st.ours = self._seated_at(k)
            if st.white_seat is None and ply == 0 and len(frame.i) > 2:
                # First move of a game with no 90 yet: seat 0 indices are 0..8.
                st.white_seat = 0 if frame.i[2] <= 8 else 1
            if st.white_seat is not None and len(frame.i) > 2 and len(move) >= 2 and move[0].isdigit():
                want = server_index(seat_of_ply(ply, st.white_seat), int(move[0]))
                if frame.i[2] != want:
                    self.halt(f"table {k} ply {ply}: index {frame.i[2]} != {want} for {raw!r}")
            st.moves.append(move)
            self.ply_time = now
            events.append(f"move {len(st.moves)}: {raw}")
            self._verify(k)
            self._check_kazan(raw, st.moves)
        elif frame.op == OP_CLOCKS and k is not None:
            try:
                st = self._state(k)
                clocks = decode_clocks(frame)
                # Live 2026-10-16: a table with no game yet also sends 90s with no side
                # to move; only a game with moves can be over. The game starts with a
                # 90 whose side to move is 0/1, still with no moves.
                over = clocks.turn == -1 and (bool(st.moves) or st.started)
                if (clocks.turn != -1 and st.moves and clocks.kazan == (0, 0)
                        and (st.finished or self._terminal(st.moves))):
                    events.append(self._reset_table(k, f"fresh game at table {k} (90 after a finished game)"))
                elif clocks.turn != -1 and not st.moves and st.finished:
                    events.append(self._reset_table(k, f"game starts at table {k}"))
                if clocks.turn != -1 and not st.moves and (st.ours is None or not st.started):
                    st.ours = self._seated_at(k)  # the start of a game, seen while seated or not
                if clocks.turn != -1:
                    st.started = True
                st.clocks = clocks
                st.clocks_after_ply = len(st.moves)
                if over:
                    events.append(self._game_over(k, st, clocks))
                elif not st.moves and k == self.table and self.ply_time is None:
                    self.ply_time = now
                if over:
                    pass
                elif not st.moves and clocks.turn in (0, 1):
                    st.white_seat = clocks.turn  # nobody has moved: side to move is White
            except ProtocolError as exc:
                events.append(str(exc))
        elif frame.op == OP_GAME_ID and k is not None and frame.s:
            st = self._state(k)
            # PlayOK also names the *previous* game when we enter a table: only the id
            # that follows the closing 90 belongs to this game.
            if st.finished:
                st.game_id = frame.s[0]
                events.append(f"game id table {k}: {frame.s[0]}")
            else:
                events.append(f"ignored game id {frame.s[0]} at table {k} (game not closed)")
        elif frame.op == OP_CHAT:
            text = " ".join(frame.s)
            if re.search(r"won|wins|draw|resign|time|abandon", text, re.I):
                events.append(f"result-like text: {text!r}")
                self._note_result(text, k)
        return events

    def _game_over(self, k: int, st: "TableState", clocks: Clocks) -> str:
        """A 90 with no side to move closes the game; its final kazans are
        cross-checked (warning only) with our replay's score."""
        st.finished = True
        st.final_kazans = clocks.kazan
        if st.ours is not True:
            return f"closing state of a foreign game at table {k} (not ours): ignored"
        text = f"game over at table {k}: kazans {clocks.kazan}"
        if k == self.table and st.white_seat is not None:
            try:
                pos, _ = replay(st.moves)
            except ProtocolError:
                return text
            outcome = pos.is_terminal()
            if outcome is not None:
                ours = outcome.score if st.white_seat == 0 else outcome.score[::-1]
                if tuple(ours) != tuple(clocks.kazan):
                    self.alerts.append(f"final kazans {clocks.kazan} != our score {tuple(ours)}")
                    log.warning("final kazans %s != our score %s", clocks.kazan, ours)
        return text

    @staticmethod
    def _terminal(moves: list[str]) -> bool:
        try:
            pos, _ = replay(moves)
        except ProtocolError:
            return False
        return pos.is_terminal() is not None

    def _reset_table(self, k: int, why: str) -> str:
        """Starts a new game at table ``k``: writes the finished game first
        (through ``on_reset``), then clears moves, white seat, guards, result."""
        if k == self.table:
            if self.on_reset is not None:
                self.on_reset()
            self.requested_ply = -1
            self.sent_ply = -1
            self.result_hint = None
            self.halted = None
        st = self._state(k)
        st.moves = []
        st.white_seat = None
        st.clocks = None
        st.clocks_after_ply = -1
        st.finished = False
        st.started = False
        st.game_id = None
        st.final_kazans = None
        st.history_seen = False
        st.ours = None
        if k == self.table:
            self.ply_time = None
        return why

    def _verify_indices(self, k: int, indices: list[int], moves: list[str]) -> None:
        """Cross-checks the per-move indices of ``91`` when present."""
        st = self._state(k)
        if k != self.table or st.white_seat is None or len(indices) != len(moves):
            return
        for ply, (idx, mv) in enumerate(zip(indices, moves)):
            if mv[:1].isdigit() and idx != server_index(seat_of_ply(ply, st.white_seat), int(mv[0])):
                self.halt(f"table {k} history ply {ply}: index {idx} != notation {mv!r}")
                return

    def _verify(self, k: int) -> None:
        if k != self.table or self.halted:
            return
        try:
            replay(self._state(k).moves)
        except ProtocolError as exc:
            self.halt(f"table {k}: {exc}")

    def _check_kazan(self, raw: str, moves: list[str]) -> None:
        """Warns (does not halt) when the ``(n)`` kazan total disagrees."""
        want = kazan_annotation(raw)
        if want is None or self.halted:
            return
        try:
            pos, _ = replay(moves)
        except ProtocolError:
            return
        mover = (len(moves) - 1) % 2  # our colour index (White first)
        if pos.kazans[mover] != want:
            self.alerts.append(f"kazan annotation {raw!r}: ours {pos.kazans[mover]}")
            log.warning("kazan annotation mismatch %r (ours %s)", raw, pos.kazans[mover])

    def _note_result(self, text: str, k: int | None) -> None:
        st = self.state
        if st is None or st.nicks is None or (k is not None and k != self.table):
            return
        low = text.lower()
        # Server notices ("+ ...") name the losing seat and arrive just BEFORE the closing
        # 90: "+ player #2 resigns", "+ #2 exceeded time for game" (#1 = seat 0).
        notice = re.match(r"\+ (?:player )?#([12]) (resigns|exceeded time)", low)
        if notice and st.white_seat is not None:
            loser = int(notice.group(1)) - 1
            self.result_hint = "0-1" if loser == st.white_seat else "1-0"
            return
        if not st.finished or "?" in text:
            return  # a draw offer or any chat during play is not a result
        if "draw" in low:
            self.result_hint = "1/2-1/2"
            return
        if st.white_seat is None:
            return
        for seat, nick in enumerate(st.nicks):
            if nick.lower() in low and re.search(r"\b(won|wins)\b", low):
                self.result_hint = "1-0" if seat == st.white_seat else "0-1"

    # -- turn logic

    def game_over(self) -> bool:
        """Whether our replay says the game is terminal."""
        st = self.state
        if st is None or self.halted:
            return False
        try:
            pos, _ = replay(st.moves)
        except ProtocolError:
            return False
        return pos.is_terminal() is not None

    def awaiting_sync(self, now: float | None = None) -> bool:
        """Whether a request should wait a moment for the frames that complete the
        picture of the current turn: the history (``91``, which may come after the
        first ``90`` of a mid-game join) and the ``90`` with this turn's clocks (it
        follows a ``92``/``91``). Gives up after ``CLOCK_GRACE_S`` so a missing frame
        never costs more than that, except for a game seen in progress with no history
        yet (clocks below the base time), where the 91 is waited for without limit."""
        st = self.state
        if st is None:
            return False
        if (
            not st.history_seen
            and not st.moves
            and st.clocks is not None
            and st.clocks.turn != -1
            and min(st.clocks.seconds) < st.tc[0] // 1000
        ):
            return True  # a game already in progress (clocks below the base time): its 91 is coming
        if self.ply_time is None:
            return False
        now = time.monotonic() if now is None else now
        if now - self.ply_time >= CLOCK_GRACE_S:
            return False
        return not (st.history_seen and st.clocks_after_ply == len(st.moves))

    def next_request(self) -> MoveRequest | None:
        """The engine request for our turn, once per ply; else ``None``."""
        if self.seat is None or self.spectate is not None:
            return None
        return self._request(require_seat=True)

    def would_play(self) -> MoveRequest | None:
        """Like :meth:`next_request` for whoever is to move (spectating and
        calibration). Once per ply."""
        return self._request(require_seat=False)

    def _request(self, *, require_seat: bool) -> MoveRequest | None:
        st = self.state
        if self.halted or st is None:
            return None
        ply = len(st.moves)
        if st.ours is not True or st.finished or ply <= self.requested_ply or self.game_over():
            return None  # a foreign game is never played
        if st.white_seat is None:
            return None  # colours unknown: never request nor send
        side = seat_of_ply(ply, st.white_seat)
        if require_seat and side != self.seat:
            return None
        # A 90 that arrived after the last move must agree about the turn.
        if st.clocks is not None and st.clocks_after_ply == ply and st.clocks.turn != side:
            self.halt(f"turn mismatch at ply {ply}: parity says seat {side}, 90 says {st.clocks.turn}")
            return None
        base, inc = st.tc
        secs = st.clocks.seconds if st.clocks is not None else (base // 1000, base // 1000)
        mask = st.clocks.mask if st.clocks is not None and st.clocks_after_ply == ply else None
        # wtime/btime are colours: map the seat clocks through white_seat.
        times = [secs[st.white_seat] * 1000, secs[1 - st.white_seat] * 1000]
        times[ply % 2] = max(1, times[ply % 2] - self.latency_ms)
        self.requested_ply = ply
        return MoveRequest(
            table=self.table if self.table is not None else -1,
            ply=ply,
            moves=tuple(st.moves),
            wtime_ms=times[0],
            btime_ms=times[1],
            winc_ms=inc,
            binc_ms=inc,
            mask=mask,
            turn_started=self.ply_time if self.ply_time is not None else time.monotonic(),
        )

    def approve_send(self, req: MoveRequest, engine_move: str) -> int | None:
        """Final gate before sending: returns the outgoing hole, or ``None``
        (and an alert) when anything is off. One send per ply."""
        st = self.state
        if self.halted or st is None:
            return None
        if st.ours is not True or st.finished or tuple(st.moves) != req.moves or len(st.moves) != req.ply:
            self.alerts.append(f"stale move for ply {req.ply} (now {len(st.moves)}); dropped")
            return None
        if st.white_seat is None or seat_of_ply(req.ply, st.white_seat) != self.seat:
            self.alerts.append(f"ply {req.ply} is not our seat's turn; dropped")
            return None
        if req.ply <= self.sent_ply:
            self.alerts.append(f"duplicate send for ply {req.ply} blocked")
            return None
        try:
            hole = engine_move_to_hole(engine_move)
            pos, _ = replay(list(req.moves))
            pos.parse_move(engine_move)  # legal in our rules
        except (ProtocolError, NotationError) as exc:
            self.halt(f"engine move {engine_move!r} rejected: {exc}")
            return None
        mask = req.mask
        if st.clocks is not None and st.clocks_after_ply == req.ply:
            mask = st.clocks.mask
        if not check_against_mask(hole, mask):
            self.halt(f"engine move {engine_move!r} (hole {hole}) not in server mask {mask:#b}")
            return None
        self.sent_ply = req.ply
        return hole


SITE = "https://www.playok.com/en/togyzkumalak/"


def render_tkn(table: int, st: TableState, result_hint: str | None, date: "object | None" = None) -> str:
    """The table's game as TKN. Raises ``ProtocolError`` if our rules do not
    accept the moves. A rules-terminal game takes tk-core's result; otherwise
    the result hint (known once PlayOK closed the game) with Termination
    ``playok``, or ``*`` (``playok`` only if PlayOK closed it)."""
    final, tkn = replay(st.moves)
    nicks = st.nicks or ("?", "?")
    ws = st.white_seat or 0
    headers = {"Site": SITE}
    if st.game_id:
        headers["PlayOKGame"] = st.game_id
    if result_hint:
        adjudication: tuple[str, str | None] = (result_hint, "playok")
    else:
        adjudication = ("*", "playok" if st.finished else None)
    return game_to_tkn(
        event=f"PlayOK {table}", white=nicks[ws], black=nicks[1 - ws], tkn_moves=tkn, final=final,
        adjudication=adjudication, time_control=st.time_control or "?", date=date, headers=headers,
    )
