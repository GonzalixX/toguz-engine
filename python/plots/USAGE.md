# `python/plots` — documentation graphs and the joint rating (roadmap 1.11)

`uv` project for two unrelated tools that both consume `experiments/`
records: `az_campaign.py` (the self-play campaign bell curve SVGs, Phase 5)
and `joint_rating.py` (the every-control panel's joint Elo rating, roadmap
1.11).

## Installation

```
cd python/plots
uv sync
uv run pytest -q
```

Dependencies: `matplotlib` (campaign SVGs) and `numpy` (the rating fit's
linear algebra). No `scipy`: the fit is a small hand-written Newton-Raphson,
never more than a handful of agents per group.

## `joint_rating.py` — joint maximum-likelihood Elo rating

Reads any number of `tk-arena-cli match` result JSON files (`--out
<name>` writes `experiments/results/<name>.json`), groups their matches by
**(opening set, time control)** and fits one Elo rating per group with a
single anchor agent fixed at 0. It never mixes groups: the same net measured
on two different opening suites, or at two different `--tc` values, gets two
separate ratings, never chained into one figure (ADR 0019, roadmap 1.11).

The opening set is identified by the suite file's **basename** (e.g.
`kazakh-balanced-600.txt`), not its sha256: git's CRLF/LF conversion gives
the same suite file different hashes across checkouts, which would silently
split one suite into several groups. Every sha256 seen for that basename is
still recorded in `--json` output (`openings_sha256`), for provenance only.

**Disconnected agents.** Within a group, an agent that never played (even
indirectly, through a chain of common opponents) against another agent does
not jointly identify a rating with it — fitting them together produces
spuriously huge confidence intervals from a near-singular Hessian. So every
group is first split into the connected components of its comparison graph,
and each component is fitted, printed and reported **separately**, with its
own anchor (`--anchor` if it played in that component, otherwise the
component's own first agent). Two components' ratings are never on the same
scale and are never compared.

```
uv run python joint_rating.py experiments/results/2026-09-28-panel-*.json \
    --anchor v34-gen60 --json out.json
```

- Positional arguments: file paths or glob patterns (a pattern with no shell
  expansion, e.g. quoted, is expanded internally with `glob.glob`).
- `--anchor SUBSTRING`: the anchor agent is the one whose shortened name
  contains `SUBSTRING`; it must match exactly one agent per invocation.
  Default: the first agent encountered in file order.
- `--json PATH`: also writes the fitted ratings as JSON, keyed by
  `"<opening-set>@<time-control>"`.
- A file with no `config`/`matches` keys (e.g. a `tk-tools dataset`
  diagnostic, not an arena result) is skipped with a warning on stderr
  instead of failing the whole run.

**Model.** Fishtest-style pentanomial likelihoods are overkill for this: each
pair's score `s` in `{0, 0.5, 1, 1.5, 2}` (from `pentanomial[k] = k / 2`)
is treated as two Bernoulli trials of a plain logistic Elo model, `p_ij = 1 /
(1 + 10^((R_j - R_i) / 400))`, maximised by Newton-Raphson on the log-odds
parameters with the anchor clamped at 0. Standard errors come from the
inverse Hessian of the negative log-likelihood at the fit. See the module
docstring in `joint_rating.py` for the full derivation.

**Agent names.** `az:net=data/nets/kazakh/v34-gen60.safetensors` shortens to
`v34-gen60`; a non-`net` parameter (e.g. `tb=...`) is kept, so
`az:net=.../v34-gen60.safetensors,tb=data/tb/kazakh` shortens to
`v34-gen60,tb=data/tb/kazakh` — the same net with and without tablebases are
different agents.

## `az_campaign.py` — the self-play campaign bell curve

```
cd python/plots && uv run python az_campaign.py
```

Reads `experiments/az-campaign-kazakh.csv` and writes
`docs/img/az-campana-elo-{light,dark}.svg`. See its module docstring for the
two series it plots and why.

## `experiments/panel.sh`

Not part of this `uv` project, but its main client: a round robin among N
nets at a fixed list of node budgets on the balanced opening suite, calling
`joint_rating.py` at the end over the whole panel. See its own header comment
and `docs/cli.md`.
