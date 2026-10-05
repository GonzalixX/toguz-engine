"""Tests for `--value-mix` (roadmap 3.1): mixing the search's root value
(`root_value`, `.tksp` format version 2) into the value head's training
target alongside the existing `w_result` mixture.

Two layers, same split as the rest of this test suite:

- `per_row_losses` (unit): checks the mixing arithmetic itself in isolation,
  with hand-picked `z`/`root_value` tensors -- no dataset, no training loop.
- `train()` (integration): checks that a format version 1 `.tksp` file
  (no real `root_value`, only the `0.0` filler --
  `tkformats.selfplay_dataset.TkspData`'s docstring) combined with
  `--value-mix > 0` raises instead of silently mixing that filler in,
  reusing the same hand-written `.tksp` layout as `test_train_stats.py`
  (`_pack_record`/`_write_tksp`) for the format version 1 side and adding
  the format version 2 equivalent (`_pack_record_v2`/`_write_tksp_v2`, same
  pattern as `test_dataset.py`).
"""

from __future__ import annotations

import argparse
import re
import struct
import zlib
from pathlib import Path

import numpy as np
import pytest
import torch

from tkformats.selfplay_dataset import (
    FORMAT_VERSION_V1,
    FORMAT_VERSION_V2,
    HEADER_LEN,
    INPUT_LEN,
    MAGIC,
    POLICY_LEN,
    RECORD_LEN_V1,
    RECORD_LEN_V2,
    TkspError,
)
from train_az import per_row_losses, train

_HEADER_STRUCT = struct.Struct("<4sIBIIQI")
_RULESET_TAG = 3  # bestemshi -> total_stones = 50


def _pack_record_v1(row: int) -> bytes:
    input_values = np.array([row * 0.01 + i * 0.001 for i in range(INPUT_LEN)], dtype="<f4")
    policy_values = np.zeros(POLICY_LEN, dtype="<f4")
    policy_values[row % POLICY_LEN] = 1.0
    result = 1 if row % 2 == 0 else -1
    margin = (row % 21) - 10
    ply = row % 40
    body = input_values.tobytes() + policy_values.tobytes()
    body += struct.pack("<hhH", result, margin, ply)
    assert len(body) == RECORD_LEN_V1
    return body


def _write_tksp_v1(path: Path, records: list[bytes]) -> None:
    body = b"".join(records)
    checksum = zlib.crc32(body) & 0xFFFFFFFF
    header = _HEADER_STRUCT.pack(
        MAGIC, FORMAT_VERSION_V1, _RULESET_TAG, INPUT_LEN, POLICY_LEN, len(records), checksum
    )
    assert len(header) == HEADER_LEN
    path.write_bytes(header + body)


def _pack_record_v2(row: int) -> bytes:
    body = _pack_record_v1(row)
    root_value_quantized = ((row * 37) % 2001) - 1000  # varied, in [-1000, 1000]
    body += struct.pack("<IhB", row, root_value_quantized, 0)
    assert len(body) == RECORD_LEN_V2
    return body


def _write_tksp_v2(path: Path, records: list[bytes]) -> None:
    body = b"".join(records)
    checksum = zlib.crc32(body) & 0xFFFFFFFF
    header = _HEADER_STRUCT.pack(
        MAGIC, FORMAT_VERSION_V2, _RULESET_TAG, INPUT_LEN, POLICY_LEN, len(records), checksum
    )
    assert len(header) == HEADER_LEN
    path.write_bytes(header + body)


def _base_args(dataset_paths: list[str], out: str, value_mix: float) -> argparse.Namespace:
    return argparse.Namespace(
        dataset=dataset_paths,
        out=out,
        stats=None,
        val_fraction=0.25,
        epochs=1,
        batch_size=1024,
        lr=1e-2,
        patience=5,
        hidden=[4],
        res_blocks=None,
        w_policy=1.0,
        w_value=1.0,
        w_margin=0.1,
        w_result=1.0,
        value_mix=value_mix,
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


# -- per_row_losses: the mixing arithmetic itself ----------------------------


def _dummy_predictions(n: int) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor]:
    policy_logits = torch.zeros(n, POLICY_LEN)
    value = torch.zeros(n, 1)
    margin = torch.zeros(n, 1)
    return policy_logits, value, margin


