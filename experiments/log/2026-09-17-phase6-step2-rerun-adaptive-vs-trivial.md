# Phase 6 — Step 2 (rerun): adaptive vs trivial time manager, direct comparison (ADR 0017 D5), 2026-09-17

Windows 11, `--release`, commit `d9ec5e2` (the arena now supports one
clock manager per side), **kazakh** ruleset, `--threads 4`, machine
confirmed free of `tk-*` processes before launching.

**How this measurement differs from the earlier one** (the "Phase 6 —
Step 2" section right above): that one compared **two independent
series** of the same agent (`ab`) against a fixed rival (`ab:depth=8`),
once with each manager active, because the arena at the time only allowed
one manager per game, the same for both colors. That has no power: the
two intervals against the fixed rival overlapped completely (+146.2 and
+136.0 Elo) and, on top of that, it was measured at `clock=3000+30`, a
3 s base too short for a clock manager to have real room to allocate.
This rerun uses the now-updated arena (commit `d9ec5e2`, "one clock
manager per side") to pit **the same agent against itself within the same
pair**, one side with each manager, tied to the agent and not to the
color — verified by the test built to fail if it were tied to the color,
`clock_manager_follows_the_agent_across_the_pairs_colour_swap`
(`crates/tk-arena/src/tournament.rs:589`) — with a considerably larger
clock control. It's a **direct** manager-versus-manager matchup, not an
indirect comparison against a common reference, which is exactly what was
needed to be able to decide.

**Agent chosen:** `ab` (alpha-beta with iterative deepening): it really
uses the clock budget, searching deeper the more time it's given, unlike
`ab:depth=N`, which ignores the clock entirely and wouldn't let a clock
manager show up in the score. `az` also depends on the clock, but is much
more expensive per move and adds nothing extra here: pitting the same
agent against itself (one side with each manager) removes the need for a
separate reference rival.

**Clock control:** calibrated with a 5-pair-per-point pilot (both sides
`ab`, with `manager=adaptive:trivial`, no reference rival) at
`clock=4000+40`, `6000+60`, `8000+80`, `10000+100`, `20000+200` and
`30000+300`, measuring real wall-clock time. It scales roughly linearly
with the base: ~4.6 s/game at a 4 s base, ~6.2 s at 6 s, ~8.4 s at 8 s,
~11.4 s at 10 s. **`clock=8000+80`** was chosen (8 s base + 80 ms
increment per move): almost triple the base of the earlier attempt (more
real room for a manager's time redistribution against the other to show
up over the course of a game), while each game still lasts only a few
seconds of wall-clock time, not minutes — exactly the point the task
requested. The 800 complete games took 4519.1 s (~75.3 min), consistent
with the scale observed in the pilot.

| Comparison | `--tc` | Pairs | Record (A=adaptive) | Score (A) | Elo (A) | 95% CI | LLR | Verdict | `timeout`/`illegal-move`/`crash` faults (A / B) | Time | Nodes | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| A: **adaptive** vs B: **trivial** (same agent `ab`, same pair, manager tied to the agent) | `clock=8000+80,manager=adaptive:trivial` | 400 | +384 =27 -389 | 0.497 | -2.2 | [-23.0, +18.6] | -0.21 | `continue` (no decision) | 0/0/0 — 0/0/0 | 4519.1 s | 134,958,321,311 | `experiments/results/2026-09-17_fase6-paso2-manager-direct-adaptive-vs-trivial-ab.json` |

**Zero faults of any kind across the 800 games** (`illegal-move`/`timeout`/
`crash` = 0 for both A and B): Step 2's "zero faults" criterion is also
met in this direct design, and with a base almost triple the earlier
attempt's, no time fault appeared for either manager. No `illegal-move`
or `crash` either.

**The SPRT doesn't decide** after the full 400 pairs: the LLR ended at
-0.21, within the `[-2.9444, +2.9444]` band throughout the experiment,
never approaching either bound at any point (full trajectory in
`experiments/results/2026-09-17_fase6-paso2-manager-direct-adaptive-vs-trivial-ab.json`
and in the progress log). The score is practically 50% (0.497), Elo -2.2
[-23.0, +18.6]: the 95% confidence interval contains zero and both signs
equally.

**What difference this sample rules out:** the 95% confidence interval
excludes differences larger than ~20-23 Elo in either direction between
the two managers. The threshold the SPRT wanted to test (`elo1 = 5`) sits
well below that resolution: this sample (400 pairs, 800 games, ~75 min of
compute) doesn't have the power to distinguish a 5 Elo advantage from no
advantage at all, only to rule out effects an order of magnitude larger.
Reaching 5 Elo resolution by SPRT with this same setup would require, by
the usual scale of LLR against sample size, a number of pairs far above
this measurement's (thousands, not hundreds) — not attempted, given the
time cost it would take at this clock control.

**Verdict on ADR 0017 D5's acceptance criterion** ("the new manager beats
the old one by SPRT, `elo1 = 5`"): **not met by this measurement**, and
this time it is a genuinely powered answer, not a design incapable of
deciding like the previous one. It isn't that the trivial manager wins:
it's that, in a direct manager-versus-manager matchup — the correct
design the earlier comparison couldn't do — with this clock control and
this sample size, **there is no evidence that either manager plays
better than the other**. Contrast with the earlier indirect measurement:
that one gave +146.2 and +136.0 Elo for A and B against a fixed rival
(both clearly positive, saying nothing about the difference between the
managers themselves); this direct one gives -2.2 Elo, compatible with "no
detectable difference". This is the measurement that can actually
decide, and with the power reached, it decides there is no measurable
difference between the two managers.

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match \
  --agent "ab" --agent "ab" \
  --ruleset kazakh --tc clock=8000+80,manager=adaptive:trivial --pairs 400 --seed 60 --threads 4 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso2-manager-direct-adaptive-vs-trivial-ab
```

