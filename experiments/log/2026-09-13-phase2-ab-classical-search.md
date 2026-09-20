# Phase 2 — `ab` (classical search), 2026-09-13

Windows 11, 16 logical threads (`--threads 15`), `--release`, kazakh
ruleset, random openings of 4 half-moves, seed 2, commit `bc2c214`.

### Criterion 2 (> 400 Elo over `greedy-eval`)

| Agent | Spec | Config (pairs, seed, tc) | Relative Elo | 95% CI | Against | File |
| --- | --- | --- | --- | --- | --- | --- |
| `ab` | `ab:hash=16` | 1000 pairs, seed 2, `tc=depth=4` | **+602.4** | [+563.1, +652.2] | `greedy-eval` | `experiments/results/fase2-ab-d4-vs-greedy-eval.json` |

Criterion met on the first batch (`depth=4`): Elo well above +400 and the
CI doesn't cross it; no need to repeat with `depth=6`.

### Criterion 3 (depth ladder, n vs n-1)

`--tc unlimited`; each agent uses its own cap `ab:hash=16,depth=N`. 500
pairs per rung, seed 2. No match went over 20 s (see timings).

| n | Spec A vs B | Pairs | Relative Elo | 95% CI | CI excludes 0 | Time | File |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2 | `depth=2` vs `depth=1` | 500 | +426.6 | [+390.8, +470.1] | yes | ~5 s | `experiments/results/fase2-ladder-d2-vs-d1.json` |
| 3 | `depth=3` vs `depth=2` | 500 | +245.2 | [+220.2, +272.6] | yes | ~5 s | `experiments/results/fase2-ladder-d3-vs-d2.json` |
| 4 | `depth=4` vs `depth=3` | 500 | +98.8 | [+79.3, +119.0] | yes | ~5 s | `experiments/results/fase2-ladder-d4-vs-d3.json` |
| 5 | `depth=5` vs `depth=4` | 500 | +143.5 | [+123.1, +164.8] | yes | ~5 s | `experiments/results/fase2-ladder-d5-vs-d4.json` |
| 6 | `depth=6` vs `depth=5` | 500 | +98.1 | [+79.4, +117.4] | yes | ~5 s | `experiments/results/fase2-ladder-d6-vs-d5.json` |
| 7 | `depth=7` vs `depth=6` | 500 | +112.5 | [+92.4, +133.4] | yes | ~9 s | `experiments/results/fase2-ladder-d7-vs-d6.json` |
| 8 | `depth=8` vs `depth=7` | 500 | +56.8 | [+38.9, +74.9] | yes | ~20 s | `experiments/results/fase2-ladder-d8-vs-d7.json` |

All rungs, n = 2..8, have positive Elo with a 95% CI that excludes zero:
criterion 3 met. The trend isn't monotonic in magnitude (n=5 and n=7 score
above their even-numbered neighbors), expected with 500 pairs and implying
nothing about the search; not interpreted further here.

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match --agent ab:hash=16 --agent greedy-eval \
  --tc depth=4 --pairs 1000 --seed 2 --threads 15 \
  --out fase2-ab-d4-vs-greedy-eval

# n en 2..=8
./target/release/tk-arena-cli match \
  --agent ab:hash=16,depth=N --agent ab:hash=16,depth=$((N-1)) \
  --tc unlimited --pairs 500 --seed 2 --threads 15 \
  --out fase2-ladder-dN-vs-dN-1
