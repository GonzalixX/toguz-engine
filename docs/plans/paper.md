# Plan: a paper on the engine and its training process

**Status 2026-10-10: live.** The v1 is reached (`docs/roadmap.md` header), so the collection below can start. Items 5 and 6 already have a first pass in `experiments/paper/` (`selfplay-stats.md`, `compute.md`).

Gonza, 2026-10-09: write up the model and the process for a serious
peer-reviewed venue, and keep every piece of data that needs. This plan
says what the paper would claim, what evidence already exists, what is
missing, and how the missing data is collected without slowing the v1
(roadmap, end state).

## Candidate venues

IEEE Transactions on Games; ICGA Journal; Entertainment Computing; a
Computers and Games / Advances in Computer Games conference paper. An arXiv
preprint first. Choice deferred until the v1 numbers exist.

## Candidate contributions

1. **The strongest documented engine for Toguz Korgool**, with a verified
   rules core (perft, ADR 0007) and an open implementation.
2. **A small-network AlphaZero recipe for a mancala game on a CPU budget**:
   a ~130k-parameter MLP on a 407-wide hand-crafted input (move-outcome
   features), Gumbel MCTS at 128 simulations, margin auxiliary loss, EMA,
   result-valued terminals, tablebases; against the only published Togyz
   AlphaZero (a 41M-parameter 30-block ResNet, `docs/external-contenders.md`).
3. **Measured ablations with confidence intervals** (pairs, pentanomial,
   fixed N, ADR 0019): each design choice's Elo.
4. **Measurement methodology for a game with strongly unbalanced openings**:
   78 % of random 6-10-ply openings are judged > 0.4 by the engine; a
   balanced suite raises signal-to-noise 1.59× (1.10, 1.13).

## Evidence that already exists (records in `experiments/log/`)

| Claim | Figure | Record |
| --- | --- | --- |
| 407-wide input vs 237 | +167.3 (`nodes=1000`), +182.8 (`movetime=100`) | 2026-10-06 roadmap 3.8 |
| Margin loss | +18.3 | 2026-10-06 roadmap 3.14 |
| EMA | +14.5 [+3.6, +25.4] | roadmap 3.7 |
| Result-valued MCTS terminals | +22.0 [+7.8, +36.3] | 2026-10-07 terminal value |
| PUCT `c_base = 2000` | +68.0 (180k), +59.6 (750k) | 2026-10-07 roadmap 4.7 |
| Tree reuse between moves | +15.9 [+6.1, +25.8] | 2026-09-27 roadmap 4.1 |
| 8 threads in one game | +120.1 (100 ms), +65.0 (1000 ms) | 2026-10-08 roadmap 4.3 |
| Old opening book | −292.9 | 2026-10-07 roadmap 1.12 |
| Versus classical engines | `ab-classic` +627.6, `ab-nnue` +699.6 (100 ms) | 2026-10-07 roadmap 1.12 |
| Joint rating of 8 nets at 1k-512k nodes | same ranking at every budget | 2026-10-08 roadmap 1.11 |
| Negative results | 3.11 campaign preset −31.6; 3.15; 1.13 | §3 Closed, 1.13 |
| Champion lineage | v34 → v35b → v35c → fb311c (+197.9) → 3.19 | champion logs |

Every net of every campaign is kept in `data/nets/kazakh/` (`.safetensors`,
`.pt`, `.train.json` with the training curves), every gate and decision
JSON in `experiments/results/`, every campaign's per-generation CSV and
config in `experiments/`.

## Data kept for the paper (from 2026-10-09)

- **Every self-play dataset.** `az-campaign.sh` deletes datasets that leave
  its four-generation window; `experiments/archive-datasets.sh` keeps a hard
  link of each in `data/archive/datasets/` (no extra space while both
  exist; ~3.5 GB per 407-wide generation). Datasets deleted before that
  date (most of v33-v35 and fb311c gens 1-9) are gone; the nets that made
  them are kept, so they can be regenerated deterministically if needed.
- **Hardware and compute.** Per-generation seconds are in the campaign CSVs;
  the batch `machine.json`/`monitor.csv` files record CPU, RAM and GPU use.

## What is missing (collected after the v1, not before)

1. **External validation.**
   - Head-to-head against the published Togyz AlphaZero
     (`zhus-dika/togyz-qumalaq-agent`), wrapped as a `tkp:` engine; a few
     hundred pairs at equal time. The strongest single result a reviewer
     can check.
   - Rated games against humans on PlayStrategy (bot `Priapo`, ADR 0020):
     a rating with a game count, not an Elo claim.
2. **Strength versus time**: a few points (e.g. 100 ms to 10 s per move) of
   the v1 engine against a fixed anchor (roadmap 1.1, parked for the v1,
   needed for the paper).
3. **Training curve**: Elo versus generation and versus compute for the
   champion lineage, from a fixed-N gauntlet of selected generations
   against one anchor at fixed nodes (the gate figures are SPRT
   bookkeeping, not publishable). Fixed nodes: shares the machine.
4. **One ablation table under one protocol**: today's figures mix random
   openings and the suite, nodes and clocks. Either present them with
   their protocols, or re-run the key ones with the final net at
   `nodes=1000` on the suite (fixed nodes: shares the machine).
5. **Game statistics**: game length, draw rate, first-player advantage,
   tuzdik frequency, from the archived datasets.
6. **Total compute** for the whole project (CPU-hours, GPU-hours),
   reconstructed from the CSVs and run logs.
7. **Reproducibility package**: a tagged commit, the configs and seeds, the
   final nets, and the final training window (Zenodo-sized).

## Order

After the v1 end state (roadmap header): items 3, 4, 5 and 6 at fixed
nodes or offline (can share the machine); items 1 and 2 under a clock
(machine alone). Then the draft.
