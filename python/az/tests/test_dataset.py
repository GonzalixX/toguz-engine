"""Tests for `dataset.py`'s disk-backed windowing/splitting logic
(`TkspWindow`/`TkspSplit`, roadmap 3.4).

The pure format-reading tests (header/CRC-32/record-decoding/memmap, both
format versions) live in `python/tkformats/tests/test_selfplay_dataset.py`;
this file only exercises what is specific to training: deciding a per-file
train/validation split point without decoding the whole window, and reading
batches back out of it lazily via `numpy.memmap`.

Ground truth for content correctness comes from `read_tksp` (the plain,
fully-decoded reader) applied to the same bytes -- there is no separate
in-RAM windowing path left to compare against (roadmap 3.4 deleted it, ADR
0021 D7): the whole point of this file is to show the disk-backed path
reads back exactly the same records the fully-decoded reader would.
"""

from __future__ import annotations

import struct
import warnings
import zlib
from pathlib import Path

import numpy as np
import pytest
import torch

from dataset import TkspSplit, TkspWindow, require_matching_ruleset_tag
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
    open_tksp_memmap,
    read_tksp,
)

_HEADER_STRUCT = struct.Struct("<4sIBIIQI")


def _pack_record(seed: float, ply: int) -> bytes:
    input_values = np.array([seed + i * 0.5 for i in range(INPUT_LEN)], dtype="<f4")
    policy_values = np.array([i / POLICY_LEN for i in range(POLICY_LEN)], dtype="<f4")
    body = input_values.tobytes() + policy_values.tobytes()
    body += struct.pack("<hhH", 1, 12, ply)
    assert len(body) == RECORD_LEN_V1
    return body


def _write_tksp(path: Path, ruleset_tag: int, records: list[bytes]) -> None:
    body = b"".join(records)
    checksum = zlib.crc32(body) & 0xFFFFFFFF
    header = _HEADER_STRUCT.pack(
        MAGIC, FORMAT_VERSION_V1, ruleset_tag, INPUT_LEN, POLICY_LEN, len(records), checksum
    )
    assert len(header) == HEADER_LEN
    path.write_bytes(header + body)


def _pack_record_v2(
    seed: float, ply: int, game_id: int, root_value_quantized: int, flags: int = 0
) -> bytes:
    input_values = np.array([seed + i * 0.5 for i in range(INPUT_LEN)], dtype="<f4")
    policy_values = np.array([i / POLICY_LEN for i in range(POLICY_LEN)], dtype="<f4")
    body = input_values.tobytes() + policy_values.tobytes()
    body += struct.pack("<hhH", 1, 12, ply)
    body += struct.pack("<IhB", game_id, root_value_quantized, flags)
    assert len(body) == RECORD_LEN_V2
    return body


def _write_tksp_v2(path: Path, ruleset_tag: int, records: list[bytes]) -> None:
    body = b"".join(records)
    checksum = zlib.crc32(body) & 0xFFFFFFFF
    header = _HEADER_STRUCT.pack(
        MAGIC, FORMAT_VERSION_V2, ruleset_tag, INPUT_LEN, POLICY_LEN, len(records), checksum
    )
    assert len(header) == HEADER_LEN
    path.write_bytes(header + body)


def _write_tksp_v2_games(path: Path, ruleset_tag: int, game_sizes: list[int]) -> None:
    """Writes a v2 `.tksp` file made of consecutive games, one game per
    entry of `game_sizes`, sequential `game_id` starting at 0, `ply`
    resetting to 0 at the start of each game -- for tests of the by-game
    split logic. `input[:, 0] == game_id * 100 + ply` (`_expected_seeds`
    reproduces this).
    """
    records = []
    for game_id, size in enumerate(game_sizes):
        for ply in range(size):
            root_value = ((game_id * 37 + ply) % 2001) - 1000  # varied, in [-1000, 1000]
            records.append(
                _pack_record_v2(
                    seed=float(game_id * 100 + ply), ply=ply, game_id=game_id,
                    root_value_quantized=root_value,
                )
            )
    _write_tksp_v2(path, ruleset_tag, records)


