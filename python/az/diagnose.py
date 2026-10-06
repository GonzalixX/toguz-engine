"""Cheap offline diagnostics for a self-play `.tksp` dataset (Fase 7, Bloque B).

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
* **search value** (`.tksp` v2 only): how well `root_value` -- the search's
  own value at the position -- agrees with the eventual result. A value head
  trained on the result alone learns from a label that is constant across a
  whole game; how much extra signal a mixed result/search target could carry
  is bounded by how much these two disagree.

Usage:

    cd python/az && uv run python diagnose.py \
        --dataset ../../data/datasets/kazakh/selfplay-p7b.tksp

`--net <file.safetensors>` (roadmap 3.8, step 0) adds a second, independent
diagnosis: whether the NNUE input encoding (`crates/tk-nnue/src/encoding.rs`,
`docs/nnue-encoding.md`) degrades on pits holding more than 6 stones -- the
"7 or more" overflow bucket of the per-pit one-hot -- separately from the
game-phase confound (an overflowing pit is more common late in a game, so a
plain per-ply loss curve cannot tell the two apart). It loads the network,
evaluates it over `--dataset`'s validation split exactly as `train_az.py`
defines it (`dataset.TkspWindow`, same cut criterion), and reports, within
each of `train_az.py`'s `PLY_BINS`, the policy cross-entropy loss, the
policy top-1 accuracy and the value loss (identical definitions to
`train_az.per_row_losses`/`row_stats`), split two ways:

    (a) by the stone count of the source pit of the target's argmax move
        (`<=6` vs `>6`);
    (b) by how many of the side to move's own pits hold more than 6 stones
        (`0`, `1-2`, `3-5`, `6-9`).

The stone counts themselves are not stored anywhere in a `.tksp` record
(only the encoded input vector is): `recover_pit_counts` below derives them
back out of the one-hot/normalised-count features, asserting the recovery
agrees with the one-hot wherever the one-hot alone already names the exact
count (`n <= 6`).

    cd python/az && uv run python diagnose.py \
        --dataset ../../data/datasets/kazakh/selfplay-v34-gen60.tksp \
        --net ../../data/nets/kazakh/v34-gen60.safetensors \
        --max-records 400000 --json out.json
"""

from __future__ import annotations

import argparse
import json
import math
from collections.abc import Sequence
from pathlib import Path

import numpy as np

from tkformats.selfplay_dataset import AZ_INPUT_LEN, INPUT_LEN, read_tksp, read_tksp_header

# Same bins `train_az.py` reports its validation metrics in, so a loss that
# looks odd in one place can be traced to a target that looks odd here.
PLY_BINS: tuple[tuple[str, int, int], ...] = (
    ("apertura (ply < 10)", 0, 10),
    ("medio juego (10 <= ply < 30)", 10, 30),
    ("final (ply >= 30)", 30, 1 << 30),
)

# Layout constants mirroring `crates/tk-nnue/src/encoding.rs` (source of
# truth: `docs/nnue-encoding.md`). Not importable from Rust, so mirrored
# here the same way `python/az/model.py`'s `INPUT_LEN` already is -- every
# ruleset this project trains on (`ADR 0021 D6`: kazakh only) has
# `pits_per_side == PITS_PER_ROW == 9`.
PITS_PER_ROW = 9
CANONICAL_PITS = 2 * PITS_PER_ROW
COUNT_BINS = 8
FEATURES_PER_PIT = 1 + COUNT_BINS + 1 + 1  # normalised count, one-hot, parity, in_row

# Bins for split (b): how many of the side to move's own `PITS_PER_ROW`
# pits hold more than 6 stones. `(label, lo, hi)`, half-open `[lo, hi)`.
OWN_OVERFLOW_BINS: tuple[tuple[str, int, int], ...] = (
    ("0", 0, 1),
    ("1-2", 1, 3),
    ("3-5", 3, 6),
    ("6-9", 6, PITS_PER_ROW + 1),
)


