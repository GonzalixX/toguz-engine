"""Tests for the pure data-loading functions of ``paper_figures``."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

import paper_figures as pf


def write_match(path: Path, elo: float, lo: float, hi: float, pairs: int = 300) -> None:
    path.write_text(json.dumps({"matches": [{"elo": elo, "elo_ci95": [lo, hi], "pairs": pairs}]}))


def test_load_match_and_err(tmp_path: Path) -> None:
    p = tmp_path / "m.json"
    write_match(p, 10.0, 4.0, 18.0)
    e = pf.load_match(p)
    assert (e.elo, e.lo, e.hi, e.pairs) == (10.0, 4.0, 18.0, 300)
    assert e.err == (6.0, 8.0)


def test_load_optional_missing(tmp_path: Path) -> None:
    assert pf.load_optional(tmp_path / "nope.json") is None


def test_curve_points_skips_missing(tmp_path: Path) -> None:
    write_match(tmp_path / "2026-10-10-paper-curve-fb311c-gen4-vs-fb38-new407-n1000.json", 50, 40, 60)
    write_match(tmp_path / "2026-10-10-paper-curve-v34-gen60-vs-fb38-new407-n1000.json", 70, 60, 80)
    assert list(pf.curve_points(tmp_path)) == [4]
    assert list(pf.earlier_champions(tmp_path)) == ["v34-gen60"]


def test_budget_points_prefers_existing(tmp_path: Path) -> None:
    write_match(tmp_path / "2026-10-09-3.6-fb36-res3-vs-fb311c-gen20-n1000.json", 98, 80, 118)
    write_match(tmp_path / "2026-10-09-3.6-fb36-res3-vs-fb311c-gen20-movetime100.json", -19, -37, -2)
    write_match(tmp_path / "2026-10-10-paper-time-fb36-res3-vs-fb311c-gen20-movetime300.json", -5, -20, 10)
    nodes, clock = pf.budget_points(tmp_path)
    assert nodes is not None and nodes.elo == 98
    assert sorted(clock) == [100, 300]


def test_first_move_values(tmp_path: Path) -> None:
    p = tmp_path / "d.jsonl"
    p.write_text('{"ply":0,"entries":[["65",1158],["19",-8069]]}\n{"ply":1,"entries":[["98",1]]}\n')
    assert pf.first_move_values(p) == {"65": 0.1158, "19": -0.8069}


def test_old_book_ranks(tmp_path: Path) -> None:
    p = tmp_path / "a.txt"
    p.write_text("== Root, new book\n    65 +0.116\n== Root, old book (x)\n    43 +20.82 stones\n"
                 "    21 +17.68 stones\n    19 -47.21 stones\n== Main line\n    12 +1.0\n")
    assert pf.old_book_ranks(p) == {"43": 1, "21": 2, "19": 3}


def test_human_ranks() -> None:
    r = pf.human_ranks()
    assert r["76"] == 1 and r["19"] == 9 and len(r) == 9


def test_repo_records_consistent() -> None:
    """The committed records the figures rely on still hold the verified values."""
    vals = pf.first_move_values()
    assert len(vals) == 9 and max(vals, key=vals.get) == "65"
    assert sorted(pf.old_book_ranks().values()) == list(range(1, 10))
    e = pf.ablation_value(next(a for a in pf.ABLATIONS if a.label.startswith("Result-valued")))
    if e is not None:
        assert e.elo == pytest.approx(22.0, abs=0.05)