def _expected_seeds(game_sizes: list[int]) -> list[float]:
    seeds = []
    for game_id, size in enumerate(game_sizes):
        for ply in range(size):
            seeds.append(float(game_id * 100 + ply))
    return seeds


def _collect(split: TkspSplit) -> tuple[torch.Tensor, ...]:
    """Reads every batch of `split` in one go (`batch_size=len(split)`,
    `shuffle=False`) and returns the single resulting batch -- for tests
    that want the whole split's content as plain tensors, in window order.
    """
    n = len(split)
    if n == 0:
        return tuple(torch.empty(0) for _ in range(6))
    batches = list(split.iter_batches(batch_size=n, shuffle=False))
    assert len(batches) == 1
    return batches[0]


# -- require_matching_ruleset_tag --------------------------------------------


def test_require_matching_ruleset_tag_rejects_mismatch(tmp_path: Path) -> None:
    path_a = tmp_path / "a.tksp"
    path_b = tmp_path / "b.tksp"
    _write_tksp(path_a, ruleset_tag=3, records=[_pack_record(1.0, 0)])
    _write_tksp(path_b, ruleset_tag=0, records=[_pack_record(2.0, 1)])

    with pytest.raises(TkspError, match="ruleset_tag"):
        TkspWindow([path_a, path_b])

    # Also exercised directly, against already-opened memmaps.
    mm_a = open_tksp_memmap(path_a)
    mm_b = open_tksp_memmap(path_b)
    with pytest.raises(TkspError, match="ruleset_tag"):
        require_matching_ruleset_tag([path_a, path_b], [mm_a, mm_b])


# -- TkspWindow / TkspSplit: content matches read_tksp -----------------------


def test_single_file_v1_split_matches_read_tksp_contiguous_cut(tmp_path: Path) -> None:
    path = tmp_path / "sample.tksp"
    records = [_pack_record(float(i), i) for i in range(20)]
    _write_tksp(path, ruleset_tag=0, records=records)
    full = read_tksp(path)

    window = TkspWindow([path], val_fraction=0.25)
    assert window.n_train() == 15
    assert window.n_val() == 5

    train = _collect(window.train_split())
    val = _collect(window.val_split())

    np.testing.assert_allclose(train[0].numpy(), full.inputs[:15])
    np.testing.assert_allclose(val[0].numpy(), full.inputs[15:])
    np.testing.assert_allclose(train[2].numpy(), full.result[:15])
    np.testing.assert_allclose(val[3].numpy(), full.margin[15:])
    np.testing.assert_array_equal(train[4].numpy(), full.ply[:15])


def test_multi_file_window_splits_each_file_before_concatenating(tmp_path: Path) -> None:
    path_a = tmp_path / "a.tksp"
    path_b = tmp_path / "b.tksp"
    records_a = [_pack_record(float(i), i) for i in range(20)]
    records_b = [_pack_record(float(100 + i), i) for i in range(8)]
    _write_tksp(path_a, ruleset_tag=0, records=records_a)
    _write_tksp(path_b, ruleset_tag=0, records=records_b)
    full_a = read_tksp(path_a)
    full_b = read_tksp(path_b)

    window = TkspWindow([path_a, path_b], val_fraction=0.25)
    # a: n=20 -> n_val=max(1,round(5))=5, n_train=15
    # b: n=8  -> n_val=max(1,round(2))=2, n_train=6
    assert window.n_train() == 15 + 6
    assert window.n_val() == 5 + 2

    train = _collect(window.train_split())
    val = _collect(window.val_split())

    train_inputs = train[0].numpy()
    val_inputs = val[0].numpy()
    np.testing.assert_allclose(train_inputs[:15], full_a.inputs[:15])
    np.testing.assert_allclose(train_inputs[15:], full_b.inputs[:6])
    np.testing.assert_allclose(val_inputs[:5], full_a.inputs[15:])
    np.testing.assert_allclose(val_inputs[5:], full_b.inputs[6:])