# Layout of the 407-wide `az` encoding (`docs/az-encoding.md`), the part this
# module reads: canonical pit `c` (0..9 = the side to move's row, 9..18 = the
# rival's) owns columns `c * AZ_PIT_FEATURES ..`, as `[count / initial_stones,
# one-hot bucket (COUNT_BINS columns: 0..=6 exact, 7 = "7 or more"), parity]`.
AZ_PIT_FEATURES = 1 + COUNT_BINS + 1

# `Ruleset::initial_stones` per `ruleset_tag` (`crates/tk-core/src/ruleset.rs`):
# the divisor of the 407-wide encoding's per-pit count. Mirrored here for the
# same reason `tkformats.selfplay_dataset.TOTAL_STONES` is: the `.tksp` file
# does not store it.
INITIAL_STONES = {0: 9, 1: 9, 2: 7, 3: 5}


def recover_pit_counts(
    inputs: np.ndarray, total_stones: float, *, initial_stones: float | None = None
) -> np.ndarray:
    """Recovers the exact stone count of every canonical pit from a batch of
    encoded inputs (`inputs`: `(N, INPUT_LEN)` from `tk_nnue::encoding::encode`
    or `(N, AZ_INPUT_LEN)` from the `az` encoding), dispatching on the width.
    Returns `(N, CANONICAL_PITS)` int64.

    **237 wide.** The first `CANONICAL_PITS * FEATURES_PER_PIT` columns are
    `CANONICAL_PITS` consecutive groups of `FEATURES_PER_PIT` features per
    canonical pit, in encoding order `[normalised_count, one_hot(COUNT_BINS),
    parity, in_row]`. `normalised_count` is `n / total_stones` written as an
    exact `f32`, so `round(normalised_count * total_stones)` recovers `n`
    exactly for *every* count -- including the "7 or more" overflow bucket
    (`bin == COUNT_BINS - 1`), which the one-hot alone cannot narrow down
    further than "`n >= 7`".

    **407 wide.** The groups are `AZ_PIT_FEATURES` wide (`[count /
    initial_stones, one_hot(COUNT_BINS), parity]`), so the count is
    `round(row[c * AZ_PIT_FEATURES] * initial_stones)`; `initial_stones` is
    required (`INITIAL_STONES[ruleset_tag]`) and `total_stones` is unused.

    In both layouts, for `n <= 6` (`bin < COUNT_BINS - 1`) the one-hot's argmax
    already names `n` exactly on its own; this function asserts the two agree
    there on every call, as a standing check that this recovery has not
    drifted from the encoding it mirrors.
    """
    n_records = inputs.shape[0]
    width = inputs.shape[1]
    if width == INPUT_LEN:
        features, scale = FEATURES_PER_PIT, float(total_stones)
    elif width == AZ_INPUT_LEN:
        if initial_stones is None:
            raise ValueError("initial_stones is required to recover pit counts from a 407-wide input")
        features, scale = AZ_PIT_FEATURES, float(initial_stones)
    else:
        raise ValueError(
            f"cannot recover pit counts from {width}-wide inputs "
            f"(expected {INPUT_LEN} or {AZ_INPUT_LEN})"
        )
    pit_features = inputs[:, : CANONICAL_PITS * features].reshape(
        n_records, CANONICAL_PITS, features
    )
    normalized = pit_features[:, :, 0].astype(np.float64)
    one_hot = pit_features[:, :, 1 : 1 + COUNT_BINS]
    bins = one_hot.argmax(axis=-1)
    counts = np.round(normalized * scale).astype(np.int64)

    exact_mask = bins < COUNT_BINS - 1
    if not np.array_equal(counts[exact_mask], bins[exact_mask]):
        raise AssertionError(
            "pit-count recovery disagrees with the one-hot bucket on a record where "
            "the exact count should already be recoverable from the one-hot alone -- "
            "recover_pit_counts no longer matches the encoding it mirrors "
            "(crates/tk-nnue/src/encoding.rs, docs/az-encoding.md)"
        )
    return counts


