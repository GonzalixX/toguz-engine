"""Regression tests from the final review: sync waits, CLI validation, --join announce, fixtures."""

import argparse
import hashlib
import json
import re

import pytest

import playok_bot as pb
import playok_logic as pl
from replay_harness import FIXTURES, RecordingPage, Replay, frame_text

K = 106


def test_join_in_progress_waits_for_the_history_without_limit(monkeypatch, tmp_path):
    """A 90 whose clocks are below the base time means a game in progress: the 91 follows, however late."""
    line = ["43", "98"]
    rep = Replay(monkeypatch, tmp_path, script={2: "12"}, nick="me")
    rep.inject(frame_text([73, K, 5, 1, 1], ["10m+2s", "me", "P1"]))
    rep.inject(frame_text([90, K, 7, 0, 8, 3, 2, 1, 152, -1, 2, 1, 2, 64, 30, 76, 28]))  # seat 0 = us to move
    rep.settle()
    rep.clock.advance(30)  # far beyond the grace
    rep.settle()
    assert rep.engine.calls == [] and rep.page.sent == []
    rep.inject(frame_text([91, K, 3, 18], line))  # the history arrives
    rep.settle()
    rep.clock.advance(1)
    rep.settle()
    assert rep.engine.calls and rep.engine.calls[0] == tuple(line)


def test_no_new_request_while_frames_are_queued(monkeypatch, tmp_path):
    """Frames that arrived late (old stamps) must not let a request start before a queued 91 is read."""
    rep = Replay(monkeypatch, tmp_path, script={0: "43"}, nick="me")
    old = rep.clock.time() - 5.0
    for text in (
        frame_text([73, K, 5, 1, 1], ["10m+2s", "me", "P1"]),
        frame_text([90, K, 7, 0, 8, 3, 2, 1, 152, -1, 2, 1, 2, 0, 600, 0, 600]),  # clocks at the base time
        frame_text([91, K, 3, 18], ["43", "98"]),
    ):
        rep.session.frames.put(("in", old, text))
    rep.session.step()
    assert () not in rep.engine.calls  # never a search for ply 0 of a game already at ply 2


@pytest.mark.parametrize(
    "argv",
    [
        ["--create", "--join", "5"],
        ["--create", "--join-waiting"],
        ["--create", "--spectate", "5"],
        ["--create", "--dry-run"],
        ["--create", "--games", "0"],
        ["--invite", "x"],
        ["--tc", "10m+5s"],
        ["--no-tc-wait"],
    ],
)
def test_incompatible_options_are_rejected(argv):
    with pytest.raises(SystemExit) as exc:
        pb.main(argv)
    assert exc.value.code == 2


def test_join_announces_when_given_and_presses_start():
    page = RecordingPage()
    args = argparse.Namespace(spectate=None, join=101, seat=None, announce="We are a program.")
    pb.enter_table(page, args)
    assert [json.loads(t) for t in page.sent] == [
        {"i": [72, 101]},
        {"i": [83, 101, 1]},
        {"i": [81, 101], "s": ["We are a program."]},
        {"i": [85, 101]},
    ]
    page = RecordingPage()
    pb.enter_table(page, argparse.Namespace(spectate=None, join=101, seat=0, announce=None))
    assert [json.loads(t)["i"][0] for t in page.sent] == [72, 83, 85]


def test_fixtures_are_anonymous():
    # Real nicks are checked by hash so that the test itself does not publish them.
    real_nick_hashes = {
        "06b788586e6f1a4b",
        "3008f71f253f9943",
        "42b1dd6968e98f10",
        "51bbedab0030f2a2",
        "693128ea8f438054",
        "6ebf55015001d461",
        "7b462121bc48b0a7",
        "a52a66fc7c8069cc",
    }
    real = re.compile(r"tg20\d{5}|\d{12,}|Mozilla|\[1783\]")
    files = list(FIXTURES.glob("*.jsonl"))
    assert files
    for path in files:
        for line in path.read_text(encoding="utf-8").splitlines():
            frame = json.loads(line)["frame"]
            assert real.search(frame) is None, (path.name, frame[:120])
            for word in re.findall(r"[A-Za-z0-9_]+", frame):
                digest = hashlib.sha256(word.lower().encode()).hexdigest()[:16]
                assert digest not in real_nick_hashes, (path.name, frame[:120])
    assert not re.search(r"tg20\d{5}", (FIXTURES.parent.parent / "USAGE.md").read_text(encoding="utf-8"))