def test_by_game_split_does_not_cut_any_game(tmp_path: Path) -> None:
    path = tmp_path / "games.tksp"
    # Game sizes 10, 15, 5, 20, 10 (total 60). Interior boundaries: 10, 25,
    # 30, 50. val_fraction=0.2 -> target = 48, nearest boundary is 50.
    _write_tksp_v2_games(path, ruleset_tag=0, game_sizes=[10, 15, 5, 20, 10])

    window = TkspWindow([path], val_fraction=0.2)
    assert window.n_train() == 50
    assert window.n_val() == 10

    train_seeds = _collect(window.train_split())[0].numpy()[:, 0]
    val_seeds = _collect(window.val_split())[0].numpy()[:, 0]
    expected = _expected_seeds([10, 15, 5, 20, 10])
    np.testing.assert_allclose(train_seeds, expected[:50])
    np.testing.assert_allclose(val_seeds, expected[50:])


def test_by_game_split_across_files_does_not_cut_any_game(tmp_path: Path) -> None:
    path_a = tmp_path / "a.tksp"
    path_b = tmp_path / "b.tksp"
    _write_tksp_v2_games(path_a, ruleset_tag=0, game_sizes=[10, 10, 10])
    _write_tksp_v2_games(path_b, ruleset_tag=0, game_sizes=[5, 5, 5, 5])

    window = TkspWindow([path_a, path_b], val_fraction=0.3)
    # a: target=21, nearest boundary 20 -> n_train=20, n_val=10
    # b: target=14, nearest boundary 15 -> n_train=15, n_val=5
    assert window.n_train() == 20 + 15
    assert window.n_val() == 10 + 5

    train_seeds = _collect(window.train_split())[0].numpy()[:, 0]
    val_seeds = _collect(window.val_split())[0].numpy()[:, 0]
    seeds_a = _expected_seeds([10, 10, 10])
    seeds_b = _expected_seeds([5, 5, 5, 5])
    np.testing.assert_allclose(train_seeds, seeds_a[:20] + seeds_b[:15])
    np.testing.assert_allclose(val_seeds, seeds_a[20:] + seeds_b[15:])


def test_by_game_split_degrades_to_contiguous_on_a_single_game(tmp_path: Path) -> None:
    path = tmp_path / "one-game.tksp"
    _write_tksp_v2_games(path, ruleset_tag=0, game_sizes=[20])

    with pytest.warns(UserWarning, match="a single game"):
        window = TkspWindow([path], val_fraction=0.2)

    assert window.n_train() == 16
    assert window.n_val() == 4


def test_by_game_split_warns_when_achieved_fraction_is_far_off(tmp_path: Path) -> None:
    path = tmp_path / "two-big-games.tksp"
    _write_tksp_v2_games(path, ruleset_tag=0, game_sizes=[9000, 9000])

    with pytest.warns(UserWarning, match=r"requested 0\.1000, achieved 0\.5000"):
        window = TkspWindow([path], val_fraction=0.1)

    assert window.n_train() == 9000
    assert window.n_val() == 9000


def test_by_game_split_does_not_warn_when_close_enough(tmp_path: Path) -> None:
    path = tmp_path / "close-enough.tksp"
    _write_tksp_v2_games(path, ruleset_tag=0, game_sizes=[90, 10])

    with warnings.catch_warnings():
        warnings.simplefilter("error")
        window = TkspWindow([path], val_fraction=0.1)

    assert window.n_train() == 90
    assert window.n_val() == 10


def test_v1_file_split_matches_pre_existing_contiguous_cut(tmp_path: Path) -> None:
    path = tmp_path / "v1.tksp"
    records = [_pack_record(float(i), i) for i in range(20)]
    _write_tksp(path, ruleset_tag=0, records=records)

    window = TkspWindow([path], val_fraction=0.25)

    assert window.n_train() == 15
    assert window.n_val() == 5


def test_rounding_to_zero_floors_to_one_val_record(tmp_path: Path) -> None:
    """`round(n * val_fraction)` giving 0 still leaves at least one
    validation record via `max(1, ...)`, without raising."""
    path = tmp_path / "small.tksp"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(float(i), i) for i in range(5)])

    # round(5 * 0.1) == round(0.5) == 0 (Python banker's rounding), so
    # without max(1, ...) this would give n_val=0.
    window = TkspWindow([path], val_fraction=0.1)

    assert window.n_val() == 1
    assert window.n_train() == 4