class _BinAccumulator:
    """Accumulates `n`, summed policy loss, summed policy top-1 correctness
    and summed value loss over however many batches `add` is called with,
    for one (phase, split-kind, bin) cell of the `--net` report."""

    def __init__(self) -> None:
        self.n = 0
        self.policy_loss_sum = 0.0
        self.value_loss_sum = 0.0
        self.top1_sum = 0.0

    def add(
        self,
        policy_loss: np.ndarray,
        value_loss: np.ndarray,
        top1: np.ndarray,
        mask: np.ndarray,
    ) -> None:
        """Adds the rows of one batch selected by `mask` (all three arrays
        and `mask` share the batch's row order)."""
        if not np.any(mask):
            return
        self.n += int(mask.sum())
        self.policy_loss_sum += float(policy_loss[mask].sum())
        self.value_loss_sum += float(value_loss[mask].sum())
        self.top1_sum += float(top1[mask].sum())

    def summary(self) -> dict[str, object]:
        """`None` fields (not `NaN`) on an empty cell, same convention as
        `train_az.LossAccumulator.summary`."""
        n = self.n
        return {
            "n": n,
            "policy_loss": (self.policy_loss_sum / n) if n > 0 else None,
            "policy_top1_acc": (self.top1_sum / n) if n > 0 else None,
            "value_loss": (self.value_loss_sum / n) if n > 0 else None,
        }


