"""Tests for `joint_rating.py` (roadmap 1.11)."""

from __future__ import annotations

import json
import math
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from joint_rating import (  # noqa: E402
    DirectedObservation,
    connected_components,
    fit_ratings,
    load_observations,
    shorten_agent_name,
)


def elo_prob(r_i: float, r_j: float) -> float:
    """Reference Elo win probability for `i` over `j`."""
    return 1.0 / (1.0 + 10 ** ((r_j - r_i) / 400.0))


# --- shorten_agent_name -----------------------------------------------------


def test_shorten_agent_name_strips_net_path_and_extension():
    assert shorten_agent_name("az:net=data/nets/kazakh/v34-gen60.safetensors") == "v34-gen60"


def test_shorten_agent_name_keeps_non_net_params():
    name = shorten_agent_name("az:net=data/nets/kazakh/v34-gen60.safetensors,tb=data/tb/kazakh")
    assert name == "v34-gen60,tb=kazakh"


def test_shorten_agent_name_same_net_with_and_without_tb_differ():
    plain = shorten_agent_name("az:net=data/nets/kazakh/v34-gen60.safetensors")
    with_tb = shorten_agent_name("az:net=data/nets/kazakh/v34-gen60.safetensors,tb=data/tb/kazakh")
    assert plain != with_tb


def test_shorten_agent_name_passthrough_without_colon():
    assert shorten_agent_name("random") == "random"


# --- fit_ratings: recovering known ratings ----------------------------------


def _synthetic_observation(a: str, b: str, r_a: float, r_b: float, n: float) -> DirectedObservation:
    """Builds an observation whose score exactly matches the BT model at (r_a, r_b)."""
    p = elo_prob(r_a, r_b)
    return DirectedObservation(a=a, b=b, score=n * p, games=n)


def test_fit_ratings_recovers_a_chain():
    true_ratings = {"A": 0.0, "B": -50.0, "C": 100.0, "D": 30.0}
    n = 200_000.0
    observations = [
        _synthetic_observation("A", "B", true_ratings["A"], true_ratings["B"], n),
        _synthetic_observation("B", "C", true_ratings["B"], true_ratings["C"], n),
        _synthetic_observation("C", "D", true_ratings["C"], true_ratings["D"], n),
    ]
    ratings = {r.name: r.rating for r in fit_ratings(observations, anchor_substring="A")}
    for name, expected in true_ratings.items():
        assert ratings[name] == pytest.approx(expected, abs=0.05)


def test_fit_ratings_recovers_a_round_robin():
    true_ratings = {"A": 0.0, "B": -80.0, "C": 60.0, "D": 150.0}
    n = 200_000.0
    names = list(true_ratings)
    observations = []
    for i, a in enumerate(names):
        for b in names[i + 1 :]:
            observations.append(_synthetic_observation(a, b, true_ratings[a], true_ratings[b], n))
    ratings = {r.name: r.rating for r in fit_ratings(observations, anchor_substring="A")}
    for name, expected in true_ratings.items():
        assert ratings[name] == pytest.approx(expected, abs=0.05)


def test_fit_ratings_default_anchor_is_first_agent_seen():
    n = 100_000.0
    observations = [_synthetic_observation("X", "Y", 0.0, -40.0, n)]
    ratings = fit_ratings(observations, anchor_substring=None)
    anchor = next(r for r in ratings if r.name == "X")
    assert anchor.rating == 0.0
    assert anchor.ci95_low == 0.0 and anchor.ci95_high == 0.0


def test_fit_ratings_anchor_substring_selects_agent():
    n = 100_000.0
    observations = [_synthetic_observation("v34-gen60", "v33-gen30", 0.0, -40.0, n)]
    ratings = fit_ratings(observations, anchor_substring="v33")
    anchor = next(r for r in ratings if r.name == "v33-gen30")
    assert anchor.rating == 0.0


def test_fit_ratings_ambiguous_anchor_raises():
    n = 100_000.0
    observations = [_synthetic_observation("v34-gen60", "v34-gen61", 0.0, -40.0, n)]
    with pytest.raises(ValueError):
        fit_ratings(observations, anchor_substring="v34")