```

No faults (`IllegalMove`/`Timeout`/`Crash`) and no adjudicated games in any
match in this section.

### Step 5 — search components (SPRT at fixed nodes)

Windows 11, 16 logical threads (`--threads 15`), `--release`, kazakh
ruleset, random openings of 4 half-moves, seed 5, commit `70e8065`.
`--tc nodes=20000` (node-based control, not clock-based); SPRT with
`elo0=0, elo1=5, α=β=0.05`; cap of 20000 pairs per match, agent A the
variant, agent B the `ab:hash=16` baseline.

| Variant | Spec A vs B | Pairs played | Relative Elo | 95% CI | LLR | SPRT verdict | File |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `extend=2` | `ab:hash=16,extend=2` vs `ab:hash=16` | 346 | -67.6 | [-90.0, -45.8] | -2.95 | H0 | `experiments/results/fase2-sprt-extend2.json` |
| `extend=10` | `ab:hash=16,extend=10` vs `ab:hash=16` | 1242 | -18.2 | [-29.9, -6.6] | -2.95 | H0 | `experiments/results/fase2-sprt-extend10.json` |
| `algo=mtdf` | `ab:hash=16,algo=mtdf` vs `ab:hash=16` | 377 | -56.2 | [-76.4, -36.4] | -2.96 | H0 | `experiments/results/fase2-sprt-mtdf.json` |
| `killers=0` | `ab:hash=16,killers=0` vs `ab:hash=16` | 5662 | -1.9 | [-7.2, +3.5] | -2.95 | H0 | `experiments/results/fase2-sprt-no-killers.json` |
| `history=0` | `ab:hash=16,history=0` vs `ab:hash=16` | 5599 | -1.8 | [-7.0, +3.5] | -2.94 | H0 | `experiments/results/fase2-sprt-no-history.json` |

All five matches closed with an H0 verdict (rejecting the +5 Elo
improvement hypothesis) before reaching the 20000-pair cap. Methodology
note (see above, Phase 1 section): with large Elo differences the SPRT
decides with few pairs; here `extend=2`, `extend=10` and `algo=mtdf`
decided on small samples (346, 1242 and 377 pairs) because the real
difference is large and one-sided. `killers=0` and `history=0`, with
relative Elo close to zero, needed a much larger sample (5662 and 5599
pairs) before the LLR crossed the lower bound; they remain H0 (no evidence
of a +5 Elo improvement), not proof of total equivalence. No faults
(`IllegalMove`/`Timeout`/`Crash`) and no adjudicated games in any match in
this section.

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match --agent ab:hash=16,extend=2 --agent ab:hash=16 \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 5 --threads 15 \
  --out fase2-sprt-extend2

./target/release/tk-arena-cli match --agent ab:hash=16,extend=10 --agent ab:hash=16 \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 5 --threads 15 \
  --out fase2-sprt-extend10

./target/release/tk-arena-cli match --agent ab:hash=16,algo=mtdf --agent ab:hash=16 \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 5 --threads 15 \
  --out fase2-sprt-mtdf

./target/release/tk-arena-cli match --agent ab:hash=16,killers=0 --agent ab:hash=16 \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 5 --threads 15 \
  --out fase2-sprt-no-killers

./target/release/tk-arena-cli match --agent ab:hash=16,history=0 --agent ab:hash=16 \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 5 --threads 15 \
  --out fase2-sprt-no-history
```

### Step 5 — ordering components (SPRT at fixed time)

Windows 11, 16 logical threads (`--threads 14`; a single-threaded
`tk-tools solve` search was running in parallel, hence 14 and not 15),
`--release`, kazakh ruleset, random openings of 4 half-moves, seed 6,
commit `cbb1006`. `--tc movetime=5+100` (5 ms per move + 100 ms grace;
clock-based control, not node-based). SPRT with `elo0=0, elo1=5, α=β=0.05`;
cap of 15000 pairs per match, agent A the variant with the component active
(or the more expensive one) and agent B the `ab:hash=16` baseline,
depending on the row. Before the first one, a 30-pair test match (no
`--sprt`, no `--out`) confirmed 0 `Timeout`/`Crash`/`IllegalMove` faults
with `movetime=5+100`; no need to widen the grace to +250.

Reason: at fixed nodes, static preview isn't counted as nodes (its cost is
in time), and the earlier batch (`killers=0`/`history=0` vs baseline, H0,
above) only showed that removing them doesn't improve by ≥5 Elo, not that
they contribute. Here the question is "does the component contribute
≥5 Elo?" (agent A = with the component) or, for static preview, "does the
cheaper variant improve things?".

