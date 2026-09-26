"""Training-side logic over the self-play `.tksp` dataset (ADR 0016 D5,
addendum "Step 5"; extended to format version 2 in Phase 7, Block C).

The format reader itself (header, checksum, record layout, both versions)
lives in `tkformats.selfplay_dataset` (source of truth in Rust:
`crates/tk-formats/src/selfplay_dataset.rs`); whoever needs those format
names (`TkspHeader`, `read_tksp_header`, the layout constants, etc.) imports
them directly from there, not from this module. This module only imports
internally what it uses and adds the training-specific logic that does not
belong in a generic reader: windowing across several generations
(`read_tksp_many`, `_concat_datas`), and a training/validation split aware
of game boundaries (`train_val_split`/`train_val_split_many`).

`result` and `margin` are from the perspective of whoever moves in that
position, not from white's (same criterion as `tkformats.nnue_dataset`). The
`ply` field is what enables the by-game-phase loss monitoring that
`docs/history/fase-5.md` §Risks requires (see `PLY_BINS` in `train_az.py`).
"""

from __future__ import annotations

import warnings
from collections.abc import Sequence
from pathlib import Path
from typing import NamedTuple

import numpy as np
import torch
from torch.utils.data import Dataset

from tkformats.selfplay_dataset import (
    DATA_FIELD_SPECS,
    DATA_FIELDS,
    RULESET_NAMES,
    TkspData,
    TkspError,
    read_tksp,
)

__all__ = [
    "Split",
    "TkspDataset",
    "read_tksp_many",
    "require_matching_ruleset_tag",
    "train_val_split",
    "train_val_split_many",
]


def _concat_datas(datas: Sequence[TkspData]) -> TkspData:
    """Concatenates a sequence of `TkspData` that share `ruleset_tag`, in order.

    Private helper with a single caller, `read_tksp_many`, which checks
    `ruleset_tag` matches explicitly (raising `TkspError`) before calling
    this -- that is why this function does not validate it itself. (Despite
    an earlier version of this docstring claiming otherwise,
    `train_val_split_many` never calls this: it builds its own
    pre-allocated output arrays instead, see its docstring.) With a single
    element it returns it as-is, no copy.

    `has_game_id` on the result is `True` only if every input `TkspData` has
    it -- concatenating a version 1 file (no real game id) with a version 2
    one degrades to `False` for the whole result, since the -1 filler would
    otherwise be indistinguishable from a real id.

    `game_id` needs care: two different `.tksp` files independently number
    their games starting at 0, so naively concatenating the `game_id` column
    would collide ids that came from different files. When `has_game_id` is
    `True`, each file's ids are shifted by the running maximum id seen so far
    plus one, so the result has ids unique across the whole concatenation.
    """
    if len(datas) == 1:
        return datas[0]
    ruleset_tag = datas[0].ruleset_tag
    has_game_id = all(d.has_game_id for d in datas)

    fields = {
        field: np.concatenate([getattr(d, field) for d in datas], axis=0)
        for field in DATA_FIELDS
        if field != "game_id"
    }

    if has_game_id:
        shifted = []
        offset = 0
        for d in datas:
            shifted.append(d.game_id + offset)
            if len(d.game_id) > 0:
                offset += int(d.game_id.max()) + 1
        fields["game_id"] = np.concatenate(shifted, axis=0)
    else:
        fields["game_id"] = np.concatenate([d.game_id for d in datas], axis=0)

    return TkspData(ruleset_tag=ruleset_tag, has_game_id=has_game_id, **fields)