def evaluate_net(
    net_path: str | Path,
    dataset_paths: Sequence[str | Path],
    *,
    max_records: int | None = None,
    seed: int = 0,
    batch_size: int = 4096,
    val_fraction: float = 0.1,
    value_mix: float = 0.75,
    w_result: float = 1.0,
    device: str = "cpu",
) -> dict[str, object]:
    """Evaluates a trained `PolicyValueMarginNet` over `dataset_paths`'s
    validation split (`dataset.TkspWindow`, identical criterion to
    `train_az.py`), reporting policy loss/top-1 and value loss within each
    `train_az.PLY_BINS` phase, split by the source-pit stone count of the
    target's argmax move and by the side to move's own overflowing-pit
    count (see the module docstring).

    `max_records` subsamples the validation split uniformly at random
    (`seed`) instead of using every validation record, via
    `dataset.TkspWindow.val_split`'s own `max_records`/`seed` parameters --
    for speed on a validation split too large to scan whole in a
    diagnostic run. `value_mix`/`w_result` default to `0.75`/`1.0`, the
    settings that actually trained the current champion (`v34-gen60`,
    `experiments/log/2026-09-27-roadmap-3.4-v34-warm-start-campaign.md`),
    so the value loss reported here matches what that network was trained
    against unless overridden.

    Imports `torch`/`safetensors`/this package's own `dataset`/`model`/
    `train_az` modules lazily, so importing `diagnose` itself (the base,
    `--net`-less report) never requires `torch` to be installed.
    """
    import torch
    from safetensors.torch import load_file

    from dataset import TkspWindow
    from model import PolicyValueMarginNet, infer_architecture_from_state_dict, legal_pit_mask
    from tkformats.selfplay_dataset import TkspError
    from train_az import PLY_BINS as TRAIN_PLY_BINS
    from train_az import effective_legal, per_row_losses

    dev = torch.device(device)
    state_dict = load_file(str(net_path))
    hidden, res_blocks, input_len = infer_architecture_from_state_dict(state_dict)
    model = PolicyValueMarginNet(hidden=hidden, res_blocks=res_blocks, input_len=input_len).to(dev)
    model.load_state_dict(state_dict)
    model.eval()

    window = TkspWindow(list(dataset_paths), val_fraction=val_fraction, verify_checksum=False)
    # The network and the data must share one input width (237 NNUE or 407
    # `az`): the two encodings are unrelated column-wise.
    if window.input_len != input_len:
        raise TkspError(
            f"{net_path} is a {input_len}-wide network but the dataset(s) are "
            f"{window.input_len}-wide"
        )
    val_available = window.n_val()
    val_split = window.val_split(max_records=max_records, seed=seed)
    total_stones = float(window.total_stones)
    initial_stones = float(INITIAL_STONES[window.ruleset_tag])

    phase_labels = [label for label, _, _ in TRAIN_PLY_BINS]
    source_labels = ("<=6", ">6")
    overflow_labels = [label for label, _, _ in OWN_OVERFLOW_BINS]
    accs: dict[str, dict[str, dict[str, _BinAccumulator]]] = {
        phase: {
            "by_source_pit_count": {label: _BinAccumulator() for label in source_labels},
            "by_own_overflow_pits": {label: _BinAccumulator() for label in overflow_labels},
        }
        for phase in phase_labels
    }

    with torch.no_grad():
        for inputs, policy, result, margin, ply, root_value in val_split.iter_batches(
            batch_size, shuffle=False
        ):
            policy_logits, value, margin_pred = model(inputs.to(dev))
            legal = effective_legal(legal_pit_mask(inputs)).to(dev)
            policy_loss, value_loss, _margin_loss, _value_target = per_row_losses(
                policy_logits, value, margin_pred,
                policy.to(dev), result.to(dev), margin.to(dev), root_value.to(dev),
                total_stones, w_result, value_mix, legal,
            )
            # Top-1 among legal pits, as train_az.row_stats scores it.
            scored_logits = policy_logits.masked_fill(~legal, float("-inf"))
            top1 = (scored_logits.argmax(dim=-1) == policy.to(dev).argmax(dim=-1)).float()

            policy_loss_np = policy_loss.detach().cpu().numpy()
            value_loss_np = value_loss.detach().cpu().numpy()
            top1_np = top1.detach().cpu().numpy()
            ply_np = ply.numpy()

            inputs_np = inputs.numpy()
            policy_np = policy.numpy()
            pit_counts = recover_pit_counts(
                inputs_np, total_stones, initial_stones=initial_stones
            )
            own_counts = pit_counts[:, :PITS_PER_ROW]

            source_idx = policy_np.argmax(axis=1)
            source_count = own_counts[np.arange(own_counts.shape[0]), source_idx]
            own_overflow = (own_counts > 6).sum(axis=1)

            for label, lo, hi in TRAIN_PLY_BINS:
                phase_mask = (ply_np >= lo) & (ply_np < hi)
                if not np.any(phase_mask):
                    continue
                bins = accs[label]
                bins["by_source_pit_count"]["<=6"].add(
                    policy_loss_np, value_loss_np, top1_np, phase_mask & (source_count <= 6)
                )
                bins["by_source_pit_count"][">6"].add(
                    policy_loss_np, value_loss_np, top1_np, phase_mask & (source_count > 6)
                )
                for ob_label, ob_lo, ob_hi in OWN_OVERFLOW_BINS:
                    ob_mask = phase_mask & (own_overflow >= ob_lo) & (own_overflow < ob_hi)
                    bins["by_own_overflow_pits"][ob_label].add(
                        policy_loss_np, value_loss_np, top1_np, ob_mask
                    )

    return {
        "net": str(net_path),
        "dataset": [str(p) for p in dataset_paths],
        "val_records_available": val_available,
        "val_records_used": len(val_split),
        "value_mix": value_mix,
        "w_result": w_result,
        "phases": {
            phase: {
                split_kind: {label: acc.summary() for label, acc in bins.items()}
                for split_kind, bins in accs[phase].items()
            }
            for phase in phase_labels
        },
    }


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

    # `.tksp` v1 files carry none of the v2 per-record fields, and the reader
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
        print("partidas     : n/d (fichero .tksp v1, sin game_id)")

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
        print("valor de la busqueda (root_value, .tksp v2)")
        print(f"  |root_value| medio            : {sv['root_value_abs_mean']:.4f}")
        print(f"  correlacion con el resultado  : {corr:.4f}" if corr is not None else "  correlacion : n/d")
        print(f"  MAE contra el resultado       : {sv['mae_vs_result']:.4f}")
        print(f"  coincidencia de signo         : {sv['sign_agreement'] * 100:.2f} %")


