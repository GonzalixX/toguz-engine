"""Tests for `diagnose.py`'s pure-numpy statistics and `build_report`.

Mirrors the synthetic-file pattern already used by `tests/test_dataset.py`
(`_pack_record`/`_write_tksp` for format version 1, their `_v2` counterparts
for version 2) rather than reading any real dataset from
`data/datasets/`.
"""

from __future__ import annotations

import math
import struct
import zlib
from pathlib import Path

import numpy as np
import pytest

from diagnose import (
    AZ_PIT_FEATURES,
    CANONICAL_PITS,
    COUNT_BINS,
    PLY_BINS,
    build_report,
    policy_stats,
    recover_pit_counts,
    search_value_stats,
    value_stats,
)
from tkformats.selfplay_dataset import (
    AZ_INPUT_LEN,
    FORMAT_VERSION_V2,
    HEADER_LEN,
    INPUT_LEN,
    MAGIC,
    POLICY_LEN,
    TkspError,
)

_HEADER_STRUCT = struct.Struct("<4sIBIIQI")


def _pack_record(seed: float, policy: list[float], result: int, margin: int, ply: int) -> bytes:
    input_values = np.array([seed + i * 0.01 for i in range(AZ_INPUT_LEN)], dtype="<f4")
    policy_values = np.array(policy, dtype="<f4")
    assert policy_values.shape == (POLICY_LEN,)
    body = input_values.tobytes() + policy_values.tobytes()
    body += struct.pack("<hhH", result, margin, ply)
    return body


def _pack_record_v2(
    seed: float,
    policy: list[float],
    result: int,
    margin: int,
    ply: int,
    game_id: int,
    root_value_quantized: int,
    flags: int = 0,
) -> bytes:
    base = _pack_record(seed, policy, result, margin, ply)
    return base + struct.pack("<IhB", game_id, root_value_quantized, flags)


def _write_tksp_v2(path: Path, ruleset_tag: int, records: list[bytes]) -> None:
    body = b"".join(records)
    checksum = zlib.crc32(body) & 0xFFFFFFFF
    header = _HEADER_STRUCT.pack(
        MAGIC, FORMAT_VERSION_V2, ruleset_tag, AZ_INPUT_LEN, POLICY_LEN, len(records), checksum
    )
    assert len(header) == HEADER_LEN
    path.write_bytes(header + body)


# -- policy_stats -------------------------------------------------------


def test_policy_stats_uniform_gives_entropy_log_k_and_support_k() -> None:
    # 4 of the 9 slots share the mass evenly, the other 5 are exactly zero.
    row = np.array([0.25, 0.25, 0.25, 0.25, 0.0, 0.0, 0.0, 0.0, 0.0], dtype=np.float32)
    policy = np.tile(row, (3, 1))

    stats = policy_stats(policy)

    assert stats["n"] == 3
    assert stats["entropy_nats"] == pytest.approx(math.log(4), abs=1e-6)
    assert stats["support"] == pytest.approx(4.0)
    assert stats["one_hot_share"] == pytest.approx(0.0)


def test_policy_stats_one_hot_gives_zero_entropy_and_full_share() -> None:
    row = np.zeros(POLICY_LEN, dtype=np.float32)
    row[3] = 1.0
    policy = np.tile(row, (5, 1))

    stats = policy_stats(policy)

    assert stats["n"] == 5
    assert stats["entropy_nats"] == pytest.approx(0.0, abs=1e-9)
    assert stats["support"] == pytest.approx(1.0)
    assert stats["one_hot_share"] == pytest.approx(1.0)


def test_policy_stats_empty_input() -> None:
    assert policy_stats(np.zeros((0, POLICY_LEN), dtype=np.float32)) == {"n": 0}


# -- value_stats ----------------------------------------------------------


