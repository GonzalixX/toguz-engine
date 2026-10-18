"""--opening: an agreed line played without the engine while the game follows it."""

import argparse
import json
import subprocess
import sys
from pathlib import Path

import pytest

import playok_bot as pb
import playok_logic as pl
from test_session import K, FakeEngine, FakePage, clocks90, feed, legal_first, run_until, seat_me
from tkrules import Position

HERE = Path(__file__).resolve().parents[1]
LINE = ["65", "98", "55"]  # the start of the live game tg2084808 (2026-10-18)


def test_pits_and_notation_give_the_same_canonical_line():
    assert pl.parse_opening("6 9 5") == LINE
    assert pl.parse_opening("65 98 55") == LINE
    assert pl.parse_opening(" 6, 98  5 ") == LINE


@pytest.mark.parametrize("text", ["", "  ", "0", "²", "66", "6 9 5 x", "6 99"])
def test_bad_lines_are_rejected(text):
    with pytest.raises(pl.ProtocolError):
        pl.parse_opening(text)


def test_opening_move_follows_the_line_then_stops():
    assert pl.opening_move(LINE, ()) == "65"
    assert pl.opening_move(LINE, ("65",)) == "98"
    assert pl.opening_move(LINE, ("65", "98")) == "55"
    assert pl.opening_move(LINE, ("65", "98", "55")) is None


def test_opening_move_is_none_once_the_game_left_the_line():
    pos = Position.initial().play(5)  # 65
    other = next(m for m in pos.legal_moves() if pos.move_to_notation(m) != "98")
    assert pl.opening_move(LINE, ("65", pos.move_to_notation(other))) is None
    assert pl.opening_move(LINE, ("19",)) is None


def session(tmp_path, eng, page):
    args = argparse.Namespace(nick="Me", spectate=None, latency_ms=0, log_dir=tmp_path, dry_run=False, opening=LINE)
    return pb.Session(args, page, lambda: eng)


def play(s, seat, move):
    feed(s, [92, K, pl.server_index(seat, int(move[0]))], [move])


def test_our_moves_of_the_line_skip_the_engine(tmp_path):
    eng, page = FakeEngine(), FakePage()
    s = session(tmp_path, eng, page)
    seat_me(s)  # we are seat 0 and White
    run_until(s, lambda: page.sent)
    assert json.loads(page.sent[0])["i"][:4] == [92, K, 1, 5]  # pit 6
    play(s, 0, "65")
    play(s, 1, "98")
    run_until(s, lambda: len(page.sent) == 2)
    assert json.loads(page.sent[1])["i"][:4] == [92, K, 1, 4]  # pit 5
    assert eng.calls == []
    # The line is over: the engine plays from here.
    play(s, 0, "55")
    reply = legal_first(LINE)
    play(s, 1, reply)
    run_until(s, lambda: len(page.sent) == 3)
    assert eng.calls == [(*LINE, reply)]


def test_the_engine_takes_over_when_the_opponent_leaves_the_line(tmp_path):
    eng, page = FakeEngine(), FakePage()
    s = session(tmp_path, eng, page)
    seat_me(s)
    run_until(s, lambda: page.sent)
    play(s, 0, "65")
    pos = Position.initial().play(5)
    other = pos.move_to_notation(next(m for m in pos.legal_moves() if pos.move_to_notation(m) != "98"))
    play(s, 1, other)
    run_until(s, lambda: len(page.sent) == 2)
    assert eng.calls == [("65", other)]


def test_as_black_our_moves_are_the_even_ones_of_the_line(tmp_path):
    eng, page = FakeEngine(), FakePage()
    s = session(tmp_path, eng, page)
    feed(s, [73, K], ["10m+2s", "Opp", "Me"])  # we are seat 1
    feed(s, clocks90(0))  # seat 0 (the opponent) is White
    play(s, 0, "65")
    run_until(s, lambda: page.sent)
    assert json.loads(page.sent[0])["i"][:4] == [92, K, 1, 8]  # pit 9
    assert eng.calls == []


def cli(*argv):
    return subprocess.run([sys.executable, str(HERE / "playok_bot.py"), *argv], capture_output=True, text=True)


def test_cli_rejects_an_illegal_line_before_opening_the_browser():
    r = cli("--opening", "66")
    assert r.returncode == 2 and "--opening" in r.stderr


@pytest.mark.parametrize("mode", [["--auto"], ["--create", "--public"], ["--join-waiting"]])
def test_cli_rejects_an_opening_against_strangers(mode):
    r = cli("--opening", "6", *mode, "--disclosure-optional")
    assert r.returncode == 2 and "--opening" in r.stderr
