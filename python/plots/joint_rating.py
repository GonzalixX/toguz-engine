#!/usr/bin/env python3
"""Joint maximum-likelihood Elo rating over arena result JSON files.

Reads any number of `tk-arena-cli` result files (see `crates/tk-arena/src/
report.rs`), groups their matches by **(opening set, time control)** and fits
one Bradley-Terry/logistic Elo rating per group with a single anchor agent
fixed at 0. Never mixes groups: a `v34-gen60` fitted on the balanced suite at
`nodes=1000` and the same net fitted on `random-8` at `nodes=8000` are two
different scales, reported as two separate tables (roadmap 1.11).

The opening set identity is the suite file's **basename** (e.g.
`kazakh-balanced-600.txt`), not its sha256: git's CRLF/LF conversion gives
the same suite file different hashes across checkouts, which would silently
split one suite into several groups. Every sha256 seen for a suite is still
recorded per group in `--json` output, for provenance only.

Within a group, agents that never played each other (directly or through a
chain of common opponents) do not jointly identify a rating: fitting them
together produces spuriously huge confidence intervals from a near-singular
Hessian (real data: `movetime=100` had {v35b-gen75,tb; v34-gen60,tb} and
{v36-res3; v36-mlp256; v36-mlp512} as two disconnected sets). So each group
is first split into **connected components** of its comparison graph, and
every component is fitted, printed and reported separately, each with its
own anchor (`--anchor` if it played in that component, otherwise the
component's first agent) — never mixed across components.

Model
-----

Fishtest-style pentanomial likelihoods are overkill here: instead, each pair
of games (the arena's unit) contributes its raw score `s` in
`{0, 0.5, 1, 1.5, 2}` (from `pentanomial[k] = k / 2`, `k = 0..4`) as two
Bernoulli trials of a plain logistic Elo model,

    p_ij = 1 / (1 + 10 ** ((R_j - R_i) / 400))

maximising `sum_k n_k * (s_k * log(p) + (2 - s_k) * log(1 - p))` over every
pentanomial bin `k` and every match between `i` and `j` in the group. Because
this expression is linear in `s_k` for fixed `p`, it collapses to a single
weighted binomial log-likelihood per *directed* pair `(i, j)`: total score
`S_ij = sum_k n_k * s_k` out of `T_ij = 2 * sum_k n_k` games. Two directed
observations for the same unordered pair (a match `i` vs `j` and a separate
match `j` vs `i`) are combined before fitting, since a `j`-vs-`i` win is an
`i`-vs-`j` loss under the same model.

Fitting is plain Newton-Raphson on the log-odds parameters `theta_i = R_i *
ln(10) / 400` (equivalent to logistic regression with one comparison row per
unordered pair, weighted by `T_ij`), with the anchor's `theta` clamped at 0.
Standard errors come from the inverse of the Hessian of the negative
log-likelihood (the observed Fisher information) at the fit, converted back
to the Elo scale.

Usage
-----

    uv run python joint_rating.py PATTERN [PATTERN ...] [--anchor NAME] [--json out.json]

Each `PATTERN` is either an existing file path or a glob pattern (expanded
with `glob.glob`); shell-expanded globs work too. `--anchor` matches a
substring of the shortened agent name (see `shorten_agent_name`); the first
agent encountered is the default anchor.
"""

from __future__ import annotations

import argparse
import glob
import json
import math
import sys
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import numpy as np

#: Conversion factor between the Elo scale and the natural log-odds scale
#: used internally: theta = ELO_TO_LOGIT * R.
ELO_TO_LOGIT = math.log(10.0) / 400.0

#: Newton-Raphson stops when the step's Euclidean norm drops below this, in
#: log-odds units (well under 0.01 Elo).
_CONVERGENCE_TOL = 1e-10

#: Hard cap so a degenerate (disconnected or all-decisive) group cannot spin
#: forever; Newton-Raphson on this model converges in well under ten steps
#: whenever it converges at all.
_MAX_ITER = 200


