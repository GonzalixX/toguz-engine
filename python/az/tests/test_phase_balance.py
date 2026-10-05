"""Roadmap 3.15: `--late-ply`/`--late-keep`, the per-epoch phase balance of the
training split (`TkspWindow.train_split(late_ply=, late_keep=)`).

Synthetic v2 files only; nothing is trained except one tiny end-to-end run.
"""

from __future__ import annotations

import json
import struct
import zlib
from pathlib import Path

import numpy as np
import torch

from dataset import TkspWindow
from tkformats.selfplay_dataset import (
    FORMAT_VERSION_V2,
    HEADER_LEN,
    INPUT_LEN,
    MAGIC,
    POLICY_LEN,
    RECORD_LEN_V2,
)
from train_az import _epoch_seed, train

from test_margin_loss import _args

_HEADER_STRUCT = struct.Struct("<4sIBIIQI")
LATE_PLY = 30


def _record(row: int, ply: int, game_id: int) -> bytes:
    inputs = np.zeros(INPUT_LEN, dtype="<f4")
    inputs[0] = float(row)  # identity of the row
    policy = np.zeros(POLICY_LEN, dtype="<f4")
    policy[row % POLICY_LEN] = 1.0
    body = inputs.tobytes() + policy.tobytes()
    body += struct.pack("<hhH", 1, 3, ply)
    body += struct.pack("<IhB", game_id, 0, 0)
    assert len(body) == RECORD_LEN_V2
    return body


def _write_games(path: Path, n_games: int = 20, game_len: int = 50) -> None:
    """`n_games` games of `game_len` records, ply 0..game_len-1 in each."""
    records = [
        _record(g * game_len + p, p, g) for g in range(n_games) for p in range(game_len)
    ]
    body = b"".join(records)
    header = _HEADER_STRUCT.pack(
        MAGIC, FORMAT_VERSION_V2, 3, INPUT_LEN, POLICY_LEN, len(records),
        zlib.crc32(body) & 0xFFFFFFFF,
    )
    assert len(header) == HEADER_LEN
    path.write_bytes(header + body)


def _rows_and_plies(split) -> tuple[np.ndarray, np.ndarray]:
    batches = list(split.iter_batches(batch_size=len(split), shuffle=False))
    inputs, _policy, _result, _margin, ply, _root = batches[0]
    return inputs[:, 0].numpy().astype(np.int64), ply.numpy()


def test_keep_one_is_identical_to_no_switch(tmp_path: Path) -> None:
    path = tmp_path / "g.tksp"
    _write_games(path)
    window = TkspWindow([path], val_fraction=0.1)
    plain = window.train_split(seed=5)
    kept = window.train_split(seed=5, late_ply=LATE_PLY, late_keep=1.0)
    assert len(plain) == len(kept) == window.n_train()
    assert kept.n_early is None and kept.n_late is None
    for a, b in zip(
        plain.iter_batches(16, shuffle=True, seed=9), kept.iter_batches(16, shuffle=True, seed=9)
    ):
        for x, y in zip(a, b):
            assert torch.equal(x, y)
    # The cap draws exactly what it drew before.
    capped = window.train_split(max_records=100, seed=5, late_ply=LATE_PLY, late_keep=1.0)
    old = window.train_split(max_records=100, seed=5)
    assert np.array_equal(_rows_and_plies(capped)[0], _rows_and_plies(old)[0])


def test_half_keeps_every_early_row_and_half_of_the_late_ones(tmp_path: Path) -> None:
    path = tmp_path / "g.tksp"
    _write_games(path)
    window = TkspWindow([path], val_fraction=0.1)
    full_rows, full_plies = _rows_and_plies(window.train_split())
    n_early = int((full_plies < LATE_PLY).sum())
    n_late = int((full_plies >= LATE_PLY).sum())

    split = window.train_split(seed=3, late_ply=LATE_PLY, late_keep=0.5)
    rows, plies = _rows_and_plies(split)
    assert len(split) == len(rows)
    assert int((plies < LATE_PLY).sum()) == n_early
    assert set(full_rows[full_plies < LATE_PLY]) <= set(rows)
    assert int((plies >= LATE_PLY).sum()) == round(0.5 * n_late)
    assert split.n_early == n_early and split.n_late == round(0.5 * n_late)
    assert set(rows) <= set(full_rows)
    assert len(set(rows)) == len(rows)


def test_selection_is_deterministic_per_seed_and_differs_across_epochs(tmp_path: Path) -> None:
    path = tmp_path / "g.tksp"
    _write_games(path)
    window = TkspWindow([path], val_fraction=0.1)

    def rows(seed: int) -> np.ndarray:
        return _rows_and_plies(window.train_split(seed=seed, late_ply=LATE_PLY, late_keep=0.5))[0]

    assert np.array_equal(rows(_epoch_seed(0, 1)), rows(_epoch_seed(0, 1)))
    assert not np.array_equal(rows(_epoch_seed(0, 1)), rows(_epoch_seed(0, 2)))


def test_cap_applies_after_the_phase_filter_and_counts_stay_consistent(tmp_path: Path) -> None:
    path = tmp_path / "g.tksp"
    _write_games(path)
    window = TkspWindow([path], val_fraction=0.1)
    split = window.train_split(max_records=200, seed=1, late_ply=LATE_PLY, late_keep=0.5)
    _rows, plies = _rows_and_plies(split)
    assert len(split) == 200
    assert split.n_early == int((plies < LATE_PLY).sum())
    assert split.n_late == int((plies >= LATE_PLY).sum())
    assert split.n_early + split.n_late == 200


def test_validation_is_never_subsampled(tmp_path: Path) -> None:
    path = tmp_path / "g.tksp"
    _write_games(path)
    window = TkspWindow([path], val_fraction=0.1)
    assert len(window.val_split()) == window.n_val()


def test_train_records_the_kept_counts_per_epoch(tmp_path: Path) -> None:
    path = tmp_path / "g.tksp"
    _write_games(path)
    out = tmp_path / "net"
    train(_args(
        path, out, margin_scale=1.0, margin_huber=False, select_on="total",
        late_ply=LATE_PLY, late_keep=0.5, epochs=2,
    ))
    stats = json.loads(out.with_suffix(".train.json").read_text(encoding="utf-8"))
    assert stats["metadata"]["split"]["late_keep"] == 0.5
    for epoch in stats["epochs"]:
        rec = epoch["train_records"]
        assert rec["early"] + rec["late"] == rec["total"]
        assert rec["early"] > 0 and rec["late"] > 0
        assert epoch["train"]["loss"] is not None

    out2 = tmp_path / "net2"
    train(_args(path, out2, margin_scale=1.0, margin_huber=False, select_on="total", epochs=1))
    stats2 = json.loads(out2.with_suffix(".train.json").read_text(encoding="utf-8"))
    rec2 = stats2["epochs"][0]["train_records"]
    assert rec2["early"] is None and rec2["late"] is None
    assert rec2["total"] == stats2["metadata"]["split"]["n_train"]
