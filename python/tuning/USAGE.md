# `python/tuning` — Texel tuning and SPSA for `tk-eval` (Phase 2, Step 9b)

`uv` project (same style as `python/alphazero-bridge/`) to automatically tune
the linear weights of `tk_eval::Weights`: first by logistic
regression (Texel tuning) over a dataset of played positions,
then optionally by SPSA playing head-to-head games with
`tk-arena-cli`. See `docs/history/fase-2.md` §Step 9b for the full plan and
`docs/adr/` (ADR 0012) for the evaluation's design decisions.

Status: this tunes the classical `ab-classic` evaluation. It is kept as a
reproducible tool; the v1 engine plays with the `az` network, which does not
use these weights. `data/corpus/` (the `tk-tools dataset` CSVs) is not
versioned: regenerate it before a run.

## Installation

```
cd python/tuning
uv sync
uv run pytest -q
```

Dependencies: `numpy` (vectorized algebra) and `scipy` (`scipy.optimize.minimize`
with L-BFGS-B, `minimize_scalar` for `K`). **`pandas` is not used**: the CSV from
`tk-tools dataset` is purely numeric, with a fixed header and at most a
few tens of thousands of rows — it needs neither `pandas`'s index nor its
algebra for that, so it is read with the standard `csv` module and
passed to `numpy` directly, avoiding one more heavy dependency in the
tree (the same criterion `python/alphazero-bridge` already follows).

## Files

- `weights_io.py`: reads and writes the flat `key: value` format used by
  `crates/tk-eval/src/weights.rs` (`Weights::from_yaml` / `to_yaml`). It is not
  real YAML (no nesting, lists, etc.), so this module replicates
  that specific grammar instead of pulling in a real YAML parser.
- `synthetic.py`: generator of a synthetic CSV with the same header as
  `tk-tools dataset` (`game,ply,result,margin,static_eval,search_score,
  kazan,row_stones,tuzdik_pit_1..9,parity,mobility,atsyrau,transit,big_pit`),
  from known weights and sigmoid `K` plus noise. Only used in the tests
  (to check that `texel.py` recovers those weights) and as a manual
  demo; it is not part of the real tuning pipeline.
- `texel.py`: the Texel fit. See its docstring for the full algorithm.
  Usage:

  ```
  uv run python texel.py --csv data/corpus/algo.csv --out mi-sufijo
  # writes data/eval/eval-texel-mi-sufijo.yaml
  ```

  `--base-weights` (default `data/eval/eval-default.yaml`) gives
  the fit's starting point and, above all, the 3 integer thresholds
  (`atsyrau_threshold`, `transit_pits`, `big_pit_threshold`) that this script
  **never** optimizes (D5: they are not linear weights, they define how the
  `atsyrau`/`transit`/`big_pit` features are computed, and are swept separately).
  `kazan` is not optimized either: it is left fixed at 100, the evaluation's
  scale.

- `spsa.py`: implementation of classic SPSA (Spall 1998) over head-to-head
  `tk-arena-cli match` games (θ⁺ against θ⁻), with the variant used by
  chess engine SPSA tuners (e.g. Stockfish's
  fishtest): instead of evaluating an absolute objective at θ⁺ and θ⁻
  separately, they are matched directly and the relative result is used as
  a proxy for the gradient. Usage (one real iteration takes however long
  `tk-arena-cli match` takes with `--pairs-per-iter` pairs at `--nodes` nodes per
  move, multiplied by `--iterations`):

  ```
  uv run python spsa.py --start-weights data/eval/eval-texel-mi-sufijo.yaml \
      --iterations 200 --pairs-per-iter 300 --nodes 20000 --threads 6 --out mi-sufijo
  # writes data/eval/eval-spsa-mi-sufijo.yaml
  # and experiments/results/spsa-mi-sufijo-trace.csv (convergence trace)
  ```

  `--threads` (optional, default all available cores) is forwarded
  to `tk-arena-cli match` so as not to compete with other
  processes on the same machine.

  **It was actually run on the Texel weights from Step 9b** (commit
  `9a6f943`, 40 iterations × 150 pairs, `--nodes 20000 --threads 6`):
  negative result — with the default gain constants
  (`a=2.0, c=10.0`), the effective step per iteration was too small
  against the noise of a head-to-head match at 150 pairs, and the final candidate
  came out identical to the starting weights after rounding. `Weights::default()`
  is not touched. `tests/test_spsa.py` covers the update rule
  and the `a_k`/`c_k` schedules with a simulated `run_match`, not a
  real subprocess. The step constants (`a`, `c`, `alpha=0.602`,
  `gamma=0.101`) are documented in the module's docstring — the
  exponents are the ones Spall recommends, but `a` and `c` are only a
  plausible order of magnitude relative to `Weights::default()`'s scale
  and, per this result, too conservative: they need real tuning
  against SPRT/Elo before another round. Full detail in
  `experiments/log/2026-09-13-phase2-ab-classical-search.md` §"Step 9b — SPSA on the Texel weights" and ADR 0012,
  addendum 2026-09-15.

## Known limitation: threshold sweep (`--grid-*`)

`texel.py` accepts `--grid-atsyrau-threshold`, `--grid-big-pit-threshold`, and
`--grid-transit-pits`, but **they do not do a real sweep over a single CSV**:
the `atsyrau`, `transit`, and `big_pit` columns of the CSV already come computed
by `tk-tools dataset` with a fixed threshold (they are board-derived features,
not raw state — D5), so there is no way to recompute them for another
threshold without regenerating the dataset. Passing any of these flags makes
the script print this same explanation to `stderr` and exit with
code 2, instead of faking a sweep by reusing the same columns under
a different threshold label. To sweep for real:

1. For each candidate threshold combination, regenerate the CSV:
   `tk-tools dataset --tkn <partidas.tkn> --out <csv-N> --atsyrau-threshold N ...`
2. Run `texel.py --csv <csv-N> --out <sufijo-N>` once per CSV.
3. Compare the final log-loss each run prints by hand.

## Tests

`uv run pytest -q` from this directory. Covers:

- `test_weights_io.py`: round-trip of the weights format (`int` types,
  unknown keys or out-of-range values rejected, comments and
  blank lines ignored, and that the repository's real `eval-default.yaml`
  parses the same as in Rust).
- `test_texel.py`: on a synthetic CSV from `synthetic.py`, that `fit_k`
  recovers the correct order of magnitude of `K`, that `fit_weights` recovers
  the weights used to generate the data within a wide tolerance
  (it is a fit with noise, not an exact solution), that the output YAML
  has the expected format and leaves the thresholds untouched, and that the
  `--grid-*` flags refuse to run instead of faking a sweep.
- `test_spsa.py`: the SPSA update rule and the gain schedules, plus a
  convergence test on a synthetic quadratic objective (no
  subprocesses, see the test's docstring for the constants
  used and why they are not the real CLI's).
