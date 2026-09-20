"""Training-side wrapper over the NNUE dataset `.tkds` (ADR 0015 D1).

The format reader itself (header, checksum, record layout) lives in
`tkformats.nnue_dataset` (source of truth in Rust:
`crates/tk-formats/src/nnue_dataset.rs`); whoever needs those format names
imports them directly from there, not from this module. This module only
imports internally what it uses and adds the training-specific bits that do
not belong in a generic reader: the `torch.utils.data.Dataset` wrapper
(`TkdsDataset`) and the training/validation split by contiguous block
(`train_val_split`).
"""

from __future__ import annotations

from typing import NamedTuple

import numpy as np
import torch
from torch.utils.data import Dataset

from tkformats.nnue_dataset import TkdsData

__all__ = [
    "Split",
    "TkdsDataset",
    "train_val_split",
]


class TkdsDataset(Dataset):
    """Wraps a `TkdsData` as a `torch.utils.data.Dataset` for `DataLoader`.

    Each element is a tuple `(input, eval_score, game_result,
    tablebase_value, has_tablebase)` of tensors; `tablebase_value` can be
    NaN when `has_tablebase` is `False` -- the caller (`train_nnue.py`'s
    mixed loss function) is responsible for masking it before use, never
    for averaging a NaN outright.
    """

    def __init__(self, data: TkdsData, indices: np.ndarray | slice | None = None) -> None:
        if indices is None:
            indices = slice(None)
        self.inputs = torch.from_numpy(np.ascontiguousarray(data.inputs[indices]))
        self.eval_score = torch.from_numpy(np.ascontiguousarray(data.eval_score[indices]))
        self.game_result = torch.from_numpy(np.ascontiguousarray(data.game_result[indices]))
        self.tablebase_value = torch.from_numpy(np.ascontiguousarray(data.tablebase_value[indices]))
        self.has_tablebase = torch.from_numpy(np.ascontiguousarray(data.has_tablebase[indices]))

    def __len__(self) -> int:
        return self.inputs.shape[0]

    def __getitem__(self, idx: int):
        return (
            self.inputs[idx],
            self.eval_score[idx],
            self.game_result[idx],
            self.tablebase_value[idx],
            self.has_tablebase[idx],
        )


class Split(NamedTuple):
    train: TkdsDataset
    val: TkdsDataset


def train_val_split(data: TkdsData, val_fraction: float = 0.1) -> Split:
    """Splits `data` into training/validation by contiguous index block.

    Deliberately does NOT shuffle individual records at random. Records in
    a `.tkds` file are grouped by self-play game: each game contributes a
    contiguous block of positions (its sampled plies, in order) before the
    next game's block starts. A random per-record shuffle would mix
    positions from the same game between training and validation --
    information leakage, because consecutive positions from a game are
    strongly correlated (they share most of the board and, when there is a
    tablebase, often the same final result). A contiguous cut at the end of
    the file, on the other hand, with thousands of games per file and each
    game contributing only a handful of positions, approximates a split by
    whole games without the `.tkds` format needing to store a per-record
    game identifier.
    """
    if not 0.0 < val_fraction < 1.0:
        raise ValueError(f"val_fraction must be in (0, 1), got {val_fraction}")

    n = len(data)
    n_val = max(1, int(round(n * val_fraction)))
    n_train = n - n_val
    if n_train <= 0:
        raise ValueError(
            f"val_fraction={val_fraction} leaves 0 training records out of {n} total"
        )

    train_slice = slice(0, n_train)
    val_slice = slice(n_train, n)
    return Split(train=TkdsDataset(data, train_slice), val=TkdsDataset(data, val_slice))
