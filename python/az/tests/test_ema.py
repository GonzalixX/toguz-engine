"""Tests for `--ema-decay` (roadmap 3.7): an exponential moving average of
the model's weights and buffers, kept alongside the raw ones during
training and exported as `<out>.safetensors`.

EMA is always on -- `--ema-decay` is a hyperparameter (default `0.9995`),
not a switch (ADR 0021 D7, measured +14.5 [+3.6, +25.4] Elo over the raw
weights at `nodes=1000`, 600 pairs,
`experiments/results/2026-09-27-ema-vs-raw-n1000.json`).

Reuses the same hand-written `.tksp` layout as `test_train_stats.py`
(`_pack_record`/`_write_tksp`) so this file does not depend on any compiled
binary or real dataset either.
"""

from __future__ import annotations

import argparse
import json
import struct
import zlib
from pathlib import Path

import numpy as np
import pytest
import torch
from safetensors.torch import load_file
from torch.optim.swa_utils import AveragedModel, get_ema_multi_avg_fn

from tkformats.selfplay_dataset import (
    FORMAT_VERSION_V1,
    HEADER_LEN,
    INPUT_LEN,
    MAGIC,
    POLICY_LEN,
    RECORD_LEN_V1,
)
from train_az import train

_HEADER_STRUCT = struct.Struct("<4sIBIIQI")
_RULESET_TAG = 3  # bestemshi -> total_stones = 50

_PLY_CYCLE = [5, 15, 35]


def _pack_record(row: int) -> bytes:
    input_values = np.array([row * 0.01 + i * 0.001 for i in range(INPUT_LEN)], dtype="<f4")
    policy_values = np.zeros(POLICY_LEN, dtype="<f4")
    policy_values[row % POLICY_LEN] = 1.0
    result = 1 if row % 2 == 0 else -1
    margin = (row % 21) - 10
    ply = _PLY_CYCLE[row % len(_PLY_CYCLE)]
    body = input_values.tobytes() + policy_values.tobytes()
    body += struct.pack("<hhH", result, margin, ply)
    assert len(body) == RECORD_LEN_V1
    return body


def _write_tksp(path: Path, records: list[bytes]) -> None:
    body = b"".join(records)
    checksum = zlib.crc32(body) & 0xFFFFFFFF
    header = _HEADER_STRUCT.pack(
        MAGIC, FORMAT_VERSION_V1, _RULESET_TAG, INPUT_LEN, POLICY_LEN, len(records), checksum
    )
    assert len(header) == HEADER_LEN
    path.write_bytes(header + body)


def _base_args(dataset_path: Path, out: Path, **overrides) -> argparse.Namespace:
    args = argparse.Namespace(
        dataset=[str(dataset_path)],
        out=str(out),
        stats=None,
        val_fraction=0.25,
        epochs=3,
        batch_size=1024,
        lr=1e-2,
        patience=5,
        hidden=[8, 8],
        res_blocks=None,
        w_policy=1.0,
        w_value=1.0,
        w_margin=0.1,
        w_result=0.0,
        value_mix=0.0,
        init=None,
        window_max_records=None,
        seed=0,
        device="cpu",
        weight_decay=0.01,
        lr_schedule="constant",
        ema_decay=0.9995,
        margin_scale=1.0,
        margin_huber=False,
        select_on="total",
        late_ply=30,
        late_keep=1.0,
        samples_per_new_row=None,
        mask_illegal_policy=False,
    )
    for key, value in overrides.items():
        setattr(args, key, value)
    return args


def test_ema_matches_closed_form_after_k_steps() -> None:
    """`AveragedModel(multi_avg_fn=get_ema_multi_avg_fn(decay))`, the API
    `train_az.py` uses, must follow the textbook EMA recurrence: the first
    call to `update_parameters` (`n_averaged == 0`) *copies* the model's
    current value exactly (`ema_1 = W_1`, "`W_0^EMA = W_0^model`" in the
    function's own docstring, where its "step 0" is this feature's first
    update, not construction time), and every following call blends
    (`ema_{t+1} = decay * ema_t + (1 - decay) * W_{t+1}`). This does not
    exercise `train_az.py` at all -- it pins down the semantics of the
    third-party building block the feature is built on, on a toy model with
    a single scalar weight driven to known values step by step.
    """
    decay = 0.9
    model = torch.nn.Linear(1, 1, bias=False)
    with torch.no_grad():
        model.weight.fill_(1.0)

    ema_model = AveragedModel(model, multi_avg_fn=get_ema_multi_avg_fn(decay), use_buffers=True)
    # At construction (before any `update_parameters` call) the EMA is a
    # plain deepcopy of the model, matching it exactly.
    assert ema_model.module.weight.item() == pytest.approx(1.0)

    # W_t = 1 + t for t = 1..5 (an arbitrary deterministic sequence, not tied
    # to any real gradient step). Each value is set right before the
    # matching `update_parameters` call, the same order `train_az.py` uses
    # (optimizer.step() then ema_model.update_parameters(model)).
    weights = []
    for step in range(1, 6):
        with torch.no_grad():
            model.weight.fill_(1.0 + step)
        ema_model.update_parameters(model)
        weights.append(1.0 + step)

    expected = weights[0]
    for w in weights[1:]:
        expected = decay * expected + (1.0 - decay) * w

    assert ema_model.module.weight.item() == pytest.approx(expected, rel=1e-6)


