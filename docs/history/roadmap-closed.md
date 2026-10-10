# Roadmap: finished items

**Status 2026-10-10: history.** The full text of every roadmap item that is
done, measured and not adopted, or closed, moved here from `docs/roadmap.md`
so the roadmap lists pending work only. Item numbers are the roadmap's. Each
item keeps a one-line stub in `docs/roadmap.md`; the measurements themselves
are in the dated `experiments/log/` files, indexed from `experiments/ELO.md`.
The text is as it stood on 2026-10-10 with two edits: the pending follow-ups
that sat inside done items were lifted into `docs/roadmap.md` §9, and two
sentences that had gone stale are corrected (marked "2026-10-10").

---

## 1. Measure first

### 1.1 The time-scaling curve of `az` — measured at fixed nodes 2026-09-27

2N vs N: +42.5 [+25.2, +60.0] at 8.6k simulations (≈100 ms), +53.7
[+36.3, +71.4] at 38k (≈400 ms), +28.7 [+10.8, +46.8] at 180k (≈1.6 s),
−13.9 [−53.8, +25.7] at 750k (≈6.4 s, 50 pairs). The last cell is 50
pairs and does **not** establish a plateau; 4.7 re-opens it. The time
anchors under a clock and the champion's re-measured curve are parked (§9).
Record: `experiments/log/2026-09-25-roadmap-1.1-az-node-scaling.md`.

### 1.10 A balanced opening suite for measurement — done 2026-09-28

`data/openings/kazakh-balanced-600.txt` (600 openings with `|value| ≤ 0.10`
by `v34-gen60`) and `tk-arena-cli --openings`: signal-to-noise 3.70 vs 2.33
for random openings. Suite Elo is a different scale and is never chained
(ADR 0019 addendum 2026-09-28). Record:
`experiments/log/2026-09-28-roadmap-1.10-opening-suite.md`.

### 1.11 The every-control panel and a joint rating — done 2026-10-08

`experiments/panel.sh` with `python/plots/joint_rating.py`: the nets rank
the same at `nodes=1000` to `512000`, and `fb311c-gen10` leads `v35c-gen115`
by +187 / +202 / +242 / +238 at 1k / 8k / 64k / 512k. Record:
`experiments/log/2026-10-08-roadmap-1.11-panel.md`; table in
`experiments/ELO.md`. Follow-up: a later champion must join
`PANEL_NETS_LONG` to be rated at 64k/512k; the panel was not re-run on the
post-#58 / post-1.14 binary.

### 1.12 Book and clock portrait of the champion — done 2026-10-07

The `az-gen7` book is harmful for `fb311c-gen10`: −292.9 [−339.3, −253.8]
at `movetime=100`; the champion plays without it (2026-10-10: the champion's own book was built
afterwards, see `docs/roadmap.md` end state item 5). `ab-nnue` is +636 to +684 Elo behind, so
the §9 trigger did not fire. The 5 s rows carry 7 timeouts (RAM) and are not
clean. Record: `experiments/log/2026-10-07-roadmap-1.12-book-and-portrait.md`.

### 1.13 Re-balance the suite for today's champion — done 2026-10-08, not adopted

Re-scored by `fb311c-gen10` at 50,000 nodes, the suite measured Elo/width
2.85 against the old one's 2.73 (+4.4 %, noise). The old suite stays;
revisit (re-run the `generate` of the record and count) if a future
champion sees decided openings (`|v| > 0.9`) in it. Record:
`experiments/log/2026-10-08-roadmap-1.13-suite-rebalance.md`.

### 1.14 MCTS terminal value scale — done 2026-10-07

A real MCTS terminal was valued `margin / 162` while network and tablebase
leaves are in result scale. `terminal=result` won **+22.0 [+7.8, +36.3]**
at `movetime=100` (600 pairs, balanced suite) and is the only path now
(`terminal_value`, `crates/tk-search/src/mcts/node.rs`); plain MCTS/UCT and
`UniformRollout` changed too, unmeasured. Datasets and nets from before
2026-10-07 are on the margin scale and not comparable. Record:
`experiments/log/2026-10-07-mcts-terminal-value-screen.md`; ADR 0016 addendum
2026-10-07.

## 2. Speed of the neural evaluation

### 2.1 In-process inference — done 2026-09-26

`tk-net` runs the network in safe Rust from `.safetensors`: +22.0 at
`movetime=100`, +52.5 at `movetime=1000` over ORT. Records:
`experiments/log/2026-09-26-roadmap-2.1-native-vs-ort-equal-time.md`, ADR 0016
addendum 2026-09-26 (D3). int8 weights were tried later (3.21 below) and not adopted.

## 3. Training

- **3.1 Value mix** — done 2026-09-26, `--value-mix 0.75`
  (`experiments/log/2026-09-25-roadmap-3.1-value-mix.md`).