def test_fit_ratings_empty_raises():
    with pytest.raises(ValueError):
        fit_ratings([], anchor_substring=None)


def test_fit_ratings_confidence_interval_widens_with_fewer_games():
    small = fit_ratings([_synthetic_observation("A", "B", 0.0, -40.0, 200.0)], anchor_substring="A")
    large = fit_ratings([_synthetic_observation("A", "B", 0.0, -40.0, 200_000.0)], anchor_substring="A")
    small_b = next(r for r in small if r.name == "B")
    large_b = next(r for r in large if r.name == "B")
    small_width = small_b.ci95_high - small_b.ci95_low
    large_width = large_b.ci95_high - large_b.ci95_low
    assert small_width > large_width


# --- load_observations / grouping -------------------------------------------


def _write_report(path: Path, agents: list[str], time_control: str, pentanomial: list[int],
                   opening_plies: int | None = None, openings_path: str | None = None,
                   openings_sha256: str | None = None) -> None:
    openings_file = None
    if openings_path is not None:
        openings_file = {"path": openings_path, "sha256": openings_sha256 or "unused-sha"}
    config: dict = {
        "tournament": "match",
        "agents": agents,
        "ruleset": "kazakh",
        "time_control": time_control,
        "pairs": sum(pentanomial),
        "opening_plies": opening_plies,
        "openings_file": openings_file,
        "seed": 1,
        "threads": 1,
        "sprt": None,
        "event": "test",
    }
    report = {
        "version": 1,
        "config": config,
        "matches": [
            {
                "a": agents[0],
                "b": agents[1],
                "pairs": sum(pentanomial),
                "games": 2 * sum(pentanomial),
                "pentanomial": pentanomial,
            }
        ],
    }
    path.write_text(json.dumps(report), encoding="utf-8")


def test_load_observations_never_mixes_opening_sets(tmp_path: Path):
    f1 = tmp_path / "suite_a.json"
    f2 = tmp_path / "suite_b.json"
    _write_report(f1, ["net1", "net2"], "nodes=1000", [0, 0, 10, 0, 0], openings_path="data/openings/suite-a.txt")
    _write_report(f2, ["net1", "net2"], "nodes=1000", [0, 0, 10, 0, 0], openings_path="data/openings/suite-b.txt")
    groups, _ = load_observations([str(f1), str(f2)])
    keys = set(groups)
    assert ("suite-a.txt", "nodes=1000") in keys
    assert ("suite-b.txt", "nodes=1000") in keys
    assert len(keys) == 2


def test_load_observations_groups_by_basename_not_sha256(tmp_path: Path):
    """The same suite basename, reached through two different paths and two
    different sha256 (as git's CRLF/LF conversion produces across
    checkouts), is one group; both hashes are kept for provenance."""
    f1 = tmp_path / "run_a.json"
    f2 = tmp_path / "run_b.json"
    _write_report(
        f1, ["net1", "net2"], "nodes=1000", [0, 0, 10, 0, 0],
        openings_path="C:/checkout1/data/openings/kazakh-balanced-600.txt", openings_sha256="hash-crlf",
    )
    _write_report(
        f2, ["net1", "net2"], "nodes=1000", [0, 0, 10, 0, 0],
        openings_path="/checkout2/data/openings/kazakh-balanced-600.txt", openings_sha256="hash-lf",
    )
    groups, sha256_seen = load_observations([str(f1), str(f2)])
    key = ("kazakh-balanced-600.txt", "nodes=1000")
    assert key in groups
    assert len(groups) == 1
    assert len(groups[key]) == 2
    assert sha256_seen[key] == {"hash-crlf", "hash-lf"}


def test_load_observations_never_mixes_time_controls(tmp_path: Path):
    f1 = tmp_path / "tc1.json"
    f2 = tmp_path / "tc2.json"
    _write_report(f1, ["net1", "net2"], "nodes=1000", [0, 0, 10, 0, 0], openings_path="suite.txt")
    _write_report(f2, ["net1", "net2"], "nodes=8000", [0, 0, 10, 0, 0], openings_path="suite.txt")
    groups, _ = load_observations([str(f1), str(f2)])
    assert ("suite.txt", "nodes=1000") in groups
    assert ("suite.txt", "nodes=8000") in groups
    assert len(groups) == 2


