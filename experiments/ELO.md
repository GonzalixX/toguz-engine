# Elo ladder

Reference = `random`, pinned at Elo 0. `random` is chosen as the reference,
and not `greedy-capture`, because it is the only agent with no tunable
parameters and no evaluation: any agent, present or future,
can be anchored against it without depending on `greedy-capture`/
`greedy-eval` staying unchanged. Each agent's Elo is relative to the stated
pairing, not a single common absolute scale (there isn't yet one tournament
that unites them all).

Methodology across all results: `tk-arena-cli`, pairs with swapped colors
(ADR 0010), pentanomial, 95% CI by normal approximation. Exact reproduction
in each row with the command in the corresponding section, now filed under
`experiments/log/`.

## Current champion: `fb311c-gen20` (one screen)

`fb311c-gen20` (crowned 2026-10-09, 407 wide) plays with the kazakh
tablebases and its own opening book (`data/books/kazakh-fb311c-gen20.tkb`).
All figures are on the balanced suite (suite scale), fixed N, no `--sprt`,
machine alone, and are **not chained** with each other or with the
random-opening ladder further down.

| Comparison | Control | Elo [95 % CI] | Pairs | Record |
| --- | --- | --- | ---: | --- |
| `fb311c-gen20` over `fb311c-gen10` (both with tablebases) | `movetime=100` | **+52.8 [+35.9, +70.0]** | 600 | `log/2026-10-09-champion-fb311c-gen20.md` |
| `fb311c-gen10` over `v35c-gen115` (both with tablebases) | `movetime=100` | **+197.9 [+177.1, +220.0]** | 600 | `log/2026-10-06-champion-fb311c-gen10.md` |
| `fb311c-gen10` over `ab-nnue` | `movetime=100` / 1 s | +699.6 [+618.6, +851.1] / +655.0 [+560.5, +864.3] | 200 / 100 | `log/2026-10-07-roadmap-1.12-book-and-portrait.md` |
| `fb311c-gen10` over `ab-classic` | `movetime=100` / 1 s | +627.6 [+550.7, +763.0] / +636.3 [+540.2, +852.5] | 200 / 100 | same |
| `fb311c-gen20` with its book over without it | `movetime=100`, initial position | +285.2 [+204.8, +403.8] | 37 | `log/2026-10-10-book-fb311c-gen20.md` (stopped early, not a fixed-N decision) |

The classical-engine rows are the last portrait taken, with the previous
champion (`fb311c-gen10`, tablebases, no book); `fb311c-gen20` has not been
re-measured against them. At 5 s `fb311c-gen10` loses no game to `ab-nnue`
and 2 to `ab-classic`, with no finite estimate (footnote 2 below).
The chain of earlier champions is in the index (`v35c-gen115`, `v35b-gen75`,
`v34-gen60`, ...). What is still pending for the paper (external
validation) is in `docs/plans/paper.md`.

## Historical portrait (`az-p7-gen6`, 2026-09-18)

