"""Writes a finished PlayStrategy game as a TKN file (``docs/notation.md``).

So every game the bot plays can be checked with ``tk-tools tkn check`` and
reviewed with ``tk-play analyse``. Headers follow the TKN order: the five
mandatory ones, then the optional ones, then free metadata alphabetically.
A game PlayStrategy ended by its rules is terminal for tk-core too (the
result is recomputed by the reader); one ended by clock, resignation or
abort is written with a free ``Termination`` token so the reader records an
adjudication instead of refusing the file.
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


def game_to_tkn(
    *,
    game_id: str,
    white: str,
    black: str,
    tkn_moves: list[str],
    final: Position,
    status: str,
    winner: str | None,
    time_control: str,
    date: dt.date | None = None,
) -> str:
    outcome = final.is_terminal()
    if outcome is not None:
        result = RESULT[outcome.winner]
        termination = outcome.termination
        score = f"{outcome.score[0]}:{outcome.score[1]}"
    elif winner is None and status in {"draw", "stalemate"}:
        result = "1/2-1/2"
        termination = _ADJUDICATED.get(status, "adjudication")
        score = None
    else:
        result = RESULT.get(winner or "", "*") if status != "aborted" else "*"
        termination = _ADJUDICATED.get(status, "adjudication") if result != "*" else None
        score = None
    day = (date or dt.date.today()).isoformat().replace("-", ".")
    lines = [
        f'[Event "PlayStrategy {game_id}"]',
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
    lines.append(f'[Site "https://playstrategy.org/{game_id}"]')
    lines.append("")
    for i in range(0, len(tkn_moves), 2):
        pair = " ".join(tkn_moves[i : i + 2])
        lines.append(f"{i // 2 + 1}. {pair}")
    lines.append(result)
    return "\n".join(lines) + "\n"
