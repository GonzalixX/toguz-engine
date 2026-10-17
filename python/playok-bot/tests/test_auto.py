"""``--auto``: seek a waiting player, else host a public table, restart after each game."""

import playok_bot as pb
from replay_harness import Replay, frame_text
from test_create import K, TC, clocks_frame, echo_move, legal_line, moves_sent, over_frame, wire
from test_public import REFUSED, SAY, START, after_guard

LEAVE = frame_text([73, K])


def make(monkeypatch, tmp_path, **kw):
    extra = dict(auto=True, seek=60.0, host_wait=300.0, wait_start=120.0, games=0, tc=TC, no_tc_wait=False,
                 create=False, public=False, invite=None, announce=None, disclosure_optional=False, seat=None)
    extra.update(kw)
    return Replay(monkeypatch, tmp_path, **extra)


def login(rep):
    rep.inject(frame_text([18, 1, 1], ["me", "en", "TOKEN", "tg"]))
    rep.settle()


def waiting_table(k=K, nick="P1"):
    return frame_text([71, 4, 3, k, 0, 1, 0], ["5m+5s", nick, ""])


def sit_at_waiting_table(rep, k=K, nick="P1"):
    rep.inject(waiting_table(k, nick))
    rep.settle()
    assert wire(rep)[-1] == frame_text([72, k])
    rep.clock.advance(2)
    rep.settle()
    assert wire(rep)[-1] == frame_text([83, k, 1])
    rep.inject(frame_text([70, k, 0, 1, 1], ["5m+5s", nick, "me"]))
    rep.settle()


def join_and_sit(rep):
    """A waiting player is found: enter, sit in the free seat 1, announce, start."""
    sit_at_waiting_table(rep)
    assert wire(rep)[-1] == SAY
    after_guard(rep)
    assert wire(rep)[-2:] == [SAY, START]


def become_host(rep):
    """Nothing to join: after --seek seconds a public table is created, tc set, seat taken."""
    rep.clock.advance(61)
    for _ in range(3):
        rep.settle()
    assert wire(rep) == [frame_text([71])] and rep.session.auto_mode == "host"
    rep.inject(frame_text([73, K, 0, 0, 0], ["", "", ""]))
    for _ in range(4):
        rep.settle()
    assert wire(rep)[1:] == [frame_text([82, K, 10], ["tg"]), frame_text([82, K, 5], ["tm"])]  # public: no ttype
    rep.inject(frame_text([70, K, 0, 0, 0], [TC, "", ""]))
    rep.settle()
    assert wire(rep)[-1] == frame_text([83, K, 0])
    rep.inject(frame_text([70, K, 0, 1, 0], [TC, "me", ""]))
    rep.settle()
    assert rep.session.create_stage == "play"


def finish_game(rep, k=K):
    rep.inject(frame_text([91, k]))
    rep.inject(frame_text([90, k, 7, 0, 8, 3, 0, 1, 1500, -1, 2, 1, 2, 0, 600, 0, 600]))
    rep.settle()
    rep.inject(frame_text([90, k, 4, -1, 0, 3, 2, 2, 1, 2, 10, 590, 0, 600]))
    rep.settle()


def test_a_waiting_table_is_joined_and_played(monkeypatch, tmp_path):
    line = legal_line(2)
    rep = make(monkeypatch, tmp_path, script={1: line[1]})
    login(rep)
    join_and_sit(rep)
    assert rep.session.auto_mode == "seek"  # joined: still the seek leg of the cycle
    rep.inject(frame_text([91, K]))
    rep.inject(clocks_frame(0))
    rep.settle()
    assert moves_sent(rep) == []  # White (the opponent) moves first
    echo_move(rep, 0, line, 0)
    assert len(moves_sent(rep)) == 1 and moves_sent(rep)[0][3] == int(line[1][0]) - 1
    rep.clock.advance(100)  # a game is on: no switch to hosting however long
    rep.settle()
    assert frame_text([71]) not in wire(rep)


def test_no_table_found_creates_a_public_table(monkeypatch, tmp_path):
    rep = make(monkeypatch, tmp_path)
    login(rep)
    rep.clock.advance(30)
    rep.settle()
    assert wire(rep) == []  # still looking
    become_host(rep)
    rep.inject(frame_text([70, K, 0, 1, 1], [TC, "me", "P2"]))  # a stranger sits: disclosure, then start
    rep.settle()
    assert wire(rep)[-1] == SAY
    after_guard(rep)
    assert wire(rep)[-2:] == [SAY, START]


def test_every_candidate_tried_goes_to_hosting_before_the_seek_time(monkeypatch, tmp_path):
    rep = make(monkeypatch, tmp_path, wait_start=5.0)
    login(rep)
    sit_at_waiting_table(rep)
    rep.clock.advance(6)  # nobody starts a game: leave, and nothing else to try
    rep.settle()
    rep.settle()
    assert LEAVE in wire(rep)
    assert wire(rep)[-1] == frame_text([71]) and rep.session.auto_mode == "host"


