"""Replays of real recorded PlayOK frames (anonymised fixtures) through ``Session``."""

import json
import subprocess
from pathlib import Path

import pytest

import playok_logic as pl
from tkn_out import RESULT
from replay_harness import Replay, frame_text, load_fixture

REPO = Path(__file__).resolve().parents[3]
TK_TOOLS = [REPO / "target" / "release" / n for n in ("tk-tools.exe", "tk-tools")]

GRACE = 0.375  # fake seconds: longer than the tracker waits for the 90 after a move


def tk_tools_check(path: Path) -> None:
    """Runs ``tk-tools tkn check`` on ``path`` when the binary exists."""
    exe = next((p for p in TK_TOOLS if p.exists()), None)
    if exe is None:
        return
    r = subprocess.run([str(exe), "tkn", "check", str(path)], capture_output=True, text=True)
    assert r.returncode == 0, r.stdout + r.stderr


def parse_rows(name: str):
    return [(t, d, pl.decode_frame(f), f) for t, d, f in load_fixture(name) if d == "in"]


def expected_clock_ms(rep: Replay, latest90: pl.Clocks, white_seat: int, ply: int, started_at: float) -> tuple[int, int]:
    """(wtime, btime) the engine must get: the seat clocks of the latest 90 mapped by
    colour, minus the margin (latency + 500) and the turn time already used, on the mover."""
    secs = latest90.seconds
    times = [secs[white_seat] * 1000, secs[1 - white_seat] * 1000]
    elapsed = int((started_at - rep.last_move_frame_at) * 1000)
    times[ply % 2] = max(1, times[ply % 2] - (rep.latency_ms + 500) - elapsed)
    return times[0], times[1]


# ------------------------------------------------------------- the 178-ply game


def build_178(my_seat: int):
    """Stream of the recorded 178-ply game with ``me`` in seat ``my_seat``.

    Returns (frames, history_len): frames = (text, op, ints) in order, the spectator's
    own traffic dropped and the nicks rewritten so that ``me`` holds ``my_seat``."""
    frames = []
    hist_len = None
    for _t, _d, fr, text in parse_rows("spectate-178.jsonl"):
        if fr.op == 18:
            frames.append((text, 18, fr.i))
            continue
        if fr.op not in (70, 73, 90, 91, 92, 95):
            continue
        if fr.op in (70, 73):
            strs = [{"P1": "me" if my_seat == 0 else "P2", "P2": "me" if my_seat == 1 else "P1"}.get(x, x) for x in fr.s]
            text = frame_text(fr.i, strs)
        if fr.op == 91:
            hist_len = len([m for m in fr.s if m != "-"])
        frames.append((text, fr.op, fr.i))
    return frames, hist_len


def game_outcome_178():
    moves = []
    for _t, _d, fr, _text in parse_rows("spectate-178.jsonl"):
        if fr.op == 91:
            moves = [pl.strip_move(m) for m in fr.s if m != "-"]
        elif fr.op == 92:
            moves.append(pl.strip_move(fr.s[0]))
    pos, _ = pl.replay(moves)
    return moves, pos.is_terminal()


def test_fixture_game_is_terminal_with_the_servers_final_kazans():
    moves, outcome = game_outcome_178()
    assert len(moves) == 178 and outcome is not None
    final = [fr for _t, _d, fr, _x in parse_rows("spectate-178.jsonl") if fr.op == 90 and fr.i[3] == -1][0]
    # seat 1 is White; the closing 90 lists the kazans by seat
    assert tuple(outcome.score[::-1]) == (final.i[-4], final.i[-2])


