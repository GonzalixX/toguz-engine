# Phase 7 — Block E: the three publishable measurements (2026-09-18)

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

**E1 meets `docs/history/fase-7.md`'s criterion C5**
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

