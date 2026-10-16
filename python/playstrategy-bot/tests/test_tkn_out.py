"""``tkn_out.game_to_tkn`` for the terminations that ``tk-core`` cannot see."""

from __future__ import annotations

import datetime as dt
import json
import subprocess
from pathlib import Path

import ps_moves as pm
from tkn_out import game_to_tkn, ps_adjudication

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
FIXED_DATE = dt.date(2026, 1, 1)


def blank_game(status: str, winner: str | None) -> str:
    pos, tkn = pm.replay([])
    return game_to_tkn(
        event="PlayStrategy g1",
        white="Alice",
        black="Bob",
        tkn_moves=tkn,
        final=pos,
        adjudication=ps_adjudication(status, winner),
        time_control="300+2",
        date=FIXED_DATE,
        headers={"Site": "https://playstrategy.org/g1"},
    )


def test_draw_is_a_half_point_agreed_draw():
    text = blank_game("draw", None)
    assert '[Result "1/2-1/2"]' in text
    assert '[Termination "agreed-draw"]' in text
    assert text.rstrip().endswith("1/2-1/2")


def test_stalemate_is_a_half_point_draw():
    text = blank_game("stalemate", None)
    assert '[Result "1/2-1/2"]' in text
    assert '[Termination "draw"]' in text


def test_resign_with_a_winner_is_a_full_point_and_resign_termination():
    text = blank_game("resign", "white")
    assert '[Result "1-0"]' in text
    assert '[Termination "resign"]' in text


def test_outoftime_maps_to_the_timeout_termination():
    text = blank_game("outoftime", "black")
    assert '[Result "0-1"]' in text
    assert '[Termination "timeout"]' in text


def test_aborted_is_a_star_with_no_termination():
    text = blank_game("aborted", None)
    assert '[Result "*"]' in text
    assert text.rstrip().endswith("*")
    assert "Termination" not in text


# --------------------------------------------------------------- real game


def test_real_game_matches_the_expected_tkn_byte_for_byte():
    fixture = json.loads((HERE / "data" / "PBykA9XB.json").read_text(encoding="utf-8-sig"))
    moves = fixture["moves"].split()
    pos, tkn = pm.replay(moves)
    players = fixture["players"]
    clock = fixture["clock"]
    created = fixture["createdAt"]
    date = dt.datetime.fromtimestamp(created / 1000, tz=dt.UTC).date()
    text = game_to_tkn(
        event=f"PlayStrategy {fixture['id']}",
        white=players["p1"]["name"],
        black=players["p2"]["name"],
        tkn_moves=tkn,
        final=pos,
        adjudication=ps_adjudication(
            fixture["status"], {"p1": "white", "p2": "black"}.get(fixture.get("winner") or "")
        ),
        time_control=f"{clock['initial']}+{clock['increment']}",
        date=date,
        headers={"Site": f"https://playstrategy.org/{fixture['id']}"},
    )
    expected = (HERE / "data" / "PBykA9XB.expected.tkn").read_text(encoding="utf-8")
    assert text == expected
    # A legal, terminal position: tk-core's own outcome decided Result/Score/
    # Termination here, not the PlayStrategy status.
    outcome = pos.is_terminal()
    assert outcome is not None


def test_expected_tkn_fixture_is_accepted_by_tk_tools(tmp_path):
    tools = REPO / "target" / "release" / "tk-tools.exe"
    if not tools.exists():
        import pytest

        pytest.skip(f"{tools} not built")
    fixture = HERE / "data" / "PBykA9XB.expected.tkn"
    res = subprocess.run([str(tools), "tkn", "check", "--quiet", str(fixture)], capture_output=True, text=True)
    assert res.returncode == 0, res.stdout + res.stderr
