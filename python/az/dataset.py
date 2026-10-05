"""Training-side logic over the self-play `.tksp` dataset (ADR 0016 D5,
addendum "Step 5"; extended to format version 2 in Phase 7, Block C;
rewritten disk-backed in roadmap 3.4).

The format reader itself (header, checksum, record layout, both versions,
and the `numpy.memmap` reader `open_tksp_memmap`/`TkspMemmap`) lives in
`tkformats.selfplay_dataset` (source of truth in Rust:
`crates/tk-formats/src/selfplay_dataset.rs`); whoever needs those format
names imports them directly from there, not from this module. This module
adds the training-specific logic that does not belong in a generic reader:
windowing across several generations and a training/validation split aware
of game boundaries, all **without decoding the window into RAM at once**
(`TkspWindow`/`TkspSplit`, roadmap 3.4).

**Roadmap 3.4 replaced the whole in-RAM path** (`TkspDataset`,
`read_tksp_many`, `train_val_split`/`train_val_split_many`, the
`move_to_device`/GPU-resident-tensor fast path in `train_az.py`) with this
disk-backed one (ADR 0021 D7: no second implementation of the same idea
kept around). The previous version capped the replay window at 2 files by
RAM (~1.5 GB decoded each); this version opens each file with
`numpy.memmap` and only ever decodes the rows a batch actually asks for
(`TkspMemmap.gather`), so the window size is no longer bounded by how much
decoded data fits in RAM at once. A `numpy.memmap` over a small file is
about as fast as the old in-RAM path in practice (the OS page cache keeps
its pages resident after the first read of an epoch), so there is no
separate "small dataset" fast path to keep.

`result` and `margin` are from the perspective of whoever moves in that
position, not from white's (same criterion as `tkformats.nnue_dataset`). The
`ply` field is what enables the by-game-phase loss monitoring that
`docs/history/fase-5.md` §Risks requires (see `PLY_BINS` in `train_az.py`).
"""

from __future__ import annotations

import warnings
from collections.abc import Iterator, Sequence
from pathlib import Path

import numpy as np
import torch

from tkformats.selfplay_dataset import (
    RULESET_NAMES,
    TkspError,
    TkspMemmap,
    open_tksp_memmap,
)

__all__ = [
    "TkspSplit",
    "TkspWindow",
    "require_matching_input_len",
    "require_matching_ruleset_tag",
]


def require_matching_ruleset_tag(
    paths: Sequence[str | Path], memmaps: Sequence[TkspMemmap]
) -> None:
    """Raises `TkspError` if two of `memmaps` (already opened from the
    corresponding `paths`, same order, same length) declare a different
    `ruleset_tag` -- names the first two files that disagree.
    """
    path_list = list(paths)
    memmap_list = list(memmaps)
    if len(path_list) != len(memmap_list):
        raise ValueError(
            f"paths and memmaps must have the same length ({len(path_list)} vs "
            f"{len(memmap_list)})"
        )
    if not memmap_list:
        return

    first_path, first_mm = path_list[0], memmap_list[0]
    for path, mm in zip(path_list[1:], memmap_list[1:]):
        if mm.ruleset_tag != first_mm.ruleset_tag:
            raise TkspError(
                "ruleset_tag mismatch between the .tksp files of the training "
                f"window: {first_path} declares {first_mm.ruleset_tag} "
                f"({RULESET_NAMES[first_mm.ruleset_tag]}), {path} declares "
                f"{mm.ruleset_tag} ({RULESET_NAMES[mm.ruleset_tag]}) -- mixing "
                "different rulesets in a single training run makes no sense"
            )


def require_matching_input_len(
    paths: Sequence[str | Path], memmaps: Sequence[TkspMemmap]
) -> None:
    """Raises `TkspError` if two of `memmaps` (already opened from the
    corresponding `paths`, same order, same length) declare a different
    `input_len` -- names the first two files that disagree. The 237-wide NNUE
    encoding and the 407-wide `az` encoding are unrelated column-wise, so a
    window (and the network trained on it) has exactly one width, the one its
    files share (roadmap 3.8).
    """
    path_list = list(paths)
    memmap_list = list(memmaps)
    if len(path_list) != len(memmap_list):
        raise ValueError(
            f"paths and memmaps must have the same length ({len(path_list)} vs "
            f"{len(memmap_list)})"
        )
    if not memmap_list:
        return

    first_path, first_mm = path_list[0], memmap_list[0]
    for path, mm in zip(path_list[1:], memmap_list[1:]):
        if mm.input_len != first_mm.input_len:
            raise TkspError(
                "input_len mismatch between the .tksp files of the training "
                f"window: {first_path} declares {first_mm.input_len}, {path} "
                f"declares {mm.input_len} -- a window has a single input width"
            )