Portrait of `az:net=az-p7-gen6.onnx` (+ tablebases + book), champion until
2026-09-26, against each rival; the 1 s and 5 s columns of the `ab-nnue` and
`ab-classic` rows are the 2026-10-07 portrait of `fb311c-gen10` (net +
tablebases, no book), see below. Figures are the strongest existing
measurement per rival, not one unified run: the `ab-nnue` row is Block E's
coronation figure (bare `az-p7-gen6`, no tablebase/book, fixed N, the
project's own publication criterion, ADR 0019 D3); the other six rows are
the Phase 6 closing gauntlet (`az-gen7` + tablebase + book, the previous
generation, SPRT). **The `ab-nnue` figure is a decision (fixed N, no
`--sprt`); the other six are SPRT screening estimates that ADR 0019 D3
flags as optimistic (optional-stopping bias), not final decisions.**

| Rival | `movetime=100` | 1 s | 5 s |
| --- | --- | --- | --- |
| `ab-nnue:nnue=nnue-v3.safetensors` | **+131.6** [+112.4, +151.6] (fixed N, decision) | **+655.0** [+560.5, +864.3]² (100 pairs, fixed N, decision) | no finite estimate² (99 W, 1 D, 0 L in 50 pairs: no losses) |
| `ab-classic` | **+80.4** [+47.2, +115.2] (SPRT, screening) | **+636.3** [+540.2, +852.5]² (100 pairs, fixed N, decision) | no finite estimate² (97 W, 1 D, 2 L in 50 pairs; one of the 2 losses is a timeout) |
| `uct` | **+449.4** [+395.1, +523.9] (SPRT, screening) | not planned (roadmap §9) | not planned (roadmap §9) |
| `greedy-eval` | **+1159.3** [+970.1, +inf] (SPRT, screening) | not planned (roadmap §9) | not planned (roadmap §9) |
| `greedy-capture` | **+1961.2**¹ [+1343.8, +inf] (SPRT, screening) | not planned (roadmap §9) | not planned (roadmap §9) |
| `random` | **+1961.2**¹ [+1343.8, +inf] (SPRT, screening) | not planned (roadmap §9) | not planned (roadmap §9) |
| `alpha_zero_toguz_Qumalaq` (external anchor, TKP bridge) | **+707.5**¹ [+515.3, +inf] (SPRT, screening) | not planned (roadmap §9) | not planned (roadmap §9) |

¹ Perfect sweep (0 losses in the sample): the estimator saturates, same
caveat as at first appearance in the source section.

² `fb311c-gen10` + tablebases (no book), balanced suite, `--tc movetime=1000`
(100 pairs) and `movetime=5000` (50 pairs), machine alone, fixed N, no
`--sprt`. **The 5 s cells are not clean: 7 timeout forfeits, all at 5 s**
(peak RAM 13.4 of 15.3 GB with eight concurrent clocked pairs is the probable
cause): 1 by the champion against `ab-classic` (so one of its 2 losses is a
timeout), none against `ab-nnue`, and 6 in the champion-vs-bare-champion row
(4 by the tablebase side, 2 by the bare side; its −6.9 includes them).
None at 100 ms or 1 s. **Suite scale and a different champion from the other cells of the
table: not chained with them, and not comparable with the 100 ms column's
random-opening figures** (the same run at `movetime=100`, 200 pairs: `ab-nnue`
+699.6 [+618.6, +851.1], `ab-classic` +627.6 [+550.7, +763.0]). The gap to both
is ~+600-700 at every control; the wide intervals mean only the order of
magnitude carries. Intervals are the JSONs' `elo_ci95`. Record:
`experiments/log/2026-10-07-roadmap-1.12-book-and-portrait.md`.

Numbers copied, never recomputed. Sources:
`experiments/log/2026-09-18-phase7-blockE-three-publishable-measurements.md`
(`ab-nnue`, E2) and
`experiments/log/2026-09-18-phase6-closing-final-strength-portrait.md`
(the other six rows, "Gauntlet against the panel" and "External anchor").

Data paths in the reproduction commands below and throughout
`experiments/log/` are historical: on 2026-09-20
`experiments/nets|datasets|tablebases|corpus|configs` moved to
`data/nets|datasets|tablebases|corpus|eval`; the commands in
`experiments/log/` are kept as run, not rewritten.

## Roadmap 1.1 — `az` node-doubling curve (fixed nodes)

`az` (champion network, no book) at budget `2N` (uncapped, spends the
whole `--tc nodes=2N` per move) against itself capped at `nodes=N`, same
binary, same network, in-process. Fixed N, no `--sprt` (ADR 0019 decision
stage). `N` values are the simulation counts `az` reaches today at
100/400/1600/6400 ms per move (pilot calibration, not re-measured here);
the ms column is informational only — this measures search quality at
fixed nodes, not wall-clock. Full run: `--opening-plies 8`, `--threads
12`, seeds `1048576*K` with K=11..14 (fresh per cell, no reuse from the
pilot's smaller-sample K=1,2,3,5). Commit `f4967fe`. Record:
`experiments/log/2026-09-25-roadmap-1.1-az-node-scaling.md`.

| N (ms-equivalent today) | pairs | Elo of 2N over N | 95% CI | forfeits |
| --- | --- | --- | --- | --- |
| 8600 (100 ms) | 300 | **+42.5** | [+25.2, +60.0] | none |
| 38000 (400 ms) | 300 | **+53.7** | [+36.3, +71.4] | none |
| 180000 (1600 ms) | 200 | **+28.7** | [+10.8, +46.8] | none |
| 750000 (6400 ms) | 50 | **−13.9** | [−53.8, +25.7] | none |

The N6400 cell (50 pairs) is the 2026-09-27 re-run with the 72-byte node of
roadmap 4.2 (branch `roadmap-4.2-small-node`, `az-p7-gen6` through the native
forward pass, `--tc nodes=1500000` against `nodes=750000`, seed 14680064,
`--threads 6`, under 1 GB per game, no forfeits): 2N over N is −13.9
[−53.8, +25.7]. The first two attempts at `--threads 12` crashed on a
memory allocation before any game completed (the old node needed 3.7 GB per
game); they are a process crash, never a source of a number. 4.2 is closed
and its criterion (this cell re-run) is met. Provenance and the 50-pair
caveat: `experiments/log/2026-09-25-roadmap-1.1-az-node-scaling.md`, sections
"N6400 does not fit in RAM" and "N6400 re-run with the 72-byte node".

## Every-control panel (roadmap 1.11, 2026-10-08)

Joint maximum-likelihood rating of eight networks at `nodes=1000`/`8000` and
of the champion lineage at `nodes=64000`/`512000`: balanced suite, fixed N,
no `--sprt`, no tablebases, `v34-gen60` pinned at 0 per budget, 600/300/150/50
pairs per pairing, binary at 952a23f (pre-#58, pre-1.14). Suite scale,
**never chained** across budgets or with the random-opening ladder.

| net | 1000 | 8000 | 64000 | 512000 |
| --- | ---: | ---: | ---: | ---: |
| `fb311c-gen10` | +297.3 | +328.4 | +372.8 | +349.2 |
| `fb38-new407` | +204.8 | +210.7 | — | — |
| `v35c-gen115` | +109.9 | +126.2 | +130.7 | +111.7 |
| `v35b-gen75` | +58.7 | +71.5 | +94.9 | +72.3 |
| `v34-gen60` | 0 | 0 | 0 | 0 |
| `v33-gen30` | −135.1 | −123.4 | — | — |
| `v31-mix075` | −210.5 | −191.6 | — | — |
| `az-p7-gen6` | −272.8 | −252.5 | — | — |

Same order at every budget; the champion's lead over `v35c-gen115` holds
(+187 to +242). Intervals are about ±12 at 1k, ±19 at 8k, ±38 at 64k and
±63 at 512k; they and the caveats are in
`experiments/log/2026-10-08-roadmap-1.11-panel.md`, the fit's own tables in
`experiments/log/2026-10-05-panel.md`.

## Threads for a single game (roadmap 4.3, 2026-10-08)

`fb311c-gen10` with the kazakh tablebases on both sides, `az:...,threads=8`
against `threads=1`, balanced suite, fixed N, no `--sprt`, arena `--threads 1`
(one game at a time), machine alone. Binaries from main `f540b72` and
`743c765` (same engine). Suite scale, **never chained**.

| Cell | Pairs | Elo of `threads=8` over `threads=1` | 95% CI |
| --- | ---: | ---: | --- |
| `nodes=8600`, sanity | 20 | TKN identical to `threads=1` (**exact**) | - |
| `movetime=100` | 200 | **+120.1** | [+89.4, +152.6] |
| `movetime=1000` | 100 | **+65.0** | [+23.8, +108.1] |

The `movetime=1000` cell has 81 pairs reconstructed from `run.log` after a
power cut and 19 played afterwards (different per-pair seeds). `threads=8`
lost 2 games on time in those 19 pairs (deadline overshoot, roadmap 4.8); none
at 100 ms. Bench: about 2x at 8 threads, flat past 8 (`benches/RESULTS.md`).
The 1 GiB tree cap binds at about 4.5 s per move with 8 threads (roadmap 4.8).
Record: `experiments/log/2026-10-08-roadmap-4.3-threads.md`.

## Index

Currency mark: `[current]` (the figure is still the correct reading),
`[superseded by §…]` (a later section repeats the same measurement with a
different, better-founded result), or `[invalidated]` (the section's own
text discards it). If a section carries no other mark, it is `[current]`.

- [First ladder (Phase 1, 2026-09-13)](log/2026-09-13-first-ladder.md#first-ladder-phase-1-2026-09-13) `[current]`
- [Phase 2 — `ab` (classical search), 2026-09-13](log/2026-09-13-phase2-ab-classical-search.md#phase-2--ab-classical-search-2026-09-13) `[current]`
- [Criterion 5 — AlphaZero (external anchor), 2026-09-14](log/2026-09-14-criterion5-alphazero-external-anchor.md#criterion-5--alphazero-external-anchor-2026-09-14) `[current]`
- [Phase 3 — Step 4: tablebase probe in the search (SPRT at fixed nodes), 2026-09-15](log/2026-09-15-phase3-step4-tablebase-probe-search.md#phase-3--step-4-tablebase-probe-in-the-search-sprt-at-fixed-nodes-2026-09-15) `[current]`
- [Negative results / notes](log/2026-09-13-negative-results-notes.md#negative-results--notes) `[current]`
- [Phase 4 — Step 7: `ab-nnue` vs `ab-classic` (SPRT at fixed nodes), 2026-09-16](log/2026-09-16-phase4-step7-ab-nnue-vs-ab-classic.md#phase-4--step-7-ab-nnue-vs-ab-classic-sprt-at-fixed-nodes-2026-09-16) `[current]`
- [Phase 5 — Step 7: `az` (gen7) vs `ab-nnue` (SPRT at equal clock), 2026-09-17](log/2026-09-17-phase5-step7-az-gen7-vs-ab-nnue.md#phase-5--step-7-az-gen7-vs-ab-nnue-sprt-at-equal-clock-2026-09-17) `[current]`
- [Champion network's duel against the whole panel, 2026-09-17](log/2026-09-17-champion-network-duel-whole-panel.md#champion-networks-duel-against-the-whole-panel-2026-09-17) `[current]`
- [Phase 6 — Step 4: opening book (ADR 0018), 2026-09-17](log/2026-09-17-phase6-step4-opening-book.md#phase-6--step-4-opening-book-adr-0018-2026-09-17) `[superseded by §Phase 6 — Step 4 (rerun)]`
- [Phase 6 — Step 1: TKP engine vs in-process agent, same network, 2026-09-17](log/2026-09-17-phase6-step1-tkp-engine-vs-inprocess.md#phase-6--step-1-tkp-engine-vs-in-process-agent-same-network-2026-09-17) `[current]`
- [Phase 6 — Step 4 (rerun): opening book after the fix to `az`'s `Score`, 2026-09-17](log/2026-09-17-phase6-step4-rerun-opening-book.md#phase-6--step-4-rerun-opening-book-after-the-fix-to-azs-score-2026-09-17) `[current]`
- [Phase 6 — Step 3e: tablebase probe in `az`, 2026-09-17](log/2026-09-17-phase6-step3e-tablebase-probe-az.md#phase-6--step-3e-tablebase-probe-in-az-2026-09-17) `[current]`
- [Phase 6 — Step 2: adaptive vs trivial time manager (ADR 0017 D5), 2026-09-17](log/2026-09-17-phase6-step2-adaptive-vs-trivial-time-manager.md#phase-6--step-2-adaptive-vs-trivial-time-manager-adr-0017-d5-2026-09-17) `[superseded by §Phase 6 — Step 2 (rerun)]`
- [Phase 6 — Step 2 (rerun): adaptive vs trivial time manager, direct comparison (ADR 0017 D5), 2026-09-17](log/2026-09-17-phase6-step2-rerun-adaptive-vs-trivial.md#phase-6--step-2-rerun-adaptive-vs-trivial-time-manager-direct-comparison-adr-0017-d5-2026-09-17) `[current]`
- [Phase 6 — Closing: final strength portrait, full champion (network + tablebases + book), 2026-09-18](log/2026-09-18-phase6-closing-final-strength-portrait.md#phase-6--closing-final-strength-portrait-full-champion-network--tablebases--book-2026-09-18) `[current]`
- [Phase 7 — Block A: validating the instrument (2026-09-18)](log/2026-09-18-phase7-blockA-validating-instrument.md#phase-7--block-a-validating-the-instrument-2026-09-18) `[current]`
- [Phase 7 — Block B: offline diagnosis and retraining without touching code (2026-09-18)](log/2026-09-18-phase7-blockB-offline-diagnosis-retraining.md#phase-7--block-b-offline-diagnosis-and-retraining-without-touching-code-2026-09-18) `[current]`
- [Phase 7 — Block D: generational loop with a gate (2026-09-18)](log/2026-09-18-phase7-blockD-generational-loop-gate.md#phase-7--block-d-generational-loop-with-a-gate-2026-09-18) `[current]`
- [Phase 7 — Block E: the three publishable measurements (2026-09-18)](log/2026-09-18-phase7-blockE-three-publishable-measurements.md#phase-7--block-e-the-three-publishable-measurements-2026-09-18) `[current]`
- [Phase 7 — F: the saturation stop, measured under clock (2026-09-18)](log/2026-09-18-phase7-f-saturation-stop.md#phase-7--f-the-saturation-stop-measured-under-clock-2026-09-18) `[current]`
- [Roadmap 1.1 — `az` node-doubling curve (fixed nodes), 2026-09-25](log/2026-09-25-roadmap-1.1-az-node-scaling.md#roadmap-11--az-node-doubling-curve-fixed-nodes-2026-09-25) `[current; N6400 re-run in roadmap 4.2, 50 pairs]`
- [Closing roadmap item 2.1 — the `+62.0` Elo anomaly doesn't reproduce, 2026-09-19](log/2026-09-19-closing-roadmap-2.1-anomaly.md#closing-roadmap-item-21--the-620-elo-anomaly-doesnt-reproduce-2026-09-19) `[current]`
- [Roadmap item 1.6, Step 0: adaptive clock manager at a long control, 2026-09-19](log/2026-09-19-roadmap-1.6-step0-adaptive-clock-long-control.md#roadmap-item-16-step-0-adaptive-clock-manager-at-a-long-control-2026-09-19) `[current]`
- [Roadmap item 1.2, closing measurement: batched inference at equal time, and the nodes→Elo slope, 2026-09-20](log/2026-09-20-roadmap-1.2-closing-batched-inference.md#roadmap-item-12-closing-measurement-batched-inference-at-equal-time-and-the-nodeselo-slope-2026-09-20) `[current]`
- [Roadmap item 1.2, follow-up: single ORT thread (`intra_op=1`) at equal time, 2026-09-20](log/2026-09-20-roadmap-1.2-followup-single-ort-thread.md#roadmap-item-12-follow-up-single-ort-thread-intra_op1-at-equal-time-2026-09-20) `[current]`
- [Roadmap item 1.3, closing the Gumbel-constants sweep: `c_puct` screening at fixed nodes, 2026-09-20](log/2026-09-20-roadmap-1.3-closing-gumbel-sweep.md#roadmap-item-13-closing-the-gumbel-constants-sweep-c_puct-screening-at-fixed-nodes-2026-09-20) `[current]`
- [Roadmap item 1.7, round sizing at the clock: `movetime=100` and `movetime=1600`, 2026-09-20](log/2026-09-20-roadmap-1.7-round-sizing-clock.md#roadmap-item-17-round-sizing-at-the-clock-movetime100-and-movetime1600-2026-09-20) `[current]`
- [MCTS-Solver: the tree proves wins and plays the shortest one, 2026-09-24](log/2026-09-24-mcts-solver-proven-wins.md#mcts-solver-the-tree-proves-wins-and-plays-the-shortest-one-2026-09-24) `[current]`
- [Roadmap 2.1, equal-time check: native (`.safetensors`) forward pass vs ONNX Runtime, 2026-09-26](log/2026-09-26-roadmap-2.1-native-vs-ort-equal-time.md#roadmap-21-equal-time-check-native-safetensors-forward-pass-vs-onnx-runtime-2026-09-26) `[current]` — native backend ahead of ORT at equal time, `movetime=100` +22.0 [+5.7, +38.4] (300 pairs) and `movetime=1000` +52.5 [+27.4, +78.2] (100 pairs), same champion network both sides
- [Roadmap 3.1, stage 2 decision: `v31-mix075`/`v31-mix05` vs champion at `movetime=100`, 2026-09-26](log/2026-09-25-roadmap-3.1-value-mix.md#gate-stage-2-decision---tc-movetime100-2026-09-26) `[current]` — both candidates beat the champion (`v31-mix075` +26.1 [+12.1, +40.2]; `v31-mix05` +18.3 [+5.3, +31.2], 600 pairs each, zero inside CI in both cases); `v31-mix075` was crowned 2026-09-26
- [Roadmap 3.2, recording the opening, 2026-09-26](log/2026-09-26-roadmap-3.2-record-opening.md) `[current]` — screening only, no stage-2 decision, nothing enters the ladder: `v32-open05-mix075` (half the self-play games recorded from ply 0) gate (a) against the champion +18.1 [+3.6, +32.7] (SPRT, H1, 600 pairs), gate (b) against `v31-mix075` +0.0 [−16.0, +16.0] (SPRT, H0, 446 pairs), both at `nodes=1000`; not adopted
- [Roadmap 3.3, the v33 campaign and its stage 2 decision at `movetime=100`, 2026-09-27](log/2026-09-27-roadmap-3.3-v33-campaign.md#stage-2-decision---tc-movetime100-fixed-n-no---sprt) `[current]` — `v33-gen30` crowned: +24.4 [+11.5, +37.3] over `v31-mix075` and +54.9 [+41.4, +68.6] over `az-p7-gen6` (600 pairs each); `gen20` +30.8 and `gen10` +25.5 over `v31-mix075` (300 pairs): no measurable gain after generation 10; `v33-gen30` was crowned 2026-09-27, then superseded the same day by `v34-gen60`
- [Roadmap 3.4, campaign v34 (warm start, window 4) and its stage-2 decision at `movetime=100`, 2026-09-27](log/2026-09-27-roadmap-3.4-v34-warm-start-campaign.md#stage-2-decision---tc-movetime100-fixed-n-no---sprt) `[current]` — `v34-gen60` crowned: +76.5 [+63.4, +89.8] over `v33-gen30` (600 pairs, fixed N, decision); round robin at `movetime=100` (200 pairs) gives +99.0 [+73.7, +125.4] over `az-p7-gen6`, +97.1 [+71.4, +124.0] over `v31-mix075`, +67.7 [+45.4, +90.6] over `v33-gen30`; warm start with a four-generation window broke v33's plateau (v33 gained nothing measurable in its last 20 generations, v34 gained ≈+77 in 30)
- [Roadmap 3.7, exponential moving average of the weights, 2026-09-27](log/2026-09-27-roadmap-3.7-ema.md) `[current]` — screening at `nodes=1000`, fixed N, no `--sprt`, 600 pairs, `--opening-plies 8`: EMA over raw weights **+14.5 [+3.6, +25.4]**; adopted, always on (`--ema-decay` 0.9995, not swept)
- [Roadmap 3.8 step 0, does the input encoding degrade on pits above 6 stones?, 2026-09-27](log/2026-09-27-roadmap-3.8-step0-encoding-diagnostic.md) `[current]` — not an Elo measurement, an offline diagnostic on `v34-gen60`'s validation split (187,584 records): policy loss and top-1 are clearly worse in positions with large pits in the middlegame and endgame; step 0 passes, the 407-wide input followed (3.8)
- [Roadmap 4.1, tree reuse between moves, 2026-09-27](log/2026-09-27-roadmap-4.1-tree-reuse.md) `[current]` — reuse vs fresh search, champion both sides: +15.9 [+6.1, +25.8] at `nodes=8600` (600 pairs, fixed N); +8.3 at `movetime=100` (400 pairs) and +5.2 at `movetime=1600` (100 pairs); adopted, always on
- [Roadmap 1.10, a balanced opening suite, 2026-09-28](log/2026-09-28-roadmap-1.10-opening-suite.md) `[current]` — `v34-gen60` vs `v33-gen30` at `nodes=1000`, 600 pairs each, fixed N: random 8-ply openings +62.6 (Elo/width 2.33), balanced suite +150.3 [+130.5, +171.1] (3.70), moderate suite +128.6 (3.43); the balanced suite (`data/openings/kazakh-balanced-600.txt`) becomes the opening set of every decision; different Elo scale, never chained
- [Roadmap 4.7, PUCT exploration that grows with visits, 2026-09-28](log/2026-09-28-roadmap-4.7-puct-growth.md) `[current]` — screening, `v35b-gen75` vs the constant coefficient, balanced suite, fixed N: `c_base=2000` **+41.9 [+7.0, +77.6]** at `nodes=64000` (150 pairs), −2.6 at 1k and −9.8 at 8k; `c_base=2000` adopted as the `az` default; confirmed at 180k and 750k in the 2026-10-07 entry below
- [Roadmap 3.5, campaign v35 (128 simulations) and the 3.6 size screen, 2026-09-28](log/2026-09-28-roadmap-3.5-v35-and-size-screen.md) `[current]` — **`v35b-gen75` crowned: +104.4 [+85.4, +124.0] over `v34-gen60` at `movetime=100`, balanced suite** (600 pairs, fixed N, decision; suite scale, not chained with random-opening figures); residual and 512×512 nets +43.7/+37.8 at `nodes=1000` but −10.4/−26.7 at `movetime=100`
- [Roadmap 3.10, how often self-play reaches the tablebases, 2026-10-05](log/2026-10-05-roadmap-3.10-tablebase-reach.md) `[current]` — not an Elo measurement, a count at fixed nodes: 45 of 32,349 non-terminal positions (0.14 %) of champion self-play have `s ≤ 7` (300 games, `nodes=128`); 3.10 closed without being built
- [Roadmap 3.14, margin-loss preset vs the v35b loss, 2026-10-06](log/2026-10-06-roadmap-3.14-margin-loss.md) `[current]` — screening at `nodes=1000` on the balanced suite, fixed N, no `--sprt`: one generation warm-started from `v35b-gen75` with margin scale 12, Huber, `w_margin` 0.2 and selection on policy+value beats the v35b loss by +18.3 [+5.7, +30.9] (1,200 pairs, 600 planned + 600 extension); adopted, now the only loss of `train_az.py`
- [Roadmap 3.8, the 407-wide `az` input vs the 237-wide NNUE input, 2026-10-06](log/2026-10-06-roadmap-3.8-move-features.md) `[current]` — decision, two networks trained cold on equal data budgets, balanced suite, fixed N, no `--sprt`, 600 pairs each: the 407 input wins by +167.3 [+145.9, +190.0] at `nodes=1000` and +182.8 [+162.0, +205.0] at `movetime=100` (machine alone); adopted, `python/az` trains 407 only
- [Campaign segments v35b 76-95 and v35c 96-115, 2026-09-28 / 2026-10-06](log/2026-10-06-v35b-v35c-campaign-segments.md) `[current]` — screening at `nodes=1000`, balanced suite, 600 pairs, fixed N, no tablebases: `v35b-gen95` over `v35b-gen75` +18.3 [−0.2, +36.8]; `v35c-gen115` over `v35b-gen95` +35.2 [+16.9, +53.6] and over `v35b-gen75` +59.3 [+40.6, +78.4]; the candidate crowned in the next entry
- [Champion decision, `v35c-gen115` vs `v35b-gen75`, 2026-10-06](log/2026-10-06-champion-v35c-gen115.md) `[current]` — **`v35c-gen115` crowned: +62.3 [+44.0, +81.0] at `movetime=100`**, both with tablebases, balanced suite (600 pairs, fixed N, no `--sprt`, machine alone; suite scale, not chained with random-opening figures); screened +59.3 at `nodes=1000`
- [Roadmap 3.11 and 3.16, the campaign preset vs the current recipe, 2026-10-06](log/2026-10-06-roadmap-3.11-campaign-preset.md) `[current]` — screening at `nodes=1000` on the balanced suite, fixed N, no `--sprt`, 600 pairs each, ten generations from `fb38-new407`: preset (growing window, `TRAIN_FROM=latest`, catastrophe gate, 3.16 replay ratio) −31.6 [−49.5, −14.0] at equal generations and −4.6 [−21.9, +12.6] at equal machine time vs the control; not adopted, `window.py`/`TRAIN_FROM`/`--samples-per-new-row` deleted; the control's `fb311c-gen10` screens +204.2 over `v35c-gen115`
- [Champion decision, `fb311c-gen10` vs `v35c-gen115`, 2026-10-06](log/2026-10-06-champion-fb311c-gen10.md) `[current]` — **`fb311c-gen10` crowned: +197.9 [+177.1, +220.0] at `movetime=100`**, both with tablebases, balanced suite (600 pairs, fixed N, no `--sprt`, machine alone; suite scale, not chained with random-opening figures); first 407-wide champion, supersedes `v35c-gen115` crowned the same day
- [Roadmap 3.15 and 3.18, late-keep and the illegal-pit policy mask, 2026-10-06](log/2026-10-06-roadmap-3.15-3.18-screens.md) `[current]` — screening at `nodes=1000` on the balanced suite, fixed N, no `--sprt`, 600 pairs each vs the same base generation: 3.18 masking illegal pits out of the policy loss −0.6 [−16.7, +15.5], adopted (not worse, consistent), now the only policy loss of `train_az.py`; 3.15 `--late-keep 0.5` at equal samples +0.6 [−16.3, +17.4] with twice the training time, not adopted and deleted
- [Roadmap 1.12, the opening book and the clock portrait of `fb311c-gen10`, 2026-10-07](log/2026-10-07-roadmap-1.12-book-and-portrait.md) `[current]` (pre-#58 binary) — decision, fixed N, no `--sprt`, machine alone: the `az-gen7` book is harmful for the champion, −292.9 [−339.3, −253.8] at `movetime=100` (200 pairs, `--opening-plies 0`), so the champion plays without it; portrait on the balanced suite (suite scale): `ab-nnue` +699.6 / +655.0 and `ab-classic` +627.6 / +636.3 at 100 ms / 1 s, at 5 s the champion loses no game to `ab-nnue` (99-1-0) and 2 to `ab-classic` (97-1-2, one a timeout), no finite estimate, 7 timeout forfeits in the 5 s run; tablebases +22.6 [−1.3, +46.7] / −1.7 / −6.9; the `ab-nnue` trigger did not fire (+636.4 at 100 ms, +683.5 at 20 ms, 300 pairs each)
- [Roadmap 3.6, the residual network's `movetime=1600` cell, 2026-10-07](log/2026-10-07-roadmap-3.6-movetime1600.md) `[current]` (pre-#58 binary) — decision, balanced suite, machine alone, 300 pairs, fixed N, no `--sprt`: `v36-res3-w10` over `v36-mlp256x2-w10` **+8.7 [−16.5, +33.9]**, a tie; with the 2026-09-28 screen (−10.4 at `movetime=100`, +43.7 at `nodes=1000`) the gap narrows and turns positive with time; both nets 237 wide, 3.6's full sweep on the 407 input is pending
- [Roadmap 4.7, `c_base = 2000` confirmed at 180k and 750k simulations, 2026-10-07](log/2026-10-07-roadmap-4.7-confirmation.md) `[current]` — decision, fixed N, balanced suite, `fb311c-gen10` vs itself: `c_base=2000` over the constant coefficient **+68.0 [+32.7, +104.8]** at `nodes=180000` (150 pairs) and **+59.6 [+18.4, +102.6]** at `nodes=750000` (100 pairs); binary built at 9072bd0 (post-#58)
- [Roadmap 1.14, MCTS terminal value scale: result vs stone margin, 2026-10-07](log/2026-10-07-mcts-terminal-value-screen.md) `[current]` — **decision**, fixed N, no `--sprt`, balanced suite, 600 pairs, `fb311c-gen10` with tablebases vs itself, `--tc movetime=100`, machine alone (idle 7/2/6 %): valuing a terminal as the game result (+1/-1/0) over `margin / 162` **+22.0 [+7.8, +36.3]**, pentanomial [53, 31, 392, 35, 89], no forfeits; adopted, margin path and `terminal=` deleted. Screening at `nodes=1000` (shared machine): +13.9 [−0.1, +27.9], pentanomial [56, 32, 400, 32, 80]. Within-version A/B on the suite's scale, not a ladder row; self-play data from now on is result-scale at terminals
- [Roadmap 1.11, the every-control panel and the joint rating, 2026-10-08](log/2026-10-08-roadmap-1.11-panel.md) `[current]` (pre-#58, pre-1.14 binary) — decision, balanced suite, fixed N, no `--sprt`, no tablebases: eight nets at `nodes=1000`/`8000`, the lineage at `64000`/`512000`; same ranking at every budget, `fb311c-gen10` over `v35c-gen115` +187/+202/+242/+238; suite scale, never chained
- [Roadmap 1.13, re-balancing the suite for `fb311c-gen10`, 2026-10-08](log/2026-10-08-roadmap-1.13-suite-rebalance.md) `[current]` — not an Elo decision: suite signal-to-noise at `nodes=1000` (`fb311c-gen10` vs `fb38-new407`, 600 pairs each), old suite 2.73 vs champion-balanced suite 2.85 (+4.4 %, noise); no old-suite opening above `|v| = 0.9` for the champion; old suite kept.
- [Roadmap 4.3, threads for a single game, 2026-10-08](log/2026-10-08-roadmap-4.3-threads.md) `[current]` - `threads=8` over `threads=1`, `fb311c-gen10` with tablebases, balanced suite, fixed N, one game at a time: fixed-node sanity exact (TKN identical); **+120.1 [+89.4, +152.6]** at `movetime=100` (200 pairs) and **+65.0 [+23.8, +108.1]** at `movetime=1000` (100 pairs, 81 reconstructed after a power cut); 2 time forfeits by `threads=8` at 1000 ms; bench about 2x at 8 threads; the 1 GiB tree cap binds at about 4.5 s per move (roadmap 4.8)
- [2026-09-27 model review — quoted evidence from untracked v35/v36 logs](log/2026-09-27-model-review-evidence.md#2026-09-27--evidence-quoted-by-the-model-review-from-untracked-sources) `[current]` — not an ADR 0019 measurement, a citation record: pins the self-play inference/search split (52 %/48 %), the v36 per-phase validation loss and policy top-1, and the v35 campaign parameters that `docs/reviews/2026-09-27-model-review.md` and `docs/roadmap.md` cite from files that are not tracked
- [Champion decision, `fb311c-gen20` vs `fb311c-gen10`, 2026-10-09](log/2026-10-09-champion-fb311c-gen20.md) `[current]` — **`fb311c-gen20` crowned: +52.8 [+35.9, +70.0] at `movetime=100`**, both with tablebases, balanced suite (600 pairs, fixed N, no `--sprt`, machine alone; suite scale, not chained with earlier figures); closes roadmap 3.19 (gens 11-20, every gate accepted, gate Elo plateau)
- [Roadmap 3.6, the residual network `fb36-res3` on 407-wide data, 2026-10-09](log/2026-10-09-roadmap-3.6-res3.md) `[current]` — against `fb311c-gen20`, balanced suite, 600/600/300 pairs: **+98.4 [+79.7, +117.7]** at `nodes=1000` (screening), **−19.4 [−36.9, −2.0]** at `movetime=100` and **+8.7 [−14.6, +32.0]** at `movetime=1000` (decisions, both with tablebases, machine alone); not adopted for the v1, kept as the long-control candidate
- [Roadmap 3.21, int8 inference of the `az` network, 2026-10-09](log/2026-10-09-roadmap-3.21-int8.md) `[current]` — decision, `fb311c-gen10` with tablebases, int8 vs f32, `movetime=100`, balanced suite, 600 pairs, machine alone: **−7.2 [−22.6, +8.1]**; `net_evaluate` 2.850 vs 2.677 µs at batch 1 (not faster); not adopted, code deleted
- [The v1 opening book, built by `fb311c-gen20`, 2026-10-10](log/2026-10-10-book-fb311c-gen20.md) `[current]` — **+285.2 [+204.8, +403.8]** with the book vs without it at `movetime=100` from the initial position (37 pairs, stopped early, not a fixed-N decision); analysis vs the old book and the literature (`19` worst as in the literature; best first move `65`, not the human favourite `76`).
- [Paper data cells, finished (interim collect), 2026-10-10 / 2026-10-13](log/2026-10-10-paper-todo-measurements.md) `[current]` — not ladder entries: `fb36-res3` over `fb311c-gen20` under a clock, 100 pairs, tablebases, machine alone, **+19.1 [-28.8, +67.8]** at `movetime=300` and **+45.4 [+2.7, +89.5]** at `movetime=3000` (no crossover claim from a single cell; the fit is in part 2); result-valued over margin terminals at `nodes=1000`, old binary `bf1117f`, **0.0 [-14.2, +14.2]** (600 pairs); second opening suite (202/600 shared with the first): input ablation **+175.0 [+154.3, +196.9]**, generation step **+41.0 [+23.2, +59.0]**, and on the 398 disjoint openings **+176.6 [+150.7, +204.4]** / **+35.9 [+13.1, +59.1]** (fixed N, shared machine, suite scale); champion self-play after `65`/`76` at 8,000 nodes: uninformative (White 0/400 in each, nearly one game per set); part 2 in the next entry.
- [Paper data cells, part 2, 2026-10-13](log/2026-10-13-paper-queues-part2.md) `[current]` — not ladder entries, fixed N at `nodes=1000`, 600 pairs, suite scale, shared machine: input ablation at a second seed per arm (`fb38-new407-s1`, `fb38-control237-s1`): cross-arm **+153.1 / +167.7 / +164.8** (first seed +167.3), seed-to-seed **−7.5 [−26.4, +11.3]** (407) and **−0.6 [−19.1, +18.0]** (237); equal-parameter control `fb38-control237-w344` (173,019 parameters): **407 over it +138.0 [+117.7, +159.2]**, it over the 237 net **+23.8 [+5.1, +42.6]**; 12 epochs vs 6 at generation 20: **0.0 [−16.7, +16.7]** (roadmap 3.22 closed); joint panel with `fb311c-gen20` at 1k/8k/64k nodes (champion +328.5, +359.4, +399.4 over `v34-gen60`; binaries mixed, `target/v1` for the champion's pairings; `log/2026-10-13-panel-with-gen20.md`); first moves `65`/`76` from book positions at plies 4-6: White mean 0.929 vs 0.955, difference −0.025 [−0.068, +0.016] (not a valid test); PlayStrategy 2 h window at 5+2: 22 challenges, 0 games; the pre-specified time fit over four clock cells: **+35.2 Elo per decade [+11.5, +58.9]**, zero crossing 345 ms (delta method 148 to 802 ms; slope does not survive Holm, adjusted p 0.089 in the family of 46). Clock cells, machine alone, 2026-10-13 (champion, tablebases, suite): threads 8 over 1 at `movetime=100` **+140.0 [+109.2, +173.0]** (200 pairs); tablebases on over off at 100 ms **-7.8 [-32.9, +17.1]** (200 pairs, 3 time forfeits by the tablebase side); book over no book from in-book positions **+9.3 [-5.1, +23.6]** at 100 ms (300 pairs) and **+17.4 [+0.3, +34.5]** at 1 s (100 pairs, stratified positions); panel check on `target/v1`, `v35c-gen115` vs `fb311c-gen10`, **-188.2 [-210.5, -167.2]** against -184.3 on `952a23f`.
- [Paper final data, 2026-10-13](log/2026-10-13-paper-final-data.md) `[current]` — not ladder entries: the champion's node-doubling curve (`fb311c-gen20` with tablebases, A capped at N vs B at 2N, balanced suite, fixed N, 16 arena threads, shared with the idle bot; fixed nodes): **2N over N +119.8 [+101.6, +138.6]** at N = 1,000 (600 pairs), **+118.5 [+94.3, +143.7]** at 8,000 (300), **+110.1 [+78.8, +143.2]** at 64,000 (150), intervals overlapping, no trend claimed, not chained with the 237-wide curve of 1.1; tuzdik frequency in 11 fb311c self-play datasets (gen 20: White 0.880, Black 0.826, both 0.720, none 0.015); tablebase generation `s = 0..7` from scratch **343.2 s** (6,179,408,708 bytes). Appendix H at m = 49: 21 survive, time-fit slope adjusted p 0.089 (unchanged).
- [Champion vs 9Qumalaqv2, 2026-10-14](log/2026-10-14-ext-9qumalaqv2-match.md) `[current]` — not a ladder entry: the first match against a third-party engine (paper Q5), 25 pairs at `movetime=1000`, champion 49-0-1 (Wilson 95 % lower bound 0.895 on games, Elo >= +372); protocol, pilot (20-0, not a result), resource check and amendment.
- [Roadmap 4.9, non-blocking tablebase loads under a clock, 2026-10-15](log/2026-10-15-roadmap-4.9-nonblocking-tb.md) `[current]` — not a ladder entry: the paper's tablebases on vs off cell at `movetime=100` (200 pairs) re-run with the fix; forfeits 3 to 0, Elo -17.4 [-43.2, +8.2], no strength claim.
- [Residual network against the champion at 10 s per move, 2026-10-15](log/2026-10-15-res3-vs-gen20-10s.md) `[current]` — not a ladder entry: `fb36-res3` over `fb311c-gen20`, both with tablebases, balanced suite, `movetime=10000`, 50 pairs, machine alone, binary `target/reserve` (time reserve max(10 ms, 10 %)): **+88.7 [+28.9, +154.2]**, 0 forfeits; with 100 ms -19.4, 300 ms +19.1, 1 s +8.7, 3 s +45.4 the curve supports the residual net at long controls (five-cell post hoc fit: +41.1 per decade, crossing 316 ms); an earlier attempt on `target/v1` lost 34/40 games on time and is invalid
- [Network by time budget: adaptive agent against the champion, 2026-10-16](log/2026-10-16-netbudget-verify.md) `[current]` — decision, balanced suite, machine alone, 100 pairs, fixed N: `fb311c-gen20` with `fb36-res3` at >= 1 s per move over `fb311c-gen20`, both with tablebases, `clock=120000+1000`: **+34.9 [-1.6, +72.1]**, 0 forfeits; the adaptive agent is the default of a bare `tk-engine`
- [9qum.com AI level I, 2026-10-16](log/2026-10-16-ext-9qum-level-i.md) `[current]` — external, descriptive, not a ladder entry: champion v1 at `movetime=1000` against 9qum's strongest free level (90 sims, as served), 20 colour-swapped pairs from the initial position: **40-0-0**, Wilson 95 % lower bound 0.912 (Elo >= +407), 0 void
- [PlayOK: three losses to `pkk1316g`, 2026-10-18](log/2026-10-18-playok-pkk1316g.md) `[current]` — external, descriptive, not a ladder entry: v1 (automatic resources) lost 0-3 at 5m+2s on PlayOK to `pkk1316g` (believed to be Abylai's AI, unconfirmed); time manager exact, clock never critical; games read at 4M simulations with `fb311c-gen20` and `fb36-res3` (values before our moves): G1 left the book at **about −0.5** (book move `63` preferred by neither net), G2/G3 at −0.19/−0.20 and were lost in the middle game while our moves matched our long net's 4M choice at 11 of 13-14 plies

## Reference machine

- **CPU**: AMD Ryzen 7 8845HS w/ Radeon 780M (8 cores / 16 threads, 3.80 GHz
  nominal). **OS**: Windows 11 Pro 10.0.26100. Source: `benches/RESULTS.md`
  (table "2026-09-13 — Phase 0 baseline").
- **GPU**: RTX 4060 Laptop. **RAM**: 15.3 GB. Source: `experiments/az-training.md`
  (table "Real cost of each piece" and the note on the repetition window in
  "Campaign status and next steps").
- **Toolchain**: Rust 1.98.1 (`rustc 1.98.1 (48a229cea 2026-09-01)`). Source:
  `benches/RESULTS.md`.

The "Windows 11, 16 logical threads" annotations repeated through
`experiments/log/` have not been touched: they describe the same reference
machine, and repeating them in each section keeps every measurement
self-contained.
