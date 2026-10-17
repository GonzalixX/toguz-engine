"""A game that is not ours: the previous game's history and closing state that PlayOK
sends when we enter a table (incident 2026-10-17), and the rule that a table is never
left while a game of ours is in progress."""

import json

import playok_bot as pb
import playok_logic as pl
from replay_harness import Replay, frame_text, load_fixture
from test_auto import LEAVE, login, make, sit_at_waiting_table, become_host
from test_create import K, clocks_frame, over_frame, wire
from test_public import after_guard, waiting_table
from tkrules import Position

T = 100  # the incident's table
OUR_ID = "tg0000005"
FOREIGN_ID = "tg0000004"


def leaves(rep, k):
    return [t for t in rep.page.sent if json.loads(t)["i"][:2] == [73, k]]


def tkns(rep):
    return sorted(rep.log_dir.glob("*.tkn"))


def our_line():
    """A legal 6-ply game whose first move is the incident's ``65``."""
    pos, out = Position.initial(), []
    for ply in range(6):
        moves = pos.legal_moves()
        idx = pos.parse_move("65") if ply == 0 else moves[0]
        out.append(pos.move_to_notation(idx))
        pos = pos.play(idx)
    return out


def clocks_t(turn, k0=0, c0=300, k1=0, c1=300):
    return frame_text([90, T, 7, turn, 8, 3, 0, 1, 1500, -1, 2, 1, 2, k0, c0, k1, c1])


def replay_incident(rep):
    """Feeds the recorded incoming frames in order, the fake clock following their
    timestamps (the bot answers by itself: join, sit, announce, start). Stops after the
    start of our game (the 90 with White to move), which the bot answers with ``65``."""
    rows = [r for r in load_fixture("foreign-history.jsonl") if r[1] == "in"]
    t_prev = rows[0][0]
    for t, _d, text in rows:
        while t - t_prev > 0.2:  # let the bot's timers (sit, chat guard) run between frames
            rep.clock.advance(0.2)
            t_prev += 0.2
            rep.settle()
        rep.clock.advance(max(0.0, t - t_prev))
        t_prev = max(t_prev, t)
        fr = pl.decode_frame(text)
        rep.inject(text)
        rep.settle()
        if fr.op == pl.OP_CLOCKS and fr.i[3] == 0 and len(fr.i) > 15:
            break  # our game starts here (the last row we need before the bot's own move)