def test_host_wait_timeout_goes_back_to_seeking(monkeypatch, tmp_path):
    rep = make(monkeypatch, tmp_path)
    login(rep)
    become_host(rep)
    rep.clock.advance(299)
    rep.settle()
    assert LEAVE not in wire(rep)
    rep.clock.advance(2)
    rep.settle()
    assert wire(rep)[-1] == LEAVE and rep.session.auto_mode == "seek"
    rep.inject(waiting_table(108, "P3"))  # seeking again: a table appears
    rep.settle()
    assert wire(rep)[-1] == frame_text([72, 108])


def test_an_opponent_at_our_table_resets_the_host_wait(monkeypatch, tmp_path):
    rep = make(monkeypatch, tmp_path)
    login(rep)
    become_host(rep)
    rep.clock.advance(250)
    rep.inject(frame_text([70, K, 0, 1, 1], [TC, "me", "P2"]))
    rep.settle()
    rep.clock.advance(100)  # 350 s since we sat, but an opponent is there
    rep.settle()
    assert LEAVE not in wire(rep)


def test_cycle_restarts_after_a_game_at_a_joined_table(monkeypatch, tmp_path):
    rep = make(monkeypatch, tmp_path, games=0)
    login(rep)
    join_and_sit(rep)
    finish_game(rep)
    assert rep.session.auto_games == 1 and LEAVE not in wire(rep)  # waits for the .tkn
    rep.clock.advance(pb.AUTO_TKN_WAIT_S + 0.5)
    rep.settle()
    assert wire(rep)[-1] == LEAVE
    assert rep.session.auto_mode == "seek" and rep.session.tried == set()
    rep.inject(waiting_table(108, "P3"))  # the cycle starts with a seek
    rep.settle()
    assert wire(rep)[-1] == frame_text([72, 108])
    assert wire(rep).count(START) == 1  # no extra start at the finished table


def test_cycle_after_a_hosted_game_and_games_counts_the_session(monkeypatch, tmp_path):
    rep = make(monkeypatch, tmp_path, games=2)
    login(rep)
    become_host(rep)
    rep.inject(frame_text([70, K, 0, 1, 1], [TC, "me", "P2"]))
    rep.settle()
    after_guard(rep)
    finish_game(rep)
    rep.clock.advance(1)  # still inside the wait for the .tkn: the table must stay quiet
    rep.settle()
    assert wire(rep).count(SAY) == 1 and wire(rep).count(START) == 1
    rep.clock.advance(pb.AUTO_TKN_WAIT_S)
    rep.settle()
    assert wire(rep)[-1] == LEAVE and rep.session.auto_mode == "seek" and rep.session.auto_games == 1
    assert wire(rep).count(START) == 1 and wire(rep).count(SAY) == 1  # nothing new asked at the finished table
    # second game of the session, at a joined table: --games 2 is reached and the loop stops
    sit_at_waiting_table(rep, 108, "P3")
    after_guard(rep)
    finish_game(rep, 108)
    rep.clock.advance(pb.AUTO_TKN_WAIT_S + 0.5)
    rep.settle()
    assert rep.session.auto_games == 2 and rep.session.auto_mode == "stopped"
    assert rep.session.done  # pump() returns: the process exits instead of idling
    n = len(rep.page.sent)
    rep.clock.advance(1000)
    rep.settle()
    assert len(rep.page.sent) == n


def test_strict_guard_stops_auto(monkeypatch, tmp_path, capsys):
    rep = make(monkeypatch, tmp_path)
    login(rep)
    sit_at_waiting_table(rep)
    rep.inject(REFUSED)
    rep.settle()
    after_guard(rep)
    assert START not in wire(rep) and rep.session.auto_mode == "stopped"
    assert "cannot use chat" in capsys.readouterr().out


def test_disclosure_optional_keeps_auto_going(monkeypatch, tmp_path):
    rep = make(monkeypatch, tmp_path, disclosure_optional=True)
    login(rep)
    sit_at_waiting_table(rep)
    rep.inject(REFUSED)
    rep.settle()
    after_guard(rep)
    assert wire(rep)[-1] == START and rep.session.auto_mode == "seek"


def test_auto_validation():
    import argparse

    import pytest

    from test_public import ns

    p = argparse.ArgumentParser()
    base = dict(auto=True, seek=60.0, host_wait=300.0, games=0)
    pb.validate_args(p, ns(**base))
    pb.validate_args(p, ns(guest=True, disclosure_optional=True, tc=TC, **base))
    for bad in (dict(guest=True), dict(create=True), dict(join_waiting=True), dict(invite="x"),
                dict(seek=-1.0), dict(host_wait=0.0), dict(games=-1)):
        with pytest.raises(SystemExit):
            pb.validate_args(p, ns(**{**base, **bad}))
