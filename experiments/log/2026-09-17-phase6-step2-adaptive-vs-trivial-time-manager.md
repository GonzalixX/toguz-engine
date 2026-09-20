# Phase 6 — Step 2: adaptive vs trivial time manager (ADR 0017 D5), 2026-09-17

Windows 11, `--release`, commit `25eb52b`, **kazakh** ruleset,
`--threads 4`, machine confirmed free before each launch.

Setup: `--tc clock=...`'s manager applies to **both sides of a game**, so
a per-side mirror match isn't possible. Instead, two independent series,
same agent under test (A = `ab`) against the same fixed reference rival
(B = `ab:depth=8`, which ignores the clock: stops at depth 8 regardless,
verified it never needs its whole budget at this control), same seed
(`--seed 50`) across series so openings are identical and the manager is
the only difference. `ab:depth=8` picked after probing `greedy-eval`
(100%-0, saturated), `ab:depth=3` (95%), `ab:depth=6` (77.5%) — `depth=8`
was the first with real losses/draws (68.7% in a 20-pair probe). Clock:
`clock=3000+30` (Fischer, 3 s + 30 ms/move).

| Series | `--tc` | Pairs | Record (A=`ab`) | Score (A) | Elo (A) | 95% CI | LLR | Verdict | `timeout` faults (A/B) | Time | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| A: **adaptive** manager (default) | `clock=3000+30` | 200 | +269 =21 -110 | 0.699 | +146.2 | [+114.0, +180.8] | 3.32 | H1 | 0 / 0 | 469.9 s | `experiments/results/2026-09-17_fase6-paso2-manager-adaptive-ab-vs-ab-depth8.json` |
| B: **trivial** manager | `clock=3000+30,manager=trivial` | 200 | +268 =13 -119 | 0.686 | +136.0 | [+106.8, +167.0] | 3.66 | H1 | 0 / 0 | 486.4 s | `experiments/results/2026-09-17_fase6-paso2-manager-trivial-ab-vs-ab-depth8.json` |

**Zero time faults in the 800 games of the two series** (0 `timeout` in A
and B, in both series) — Step 2's "zero faults" criterion is met in both.
No `illegal-move` or `crash` either. Total time: 469.9 s + 486.4 s ≈
956.3 s, plus ~160.5 s of rival probing ≈ **1116.8 s (~18.6 min)**.

Each series decides H1 against the fixed rival on its own, but the real
question is adaptive vs trivial, comparing the two series: the intervals
overlap widely (A: [+114.0, +180.8]; B: [+106.8, +167.0]), difference
between centers (146.2 vs 136.0, ~10 Elo) far smaller than either
interval's width. **No evidence the adaptive manager beats the trivial
one** with this design/sample — ADR 0017 D5's criterion isn't
demonstrated (indirect comparison via a common reference lacks power at
this control/sample, not a trivial-manager win). Can't substitute for a
direct manager-vs-manager matchup (tool doesn't allow per-side manager
assignment); no code touched.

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

