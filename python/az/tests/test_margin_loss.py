"""Roadmap 3.14: the margin loss (scale `MARGIN_SCALE`, Huber), selection on
policy+value, the stones-valued export, and the loss-share and target-entropy
logging.

Everything runs on tiny synthetic tensors or a 40-record synthetic dataset;
nothing is trained beyond a couple of epochs of a 4-unit network.
"""

from __future__ import annotations

import argparse
import json
import math
import struct
import zlib
from pathlib import Path

import numpy as np
import pytest
import torch
import torch.nn.functional as F
from safetensors.torch import load_file

from export import export_checkpoint, export_state_dict
from model import AZ_INPUT_LEN, POLICY_LEN, PolicyValueMarginNet
from tkformats.selfplay_dataset import (
    FORMAT_VERSION_V2,
    HEADER_LEN,
    MAGIC,
    record_len,
)
from train_az import (
    MARGIN_SCALE,
    LossAccumulator,
    per_row_losses,
    policy_entropy,
    row_stats,
    selection_value,
    train,
)

TOTAL_STONES = 50.0


def _batch(n: int = 6) -> dict[str, torch.Tensor]:
    gen = torch.Generator().manual_seed(7)
    target_policy = torch.softmax(torch.randn(n, POLICY_LEN, generator=gen), dim=-1)
    return {
        "policy_logits": torch.randn(n, POLICY_LEN, generator=gen),
        "value": torch.tanh(torch.randn(n, 1, generator=gen)),
        "margin": torch.randn(n, 1, generator=gen) * 10.0,
        "target_policy": target_policy,
        "target_result": torch.tensor([1.0, -1.0, 0.0, 1.0, -1.0, 0.0])[:n],
        "target_margin": torch.tensor([30.0, -12.0, 0.0, 7.0, -40.0, 3.0])[:n],
        "target_root_value": torch.zeros(n),
    }


def _losses(b: dict[str, torch.Tensor], **kwargs: object):
    return per_row_losses(
        b["policy_logits"], b["value"], b["margin"], b["target_policy"],
        b["target_result"], b["target_margin"], b["target_root_value"],
        TOTAL_STONES, 1.0, 0.0, torch.ones_like(b["policy_logits"], dtype=torch.bool), **kwargs,
    )


def test_margin_loss_is_huber_on_the_scaled_target() -> None:
    b = _batch()
    policy_loss, value_loss, margin_loss, value_target = _losses(b)

    log_probs = b["policy_logits"] - torch.logsumexp(b["policy_logits"], dim=-1, keepdim=True)
    assert torch.equal(policy_loss, -(b["target_policy"] * log_probs).sum(dim=-1))
    assert torch.equal(value_loss, (b["value"].squeeze(-1) - value_target) ** 2)
    assert MARGIN_SCALE == 12.0
    torch.testing.assert_close(
        margin_loss,
        F.huber_loss(
            b["margin"].squeeze(-1), b["target_margin"] / MARGIN_SCALE,
            reduction="none", delta=1.0,
        ),
    )


def test_huber_matches_known_numbers() -> None:
    # Prediction 0 everywhere; scaled targets 0.5, 3.0, -4.0 (scale 12 on 6, 36, -48).
    n = 3
    margin = torch.zeros(n, 1)
    target_margin = torch.tensor([6.0, 36.0, -48.0])
    _, _, margin_loss, _ = per_row_losses(
        torch.zeros(n, POLICY_LEN), torch.zeros(n, 1), margin,
        torch.full((n, POLICY_LEN), 1.0 / POLICY_LEN), torch.zeros(n), target_margin,
        torch.zeros(n), TOTAL_STONES, 1.0, 0.0, torch.ones(n, POLICY_LEN, dtype=torch.bool),
    )
    # |e| <= 1: 0.5 e^2 = 0.125; |e| > 1: |e| - 0.5.
    torch.testing.assert_close(margin_loss, torch.tensor([0.125, 2.5, 3.5]))
    torch.testing.assert_close(
        margin_loss,
        F.huber_loss(margin.squeeze(-1), target_margin / MARGIN_SCALE, reduction="none", delta=1.0),
    )


def test_margin_mae_stays_in_stones() -> None:
    n = 2
    # The head predicts 1.0 and -2.0 in units of 12 stones.
    stats = row_stats(
        torch.zeros(n, POLICY_LEN), torch.zeros(n, 1), torch.tensor([[1.0], [-2.0]]),
        torch.full((n, POLICY_LEN), 1.0 / POLICY_LEN), torch.zeros(n),
        torch.tensor([10.0, -20.0]), torch.zeros(n), TOTAL_STONES, 1.0, 0.0,
        1.0, 1.0, 0.15, torch.ones(n, POLICY_LEN, dtype=torch.bool),
    )
    torch.testing.assert_close(stats["margin_abs_err_stones"], torch.tensor([2.0, 4.0]))


