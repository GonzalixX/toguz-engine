"""``TkpEngine`` against a fake TKP subprocess (``fake_tkp.py``), no real engine needed."""

from __future__ import annotations

import os
import sys
import time
from pathlib import Path

import pytest

from tkp_engine import EngineError, TkpEngine

FAKE = Path(__file__).resolve().parent / "fake_tkp.py"


def make_engine(mode: str = "normal", **kw) -> TkpEngine:
    # TkpEngine spawns a subprocess that inherits the current environment;
    # setting the variable here is how the fake script picks its behaviour.
    os.environ["FAKE_TKP_MODE"] = mode
    return TkpEngine([sys.executable, str(FAKE)], **kw)


def test_handshake_exposes_the_engine_options_and_normal_bestmove():
    engine = make_engine("normal")
    try:
        assert engine.name == "fake"
        assert "Hash" in engine.available_options
        engine.new_game()
        best = engine.bestmove([], wtime_ms=1000, btime_ms=1000, winc_ms=0, binc_ms=0)
        assert best == "54"
        assert engine.alive
    finally:
        engine.quit()


@pytest.mark.parametrize("advertised", [False, True])
def test_long_net_file_is_sent_only_to_an_engine_that_advertises_it(tmp_path, monkeypatch, advertised):
    sent = tmp_path / "sent.txt"
    monkeypatch.setenv("FAKE_TKP_SETOPTION_LOG", str(sent))
    if advertised:
        monkeypatch.setenv("FAKE_TKP_LONG_NET", "1")
    else:
        monkeypatch.delenv("FAKE_TKP_LONG_NET", raising=False)
    engine = make_engine("normal", options={"Hash": "16", "LongNetFile": ""})
    try:
        names = sent.read_text(encoding="ascii").split()
        assert names == (["Hash", "LongNetFile"] if advertised else ["Hash"])
    finally:
        engine.quit()


def test_hang_times_out_and_uses_the_white_clock_not_the_larger_one():
    engine = make_engine("hang", grace_s=0.3)
    try:
        engine.new_game()
        start = time.monotonic()
        # White (an even number of played moves, here zero) has 100 ms; if the
        # deadline used max(wtime, btime) instead, it would wait on btime's
        # 600 s and this test would not finish in any reasonable time.
        with pytest.raises(EngineError):
            engine.bestmove([], wtime_ms=100, btime_ms=600_000, winc_ms=0, binc_ms=0)
        elapsed = time.monotonic() - start
        assert elapsed < 3.0
        # The fake process answered "stop" with a bestmove: it is still alive,
        # just the move came back too late to be used.
        assert engine.alive
    finally:
        engine.quit()


def test_die_marks_the_engine_dead():
    engine = make_engine("die", grace_s=0.3)
    try:
        engine.new_game()
        with pytest.raises(EngineError):
            engine.bestmove([], wtime_ms=1000, btime_ms=1000, winc_ms=0, binc_ms=0)
        assert engine.alive is False
    finally:
        engine.quit()


def test_stop_from_another_thread_ends_a_long_search_quickly():
    import threading

    engine = make_engine("hang", grace_s=60.0)
    try:
        engine.new_game()
        out = []
        worker = threading.Thread(
            target=lambda: out.append(engine.bestmove([], wtime_ms=600_000, btime_ms=600_000)), daemon=True
        )
        start = time.monotonic()
        worker.start()
        time.sleep(0.3)
        engine.stop()
        worker.join(5.0)
        assert not worker.is_alive() and out == ["54"]
        assert time.monotonic() - start < 4.0
        assert engine.alive
    finally:
        engine.quit()
