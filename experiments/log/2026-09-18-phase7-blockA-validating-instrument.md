# Phase 7 — Block A: validating the instrument (2026-09-18)

Windows 11, 16 logical threads, `--release`, kazakh ruleset, 12 arena
threads (except where noted). Full P7-SPRT protocol in
`docs/history/fase-7.md` and ADR 0019. Goal: check the instrument (arena
+ new methodology) genuinely distinguishes ~20 Elo before measuring any
real candidate. No figure here compares different networks except A3 and
A5 (calibration controls, not real candidates).

### A0 — Cost calibration

`az:net=experiments/nets/kazakh/az-gen7.onnx` against itself, `nodes=1000`,
12 threads, 100 pairs, seed 1048576.

| Pairs | games/s | pairs/min |
| --- | --- | --- |
| 100 | 2.2250 | **66.8** |

Below the 75-85 pairs/min extrapolated from an earlier 4-thread
measurement, but above the 50 pairs/min abort threshold. Consequence:
Block A comes out at ~67 min instead of the budgeted ~62. This run's own
Elo vs a known truth of 0: +13.9 [-16.4, +44.5] (100 pairs, a byproduct
of the calibration, not the noise-floor measurement — that's A1).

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

**Criterion C1 met** (`|Elo| ≤ 10`, interval containing zero, half-width
≤ 12). Noise floor goes from Phase 5's **±91 Elo** null control (round 8,
two identical networks, 24 pairs, +29.0 [-60.6, +122.8]) to **±8.09
Elo** — an 11x factor.

**Unexplained anomaly, left as open debt**: the four points' standard
deviation is **1.79 Elo**, vs ~8.2 expected from each run's ±16 CI
(~4.6x more consistent than chance, p ≈ 1.4%, 3 df). Seeds are disjoint
by construction (`1048576*K` with pair indices < 512 can't overlap in
`mix(seed ^ index)`, checked) — coincidence or unexpected correlation;
doesn't invalidate C1 (judged on the aggregate), but the real error could
exceed ±8.09.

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

Synthetic contender with a guaranteed sign, nothing trained: same
champion network, `simulations=64` vs `simulations=56`, `--tc unlimited`
(`search_gumbel` uses its own budget), seed `1048576*11`.

Prior check that *sequential halving* doesn't quantize both budgets into
the same search: 20 pairs of 64-vs-64 give 286,605 nodes, 20 of 56-vs-56
give 215,205 — they differ, control valid.

| Pairs played | Verdict | LLR | Elo | 95% CI |
| --- | --- | --- | --- | --- |
| 223 (of 600, criterion: <400) | **H1** | 2.97 | **+37.5** | [+10.8, +64.7] |

Pentanomial `[25, 12, 122, 18, 46]`. **Criterion C3 met.**

**Correction to the plan's extrapolation**: ~+70 Elo was expected
(log-linear from Round 5's +373.6 for 32→64 simulations,
`experiments/az-training.md`); measured +37.5 — flatter curve near 64,
consistent with Round 6's saturation between 64 and 128. The control
still works: it resolves an effect of ~37 Elo, the band this phase's
real improvements live in.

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
approaches the abort threshold (central bin > 0.85, variance < 0.02).

**Decision: `--opening-plies 8`**, by the tiebreak rule declared *before*
measuring (tie within noise → larger `P` wins, for the opening pool:
`perft(4) = 5,199`, small for 1600 pairs, vs a much larger `perft(8)`).
`P = 6` has the best point estimate of `N` (98 vs 103, 5%), but with 250
pairs/cell a measured `var`'s typical error is ~9% — 6 and 8 are
indistinguishable here. Keeping 6 after seeing the numbers would be
exactly the selection bias this protocol avoids; the rule applies as
declared.

### Block A's verdict

**Criteria C1-C4 met.** Instrument validated with the four required
pieces (aggregate null, null under the decision rule, power control,
measured opening choice), no phase candidate measured yet, as the plan
required. Block A doesn't enter the project's Elo ladder (A3/A5 are
calibration, not real strength comparisons); recorded for traceability so
future measurements can cite this noise floor.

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

