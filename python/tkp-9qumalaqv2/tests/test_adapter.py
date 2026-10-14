"""Tests of the 9Qumalaqv2 TKP adapter against a fake ``serve`` engine."""

from __future__ import annotations

import io
import os
import random
import subprocess
import sys
from pathlib import Path

import pytest

import kazakh_rules as kr
import tkp_9qumalaqv2 as ad

TESTS = Path(__file__).resolve().parent
ROOT = TESTS.parent
FAKE = str(TESTS / "fake_9q.py")
INITIAL_9Q = "9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9/0,0/-1,-1/0"
# A position the external engine calls terminal (Black's row is empty) while
# ours goes on: White, to move, still has a legal move (no atsyrau).
ROW_EMPTY_FEN = "9,9,9,9,9,9,9,9,9/0,0,0,0,0,0,0,0,0 0 81 - - w 80"


def make(monkeypatch, tmp_path, mode="first") -> tuple[ad.Adapter, io.StringIO, Path]:
    log = tmp_path / "fake.log"
    monkeypatch.setenv("FAKE_9Q_MODE", mode)
    monkeypatch.setenv("FAKE_9Q_LOG", str(log))
    out = io.StringIO()
    return ad.Adapter(out, sys.executable, [FAKE], None, margin_ms=0, check_assets=False), out, log


def lines(out: io.StringIO) -> list[str]:
    text = out.getvalue()
    out.seek(0)
    out.truncate()
    return text.splitlines()


def sent(log: Path) -> list[str]:
    return log.read_text().splitlines() if log.exists() else []


# ------------------------------------------------------- position translation


def test_initial_position_encoding():
    assert ad.encode_position(kr.Position.initial()) == INITIAL_9Q


def test_encoding_with_tuzdiks_kazans_and_side():
    # White's tuzdik on black pit 3 and Black's on white pit 5 (1-based in
    # ours); both pits empty, as the rules require.
    white = [1, 2, 3, 4, 0, 5, 6, 7, 8]
    black = [9, 8, 0, 6, 5, 4, 3, 2, 1]
    kazan = [10, 5]
    white[0] += kr.TOTAL_STONES - (sum(white) + sum(black) + sum(kazan))
    pos = kr.Position(white + black, kazan, [3, 5], kr.BLACK, 11)
    text = ad.encode_position(pos)
    w, b, k, t, side = text.split("/")
    assert w.split(",")[4] == "0" and b.split(",")[2] == "0"
    assert k == "10,5"
    assert t == "2,4"  # 0-based: white's in black's row idx 2, black's in white's row idx 4
    assert side == "1"
    assert ad.decode_position(text, ply=11) == pos


def test_roundtrip_along_random_games():
    rng = random.Random(7)
    seen_tuzdik = False
    for _ in range(5):
        pos = kr.Position.initial()
        while pos.is_terminal() is None:
            assert ad.decode_position(ad.encode_position(pos), pos.ply) == pos
            seen_tuzdik |= pos.tuzdik != [0, 0]
            pos = pos.play(rng.choice(pos.legal_moves()))
    assert seen_tuzdik


def test_decode_rejects_garbage():
    for bad in ("1,2/3", "a,b,c,d,e,f,g,h,i/9,9,9,9,9,9,9,9,9/0,0/-1,-1/0", INITIAL_9Q[:-1] + "2"):
        with pytest.raises(kr.NotationError):
            ad.decode_position(bad)


# --------------------------------------------------------------- handshake


def test_handshake(monkeypatch, tmp_path):
    a, out, log = make(monkeypatch, tmp_path)
    a.handle("tkp")
    got = lines(out)
    assert got[0].startswith("id name") and got[-1] == "tkpok"
    assert any(line.startswith("option name Threads") for line in got)
    a.handle("isready")
    assert "readyok" in lines(out)
    assert sent(log)[0] == "env threads=1 tt=1024"
    a.handle("quit")


def test_options_reach_the_external_environment(monkeypatch, tmp_path):
    a, out, log = make(monkeypatch, tmp_path)
    a.handle("setoption name Threads value 3")
    a.handle("setoption name Hash value 64")
    a.handle("setoption name Ruleset value kazakh")
    a.handle("setoption name Ruleset value kyrgyz")
    a.handle("setoption name Bogus value 1")
    a.handle("setoption name Threads value 0")
    assert len([line for line in lines(out) if "error" in line]) == 3
    a.handle("isready")
    assert sent(log)[0] == "env threads=3 tt=64"
    a.handle("quit")


# ------------------------------------------------------------------- moves


