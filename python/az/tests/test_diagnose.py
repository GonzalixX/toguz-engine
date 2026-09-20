"""Tests for `diagnose.py`'s pure-numpy statistics and `build_report`.

Mirrors the synthetic-file pattern already used by `tests/test_dataset.py`
(`_pack_record`/`_write_tksp` for format version 1, their `_v2` counterparts
for version 2) rather than reading any real dataset from
`experiments/datasets/`.
"""

from __future__ import annotations

import math
import struct
import zlib
from pathlib import Path

import numpy as np
import pytest

from diagnose import PLY_BINS, build_report, policy_stats, search_value_stats, value_stats
from tkformats.selfplay_dataset import (
    FORMAT_VERSION_V1,
    FORMAT_VERSION_V2,
    HEADER_LEN,
    INPUT_LEN,
    MAGIC,
    POLICY_LEN,
)

_HEADER_STRUCT = struct.Struct("<4sIBIIQI")


def _pack_record(seed: float, policy: list[float], result: int, margin: int, ply: int) -> bytes:
    input_values = np.array([seed + i * 0.01 for i in range(INPUT_LEN)], dtype="<f4")
    policy_values = np.array(policy, dtype="<f4")
    assert policy_values.shape == (POLICY_LEN,)
    body = input_values.tobytes() + policy_values.tobytes()
    body += struct.pack("<hhH", result, margin, ply)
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
        MAGIC, FORMAT_VERSION_V2, ruleset_tag, INPUT_LEN, POLICY_LEN, len(records), checksum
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


def test_build_report_on_v1_file_has_no_game_metadata_or_search_value(tmp_path: Path) -> None:
    path = tmp_path / "v1.tkds"
    # plys: 0, 5 -> apertura (2); 15, 25 -> medio juego (2); 35 -> final (1).
    plys = [0, 5, 15, 25, 35]
    records = [
        _pack_record(float(i), _ONE_HOT, result=1 if i % 2 == 0 else -1, margin=i, ply=ply)
        for i, ply in enumerate(plys)
    ]
    _write_tksp(path, ruleset_tag=0, records=records)

    report = build_report(path)

    assert report["records"] == 5
    assert report["has_game_id"] is False
    assert report["games"] is None
    assert "search_value" not in report

    bins = {label: report["policy"]["bins"][label]["n"] for label, _, _ in PLY_BINS}
    assert bins == {
        "apertura (ply < 10)": 2,
        "medio juego (10 <= ply < 30)": 2,
        "final (ply >= 30)": 1,
    }
    value_bins = {label: report["value"]["bins"][label]["n"] for label, _, _ in PLY_BINS}
    assert value_bins == bins


def test_build_report_on_v2_file_has_game_metadata_and_search_value(tmp_path: Path) -> None:
    path = tmp_path / "v2.tkds"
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
    assert report["has_game_id"] is True
    assert report["games"] == 2
    assert "search_value" in report
    assert report["search_value"]["total"]["n"] == 6

    bins = {label: report["policy"]["bins"][label]["n"] for label, _, _ in PLY_BINS}
    assert bins == {
        "apertura (ply < 10)": 4,
        "medio juego (10 <= ply < 30)": 1,
        "final (ply >= 30)": 1,
    }
