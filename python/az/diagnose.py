"""Cheap offline diagnostics for a self-play `.tkds` dataset (Fase 7, Bloque B).

The point of this tool is to spend seconds of CPU before spending minutes of
GPU: a training cell whose policy target is already degenerate (an exact
one-hot on every position) cannot teach the policy head anything the argmax
did not already say, and measuring such a cell in the arena only buys an
expensive confirmation of something a histogram shows for free.

Reports, for the dataset as a whole and per ply bin:

* **policy target**: mean entropy in nats, mean support (how many of the nine
  slots carry any mass at all), and the fraction of positions whose target is
  an exact one-hot. The last one is the number this phase's diagnosis cares
  about: `GumbelReport::policy_target` is `softmax(logit + sigma(completedQ))`
  and with `c_visit = 50`, `c_scale = 1.0` the gap between the best and the
  second-best logit is wide enough for the softmax to underflow to `0.0` in
  `f32` (see the doc comment on `GumbelReport::policy_logits`).
* **value target**: how the recorded game results and final margins are
  distributed.
* **search value** (`.tkds` v2 only): how well `root_value` -- the search's
  own value at the position -- agrees with the eventual result. A value head
  trained on the result alone learns from a label that is constant across a
  whole game; how much extra signal a mixed result/search target could carry
  is bounded by how much these two disagree.

Usage:

    cd python/az && uv run python diagnose.py \
        --dataset ../../experiments/datasets/kazakh/selfplay-p7b.tkds
"""

from __future__ import annotations

import argparse
import json
import math
from pathlib import Path

import numpy as np

from tkformats.selfplay_dataset import read_tksp, read_tksp_header

# Same bins `train_az.py` reports its validation metrics in, so a loss that
# looks odd in one place can be traced to a target that looks odd here.
PLY_BINS: tuple[tuple[str, int, int], ...] = (
    ("apertura (ply < 10)", 0, 10),
    ("medio juego (10 <= ply < 30)", 10, 30),
    ("final (ply >= 30)", 30, 1 << 30),
)


def policy_stats(policy: np.ndarray) -> dict[str, object]:
    """Entropy, support and one-hot share of a block of policy targets."""
    if policy.shape[0] == 0:
        return {"n": 0}
    # 0 * log 0 = 0 by the usual convention: mask instead of propagating nan.
    safe = np.where(policy > 0.0, policy, 1.0)
    entropy = -(policy * np.log(safe)).sum(axis=1)
    support = (policy > 0.0).sum(axis=1)
    one_hot = (policy.max(axis=1) >= 1.0 - 1e-6) & (support == 1)
    return {
        "n": int(policy.shape[0]),
        "entropy_nats": float(entropy.mean()),
        "entropy_p50": float(np.percentile(entropy, 50)),
        "entropy_p90": float(np.percentile(entropy, 90)),
        "support": float(support.mean()),
        "one_hot_share": float(one_hot.mean()),
    }


def value_stats(result: np.ndarray, margin: np.ndarray) -> dict[str, object]:
    """Distribution of the recorded game results and final margins."""
    if result.shape[0] == 0:
        return {"n": 0}
    return {
        "n": int(result.shape[0]),
        "win_share": float((result > 0).mean()),
        "draw_share": float((result == 0).mean()),
        "loss_share": float((result < 0).mean()),
        "abs_margin_mean": float(np.abs(margin).mean()),
    }


def search_value_stats(root_value: np.ndarray, result: np.ndarray) -> dict[str, object]:
    """How much the search's own value and the eventual result disagree."""
    if root_value.shape[0] == 0:
        return {"n": 0}
    rv = root_value.astype(np.float64)
    rs = result.astype(np.float64)
    std_rv, std_rs = rv.std(), rs.std()
    corr = None
    if std_rv > 0.0 and std_rs > 0.0:
        corr = float(((rv - rv.mean()) * (rs - rs.mean())).mean() / (std_rv * std_rs))
    return {
        "n": int(rv.shape[0]),
        "root_value_mean": float(rv.mean()),
        "root_value_abs_mean": float(np.abs(rv).mean()),
        "corr_with_result": corr,
        "mae_vs_result": float(np.abs(rv - rs).mean()),
        "sign_agreement": float((np.sign(rv) == np.sign(rs)).mean()),
    }


