# Phase 7 — Block B: offline diagnosis and retraining without touching code (2026-09-18)

Windows 11, 16 logical threads, `--release`, kazakh ruleset, 12 arena
threads. Same P7-SPRT protocol as stage 1 (`docs/history/fase-7.md`, ADR
0019): `--tc nodes=1000`, SPRT `[0, 20]`, `α = β = 0.05`,
`--sprt-min-pairs 100`, cap 600 pairs, `--opening-plies 8` (the phase's
policy since Block A closed). Seeds `1048576*K` with K = 21..25, disjoint
from the K = 1..11 already spent by Block A. All arena runs start from
`az-gen7.onnx` or from networks trained on the block's same dataset,
`experiments/datasets/kazakh/selfplay-p7b.tkds` (2,165,446 positions,
generated with `az-gen7.onnx`, 64 simulations, seed 20260918).

Everything below is stage-1 screening, not publishable Elo (criterion C8,
ADR 0019 D3): the SPRT **verdict** (H0/H1) decides, point estimates are
only a reading guide (optional-stopping bias). Publishable figures come
from Block E, fixed N, `movetime=100`, no `--sprt`.

### B0 — Offline dataset diagnosis

`python/az/diagnose.py` over `selfplay-p7b.tkds`, without launching any
game.

| Segment | n | mean entropy (nats) | mean support (of 9) | exact one-hot |
| --- | --- | --- | --- | --- |
| Total | 2,165,446 | 0.62 | 6.1 | 2.38% |
| Opening (ply < 10) | 180,000 | 0.18 | 8.1 | 0.00% |
| Middlegame (10 ≤ ply < 30) | 359,972 | 0.58 | 7.6 | 0.00% |
| Endgame (ply ≥ 30) | 1,625,474 | 0.68 | 5.6 | 3.17% |

Point 2 of `docs/history/fase-7.md`'s opening diagnosis claims "the
policy target saturates to an exact *one-hot*" — **false as stated**:
exact *one-hot* is 2.38% of positions, 0.00% in opening/middlegame, an
**endgame** phenomenon (3.17% at ply ≥ 30), not general degeneration
(mean entropy 0.62 nats of max log 9 = 2.20, mean support 6.1 of 9). This
doesn't invalidate the original observation (saturation is real where it
exists, why temperature sampling must start from `policy_logits`), but
invalidates the assumed size of the problem.

**Confirms** point 3: opening entropy is only 0.18 nats (median 0.014 —
practically deterministic), so argmax reproduces nearly the same game
every time. Diversity comes from real random openings (Block C's lever),
not temperature over such a peaked target.

### B1 — `c_scale`, falsified in both directions

The only one of ADR 0016 D7's four Gumbel constants with a directed
hypothesis behind it (the other three, `c_visit`, `c_puct` and `m`, were
left out of scope as inert or nearly redundant — ADR 0016 addendum from
2026-09-18, table in `docs/history/fase-7.md`). Two runs of `az-gen7` with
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

Both directions H0: neither halving nor doubling `c_scale` changes
strength detectably. Fits B0: the policy target isn't saturated the way
the phase's premise assumed, so `c_scale` isn't the constraint tying down
the search.

### B2 — `normalise_q`, the first candidate that passes screening

`az-gen7` with `normalise_q=true` (an option that landed disabled by
default with Block A, ADR 0016 addendum from 2026-09-18, waiting exactly
for this SPRT) against unmodified `az-gen7`, seed 24,117,248.

| Pairs played | Verdict | LLR | Elo | 95% CI |
| --- | --- | --- | --- | --- |
| 464 (of 600) | **H1** | +2.97 | +18.0 | [+3.6, +32.4] |

Pentanomial `[33, 18, 334, 26, 53]`. First candidate to pass screening.
Not enough to enable by default (C8, not publishable): Block E's stage-2
measurement still needed before touching `tk-search`'s default.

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
16 **on the same data**, confirming point 1 (under-training): the
previous 12 generations likewise exhausted their 16 epochs with no early
stopping.

**B3b — `az-p7b-long` against `az-gen7` (seed 26,214,400):**

| Pairs played | Verdict | LLR | Elo | 95% CI |
| --- | --- | --- | --- | --- |
| 100 (of 600, the protocol's minimum) | **H0** | -3.88 | -66.8 | [-108.1, -27.3] |

Pentanomial `[23, 13, 52, 3, 9]`. The block's expensive finding: the same
network, better trained but from scratch on **a single generation**,
falls well short of `az-gen7` (seven turns of Phase 5's loop, repetition
window 2, +55.5 Elo [+7.9, +105.2] vs its own control, round 11). Better
training on little doesn't substitute for more generations — fixes Block
D's setup, which keeps the repetition window.

### Block B's verdict

Of three screened candidates: `c_scale` **ruled out both directions**
(B1a/B1b, H0); `normalise_q` **accepted at screening, pending stage 2**
(B2, H1, +18.0 estimated); epoch sweep settles a design decision: more
epochs on the same data helps (B3a, H1, +29.0 estimated) but doesn't
substitute for more generations (B3b, H0, -66.8 estimated) — Block D
retrains with more epochs **and** keeps the repetition window of 2. B0
revises the policy-saturation problem's size downward (2.38% one-hot, not
general degeneration) without invalidating the opening-entropy
observation (0.18 nats) that motivates real random openings over
temperature (Block C's lever).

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

