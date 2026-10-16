"""Writes a finished platform game as a TKN file (``docs/notation.md``).

Shared by the platform bots (PlayStrategy, PlayOK): every game they play can
be checked with ``tk-tools tkn check`` and reviewed with ``tk-play analyse``.
Headers follow the TKN order of ``docs/notation.md`` section 3.1: the five
mandatory ones, then the optional ones alphabetically, then any other
metadata alphabetically by key. A game the platform ended by its rules is
terminal for tk-core too (the result is recomputed by the reader); one ended
by clock, resignation or abort is written from the ``adjudication`` the
caller supplies, so the reader records an adjudication instead of refusing
the file.
"""

from __future__ import annotations

import datetime as dt

from tkrules import Position

RESULT = {"white": "1-0", "black": "0-1", "draw": "1/2-1/2"}

# PlayStrategy status → TKN Termination token when tk-core itself has no
# outcome for the final position (kebab-case by convention).
_ADJUDICATED = {
    "outoftime": "timeout",
    "resign": "resign",
    "aborted": "aborted",
    "timeout": "timeout",  # opponent left
    "draw": "agreed-draw",
    "stalemate": "draw",
    "noStart": "aborted",
    "unknownFinish": "adjudication",
}


def ps_adjudication(status: str, winner: str | None) -> tuple[str, str | None]:
    """PlayStrategy ``(status, winner)`` → ``(result, termination)`` for a
    game tk-core does not see as terminal."""
    if winner is None and status in {"draw", "stalemate"}:
        return "1/2-1/2", _ADJUDICATED.get(status, "adjudication")
    result = RESULT.get(winner or "", "*") if status != "aborted" else "*"
    termination = _ADJUDICATED.get(status, "adjudication") if result != "*" else None
    return result, termination


def game_to_tkn(
    *,
    event: str,
    white: str,
    black: str,
    tkn_moves: list[str],
    final: Position,
    adjudication: tuple[str, str | None],
    time_control: str,
    date: dt.date | None = None,
    headers: dict[str, str] | None = None,
) -> str:
    """The game as TKN text.

    If ``final`` is terminal, tk-core's outcome gives Result, Score and
    Termination. Otherwise ``adjudication`` = ``(result, termination)``
    does (``result`` one of ``1-0``/``0-1``/``1/2-1/2``/``*``; a ``None``
    termination writes no header). ``headers`` are extra metadata, written
    alphabetically after ``TimeControl``.
    """
    outcome = final.is_terminal()
    if outcome is not None:
        result = RESULT[outcome.winner]
        termination = outcome.termination
        score = f"{outcome.score[0]}:{outcome.score[1]}"
    else:
        result, termination = adjudication
        score = None
    day = (date or dt.date.today()).isoformat().replace("-", ".")
    lines = [
        f'[Event "{event}"]',
        f'[White "{white}"]',
        f'[Black "{black}"]',
        '[Ruleset "kazakh"]',
        f'[Result "{result}"]',
        f'[Date "{day}"]',
    ]
    if score is not None:
        lines.append(f'[Score "{score}"]')
    if termination is not None:
        lines.append(f'[Termination "{termination}"]')
    lines.append(f'[TimeControl "{time_control}"]')
    for key in sorted(headers or {}):
        lines.append(f'[{key} "{(headers or {})[key]}"]')
    lines.append("")
    for i in range(0, len(tkn_moves), 2):
        pair = " ".join(tkn_moves[i : i + 2])
        lines.append(f"{i // 2 + 1}. {pair}")
    lines.append(result)
    return "\n".join(lines) + "\n"