@pytest.mark.parametrize("my_seat", [0, 1])
def test_seat_substitution_replay_of_the_178_ply_game(my_seat, monkeypatch, tmp_path, capsys):
    moves, outcome = game_outcome_178()
    frames, hist_len = build_178(my_seat)
    white_seat = 1  # the 91 opens with "-": seat 1 holds White
    mine = {p for p in range(len(moves)) if pl.seat_of_ply(p, white_seat) == my_seat}
    rep = Replay(monkeypatch, tmp_path, script={p: moves[p] for p in mine})
    tr = rep.tracker
    sends = 0
    ply = 0  # plies on the board, as the tracker sees them
    handled: set[int] = set()
    latest90: list[pl.Clocks] = []

    def my_move(p: int, grace: bool) -> None:
        """The bot must send exactly our move for ply ``p``, once."""
        nonlocal sends
        handled.add(p)
        if grace:
            # The recorded 90 came before the 91: the tracker holds off a moment for a fresher one.
            rep.settle()
            assert len(rep.page.sent_ints(92)) == sends, "request made while waiting for the 90"
            rep.clock.advance(GRACE)
        assert rep.settle(lambda: len(rep.page.sent_ints(92)) == sends + 1), f"no move sent for ply {p}"
        sends += 1
        started = rep.engine.at[-1]
        elapsed = started - rep.last_move_frame_at
        hole = int(moves[p][0]) - 1
        assert rep.page.sent[-1] == frame_text([92, 106, 1, hole, int(elapsed * 10)]), p
        w, b = expected_clock_ms(rep, latest90[-1], white_seat, p, started)
        assert (rep.engine.kw[-1]["wtime_ms"], rep.engine.kw[-1]["btime_ms"]) == (w, b), p
        assert rep.engine.calls[-1] == tuple(moves[:p])
        rep.settle()
        assert len(rep.page.sent_ints(92)) == sends, f"duplicate send for ply {p}"

    for text, op, ints in frames:
        if op == 92:
            if ply in mine:
                if ply not in handled:
                    my_move(ply, grace=False)
            else:
                rep.settle()
                assert len(rep.page.sent_ints(92)) == sends, "sent on the opponent's turn"
            ply += 1
        rep.inject(text)
        if op == 90:
            latest90.append(pl.decode_clocks(pl.decode_frame(text)))
        if op == 91:
            ply = hist_len
            rep.settle()
            if ply in mine:
                my_move(ply, grace=True)
        elif op != 92:
            rep.settle()
    rep.settle()

    out = capsys.readouterr().out
    assert "ALERT" not in out and not tr.alerts and tr.halted is None, (out, tr.alerts)
    assert sends == len([p for p in mine if p >= hist_len])
    assert all(json.loads(t)["i"][0] == 92 for t in rep.page.sent)  # only moves were sent
    st = tr.state
    assert st.finished and list(st.moves) == moves
    tkns = sorted(tmp_path.glob("playok-106-*.tkn"))
    assert len(tkns) == 1
    text = tkns[0].read_text(encoding="utf-8")
    assert '[PlayOKGame "tg0000002"]' in text
    assert f'[Result "{RESULT[outcome.winner]}"]' in text
    assert f'[Score "{outcome.score[0]}:{outcome.score[1]}"]' in text
    tk_tools_check(tkns[0])


# ------------------------------------------------------- the live start at table 102


def live_rows():
    return parse_rows("live-102.jsonl")


@pytest.mark.parametrize("split", [False, True], ids=["92+90 together", "92 then 90 later"])
def test_live_start_first_move_right_after_the_opponents_43(split, monkeypatch, tmp_path, capsys):
    rows = live_rows()
    K = 102
    first = next(n for n, (_t, _d, fr, _x) in enumerate(rows) if fr.op == 92)
    opp_92, opp_90 = rows[first][2], rows[first + 1][2]
    assert opp_90.op == 90 and opp_90.i[3] == 1  # our turn (we sit in seat 1)
    mask = pl.decode_clocks(opp_90).mask
    assert mask == 507
    pos, _ = pl.replay(["43"])
    ours = next(pos.move_to_notation(m) for m in pos.legal_moves() if mask >> (int(pos.move_to_notation(m)[0]) - 1) & 1)
    rep = Replay(monkeypatch, tmp_path, script={1: ours}, think_s=1.25)
    for _t, _d, fr, text in rows[:first]:
        rep.inject(text)
        rep.settle()
    tr = rep.tracker
    assert tr.nick == "me" and tr.table == K and tr.seat == 1
    assert rep.page.sent == [] and rep.engine.calls == []  # the opponent (White) is to move
    rep.inject(rows[first][3])
    if split:
        rep.settle()
        assert rep.page.sent == [], "moved on the clocks of before the opponent's move"
        rep.clock.advance(0.0625)
        rep.settle()
        assert rep.page.sent == []
        rep.inject(rows[first + 1][3])
    else:
        rep.inject(rows[first + 1][3])
    assert rep.settle(lambda: rep.page.sent)
    rep.settle()
    # 5m+5s: the 90 says seat 0 (White) 305 s, seat 1 (us, Black) 300 s; margin = 300 + 500 ms
    started = rep.engine.at[0]
    waited = int((started - rep.last_move_frame_at) * 1000)
    kw = rep.engine.kw[0]
    assert (kw["wtime_ms"], kw["btime_ms"]) == (305_000, 300_000 - 800 - waited)
    assert (kw["winc_ms"], kw["binc_ms"]) == (5000, 5000)
    ds = int((rep.clock.now - rep.last_move_frame_at) * 10)  # the search took 1.25 s
    assert rep.page.sent == [frame_text([92, K, 1, int(ours[0]) - 1, ds])]
    assert ds >= 12
    # the rest of the log: our clock runs out, PlayOK closes the game; nothing more is sent
    for _t, _d, fr, text in rows[first + 2:]:
        rep.inject(text)
        rep.settle()
    assert len(rep.page.sent) == 1
    out = capsys.readouterr().out
    assert "ALERT" not in out and not tr.alerts and tr.halted is None, (out, tr.alerts)
    st = tr.state
    assert st.finished and st.moves == ["43"] and st.game_id == "tg0000003"
    (tkn,) = sorted(tmp_path.glob("playok-102-*.tkn"))
    text = tkn.read_text(encoding="utf-8")
    assert '[PlayOKGame "tg0000003"]' in text and '[Termination "playok"]' in text
    tk_tools_check(tkn)