- **3.2 Record the opening** — measured 2026-09-26, not adopted
  (`experiments/log/2026-09-26-roadmap-3.2-record-opening.md`).
- **3.3 Long campaign (v33)** — done 2026-09-27; plateau after gen 10
  (`experiments/log/2026-09-27-roadmap-3.3-v33-campaign.md`).
- **3.4 Warm start and a four-generation window (v34)** — done 2026-09-27;
  `v34-gen60` +76.5 [+63.4, +89.8] over `v33-gen30`
  (`experiments/log/2026-09-27-roadmap-3.4-v34-warm-start-campaign.md`).
- **3.10 Tablebases in self-play** — closed 2026-10-05 without being built:
  0.14 % of champion self-play positions are non-terminal with `s ≤ 7`
  (`experiments/log/2026-10-05-roadmap-3.10-tablebase-reach.md`).
- **3.8 Move-consequence input features** — done 2026-10-06: the 407-wide
  `az` input (`docs/az-encoding.md`) beat the 237-wide one by +167.3
  [+145.9, +190.0] at `nodes=1000` (600 pairs). `python/az` trains 407 only;
  `tk-net`'s 237 inference stays while 237 nets are in use (deferred
  deletion)
  (`experiments/log/2026-10-06-roadmap-3.8-move-features.md`).
- **3.14 Margin loss** — done 2026-10-06: scale 12, Huber, `w_margin` 0.2,
  +18.3 [+5.7, +30.9] over the v35b loss; now the only loss
  (`experiments/log/2026-10-06-roadmap-3.14-margin-loss.md`).
- **3.15 Phase balance** — not adopted 2026-10-06: `--late-keep 0.5` ties,
  +0.6 [−16.3, +17.4]; switch deleted
  (`experiments/log/2026-10-06-roadmap-3.15-3.18-screens.md`).
- **3.18 Mask illegal pits in the policy loss** — done 2026-10-06, always on
  (same log).
- **3.11 Continuous training without a filtering gate** — not adopted
  2026-10-06: −31.6 [−49.5, −14.0] against the control at equal
  generations, tie at equal machine time. The control's last net,
  `fb311c-gen10`, became the champion; `WINDOW=auto` and `TRAIN_FROM` deleted
  (`experiments/log/2026-10-06-roadmap-3.11-campaign-preset.md`,
  `experiments/log/2026-10-06-champion-fb311c-gen10.md`).
- **3.19 Continue the champion's campaign** — done 2026-10-09: gens 11-20
  all accepted, gate Elo plateau; `fb311c-gen20` crowned, +52.8 [+35.9,
  +70.0] over `fb311c-gen10` at `movetime=100`
  (`experiments/log/2026-10-09-champion-fb311c-gen20.md`).
- **3.16 Replay ratio** — not adopted 2026-10-06, measured inside 3.11's
  treatment campaign; `--samples-per-new-row` deleted (ADR 0016 addendum
  2026-10-06).

### 3.5 Self-play simulations and campaign v35 — done 2026-09-28

128 self-play simulations beat 64; `v35b-gen75` was **+104.4 [+85.4,
+124.0] over `v34-gen60`** at `movetime=100` (600 pairs, balanced suite).
Playout-cap randomisation: not pursued (cut 2026-09-28); 3.20 in `docs/roadmap.md` is the same idea, raised again on 2026-10-09. Record:
`experiments/log/2026-09-28-roadmap-3.5-v35-and-size-screen.md`.

### 3.7 Weight averaging — done 2026-09-27

EMA of the weights (`--ema-decay`, default 0.9995), always on: +14.5
[+3.6, +25.4] over the raw weights at `nodes=1000` (600 pairs). Decay not
swept. Record: `experiments/log/2026-09-27-roadmap-3.7-ema.md`.

### 3.6 A network per budget — measured 2026-10-09, not adopted for the v1

`fb36-res3` (256 + 3 residual blocks, from scratch on fb311c gens 15-20)
against `fb311c-gen20`: **+98.4** at `nodes=1000`, **−19.4 [−36.9, −2.0]** at
`movetime=100`, **+8.7 [−14.6, +32.0]** at `movetime=1000`. Stronger per
node, too slow per node to win at 1 s; the gap grows with time. The v1 ships
one network; `fb36-res3` is kept as the long-control candidate, and the
paper's strength-versus-time curve settles the crossover. Record:
`experiments/log/2026-10-09-roadmap-3.6-res3.md`.

### From the 2026-10-05 network review (3.14-3.18)

`docs/reviews/2026-10-05-network-and-training-review.md` ranks ten
findings on `v35b-gen75`, its input and its training recipe, numbered 1-10
below. They land here as follows:

