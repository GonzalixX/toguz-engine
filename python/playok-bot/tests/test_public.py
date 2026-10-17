"""Public play (``--create --public``, ``--join-waiting``): mandatory disclosure and the chat guard."""

import json

import pytest

import playok_bot as pb
from replay_harness import Replay, frame_text
from test_create import K, TC, clocks_frame, over_frame, wire

REFUSED = frame_text([81, K], ["+ as a new user you cannot use chat yet"])
SAY = frame_text([81, K], [pb.ANNOUNCE])
START = frame_text([85, K])


def make(monkeypatch, tmp_path, **kw):
    extra = dict(create=True, public=True, no_tc_wait=False, tc=TC, invite=None, games=1, seat=None, announce=None)
    extra.update(kw)
    return Replay(monkeypatch, tmp_path, **extra)


def sit_public(rep):
    """Login, [71], the 73, time control, seat: no ttype frame, no invitation."""
    rep.inject(frame_text([18, 1, 1], ["me", "en", "TOKEN", "tg"]))
    rep.settle()
    rep.inject(frame_text([73, K, 0, 0, 0], ["", "", ""]))
    for _ in range(4):  # one stage per step
        rep.settle()
    assert wire(rep) == [frame_text([71]), frame_text([82, K, 10], ["tg"]), frame_text([82, K, 5], ["tm"])]
    rep.inject(frame_text([70, K, 0, 0, 0], [TC, "", ""]))
    rep.settle()
    assert wire(rep)[3:] == [frame_text([83, K, 0])]
    rep.inject(frame_text([70, K, 0, 1, 0], [TC, "me", ""]))
    rep.settle()
    assert rep.session.create_stage == "play"


def opponent(rep, nick):
    rep.inject(frame_text([70, K, 0, 1, 1 if nick else 0], [TC, "me", nick]))
    rep.settle()


def after_guard(rep):
    rep.clock.advance(pb.CHAT_GUARD_S + 0.5)
    rep.settle()


def test_public_flow_announces_before_start_on_every_new_sitting(monkeypatch, tmp_path):
    rep = make(monkeypatch, tmp_path, games=3)
    sit_public(rep)
    assert not any(json.loads(t)["i"][0] in (82, 95) and json.loads(t)["s"] == ["ttype"] for t in rep.page.sent if "s" in json.loads(t))
    assert START not in wire(rep)  # nobody sits yet
    opponent(rep, "P2")
    assert wire(rep)[-1] == SAY and START not in wire(rep)  # disclosure first, then the guard
    after_guard(rep)
    assert wire(rep)[-2:] == [SAY, START]
    opponent(rep, "")  # stands up before the game starts
    opponent(rep, "P3")  # a new opponent: announced again before the next start
    assert wire(rep)[-1] == SAY
    after_guard(rep)
    assert wire(rep).count(SAY) == 2 and wire(rep).count(START) == 2
    assert wire(rep)[-2:] == [SAY, START]


def test_start_waits_for_the_announcement_to_be_accepted(monkeypatch, tmp_path):
    rep = make(monkeypatch, tmp_path)
    sit_public(rep)
    rep.page.refuse_ops = {81}  # socket not ready for the chat frame
    opponent(rep, "P2")
    after_guard(rep)
    assert SAY not in wire(rep) and START not in wire(rep)
    rep.page.refuse_ops = set()
    rep.settle()
    assert wire(rep)[-1] == SAY and START not in wire(rep)
    after_guard(rep)
    assert wire(rep)[-2:] == [SAY, START]


def test_chat_refused_stands_up_never_starts_and_stops(monkeypatch, tmp_path, capsys):
    rep = make(monkeypatch, tmp_path, games=3)
    sit_public(rep)
    opponent(rep, "P2")
    rep.inject(REFUSED)  # the answer to the disclosure
    rep.settle()
    after_guard(rep)
    assert START not in wire(rep)
    assert wire(rep)[-2:] == [frame_text([84, K, 0]), frame_text([73, K])]  # stand up, leave
    out = capsys.readouterr().out
    assert "ALERT" in out and "cannot use chat" in out and "not playing strangers" in out
    assert rep.session.create_stage == "stopped"
    n = len(rep.page.sent)
    opponent(rep, "")
    opponent(rep, "P3")
    after_guard(rep)
    assert len(rep.page.sent) == n  # the flow is over: nothing more is sent


def test_games_zero_keeps_playing_until_stopped(monkeypatch, tmp_path):
    rep = make(monkeypatch, tmp_path, games=0)
    sit_public(rep)
    opponent(rep, "P2")
    for game in range(1, 5):  # four games, each closed before a move: no end in sight
        after_guard(rep)
        assert wire(rep).count(START) == game and wire(rep).count(SAY) == game
        rep.inject(frame_text([91, K]))
        rep.inject(clocks_frame(0))
        rep.settle()
        rep.inject(over_frame())
        rep.settle()
    assert rep.session.create_stage == "play"


def test_games_n_stops_after_n(monkeypatch, tmp_path):
    rep = make(monkeypatch, tmp_path, games=1)
    sit_public(rep)
    opponent(rep, "P2")
    after_guard(rep)
    rep.inject(frame_text([91, K]))
    rep.inject(clocks_frame(0))
    rep.settle()
    rep.inject(over_frame())
    rep.settle()
    after_guard(rep)
    assert wire(rep).count(START) == 1


