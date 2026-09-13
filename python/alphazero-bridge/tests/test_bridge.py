"""Tests of the TKP bridge: env state mapping, the Kazakh env subclass and a
real TKP session over a subprocess."""

from __future__ import annotations

import copy
import random
import subprocess
import sys
from pathlib import Path

import pytest

import kazakh_rules as kr
import tkp_bridge as tb

pytestmark = pytest.mark.torch

HERE = Path(__file__).resolve().parent
BRIDGE = HERE.parent / "tkp_bridge.py"


@pytest.fixture(scope="module", autouse=True)
def third_party():
    if not tb.THIRD_PARTY.is_dir():
        pytest.skip("third_party/alpha_zero_toguz_Qumalaq is not cloned")
    tb.load_third_party()


def assert_env_matches(env, pos: kr.Position) -> None:
    np = tb.np
    assert env.board.tolist() == pos.board
    assert env.kazans.tolist() == pos.kazan
    assert env.tuzduks.tolist() == [pos.tuzdik[0] - 1, pos.tuzdik[1] - 1]
    assert env.to_play == (env.black_player if pos.side == kr.WHITE else env.white_player)
    assert env.steps == pos.ply
    legal = pos.legal_moves()
    assert np.flatnonzero(env.legal_actions).tolist() == legal
    b, k, t = env.board_history[0]
    if pos.ply > 0:
        assert b.tolist() == pos.board and k.tolist() == pos.kazan


def test_kazakh_env_follows_kazakh_rules_over_random_games():
    rng = random.Random(12345)
    env = tb.KazakhToguzEnv(num_stack=tb.NUM_STACK)
    plies = tuzdiks = finished = 0
    terminations = set()
    for game in range(60):
        env.reset()
        pos = kr.Position.initial()
        assert_env_matches(env, pos)
        while True:
            legal = pos.legal_moves()
            move = rng.choice(legal)
            # Alternate between stepping the env itself, a fast clone and a
            # deep copy, as the two MCTS implementations do.
            if plies % 3 == 1:
                env = env.fast_clone()
            elif plies % 7 == 2:
                env = copy.deepcopy(env)
            mover = env.to_play
            _obs, reward, done, _ = env.step(move)
            pos.apply(move)
            plies += 1
            assert_env_matches(env, pos)
            outcome = pos.is_terminal()
            assert done == (outcome is not None)
            if outcome is not None:
                finished += 1
                terminations.add(outcome.termination)
                if outcome.winner == "draw":
                    assert env.winner == -1 and reward == 0.0
                else:
                    winner = env.black_player if outcome.winner == "white" else env.white_player
                    assert env.winner == winner
                    assert reward == (1.0 if winner == mover else -1.0)
                break
        tuzdiks += (pos.tuzdik[0] != 0) + (pos.tuzdik[1] != 0)
    assert finished == 60 and tuzdiks > 20
    assert "board-empty" in terminations or "threshold" in terminations


def test_clone_does_not_share_state():
    env = tb.KazakhToguzEnv(num_stack=tb.NUM_STACK)
    env.reset()
    clone = env.fast_clone()
    clone.step(6)
    assert env.kpos == kr.Position.initial()
    assert env.board.tolist() == [[9] * 9, [9] * 9]


def test_native_env_mapping_matches_until_rules_diverge():
    """Their env and ours agree while no stone touches a tuzdik and nobody is
    left without moves: this checks rows, indices, kazans and players."""
    rng = random.Random(7)
    native = tb.ToguzKumalakEnv(num_stack=tb.NUM_STACK)
    compared = 0
    for _ in range(100):
        pos = kr.Position.initial()
        native.reset()
        while pos.is_terminal() is None:
            move = rng.choice(pos.legal_moves())
            src = kr.row_base(pos.side) + move
            n = pos.pits[src]
            touched = {(src + j) % kr.TOTAL_PITS for j in range(max(n, 1) + 1)}
            tuz = {pos.tuzdik_index(kr.WHITE), pos.tuzdik_index(kr.BLACK)} - {None}
            if n >= kr.TOTAL_PITS or touched & tuz:
                break
            native.step(move)
            pos.apply(move)
            if native.is_game_over() or pos.is_terminal() is not None:
                break
            assert_env_matches(native, pos)
            compared += 1
    assert compared > 1000