def test_foreign_history_is_never_counted_written_or_left(monkeypatch, tmp_path, capsys):
    line = our_line()
    rep = make(monkeypatch, tmp_path, disclosure_optional=True, script={0: line[0], 2: line[2], 4: line[4]})
    login(rep)
    replay_incident(rep)
    tr = rep.tracker
    out = capsys.readouterr().out
    # the foreign game (31 moves + its closing 90) was seen, flagged and dropped by the new start
    assert "foreign game history at table 100 (31 moves): not ours" in out
    assert "closing state of a foreign game" in out
    assert "game over at table" not in out and "auto: game" not in out
    assert tkns(rep) == []
    assert rep.session.auto_games == 0 and rep.session.auto_leave_pending is False
    assert tr.table == T and tr.seat == 0
    st = tr.state
    assert st.ours is True and st.moves == [] and st.white_seat == 0 and not st.finished
    assert tr.own_game_in_progress()
    # our real game: we move first ("65"), the engine answers through the real flow
    rep.settle(lambda: len([m for m in rep.page.sent_ints(92)]) == 1)
    sent = rep.page.sent_ints(92)
    assert len(sent) == 1 and sent[0][3] == 5
    # time passes (the incident's auto loop left the table here): no leave while we play
    rep.clock.advance(5)
    rep.settle()
    assert leaves(rep, T) == [] and rep.session.auto_mode == "seek"
    assert rep.session.auto_games == 0 and tkns(rep) == []
    # the server echoes our move, the opponent replies, and we keep playing
    for ply in range(4):  # plies 0-3 echoed; ours are 0, 2 (4 follows the echo of 3)
        seat = pl.seat_of_ply(ply, 0)
        rep.inject(frame_text([92, T, pl.server_index(seat, int(line[ply][0]))], [line[ply]]))
        rep.inject(clocks_t(pl.seat_of_ply(ply + 1, 0)))
        assert rep.settle(lambda: len(rep.page.sent_ints(92)) == 1 + (ply + 1) // 2)
    assert [m[3] for m in rep.page.sent_ints(92)] == [int(line[i][0]) - 1 for i in (0, 2, 4)]
    assert leaves(rep, T) == [] and rep.session.auto_games == 0 and tkns(rep) == []
    assert rep.tracker.halted is None
    # PlayOK closes our game, then names it: only now the game counts, is written and left
    rep.inject(frame_text([90, T, 4, -1, 0, 3, 2, 2, 1, 2, 10, 250, 12, 240]))
    rep.settle()
    rep.inject(frame_text([95, T], [OUR_ID]))
    rep.settle()
    rep.clock.advance(0.5)
    rep.settle()
    assert rep.session.auto_games == 1
    written = tkns(rep)
    assert len(written) == 1
    text = written[0].read_text(encoding="utf-8")
    assert OUR_ID in text and FOREIGN_ID not in text and "[White \"me\"]" in text and "[Black \"P1\"]" in text
    assert len(leaves(rep, T)) == 1  # left once, after the game


def test_foreign_finished_game_is_not_ours_even_when_we_sit_afterwards():
    tr = pl.GameTracker("me")
    tr.on_frame(pl.decode_frame(frame_text([73, T, 0, 0, 1], ["5m+5s", "", "P1"])))
    tr.on_frame(pl.decode_frame(frame_text([91, T, 3, 13], ["43(10)", "43(10)"])))
    tr.on_frame(pl.decode_frame(frame_text([70, T, 0, 1, 1], ["5m+5s", "me", "P1"])))
    tr.on_frame(pl.decode_frame(frame_text([90, T, 4, -1, 0, 3, 0, 2, 1, 2, 82, 198, 36, 282])))
    st = tr.state
    assert st.ours is False and st.finished
    assert not tr.own_game_in_progress() and tr.next_request() is None
    # its start is a new game: the foreign state is discarded and the new game is ours
    tr.on_frame(pl.decode_frame(frame_text([91, T])))
    tr.on_frame(pl.decode_frame(clocks_t(0)))
    assert tr.state.ours is True and tr.state.moves == [] and tr.own_game_in_progress()


def test_a_game_started_while_not_seated_is_not_ours():
    tr = pl.GameTracker("me")
    tr.on_frame(pl.decode_frame(frame_text([73, T, 0, 1, 1], ["5m+5s", "P2", "P1"])))
    tr.on_frame(pl.decode_frame(clocks_t(0)))
    assert tr.tables[T].ours is False
    tr.on_frame(pl.decode_frame(frame_text([70, T, 0, 2, 1], ["5m+5s", "me", "P1"])))  # we sit later
    assert tr.tables[T].ours is False and not tr.own_game_in_progress() and tr.next_request() is None


def test_standing_up_makes_the_next_history_foreign():
    tr = pl.GameTracker("me")
    tr.on_frame(pl.decode_frame(frame_text([70, T, 0, 1, 1], ["5m+5s", "me", "P1"])))
    assert tr.seat == 0
    tr.on_frame(pl.decode_frame(frame_text([70, T, 0, 2, 1], ["5m+5s", "", "P1"])))
    assert tr.seat is None
    tr.on_frame(pl.decode_frame(frame_text([91, T, 3, 13], ["43(10)", "43(10)"])))
    assert tr.state.ours is False


def test_tkn_writer_refuses_a_foreign_game(monkeypatch, tmp_path, capsys):
    rep = make(monkeypatch, tmp_path)
    login(rep)
    tr = rep.tracker
    tr.on_frame(pl.decode_frame(frame_text([73, T, 0, 0, 1], ["5m+5s", "", "P1"])))
    tr.on_frame(pl.decode_frame(frame_text([91, T, 3, 13], ["43(10)", "43(10)"])))
    tr.on_frame(pl.decode_frame(frame_text([70, T, 0, 1, 1], ["5m+5s", "me", "P1"])))
    assert tr.table == T and tr.state.ours is False
    assert rep.session.write_tkn() is None
    assert "ALERT: refusing to write" in capsys.readouterr().out
    rep.session._write_if_new()
    tr.state.finished, tr.state.game_id = True, "tg0000009"
    rep.session._maybe_write_tkn()
    assert tkns(rep) == []


# ------------------------------------------------- never leave a game in progress


def start_game(rep, k, turn):
    rep.inject(frame_text([91, k]))
    rep.inject(clocks_frame(turn))
    rep.settle()


def test_wait_start_timeout_does_not_leave_a_started_game(monkeypatch, tmp_path, capsys):
    rep = make(monkeypatch, tmp_path, wait_start=5.0)
    login(rep)
    sit_at_waiting_table(rep)
    start_game(rep, K, 0)  # started, no move yet: the old check (`not st.moves`) would leave
    assert rep.tracker.own_game_in_progress()
    rep.clock.advance(6)
    rep.settle()
    rep.settle()
    assert leaves(rep, K) == [] and rep.session.join_target is not None


def test_host_wait_timeout_does_not_leave_a_game_in_progress(monkeypatch, tmp_path):
    rep = make(monkeypatch, tmp_path, host_wait=10.0)
    login(rep)
    become_host(rep)
    rep.inject(frame_text([70, K, 0, 1, 1], ["10m+5s", "me", "P2"]))
    rep.settle()
    start_game(rep, K, 0)
    rep.session.host_since = rep.clock.now - 1000.0  # as if the wait had expired long ago
    rep.clock.advance(60)
    rep.settle()
    assert LEAVE not in wire(rep) and rep.session.auto_mode == "host"
    assert rep.session._auto_leave(K, "test") is False
    assert LEAVE not in wire(rep)


def test_chat_refused_stop_and_auto_leave_refuse_during_a_game(monkeypatch, tmp_path, capsys):
    rep = make(monkeypatch, tmp_path)
    login(rep)
    become_host(rep)
    rep.inject(frame_text([70, K, 0, 1, 1], ["10m+5s", "me", "P2"]))
    rep.settle()
    start_game(rep, K, 0)
    before = list(rep.page.sent)
    rep.session._chat_refused_stop(K, "test")
    assert rep.page.sent == before and rep.session.auto_mode == "host"
    assert rep.session._leave_table(K, "test", stand=True) is False
    assert "not leaving table" in capsys.readouterr().out
    assert rep.page.sent == before


def test_wait_start_does_not_fire_when_a_long_game_finishes_auto(monkeypatch, tmp_path):
    rep = make(monkeypatch, tmp_path, wait_start=5.0)
    login(rep)
    sit_at_waiting_table(rep)
    after_guard(rep)
    start_game(rep, K, 1)
    rep.clock.advance(20)  # the game outlasts --wait-start
    rep.settle()
    assert leaves(rep, K) == []
    rep.inject(over_frame())
    rep.settle()
    rep.clock.advance(1)  # inside the wait for the .tkn: still no leave
    rep.settle()
    assert leaves(rep, K) == [] and rep.session.auto_games == 1
    rep.clock.advance(pb.AUTO_TKN_WAIT_S)
    rep.settle()
    rep.clock.advance(20)
    rep.settle()
    assert len(leaves(rep, K)) == 1  # exactly one leave, from --auto, after the game


def test_wait_start_does_not_leave_after_a_game_in_join_waiting(monkeypatch, tmp_path):
    rep = waiting_table(monkeypatch, tmp_path)
    after_guard(rep)
    start_game(rep, K, 1)
    rep.clock.advance(130)  # longer than wait_start=120
    rep.settle()
    rep.inject(over_frame())
    rep.settle()
    rep.clock.advance(300)
    rep.settle()
    assert leaves(rep, K) == []  # a rematch may follow: stay at the table
