"""``--create`` flow: table creation, privacy, time control, sit, invite, start, series."""

import json

import playok_bot as pb
import playok_logic as pl
from tkrules import Position
from replay_harness import Replay, frame_text

TC = "10m+5s"
K = 107


def make(monkeypatch, tmp_path, **kw):
    extra = dict(create=True, no_tc_wait=False, tc=TC, invite="P1", games=2, seat=None, announce=None)
    extra.update(kw)
    return Replay(monkeypatch, tmp_path, script={0: "43"}, **extra)


def wire(rep: Replay) -> list[str]:
    """Frames sent so far, minus engine moves (op 92)."""
    return [t for t in rep.page.sent if json.loads(t)["i"][0] != 92]


def bring_to_sitting(rep: Replay) -> None:
    rep.inject(frame_text([18, 1, 1], ["me", "en", "TOKEN", "tg"]))
    rep.settle()
    assert wire(rep) == [frame_text([71])]
    rep.inject(frame_text([73, K, 0, 0, 0], ["", "", ""]))  # the new table, K taken from here
    rep.settle()
    assert wire(rep)[1:] == [frame_text([82, K, 2], ["ttype"])]
    rep.inject(frame_text([89, K, 2], ["ttype"]))
    rep.settle()
    # the client's selects: tg = base minutes, tm = increment seconds, value in i
    assert wire(rep)[2:] == [frame_text([82, K, 10], ["tg"]), frame_text([82, K, 5], ["tm"])]
    rep.inject(frame_text([70, K, 2, 0, 0], [TC, "", ""]))  # echo of the time control
    rep.settle()
    assert wire(rep)[4:] == [frame_text([83, K, 0])]  # --seat defaults to 0 with --create
    rep.inject(frame_text([70, K, 2, 1, 0], [TC, "me", ""]))
    rep.settle()


def test_create_flow_frames_in_order_and_invite_repeats(monkeypatch, tmp_path, capsys):
    rep = make(monkeypatch, tmp_path)
    bring_to_sitting(rep)
    assert rep.tracker.table == K and rep.tracker.seat == 0
    invite = frame_text([95, K, 0], ["P1"])
    assert wire(rep)[5:] == [invite]
    rep.clock.advance(59)
    rep.settle()
    assert wire(rep)[5:] == [invite]  # not yet
    rep.clock.advance(2)
    rep.settle()
    assert wire(rep)[5:] == [invite, invite]
    assert not any(json.loads(t)["i"][0] == 85 for t in rep.page.sent)  # nobody sits yet
    assert "ALERT" not in capsys.readouterr().out


def legal_line(n: int) -> list[str]:
    """The first ``n`` plies of a legal game (first legal move each time)."""
    pos, out = Position.initial(), []
    for _ in range(n):
        m = pos.legal_moves()[0]
        out.append(pos.move_to_notation(m))
        pos = pos.play(m)
    return out


CLOCKS = [8, 3, 0, 1, 1500, -1, 2, 1, 2]


def clocks_frame(turn, k0=0, c0=600, k1=0, c1=600):
    return frame_text([90, K, 7, turn, *CLOCKS, k0, c0, k1, c1])


def over_frame():
    return frame_text([90, K, 4, -1, 0, 3, 2, 2, 1, 2, 10, 590, 0, 600])


def echo_move(rep, white_seat, line, ply):
    """The server's 92 for ply ``ply`` of ``line`` followed by the 90 that gives the turn."""
    seat = pl.seat_of_ply(ply, white_seat)
    rep.inject(frame_text([92, K, pl.server_index(seat, int(line[ply][0]))], [line[ply]]))
    rep.inject(clocks_frame(pl.seat_of_ply(ply + 1, white_seat)))
    rep.settle()


def moves_sent(rep):
    return [json.loads(t)["i"] for t in rep.page.sent if json.loads(t)["i"][0] == 92]


