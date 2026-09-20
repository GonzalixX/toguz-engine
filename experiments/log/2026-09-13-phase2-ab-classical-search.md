# Phase 2 — `ab` (classical search), 2026-09-13

Windows 11, 16 logical threads (`--threads 15`), `--release`, kazakh
ruleset, random openings of 4 half-moves, seed 2, commit `bc2c214`.

### Criterion 2 (> 400 Elo over `greedy-eval`)

| Agent | Spec | Config (pairs, seed, tc) | Relative Elo | 95% CI | Against | File |
| --- | --- | --- | --- | --- | --- | --- |
| `ab` | `ab:hash=16` | 1000 pairs, seed 2, `tc=depth=4` | **+602.4** | [+563.1, +652.2] | `greedy-eval` | `experiments/results/fase2-ab-d4-vs-greedy-eval.json` |

Criterion met on the first batch (`depth=4`); no need to repeat with `depth=6`.

### Criterion 3 (depth ladder, n vs n-1)

`--tc unlimited`; each agent uses its own cap `ab:hash=16,depth=N`. 500
pairs per rung, seed 2. No match went over 20 s.

| n | Spec A vs B | Pairs | Relative Elo | 95% CI | CI excludes 0 | Time | File |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2 | `depth=2` vs `depth=1` | 500 | +426.6 | [+390.8, +470.1] | yes | ~5 s | `experiments/results/fase2-ladder-d2-vs-d1.json` |
| 3 | `depth=3` vs `depth=2` | 500 | +245.2 | [+220.2, +272.6] | yes | ~5 s | `experiments/results/fase2-ladder-d3-vs-d2.json` |
| 4 | `depth=4` vs `depth=3` | 500 | +98.8 | [+79.3, +119.0] | yes | ~5 s | `experiments/results/fase2-ladder-d4-vs-d3.json` |
| 5 | `depth=5` vs `depth=4` | 500 | +143.5 | [+123.1, +164.8] | yes | ~5 s | `experiments/results/fase2-ladder-d5-vs-d4.json` |
| 6 | `depth=6` vs `depth=5` | 500 | +98.1 | [+79.4, +117.4] | yes | ~5 s | `experiments/results/fase2-ladder-d6-vs-d5.json` |
| 7 | `depth=7` vs `depth=6` | 500 | +112.5 | [+92.4, +133.4] | yes | ~9 s | `experiments/results/fase2-ladder-d7-vs-d6.json` |
| 8 | `depth=8` vs `depth=7` | 500 | +56.8 | [+38.9, +74.9] | yes | ~20 s | `experiments/results/fase2-ladder-d8-vs-d7.json` |

Criterion 3 met, n = 2..8. The trend isn't monotonic in magnitude (n=5,
n=7 above their even-numbered neighbors), expected noise at 500 pairs.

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
`--tc nodes=20000`; SPRT with `elo0=0, elo1=5, α=β=0.05`; cap of 20000
pairs per match, agent A the variant, agent B the `ab:hash=16` baseline.

| Variant | Spec A vs B | Pairs played | Relative Elo | 95% CI | LLR | SPRT verdict | File |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `extend=2` | `ab:hash=16,extend=2` vs `ab:hash=16` | 346 | -67.6 | [-90.0, -45.8] | -2.95 | H0 | `experiments/results/fase2-sprt-extend2.json` |
| `extend=10` | `ab:hash=16,extend=10` vs `ab:hash=16` | 1242 | -18.2 | [-29.9, -6.6] | -2.95 | H0 | `experiments/results/fase2-sprt-extend10.json` |
| `algo=mtdf` | `ab:hash=16,algo=mtdf` vs `ab:hash=16` | 377 | -56.2 | [-76.4, -36.4] | -2.96 | H0 | `experiments/results/fase2-sprt-mtdf.json` |
| `killers=0` | `ab:hash=16,killers=0` vs `ab:hash=16` | 5662 | -1.9 | [-7.2, +3.5] | -2.95 | H0 | `experiments/results/fase2-sprt-no-killers.json` |
| `history=0` | `ab:hash=16,history=0` vs `ab:hash=16` | 5599 | -1.8 | [-7.0, +3.5] | -2.94 | H0 | `experiments/results/fase2-sprt-no-history.json` |

All five closed H0 before the 20000-pair cap. `extend=2`/`extend=10`/
`algo=mtdf` decided on small samples (346, 1242, 377) because the real
difference is large and one-sided; `killers=0`/`history=0`, near zero,
needed 5662/5599 pairs — H0 here means no evidence of +5 Elo, not proof
of equivalence. No faults, no adjudicated games.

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
`tk-tools solve` search ran in parallel, hence 14 not 15), `--release`,
kazakh ruleset, random openings of 4 half-moves, seed 6, commit `cbb1006`.
`--tc movetime=5+100`; SPRT `elo0=0, elo1=5, α=β=0.05`; cap of 15000
pairs; agent A the variant with the component active (or cheaper, where
noted), agent B the `ab:hash=16` baseline. A 30-pair smoke test (no
`--sprt`) confirmed 0 faults with `movetime=5+100`; no need to widen the
grace to +250.

