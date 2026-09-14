"""SPSA (Simultaneous Perturbation Stochastic Approximation) skeleton for
`tk-eval` weights (Fase 2, Paso 9b, `docs/plans/fase-2.md`).

Functional but deliberately not exercised end-to-end in tests or in this
session: a real iteration launches `tk-arena-cli match` (release build,
`target/release/tk-arena-cli[.exe]`), which per `CLAUDE.md`'s own numbers
takes tens of seconds per few-thousand-pair match -- multiplied by however
many iterations SPSA needs, this is a multi-hour experiment-runner job, not
something to run from a coding session. `tests/test_spsa.py` covers the pure
math (the update rule, the gain schedules) with a fake `run_match` instead of
a real subprocess call.

## Algorithm

Classic two-sided SPSA (Spall 1998) adapted to head-to-head engine matches,
the same scheme used by chess-engine SPSA tuners (e.g. Stockfish/fishtest):
instead of evaluating an absolute objective at theta+ and theta- separately
(which would need a fixed reference opponent and twice the matches), play
theta+ directly against theta- and use the relative score as a stand-in for
`y(theta+) - y(theta-)`.

At iteration k (1-indexed):

    c_k = c / k**gamma
    a_k = a / (A + k)**alpha
    delta ~ Uniform({-1, +1})^d                  (Rademacher perturbation)
    theta_plus  = theta + c_k * delta
    theta_minus = theta - c_k * delta
    score = win_rate(theta_plus vs theta_minus)  # in [0, 1], 0.5 = even
    diff = 2 * (score - 0.5)                     # in [-1, 1], proxy for y+ - y-
    ghat_i = diff / (2 * c_k * delta_i) = diff * delta_i / (2 * c_k)   (delta_i in {-1,1})
    theta <- theta + a_k * ghat                  (ascent: score is "how good theta_plus is")

## Gain-schedule constants (Spall's standard recommendations)

- `alpha = 0.602`, `gamma = 0.101`: the standard SPSA exponents, chosen by
  Spall (1998) to satisfy the stochastic-approximation convergence
  conditions while decaying as slowly as allowed -- not tuned for this
  project.
- `A = max(1, iterations // 10)`: the usual "10% of total iterations"
  stability offset, so `a_k` does not start by taking oversized steps.
- `a` and `c` are given generous but arbitrary defaults (`a=2.0`, `c=10.0`,
  i.e. first-iteration perturbations of about 10 weight units and first
  steps of about 2 * ghat) sized relative to `Weights::default()`'s own
  scale (tuzdik pits ~280, everything else under 40). **These need real
  tuning against actual SPRT/Elo feedback before a production run** -- they
  are not derived from any measurement, only from "plausible order of
  magnitude", and are exposed as CLI flags precisely so they don't have to
  be edited in source to try other values.

## What is NOT implemented

- Automatic promotion of the final `theta` to `Weights::default()` /
  `experiments/configs/eval-default.yaml` -- Paso 9b's own validation step
  (SPRT + fixed-time confirmation against the weights currently in
  production) is a separate, manual step per the plan.
- Parallel iterations / resuming a partial run.
- Re-optimising the 3 threshold keys (`atsyrau_threshold`, `transit_pits`,
  `big_pit_threshold`): like `texel.py`, this script only perturbs the 15
  linear weights other than `kazan` (fixed at 100, D5).
"""

from __future__ import annotations

import argparse
import csv
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np

from texel import FEATURE_NAMES, KAZAN_WEIGHT
from weights_io import THRESHOLD_KEYS, load_weights, save_weights

ROOT = Path(__file__).resolve().parents[2]  # python/tuning/spsa.py -> repo root
CONFIGS_DIR = ROOT / "experiments" / "configs"
RESULTS_DIR = ROOT / "experiments" / "results"
ARENA_CLI = ROOT / "target" / "release" / ("tk-arena-cli.exe" if os.name == "nt" else "tk-arena-cli")