def test_series_two_games_one_move_per_own_turn(monkeypatch, tmp_path):
    line = legal_line(4)
    # game 1: we are seat 0 = White (plies 0, 2); game 2: colours swap (our plies 1, 3)
    rep = Replay(monkeypatch, tmp_path, script={0: line[0], 2: line[2], 1: line[1], 3: line[3]},
                 create=True, no_tc_wait=False, tc=TC, invite="P1", games=2, seat=None, announce=None)
    bring_to_sitting(rep)
    rep.inject(frame_text([70, K, 2, 1, 1], [TC, "me", "P1"]))
    rep.settle()
    start = frame_text([85, K])
    assert wire(rep).count(start) == 1
    # game 1, in the server's start order: an empty 91, then the starting 90
    rep.inject(frame_text([91, K]))
    rep.inject(clocks_frame(0))
    rep.settle()
    assert len(moves_sent(rep)) == 1 and moves_sent(rep)[0][3] == int(line[0][0]) - 1
    echo_move(rep, 0, line, 0)
    assert len(moves_sent(rep)) == 1  # the opponent's turn: nothing sent
    echo_move(rep, 0, line, 1)
    assert len(moves_sent(rep)) == 2 and moves_sent(rep)[1][3] == int(line[2][0]) - 1
    rep.inject(over_frame())  # PlayOK closes the game
    rep.settle()
    assert wire(rep).count(start) == 2  # series: start again for game 2
    # game 2: the opponent (White now) moves first
    rep.inject(frame_text([91, K]))
    rep.inject(clocks_frame(1))
    rep.settle()
    assert len(moves_sent(rep)) == 2  # not our turn
    echo_move(rep, 1, line, 0)
    assert len(moves_sent(rep)) == 3 and moves_sent(rep)[2][3] == int(line[1][0]) - 1
    echo_move(rep, 1, line, 1)
    assert len(moves_sent(rep)) == 3
    echo_move(rep, 1, line, 2)
    assert len(moves_sent(rep)) == 4 and moves_sent(rep)[3][3] == int(line[3][0]) - 1
    rep.inject(over_frame())
    rep.settle()
    rep.clock.advance(5)
    rep.settle()
    assert wire(rep).count(start) == 2  # --games 2 reached: no third start
    assert rep.tracker.halted is None and not rep.tracker.alerts


def test_a_game_that_ends_with_no_moves_still_counts_for_the_series(monkeypatch, tmp_path):
    rep = make(monkeypatch, tmp_path, games=3)
    bring_to_sitting(rep)
    rep.inject(frame_text([70, K, 2, 1, 1], [TC, "me", "P1"]))
    rep.settle()
    start = frame_text([85, K])
    assert wire(rep).count(start) == 1
    rep.inject(frame_text([91, K]))
    rep.inject(clocks_frame(0))
    rep.settle()
    rep.inject(over_frame())  # closed before anyone moved
    rep.settle()
    assert wire(rep).count(start) == 2


def test_start_is_pressed_again_when_the_invitee_sits_down_again(monkeypatch, tmp_path):
    rep = make(monkeypatch, tmp_path, games=3)
    bring_to_sitting(rep)
    start = frame_text([85, K])
    rep.inject(frame_text([70, K, 2, 1, 1], [TC, "me", "P1"]))
    rep.settle()
    assert wire(rep).count(start) == 1
    rep.inject(frame_text([70, K, 2, 1, 0], [TC, "me", ""]))  # leaves
    rep.settle()
    assert wire(rep).count(start) == 1
    rep.inject(frame_text([70, K, 2, 1, 1], [TC, "me", "P1"]))  # back
    rep.settle()
    assert wire(rep).count(start) == 2


def test_stalled_start_alerts_every_20_s_and_never_repeats_blindly(monkeypatch, tmp_path, capsys):
    rep = make(monkeypatch, tmp_path)
    bring_to_sitting(rep)
    start = frame_text([85, K])
    rep.inject(frame_text([70, K, 2, 1, 1], [TC, "me", "P1"]))
    rep.settle()
    capsys.readouterr()
    rep.clock.advance(19)
    rep.settle()
    assert "no game started" not in capsys.readouterr().out
    rep.clock.advance(2)
    rep.settle()
    assert capsys.readouterr().out.count("press start in PlayOK's window") == 1
    rep.clock.advance(21)
    rep.settle()
    assert capsys.readouterr().out.count("press start in PlayOK's window") == 1
    assert wire(rep).count(start) == 1


