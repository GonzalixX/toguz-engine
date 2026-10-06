"""Roadmap 3.16: `--samples-per-new-row`, the replay-ratio training budget.

Budget arithmetic, the cosine `T_max` over the epochs that actually run
(truncated one included), the truncated last epoch, and the unchanged default.
"""

from __future__ import annotations

import json
import struct
import zlib
from pathlib import Path

import numpy as np
import pytest

from tkformats.selfplay_dataset import (
    FORMAT_VERSION_V2,
    HEADER_LEN,
    AZ_INPUT_LEN,
    MAGIC,
    POLICY_LEN,
    record_len,
)

from test_margin_loss import _args, _write_dataset
from train_az import plan_replay_budget, train

_HEADER_STRUCT = struct.Struct("<4sIBIIQI")


def _record(row: int, ply: int, game_id: int) -> bytes:
    inputs = np.zeros(AZ_INPUT_LEN, dtype="<f4")
    inputs[0] = float(row)  # identity of the row
    policy = np.zeros(POLICY_LEN, dtype="<f4")
    policy[row % POLICY_LEN] = 1.0
    body = inputs.tobytes() + policy.tobytes()
    body += struct.pack("<hhH", 1, 3, ply)
    body += struct.pack("<IhB", game_id, 0, 0)
    assert len(body) == record_len(FORMAT_VERSION_V2, AZ_INPUT_LEN)
    return body


def _write_games(path: Path, n_games: int = 20, game_len: int = 50) -> None:
    """`n_games` games of `game_len` records, ply 0..game_len-1 in each."""
    records = [
        _record(g * game_len + p, p, g) for g in range(n_games) for p in range(game_len)
    ]
    body = b"".join(records)
    header = _HEADER_STRUCT.pack(
        MAGIC, FORMAT_VERSION_V2, 3, AZ_INPUT_LEN, POLICY_LEN, len(records),
        zlib.crc32(body) & 0xFFFFFFFF,
    )
    assert len(header) == HEADER_LEN
    path.write_bytes(header + body)


def test_budget_arithmetic_with_a_fractional_last_epoch() -> None:
    # 2.5 samples per new row over 100 new rows = 250 samples; epochs of 100.
    assert plan_replay_budget(2.5, 100, 100) == (250, 3)
    # An exact multiple has no truncated epoch.
    assert plan_replay_budget(2.0, 100, 100) == (200, 2)
    # Smaller than one epoch: a single truncated epoch.
    assert plan_replay_budget(0.3, 100, 100) == (30, 1)
    # Never a zero budget.
    assert plan_replay_budget(1e-9, 10, 100) == (1, 1)


def test_budget_rejects_bad_inputs() -> None:
    for bad in (0.0, -1.0, float("nan"), float("inf")):
        with pytest.raises(ValueError):
            plan_replay_budget(bad, 10, 10)
    with pytest.raises(ValueError):
        plan_replay_budget(1.0, 10, 0)


def _stats(out: Path) -> dict:
    return json.loads(out.with_suffix(".train.json").read_text(encoding="utf-8"))


def test_train_spends_exactly_the_budget_and_cosine_spans_the_epochs_run(tmp_path: Path) -> None:
    data = tmp_path / "toy.tksp"
    _write_dataset(data, n=40)  # val_fraction 0.25 -> 30 training rows (or a bit different)
    out = tmp_path / "net"
    # 40 rows x 1.6 = 64 samples; epochs of ~30 -> 3 epochs, the last truncated.
    train(_args(
        data, out,
        epochs=None, samples_per_new_row=1.6, lr_schedule="cosine", patience=50, lr=1e-2,
        batch_size=7,
    ))
    stats = _stats(out)
    replay = stats["metadata"]["replay"]
    epoch_size = replay["epoch_size"]
    assert replay["budget"] == 64 and replay["newest_rows"] == 40
    assert replay["epochs_planned"] == -(-64 // epoch_size)
    assert replay["samples_seen"] == 64
    assert replay["epochs_run"] == len(stats["epochs"]) == replay["epochs_planned"]
    trained = [e["train_records"]["samples_trained"] for e in stats["epochs"]]
    assert sum(trained) == 64
    assert trained[:-1] == [epoch_size] * (len(trained) - 1)
    assert 0 < trained[-1] <= epoch_size

    # Cosine over T_max = epochs run: lr_k = lr/2 * (1 + cos(pi k / T)).
    import math

    t_max = replay["epochs_planned"]
    for k, e in enumerate(stats["epochs"]):
        assert e["lr"] == pytest.approx(1e-2 * 0.5 * (1.0 + math.cos(math.pi * k / t_max)))


def test_newest_dataset_is_the_last_path(tmp_path: Path) -> None:
    old = tmp_path / "old.tksp"
    new = tmp_path / "new.tksp"
    _write_games(old, n_games=20, game_len=50)  # 1000 rows
    _write_dataset(new, n=40)
    out = tmp_path / "net"
    args = _args(
        new, out,
        epochs=None, samples_per_new_row=2.0, patience=50, batch_size=64,
    )
    args.dataset = [str(old), str(new)]
    train(args)
    replay = _stats(out)["metadata"]["replay"]
    assert replay["newest_rows"] == 40
    assert replay["budget"] == 80
    assert replay["samples_seen"] == 80
    assert replay["epoch_size"] > 80  # the old file's rows make one epoch bigger than the budget
    assert replay["epochs_run"] == 1


def test_default_is_unchanged_and_epochs_conflicts_with_the_budget(tmp_path: Path) -> None:
    data = tmp_path / "toy.tksp"
    _write_dataset(data, n=40)
    out = tmp_path / "net"
    train(_args(data, out, epochs=2))
    stats = _stats(out)
    assert stats["metadata"]["replay"] is None
    assert len(stats["epochs"]) == 2
    for e in stats["epochs"]:
        assert e["train_records"]["samples_trained"] == e["train_records"]["total"]

    with pytest.raises(ValueError, match="mutually exclusive"):
        train(_args(data, out, epochs=2, samples_per_new_row=1.0))