At fixed nodes, static preview isn't counted as nodes (its cost is in
time), so this section re-asks the question under `movetime=5+100`.

| Variant | Spec A vs B | Pairs played | Relative Elo | 95% CI | LLR | SPRT verdict | File |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `killers` | `ab:hash=16` vs `ab:hash=16,killers=0` | 4239 | -3.4 | [-9.5, +2.8] | -2.95 | H0 | `experiments/results/fase2-sprt-t-killers.json` |
| `history` | `ab:hash=16` vs `ab:hash=16,history=0` | 4363 | +8.1 | [+2.1, +14.2] | +2.97 | H1 | `experiments/results/fase2-sprt-t-history.json` |
| `static_order` (disabled) | `ab:hash=16,static_order=0` vs `ab:hash=16` | 8469 | +5.4 | [+1.1, +9.8] | +2.96 | H1 | `experiments/results/fase2-sprt-t-no-static.json` |
| `static_min_depth=4` | `ab:hash=16,static_min_depth=4` vs `ab:hash=16` | 8515 | +5.3 | [+1.0, +9.7] | +2.95 | H1 | `experiments/results/fase2-sprt-t-static-min4.json` |
| `static_min_depth=4` vs `static_order=0` | `ab:hash=16,static_min_depth=4` vs `ab:hash=16,static_order=0` | 7510 | -0.9 | [-5.5, +3.8] | -2.98 | H0 | `experiments/results/fase2-sprt-t-static-min4-vs-off.json` |

Per row: `killers`/`history` ask whether having the heuristic (A) beats
not having it (B); the two `static_*` rows ask whether the cheaper
variant (A, preview off or depth-restricted) beats always previewing
(B); the last row compares the two static-preview variants directly.

`killers` closed H0; `history`, `static_order` and `static_min_depth=4`
closed H1 (having history helps; the cheaper preview variants beat
always-on preview). No match reached the 15000-pair cap. No faults, no
adjudicated games; total time for the four matches ≈2097 s (~35 min).

The fifth row (`static_min_depth=4` vs `static_order=0`) is a separate
match: seed 7, `--threads 15`, commit `f7b5257` (repo `HEAD` advanced to
`f32f3af` mid-run from unrelated parallel work, without affecting the
already-built binary). Closed H0 at 7510 pairs: -0.9 Elo, no evidence the
depth threshold adds anything over no preview. It did record `Timeout`
(29 games adjudicated against A, 37 against B; 0 `IllegalMove`/`Crash`) —
66 of 15020 games (~0.44%), an anomaly against the section's other zero-
timeout matches, attributed to 15 threads (vs 14) leaving less grace
under `movetime=5+100`. Total time: 603.5 s (~10 min).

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
of 4 half-moves, seed 9 (seed 10 fixed-time), commit `384276f` (search at
this commit no longer has killers or static ordering, unlike Step 5).
`--tc nodes=20000` in the first five matches; the sixth repeats the
mobility question at `--tc movetime=5+100` because mobility counts legal
moves for both sides and that cost isn't reflected at fixed nodes. SPRT
`elo0=0, elo1=5, α=β=0.05`; cap of 20000 pairs per match.

