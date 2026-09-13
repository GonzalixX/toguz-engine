"""Texel tuning for `tk-eval` weights (Fase 2, Paso 9b, `docs/plans/fase-2.md`).

Fits the 15 non-`kazan` linear weights of `tk_eval::Weights` (`kazan` stays
fixed at 100, the evaluation's scale, per D5) by logistic regression against
real game results, following the classic Texel-tuning recipe:

1. Load a `tk-tools dataset` CSV (see the header in `synthetic.py` /
   `docs/plans/fase-2.md` Paso 9b) with 16 linear-feature columns
   (`kazan` .. `big_pit`, matching `tk_eval::FEATURE_NAMES` exactly),
   `result` (1/0.5/0 from the mover's point of view) and `static_eval`
   (`= margin`, the Sigma weight*feature value at the CSV's current weights).
2. Fit the logistic scale `K` by 1-D minimisation of the log-loss of
   `sigmoid(K * static_eval)` against `result`, with the *current* weights
   (the ones baked into `static_eval`) held fixed. This is a convex 1-D
   problem because `static_eval` is already a fixed number per row.
3. Holding that `K` fixed, fit all 15 free weights (`kazan` excluded) with
   L-BFGS-B, minimising the log-loss of `sigmoid(K * (features . weights))`
   against `result`. Gradients are computed analytically (see
   `_logistic_loss_and_grad`), so this is exact logistic-regression fitting,
   not a numerical-diff approximation.
4. Round every fitted weight to `i16` and write an `experiments/configs/
   eval-texel-<suffix>.yaml` in the same flat format as
   `experiments/configs/eval-default.yaml`, carrying the 3 threshold keys
   (`atsyrau_threshold`, `transit_pits`, `big_pit_threshold`) over unchanged
   from `--base-weights` (default: `eval-default.yaml`) since they are not
   linear weights and this script never touches them (D5).

Threshold grid sweep (`--grid-*`) -- IMPORTANT LIMITATION: `atsyrau`,
`transit` and `big_pit` in the CSV are *already* computed with one fixed
threshold baked in at `tk-tools dataset` time (they are derived features,
not raw board state -- D5). A single CSV cannot be used to evaluate what the
fit would look like under a *different* threshold: that requires literally
regenerating the dataset with `tk-tools dataset --...` once per candidate
threshold combination and running `texel.py` again on each resulting CSV,
then comparing the final log-loss across those independent runs by hand (or
in a small wrapper script, not written here). This script does not fake that
sweep by silently reusing one CSV's fixed-threshold features under a
different threshold label -- see `_reject_grid_sweep` below, which is what
`--grid-atsyrau-threshold` / `--grid-big-pit-threshold` / `--grid-transit-pits`
actually do (print the limitation and exit, rather than produce numbers that
look like a sweep but are not one).
"""

from __future__ import annotations

import argparse
import csv
import sys
from pathlib import Path

import numpy as np
from scipy.optimize import minimize, minimize_scalar

from weights_io import KEYS, THRESHOLD_KEYS, load_weights, save_weights

ROOT = Path(__file__).resolve().parents[2]  # python/tuning/texel.py -> repo root
DEFAULT_BASE_WEIGHTS = ROOT / "experiments" / "configs" / "eval-default.yaml"
CONFIGS_DIR = ROOT / "experiments" / "configs"

# Same order as `tk_eval::FEATURE_NAMES` / the tail of the CSV header.
FEATURE_NAMES: list[str] = [k for k in KEYS if k not in THRESHOLD_KEYS]
KAZAN_INDEX = FEATURE_NAMES.index("kazan")
KAZAN_WEIGHT = 100  # D5: the evaluation's fixed scale, never optimised

# Bounds for the free weights during L-BFGS-B. Generous relative to
# Weights::default() (tuzdik pits sit around 280, everything else under 40)
# but still well inside i16 range -- keeps the optimiser from wandering into
# values that would only make sense as a bug.
_WEIGHT_BOUND = 2000.0


def sigmoid(x: np.ndarray) -> np.ndarray:
    # Clip before exp: an unclipped |x| in the low thousands (easily reached
    # mid-optimisation, before the fit settles) would otherwise overflow
    # float64's exp and spam RuntimeWarning, even though the result (0.0 or
    # 1.0) is already correct at that magnitude.
    return 1.0 / (1.0 + np.exp(-np.clip(x, -700.0, 700.0)))


