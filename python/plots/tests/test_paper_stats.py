"""Tests for the pure aggregation functions of paper_stats."""

import numpy as np

from paper_stats import aggregate_games, parse_dataset_name, summarise_games


def synthetic():
    # game 7: starts ply 4 (white to move), 3 records, white wins by 10
    # game 8: starts ply 5 (black to move), mover (black) loses by 4 -> white wins
    # game 9: starts ply 4, 1 record, draw
    gid = np.array([7, 7, 7, 8, 8, 9])
    ply = np.array([4, 5, 6, 5, 6, 4])
    result = np.array([1, -1, 1, -1, 1, 0])
    margin = np.array([10, -10, 10, -4, 4, 0])
    return gid, ply, result, margin


def test_aggregate_and_summary():
    g = aggregate_games(*synthetic())
    assert list(g["n_records"]) == [3, 2, 1]
    assert list(g["length"]) == [7, 7, 5]
    assert list(g["white_result"]) == [1, 1, 0]
    assert list(g["abs_margin"]) == [10, 4, 0]
    assert not g["sign_mismatch"].any()
    s = summarise_games(g)
    assert s["games"] == 3 and s["positions"] == 6
    assert abs(s["white_win"] - 2 / 3) < 1e-9 and s["black_win"] == 0
    assert abs(s["decisive_rate"] - 2 / 3) < 1e-9
    assert s["recorded_fraction"] == 1.0
    assert s["len_max"] == 7


def test_black_win_and_v1_boundaries():
    # no game ids: games split where ply does not increase
    ply = np.array([0, 1, 2, 0, 1])
    result = np.array([-1, 1, -1, 1, -1])
    margin = np.array([-3, 3, -3, 5, -5])
    g = aggregate_games(np.full(5, -1), ply, result, margin, has_game_id=False)
    assert list(g["white_result"]) == [-1, 1]
    assert list(g["length"]) == [3, 2]


def test_sign_mismatch_flagged():
    g = aggregate_games(np.array([1]), np.array([0]), np.array([1]), np.array([-2]))
    assert g["sign_mismatch"].all()


def test_parse_name():
    assert parse_dataset_name("selfplay-fb311c-gen10.tksp") == ("fb311c", 10)
    assert parse_dataset_name("selfplay-az-v3-sims64.tksp") == ("az-v3-sims64", None)
    assert parse_dataset_name("v31-window-a.tksp") == ("v31-window-a", None)