def print_net_report(report: dict[str, object]) -> None:
    """Prints the `--net` overflow-vs-phase table (see the module docstring
    and `evaluate_net`)."""
    print()
    print("=" * 78)
    print(f"red             : {report['net']}")
    print(f"dataset         : {', '.join(report['dataset'])}")  # type: ignore[arg-type]
    print(
        f"validacion      : {report['val_records_used']:,} de "
        f"{report['val_records_available']:,} registros usados"
    )
    print(f"value_mix={report['value_mix']}  w_result={report['w_result']}")

    for phase, splits in report["phases"].items():  # type: ignore[union-attr]
        print()
        print(phase)
        print("  por cuenta de piedras del hoyo origen de la jugada objetivo:")
        for label, s in splits["by_source_pit_count"].items():
            if s["n"]:
                print(
                    f"    hoyo {label:>4} piedras   n={s['n']:>9,}"
                    f"   policy_loss={s['policy_loss']:.4f}"
                    f"   policy_top1={s['policy_top1_acc']:.3f}"
                    f"   value_loss={s['value_loss']:.4f}"
                )
            else:
                print(f"    hoyo {label:>4} piedras   n=0 (sin datos)")
        print("  por numero de hoyos propios con mas de 6 piedras:")
        for label, s in splits["by_own_overflow_pits"].items():
            if s["n"]:
                print(
                    f"    hoyos>6 = {label:<4}       n={s['n']:>9,}"
                    f"   policy_loss={s['policy_loss']:.4f}"
                    f"   policy_top1={s['policy_top1_acc']:.3f}"
                    f"   value_loss={s['value_loss']:.4f}"
                )
            else:
                print(f"    hoyos>6 = {label:<4}       n=0 (sin datos)")


def main() -> None:
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument("--dataset", required=True, help="Ruta a un fichero .tksp de autojuego")
    parser.add_argument("--json", default=None, help="Si se da, escribe el informe completo en ese fichero")
    parser.add_argument(
        "--net",
        default=None,
        help=(
            "Ruta a un .safetensors entrenado (roadmap 3.8, paso 0). Si se da, ademas del "
            "informe habitual evalua esa red sobre el split de validacion de --dataset "
            "(la particion exacta de train_az.py) y desglosa, por fase de partida (los "
            "mismos PLY_BINS de train_az.py), la perdida de politica, el acierto top-1 de "
            "politica y la perdida de valor segun (a) la cuenta de piedras del hoyo origen "
            "de la jugada objetivo (<=6 frente a >6) y (b) cuantos hoyos propios de quien "
            "mueve tienen mas de 6 piedras (0, 1-2, 3-5, 6-9) -- ver evaluate_net."
        ),
    )
    parser.add_argument(
        "--max-records",
        type=int,
        default=None,
        help="Submuestrea la validacion de --net a lo sumo a este numero de registros (semilla --seed)",
    )
    parser.add_argument("--seed", type=int, default=0, help="Semilla del submuestreo de --max-records (--net)")
    parser.add_argument(
        "--val-fraction",
        type=float,
        default=0.1,
        help="Fraccion de validacion para --net, igual criterio que train_az.py --val-fraction",
    )
    parser.add_argument(
        "--value-mix",
        type=float,
        default=0.75,
        help=(
            "Mezcla de root_value en el objetivo de valor para --net, igual que "
            "train_az.py --value-mix (0.75 es lo que entreno a la campeona v34-gen60)"
        ),
    )
    parser.add_argument(
        "--w-result",
        type=float,
        default=1.0,
        help="Peso del resultado puro en el objetivo de valor para --net, igual que train_az.py --w-result",
    )
    parser.add_argument("--batch-size", type=int, default=4096, help="Tamano de lote de la evaluacion (--net)")
    parser.add_argument("--device", default="cpu", help="Dispositivo torch para --net (\"cpu\" o \"cuda\")")
    args = parser.parse_args()

    report = build_report(Path(args.dataset))
    print_report(report)

    if args.net is not None:
        net_report = evaluate_net(
            args.net,
            [args.dataset],
            max_records=args.max_records,
            seed=args.seed,
            batch_size=args.batch_size,
            val_fraction=args.val_fraction,
            value_mix=args.value_mix,
            w_result=args.w_result,
            device=args.device,
        )
        report["net_diagnosis"] = net_report
        print_net_report(net_report)

    if args.json:
        Path(args.json).write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
        print(f"\ninforme completo en {args.json}")


if __name__ == "__main__":
    main()
