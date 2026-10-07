# 2026-10-07 — MCTS terminal value scale: screening at `nodes=1000`

Raised by Gonza on 2026-10-07. Roadmap 1.14. This is a **screening**, not a
decision: the decision is the `movetime=100` run in the batch's last clock
block (below).

## The finding

In the MCTS tree (`crates/tk-search/src/mcts/node.rs`, `outcome_value` and
`margin_value`) a real terminal position is valued `margin_for_mover / 162`:
a win by 4 stones is +0.025. The other two kinds of leaf are in result scale:

| Leaf | Value |
| --- | --- |
| Network | result scale, about ±1 (the value head trains on the game result, `w_result = 1`) |
| Tablebase probe | already ±1/0 (`crates/tk-agents/src/net_eval.rs` converts the probe's score to its sign) |
| Real terminal | `margin / 162`, so ±0.025 for a 4-stone win |

In the unproven part of the tree, finishing a won game therefore looks much
worse than continuing it ("eat all the stones instead of mating"). The
MCTS-Solver (ADR 0016 addendum 2026-09-24) only fixes this once a win is
**proven**.

It also leaks into training. The value target is 75 % root value
(`--value-mix 0.75`), so late-game root values are pulled towards
`margin / 162` wherever terminals are reached.

## The fix under measurement

Branch `fix-terminal-value-result`: a temporary `az` option
`terminal=margin|result`, default `result` (terminals valued ±1/0 like the
other leaves). Plain `uct` and its rollouts are untouched. The option exists
only for the measurement: the loser is deleted afterwards (ADR 0021 D7).

## Screening

`az:net=fb311c-gen10,terminal=result` vs `az:net=fb311c-gen10,terminal=margin`,
no tablebases, balanced suite (`data/openings/kazakh-balanced-600.txt`),
`--tc nodes=1000`, 600 pairs, seed 6815744000 (`1048576*6500`),
`--threads 6`, no `--sprt`. Binary `target/tv`, built from
`fix-terminal-value-result`. Fixed nodes, so immune to load: the machine was
shared with the fixed-node `confirm-4.7` run. No forfeits. Wall-clock 178 s.
Raw result: `experiments/results/2026-10-07-terminal-result-vs-margin-n1000.json`.

| Score | Elo [95 % CI] | Pentanomial | W / D / L (games) |
| --- | --- | --- | --- |
| 0.520 | **+13.9 [−0.1, +27.9]** | [56, 32, 400, 32, 80] | 583 / 82 / 535 |

Reading: positive, the interval's lower end touches zero. This is a
screening-scale figure and does not enter the `experiments/ELO.md` ladder.
At 1000 nodes few searches reach a terminal, so a small effect is expected
here; a longer search reaches more terminals.

## Decision still pending

`movetime=100` (a clock, so machine alone), in the last clock block of the
final batch (`docs/plans/final-batch.md`). If `result` wins or ties, the
margin path and the option are deleted, and self-play data from then on
carries result-valued terminals. If it loses, the option is deleted the
other way and this record stays as the explanation. Both outcomes close
roadmap 1.14.