def test_rejects_a_single_record_file(tmp_path: Path) -> None:
    """A 1-record file cannot contribute both training and validation: the
    `max(1, ...)` that saves the round-to-0 case consumes the only record
    available and leaves nothing to train on."""
    path = tmp_path / "one.tksp"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(0.0, 0)])

    with pytest.raises(ValueError, match=r"index 0.*n=1"):
        TkspWindow([path], val_fraction=0.1)


# -- max_records subsampling (--window-max-records) --------------------------


def test_train_split_max_records_subsamples_deterministically(tmp_path: Path) -> None:
    path = tmp_path / "sample.tksp"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(float(i), i) for i in range(100)])
    window = TkspWindow([path], val_fraction=0.1)  # n_train = 90

    a = _collect(window.train_split(max_records=10, seed=42))
    b = _collect(window.train_split(max_records=10, seed=42))
    c = _collect(window.train_split(max_records=10, seed=1))

    assert len(a[0]) == 10
    np.testing.assert_allclose(a[0].numpy(), b[0].numpy())
    assert not np.allclose(a[0].numpy(), c[0].numpy())


def test_train_split_max_records_above_total_is_a_no_op(tmp_path: Path) -> None:
    path = tmp_path / "sample.tksp"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(float(i), i) for i in range(20)])
    window = TkspWindow([path], val_fraction=0.25)  # n_train = 15

    full = _collect(window.train_split())
    capped = _collect(window.train_split(max_records=1000))

    np.testing.assert_allclose(full[0].numpy(), capped[0].numpy())


def test_val_split_is_never_subsampled(tmp_path: Path) -> None:
    """`val_split()` takes no `max_records` parameter at all -- validation
    is always the full split, deliberately (see `TkspWindow.train_split`'s
    docstring)."""
    path = tmp_path / "sample.tksp"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(float(i), i) for i in range(20)])
    window = TkspWindow([path], val_fraction=0.25)

    assert len(window.val_split()) == 5


# -- iter_batches: batching across file boundaries ---------------------------


def test_iter_batches_covers_every_record_exactly_once_without_shuffle(tmp_path: Path) -> None:
    path_a = tmp_path / "a.tksp"
    path_b = tmp_path / "b.tksp"
    _write_tksp(path_a, ruleset_tag=0, records=[_pack_record(float(i), i) for i in range(7)])
    _write_tksp(path_b, ruleset_tag=0, records=[_pack_record(float(100 + i), i) for i in range(5)])
    full_a = read_tksp(path_a)
    full_b = read_tksp(path_b)

    window = TkspWindow([path_a, path_b], val_fraction=0.5)
    # a: n=7 -> n_val=max(1,round(3.5))=4 (banker's rounding of 3.5 -> 4), n_train=3
    # b: n=5 -> n_val=max(1,round(2.5))=2 (banker's rounding of 2.5 -> 2), n_train=3
    train = window.train_split()

    seen_inputs = []
    for batch in train.iter_batches(batch_size=2, shuffle=False):
        seen_inputs.append(batch[0].numpy())
    all_inputs = np.concatenate(seen_inputs)

    assert all_inputs.shape[0] == len(train)
    expected = np.concatenate([full_a.inputs[: window._train_ranges[0][1]],
                                full_b.inputs[: window._train_ranges[1][1]]])
    np.testing.assert_allclose(all_inputs, expected)


def test_iter_batches_shuffle_is_a_permutation_covering_every_record(tmp_path: Path) -> None:
    path = tmp_path / "sample.tksp"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(float(i), i) for i in range(50)])
    full = read_tksp(path)
    window = TkspWindow([path], val_fraction=0.2)  # n_train = 40
    train = window.train_split()

    seen = []
    for batch in train.iter_batches(batch_size=16, shuffle=True, seed=7):
        seen.append(batch[0].numpy())
    all_inputs = np.concatenate(seen)

    assert all_inputs.shape[0] == 40
    # Every training row appears exactly once, in some order.
    expected_rows = {tuple(row) for row in full.inputs[:40]}
    seen_rows = {tuple(row) for row in all_inputs}
    assert seen_rows == expected_rows