def require_matching_ruleset_tag(
    paths: Sequence[str | Path], datas: Sequence[TkspData]
) -> None:
    """Raises `TkspError` if two of `datas` (already read from the
    corresponding `paths`, same order, same length) declare a different
    `ruleset_tag` -- names the first two files that disagree.

    Factored out of `read_tksp_many` (which uses it) so that `train_az.py`
    can validate a replay window it has already read from disk **only
    once** without repeating this check by hand or reading the files again
    just to revalidate -- see `train_az.py::train`, which calls it directly
    on the list of `TkspData` it also uses for `train_val_split_many`.
    """
    path_list = list(paths)
    data_list = list(datas)
    if len(path_list) != len(data_list):
        raise ValueError(
            f"paths and datas must have the same length ({len(path_list)} vs "
            f"{len(data_list)})"
        )
    if not data_list:
        return

    first_path, first_data = path_list[0], data_list[0]
    for path, data in zip(path_list[1:], data_list[1:]):
        if data.ruleset_tag != first_data.ruleset_tag:
            raise TkspError(
                "ruleset_tag mismatch between the .tksp files of the training "
                f"window: {first_path} declares {first_data.ruleset_tag} "
                f"({RULESET_NAMES[first_data.ruleset_tag]}), {path} declares "
                f"{data.ruleset_tag} ({RULESET_NAMES[data.ruleset_tag]}) -- mixing "
                "different rulesets in a single training run makes no sense"
            )


def read_tksp_many(paths: Sequence[str | Path]) -> TkspData:
    """Reads and concatenates several self-play `.tksp` files into a single `TkspData`.

    Meant for training over a replay window of several self-play
    generations (`train_az.py --dataset gen1.tksp gen2.tksp ...`): each file
    is read and validated separately with the usual `read_tksp` (same
    magic, version, lengths, and CRC-32 checksum -- no new validation path)
    and only afterwards are the arrays concatenated (`_concat_datas`), in
    the same order the paths come in. With a single path it returns exactly
    the same `TkspData` as `read_tksp(path)`.

    Raises `TkspError` (via `require_matching_ruleset_tag`) if two of the
    files declare a different `ruleset_tag` in their header -- mixing
    different rulesets in a single training run makes no sense (board,
    `total_stones`, and `margin` semantics differ between rulesets).

    Memory note: this function reads every file in the list, so calling it
    and then calling `read_tksp`/`read_tksp_many` again on the same paths
    doubles the peak memory (the whole decoded content twice at once).
    `train_az.py` avoids exactly that: it reads each file once and uses
    `require_matching_ruleset_tag` directly instead of calling this again.
    """
    path_list = [Path(p) for p in paths]
    if not path_list:
        raise ValueError("read_tksp_many requires at least one path")

    datas = [read_tksp(p) for p in path_list]
    require_matching_ruleset_tag(path_list, datas)
    return _concat_datas(datas)


class TkspDataset(Dataset):
    """Wraps a `TkspData` as a `torch.utils.data.Dataset` for `DataLoader`.

    Each element is a tuple `(input, policy, result, margin, ply,
    root_value)` of tensors. `root_value` was added for `--value-mix`
    (roadmap 3.1): it is the record's search root value, already unscaled
    to `[-1, 1]` by `tkformats.selfplay_dataset.read_tksp` (`0.0` filler on
    a format version 1 file, see `TkspData`'s docstring). `game_id` and
    `flags` are still not carried into the batch: they are only used to
    decide the train/val split (`train_val_split`/`train_val_split_many`).
    """

    def __init__(self, data: TkspData, indices: np.ndarray | slice | None = None) -> None:
        if indices is None:
            indices = slice(None)
        self.inputs = torch.from_numpy(np.ascontiguousarray(data.inputs[indices]))
        self.policy = torch.from_numpy(np.ascontiguousarray(data.policy[indices]))
        self.result = torch.from_numpy(np.ascontiguousarray(data.result[indices]))
        self.margin = torch.from_numpy(np.ascontiguousarray(data.margin[indices]))
        self.ply = torch.from_numpy(np.ascontiguousarray(data.ply[indices]))
        self.root_value = torch.from_numpy(np.ascontiguousarray(data.root_value[indices]))

    def __len__(self) -> int:
        return self.inputs.shape[0]

    def __getitem__(self, idx: int):
        return (
            self.inputs[idx],
            self.policy[idx],
            self.result[idx],
            self.margin[idx],
            self.ply[idx],
            self.root_value[idx],
        )