def test_value_mae_is_in_value_units_not_stones() -> None:
    """Roadmap §6: with `w_result = 1` the value target is the result in
    [-1, 1]; its MAE must not be multiplied by total_stones.
    """
    n = 2
    stats = row_stats(
        torch.zeros(n, POLICY_LEN), torch.tensor([[0.5], [-0.25]]), torch.zeros(n, 1),
        torch.full((n, POLICY_LEN), 1.0 / POLICY_LEN), torch.tensor([1.0, -1.0]),
        torch.zeros(n), torch.zeros(n), 162.0, 1.0, 0.0, 1.0, 1.0, 0.01,
        torch.ones(n, POLICY_LEN, dtype=torch.bool),
    )
    torch.testing.assert_close(stats["value_abs_err"], torch.tensor([0.5, 0.75]))
    acc = LossAccumulator()
    acc.add(stats)
    summary = acc.summary(with_metrics=True)
    assert summary["value_mae"] == 0.625
    assert "value_mae_stones" not in summary and "margin_mae_stones" in summary


def test_selection_value_ignores_the_margin_term() -> None:
    total = {"loss": 9.0, "policy_loss": 1.1, "value_loss": 0.20, "margin_loss": 5.0}
    assert selection_value(total, 2.0, 3.0) == 2.0 * 1.1 + 3.0 * 0.20


def test_entropy_of_one_hot_and_uniform_targets() -> None:
    one_hot = torch.zeros(1, POLICY_LEN)
    one_hot[0, 4] = 1.0
    uniform = torch.full((1, POLICY_LEN), 1.0 / POLICY_LEN)
    assert policy_entropy(one_hot).item() == 0.0
    assert abs(policy_entropy(uniform).item() - math.log(POLICY_LEN)) < 1e-6


def test_shares_sum_to_one_and_entropy_is_averaged() -> None:
    b = _batch()
    stats = row_stats(
        b["policy_logits"], b["value"], b["margin"], b["target_policy"], b["target_result"],
        b["target_margin"], b["target_root_value"], TOTAL_STONES, 1.0, 0.0,
        1.0, 1.0, 0.01, torch.ones_like(b["policy_logits"], dtype=torch.bool),
    )
    acc = LossAccumulator()
    acc.add(stats)
    summary = acc.summary(with_metrics=True)
    total = summary["policy_share"] + summary["value_share"] + summary["margin_share"]
    assert abs(total - 1.0) < 1e-6
    assert abs(summary["policy_target_entropy"] - policy_entropy(b["target_policy"]).mean().item()) < 1e-6


def test_export_scales_the_margin_head_back_to_stones(tmp_path: Path) -> None:
    torch.manual_seed(0)
    hidden = (16, 8)
    scale = 12.0
    model = PolicyValueMarginNet(hidden=hidden)
    model.eval()
    x = torch.randn(5, AZ_INPUT_LEN)
    with torch.no_grad():
        _, value_in_training, margin_in_training = model(x)

    out_path = tmp_path / "scaled.safetensors"
    export_state_dict(model.state_dict(), hidden, out_path, margin_scale=scale)

    reloaded = PolicyValueMarginNet(hidden=hidden)
    reloaded.load_state_dict(load_file(str(out_path)))
    reloaded.eval()
    with torch.no_grad():
        _, value_out, margin_out = reloaded(x)
    torch.testing.assert_close(margin_out, scale * margin_in_training)
    torch.testing.assert_close(value_out, value_in_training)

    # The caller's state dict is not mutated, and scale 1.0 is the identity.
    plain = tmp_path / "plain.safetensors"
    export_state_dict(model.state_dict(), hidden, plain)
    torch.testing.assert_close(
        load_file(str(plain))["margin_head.weight"], model.state_dict()["margin_head.weight"]
    )


def test_export_checkpoint_reads_margin_scale_from_the_config(tmp_path: Path) -> None:
    torch.manual_seed(1)
    hidden = (8,)
    model = PolicyValueMarginNet(hidden=hidden)
    checkpoint = tmp_path / "ckpt.pt"
    torch.save(
        {"state_dict": model.state_dict(), "config": {"hidden": [8], "margin_scale": 4.0}},
        checkpoint,
    )
    out_path = tmp_path / "ckpt.safetensors"
    export_checkpoint(checkpoint, out_path)
    tensors = load_file(str(out_path))
    torch.testing.assert_close(
        tensors["margin_head.bias"], 4.0 * model.state_dict()["margin_head.bias"]
    )


# -- train(): end to end on a tiny synthetic dataset ------------------------

_HEADER_STRUCT = struct.Struct("<4sIBIIQI")


def _record(row: int) -> bytes:
    inputs = np.array([row * 0.01 + i * 0.001 for i in range(AZ_INPUT_LEN)], dtype="<f4")
    policy = np.zeros(POLICY_LEN, dtype="<f4")
    policy[row % POLICY_LEN] = 1.0
    body = inputs.tobytes() + policy.tobytes()
    body += struct.pack("<hhH", 1 if row % 2 == 0 else -1, (row % 21) - 10, row % 40)
    body += struct.pack("<IhB", row, ((row * 37) % 2001) - 1000, 0)
    assert len(body) == record_len(FORMAT_VERSION_V2, AZ_INPUT_LEN)
    return body


