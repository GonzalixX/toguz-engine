"""Move and player mapping between PlayStrategy's Togyzqumalaq and tk-core.

PlayStrategy (``Mind-Sports-Games/strategygames``,
``togyzkumalak/format/Uci.scala``) writes a move as ``orig + dest`` squares
of a 9x2 board with files ``a..i`` and ranks ``1..2``. Rank 1 is P1's row,
pit 1 at ``a1`` and pit 9 at ``i1``. Rank 2 is P2's row **backwards**: pit 1
at ``i2`` and pit 9 at ``a2``, so the sowing order runs ``a1..i1`` and then
``i2..a2`` — exactly tk-core's absolute pit order ``0..17`` (ADR 0003).

``dest`` is the pit where the **last** stone lands
(``variant/Variant.scala::destFromOrig``): ``(idx + 1) mod 18`` when the
origin held a single stone, ``(idx + count - 1) mod 18`` otherwise. That is
the same arithmetic as ``rules.rs::sow_preview``, so the destination is a
function of the position, not of the move string: translating tk-core's
two-digit notation into a PlayStrategy move needs the current position, and
translating back validates it against the real sowing.

P1 (moves first, ``playerIndex == "p1"``) is tk-core's White; P2 is Black.
"""

from __future__ import annotations

from collections.abc import Iterable

from tkrules import BLACK, PITS_PER_SIDE, TOTAL_PITS, WHITE, NotationError, Position, row_base

FILES = "abcdefghi"

PLAYER_INDEX = {"p1": WHITE, "p2": BLACK, "white": WHITE, "black": BLACK}
"""PlayStrategy player keys (current ``p1``/``p2``, legacy ``white``/``black``)
mapped to tk-core colours."""

VARIANT_KEY = "togyzkumalak"
"""PlayStrategy's variant key for the 9x2 Kazakh game (``Ruleset::kazakh``)."""


def square(abs_idx: int) -> str:
    """PlayStrategy square of tk-core absolute pit ``abs_idx`` (``0..17``)."""
    if 0 <= abs_idx < PITS_PER_SIDE:
        return FILES[abs_idx] + "1"
    if PITS_PER_SIDE <= abs_idx < TOTAL_PITS:
        return FILES[TOTAL_PITS - 1 - abs_idx] + "2"
    raise ValueError(f"absolute pit outside the board: {abs_idx}")


def abs_index(sq: str) -> int:
    """tk-core absolute pit of PlayStrategy square ``sq`` (``a1``..``i2``)."""
    if len(sq) != 2 or sq[0] not in FILES or sq[1] not in "12":
        raise NotationError(f"not a togyzkumalak square: {sq!r}")
    file = FILES.index(sq[0])
    return file if sq[1] == "1" else TOTAL_PITS - 1 - file


def split_ps_move(text: str) -> tuple[int, int]:
    """``(orig, dest)`` absolute pits of a PlayStrategy move such as ``e1f2``."""
    move = text.strip()
    if len(move) != 4:
        raise NotationError(f"a PlayStrategy move is two squares: {text!r}")
    return abs_index(move[:2]), abs_index(move[2:])


def ps_to_move(pos: Position, text: str) -> int:
    """The 0-based source pit (tk-core ``Move``) of PlayStrategy move ``text``
    in ``pos``. Rejects moves from the wrong row, from an empty pit or the
    rival's tuzdik, and moves whose destination does not match the sowing."""
    orig, dest = split_ps_move(text)
    base = row_base(pos.side)
    if not base <= orig < base + PITS_PER_SIDE:
        raise NotationError(f"{text}: origin is not on the mover's row")
    rel = orig - base
    if rel not in pos.legal_moves():
        raise NotationError(f"{text}: the source pit cannot be played")
    last, _ = pos.sow_preview(orig)
    if last != dest:
        raise NotationError(
            f"{text}: destination mismatch, the last stone lands on {square(last)}"
        )
    return rel


def move_to_ps(pos: Position, move: int) -> str:
    """PlayStrategy text of tk-core move ``move`` (0-based source pit) in ``pos``."""
    if move not in pos.legal_moves():
        raise NotationError(f"source pit {move + 1} cannot be played")
    orig = row_base(pos.side) + move
    last, _ = pos.sow_preview(orig)
    return square(orig) + square(last)


def tkn_to_ps(pos: Position, text: str) -> str:
    """Two-digit TKN move (``bestmove`` of the engine) to PlayStrategy text."""
    return move_to_ps(pos, pos.parse_move(text))


def ps_to_tkn(pos: Position, text: str) -> str:
    """PlayStrategy move to the two-digit TKN notation ``tk-engine`` expects
    after ``position startpos moves``."""
    return pos.move_to_notation(ps_to_move(pos, text))


def replay(
    ps_moves: Iterable[str], start: Position | None = None, *, strict: bool = True
) -> tuple[Position, list[str]]:
    """Plays PlayStrategy moves from ``start`` (the initial position by
    default). Returns the final position and the TKN text of every move, in
    order. Raises ``NotationError`` on the first illegal move and, when
    ``strict``, on a move played after tk-core considers the game over.

    ``strict=False`` keeps applying legal moves past that point: PlayStrategy
    has no 500-ply cap (``MAX_PLIES``), so a live game can legitimately go on
    where tk-core would have adjudicated it, and the bot must follow it."""
    pos = start.copy() if start is not None else Position.initial()
    tkn: list[str] = []
    for text in ps_moves:
        if strict and pos.is_terminal() is not None:
            raise NotationError(f"{text}: played after the game ended")
        move = ps_to_move(pos, text)
        tkn.append(pos.move_to_notation(move))
        pos.apply(move)
    return pos, tkn


def any_legal_ps_move(pos: Position) -> str | None:
    """Some legal move in PlayStrategy text, or ``None`` when there is none.
    The fallback for the (never expected) case where the engine answers
    ``bestmove none`` in a position PlayStrategy still considers playable."""
    legal = pos.legal_moves()
    return move_to_ps(pos, legal[0]) if legal else None