def test_value_stats_counts_wins_draws_and_losses() -> None:
    result = np.array([1.0, 1.0, 0.0, -1.0, -1.0, -1.0, 0.0], dtype=np.float32)
    margin = np.array([5.0, -3.0, 0.0, 2.0, -8.0, 1.0, 0.0], dtype=np.float32)

    stats = value_stats(result, margin)

    assert stats["n"] == 7
    assert stats["win_share"] == pytest.approx(2 / 7)
    assert stats["draw_share"] == pytest.approx(2 / 7)
    assert stats["loss_share"] == pytest.approx(3 / 7)
    assert stats["abs_margin_mean"] == pytest.approx(np.abs(margin).mean())


def test_value_stats_empty_input() -> None:
    assert value_stats(np.zeros(0, dtype=np.float32), np.zeros(0, dtype=np.float32)) == {"n": 0}


# -- search_value_stats -----------------------------------------------------


def test_search_value_stats_hand_built_case() -> None:
    root_value = np.array([1.0, -1.0, 0.5, -0.5], dtype=np.float32)
    result = np.array([1.0, -1.0, 1.0, -1.0], dtype=np.float32)

    stats = search_value_stats(root_value, result)

    # std_rv = sqrt(mean([1, 1, 0.25, 0.25])) = sqrt(0.625); std_rs = 1;
    # mean(rv * rs) = mean([1, 1, 0.5, 0.5]) = 0.75.
    expected_corr = 0.75 / math.sqrt(0.625)
    assert stats["n"] == 4
    assert stats["root_value_mean"] == pytest.approx(0.0)
    assert stats["root_value_abs_mean"] == pytest.approx(0.75)
    assert stats["corr_with_result"] == pytest.approx(expected_corr)
    assert stats["mae_vs_result"] == pytest.approx(0.25)
    assert stats["sign_agreement"] == pytest.approx(1.0)


def test_search_value_stats_disagreement_shows_up_in_sign_agreement_and_mae() -> None:
    # Every root_value disagrees in sign with the eventual result.
    root_value = np.array([0.6, -0.4, 0.9, -0.2], dtype=np.float32)
    result = np.array([-1.0, 1.0, -1.0, 1.0], dtype=np.float32)

    stats = search_value_stats(root_value, result)

    assert stats["sign_agreement"] == pytest.approx(0.0)
    assert stats["mae_vs_result"] == pytest.approx(
        np.abs(root_value.astype(np.float64) - result.astype(np.float64)).mean()
    )


def test_search_value_stats_constant_root_value_has_no_correlation() -> None:
    # std(root_value) == 0: correlation is undefined, must report None rather
    # than NaN or raising a division-by-zero warning.
    root_value = np.zeros(4, dtype=np.float32)
    result = np.array([1.0, -1.0, 1.0, -1.0], dtype=np.float32)

    stats = search_value_stats(root_value, result)

    assert stats["corr_with_result"] is None


def test_search_value_stats_empty_input() -> None:
    assert search_value_stats(np.zeros(0, dtype=np.float32), np.zeros(0, dtype=np.float32)) == {
        "n": 0
    }


# -- build_report -----------------------------------------------------------

_ONE_HOT = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]


def test_build_report_rejects_a_237_wide_dataset(tmp_path: Path) -> None:
    path = tmp_path / "narrow.tksp"
    body = (
        np.zeros(INPUT_LEN, dtype="<f4").tobytes()
        + np.zeros(POLICY_LEN, dtype="<f4").tobytes()
        + struct.pack("<hhH", 1, 0, 0)
        + struct.pack("<IhB", 0, 0, 0)
    )
    header = _HEADER_STRUCT.pack(
        MAGIC, FORMAT_VERSION_V2, 0, INPUT_LEN, POLICY_LEN, 1, zlib.crc32(body) & 0xFFFFFFFF
    )
    path.write_bytes(header + body)
    with pytest.raises(TkspError, match="237-wide"):
        build_report(path)