class Split(NamedTuple):
    """Training/validation split of a `TkspData`."""

    train: TkspDataset
    val: TkspDataset


# If the validation fraction actually achieved by the nearest game boundary
# cut strays from the requested one by more than this (in absolute value),
# we warn instead of failing: an unattended training run should not die over
# a deviation that is still a reasonable `val_fraction`, just different from
# the one requested.
_VAL_FRACTION_WARN_TOLERANCE = 0.05


def _nearest_game_boundary_split(game_id: np.ndarray, val_fraction: float, context: str) -> int:
    """Returns `n_train` such that `data[:n_train]` is training and
    `data[n_train:]` is validation, cutting at the game boundary (the point
    where `game_id` changes value) closest to the fractional point
    `n * (1 - val_fraction)` -- the point that would give exactly
    `val_fraction` if a cut at any single record were possible.

    Only considers interior boundaries (between index 1 and `n - 1`). If the
    validation fraction actually achieved strays from the requested one by
    more than `_VAL_FRACTION_WARN_TOLERANCE`, issues a `warnings.warn` with
    the requested fraction, the achieved one, and how many games the file
    has -- this can happen with few, large games, where interior boundaries
    are far apart (e.g. two games of 9,000 records each have only one
    interior boundary, at 9,000, so any `val_fraction` other than 0.5 ends
    up skewed).

    If there is no interior boundary at all -- i.e. every `game_id` is the
    same value (a single game across the whole file/split) -- it degrades to
    the usual approximate contiguous cut (`max(1, round(n * val_fraction))`
    trailing records, same criterion as the `has_game_id=False` branch) and
    warns with `warnings.warn` explaining why, instead of raising
    `ValueError`: an unattended training run should not abort mid-campaign
    just because one file in the window turned out to have a single game.
    `context` identifies the responsible file/dataset in the message.
    """
    n = len(game_id)
    target = n * (1.0 - val_fraction)
    boundaries = np.nonzero(np.diff(game_id) != 0)[0] + 1
    if boundaries.size == 0:
        n_val = max(1, int(round(n * val_fraction)))
        n_train = n - n_val
        if n_train <= 0:
            raise ValueError(
                f"val_fraction={val_fraction} leaves 0 training records out of "
                f"{n} total in {context} (a single game, no boundary cut possible)"
            )
        warnings.warn(
            f"{context} contains a single game (constant game_id, n={n}): there is "
            "no game boundary to cut at, degrading to the usual approximate "
            f"contiguous cut ({n_train} training / {n_val} validation) instead of "
            "failing",
            stacklevel=2,
        )
        return n_train

    closest = boundaries[np.argmin(np.abs(boundaries.astype(np.float64) - target))]
    n_train = int(closest)
    games = int(boundaries.size) + 1
    achieved_fraction = (n - n_train) / n
    if abs(achieved_fraction - val_fraction) > _VAL_FRACTION_WARN_TOLERANCE:
        warnings.warn(
            f"{context}: val_fraction requested {val_fraction:.4f}, achieved "
            f"{achieved_fraction:.4f} after cutting at the nearest game boundary "
            f"({games} games in the file, n={n} records)",
            stacklevel=2,
        )
    return n_train