def test_load_position_and_history_frames():
    hist = tb.History()
    start = kr.Position.from_tkfen("9,9,9,9,9,9,1,10,10/10,10,10,10,10,0,9,9,9 10 0 - - b 1")
    # Only ply 1 known: ply 0 frame and earlier are zero.
    frames = hist.frames(start)
    assert frames[0][0].tolist() == start.board
    assert all(f[0].sum() == 0 and f[2].tolist() == [-1, -1] for f in frames[1:])

    # A mid-game position with unknown predecessors: repeat the oldest known frame.
    mid = kr.Position.from_tkfen("2,2,2,2,0,2,2,2,2/0,1,0,1,1,1,1,1,1 70 69 3 5 b 21")
    hist.record(mid)
    frames = hist.frames(mid)
    assert [f[0].tolist() for f in frames] == [mid.board] * 4
    assert frames[0][2].tolist() == [2, 4]

    # Received position, own move, received position: three known frames.
    after_own = mid.play(mid.legal_moves()[0])
    hist.record(after_own)
    reply = after_own.play(after_own.legal_moves()[0])
    hist.record(reply)
    frames = hist.frames(reply)
    assert [f[0].tolist() for f in frames] == [reply.board, after_own.board, mid.board, mid.board]

    # A position that does not follow from the history resets it.
    other = kr.Position.from_tkfen("1,1,1,1,1,1,1,1,1/1,1,1,0,0,0,0,0,0 76 74 4 - w 22")
    hist.record(other)
    assert list(hist.by_ply) == [other.ply]

    env = tb.KazakhToguzEnv(num_stack=tb.NUM_STACK)
    tb.load_position_into_env(env, reply, frames)
    assert_env_matches(env, reply)
    assert env.kpos == reply
    native = tb.ToguzKumalakEnv(num_stack=tb.NUM_STACK)
    tb.load_position_into_env(native, reply, frames)
    assert_env_matches(native, reply)
    assert (native.observation() == env.observation()).all()


def run_session(commands: list[str], timeout: float = 120.0) -> list[str]:
    proc = subprocess.run(
        [sys.executable, str(BRIDGE)],
        input="\n".join(commands + ["quit"]) + "\n",
        capture_output=True,
        text=True,
        timeout=timeout,
    )
    assert proc.returncode == 0, proc.stderr
    return proc.stdout.splitlines()


def bestmoves(lines: list[str]) -> list[str]:
    return [line.split()[1] for line in lines if line.startswith("bestmove")]


def test_tkp_session_native_and_kazakh():
    tuz_fen = "2,2,2,2,0,2,2,2,2/0,1,0,1,1,1,1,1,1 70 69 3 5 b 1"
    terminal_fen = "0,0,0,0,0,0,0,0,1/0,0,0,0,0,0,0,0,0 82 79 - - b 1"
    lines = run_session(
        [
            "tkp",
            "setoption name Simulations value 24",
            "setoption name Ruleset value kyrgyz",
            "setoption name Ruleset value kazakh",
            "newgame",
            "isready",
            "position startpos",
            "go depth 3",
            f"position tkfen {tuz_fen}",
            "go nodes 16",
            "setoption name Rules value kazakh",
            "go movetime 50",
            "position startpos moves 76 44",
            "go",
            f"position tkfen {terminal_fen}",
            "go nodes 8",
            "position startpos moves 11",
            "stop",
            "isready",
        ]
    )
    assert "tkpok" in lines and lines.index("tkpok") > lines.index("id name alphazero-toguz-qumalaq")
    assert all(not line.startswith("bestmove") or len(line.split()) == 2 for line in lines)
    assert any(line.startswith('info string error: unsupported ruleset "kyrgyz"') for line in lines)
    assert any(line.startswith("info string error: illegal move 11") for line in lines)
    assert lines[-1] == "readyok"
    moves = bestmoves(lines)
    assert len(moves) == 5 and moves[-1] == "none"
    start = kr.Position.initial()
    assert moves[0] in {start.move_to_notation(m) for m in start.legal_moves()}
    tuz = kr.Position.from_tkfen(tuz_fen)
    assert moves[1] in {tuz.move_to_notation(m) for m in tuz.legal_moves()}
    assert moves[2] in {tuz.move_to_notation(m) for m in tuz.legal_moves()}
    p = kr.Position.initial().play(6)
    p.apply(p.parse_move("44"))
    assert moves[3] in {p.move_to_notation(m) for m in p.legal_moves()}
    infos = [line for line in lines if line.startswith("info depth")]
    assert len(infos) == 4
    assert int(infos[0].split()[4]) >= 24 and int(infos[1].split()[4]) >= 16


def test_go_nodes_1_with_parallel_leaves_1_does_not_crash():
    """Regression for a reviewer-found crash: with `ParallelLeaves value 1`
    (single-threaded `mcts.uct_search`) and `sims == 1`, `_search` used to run
    zero real simulations (root.N was already 1 from the pre-search
    backup), so `np.argmax(root.child_N)` picked action 0 over an all-zero
    vector. From the exact reproduction below, pit 0 (hoyo 1) is empty and
    therefore illegal, which used to trip the third-party
    `assert root_legal_actions[move] == 1` in `mcts_v2.py` and crash the
    bridge (`bestmove none` and a nonzero/aborted session instead of a legal
    move)."""
    fen = "0,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 9 0 - - w 1"
    pos = kr.Position.from_tkfen(fen)
    legal_notations = {pos.move_to_notation(m) for m in pos.legal_moves()}
    assert 0 not in pos.legal_moves()

    lines = run_session(
        [
            "tkp",
            "setoption name ParallelLeaves value 1",
            f"position tkfen {fen}",
            "go nodes 1",
            f"position tkfen {fen}",
            "go movetime 15",
        ]
    )
    moves = bestmoves(lines)
    assert len(moves) == 2
    assert moves[0] != "none" and moves[0] in legal_notations
    assert moves[1] != "none" and moves[1] in legal_notations
