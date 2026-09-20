# Phase 6 — Step 2 (rerun): adaptive vs trivial time manager, direct comparison (ADR 0017 D5), 2026-09-17

Windows 11, `--release`, commit `d9ec5e2` (the arena now supports one
clock manager per side), **kazakh** ruleset, `--threads 4`, machine
confirmed free of `tk-*` processes before launching.

**Difference from the earlier measurement**: that one compared two
independent series of `ab` against a fixed rival (`ab:depth=8`), one
manager per series, since the arena only allowed one manager per game
(same for both colors) — no power (intervals overlapped: +146.2 and
+136.0 Elo), and `clock=3000+30`'s 3 s base was too short for a manager
to matter. This rerun (commit `d9ec5e2`, one manager per side) pits **the
same agent against itself within the same pair**, one side per manager,
tied to the agent not the color (verified by
`clock_manager_follows_the_agent_across_the_pairs_colour_swap`,
`crates/tk-arena/src/tournament.rs:589`) — a direct manager-vs-manager
matchup.

**Agent**: `ab` (uses the clock budget via iterative deepening; `ab:depth=N`
ignores the clock, `az` adds nothing extra here and is far more
expensive).

**Clock**: calibrated with a 5-pair pilot at `clock=4000+40`, `6000+60`,
`8000+80`, `10000+100`, `20000+200`, `30000+300` (~4.6 s/game at 4 s base,
~6.2 s at 6 s, ~8.4 s at 8 s, ~11.4 s at 10 s, roughly linear).
**`clock=8000+80`** chosen: triple the earlier base for real
redistribution room, still seconds per game. 800 games took 4519.1 s
(~75.3 min).

| Comparison | `--tc` | Pairs | Record (A=adaptive) | Score (A) | Elo (A) | 95% CI | LLR | Verdict | `timeout`/`illegal-move`/`crash` faults (A / B) | Time | Nodes | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| A: **adaptive** vs B: **trivial** (same agent `ab`, same pair, manager tied to the agent) | `clock=8000+80,manager=adaptive:trivial` | 400 | +384 =27 -389 | 0.497 | -2.2 | [-23.0, +18.6] | -0.21 | `continue` (no decision) | 0/0/0 — 0/0/0 | 4519.1 s | 134,958,321,311 | `experiments/results/2026-09-17_fase6-paso2-manager-direct-adaptive-vs-trivial-ab.json` |

Zero faults across the 800 games for both A and B; Step 2's "zero
faults" criterion met here too, no time fault for either manager despite
triple the base.

**SPRT doesn't decide** after the full 400 pairs: LLR ended at -0.21,
within `[-2.9444, +2.9444]` throughout. Score 0.497, Elo -2.2
[-23.0, +18.6]: CI contains zero.

This sample excludes differences larger than ~20-23 Elo either way; the
`elo1 = 5` threshold sits well below that resolution — reaching it would
need thousands of pairs, not attempted given the time cost.

**Verdict on ADR 0017 D5's acceptance criterion** ("new manager beats the
old one by SPRT, `elo1=5`"): **not met**, this time with a genuinely
powered direct matchup (unlike the earlier indirect design): **no
evidence either manager plays better**. Contrast: the earlier indirect
measurement gave +146.2/+136.0 Elo against a fixed rival (uninformative
about the managers' difference); this direct one gives -2.2 Elo,
compatible with no detectable difference.

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match \
  --agent "ab" --agent "ab" \
  --ruleset kazakh --tc clock=8000+80,manager=adaptive:trivial --pairs 400 --seed 60 --threads 4 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso2-manager-direct-adaptive-vs-trivial-ab
```

