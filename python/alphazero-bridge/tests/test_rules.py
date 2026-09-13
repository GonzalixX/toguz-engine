"""Validates ``kazakh_rules`` against games written by the Rust core."""

from __future__ import annotations

import os
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import pytest

import kazakh_rules as kr
import tkn

HERE = Path(__file__).resolve().parent
FIXTURE = HERE / "data" / "fixture-games.tkn.gz"
REPO_ROOT = HERE.parents[2]
LOCAL_RESULTS = REPO_ROOT / "experiments" / "results"


# ------------------------------------------------------------------ fixtures


def test_fixture_games_replay_exactly():
    games = plies = 0
    terminations: dict[str, int] = {}
    tuzdik_moves = 0
    for game in tkn.iter_games(FIXTURE):
        opening = game.headers.get("Opening")
        if opening:
            assert [m for m, _ in game.moves[: len(opening.split())]] == opening.split()
        plies += tkn.replay(game)
        games += 1
        term = game.headers.get("Termination", "?")
        terminations[term] = terminations.get(term, 0) + 1
        tuzdik_moves += sum(1 for m, _ in game.moves if m.endswith("x"))
    assert games >= 500
    assert terminations.get("board-empty", 0) >= 226
    assert terminations.get("threshold", 0) >= 300
    assert terminations.get("timeout", 0) >= 1
    assert tuzdik_moves > 500
    print(f"fixture: {games} games, {plies} plies, {terminations}, {tuzdik_moves} tuzdik moves")


def _replay_file(path: str) -> tuple[str, int, int]:
    games = plies = 0
    for game in tkn.iter_games(Path(path)):
        plies += tkn.replay(game)
        games += 1
    return path, games, plies


@pytest.mark.local_tkn
def test_every_local_tkn_replays_exactly():
    files = sorted(LOCAL_RESULTS.glob("*.tkn")) if LOCAL_RESULTS.is_dir() else []
    files = [f for f in files if f.stat().st_size > 0]
    if not files:
        pytest.skip("no local experiments/results/*.tkn")
    # Largest first so the pool stays busy; results are order-independent.
    files.sort(key=lambda f: f.stat().st_size, reverse=True)
    workers = int(os.environ.get("TK_TEST_WORKERS", min(8, os.cpu_count() or 1)))
    total_games = total_plies = 0
    with ProcessPoolExecutor(max_workers=workers) as pool:
        for path, games, plies in pool.map(_replay_file, [str(f) for f in files]):
            total_games += games
            total_plies += plies
    assert total_games > 0
    print(f"local tkn: {len(files)} files, {total_games} games, {total_plies} plies")


# ---------------------------------------------------------------- blackboard


def test_initial_position_and_opening_notation():
    pos = kr.Position.initial()
    assert pos.to_tkfen() == kr.INITIAL_TKFEN
    assert kr.Position.from_tkfen(kr.INITIAL_TKFEN) == pos
    assert [pos.move_to_notation(m) for m in pos.legal_moves()] == [
        "19", "21", "32", "43", "54", "65", "76", "87", "98",
    ]
    after = pos.play(6)
    assert after.to_tkfen() == "9,9,9,9,9,9,1,10,10/10,10,10,10,10,0,9,9,9 10 0 - - b 1"


def test_long_sowing_feeds_both_tuzdiks_and_captures():
    # White tuzdik at black pit 3, black tuzdik at white pit 5; 28 stones in
    # white pit 1 go round the ring (one lap plus ten pits).
    pos = kr.Position.from_tkfen("28,0,0,0,0,0,0,0,0/0,0,0,0,0,0,0,0,0 67 67 3 5 w 1")
    assert [pos.move_to_notation(m) for m in pos.legal_moves()] == ["11"]
    pos.apply(0)
    # White pit 5 (black's tuzdik) got 2 stones -> black kazan; black pit 3
    # (white's tuzdik) got 1 -> white kazan; black pit 1 ends with 2 -> captured.
    assert pos.to_tkfen() == "2,2,2,2,0,2,2,2,2/0,1,0,1,1,1,1,1,1 70 69 3 5 b 1"
    assert pos.is_terminal() is None
    # Black's tuzdik (white pit 5) can never be a source for white.
    assert 4 not in kr.Position.from_tkfen("2,2,2,2,0,2,2,2,2/0,1,0,1,1,1,1,1,1 70 69 3 5 w 1").legal_moves()


