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

No `IllegalMove`/`Crash` in any run. Minor anomaly: E2 records 1
`Timeout` on `ab-nnue`'s side out of 1200 games (0.08%), doesn't
invalidate the result. Total block time ≈ 4297.5 s (~71.6 min: 1554.7 +
1342.5 + 1400.3 s).

**E1 meets `docs/history/fase-7.md`'s criterion C5** (`elo_ci95[0] > 0`,
margin +144.89 vs the required `> 0`): Block D's champion (`az-p7-gen6`)
beats `az-gen7` in stage-2, fixed-N.

**E2 is the coronation figure**, entering the project's Elo ladder:
`az-p7-gen6` beats `ab-nnue:nnue=nnue-v3.safetensors` by **+131.61 Elo
[+112.44, +151.58]**, 600 pairs, `movetime=100`, no `--sprt`. Not
directly comparable to Phase 5's +97.1 Elo (`az-gen7` vs `ab-nnue`,
`experiments/ELO.md` §"Phase 5 — Step 7"), which came from a `--sprt` run
flagged by C8/ADR 0019 D3 as biased upward by optional stopping; E2 is
the first of the two readable as is.

**E3 is the block's most important methodology result.** `normalise_q`
**passed screening** in Block B (B2: H1, +18.0 estimated, 464/600 pairs)
but **doesn't pass the decision** here (E3: -2.32 Elo, CI [-13.76,
+9.12], containing zero) — stays **disabled by default**. Concrete
demonstration of what stage 2 is for: under the pre-phase criterion
(screen and publish), this option would be enabled today.

**Caveat on E3**: the two stages differ in **two** things at once —
stopping method (SPRT vs fixed N) and time control (`nodes=1000` in
Block B vs `movetime=100` here). Most likely explanation is the
screening SPRT's optional-stopping bias (since `normalise_q` is a cheap
rescaling), but **not proven**; separating the causes needs another run
not launched this phase.

**On E1/E2's rates**: 23.2 vs 26.8 pairs/min (15.5% apart) doesn't
violate the phase plan's 15% rule — that rule applies to runs that
should match, and these are different pairings (`ab-nnue` faster per
move than `az`). Right comparison is Block A's A4 noise floor (24.9
pairs/min, `az` vs itself at `movetime=100`): E1 at 23.2 is 6.8% below,
within tolerance.

### Block E's verdict

**Criterion C5 met** (E1). **Coronation figure**: `az-p7-gen6` beats
`ab-nnue:nnue=nnue-v3.safetensors` by **+131.61 Elo [+112.44, +151.58]**,
600 pairs, `movetime=100`, fixed N, no `--sprt` (E2) — meets publication
criterion C8 from the first match. `normalise_q` stays **disabled by
default**: passed stage-1 screening but not stage-2's decision (E3);
optional-stopping bias is the likely but unsettled reason. Zero
`IllegalMove`/`Crash` across the three runs; one isolated `Timeout` in E2
(0.08%) that doesn't invalidate the result.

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

