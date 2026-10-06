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
import torch

from diagnose import (
    AZ_PIT_FEATURES,
    CANONICAL_PITS,
    COUNT_BINS,
    FEATURES_PER_PIT,
    OWN_OVERFLOW_BINS,
    PITS_PER_ROW,
    PLY_BINS,
    build_report,
    evaluate_net,
    policy_stats,
    recover_pit_counts,
    search_value_stats,
    value_stats,
)
from tkformats.selfplay_dataset import (
    AZ_INPUT_LEN,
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
    path = tmp_path / "v1.tksp"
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


# -- recover_pit_counts (roadmap 3.8, step 0) --------------------------------


def _encode_pits(counts: list[int], total_stones: float = 162.0) -> np.ndarray:
    """Builds the pit-feature prefix of an encoded NNUE input
    (`CANONICAL_PITS * FEATURES_PER_PIT` values) exactly the way
    `crates/tk-nnue/src/encoding.rs::encode` would for a kazakh position with
    these `CANONICAL_PITS` stone counts, `in_row=True` throughout (kazakh has
    `pits_per_side == PITS_PER_ROW`). The rest of `INPUT_LEN` (tuzdik masks,
    kazans, turn) is left at zero -- irrelevant to pit-count recovery.
    """
    assert len(counts) == CANONICAL_PITS
    out = np.zeros(INPUT_LEN, dtype=np.float32)
    for i, n in enumerate(counts):
        base = i * FEATURES_PER_PIT
        out[base] = n / total_stones
        bin_idx = min(n, COUNT_BINS - 1)
        out[base + 1 + bin_idx] = 1.0
        out[base + 1 + COUNT_BINS] = float(n % 2)
        out[base + 1 + COUNT_BINS + 1] = 1.0  # in_row
    return out


def test_recover_pit_counts_matches_hand_built_encoding_including_overflow() -> None:
    counts = [0, 1, 3, 6, 7, 9, 15, 50, 100] + [0] * (CANONICAL_PITS - 9)
    inputs = np.stack([_encode_pits(counts), _encode_pits(list(reversed(counts)))])

    recovered = recover_pit_counts(inputs, total_stones=162.0)

    assert recovered.tolist()[0] == counts
    assert recovered.tolist()[1] == list(reversed(counts))


def test_recover_pit_counts_exact_bins_round_trip_through_one_hot() -> None:
    # Every count here is <= 6, so the one-hot argmax alone already names it
    # exactly -- recover_pit_counts must agree, not just approximate via the
    # normalised count.
    counts = [0, 1, 2, 3, 4, 5, 6, 6, 0] + [0] * (CANONICAL_PITS - 9)
    inputs = _encode_pits(counts)[np.newaxis, :]

    recovered = recover_pit_counts(inputs, total_stones=162.0)

    assert recovered[0].tolist() == counts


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
    # total_stones is the 237 divisor and must play no part for 407 rows.
    recovered = recover_pit_counts(inputs, total_stones=162.0, initial_stones=9.0)
    assert recovered.tolist()[0] == counts
    assert recovered.tolist()[1] == list(reversed(counts))


def test_recover_pit_counts_407_needs_initial_stones_and_checks_the_one_hot() -> None:
    row = _encode_pits_az([3] + [0] * (CANONICAL_PITS - 1))[np.newaxis, :]
    with pytest.raises(ValueError, match="initial_stones"):
        recover_pit_counts(row, total_stones=162.0)
    row[0, 1 + 3] = 0.0  # one-hot now says bucket 0 while the count says 3
    row[0, 1 + 0] = 1.0
    with pytest.raises(AssertionError):
        recover_pit_counts(row, total_stones=162.0, initial_stones=9.0)


def test_recover_pit_counts_rejects_an_unknown_width() -> None:
    with pytest.raises(ValueError, match="300"):
        recover_pit_counts(np.zeros((1, 300), dtype=np.float32), total_stones=162.0)


def test_recover_pit_counts_rejects_a_one_hot_that_disagrees_with_the_normalized_count() -> None:
    # Corrupt a low-count pit's one-hot bucket without touching its
    # normalised count: the round-trip assertion must catch this rather than
    # silently trust either signal over the other.
    inputs = _encode_pits([3] + [0] * (CANONICAL_PITS - 1))[np.newaxis, :]
    inputs[0, 1 + 3] = 0.0  # clear the bin-3 one-hot slot of pit 0
    inputs[0, 1 + 5] = 1.0  # set bin-5 instead, disagreeing with normalized_count

    with pytest.raises(AssertionError):
        recover_pit_counts(inputs, total_stones=162.0)


# -- evaluate_net (roadmap 3.8, step 0) --------------------------------------


def _v2_record_with_pits(
    own_counts: list[int],
    source_pit: int,
    ply: int,
    game_id: int,
    result: int = 1,
    margin: int = 3,
    root_value_quantized: int = 0,
) -> bytes:
    """A format version 2 record whose input carries a realistic pit
    encoding (own row = `own_counts`, rival row all zero) and whose policy
    target is an exact one-hot on `source_pit` -- what `evaluate_net` uses
    to derive the source-pit stone count of the target's argmax move.
    """
    assert len(own_counts) == PITS_PER_ROW
    counts = own_counts + [0] * PITS_PER_ROW
    input_values = _encode_pits(counts)
    policy_values = np.zeros(POLICY_LEN, dtype="<f4")
    policy_values[source_pit] = 1.0
    body = input_values.tobytes() + policy_values.tobytes()
    body += struct.pack("<hhH", result, margin, ply)
    body += struct.pack("<IhB", game_id, root_value_quantized, 0)
    return body


def test_evaluate_net_bins_records_by_source_pit_count_and_own_overflow(tmp_path: Path) -> None:
    from model import PolicyValueMarginNet
    from export import export_state_dict

    path = tmp_path / "v2-net.tksp"

    # Game 0 is filler training data (never inspected below); game 1 is the
    # whole validation set -- with a single boundary between two games, any
    # val_fraction in (0, 1) selects that same boundary (dataset.TkspWindow's
    # split-by-game-boundary criterion), so this is deterministic regardless
    # of --val-fraction.
    train_records = [
        _v2_record_with_pits([1] * PITS_PER_ROW, source_pit=0, ply=0, game_id=0)
        for _ in range(2)
    ]

    # One record per (ply bin, expectation) cell, hand-picked so both sides
    # of every split are populated in every phase bin:
    #   ply=0  (apertura): source count 3 (<=6), own_overflow 0
    #   ply=5  (apertura): source count 8 (>6),  own_overflow 1 (bin "1-2")
    #   ply=15 (medio):    source count 9 (>6),  own_overflow 2 (bin "1-2")
    #   ply=25 (medio):    source count 7 (>6),  own_overflow 3 (bin "3-5")
    #   ply=35 (final):    source count 5 (<=6), own_overflow 0
    #   ply=40 (final):    source count 7 (>6),  own_overflow 6 (bin "6-9")
    val_specs = [
        ([3, 0, 0, 0, 0, 0, 0, 0, 0], 0, 0),
        ([8, 0, 0, 0, 0, 0, 0, 0, 0], 0, 5),
        ([8, 9, 0, 0, 0, 0, 0, 0, 0], 1, 15),
        ([8, 9, 7, 0, 0, 0, 0, 0, 0], 2, 25),
        ([1, 2, 3, 4, 5, 0, 0, 0, 0], 4, 35),
        ([7, 7, 7, 7, 7, 7, 0, 0, 0], 0, 40),
    ]
    val_records = [
        _v2_record_with_pits(own_counts, source_pit=source_pit, ply=ply, game_id=1)
        for own_counts, source_pit, ply in val_specs
    ]
    _write_tksp_v2(path, ruleset_tag=0, records=train_records + val_records)

    torch.manual_seed(0)
    model = PolicyValueMarginNet(hidden=(4, 4))
    net_path = tmp_path / "toy-net.safetensors"
    export_state_dict(model.state_dict(), (4, 4), net_path)

    report = evaluate_net(net_path, [path], val_fraction=0.1, batch_size=4)

    assert report["val_records_available"] == 6
    assert report["val_records_used"] == 6

    phases = report["phases"]
    assert set(phases.keys()) == {label for label, _, _ in PLY_BINS}

    # Every phase bin has exactly one apertura/medio/final record above and
    # one below -- so both sides of the source-pit-count split are non-empty
    # everywhere, and the n's match the hand-picked specs above exactly.
    expected_source_n = {
        "apertura (ply < 10)": {"<=6": 1, ">6": 1},
        "medio juego (10 <= ply < 30)": {"<=6": 0, ">6": 2},
        "final (ply >= 30)": {"<=6": 1, ">6": 1},
    }
    for phase, expected in expected_source_n.items():
        by_source = phases[phase]["by_source_pit_count"]
        assert by_source["<=6"]["n"] == expected["<=6"]
        assert by_source[">6"]["n"] == expected[">6"]
        # A populated bin must carry finite, in-range metrics; an empty one
        # must report `None` rather than `NaN` or a bogus zero.
        for label in ("<=6", ">6"):
            cell = by_source[label]
            if cell["n"] == 0:
                assert cell["policy_loss"] is None
                assert cell["policy_top1_acc"] is None
                assert cell["value_loss"] is None
            else:
                assert cell["policy_loss"] >= 0.0
                assert 0.0 <= cell["policy_top1_acc"] <= 1.0
                assert cell["value_loss"] >= 0.0

    expected_overflow_n = {
        "apertura (ply < 10)": {"0": 1, "1-2": 1, "3-5": 0, "6-9": 0},
        "medio juego (10 <= ply < 30)": {"0": 0, "1-2": 1, "3-5": 1, "6-9": 0},
        "final (ply >= 30)": {"0": 1, "1-2": 0, "3-5": 0, "6-9": 1},
    }
    overflow_labels = [label for label, _, _ in OWN_OVERFLOW_BINS]
    for phase, expected in expected_overflow_n.items():
        by_overflow = phases[phase]["by_own_overflow_pits"]
        assert set(by_overflow.keys()) == set(overflow_labels)
        for label in overflow_labels:
            assert by_overflow[label]["n"] == expected[label]

    # Every validation record lands in exactly one source-pit-count bin and
    # exactly one own-overflow bin, in every phase combined.
    total_source_n = sum(
        by_source[label]["n"]
        for by_source in (phases[p]["by_source_pit_count"] for p in phases)
        for label in ("<=6", ">6")
    )
    total_overflow_n = sum(
        by_overflow[label]["n"]
        for by_overflow in (phases[p]["by_own_overflow_pits"] for p in phases)
        for label in overflow_labels
    )
    assert total_source_n == 6
    assert total_overflow_n == 6


def test_evaluate_net_top1_is_scored_among_legal_pits(tmp_path: Path) -> None:
    from model import PolicyValueMarginNet
    from export import export_state_dict

    path = tmp_path / "legal-top1.tksp"
    # Only pit 0 holds stones (the rest are illegal) and it is the target.
    train_records = [
        _v2_record_with_pits([3] + [0] * 8, source_pit=0, ply=0, game_id=0) for _ in range(2)
    ]
    val_records = [
        _v2_record_with_pits([3] + [0] * 8, source_pit=0, ply=0, game_id=1) for _ in range(2)
    ]
    _write_tksp_v2(path, ruleset_tag=0, records=train_records + val_records)

    # Constant logits with the largest one on empty (illegal) pit 1.
    model = PolicyValueMarginNet(hidden=(4, 4))
    with torch.no_grad():
        model.policy_head.weight.zero_()
        model.policy_head.bias.copy_(torch.tensor([0.0, 10.0] + [0.0] * 7))
    net_path = tmp_path / "bias-net.safetensors"
    export_state_dict(model.state_dict(), (4, 4), net_path)

    report = evaluate_net(net_path, [path], val_fraction=0.1, batch_size=4)
    cell = report["phases"]["apertura (ply < 10)"]["by_source_pit_count"]["<=6"]
    assert cell["n"] == 2
    assert cell["policy_top1_acc"] == 1.0


def test_evaluate_net_max_records_subsamples_validation_deterministically(tmp_path: Path) -> None:
    from model import PolicyValueMarginNet
    from export import export_state_dict

    path = tmp_path / "v2-net-subsample.tksp"
    train_records = [
        _v2_record_with_pits([1] * PITS_PER_ROW, source_pit=0, ply=0, game_id=0)
        for _ in range(2)
    ]
    val_records = [
        _v2_record_with_pits([i % 8] * PITS_PER_ROW, source_pit=i % POLICY_LEN, ply=i, game_id=1)
        for i in range(20)
    ]
    _write_tksp_v2(path, ruleset_tag=0, records=train_records + val_records)

    torch.manual_seed(0)
    model = PolicyValueMarginNet(hidden=(4, 4))
    net_path = tmp_path / "toy-net-subsample.safetensors"
    export_state_dict(model.state_dict(), (4, 4), net_path)

    report = evaluate_net(net_path, [path], val_fraction=0.1, max_records=5, seed=1234, batch_size=4)

    assert report["val_records_available"] == 20
    assert report["val_records_used"] == 5

    report_again = evaluate_net(net_path, [path], val_fraction=0.1, max_records=5, seed=1234, batch_size=4)
    assert report_again["val_records_used"] == 5
    assert report_again["phases"] == report["phases"]
