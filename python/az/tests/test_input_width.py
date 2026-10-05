"""Tests for the two `az` input widths (roadmap 3.8): 237 (`INPUT_LEN`, the
NNUE encoding) and 407 (`AZ_INPUT_LEN`, the self-contained `az` encoding).
The width comes from the data: a window of one width trains a model of that
width, a window mixing widths is an error, and `--init` needs a checkpoint
of the window's width. Also covers the model's `input_len` and `diagnose.py`.

The `.tksp` files are packed by hand (format version 2, any width) so no
compiled binary or real dataset is needed.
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
from safetensors.torch import load_file, save_file

from dataset import TkspWindow
from model import (
    AZ_INPUT_LEN,
    INPUT_LEN,
    PolicyValueMarginNet,
    infer_architecture_from_state_dict,
)
from tkformats.selfplay_dataset import (
    FORMAT_VERSION_V2,
    HEADER_LEN,
    MAGIC,
    POLICY_LEN,
    TkspError,
)
from train_az import train

_HEADER_STRUCT = struct.Struct("<4sIBIIQI")
_RULESET_TAG = 3  # bestemshi -> total_stones = 50


def _pack_record(row: int, input_len: int) -> bytes:
    input_values = np.array([row * 0.01 + i * 0.001 for i in range(input_len)], dtype="<f4")
    policy_values = np.zeros(POLICY_LEN, dtype="<f4")
    policy_values[row % POLICY_LEN] = 1.0
    body = input_values.tobytes() + policy_values.tobytes()
    body += struct.pack("<hhH", 1 if row % 2 == 0 else -1, (row % 21) - 10, row % 40)
    body += struct.pack("<IhB", row // 5, 1000, 0)
    return body


def _write_tksp(path: Path, input_len: int, n: int = 40) -> Path:
    records = [_pack_record(row, input_len) for row in range(n)]
    body = b"".join(records)
    checksum = zlib.crc32(body) & 0xFFFFFFFF
    header = _HEADER_STRUCT.pack(
        MAGIC, FORMAT_VERSION_V2, _RULESET_TAG, input_len, POLICY_LEN, len(records), checksum
    )
    assert len(header) == HEADER_LEN
    path.write_bytes(header + body)
    return path


def _args(dataset: list[Path], out: Path, **overrides) -> argparse.Namespace:
    args = argparse.Namespace(
        dataset=[str(p) for p in dataset],
        out=str(out),
        stats=None,
        val_fraction=0.25,
        epochs=2,
        batch_size=16,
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
        ema_decay=0.9,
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


# --- model ------------------------------------------------------------------


@pytest.mark.parametrize("input_len", [INPUT_LEN, AZ_INPUT_LEN])
def test_model_input_width_is_inferred_from_the_first_layer(input_len: int) -> None:
    model = PolicyValueMarginNet(hidden=(8, 4), res_blocks=1, input_len=input_len)
    assert model.state_dict()["trunk.0.weight"].shape == (8, input_len)
    assert infer_architecture_from_state_dict(model.state_dict()) == ((8, 4), 1, input_len)
    policy, value, margin = model(torch.rand(3, input_len))
    assert policy.shape == (3, POLICY_LEN) and value.shape == (3, 1) and margin.shape == (3, 1)


def test_model_rejects_an_unsupported_input_width() -> None:
    assert AZ_INPUT_LEN == 407
    with pytest.raises(ValueError, match="input_len"):
        PolicyValueMarginNet(hidden=(8,), input_len=453)
    state_dict = PolicyValueMarginNet(hidden=(8,)).state_dict()
    state_dict["trunk.0.weight"] = torch.zeros(8, 300)
    with pytest.raises(ValueError, match="300"):
        infer_architecture_from_state_dict(state_dict)


# --- window -----------------------------------------------------------------


@pytest.mark.parametrize("input_len", [INPUT_LEN, AZ_INPUT_LEN])
def test_window_serves_its_files_width(tmp_path: Path, input_len: int) -> None:
    a = _write_tksp(tmp_path / "a.tksp", input_len)
    b = _write_tksp(tmp_path / "b.tksp", input_len)
    window = TkspWindow([a, b], val_fraction=0.25)
    assert window.input_len == input_len
    batch = next(window.train_split().iter_batches(1000, shuffle=False))
    assert batch[0].shape[1] == input_len


def test_window_mixing_widths_is_rejected(tmp_path: Path) -> None:
    narrow = _write_tksp(tmp_path / "narrow.tksp", INPUT_LEN)
    wide = _write_tksp(tmp_path / "wide.tksp", AZ_INPUT_LEN)
    with pytest.raises(TkspError, match="input_len mismatch") as excinfo:
        TkspWindow([narrow, wide])
    assert "narrow.tksp" in str(excinfo.value) and "wide.tksp" in str(excinfo.value)


# --- train_az.py ------------------------------------------------------------


@pytest.mark.parametrize("input_len", [INPUT_LEN, AZ_INPUT_LEN])
def test_train_builds_a_model_of_the_datasets_width(tmp_path: Path, input_len: int) -> None:
    data = _write_tksp(tmp_path / "data.tksp", input_len)
    out = tmp_path / "net"
    train(_args([data], out))

    tensors = load_file(str(out.with_suffix(".safetensors")))
    assert tensors["trunk.0.weight"].shape == (8, input_len)
    stats = json.loads(out.with_suffix(".train.json").read_text(encoding="utf-8"))
    assert stats["metadata"]["model"]["input_len"] == input_len
    assert stats["metadata"]["dataset"]["input_len"] == input_len
    checkpoint = torch.load(out.with_suffix(".pt"), weights_only=False)
    assert checkpoint["config"]["input_len"] == input_len


def test_train_rejects_a_mixed_width_window(tmp_path: Path) -> None:
    narrow = _write_tksp(tmp_path / "narrow.tksp", INPUT_LEN)
    wide = _write_tksp(tmp_path / "wide.tksp", AZ_INPUT_LEN)
    with pytest.raises(TkspError, match="input_len mismatch"):
        train(_args([wide, narrow], tmp_path / "out"))


@pytest.mark.parametrize(
    ("checkpoint_len", "data_len"), [(INPUT_LEN, AZ_INPUT_LEN), (AZ_INPUT_LEN, INPUT_LEN)]
)
def test_init_with_a_different_width_is_rejected(
    tmp_path: Path, checkpoint_len: int, data_len: int
) -> None:
    seed_path = tmp_path / "seed.safetensors"
    save_file(PolicyValueMarginNet(hidden=(8, 8), input_len=checkpoint_len).state_dict(), str(seed_path))
    data = _write_tksp(tmp_path / "data.tksp", data_len)
    with pytest.raises(ValueError, match=f"{checkpoint_len}-wide network"):
        train(_args([data], tmp_path / "out", init=str(seed_path), hidden=None))


@pytest.mark.parametrize("input_len", [INPUT_LEN, AZ_INPUT_LEN])
def test_init_with_the_same_width_warm_starts(tmp_path: Path, input_len: int) -> None:
    """lr = 0 and no weight decay: AdamW leaves every weight alone, so the
    exported EMA net is the seed, at the data's width."""
    torch.manual_seed(11)
    seed_net = PolicyValueMarginNet(hidden=(8, 8), input_len=input_len)
    seed_path = tmp_path / "seed.safetensors"
    save_file(seed_net.state_dict(), str(seed_path))

    data = _write_tksp(tmp_path / "data.tksp", input_len)
    out = tmp_path / "warm"
    train(_args([data], out, init=str(seed_path), hidden=None, lr=0.0, weight_decay=0.0, epochs=1))

    state_dict = load_file(str(out.with_suffix(".safetensors")))
    assert infer_architecture_from_state_dict(state_dict) == ((8, 8), 0, input_len)
    for name, tensor in seed_net.state_dict().items():
        torch.testing.assert_close(state_dict[name], tensor, rtol=0, atol=1e-6)


# --- diagnose.py -------------------------------------------------------------


def test_diagnose_follows_the_width_and_requires_net_and_data_to_match(tmp_path: Path) -> None:
    from diagnose import evaluate_net
    from export import export_state_dict

    narrow = _write_tksp(tmp_path / "narrow.tksp", INPUT_LEN)
    wide = _write_tksp(tmp_path / "wide.tksp", AZ_INPUT_LEN)

    net_237 = tmp_path / "net-237.safetensors"
    export_state_dict(PolicyValueMarginNet(hidden=(4, 4)).state_dict(), (4, 4), net_237)
    assert evaluate_net(net_237, [narrow], batch_size=8)["val_records_used"] > 0
    with pytest.raises(TkspError, match="237-wide network"):
        evaluate_net(net_237, [wide], batch_size=8)

    net_407 = tmp_path / "net-407.safetensors"
    export_state_dict(
        PolicyValueMarginNet(hidden=(4, 4), input_len=AZ_INPUT_LEN).state_dict(), (4, 4), net_407
    )
    assert evaluate_net(net_407, [wide], batch_size=8)["val_records_used"] > 0
    with pytest.raises(TkspError, match="407-wide network"):
        evaluate_net(net_407, [narrow], batch_size=8)
