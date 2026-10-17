"""Pure-logic tests: no network, no browser."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest

import playok_logic as pl
from tkrules import Position

K = 101
REPO = Path(__file__).resolve().parents[3]


def fr(i, s=None):
    d = {"i": i}
    if s is not None:
        d["s"] = s
    return pl.decode_frame(json.dumps(d))


def game_moves(n: int) -> list[str]:
    """First legal move each time: n canonical TKN moves."""
    pos, out = Position.initial(), []
    for _ in range(n):
        m = pos.legal_moves()[0]
        out.append(pos.move_to_notation(m))
        pos = pos.play(m)
    return out


def feed_game(tr: pl.GameTracker, moves: list[str], tc="10m+2s"):
    tr.on_frame(fr([73, K], [tc, "Me", "Opp"]))
    for ply, mv in enumerate(moves):
        seat = ply % 2
        tr.on_frame(fr([92, K, pl.server_index(seat, int(mv[0]))], [mv]))


def clocks(turn, k0=0, c0=600, k1=0, c1=600, mid=(8, 3, 0, 1, 1915, -1, 2, 1, 2)):
    return fr([90, K, 7, turn, *mid, k0, c0, k1, c1])


# ---- time control
@pytest.mark.parametrize(
    "text,want",
    [
        ("10m+2s", (600_000, 2000)),
        ("3m", (180_000, 0)),
        ("5m+3s", (300_000, 3000)),
        ("30s", (30_000, 0)),
        ("1h", (3_600_000, 0)),
        ("10+2", (600_000, 2000)),
        ("1m+30s", (60_000, 30_000)),
    ],
)
def test_time_control(text, want):
    assert pl.parse_time_control(text) == want


@pytest.mark.parametrize("bad", ["", "abc", "+2s", "0m"])
def test_time_control_bad(bad):
    with pytest.raises(pl.ProtocolError):
        pl.parse_time_control(bad)


# ---- notation
def test_strip_move():
    assert pl.strip_move("76(10)") == "76"
    assert pl.strip_move("99") == "99"
    assert pl.strip_move("22x") == "22x"
    assert pl.strip_move("36x(14)") == "36x"
    assert pl.kazan_annotation("94(36)") == 36
    assert pl.kazan_annotation("94") is None


def test_replay_canonicalises_and_accepts_annotation():
    moves = game_moves(12)
    noisy = [m + "(0)" if not m.endswith("x") else m for m in moves]
    _, canon = pl.replay(noisy)
    assert canon == moves


def test_replay_rejects_illegal():
    with pytest.raises(pl.ProtocolError):
        pl.replay(["15"])  # pit 1 of the opening lands on 9


def test_x_roundtrip():
    pos = Position.initial()
    for _ in range(300):
        legal = pos.legal_moves()
        for m in legal:
            text = pos.move_to_notation(m)
            if text.endswith("x"):
                assert pos.parse_move(text) == m
                assert pos.parse_move(text[:-1]) == m  # tolerated (mandatory tuzdik)
                return
        pos = pos.play(legal[-1])
        if pos.is_terminal():
            break
    pytest.skip("no tuzdik move found in the probe game")


# ---- frames
def test_decode_sample_frames():
    f = fr([73, K], ["10m+2s", "Me", "Opp"])
    assert (f.op, f.table, f.s) == (73, K, ["10m+2s", "Me", "Opp"])
    assert pl.decode_frame("not json") is None
    assert pl.decode_frame('{"i":[1]}').op == 1
    assert pl.decode_frame('{"x":1}') is None


def test_decode_clocks_samples():
    c = pl.decode_clocks(fr([90, 101, 7, 0, 8, 3, 0, 1, 1915, -1, 2, 1, 2, 18, 383, 32, 308]))
    assert (c.turn, c.kazan, c.seconds) == (0, (18, 32), (383, 308))
    c = pl.decode_clocks(fr([90, 101, 7, 1, 8, 3, 0, 1, 1542, -1, 2, 1, 2, 18, 375, 32, 308]))
    assert (c.turn, c.seconds) == (1, (375, 308))
    c = pl.decode_clocks(fr([90, 101, 7, 0, 5, 0b101, 0, 1, 2, 18, 100, 32, 90]))
    assert c.mask == 0b101


def test_encode_move_frame():
    assert json.loads(pl.encode_move_frame(101, 3, 57)) == {"i": [92, 101, 1, 3, 57]}
    assert json.loads(pl.encode_move_frame(101, 3, -4))["i"][4] == 0


def test_server_index():
    assert pl.server_index(0, 4) == 3
    assert pl.server_index(1, 5) == 14
    assert pl.server_index(1, 9) == 18


# ---- turn / seat logic
def test_seat_detection_and_turns():
    tr = pl.GameTracker("me")  # case-insensitive
    tr.on_frame(fr([73, K], ["10m+2s", "Me", "Opp"]))
    tr.on_frame(clocks(0))
    assert (tr.table, tr.seat) == (K, 0)
    req = tr.next_request()
    assert req and req.ply == 0 and req.moves == ()
    assert req.wtime_ms == 600_000 - 800 and req.btime_ms == 600_000 and req.winc_ms == 2000
    assert tr.next_request() is None  # once per ply


def test_black_seat_waits_then_plays():
    tr = pl.GameTracker("Opp")
    tr.on_frame(fr([73, K], ["10m+2s", "Me", "Opp"]))
    assert tr.seat == 1 and tr.next_request() is None
    mv = game_moves(1)[0]
    tr.on_frame(fr([92, K, pl.server_index(0, int(mv[0]))], [mv + "(0)"]))
    tr.on_frame(clocks(1, c0=602, c1=600))
    req = tr.next_request()
    assert req and req.ply == 1 and req.btime_ms == 600_000 - 800 and req.wtime_ms == 602_000


def test_history_sets_moves_and_checks_indices():
    tr = pl.GameTracker("Me")
    tr.on_frame(fr([73, K], ["10m+2s", "Me", "Opp"]))
    moves = game_moves(3)
    idx = [pl.server_index(p % 2, int(m[0])) for p, m in enumerate(moves)]
    tr.on_frame(fr([91, K, *idx], moves))
    assert tr.state.moves == moves and tr.halted is None
    assert tr.next_request() is None  # ply 3 is seat 1's turn


def test_turn_mismatch_halts():
    tr = pl.GameTracker("Me")
    feed_game(tr, game_moves(2))
    tr.on_frame(clocks(1))  # parity says seat 0
    assert tr.next_request() is None and "turn mismatch" in tr.halted


def test_wrong_index_halts():
    tr = pl.GameTracker("Me")
    tr.on_frame(fr([73, K], ["3m", "Me", "Opp"]))
    mv = game_moves(1)[0]
    tr.on_frame(fr([92, K, 8], [mv]))
    assert tr.halted


def test_illegal_server_move_halts():
    tr = pl.GameTracker("Me")
    tr.on_frame(fr([73, K], ["3m", "Me", "Opp"]))
    tr.on_frame(fr([92, K, 0], ["15"]))
    assert tr.halted and tr.next_request() is None


def test_spectate_tracks_without_seat():
    tr = pl.GameTracker("Me", spectate=K)
    tr.on_frame(fr([73, K], ["10m+2s", "A", "B"]))
    tr.on_frame(clocks(0))
    assert tr.seat is None and tr.next_request() is None
    assert tr.would_play() is not None and tr.would_play() is None


# ---- move conversion, mask, send guard
def test_engine_move_to_hole():
    assert pl.engine_move_to_hole("76") == 6
    assert pl.engine_move_to_hole("36x") == 2
    with pytest.raises(pl.ProtocolError):
        pl.engine_move_to_hole("07")


def test_mask_check():
    assert pl.check_against_mask(2, None)
    assert pl.check_against_mask(2, pl.legal_mask([2, 5]))
    assert not pl.check_against_mask(3, pl.legal_mask([2, 5]))


def test_approve_send_and_duplicate_guard():
    tr = pl.GameTracker("Me")
    tr.on_frame(fr([73, K], ["10m+2s", "Me", "Opp"]))
    tr.on_frame(clocks(0))
    req = tr.next_request()
    assert tr.approve_send(req, "76") == 6
    assert tr.approve_send(req, "76") is None  # duplicate
    assert tr.halted is None


def test_approve_send_rejects_illegal_and_mask_violation():
    tr = pl.GameTracker("Me")
    tr.on_frame(fr([73, K], ["10m+2s", "Me", "Opp"]))
    tr.on_frame(clocks(0))
    req = tr.next_request()
    assert tr.approve_send(req, "75") is None and tr.halted  # wrong destination

    tr = pl.GameTracker("Me")
    tr.on_frame(fr([73, K], ["10m+2s", "Me", "Opp"]))
    tr.on_frame(fr([90, K, 7, 0, 5, 1, 0, 1, 2, 0, 600, 0, 600]))
    req = tr.next_request()
    assert req.mask == 1
    assert tr.approve_send(req, "76") is None and "mask" in tr.halted


def test_stale_move_dropped():
    tr = pl.GameTracker("Me")
    tr.on_frame(fr([73, K], ["10m+2s", "Me", "Opp"]))
    tr.on_frame(clocks(0))
    req = tr.next_request()
    tr.on_frame(fr([92, K, 6], ["76"]))
    assert tr.approve_send(req, "76") is None


# ---- result hints and TKN
def test_result_hint_from_chat():
    tr = pl.GameTracker("Me")
    tr.on_frame(fr([73, K], ["10m+2s", "Me", "Opp"]))
    tr.on_frame(clocks(0))
    tr.on_frame(fr([81, K], ["Opp wins on time"]))
    assert tr.result_hint is None  # not finished yet: chat during play is no result
    tr.on_frame(fr([92, K, 6], ["76"]))
    tr.on_frame(over_90())
    tr.on_frame(fr([81, K], ["Opp wins on time"]))
    assert tr.result_hint == "0-1"


def tkn_for(moves, hint=None, game_id=None, ended=False, white_seat=0, nicks=("Me", "Opp"), tc="10m+2s"):
    st = pl.TableState(time_control=tc, nicks=nicks, moves=list(moves), white_seat=white_seat,
                       game_id=game_id, finished=ended)
    return pl.render_tkn(K, st, hint)


def test_tkn_unfinished_is_star():
    text = tkn_for(game_moves(4))
    assert '[Event "PlayOK 101"]' in text and '[Result "*"]' in text
    assert "1. " in text and "2. " in text and text.rstrip().endswith("*")


def test_tkn_hint_is_adjudication():
    text = tkn_for(game_moves(4), "1-0")
    assert '[Result "1-0"]' in text and '[Termination "playok"]' in text


def _tk_tools() -> Path | None:
    for name in ("tk-tools.exe", "tk-tools"):
        p = REPO / "target" / "release" / name
        if p.exists():
            return p
    return None


@pytest.mark.skipif(_tk_tools() is None, reason="tk-tools not built")
def test_tkn_checked_by_tk_tools(tmp_path):
    path = tmp_path / "g.tkn"
    path.write_text(tkn_for(game_moves(20), "1-0"), encoding="utf-8")
    r = subprocess.run([str(_tk_tools()), "tkn", "check", str(path)], capture_output=True, text=True)
    assert r.returncode == 0, r.stderr


def test_live_sample_indices():
    """Indices of the live 2026-10-16 sequence (table 101): seat, notation, i[2]."""
    for seat, note, idx in [(0, "49", 3), (1, "56", 14), (0, "68", 5), (1, "94(36)", 18), (0, "31(22)", 2)]:
        assert pl.server_index(seat, int(pl.strip_move(note)[0])) == idx


# ---- colours alternate between games (live table 106, 2026-10-16)
REAL_91_S = ["-", "43(10)", "98", "99(12)", "44X", "12(24)"]
REAL_91_I = [-1, 13, 8, 18, 3, 10]


def real_91():
    return fr([91, 106, *REAL_91_I], REAL_91_S)


def test_tuzdik_X_is_normalised():
    assert pl.strip_move("44X") == "44x"
    assert pl.strip_move("91X(5)") == "91x"
    _, canon = pl.replay(["43(10)", "98", "99(12)", "44X", "12(24)"])
    assert canon == ["43", "98", "99", "44x", "12"]


def test_seat_of_ply():
    assert [pl.seat_of_ply(p, 0) for p in range(3)] == [0, 1, 0]
    assert [pl.seat_of_ply(p, 1) for p in range(3)] == [1, 0, 1]


def test_91_with_placeholder_means_seat1_is_white():
    tr = pl.GameTracker("Opp")
    tr.on_frame(fr([73, 106], ["10m+2s", "Me", "Opp"]))
    tr.on_frame(real_91())
    st = tr.state
    assert st.white_seat == 1 and tr.halted is None
    assert st.moves == ["43", "98", "99", "44x", "12"]
    # 5 moves played: ply 5 belongs to white_seat ^ 1 = seat 0
    assert tr.next_request() is None  # we are seat 1
    tr2 = pl.GameTracker("Me")
    tr2.on_frame(fr([73, 106], ["10m+2s", "Me", "Opp"]))
    tr2.on_frame(real_91())
    assert tr2.next_request().ply == 5


def test_92_after_placeholder_history_checks_index_with_white_seat():
    tr = pl.GameTracker("Me")
    tr.on_frame(fr([73, 106], ["10m+2s", "Me", "Opp"]))
    tr.on_frame(real_91())
    pos, _ = pl.replay(tr.state.moves)
    mv = pos.move_to_notation(pos.legal_moves()[0])
    tr.on_frame(fr([92, 106, pl.server_index(0, int(mv[0]))], [mv]))  # seat 0 moves at ply 5
    assert tr.halted is None
    tr.on_frame(fr([92, 106, 0], ["11"]))
    assert tr.halted  # wrong index (and illegal) for seat 1


def test_white_seat_from_90_on_fresh_game_and_unknown_blocks():
    tr = pl.GameTracker("Opp")
    tr.on_frame(fr([73, K], ["10m+2s", "Me", "Opp"]))
    assert tr.next_request() is None  # colours unknown
    tr.on_frame(clocks(1))
    assert tr.state.white_seat == 1
    req = tr.next_request()
    assert req and req.ply == 0
    # seat clocks mapped to colours: white = seat 1
    tr = pl.GameTracker("Opp")
    tr.on_frame(fr([73, K], ["10m+2s", "Me", "Opp"]))
    tr.on_frame(clocks(1, c0=500, c1=600))
    req = tr.next_request()
    assert req.wtime_ms == 600_000 - 800 and req.btime_ms == 500_000


def test_first_move_infers_white_seat_from_index():
    tr = pl.GameTracker("Me")
    tr.on_frame(fr([73, K], ["10m+2s", "Me", "Opp"]))
    tr.on_frame(fr([92, K, 14], ["56"]))  # impossible as a first move; seat 1 index
    assert tr.state.white_seat == 1


def test_result_hint_maps_seat_to_colour():
    tr = pl.GameTracker("Me")
    tr.on_frame(fr([73, 106], ["10m+2s", "Me", "Opp"]))
    tr.on_frame(real_91())
    tr.on_frame(fr([90, 106, 7, -1, 8, 3, 0, 1, 1, -1, 2, 1, 2, 0, 600, 0, 600]))
    tr.on_frame(fr([81, 106], ["Me wins"]))
    assert tr.result_hint == "0-1"  # Me is seat 0 = Black this game


def test_rematch_resets_and_writes_first():
    tr = pl.GameTracker("Me")
    written = []
    tr.on_reset = lambda: written.append(list(tr.state.moves))
    tr.on_frame(fr([73, 106], ["10m+2s", "Me", "Opp"]))
    tr.on_frame(real_91())
    assert tr.requested_ply == -1
    tr.next_request()
    assert tr.requested_ply == 5
    tr.on_frame(fr([90, 106, 7, -1, 8, 3, 0, 1, 1, -1, 2, 1, 2, 0, 600, 0, 600]))
    tr.on_frame(fr([81, 106], ["Opp wins"]))
    events = tr.on_frame(fr([91, 106], []))  # new game, no moves yet
    assert written == [["43", "98", "99", "44x", "12"]]
    assert any("rematch" in e for e in events)
    st = tr.state
    assert st.moves == [] and tr.result_hint is None and tr.sent_ply == -1
    tr.on_frame(fr([90, 106, 7, 0, 8, 3, 0, 1, 1, -1, 2, 1, 2, 0, 600, 0, 600]))
    assert st.white_seat == 0


def test_tkn_nicks_follow_white_seat():
    text = tkn_for(["43", "98"], white_seat=1)
    assert '[White "Opp"]' in text and '[Black "Me"]' in text


# ---- game end (90 with no side to move), game id, header
OVER_90 = [90, 106, 4, -1, 0, 3, 2, 2, 1, 2, 84, 34, 78, 32]


def over_90(table=K, kazans=(84, 78)):
    return fr([90, table, 4, -1, 0, 3, 2, 2, 1, 2, kazans[0], 34, kazans[1], 32])


def test_90_with_no_side_to_move_ends_the_game():
    tr = pl.GameTracker("Me")
    tr.on_frame(fr([73, K], ["10m+2s", "Me", "Opp"]))
    tr.on_frame(clocks(0))
    assert tr.next_request() is not None
    tr.on_frame(fr([92, K, 6], ["76"]))
    events = tr.on_frame(over_90())
    assert tr.state.finished and tr.state.final_kazans == (84, 78)
    assert any("game over" in e for e in events)
    assert tr.halted is None
    assert tr.next_request() is None and tr.would_play() is None  # not even for ply 2


def test_game_id_stored_and_reset_on_rematch():
    tr = pl.GameTracker("Me")
    tr.on_frame(fr([73, K], ["10m+2s", "Me", "Opp"]))
    tr.on_frame(clocks(0))
    tr.on_frame(fr([95, K], ["tg0000001"]))  # on entering a table: the previous game's id
    assert tr.state.game_id is None
    tr.on_frame(fr([92, K, 6], ["76"]))
    tr.on_frame(over_90())
    tr.on_frame(fr([95, K], ["tg0000002"]))
    assert tr.state.game_id == "tg0000002"
    tr.on_frame(fr([91, K, 6], ["76"]))
    tr.on_frame(fr([91, K], []))
    assert tr.state.game_id is None


def test_final_kazans_checked_against_terminal_replay():
    # A fake terminal position is hard to reach; check the mismatch alert path
    # through the tracker with a patched terminal outcome.
    tr = pl.GameTracker("Me")
    tr.on_frame(fr([73, K], ["10m+2s", "Me", "Opp"]))
    tr.on_frame(clocks(0))
    tr.on_frame(fr([92, K, 6], ["76"]))

    class Out:
        score = (84, 78)

    class Pos:
        def is_terminal(self):
            return Out()

    orig = pl.replay
    pl.replay = lambda moves: (Pos(), moves)
    try:
        tr.on_frame(over_90(kazans=(84, 78)))
        assert not tr.alerts
        tr.on_frame(over_90(kazans=(80, 82)))
        assert any("final kazans" in a for a in tr.alerts)
    finally:
        pl.replay = orig


def test_tkn_game_id_playok_termination_and_header_order():
    text = tkn_for(game_moves(4), game_id="tg0000002", ended=True, tc="2m+1s")
    assert '[PlayOKGame "tg0000002"]' in text
    assert '[Result "*"]' in text and '[Termination "playok"]' in text
    keys = [ln[1:].split(" ")[0] for ln in text.splitlines() if ln.startswith("[")]
    assert keys == ["Event", "White", "Black", "Ruleset", "Result", "Date", "Termination",
                    "TimeControl", "PlayOKGame", "Site"]
    text = tkn_for(game_moves(4), hint="0-1", ended=True)
    assert '[Result "0-1"]' in text and "PlayOKGame" not in text
    assert "Termination" not in tkn_for(game_moves(4))


@pytest.mark.skipif(_tk_tools() is None, reason="tk-tools not built")
def test_tkn_with_game_id_checked_by_tk_tools(tmp_path):
    path = tmp_path / "g.tkn"
    path.write_text(tkn_for(game_moves(20), game_id="tg0000002", ended=True), encoding="utf-8")
    r = subprocess.run([str(_tk_tools()), "tkn", "check", str(path)], capture_output=True, text=True)
    assert r.returncode == 0, r.stderr


# ---- reviewer fixes
def seated(nick="Me", tc="10m+2s"):
    tr = pl.GameTracker(nick)
    tr.on_frame(fr([73, K], [tc, "Me", "Opp"]))
    return tr


def test_chat_draw_offer_does_not_wipe_a_game():
    tr = seated()
    tr.on_frame(clocks(0))
    moves = game_moves(2)
    for ply, mv in enumerate(moves):
        tr.on_frame(fr([92, K, pl.server_index(ply % 2, int(mv[0]))], [mv]))
    tr.on_frame(fr([81, K], ["draw?"]))
    tr.on_frame(fr([81, K], ["Opp offers a draw"]))
    assert tr.result_hint is None
    events = tr.on_frame(clocks(0, k0=0, k1=0))  # our seat to move, kazans 0:0
    assert tr.state.moves == moves and not any("fresh game" in e for e in events)
    req = tr.next_request()
    assert req is not None and req.ply == 2


def test_90_reset_needs_finished_or_terminal():
    tr = seated()
    tr.on_frame(clocks(0))
    tr.on_frame(fr([92, K, 6], ["76"]))
    tr.on_frame(over_90())
    events = tr.on_frame(clocks(0, k0=0, k1=0))
    assert any("fresh game" in e for e in events) and tr.state.moves == []


def test_time_control_parsed_once_and_bad_one_never_raises_later():
    tr = pl.GameTracker("Me")
    tr.on_frame(fr([73, K], ["10m+2s", "Me", "Opp"]))
    assert tr.state.tc == (600_000, 2000)
    tr.on_frame(fr([73, K], ["garbage", "Me", "Opp"]))
    assert tr.alerts and tr.state.tc[1] == 0
    tr.on_frame(clocks(0))
    assert tr.next_request().winc_ms == 0  # no exception at move time


def test_approve_send_requires_same_moves_our_seat_and_not_finished():
    tr = seated()
    tr.on_frame(clocks(0))
    req = tr.next_request()
    # same length, different content
    bad = pl.MoveRequest(**{**req.__dict__, "moves": ("19",), "ply": 0})
    assert tr.approve_send(bad, "76") is None
    # not our seat's turn: pretend we are seat 1
    tr.seat = 1
    assert tr.approve_send(req, "76") is None
    tr.seat = 0
    tr.on_frame(over_90())
    assert tr.approve_send(req, "76") is None


def test_second_73_switches_table_and_clears_guards():
    tr = seated()
    tr.on_frame(clocks(0))
    assert tr.next_request() is not None
    assert tr.requested_ply == 0
    resets = []
    tr.on_reset = lambda: resets.append(tr.table)
    tr.on_frame(fr([73, 202], ["3m", "Opp", "Me"]))
    assert tr.table == 202 and tr.seat == 1 and resets == [K]
    assert tr.requested_ply == -1 and tr.sent_ply == -1


def test_seat_recomputed_on_70_for_same_table():
    tr = seated()
    assert tr.seat == 0
    tr.on_frame(fr([70, K], ["10m+2s", "Opp", "Me"]))
    assert tr.table == K and tr.seat == 1


def test_clock_margin_is_latency_plus_half_a_second():
    tr = pl.GameTracker("Me", latency_ms=300)
    tr.on_frame(fr([73, K], ["10m+2s", "Me", "Opp"]))
    tr.on_frame(clocks(0))
    assert tr.next_request().wtime_ms == 600_000 - 800


def test_request_carries_the_arrival_time_of_the_frame_that_began_the_ply():
    tr = pl.GameTracker("Me")
    tr.on_frame(fr([73, K], ["10m+2s", "Me", "Opp"]), now=100.0)
    tr.on_frame(clocks(0), now=101.0)
    assert tr.next_request().turn_started == 101.0
    tr = pl.GameTracker("Me")
    tr.on_frame(fr([73, K], ["10m+2s", "Me", "Opp"]), now=100.0)
    tr.on_frame(clocks(0), now=101.0)
    m = game_moves(2)
    tr.on_frame(fr([92, K, pl.server_index(0, int(m[0][0]))], [m[0]]), now=150.0)
    tr.on_frame(fr([92, K, pl.server_index(1, int(m[1][0]))], [m[1]]), now=160.0)
    req = tr.next_request()
    assert req is not None and req.turn_started == 160.0


def test_70_switches_table_only_when_no_game_is_in_progress():
    # Live 2026-10-16: after `[83, K, seat]` the only confirmation of our seat was a 70.
    tr = seated()
    tr.on_frame(clocks(0))
    tr.on_frame(fr([92, K, 6], ["76"]))
    tr.on_frame(fr([70, 202], ["3m", "Opp", "Me"]))
    assert tr.table == K and tr.seat == 0
    tr.on_frame(over_90())
    tr.on_frame(fr([70, 202], ["3m", "Opp", "Me"]))
    assert tr.table == 202 and tr.seat == 1


def test_73_switch_refused_while_current_game_is_live_then_allowed_when_finished():
    tr = seated()
    tr.on_frame(clocks(0))
    tr.on_frame(fr([92, K, 6], ["76"]))
    tr.on_frame(fr([73, 202], ["3m", "Opp", "Me"]))
    assert tr.table == K and any("refusing to switch" in a for a in tr.alerts)
    tr.on_frame(over_90())
    tr.on_frame(fr([73, 202], ["3m", "Opp", "Me"]))
    assert tr.table == 202 and tr.seat == 1


def test_nick_is_read_from_the_login_frame_and_empty_tc_is_ignored():
    tr = pl.GameTracker("")
    tr.on_frame(pl.decode_frame('{"i":[18,1,1],"s":["me_guest","en","+1","tg"]}'))
    assert tr.nick == "me_guest"
    tr.on_frame(pl.decode_frame('{"i":[70,103,0,0,0],"s":["","",""]}'))
    assert tr.alerts == []
    tr.on_frame(pl.decode_frame('{"i":[73,104,0,1,1],"s":["5m+2s","P_opp","me_guest"]}'))
    assert tr.table == 104 and tr.seat == 1


def test_live_game_start_sequence_table_102():
    # Frames of the first live game (2026-10-16): pre-game 90s with no side to move,
    # then the start (90 with side 0, no moves), White's move, our turn with a mask.
    tr = pl.GameTracker("me_guest")
    for text in (
        '{"i":[73,102,0,1,1],"s":["5m+5s","P1","me_guest"]}',
        '{"i":[90,102,4,-1,8,3,1,2,1,2,0,0,0,0]}',
        '{"i":[90,102,7,-1,8,3,1,1,50,-3,2,1,2,0,0,0,0]}',
        '{"i":[91,102]}',
        '{"i":[90,102,7,0,8,3,1,1,1500,-1,2,1,2,0,300,0,300]}',
        '{"i":[92,102,3],"s":["43(10)"]}',
        '{"i":[90,102,9,1,8,3,0,1,1500,-1,5,507,2,1,2,10,305,0,300]}',
    ):
        tr.on_frame(pl.decode_frame(text))
    assert tr.table == 102 and tr.seat == 1
    st = tr.state
    assert not st.finished and st.white_seat == 0 and st.moves == ["43"]
    req = tr.next_request()
    assert req is not None and req.ply == 1


def test_server_resign_and_timeout_notices_give_the_result_before_the_closing_90():
    # Live 2026-10-17: "+ player #2 resigns" came before the closing 90 and was ignored.
    for text, white_seat, expected in (
        ("+ player #2 resigns", 0, "1-0"),
        ("+ player #2 resigns", 1, "0-1"),
        ("+ #2 exceeded time for game", 0, "1-0"),
        ("+ player #1 resigns", 0, "0-1"),
    ):
        tr = pl.GameTracker("me")
        tr.on_frame(pl.decode_frame('{"i":[73,102,0,1,1],"s":["5m+5s","me","P1"]}'))
        st = tr.state
        st.white_seat = white_seat
        st.started = True
        tr.on_frame(pl.decode_frame(json.dumps({"i": [81, 102], "s": [text]})))
        assert tr.result_hint == expected, (text, white_seat, tr.result_hint)
