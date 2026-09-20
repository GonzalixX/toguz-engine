"""Synthetic `tk-tools dataset` CSV generator, used only while the real
dataset command (implemented in parallel by another session, see
`docs/history/fase-2.md` Paso 9b) does not exist yet, and by the tests to check
that `texel.py` actually recovers known weights from noisy data.

Not part of the tuning pipeline itself: nothing in `texel.py` or `spsa.py`
imports this for anything other than tests and the `--demo` CLI below. Once
`bins/tk-tools` grows `dataset`, real CSVs from `tk-tools dataset --tkn ...`
are a drop-in replacement — same header, real games instead of synthetic
noise around a known ground truth.

Header (must match `tk-tools dataset` exactly):

    game,ply,result,margin,static_eval,search_score,kazan,row_stones,
    tuzdik_pit_1..9,parity,mobility,atsyrau,transit,big_pit

Generation model, from the side to move's point of view:

1. Draw plausible per-feature diffs (`kazan` .. `big_pit`, 16 columns, same
   order/semantics as `tk_eval::FEATURE_NAMES`) with ranges roughly matching
   what real games produce (kazan diff up to a few dozen stones, one tuzdik
   at most per side, small mobility/atsyrau/transit/big_pit swings).
2. `static_eval = margin = round(features . true_weights)` — an exact linear
   combination, no noise on the eval side (Paso 9b requires `margin ==
   static_eval`; the noise instead lives in the *outcome*, matching how real
   game results are noisy relative to a static eval).
3. `result` is drawn from `sigmoid(K_true * margin)` with a Bernoulli draw
   for win/loss, plus a small chance of a 0.5 draw that grows as `margin`
   approaches 0 (mimics real close games ending drawn more often).
4. `search_score` is a diagnostic-only column: `static_eval` plus integer
   noise, never read by `texel.py`.
"""

from __future__ import annotations

import argparse
import csv
from pathlib import Path

import numpy as np

from weights_io import DEFAULTS, KEYS, THRESHOLD_KEYS

# The 16 linear-feature columns, in `tk_eval::FEATURE_NAMES` order. Every
# name also appears in `weights_io.KEYS`, except this list excludes the 3
# threshold keys (they are not features, D5).
FEATURE_NAMES: list[str] = [k for k in KEYS if k not in THRESHOLD_KEYS]

CSV_HEADER = [
    "game",
    "ply",
    "result",
    "margin",
    "static_eval",
    "search_score",
    *FEATURE_NAMES,
]

# Ground-truth weights used to label the synthetic dataset. Deliberately
# different from `Weights::default()` (own values in a similar range) so a
# test that merely returns the defaults would not pass by accident.
TRUE_WEIGHTS: dict[str, int] = {
    "kazan": 100,  # fixed, D5 -- texel.py never optimizes this one either
    "row_stones": 14,
    "tuzdik_pit_1": 210,
    "tuzdik_pit_2": 240,
    "tuzdik_pit_3": 300,
    "tuzdik_pit_4": 260,
    "tuzdik_pit_5": 320,
    "tuzdik_pit_6": 310,
    "tuzdik_pit_7": 290,
    "tuzdik_pit_8": 230,
    "tuzdik_pit_9": 200,
    "parity": 8,
    "mobility": 22,
    "atsyrau": 35,
    "transit": 7,
    "big_pit": 12,
}

TRUE_K = 1.0 / 350.0  # logistic scale: eval swings of a few hundred centistones already saturate

_MAX_MARGIN = 16_000  # Score::MAX_MARGIN's rough order of magnitude (hundredths of a stone)


def _draw_features(rng: np.random.Generator, n: int) -> np.ndarray:
    """Draws `n` rows of 16 plausible feature diffs (see module docstring)."""
    x = np.zeros((n, len(FEATURE_NAMES)), dtype=np.float64)
    col = {name: i for i, name in enumerate(FEATURE_NAMES)}
    x[:, col["kazan"]] = rng.integers(-40, 41, size=n)
    x[:, col["row_stones"]] = rng.integers(-60, 61, size=n)
    # At most one side holds a tuzdik in a given pit at a time in practice;
    # here we just draw independent -1/0/1 per pit column, which is enough
    # to exercise 9 independent weights without modelling full legality.
    for i in range(1, 10):
        x[:, col[f"tuzdik_pit_{i}"]] = rng.choice([-1, 0, 0, 0, 1], size=n)
    x[:, col["parity"]] = rng.integers(-5, 6, size=n)
    x[:, col["mobility"]] = rng.integers(-6, 7, size=n)
    x[:, col["atsyrau"]] = rng.integers(-20, 21, size=n)
    x[:, col["transit"]] = rng.integers(-30, 31, size=n)
    x[:, col["big_pit"]] = rng.integers(-3, 4, size=n)
    return x


def generate(n_rows: int = 600, seed: int = 0) -> list[dict[str, object]]:
    """Returns `n_rows` synthetic dataset rows as dicts keyed by `CSV_HEADER`."""
    rng = np.random.default_rng(seed)
    x = _draw_features(rng, n_rows)
    true_w = np.array([TRUE_WEIGHTS[name] for name in FEATURE_NAMES], dtype=np.float64)

    margin = np.clip(np.round(x @ true_w), -_MAX_MARGIN, _MAX_MARGIN)
    p_win = 1.0 / (1.0 + np.exp(-TRUE_K * margin))
    # Draw probability peaks at margin == 0 and decays with |margin|; purely
    # cosmetic (makes the synthetic result column look like real game
    # outcomes) and not something texel.py depends on.
    p_draw = 0.25 * np.exp(-np.abs(margin) / 200.0)
    u = rng.random(n_rows)
    is_draw = u < p_draw
    is_win = (~is_draw) & (rng.random(n_rows) < p_win)
    result = np.where(is_draw, 0.5, np.where(is_win, 1.0, 0.0))

    search_noise = rng.integers(-15, 16, size=n_rows)
    search_score = margin + search_noise

    rows: list[dict[str, object]] = []
    for i in range(n_rows):
        row: dict[str, object] = {
            "game": i // 20,
            "ply": (i % 20) * 2 + 8,
            "result": float(result[i]),
            "margin": int(margin[i]),
            "static_eval": int(margin[i]),
            "search_score": int(search_score[i]),
        }
        for j, name in enumerate(FEATURE_NAMES):
            row[name] = int(x[i, j])
        rows.append(row)
    return rows


def write_csv(rows: list[dict[str, object]], path: str | Path) -> None:
    with Path(path).open("w", newline="", encoding="utf-8") as fh:
        writer = csv.DictWriter(fh, fieldnames=CSV_HEADER)
        writer.writeheader()
        writer.writerows(rows)


def _main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", required=True, help="ruta del CSV sintetico a escribir")
    parser.add_argument("--rows", type=int, default=600)
    parser.add_argument("--seed", type=int, default=0)
    args = parser.parse_args()
    write_csv(generate(args.rows, args.seed), args.out)
    print(f"escritas {args.rows} filas sinteticas en {args.out} (K_true={TRUE_K:.6f})")


if __name__ == "__main__":
    _main()
