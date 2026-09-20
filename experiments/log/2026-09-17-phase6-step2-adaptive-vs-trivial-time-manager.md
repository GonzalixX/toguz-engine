# Phase 6 — Step 2: adaptive vs trivial time manager (ADR 0017 D5), 2026-09-17

Windows 11, `--release`, commit `25eb52b`, **kazakh** ruleset,
`--threads 4`, machine confirmed free before each launch.

**How it was set up, and why**: the clock manager (`ClockManager::Adaptive`
by default, or `Trivial` with `manager=trivial`) is a property of
`--tc clock=...` that applies **equally to both sides of a given game** —
there's no way to give each side a different manager within the same
match. So a "mirror game with one manager per side" can't be done;
instead **two independent series** were played, always the same agent
under test (A = `ab`, which really uses the budget the clock gives it via
iterative deepening) against the same fixed reference rival
(B = `ab:depth=8`, which **ignores the clock**: its search stops at depth
8 even with time to spare, so its strength doesn't depend on which manager
is active — verified indirectly: at this short clock control,
`ab:depth=8` never needs anywhere near its whole budget to finish depth
8). The **same seed** (`--seed 50`) was used in both series so the random
openings are identical between series, making the manager the only
difference between "Series A" and "Series B".

`ab:depth=8` was picked after trying simpler rivals: `greedy-eval` (ab
100%-0 in 20 pairs, ceiling saturated, no sensitivity), `ab:depth=3`
(95%) and `ab:depth=6` (77.5%) — `depth=8` was the first with a score far
from the extremes (68.7% in the 20-pair probe) and with real losses and
draws, i.e. with room for a better or worse time split by A to show in
the score.

Short clock control: `clock=3000+30` (Fischer, 3 s base + 30 ms increment
per move) — games of seconds, not minutes, exactly as the task requested.

| Series | `--tc` | Pairs | Record (A=`ab`) | Score (A) | Elo (A) | 95% CI | LLR | Verdict | `timeout` faults (A/B) | Time | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| A: **adaptive** manager (default) | `clock=3000+30` | 200 | +269 =21 -110 | 0.699 | +146.2 | [+114.0, +180.8] | 3.32 | H1 | 0 / 0 | 469.9 s | `experiments/results/2026-09-17_fase6-paso2-manager-adaptive-ab-vs-ab-depth8.json` |
| B: **trivial** manager | `clock=3000+30,manager=trivial` | 200 | +268 =13 -119 | 0.686 | +136.0 | [+106.8, +167.0] | 3.66 | H1 | 0 / 0 | 486.4 s | `experiments/results/2026-09-17_fase6-paso2-manager-trivial-ab-vs-ab-depth8.json` |

**Zero time faults in the 800 games of the two series** (0 `timeout` in A
and B, in both series) — Step 2's "zero faults" criterion is met in both.
No `illegal-move` or `crash` either. Total time: 469.9 s + 486.4 s ≈
956.3 s, plus ~160.5 s of rival probing ≈ **1116.8 s (~18.6 min)**.

**Reading**: each series on its own decides H1 by a margin against the
fixed rival (`ab` clearly beats `ab:depth=8` under either manager, nothing
surprising given `ab` searches with no depth ceiling). But that isn't
this measurement's question — it's whether the **adaptive manager gets
more out of the same clock budget than the trivial one**, comparing the
two series against each other. The two intervals overlap widely (A:
[+114.0, +180.8]; B: [+106.8, +167.0]) and the difference between the
central points (146.2 versus 136.0, ~10 Elo) is much smaller than the
width of either interval. **With this design and this sample size, there
is no evidence that the adaptive manager plays better than the trivial
one** against the same fixed rival — ADR 0017 D5's acceptance criterion
("the new manager has to beat the old one by SPRT") **isn't demonstrated
by this measurement**: it isn't that the trivial one wins, it's that this
indirect comparison (two series against a common reference, not a direct
manager-versus-manager matchup) doesn't have enough power to distinguish
them at this clock control and sample size. Scope note: this measurement
can't substitute for a direct manager-versus-manager matchup because the
tool doesn't allow assigning a manager per side within the same game; any
attempt at a finer comparison would need a reference rival with more
games, a different clock control, or new instrumentation outside this
task's scope (no code has been touched).

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match \
  --agent "ab" --agent "ab:depth=8" \
  --ruleset kazakh --tc clock=3000+30 --pairs 400 --seed 50 --threads 4 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso2-manager-adaptive-ab-vs-ab-depth8

./target/release/tk-arena-cli match \
  --agent "ab" --agent "ab:depth=8" \
  --ruleset kazakh --tc clock=3000+30,manager=trivial --pairs 400 --seed 50 --threads 4 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso2-manager-trivial-ab-vs-ab-depth8
```