def _write_dataset(path: Path, n: int = 40) -> None:
    body = b"".join(_record(r) for r in range(n))
    header = _HEADER_STRUCT.pack(
        MAGIC, FORMAT_VERSION_V2, 3, AZ_INPUT_LEN, POLICY_LEN, n, zlib.crc32(body) & 0xFFFFFFFF
    )
    assert len(header) == HEADER_LEN
    path.write_bytes(header + body)


def _args(dataset: Path, out: Path, **overrides: object) -> argparse.Namespace:
    values: dict[str, object] = dict(
        dataset=[str(dataset)], out=str(out), stats=None, val_fraction=0.25, epochs=2,
        batch_size=1024, lr=1e-2, patience=5, hidden=[4], res_blocks=None, w_policy=1.0,
        w_value=1.0, w_margin=0.15, w_result=1.0, value_mix=0.0, init=None,
        window_max_records=None, seed=0, device="cpu", weight_decay=0.01,
        lr_schedule="constant", ema_decay=0.9,
    )
    values.update(overrides)
    return argparse.Namespace(**values)


def test_train_logs_shares_and_entropy(tmp_path: Path) -> None:
    dataset_path = tmp_path / "toy.tksp"
    _write_dataset(dataset_path)
    out = tmp_path / "toy-net"
    train(_args(dataset_path, out))

    stats = json.loads(out.with_suffix(".train.json").read_text(encoding="utf-8"))
    meta_args = stats["metadata"]["args"]
    assert "margin_scale" not in meta_args and "select_on" not in meta_args

    # Selection ran on w_policy * policy + w_value * value of the EMA.
    selection = [
        1.0 * e["val_ema"]["total"]["policy_loss"] + 1.0 * e["val_ema"]["total"]["value_loss"]
        for e in stats["epochs"]
    ]
    assert stats["best_epoch"]["selection_loss"] == min(selection)
    assert stats["best_epoch"]["epoch"] == int(np.argmin(selection)) + 1

    for epoch in stats["epochs"]:
        for key in ("val", "val_ema"):
            total = epoch[key]["total"]
            shares = total["policy_share"] + total["value_share"] + total["margin_share"]
            assert abs(shares - 1.0) < 1e-6
            # One-hot targets in the synthetic data.
            assert abs(total["policy_target_entropy"]) < 1e-9
            assert "margin_loss" in total and "loss" in total  # existing keys kept

    checkpoint = torch.load(out.with_suffix(".pt"), map_location="cpu", weights_only=False)
    assert checkpoint["config"]["margin_scale"] == 12.0


def test_train_exports_the_margin_head_in_stones(tmp_path: Path) -> None:
    """The checkpoint records the scale; re-exporting it scales the head back."""
    dataset_path = tmp_path / "toy.tksp"
    _write_dataset(dataset_path)
    out = tmp_path / "scaled-net"
    train(_args(dataset_path, out))
    assert out.with_suffix(".safetensors").exists()

    checkpoint = torch.load(out.with_suffix(".pt"), map_location="cpu", weights_only=False)
    assert checkpoint["config"]["margin_scale"] == MARGIN_SCALE
    exported = tmp_path / "re-exported.safetensors"
    export_checkpoint(out.with_suffix(".pt"), exported)
    tensors = load_file(str(exported))
    for name in ("margin_head.weight", "margin_head.bias"):
        torch.testing.assert_close(
            tensors[name], MARGIN_SCALE * checkpoint["state_dict"][name]
        )


def test_init_divides_the_margin_head_by_the_scale_so_a_no_op_round_trips(tmp_path: Path) -> None:
    """`--init` carries stones; training runs in units of S; the export is stones
    again. With lr = 0 the exported net must equal the one loaded.
    """
    torch.manual_seed(3)
    model = PolicyValueMarginNet(hidden=(4,))
    init_path = tmp_path / "init.safetensors"
    export_state_dict(model.state_dict(), (4,), init_path)

    dataset_path = tmp_path / "toy.tksp"
    _write_dataset(dataset_path)
    out = tmp_path / "warm"
    train(_args(
        dataset_path, out, init=str(init_path), lr=0.0, weight_decay=0.0, epochs=1,
    ))
    before = load_file(str(init_path))
    after = load_file(str(out.with_suffix(".safetensors")))
    for name in ("margin_head.weight", "margin_head.bias"):
        torch.testing.assert_close(after[name], before[name])


def test_train_rejects_zero_epochs(tmp_path: Path) -> None:
    dataset_path = tmp_path / "toy.tksp"
    _write_dataset(dataset_path)
    with pytest.raises(ValueError, match="--epochs"):
        train(_args(dataset_path, tmp_path / "out", epochs=0))