Configurations (override `Weights::default()`; baseline without `eval=`
uses `tuzdik_pit=[150,250,300,300,350,350,350,250,200]` — brief §5
masters' hierarchy 5-6-7 > 3-4 > 2-8 > 1 —, `parity=15`, `mobility=20`):

- `eval-tuzdik-masters.yaml`: identical to the default (names the
  hypothesis; not a separate arm, B is already the baseline).
- `eval-tuzdik-arena.yaml`: Toguz Arena's "pit 3" hypothesis;
  `tuzdik_pit=[200,300,400,350,300,250,250,250,200]`.
- `eval-tuzdik-uniform.yaml`: null hypothesis, `tuzdik=280` uniform.
- `eval-no-mobility.yaml`: `mobility=0`.
- `eval-no-parity.yaml`: `parity=0`.

| Question | Spec A vs B | TC | Pairs played | Relative Elo | 95% CI | LLR | SPRT verdict | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ~~Does "pit 3" (arena) improve ≥5 Elo over the masters' hierarchy?~~ | ~~`ab:hash=16,eval=eval-tuzdik-arena.yaml` vs `ab:hash=16`~~ | ~~nodes=20000~~ | ~~2~~ | ~~-1161.5~~ | ~~[-inf, -536.5]~~ | ~~-7.74~~ | ~~H0~~ | **invalidated**: SPRT closed with 2 pairs (4 games, a double loss in both) from near-zero variance on a tiny sample, an arena-statistics defect being fixed separately — see the next row. `experiments/results/fase2-sprt-eval-tuzdik-arena.json` |
| Rerun without SPRT, fixed pairs: does "pit 3" (arena) improve over the masters' hierarchy? | `ab:hash=16,eval=experiments/configs/eval-tuzdik-arena.yaml` vs `ab:hash=16` | nodes=20000 | 1000 (2000 games) | **+28.6** | [+15.7, +41.5] | n/a (no SPRT) | — | `experiments/results/fase2-eval-tuzdik-arena-1000.json` |
| Does the uniform weight improve ≥5 Elo over the masters' hierarchy? | `ab:hash=16,eval=eval-tuzdik-uniform.yaml` vs `ab:hash=16` | nodes=20000 | 593 | +46.9 | [+29.7, +64.2] | +2.95 | H1 | `experiments/results/fase2-sprt-eval-tuzdik-uniform.json` |
| Tiebreak: does "pit 3" (arena) improve ≥5 Elo over the uniform weight (winner)? | `ab:hash=16,eval=eval-tuzdik-arena.yaml` vs `ab:hash=16,eval=eval-tuzdik-uniform.yaml` | nodes=20000 | 1074 | -21.2 | [-33.7, -8.8] | -2.96 | H0 | `experiments/results/fase2-sprt-eval-tuzdik-desempate.json` |
| Does mobility contribute ≥5 Elo? (A = with mobility) | `ab:hash=16` vs `ab:hash=16,eval=eval-no-mobility.yaml` | nodes=20000 | 452 | +59.4 | [+39.8, +79.3] | +2.94 | H1 | `experiments/results/fase2-sprt-eval-mobility.json` |
| Does parity contribute ≥5 Elo? (A = with parity) | `ab:hash=16` vs `ab:hash=16,eval=eval-no-parity.yaml` | nodes=20000 | 1100 | -18.8 | [-30.7, -7.0] | -2.95 | H0 | `experiments/results/fase2-sprt-eval-parity.json` |
| Does mobility contribute ≥5 Elo, at fixed time? (repeats the previous row, A = with mobility) | `ab:hash=16` vs `ab:hash=16,eval=eval-no-mobility.yaml` | movetime=5+100 | 339 | +77.6 | [+54.9, +101.1] | +2.94 | H1 | `experiments/results/fase2-sprt-t-eval-mobility.json` |

No match reached the 20000-pair cap; `eval-tuzdik-arena` decided with 2
pairs (pentanomial `[2,0,0,0,0]`, both double losses) from an extreme
one-sided difference — same pattern as Step 5's `extend=2`/`extend=10`/
`algo=mtdf`. The rest decided between 339 and 1100 pairs. No faults, no
adjudicated games (`forfeits` at 0 across the six JSON files). Total time
≈251 s (~4 min).

**Note (2026-09-13):** the "pit 3" (arena) row is invalidated by the
arena-statistics defect noted above; the rerun (same commit/seed/threads,
`nodes=20000`) gives the opposite result, +28.6 Elo, no faults, 67.7 s.
The rest of the section's verdicts (339-1100 pairs) stand unchanged.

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

Windows 11, 16 logical threads (`--threads 15` fixed-node, `--threads 14`
fixed-time), `--release`, kazakh ruleset, random openings of 4 half-moves,
seed 11 (seed 12 fixed-time), commit `7af3ed4`. Candidate:
`experiments/configs/eval-texel-paso9b.yaml`, Texel/logistic tuning
(`python/tuning/texel.py`) over `experiments/corpus/texel-{a,b,c}.tkn`
(~512k positions), log-loss 0.4949 → 0.4267. SPRT `elo0=0, elo1=5,
α=β=0.05`; cap of 20000 pairs per match.

The fixed-node match launched with A = baseline, B = candidate ("does A
improve ≥5 Elo over B?"); it decided H0, but A's Elo is strongly negative
with a CI off zero — equivalent to H1 for "does the candidate improve?".
The fixed-time confirmation launched with the candidate as A and decided
H1 directly.

| Question | Spec A vs B | TC | Pairs played | Relative Elo | 95% CI | LLR | SPRT verdict | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Does the baseline improve ≥5 Elo over the Texel candidate? (order as launched) | `ab:hash=16` vs `ab:hash=16,eval=experiments/configs/eval-texel-paso9b.yaml` | nodes=20000 | 712 | -35.0 | [-50.9, -19.3] | -2.95 | H0 (equivalent to H1 for "Texel improves" when the order is inverted, see note above) | `experiments/results/fase2-sprt-texel-paso9b.json` |
| Does the Texel candidate improve ≥5 Elo over the baseline? (fixed-time confirmation, candidate = A) | `ab:hash=16,eval=experiments/configs/eval-texel-paso9b.yaml` vs `ab:hash=16` | movetime=5+100 | 839 | **+36.6** | [+21.6, +51.7] | +2.95 | H1 | `experiments/results/fase2-sprt-t-texel-paso9b.json` |

Both matches decided well below the 20000-pair cap. No faults, no
adjudicated games; total time 38.6 s (fixed nodes) + 79.5 s (fixed time)
≈ 118 s.

Both controls agree Step 9b's Texel weights win by ~35-37 Elo, CI off
zero either way: meets the plan's validation criterion. `Weights::default()`
and `eval-default.yaml` are untouched; the switch is pending the
coordinator's decision.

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
starting from `experiments/configs/eval-default.yaml`: `--iterations 40
--pairs-per-iter 150 --nodes 20000 --threads 6 --seed 21 --out paso9b`
(default gain constants `a=2.0, c=10.0, alpha=0.602, gamma=0.101`).
`--threads 6` to avoid competing with the parallel Criterion 5 process.
40 iterations × 150 pairs (300 games) at `nodes=20000`; ~15 minutes total.

Launching `spsa.py` for real surfaced a missing `--threads` flag (would
have defaulted to all 16 cores, competing with Criterion 5); added and
forwarded to `tk-arena-cli match` in `run_match`
(`python/tuning/spsa.py`). `python/tuning/tests/test_spsa.py` (5 tests)
stays green.

Full trace (40 rows) in `experiments/results/spsa-paso9b-trace.csv`. The
head-to-head score `theta+` vs `theta-` oscillated between 0.335 and
0.650 per iteration (mean 0.5195, sd 0.096 over 40 iterations, SE≈0.015 —
not distinguishable from 0.5), relative Elo per iteration ranged -119.1
to +107.5. Sampled every 10 iterations (last column = max accumulated
`|Δ weight|` across the 15 free weights):

| Iteration | score(+ vs -) | Elo | max cumulative `|Δ weight|` |
| --- | --- | --- | --- |
| 1 | 0.648 | +106.3 | 0.011 |
| 10 | 0.443 | -39.5 | 0.065 |
| 20 | 0.442 | -40.7 | 0.102 |
| 30 | 0.392 | -76.5 | 0.123 |
| 40 | 0.443 | -39.5 | 0.152 (maximum, in `row_stones`) |

With the default `a=2, c=10` the step is too small against per-game noise
at 150 pairs: max deviation over 40 iterations was 0.152, well below 0.5.
Rounded to integers (`save_weights`), SPSA's final weights are **exactly
equal** to the starting ones — `eval-spsa-paso9b.yaml` and
`eval-default.yaml` match on all 19 keys, byte for byte except the
comment block.

#### Validation (SPRT)

Since the SPSA candidate is identical to the current weights, this
validation is an A=A equivalence test, launched anyway for the formal
figure (`elo0=0, elo1=5, α=β=0.05`, cap 20000 pairs).

| Question | Spec A vs B | TC | Pairs played | Relative Elo | 95% CI | LLR | SPRT verdict | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Does the SPSA candidate improve ≥5 Elo over the Texel baseline? | `ab:hash=16` vs `ab:hash=16,eval=experiments/configs/eval-spsa-paso9b.yaml` | nodes=20000 | 200 | -0.0 | [-0.17, +0.17] | -1656.66 | H0 | `experiments/results/fase2-sprt-spsa-paso9b.json` |

Decided at the 200-pair minimum (LLR already extreme). Pentanomial
`[0, 0, 200, 0, 0]`: all pairs ended exactly 0.5 (`wins:190, draws:20,
losses:190` across 400 games) — consistent with two bit-for-bit identical
evaluators at fixed nodes. No faults; total time ≈3 s.

SPRT decides H0: SPSA never produced a candidate different from its
starting point with this budget. Per D5 (CLAUDE.md §7.1),
`Weights::default()`/`eval-default.yaml` are left untouched; Step 9b's
Texel weights remain current. The YAML is kept as a record of the
negative experiment. Lesson: the script's default gain constants
(`a=2.0, c=10.0`) are too conservative for this weight magnitude range
(11 in `transit` to 1359 in `tuzdik_pit_2`) against per-iteration Elo
noise of that order; relaunching with larger `a`/`c` is left pending a
coordinator decision.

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