def build_report(path: Path) -> dict[str, object]:
    """Read the dataset and compute every statistic this tool reports."""
    header = read_tksp_header(path)
    data = read_tksp(path)

    # `.tkds` v1 files carry none of the v2 per-record fields, and the reader
    # fills them in with placeholders; `has_game_id` is what says whether the
    # game-level statistics below mean anything at all.
    has_game_id = bool(getattr(data, "has_game_id", False))
    game_id = getattr(data, "game_id", None)
    root_value = getattr(data, "root_value", None)

    games = None
    if has_game_id and game_id is not None:
        games = int(np.unique(game_id).size)

    report: dict[str, object] = {
        "dataset": str(path),
        "ruleset": header.ruleset_name,
        "records": len(data),
        "games": games,
        "has_game_id": has_game_id,
        "policy": {"total": policy_stats(data.policy), "bins": {}},
        "value": {"total": value_stats(data.result, data.margin), "bins": {}},
    }
    if has_game_id and root_value is not None:
        report["search_value"] = {"total": search_value_stats(root_value, data.result)}

    for label, lo, hi in PLY_BINS:
        mask = (data.ply >= lo) & (data.ply < hi)
        report["policy"]["bins"][label] = policy_stats(data.policy[mask])  # type: ignore[index]
        report["value"]["bins"][label] = value_stats(data.result[mask], data.margin[mask])  # type: ignore[index]

    return report


def print_report(report: dict[str, object]) -> None:
    """Print the human-readable summary this tool is normally run for."""
    policy = report["policy"]  # type: ignore[assignment]
    value = report["value"]  # type: ignore[assignment]
    pol = policy["total"]
    val = value["total"]

    print(f"fichero      : {report['dataset']}")
    print(f"reglamento   : {report['ruleset']}")
    print(f"posiciones   : {report['records']:,}")
    games = report["games"]
    if games:
        print(f"partidas     : {games:,}  ({report['records'] / games:.1f} posiciones por partida)")
    else:
        print("partidas     : n/d (fichero .tkds v1, sin game_id)")

    print()
    print("objetivo de politica")
    print(f"  entropia media   : {pol['entropy_nats']:.4f} nats   (maximo con 9 jugadas: {math.log(9):.4f})")
    print(f"  mediana / p90    : {pol['entropy_p50']:.4f} / {pol['entropy_p90']:.4f}")
    print(f"  soporte medio    : {pol['support']:.3f} de 9 casillas con masa")
    print(f"  one-hot exacto   : {pol['one_hot_share'] * 100:.2f} % de las posiciones")
    for label, _, _ in PLY_BINS:
        b = policy["bins"][label]
        if b["n"]:
            print(
                f"    {label:<30} entropia {b['entropy_nats']:.4f}"
                f"  soporte {b['support']:.2f}"
                f"  one-hot {b['one_hot_share'] * 100:5.2f} %"
            )

    print()
    print("objetivo de valor")
    print(
        f"  victorias / tablas / derrotas : "
        f"{val['win_share'] * 100:.2f} / {val['draw_share'] * 100:.2f} / {val['loss_share'] * 100:.2f} %"
    )
    print(f"  |margen| medio                : {val['abs_margin_mean']:.2f} piedras")

    if "search_value" in report:
        sv = report["search_value"]["total"]  # type: ignore[index]
        corr = sv["corr_with_result"]
        print()
        print("valor de la busqueda (root_value, .tkds v2)")
        print(f"  |root_value| medio            : {sv['root_value_abs_mean']:.4f}")
        print(f"  correlacion con el resultado  : {corr:.4f}" if corr is not None else "  correlacion : n/d")
        print(f"  MAE contra el resultado       : {sv['mae_vs_result']:.4f}")
        print(f"  coincidencia de signo         : {sv['sign_agreement'] * 100:.2f} %")


def main() -> None:
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument("--dataset", required=True, help="Ruta a un fichero .tkds de autojuego")
    parser.add_argument("--json", default=None, help="Si se da, escribe el informe completo en ese fichero")
    args = parser.parse_args()

    report = build_report(Path(args.dataset))
    print_report(report)

    if args.json:
        Path(args.json).write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
        print(f"\ninforme completo en {args.json}")


if __name__ == "__main__":
    main()