def test_value_mix_zero_matches_the_pre_existing_target() -> None:
    """`value_mix=0.0` must give exactly `z` (the old target), bit for bit,
    whatever `root_value` says -- even a `root_value` far from `z` must not
    move the target at all.
    """
    n = 4
    policy_logits, value, margin = _dummy_predictions(n)
    target_policy = torch.zeros(n, POLICY_LEN)
    target_result = torch.tensor([1.0, -1.0, 0.0, 1.0])
    target_margin = torch.tensor([10.0, -5.0, 0.0, 25.0])
    target_root_value = torch.tensor([-1.0, 1.0, 0.5, -0.5])  # deliberately far from z
    total_stones = 50.0
    w_result = 0.5

    _, _, _, value_target = per_row_losses(
        policy_logits, value, margin, target_policy, target_result, target_margin,
        target_root_value, total_stones, w_result, value_mix=0.0,
    )

    margin_normalized = (target_margin / total_stones).clamp(-1.0, 1.0)
    expected_z = (1.0 - w_result) * margin_normalized + w_result * target_result
    torch.testing.assert_close(value_target, expected_z)


def test_value_mix_one_gives_the_root_value() -> None:
    """`value_mix=1.0` must give exactly `root_value`, whatever `z` says."""
    n = 4
    policy_logits, value, margin = _dummy_predictions(n)
    target_policy = torch.zeros(n, POLICY_LEN)
    target_result = torch.tensor([1.0, -1.0, 0.0, 1.0])
    target_margin = torch.tensor([10.0, -5.0, 0.0, 25.0])
    target_root_value = torch.tensor([-0.7, 0.3, 0.1, -0.9])
    total_stones = 50.0
    w_result = 1.0

    _, _, _, value_target = per_row_losses(
        policy_logits, value, margin, target_policy, target_result, target_margin,
        target_root_value, total_stones, w_result, value_mix=1.0,
    )

    torch.testing.assert_close(value_target, target_root_value)


def test_value_mix_half_is_the_midpoint() -> None:
    """`value_mix=0.5` must give exactly the arithmetic midpoint of `z` and
    `root_value`.
    """
    n = 3
    policy_logits, value, margin = _dummy_predictions(n)
    target_policy = torch.zeros(n, POLICY_LEN)
    target_result = torch.tensor([1.0, -1.0, 0.0])
    target_margin = torch.tensor([10.0, -5.0, 0.0])
    target_root_value = torch.tensor([-1.0, 1.0, 0.2])
    total_stones = 50.0
    w_result = 1.0  # z == target_result exactly with this weight

    _, _, _, value_target = per_row_losses(
        policy_logits, value, margin, target_policy, target_result, target_margin,
        target_root_value, total_stones, w_result, value_mix=0.5,
    )

    expected = 0.5 * target_result + 0.5 * target_root_value
    torch.testing.assert_close(value_target, expected)


# -- train(): a v1 dataset must reject --value-mix > 0 ----------------------


def test_train_rejects_value_mix_above_zero_on_a_v1_dataset(tmp_path: Path) -> None:
    dataset_path = tmp_path / "v1.tksp"
    _write_tksp_v1(dataset_path, [_pack_record_v1(row) for row in range(40)])

    args = _base_args([str(dataset_path)], str(tmp_path / "toy-net"), value_mix=0.5)

    with pytest.raises(TkspError, match="format version 1"):
        train(args)


def test_train_accepts_value_mix_above_zero_on_a_v2_dataset(tmp_path: Path) -> None:
    dataset_path = tmp_path / "v2.tksp"
    _write_tksp_v2(dataset_path, [_pack_record_v2(row) for row in range(40)])

    args = _base_args([str(dataset_path)], str(tmp_path / "toy-net"), value_mix=0.5)

    train(args)  # must not raise

    assert (tmp_path / "toy-net.train.json").exists()


def test_train_rejects_value_mix_above_zero_if_any_file_in_the_window_is_v1(
    tmp_path: Path,
) -> None:
    """A replay window mixing a v2 and a v1 file must still reject
    `--value-mix > 0`: `root_value` is only real for the v2 file's records.
    """
    path_v1 = tmp_path / "gen1.tksp"
    path_v2 = tmp_path / "gen2.tksp"
    _write_tksp_v1(path_v1, [_pack_record_v1(row) for row in range(20)])
    _write_tksp_v2(path_v2, [_pack_record_v2(row) for row in range(20)])

    args = _base_args(
        [str(path_v1), str(path_v2)], str(tmp_path / "toy-net"), value_mix=0.1
    )

    with pytest.raises(TkspError, match=re.escape(str(path_v1))):
        train(args)