# Same tolerance/rationale as before this rewrite: an unattended training run
# should not die over a validation fraction that strays from the requested
# one, just warn.
_VAL_FRACTION_WARN_TOLERANCE = 0.05


def _file_split_point(
    game_id: np.ndarray, has_game_id: bool, val_fraction: float, context: str
) -> int:
    """Returns `n_train` such that local indices `[0, n_train)` are training
    and `[n_train, n)` are validation for one file of the window, cutting at
    the game boundary (where `game_id` changes value) closest to the
    fractional point `n * (1 - val_fraction)` -- same algorithm this module
    used before the disk-backed rewrite, now fed `game_id` from
    `TkspMemmap.game_ids()` (a single-column read) instead of a fully
    decoded `TkspData`.

    `has_game_id=False` (a format version 1 file, where `game_ids()` returns
    the `-1` filler for the whole file, not a real per-record id) always
    takes the approximate contiguous cut `max(1, round(n * val_fraction))`
    trailing records, silently -- exactly the behaviour this module had
    before any by-game-boundary split existed, kept unchanged for that case.

    `has_game_id=True` but every `game_id` in the file equal (a single real
    game spanning the whole file) also degrades to that same contiguous
    cut, but with a `warnings.warn` explaining why: an unattended training
    run should not abort mid-campaign over one window file with a single
    game, but this case is worth flagging since it usually was not
    intended.
    """
    n = len(game_id)
    if not has_game_id:
        n_val = max(1, int(round(n * val_fraction)))
        n_train = n - n_val
        if n_train <= 0:
            raise ValueError(
                f"val_fraction={val_fraction} leaves 0 training records out of "
                f"{n} total in {context} (n={n})"
            )
        return n_train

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
            stacklevel=3,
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
            stacklevel=3,
        )
    return n_train


# Defaults for the chunked shuffle `iter_batches` uses when `shuffle=True`
# (roadmap 3.4, throughput for a window larger than RAM): a plain
# `rng.permutation(n)` scatters consecutive dataset-local indices uniformly
# at random, which on a window backed by `numpy.memmap` turns every batch
# into a fully random-access read pattern -- fine once the OS page cache
# already holds the window, ruinous the first time through a window larger
# than RAM. Instead, records are grouped into contiguous `_CHUNK_SIZE`-sized
# chunks (each chunk is a sequential read), the *order of chunks* is
# shuffled, and a buffer of `_BUFFER_CHUNKS` chunks at a time is loaded and
# shuffled *within itself* before batches are drawn from it -- the same
# shuffle-buffer trick tf.data/WebDataset use for sequential-file training.
# This does not produce a uniform-random permutation of the whole split (a
# record can only land next to records from its own buffer of chunks, not
# any record in the split), but it is close enough for SGD while keeping
# every read within a chunk sequential.
_CHUNK_SIZE = 65_536
_BUFFER_CHUNKS = 8