def _log_loss(p: np.ndarray, y: np.ndarray) -> float:
    eps = 1e-12
    p = np.clip(p, eps, 1.0 - eps)
    return float(-np.mean(y * np.log(p) + (1.0 - y) * np.log(1.0 - p)))


def load_dataset(csv_path: str | Path) -> dict[str, np.ndarray]:
    """Loads the dataset CSV, returning `features` (N x 16, in
    `FEATURE_NAMES` order), `result` and `static_eval` as numpy arrays.

    Raises `KeyError` (via a clear message) if the CSV header does not
    contain every expected column -- e.g. the header changed on the
    `tk-tools dataset` side, or a synthetic CSV was hand-edited.
    """
    with Path(csv_path).open(newline="", encoding="utf-8") as fh:
        reader = csv.DictReader(fh)
        missing = [c for c in (*FEATURE_NAMES, "result", "static_eval") if c not in (reader.fieldnames or [])]
        if missing:
            raise KeyError(f"{csv_path}: faltan columnas en la cabecera: {missing}")
        rows = list(reader)
    if not rows:
        raise ValueError(f"{csv_path}: no contiene filas")

    features = np.array([[float(r[name]) for name in FEATURE_NAMES] for r in rows], dtype=np.float64)
    result = np.array([float(r["result"]) for r in rows], dtype=np.float64)
    static_eval = np.array([float(r["static_eval"]) for r in rows], dtype=np.float64)
    return {"features": features, "result": result, "static_eval": static_eval}


def fit_k(static_eval: np.ndarray, result: np.ndarray, k0: float = 1.0 / 400.0) -> float:
    """Fits the logistic scale `K` in `sigmoid(K * static_eval)` against
    `result` by 1-D log-loss minimisation. Convex in `K` (the argument to
    sigmoid is linear in `K`), so a bounded scalar minimiser is enough.
    """

    def loss(k: float) -> float:
        return _log_loss(sigmoid(k * static_eval), result)

    res = minimize_scalar(loss, bounds=(1e-8, 1.0), method="bounded")
    if not res.success:
        raise RuntimeError(f"no se pudo ajustar K: {res.message}")
    return float(res.x)


def _logistic_loss_and_grad(
    free_weights: np.ndarray, features: np.ndarray, result: np.ndarray, k: float, free_idx: np.ndarray
) -> tuple[float, np.ndarray]:
    """Log-loss of `sigmoid(k * (features . weights))` against `result` and
    its gradient w.r.t. `free_weights`, with `kazan` fixed at `KAZAN_WEIGHT`
    (not part of `free_weights`).

    `free_idx` are the column indices of `features` that `free_weights`
    corresponds to, in order (i.e. every index of `FEATURE_NAMES` except
    `KAZAN_INDEX`).
    """
    n_features = features.shape[1]
    full = np.zeros(n_features)
    full[KAZAN_INDEX] = KAZAN_WEIGHT
    full[free_idx] = free_weights

    z = k * (features @ full)
    p = sigmoid(z)
    n = len(result)

    loss = _log_loss(p, result)
    # d(log-loss)/dz = (p - y) / n; dz/d(free_weights_j) = k * features[:, j]
    dz = (p - result) / n
    grad_full = k * (features.T @ dz)
    return loss, grad_full[free_idx]


def fit_weights(
    features: np.ndarray,
    result: np.ndarray,
    k: float,
    init: dict[str, float],
) -> dict[str, float]:
    """Fits all 15 free weights (everything but `kazan`) with L-BFGS-B.
    `init` supplies the starting point (typically `--base-weights`, so the
    optimiser starts from a sensible engine configuration rather than 0).
    Returns a dict of `{feature_name: fitted_weight}` covering every entry
    of `FEATURE_NAMES` except `kazan`.
    """
    free_names = [n for n in FEATURE_NAMES if n != "kazan"]
    free_idx = np.array([FEATURE_NAMES.index(n) for n in free_names])
    x0 = np.array([float(init[n]) for n in free_names])
    bounds = [(-_WEIGHT_BOUND, _WEIGHT_BOUND)] * len(free_names)

    result_opt = minimize(
        _logistic_loss_and_grad,
        x0,
        args=(features, result, k, free_idx),
        jac=True,
        method="L-BFGS-B",
        bounds=bounds,
    )
    if not result_opt.success:
        raise RuntimeError(f"L-BFGS-B no convergio: {result_opt.message}")
    return dict(zip(free_names, result_opt.x))


