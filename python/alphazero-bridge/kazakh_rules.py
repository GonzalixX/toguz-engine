"""Pure-Python port of the tk-core rules for ``Ruleset::kazakh()``.

A literal translation of ``crates/tk-core/src/rules.rs``, ``position.rs`` and
``notation.rs`` (move notation and TK-FEN) restricted to the Kazakh rule set:
9 pits per side, 9 stones per pit, mandatory tuzdik that captures its three
stones on creation, no tuzdik on pit 9 nor mirroring the rival's tuzdik,
stones that land in a tuzdik go straight to its owner's kazan, atsyrau sweep
inside ``apply`` and game end in the ADR 0005 order (threshold, atsyrau,
board empty, ``max_plies``).

No third-party dependencies (no numpy, no torch): the test-suite validates it
against TKN games written by the Rust core, and the TKP bridge uses it as the
source of truth for legality, notation and (optionally) MCTS dynamics.

Layout (ADR 0003): ``pits`` holds both rows in sowing order, White's pits at
``0..8`` and Black's at ``9..17``. ``tuzdik[c]`` is ``0`` (none) or the
1-based index of colour ``c``'s tuzdik inside the **rival's** row. A move is
the 0-based source pit inside the mover's row.
"""

from __future__ import annotations

from dataclasses import dataclass

WHITE = 0
BLACK = 1

PITS_PER_SIDE = 9
INITIAL_STONES = 9
TOTAL_PITS = 2 * PITS_PER_SIDE
TOTAL_STONES = INITIAL_STONES * TOTAL_PITS  # 162
WIN_THRESHOLD = TOTAL_STONES // 2 + 1  # 82
TUZDIK_TARGET_COUNT = 3
MAX_PLIES = 500

INITIAL_TKFEN = "9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 - - w 1"


class NotationError(ValueError):
    """A TK-FEN string or a move text is malformed or illegal."""


def row_base(color: int) -> int:
    """First absolute pit of ``color``'s row."""
    return 0 if color == WHITE else PITS_PER_SIDE


def opponent(color: int) -> int:
    return 1 - color


@dataclass(frozen=True)
class Outcome:
    """Winner (``"white"``, ``"black"`` or ``"draw"``), ``(white, black)``
    score and termination token (``threshold``, ``atsyrau``, ``board-empty``,
    ``max-plies``), mirroring ``tk_core::Outcome``."""

    winner: str
    score: tuple[int, int]
    termination: str

    @staticmethod
    def from_score(score: tuple[int, int], termination: str) -> "Outcome":
        if score[0] > score[1]:
            winner = "white"
        elif score[1] > score[0]:
            winner = "black"
        else:
            winner = "draw"
        return Outcome(winner, score, termination)

    @property
    def margin(self) -> int:
        """Stone margin from White's point of view."""
        return self.score[0] - self.score[1]

    @property
    def result(self) -> str:
        """TKN result token."""
        return {"white": "1-0", "black": "0-1", "draw": "1/2-1/2"}[self.winner]