def test_go_translates_the_move_back(monkeypatch, tmp_path):
    a, out, log = make(monkeypatch, tmp_path)
    a.handle("position startpos")
    a.handle("go movetime 250")
    got = lines(out)
    # The fake plays pit index 0 -> our "19" (pit 1, last stone in the rival's pit 9).
    assert got[-1] == "bestmove 19"
    assert got[-2].startswith("info depth 5 nodes 100") and got[-2].endswith("pv 19")
    assert f"go time 250 pos {INITIAL_9Q} nobook" in sent(log)
    a.handle("quit")


def test_black_to_move_uses_side_one_and_black_row(monkeypatch, tmp_path):
    a, out, log = make(monkeypatch, tmp_path)
    a.handle("position startpos moves 19")
    a.handle("go movetime 100")
    after = kr.Position.initial().play(0)
    go = [line for line in sent(log) if line.startswith("go ")][-1]
    assert go.split()[4] == ad.encode_position(after) and go.split()[4].endswith("/1")
    # Black's first row-1 pit is playable; the fake plays black pit idx 0 too.
    assert lines(out)[-1] == "bestmove " + after.move_to_notation(0)
    a.handle("quit")


def test_tuzdik_creating_move_gets_the_x_suffix(monkeypatch, tmp_path):
    rng = random.Random(3)
    for _ in range(200):  # random games until the fake's pick creates a tuzdik
        pos, path = kr.Position.initial(), []
        while pos.is_terminal() is None:
            legal = pos.legal_moves()
            if pos.move_to_notation(legal[0]).endswith("x"):
                break
            m = rng.choice(legal)
            path.append(pos.move_to_notation(m))
            pos = pos.play(m)
        else:
            continue
        break
    else:
        pytest.skip("no tuzdik-creating position found")
    a, out, _log = make(monkeypatch, tmp_path)
    a.handle("position startpos moves " + " ".join(path))
    a.handle("go movetime 50")
    expected = pos.move_to_notation(pos.legal_moves()[0])
    assert expected.endswith("x")
    assert lines(out)[-1] == "bestmove " + expected
    a.handle("quit")


def test_clock_budget(monkeypatch, tmp_path):
    a, _out, log = make(monkeypatch, tmp_path)
    a.handle("position startpos")
    a.handle("go wtime 60000 btime 58000 winc 1000 binc 1000")
    assert f"go time 3500 pos {INITIAL_9Q} nobook" in sent(log)
    a.handle("quit")


@pytest.mark.parametrize("cmd", ["go nodes 1000", "go depth 5", "go infinite", "go"])
def test_unsupported_budgets_are_rejected(monkeypatch, tmp_path, cmd):
    a, out, log = make(monkeypatch, tmp_path)
    a.handle("position startpos")
    a.handle(cmd)
    got = lines(out)
    assert got[0].startswith("info string error: go needs a time budget")
    assert got[-1] == "bestmove none"
    assert not any(line.startswith("go ") for line in sent(log))


def test_nodes_with_movetime_is_ignored_with_a_note(monkeypatch, tmp_path):
    a, out, _log = make(monkeypatch, tmp_path)
    a.handle("position startpos")
    a.handle("go movetime 50 nodes 10")
    got = lines(out)
    assert any("ignored" in line for line in got) and got[-1].startswith("bestmove ")
    a.handle("quit")


def test_finished_position_is_bestmove_none_without_asking(monkeypatch, tmp_path):
    a, out, log = make(monkeypatch, tmp_path)
    # Black has no stones and is to move: atsyrau, over by our rule too.
    a.handle("position tkfen 9,9,9,9,9,9,9,9,9/0,0,0,0,0,0,0,0,0 0 81 - - b 80")
    a.handle("go movetime 50")
    assert lines(out)[-1] == "bestmove none"
    assert not any(line.startswith("go ") for line in sent(log))


# ------------------------------------------------------------ terminal case


def test_external_terminal_returns_first_legal_move_and_marks_stderr(monkeypatch, tmp_path, capfd):
    a, out, _log = make(monkeypatch, tmp_path, mode="terminal")
    a.handle(f"position tkfen {ROW_EMPTY_FEN}")
    assert a.pos.is_terminal() is None  # ours goes on
    a.handle("go movetime 50")
    assert lines(out)[-1] == "bestmove " + a.pos.move_to_notation(a.pos.legal_moves()[0])
    assert "info string external-terminal white_win" in capfd.readouterr().err
    assert a.external_terminals == 1
    a.handle("quit")


def test_illegal_external_move_falls_back(monkeypatch, tmp_path, capfd):
    a, out, _log = make(monkeypatch, tmp_path, mode="pit9")
    a.handle("position startpos")
    a.handle("go movetime 50")
    got = lines(out)
    assert any("unexpected reply" in line for line in got)
    assert got[-1] == "bestmove 19"
    assert "info string external-fallback unexpected reply" in capfd.readouterr().err
    assert a.external_fallbacks == 1
    a.handle("quit")