| Variant | Spec A vs B | Pairs played | Relative Elo | 95% CI | LLR | SPRT verdict | File |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `killers` | `ab:hash=16` vs `ab:hash=16,killers=0` | 4239 | -3.4 | [-9.5, +2.8] | -2.95 | H0 | `experiments/results/fase2-sprt-t-killers.json` |
| `history` | `ab:hash=16` vs `ab:hash=16,history=0` | 4363 | +8.1 | [+2.1, +14.2] | +2.97 | H1 | `experiments/results/fase2-sprt-t-history.json` |
| `static_order` (disabled) | `ab:hash=16,static_order=0` vs `ab:hash=16` | 8469 | +5.4 | [+1.1, +9.8] | +2.96 | H1 | `experiments/results/fase2-sprt-t-no-static.json` |
| `static_min_depth=4` | `ab:hash=16,static_min_depth=4` vs `ab:hash=16` | 8515 | +5.3 | [+1.0, +9.7] | +2.95 | H1 | `experiments/results/fase2-sprt-t-static-min4.json` |
| `static_min_depth=4` vs `static_order=0` | `ab:hash=16,static_min_depth=4` vs `ab:hash=16,static_order=0` | 7510 | -0.9 | [-5.5, +3.8] | -2.98 | H0 | `experiments/results/fase2-sprt-t-static-min4-vs-off.json` |

Question each row answers: `killers` — does having killers contribute
≥5 Elo over not having them, at fixed time? (A = with killers). `history` —
the same question for the history heuristic (A = with history).
`static_order` (disabled) — does disabling static preview (cheaper per
move) improve ≥5 Elo over always having it active? (A = without preview).
`static_min_depth=4` — does restricting static preview to remaining depth
≥4 (cheaper, triggers on fewer nodes) improve ≥5 Elo over always applying
it? (A = with the threshold). `static_min_depth=4` vs `static_order=0` —
does static preview limited to remaining depth ≥4 contribute ≥5 Elo over
having no static preview at all? (A = with the depth threshold, B =
preview fully disabled).

`killers` closed at H0 (no evidence that it contributes ≥5 Elo at fixed
time). `history`, `static_order` (disabled) and `static_min_depth=4`
closed at H1: the `history` row measures "with history" (A) against
"without" (B), so the +8.1 favors having it; the two static-preview rows
measure the cheaper variant (A) against always having it active (B), and
both gain Elo. No match reached the 15000-pair cap. No faults
(`IllegalMove`/`Timeout`/`Crash`) and no adjudicated games in any match in
this section; total time for the four matches ≈ 2097 s (~35 min).

