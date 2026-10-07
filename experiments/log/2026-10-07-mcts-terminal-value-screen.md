# 2026-10-07 — MCTS terminal value scale: screening at `nodes=1000` and decision at `movetime=100`

Raised by Gonza on 2026-10-07. Roadmap 1.14.

**Verdict (decision, 2026-10-07): `result` wins. `az:...,terminal=result` over
`terminal=margin` is +22.0 [+7.8, +36.3] at `movetime=100`. Adopted; the margin
path and the `terminal=` option are deleted.** The `nodes=1000` screening
(+13.9 [−0.1, +27.9]) and the decision are below.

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

Branch `fix-terminal-value-result` had a temporary `az` option
`terminal=margin|result`, default `result` (terminals valued ±1/0 like the
other leaves). It switched **only the Gumbel tree and the Gumbel terminal root**
(commit bf1117f hard-coded the margin in plain `search`, and `UniformRollout`
was untouched). The option existed only for the measurement; the loser was
deleted afterwards (ADR 0021 D7).

## Screening

`az:net=fb311c-gen10,terminal=result` vs `az:net=fb311c-gen10,terminal=margin`,
no tablebases, balanced suite (`data/openings/kazakh-balanced-600.txt`),
`--tc nodes=1000`, 600 pairs, seed 6815744000 (`1048576*6500`),
`--threads 6`, no `--sprt`. Binary `target/tv`, built from
`fix-terminal-value-result`. Fixed nodes, so immune to load: the machine was
shared with the fixed-node `confirm-4.7` run. No forfeits. Wall-clock 178 s.
Command:
`./target/tv/release/tk-arena-cli match --agent az:net=data/nets/kazakh/fb311c-gen10.safetensors,terminal=result --agent az:net=data/nets/kazakh/fb311c-gen10.safetensors,terminal=margin --ruleset kazakh --pairs 600 --seed 6815744000 --openings data/openings/kazakh-balanced-600.txt --tc nodes=1000 --threads 6 --event terminal-value-screen --out 2026-10-07-terminal-result-vs-margin-n1000`
Raw result: `experiments/results/2026-10-07-terminal-result-vs-margin-n1000.json`.

| Score | Elo [95 % CI] | Pentanomial | W / D / L (games) |
| --- | --- | --- | --- |
| 0.520 | **+13.9 [−0.1, +27.9]** | [56, 32, 400, 32, 80] | 583 / 82 / 535 |

Reading: positive, the interval's lower end touches zero. This is a
screening-scale figure and does not enter the `experiments/ELO.md` ladder.
At 1000 nodes few searches reach a terminal, so a small effect is expected
here; a longer search reaches more terminals.

## Decision at `movetime=100`

`az:net=data/nets/kazakh/fb311c-gen10.safetensors,tb=data/tablebases/kazakh,terminal=result`
vs the same with `terminal=margin`, `--tc movetime=100`, balanced suite
(`data/openings/kazakh-balanced-600.txt`), 600 pairs, fixed N, no `--sprt`,
seed `1048576*6501` (6815744000 was the screening's `1048576*6500`),
`--threads 8`. Binary `target/tv`, built from `fix-terminal-value-result`
before the switch was deleted. **Machine alone**: idle readings 7 / 2 / 6 %
(`LoadPercentage`). 14:00-14:36 UTC. No forfeits.
Command:
`./target/tv/release/tk-arena-cli match --agent az:net=data/nets/kazakh/fb311c-gen10.safetensors,tb=data/tablebases/kazakh,terminal=result --agent az:net=data/nets/kazakh/fb311c-gen10.safetensors,tb=data/tablebases/kazakh,terminal=margin --ruleset kazakh --pairs 600 --seed 6816792576 --openings data/openings/kazakh-balanced-600.txt --tc movetime=100 --threads 8 --event terminal-value-decision --out 2026-10-07-terminal-result-vs-margin-movetime100`
Raw result: `experiments/results/2026-10-07-terminal-result-vs-margin-movetime100.json`.

| Score | Elo [95 % CI] | Pentanomial | W / D / L (games) |
| --- | --- | --- | --- |
| decision | **+22.0 [+7.8, +36.3]** | [53, 31, 392, 35, 89] | 595 / 86 / 519 |

Reading: the interval excludes zero. Under a clock the search reaches more
terminals than at 1000 nodes, and the effect is larger than the screening's
(+13.9, a lower bound touching zero). This is a decision figure, but it is a
within-version A/B on the balanced suite's scale: not chained, not a ladder
row.

## Outcome

- **Measured vs adopted.** The measurement changed only the Gumbel tree and
  the Gumbel terminal root. The adoption also changes plain MCTS/UCT terminals
  and `UniformRollout` (one function for the whole module), for consistency
  and **not measured**: the strength of the `uct`/`mcts` agents changed
  unmeasured, and earlier `uct` rows in the ladder are on the margin scale.
- One function, `terminal_value` in `crates/tk-search/src/mcts/node.rs`:
  game result for the mover, +1 / −1 / 0. Used by Gumbel, plain MCTS/UCT and
  the uniform-rollout evaluator.
- Deleted (ADR 0021 D7): the margin path (`margin_value`) and the `az` option
  `terminal=`. This record and ADR 0016's addendum of 2026-10-07 keep the
  explanation.
- Max-plies adjudication is by score, so its result is the sign of the margin:
  consistent with the new scale.
- Golden hashes of `crates/tk-search/src/mcts/golden_tests.rs` regenerated: 51 of
  85 changed, expected because search behaviour changed (dated note in the
  file).
- **Training data.** Self-play from now on records root values on the result
  scale at terminals. Networks trained before 2026-10-07 learned root values
  pulled towards `margin / 162` near the end of the game (the value target is
  75 % root value); the next campaign trains on result-scale targets. Datasets
  recorded before this date are not comparable with the new ones.