def shorten_agent_name(agent: str) -> str:
    """Shortens an agent spec to its net's file stem plus non-net params.

    `"az:net=data/nets/kazakh/v34-gen60.safetensors"` becomes `"v34-gen60"`;
    `"az:net=.../v34-gen60.safetensors,tb=data/tb/kazakh"` becomes
    `"v34-gen60,tb=kazakh"` (paths reduced to their last component) so the same net with and without
    tablebases are counted as different agents. An agent with no `net=`
    param (e.g. `"random"`) is returned unchanged.
    """
    if ":" not in agent:
        return agent
    kind, params_str = agent.split(":", 1)
    net_stem: str | None = None
    extra: list[str] = []
    for param in params_str.split(","):
        if not param:
            continue
        key, _, value = param.partition("=")
        if key == "net" and value:
            net_stem = Path(value).stem
        elif key in ("tb", "book") and value:
            # Only the file/dir name identifies the resource: the same
            # tablebase was passed by relative and absolute paths across runs.
            extra.append(f"{key}={Path(value.rstrip('/').rstrip(chr(92))).name}")
        else:
            extra.append(param)
    name = net_stem if net_stem is not None else kind
    if extra:
        name = name + "," + ",".join(extra)
    return name


@dataclass
class DirectedObservation:
    """One match's aggregated score, from the first agent's point of view."""

    a: str
    b: str
    score: float
    games: int


def _opening_set_key(config: dict[str, Any]) -> str:
    """Returns the opening-set identity used to group matches.

    A fixed suite is identified by its file's **basename** (not its sha256:
    git's CRLF/LF conversion gives the same suite file different hashes
    across checkouts, which would silently split one suite into several
    groups); a random-plies draw by `random-<plies>`. The two are never
    mixed into one group.
    """
    openings_file = config.get("openings_file")
    if openings_file:
        return Path(str(openings_file["path"])).name
    plies = config.get("opening_plies")
    return f"random-{plies}"


def load_observations(
    paths: list[str],
) -> tuple[dict[tuple[str, str], list[DirectedObservation]], dict[tuple[str, str], set[str]]]:
    """Reads every result file and groups its matches by (opening set, tc).

    Returns a `(groups, sha256_seen)` pair: `groups` maps `(opening_set,
    time_control)` to the list of directed observations found in that group;
    `sha256_seen` maps the same key to every distinct sha256 seen for that
    opening set's file, for provenance only (empty for `random-<plies>`
    groups, which have no file to hash).
    """
    groups: dict[tuple[str, str], list[DirectedObservation]] = defaultdict(list)
    sha256_seen: dict[tuple[str, str], set[str]] = defaultdict(set)
    for path in paths:
        with open(path, encoding="utf-8") as fh:
            report = json.load(fh)
        if "config" not in report or "matches" not in report:
            print(f"skipping {path}: not an arena result file (no config/matches)", file=sys.stderr)
            continue
        config = report["config"]
        key = (_opening_set_key(config), str(config["time_control"]))
        openings_file = config.get("openings_file")
        if openings_file:
            sha256_seen[key].add(str(openings_file["sha256"]))
        for match in report["matches"]:
            pentanomial = match["pentanomial"]
            score = sum(count * (idx / 2.0) for idx, count in enumerate(pentanomial))
            games = 2 * sum(pentanomial)
            if games == 0:
                continue
            groups[key].append(
                DirectedObservation(
                    a=shorten_agent_name(match["a"]),
                    b=shorten_agent_name(match["b"]),
                    score=score,
                    games=games,
                )
            )
    return groups, sha256_seen


@dataclass
class PairStats:
    """Aggregated, undirected comparison between two agents."""

    wins_first: float = 0.0
    games: int = 0


def _aggregate_pairs(observations: list[DirectedObservation]) -> dict[tuple[str, str], PairStats]:
    """Combines directed observations into one record per unordered pair.

    The pair key is `(a, b)` with `a < b` lexicographically; `wins_first` is
    the total score credited to `a` out of `games`. A `b`-vs-`a` observation
    contributes its complement (`games - score`) to `a`'s side, since it is
    the same underlying comparison seen from the other agent.
    """
    pairs: dict[tuple[str, str], PairStats] = defaultdict(PairStats)
    for obs in observations:
        if obs.a == obs.b:
            continue
        if obs.a < obs.b:
            key = (obs.a, obs.b)
            score_for_first = obs.score
        else:
            key = (obs.b, obs.a)
            score_for_first = obs.games - obs.score
        stats = pairs[key]
        stats.wins_first += score_for_first
        stats.games += obs.games
    return pairs