class TkspSplit:
    """One side (training or validation) of a replay window, backed by
    `numpy.memmap` (roadmap 3.4): holds a reference to the window's already-
    opened `TkspMemmap`s and, per file, the local index range this side
    covers -- no file content is copied at construction time.

    Not constructed directly; use `TkspWindow.train_split()`/`val_split()`.
    """

    def __init__(
        self,
        memmaps: list[TkspMemmap],
        ranges: list[tuple[int, int]],
        *,
        max_records: int | None = None,
        seed: int = 0,
        plies: np.ndarray | None = None,
        late_ply: int = 30,
        late_keep: float = 1.0,
    ) -> None:
        self._memmaps = memmaps
        self._ranges = ranges
        sizes = [end - start for start, end in ranges]
        self._cum_sizes = np.concatenate([[0], np.cumsum(sizes)])
        # Precomputed once here, not rebuilt on every `_resolve` call: the
        # per-row Python list this used to be (`[self._ranges[i][0] for i in
        # file_index]`, one Python-level iteration per row of every batch)
        # showed up as real overhead over a window large enough that a
        # batch's `file_index` array is not tiny.
        self._range_starts = np.array([start for start, _ in ranges], dtype=np.int64)
        total = int(self._cum_sizes[-1])

        # `_active` maps a dataset-local index (what `__len__`/`iter_batches`
        # expose) to a "global window offset" (an index into the
        # concatenation of every file's covered range, in file order) --
        # identity when there is no subsampling, a sorted uniform sample of
        # size `max_records` otherwise. Sorting the sample keeps records
        # from the same file adjacent, which is not required for
        # correctness but avoids needlessly scattering every batch across
        # every file in the window.
        #
        # Phase balance (roadmap 3.15): with `late_keep < 1.0` the active set
        # first loses a random `1 - late_keep` of the rows whose `ply` is
        # `>= late_ply` (every earlier row stays), *then* `max_records` caps
        # what is left. `plies` is the per-window-offset `ply` column (cached
        # by `TkspWindow`, 2 bytes a record, so no file page is touched here);
        # the draw uses its own generator keyed by `seed`, so the same seed
        # gives the same selection and `late_keep = 1.0` consumes no
        # randomness at all (the batches are then bit for bit what they were
        # before this switch existed). The kept count of each phase is exposed
        # as `n_early`/`n_late` (`None` when no filtering was asked for).
        self.n_early: int | None = None
        self.n_late: int | None = None
        active = np.arange(total)
        if late_keep < 1.0:
            if plies is None or plies.shape[0] != total:
                raise ValueError("late_keep < 1.0 needs the ply column of the covered ranges")
            late_rows = np.nonzero(plies >= late_ply)[0]
            keep_late = int(round(late_keep * late_rows.shape[0]))
            phase_rng = np.random.default_rng((seed, 1))
            kept_late_rows = phase_rng.choice(late_rows, size=keep_late, replace=False)
            active = np.sort(np.concatenate([np.nonzero(plies < late_ply)[0], kept_late_rows]))
            self.n_late = keep_late
            self.n_early = int(active.shape[0]) - keep_late
        if max_records is not None and active.shape[0] > max_records:
            rng = np.random.default_rng(seed)
            picked = np.sort(rng.choice(active.shape[0], size=max_records, replace=False))
            active = active[picked]
            if plies is not None:
                self.n_late = int((plies[active] >= late_ply).sum())
                self.n_early = max_records - self.n_late
        self._active = active

    def __len__(self) -> int:
        return int(self._active.shape[0])

    def _resolve(self, window_offsets: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
        """Maps window offsets (as defined in `__init__`) to `(file_index,
        local_index)` pairs, `local_index` already shifted by each file's
        range start so it can index straight into `TkspMemmap.records`.
        Fully vectorised: no per-row Python loop, however large
        `window_offsets` is.
        """
        file_index = np.searchsorted(self._cum_sizes, window_offsets, side="right") - 1
        file_index = np.clip(file_index, 0, len(self._ranges) - 1)
        local_index = window_offsets - self._cum_sizes[file_index] + self._range_starts[file_index]
        return file_index, local_index

    def _gather_batch(
        self, local_order: np.ndarray
    ) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor]:
        """Decodes the dataset-local indices `local_order` (in the order
        given) into one `(inputs, policy, result, margin, ply, root_value)`
        batch, grouped by file so a batch spanning several files of the
        window issues one `TkspMemmap.gather` call per file involved, not
        one per row. Within each file, the indices are sorted before
        `gather` (`TkspMemmap.gather`'s fancy indexing turns into a
        sequential read when its argument is sorted, a random-access one
        otherwise) and the rows are reordered back to `local_order`'s
        original order afterwards, so sorting here is purely a throughput
        detail: the returned batch's row order still matches `local_order`.
        """
        window_offsets = self._active[local_order]
        file_index, local_index = self._resolve(window_offsets)

        input_chunks, policy_chunks, result_chunks = [], [], []
        margin_chunks, ply_chunks, root_value_chunks = [], [], []
        # Output position (within this batch) of each row gathered below,
        # built up file by file so the concatenation at the end can be
        # permuted back into `local_order`'s original order in one shot.
        output_positions: list[np.ndarray] = []

        for file_i in np.unique(file_index):
            mask = file_index == file_i
            positions = np.nonzero(mask)[0]
            idx = local_index[mask]
            sort_order = np.argsort(idx)
            data = self._memmaps[file_i].gather(idx[sort_order])
            input_chunks.append(data.inputs)
            policy_chunks.append(data.policy)
            result_chunks.append(data.result)
            margin_chunks.append(data.margin)
            ply_chunks.append(data.ply)
            root_value_chunks.append(data.root_value)
            output_positions.append(positions[sort_order])

        # `inverse[k]` is where row `k` of the (file-grouped, sorted) gather
        # belongs in the batch's final row order -- applying it undoes both
        # the grouping by file and the sort-for-sequential-read within each
        # file in a single fancy-index pass.
        inverse = np.empty(len(local_order), dtype=np.int64)
        inverse[np.concatenate(output_positions)] = np.arange(len(local_order))

        return (
            torch.from_numpy(np.concatenate(input_chunks)[inverse]),
            torch.from_numpy(np.concatenate(policy_chunks)[inverse]),
            torch.from_numpy(np.concatenate(result_chunks)[inverse]),
            torch.from_numpy(np.concatenate(margin_chunks)[inverse]),
            torch.from_numpy(np.concatenate(ply_chunks)[inverse]),
            torch.from_numpy(np.concatenate(root_value_chunks)[inverse]),
        )

    def iter_batches(
        self,
        batch_size: int,
        *,
        shuffle: bool,
        seed: int | None = None,
        chunk_size: int = _CHUNK_SIZE,
        buffer_chunks: int = _BUFFER_CHUNKS,
    ) -> Iterator[tuple[torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor]]:
        """Yields `(inputs, policy, result, margin, ply, root_value)`
        batches, decoding from the underlying memmaps only the rows each
        batch needs.

        `shuffle=False`: dataset-local indices `0..len(self)` in order,
        batched contiguously -- already sequential per file, nothing to
        buffer.

        `shuffle=True`: the chunk-and-buffer shuffle this module uses
        instead of a single `rng.permutation(len(self))` (see the module
        constants `_CHUNK_SIZE`/`_BUFFER_CHUNKS` for why). Every record is
        yielded exactly once per call, in some order determined by `seed`
        (same `seed` -> same order; a different `seed` -> a different one).
        """
        n = len(self)
        if not shuffle:
            order = np.arange(n)
            for start in range(0, n, batch_size):
                yield self._gather_batch(order[start : start + batch_size])
            return

        rng = np.random.default_rng(seed)
        chunk_starts = np.arange(0, n, chunk_size)
        chunk_order = rng.permutation(len(chunk_starts))

        leftover = np.empty(0, dtype=np.int64)
        for buf_start in range(0, len(chunk_order), buffer_chunks):
            buf_chunk_ids = chunk_order[buf_start : buf_start + buffer_chunks]
            buf_parts = [leftover] + [
                np.arange(chunk_starts[c], min(chunk_starts[c] + chunk_size, n))
                for c in buf_chunk_ids
            ]
            buf_indices = rng.permutation(np.concatenate(buf_parts))

            n_full_batches = len(buf_indices) // batch_size
            n_full = n_full_batches * batch_size
            for start in range(0, n_full, batch_size):
                yield self._gather_batch(buf_indices[start : start + batch_size])
            leftover = buf_indices[n_full:]

        if len(leftover) > 0:
            yield self._gather_batch(leftover)