- **3.14:** finding 1 (closed 2026-10-06, see the list above).
- **3.8:** findings 2-4 (dead inputs, count representation, scaling;
  closed 2026-10-06, see the list above). The 407-wide input carries them, so
  they cost no second format break.
- **3.15 and 3.16:** findings 5 and 6 (both closed 2026-10-06, see the list
  above).
- **3.17 and 3.18:** findings 7 and 8 (3.18 closed 2026-10-06, see the list
  above; 3.17 parked in §9).
- **§6:** finding 10.
- **No action:** finding 9 (residual collinearity, harmless under weight
  decay once 2-4 are fixed).

### 3.21 Integer inference of the `az` network — measured 2026-10-09, not adopted

int8 trunk weights (first layer kept f32; all-int8 agreed on the top move
only 94.8 %) with i16 activations: 97.0 % top-1 agreement with f32, value
MAE 0.008, but **not faster** (`net_evaluate` 2.85 vs 2.68 µs at batch 1,
same at batch 3-5: the f32 net already exploits the sparse input and costs
~2.5 µs) and **−7.2 [−22.6, +8.1]** against f32 at `movetime=100` (600
pairs, `fb311c-gen10`, machine alone;
`experiments/results/2026-10-09-3.21-int8-vs-f32-movetime100.json`,
`experiments/batch/runs/post-319/`). Code deleted (branch `feat-3.21-int8`
not merged).

### 3.9 (parked 2026-09-28, moved to roadmap §9) Lockstep self-play on the GPU