def test_build_report_on_v2_file_has_game_metadata_and_search_value(tmp_path: Path) -> None:
    path = tmp_path / "v2.tksp"
    # Game 0: three plies, all apertura. Game 1: one ply per bin.
    records = [
        _pack_record_v2(0.0, _ONE_HOT, 1, 4, ply=0, game_id=0, root_value_quantized=1000),
        _pack_record_v2(1.0, _ONE_HOT, 1, 4, ply=1, game_id=0, root_value_quantized=2000),
        _pack_record_v2(2.0, _ONE_HOT, 1, 4, ply=2, game_id=0, root_value_quantized=3000),
        _pack_record_v2(3.0, _ONE_HOT, -1, -6, ply=0, game_id=1, root_value_quantized=-500),
        _pack_record_v2(4.0, _ONE_HOT, -1, -6, ply=10, game_id=1, root_value_quantized=-1500),
        _pack_record_v2(5.0, _ONE_HOT, -1, -6, ply=30, game_id=1, root_value_quantized=-2500),
    ]
    _write_tksp_v2(path, ruleset_tag=0, records=records)

    report = build_report(path)

    assert report["records"] == 6
    assert report["games"] == 2
    assert "search_value" in report
    assert report["search_value"]["total"]["n"] == 6

    bins = {label: report["policy"]["bins"][label]["n"] for label, _, _ in PLY_BINS}
    assert bins == {
        "apertura (ply < 10)": 4,
        "medio juego (10 <= ply < 30)": 1,
        "final (ply >= 30)": 1,
    }


# -- recover_pit_counts (roadmap 3.8, step 0) --------------------------------


def _encode_pits_az(counts: list[int], initial_stones: float = 9.0) -> np.ndarray:
    """Builds a 407-wide row the way the `az` encoding lays out its pit groups
    (`docs/az-encoding.md`): canonical pit `c` owns columns `c*10 .. c*10+10`
    = `[count / initial_stones, one-hot bucket (8 columns, 7 = "7 or more"),
    parity]`. Tuzdik, distance and move-block columns are left at zero."""
    assert len(counts) == CANONICAL_PITS
    out = np.zeros(AZ_INPUT_LEN, dtype=np.float32)
    for c, n in enumerate(counts):
        base = c * AZ_PIT_FEATURES
        out[base] = n / initial_stones
        out[base + 1 + min(n, COUNT_BINS - 1)] = 1.0
        out[base + 1 + COUNT_BINS] = float(n % 2)
    return out


def test_recover_pit_counts_reads_a_407_wide_row() -> None:
    # An empty pit, exact buckets, the 7-or-more bucket boundary and pits
    # well above 7 (up to the stones a kazakh pit can hold).
    counts = [0, 1, 6, 7, 8, 9, 14, 40, 0] + [3, 0, 12, 7, 2, 0, 25, 1, 5]
    inputs = np.stack([_encode_pits_az(counts), _encode_pits_az(list(reversed(counts)))])
    recovered = recover_pit_counts(inputs, initial_stones=9.0)
    assert recovered.tolist()[0] == counts
    assert recovered.tolist()[1] == list(reversed(counts))


def test_recover_pit_counts_checks_the_one_hot() -> None:
    # Corrupt a low-count pit's one-hot bucket without touching its normalised
    # count: the round-trip assertion must catch this rather than silently
    # trust either signal over the other.
    row = _encode_pits_az([3] + [0] * (CANONICAL_PITS - 1))[np.newaxis, :]
    row[0, 1 + 3] = 0.0  # one-hot now says bucket 0 while the count says 3
    row[0, 1 + 0] = 1.0
    with pytest.raises(AssertionError):
        recover_pit_counts(row, initial_stones=9.0)


def test_recover_pit_counts_rejects_an_unknown_width() -> None:
    with pytest.raises(ValueError, match="300"):
        recover_pit_counts(np.zeros((1, 300), dtype=np.float32), initial_stones=9.0)


def test_recover_pit_counts_rejects_the_237_wide_row() -> None:
    with pytest.raises(ValueError, match="237"):
        recover_pit_counts(np.zeros((1, 237), dtype=np.float32), initial_stones=9.0)