class TkspWindow:
    """A replay window of one or several `.tksp` files, opened with
    `numpy.memmap` (roadmap 3.4): decides the per-file train/validation
    split point once, at construction, from a cheap `game_id`-only read
    (`TkspMemmap.game_ids()`), and hands out `TkspSplit`s that decode actual
    records lazily, batch by batch.

    Each file's cut follows the same criterion this module used before the
    rewrite: if the file has real `game_id`s (`TkspMemmap.has_game_id`,
    format version 2), the cut lands on the game boundary closest to
    `val_fraction`; otherwise it degrades to the approximate contiguous cut
    `max(1, round(n * val_fraction))` trailing records. Each file
    contributes its **own** cut before concatenating (not one cut on the
    concatenation of all files) -- with several generations in the window,
    a single cut off the end of the concatenation would put validation
    entirely inside the most recent (and usually smallest) file and stop
    measuring what the rest of the window is training on.

    All files of a window must share one `input_len` (237 or 407, roadmap
    3.8; `require_matching_input_len`); it is exposed as `input_len` and is the
    width of every batch's `inputs`.
    """

    def __init__(
        self,
        paths: Sequence[str | Path],
        *,
        val_fraction: float = 0.1,
        verify_checksum: bool = False,
    ) -> None:
        if not 0.0 < val_fraction < 1.0:
            raise ValueError(f"val_fraction must be in (0, 1), got {val_fraction}")
        path_list = [Path(p) for p in paths]
        if not path_list:
            raise ValueError("TkspWindow requires at least one path")

        self.paths = path_list
        self.memmaps = [open_tksp_memmap(p, verify_checksum=verify_checksum) for p in path_list]
        require_matching_ruleset_tag(path_list, self.memmaps)
        require_matching_input_len(path_list, self.memmaps)
        self.input_len = self.memmaps[0].input_len
        self.ruleset_tag = self.memmaps[0].ruleset_tag
        self.total_stones = self.memmaps[0].total_stones
        self.record_count = sum(mm.record_count for mm in self.memmaps)

        self._train_ply_cache: np.ndarray | None = None
        self._train_ranges: list[tuple[int, int]] = []
        self._val_ranges: list[tuple[int, int]] = []
        for index, (path, mm) in enumerate(zip(path_list, self.memmaps)):
            n = mm.record_count
            n_train = _file_split_point(
                mm.game_ids(), mm.has_game_id, val_fraction,
                context=f"the file at index {index} of the window ({path})",
            )
            self._train_ranges.append((0, n_train))
            self._val_ranges.append((n_train, n))

    def n_train(self) -> int:
        """Total training records across the whole window (sum over files)."""
        return sum(end - start for start, end in self._train_ranges)

    def n_val(self) -> int:
        """Total validation records across the whole window (sum over files)."""
        return sum(end - start for start, end in self._val_ranges)

    def train_split(
        self,
        *,
        max_records: int | None = None,
        seed: int = 0,
        late_ply: int = 30,
        late_keep: float = 1.0,
    ) -> TkspSplit:
        """Training side of the window. `max_records`, if given and smaller
        than `n_train()`, subsamples uniformly at random (`seed`, so the
        sample is deterministic and reproducible) instead of using every
        training record -- for a window large enough that a full epoch over
        it is not affordable (`--window-max-records`, roadmap 3.4).

        `late_keep` in `(0, 1]` (roadmap 3.15, `--late-ply`/`--late-keep`)
        keeps every training record with `ply < late_ply` and a random
        `late_keep` fraction (exactly `round(late_keep * n_late)` rows, drawn
        from `seed`) of those with `ply >= late_ply`, applied before
        `max_records`. `1.0` (the default) is no filtering at all.
        Validation is not subsampled by this parameter: `val_split` reports
        the loss over the split it was given, and shrinking it would make
        that measurement noisier for no benefit (validation is already the
        smaller, cheaper side).
        """
        if not 0.0 < late_keep <= 1.0:
            raise ValueError(f"late_keep must be in (0, 1], got {late_keep}")
        plies = self._train_plies() if late_keep < 1.0 else None
        return TkspSplit(
            self.memmaps, self._train_ranges, max_records=max_records, seed=seed,
            plies=plies, late_ply=late_ply, late_keep=late_keep,
        )

    def _train_plies(self) -> np.ndarray:
        """The `ply` column of the training ranges, concatenated in window
        order (what `TkspSplit` indexes by window offset). Read once, cached:
        a single-column pass over each file, like `TkspMemmap.game_ids()`.
        """
        if self._train_ply_cache is None:
            self._train_ply_cache = np.concatenate(
                [
                    np.array(mm.records["ply"][start:end])
                    for mm, (start, end) in zip(self.memmaps, self._train_ranges)
                ]
            )
        return self._train_ply_cache

    def val_split(self, *, max_records: int | None = None, seed: int = 0) -> TkspSplit:
        """Validation side of the window.

        `train_az.py` never subsamples validation (see `train_split`'s
        docstring: shrinking it would only make the reported loss noisier
        for no benefit), so it always calls this with no arguments, which
        keeps the pre-existing behaviour exactly (`max_records=None`, the
        whole validation range). `max_records`/`seed` exist for a caller
        that deliberately wants a fast, deterministic subsample of
        validation instead -- e.g. `diagnose.py --net`, which can be asked
        to scan hundreds of thousands of records purely to describe an
        already-trained network, not to pick a best checkpoint the way
        `train_az.py`'s early stopping does.
        """
        return TkspSplit(self.memmaps, self._val_ranges, max_records=max_records, seed=seed)