def _reject_grid_sweep(args: argparse.Namespace) -> None:
    """`--grid-*` flags cannot be honoured against a single CSV -- see the
    module docstring. Rather than silently reusing the CSV's fixed-threshold
    features under a different label, refuse to run and explain why.
    """
    requested = {
        "atsyrau_threshold": args.grid_atsyrau_threshold,
        "big_pit_threshold": args.grid_big_pit_threshold,
        "transit_pits": args.grid_transit_pits,
    }
    active = {k: v for k, v in requested.items() if v}
    if not active:
        return
    print(
        "error: --grid-* no esta implementado como barrido real sobre un unico CSV.\n"
        "Las columnas atsyrau/transit/big_pit del CSV ya vienen calculadas con UN\n"
        "umbral fijo (D5: son rasgos derivados, no estado crudo del tablero) --\n"
        "no hay forma de recalcularlas para otro umbral sin volver a generar el\n"
        "dataset. Para barrer de verdad estos umbrales:\n"
        "  1. Para cada combinacion candidata, regenera el CSV:\n"
        "     tk-tools dataset --tkn <partidas.tkn> --out <csv> \\\n"
        "         --atsyrau-threshold N --big-pit-threshold N --transit-pits N\n"
        "  2. Ejecuta `texel.py --csv <ese-csv> --out <sufijo-N>` una vez por CSV.\n"
        "  3. Compara la log-loss final (impresa por este script) entre esos "
        "     runs a mano.\n"
        f"umbrales solicitados: {active}",
        file=sys.stderr,
    )
    sys.exit(2)


def _parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Texel tuning de los pesos de tk-eval (Paso 9b).")
    parser.add_argument("--csv", required=True, help="CSV de tk-tools dataset (o sintetico, ver synthetic.py)")
    parser.add_argument(
        "--out",
        required=True,
        help="sufijo de salida: escribe experiments/configs/eval-texel-<out>.yaml",
    )
    parser.add_argument(
        "--base-weights",
        default=str(DEFAULT_BASE_WEIGHTS),
        help="YAML de pesos usado como punto de partida del ajuste y como fuente de los 3 umbrales (no optimizados)",
    )
    parser.add_argument("--grid-atsyrau-threshold", type=int, nargs="+", default=None)
    parser.add_argument("--grid-big-pit-threshold", type=int, nargs="+", default=None)
    parser.add_argument("--grid-transit-pits", type=int, nargs="+", default=None)
    return parser.parse_args(argv)


def run(args: argparse.Namespace) -> Path:
    _reject_grid_sweep(args)

    data = load_dataset(args.csv)
    base = load_weights(args.base_weights)

    k = fit_k(data["static_eval"], data["result"])
    loss_before = _log_loss(sigmoid(k * data["static_eval"]), data["result"])

    fitted = fit_weights(data["features"], data["result"], k, base)

    full = dict(base)
    full["kazan"] = KAZAN_WEIGHT
    for name, value in fitted.items():
        full[name] = int(round(value))
    # Threshold keys are carried over from --base-weights untouched (D5).
    for name in THRESHOLD_KEYS:
        full[name] = base[name]

    fitted_full_vec = np.array([full[n] for n in FEATURE_NAMES], dtype=np.float64)
    loss_after = _log_loss(sigmoid(k * (data["features"] @ fitted_full_vec)), data["result"])

    out_path = CONFIGS_DIR / f"eval-texel-{args.out}.yaml"
    comment = [
        "Texel-tuned weights (Fase 2, Paso 9b, python/tuning/texel.py).",
        f"csv={Path(args.csv).name} n={len(data['result'])} K={k:.6g}",
        f"log-loss antes={loss_before:.6f} despues={loss_after:.6f}",
        f"base_weights={Path(args.base_weights).name} (umbrales sin optimizar, D5)",
        "kazan fijo a 100 (escala de la evaluacion, D5); no revisado por SPRT todavia.",
    ]
    save_weights(full, out_path, comment=comment)

    print(f"K = {k:.6g}")
    print(f"log-loss: {loss_before:.6f} -> {loss_after:.6f}  (n={len(data['result'])})")
    print(f"pesos ajustados escritos en {out_path}")
    return out_path


def main(argv: list[str] | None = None) -> None:
    run(_parse_args(argv))


if __name__ == "__main__":
    main()