class Position:
    """A Kazakh togyzqumalaq position (see the module docstring for layout)."""

    __slots__ = ("pits", "kazan", "tuzdik", "side", "ply")

    def __init__(
        self,
        pits: list[int] | None = None,
        kazan: list[int] | None = None,
        tuzdik: list[int] | None = None,
        side: int = WHITE,
        ply: int = 0,
    ) -> None:
        self.pits = list(pits) if pits is not None else [INITIAL_STONES] * TOTAL_PITS
        self.kazan = list(kazan) if kazan is not None else [0, 0]
        self.tuzdik = list(tuzdik) if tuzdik is not None else [0, 0]
        self.side = side
        self.ply = ply
        if len(self.pits) != TOTAL_PITS:
            raise ValueError("pit list does not match the rule set")
        for t in self.tuzdik:
            if not 0 <= t <= PITS_PER_SIDE:
                raise ValueError("tuzdik out of range")
        if sum(self.pits) + self.kazan[0] + self.kazan[1] != TOTAL_STONES:
            raise ValueError("stone count does not conserve")

    # ------------------------------------------------------------ basics

    @classmethod
    def initial(cls) -> "Position":
        return cls()

    def copy(self) -> "Position":
        new = Position.__new__(Position)
        new.pits = self.pits[:]
        new.kazan = self.kazan[:]
        new.tuzdik = self.tuzdik[:]
        new.side = self.side
        new.ply = self.ply
        return new

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, Position):
            return NotImplemented
        return (
            self.pits == other.pits
            and self.kazan == other.kazan
            and self.tuzdik == other.tuzdik
            and self.side == other.side
            and self.ply == other.ply
        )

    def __hash__(self) -> int:
        return hash((tuple(self.pits), tuple(self.kazan), tuple(self.tuzdik), self.side, self.ply))

    def __repr__(self) -> str:
        return f"Position({self.to_tkfen()!r}, ply={self.ply})"

    @property
    def board(self) -> list[list[int]]:
        """The two rows as ``[white_row, black_row]`` (copies)."""
        return [self.pits[:PITS_PER_SIDE], self.pits[PITS_PER_SIDE:]]

    @property
    def kazans(self) -> list[int]:
        return self.kazan

    def tuzdik_index(self, owner: int) -> int | None:
        """Absolute pit of ``owner``'s tuzdik, if any."""
        k = self.tuzdik[owner]
        if k == 0:
            return None
        return row_base(opponent(owner)) + k - 1

    def tuzdik_owner_at(self, i: int) -> int | None:
        if self.tuzdik_index(WHITE) == i:
            return WHITE
        if self.tuzdik_index(BLACK) == i:
            return BLACK
        return None

    def conserves_stones(self) -> bool:
        return sum(self.pits) + self.kazan[0] + self.kazan[1] == TOTAL_STONES

    # -------------------------------------------------------- generation

    def legal_moves(self) -> list[int]:
        """Every legal move (0-based source pits of the side to move).

        The tuzdik is mandatory under the Kazakh rules, so there is never a
        declining twin (ADR 0006)."""
        base = row_base(self.side)
        forbidden = self.tuzdik_index(opponent(self.side))
        return [
            rel
            for rel in range(PITS_PER_SIDE)
            if self.pits[base + rel] != 0 and forbidden != base + rel
        ]

    def has_legal_move(self) -> bool:
        base = row_base(self.side)
        forbidden = self.tuzdik_index(opponent(self.side))
        for rel in range(PITS_PER_SIDE):
            if self.pits[base + rel] != 0 and forbidden != base + rel:
                return True
        return False

    # ------------------------------------------------------------ sowing

    def sow_preview(self, src_abs: int) -> tuple[int, int]:
        """Where the last stone of the sowing from ``src_abs`` lands, and how
        many stones that pit would then hold (``rules.rs::sow_preview``)."""
        ring = TOTAL_PITS
        n = self.pits[src_abs]
        assert n > 0, "sowing from an empty pit"
        start = (src_abs + 1) % ring if n == 1 else src_abs
        laps = n // ring
        rem = n % ring
        last = (start + (n - 1) % ring) % ring
        j_last = (n - 1) % ring
        added = laps + (1 if j_last < rem else 0)
        before = 0 if last == src_abs else self.pits[last]
        return last, before + added

    def tuzdik_created_by(self, last_abs: int, stones: int) -> bool:
        """Whether a last stone landing on ``last_abs`` and leaving ``stones``
        there creates a tuzdik for the side to move."""
        if stones != TUZDIK_TARGET_COUNT:
            return False
        if self.tuzdik_owner_at(last_abs) is not None:
            return False  # the stone went straight to a kazan
        mover = self.side
        if self.tuzdik[mover] != 0:
            return False  # at most one tuzdik per player, for the whole game
        rival = opponent(mover)
        rival_base = row_base(rival)
        p = PITS_PER_SIDE
        if last_abs < rival_base or last_abs >= rival_base + p:
            return False  # only rival pits can become a tuzdik
        index1 = last_abs - rival_base + 1
        if index1 == p:
            return False  # forbid_last_pit_tuzdik
        if self.tuzdik[rival] == index1:
            return False  # forbid_symmetric_tuzdik
        return True

    def apply(self, move: int) -> "Position":
        """Plays ``move`` in place (``rules.rs::make_move``) and returns
        ``self``. Raises ``ValueError`` if the move is not legal."""
        ring = TOTAL_PITS
        mover = self.side
        if not 0 <= move < PITS_PER_SIDE:
            raise ValueError(f"source pit outside the board: {move}")
        src_abs = row_base(mover) + move
        if self.pits[src_abs] == 0:
            raise ValueError("sowing from an empty pit")
        if self.tuzdik_index(opponent(mover)) == src_abs:
            raise ValueError("a tuzdik cannot be a source pit")

        pits = self.pits
        n = pits[src_abs]
        start = (src_abs + 1) % ring if n == 1 else src_abs
        pits[src_abs] = 0

        laps = n // ring
        rem = n % ring
        touched = ring if laps > 0 else rem
        white_tuzdik = self.tuzdik_index(WHITE)
        black_tuzdik = self.tuzdik_index(BLACK)
        white_gain = 0
        black_gain = 0
        for j in range(touched):
            idx = start + j - ring if start + j >= ring else start + j
            add = laps + (1 if j < rem else 0)
            # A tuzdik is never skipped: the stones land in it and go straight
            # to its owner's kazan.
            if white_tuzdik == idx:
                white_gain += add
            elif black_tuzdik == idx:
                black_gain += add
            else:
                pits[idx] += add
        self.kazan[WHITE] += white_gain
        self.kazan[BLACK] += black_gain

        # Capture or tuzdik creation, decided by the pit the last stone reached.
        last = (start + (n - 1) % ring) % ring
        rival = opponent(mover)
        rival_base = row_base(rival)
        in_rival_row = rival_base <= last < rival_base + PITS_PER_SIDE
        if in_rival_row and white_tuzdik != last and black_tuzdik != last:
            stones = pits[last]
            if self.tuzdik_created_by(last, stones):
                self.tuzdik[mover] = last - rival_base + 1
                # tuzdik_captures_on_creation
                pits[last] = 0
                self.kazan[mover] += stones
            elif stones >= 2 and stones % 2 == 0:
                # capture_leaves_one == false
                pits[last] = 0
                self.kazan[mover] += stones

        self.ply += 1
        self.side = rival

        # ADR 0005: the win threshold is checked before atsyrau.
        won = self.kazan[0] >= WIN_THRESHOLD or self.kazan[1] >= WIN_THRESHOLD
        if not won and not self.has_legal_move():
            self._sweep_board_into_kazans(mover)

        assert self.conserves_stones(), "stone conservation violated after a move"
        return self

    def play(self, move: int) -> "Position":
        """Returns a copy with ``move`` played."""
        return self.copy().apply(move)

    def _sweep_board_into_kazans(self, default: int) -> None:
        white_gain = 0
        black_gain = 0
        for idx in range(TOTAL_PITS):
            stones = self.pits[idx]
            if stones == 0:
                continue
            owner = self.tuzdik_owner_at(idx)
            if owner is None:
                owner = default
            if owner == WHITE:
                white_gain += stones
            else:
                black_gain += stones
            self.pits[idx] = 0
        self.kazan[WHITE] += white_gain
        self.kazan[BLACK] += black_gain

    def _split_board_stones(self, default) -> tuple[int, int]:
        white = 0
        black = 0
        for idx in range(TOTAL_PITS):
            stones = self.pits[idx]
            if stones == 0:
                continue
            owner = self.tuzdik_owner_at(idx)
            if owner is None:
                owner = default(idx)
            if owner == WHITE:
                white += stones
            else:
                black += stones
        return white, black

    # --------------------------------------------------------- game over

    def is_terminal(self) -> Outcome | None:
        """The outcome if the game is over, in the ADR 0005 order."""
        white = self.kazan[0]
        black = self.kazan[1]
        if white >= WIN_THRESHOLD or black >= WIN_THRESHOLD:
            return Outcome.from_score((white, black), "threshold")
        if white + black < TOTAL_STONES and not self.has_legal_move():
            rival = opponent(self.side)
            w_extra, b_extra = self._split_board_stones(lambda _idx: rival)
            return Outcome.from_score((white + w_extra, black + b_extra), "atsyrau")
        if white + black == TOTAL_STONES:
            return Outcome.from_score((white, black), "board-empty")
        if self.ply >= MAX_PLIES:
            w_extra, b_extra = self._split_board_stones(
                lambda idx: WHITE if idx < row_base(BLACK) else BLACK
            )
            return Outcome.from_score((white + w_extra, black + b_extra), "max-plies")
        return None

    # ---------------------------------------------------------- notation

    def move_to_notation(self, move: int) -> str:
        """Two-digit move notation (``Position::move_to_notation``)."""
        src_abs = row_base(self.side) + move
        last, stones = self.sow_preview(src_abs)
        destination = last % PITS_PER_SIDE + 1
        text = f"{move + 1}{destination}"
        if self.tuzdik_created_by(last, stones):
            text += "x"
        return text

    def parse_move(self, text: str) -> int:
        """Reads a move in two-digit notation (``Position::parse_move``).

        A missing ``x`` is tolerated because the tuzdik is mandatory; a
        spurious one is rejected."""
        trimmed = text.strip()
        suffix = trimmed.endswith(("x", "X"))
        digits = trimmed[:-1] if suffix else trimmed
        if len(digits) != 2 or not digits.isascii() or not digits.isdigit():
            raise NotationError("a move is two digits plus an optional 'x' suffix")
        source1 = int(digits[0])
        destination1 = int(digits[1])
        if not (1 <= source1 <= PITS_PER_SIDE and 1 <= destination1 <= PITS_PER_SIDE):
            raise NotationError("pit index out of range")
        source = source1 - 1
        src_abs = row_base(self.side) + source
        if self.pits[src_abs] == 0 or self.tuzdik_index(opponent(self.side)) == src_abs:
            raise NotationError("the source pit cannot be played")
        last, stones = self.sow_preview(src_abs)
        expected = last % PITS_PER_SIDE + 1
        if expected != destination1:
            raise NotationError(
                f"destination mismatch: expected {expected}, found {destination1}"
            )
        if suffix and not self.tuzdik_created_by(last, stones):
            raise NotationError("the 'x' suffix is written only when a tuzdik is created")
        return source

    # ----------------------------------------------------------- TK-FEN

    def to_tkfen(self) -> str:
        p = PITS_PER_SIDE

        def row(values: list[int]) -> str:
            return ",".join(str(v) for v in values)

        def tuz(k: int) -> str:
            return "-" if k == 0 else str(k)

        turn = "w" if self.side == WHITE else "b"
        return (
            f"{row(self.pits[:p])}/{row(self.pits[p:])} {self.kazan[0]} {self.kazan[1]} "
            f"{tuz(self.tuzdik[0])} {tuz(self.tuzdik[1])} {turn} {self.ply // 2 + 1}"
        )

    @classmethod
    def from_tkfen(cls, text: str) -> "Position":
        """Parses TK-FEN with the validation of ``Position::from_tkfen``."""
        fields = text.split()
        if len(fields) != 7:
            raise NotationError(f"TK-FEN needs 7 fields, found {len(fields)}")
        if "/" not in fields[0]:
            raise NotationError("missing row separator '/'")
        white_text, black_text = fields[0].split("/", 1)
        white = _parse_row(white_text, "white")
        black = _parse_row(black_text, "black")
        kazan_white = _parse_uint(fields[1], "kazan (white)")
        kazan_black = _parse_uint(fields[2], "kazan (black)")
        total = sum(white) + sum(black) + kazan_white + kazan_black
        if total != TOTAL_STONES:
            raise NotationError(f"stone count mismatch: expected {TOTAL_STONES}, found {total}")
        tuzdik_white = _parse_tuzdik(fields[3])
        tuzdik_black = _parse_tuzdik(fields[4])
        if tuzdik_white == PITS_PER_SIDE or tuzdik_black == PITS_PER_SIDE:
            raise NotationError("a tuzdik cannot sit on the last pit")
        if tuzdik_white != 0 and tuzdik_black != 0 and tuzdik_white == tuzdik_black:
            raise NotationError("symmetric tuzdiks are forbidden")
        if tuzdik_white != 0 and black[tuzdik_white - 1] != 0:
            raise NotationError("a tuzdik pit must be empty")
        if tuzdik_black != 0 and white[tuzdik_black - 1] != 0:
            raise NotationError("a tuzdik pit must be empty")
        if fields[5] == "w":
            side = WHITE
        elif fields[5] == "b":
            side = BLACK
        else:
            raise NotationError(f"invalid turn {fields[5]!r}")
        try:
            move_number = int(fields[6])
        except ValueError:
            raise NotationError(f"invalid move number {fields[6]!r}") from None
        if move_number <= 0 or not fields[6].isdigit():
            raise NotationError(f"invalid move number {fields[6]!r}")
        ply = 2 * (move_number - 1) + (1 if side == BLACK else 0)
        return cls(white + black, [kazan_white, kazan_black], [tuzdik_white, tuzdik_black], side, ply)


def _parse_uint(text: str, field: str) -> int:
    if not text.isascii() or not text.isdigit():
        raise NotationError(f"invalid number in {field}: {text!r}")
    value = int(text)
    if value > 255:
        raise NotationError(f"invalid number in {field}: {text!r}")
    return value


def _parse_row(text: str, row: str) -> list[int]:
    parts = text.split(",")
    if len(parts) != PITS_PER_SIDE:
        raise NotationError(f"{row} row needs {PITS_PER_SIDE} pits, found {len(parts)}")
    return [_parse_uint(part, f"{row} row") for part in parts]


def _parse_tuzdik(text: str) -> int:
    if text == "-":
        return 0
    if not text.isascii() or not text.isdigit():
        raise NotationError(f"tuzdik index out of range: {text!r}")
    index = int(text)
    if index == 0 or index > PITS_PER_SIDE:
        raise NotationError(f"tuzdik index out of range: {text!r}")
    return index


def from_tkfen(text: str) -> Position:
    return Position.from_tkfen(text)


def to_tkfen(pos: Position) -> str:
    return pos.to_tkfen()