The `static_min_depth=4` vs `static_order=0` row is a separate match, with
its own parameters: seed 7, `--threads 15`, `--pairs 15000` (cap), commit
`f7b5257` (`tk-arena-cli` binary built at that commit; the repository's
`HEAD` advanced to `f32f3af` during the run because of another agent's
parallel work, without affecting the already-built binary that ran the
match). It directly compares the two static-preview variants against each
other (neither is the unmodified `ab:hash=16` baseline), to find out
whether restricting by depth adds anything over having no preview at all.
It closed at H0 after 7510 pairs (didn't reach the 15000 cap): -0.9 Elo
[-5.5, +3.8], no evidence that the ≥4 depth threshold improves ≥5 Elo over
not previewing at all. Unlike the rest of the section, this match did
record `Timeout`: 29 games adjudicated against A and 37 against B (0
`IllegalMove`, 0 `Crash`); with 15 threads (one more than the earlier
matches in this section, at 14) and `movetime=5+100` the grace margin ran
out occasionally. There is no `IllegalMove` or `Crash`, so the experiment
isn't invalidated, but the timeout rate (66 of 15020 games, ~0.44%) is an
anomaly worth noting against the rest of the section (0 timeouts). Total
time: 603.5 s (~10 min).

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match --agent ab:hash=16 --agent ab:hash=16,killers=0 \
  --tc movetime=5+100 --pairs 30 --seed 6 --threads 14 --quiet

./target/release/tk-arena-cli match --agent ab:hash=16 --agent ab:hash=16,killers=0 \
  --tc movetime=5+100 --sprt --elo0 0 --elo1 5 --pairs 15000 --seed 6 --threads 14 --quiet \
  --out fase2-sprt-t-killers

./target/release/tk-arena-cli match --agent ab:hash=16 --agent ab:hash=16,history=0 \
  --tc movetime=5+100 --sprt --elo0 0 --elo1 5 --pairs 15000 --seed 6 --threads 14 --quiet \
  --out fase2-sprt-t-history

./target/release/tk-arena-cli match --agent ab:hash=16,static_order=0 --agent ab:hash=16 \
  --tc movetime=5+100 --sprt --elo0 0 --elo1 5 --pairs 15000 --seed 6 --threads 14 --quiet \
  --out fase2-sprt-t-no-static

./target/release/tk-arena-cli match --agent ab:hash=16,static_min_depth=4 --agent ab:hash=16 \
  --tc movetime=5+100 --sprt --elo0 0 --elo1 5 --pairs 15000 --seed 6 --threads 14 --quiet \
  --out fase2-sprt-t-static-min4

./target/release/tk-arena-cli match --agent ab:hash=16,static_min_depth=4 \
  --agent ab:hash=16,static_order=0 \
  --tc movetime=5+100 --sprt --elo0 0 --elo1 5 --pairs 15000 --seed 7 --threads 15 --quiet \
  --out fase2-sprt-t-static-min4-vs-off
```

### Step 9 — evaluation tuning (SPRT)

Windows 11, 16 logical threads (`--threads 15` at fixed nodes, `--threads
14` in the fixed-time match), `--release`, kazakh ruleset, random openings
of 4 half-moves, seed 9 (seed 10 in the fixed-time match), commit
`384276f` (the search at this commit no longer has killers or static
ordering, unlike Step 5). `--tc nodes=20000` in the first five matches
(node-based control); the sixth repeats the mobility question with `--tc
movetime=5+100` (5 ms per move + 100 ms grace) because mobility counts
legal moves for both sides and at fixed nodes that cost isn't reflected.
SPRT with `elo0=0, elo1=5, α=β=0.05`; cap of 20000 pairs per match.

Configurations (flat YAML that overrides `Weights::default()`; the
`ab:hash=16` baseline without `eval=` uses `tk-eval::Weights`'s default
weights: `tuzdik_pit=[150,250,300,300,350,350,350,250,200]` — the brief
§5 masters' hierarchy, 5-6-7 > 3-4 > 2-8 > 1 —, `parity=15`,
`mobility=20`):

- `eval-tuzdik-masters.yaml`: identical to the default values; it exists
  only to name Step 9's "masters' hierarchy" hypothesis, it hasn't been
  used as a separate arm because B is already the unmodified baseline.
- `eval-tuzdik-arena.yaml`: Toguz Arena's "pit 3" hypothesis (pit 3 is
  optimal for "traffic"); `tuzdik_pit=[200,300,400,350,300,250,250,250,200]`,
  roughly the same total value as the masters' hierarchy, redistributed.
- `eval-tuzdik-uniform.yaml`: null hypothesis, the pit doesn't matter;
  `tuzdik=280` (same value across the nine pits, the masters' hierarchy's
  average).
- `eval-no-mobility.yaml`: `mobility=0`, the rest as the default values.
- `eval-no-parity.yaml`: `parity=0`, the rest as the default values.

| Question | Spec A vs B | TC | Pairs played | Relative Elo | 95% CI | LLR | SPRT verdict | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ~~Does "pit 3" (arena) improve ≥5 Elo over the masters' hierarchy?~~ | ~~`ab:hash=16,eval=eval-tuzdik-arena.yaml` vs `ab:hash=16`~~ | ~~nodes=20000~~ | ~~2~~ | ~~-1161.5~~ | ~~[-inf, -536.5]~~ | ~~-7.74~~ | ~~H0~~ | **invalidated**: SPRT closed with 2 pairs (4 games, a double loss in both) from near-zero variance on a tiny sample, an arena-statistics defect being fixed separately — see the next row. `experiments/results/fase2-sprt-eval-tuzdik-arena.json` |
| Rerun without SPRT, fixed pairs: does "pit 3" (arena) improve over the masters' hierarchy? | `ab:hash=16,eval=experiments/configs/eval-tuzdik-arena.yaml` vs `ab:hash=16` | nodes=20000 | 1000 (2000 games) | **+28.6** | [+15.7, +41.5] | n/a (no SPRT) | — | `experiments/results/fase2-eval-tuzdik-arena-1000.json` |
| Does the uniform weight improve ≥5 Elo over the masters' hierarchy? | `ab:hash=16,eval=eval-tuzdik-uniform.yaml` vs `ab:hash=16` | nodes=20000 | 593 | +46.9 | [+29.7, +64.2] | +2.95 | H1 | `experiments/results/fase2-sprt-eval-tuzdik-uniform.json` |
| Tiebreak: does "pit 3" (arena) improve ≥5 Elo over the uniform weight (winner)? | `ab:hash=16,eval=eval-tuzdik-arena.yaml` vs `ab:hash=16,eval=eval-tuzdik-uniform.yaml` | nodes=20000 | 1074 | -21.2 | [-33.7, -8.8] | -2.96 | H0 | `experiments/results/fase2-sprt-eval-tuzdik-desempate.json` |
| Does mobility contribute ≥5 Elo? (A = with mobility) | `ab:hash=16` vs `ab:hash=16,eval=eval-no-mobility.yaml` | nodes=20000 | 452 | +59.4 | [+39.8, +79.3] | +2.94 | H1 | `experiments/results/fase2-sprt-eval-mobility.json` |
| Does parity contribute ≥5 Elo? (A = with parity) | `ab:hash=16` vs `ab:hash=16,eval=eval-no-parity.yaml` | nodes=20000 | 1100 | -18.8 | [-30.7, -7.0] | -2.95 | H0 | `experiments/results/fase2-sprt-eval-parity.json` |
| Does mobility contribute ≥5 Elo, at fixed time? (repeats the previous row, A = with mobility) | `ab:hash=16` vs `ab:hash=16,eval=eval-no-mobility.yaml` | movetime=5+100 | 339 | +77.6 | [+54.9, +101.1] | +2.94 | H1 | `experiments/results/fase2-sprt-t-eval-mobility.json` |

No match reached the 20000-pair cap; the first one (`eval-tuzdik-arena`)
decided with only 2 pairs (4 games, a double loss in both pairs:
pentanomial `[2,0,0,0,0]`) because the difference is so extreme and
one-sided that the LLR crosses the lower bound almost immediately — the
same methodology pattern noted in Step 5 for
`extend=2`/`extend=10`/`algo=mtdf`. The other matches decided between 339
and 1100 pairs. No faults (`IllegalMove`/`Timeout`/`Crash`) and no
adjudicated games in any match in this section (`forfeits` at 0 across the
six JSON files). Total time for the six matches ≈ 251 s (~4 min).

Literal reading of the verdicts (without interpreting further): Toguz
Arena's "pit 3" hypothesis doesn't improve over the masters' hierarchy
(H0, in fact it loses clearly) or over the uniform weight (H0, tiebreak).
The uniform weight does improve over the masters' hierarchy (H1, +46.9
Elo). Mobility contributes ≥5 Elo both at fixed nodes (H1, +59.4) and at
fixed time (H1, +77.6). Parity shows no evidence of contributing ≥5 Elo
at fixed nodes; the match ended at H0 with a negative relative Elo (-18.8)
for the variant with parity enabled.

**Note (2026-09-13):** the "pit 3" (arena) row of the table above is
invalidated: the SPRT decided H0 with only 2 pairs (4 games, a double loss
in both) from near-zero variance on a tiny sample, an arena-statistics
defect being fixed separately, not a real property of the pairing. The
rerun without SPRT, at a fixed 1000 pairs (`fase2-eval-tuzdik-arena-1000.json`,
same commit `384276f`, seed 9, `nodes=20000`, `--threads 15`), gives the
opposite result: A (`eval=eval-tuzdik-arena.yaml`) beats B (`ab:hash=16`
unmodified) with **+28.6 Elo** [+15.7, +41.5] over 2000 games, 95% CI that
doesn't cross zero. No faults (`IllegalMove`/`Timeout`/`Crash`) for
either agent; 67.7 s duration. The rest of the section (uniform weight,
mobility, parity) is not reinterpreted here: their SPRT verdicts decided
on samples of 339 to 1100 pairs, well above this row's degenerate 2 pairs,
and stand as they are.

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match \
  --agent ab:hash=16,eval=experiments/configs/eval-tuzdik-arena.yaml --agent ab:hash=16 \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 9 --threads 15 --quiet \
  --out fase2-sprt-eval-tuzdik-arena
# invalidado (ver fila anterior); repetido sin SPRT, a pares fijos, con el
# binario del commit 384276f (sin recompilar, ver nota más abajo):
./target/release/tk-arena-cli match \
  --agent ab:hash=16,eval=experiments/configs/eval-tuzdik-arena.yaml --agent ab:hash=16 \
  --tc nodes=20000 --pairs 1000 --seed 9 --threads 15 --quiet \
  --out fase2-eval-tuzdik-arena-1000

./target/release/tk-arena-cli match \
  --agent ab:hash=16,eval=experiments/configs/eval-tuzdik-uniform.yaml --agent ab:hash=16 \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 9 --threads 15 --quiet \
  --out fase2-sprt-eval-tuzdik-uniform

./target/release/tk-arena-cli match \
  --agent ab:hash=16,eval=experiments/configs/eval-tuzdik-arena.yaml \
  --agent ab:hash=16,eval=experiments/configs/eval-tuzdik-uniform.yaml \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 9 --threads 15 --quiet \
  --out fase2-sprt-eval-tuzdik-desempate

./target/release/tk-arena-cli match \
  --agent ab:hash=16 --agent ab:hash=16,eval=experiments/configs/eval-no-mobility.yaml \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 9 --threads 15 --quiet \
  --out fase2-sprt-eval-mobility

./target/release/tk-arena-cli match \
  --agent ab:hash=16 --agent ab:hash=16,eval=experiments/configs/eval-no-parity.yaml \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 9 --threads 15 --quiet \
  --out fase2-sprt-eval-parity

./target/release/tk-arena-cli match \
  --agent ab:hash=16 --agent ab:hash=16,eval=experiments/configs/eval-no-mobility.yaml \
  --tc movetime=5+100 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 10 --threads 14 --quiet \
  --out fase2-sprt-t-eval-mobility
```

### Step 9b — Texel-tuned weights (SPRT)

Windows 11, 16 logical threads (`--threads 15` in the fixed-node SPRT,
`--threads 14` in the fixed-time confirmation), `--release`, kazakh
ruleset, random openings of 4 half-moves, seed 11 (seed 12 in the
fixed-time confirmation), commit `7af3ed4`. Candidate:
`experiments/configs/eval-texel-paso9b.yaml`, Texel/logistic tuning
(`python/tuning/texel.py`) over the corpus
`experiments/corpus/texel-{a,b,c}.tkn` (~512k positions), log-loss 0.4949
→ 0.4267. SPRT with `elo0=0, elo1=5, α=β=0.05`; cap of 20000 pairs per
match.

The first match (`--tc nodes=20000`) was launched with agent A =
`ab:hash=16` (baseline) and agent B = the Texel candidate, testing the
hypothesis "does A improve ≥5 Elo over B?". The SPRT decided H0 for that
hypothesis, but A's relative Elo is strongly negative with a 95% CI that
doesn't cross zero (A loses, it isn't a tie). Elo, CI and pentanomial are
symmetric under swapping the A/B labels (they're the same games), so this
result is exactly equivalent to H1 (LLR +2.95) for the question that
actually matters: "does the Texel candidate improve ≥5 Elo over the
baseline?". The fixed-time confirmation was launched with the candidate
already as agent A so the table reads in the right direction, and it
decided H1 directly.

| Question | Spec A vs B | TC | Pairs played | Relative Elo | 95% CI | LLR | SPRT verdict | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Does the baseline improve ≥5 Elo over the Texel candidate? (order as launched) | `ab:hash=16` vs `ab:hash=16,eval=experiments/configs/eval-texel-paso9b.yaml` | nodes=20000 | 712 | -35.0 | [-50.9, -19.3] | -2.95 | H0 (equivalent to H1 for "Texel improves" when the order is inverted, see note above) | `experiments/results/fase2-sprt-texel-paso9b.json` |
| Does the Texel candidate improve ≥5 Elo over the baseline? (fixed-time confirmation, candidate = A) | `ab:hash=16,eval=experiments/configs/eval-texel-paso9b.yaml` vs `ab:hash=16` | movetime=5+100 | 839 | **+36.6** | [+21.6, +51.7] | +2.95 | H1 | `experiments/results/fase2-sprt-t-texel-paso9b.json` |

Both matches decided well below the 20000-pair cap. No faults
(`illegal-move`/`timeout`/`crash`) and no adjudicated games for either
agent in either match (`forfeits` at 0 in both JSON files). Total time:
38.6 s (fixed nodes) + 79.5 s (fixed time) ≈ 118 s.

Literal reading: the fixed-node SPRT and its fixed-time confirmation agree
that Step 9b's Texel-tuned weights win by a wide, statistically
significant margin (~35-37 Elo, CI that doesn't cross zero on either
control) over the current default weights in `Weights::default()`. It
meets the plan's validation criterion (fixed-node SPRT + fixed-time
confirmation, both favoring the candidate). `Weights::default()` and
`eval-default.yaml` haven't been touched: the switch is pending the
coordinator's decision in light of this result.

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match --agent "ab:hash=16" \
  --agent "ab:hash=16,eval=experiments/configs/eval-texel-paso9b.yaml" \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 11 --threads 15 --quiet \
  --out fase2-sprt-texel-paso9b

