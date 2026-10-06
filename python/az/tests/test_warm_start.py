"""Tests for `--init` warm start (roadmap 3.4): `train_az.py` loads an
existing `.safetensors` checkpoint's weights instead of
`PolicyValueMarginNet`'s fresh random initialisation, and continues
training from them.

Reuses the same hand-written `.tksp` layout as `test_train_stats.py`
(`_pack_record`/`_write_tksp`) so this file does not depend on any compiled
binary or real dataset either.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import struct
import zlib
from pathlib import Path

import numpy as np
import pytest
import torch
from safetensors.torch import load_file, save_file

from model import PolicyValueMarginNet
from tkformats.selfplay_dataset import (
    FORMAT_VERSION_V2,
    HEADER_LEN,
    AZ_INPUT_LEN,
    MAGIC,
    POLICY_LEN,
    record_len,
)
from export import scale_margin_head
from train_az import MARGIN_SCALE, evaluate, load_state_dict_with_growth, train

_HEADER_STRUCT = struct.Struct("<4sIBIIQI")
_RULESET_TAG = 3  # bestemshi -> total_stones = 50


def _pack_record(row: int) -> bytes:
    input_values = np.array([row * 0.01 + i * 0.001 for i in range(AZ_INPUT_LEN)], dtype="<f4")
    policy_values = np.zeros(POLICY_LEN, dtype="<f4")
    policy_values[row % POLICY_LEN] = 1.0
    result = 1 if row % 2 == 0 else -1
    margin = (row % 21) - 10
    ply = row % 40
    body = input_values.tobytes() + policy_values.tobytes()
    body += struct.pack("<hhH", result, margin, ply)
    body += struct.pack("<IhB", row, 0, 0)
    assert len(body) == record_len(FORMAT_VERSION_V2, AZ_INPUT_LEN)
    return body


def _write_tksp(path: Path, records: list[bytes]) -> None:
    body = b"".join(records)
    checksum = zlib.crc32(body) & 0xFFFFFFFF
    header = _HEADER_STRUCT.pack(
        MAGIC, FORMAT_VERSION_V2, _RULESET_TAG, AZ_INPUT_LEN, POLICY_LEN, len(records), checksum
    )
    assert len(header) == HEADER_LEN
    path.write_bytes(header + body)


def _base_args(dataset_path: Path, out: Path, **overrides) -> argparse.Namespace:
    args = argparse.Namespace(
        dataset=[str(dataset_path)],
        out=str(out),
        stats=None,
        val_fraction=0.25,
        epochs=1,
        batch_size=1024,
        lr=1e-2,
        patience=5,
        hidden=None,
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
        samples_per_new_row=None,
    )
    for key, value in overrides.items():
        setattr(args, key, value)
    return args


def test_init_loads_the_exact_weights_before_any_training_step(tmp_path: Path) -> None:
    """A more direct version of the round trip above: monkeypatching
    `torch.optim.AdamW.step` to a no-op turns the "first epoch" into "zero
    gradient steps applied", so the model `train()` evaluates for that
    epoch's validation loss must be bit-for-bit the seed net -- this is the
    round trip the task asks for, isolated from any optimizer behaviour.
    """
    dataset_path = tmp_path / "toy.tksp"
    n = 40
    _write_tksp(dataset_path, [_pack_record(row) for row in range(n)])

    torch.manual_seed(7)
    seed_net = PolicyValueMarginNet(hidden=(8, 8))
    seed_path = tmp_path / "seed.safetensors"
    save_file(seed_net.state_dict(), str(seed_path))

    from dataset import TkspWindow

    window = TkspWindow([str(dataset_path)], val_fraction=0.25)
    val_split = window.val_split()
    # `--init` carries stones; training runs in units of MARGIN_SCALE stones.
    scale_margin_head(seed_net, 1.0 / MARGIN_SCALE)
    seed_net.eval()
    expected = evaluate(
        seed_net, val_split.iter_batches(1024, shuffle=False), torch.device("cpu"),
        window.total_stones, 1.0, 1.0, 0.1, 0.0, 0.0,
    )

    out_prefix = tmp_path / "warm-net"
    args = _base_args(
        dataset_path, out_prefix, init=str(seed_path), hidden=[8, 8], epochs=1,
        w_policy=1.0, w_value=1.0, w_margin=0.1, w_result=0.0,
    )

    original_step = torch.optim.AdamW.step
    torch.optim.AdamW.step = lambda self, *a, **k: None  # no-op: weights never move
    try:
        train(args)
    finally:
        torch.optim.AdamW.step = original_step

    stats = json.loads(out_prefix.with_suffix(".train.json").read_text(encoding="utf-8"))
    recorded_val_loss = stats["epochs"][0]["val"]["total"]["loss"]

    assert recorded_val_loss == pytest.approx(expected["total"]["loss"], rel=1e-5)


def test_init_records_path_and_sha256_in_metadata(tmp_path: Path) -> None:
    dataset_path = tmp_path / "toy.tksp"
    _write_tksp(dataset_path, [_pack_record(row) for row in range(40)])

    seed_net = PolicyValueMarginNet(hidden=(8, 8))
    seed_path = tmp_path / "seed.safetensors"
    save_file(seed_net.state_dict(), str(seed_path))
    expected_sha256 = hashlib.sha256(seed_path.read_bytes()).hexdigest()

    out_prefix = tmp_path / "warm-net"
    args = _base_args(dataset_path, out_prefix, init=str(seed_path), hidden=[8, 8], epochs=1)

    train(args)

    stats = json.loads(out_prefix.with_suffix(".train.json").read_text(encoding="utf-8"))
    assert stats["metadata"]["init"] == {"path": str(seed_path), "sha256": expected_sha256}


def test_init_infers_hidden_from_the_checkpoint(tmp_path: Path) -> None:
    dataset_path = tmp_path / "toy.tksp"
    _write_tksp(dataset_path, [_pack_record(row) for row in range(40)])

    seed_net = PolicyValueMarginNet(hidden=(16, 8, 4))
    seed_path = tmp_path / "seed.safetensors"
    save_file(seed_net.state_dict(), str(seed_path))

    out_prefix = tmp_path / "warm-net"
    # --hidden left at None (the default): infer_architecture_from_state_dict
    # must discover (16, 8, 4) from the checkpoint's own tensor shapes, not
    # be told about it.
    args = _base_args(dataset_path, out_prefix, init=str(seed_path), epochs=1)

    train(args)

    tensors = load_file(str(out_prefix.with_suffix(".safetensors")))
    assert tensors["trunk.0.weight"].shape == (16, AZ_INPUT_LEN)
    assert tensors["trunk.4.weight"].shape == (4, 8)


def test_init_rejects_a_hidden_mismatch(tmp_path: Path) -> None:
    dataset_path = tmp_path / "toy.tksp"
    _write_tksp(dataset_path, [_pack_record(row) for row in range(40)])

    seed_net = PolicyValueMarginNet(hidden=(16, 8))
    seed_path = tmp_path / "seed.safetensors"
    save_file(seed_net.state_dict(), str(seed_path))

    out_prefix = tmp_path / "warm-net"
    args = _base_args(dataset_path, out_prefix, init=str(seed_path), hidden=[8, 8], epochs=1)

    with pytest.raises(ValueError, match="hidden"):
        train(args)


def test_init_from_a_residual_checkpoint_rebuilds_the_right_architecture(tmp_path: Path) -> None:
    """`--init` from a checkpoint carrying residual blocks (roadmap 3.6)
    must rebuild `PolicyValueMarginNet(hidden, res_blocks)` with the right
    `res_blocks`, inferred from the checkpoint's own `res.*` tensors, not
    just `hidden`.
    """
    dataset_path = tmp_path / "toy.tksp"
    _write_tksp(dataset_path, [_pack_record(row) for row in range(40)])

    seed_net = PolicyValueMarginNet(hidden=(16, 8), res_blocks=3)
    seed_path = tmp_path / "seed.safetensors"
    save_file(seed_net.state_dict(), str(seed_path))

    out_prefix = tmp_path / "warm-net"
    # Both --hidden and --res-blocks left at None: inferred from the
    # checkpoint's own tensor shapes.
    args = _base_args(dataset_path, out_prefix, init=str(seed_path), epochs=1)

    train(args)

    tensors = load_file(str(out_prefix.with_suffix(".safetensors")))
    assert tensors["trunk.0.weight"].shape == (16, AZ_INPUT_LEN)
    assert tensors["trunk.2.weight"].shape == (8, 16)
    for i in range(3):
        assert tensors[f"res.{i}.fc1.weight"].shape == (8, 8)
        assert tensors[f"res.{i}.fc2.weight"].shape == (8, 8)

    stats = json.loads(out_prefix.with_suffix(".train.json").read_text(encoding="utf-8"))
    assert stats["metadata"]["model"]["res_blocks"] == 3


def test_init_rejects_fewer_res_blocks_than_the_checkpoint(tmp_path: Path) -> None:
    """`--res-blocks` below the checkpoint's own count is not growth (there
    is nothing to grow, it would have to drop blocks), so it still raises --
    only `--res-blocks` at or above the checkpoint's count is accepted
    (equal: plain warm start; above: growth, see the tests below).
    """
    dataset_path = tmp_path / "toy.tksp"
    _write_tksp(dataset_path, [_pack_record(row) for row in range(40)])

    seed_net = PolicyValueMarginNet(hidden=(16, 8), res_blocks=3)
    seed_path = tmp_path / "seed.safetensors"
    save_file(seed_net.state_dict(), str(seed_path))

    out_prefix = tmp_path / "warm-net"
    args = _base_args(dataset_path, out_prefix, init=str(seed_path), res_blocks=2, epochs=1)

    with pytest.raises(ValueError, match="res_blocks"):
        train(args)


def test_init_rejects_growth_with_a_hidden_mismatch(tmp_path: Path) -> None:
    """Growing blocks does not relax the trunk-width check: different
    `--hidden` still raises, regardless of `--res-blocks`.
    """
    dataset_path = tmp_path / "toy.tksp"
    _write_tksp(dataset_path, [_pack_record(row) for row in range(40)])

    seed_net = PolicyValueMarginNet(hidden=(16, 8), res_blocks=1)
    seed_path = tmp_path / "seed.safetensors"
    save_file(seed_net.state_dict(), str(seed_path))

    out_prefix = tmp_path / "warm-net"
    args = _base_args(
        dataset_path, out_prefix, init=str(seed_path), hidden=[8, 8], res_blocks=2, epochs=1
    )

    with pytest.raises(ValueError, match="hidden"):
        train(args)


def test_grow_res_blocks_onto_a_zero_block_seed_preserves_outputs(tmp_path: Path) -> None:
    """Growing `--res-blocks 2` onto a checkpoint with 0 blocks must produce
    a net whose outputs on a random batch are bit-for-bit (`atol=1e-6`) the
    seed's, because the new blocks' `fc2` is zero-initialised (identity at
    step 0, see `ResidualBlock`'s docstring).
    """
    torch.manual_seed(3)
    seed_net = PolicyValueMarginNet(hidden=(8, 8), res_blocks=0)
    seed_net.eval()
    seed_path = tmp_path / "seed.safetensors"
    save_file(seed_net.state_dict(), str(seed_path))

    state_dict = load_file(str(seed_path))
    grown_net = PolicyValueMarginNet(hidden=(8, 8), res_blocks=2)
    grown = load_state_dict_with_growth(grown_net, state_dict, 0, 2, str(seed_path))
    assert grown == 2
    grown_net.eval()

    x = torch.randn(5, AZ_INPUT_LEN)
    with torch.no_grad():
        seed_policy, seed_value, seed_margin = seed_net(x)
        grown_policy, grown_value, grown_margin = grown_net(x)

    assert torch.allclose(seed_policy, grown_policy, atol=1e-6)
    assert torch.allclose(seed_value, grown_value, atol=1e-6)
    assert torch.allclose(seed_margin, grown_margin, atol=1e-6)


def test_grow_res_blocks_rejects_a_mismatched_checkpoint(tmp_path: Path) -> None:
    """If the checkpoint's actual `res.*` tensors do not match the
    `inferred_res_blocks` the caller claims (here: the checkpoint really has
    1 block, not the claimed 0), the set of keys missing after `strict=False`
    loading is not exactly the new blocks' -- rejected, not silently
    partially loaded.
    """
    seed_net = PolicyValueMarginNet(hidden=(8, 8), res_blocks=1)
    state_dict = seed_net.state_dict()

    grown_net = PolicyValueMarginNet(hidden=(8, 8), res_blocks=2)
    with pytest.raises(ValueError, match="growing res_blocks"):
        load_state_dict_with_growth(grown_net, state_dict, 0, 2, "seed.safetensors")
