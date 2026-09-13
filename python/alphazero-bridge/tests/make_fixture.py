"""Rebuilds ``tests/data/fixture-games.tkn.gz`` from the local arena results.

Run from ``python/alphazero-bridge``: ``uv run python tests/make_fixture.py``.
Keeps every ``board-empty`` game of the phase-1 random run plus the first 200
threshold games, every ``board-empty`` game and the first 150 threshold games
of ``fase2-ab-d4-vs-greedy-eval`` (alpha-beta, many tuzdiks) and a couple of
adjudicated (timeout) games. Seed/pairing headers are dropped to save space.
"""

from __future__ import annotations

import gzip
import sys
from pathlib import Path

sys.path[:0] = [str(Path(__file__).resolve().parent), str(Path(__file__).resolve().parents[1])]
import tkn  # noqa: E402

ROOT = Path(__file__).resolve().parents[3]
RESULTS = ROOT / "experiments" / "results"
OUT = Path(__file__).resolve().parent / "data" / "fixture-games.tkn.gz"
DROP = {"Seed", "SeedWhite", "SeedBlack", "Pair", "Game", "TimeControl"}


def pick(path: Path, quotas: dict[str, int]) -> list[tkn.TknGame]:
    left = dict(quotas)
    chosen = []
    for game in tkn.iter_games(path):
        term = game.headers.get("Termination", "")
        if left.get(term, 0) > 0:
            left[term] -= 1
            chosen.append(game)
        if not any(left.values()):
            break
    return chosen


def main() -> None:
    games = []
    games += pick(RESULTS / "fase1-10k-random.tkn", {"board-empty": 10**9, "threshold": 200})
    games += pick(RESULTS / "fase2-ab-d4-vs-greedy-eval.tkn", {"board-empty": 10**9, "threshold": 150})
    games += pick(RESULTS / "fase2-sprt-t-static-min4-vs-off.tkn", {"timeout": 3})
    text = []
    for game in games:
        headers = [line for line in game.lines if line.startswith("[")]
        body = [line for line in game.lines if not line.startswith("[")]
        text.extend(line for line in headers if line[1:].split(" ", 1)[0] not in DROP)
        text.append("")
        text.extend(body)
        text.append("")
    OUT.parent.mkdir(parents=True, exist_ok=True)
    with gzip.GzipFile(OUT, "wb", compresslevel=9, mtime=0) as fh:
        fh.write("\n".join(text).encode("utf-8"))
    print(f"{len(games)} games -> {OUT} ({OUT.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