def connected_components(observations: list[DirectedObservation]) -> list[list[str]]:
    """Splits a group's comparison graph into its connected components.

    Agents are nodes; a directed observation `(a, b)` with `a != b` is an
    edge. Returns one list of agent names per component, each in the order
    its agents were first seen in `observations` (so `component[0]` is the
    component's own default anchor). A self-comparison (`a == b`) still adds
    its agent as an isolated singleton component, but contributes no edge.
    """
    adjacency: dict[str, set[str]] = defaultdict(set)
    order: list[str] = []
    seen: set[str] = set()
    for obs in observations:
        for name in (obs.a, obs.b):
            if name not in seen:
                seen.add(name)
                order.append(name)
        if obs.a != obs.b:
            adjacency[obs.a].add(obs.b)
            adjacency[obs.b].add(obs.a)

    visited: set[str] = set()
    components: list[list[str]] = []
    for name in order:
        if name in visited:
            continue
        component: list[str] = []
        stack = [name]
        visited.add(name)
        while stack:
            current = stack.pop()
            component.append(current)
            for neighbour in adjacency[current]:
                if neighbour not in visited:
                    visited.add(neighbour)
                    stack.append(neighbour)
        components.append(component)
    return components


@dataclass
class AgentRating:
    """One agent's fitted rating within a group."""

    name: str
    rating: float
    ci95_low: float
    ci95_high: float
    games: int


def fit_ratings(observations: list[DirectedObservation], anchor_substring: str | None) -> list[AgentRating]:
    """Fits a joint Elo rating for every agent seen in `observations`.

    Raises `ValueError` if `observations` is empty or if `anchor_substring`
    matches no agent name (or more than one).
    """
    if not observations:
        raise ValueError("no observations to fit")

    agents: list[str] = []
    seen = set()
    for obs in observations:
        for name in (obs.a, obs.b):
            if name not in seen:
                seen.add(name)
                agents.append(name)

    if anchor_substring is None:
        anchor = agents[0]
    else:
        matches = [a for a in agents if anchor_substring in a]
        if len(matches) != 1:
            raise ValueError(
                f"anchor {anchor_substring!r} must match exactly one agent, matched {matches}"
            )
        anchor = matches[0]

    free_agents = [a for a in agents if a != anchor]
    index = {name: i for i, name in enumerate(free_agents)}
    n_free = len(free_agents)

    pairs = _aggregate_pairs(observations)

    games_played: dict[str, int] = defaultdict(int)
    for (a, b), stats in pairs.items():
        games_played[a] += stats.games
        games_played[b] += stats.games

    theta = np.zeros(n_free)

    def sigmoid(x: np.ndarray) -> np.ndarray:
        return 1.0 / (1.0 + np.exp(-x))

    hessian = np.zeros((n_free, n_free))
    for _ in range(_MAX_ITER):
        gradient = np.zeros(n_free)
        hessian = np.zeros((n_free, n_free))
        for (a, b), stats in pairs.items():
            v = np.zeros(n_free)
            ia = index.get(a)
            ib = index.get(b)
            theta_a = theta[ia] if ia is not None else 0.0
            theta_b = theta[ib] if ib is not None else 0.0
            if ia is not None:
                v[ia] += 1.0
            if ib is not None:
                v[ib] -= 1.0
            p = 1.0 / (1.0 + math.exp(-(theta_a - theta_b)))
            n = stats.games
            w = stats.wins_first
            r = n * p - w
            gradient += v * r
            hessian += np.outer(v, v) * (n * p * (1.0 - p))

        try:
            delta = np.linalg.solve(hessian, gradient)
        except np.linalg.LinAlgError:
            delta = np.linalg.pinv(hessian) @ gradient
        theta -= delta
        if np.linalg.norm(delta) < _CONVERGENCE_TOL:
            break

    try:
        cov = np.linalg.inv(hessian)
    except np.linalg.LinAlgError:
        cov = np.linalg.pinv(hessian)

    ratings: list[AgentRating] = []
    for name in agents:
        if name == anchor:
            r, se = 0.0, 0.0
        else:
            i = index[name]
            r = theta[i] / ELO_TO_LOGIT
            se = math.sqrt(max(cov[i, i], 0.0)) / ELO_TO_LOGIT
        ci = 1.96 * se
        ratings.append(AgentRating(name=name, rating=r, ci95_low=r - ci, ci95_high=r + ci, games=games_played[name]))

    ratings.sort(key=lambda a: a.rating, reverse=True)
    return ratings