Body as it stood when the item was still listed in §3 (tagged "P1, M-L, own
plan, conditional on 3.6's screening"). 2026-10-10: 3.6 was measured on
407-wide data (`experiments/log/2026-10-09-roadmap-3.6-res3.md`): `fb36-res3`
is stronger per node but not at play time, so the condition did not fire and
the item stays parked (roadmap §9).

- **What.** K games (1,000-4,000) advance one simulation step together;
  their leaves go to the GPU as one batch in a fixed game order, so the
  games stay deterministic (GPU kernel determinism pinned and checked).
  Play-time inference stays on the CPU (`tk-net`). Needs a plan in
  `docs/plans/` choosing the bridge (a Rust CUDA/Torch binding, or Rust
  search driving a Python inference server over shared memory); a heavy
  new dependency is **asked** before adding.
- **Why, and the Amdahl ceiling.** Self-play spends ~3.5 leaves per
  `evaluate_batch` call (roadmap 2.1, `benches/RESULTS.md`); of the
  self-play wall clock, 52 % is CPU inference and 48 % is search, with
  12 self-play threads on 8 cores / 16 hardware threads (4 spare, not
  measured as saturated)
  (`experiments/log/2026-09-27-model-review-evidence.md`, excerpting
  `experiments/log/v35-sims.log`; reference machine, `experiments/ELO.md`).
  The Amdahl bound below assumes that 12-thread figure and ignores
  whatever ≤ SMT-sized gain the spare hardware threads could still add,
  which would only loosen the ceiling, not tighten it. Even
  with inference cost driven to zero, Amdahl caps the speedup at
  1 / (1 − 0.52) ≈ **2.1× with today's network** — not the ">10×" first
  estimated in the model review. Its real value is different: it makes a
  bigger network affordable in self-play, since a bigger network's
  inference share would otherwise dominate self-play time and pay its
  cost twice (once at play time, once generating data). Full argument:
  model review §2 (verdict revised to match this ceiling).
- **Order.** Not scheduled on its own: it is worth building only if 3.6's
  fixed-node size screen (237-wide input, v34/v35 data; 3.8 is closed and
  407 is now the input) shows a larger network winning. If no size wins,
  this item stays parked.
- **Done when.** Positions/hour before and after at 64 simulations;
  datasets at fixed seeds reproducible run to run; one v-campaign
  generation produced by it.

## 4. Long time controls

### 4.7 PUCT exploration that grows with visits — done 2026-10-07

`c(N) = c_init + log((1 + N + c_base) / c_base)` with `c_base = 2000` is the
`az` default (adopted 2026-09-28). Champion vs itself, balanced suite, fixed N:
**+41.9 [+7.0, +77.6]** at `nodes=64000` (150 pairs); confirmed with
`fb311c-gen10` against the constant coefficient, +68.0 [+32.7, +104.8] at
180k and +59.6 [+18.4, +102.6] at 750k. Records:
`experiments/log/2026-09-28-roadmap-4.7-puct-growth.md`,
`experiments/log/2026-10-07-roadmap-4.7-confirmation.md`.

### 4.1 Reuse the tree between moves — done 2026-09-27

Always on for `az` and `tk-engine` (not self-play): +15.9 [+6.1, +25.8] at
`nodes=8600` (600 pairs). ADR 0016 addendum 2026-09-27; record
`experiments/log/2026-09-27-roadmap-4.1-tree-reuse.md`. The two follow-ups it left
open are now parked in `docs/roadmap.md` §9.

### 4.2 Smaller node and memory cap — done 2026-09-27

`Node` 232 → 72 bytes, 1 GiB cap per search (ADR 0016 addendum
2026-09-26).

### 4.3 Threads for a single game - done 2026-10-08

`az:...,threads=N` / TKP `Threads=N`, root-parallel over the sequential-halving
candidates (plan `docs/plans/single-game-threads.md`). Fixed-node sanity
**exact** (`threads=8` and `threads=1` write identical TKN). `threads=8` vs
`threads=1`, champion with tablebases, balanced suite, fixed N: **+120.1
[+89.4, +152.6]** at `movetime=100` (200 pairs) and **+65.0 [+23.8, +108.1]**
at `movetime=1000` (100 pairs, 81 of them reconstructed after a power cut).
Bench: about 2x at 8 threads, flat past 8 (the root has at most 9 live
candidates). At 1000 ms `threads=8` lost 2 games on time (deadline overshoot,
fixed in 4.8). The 1 GiB tree cap binds at about 4.5 s per move with 8
threads (4.8). Threads became the engine's default with 4.8. ADR 0016
addendum 2026-10-08; record `experiments/log/2026-10-08-roadmap-4.3-threads.md`.

### 4.8 Tree memory and a hardware-adaptive engine - done 2026-10-09

The 1 GiB tree cap bound at about 4.5 s per move with 8 threads (about 14 s
with 1); past it the search kept counting simulations but stopped expanding.
Now: children are compact 12-byte edges and a node exists only once visited
(about 180 bytes per simulation instead of 650), storage is chunked (growth
never copies the tree under a deadline), a halving-eliminated candidate's
subtree is freed under memory pressure, the byte cap is configurable
(`TreeMB` TKP option, `az` `tree_mb=`), and `tk-engine` resolves `Threads`
(`min(cores, 8)`) and `TreeMB` (half the free RAM) automatically. The
threaded deadline overshoot is fixed. No Elo measurement (Gonza,
2026-10-08): it is better by construction; the search plays identically at
fixed nodes (tests) and costs 2-5 % per simulation below the cap. Records:
ADR 0016 addendum 2026-10-09, `benches/RESULTS.md` ("Roadmap 4.8"),
`docs/architecture.md`. **Later, not now:** beyond about 8-9 threads, more
cores need parallelism inside a candidate (virtual loss, or bigger batches
for a GPU), §9.

### 4.5 Time manager default — done 2026-10-09, kept as is

The default stays `clock_budget_trivial` (`remaining/20 + inc/2`, 30 ms
margin): it front-loads and then converges to spending the increment with
10 increments in hand, so it cannot flag, and it lost no game on time in
2,200 (`docs/plans/time-management.md` §1-2). The one alternative tried
(stop early when decided) lost −11.4. No sweep (Gonza, 2026-10-08); the v1
book (end state, item 5) saves the opening's clock on top.

---

## Old numbering

Other 2026-09-27 moves, and where they went:

| Old (until 2026-09-27) | Item | Now |
| --- | --- | --- |
| §7 | Q5, repetition/draw rule | §5 (Gonza decided; §10 step 5) |
| §7 | Distance in the tablebases | §5 |
| §7 | Discounted value target | 3.13 (as an auxiliary target) |
| §2 (2.2/2.3) | Vectorised NNUE / `ab-nnue` vs `az` | §9 |

Old numbers cited in ADRs, plans and code comments (the pre-2026-09-20
roadmap), and where they went:

| Old | Item | Now |
| --- | --- | --- |
| 1.1 | Threads for `search_gumbel` | 4.3 |
| 1.2 | Batched inference | done; record in `ELO.md` and `benches/RESULTS.md` |
| 1.3 | Gumbel constants | done; nothing changed |
| 1.4 | Bigger network and training at scale | 3.6 (and 3.1-3.13) |
| 1.5 | Pondering | 4.4 |
| 1.6 | Time management default | 4.5 |
| 1.7 | Clock into search / explicit budget | done |
| 1.8 | Cross-game evaluation queue | §9, parked |
| 1.9 | Per-move evaluations, adjudication | §9, parked |
| 2.1 | TKP seed | done |
| 2.2 | Long time controls | 4.6, parked in §9 |
| 2.3 | YAML reproducibility | §6 |
| 2.4 | Tablebase hit-rate | §6 |
| 3 | Waiting on Gonza | §7 |
| 4.1 / 4.2 | English migration / delete what lost | 8.1 / 8.2 |
| 5 | Out of scope | §9 |