# The 15 weights SPSA perturbs: everything in FEATURE_NAMES but kazan
# (fixed at 100, D5) -- same set texel.py optimizes.
FREE_NAMES: list[str] = [n for n in FEATURE_NAMES if n != "kazan"]

# Gain-schedule constants -- see module docstring. Exposed as CLI flags
# (--a, --c, --alpha, --gamma) rather than hardcoded so a real tuning run
# doesn't need a source edit to try different values.
DEFAULT_A = 2.0
DEFAULT_C = 10.0
DEFAULT_ALPHA = 0.602
DEFAULT_GAMMA = 0.101


def gain_schedules(iterations: int, a: float, c: float, alpha: float, gamma: float) -> tuple[np.ndarray, np.ndarray]:
    """Returns `(a_k, c_k)` for `k = 1..iterations` (Spall 1998)."""
    k = np.arange(1, iterations + 1, dtype=np.float64)
    big_a = max(1.0, iterations / 10.0)
    a_k = a / (big_a + k) ** alpha
    c_k = c / k**gamma
    return a_k, c_k


def spsa_update(
    theta: np.ndarray, delta: np.ndarray, score_plus_vs_minus: float, a_k: float, c_k: float
) -> np.ndarray:
    """One SPSA update step from a head-to-head match's win rate for
    `theta + c_k * delta` (`score_plus_vs_minus`, in `[0, 1]`, `0.5` = even).
    Pure function so `tests/test_spsa.py` can check the math without any
    subprocess involved.
    """
    diff = 2.0 * (score_plus_vs_minus - 0.5)  # in [-1, 1]
    ghat = diff * delta / (2.0 * c_k)  # delta_i in {-1, +1}, so this is diff / (2*c_k*delta_i)
    return theta + a_k * ghat


def run_match(theta_plus: dict[str, int], theta_minus: dict[str, int], args: argparse.Namespace, iteration: int) -> dict:
    """Runs one `tk-arena-cli match` between the two perturbed weight sets
    and returns the parsed JSON report (see `experiments/corpus/texel-a.json`
    for the schema: `matches[0]["score"]` is agent A's win rate).
    """
    with tempfile.TemporaryDirectory(prefix=f"spsa-{args.out}-{iteration}-") as tmp:
        tmp_path = Path(tmp)
        plus_yaml = tmp_path / "theta_plus.yaml"
        minus_yaml = tmp_path / "theta_minus.yaml"
        save_weights(theta_plus, plus_yaml)
        save_weights(theta_minus, minus_yaml)

        out_name = f"spsa-{args.out}-iter{iteration}"
        cmd = [
            str(ARENA_CLI),
            "match",
            "--agent",
            f"ab:hash={args.hash},eval={plus_yaml}",
            "--agent",
            f"ab:hash={args.hash},eval={minus_yaml}",
            "--ruleset",
            args.ruleset,
            "--pairs",
            str(args.pairs_per_iter),
            "--tc",
            f"nodes={args.nodes}",
            "--seed",
            str(args.seed + iteration),
            "--out",
            out_name,
            "--results-dir",
            str(tmp_path),
            "--quiet",
        ]
        if args.threads is not None:
            cmd += ["--threads", str(args.threads)]
        subprocess.run(cmd, cwd=ROOT, check=True)
        report_path = tmp_path / f"{out_name}.json"
        return json.loads(report_path.read_text(encoding="utf-8"))


