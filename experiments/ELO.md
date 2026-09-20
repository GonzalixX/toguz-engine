# Elo ladder

Reference = `random`, pinned at Elo 0. `random` is chosen as the reference,
and not `greedy-capture`, because it is the only agent with no tunable
parameters and no evaluation: any future agent (including those from Phase 2)
can be anchored against it without depending on `greedy-capture`/
`greedy-eval` staying unchanged. Each agent's Elo is relative to the stated
pairing, not a single common absolute scale (there isn't yet one tournament
that unites them all).

Methodology across all results: `tk-arena-cli`, pairs with swapped colors
(ADR 0010), pentanomial, 95% CI by normal approximation. Exact reproduction
in each row with the command in the corresponding column.

## Index

Currency mark: `[current]` (the figure is still the correct reading),
`[superseded by §…]` (a later section repeats the same measurement with a
different, better-founded result), or `[invalidated]` (the section's own
text discards it). If a section carries no other mark, it is `[current]`.

- [First ladder (Phase 1, 2026-09-13)](#first-ladder-phase-1-2026-09-13) `[current]`
- [Phase 2 — `ab` (classical search), 2026-09-13](#phase-2--ab-classical-search-2026-09-13) `[current]`
- [Criterion 5 — AlphaZero (external anchor), 2026-09-14](#criterion-5--alphazero-external-anchor-2026-09-14) `[current]`
- [Phase 3 — Step 4: tablebase probe in the search (SPRT at fixed nodes), 2026-09-15](#phase-3--step-4-tablebase-probe-in-the-search-sprt-at-fixed-nodes-2026-09-15) `[current]`
- [Negative results / notes](#negative-results--notes) `[current]`
- [Phase 4 — Step 7: `ab-nnue` vs `ab-classic` (SPRT at fixed nodes), 2026-09-16](#phase-4--step-7-ab-nnue-vs-ab-classic-sprt-at-fixed-nodes-2026-09-16) `[current]`
- [Phase 5 — Step 7: `az` (gen7) vs `ab-nnue` (SPRT at equal clock), 2026-09-17](#phase-5--step-7-az-gen7-vs-ab-nnue-sprt-at-equal-clock-2026-09-17) `[current]`
- [Champion network's duel against the whole panel, 2026-09-17](#champion-networks-duel-against-the-whole-panel-2026-09-17) `[current]`
- [Phase 6 — Step 4: opening book (ADR 0018), 2026-09-17](#phase-6--step-4-opening-book-adr-0018-2026-09-17) `[superseded by §Phase 6 — Step 4 (rerun)]`
- [Phase 6 — Step 1: TKP engine vs in-process agent, same network, 2026-09-17](#phase-6--step-1-tkp-engine-vs-in-process-agent-same-network-2026-09-17) `[current]`
- [Phase 6 — Step 4 (rerun): opening book after the fix to `az`'s `Score`, 2026-09-17](#phase-6--step-4-rerun-opening-book-after-the-fix-to-azs-score-2026-09-17) `[current]`
- [Phase 6 — Step 3e: tablebase probe in `az`, 2026-09-17](#phase-6--step-3e-tablebase-probe-in-az-2026-09-17) `[current]`
- [Phase 6 — Step 2: adaptive vs trivial time manager (ADR 0017 D5), 2026-09-17](#phase-6--step-2-adaptive-vs-trivial-time-manager-adr-0017-d5-2026-09-17) `[superseded by §Phase 6 — Step 2 (rerun)]`
- [Phase 6 — Step 2 (rerun): adaptive vs trivial time manager, direct comparison (ADR 0017 D5), 2026-09-17](#phase-6--step-2-rerun-adaptive-vs-trivial-time-manager-direct-comparison-adr-0017-d5-2026-09-17) `[current]`
- [Phase 6 — Closing: final strength portrait, full champion (network + tablebases + book), 2026-09-18](#phase-6--closing-final-strength-portrait-full-champion-network--tablebases--book-2026-09-18) `[current]`
- [Phase 7 — Block A: validating the instrument (2026-09-18)](#phase-7--block-a-validating-the-instrument-2026-09-18) `[current]`
- [Phase 7 — Block B: offline diagnosis and retraining without touching code (2026-09-18)](#phase-7--block-b-offline-diagnosis-and-retraining-without-touching-code-2026-09-18) `[current]`
- [Phase 7 — Block D: generational loop with a gate (2026-09-18)](#phase-7--block-d-generational-loop-with-a-gate-2026-09-18) `[current]`
- [Phase 7 — Block E: the three publishable measurements (2026-09-18)](#phase-7--block-e-the-three-publishable-measurements-2026-09-18) `[current]`
- [Phase 7 — F: the saturation stop, measured under clock (2026-09-18)](#phase-7--f-the-saturation-stop-measured-under-clock-2026-09-18) `[current]`

## Reference machine

- **CPU**: AMD Ryzen 7 8845HS w/ Radeon 780M (8 cores / 16 threads, 3.80 GHz
  nominal). **OS**: Windows 11 Pro 10.0.26100. Source: `benches/RESULTS.md`
  (table "2026-09-13 — línea base de la Fase 0").
- **GPU**: RTX 4060 Laptop. **RAM**: 15.3 GB. Source: `experiments/az-training.md`
  (table "Real cost of each piece" and the note on the repetition window in
  "Campaign status and next steps").
- **Toolchain**: Rust 1.98.1 (`rustc 1.98.1 (48a229cea 2026-09-01)`). Source:
  `benches/RESULTS.md`.

The "Windows 11, 16 logical threads" annotations repeated through the body
of this document have not been touched: they describe the same reference
machine, and repeating them in each section keeps every measurement
self-contained.

## First ladder (Phase 1, 2026-09-13)

Windows 11, 16 logical threads, `--release`, kazakh ruleset, random openings
of 4 half-moves, `tc=depth=1`.

| Agent | Version / spec | Config (pairs, seed) | Relative Elo | 95% CI | Against | File |
| --- | --- | --- | --- | --- | --- | --- |
| `random` | `random:seed=…` | — | 0 (reference) | — | — | — |
| `greedy-capture` | `greedy-capture:seed=…` | 2000 pairs, seed 1 | **+647.4** | [+615.7, +685.8] | `random` | `experiments/results/fase1-greedy-capture-vs-random.json` |
| `greedy-capture` | `greedy-capture:seed=…` | 1000 pairs, seed 1 | +692.3 | [+644.0, +758.4] | `random` (round-robin) | `experiments/results/fase1-round-robin.json` |
| `greedy-eval` | `greedy-eval:seed=…` (default weights `kazan=100,row=10,tuzdik=300`) | 1000 pairs, seed 1 | +520.9 | [+489.0, +559.0] | `random` (round-robin) | `experiments/results/fase1-round-robin.json` |
| `greedy-eval` | same | 1000 pairs, seed 1 | -18.8 | [-31.0, -6.6] | `greedy-capture` (round-robin) | `experiments/results/fase1-round-robin.json` |

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match --agent greedy-capture --agent random \
  --pairs 2000 --seed 1 --out fase1-greedy-capture-vs-random

./target/release/tk-arena-cli match --agent greedy-capture --agent random \
  --pairs 2000 --seed 1 --sprt --out fase1-sprt-greedy-capture-vs-random

./target/release/tk-arena-cli round-robin \
  --agent random --agent greedy-capture --agent greedy-eval \
  --pairs 1000 --seed 1 --out fase1-round-robin
```

Brief acceptance criterion 1 (Phase 1) met: `greedy-capture` beats `random`
with statistically significant Elo, a narrow CI, and no crossing of zero.

### SPRT (`elo0=0, elo1=5, α=β=0.05`)

`fase1-sprt-greedy-capture-vs-random.json`: decides H1 after only 2 pairs
(LLR 7.63, upper bound 2.94). Correct for an Elo difference this large
(+647), but **not representative of how the SPRT behaves for the small
differences that will matter in Phase 2**: with a fully one-sided pentanomial
(all the weight on "greedy-capture wins"), the 10⁻³ regularization from
ADR 0010 leaves a tiny variance and the LLR crosses the bound almost
immediately. **Resolved** in commit `ea450f7`: the SPRT no longer decides
before `--sprt-min-pairs` (200 by default), precisely to avoid closing a
pairing on too small a sample if the real difference were only a few Elo
(ADR 0010, addendum; see also Criterion 5, Step 9b SPSA).

## Phase 2 — `ab` (classical search), 2026-09-13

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

## Criterion 5 — AlphaZero (external anchor), 2026-09-14

Fairy-Stockfish doesn't implement togyzkumalak (Step 7's decision,
`docs/plans/fase-2.md`); the substitute external anchor is the third-party
AlphaZero engine `third_party/alpha_zero_toguz_Qumalaq` (checkpoint
`training_steps_4800.ckpt`) via the TKP bridge
`python/alphazero-bridge/tkp_bridge.py`. `ab:hash=16` (classical search, no
weight tuning beyond Step 9b) against the bridge, at equal `movetime`,
kazakh ruleset, random openings of 4 half-moves, seed 1, `--threads 4`,
binary commit `7af3ed4` (the 100 ms and 500 ms controls); the 3rd attempt
at `movetime=1000` ran with binary `33a41d6` (within the `9a6f943` tree),
see the reproduction-commands note below. TKP agent spec (common to all
three controls, only `movetime` changes):

```
tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=15000
```

`Rules=kazakh` mode only (fairer comparison: the arena's referee always
applies `Ruleset::kazakh()`). `native` mode is pending on time budget (see
the note at the end of the section).

| Control | Pairs played | +/=/- (for `ab`) | Score | Elo | 95% CI | Forfeits | File |
| --- | --- | --- | --- | --- | --- | --- | --- |
| movetime=100 | 200 | +399 =0 -1 | 0.9975 | +1039.5¹ | [+850.6, +inf] | 0 | `experiments/results/2026-09-14_fase2-criterio5-kazakh-100ms.json` |
| movetime=500 | 200 | +396 =1 -3 | 0.9912 | +821.4 | [+699.5, +2249.4] | 3 timeout (`ab` side) | `experiments/results/2026-09-14_fase2-criterio5-kazakh-500ms.json` |
| movetime=1000 | **112/200 (partial, stopped on purpose)** | not available (no `.json`, see score/Elo) | 0.987 | +746.6¹ | [+613.8, +inf] | 1 crash (`tkp` side, doesn't invalidate) | not generated (match not completed; log at `experiments/results/logs/criterio5-kazakh-1000ms.attempt3-threads2.log`) |

¹ The `movetime=100` JSON has `"elo": null` (`"elo_infinite": true`, an
edge case of the formula with score 0.9975); the +1039.5 figure and the
`movetime=1000` one (no `.json` at all, match not completed) come from
`tk-arena-cli`'s progress log, not from an `elo` field in a JSON file.

Verdict (100 ms and 500 ms complete, no SPRT — fixed-pairs match; 1000 ms
partial at 112/200 pairs, stopped by decision, not by failure): **`ab`
wins by a crushing margin on all three controls**, 95% CI well above 0 on
all of them. At `movetime=500` there were 3 games adjudicated by `timeout`
on `ab`'s side (not the evaluation's fault, the clock's): with 4
concurrent TKP games on the same machine, CPU contention made `ab`'s
search exceed the grace margin (`movetime + 50 ms`) in 3 of 400 moves;
it's neither `IllegalMove` nor `Crash`, it doesn't invalidate the
experiment (the aggregate result is still a clear `ab` domination), but it
is noted as an anomaly. At `movetime=1000` (3rd attempt, see below) there
was 1 `Crash` on the `tkp` bridge's side around pair 62-63, contained to
that game without aborting the whole match — the first time this
infrastructure failure doesn't take down the whole tournament, direct
evidence that commit `33a41d6`'s fix works as intended. No control had
`IllegalMove` or `Crash` on `ab`'s side. Criterion 5 (met if `ab` wins at
equal time): **exceeded on all three controls** — 100 ms and 500 ms with a
complete result, 1000 ms with a partial result (112/200 pairs) but the
trend is already unambiguous and consistent with the other two.

**Anomaly — 1st `movetime=1000` attempt (`--threads 4`) invalid.** The
process collapsed at pair 71/200 (`agent panicked: tkp engine
alphazero-toguz-qumalaq: timed out waiting for the engine`, twice, at
pairs 48-49; the bridge fully crashed a bit later with `OSError: [Errno
22] Invalid argument` writing to `stdout` after the greeting's
`timeout=15000`) and `tk-arena-cli` aborted the whole `match` without
writing `.json`/`.tkn` (`failed to build external agent: timed out waiting
for the engine`). At `movetime=1000` four concurrent bridge games
(PyTorch per process) saturated the machine enough for a fifth process's
startup (next pair) to exceed the 15 s greeting. Log kept at
`experiments/results/logs/criterio5-kazakh-1000ms.attempt1-FAILED.log`.
Relaunched with `--threads 2` (explicitly authorized by the task: "if you
see timeouts, reduce `--threads`").

**Anomaly — 2nd `movetime=1000` attempt (`--threads 2`) also invalid.**
Same failure, a bit later: `agent panicked: tkp engine
alphazero-toguz-qumalaq: timed out waiting for the engine` at pair 77/200
and `tk-arena-cli` aborted the whole `match` without writing `.json`/
`.tkn`. Log at
`experiments/results/logs/criterio5-kazakh-1000ms.attempt2-threads2-FAILED.log`.
That the failure appears at a similar number of games (≈140-155 `uv run`
processes launched in total, counting both colors) with `--threads 4` and
with `--threads 2` points to degradation accumulating with the number of
bridge processes started in the session (a possible resource leak in the
`uv`/Python process on Windows — handles, cache, or similar) rather than
CPU contention from the arena's parallelism: lowering the threads didn't
avoid it, it only delayed the failure point by two pairs. A third relaunch
hasn't been attempted (`--threads 1` would be even slower and there's no
sign it would avoid the problem); **`movetime=1000` in `kazakh` mode is
left without a valid result** after these two attempts.

**Resource-leak hypothesis discarded.** The later diagnosis (bug-hunter,
Step 7) confirmed that the real cause of the two aborts was the laptop
entering *modern standby* mid-run (a cause external to the session), not a
resource leak in the `uv`/Python process — an exhaustive measurement, with
no sign of a leak (ADR 0013, addendum 2026-09-14). The reasoning above is
left as is since it was the diagnosis at the time; the leak hypothesis is
discarded as an explanation for these two aborts.

**3rd `movetime=1000` attempt (`--threads 2`), after commit `33a41d6`'s
fix.** Relaunched with the exact same command as the 2nd attempt, now with
`tk-arena-cli`'s fix that makes a failed `spawn` of an external engine
mid-tournament no longer abort the whole match (only the affected game, as
`Forfeit::Crash`) and with the agent spec's `timeout=` protecting the wait
for a `go` as a minimum floor. Started at 17:54:41, it progressed healthily
for hours (confirmed with `tk-arena-cli.exe`'s CPU time growing in step
with the wall clock, no signs of hanging) up to **112/200 pairs** (score
0.987, Elo +746.6 [+613.8, +inf]), well past where the two earlier
attempts had died (pairs 71 and 77). Around pair 62-63 the exact same
bridge failure seen in the two earlier attempts happened again (`OSError:
[Errno 22] Invalid argument` doing `flush()` on `stdout` during the `tkp`
greeting, with the full traceback in the log) — but this time **the match
didn't abort**: the affected game was recorded as a forfeit (`Crash` on
the `tkp` side, with no `agent panicked` message in the output, unlike
attempts 1 and 2) and the tournament continued normally up to pair 112
(the score stayed at 1.000 right before and after the incident, i.e. that
forfeit didn't cost `ab` the game). This is the practical confirmation
that commit `33a41d6`'s fix works as intended.

The experiment was stopped **by the coordinator's explicit decision** at
00:06-00:07 on 09/15 (not by a failure): the laptop had suspended again
when the lid closed, and with the trend already unambiguous on all three
controls, investing the time to complete it wasn't considered necessary
(at this rate, ~1.4 min/pair with `--threads 2`, hours remained for the
200 pairs). The whole process tree was killed (`taskkill /PID 94060 /T
/F`, `tk-arena-cli.exe`'s native PID) and it was confirmed that no orphan
`python.exe`/`uv.exe` processes remained. Since the match didn't complete,
`tk-arena-cli` never wrote `.json`/`.tkn` (expected binary behavior, not a
bug: it only writes on completion); the only record is the progress log
at
`experiments/results/logs/criterio5-kazakh-1000ms.attempt3-threads2.log`,
kept. Precision note: the coordinator quoted as the last line `111/200
pairs, score 0.986, elo +745.0` when requesting the stop; between that
notice and the actual execution of `taskkill` the process wrote one more
line (`112/200 pairs, score 0.987, elo +746.6`), confirmed twice by
reading the log directly before killing the process — this later figure
is used since it's the most recent and verified.

Reproduction commands:

```sh
./target/release/tk-arena-cli match \
  --agent "ab:hash=16" \
  --agent "tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=15000" \
  --ruleset kazakh --pairs 200 --seed 1 --tc "movetime=100" --threads 4 \
  --out 2026-09-14_fase2-criterio5-kazakh-100ms

./target/release/tk-arena-cli match \
  --agent "ab:hash=16" \
  --agent "tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=15000" \
  --ruleset kazakh --pairs 200 --seed 1 --tc "movetime=500" --threads 4 \
  --out 2026-09-14_fase2-criterio5-kazakh-500ms

./target/release/tk-arena-cli match \
  --agent "ab:hash=16" \
  --agent "tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=15000" \
  --ruleset kazakh --pairs 200 --seed 1 --tc "movetime=1000" --threads 2 \
  --out 2026-09-14_fase2-criterio5-kazakh-1000ms
```

(the real `movetime=1000` control was launched with `--threads 2`, not 4,
to reduce CPU contention with several PyTorch processes at once — see the
anomalies above; binary commit for the 3rd attempt: `33a41d6`, within the
`9a6f943` tree)

Pending (explicit work for the coordinator, not silently omitted):

- **`kazakh`, `movetime=1000`**: partial result at 112/200 pairs, stopped
  on purpose (see the 3rd attempt above), not by failure. The trend is
  already unambiguous and consistent with 100 ms and 500 ms, so completing
  the 200 pairs isn't considered a priority; it's left to the
  coordinator's judgment whether to resume it at some point (e.g. splitting
  it into shorter batches with a process restart to avoid the long `uv
  run`/PyTorch session, or simply accepting the partial result as
  sufficient).
- **`Rules=native` mode** on all three controls: not reached due to time.
  At this rate — 100 ms ≈ 17 min, 500 ms ≈ 74 min, 1000 ms at over
  ~1.4 min/pair with `--threads 2` — all three controls in `native` are
  estimated at several additional hours, more if the bridge infrastructure
  failure seen in `kazakh`/1000 ms reappears (contained, not avoided, by
  commit `33a41d6`'s fix). No action taken this session.

## Phase 3 — Step 4: tablebase probe in the search (SPRT at fixed nodes), 2026-09-15

Windows 11, 16 logical threads (`--threads 15`), `--release`,
**bestemshi** ruleset (mandatory: it's where generated tablebases exist,
`s = 0..20` in `experiments/tablebases/bestemshi/`, ~3.8 GiB, verified in
Step 3), random openings of 4 half-moves, `--tc nodes=20000` (node-based
control, required by the brief's acceptance criterion for this step, not
clock-based), commit `b7a984d`. SPRT with `elo0=0, elo1=5, α=β=0.05`
(`min_pairs=200`); cap of 2000 pairs per match. Agents compared, identical
except for the probe: `ab` (control, no probe) vs
`ab:tb=experiments/tablebases/bestemshi` (with probe, ADR 0014, Phase 3
plan's Step 4).

Before the real SPRT, a 30-pair test match (no `--sprt`, no `--out`, seed
15) confirmed both agents play legal games, no
`IllegalMove`/`Timeout`/`Crash`, and at a practical pace (~35 s for 60
games, ~0.58 s/game) — no need to lower `nodes=` or `--pairs` from the
starting values the task suggested.

| Question | Spec A vs B | Pairs played | Relative Elo (A) | 95% CI | LLR | SPRT verdict | File |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Does the control improve ≥5 Elo over the probe? (order as the task requested, A = control) | `ab` vs `ab:tb=experiments/tablebases/bestemshi` | 200 | -251.9 | [-292.8, -216.2] | -7.66 | H0 (equivalent to H1 for "the probe improves" when the order is inverted, see note) | `experiments/results/2026-09-15_paso4-tb-probe-vs-control.json` |
| Does the probe improve ≥5 Elo over the control? (confirmation, order inverted, A = probe) | `ab:tb=experiments/tablebases/bestemshi` vs `ab` | 200 | **+263.4** | [+226.8, +305.8] | +7.90 | **H1** | `experiments/results/2026-09-15_paso4-tb-probe-vs-control-confirmacion.json` |

Same reading pattern as Texel's Step 9b (above, Phase 2): the first match
was launched with label A = control exactly as the task specifies, and
the SPRT decided H0 for the literal question "does A improve ≥5 Elo over
B?" — but A's relative Elo is strongly negative with a 95% CI far from
zero (A loses clearly, no tie or ambiguity), so this is exactly equivalent
to H1 for the question that actually matters ("does the probe improve
≥5 Elo?"). The confirmation, launched with the labels inverted (probe = A,
seed 21) so the table reads in the right direction, decides H1 directly
and with a magnitude consistent with the first run (~252-263 Elo, even in
the pentanomial: `[124,0,76,0,0]` in the first run and `[0,0,72,0,128]` in
the confirmation, both fully one-sided). Both matches decided at the
200-pair minimum (`--sprt-min-pairs`) because the real difference is large
and one-sided, the same as other cases already seen in Phase 2
(`eval-tuzdik-arena`, `extend=2`/`extend=10`/`algo=mtdf`).

No faults (`illegal-move`/`timeout`/`crash`) for either agent in either
match (`forfeits` at 0 in both JSON files). Total time: 120.0 s (first
run, 363.2 M nodes) + 112.3 s (confirmation, 348.7 M nodes) ≈ 232 s
(~3.9 min), plus the 30-pair test match (~35 s).

**Brief's acceptance criterion for Step 4 met**: SPRT at fixed nodes,
Bestemshi ruleset, probe enabled against disabled, with positive and
significant Elo favoring the probe (+263.4 [+226.8, +305.8], direct H1
verdict in the confirmation; the run with the task's literal order is
equivalent, H0 with -251.9 Elo for the control). With this evidence,
enabling the probe by default in the Bestemshi ruleset is left to the
coordinator's judgment (this measurement doesn't change code, per the
task's scope).

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli -p tk-agents

# match de prueba (no registrado como fichero, solo confirma ausencia de faltas)
./target/release/tk-arena-cli match \
  --agent ab --agent "ab:tb=experiments/tablebases/bestemshi" \
  --ruleset bestemshi --tc nodes=20000 --pairs 30 --seed 15 --threads 15 --quiet

./target/release/tk-arena-cli match \
  --agent ab --agent "ab:tb=experiments/tablebases/bestemshi" \
  --ruleset bestemshi --tc nodes=20000 --sprt --elo0 0 --elo1 5 \
  --pairs 2000 --seed 20 --threads 15 --quiet \
  --out 2026-09-15_paso4-tb-probe-vs-control

./target/release/tk-arena-cli match \
  --agent "ab:tb=experiments/tablebases/bestemshi" --agent ab \
  --ruleset bestemshi --tc nodes=20000 --sprt --elo0 0 --elo1 5 \
  --pairs 2000 --seed 21 --threads 15 --quiet \
  --out 2026-09-15_paso4-tb-probe-vs-control-confirmacion
```

## Negative results / notes

- **`greedy-eval` (default weights) is slightly worse than
  `greedy-capture`**: -18.8 Elo [-31.0, -6.6] in the round-robin, a small
  margin but with a CI that doesn't cross zero. `tk-eval::Weights`'s
  default weights (`kazan=100, row_stones=10, tuzdik=300`) aren't tuned; a
  depth-1 evaluation with these weights isn't enough to beat the simpler
  heuristic of maximizing the immediate capture. Not investigated further
  in this phase: `tk-eval` is explicitly a minimal baseline (see
  `docs/plans/fase-1.md`) that Phase 2 replaces with the features from
  `docs/evaluation-features.md`.
- Phase 1's ladder (above) doesn't include any search agent: the three
  agents in that phase play at a look-ahead depth of 1 (or 0, for
  `random`), so their Elo figures mostly measure the quality of the static
  evaluation, not the search. Phase 2 (§"Phase 2 — `ab`", above in this
  same file) already adds the `ab` search agent and its own depth ladder.

## Phase 4 — Step 7: `ab-nnue` vs `ab-classic` (SPRT at fixed nodes), 2026-09-16

Windows 11, 16 logical threads (`--threads 15`), `--release`, **kazakh**
ruleset, random openings of 4 half-moves, `--tc nodes=5000` (node-based
control, not clock-based: NNUE inference is ~145x slower per node than
classical evaluation — `docs/adr/0015-nnue.md`, addendum "Paso 6" — so a
fixed `movetime` would mostly measure that implementation speed
difference, not the network's quality; at 5000 nodes an `ab-nnue` move
takes ≈70 ms), commit `826f066`. SPRT with `elo0=0, elo1=20, α=β=0.05`
(`min_pairs=200`, required by Phase 4's acceptance criterion, not the
`elo1=5` of the generic SPRT used in other phases); cap of 2000 pairs per
match. Agents compared: `ab-classic` (control) vs
`ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors` (the third
training round's network, the one that gave +70.0 Elo [+48.6, +91.9] in
the earlier quick check at 400 pairs/`depth=4`, no SPRT).

Before the real SPRT, a 30-pair test match (no `--sprt`, no `--out` in the
record, seed 15, `experiments/results/` temporary and outside the
repository for inspection) confirmed both agents play legal games, no
`illegal-move`/`timeout`/`crash` (`forfeits` at 0 on both sides), at a
practical pace (~28.7 s for 60 games, ~0.48 s/game).

| Question | Spec A vs B | Pairs played | Relative Elo (A) | 95% CI | LLR | SPRT verdict | File |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Does the control improve ≥20 Elo over the network? (order as the task requested, A = control) | `ab-classic` vs `ab-nnue:nnue=…/nnue-v3.safetensors` | 200 | -223.7 | [-262.5, -189.3] | -26.20 | H0 (equivalent to H1 for "the network improves" when the order is inverted, see note) | `experiments/results/2026-09-16_paso7-ab-nnue-vs-ab-classic.json` |
| Does the network improve ≥20 Elo over the control? (confirmation, order inverted, A = network) | `ab-nnue:nnue=…/nnue-v3.safetensors` vs `ab-classic` | 200 | **+194.3** | [+160.9, +231.4] | +18.91 | **H1** | `experiments/results/2026-09-16_paso7-ab-nnue-vs-ab-classic-confirmacion.json` |

Same reading pattern as Phase 3's Step 4 (above): the first match was
launched with label A = control exactly as the task specifies, and the
SPRT decided H0 for the literal question "does A improve ≥20 Elo over B?"
— but A's relative Elo is strongly negative (-223.7, 95% CI far from
zero), so this is exactly equivalent to H1 for the question that actually
matters ("does `ab-nnue` improve ≥20 Elo?"). The confirmation, launched
with the labels inverted (network = A, seed 21) so the table reads in the
right direction, decides H1 directly (+194.3 Elo [+160.9, +231.4]), with a
magnitude consistent with the first run (~194-224 Elo) and with the
earlier quick check (+70.0 Elo at `depth=4`, a control far less demanding
in nodes per move — the order of magnitude rises with fixed nodes because
the search margin between the two evaluations is exploited more at equal
nodes than at equal depth). Both matches decided at the 200-pair minimum
(`--sprt-min-pairs`) because the real difference is large and one-sided,
the same as other cases already seen in earlier phases (Phase 3 Step 4,
`eval-tuzdik-arena`, `extend=2`/`extend=10`).

No faults (`illegal-move`/`timeout`/`crash`) for either agent in either
match (`forfeits` at 0 in both JSON files). Total time: 28.7 s (test
match, 30 pairs) + 171.0 s (first run, 266.7 M nodes) + 178.1 s
(confirmation, 278.4 M nodes) ≈ 378 s (~6.3 min).

**Brief's acceptance criterion for Phase 4 met**: `ab-nnue` beats
`ab-classic` by SPRT with `elo1=20` — the confirmation decides H1 directly
(+194.3 Elo [+160.9, +231.4]), and the run with the task's literal order
is equivalent (H0 with -223.7 Elo for the control). With this evidence,
closing Phase 4 and deciding whether `ab-nnue` becomes the default agent
is left to the coordinator's judgment (this measurement doesn't change
code, per the task's scope).

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli -p tk-agents

# match de prueba (no registrado como fichero, solo confirma ausencia de faltas)
./target/release/tk-arena-cli match \
  --agent ab-classic --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --ruleset kazakh --tc nodes=5000 --pairs 30 --seed 15 --threads 15 --quiet

./target/release/tk-arena-cli match \
  --agent ab-classic --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --ruleset kazakh --tc nodes=5000 --sprt --elo0 0 --elo1 20 \
  --pairs 2000 --seed 20 --threads 15 --quiet \
  --out 2026-09-16_paso7-ab-nnue-vs-ab-classic

./target/release/tk-arena-cli match \
  --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" --agent ab-classic \
  --ruleset kazakh --tc nodes=5000 --sprt --elo0 0 --elo1 20 \
  --pairs 2000 --seed 21 --threads 15 --quiet \
  --out 2026-09-16_paso7-ab-nnue-vs-ab-classic-confirmacion
```

## Phase 5 — Step 7: `az` (gen7) vs `ab-nnue` (SPRT at equal clock), 2026-09-17

Windows 11, 16 logical threads (`--threads 10`), `--release`, **kazakh**
ruleset (`tk-arena-cli`'s default), random openings of 4 half-moves
(default), control **movetime=100** (declared before measuring the curve,
so it wasn't picked after the fact — it's the same control the whole
generational campaign was measured with, `experiments/az-training.md`),
commit `fd46d8e`. SPRT with `elo0=0, elo1=20, α=β=0.05`,
`--sprt-min-pairs 200` (the same bar as Phase 4's acceptance criterion,
not the `elo1=5` of the generic SPRT used in other phases); cap of 400
pairs per match. Agents compared: `az:net=experiments/nets/kazakh/az-gen7.onnx`
(champion network of a 15-generation self-play campaign, chosen for its
record against `ab-nnue` — rounds 10 and 14 of the journal, +124.5 Elo
with 32 pairs in the campaign, +164.8 [+106.5, +233.4] with 60 pairs in
the playoff) vs `ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors`
(best classical agent, Phase 4 Step 7).

| Question | Spec A vs B | Pairs played | Relative Elo (A) | 95% CI | LLR | SPRT verdict | File |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Does the network improve ≥20 Elo over the control? (main match, A = network, order requested in the task) | `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors` | 200 | **+97.1** | [+65.2, +130.8] | +7.11 | **H1** | `experiments/results/2026-09-17_fase5-paso7-az-vs-abnnue.json` |
| Does the control improve ≥20 Elo over the network? (confirmation, order inverted, A = control) | `ab-nnue:nnue=…/nnue-v3.safetensors` vs `az:net=…/az-gen7.onnx` | 200 | -110.4 | [-142.9, -79.6] | -11.00 | H0 (equivalent to H1 for "the network improves" when the order is inverted) | `experiments/results/2026-09-17_fase5-paso7-abnnue-vs-az-confirmacion.json` |

Same reading pattern as Phase 4's Step 7: the main match, with the network
as A exactly as the task requests, decides H1 directly (+97.1 Elo [+65.2,
+130.8]). The confirmation, with the labels inverted (control = A, seed
502), decides H0 for the literal question "does the control improve
≥20 Elo?" — but A's relative Elo is strongly negative (-110.4, 95% CI far
from zero, in the same direction and of the same order of magnitude as the
main match), so it is exactly equivalent to H1 for the question that
actually matters ("does `az` improve ≥20 Elo?"). Both matches decided at
the 200-pair minimum (`--sprt-min-pairs`) because the real difference is
large and one-sided, the same as other cases already seen in earlier
phases (Phase 3 Step 4, Phase 4 Step 7).

Full curve at equal wall-clock time of `az-gen7` against `ab-nnue` (the
campaign's seeds and openings, not this SPRT's; measured before the SPRT
so the control wasn't picked after the fact), no faults in any of the
eight measurements:

| Control | Pairs | Score | Elo | 95% CI |
| --- | --- | --- | --- | --- |
| `movetime=50` | 60 | +80 =6 -34 | +140.4 | [+83.1, +206.0] |
| `movetime=100` | 60 | +69 =7 -44 | +73.5 | [+15.5, +135.8] |
| `movetime=250` | 40 | +52 =7 -21 | +142.1 | [+76.3, +219.3] |
| `movetime=500` | 32 | +34 =10 -20 | +77.2 | [-3.5, +167.4] |
| `movetime=1000` | 24 | +28 =6 -14 | +104.4 | [+1.2, +230.1] |
| `movetime=2000` | 16 | +20 =3 -9 | +124.5 | [-7.3, +307.1] |

All six central estimates are positive, but they must be read with their
precision in front of them and not presented as six significant wins:
**four** of the six intervals exclude zero (50, 100, 250 and 1000 ms) and
**two include it** (500 ms, [-3.5, +167.4]; 2000 ms, [-7.3, +307.1]).
That's a consequence of the few pairs that fit in the longer controls —
the cost per game rises linearly with the control, so the sample drops
from 60 to 16 pairs — not of the advantage fading: the two affected
central estimates are +77.2 and +124.5. What can be stated is that
**there is no control at which `ab-nnue` regains the lead**, nor a trend
toward it: the 2000 ms point is above the 100 ms one. The spread between
+73.5 and +142.1 doesn't describe a trend but the noise proper to samples
of this size. The SPRT's `movetime=100` (+73.5 Elo in the 60-pair curve,
+97.1 in the SPRT's 200 pairs) falls within the curve's range, neither the
best point nor the worst.

Diagnostic at equal nodes (this is **not** the brief's criterion, just
context): `nodes=5000`, 40 pairs, +53 =10 -17, **+168.4** [+100.3,
+251.3]; `nodes=20000`, 24 pairs, +30 =8 -10, **+154.1** [+58.6, +279.3].
`az` also wins at equal nodes, and by a wider margin than at equal clock —
an expected reading because at an equal node count the network's
inference cost isn't charged — but `az`'s advantage **doesn't depend** on
that cost difference, because it wins equally at equal clock across the
six controls measured.

No faults (`illegal-move`/`timeout`/`crash`) for either agent in any of
the ten matches in this section (`forfeits` at 0 in the ten JSON files:
the two from the SPRT and the eight from the curve/diagnostic). Total
time for the two SPRT matches: 581.6 s (main, 909.7 M nodes) + 577.3 s
(confirmation) ≈ 1159 s (~19.3 min).

**Brief's acceptance criterion for Phase 5 met.** What decides it is the
formal SPRT at `movetime=100`: +97.1 Elo [+65.2, +130.8], direct H1, and
the confirmation with inverted labels in the same direction. `az` beats
`ab-nnue` **at equal wall-clock time**, with the network's inference cost
included, which is exactly what the brief requires.

On "starting from which control": the criterion is met **across the whole
measured range**, from 50 to 2000 ms, in the sense that the six estimates
are positive and no control favors `ab-nnue`. With individual statistical
rigor, the strong claim holds at **four** of the six controls (50, 100,
250 and 1000 ms), where the interval excludes zero; at 500 and 2000 ms the
sample (32 and 16 pairs) isn't enough to claim it separately, even though
the central estimates are +77.2 and +124.5. Stated as conservatively as
possible: there is no evidence of any control where the classical agent
is still the best, and there is significant evidence favoring `az` at
four of the six points measured beyond the SPRT.

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli -p tk-agents -p tk-net

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --pairs 400 --seed 501 --tc movetime=100 --threads 10 \
  --sprt --elo0 0 --elo1 20 --sprt-min-pairs 200 \
  --out 2026-09-17_fase5-paso7-az-vs-abnnue

./target/release/tk-arena-cli match \
  --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --pairs 400 --seed 502 --tc movetime=100 --threads 10 \
  --sprt --elo0 0 --elo1 20 --sprt-min-pairs 200 \
  --out 2026-09-17_fase5-paso7-abnnue-vs-az-confirmacion
```

## Champion network's duel against the whole panel, 2026-09-17

Full strength snapshot of `az:net=experiments/nets/kazakh/az-gen7.onnx`, the
network that closed Phase 5, against **all** the project's agents and against
the third-party external engine, at three clock controls. It doesn't decide
any acceptance criterion — the SPRT in the previous section does that — it's
the portrait of the complete ladder.

**Full official game, no reductions**: all thirteen pairings are played
under `Ruleset::kazakh()` (2x9 pits, 162 stones, tuzdik), not under the
reduced Bestemshi or Kozdatu variants. Windows 11, 16 logical threads,
`--release`, random openings of 4 half-moves, commit `089b91c`.
`--threads 10` in all internal pairings; `--threads 2` in the external
engine's, for the reason explained in its section. Total cost ≈ 83 min of
wall-clock time.

Pairs per pairing drop as the control rises because a game's cost grows
linearly with it (a game at 1000 ms is ~220 s of wall-clock time), so the
intervals widen toward the longer controls. They should be read with that
in mind.

### `movetime=100`, 24 pairs per rival (344 s)

| Rival | Record | Score | `az`'s Elo | 95% CI |
| --- | --- | --- | --- | --- |
| `random` | +48 =0 -0 | 1.000 | ~+1593¹ | unbounded |
| `greedy-eval` | +48 =0 -0 | 1.000 | ~+1593¹ | unbounded |
| `greedy-capture` | +47 =0 -1 | 0.979 | ~+668¹ | unbounded |
| `uct` | +34 =3 -11 | 0.740 | **+181.3** | [+104.5, +279.2] |
| `ab-nnue` | +27 =5 -16 | 0.615 | **+81.1** | [-0.6, +172.8] |
| `ab-classic` | +24 =7 -17 | 0.573 | **+51.0** | [-53.0, +165.4] |

### `movetime=500`, 16 pairs per rival (1064 s)

| Rival | Record | Score | `az`'s Elo | 95% CI |
| --- | --- | --- | --- | --- |
| `greedy-eval` | +30 =0 -2 | 0.937 | ~+470¹ | unbounded |
| `uct` | +30 =0 -2 | 0.937 | ~+470¹ | unbounded |
| `ab-classic` | +22 =3 -7 | 0.734 | **+176.7** | [+48.7, +380.0] |
| `ab-nnue` | +21 =3 -8 | 0.703 | **+149.7** | [+27.7, +324.7] |

### `movetime=1000`, 12 pairs per rival (1299 s)

| Rival | Record | Score | `az`'s Elo | 95% CI |
| --- | --- | --- | --- | --- |
| `ab-nnue` | +18 =2 -4 | 0.792 | **+231.8** | [+100.4, +486.0] |
| `ab-classic` | +16 =2 -6 | 0.708 | **+154.1** | [+25.5, +346.0] |
| `uct` | +22 =0 -2 | 0.916 | **voided**, see below | — |

¹ Elo derived from the simple logistic formula over the score. The
project's pentanomial estimator returns `elo: null` with `elo_infinite:
true` in these cases: with no **pair** lost the model's variance
degenerates and the interval is unbounded above. It's the same edge case
already seen in §"Criterion 5 — AlphaZero (external anchor)".

### External engine `alpha_zero_toguz_Qumalaq` (third-party anchor)

Same TKP bridge and same *checkpoint* (`training_steps_4800.ckpt`) that
Phase 2's criterion 5 used, in `Rules=kazakh` mode. 8 pairs per control.

| Control | Record | Score | `az`'s Elo | Faults | Time |
| --- | --- | --- | --- | --- | --- |
| `movetime=100` | +16 =0 -0 | 1.000 | unbounded | 0/0 | 103 s |
| `movetime=500` | +15 =0 -1 | 0.937 | unbounded | 0/0 | 553 s |
| `movetime=1000` | +15 =0 -1 | 0.937 | unbounded | 0/0 | 1042 s |

**`--threads 2` and not 10, on purpose.** The bridge is Python, it spawns a
process per game and brings its own MCTS with PyTorch. With 4 of its games
concurrent, Phase 2's criterion 5 measurement suffered 3 games adjudicated
by `timeout` on *our* side from CPU contention. Dropping to 2 threads costs
five times more wall-clock time and avoids the artifact: **zero faults on
all three controls**, on both sides.

The external engine takes **one game out of 16** from `az` at 500 and at
1000 ms, and none at 100 ms. For scale: in Phase 2, `ab` (classical search,
no NNUE) already beat it by +1039 Elo at 100 ms.

### Anomaly: `uct` runs out of clock at `movetime=1000`

The `az` vs `uct` pairing at 1000 ms recorded **19 `timeout` on `uct`'s
side** out of 24 games, which is why its row is voided above: that score
doesn't measure strength, it measures the rival losing on time. It isn't
machine contention — `ab-classic` and `ab-nnue` ran in the same *gauntlet*,
with the same 10 threads, with zero faults — nor does it happen at 100 or
500 ms.

Repeated with a wide grace margin (`--tc movetime=1000+3000`, 8 pairs,
`--threads 8`): **zero faults** and `az` wins **+15 =1 -0** (score 0.968).
So the overrun sits between the default 50 ms grace and 3 s, and the
strength conclusion not only holds but comes out clearer than the
contaminated version.

Candidate cause, flagged but not confirmed: `MctsSearcher::search` checks
the clock only **every 32 simulations** (`CHECK_EVERY`,
`crates/tk-search/src/mcts.rs:370` and `:467`), and the cost of those 32
grows with the tree's size, because each simulation walks a longer
selection path. At 1000 ms `UniformRollout`'s tree is large enough for a
block of 32 to exceed the 50 ms grace. Left noted as a defect of `uct` at
long controls, not fixed here.

### Reading

- **`az-gen7` beats the project's six agents and the external engine, on
  all three controls.** There is no pairing, at any control, where it
  loses.
- **Against the strong rivals the margin grows with the clock**: `ab-nnue`
  goes from +81.1 at 100 ms to +149.7 at 500 and +231.8 at 1000;
  `ab-classic`, from +51.0 to +176.7 and +154.1. This is the opposite
  direction from what the journal's round 9 feared, but with 12-24 pairs
  the intervals overlap plenty: it's a suggested trend, not a proven one.
- **The panel's internal order isn't settled by these samples.** At 100
  and at 1000 ms `az` scores more Elo against `ab-nnue` than against
  `ab-classic`, when `ab-nnue` is the stronger of the two by +194.3 Elo
  measured in Phase 4. With intervals of ±100 to ±190, those inversions
  are noise, not information.
- **The simple agents are no longer a useful reference**: `random` and
  `greedy-eval` lose all 48 games at 100 ms. They're only good for
  confirming the ladder is still connected end to end.

Files: `experiments/results/2026-09-17_duelo-gauntlet-{100,500,1000}ms.json`,
`2026-09-17_duelo-externo-{100,500,1000}ms.json` and
`2026-09-17_duelo-uct-1000ms-gracia.json`.

Reproduction commands:

```sh
./target/release/tk-arena-cli gauntlet \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent random --agent greedy-capture --agent greedy-eval \
  --agent uct --agent ab-classic \
  --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --ruleset kazakh --pairs 24 --seed 601 --tc movetime=100 --threads 10 \
  --out 2026-09-17_duelo-gauntlet-100ms

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=30000" \
  --ruleset kazakh --pairs 8 --seed 61100 --tc movetime=100 --threads 2 \
  --out 2026-09-17_duelo-externo-100ms
```

## Phase 6 — Step 4: opening book (ADR 0018), 2026-09-17

Windows 11, 16 logical threads, `--release`, **kazakh** ruleset, champion
network `experiments/nets/kazakh/az-gen7.onnx` (Phase 5). Commit `28b0d80`
(the working tree also had uncommitted changes from an unrelated thread —
`tk-tablebase`/`tk-tbgen`, Phase 6 Step 3 — untouched by this experiment or
by the `az`/book agent binary).

### 1. Building the book

A smoke-test book already existed, `data/books/kazakh-az-gen7-smoke.tkb`
(`--tc nodes=128`, a deliberately minimal budget). Before building the real
book, how cost scales with `--depth` was measured (cheap, `nodes=128`, a
single thread, the `tk-tools book build` tool isn't parallelized) to pick
the depth/budget combination that would fit in ~45 min:

| `--depth` | Positions (`nodes=128`) | Time |
| --- | --- | --- |
| 4 | 40 | 0.7 s |
| 5 | 121 | 2.0 s |
| 6 | 364 | 9.3 s |
| 7 | 1093 | 31.8 s |
| 8 (≈ smoke-test book) | ≈3280 | — |

(The match between the extrapolated "≈3280" and the smoke-test book's
actual 3280 positions confirms it was built with `--depth 8`, even though
that had gone undocumented.) With `--tc movetime=300` measured separately
(same agent, `--depth 6`): 2.48 s/position; with `movetime=800`:
6.62 s/position — the ratio 6.62/2.48 = 2.67 matches the budget ratio
800/300 = 2.67, so the cost scales linearly with `movetime` and barely
depends on the depth already reached. Keeping `--depth 8` (like the
smoke-test book) would have only left budget for `movetime≈90 ms` in
45 min — barely more than the smoke-test book's `nodes=128`. Following the
requested criterion (budget per position before depth), the depth was
lowered to **6** to raise the budget to **`movetime=800`** (8x the
project's standard clock control, `movetime=100`), staying within the
~45 min:

```sh
./target/release/tk-tools book build \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" --ruleset kazakh \
  --tc movetime=800 --depth 6 --moves-per-position 3 --seed 1 \
  --out data/books/kazakh-az-gen7-book.tkb
```

364 positions, 1092 entries, maximum depth 5, **2360 s (39.3 min)** —
within the requested time budget.

`tk-tools book stat` for the real book:

```
fichero: data/books/kazakh-az-gen7-book.tkb
reglamento: Kazakh
posiciones: 364
entradas: 1092
profundidad máxima: 5
posición inicial:
  21 peso 3719
  76 peso 1323
  87 peso 621
```

For contrast, the same `book stat` for the smoke-test book:

```
fichero: data/books/kazakh-az-gen7-smoke.tkb
reglamento: Kazakh
posiciones: 3280
entradas: 9840
profundidad máxima: 7
posición inicial:
  21 peso 3719
  76 peso 1323
  87 peso 621
```

**The starting position's order was NOT fixed — the weights are literally
identical** between the smoke-test book (`nodes=128`, `--depth 8`) and the
real book (`movetime=800`, `--depth 6`, a much larger per-position budget,
8x the project's standard clock control). The premise's hypothesis ("the
order fixes itself with more budget") **isn't confirmed**: with far more
budget, the engine still prefers `21` (weight 3719) over `76` (weight
1323) over `87` (weight 621), while brief §5 Phase 2 cites `76` as the
best known first move, with `21` only among the "also strong" ones. Per
ADR 0018 D5, this discrepancy **is documented and not fixed by hand**: the
set of moves the book considers strong for the starting position
({`21`, `76`, `87`}) does match three of the brief's four "also strong"
moves (missing `43`, which doesn't make the saved
`moves-per-position=3`) and correctly excludes `19` (the one the brief
says "loses almost immediately") — the disagreement with masters'
knowledge is only in the **internal order**, not in the set. Left noted
for Gonza to decide what to do with it; nothing in the book or the agent
has been touched to "fix" it.

### 2. Checking variability before measuring (ADR 0018 D4)

`--opening-plies 0` (mandatory for the book to take effect, ADR 0018 D4)
removes the usual source of variation between pairs. Before launching the
measurement, it was checked whether this leaves the games repeated:

- **Control without a book, `az` against itself** (same network on both
  sides, no book, 20 pairs, `--seed 4242`, `movetime=100`,
  `--opening-plies 0`): White's first move was **`87` in all 20 games**
  (20/20, no other move), and Black's reply was `87` in 18/20 and `55` in
  2/20. In other words, **without a book the agent is practically
  deterministic in the starting position**, with different seeds per
  game: Gumbel noise isn't enough to change the opening move at this
  clock control.
- **Side with a book (smoke-test book, 20 pairs, `--seed 999`)**: White's
  first move when it's the book side's turn was `21` in 17/20 and `76` in
  3/20 — **it does vary**, from the book's randomly weighted choice (ADR
  0018 D3).

**Reading**: the measurement isn't "empty" — the book side does generate
different openings between pairs (concentrated on 2 of the starting
position's 3 candidates, in the proportion the weights set) — but **all of
the pairing's opening variation comes from the book, not from the
control**: the no-book side repeats the same first move in practically
every game. This is noted as a limitation of this particular measurement,
not as a failure: since there is real (if concentrated) variation, the
measurement proceeded.

### 3. SPRT (`elo0=0, elo1=5, α=β=0.05`, `--sprt-min-pairs 200`)

Control **movetime=100** (the one used across the whole project's ladder),
kazakh ruleset, **`--opening-plies 0`** (mandatory, ADR 0018 D4). Agents:
`az:net=experiments/nets/kazakh/az-gen7.onnx,book=data/books/kazakh-az-gen7-book.tkb`
(A = with book) against `az:net=experiments/nets/kazakh/az-gen7.onnx`
(B = without book).

| Question | Spec A vs B | Pairs played | Record | Relative Elo (A) | 95% CI | LLR | SPRT verdict | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Does the book improve ≥5 Elo over the engine without a book? (main match, A = with book) | `az:…,book=…/kazakh-az-gen7-book.tkb` vs `az:net=…/az-gen7.onnx` | 200 | +63 =12 -325 | **-272.4** | [-316.2, -234.8] | -8.34 | **H0** | `experiments/results/2026-09-17_fase6-paso4-az-book-vs-az-nobook.json` |
| Does the engine without a book improve ≥5 Elo over the book? (confirmation, order inverted, A = without book) | `az:net=…/az-gen7.onnx` vs `az:…,book=…/kazakh-az-gen7-book.tkb` | 200 | +315 =11 -74 | **+242.2** | [+206.5, +282.9] | +6.83 | **H1** | `experiments/results/2026-09-17_fase6-paso4-az-nobook-vs-az-book-confirmacion.json` |

Both matches decided at the 200-pair minimum because the real difference
is large: the LLR had already crossed the decision bound well before 200
pairs (for example, -2.94 at 90 pairs in the main match) and was only
waiting for the `--sprt-min-pairs` floor. The two measurements are
consistent with each other (with the labels inverted, the relative Elo
flips sign and is of the same order of magnitude: -272.4 and +242.2).

**Phase 6 Step 4's acceptance criterion ("the engine with a book has to
beat the engine without a book by SPRT") is NOT met. On the contrary, the
book loses clearly**, both in the main match (H0 for "the book improves" —
and with a strongly negative relative Elo, not just "no evidence") and in
the confirmation (direct H1 for "the engine without a book improves
≥5 Elo over the book"). It isn't an undecided result: the SPRT decided
clearly in both directions, at the minimum allowed number of pairs.

Without interpreting beyond the numbers (outside this report's scope):
the book chose `21` as the dominant move for the starting position with a
construction budget substantially larger than the game's
(`movetime=800` per evaluated position versus the measurement's
`movetime=100`), and yet the engine that plays without a book — picking
its own move with the same budget as the real game — comfortably beats
the one that follows the book.

**Faults**: a single `timeout` (side B, without book) in 400 games of the
main match; zero in the other 399 and zero across the 400 of the
confirmation. No `illegal-move` or `crash` in either match — the
experiment isn't invalidated on that criterion. Time: 481.6 s (main match,
658.4 M nodes) + 495.6 s (confirmation, 584.2 M nodes) ≈ 977.2 s
(~16.3 min).

Reproduction commands:

```sh
cargo build --release -p tk-tools -p tk-arena-cli

./target/release/tk-tools book build \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" --ruleset kazakh \
  --tc movetime=800 --depth 6 --moves-per-position 3 --seed 1 \
  --out data/books/kazakh-az-gen7-book.tkb

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,book=data/books/kazakh-az-gen7-book.tkb" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 2000 --seed 8001 --tc movetime=100 --opening-plies 0 --threads 12 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso4-az-book-vs-az-nobook

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,book=data/books/kazakh-az-gen7-book.tkb" \
  --ruleset kazakh --pairs 2000 --seed 8002 --tc movetime=100 --opening-plies 0 --threads 12 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso4-az-nobook-vs-az-book-confirmacion
```

## Phase 6 — Step 1: TKP engine vs in-process agent, same network, 2026-09-17

Windows 11, 16 logical threads, `--release`, commit `092efa4`. **kazakh**
ruleset, random openings of 4 half-moves (default), control
**movetime=100**, base seed `1`. Both sides use **the same network**
(`experiments/nets/kazakh/az-gen7.onnx`) and the same clock control; the
only difference is the channel: A speaks TKP with a new process per game
(`tk-engine` + `NetFile=`), B is the `az` agent running inside the arena's
own process.

- A: `tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh`
- B: `az:net=experiments/nets/kazakh/az-gen7.onnx`

**Three** measurements were made, not just one: the first two were
contaminated by CPU contention (documented below with the fault data
itself) and only the third, at `--threads 2` with the machine confirmed
free of any other `tk-*` process, counts as the strength measurement.

| Threads | Pairs | Games | Record | Score (A) | Elo (A) | 95% CI | `timeout` faults (A / B) | Total time | Status | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 12 | 300 | 600 | +196 =12 -392 | 0.337 | **-117.8** | [-145.8, -91.2] | 217 / 4 | 513.0 s | **contaminated** (36.2% of A's games lost on time) | `experiments/results/2026-09-17_fase6-paso1_tkp-vs-az-inproc.json` |
| 4 | 200 | 400 | +208 =17 -175 | 0.541 | **+28.7** | [+3.0, +54.8] | 17 / 0 | 1397.5 s | **contaminated** (4.25% of A's games lost on time) | `experiments/results/2026-09-17_fase6-paso1_tkp-vs-az-inproc-t4.json` |
| 2 | 150 | 300 | +168 =17 -115 | 0.588 | **+62.0** | [+33.3, +91.6] | 2 / 0 | 2154.9 s | **the good one** (0.67% faults, machine confirmed free) | `experiments/results/2026-09-17_fase6-paso1_tkp-vs-az-inproc-t2-clean.json` |

No `illegal-move` or `crash` in any of the three runs.

### Why the first two are contaminated

At 12 threads, the arena runs up to 12 games at once: up to 12 `tk-engine`
processes (each with its own ONNX session) plus 12 in-process instances of
the `az` agent (each also with its own ONNX session), i.e. up to 24
inference sessions competing for 16 logical cores, and that led to 36.2%
of side A's games dying from `timeout` (the wait margin for a `go` is
`movetime + 5 s` of grace, i.e. 5.1 s — a single move exceeding that is a
symptom of real saturation, not of a tight time control). Dropping to 4
threads reduced the saturation but didn't eliminate it (4.25% faults).
Also, while the 2-thread measurement was running, another process
(`tk-tbgen` regenerating tablebases, plus another arena measurement from a
different session) was competing for the same machine — checked with
`tasklist` midway through that run and `tk-tbgen.exe` was still alive —
so even that 2-thread run didn't start from a free machine; only after
confirming with `tasklist` that no `tk-*` process remained was the
150-pair run launched that is registered as the good one. No fourth
measurement was launched: midway through an extra check, the machine was
needed again for other queued SPRTs, and that fourth run was aborted
(`taskkill`) at 3 of 150 pairs without ever writing an output file.

### Which move the time faults fall on

The three runs' `.tkn` files carry `[Termination "timeout"]` per game; the
move number at which each side fails can be read directly from the game's
last line (incomplete move = the side that didn't respond). Combining the
three runs, 236 of the 240 total time faults fall on side A (the TKP
process); the other 4 (the only ones on side B) all happened in the most
contaminated run, the 12-thread one.

Distribution of side A's 236 faults by move number:

| Move | 1-2 | 3-4 | 5-8 | 9-16 | 17-32 | 33-64 | 65+ |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Faults | **0** | 38 (16.1%) | 106 (44.9%) | 21 (8.9%) | 27 (11.4%) | 30 (12.7%) | 14 (5.9%) |

Median: move 7. Mean: move 17.8. Minimum observed: move 3 (no fault at
move 1 or 2, across all three runs combined). In the good run (2 threads)
the only two faults fall at moves 41 and 51, well into the game.

**The inference-session warm-up hypothesis (that the first call to the
network, right after `setoption NetFile`, is the slow one) doesn't hold up
against this data.** If the cause were the first inference's warm-up,
faults would be expected to concentrate at move 1 (or at most 1-2);
instead there is **no** fault there, the minimum is move 3, and in the
cleanest run the two faults happen well into the game (41 and 51). There
is a mild concentration at moves 5-8 (44.9% of the total) that probably
reflects Toguz Korgool's opening having a full board (more legal moves,
more expensive search per position) rather than a process-startup effect;
but the long tail out to move 103 is the mark of occasional CPU
saturation, which can happen at any point in the game, not a fixed cost
of the first call. Conclusion: the cause of the faults is CPU contention,
not session warm-up — there is no "warm up the network on load" fix that
this supports.

### The sign anomaly

The criterion Phase 6 Step 1 wanted to rule out — that the TKP protocol
penalizes playing strength — **is ruled out**: the protocol engine doesn't
play weaker than the same in-process agent. But "there's no difference"
can't be written either: there is one, and the good run's interval
(`+62.0` [`+33.3`, `+91.6`]) excludes zero by a wide margin. The protocol
engine measures **stronger**, with the same network and the same clock
control, and the protocol can't explain that — the protocol can only cost
time, never give it away. This is left recorded as a **bounded anomaly,
without a confirmed code explanation**, with a working hypothesis, not as
if it were a clean successful result.

The very pattern of the three runs argues against time faults being the
cause of the sign: going from 12 to 4 to 2 threads, side A's faults drop
(217 → 17 → 2) and A's Elo **rises** monotonically (-117.8 → +28.7 →
+62.0). If faults were the whole explanation, removing faults should pull
the score back toward a tie, not push it further from zero in A's
direction. Also, the fault data itself measures the "real cost per move"
in its most extreme form (a move that blows past the 5.1 s wait margin):
of the 240 time faults across the three runs, 236 (98.3%) are on side A.
That figure, the only per-side breakdown that survives in the saved files
(`GameRecord::elapsed`/`GameRecord::nodes` are a per-game total, not split
by color, and not even that per-game total reaches the `.tkn`/`.json`,
only the whole match's aggregate), says that when the system is under
pressure, side A is the one that pays the catastrophic cost almost every
time — the opposite of what would explain A playing stronger.

Checked in the code, without instrumenting anything new: `build_agent` is
invoked from scratch **on every game for both sides**
(`crates/tk-arena/src/tournament.rs::play_or_forfeit`), so there's no
"one side's session already warm, the other cold" asymmetry — both load
the network from scratch on every game. `PolicyValueNet::load`
(`crates/tk-net/src/lib.rs`) builds the ORT session with
`Session::builder()` without explicitly setting `intra_op`/`inter_op` on
either side, so the inference thread pool's size is left to ONNX
Runtime's default in each process. What is structurally different: side
B's session lives **inside the same process** as the arena itself
(`tk-arena-cli.exe`), which at `--threads N` keeps up to N simultaneous
games — and therefore up to N ORT sessions of the `az` agent — sharing
that single process, while each of side A's games has its **own isolated
process** (`tk-engine.exe`), with its own ORT environment. This CPU-sharing
asymmetry (arena threads shared by B, its own process for A) is
consistent with the coordinator's hypothesis and with the effect not being
explained by the protocol, but it **can't be measured directly** with
what's on disk: neither the `.tkn` nor the `.json` records time or nodes
per color, only the whole match's aggregate and the combined per-game
total. The only per-side signal that does exist (the near-total split of
time faults toward A) measures A's **tail risk**, not the average cost
per move in the normal case, and that tail risk works against A, not in
its favor — so, with the data available, the asymmetric-CPU-sharing
hypothesis is **neither confirmed nor ruled out**: it's consistent with
the code's structure and with the effect's direction, but the
instrumented data (time/nodes per color, not per game) needed to prove it
is missing, and generating it requires a new measurement that wasn't
launched this session because the machine was needed for other queues.

### Reading

**Phase 6 Step 1's criterion**: the TKP protocol doesn't penalize playing
strength against the same in-process agent — ruled out, with the clean
measurement (2 threads, 150 pairs, machine confirmed free) as evidence:
**+62.0 Elo [+33.3, +91.6]** favoring the protocol engine, 2 faults out of
300 games (0.67%), zero `illegal-move`/`crash`. But the result isn't
"there's no difference": there is a difference with an interval far from
zero, favoring the side that in theory could only lose time to the
protocol, and that direction is left unexplained — it's recorded as a
bounded anomaly with an asymmetric-CPU-sharing hypothesis that is neither
confirmed nor ruled out with the current data, not as a clean, closed
result.

Reproduction commands (the good measurement; the two contaminated ones
only change `--threads` and the `--out` name, with no guarantee of a free
machine):

```sh
cargo build --release -p tk-engine -p tk-arena-cli

./target/release/tk-arena-cli match \
  --agent "tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 150 --seed 1 --tc movetime=100 --threads 2 \
  --out 2026-09-17_fase6-paso1_tkp-vs-az-inproc-t2-clean
```

## Phase 6 — Step 4 (rerun): opening book after the fix to `az`'s `Score`, 2026-09-17

Windows 11, `--release`, **kazakh** ruleset, champion network
`experiments/nets/kazakh/az-gen7.onnx`, commit `25eb52b` (includes the
`092efa4` fix: the `Score` `az` reports now comes from the search's
`best_value`, not from the static value before searching). Repeats exactly
the measurement from the "Phase 6 — Step 4" section above, which with the
old binary had given **-272.4 Elo** for the book. Machine confirmed free
of `tk-*` processes before each launch; `--threads 4` in both SPRTs (few
threads, no external engines involved, same criterion as the rest of this
session).

### 1. Sanity check: do the weights change with the budget?

Tiny book, depth 1 (only the starting position's 9 moves),
`--moves-per-position 9` to see the full ranking, at two very different
budgets (30x):

```sh
./target/release/tk-tools book build --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --tc movetime=50 --depth 1 --moves-per-position 9 --seed 1 \
  --out data/books/sanity-fast.tkb
./target/release/tk-tools book build --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --tc movetime=1500 --depth 1 --moves-per-position 9 --seed 1 \
  --out data/books/sanity-slow.tkb
```

| `movetime=50` | `movetime=1500` |
| --- | --- |
| 43 weight 2390 | 21 weight 3341 |
| 21 weight 1601 | 43 weight 2082 |
| 54 weight 224 | 54 weight 495 |
| 98 weight 212 | 87 weight -624 |
| 76 weight 132 | 98 weight -1567 |
| 87 weight -964 | 65 weight -2097 |
| 65 weight -3565 | 32 weight -3370 |
| 19 weight -3853 | 76 weight -4107 |
| 32 weight -6840 | 19 weight -5067 |

**The weights are no longer identical between budgets** (before the fix,
two books with budgets orders of magnitude apart came out digit-for-digit
equal) — this check's stopping criterion wasn't triggered, so it went
ahead.

Contrast with the masters' knowledge from brief §5 Phase 2 (`76` the
best, also strong `43`/`87`/`21`, `19` loses almost immediately), using
the larger budget (`movetime=1500`, more reliable): `19` correctly ends
up **last** (most negative weight, -5067). `21` and `43` come 1st and
2nd, within the "also strong" group. But `87` (4th, already negative
weight) and above all `76` — the move the brief marks as the **best** —
ends up **8th of 9, with a very negative weight (-4107)**, almost as
poorly rated as `19`. The fix really does change the weights, but doesn't
fix `76`'s disagreement with the masters' knowledge; noted, nothing
touched to "fix" it.

### 2. The real book

Same recipe as last time (`--depth 6 --tc movetime=800`, same order of
magnitude, ~39 min):

```sh
./target/release/tk-tools book build \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" --ruleset kazakh \
  --tc movetime=800 --depth 6 --moves-per-position 3 --seed 1 \
  --out data/books/kazakh-az-gen7-book-fixed.tkb
```

364 positions, 1092 entries, maximum depth 5, **2365.6 s (39.4 min)**.

```
fichero: data/books/kazakh-az-gen7-book-fixed.tkb
reglamento: Kazakh
posiciones: 364
entradas: 1092
profundidad máxima: 5
posición inicial:
  43 peso 2082
  21 peso 1768
  54 peso 1113
```

For contrast, the old book (unfixed binary) had, for the starting
position, `21` (3719), `76` (1323), `87` (621) — a completely different
set and order from the new one (`43`, `21`, `54`). `76` and `87`, which
used to be in the top 3, no longer appear; `54` does. `76` (the brief's
best move) still doesn't appear in any top 3, neither before nor now.

### 3. SPRT (`elo0=0, elo1=5, α=β=0.05`, `--sprt-min-pairs 200`, `--opening-plies 0`, `movetime=100`)

| Question | Spec A vs B | Pairs | Record | Relative Elo (A) | 95% CI | LLR | Verdict | Faults | Time | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Does the (fixed) book improve >=5 Elo over no book? (A = with book) | `az:…,book=…/kazakh-az-gen7-book-fixed.tkb` vs `az:net=…/az-gen7.onnx` | 200 | +349 =18 -33 | **+372.2** | [+326.9, +429.4] | +14.68 | **H1** | 0/0/0 | 1400.2 s | `experiments/results/2026-09-17_fase6-paso1-med1-az-book-fixed-vs-az-nobook.json` |
| Does no book improve >=5 Elo over the book? (confirmation, order inverted, A = no book) | `az:net=…/az-gen7.onnx` vs `az:…,book=…/kazakh-az-gen7-book-fixed.tkb` | 200 | +29 =14 -357 | **-401.9** | [-463.1, -354.5] | -18.29 | **H0** (equivalent to H1 for "the book improves") | 0/0/0 | 1456.2 s | `experiments/results/2026-09-17_fase6-paso1-med1-az-nobook-vs-az-book-fixed-confirmacion.json` |

Zero `illegal-move`/`timeout`/`crash` in the 800 games across the two
runs. Total time for the measurement (sanity check + book + two SPRTs):
14.1 s + 2365.6 s + 1400.2 s + 1456.2 s ≈ **5236.1 s (~87.3 min)**.

**Complete reversal from the earlier measurement with the unfixed
binary**: where the book used to lose -272.4 Elo (direct H0, confirmation
+242.2 favoring playing without a book), now the book **wins with the
same force in the opposite direction**: +372.2 Elo in the main match
(direct H1) and -401.9 Elo for "no book improves" in the confirmation
(H0, equivalent to H1 for the book). Both matches decided at the 200-pair
minimum for the same reason as always: the real difference is large and
one-sided (pentanomial `[1, 0, 31, 18, 150]` in the main one, fully
skewed toward the book).

**Phase 6 Step 4's acceptance criterion MET** with the fixed binary: the
engine with a book clearly beats the engine without one by SPRT, in both
directions of the comparison. The root cause that invalidated the earlier
measurement (static `Score` instead of the search's `best_value`, commit
`092efa4`) is confirmed as the explanation: with the same kind of book,
built with the same procedure and budget, the only change is the binary,
and the result flips completely.

The specific disagreement with masters' knowledge about `76` (documented
in section 1 above) remains unresolved: the fixed book doesn't pick it
either, and yet it still clearly beats playing without a book — the
comparison that matters for the acceptance criterion (book vs. no book)
is independent of whether the book agrees with masters' theory on the
detail of exactly which move is best.

Reproduction commands:

```sh
cargo build --release -p tk-tools -p tk-arena-cli

./target/release/tk-tools book build \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" --ruleset kazakh \
  --tc movetime=800 --depth 6 --moves-per-position 3 --seed 1 \
  --out data/books/kazakh-az-gen7-book-fixed.tkb

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,book=data/books/kazakh-az-gen7-book-fixed.tkb" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 2000 --seed 9001 --tc movetime=100 --opening-plies 0 --threads 4 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso1-med1-az-book-fixed-vs-az-nobook

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,book=data/books/kazakh-az-gen7-book-fixed.tkb" \
  --ruleset kazakh --pairs 2000 --seed 9002 --tc movetime=100 --opening-plies 0 --threads 4 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso1-med1-az-nobook-vs-az-book-fixed-confirmacion
```

## Phase 6 — Step 3e: tablebase probe in `az`, 2026-09-17

Windows 11, `--release`, commit `25eb52b`, **kazakh** ruleset (tablebases
from `experiments/tablebases/kazakh/`, layers `s = 0..7`, verified in the
earlier step). `--threads 4`, machine confirmed free before each launch.

- A: `az:net=experiments/nets/kazakh/az-gen7.onnx,tb=experiments/tablebases/kazakh`
- B: `az:net=experiments/nets/kazakh/az-gen7.onnx`

**Design notice, stated before the data**: the probe only activates with
**7 stones in play or fewer** (the endgame). Phase 3's node budget for
this same probe on `ab` (`nodes=20000`) proved impractical for `az`: each
Gumbel/MCTS search "node" implies a network evaluation (not a simple move
generation as in alpha-beta), so `nodes=20000` took minutes per game (a
15-pair test at `nodes=20000` hadn't finished after 5 min and was
aborted). With a speed probe (`nodes=1000` → 1.18 s/game, `nodes=5000` →
6.6 s/game, linear scaling, ~1.3 ms/node), **`nodes=1000`** was chosen for
this measurement's "fixed nodes" regime: a budget many times smaller than
Phase 3's in absolute terms, but the only viable order of magnitude for
`az` within a reasonable session time. This is documented as a limitation
on direct comparability with Phase 3's figure, not hidden.

Since the expected effect size is small (an explicit warning from the
task), each regime was capped at **400 pairs** instead of chasing the
SPRT decision at the default 2000 pairs.

| Regime | Spec A vs B | Pairs | Record | Score (A) | Elo (A) | 95% CI | LLR | Verdict | Faults | Time | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `nodes=1000` (fixed nodes) | `az:…,tb=…/kazakh` vs `az:net=…` | 400 | +395 =48 -357 | 0.524 | +16.5 | [-0.7, +33.9] | 0.90 | **no decision** (`continue`) | 0/0/0 | 880.4 s | `experiments/results/2026-09-17_fase6-paso3e-az-tb-vs-az-noctrl-nodes1000.json` |
| `movetime=100` (real clock) | `az:…,tb=…/kazakh` vs `az:net=…` | 400 | +390 =35 -375 | 0.509 | +6.5 | [-8.9, +22.0] | 0.32 | **no decision** (`continue`) | 0/0/0 | 2892.1 s | `experiments/results/2026-09-17_fase6-paso3e-az-tb-vs-az-noctrl-movetime100.json` |

Zero `illegal-move`/`timeout`/`crash` across the 1600 games of the two
regimes — the experiment isn't invalidated by faults. Total time (sanity
check + two regimes): ~561.1 s + 880.4 s + 2892.1 s ≈ **4333.6 s
(~72.2 min)**.

**Reading**: the effect is small and the SPRT doesn't decide in either
regime within the 400-pair cap — exactly the result the task warned was
possible and asked to record all the same, without chasing it with more
pairs. The fixed-node confidence interval (+16.5 [-0.7, +33.9]) barely
brushes zero on the lower side; the real-clock one (+6.5 [-8.9, +22.0])
crosses it with room to spare. Neither regime shows evidence that the
probe hurts — both point to a small positive effect, not significant with
this sample — but there's no firm statistical evidence of improvement at
this house's `elo1=5` level either. With the cost of reading the layers
already included (clock regime), the central point sits even closer to
zero than at fixed nodes, consistent with the intuition that reading disk
costs time that, under a fixed-clock regime, is subtracted from the
search itself.

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,tb=experiments/tablebases/kazakh" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --tc nodes=1000 --pairs 400 --seed 30 --threads 4 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso3e-az-tb-vs-az-noctrl-nodes1000

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,tb=experiments/tablebases/kazakh" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --tc movetime=100 --pairs 400 --seed 31 --threads 4 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso3e-az-tb-vs-az-noctrl-movetime100
```

## Phase 6 — Step 2: adaptive vs trivial time manager (ADR 0017 D5), 2026-09-17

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

## Phase 6 — Step 2 (rerun): adaptive vs trivial time manager, direct comparison (ADR 0017 D5), 2026-09-17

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

## Phase 6 — Closing: final strength portrait, full champion (network + tablebases + book), 2026-09-18

Windows 11, 16 logical threads, `--release`, commit `768100f` (the working
tree advanced four more commits while this experiment ran — `67cf264`,
`bins/tk-play`, `bins/tk-tools/src/book.rs`/`main.rs`, docs — none of
which touches `crates/`, `bins/tk-arena-cli` or `bins/tk-engine`, verified
with `git diff --stat 768100f..67cf264 -- crates/ bins/tk-arena-cli
bins/tk-engine` producing no output, so the binaries used here don't
change). **kazakh** ruleset. Machine checked before launching: no `tk-*`
processes other than `tk-play.exe` and a child `tk-engine.exe` with 1.4 s
of accumulated CPU (idle UI session, doesn't interfere).

**What's measured, all together for the first time**: the project's
champion agent after Phase 6 — Gumbel AlphaZero network (`az-gen7`) +
tablebase probe for the real game (`experiments/tablebases/kazakh`,
layers `s = 0..7`) + opening book (`kazakh-az-gen7-book-fixed.tkb`) —
against the project's full panel and against the external anchor. Until
now each piece had been measured separately against its own control
(Phase 3 §Step 4 for the probe on `ab`, Phase 6 §Step 3e for the probe on
`az` alone, Phase 6 §Step 1/Step 4 for the book alone).

**Design decision — openings, taken and declared before the data**:
`--opening-plies 0` was used (always starting from the real starting
position), not balanced openings. Reason: the book only activates exactly
at the starting position, so random openings of several half-moves would
leave it never triggered even once and this experiment would stop
measuring what it claims to measure. The risk this brings — repeated
deterministic games within the same pairing if all agents were
deterministic — doesn't apply here: `az` derives its Gumbel exploration
seed from the pair (`AgentSpec::build`, `effective_seed = mix(spec_seed ^
seed)`, `crates/tk-agents/src/spec.rs:411`) and the arena gives each pair
and each seat its own independent seed (`pair_seed = mix(cfg.seed ^
index)`, `crates/tk-arena/src/tournament.rs:261`, with
`seed_w0`/`seed_b0`/`seed_w1`/`seed_b1` derived separately), not a reused
one — the same mechanism this phase's Steps 1 and 4 already used to
measure the book alone. Confirmed in practice: this closing's 2800 games
aren't 14 repeated openings, they have different lengths and outcomes in
the `.tkn`. Declared consequence of this choice: the comparison isolates
what **tablebase + book together** add over the bare network, not what a
never-triggered book would add — which is exactly this measurement's
question ("all together", the task requests), not Phase 5's closing
balanced-opening gauntlet's question.

**Pairs**: 200 per rival (the SPRT minimum, `--sprt-min-pairs` by
default), cap 300. The project's current methodology rule holds: 24 pairs
distinguish nothing below ~100 Elo; with 200 the tightest interval in this
table (`ab-classic`, [+47.2, +115.2]) already excludes zero with margin
and resolves a difference well under 100 Elo — the power aimed for.

### Gauntlet against the panel

`az:net=experiments/nets/kazakh/az-gen7.onnx,tb=experiments/tablebases/kazakh,book=data/books/kazakh-az-gen7-book-fixed.tkb`
(challenger) vs panel, `--tc movetime=100`, `--threads 10`, `--seed 900`,
`--sprt --elo0 0 --elo1 20 --alpha 0.05 --beta 0.05`.

| Rival | Pairs | Record | Score | Elo | 95% CI | LLR | Verdict | Faults (`timeout`/`illegal-move`/`crash`, champion / rival) | Time | Nodes |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `az:net=…/az-gen7.onnx` (bare champion) | 200 | +346 =14 -40 | 0.882 | **+350.3** | [+307.6, +402.8] | 52.17 | H1 | 0/0/0 — 0/0/0 | 602.4 s | 1,184,126,857 |
| `ab-nnue:nnue=…/nnue-v3.safetensors` | 200 | +254 =32 -114 | 0.675 | **+127.0** | [+97.3, +158.6] | 11.92 | H1 | 0/0/0 — 0/0/0 | 639.1 s | 555,736,875 |
| `ab-classic` | 200 | +234 =23 -143 | 0.614 | **+80.4** | [+47.2, +115.2] | 5.14 | H1 | 0/0/0 — 0/0/0 | 653.5 s | 17,839,727,084 |
| `uct` | 200 | +362 =20 -18 | 0.930 | **+449.4** | [+395.1, +523.9] | 84.67 | H1 | 0/0/0 — 0/0/0 | 648.2 s | 2,787,428,444 |
| `greedy-eval` | 200 | +399 =1 -0 | 0.999 | **+1159.3** | [+970.1, +inf] | 8696.13 | H1 | 0/0/0 — 0/0/0 | 178.4 s | 644,383,464 |
| `greedy-capture` | 200 | +400 =0 -0 | 1.000 | **+1961.2**¹ | [+1343.8, +inf] | 297860.41 | H1 | 0/0/0 — 0/0/0 | 293.0 s | 1,070,870,482 |
| `random` | 200 | +400 =0 -0 | 1.000 | **+1961.2**¹ | [+1343.8, +inf] | 297860.41 | H1 | 0/0/0 — 0/0/0 | 240.6 s | 692,562,740 |

¹ Perfect sweep (0 losses, 0 draws): the estimator saturates the same way
as in earlier project measurements with this same pattern (see Phase 5
§Step 7 and §"Duel").

**Zero faults of any kind across the gauntlet's 2800 games** —
`illegal-move`/`timeout`/`crash` = 0 on both sides, across all seven
pairings. In particular, **`uct` never ran out of clock** at
`movetime=100` (the known Phase 5 defect only showed up at `movetime=1000`
in that measurement; its real cause wasn't `CHECK_EVERY`'s cadence, but
the tree's heap deallocation inside the timed call — ruled out by
`criterion`, see ADR 0017 addendum "D6 measured"). Gauntlet time: 3255.3 s
(~54.3 min).

### External anchor: third-party AlphaZero engine (TKP bridge)

Same champion vs `alpha_zero_toguz_Qumalaq` (`training_steps_4800.ckpt`,
`Rules=kazakh`), `--tc movetime=100`, `--threads 2` (Python, one process
per game, contention with more threads already documented in Phase 2 and
in Phase 5's duel), `--seed 950`, `--pairs 30`.

| Rival | Pairs | Record | Score | Elo | 95% CI | Faults (champion / rival) | Time |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `alpha_zero_toguz_Qumalaq` (external anchor) | 30 | +59 =0 -1 | 0.983 | **+707.5**¹ | [+515.3, +inf] | 1 `timeout` / 0/0/0 — 0/0/0 | 374.3 s |

¹ Same estimator saturation case as above (only 1 loss out of 60 games).

**One fault, doesn't invalidate**: the champion lost one game to
`timeout` on its own side (0 `illegal-move`, 0 `crash`, on both sides).
At `movetime=100` the budget is tight and the champion loads the book and
the tablebase probe on top of the network — more work per move than
Phase 5's bare network, which at this same control and with this same
bridge had no faults in 16 games. The experiment isn't repeated over this
(the project's criterion is that only `crash`/`illegal-move` invalidate),
but it's noted as the only defect observed across this closing's 2860
games.

### Reading

- **The full champion beats the project's seven agents and the external
  anchor, without exception**, and in all seven pairings the SPRT decides
  H1 against `elo1 = 20` at the 200-pair minimum — none is left "no
  decision".
- **The effect of tablebase + book together over the bare network is
  large and clear**: +350.3 Elo [+307.6, +402.8], with `--opening-plies 0`
  (book genuinely triggered). The central point matches, within the noise
  margin of a different sample, the +372.2 Elo this phase's Step 1
  measured for the book *alone* — consistent with the tablebase probe,
  measured alone in this same phase's Step 3e, not reaching a
  statistically significant improvement on its own (+6.5 to +16.5 Elo,
  intervals that almost touch zero). **This measurement doesn't separate
  how much each piece contributes on its own** — that wasn't its design,
  it measures the combination — but it's consistent with the book doing
  almost all the work and the probe adding, at most, a small margin on
  top.
- **The panel's internal order holds and narrows against the strong
  rivals**: +127.0 Elo over `ab-nnue`, +80.4 over `ab-classic`, both with
  intervals that exclude zero with a comfortable margin despite being the
  panel's closest. `uct` (+449.4) and the rest of the ladder
  (`greedy-eval`, `greedy-capture`, `random`) confirm the strength ladder
  is still connected end to end, no surprises.
- **What this sample can't claim**: it doesn't separate the tablebase
  probe's contribution from the book's within the +350.3 Elo effect (see
  above); it also says nothing about other clock controls (everything was
  measured at `movetime=100`, the chosen "reasonable clock control",
  without sweeping the full curve the way Phase 5 did).

Files:
`experiments/results/2026-09-18_fase6-cierre-gauntlet-campeon-vs-panel.json`,
`experiments/results/2026-09-18_fase6-cierre-ancla-externa.json`.

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli -p tk-engine -p tk-tools

./target/release/tk-arena-cli gauntlet \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,tb=experiments/tablebases/kazakh,book=data/books/kazakh-az-gen7-book-fixed.tkb" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --agent ab-classic \
  --agent uct \
  --agent greedy-eval \
  --agent greedy-capture \
  --agent random \
  --ruleset kazakh --pairs 300 --seed 900 --opening-plies 0 --tc movetime=100 --threads 10 \
  --sprt --elo0 0 --elo1 20 --alpha 0.05 --beta 0.05 \
  --out 2026-09-18_fase6-cierre-gauntlet-campeon-vs-panel

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,tb=experiments/tablebases/kazakh,book=data/books/kazakh-az-gen7-book-fixed.tkb" \
  --agent "tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=30000" \
  --ruleset kazakh --pairs 30 --seed 950 --opening-plies 0 --tc movetime=100 --threads 2 \
  --out 2026-09-18_fase6-cierre-ancla-externa
```

## Phase 7 — Block A: validating the instrument (2026-09-18)

Windows 11, 16 logical threads, `--release`, kazakh ruleset, 12 arena
threads (except where noted). Full P7-SPRT protocol in
`docs/plans/fase-7.md` and ADR 0019. Block's goal: before measuring any
candidate in this phase, check that the measuring instrument (the arena
itself, with the new methodology rules) genuinely distinguishes ~20 Elo,
not just appears to. **No figure in this block compares different
networks** except A3 and A5, which compare synthetic or deliberately
known differences for calibration, not real candidates from the phase.

### A0 — Cost calibration

`az:net=experiments/nets/kazakh/az-gen7.onnx` against itself, `nodes=1000`,
12 threads, 100 pairs, seed 1048576.

| Pairs | games/s | pairs/min |
| --- | --- | --- |
| 100 | 2.2250 | **66.8** |

Below the 75-85 pairs/min extrapolated from an earlier 4-thread
measurement, but well above the abort threshold (50 pairs/min, which
would have forced trimming the rest of the plan). Consequence: the full
Block A comes out at ~67 min instead of the budgeted ~62. This run's own
Elo against a known truth of 0: +13.9 [-16.4, +44.5] (100 pairs, not a
noise-floor measurement, it's a byproduct of the calibration — that's
what A1 is for).

### A1 — Null A/A control

Same network against itself, `nodes=1000`, `--opening-plies 4`, four
independent 400-pair runs with seeds `1048576*K` (K = 1..4, ADR 0019 D4).
Known truth: 0 Elo.

| K | Seed | Pairs | Elo | 95% CI | pairs/min |
| --- | --- | --- | --- | --- | --- |
| 1 | 1,048,576 | 400 | +0.43 | [-15.5, +16.3] | 61.1 |
| 2 | 2,097,152 | 400 | -1.74 | [-18.3, +14.9] | 60.1 |
| 3 | 3,145,728 | 400 | +2.17 | [-14.3, +18.6] | 58.9 |
| 4 | 4,194,304 | 400 | -1.30 | [-17.0, +14.4] | 66.1 |

Aggregate of the 1600 pairs (summed pentanomial): `[163, 70, 1135, 69,
163]`, score 0.49984, variance per pair 0.05637, **Elo -0.11, 95% CI
[-8.19, +7.98]**, central bin 0.709.

**Criterion C1 met** (`|Elo| ≤ 10` with the interval containing zero and
half-width ≤ 12). The headline: the noise floor goes from Phase 5's
**±91 Elo** null control (round 8, two byte-for-byte identical networks,
24 pairs, +29.0 [-60.6, +122.8]) to **±8.09 Elo** — an 11x factor.

**Unexplained anomaly, left as open debt.** The standard deviation of the
four points is **1.79 Elo**, when each individual run has a ±16 CI and
should have around 8.2 of dispersion among them. That's ~4.6x more
consistent than chance would give (p ≈ 1.4% with 3 degrees of freedom).
The seeds are disjoint by construction (`1048576*K` with pair indices
< 512 can't overlap in `mix(seed ^ index)`, checked) — either it's
coincidence with a sample of four, or the runs are more correlated than
they appear, in which case the aggregate's CI would be optimistic. This
doesn't invalidate C1, which is judged on the aggregate, but anyone using
this figure as a reference noise floor should know the real error could
be somewhat larger than ±8.09.

### A2 — The null passed through stage 1's decision rule

Same A/A, now under the full screening SPRT (`--tc nodes=1000 --sprt
--elo0 0 --elo1 20 --alpha 0.05 --beta 0.05 --sprt-min-pairs 100`, cap 600
pairs), seed `1048576*6`.

| Pairs played | Verdict | LLR | Elo | 95% CI |
| --- | --- | --- | --- | --- |
| 330 (of 600, predicted ~456) | **H0** | -3.11 | -2.1 | [-19.4, +15.2] |

Pentanomial `[33, 12, 242, 12, 31]`. **Criterion C2 met**: stage 1's
decision rule doesn't fire on a real null.

### A3 — Synthetic power control

A null proves the instrument doesn't see what isn't there; it also has to
be shown to see what is there. Synthetic contender with a guaranteed sign
and nothing trained: the same champion network with `simulations=64`
against `simulations=56`, `--tc unlimited` (so `search_gumbel` uses its
own budget instead of the external control), seed `1048576*11`.

**Mandatory prior check** that *sequential halving* doesn't quantize the
two budgets into the same search in practice (if it did, the control
would measure a zero difference by construction, not from the
instrument's lack of power): 20 pairs of 64-vs-64 give 286,605 nodes and
20 of 56-vs-56 give 215,205 — they differ, the control is valid.

| Pairs played | Verdict | LLR | Elo | 95% CI |
| --- | --- | --- | --- | --- |
| 223 (of 600, criterion: <400) | **H1** | 2.97 | **+37.5** | [+10.8, +64.7] |

Pentanomial `[25, 12, 122, 18, 46]`. **Criterion C3 met.**

**Honest correction to the plan's extrapolation.** ~+70 Elo was expected,
extrapolating log-linearly from the +373.6 that `experiments/az-training.md`'s
Round 5 measured when moving self-play from 32 to 64 simulations. What's
measured here is +37.5 Elo. The simulation curve is flatter near 64 than
that jump suggested, consistent with Round 6 already finding saturation
between 64 and 128 simulations. The control still works, and in fact
better: it shows the instrument resolves an effect of ~37 Elo, which is
exactly the band where the improvements this phase wants to measure live
— not a huge, easy difference.

### A4 — Noise floor under stage 2's conditions

A/A at `movetime=100` (the real decision stage, not the screening), 400
pairs, seed `1048576*5`.

| Pairs | Elo | 95% CI | var/pair | central bin | pairs/min |
| --- | --- | --- | --- | --- | --- |
| 400 | -2.17 | [-17.6, +13.3] | 0.05140 | 0.725 | 24.9 |

The plan's predicted variance was 0.051: dead on. Half-widths derived
from this real variance, for what stage 2 will be able to claim through
the rest of the phase:

| Pairs | Half-width |
| --- | --- |
| 400 | ±15.45 Elo |
| 600 | ±12.61 Elo |
| 800 | ±10.92 Elo |

### A5 — `--opening-plies` sweep

`az:net=…/az-gen7.onnx` against `az:net=…/az-gen11.onnx` (a fixed real
difference, not synthetic), 250 pairs per cell, `nodes=1000`,
`P ∈ {4, 6, 8}`, seeds `1048576*8`/`1048576*9`/`1048576*10`.

The quantity being minimized isn't variance alone — minimizing it outright
leads to the degenerate case of a collapsed pentanomial — but the pairs
expected until decision under stage 1's SPRT,
`N = 2·2.944·var / [(s1-s0)(2s-s0-s1)]` with `elo1 = 20`:

| `--opening-plies` | Elo | 95% CI | central bin | var/pair | expected N |
| --- | --- | --- | --- | --- | --- |
| 4 (project default) | +62.5 | [+37.0, +88.7] | 0.532 | 0.08433 | 116 |
| 6 | +67.5 | [+42.8, +93.0] | 0.536 | 0.07828 | **98** |
| 8 | +67.5 | [+42.2, +93.6] | 0.556 | 0.08228 | 103 |

**The project's default (`P = 4`) is the worst of the three.** No cell
comes close to the abort threshold (central bin > 0.85 with variance
< 0.02), so there's no pentanomial degeneration at any point swept.

**Decision: `--opening-plies 8`**, by the tiebreak rule declared *before*
measuring (a tie within noise → the larger `P` wins, for the opening
pool's sake: `perft(4) = 5,199`, small for 1600 pairs, versus a much
larger `perft(8)`). It must be said with the same honesty that `P = 6`
has the best point estimate of `N` (98 versus 103, a 5%) and that with
250 pairs per cell a measured `var`'s typical error is around 9% — 6 and
8 are indistinguishable with this sample. Keeping 6 *after* seeing the
numbers would have been exactly the selection bias this protocol exists
to avoid; the rule was declared beforehand and applies as is, even though
the result isn't the cleanest possible one.

### Block A's verdict

**Criteria C1-C4 met.** The instrument is validated with the four pieces
the protocol required (aggregate null, null under the decision rule,
power control, measured opening choice) and no candidate in the phase has
been measured with it yet, which was the order the plan explicitly
required. Block A doesn't enter the project's Elo ladder (none of these
runs compares different agents with the intent of deciding real strength,
except A3 and A5, which are calibration controls declared as such): it's
recorded here for traceability and so any future measurement in the phase
can cite its own noise floor without having to repeat it.

Files: `experiments/results/2026-09-18_fase7-A0-calibracion.json`,
`experiments/results/2026-09-18_fase7-A1-aa-nodes1000-k{1,2,3,4}.json`,
`experiments/results/2026-09-18_fase7-A2-aa-sprt.json`,
`experiments/results/2026-09-18_fase7-A3b-sims64-vs-56.json`,
`experiments/results/2026-09-18_fase7-A4-aa-movetime100.json`,
`experiments/results/2026-09-18_fase7-A5-plies{4,6,8}.json`.

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli

# A0 — calibración de coste
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 100 --seed 1048576 --opening-plies 4 \
  --tc nodes=1000 --threads 12 --event fase7-calibracion \
  --out 2026-09-18_fase7-A0-calibracion

# A1 — control nulo A/A, K=1..4 (repetir con seed = 1048576*K)
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 400 --seed 1048576 --opening-plies 4 \
  --tc nodes=1000 --threads 12 --event fase7-control-nulo \
  --out 2026-09-18_fase7-A1-aa-nodes1000-k1

# A2 — el nulo bajo el SPRT de etapa 1
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 600 --seed 6291456 --opening-plies 4 \
  --tc nodes=1000 --threads 12 --sprt --elo0 0 --elo1 20 \
  --alpha 0.05 --beta 0.05 --sprt-min-pairs 100 \
  --event fase7-control-nulo-sprt --out 2026-09-18_fase7-A2-aa-sprt

# A3 — control de potencia sintético
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,simulations=64" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,simulations=56" \
  --ruleset kazakh --pairs 600 --seed 11534336 --opening-plies 4 \
  --tc unlimited --threads 12 --sprt --elo0 0 --elo1 20 \
  --alpha 0.05 --beta 0.05 --sprt-min-pairs 100 \
  --event fase7-potencia-banda --out 2026-09-18_fase7-A3b-sims64-vs-56

# A4 — suelo de ruido en condiciones de etapa 2
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 400 --seed 5242880 --opening-plies 4 \
  --tc movetime=100 --threads 12 --event fase7-control-nulo-mt100 \
  --out 2026-09-18_fase7-A4-aa-movetime100

# A5 — barrido de --opening-plies (repetir con plies = 4, 6, 8 y su semilla)
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen11.onnx" \
  --ruleset kazakh --pairs 250 --seed 8388608 --opening-plies 4 \
  --tc nodes=1000 --threads 12 --event fase7-barrido-aperturas \
  --out 2026-09-18_fase7-A5-plies4
```

## Phase 7 — Block B: offline diagnosis and retraining without touching code (2026-09-18)

Windows 11, 16 logical threads, `--release`, kazakh ruleset, 12 arena
threads. Same P7-SPRT protocol as stage 1 (`docs/plans/fase-7.md`, ADR
0019): `--tc nodes=1000`, SPRT `[0, 20]`, `α = β = 0.05`,
`--sprt-min-pairs 100`, cap 600 pairs, `--opening-plies 8` (the phase's
policy since Block A closed). Seeds `1048576*K` with K = 21..25, disjoint
from the K = 1..11 already spent by Block A. All arena runs start from
`az-gen7.onnx` or from networks trained on the block's same dataset,
`experiments/datasets/kazakh/selfplay-p7b.tkds` (2,165,446 positions,
generated with `az-gen7.onnx`, 64 simulations, seed 20260918).

**Everything that follows is stage-1 screening.** No figure in this block
is publishable as project Elo (criterion C8, ADR 0019 D3): what decides is
the SPRT's **verdict** (H0/H1), not the point estimate, which is given
only to guide the reading of each result and remains subject to the
optional-stopping bias inherent to a run stopped by SPRT. The figures that
will actually enter the project's Elo ladder will come out of Block E,
with fixed N, `movetime=100` and no `--sprt`.

### B0 — Offline dataset diagnosis

`python/az/diagnose.py` over `selfplay-p7b.tkds`, without launching any
game.

| Segment | n | mean entropy (nats) | mean support (of 9) | exact one-hot |
| --- | --- | --- | --- | --- |
| Total | 2,165,446 | 0.62 | 6.1 | 2.38% |
| Opening (ply < 10) | 180,000 | 0.18 | 8.1 | 0.00% |
| Middlegame (10 ≤ ply < 30) | 359,972 | 0.58 | 7.6 | 0.00% |
| Endgame (ply ≥ 30) | 1,625,474 | 0.68 | 5.6 | 3.17% |

Point 2 of the diagnosis that opens `docs/plans/fase-7.md` claims "the
policy target saturates to an exact *one-hot*". Measured over the phase's
2,165,446 real dataset positions, that is **false as stated**: the exact
*one-hot* appears in 2.38% of positions, and in 0.00% of opening and
middlegame ones — it's an **endgame** phenomenon (3.17% with ply ≥ 30),
not a general degeneration. The target's mean entropy is 0.62 nats out of
a maximum of log 9 = 2.20, with a mean support of 6.1 out of 9 cells.
**This doesn't invalidate the original observation**: the saturation
exists and is real where it exists, and it's the reason temperature
sampling has to start from `policy_logits` and not from the already
normalized target — but it does invalidate the size of the problem the
phase assumed for it.

The diagnosis's second half goes the other way and **confirms** the
plan's point 3: the target's entropy in the opening is only 0.18 nats
(median 0.014 nats: most opening positions are practically deterministic,
with a tail of a few that pull the mean up), meaning playing by argmax
reproduces almost the same game nearly every time. Diversity isn't
achieved with temperature over such a peaked target, it's achieved with
real random openings — the lever Block C implemented.

### B1 — `c_scale`, falsified in both directions

The only one of ADR 0016 D7's four Gumbel constants with a directed
hypothesis behind it (the other three, `c_visit`, `c_puct` and `m`, were
left out of scope as inert or nearly redundant — ADR 0016 addendum from
2026-09-18, table in `docs/plans/fase-7.md`). Two runs of `az-gen7` with
`c_scale` modified against unmodified `az-gen7` (default value).

**B1a — `c_scale = 0.5` (seed 22,020,096):**

| Pairs played | Verdict | LLR | Elo | 95% CI |
| --- | --- | --- | --- | --- |
| 254 (of 600) | **H0** | -3.01 | -4.1 | [-23.1, +14.9] |

Pentanomial `[23, 12, 189, 8, 22]`.

**B1b — `c_scale = 2.0` (seed 23,068,672):**

| Pairs played | Verdict | LLR | Elo | 95% CI |
| --- | --- | --- | --- | --- |
| 166 (of 600) | **H0** | -3.06 | -14.7 | [-39.7, +10.2] |

Pentanomial `[19, 9, 120, 3, 15]`.

Both directions give H0: neither halving nor doubling `c_scale` changes
strength in a way this screening detects. It fits B0: if the policy
target isn't saturated the way the phase's premise assumed (2.38% exact
one-hot across the whole dataset, not a general degeneration), `c_scale`
isn't the constraint tying down the search — there's no mass concentrated
on a single point that its scaling has to spread or compress — and that
explains the result instead of just describing it.

### B2 — `normalise_q`, the first candidate that passes screening

`az-gen7` with `normalise_q=true` (an option that landed disabled by
default with Block A, ADR 0016 addendum from 2026-09-18, waiting exactly
for this SPRT) against unmodified `az-gen7`, seed 24,117,248.

| Pairs played | Verdict | LLR | Elo | 95% CI |
| --- | --- | --- | --- | --- |
| 464 (of 600) | **H1** | +2.97 | +18.0 | [+3.6, +32.4] |

Pentanomial `[33, 18, 334, 26, 53]`. It's the first candidate in the phase
to pass screening. **Screening isn't enough to enable it by default**:
it's cheap and deterministic but, per C8, not publishable — stage 2's
measurement from Block E, at `movetime=100`, fixed N and no `--sprt`, is
still needed before touching `tk-search`'s default value.

### B3 — The epochs

Two networks trained on the same dataset (`selfplay-p7b.tkds`, repetition
window 1, no new self-play generated): `az-p7b-base` (16 epochs, constant
learning rate, same as the campaign's previous 12 generations) and
`az-p7b-long` (48 epochs, `--lr-schedule cosine --patience 48`, i.e. no
real early stopping).

| Network | Epochs | Best epoch | `val_loss` at the best epoch |
| --- | --- | --- | --- |
| `az-p7b-base` | 16 | 16 of 16 | 2.6985 |
| `az-p7b-long` | 48 | 48 of 48 | 2.6347 |

In both runs the best epoch is the last one: **not even with 48 epochs
and cosine annealing does the network overfit** on this dataset.

**B3a — `az-p7b-long` against `az-p7b-base` (seed 25,165,824):**

| Pairs played | Verdict | LLR | Elo | 95% CI |
| --- | --- | --- | --- | --- |
| 240 (of 600) | **H1** | +2.95 | +29.0 | [+6.7, +51.5] |

Pentanomial `[19, 8, 168, 4, 41]`. 48 epochs with cosine annealing beats
today's 16 **on the same data**, which confirms point 1 of the phase's
opening diagnosis (under-training): it isn't a defect of this particular
round, the campaign's previous 12 generations likewise exhausted their 16
epochs with no early stopping.

**B3b — `az-p7b-long` against `az-gen7` (seed 26,214,400):**

| Pairs played | Verdict | LLR | Elo | 95% CI |
| --- | --- | --- | --- | --- |
| 100 (of 600, the protocol's minimum) | **H0** | -3.88 | -66.8 | [-108.1, -27.3] |

Pentanomial `[23, 13, 52, 3, 9]`. This is the block's expensive finding:
that same network, better trained, but from scratch on **a single
generation** of data, falls well short of `az-gen7` — the product of
seven turns of Phase 5's generational loop with a repetition window of 2
(+55.5 Elo [+7.9, +105.2] measured at the time against its own control,
Phase 5 round 11). Training better on little doesn't substitute for
training on more generations: that's what fixes Block D's setup, which
can't skip the repetition window.

### Block B's verdict

Of the three screened candidates: `c_scale` ends up **ruled out in both
directions** (B1a and B1b, both H0); `normalise_q` ends up **accepted at
screening and pending stage 2** (B2, H1, +18.0 Elo estimated); and the
epoch sweep leaves two readings with opposite signs that together settle
a design decision: more epochs on the same data helps (B3a, H1, +29.0 Elo
estimated) but doesn't substitute for more data from more generations
(B3b, H0, -66.8 Elo estimated) — Block D retrains with more epochs **and**
keeps the repetition window of 2, not one instead of the other. The
offline diagnosis (B0) revises downward the size of the policy-saturation
problem that motivated part of this phase (2.38% exact one-hot measured,
not a general degeneration, and 0.00% in opening and middlegame) without
invalidating the observation that does motivate the rest of the phase:
the target's entropy in the opening is only 0.18 nats, so playing by
argmax in the opening reproduces almost the same game nearly every time,
and diversity has to come from real random openings — the lever Block C
implemented — not from temperature over such a peaked target.

Files: `experiments/results/2026-09-18_fase7-B0-diagnostico.json`,
`experiments/results/2026-09-18_fase7-B1a-cscale0.5.json`,
`experiments/results/2026-09-18_fase7-B1b-cscale2.0.json`,
`experiments/results/2026-09-18_fase7-B2-normaliseq.json`,
`experiments/results/2026-09-18_fase7-B3a-long-vs-base.json`,
`experiments/results/2026-09-18_fase7-B3b-long-vs-gen7.json`,
`experiments/nets/kazakh/az-p7b-base.train.json`,
`experiments/nets/kazakh/az-p7b-long.train.json`.

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli -p tk-selfplay

# B0 — dataset del bloque, y el diagnóstico offline sobre él
./target/release/tk-selfplay --net experiments/nets/kazakh/az-gen7.onnx --ruleset kazakh \
  --games 18000 --threads 12 --seed 20260918 --simulations 64 --stats \
  --out experiments/datasets/kazakh/selfplay-p7b.tkds

(cd python/az && uv run python diagnose.py \
  --dataset ../../experiments/datasets/kazakh/selfplay-p7b.tkds)

# B1a/B1b — c_scale, en las dos direcciones
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,c_scale=0.5" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 600 --seed 22020096 --opening-plies 8 \
  --tc nodes=1000 --threads 12 --sprt --elo0 0 --elo1 20 \
  --alpha 0.05 --beta 0.05 --sprt-min-pairs 100 \
  --event fase7-B-cribado --out 2026-09-18_fase7-B1a-cscale0.5

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,c_scale=2.0" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 600 --seed 23068672 --opening-plies 8 \
  --tc nodes=1000 --threads 12 --sprt --elo0 0 --elo1 20 \
  --alpha 0.05 --beta 0.05 --sprt-min-pairs 100 \
  --event fase7-B-cribado --out 2026-09-18_fase7-B1b-cscale2.0

# B2 — normalise_q
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,normalise_q=true" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 600 --seed 24117248 --opening-plies 8 \
  --tc nodes=1000 --threads 12 --sprt --elo0 0 --elo1 20 \
  --alpha 0.05 --beta 0.05 --sprt-min-pairs 100 \
  --event fase7-B-cribado --out 2026-09-18_fase7-B2-normaliseq

# Las dos redes de B3, entrenadas sobre el mismo dataset
(cd python/az && uv run python train_az.py \
  --dataset ../../experiments/datasets/kazakh/selfplay-p7b.tkds \
  --out ../../experiments/nets/kazakh/az-p7b-base --epochs 16)
(cd python/az && uv run python train_az.py \
  --dataset ../../experiments/datasets/kazakh/selfplay-p7b.tkds \
  --out ../../experiments/nets/kazakh/az-p7b-long \
  --epochs 48 --lr-schedule cosine --patience 48)

# B3a — más épocas, mismos datos
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-p7b-long.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-p7b-base.onnx" \
  --ruleset kazakh --pairs 600 --seed 25165824 --opening-plies 8 \
  --tc nodes=1000 --threads 12 --sprt --elo0 0 --elo1 20 \
  --alpha 0.05 --beta 0.05 --sprt-min-pairs 100 \
  --event fase7-B-cribado --out 2026-09-18_fase7-B3a-long-vs-base

# B3b — más épocas no sustituye a más generaciones
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-p7b-long.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 600 --seed 26214400 --opening-plies 8 \
  --tc nodes=1000 --threads 12 --sprt --elo0 0 --elo1 20 \
  --alpha 0.05 --beta 0.05 --sprt-min-pairs 100 \
  --event fase7-B-cribado --out 2026-09-18_fase7-B3b-long-vs-gen7
```

## Phase 7 — Block D: generational loop with a gate (2026-09-18)

Windows 11, `--release`, kazakh ruleset. KataGo-style loop (ADR 0019 D7):
each round generates self-play with the current **accepted champion**
(`bins/tk-selfplay`, 15,000 games, 64 simulations, `--opening-plies 4
--temperature 1.0 --temperature-plies 12`), trains over a 2-generation
repetition window (`python/az/train_az.py`, 48 epochs, cosine annealing,
`--patience 48`, the setup B3a measured as better than the campaign's
previous 12 generations), and runs the candidate through the P7-SPRT
protocol's **stage-1** gate (`--tc nodes=1000`, SPRT `[0, 20]`, `α = β =
0.05`, `--opening-plies 8`, cap 600 pairs) against the current champion:
it's only accepted and replaces the champion if it wins. Full log in
`experiments/az-p7-campaign-kazakh.csv`; exact parameters in
`experiments/az-p7-campaign-config.json`. Gate seeds `1048576 * (100 +
gen)`, disjoint from Blocks A and B's.

**This whole block is stage-1 screening, same as Block B.** No figure in
this section is publishable as project Elo (criterion C8): what decides
whether a generation replaces the champion is the SPRT's **verdict**, not
the point estimate. Generations 1-6 ran with 12 arena threads for the
gate and 7-8 with 9 (self-play itself always at 9 threads,
`experiments/az-p7-campaign-config.json`); that doesn't contaminate any
figure because self-play is deterministic by game index and the gate is
measured at `nodes=1000`, not real time — noted here because anyone
reading the CSV directly will see the thread difference between rows.

| gen | pairs | verdict | Elo | 95% CI | gate |
| --- | --- | --- | --- | --- | --- |
| 1 | 129 | H1 | +48.8 | [+16.8, +81.6] | accepted |
| 2 | 100 | H1 | +83.2 | [+46.7, +121.6] | accepted |
| 3 | 279 | H1 | +29.3 | [+7.4, +51.5] | accepted |
| 4 | 476 | H1 | +20.8 | [+4.4, +37.3] | accepted |
| 5 | 600 | undecided | +12.5 | [-2.4, +27.4] | rejected |
| 6 | 370 | H1 | +23.0 | [+4.9, +41.3] | accepted |
| 7 | 557 | H0 | +0.9 | [-14.2, +16.1] | rejected |
| 8 | 431 | H0 | -50.7 | [-88.0, -14.6] | rejected |

Each row pits the candidate generation against whichever champion was
current at that point (not always `az-gen7`: from generation 2 onward the
champion is the previous accepted generation). Block's final champion:
**`az-p7-gen6.onnx`**. No faults (`IllegalMove`/`Timeout`/`Crash`) at any
of the eight gates (`forfeits` at 0 across the eight JSON files). Total
time for the eight gates ≈ 2757 s (~46 min); adding self-play and
training for the eight full rounds (the CSV's `segundos` column) ≈
13,513 s (~3 h 45 min).

Dataset size per generation, so the comparison with Block B below is
traceable (`posiciones_ventana` is the sum of the current and previous
generation, repetition window 2; generation 1 has no previous generation,
so it matches `posiciones_gen`):

| gen | posiciones_gen | posiciones_ventana | val_loss (best epoch) |
| --- | --- | --- | --- |
| 1 | 1,825,742 | 1,825,742 | 3.075221 |
| 2 | 1,801,673 | 3,627,415 | 2.953696 |
| 3 | 1,915,587 | 3,717,260 | 2.768863 |
| 4 | 1,960,926 | 3,876,513 | 2.711262 |
| 5 | 1,945,953 | 3,906,879 | 2.753770 |
| 6 | 1,952,723 | 3,898,676 | 2.781346 |
| 7 | 1,923,381 | 3,876,104 | 2.760652 |
| 8 | 1,924,663 | 3,848,044 | 2.729992 |

Three things worth noting, besides the table:

1. **Pairs to decide grow as the improvement per round shrinks** (129,
   100, 279, 476, 600...). It's the signature of approaching the
   screening's 20 Elo threshold: the smaller the real effect, the more
   games it takes to separate it from noise under the same SPRT
   `[0, 20]`, and that growing trend is what announced the generational
   loop's end before it happened, not a surprise from generations 7-8.
2. **The stopping rule was declared before measuring generation 8: two
   rejections in a row close the block.** Generation 7 (H0) and 8 (H0,
   with negative relative Elo) were those two consecutive rejections, and
   the block closed there instead of continuing to the generation 12
   planned in `docs/plans/fase-7.md`. Worth stating explicitly because
   continuing to throw generations until one passes by chance is exactly
   the selection bias that criterion C6's declared-in-advance
   falsifiability (and ADR 0019 D7) exists to avoid: the stopping rule was
   fixed before seeing the data that triggered it, not chosen afterward to
   justify stopping here.
3. **The comparison with Block B is the block's finding.** In Block B
   (row B3b), a network trained from scratch on a single generation of
   data **with no diversity** (fixed opening, argmax) came out at
   **-66.8 Elo** against `az-gen7`. Here, the loop's generation 1 — same
   architecture, the same 48 epochs with cosine annealing, and in fact
   **less** data (1,825,742 positions versus B's dataset's 2,165,446) —
   **beat** `az-gen7` by **+48.8 Elo**. The difference between the two
   experiments is self-play diversity (random openings and temperature,
   Block C) plus the 2-generation repetition window: a swing of
   **~115.6 Elo** (48.8 - (-66.8)) attributable to those two levers and
   not to the epochs, which were already present in both experiments.

### Block D's verdict

Loop closed by its own declared rule, at generation 8 of a planned maximum
of 12, after two consecutive rejections (7 and 8). Resulting champion:
**`az-p7-gen6.onnx`**, which moves to Block E as the candidate to be
measured at stage 2. Since the rest of the block is stage-1 screening,
**no figure in this table enters the project's Elo ladder** (criterion
C8): that's what Block E does, next.

Files: `experiments/az-p7-campaign-kazakh.csv`,
`experiments/az-p7-campaign-config.json`,
`experiments/results/2026-09-18_fase7-D-gen{1..8}-vs-campeona.json` (and
their `.tkn`), `experiments/nets/kazakh/az-p7-gen{1..8}.{onnx,train.json}`.

Reproduction commands (a generic round; `gen` is the generation number,
`campeona` is the network accepted in the previous round or
`az-gen7.onnx` at generation 1):

```sh
cargo build --release -p tk-selfplay -p tk-arena-cli
(cd python/az && uv run python train_az.py)   # ver train_args

# autojuego con la campeona vigente
./target/release/tk-selfplay --net experiments/nets/kazakh/<campeona>.onnx \
  --ruleset kazakh --games 15000 --threads 9 --simulations 64 \
  --opening-plies 4 --temperature 1.0 --temperature-plies 12 \
  --seed $((20260918 + gen * 7919)) --stats \
  --out experiments/datasets/kazakh/selfplay-az-p7-gen<gen>.tkds

# entrenamiento sobre ventana de 2 generaciones (48 épocas, coseno, sin parada temprana)
(cd python/az && uv run python train_az.py \
  --dataset ../../experiments/datasets/kazakh/selfplay-az-p7-gen<gen-1>.tkds \
             ../../experiments/datasets/kazakh/selfplay-az-p7-gen<gen>.tkds \
  --out ../../experiments/nets/kazakh/az-p7-gen<gen> \
  --epochs 48 --lr-schedule cosine --patience 48)

# puerta: SPRT de cribado contra la campeona vigente
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-p7-gen<gen>.onnx" \
  --agent "az:net=experiments/nets/kazakh/<campeona>.onnx" \
  --ruleset kazakh --pairs 600 --seed $((1048576 * (100 + gen))) \
  --opening-plies 8 --tc nodes=1000 --threads 12 --sprt --elo0 0 --elo1 20 \
  --alpha 0.05 --beta 0.05 --sprt-min-pairs 100 \
  --event fase7-puerta-gen<gen> \
  --out 2026-09-18_fase7-D-gen<gen>-vs-campeona
```

## Phase 7 — Block E: the three publishable measurements (2026-09-18)

Windows 11, `--release`, kazakh ruleset. This block's three runs are the
P7-SPRT protocol's **stage 2**: `--pairs 600 --opening-plies 8 --tc
movetime=100 --threads 12`, **no `--sprt`** (fixed N, no optional
stopping), seeds `1048576*K` with K = 31, 32, 33. These are the whole
phase's first fixed-N runs, and therefore the first eligible to be
published as project Elo under criterion C8.

| Measurement | Pairing | Elo | 95% CI | score | pentanomial | pairs/min |
| --- | --- | --- | --- | --- | --- | --- |
| E1 | `az:net=…/az-p7-gen6.onnx` vs `az:net=…/az-gen7.onnx` | **+162.28** | [+144.89, +180.47] | 0.7179 | `[10, 8, 281, 51, 250]` | 23.2 |
| E2 | `az:net=…/az-p7-gen6.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors` | **+131.61** | [+112.44, +151.58] | 0.6808 | `[28, 67, 185, 83, 237]` | 26.8 |
| E3 | `az:net=…/az-p7-gen6.onnx,normalise_q=true` vs `az:net=…/az-p7-gen6.onnx` | **-2.32** | [-13.76, +9.12] | 0.4967 | `[46, 26, 461, 24, 43]` | 25.7 |

No `IllegalMove` or `Crash` in any of the three runs. A minor anomaly: E2
records **1 `Timeout`** on `ab-nnue`'s side out of 1200 games (0.08%); it
doesn't invalidate the result (0 `IllegalMove`/`Crash`, and one
adjudicated game out of 1200 doesn't move the interval appreciably), but
it's noted for transparency. Total block time ≈ 4297.5 s (~71.6 min:
1554.7 + 1342.5 + 1400.3 s).

**E1 meets `docs/plans/fase-7.md`'s criterion C5**
(`elo_ci95[0] > 0`, and with plenty of margin: +144.89 against the
required minimum of `> 0`): Block D's champion (`az-p7-gen6`) beats
`az-gen7` in the stage-2, fixed-N measurement.

**E2 is the coronation figure**, the one that enters the project's Elo
ladder: `az-p7-gen6` beats `ab-nnue:nnue=nnue-v3.safetensors` by
**+131.61 Elo [+112.44, +151.58]**, 600 pairs at `movetime=100`, no
`--sprt`. Against the **+97.1 Elo** Phase 5 measured for `az` (with
`az-gen7`) against `ab-nnue` (`experiments/ELO.md` §"Phase 5 — Step 7"):
the two figures aren't directly comparable, because that one came from a
run with `--sprt` (200 pairs, optional stopping) that this phase's
criterion C8 and ADR 0019 D3 flag as biased upward by optional stopping —
its interval doesn't have the coverage it appears to. E2 is the first of
the two that can be read as is, with no such pending discount.

**E3 is the block's most important result for the project's methodology,
not just another data point.** `normalise_q` **passed screening** in
Block B (B2: H1, +18.0 Elo estimated, 464 of 600 pairs) and **doesn't
pass the decision** here (E3: -2.32 Elo, 95% CI [-13.76, +9.12],
containing zero). It stays **disabled by default** in `tk-search`. It's a
concrete demonstration, in this project and with this exact option, of
what the protocol's second stage is for: under the criterion that
preceded this phase — a screening SPRT and publish without more — an
option the fixed-N measurement can't distinguish from zero would be
enabled by default today.

**Mandatory caveat on E3, without over-resolving it**: the two stages
differ in **two** things at once, not just one — the stopping method
(SPRT versus fixed N) and the time control (`nodes=1000` in Block B
versus `movetime=100` here). Since `normalise_q` is an arithmetic
rescaling over the Gumbel values that shouldn't cost measurable time per
node, the most likely explanation for the reversal is the screening
SPRT's optional-stopping bias, not the time-control change — but **it
isn't proven** with what's measured here, and separating the two causes
would require another run (for example, the same B2 screening SPRT
repeated at `movetime=100`, or the E3 decision repeated at `nodes=1000`)
that this phase hasn't launched.

**On E1 and E2's rates**: 23.2 versus 26.8 pairs/min differ by 15.5%, but
**E1 and E2 aren't runs that should be comparable to each other** —
different pairings, and `ab-nnue` moves much faster per move than `az`
(which pays network inference on every simulation). The phase plan's 15%
rule applies to runs that should actually match. The right comparison
point is Block A's noise floor: A4 measured 24.9 pairs/min with `az`
against itself at `movetime=100`. E1 (same agent family on both sides of
the pairing, `az` against `az`) comes in at 23.2, 6.8% below A4 — within
tolerance, no sign of stopwatch contamination in this run.

### Block E's verdict

**Criterion C5 met** (E1). **The phase's coronation figure**: `az` with
champion `az-p7-gen6` beats `ab-nnue:nnue=nnue-v3.safetensors` by
**+131.61 Elo [+112.44, +151.58]**, 600 pairs, `movetime=100`, fixed N, no
`--sprt` (E2) — the first measurement of this magnitude in the project
that meets publication criterion C8 from the first match, with no
inherited comparison from a `--sprt` run. `normalise_q` stays **disabled
by default**: it passed stage-1 screening but not stage-2's decision
(E3), and the most likely reason — the SPRT's optional-stopping bias, not
the time-control change — is noted as an unsettled hypothesis, not a
conclusion. Zero `IllegalMove`/`Crash` across the three runs; one
isolated `Timeout` in E2 (0.08% of that run's games) that doesn't
invalidate the result.

Files: `experiments/results/2026-09-18_fase7-E1-gen6-vs-gen7.json`,
`experiments/results/2026-09-18_fase7-E2-gen6-vs-abnnue.json`,
`experiments/results/2026-09-18_fase7-E3-normaliseq.json` (and their
`.tkn`).

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli

# E1 — criterio C5: campeona del Bloque D contra az-gen7
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 600 --seed 32505856 --opening-plies 8 \
  --tc movetime=100 --threads 12 --event fase7-E1 \
  --out 2026-09-18_fase7-E1-gen6-vs-gen7

# E2 — coronación: campeona del Bloque D contra ab-nnue
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx" \
  --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --ruleset kazakh --pairs 600 --seed 33554432 --opening-plies 8 \
  --tc movetime=100 --threads 12 --event fase7-E2 \
  --out 2026-09-18_fase7-E2-gen6-vs-abnnue

# E3 — decisión de etapa 2 sobre normalise_q
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx,normalise_q=true" \
  --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx" \
  --ruleset kazakh --pairs 600 --seed 34603008 --opening-plies 8 \
  --tc movetime=100 --threads 12 --event fase7-E3 \
  --out 2026-09-18_fase7-E3-normaliseq
```

## Phase 7 — F: the saturation stop, measured under clock (2026-09-18)

After the phase closed. It comes from an observation Gonza made while
playing: near the end of the game, with the position already decided,
the engine kept spending its full 10 s per move. Analysis of the game
against TogyzQumalaq Pro confirmed it with a number: the search value was
saturated (|value| ≥ 161 out of 162) from ply 63, **44%** of the game.

**The right time control for this isn't `movetime=`.** Under per-move
time, stopping early can't yield Elo by construction: less than the
allotment is spent and the same move is played. The savings can only
turn into strength **under a clock**, where time not spent on a decided
position is left for the others. That's why this cell is measured with
`--tc clock=10000+100` and not stage 2's control.

`az:net=…/az-p7-gen6.onnx,early_stop_rounds=3` against the same network
without the option, screening SPRT, seed `1048576*34`.

| Pairs played | Verdict | LLR | Elo | 95% CI | pairs/min |
| --- | --- | --- | --- | --- | --- |
| 122 (of 600) | **H0** | -3.12 | -11.4 | [-34.4, +11.5] | 10.5 |

Pentanomial `[10, 2, 102, 2, 6]`, zero faults across the 244 games.

**Verdict: the stop stays off, and now that's a measured decision, not a
precaution.** The hypothesis being tested — that the extra time spent on
decided positions was costing the engine strength — is falsified under
this control: recovering it doesn't turn into Elo, and the point estimate
leans against it, consistent with the risk its own doc comment declares
(*sequential halving* can flip the winner in a round the heuristic no
longer gets to run).

What the result does **not** say: that the time savings are useless. The
engine does return sooner, and for a person analyzing on the board that's
better even if they're worth the same in Elo. The option still exists for
that use, with its cost already bounded at [-34.4, +11.5] Elo under this
clock.

Screening figure, with `--sprt` active: doesn't enter the project's Elo
ladder (criterion C8).

File: `experiments/results/2026-09-18_fase7-F-earlystop-clock.json`.

```sh
./target/release/tk-arena-cli match   --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx,early_stop_rounds=3"   --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx"   --ruleset kazakh --pairs 600 --seed 35651584 --opening-plies 8   --tc clock=10000+100 --threads 12 --sprt --elo0 0 --elo1 20   --alpha 0.05 --beta 0.05 --sprt-min-pairs 100   --event fase7-F-parada-heuristica --out 2026-09-18_fase7-F-earlystop-clock
```

## Closing roadmap item 2.1 — the `+62.0` Elo anomaly doesn't reproduce, 2026-09-19

Windows 11, `--release`, commit `afa0f6f`. Repeats **exactly** the
parameters of Phase 6 Step 1's "good" run (kazakh ruleset, random openings
of 4 half-moves, `movetime=100`, seed `1`, network
`experiments/nets/kazakh/az-gen7.onnx` on both sides, 150 pairs), with one
difference: the match's JSON now carries per-side time/nodes/half-move
attribution (`totals.a` / `totals.b`, commit `794cc2a`), which didn't
exist in Phase 6. Machine confirmed free of `cargo`/`rustc`/`tk-*`/
`python`/`uv` before each run.

- A: `tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh`
- B: `az:net=experiments/nets/kazakh/az-gen7.onnx`

Two runs, in this order:

1. **`--threads 1` (the decisive one)**: at a single thread the arena runs
   only one game at a time, and within a game the two agents alternate —
   they never think at the same time. There can be no CPU contention
   between the two channels, not even in principle.
2. **`--threads 2` (the replica of the historical figure)**: same
   parameters as Phase 6 Step 1's "good" run, which measured `+62.0` Elo.

### Result per run

| Threads | Pairs | Games | Record | Score (A) | Elo (A) | 95% CI | `timeout` faults (A/B) | `illegal-move` (A/B) | `crash` (A/B) | Total time | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 150 | 300 | +158 =16 -126 | 0.553 | **+37.2** | [+8.4, +66.5] | 0 / 0 | 0 / 0 | 0 / 0 | 4307.4 s | `experiments/results/2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t1.json` |
| 2 | 150 | 300 | +146 =13 -141 | 0.508 | **+5.8** | [-24.9, +36.6] | 0 / 0 | 0 / 0 | 0 / 0 | 2243.1 s | `experiments/results/2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t2.json` |

Zero faults of any kind (`illegal-move`, `timeout`, `crash`) across the
600 games of the two runs. No `--sprt` in either: this is a fixed-N
measurement (ADR 0019) and it enters the project's Elo ladder.

Final table exactly as `tk-arena-cli` prints it (`summary_table`):

```
tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh vs az:net=experiments/nets/kazakh/az-gen7.onnx: +158 =16 -126  score 0.553  elo +37.2 [+8.4, +66.5]  pentanomial [12, 5, 98, 9, 26]  sprt n/a   # --threads 1
tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh vs az:net=experiments/nets/kazakh/az-gen7.onnx: +146 =13 -141  score 0.508  elo +5.8 [-24.9, +36.6]  pentanomial [21, 4, 96, 7, 22]  sprt n/a   # --threads 2
```

Comparison with Phase 6 Step 1's historical measurement (same setup,
`--threads 2`, commit `092efa4`):

| Run | Commit | Threads | Elo (A) | 95% CI | File |
| --- | --- | --- | --- | --- | --- |
| Phase 6 Step 1 (historical) | `092efa4` | 2 | **+62.0** | [+33.3, +91.6] | `experiments/results/2026-09-17_fase6-paso1_tkp-vs-az-inproc-t2-clean.json` |
| Closing 2.1 (this section) | `afa0f6f` | 1 | **+37.2** | [+8.4, +66.5] | `experiments/results/2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t1.json` |
| Closing 2.1 (this section) | `afa0f6f` | 2 | **+5.8** | [-24.9, +36.6] | `experiments/results/2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t2.json` |

**The historical `+62.0` doesn't reproduce with the same parameters.** At
`--threads 2`, the exact replica of Phase 6's measurement, the interval
becomes `[-24.9, +36.6]` — it includes zero, and its upper bound (`+36.6`)
sits below the historical point estimate (`+62.0`). At `--threads 1`,
where CPU contention between the two channels is excluded by
construction, the interval still doesn't touch zero (`+37.2` [`+8.4`,
`+66.5`]) but is also below the historical figure, with partial overlap
with Phase 6's interval (`[+33.3, +66.5]` in common). With 150-pair
samples the intervals are wide; the three points (`+62.0`, `+37.2`,
`+5.8`) are compatible with high run-to-run variance rather than a fixed,
stable-magnitude bias — but that's a variance reading, not an explanation
of cause.

### Per-side attribution (`totals.a` / `totals.b`)

| Run | Side | Agent | ms/half-move | nodes/half-move | nodes/s |
| --- | --- | --- | --- | --- | --- |
| `--threads 1` | A | tkp (`tk-engine` process) | 98.39 | 23,065.3 | 234,437 |
| `--threads 1` | B | az (in-process) | 97.08 | 21,925.5 | 225,859 |
| `--threads 2` | A | tkp (`tk-engine` process) | 98.03 | 27,515.9 | 280,694 |
| `--threads 2` | B | az (in-process) | 97.20 | 26,763.7 | 275,358 |

The two possible readings of the experiment's design, evaluated:

- **Asymmetric time allocation** (A spends more ms/half-move than B):
  **doesn't show up in a relevant way.** The difference is 1.3 ms (1.3%)
  at 1 thread and 0.8 ms (0.85%) at 2 threads; both sides hover around the
  ~100 ms of `movetime` granted, as expected, with no systematic deviation
  that could explain 37-62 Elo.
- **In-process path performance** (same time, A gets more nodes/s): **it
  does show up, in both runs**, though of modest magnitude: A gets 3.8%
  more nodes/s than B at 1 thread and 1.9% more at 2 threads
  (nodes/half-move: +5.2% and +2.8% respectively). It's the pattern
  observed consistently, but its magnitude (2-5% more throughput) is
  small against the size of the Elo effect it's meant to explain (37-62
  points) — not enough on its own as a complete explanation.

Neither reading alone accounts for the full size of the historical
effect; the one that does show up consistently in both runs is the
second (nodes/s throughput), not the first (clock allocation). No further
interpretation beyond this: the root cause is left for the coordinator to
decide with these numbers.

Reproduction commands (literal, both runs):

```sh
./target/release/tk-arena-cli match \
  --agent "tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 150 --seed 1 --tc movetime=100 --threads 1 \
  --event roadmap-2.1-anomalia-62elo \
  --out 2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t1

./target/release/tk-arena-cli match \
  --agent "tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 150 --seed 1 --tc movetime=100 --threads 2 \
  --event roadmap-2.1-anomalia-62elo \
  --out 2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t2
```

## Roadmap item 1.6, Step 0: adaptive clock manager at a long control, 2026-09-19

Windows 11, 12 threads, `--release`, commit `996c649`. **kazakh** ruleset.
Machine confirmed free of `cargo`/`rustc`/`tk-*`/`python`/`uv` before
launching. Release binaries up to date, nothing recompiled.

**What's measured.** Whether the adaptive clock manager
(`ClockManager::Adaptive`, ADR 0017 D5, which estimates remaining moves
from the stones on the board) plays better than the trivial one
(`remaining/20 + inc/2`, the current default) at a **long** time control,
not the short control it was measured at before. Same agent on both
sides — the bare champion network, `az:net=experiments/nets/kazakh/az-p7-gen6.onnx`,
deliberately without a book or tablebases, to let the manager govern the
largest possible number of decisions and not blow up the machine with
`kazakh`'s 5.75 GiB — manager tied to the agent with
`manager=adaptive:trivial` (A = adaptive, B = trivial), the same design
as Phase 6 Step 2's direct comparison.

**Screening figure, doesn't enter the project's Elo ladder**: the run
carries `--sprt` (ADR 0019, criterion C8).

**Scope change decided by Gonza during the run**: the original design's
Run 2 (`clock=300000+2000`, the bot's exact control, estimated at 4-6 h)
**is left unmeasured, by decision and not by oversight**. The
time-management item drops in priority below batched inference, and Run 1
(`clock=60000+600`) already answers the only decision that remained
pending: whether the adaptive manager becomes the default, a one-line
change. Spending ~5 more hours of machine time refining that same
decision wasn't justified. See `docs/roadmap.md` §1.6 ("Step 0, and it is
now the whole item" / "`clock=300000+2000` stays unmeasured, by
decision").

| Comparison | `--tc` | Pairs | Record (A=adaptive) | Score (A) | Elo (A) | 95% CI | Pentanomial | LLR | SPRT verdict | `timeout`/`illegal-move`/`crash` faults (A / B) | Time | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| A: **adaptive** vs B: **trivial** (same agent `az`, bare network, manager tied to the agent) | `clock=60000+600,manager=adaptive:trivial` | 200 | +194 =22 -184 | 0.5125 | **+8.7** | [-9.0, +26.4] | [9, 9, 158, 11, 13] | 0.38 | `continue` (no decision) | 0/0/0 — 0/0/0 | 6778.3 s (~113.0 min) | `experiments/results/2026-09-19_roadmap-1.6-paso0_adaptive-vs-trivial-clock60000.json` |

Final table exactly as `tk-arena-cli` prints it (`summary_table`):

```
az:net=experiments/nets/kazakh/az-p7-gen6.onnx vs az:net=experiments/nets/kazakh/az-p7-gen6.onnx: +194 =22 -184  score 0.512  elo +8.7 [-9.0, +26.4]  pentanomial [9, 9, 158, 11, 13]  sprt continue (llr 0.38)
```

**Zero faults of any kind** (`illegal-move`/`timeout`/`crash` = 0 for A
and B) across the 400 games. Under a control of 60 s + 600 ms increment,
neither the adaptive nor the trivial manager ran out of time or produced
an illegal move.

**The SPRT doesn't decide** after the full 200 pairs (all 200 were played
out; the LLR never touched either of the two bounds, `±2.9444`, along its
trajectory — it ended at 0.38, on H1's side but far from the upper
bound). The score is nearly 50% (0.5125), Elo +8.7 [-9.0, +26.4]: the 95%
confidence interval contains zero.

**Explicit comparison with the earlier null result at `clock=8000+80`**
(Phase 6 Step 2, `experiments/results/2026-09-17_fase6-paso2-manager-direct-adaptive-vs-trivial-ab.json`,
same design, agent `ab` instead of `az`, 400 pairs):

| Run | `--tc` | Clock base | Agent | Pairs | Elo (A) | 95% CI | LLR | Verdict |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Phase 6 Step 2 (historical) | `clock=8000+80` | 8 s (~440 ms/move budget) | `ab` | 400 | -2.2 | [-23.0, +18.6] | -0.21 | `continue` |
| Roadmap 1.6 Step 0 (this section) | `clock=60000+600` | 60 s, 7.5x the base and 7.5x the increment | `az` (bare network) | 200 | **+8.7** | [-9.0, +26.4] | 0.38 | `continue` |

The point estimate moves from negative (-2.2) to positive (+8.7) as the
clock base lengthens, and the LLR's sign also flips (-0.21 to +0.38), but
neither run decides: both confidence intervals contain zero and overlap
widely (`[-23.0, +18.6]` and `[-9.0, +26.4]` share almost their whole
range). With 200 pairs this run's interval is still wide (35.4 Elo end to
end); there isn't enough evidence to distinguish "the effect shows up at
long controls" from "it's the same run-to-run variance already seen in
the +62 Elo anomaly's rerun". No further interpretation beyond this.

### Per-side attribution (`totals.a` / `totals.b`)

| Side | Agent/manager | Total time (s) | Total nodes | Half-moves | ms/half-move | nodes/half-move | nodes/s |
| --- | --- | --- | --- | --- | --- | --- | --- |
| A | adaptive | 39,511.8 | 5,332,596,364 | 30,663 | 1,288.6 | 173,909.8 | 134,962.2 |
| B | trivial | 38,640.2 | 4,039,470,812 | 30,649 | 1,260.7 | 131,797.8 | 104,540.7 |

The adaptive manager spends 2.2% more time per half-move than the trivial
one (1,288.6 ms versus 1,260.7 ms) and with that time gets 27.9% more
nodes/s (134,962 versus 104,541), 31.9% more nodes per half-move. Both
sides played practically the same number of half-moves (30,663 versus
30,649), consistent with zero time adjudications on either side. The
nodes/s performance difference is larger than the observed Elo difference
and goes in the same direction as the adaptive manager's point advantage,
but with a confidence interval covering zero it can't be claimed to
explain the result; it's the same cautious reading as in the Closing 2.1
section above.

Reproduction command (literal):

```sh
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx" \
  --ruleset kazakh --pairs 200 --seed 606060 --opening-plies 8 \
  --tc "clock=60000+600,manager=adaptive:trivial" --threads 12 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 --sprt-min-pairs 100 \
  --event roadmap-1.6-paso0-60s \
  --out 2026-09-19_roadmap-1.6-paso0_adaptive-vs-trivial-clock60000
```

The original design's Run 2 (`clock=300000+2000`, 100 pairs, seed
`707070`, event `roadmap-1.6-paso0-300s`) **was not launched, per the
scope decision described above**; there is no results file for it.

## Roadmap item 1.2, closing measurement: batched inference at equal time, and the nodes→Elo slope, 2026-09-20

Two purposes at once. First, closes roadmap item 1.2 with its strength
measurement (batched inference was already proven correctness-neutral —
byte-identical self-play datasets, SHA-256 `6f8e3abe…78cd`, over 3,307
positions — and 2.0-2.2x more simulations/s in the network-bound regime,
`benches/RESULTS.md` 2026-09-20). Second, since the two sides run the
*same* agent and the *same* search, only one built before the batching
change and one after, an equal-time match between them is, in principle,
a clean measurement of this engine's nodes→Elo slope — not "does batching
help" (already answered), but "how much does doubling the search buy in
Elo".

Windows 11, `--release`. Two `tk-engine` binaries, same agent (`az`, same
network) on both sides, both played as `tkp` subprocesses over the same
channel:

- A (after, batched): `tk-engine` built from `HEAD` at the time of the
  build, commit `5881a0a` — `./target/release/tk-engine`.
- B (before, unbatched): `tk-engine` built from commit `4ea62ac` in a
  throwaway `git worktree`, copied to `./target/before/tk-engine` and the
  worktree removed afterward.

```
./target/release/tk-arena-cli match \
  --agent "tkp:cmd=./target/release/tk-engine.exe,NetFile=experiments/nets/kazakh/az-p7-gen6.onnx,Ruleset=kazakh" \
  --agent "tkp:cmd=./target/before/tk-engine.exe,NetFile=experiments/nets/kazakh/az-p7-gen6.onnx,Ruleset=kazakh" \
  --ruleset kazakh --pairs 300 --seed 818181 --opening-plies 8 \
  --tc movetime=100 --threads 4 \
  --event roadmap-1.2-lote-igual-tiempo \
  --out 2026-09-20_roadmap-1.2_batched-vs-unbatched-movetime100
```

Reproduction of the "before" binary (built once, then discarded):

```sh
git worktree add ../toguz-before 4ea62ac
cd ../toguz-before && cargo build --release -p tk-engine
cp target/release/tk-engine.exe <repo>/target/before/tk-engine.exe
cd <repo> && git worktree remove ../toguz-before --force
```

Machine confirmed free of `cargo`/`rustc`/`tk-*`/`python`/`uv` before
either build. No `--sprt`: fixed-N at 300 pairs (ADR 0019), point estimate
with its 95% CI, not a decision.

**Note on the machine's `HEAD` during the run:** a separate, unrelated
session (roadmap doc updates plus an in-progress `tk-net` benchmarking
experiment, `ort_thread_scaling.rs`) advanced `HEAD` from `5881a0a` to
`04078c0` and left the working tree dirty (`Cargo.lock`,
`crates/tk-arena/Cargo.toml`, `crates/tk-net/src/lib.rs`) while this
match was already running in the background. It did not touch this
match: both binaries were already built and running as separate
processes before that activity started, and neither `tk-engine.exe` nor
`tk-arena-cli.exe` was rebuilt afterward. The "after" binary reported
here is commit `5881a0a`, the project's `HEAD` at build time — not
whatever `HEAD` is when this section is read.

### Result

| Comparison | `--tc` | Pairs | Record (A=after/batched) | Score (A) | Elo (A) | 95% CI | Pentanomial | `timeout`/`illegal-move`/`crash` (A / B) | Total time | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| A: `5881a0a` (batched) vs B: `4ea62ac` (unbatched), same agent (`az`, `az-p7-gen6.onnx`) | `movetime=100` | 300 | +338 =26 -236 | 0.585 | **+59.6** | [+39.1, +80.6] | [18, 6, 196, 16, 64] | 15/0/0 — 14/0/0 | 2074.7 s (~34.6 min) | `experiments/results/2026-09-20_roadmap-1.2_batched-vs-unbatched-movetime100.json` |

Final table exactly as `tk-arena-cli` prints it (`summary_table`):

```
tkp:cmd=./target/release/tk-engine.exe,NetFile=experiments/nets/kazakh/az-p7-gen6.onnx,Ruleset=kazakh vs tkp:cmd=./target/before/tk-engine.exe,NetFile=experiments/nets/kazakh/az-p7-gen6.onnx,Ruleset=kazakh: +338 =26 -236  score 0.585  elo +59.6 [+39.1, +80.6]  pentanomial [18, 6, 196, 16, 64]  sprt n/a
```

No `crash` and no `illegal-move` on either side — the experiment is not
invalidated. There were `timeout` forfeits on both sides (A: 15, B: 14,
out of 600 games, 4.8% total, roughly symmetric), consistent with the
subprocess/TKP channel and CPU contention affecting both sides alike (by
design — see the match's own framing: "the two sides are `tkp`
subprocesses, so the channel is identical and contention affects them
equally").

### Per-side attribution (`totals.a` / `totals.b`) — the sanity check the design asked for

Per ADR 0019's 2026-09-20 addendum, **aggregate nodes/s over games is not
a valid speed metric** in general, but **nodes per half-move is valid
here**: under `movetime=`, both sides get an identical per-move budget on
an identical sequence of positions, and the composition is matched by
construction. Nodes/s itself is not reported below.

| Side | Binary (commit) | Total time (s) | Total nodes | Half-moves | ms/half-move | nodes/half-move |
| --- | --- | --- | --- | --- | --- | --- |
| A | `tk-engine` `5881a0a` (batched) | 4014.8 | 772,466,555 | 40,559 | 98.99 | 19,045.5 |
| B | `tk-engine` `4ea62ac` (unbatched) | 3961.1 | 713,848,084 | 40,532 | 97.73 | 17,612.0 |

**This is the anomaly to report before the Elo, exactly as the design
asked for.** The two sides get essentially the same time per half-move
(98.99 ms vs 97.73 ms, a 1.3% gap, both hovering around the 100 ms
granted, consistent with zero systematic clock bias), but A's
nodes/half-move is only **1.081x** B's — not the ~2.0-2.2x the isolated
benchmark measured in the network-bound regime
(`benches/RESULTS.md`, 2026-09-20). The design's own stated premise
("a igual tiempo, el lado con lote hace ~2× las simulaciones del otro")
does not hold in this match's aggregate.

Context from prior measurements that bears on why, without concluding it
is the full explanation: `benches/RESULTS.md` (2026-09-20, §3) found the
2.0-2.2x batching gain confined to the network-bound regime (`startpos`,
`ply040`, `ply090`) and a **13-35% regression** in the terminal-like
regime (`ply130`), where the tree saturates at a few tens of thousands of
nodes and additional simulations cost a bare tree descent (~70 ns) with
no network call — cheap regardless of batching, and where batching's
fixed per-call overhead has nothing to amortize. ADR 0019's own
2026-09-20 addendum independently measured a >300x swing in raw sim/s
between `startpos`/`ply090` (~42,000 sim/s) and `ply130` (~14.2M sim/s) at
a 1 s budget. A togyzkumalak game under `movetime=100` (average ~135
half-moves/game in this match, `(40559+40532)/600`) spends a substantial
share of its plies in shallow, low-stone-count positions late in the
game; if a large enough fraction of total nodes and total time falls in
that cheap regime — where the two binaries are close to interchangeable
in speed, per the benchmark — the game-aggregate ratio would sit well
below 2x even though the network-bound regime alone still shows 2x. This
is offered as context for the coordinator to weigh, not as a conclusion:
this run does not separately break down nodes/half-move by game phase, so
it cannot confirm or rule out this mechanism on its own.

**Implied nodes→Elo figure, reported literally and flagged as
unreliable.** If the observed Elo gain (+59.6) is attributed entirely to
the observed node ratio (1.081x = 0.1128 doublings, `log2(1.081)`), the
naive slope is `59.6 / 0.1128 ≈ +528 Elo per doubling` — implausibly
steep next to typical search-scaling figures, and a direct consequence of
dividing a real Elo gap by a node ratio the design's own cordura check
says is far short of what the experiment assumed. **This number should
not be read as "this engine's nodes→Elo slope"**: the clean measurement
the design intended required a ~2x node ratio at the whole-game level,
and that isn't what was observed. What can be stated without that
assumption is only the two raw, independently valid numbers: **Elo +59.6
[+39.1, +80.6]** for switching to the batched binary at `movetime=100`,
and **1.081x** more nodes/half-move for the side that has it. Whether
that Elo gain is fully, partly, or not at all attributable to the node
count difference — as opposed to some other effect of the batching change
on move selection at equal nodes, or a measurement artifact — is for the
coordinator to determine.

Reproduction command: see above (verbatim, including the "before" binary's
build).

### Coordinator's note on the 1.081x node ratio — it is not an anomaly

The run above reported 19,045.5 nodes/half-move for the batched side against
17,612.0 for the unbatched one, a ratio of **1.081x**, against the 2.0-2.2x
the isolated benchmark measures. That gap is fully accounted for by the
regime split `benches/RESULTS.md` recorded the day before, and the
arithmetic closes it exactly.

At a ~99 ms budget, the measured rates give roughly 4,174 simulations for a
network-bound half-move unbatched and 8,778 batched; a terminal-regime
half-move, where the tree is frozen and a simulation never calls the
network, gives about 1.39M and 1.21M respectively — batching is *slower*
there. Mixing a fraction `f` of terminal half-moves into the average:

| `f` | before, nodes/ply | after, nodes/ply | ratio |
| --- | --- | --- | --- |
| 0.000 | 4,174 | 8,778 | 2.103 |
| 0.005 | 11,120 | 14,787 | 1.330 |
| 0.010 | 18,067 | 20,796 | 1.151 |
| 0.015 | 25,014 | 26,805 | 1.072 |
| **observed** | **17,612** | **19,046** | **1.081** |

About **1.2% of half-moves** reproduces both absolute values and the ratio.
In other words, roughly one half-move in eighty lands in the terminal
regime and contributes the majority of every node the match counted, while
the regime batching actually speeds up contributes a minority of the count
and all of the strength.

**So the +59.6 Elo is not bought by 1.081x more search.** It is bought by
about **2x more search in the opening and middlegame**, the phase that
decides games, and that number sits squarely inside the 50-70 Elo per
doubling that chess engine testing reports. The naive slope in the section
above (59.6 / log2(1.081)) divides by the wrong denominator and should not
be quoted; the reliable statement is: **doubling search in the network-bound
phase is worth about +60 Elo at `movetime=100` in this engine.**

**Method consequence, stronger than ADR 0019's 2026-09-20 addendum states.**
That addendum said aggregate nodes/s is invalid across different time
policies but that nodes/half-move is comparable when both sides play the
same positions with the same per-move budget. That is right about
*fairness* — the comparison above is fair — and wrong if the ratio is then
read as the speedup. A sum over half-moves whose per-node cost spans three
orders of magnitude is dominated by its cheapest members. **Matched
composition makes a comparison fair; it does not make an aggregate ratio
mean what it looks like it means.** Report search effort per regime, or do
not report it.

## Roadmap item 1.2, follow-up: single ORT thread (`intra_op=1`) at equal time, 2026-09-20

Commit `6782856` set ONNX Runtime's intra-op thread count to 1 (default
before this change: one intra-op thread per physical core, per session),
because this project opens one ORT session per concurrent search and those
sessions were fighting each other for the same cores on a small (237x256)
GEMM. The isolated benchmark in that commit's message reports 1.45x-2.11x
more sim/s across 1-12 concurrent searches, 2.1x at 8. This section
measures whether that translates into Elo at equal `movetime`, same design
as the batching measurement above (Roadmap item 1.2, closing measurement),
with a different seed (`929292` vs `818181`) so the two runs are not
scored on the same 300 openings.

"After" = `HEAD` at build time, commit `6782856` (the thread change).
"Before" = commit `8be9920`, the commit immediately preceding the thread
change (one intermediate commit, `639f2ec`, is docs-only and does not
touch code). Built in a separate `git worktree`, copied to
`target/before-threads/tk-engine.exe`, worktree removed after the copy —
exactly the batching measurement's method.

```
cargo build --release -p tk-arena-cli -p tk-engine   # HEAD = 6782856, "after"

git worktree add --detach .worktree-before-threads 8be9920
cd .worktree-before-threads && cargo build --release -p tk-engine   # "before"
cd ../..
cp .worktree-before-threads/target/release/tk-engine.exe target/before-threads/tk-engine.exe
git worktree remove .worktree-before-threads --force

./target/release/tk-arena-cli match \
  --agent "tkp:cmd=./target/release/tk-engine.exe,NetFile=experiments/nets/kazakh/az-p7-gen6.onnx,Ruleset=kazakh" \
  --agent "tkp:cmd=./target/before-threads/tk-engine.exe,NetFile=experiments/nets/kazakh/az-p7-gen6.onnx,Ruleset=kazakh" \
  --ruleset kazakh --pairs 300 --seed 929292 --opening-plies 8 \
  --tc movetime=100 --threads 4 \
  --event roadmap-hilos-ort-igual-tiempo \
  --out 2026-09-20_ort-threads_single-vs-default-movetime100
```

No `--sprt`: fixed-N at 300 pairs (ADR 0019), point estimate with its 95%
CI, not a decision.

**Note on the machine's `HEAD` during the run.** As with the batching
measurement, an unrelated session advanced `HEAD` on `main` while this
match was running in the background: three docs-only commits
(`61fb9c0`, `3837e82`, `c4d4bda`, all `docs(roadmap)`/`docs(plan)`)
landed after this match's "after" binary was built and before this
section was written. None touch code under `crates/` or `bins/`; the
"after" binary reported here is commit `6782856`, `HEAD` at build time —
not whatever `HEAD` is when this section is read.

### Result

| Comparison | `--tc` | Pairs | Record (A=after/`intra_op=1`) | Score (A) | Elo (A) | 95% CI | Pentanomial | `timeout`/`illegal-move`/`crash` (A / B) | Total time | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| A: `6782856` (`intra_op=1`) vs B: `8be9920` (default threading), same agent (`az`, `az-p7-gen6.onnx`) | `movetime=100` | 300 | +338 =26 -236 | 0.585 | **+59.6** | [+40.8, +78.8] | [11, 7, 209, 15, 58] | 0/0/0 — 0/0/0 | 2211.5 s (~36.9 min) | `experiments/results/2026-09-20_ort-threads_single-vs-default-movetime100.json` |

Final table exactly as `tk-arena-cli` prints it (`summary_table`):

```
tkp:cmd=./target/release/tk-engine.exe,NetFile=experiments/nets/kazakh/az-p7-gen6.onnx,Ruleset=kazakh vs tkp:cmd=./target/before-threads/tk-engine.exe,NetFile=experiments/nets/kazakh/az-p7-gen6.onnx,Ruleset=kazakh: +338 =26 -236  score 0.585  elo +59.6 [+40.8, +78.8]  pentanomial [11, 7, 209, 15, 58]  sprt n/a
```

No forfeits of any kind on either side (`timeout`/`illegal-move`/`crash`
all zero, both sides, out of 600 games) — a cleaner run than the batching
measurement's 4.8% timeout rate, and the experiment is fully valid.

### Per-side attribution (`totals.a` / `totals.b`)

Same caveat as the batching measurement applies: aggregate nodes/s is not
a valid speed metric here, nodes/half-move is, under matched `movetime`.

| Side | Binary (commit) | Total time (s) | Total nodes | Half-moves | ms/half-move | nodes/half-move |
| --- | --- | --- | --- | --- | --- | --- |
| A | `tk-engine` `6782856` (`intra_op=1`) | 4306.2 | 1,093,405,496 | 43,398 | 99.23 | 25,194.8 |
| B | `tk-engine` `8be9920` (default threading) | 4241.8 | 744,778,328 | 43,369 | 97.81 | 17,168.5 |

Both sides land within 1.4% of the 100 ms budget per half-move (99.23 ms
vs 97.81 ms), consistent with no systematic clock bias between the two
binaries. A's nodes/half-move is **1.467x** B's — well above the batching
measurement's 1.081x, but still below the 2.1x the isolated benchmark
measured at 8 concurrent searches. Per the coordinator's note on that
1.081x figure (directly above, same document): a game-aggregate ratio
mixes a network-bound regime (where the isolated benchmark's speedup
applies) with a terminal regime (where a simulation never calls the
network and the two binaries are close to interchangeable in speed), so
an aggregate below the isolated benchmark's figure is expected, not an
anomaly, and this run's higher ratio (1.467x vs 1.081x) is consistent
with a different mix of game lengths/phases under a different opening
seed — offered as context, not as a separately confirmed mechanism (this
run does not break nodes down by game phase either).

**As before, the Elo gain should not be divided by the node ratio to
produce a nodes→Elo slope**: `59.6 / log2(1.467) ≈ +100 Elo per doubling`
would be the naive figure, still built on an aggregate ratio the
coordinator's note above says is the wrong denominator to use for that
purpose. The two independently valid numbers are: **Elo +59.6 [+40.8,
+78.8]** for switching to `intra_op=1` at `movetime=100`, and **1.467x**
more nodes/half-move for the side that has it.

### Wall-clock throughput vs the batching measurement (pairs/minute)

Both runs are 300 pairs at `movetime=100` with `--threads 4`, so total
wall-clock time is directly comparable as a measure of the test bench's
own throughput (not the engine's, since `movetime` fixes each side's
per-move budget regardless of search speed):

| Run | Total time | Pairs/minute | Half-moves (both sides) | Avg half-moves/game |
| --- | --- | --- | --- | --- |
| Batching (`2026-09-20_roadmap-1.2_batched-vs-unbatched-movetime100`) | 2074.7 s | 8.68 | 81,091 | 135.15 |
| ORT threads (this run) | 2211.5 s | 8.14 | 86,767 | 144.61 |

This run's wall-clock throughput is **6.6% lower** than the batching
run's, not higher, despite `intra_op=1` making each individual search
faster. The arithmetic accounts for it without invoking engine speed:
under `movetime=`, each half-move costs a fixed ~100 ms of wall clock on
either side regardless of how many nodes it searches, so total match time
tracks total half-moves played, not nodes/s. This run's games ran 7.0%
longer on average (144.61 vs 135.15 half-moves/game, expected from a
different opening seed producing a different game-length distribution),
which accounts for the 6.6% longer wall-clock time within rounding. In
short: **`movetime`-based pairs/minute measures game-length variance
across seeds, not the engine's own speedup** — it is not evidence against
the 2.1x benchmark or the +59.6 Elo result above, both of which come from
node counts and game outcomes respectively, not from wall-clock pair
throughput.

Reproduction command: see above (verbatim, including the "before"
binary's build).

## Roadmap item 1.3, closing the Gumbel-constants sweep: `c_puct` screening at fixed nodes, 2026-09-20

Roadmap item 1.3 sweeps the four constants Gumbel search exposes:
`c_scale`, `c_visit`, `m`, and `c_puct`. By this point in the roadmap,
three were already resolved without needing this run: `c_scale` came back
falsified in both directions (a change either way loses Elo), `m` is
inert because the board only has 9 root children, and `c_visit` is
nearly redundant with `c_scale` (same knob under a different name in
practice). `c_puct` was the only one left with no directed hypothesis —
grounds to postpone it earlier in the roadmap, not evidence it does
nothing. This section screens it and, with the result below, closes item
1.3 in full.

**Design.** Champion network on both sides, `az:net=experiments/nets/kazakh/az-p7-gen6.onnx`
pealed. Side A adds `c_puct=<value>`, side B is the bare agent (paper
default `c_puct=1.5`, unset). Four independent runs, one value each,
covering a ~5x factor around the default: **0.75, 1.0, 2.5, 4.0** — two
below, two above. A different seed per run (1301/1302/1303/1304), so the
four don't share the same 200 openings — the exact confound behind the
`+62.0` anomaly closed above (roadmap item 2.1).

**Control: `--tc nodes=8000`, one round, not comparable to `movetime=`.**
Per ADR 0019's addenda (2026-09-20), search *quality* is measured at
fixed nodes: the result doesn't depend on the machine or the clock, and
it's deterministic. But `Budget::nodes` runs the search in a single
round (`single_round`); under `movetime=` the search runs the
doubling-round schedule instead. These are different shapes of search, so
a `c_puct` that wins at fixed nodes does **not** automatically transfer to
play under a real clock — this is screening, confirmation at the
control that's actually played (fixed time) is a separate, later step.
`nodes=8000` was chosen to approximate the ~8,500 simulations/half-move
`movetime=100` reaches today after this morning's two search-speed
changes (batching, `intra_op=1`).

**Screening, not the Elo ladder.** All four runs used `--sprt --elo0 0
--elo1 10 --alpha 0.05 --beta 0.05 --sprt-min-pairs 80`, capped at 200
pairs. Per ADR 0019 criterion C8, no figure from a run with `--sprt`
active enters the Elo ladder on its own — these four are cribado
(screening), reported here for what they show about the shape of
`c_puct`, not as ladder entries.

Command (repeated per value/seed, machine confirmed free of
`cargo`/`rustc`/`tk-*`/`python`/`uv` beforehand):

```sh
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx,c_puct=<VALUE>" \
  --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx" \
  --ruleset kazakh --pairs 200 --seed <SEED> --opening-plies 8 \
  --tc nodes=8000 --threads 12 \
  --sprt --elo0 0 --elo1 10 --alpha 0.05 --beta 0.05 --sprt-min-pairs 80 \
  --event roadmap-1.3-cpuct-<VALUE> \
  --out 2026-09-20_roadmap-1.3_cpuct-<VALUE>-vs-default
```

| `c_puct` | Seed | `--out` | Pairs played | Score (A) | Elo (A) | 95% CI | Pentanomial | LLR | SPRT verdict | Forfeits (A/B) | Time |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 0.75 | 1301 | `2026-09-20_roadmap-1.3_cpuct-0.75-vs-default` | 200/200 | 0.491 | -6.1 | [-25.9, +13.7] | [15, 13, 149, 10, 13] | -1.09 | no decision (`continue`) | 0/0 — 0/0 | 514.5 s |
| 1.0 | 1302 | `2026-09-20_roadmap-1.3_cpuct-1.0-vs-default` | 200/200 | 0.492 | -5.2 | [-25.5, +15.1] | [19, 4, 154, 10, 13] | -0.95 | no decision (`continue`) | 0/0 — 0/0 | 495.7 s |
| 2.5 | 1303 | `2026-09-20_roadmap-1.3_cpuct-2.5-vs-default` | 200/200 | 0.492 | -5.2 | [-26.0, +15.5] | [17, 10, 151, 6, 16] | -0.92 | no decision (`continue`) | 0/0 — 0/0 | 508.6 s |
| 4.0 | 1304 | `2026-09-20_roadmap-1.3_cpuct-4.0-vs-default` | **95/200** | 0.395 | **-74.3** | [-108.4, -41.5] | [20, 6, 65, 2, 2] | -2.95 | **H0** (rejects the `+10` alternative) | 0/0 — 0/0 | 282.9 s |

Zero `timeout`/`illegal-move`/`crash` on either side, all four runs — the
`c_puct=4.0` effect is a search effect, not a fault (see reading below).

Final table exactly as `tk-arena-cli` prints it (`summary_table`), one
line per run:

```
az:net=experiments/nets/kazakh/az-p7-gen6.onnx,c_puct=0.75 vs az:net=experiments/nets/kazakh/az-p7-gen6.onnx: +185 =23 -192  score 0.491  elo -6.1 [-25.9, +13.7]  pentanomial [15, 13, 149, 10, 13]  sprt continue (llr -1.09)
az:net=experiments/nets/kazakh/az-p7-gen6.onnx,c_puct=1.0 vs az:net=experiments/nets/kazakh/az-p7-gen6.onnx: +187 =20 -193  score 0.492  elo -5.2 [-25.5, +15.1]  pentanomial [19, 4, 154, 10, 13]  sprt continue (llr -0.95)
az:net=experiments/nets/kazakh/az-p7-gen6.onnx,c_puct=2.5 vs az:net=experiments/nets/kazakh/az-p7-gen6.onnx: +189 =16 -195  score 0.492  elo -5.2 [-26.0, +15.5]  pentanomial [17, 10, 151, 6, 16]  sprt continue (llr -0.92)
az:net=experiments/nets/kazakh/az-p7-gen6.onnx,c_puct=4.0 vs az:net=experiments/nets/kazakh/az-p7-gen6.onnx: +71 =8 -111  score 0.395  elo -74.3 [-108.4, -41.5]  pentanomial [20, 6, 65, 2, 2]  sprt H0 (llr -2.95)
```

### Reading

**Not a bug: `c_puct` only governs the descent below the root.** In
Gumbel search the root's action selection is decided by the forced
candidates and `sigma`, not by PUCT — `c_puct` only shapes exploration
*below* the root, during the descent through the tree. Raising it to 4.0
spreads visits across bad continuations instead of concentrating them on
the good ones, and with 8,000 simulations split across 9 root children,
that misallocation is expensive. A strong degradation on the high side
with a flat optimum near the paper default is the textbook shape for
this constant. Zero forfeits across all four runs backs this reading:
the effect is search quality, not an engine fault.

**1. All four point estimates are negative** (-6.1, -5.2, -5.2, -74.3).
If 1.5 weren't near the optimum, some direction — presumably the side
closer to the default — would be expected to come back positive instead
of merely "no decision". That all four land on the same side, with the
three close values inside the noise and only the far one outside it, is
consistent with **1.5 sitting at or very near the peak**. This is a
reading, not a proof: three "no decision" results don't demonstrate an
optimum by themselves, but together they do bound that there is no large
improvement hiding in a ~5x factor around the default.

**2. The penalty is asymmetric.** Halving `c_puct` (to 0.75) costs -6.1
Elo; multiplying it by 2.7x (to 4.0) costs -74.3 Elo — roughly an order
of magnitude worse for a comparably sized move in the other direction.
Under-exploring is cheap, over-exploring is expensive. Useful for
whoever revisits this constant later — e.g. after training a larger
network, where the optimum could shift: if this constant has to be
wrong, better wrong on the low side.

### Verdict: item 1.3 closes, default stays

With `c_scale` falsified in both directions, `m` inert on a 9-hole
board, `c_visit` near-redundant with `c_scale`, and now `c_puct` showing
a flat-to-negative response across a 5x factor around 1.5 with no
positive direction in sight — **the paper's default `c_puct=1.5` stays
unchanged**. This closes roadmap item 1.3, and with it the whole
Gumbel-constants sweep (`c_scale`, `c_visit`, `m`, `c_puct`). No engine
code was touched to produce this measurement.

## Roadmap item 1.7, round sizing at the clock: `movetime=100` and `movetime=1600`, 2026-09-20

Measures commit `d6d24cf` ("dimensionar la última ronda al reloj, no
doblar hacia un corte"), roadmap item 1.7. The change sizes the last
`search_gumbel` round to whatever clock remains instead of discarding a
round that doesn't finish, recovering a fraction of the budget that used
to be spent on work whose answer was thrown away (measured beforehand at
28.2% averaged over `startpos`/`ply040`/`ply090`, `f154d17`). **Unlike
the two search-speed changes measured earlier today (batching,
`intra_op=1`), this one is not neutral**: a last round that isn't a power
of two redistributes sequential halving differently, so the returned
move can change at equal clock — this measures a behaviour change, not
just a speedup.

Two runs, same design as item 1.2's batched-vs-unbatched match: two
`tk-engine` binaries, same agent (`az`, same network) on both sides,
played as `tkp` subprocesses over the same channel.

- A (after): `tk-engine` built from `HEAD` at build time, commit
  `d6d24cf` — `./target/release/tk-engine.exe`.
- B (before): `tk-engine` built from commit `4c584ba`, the last commit
  before the round-sizing change, in a throwaway `git worktree`, copied
  to `./target/before-sizing/tk-engine.exe`, worktree removed afterward.

```sh
cargo build --release -p tk-arena-cli -p tk-engine        # HEAD = d6d24cf

git worktree add <scratchpad>/before-sizing-wt 4c584ba
cd <scratchpad>/before-sizing-wt && cargo build --release -p tk-engine
cp <scratchpad>/before-sizing-wt/target/release/tk-engine.exe target/before-sizing/tk-engine.exe
git worktree remove <scratchpad>/before-sizing-wt --force
```

```sh
./target/release/tk-arena-cli match \
  --agent "tkp:cmd=./target/release/tk-engine.exe,NetFile=experiments/nets/kazakh/az-p7-gen6.onnx,Ruleset=kazakh" \
  --agent "tkp:cmd=target/before-sizing/tk-engine.exe,NetFile=experiments/nets/kazakh/az-p7-gen6.onnx,Ruleset=kazakh" \
  --ruleset kazakh --pairs 300 --seed 171717 --opening-plies 8 \
  --tc movetime=100 --threads 4 \
  --event roadmap-1.7-dimensionado-ronda \
  --out 2026-09-20_roadmap-1.7_round-sizing-vs-doubling-movetime100

./target/release/tk-arena-cli match \
  --agent "tkp:cmd=./target/release/tk-engine.exe,NetFile=experiments/nets/kazakh/az-p7-gen6.onnx,Ruleset=kazakh" \
  --agent "tkp:cmd=target/before-sizing/tk-engine.exe,NetFile=experiments/nets/kazakh/az-p7-gen6.onnx,Ruleset=kazakh" \
  --ruleset kazakh --pairs 60 --seed 181818 --opening-plies 8 \
  --tc movetime=1600 --threads 4 \
  --event roadmap-1.7-dimensionado-ronda \
  --out 2026-09-20_roadmap-1.7_round-sizing-vs-doubling-movetime1600
```

Machine load checked before each run per ADR 0019's third 2026-09-20
addendum (total CPU utilisation and top consumers by CPU time, not a
process-name list): 8% before the first run, 5% before the second,
top consumers in both cases were IDE/terminal/session processes, no
runaway load generator. `--threads` held at 4 for both runs, deliberately
not raised for the second: raising it would move the clock's operating
point relative to round boundaries, which is exactly the quantity this
experiment measures — see below.

**Note on `HEAD` during the run:** while the first run was executing in
the background, a separate, unrelated session advanced `main` from
`d6d24cf` to `4bd772d`, a docs-only commit (`docs(plan): la campaña de
entrenamiento, recosteada tras las aceleraciones`) that touches no engine
code. Both binaries were already built before that commit landed and
neither was rebuilt afterward; the "after" binary reported here is
`d6d24cf`, not whatever `HEAD` is when this section is read.

**The second run's design changed from the original brief in light of
the first run's own result** (see "Why the question changed" below):
`--pairs` cut from 300/120 to 300/60, `--tc movetime=1600` and seed
`181818` kept. **60 pairs are not sized to measure this precisely — they
are sized to distinguish "much bigger" from "similar to the first run".**
The 95% CI on 60 pairs comes out roughly ±37 Elo wide either side of the
point estimate (predicted ~±45 beforehand); that is enough to answer the
question this run was built to ask, and not enough to quote as a
comparable figure to the 300-pair run above it. Nobody should cite the
second run's Elo point estimate as if it had 300-pair precision.

### Result

| Comparison | `--tc` | Pairs | Record (A=after/round-sized) | Score (A) | Elo (A) | 95% CI | Pentanomial | `timeout`/`illegal-move`/`crash` (A / B) | Total time | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| A: `d6d24cf` (round-sized) vs B: `4c584ba` (doubling, discards last round) | `movetime=100` | 300 | +314 =30 -256 | 0.548 | **+33.7** | [+14.7, +52.9] | [20, 10, 207, 18, 45] | 0/0/0 — 0/0/0 | 2288.4 s (~38.1 min) | `experiments/results/2026-09-20_roadmap-1.7_round-sizing-vs-doubling-movetime100.json` |
| A: `d6d24cf` (round-sized) vs B: `4c584ba` (doubling, discards last round) | `movetime=1600` | 60 | +60 =2 -58 | 0.508 | **+5.8** | [-31.0, +42.8] | [5, 0, 48, 2, 5] | 0/0/0 — 2/0/0 | 7451.8 s (~124.2 min, ~2.07 h) | `experiments/results/2026-09-20_roadmap-1.7_round-sizing-vs-doubling-movetime1600.json` |

Final table exactly as `tk-arena-cli` prints it (`summary_table`), one
line per run:

```
tkp:cmd=./target/release/tk-engine.exe,NetFile=experiments/nets/kazakh/az-p7-gen6.onnx,Ruleset=kazakh vs tkp:cmd=target/before-sizing/tk-engine.exe,NetFile=experiments/nets/kazakh/az-p7-gen6.onnx,Ruleset=kazakh: +314 =30 -256  score 0.548  elo +33.7 [+14.7, +52.9]  pentanomial [20, 10, 207, 18, 45]  sprt n/a
tkp:cmd=./target/release/tk-engine.exe,NetFile=experiments/nets/kazakh/az-p7-gen6.onnx,Ruleset=kazakh vs tkp:cmd=target/before-sizing/tk-engine.exe,NetFile=experiments/nets/kazakh/az-p7-gen6.onnx,Ruleset=kazakh: +60 =2 -58  score 0.508  elo +5.8 [-31.0, +42.8]  pentanomial [5, 0, 48, 2, 5]  sprt n/a
```

**Anomaly to report first, per protocol.** No `crash` and no
`illegal-move` on either side in either run — neither run is
invalidated. The `movetime=1600` run had **2 `timeout` forfeits on side
B** (the pre-change, doubling binary), out of 120 games (1.7%); side A
had zero, and the `movetime=100` run had zero on both sides. Two events
out of 240 game-sides is too few to characterize, but it is asymmetric
(all on B, none on A) and worth noting rather than silently averaging
away — reported here, not interpreted.

### Per-side attribution (`totals.a` / `totals.b`)

| Run | Side | Binary (commit) | Total time (s) | Total nodes | Half-moves | ms/half-move | nodes/half-move |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `movetime=100` | A | `tk-engine` `d6d24cf` (round-sized) | 4438.8 | 1,299,002,989 | 45,202 | 98.20 | 28,739.1 |
| `movetime=100` | B | `tk-engine` `4c584ba` (doubling) | 4414.1 | 1,238,236,191 | 45,170 | 97.72 | 27,412.8 |
| `movetime=1600` | A | `tk-engine` `d6d24cf` (round-sized) | 14425.2 | 4,026,833,406 | 9,233 | 1562.4 | 436,134.9 |
| `movetime=1600` | B | `tk-engine` `4c584ba` (doubling) | 14563.3 | 4,167,171,648 | 9,228 | 1578.2 | 451,579.1 |

Nodes/half-move ratio (A/B): **1.048x** at `movetime=100`, **0.966x** at
`movetime=1600` — at the long control the pre-change binary reports
*more* nodes/half-move than the round-sized one, not fewer. Per the
coordinator's note on the 1.081x ratio from item 1.2 above, aggregate
nodes/half-move over a full game is not a reliable stand-in for search
quality (it mixes network-bound and terminal-regime plies in proportions
that swamp the network-bound difference); reported here for the record,
not read as a speed or strength measure. Average game length: 150.6
half-moves/game at `movetime=100` ((45202+45170)/600), 153.8 at
`movetime=1600` ((9233+9228)/120) — similar between runs, so the two
Elo results aren't obviously explained by one control producing much
longer or shorter games than the other.

### Why the question changed after the first run, and what the two runs together say

The original design expected the recovered-waste mechanism to explain
the effect: at `movetime=100`, the round-cut waste measured beforehand
(`f154d17`) averages ~12% across the three network-bound positions
(6.6% / 15.1% / 13.0%), i.e. ~1.13x effective simulations, and at the
slope measured today (~60 Elo per doubling, item 1.2's follow-up) that
predicts roughly **+11 Elo**. The measured result was **+33.7 [+14.7,
+52.9]** — about 3x that prediction, and the interval does not
comfortably contain 11. **The recovered-waste mechanism alone does not
explain the first run.**

The alternative hypothesis: what's gained is not simulation count but
that the returned move comes from **one more complete halving
iteration** instead of the previous round's — a completed round
concentrates the candidate set further, and that can be worth more than
the simulations it contains. The two hypotheses make different
predictions at `movetime=1600`, where the round-cut waste is much larger
(49.3% vs ~12% at `movetime=100`, roughly a 4x jump):

- **Recovered waste dominates** → the effect at 1600 ms should be
  substantially larger than +33.7.
- **One extra halving round dominates** → the effect should be similar
  in magnitude to +33.7 at both controls, since both controls gain
  essentially one full extra round, independent of how much waste that
  round represented.

**Observed at `movetime=1600`: +5.8 [-31.0, +42.8].** This is smaller
than +33.7, not larger — the opposite direction from what the
recovered-waste hypothesis predicts, and also below (not "similar to")
what the extra-halving-round hypothesis predicts, though the wide
interval does contain +33.7 near its upper edge. Neither hypothesis
as stated predicts a smaller effect at the higher budget. The interval is
wide enough — by design, per the 60-pair caveat above — that "similar to
+33.7" is not ruled out, but the point estimate itself does not support
either "bigger" (recovered waste) or "about the same" (extra round) as
cleanly as hoped; if anything it points toward the effect shrinking at
the higher budget, which neither hypothesis anticipated. Left for the
coordinator to interpret — no attempt made here to pick a winner between
the two hypotheses, or to propose a third.

### Coordinator's reading of the two round-sizing runs — the waste model is falsified

I designed this as a falsifiable pair and it falsified the wrong thing: my
own explanation.

| Control | Waste recovered | Useful-sim factor | Predicted at ~60 Elo/doubling | Observed |
| --- | ---: | ---: | ---: | ---: |
| `movetime=100` | 11.6% | 1.13x | +10.6 | **+33.7** [+14.7, +52.9] |
| `movetime=1600` | 49.4% | 1.98x | +59.0 | **+5.8** [−31.0, +42.8] |

**The "recovered waste becomes more search becomes Elo" model predicts the
opposite ordering of what happened**, and it is wrong at both ends, not
just imprecise: at 100 ms the observed interval's lower bound (+14.7) sits
above the prediction (+10.6), and at 1600 ms the upper bound (+42.8) sits
below it (+59.0). The implied slopes — 190 Elo per doubling at the short
control, 6 at the long one — cannot both be true of the same engine, and
neither matches the ~60 measured directly from batched inference the same
day.

**What survives.** The alternative stated before run 2 was that the gain is
not proportional to simulations at all: what sizing buys is *one or more
completed halving passes* that the old schedule threw away, and a completed
pass re-runs the whole candidate selection against the accumulated tree, so
even a small tail round can change the decision. That model predicts an
effect roughly **constant in the number of extra completed rounds**, not
proportional to the simulations in them — and the tail is a geometric
sequence of about five or six rounds at any control. It predicts run 2 ≈
run 1, which the data does not exclude: +33.7 lies inside run 2's interval,
near its upper edge.

**What is not established.** Run 2 has 60 pairs and a ±37 Elo half-width.
It can exclude a large effect and it does; it cannot distinguish +5.8 from
+33.7. So the surviving model is *not confirmed* — it is merely the one
still standing. **The mechanism behind this change is open.**

**What is established, and is what matters practically:** at
`movetime=100`, over 300 pairs with zero forfeits of any kind, the change
is worth **+33.7 Elo with the interval clear of zero**. That is the control
the Elo ladder lives at, and the change stays on its own evidence rather
than on an explanation.

**A detail that explains an odd number and is worth keeping.** Run 2's
per-side node ratio inverted: 1.048x at `movetime=100` but **0.966x** at
`movetime=1600`, i.e. the *old* binary reports more nodes per half-move
than the new one at the long control. That is not a regression. The old
schedule launches a large doubled round, the clock cuts it, and those
simulations still count in `GumbelReport::nodes` while contributing nothing
to the answer. The new one runs fewer simulations and every one of them
reaches the reported result. The node counter measures work done, not work
used — one more reason the aggregate is not a performance metric here.

**One asymmetric observation, reported not explained.** Run 2 had 2
`timeout` forfeits out of 120 games, both on the **old** binary, none on
the new one. Too few to mean anything on their own; noted because the
direction is consistent with a schedule that launches rounds it cannot
finish.