def test_sit_request_is_resent_on_timeout_and_any_seat_is_accepted(monkeypatch, tmp_path):
    rep = make(monkeypatch, tmp_path)
    rep.inject(frame_text([18, 1, 1], ["me", "en", "TOKEN", "tg"]))
    rep.settle()
    rep.inject(frame_text([73, K, 0, 0, 0], ["", "", ""]))
    rep.settle()
    rep.inject(frame_text([89, K, 2], ["ttype"]))
    rep.inject(frame_text([89, K, 10], ["tg"]))
    rep.inject(frame_text([89, K, 5], ["tm"]))
    rep.settle()
    sit = frame_text([83, K, 0])
    assert wire(rep).count(sit) == 1
    rep.clock.advance(pb.CREATE_WAIT_S + 1)
    rep.settle()
    assert wire(rep).count(sit) == 2
    rep.inject(frame_text([70, K, 2, 1, 0], [TC, "", "me"]))  # the server seated us at seat 1
    rep.settle()
    assert rep.session.create_stage == "play"


def test_settings_echo_89_confirms_the_time_control(monkeypatch, tmp_path):
    rep = make(monkeypatch, tmp_path)
    rep.inject(frame_text([18, 1, 1], ["me", "en", "TOKEN", "tg"]))
    rep.settle()
    rep.inject(frame_text([73, K, 0, 0, 0], ["", "", ""]))
    rep.settle()
    rep.inject(frame_text([89, K, 2], ["ttype"]))
    rep.settle()
    rep.inject(frame_text([89, K, 10], ["tg"]))
    rep.inject(frame_text([89, K, 5], ["tm"]))
    rep.settle()
    assert wire(rep)[-1] == frame_text([83, K, 0])


def test_unconfirmed_time_control_waits_for_the_manual_setting(monkeypatch, tmp_path, capsys):
    rep = make(monkeypatch, tmp_path)
    rep.inject(frame_text([18, 1, 1], ["me", "en", "TOKEN", "tg"]))
    rep.settle()
    rep.inject(frame_text([73, K, 0, 0, 0], ["", "", ""]))
    rep.settle()
    rep.inject(frame_text([89, K, 2], ["ttype"]))
    rep.settle()
    rep.clock.advance(pb.CREATE_WAIT_S + 1)
    rep.settle()
    out = capsys.readouterr().out
    assert f"time control not confirmed: set it to {TC} in PlayOK's table settings" in out
    rep.clock.advance(60)
    rep.settle()
    assert frame_text([83, K, 0]) not in wire(rep)  # still waiting for Gonza
    rep.inject(frame_text([70, K, 2, 0, 0], ["10m+5s", "", ""]))  # set by hand
    rep.settle()
    assert wire(rep)[-1] == frame_text([83, K, 0])


def test_no_tc_wait_sits_after_the_alert(monkeypatch, tmp_path, capsys):
    rep = make(monkeypatch, tmp_path, no_tc_wait=True)
    rep.inject(frame_text([18, 1, 1], ["me", "en", "TOKEN", "tg"]))
    rep.settle()
    rep.inject(frame_text([73, K, 0, 0, 0], ["", "", ""]))
    rep.settle()
    rep.inject(frame_text([89, K, 2], ["ttype"]))
    rep.settle()
    rep.clock.advance(pb.CREATE_WAIT_S + 1)
    rep.settle()
    assert "time control not confirmed" in capsys.readouterr().out
    assert wire(rep)[-1] == frame_text([83, K, 0])


def test_missing_privacy_echo_alerts_and_goes_on(monkeypatch, tmp_path, capsys):
    rep = make(monkeypatch, tmp_path)
    rep.inject(frame_text([18, 1, 1], ["me", "en", "TOKEN", "tg"]))
    rep.settle()
    rep.inject(frame_text([73, K, 0, 0, 0], ["", "", ""]))
    rep.settle()
    rep.clock.advance(pb.CREATE_WAIT_S + 1)
    rep.settle()
    assert "no echo that table 107 is private" in capsys.readouterr().out
    assert wire(rep)[-2:] == [frame_text([82, K, 10], ["tg"]), frame_text([82, K, 5], ["tm"])]


def test_announcement_only_when_given(monkeypatch, tmp_path):
    rep = make(monkeypatch, tmp_path, announce="I am a bot")
    bring_to_sitting(rep)
    rep.inject(frame_text([70, K, 2, 1, 1], [TC, "me", "P1"]))
    rep.settle()
    assert frame_text([81, K], ["I am a bot"]) in wire(rep)
    assert wire(rep).index(frame_text([81, K], ["I am a bot"])) < wire(rep).index(frame_text([85, K]))