def render_markdown_table(
    group: tuple[str, str], ratings: list[AgentRating], component: tuple[int, int] | None = None
) -> str:
    """Renders one group's (or one component's) ratings as a Markdown table.

    `component`, when given, is `(index, total)`, 1-based: appended to the
    header so a reader never confuses two disconnected components' ratings,
    which are not on the same scale (different anchor, no comparison links
    them).
    """
    opening_set, time_control = group
    header = f"### opening set `{opening_set}`, time control `{time_control}`"
    if component is not None and component[1] > 1:
        header += f" (component {component[0]}/{component[1]}, not comparable across components)"
    lines = [
        header,
        "",
        "| agent | rating | 95% interval | games |",
        "| --- | ---: | ---: | ---: |",
    ]
    for r in ratings:
        lines.append(
            f"| {r.name} | {r.rating:+.1f} | [{r.ci95_low:+.1f}, {r.ci95_high:+.1f}] | {r.games} |"
        )
    return "\n".join(lines)


def _expand_paths(patterns: list[str]) -> list[str]:
    """Expands each pattern with `glob.glob`, falling back to a literal path."""
    paths: list[str] = []
    for pattern in patterns:
        if any(ch in pattern for ch in "*?[") :
            matched = sorted(glob.glob(pattern))
            if not matched:
                raise ValueError(f"glob pattern matched no files: {pattern!r}")
            paths.extend(matched)
        else:
            if not Path(pattern).is_file():
                raise ValueError(f"no such file: {pattern!r}")
            paths.append(pattern)
    return paths


def main() -> None:
    """CLI entry point: parses args, fits every group, prints and optionally dumps JSON."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("patterns", nargs="+", help="result JSON file paths or glob patterns")
    parser.add_argument(
        "--anchor",
        default=None,
        help="substring of the anchor agent's shortened name (default: first agent seen)",
    )
    parser.add_argument("--json", default=None, help="also write the fitted ratings to this JSON path")
    args = parser.parse_args()

    paths = _expand_paths(args.patterns)
    groups, sha256_seen = load_observations(paths)

    json_out: dict[str, dict[str, Any]] = {}
    for group in sorted(groups):
        observations = groups[group]
        components = connected_components(observations)
        total = len(components)
        for idx, component in enumerate(components, start=1):
            component_set = set(component)
            component_obs = [
                obs for obs in observations if obs.a in component_set and obs.b in component_set
            ]
            if args.anchor is not None:
                local_matches = [a for a in component if args.anchor in a]
                if len(local_matches) > 1:
                    raise ValueError(
                        f"anchor {args.anchor!r} must match at most one agent per component, "
                        f"matched {local_matches}"
                    )
                component_anchor = args.anchor if local_matches else None
            else:
                component_anchor = None

            ratings = fit_ratings(component_obs, component_anchor)
            print(render_markdown_table(group, ratings, component=(idx, total)))
            print()

            key = f"{group[0]}@{group[1]}"
            if total > 1:
                key += f"#component{idx}"
            json_out[key] = {
                "ratings": [
                    {
                        "agent": r.name,
                        "rating": r.rating,
                        "ci95_low": r.ci95_low,
                        "ci95_high": r.ci95_high,
                        "games": r.games,
                    }
                    for r in ratings
                ],
                "openings_sha256": sorted(sha256_seen.get(group, set())),
            }

    if args.json:
        with open(args.json, "w", encoding="utf-8") as fh:
            json.dump(json_out, fh, indent=2)


if __name__ == "__main__":
    main()
