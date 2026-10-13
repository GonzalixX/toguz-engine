"""Tests for the pure aggregation functions of paper_stats."""

import numpy as np

from paper_stats import (
    aggregate_games,
    game_boundaries,
    parse_dataset_name,
    summarise_games,
    summarise_tuzdik,
    tuzdik_colours,
    tuzdik_first_plies,
)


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


def test_tuzdik_side_relative_mapping():
    # Own/rival flags are side-to-move-relative; the colour mapping is the one of
    # dataset_row (even ply = white to move).
    gid = np.array([0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 4])
    ply = np.array([4, 5, 6, 4, 5, 6, 5, 6, 7, 4, 5, 6, 4, 5, 6, 7])
    own = np.zeros(16, dtype=bool)
    rival = np.zeros(16, dtype=bool)
    # game 0: none
    # game 1: white tuzdik visible from ply 5 (black to move: rival), ply 6 (white: own)
    rival[4] = True
    own[5] = True
    # game 2: black tuzdik visible from ply 6 (white to move: rival), ply 7 (black: own)
    rival[7] = True
    own[8] = True
    # game 3: black from ply 5 (black to move: own); white from ply 6 (own)
    own[10] = True
    own[11] = True
    rival[11] = True
    # game 4: both first visible at ply 7 (black to move: own = black, rival = white)
    own[15] = True
    rival[15] = True
    white_tz, black_tz = tuzdik_colours(ply, own, rival)
    starts = game_boundaries(gid, ply, True)
    wf, bf = tuzdik_first_plies(starts, ply, white_tz, black_tz)
    assert list(wf) == [-1, 5, -1, 6, 7]
    assert list(bf) == [-1, -1, 6, 5, 7]
    s = summarise_tuzdik(wf, bf)
    assert s["tz_white"] == 3 / 5 and s["tz_black"] == 3 / 5
    assert s["tz_both"] == 2 / 5 and s["tz_none"] == 1 / 5
    assert s["tz_white_ply_median"] == 6.0
    assert s["tz_black_ply_q1"] == 5.5 and s["tz_black_ply_q3"] == 6.5


def test_tuzdik_colours_not_swapped():
    ply = np.array([4, 5])
    own = np.array([True, True])
    rival = np.array([False, False])
    white, black = tuzdik_colours(ply, own, rival)
    # ply 4: white to move, own = white; ply 5: black to move, own = black
    assert list(white) == [True, False]
    assert list(black) == [False, True]
    white, black = tuzdik_colours(ply, rival, own)
    assert list(white) == [False, True]
    assert list(black) == [True, False]


def test_tuzdik_white_only_and_empty():
    ply = np.array([4, 5, 6])
    flag = np.array([False, True, True])
    wf, bf = tuzdik_first_plies(np.array([0]), ply, flag, np.zeros(3, dtype=bool))
    s = summarise_tuzdik(wf, bf)
    assert list(wf) == [5] and list(bf) == [-1]
    assert s["tz_white"] == 1.0 and s["tz_black"] == 0.0 and s["tz_none"] == 0.0
    assert s["tz_black_ply_median"] == ""
    assert summarise_tuzdik(np.zeros(0, dtype=np.int64), np.zeros(0, dtype=np.int64)) == {}


def test_parse_name():
    assert parse_dataset_name("selfplay-fb311c-gen10.tksp") == ("fb311c", 10)
    assert parse_dataset_name("selfplay-az-v3-sims64.tksp") == ("az-v3-sims64", None)
    assert parse_dataset_name("v31-window-a.tksp") == ("v31-window-a", None)
