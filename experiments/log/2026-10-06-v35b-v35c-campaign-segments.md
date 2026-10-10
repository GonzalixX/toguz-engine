# 2026-09-28 / 2026-10-06 — Campaign segments v35b 76-95 and v35c 96-115 (an early 3.11-style run)

Recorded on 2026-10-06 by the coordinator session that ran them on
2026-09-28; the campaigns finished that day but were not written up
before the session ended.

## What ran

- **v35b, generations 76-95** (`experiments/batch/runs/legacy-scripts/v35b-continue2.sh`): v35b's
  recipe (128 self-play simulations, warm start, window 4, gate
  `elo0 = −20, elo1 = 0` accept unless H0, 600 pairs) plus EMA (3.7) and
  the balanced-suite gate (1.10), from `v35b-gen75`. All 20 generations
  accepted. Rows 76-95 of `experiments/v35b-campaign-kazakh.csv` were
  lost from the CSV when the main checkout was updated and were rebuilt
  on 2026-10-06 from the gate JSONs
  (`experiments/results/2026-09-28_fase7-D-gen*-vs-campeona.json`) and
  each net's `.train.json`; the `segundos` column is `n/d` for them.
- **v35c, generations 96-115** (`experiments/batch/runs/legacy-scripts/v35c-311.sh`): the same
  recipe with a **catastrophe-only gate** (`GATE_PAIRS=200
  GATE_MIN_PAIRS=50 GATE_ELO0=-50 GATE_ELO1=-10`, accept unless H0) and a
  window growing to **8** generations, from `v35b-gen95`. All 20
  accepted; ≈ 26-29 min per generation, machine shared with code work
  (fixed simulations: immune). This predates 3.11's `WINDOW=auto` /
  `TRAIN_FROM=latest` code (2026-10-05): it is the fixed-window,
  champion-seeded variant only. Rows: `experiments/v35c-campaign-kazakh.csv`.

## Screening (`nodes=1000`, balanced suite, 600 pairs, fixed N, no tablebases)

| A | B | Pentanomial | Elo [95 % CI] | Machine |
| --- | --- | --- | --- | --- |
| `v35b-gen95` | `v35b-gen75` | 110 30 284 39 137 | +18.3 [−0.2, +36.8] | shared (2026-09-28) |
| `v35c-gen115` | `v35b-gen95` | 97 19 304 26 154 | +35.2 [+16.9, +53.6] | idle (2026-10-06) |
| `v35c-gen115` | `v35b-gen75` | 86 18 283 33 180 | **+59.3 [+40.6, +78.4]** | idle (2026-10-06) |

JSONs: `experiments/results/2026-09-28-v35b-gen95-vs-v35b-gen75-n1000-suite.json`,
`experiments/results/2026-10-06-v35c-gen115-vs-v35b-gen{95,75}-n1000-suite.json`.

## Reading

- v35b's last 20 generations bought little (+18, CI touching zero); the
  same number of generations with an 8-generation window and the cheap
  gate bought +35 more. Window and gate changed at once, so this does
  not separate them; 3.11's planned campaign does.
- **`v35c-gen115` is a champion candidate**: +59 over `v35b-gen75` at
  fixed nodes. Screening only; it is not crowned until the decision at
  `movetime=100` on the suite with tablebases (added to the final batch).