def test_load_observations_random_plies_key(tmp_path: Path):
    f1 = tmp_path / "random.json"
    _write_report(f1, ["net1", "net2"], "nodes=1000", [0, 0, 10, 0, 0], opening_plies=8)
    groups, sha256_seen = load_observations([str(f1)])
    assert ("random-8", "nodes=1000") in groups
    assert sha256_seen[("random-8", "nodes=1000")] == set()


def test_load_observations_skips_non_arena_files(tmp_path: Path, capsys):
    f1 = tmp_path / "arena.json"
    f2 = tmp_path / "diagnostic.json"
    _write_report(f1, ["net1", "net2"], "nodes=1000", [0, 0, 10, 0, 0], openings_path="suite.txt")
    f2.write_text(json.dumps({"dataset": "foo.tksp", "records": 42}), encoding="utf-8")
    groups, _ = load_observations([str(f1), str(f2)])
    assert len(groups) == 1
    assert "not an arena result file" in capsys.readouterr().err


def test_load_observations_pentanomial_score_matches_formula(tmp_path: Path):
    f1 = tmp_path / "r.json"
    # counts [LL, LD, DD/WL, WD, WW] = [1, 2, 3, 4, 5], score = sum(k * count) / 2
    pentanomial = [1, 2, 3, 4, 5]
    _write_report(f1, ["net1", "net2"], "nodes=1000", pentanomial, openings_path="suite.txt")
    groups, _ = load_observations([str(f1)])
    obs = groups[("suite.txt", "nodes=1000")][0]
    expected_score = sum(k * c for k, c in enumerate(pentanomial)) / 2.0
    assert obs.score == pytest.approx(expected_score)
    assert obs.games == 2 * sum(pentanomial)


# --- connected_components ---------------------------------------------------


def test_connected_components_splits_disconnected_group():
    observations = [
        DirectedObservation("A", "B", 5.0, 10),
        DirectedObservation("B", "C", 5.0, 10),
        DirectedObservation("X", "Y", 5.0, 10),
    ]
    components = connected_components(observations)
    sets = [set(c) for c in components]
    assert {"A", "B", "C"} in sets
    assert {"X", "Y"} in sets
    assert len(components) == 2


def test_connected_components_single_component_when_fully_connected():
    observations = [
        DirectedObservation("A", "B", 5.0, 10),
        DirectedObservation("B", "C", 5.0, 10),
        DirectedObservation("A", "C", 5.0, 10),
    ]
    components = connected_components(observations)
    assert len(components) == 1
    assert set(components[0]) == {"A", "B", "C"}


def test_connected_components_first_agent_is_component_anchor_candidate():
    observations = [
        DirectedObservation("Z", "W", 5.0, 10),
        DirectedObservation("A", "B", 5.0, 10),
    ]
    components = connected_components(observations)
    assert components[0][0] == "Z"
    assert components[1][0] == "A"


def test_disconnected_group_fit_separately_gives_tight_intervals():
    """Reproduces the real-data bug: fitting two disconnected clusters as one
    group blows up the Hessian; fitting each connected component on its own
    (what main() now does) keeps the intervals as tight as the data allows."""
    n = 200_000.0
    observations = [
        _synthetic_observation("v35b-gen75,tb", "v34-gen60,tb", 40.0, 0.0, n),
        _synthetic_observation("v36-res3", "v36-mlp256", 20.0, 0.0, n),
        _synthetic_observation("v36-mlp256", "v36-mlp512", 0.0, -30.0, n),
    ]
    components = connected_components(observations)
    assert len(components) == 2
    for component in components:
        comp_set = set(component)
        comp_obs = [o for o in observations if o.a in comp_set and o.b in comp_set]
        ratings = fit_ratings(comp_obs, None)
        for r in ratings:
            width = r.ci95_high - r.ci95_low
            assert width < 5.0, f"{r.name} has a spuriously wide interval: {width}"
