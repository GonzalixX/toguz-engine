"""A real TKP session against the built ``tk-engine`` (skipped if absent)."""

from __future__ import annotations

import os

import pytest

import bot as b
import ps_moves as pm
from tkp_engine import TkpEngine
from tkrules import Position

pytestmark = pytest.mark.engine

ENGINE = b.DEFAULT_ENGINE
BOOK = b.REPO / "data" / "books" / "kazakh-az-gen7-book-fixed.tkb"


@pytest.fixture(scope="module")
def engine():
    if not ENGINE.exists():
        pytest.skip(f"{ENGINE} not built")
    eng = TkpEngine([str(ENGINE)], {"Hash": "16"})
    yield eng
    eng.quit()


def test_handshake_exposes_the_engine_options(engine):
    assert engine.name
    assert {"Ruleset", "NetFile", "BookFile", "Hash"} <= set(engine.available_options)


def test_bestmove_with_clocks_is_a_legal_playstrategy_move(engine):
    engine.new_game()
    best = engine.bestmove([], wtime_ms=2000, btime_ms=2000, winc_ms=100, binc_ms=100)
    assert best is not None
    ps = pm.tkn_to_ps(Position.initial(), best)
    pm.ps_to_move(Position.initial(), ps)


def test_bestmove_after_a_real_opening_and_none_when_over(engine):
    pos, tkn = pm.replay(["e1f2", "i2a1"])
    best = engine.bestmove(tkn, movetime_ms=200)
    assert best is not None
    pm.tkn_to_ps(pos, best)
    # A finished game: the engine must answer `bestmove none`, which the bot
    # maps to a fallback instead of crashing.
    import json
    from pathlib import Path

    fixture = json.loads((Path(__file__).parent / "data" / "PBykA9XB.json").read_text(encoding="utf-8-sig"))
    _, full = pm.replay(fixture["moves"].split())
    assert engine.bestmove(full, movetime_ms=100) is None


@pytest.mark.skipif(not b.DEFAULT_NET.exists(), reason="champion network not present")
def test_network_and_book_load(engine_factory=None):
    if not ENGINE.exists():
        pytest.skip(f"{ENGINE} not built")
    options = {"NetFile": str(b.DEFAULT_NET)}
    if BOOK.exists():
        options["BookFile"] = str(BOOK)
    with TkpEngine([str(ENGINE)], options) as eng:
        eng.new_game()
        best = eng.bestmove([], wtime_ms=3000, btime_ms=3000, winc_ms=0, binc_ms=0)
        assert best is not None
        pm.tkn_to_ps(Position.initial(), best)
