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

Point 2 of the diagnosis that opens `docs/history/fase-7.md` claims "the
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