def waiting_table(monkeypatch, tmp_path):
    rep = Replay(monkeypatch, tmp_path, join_waiting=True, wait_start=120.0, announce=None, create=False)
    rep.inject(frame_text([18, 1, 1], ["me", "en", "TOKEN", "tg"]))
    rep.inject(frame_text([71, 4, 3, K, 0, 1, 0], ["5m+5s", "P1", ""]))
    rep.settle()
    assert wire(rep) == [frame_text([72, K])]
    rep.clock.advance(2)
    rep.settle()
    assert wire(rep)[-1] == frame_text([83, K, 1])
    rep.inject(frame_text([70, K, 0, 1, 1], ["5m+5s", "P1", "me"]))
    rep.settle()
    return rep


def test_join_waiting_announces_then_presses_start_after_the_guard(monkeypatch, tmp_path):
    rep = waiting_table(monkeypatch, tmp_path)
    assert wire(rep)[-1] == SAY and START not in wire(rep)
    after_guard(rep)
    assert wire(rep)[-2:] == [SAY, START]


def test_join_waiting_chat_refused_stands_up_and_stops(monkeypatch, tmp_path, capsys):
    rep = waiting_table(monkeypatch, tmp_path)
    rep.inject(REFUSED)
    rep.settle()
    after_guard(rep)
    assert START not in wire(rep)
    assert wire(rep)[-2:] == [frame_text([84, K, 1]), frame_text([73, K])]
    assert "cannot use chat" in capsys.readouterr().out
    assert rep.session.args.join_waiting is False


@pytest.mark.parametrize(
    "argv",
    [
        ["--create", "--public", "--guest"],
        ["--join-waiting", "--guest"],
        ["--create", "--public", "--invite", "x"],
        ["--public"],
        ["--create", "--games", "0"],
        ["--create", "--public", "--games", "-1"],
    ],
)
def test_public_option_validation(argv):
    with pytest.raises(SystemExit) as exc:
        pb.main(argv)
    assert exc.value.code == 2


INFO = "chat refused for this account; playing without disclosure, as PlayOK's owners allow"


def test_disclosure_optional_plays_on_when_the_chat_is_refused(monkeypatch, tmp_path, capsys):
    rep = make(monkeypatch, tmp_path, games=0, disclosure_optional=True)
    sit_public(rep)
    opponent(rep, "P2")
    assert wire(rep)[-1] == SAY  # the announcement is still attempted
    rep.inject(REFUSED)
    rep.settle()
    assert wire(rep)[-1] == START  # no guard wait, no stand up
    out = capsys.readouterr().out
    assert out.count(INFO) == 1 and "ALERT" not in out
    assert frame_text([84, K, 0]) not in wire(rep) and frame_text([73, K]) not in wire(rep)
    rep.inject(frame_text([91, K]))
    rep.inject(clocks_frame(0))
    rep.settle()
    rep.inject(over_frame())
    rep.settle()
    assert wire(rep).count(START) == 2  # next game: started straight away, chat not asked again
    assert wire(rep).count(SAY) == 1
    opponent(rep, "")
    opponent(rep, "P3")
    assert wire(rep).count(START) == 3
    assert rep.session.create_stage == "play"
    assert capsys.readouterr().out.count(INFO) == 0  # said once


def test_disclosure_optional_with_a_working_chat_still_announces(monkeypatch, tmp_path):
    rep = make(monkeypatch, tmp_path, disclosure_optional=True)
    sit_public(rep)
    opponent(rep, "P2")
    assert wire(rep)[-1] == SAY and START not in wire(rep)
    after_guard(rep)
    assert wire(rep)[-2:] == [SAY, START]


def test_join_waiting_disclosure_optional_presses_start_and_keeps_joining(monkeypatch, tmp_path, capsys):
    rep = Replay(monkeypatch, tmp_path, join_waiting=True, wait_start=120.0, announce=None, create=False,
                 disclosure_optional=True)
    rep.inject(frame_text([18, 1, 1], ["me", "en", "TOKEN", "tg"]))
    rep.inject(frame_text([71, 4, 3, K, 0, 1, 0], ["5m+5s", "P1", ""]))
    rep.settle()
    rep.clock.advance(2)
    rep.settle()
    rep.inject(frame_text([70, K, 0, 1, 1], ["5m+5s", "P1", "me"]))
    rep.settle()
    assert wire(rep)[-1] == SAY
    rep.inject(REFUSED)
    rep.settle()
    after_guard(rep)
    assert wire(rep)[-1] == START
    out = capsys.readouterr().out
    assert INFO in out and "ALERT" not in out
    assert frame_text([84, K, 1]) not in wire(rep)
    assert rep.session.args.join_waiting is True


def ns(**kw):
    base = dict(create=False, join=None, join_waiting=False, spectate=None, dry_run=False, invite=None, tc=None, auto=False, seek=60.0, host_wait=300.0,
                no_tc_wait=False, games=1, public=False, guest=False, disclosure_optional=False)
    base.update(kw)
    import argparse

    return argparse.Namespace(**base)


@pytest.mark.parametrize("kw", [dict(create=True, public=True), dict(join_waiting=True)])
def test_guest_needs_disclosure_optional(kw):
    import argparse

    p = argparse.ArgumentParser()
    with pytest.raises(SystemExit):
        pb.validate_args(p, ns(guest=True, **kw))
    pb.validate_args(p, ns(guest=True, disclosure_optional=True, **kw))  # allowed with the flag


def test_disclosure_optional_needs_a_public_mode():
    import argparse

    with pytest.raises(SystemExit):
        pb.validate_args(argparse.ArgumentParser(), ns(disclosure_optional=True))