def test_tuzdik_is_created_and_captures_its_three_stones():
    pos = kr.Position.from_tkfen("13,0,0,0,0,0,0,0,0/0,0,0,2,0,0,0,0,0 73 74 - - w 1")
    assert pos.move_to_notation(0) == "14x"
    assert pos.parse_move("14x") == 0
    assert pos.parse_move("14") == 0  # tolerated: the tuzdik is mandatory
    pos.apply(0)
    assert pos.to_tkfen() == "1,1,1,1,1,1,1,1,1/1,1,1,0,0,0,0,0,0 76 74 4 - b 1"
    assert pos.tuzdik_index(kr.WHITE) == 12
    # Only one tuzdik per player: landing on another 3 no longer creates one.
    again = kr.Position.from_tkfen("0,0,0,0,0,0,0,0,2/2,0,0,0,0,0,0,0,0 79 79 4 - w 1")
    assert again.move_to_notation(8) == "91"
    again.apply(8)
    assert again.tuzdik == [4, 0] and again.pits[9] == 3


def test_tuzdik_forbidden_on_pit_nine_and_symmetric():
    last_pit = kr.Position.from_tkfen("0,0,0,0,0,0,0,11,0/0,0,0,0,0,0,0,0,2 74 75 - - w 1")
    assert last_pit.move_to_notation(7) == "89"
    with pytest.raises(kr.NotationError):
        last_pit.parse_move("89x")
    last_pit.apply(7)
    assert last_pit.to_tkfen() == "0,0,0,0,0,0,0,1,1/1,1,1,1,1,1,1,1,3 74 75 - - b 1"

    symmetric = kr.Position.from_tkfen("0,0,0,0,0,0,0,0,5/0,0,0,2,0,0,0,0,0 77 78 - 4 w 1")
    assert symmetric.move_to_notation(8) == "94"
    symmetric.apply(8)
    assert symmetric.to_tkfen() == "0,0,0,0,0,0,0,0,1/1,1,1,3,0,0,0,0,0 77 78 - 4 b 1"
    # Same sowing without black's mirroring tuzdik does create one.
    free = kr.Position.from_tkfen("0,0,0,0,0,0,0,0,5/0,0,0,2,0,0,0,0,0 77 78 - - w 1")
    assert free.move_to_notation(8) == "94x"


def test_atsyrau_sweep_and_virtual_adjudication():
    # White's move leaves black without stones: white sweeps the board.
    pos = kr.Position.from_tkfen("1,0,0,0,0,0,0,0,5/0,0,0,0,0,0,0,0,0 75 81 - - w 1")
    assert pos.move_to_notation(0) == "12"
    pos.apply(0)
    assert pos.to_tkfen() == "0,0,0,0,0,0,0,0,0/0,0,0,0,0,0,0,0,0 81 81 - - b 1"
    outcome = pos.is_terminal()
    assert outcome == kr.Outcome("draw", (81, 81), "board-empty")

    # Virtual atsyrau (position never played through apply): every stone goes
    # to the rival of the side stuck without a move.
    stuck = kr.Position.from_tkfen("0,0,0,0,0,0,0,0,0/1,2,0,0,0,0,0,0,0 79 80 - - w 1")
    assert stuck.legal_moves() == []
    assert stuck.is_terminal() == kr.Outcome("black", (79, 83), "atsyrau")

    # Threshold is checked before atsyrau: a capture reaching 82 does not sweep.
    won = kr.Position.from_tkfen("0,0,0,0,0,0,0,0,2/1,0,0,0,0,0,0,0,0 80 79 - - w 1")
    won.apply(8)
    assert won.to_tkfen() == "0,0,0,0,0,0,0,0,1/0,0,0,0,0,0,0,0,0 82 79 - - b 1"
    assert won.is_terminal() == kr.Outcome("white", (82, 79), "threshold")


def test_max_plies_hands_each_row_to_its_owner():
    pos = kr.Position.from_tkfen("1,0,0,0,0,0,0,0,0/0,0,0,0,0,0,0,0,2 80 79 - - w 251")
    assert pos.ply == 500
    assert pos.legal_moves() == [0]
    assert pos.is_terminal() == kr.Outcome("draw", (81, 81), "max-plies")


def test_tkfen_validation():
    bad = [
        "9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 - - w",  # 6 fields
        "9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,8 0 0 - - w 1",  # stones
        "9,9,9,9,9,9,9,9,0/9,9,9,9,9,9,9,9,9 9 0 - 9 w 1",  # last pit
        "9,9,0,9,9,9,9,9,9/9,9,0,9,9,9,9,9,9 9 9 3 3 w 1",  # symmetric
        "9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 2 - w 1",  # tuzdik pit not empty
        "9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 - - x 1",  # turn
        "9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 - - w 0",  # move number
    ]
    for text in bad:
        with pytest.raises(kr.NotationError):
            kr.Position.from_tkfen(text)
    text = "2,2,2,2,0,2,2,2,2/0,1,0,1,1,1,1,1,1 70 69 3 5 b 7"
    pos = kr.Position.from_tkfen(text)
    assert pos.ply == 13 and pos.to_tkfen() == text
