# 2026-09-27 — Evidence quoted by the model review, from untracked sources

This is **not an ADR 0019 measurement**: it is a citation record. The
model review (`docs/reviews/2026-09-27-model-review.md`) and the
re-ordered `docs/roadmap.md` quote lines from files that live in the main
checkout (`C:/Users/gonza/Documents/Proyectos/toguz`) and are gitignored:
`experiments/log/v35-sims.log`, `experiments/log/v36-res3-train.log`, and
the parameter files of the running v35 campaign
(`experiments/v35a-campaign-config.json`, `experiments/batch/runs/legacy-scripts/v35-sims.sh`).
Since those files are not tracked, this file pins the exact lines used so
the review's and roadmap's citations survive the source files rotating or
being cleaned up. Nothing below was generated for this file; every line
is excerpted from a log already produced by the v35/v36 runs.

The "~3.5 leaves per `evaluate_batch`" figure the review and roadmap also
use is **not** from these logs: it cites roadmap 2.1 and
`benches/RESULTS.md`, unchanged, and is not repeated here.

## `experiments/log/v35-sims.log` — self-play inference/search split

Quoted for roadmap 3.9's Amdahl ceiling and model review §2:

```
19145.8 posiciones/s, 109231059 evaluaciones de hoja, reparto 52.0% inferencia / 48.0% búsqueda, 5351 ns/evaluación media
```

12 self-play threads on 8 cores / 16 hardware threads (4 spare, not
measured as saturated): `experiments/az-campaign.sh`'s own default
(`THREADS=${THREADS:-12}`, neither v35 branch overrides it), matching
`experiments/v35a-campaign-config.json`'s recorded `selfplay.threads: 12`.
52 % inference / 48 % search gives an Amdahl ceiling of 1 / (1 − 0.52) ≈
2.1× from moving inference to the GPU alone, with today's network.

## `experiments/log/v36-res3-train.log` — per-phase validation loss

Quoted for roadmap 3.8 and model review §1 (policy top-1 and the
opening/middlegame/endgame validation-loss gap), epoch 48/48 (last
logged epoch; the checkpoint actually exported was epoch 33's, by lowest
`val_loss`, so this is the training curve's endpoint, not the exported
network's own numbers):

```
época  48/48  train_loss=2.1698  val_loss=3.1499  (19.9s)
    métricas (val): policy_top1=0.614  value_mae=20.54 piedras  margin_mae=8.64 piedras
    apertura (ply < 10): n=21378  val_loss=6.1535
    medio juego (10 <= ply < 30): n=70786  val_loss=5.4114
    final (ply >= 30): n=273043  val_loss=2.3284
```

(Accents normalised: the raw file has a broken code page and shows
accented Spanish text mangled; reproduced here with the accents fixed.)

## `experiments/v35a-campaign-config.json` — v35 campaign parameters

Quoted for the self-play/gate setup roadmap 3.5's running campaign uses:

```json
{
  "date": "2026-09-27T12:34:39.600923+00:00",
  "generations": { "first": 61, "last": 65 },
  "seed_net": "C:/Users/gonza/Documents/Proyectos/toguz/data/nets/kazakh/v34-gen60.safetensors",
  "ruleset": "kazakh",
  "selfplay": {
    "games": 18000,
    "simulations": 64,
    "threads": 12,
    "window": 4,
    "opening_plies": 4,
    "temperature": 1.0,
    "temperature_plies": 12,
    "seed_formula": "20260918 + gen * 7919"
  },
  "gate": {
    "pairs": 600,
    "tc": "nodes=1000",
    "opening_plies": 8,
    "min_pairs": 100,
    "threads": 12,
    "elo0": -20.0,
    "elo1": 0.0,
    "alpha": 0.05,
    "beta": 0.05,
    "accept": "not-h0",
    "seed_formula": "1048576 * (100 + gen)"
  },
  "warm_start": true,
  "train_args": ["--value-mix", "0.75", "--epochs", "6", "--lr", "3e-4", "--lr-schedule", "cosine"]
}
```

## `experiments/batch/runs/legacy-scripts/v35-sims.sh` — the two branches being compared

```sh
#!/bin/bash
# roadmap 3.5 + v35: two 5-generation branches from v34-gen60, 64 vs 128 self-play simulations
cd C:/Users/gonza/Documents/Proyectos/toguz
common="WARM_START=1 WINDOW=4 GATE_ELO0=-20 GATE_ELO1=0 GATE_ACCEPT=not-h0 GAMES=18000"
env $common PREFIX=v35a SIMS=64 experiments/az-campaign.sh 61 65 data/nets/kazakh/v34-gen60.safetensors --value-mix 0.75 --epochs 6 --lr 3e-4 --lr-schedule cosine
env $common PREFIX=v35b SIMS=128 experiments/az-campaign.sh 61 65 data/nets/kazakh/v34-gen60.safetensors --value-mix 0.75 --epochs 6 --lr 3e-4 --lr-schedule cosine
```

12 threads: neither branch sets `THREADS` explicitly, so both take
`experiments/az-campaign.sh`'s own default (`THREADS=${THREADS:-12}`),
the same 12 also recorded in `experiments/v35a-campaign-config.json`'s
`selfplay.threads`. 64 vs 128 simulations, both branches seeded from
`v34-gen60`, run 2026-09-27.