def test_dead_external_still_answers_a_legal_move(monkeypatch, tmp_path, capfd):
    a, out, _log = make(monkeypatch, tmp_path, mode="die")
    a.handle("position startpos")
    a.handle("go movetime 50")
    got = lines(out)
    assert any(line.startswith("info string error") for line in got)
    assert got[-1] == "bestmove 19"
    assert "info string external-fallback" in capfd.readouterr().err
    a.handle("quit")
    assert "info string 9q-summary terminals=0 fallbacks=1" in capfd.readouterr().err


def test_missing_assets_fail_the_handshake_loudly(monkeypatch, tmp_path, capfd):
    monkeypatch.setenv("FAKE_9Q_LOG", str(tmp_path / "fake.log"))
    out = io.StringIO()
    a = ad.Adapter(out, sys.executable, [FAKE], str(tmp_path), margin_ms=0)
    a.handle("isready")
    got = lines(out)
    assert any(line.startswith("info string error: nnue_weights.bin not found") for line in got)
    assert any(line.startswith("info string error: egtb.bin not found") for line in got)
    assert got[-1] == "readyok"
    assert "info string error: nnue_weights.bin not found" in capfd.readouterr().err
    a.handle("quit")


# --------------------------------------------------------- repetition history


def test_history_is_pushed_incrementally(monkeypatch, tmp_path):
    a, out, log = make(monkeypatch, tmp_path)
    a.handle("newgame")
    a.handle("position startpos")
    a.handle("go movetime 50")
    first = lines(out)[-1].split()[1]
    reply = kr.Position.initial().play(0)
    a.handle(f"position startpos moves {first} {reply.move_to_notation(reply.legal_moves()[0])}")
    a.handle("go movetime 50")
    cmds = [line.split()[0] for line in sent(log)[1:]]
    # root, go (pushes its own child), then only the position after the reply.
    assert cmds == ["position", "go", "position", "go"]
    a.handle("quit")


def test_bare_positions_keep_the_external_game(monkeypatch, tmp_path):
    """The arena resends a bare `position tkfen` every move."""
    a, out, log = make(monkeypatch, tmp_path)
    a.handle("newgame")
    pos = kr.Position.initial()
    rng = random.Random(11)
    for _ in range(4):
        a.handle(f"position tkfen {pos.to_tkfen()}")
        a.handle("go movetime 50")
        reply = lines(out)[-1]
        assert reply.startswith("bestmove ")
        pos = pos.play(pos.parse_move(reply.split()[1]))
        pos = pos.play(rng.choice(pos.legal_moves()))  # the opponent's reply
    cmds = [line.split()[0] for line in sent(log)[1:]]
    assert "newgame" not in cmds
    # root, then one per later move: `go` pushes the position after our own move.
    assert cmds.count("position") == 1 + 3
    assert cmds.count("go") == 4
    positions = [line.split()[1] for line in sent(log) if line.startswith("position ")]
    assert len(positions) == len(set(positions))
    a.handle("quit")


def test_bare_position_that_is_no_child_resets(monkeypatch, tmp_path):
    a, out, log = make(monkeypatch, tmp_path)
    a.handle(f"position tkfen {kr.Position.initial().to_tkfen()}")
    a.handle("go movetime 50")
    other = kr.Position.initial().play(4).play(4)
    a.handle(f"position tkfen {other.to_tkfen()}")
    a.handle("go movetime 50")
    assert "newgame" in sent(log)
    a.handle("quit")


def test_inconsistent_path_resets_the_external_game(monkeypatch, tmp_path):
    a, _out, log = make(monkeypatch, tmp_path)
    a.handle("position startpos")
    a.handle("go movetime 50")
    a.handle("position startpos moves 76")  # not what the external played
    a.handle("go movetime 50")
    assert "newgame" in sent(log)
    a.handle("quit")


# ---------------------------------------------------------------- end to end


def test_end_to_end_subprocess(tmp_path):
    env = {**os.environ, "FAKE_9Q_LOG": str(tmp_path / "fake.log"), "FAKE_9Q_MODE": "first"}
    script = "tkp\nisready\nnewgame\nposition startpos moves 76\ngo movetime 40\nquit\n"
    proc = subprocess.run(
        [sys.executable, str(ROOT / "tkp_9qumalaqv2.py"), "--engine", sys.executable, "--engine-arg", FAKE],
        input=script,
        capture_output=True,
        text=True,
        timeout=60,
        env=env,
    )
    out = proc.stdout.splitlines()
    assert "tkpok" in out and "readyok" in out
    assert out[-1].startswith("bestmove ")