def test_ema_writes_the_averaged_weights_and_both_metric_series(tmp_path: Path) -> None:
    """`<out>.safetensors` carries the EMA weights (distinct from the raw
    ones still saved inside `<out>.pt`), `<out>.train.json`'s per-epoch
    series carries both the raw and the EMA validation metrics clearly
    labelled, and there is no separate `<out>.raw.safetensors` (the raw
    weights stay only in `<out>.pt`, roadmap 3.7).
    """
    dataset_path = tmp_path / "toy.tksp"
    _write_tksp(dataset_path, [_pack_record(row) for row in range(40)])

    out_prefix = tmp_path / "toy-net"
    # `batch_size` well below the training split's size so several optimizer
    # (and EMA) updates happen per epoch, across several epochs: the first
    # `update_parameters` call *copies* the model exactly (see
    # `test_ema_matches_closed_form_after_k_steps`), so a run with only one
    # update per epoch could pick that literal copy as its "best" epoch and
    # this test's very premise (EMA blends distinct weights) would not hold.
    args = _base_args(
        dataset_path, out_prefix, ema_decay=0.9, epochs=6, patience=10, batch_size=8,
    )

    train(args)

    ema_path = out_prefix.with_suffix(".safetensors")
    assert ema_path.exists()
    assert not out_prefix.with_suffix(".raw.safetensors").exists()

    ema_tensors = load_file(str(ema_path))
    raw_state_dict = torch.load(
        out_prefix.with_suffix(".pt"), map_location="cpu", weights_only=False
    )["state_dict"]
    assert set(raw_state_dict.keys()) == set(ema_tensors.keys())
    # The EMA blends several distinct epochs' weights together (decay=0.9,
    # several optimizer steps per epoch), so it must not be bit-identical to
    # the raw best-epoch weights -- otherwise the averaging would not
    # actually be doing anything.
    assert not torch.equal(raw_state_dict["trunk.0.weight"], ema_tensors["trunk.0.weight"])

    stats = json.loads(out_prefix.with_suffix(".train.json").read_text(encoding="utf-8"))
    assert stats["metadata"]["args"]["ema_decay"] == 0.9
    assert "raw_safetensors" not in stats["outputs"]
    assert stats["outputs"]["safetensors"] == str(ema_path)

    assert isinstance(stats["best_epoch"]["ema_val_loss"], float)

    for epoch_record in stats["epochs"]:
        val_ema_total = epoch_record["val_ema"]["total"]
        for key in (
            "loss",
            "policy_loss",
            "value_loss",
            "margin_loss",
            "policy_top1_acc",
            "value_mae_stones",
            "margin_mae_stones",
        ):
            assert isinstance(val_ema_total[key], float)
        # Both series exist side by side -- neither one replaces the other.
        assert isinstance(epoch_record["val"]["total"]["loss"], float)


def test_ema_selects_best_epoch_by_its_own_val_loss(tmp_path: Path) -> None:
    """With EMA on, best-epoch selection and early stopping use the EMA's
    validation loss, not the raw one -- `best_epoch["epoch"]` must match the
    argmin of the recorded `val_ema` series, which need not coincide with
    the argmin of the raw `val` series.
    """
    dataset_path = tmp_path / "toy.tksp"
    _write_tksp(dataset_path, [_pack_record(row) for row in range(40)])

    out_prefix = tmp_path / "toy-net"
    args = _base_args(dataset_path, out_prefix, ema_decay=0.9, epochs=4, patience=10)

    train(args)

    stats = json.loads(out_prefix.with_suffix(".train.json").read_text(encoding="utf-8"))
    ema_losses = [e["val_ema"]["total"]["loss"] for e in stats["epochs"]]
    expected_best_epoch = 1 + ema_losses.index(min(ema_losses))

    assert stats["best_epoch"]["epoch"] == expected_best_epoch
    assert stats["best_epoch"]["ema_val_loss"] == pytest.approx(min(ema_losses))


def test_ema_init_warm_starts_both_copies(tmp_path: Path) -> None:
    """`--init` together with `--ema-decay` initialises both the raw and the
    EMA copy from the same checkpoint: with the optimizer patched to a
    no-op, the very first EMA validation loss must equal the raw one
    (both are the untouched seed net at that point).
    """
    from safetensors.torch import save_file

    from model import PolicyValueMarginNet

    dataset_path = tmp_path / "toy.tksp"
    _write_tksp(dataset_path, [_pack_record(row) for row in range(40)])

    torch.manual_seed(7)
    seed_net = PolicyValueMarginNet(hidden=(8, 8))
    seed_path = tmp_path / "seed.safetensors"
    save_file(seed_net.state_dict(), str(seed_path))

    out_prefix = tmp_path / "warm-net"
    args = _base_args(
        dataset_path, out_prefix, init=str(seed_path), hidden=[8, 8],
        ema_decay=0.9, epochs=1,
    )

    original_step = torch.optim.AdamW.step
    torch.optim.AdamW.step = lambda self, *a, **k: None  # no-op: weights never move
    try:
        train(args)
    finally:
        torch.optim.AdamW.step = original_step

    stats = json.loads(out_prefix.with_suffix(".train.json").read_text(encoding="utf-8"))
    epoch_record = stats["epochs"][0]
    assert epoch_record["val"]["total"]["loss"] == pytest.approx(
        epoch_record["val_ema"]["total"]["loss"], rel=1e-5
    )
