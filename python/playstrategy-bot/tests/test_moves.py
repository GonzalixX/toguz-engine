"""Move translation against real PlayStrategy games and the rules port."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

import ps_moves as pm
from tkrules import BLACK, WHITE, NotationError, Position

HERE = Path(__file__).resolve().parent
GAMES = sorted((HERE / "data").glob("*.json"))

WINNER = {"p1": "white", "p2": "black", None: "draw"}


def load(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8-sig"))


# ------------------------------------------------------------- squares


def test_square_layout_matches_strategygames():
    # Rank 1 is P1's row a1..i1 in sowing order; rank 2 is P2's row backwards.
    assert [pm.square(i) for i in range(9)] == [f + "1" for f in "abcdefghi"]
    assert [pm.square(i) for i in range(9, 18)] == [f + "2" for f in "ihgfedcba"]
    for i in range(18):
        assert pm.abs_index(pm.square(i)) == i


@pytest.mark.parametrize("bad", ["j1", "a3", "a", "e1f", "1a", ""])
def test_malformed_squares_are_rejected(bad):
    with pytest.raises(NotationError):
        pm.abs_index(bad) if len(bad) <= 2 else pm.split_ps_move(bad)


# --------------------------------------------------------- opening moves


def test_known_opening_translates_both_ways():
    # From https://playstrategy.org/PBykA9XB: 1. e1f2 i2a1.
    pos = Position.initial()
    assert pm.ps_to_tkn(pos, "e1f2") == "54"
    assert pm.tkn_to_ps(pos, "54") == "e1f2"
    pos.apply(pm.ps_to_move(pos, "e1f2"))
    assert pos.side == BLACK
    # P2's pit 1 (i2) now holds 10 stones and its last stone lands on a1.
    assert pm.ps_to_tkn(pos, "i2a1") == "11"
    assert pm.tkn_to_ps(pos, "11") == "i2a1"


def test_wrong_destination_and_wrong_row_are_rejected():
    pos = Position.initial()
    with pytest.raises(NotationError, match="destination mismatch"):
        pm.ps_to_move(pos, "e1e2")
    with pytest.raises(NotationError, match="mover's row"):
        pm.ps_to_move(pos, "i2a1")


def test_single_stone_moves_to_the_next_pit():
    pits = [0] * 18
    pits[3] = 1
    pits[9] = 161
    pos = Position(pits=pits, side=WHITE)
    assert pm.move_to_ps(pos, 3) == "d1e1"
    assert pm.ps_to_tkn(pos, "d1e1") == "45"


# ------------------------------------------------------------ real games


@pytest.mark.parametrize("path", GAMES, ids=[p.stem for p in GAMES])
def test_real_game_replays_and_ends_like_playstrategy(path):
    game = load(path)
    assert game["variant"] == pm.VARIANT_KEY
    moves = game["moves"].split()
    pos, tkn = pm.replay(moves)
    assert len(tkn) == len(moves)
    # Every TKN move round-trips to the PlayStrategy text it came from.
    check = Position.initial()
    for ps, two_digit in zip(moves, tkn):
        assert pm.tkn_to_ps(check, two_digit) == ps
        check.apply(check.parse_move(two_digit))
    assert check == pos
    # PlayStrategy ended the game by its own rules ("variantEnd"); tk-core
    # must agree both that it is over and on who won.
    assert game["status"] == "variantEnd"
    outcome = pos.is_terminal()
    assert outcome is not None, "tk-core does not consider the final position terminal"
    assert outcome.winner == WINNER[game.get("winner")]
    assert outcome.termination in {"threshold", "atsyrau", "board-empty"}


def test_replay_rejects_moves_after_the_end():
    game = load(GAMES[0])
    moves = game["moves"].split()
    with pytest.raises(NotationError, match="after the game ended"):
        pm.replay(moves + ["a1b1"])


def test_any_legal_ps_move_falls_back_to_the_first_legal_pit():
    pos = Position.initial()
    assert pm.any_legal_ps_move(pos) == "a1i1"
    pits = [0] * 18
    pits[9] = 162
    empty_white = Position(pits=pits, side=WHITE)
    assert pm.any_legal_ps_move(empty_white) is None
