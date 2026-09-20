# Phase 7 — Block A: validating the instrument (2026-09-18)

Windows 11, 16 logical threads, `--release`, kazakh ruleset, 12 arena
threads (except where noted). Full P7-SPRT protocol in
`docs/history/fase-7.md` and ADR 0019. Block's goal: before measuring any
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