def train_val_split(data: TkspData, val_fraction: float = 0.1) -> Split:
    """Splits `data` into training/validation.

    Two branches, depending on `data.has_game_id`:

    - `has_game_id` is `True` (a format version 2 file, or a window
      concatenated from several -- see `_concat_datas`): the cut is adjusted
      to the game boundary closest to `val_fraction`
      (`_nearest_game_boundary_split`), so that no complete game ends up
      split between training and validation. Positions from the same game
      are strongly correlated (they share most of the board and, above all,
      the same final result/margin); splitting them between the two sides is
      information leakage and makes the validation loss look better than it
      really is.

    - `has_game_id` is `False` (a format version 1 file, with no per-record
      game identifier): behaviour is **exactly the same as before** this
      game-aware split existed -- an approximate contiguous cut at the end
      of the file (`max(1, round(n * val_fraction))` trailing records), with
      the usual justification: records in a self-play `.tksp` file are
      grouped by game in the order they were written, so a contiguous cut at
      the end approximates a split by whole games without the format needing
      to store an explicit identifier.
    """
    if not 0.0 < val_fraction < 1.0:
        raise ValueError(f"val_fraction must be in (0, 1), got {val_fraction}")

    n = len(data)
    if data.has_game_id:
        n_train = _nearest_game_boundary_split(data.game_id, val_fraction, context="the dataset")
    else:
        n_val = max(1, int(round(n * val_fraction)))
        n_train = n - n_val
        if n_train <= 0:
            raise ValueError(
                f"val_fraction={val_fraction} leaves 0 training records out of {n} total"
            )

    train_slice = slice(0, n_train)
    val_slice = slice(n_train, n)
    return Split(train=TkspDataset(data, train_slice), val=TkspDataset(data, val_slice))