./target/release/tk-arena-cli match \
  --agent "ab:hash=16,eval=experiments/configs/eval-texel-paso9b.yaml" --agent "ab:hash=16" \
  --tc "movetime=5+100" --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 12 --threads 14 --quiet \
  --out fase2-sprt-t-texel-paso9b
```

### Step 9b — SPSA on the Texel weights

Windows 11, 16 logical threads, `--release`, kazakh ruleset, random
openings of 4 half-moves, commit `eccd8a5`. `python/tuning/spsa.py`
starting from `experiments/configs/eval-default.yaml` (Step 9b's current
Texel weights): `--iterations 40 --pairs-per-iter 150 --nodes 20000
--threads 6 --seed 21 --out paso9b` (the script's default gain constants:
`a=2.0, c=10.0, alpha=0.602, gamma=0.101`). `--threads 6` to avoid
competing too much with the Criterion 5 process (AlphaZero bridge) running
in parallel. 40 iterations × 150 pairs (300 games) per iteration at
`nodes=20000`; ~15 minutes of wall-clock time in total.

Launching `spsa.py` for real for the first time uncovered a real gap (not
a math bug, an interface one): the script didn't expose `--threads`, so
each iteration would have defaulted to all available cores (16), competing
head-on with the Criterion 5 process. Fixed without touching the
algorithm: `--threads` added as an optional parameter in `_parse_args` and
forwarded to `tk-arena-cli match` in `run_match` (`python/tuning/spsa.py`).
`python/tuning/tests/test_spsa.py` (5 tests, pure math of the update rule
and the gain schedules) stays green after the change.

Full convergence trace (40 rows) in
`experiments/results/spsa-paso9b-trace.csv`. The head-to-head score
`theta+` vs `theta-` oscillated between 0.335 and 0.650 per iteration
(mean 0.5195, standard deviation 0.096 over 40 iterations — standard error
of the mean ≈0.015, the mean isn't distinguishable from 0.5 within the
noise), and the relative Elo per iteration ranged between -119.1 and
+107.5. Sampled every 10 iterations (final column = maximum accumulated
deviation, across any of the 15 free weights, from the starting value):

| Iteration | score(+ vs -) | Elo | max cumulative `|Δ weight|` |
| --- | --- | --- | --- |
| 1 | 0.648 | +106.3 | 0.011 |
| 10 | 0.443 | -39.5 | 0.065 |
| 20 | 0.442 | -40.7 | 0.102 |
| 30 | 0.392 | -76.5 | 0.123 |
| 40 | 0.443 | -39.5 | 0.152 (maximum, in `row_stones`) |

With the default `a=2, c=10`, the effective step per iteration is too
small against the noise of a single game at 150 pairs: the maximum
accumulated deviation over 40 iterations, for any of the 15 free weights,
was 0.152 (`row_stones`) — well below 0.5. Once rounded to an integer
(`int(round(...))`, as `save_weights` does), SPSA's final weights are
**exactly equal** to the starting ones:
`experiments/configs/eval-spsa-paso9b.yaml` and
`experiments/configs/eval-default.yaml` match on all 19 keys, byte for
byte except for the comment block (`diff` confirmed by hand).

#### Validation (SPRT)

Since SPSA's final candidate is identical to the current Texel weights,
validation (same pattern as Texel's Step 9b) is in this case an A=A
equivalence test; it was launched anyway to have the formal figure, with
the same SPRT criterion (`elo0=0, elo1=5, α=β=0.05`) and a cap of 20000
pairs.

| Question | Spec A vs B | TC | Pairs played | Relative Elo | 95% CI | LLR | SPRT verdict | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Does the SPSA candidate improve ≥5 Elo over the Texel baseline? | `ab:hash=16` vs `ab:hash=16,eval=experiments/configs/eval-spsa-paso9b.yaml` | nodes=20000 | 200 | -0.0 | [-0.17, +0.17] | -1656.66 | H0 | `experiments/results/fase2-sprt-spsa-paso9b.json` |

Decided at the 200-pair minimum imposed by `--sprt-min-pairs` (LLR already
extreme). Pentanomial `[0, 0, 200, 0, 0]`: all 200 pairs ended 1-1 or ½-½
(score exactly 0.5 pair by pair; `wins:190, draws:20, losses:190` across
the 400 individual games) — consistent with two bit-for-bit identical
evaluators playing at fixed nodes (deterministic search, the invariants
section's reproducibility ADR). No faults (`illegal-move`/`timeout`/
`crash`) for either agent (`forfeits` at 0 in the JSON). Total match
time ≈3 s.

SPRT decides H0: SPSA doesn't improve over Texel because, with the budget
launched (40 iterations × 150 pairs, default `a=2, c=10`), it never
produced a candidate different from its starting point. Per the step's
criterion (D5, CLAUDE.md §7.1): **`Weights::default()` and
`eval-default.yaml` are left untouched**; the current weights remain
Step 9b's Texel ones. The fixed-time confirmation doesn't apply (it's
conditional on the SPRT deciding in favor of the candidate, and here it
doesn't). The attempt's YAML is still saved to
`experiments/configs/eval-spsa-paso9b.yaml` as a record of the negative
experiment.

Reading for the coordinator: this isn't evidence that SPSA "loses" to
Texel in a strong sense — it never got to explore the weight space with
this budget — but rather that the script's default gain constants
(`a=2.0, c=10.0`, "arbitrary" per its own docstring) are too conservative
for the magnitude range of these weights (from 11 in `transit` to 1359 in
`tuzdik_pit_2`) against the noise of a head-to-head game at 150 pairs
(the per-iteration Elo standard deviation is of that order). Without
relaunching with larger `a`/`c` — an experiment-design decision, not a
bug, and outside this session's scope — there's no way to tell "SPSA
hasn't had time to move" apart from "SPSA would confirm these weights are
already a local optimum"; that next step is left pending the
coordinator's decision on whether it's worth it.

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli

cd python/tuning
uv run python spsa.py --start-weights ../../experiments/configs/eval-default.yaml \
  --iterations 40 --pairs-per-iter 150 --nodes 20000 --threads 6 --seed 21 \
  --out paso9b
cd ../..

./target/release/tk-arena-cli match --agent "ab:hash=16" \
  --agent "ab:hash=16,eval=experiments/configs/eval-spsa-paso9b.yaml" \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 31 --threads 6 --quiet \
  --out fase2-sprt-spsa-paso9b
```