def _parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Esqueleto de SPSA sobre tk-arena-cli (Paso 9b).")
    parser.add_argument("--start-weights", required=True, help="YAML de partida (p.ej. la salida de texel.py)")
    parser.add_argument("--iterations", type=int, required=True)
    parser.add_argument("--pairs-per-iter", type=int, default=200, help="--pairs de cada tk-arena-cli match")
    parser.add_argument("--nodes", type=int, default=20000, help="nodos por jugada (--tc nodes=...)")
    parser.add_argument("--out", required=True, help="sufijo de salida (yaml final + traza)")
    parser.add_argument("--hash", type=int, default=16, help="tamano de tabla de transposicion (MB) de ambos agentes")
    parser.add_argument(
        "--threads",
        type=int,
        default=None,
        help="--threads de cada tk-arena-cli match (por defecto, todos los nucleos disponibles)",
    )
    parser.add_argument("--ruleset", default="kazakh")
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--a", type=float, default=DEFAULT_A)
    parser.add_argument("--c", type=float, default=DEFAULT_C)
    parser.add_argument("--alpha", type=float, default=DEFAULT_ALPHA)
    parser.add_argument("--gamma", type=float, default=DEFAULT_GAMMA)
    return parser.parse_args(argv)


def run(args: argparse.Namespace) -> Path:
    start = load_weights(args.start_weights)
    theta = np.array([float(start[n]) for n in FREE_NAMES])
    thresholds = {k: start[k] for k in THRESHOLD_KEYS}

    a_k_sched, c_k_sched = gain_schedules(args.iterations, args.a, args.c, args.alpha, args.gamma)
    rng = np.random.default_rng(args.seed)

    trace_path = RESULTS_DIR / f"spsa-{args.out}-trace.csv"
    RESULTS_DIR.mkdir(parents=True, exist_ok=True)
    with trace_path.open("w", newline="", encoding="utf-8") as fh:
        writer = csv.writer(fh)
        writer.writerow(["iteration", "a_k", "c_k", "score_plus_vs_minus", "elo", *FREE_NAMES])

        for i in range(1, args.iterations + 1):
            a_k, c_k = a_k_sched[i - 1], c_k_sched[i - 1]
            delta = rng.choice([-1.0, 1.0], size=len(FREE_NAMES))

            theta_plus_vec = theta + c_k * delta
            theta_minus_vec = theta - c_k * delta
            theta_plus = {**thresholds, "kazan": KAZAN_WEIGHT, **dict(zip(FREE_NAMES, theta_plus_vec))}
            theta_minus = {**thresholds, "kazan": KAZAN_WEIGHT, **dict(zip(FREE_NAMES, theta_minus_vec))}

            report = run_match(theta_plus, theta_minus, args, i)
            match = report["matches"][0]
            score = float(match["score"])
            elo = float(match["elo"])

            theta = spsa_update(theta, delta, score, a_k, c_k)
            writer.writerow([i, a_k, c_k, score, elo, *theta])
            fh.flush()
            print(f"iter {i}/{args.iterations}: score(+vs-)={score:.4f} elo={elo:.2f}")

    final = {**thresholds, "kazan": KAZAN_WEIGHT, **{n: int(round(v)) for n, v in zip(FREE_NAMES, theta)}}
    out_path = CONFIGS_DIR / f"eval-spsa-{args.out}.yaml"
    save_weights(
        final,
        out_path,
        comment=[
            "SPSA-tuned weights (Fase 2, Paso 9b, python/tuning/spsa.py).",
            f"start={Path(args.start_weights).name} iterations={args.iterations} "
            f"pairs_per_iter={args.pairs_per_iter} nodes={args.nodes}",
            f"a={args.a} c={args.c} alpha={args.alpha} gamma={args.gamma}",
            f"traza de convergencia: {trace_path.relative_to(ROOT)}",
            "No validado todavia por SPRT contra los pesos en produccion (paso de validacion aparte, D5).",
        ],
    )
    print(f"pesos finales escritos en {out_path}")
    print(f"traza de convergencia en {trace_path}")
    return out_path


def main(argv: list[str] | None = None) -> None:
    if not ARENA_CLI.exists():
        print(
            f"aviso: no existe {ARENA_CLI} -- compila con "
            "`cargo build --release -p tk-arena-cli` antes de correr una iteracion real.",
            file=sys.stderr,
        )
    run(_parse_args(argv))


if __name__ == "__main__":
    main()