def train_val_split_many(datas: list[TkspData], val_fraction: float = 0.1) -> Split:
    """Splits several `TkspData` (a replay window of several self-play
    generations) into training/validation, cutting **each file
    separately** before concatenating.

    **Consumes `datas`:** this function empties the list it receives
    (`pop()`, see the memory note below) as it processes each element, so it
    can drop each `TkspData` as soon as it has contributed its two chunks
    without waiting for the whole function to finish. The caller must not
    reuse `datas` after this call -- that is why the signature asks for an
    explicit `list` (not a read-only `Sequence`): a tuple or other immutable
    sequence cannot be emptied and would silently lose the progressive
    release.

    Each file's cut follows the same criterion as `train_val_split`: if
    `all(d.has_game_id for d in datas)` is `True`, each file is cut at its
    game boundary closest to `val_fraction`
    (`_nearest_game_boundary_split`); if any file in the window is format
    version 1 (with no real `game_id`), all of them are treated as if none
    had it and the usual approximate contiguous cut is used
    (`max(1, round(n * val_fraction))` trailing records per file) -- mixing
    the two criteria within a single window would be inconsistent without
    adding anything, since the result would equally lose the "no game
    split" guarantee for version 1 files. Takes `ruleset_tag` from
    `datas[0]` without validating that the rest match -- a caller contract
    (`train_az.py::train` already validates the whole window with
    `require_matching_ruleset_tag` before calling here).

    Rationale (why this is not simply concatenating everything and calling
    `train_val_split` once): if all files were concatenated first and a
    single contiguous block were cut off the end of the resulting set,
    validation would fall entirely within the last dataset in the window
    (the most recent one, usually the smallest) and would stop measuring
    what is actually being trained -- a window with several older
    generations in the background. Cutting per file, each generation in the
    window contributes its own final cut as validation (by game boundary if
    `has_game_id`, by approximate contiguous block if not) and the chunks
    are concatenated on one side (training) and the other (validation), in
    the same order the files come in.

    `game_id` in the result gets the same treatment as in `_concat_datas`:
    when `has_game_id` is `True`, each file shifts its ids by the running
    maximum id seen so far + 1, so that ids from different files that
    numbered their games from zero independently do not collide.

    With a single entry in `datas`, the result matches
    `train_val_split(datas[0], val_fraction)`.

    Memory note (why this does not do `np.concatenate` over chunks split
    with slicing): a slice of a NumPy array is a view, not a copy -- it
    keeps the whole source file's array alive. Splitting each `TkspData`
    into two views (training/validation) and then concatenating each side
    separately would force keeping in memory at once the complete input
    `TkspData`s *and* the two already-concatenated results, exactly the
    doubled-peak-memory problem this function exists to avoid (see the
    addendum to `train_az.py::train`: a two-generation window is ~4.5 GB
    decoded, and the reference machine only has ~7 GB free). Instead, this
    function preallocates the output arrays at their exact final size
    (`DATA_FIELDS`/`DATA_FIELD_SPECS`) and copies each file's chunk directly
    into its slot; as soon as a file has contributed its two chunks, this
    function removes it from `datas` with `pop(0)` -- when it finishes,
    `datas` is left **empty** (not a list of `None`: that would still be a
    state a future caller could read by mistake without noticing it is no
    longer valid) -- so that, if the caller does not keep another reference
    of its own either, that file is actually freed before processing the
    next one, instead of waiting for the whole function to finish. That is
    why `train_az.py` does not reuse its `per_file_data` list after calling
    here: passing it as-is (not a copy) is what makes this progressive
    release effective.
    """
    if not 0.0 < val_fraction < 1.0:
        raise ValueError(f"val_fraction must be in (0, 1), got {val_fraction}")
    if not datas:
        raise ValueError("train_val_split_many requires at least one TkspData")

    has_game_id = all(d.has_game_id for d in datas)

    splits: list[tuple[int, int]] = []
    for index, data in enumerate(datas):
        n = len(data)
        if has_game_id:
            n_train = _nearest_game_boundary_split(
                data.game_id, val_fraction, context=f"the file at index {index} of the window"
            )
            n_val = n - n_train
        else:
            n_val = max(1, int(round(n * val_fraction)))
            n_train = n - n_val
            if n_train <= 0:
                raise ValueError(
                    f"val_fraction={val_fraction} leaves 0 training records out of "
                    f"{n} total in the file at index {index} of the window (n={n})"
                )
        splits.append((n_train, n_val))

    total_train = sum(n_train for n_train, _ in splits)
    total_val = sum(n_val for _, n_val in splits)
    ruleset_tag = datas[0].ruleset_tag

    train_arrays = {
        field: np.empty((total_train, *shape), dtype=dtype)
        for field, (shape, dtype) in DATA_FIELD_SPECS.items()
    }
    val_arrays = {
        field: np.empty((total_val, *shape), dtype=dtype)
        for field, (shape, dtype) in DATA_FIELD_SPECS.items()
    }

    train_offset = 0
    val_offset = 0
    game_id_offset = 0
    for n_train, n_val in splits:
        # pop(0) instead of indexing: takes this `TkspData` out of `datas`
        # before copying its two chunks, so `datas` ends up empty when done
        # (see the docstring's memory note) and, if the caller does not
        # keep another reference of its own, this object becomes free for
        # the garbage collector as soon as `data` is reassigned in the next
        # iteration.
        data = datas.pop(0)

        for field in DATA_FIELDS:
            if field == "game_id":
                continue  # handled separately below: needs a per-file shift
            arr = getattr(data, field)
            train_arrays[field][train_offset : train_offset + n_train] = arr[:n_train]
            val_arrays[field][val_offset : val_offset + n_val] = arr[n_train:]

        # Same reason as in `_concat_datas`: two different files number
        # their games from 0 independently, so each one needs to be shifted
        # by the maximum id seen so far + 1 so they do not collide in the
        # result. When `has_game_id` is `False` this is a no-op in
        # practice (every `game_id` is the -1 filler).
        shifted_game_id = data.game_id + game_id_offset if has_game_id else data.game_id
        train_arrays["game_id"][train_offset : train_offset + n_train] = shifted_game_id[:n_train]
        val_arrays["game_id"][val_offset : val_offset + n_val] = shifted_game_id[n_train:]
        if has_game_id and len(data.game_id) > 0:
            game_id_offset += int(data.game_id.max()) + 1

        train_offset += n_train
        val_offset += n_val

    train_data = TkspData(ruleset_tag=ruleset_tag, has_game_id=has_game_id, **train_arrays)
    val_data = TkspData(ruleset_tag=ruleset_tag, has_game_id=has_game_id, **val_arrays)
    return Split(train=TkspDataset(train_data), val=TkspDataset(val_data))
