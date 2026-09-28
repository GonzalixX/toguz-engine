"""Minimal TKN reader and replayer used to validate ``kazakh_rules`` against
games written by the Rust core (``docs/notation.md`` §3)."""

from __future__ import annotations

import gzip
import re
from dataclasses import dataclass, field
from pathlib import Path
from typing import Iterator

import kazakh_rules as kr

HEADER_RE = re.compile(r'^\[(\w+)\s+"(.*)"\]$')
RESULT_TOKENS = {"1-0", "0-1", "1/2-1/2", "*"}
ENGINE_TERMINATIONS = {"threshold", "atsyrau", "board-empty", "max-plies", "repetition"}


@dataclass
class TknGame:
    headers: dict[str, str] = field(default_factory=dict)
    # (move text, kazan annotation or None) in ply order
    moves: list[tuple[str, int | None]] = field(default_factory=list)
    result: str | None = None
    lines: list[str] = field(default_factory=list)

    @property
    def text(self) -> str:
        return "\n".join(self.lines) + "\n"


def _open(path: Path):
    if path.suffix == ".gz":
        return gzip.open(path, "rt", encoding="utf-8")
    return open(path, "r", encoding="utf-8")


def _tokens(line: str) -> list[str]:
    line = line.split(";", 1)[0]
    line = re.sub(r"\{[^}]*\}", " ", line)
    return line.split()


def iter_games(path: Path) -> Iterator[TknGame]:
    """Yields the games of a (possibly gzipped) multi-game TKN file."""
    game: TknGame | None = None
    seen_moves = False
    with _open(path) as fh:
        for raw in fh:
            line = raw.rstrip("\r\n")
            stripped = line.strip()
            if not stripped:
                continue
            m = HEADER_RE.match(stripped)
            if m:
                if game is None or seen_moves or game.result is not None:
                    if game is not None:
                        yield game
                    game = TknGame()
                    seen_moves = False
                game.headers[m.group(1)] = m.group(2)
                game.lines.append(stripped)
                continue
            if game is None:
                game = TknGame()
            game.lines.append(stripped)
            toks = _tokens(stripped)
            i = 0
            while i < len(toks):
                tok = toks[i]
                if tok in RESULT_TOKENS:
                    game.result = tok
                elif tok.endswith(".") and tok[:-1].isdigit():
                    pass
                elif tok.startswith("(") and tok.endswith(")"):
                    text, _ = game.moves[-1]
                    game.moves[-1] = (text, int(tok[1:-1]))
                else:
                    game.moves.append((tok, None))
                    seen_moves = True
                i += 1
    if game is not None:
        yield game


def replay(game: TknGame) -> int:
    """Replays ``game`` with ``kazakh_rules`` and asserts every move, kazan
    annotation and the final Score/Result/Termination. Returns the ply count.

    Games under any other ruleset (``bestemshi``, ``kozdatu``) are skipped and
    count as zero plies: the bridge only implements ``kazakh``, and the local
    ``experiments/results/*.tkn`` corpus legitimately contains arena games of
    the reduced variants from earlier phases."""
    if game.headers.get("Ruleset", "kazakh") != "kazakh":
        return 0
    start = game.headers.get("TKFEN")
    pos = kr.Position.from_tkfen(start) if start else kr.Position.initial()
    for ply, (text, kazan) in enumerate(game.moves):
        legal = pos.legal_moves()
        notations = {pos.move_to_notation(m): m for m in legal}
        assert text in notations, (
            f"ply {ply}: {text!r} not among legal {sorted(notations)} at {pos.to_tkfen()}"
        )
        mover = pos.side
        pos.apply(notations[text])
        if kazan is not None:
            assert pos.kazan[mover] == kazan, (
                f"ply {ply} ({text}): kazan {pos.kazan[mover]} != annotated {kazan} "
                f"-> {pos.to_tkfen()}"
            )
        if ply + 1 < len(game.moves):
            assert pos.is_terminal() is None, f"ply {ply}: game over too early at {pos.to_tkfen()}"

    outcome = pos.is_terminal()
    termination = game.headers.get("Termination")
    result = game.headers.get("Result")
    if game.result is not None:
        assert game.result == result, (game.result, result)
    if termination in ENGINE_TERMINATIONS:
        assert outcome is not None, f"final position not terminal: {pos.to_tkfen()}"
        assert outcome.termination == termination, (outcome, termination)
        assert outcome.result == result, (outcome, result)
        score = game.headers["Score"]
        assert f"{outcome.score[0]}:{outcome.score[1]}" == score, (outcome, score)
    else:
        # Adjudicated (timeout, crash, illegal move...): the engine did not
        # consider the game over, so there is no Score header.
        assert outcome is None, f"adjudicated game is terminal: {outcome} ({termination})"
        assert "Score" not in game.headers
    return len(game.moves)
