# Roadmap: the strongest engine at every time control

Pending work only. Anything finished is removed from this file; its record
lives in the ADRs, `experiments/ELO.md` and git history.

**Re-ordered on 2026-09-27 from the model review,
`docs/reviews/2026-09-27-model-review.md`**, which holds the argument for
the new items and the new order; the 2026-09-20 engine review
(`docs/reviews/2026-09-20-engine-review.md`) holds the argument for the
items that predate it. Item numbers are stable: new items take new
numbers inside their section, nothing was renumbered.

**The goal, stated by Gonza on 2026-09-20: the strongest engine for this
game at *every* time control — short, medium, long, and unlimited.** Not
the strongest at `movetime=100`, which is where almost every rung of
`experiments/ELO.md` happens to have been measured.

**Where we are (2026-10-09).** Champion `fb311c-gen10` (407-wide input,
margin loss, policy mask, result-valued terminals, `c_base = 2000`), no
book, kazakh tablebases; +197.9 over the previous champion and ahead of
every earlier net at every budget of the 1.11 panel. Closed recently: the
407-wide input (3.8), the margin loss (3.14), the result-scale MCTS terminal
(1.14), the every-control panel (1.11), the book and clock portrait (1.12),
the suite re-balance (1.13, not adopted); the final measurement batch is
closed. Threads inside a game are measured (+120.1 at 100 ms,
+65.0 at 1000 ms with 8 threads, 4.3) and the arena survives power cuts
(PR #65). In flight: 4.8 (tree memory, adaptive engine) and 3.19 (the
champion's campaign, gens 11-20).

**Where we are going: the end state.** The project's v1 is done when all
of this holds, and the roadmap then keeps only parked items:

1. **The engine ships one configuration that adapts to the machine**
   (Gonza, 2026-10-08): `tk-engine` with no options set uses the cores and
   RAM it finds (threads and tree memory automatic, 4.8), never overshoots
   a deadline, and keeps searching usefully at any time per move (no tree
   cap stalling long controls). A modest machine gets the best play that
   fits; a big one is used fully. Measurement fixes resources explicitly.
2. **The strongest network the current recipe produces**: the 3.19
   campaign runs until its gates stop accepting, and its last net is
   decided against `fb311c-gen10` (one match). If it wins, it is the
   champion.
3. **The right network for the budget** (3.6, reduced): the larger
   residual net trained on 407-wide data is decided once at a long control;
   if it wins there, `tk-engine` picks it for long budgets and the small net
   for short ones.
4. **A sensible clock default**: done, the current one is kept (4.5).
5. **An opening book built by the final champion itself** (`tk-tools book
   build`, ADR 0018 addendum 2026-10-09: one deep search per position,
   expanded by reach probability, every core): **a 4-hour build
   (`--hours 4`, Gonza 2026-10-09), all the machine, nothing else running**.
   It replaces a short search with a much deeper one of the same engine. The old `az-gen7` book lost
   -292.9 because it imported a far weaker net's choices (1.12). Built last,
   since a book belongs to the net that made it.
6. **Deployed**: the PlayStrategy bot runs that engine; README, CLAUDE.md,
   `docs/architecture.md` and `experiments/ELO.md` describe it.

**After v1: the paper** (Gonza, 2026-10-09): `docs/plans/paper.md` lists
the evidence already on record, the data kept for it (every self-play
dataset from 2026-10-09, `experiments/archive-datasets.sh`) and what is
still missing (external validation, strength versus time, a training curve).

Beyond v1, more strength needs a new recipe, not more of the same: the
parked items in §9 (3.17 WDL head, 3.12 reanalyse, 3.13 auxiliary heads,
parallelism inside a candidate for many-core or GPU machines). They resume
only if Gonza asks or the campaign plateaus well below expectations.

**Ordering principle.** Elo per unit of *agentic* effort, at every
control, with machine time treated as cheap and the coordinator's
attention as the scarce resource. Long unattended runs beat many short
interactive measurements. Measurement rules are ADR 0019 and its
2026-09-20 addenda: search quality at fixed nodes, speed on the bench,
strength under a clock, and only fixed-N figures enter `ELO.md`.

**Priority:** **P0** = do now, it changes how everything after it is
measured or trained; **P1** = the main Elo bets; **P2** = long controls
and follow-ups; **P3** = opportunistic. **Effort:** **S** = one session,
**M** = several, **L** = warrants its own plan and closing criteria.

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
at `movetime=100`; the champion plays without it (a new book would have to
be built with it, not scheduled). `ab-nnue` is +636 to +684 Elo behind, so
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

---

## 2. Speed of the neural evaluation

### 2.1 In-process inference — done 2026-09-26

`tk-net` runs the network in safe Rust from `.safetensors`: +22.0 at
`movetime=100`, +52.5 at `movetime=1000` over ORT. Records:
`experiments/log/2026-09-26-roadmap-2.1-native-vs-ort-equal-time.md`, ADR 0016
addendum 2026-09-26 (D3). `i16`/`i8` weights only if 3.6 makes the forward
pass the bottleneck at play time.

### 2.2 Vectorised NNUE and 2.3 `ab-nnue` vs `az` — parked 2026-09-27

Moved to §9. Revival trigger: `ab-nnue` within ~30 Elo of `az` at
`movetime=20`. **Not fired** by 1.12 (2026-10-07): `az` +636.4 at 100 ms,
+683.5 at 20 ms. Design stays decided on record (ADR 0015 addendum
2026-09-20).

---

## 3. Training

Plan and sub-item detail for 3.1-3.6: `docs/plans/training-campaign.md`.

### Closed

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
- **3.16 Replay ratio** — not adopted 2026-10-06, measured inside 3.11's
  treatment campaign; `--samples-per-new-row` deleted (ADR 0016 addendum
  2026-10-06).

### 3.5 Self-play simulations and campaign v35 — done 2026-09-28

128 self-play simulations beat 64; `v35b-gen75` was **+104.4 [+85.4,
+124.0] over `v34-gen60`** at `movetime=100` (600 pairs, balanced suite).
Playout-cap randomisation: not pursued (cut 2026-09-28, §9). Record:
`experiments/log/2026-09-28-roadmap-3.5-v35-and-size-screen.md`.

### 3.7 Weight averaging — done 2026-09-27

EMA of the weights (`--ema-decay`, default 0.9995), always on: +14.5
[+3.6, +25.4] over the raw weights at `nodes=1000` (600 pairs). Decay not
swept. Record: `experiments/log/2026-09-27-roadmap-3.7-ema.md`.

### 3.9 Lockstep self-play on the GPU (P1, M-L, own plan, conditional on 3.6's screening)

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
  407 is now the input, §3 Closed) shows a larger network winning. If
  no size wins, this item stays parked.
- **Done when.** Positions/hour before and after at 64 simulations;
  datasets at fixed seeds reproducible run to run; one v-campaign
  generation produced by it.

### 3.6 A network per budget (P1, M-L), reduced 2026-10-08

- **What.** Train the residual (256 + 3 blocks, branch `roadmap-3.6-residual`)
  or larger net on 407-wide data, one decision at a long control against the
  champion, then `tk-engine` picks the network by the budget it is given
  (engine and time manager stay separate). Absorbs pre-2026-09-20 item 1.4.
- **Why.** Training and test-time compute trade at a stable rate (Jones
  2021). Screen, 2026-09-28 (237-wide, same data): residual +43.7 and 512x512
  +37.8 over 256x256 at `nodes=1000`; at `movetime=100` -10.4 and -26.7
  (about 2.4x slower per node). `movetime=1600`, 2026-10-06 (300 pairs):
  residual **+8.7 [-16.5, +33.9]**, a tie. The gap narrows and turns positive
  with time. Records:
  `experiments/log/2026-09-28-roadmap-3.5-v35-and-size-screen.md`,
  `experiments/log/2026-10-07-roadmap-3.6-movetime1600.md`. Model review
  section 3.
- **Done when.** The 407-wide residual net is decided at one long control
  and, if it wins, `tk-engine` picks by budget. The full size sweep and the
  panel rating of every size are dropped.

---

### From the 2026-10-05 network review (3.14-3.18)

`docs/reviews/2026-10-05-network-and-training-review.md` ranks ten
findings on `v35b-gen75`, its input and its training recipe, numbered 1-10
below. They land here as follows:

- **3.14:** finding 1 (closed 2026-10-06, see §3 Closed).
- **3.8:** findings 2-4 (dead inputs, count representation, scaling;
  closed 2026-10-06, see §3 Closed). The 407-wide input carries them, so
  they cost no second format break.
- **3.15 and 3.16:** findings 5 and 6 (both closed 2026-10-06, see §3
  Closed).
- **3.17 and 3.18:** findings 7 and 8 (3.18 closed 2026-10-06, see §3
  Closed; 3.17 parked in §9).
- **§6:** finding 10.
- **No action:** finding 9 (residual collinearity, harmless under weight
  decay once 2-4 are fixed).

### 3.19 Continue the champion's campaign (P0, S; launched 2026-10-08)

- **What.** `fb311c` gens 11-20 from `fb311c-gen10` with the unchanged
  recipe (window 4, warm start, 18,000 games at 128 simulations, the
  asymmetric `[-20, 0]` gate), now with 1.14's result-valued terminals and
  4.7's `c_base = 2000` in the search. `experiments/fb311c-continue.sh`
  runs gen 11 alone as the pilot (after the batch's last clock step),
  then 12-20 (~30 min per generation, machine alone; fixed simulations).
- **Why.** The campaign stopped at 10 generations by plan, not by a
  plateau: every gate accepted, validation loss still falling (1.2626 at
  gen 10), per-generation gate Elo +40, +65, +22, +7, +55, +19, +32, +23,
  +20, +3 (SPRT bookkeeping, not publishable). It is the cheapest strength
  left on the table. Only `selfplay-fb311c-gen10.tksp` survives on disk, so
  gen 11 trains on a two-generation window that grows back to four by gen
  13; the window mixes gen-10 data (margin-valued terminals) with
  result-valued data until gen 14.
- **Done when.** The last accepted net is decided against `fb311c-gen10` at
  `movetime=100` (balanced suite, both with tablebases, 600 pairs, fixed
  N, machine alone), as every champion decision; crowned if it wins.

### 3.20 Randomised search budget in self-play (P2, S-M)

KataGo's playout cap randomization: most self-play moves get a cheap search
that trains only value and margin; a minority get the full search and also
train policy. More games per machine hour, and self-play is the loop's
bottleneck. Can come out worse, so one decision: a campaign with it against
the control at equal machine time (Elo per self-play hour). Source: Wu 2019,
arXiv 1902.10565. After 3.19.

### 3.21 Integer inference of the `az` network (P2, S-M)

int8 (or f16) weights and activations for the 407 -> 256 -> 256 MLP on the
CPU, as the NNUE path already quantises. Faster per node at every control.
Changes outputs slightly, so it needs a fixed-node check that strength does
not drop, then it is a speed gain cashed as Elo under a clock. After 3.19.

### 3.22 More training per generation (P3, S)

In all ten `fb311c` generations the best epoch was the last of 6
(`experiments/fb311c-campaign-kazakh.csv`): training may stop early. Try
more epochs (or a higher peak lr) on one generation's window, offline on
the GPU; one fixed-node screen against the same generation trained as
today.

### Architecture note (2026-10-09): why not a transformer now

No published comparison of MLP, 1-D CNN and transformer exists for any
mancala game; the only published Togyz AlphaZero is a 41M-parameter
30-block CNN. The 407-wide input already hands the network the non-local
sowing structure (landing pit, captures, tuzdik per move) that attention
would otherwise learn, and at about 12 us per CPU evaluation at batch 1-5
an attention layer over 20 tokens likely costs more per node. Transformer
gains in chess (Lc0 BT nets, Chessformer, arXiv 2409.12272) come at 64
tokens, 10^8 parameters and GPUs. What decides here is strength per
microsecond of inference, hence 3.6, 3.20 and 3.21 first. A transformer stays a possible screening candidate, offline, only
if those stall.

---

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
`experiments/log/2026-09-27-roadmap-4.1-tree-reuse.md`. Still open (P2): the
effective visits per move at two controls (`tree_reuse_visits` example,
clock-bound, machine alone), and whether self-play should reuse too (it
changes the training targets; measure as a campaign variant).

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
threads (4.8). Threads become the engine's default after 4.8. ADR 0016
addendum 2026-10-08; record `experiments/log/2026-10-08-roadmap-4.3-threads.md`.

### 4.8 Tree memory and a hardware-adaptive engine (P0, M)

- **Finding.** The 1 GiB tree cap (`NODE_CAPACITY_CAP`, 14.9 M nodes of 72
  bytes) binds at about 4.5 s per move with 8 threads (about 14 s with 1).
  Past it the search keeps counting simulations but stops expanding
  (`CappedMean`): about 85-90 % of them add little.
- **Work.**
  - Children allocated lazily: compact edges, a node only when visited.
  - Free a candidate's sub-arena when sequential halving eliminates it.
  - Tree memory configurable (`TreeMB` TKP option, `az` `tree_mb=`), with an
    automatic default from the machine's RAM in `tk-engine`.
  - Threads automatic by default in `tk-engine`, capped where the
    root-parallel search stops scaling.
  - The threaded deadline overshoot fixed.
- **No Elo measurement (Gonza, 2026-10-08):** it is better by construction.
  **Done when** tests prove the search plays identically at fixed nodes with
  less memory and the engine never overshoots a deadline. Measurement
  contexts (arena, gate, batch) keep resources explicit.
- **Later, not now.** Beyond about 8-9 threads, more cores need parallelism
  inside a candidate (virtual loss, or bigger batches for a GPU).

### 4.4 Pondering (P3, S-M, optional, no measurement)

`ponder`/`ponderhit` in TKP and `tk-engine`; ADR 0013 addendum.

### 4.5 Time manager default — done 2026-10-09, kept as is

The default stays `clock_budget_trivial` (`remaining/20 + inc/2`, 30 ms
margin): it front-loads and then converges to spending the increment with
10 increments in hand, so it cannot flag, and it lost no game on time in
2,200 (`docs/plans/time-management.md` §1-2). The one alternative tried
(stop early when decided) lost −11.4. No sweep (Gonza, 2026-10-08); the v1
book (end state, item 5) saves the opening's clock on top.

---

## 5. Decided, pending implementation

Q5 (repetition draw) closed 2026-09-28 in ADR 0023 (its in-tree parity bug
fixed 2026-10-06, ADR 0023 addendum); distance in the
tablebases was cut the same day (§9).

- **Round-sizing mechanism, optional (P3, S).** Count completed halving
  rounds before and after `d6d24cf` at 100 and 1600 ms with
  `gumbel_round_waste.rs`; if the tail adds about the same number of
  rounds at both, the constant-per-round model stands.

---

## 6. Measurement credibility and data hygiene (P3)

- **YAML reproducibility (M).** New subcommand and dependency, ask
  first. Every experiment is already a literal command line; demoted.
- **Tablebase probe hit-rate (S).** Counters in `AgentReport`. The
  2026-10-05 reach count (3.10's closing) already bounds it: 0.14 % of
  self-play positions.


---

## 7. Waiting on Gonza

- **Master Pro.** Manual protocol ready in
  `experiments/results/manual/master-pro-protocolo.md`; needs an Android
  device.
- **PlayStrategy.** Running the bot passively so opponents challenge it.
- **3.9's bridge dependency**, when its plan is written.

---

## 8. Repository health (P3)

### 8.1 Finish the English migration

`experiments/log/*.md`, `experiments/results/`, dangling citations in
Rust and Python comments, and what the binaries print. `git mv` and
translation in one commit; never two language copies.

### 8.2 Delete what was measured and not adopted

- **`ClockManager::Adaptive`** — entangled with 4.5.
- **`EarlyStopHeuristic`** — run as a throughput experiment (test-bench
  wall-clock saved at `movetime=`), then delete or adopt.

---

## 9. Parked or out of scope

Kept so nothing is silently forgotten; none of it is scheduled:

**Cut on 2026-09-28 to close the project sooner** (Gonza asked to
finish faster; the coordinator chose by Elo per effort). Parked with
their reasons, not deleted from memory:

- **3.9 lockstep GPU self-play** (M-L): larger networks lose at
  `movetime=100` (3.6 screen); self-play throughput is not the bottleneck
  at the current size.
- **3.12 reanalyse, 3.13 auxiliary heads** (P2): no measured motive yet (see the 2026-10-08 list below).
- **4.4 pondering** (P3): only pays against a human or a clocked
  opponent over TKP; no such opponent is scheduled.
- **Distance in the tablebases** (§5, L, `.tbz` break authorised):
  proofs at tablebase leaves buy conversion speed, not results; the
  repetition rule (ADR 0023) already stops cycling in won positions.
- **Playout-cap randomisation** (3.5 follow-up), **§6** (YAML
  reproducibility, tablebase hit-rate) and **8.1** (English migration of
  the per-measurement logs).

**Parked 2026-10-08 as measurement-only (Gonza: measure only what decides
what ships and could come out worse):**

- **1.1 time anchors (P2):** two points under a clock (400 vs 800 ms, 3200
  vs 6400 ms), and re-measuring the node-doubling curve with the current
  champion (`fb311c-gen10`, 407 wide; the 750k `cell11` with `az-p7-gen6`
  was dropped 2026-10-07).
- **4.6 long-control pipeline (P2):** the champion (network + tablebases; no
  book) at `clock=420000+0`, then a small series at `clock=3600000` for
  forfeits and memory, against `ab-nnue` and `ab-classic`. The 1000 and 5000
  ms cells are in 1.12's portrait. Former item 2.2.
- **1.15 conversion/defence diagnostic set (P3, S):** about 100 openings,
  `|v|` 0.40-0.80 by the champion, from the 1.13 re-scored pool
  `kazakh-candidates-fb311c-gen10.txt` (command in the 1.13 record); report
  the per-side score of a champion-vs-rival match on it. Never in a
  decision's Elo (decided openings carry no strength signal between two
  nets).
- **3.17 Win/draw/loss value head (P2, M):** three logits with
  cross-entropy instead of `tanh` + MSE; the search reads `P(win) - P(loss)`;
  changes `tk-net`'s output contract (ADR 0016 D3 addendum). Resume if the
  3.19 campaign plateaus. Review finding 7.
- **3.12 Reanalyse (P2, M):** re-label stored positions with the current
  network and a deeper search; done when a reanalysed window beats the raw
  one at fixed N.
- **3.13 Auxiliary heads (P2, S-M):** opponent's reply policy and
  short-horizon value (KataGo), plus the discounted value `sign(z)*gamma^plies`
  as an auxiliary target; dropped at play time. Done when each screens at
  fixed N.
- **Vectorised NNUE and `ab-nnue` vs `az` at equal time** (former 2.2
  and 2.3, parked 2026-09-27; trigger in §2, not fired by 1.12 on 2026-10-07: `az` +636.4 at
  100 ms, +683.5 at 20 ms).
- **Cross-game evaluation queue at play time** (former 1.8,
  `docs/plans/evaluation-queue.md`). Distinct from 3.9, which batches
  across self-play games in lockstep and keeps determinism.
- **Adjudication and per-move evaluations in `.tkn`** (former 1.9).
- **Tablebase expansion beyond `s = 7`**, Kozdatu and kyrgyz generation.
- **GPU inference at play time.** Only if 3.6 grows the network by an
  order of magnitude and the CPU forward pass dominates the budget.
- **Lazy SMP / shared TT for alpha-beta.** Only if §2's trigger fires.
- **`uct`/`greedy-*`/`random`/external-anchor panel rows at `movetime=1000`/`5000`.**
  Not planned: at the Elo gap already established at `movetime=100`
  (`experiments/ELO.md`'s champion ladder), a 1 s or 5 s cell for these
  rows carries no information the shorter control doesn't already give.
- **Any `kyrgyz` or other secondary-ruleset self-play campaign.**
- **Code-quality backlog:** magic numbers in `.tkb`/`.tkds`/`.tbz`
  (breaks those formats: ask first), `missing_docs` in `bins/`, CPU-only
  Torch in CI, `tablebase-stats` RAM model, renaming `.tksp` files on
  disk (decided in the ADR 0016 addendum of 2026-09-20). Done since the
  list was written: one `TimeControl` (2026-10-05, `tk-play` uses
  `tk-clock`'s), `python/plots` tests, the MCTS/Gumbel benchmarks
  (`benches/mcts.rs`).

---

## 10. Order

Lean order (Gonza, 2026-10-08): measure only what decides what ships and
could come out worse; no Elo for improvements that are monotone by
construction.

**The final measurement batch is closed (2026-10-08, every step done).**
Records: panel `experiments/log/2026-10-08-roadmap-1.11-panel.md`, book and
portrait `experiments/log/2026-10-07-roadmap-1.12-book-and-portrait.md`,
`c_base` `experiments/log/2026-10-07-roadmap-4.7-confirmation.md`, terminal
value `experiments/log/2026-10-07-mcts-terminal-value-screen.md`, champion
`experiments/log/2026-10-06-champion-fb311c-gen10.md`, suite
`experiments/log/2026-10-08-roadmap-1.13-suite-rebalance.md`, threads
`experiments/log/2026-10-08-roadmap-4.3-threads.md`. Runbook (history):
`docs/plans/final-batch.md`, driven by `experiments/batch/batch.sh`.

Order from here:

1. **4.3** - done 2026-10-08 (section 4.3).
2. **4.8** (P0) - tree memory and a hardware-adaptive engine. Code and
   tests, no measurement.
3. **3.19** (P0) - the campaign continuation, already running; one decision
   match at the end.
4. **3.6**, reduced: train the residual/larger net on 407-wide data, one
   decision at a long control, then `tk-engine` picks the net by budget.
   Distillation was considered and dropped (Gonza, 2026-10-09: complex, little
   expected gain now).
5. **3.20** and **3.21** (one decision each), 3.22 (one screen); then the
   champion's own book (end state, item 5: 4 hours).
6. Opportunistic: 4.4 (optional, no
   measurement), section 5's round-sizing, sections 6 and 8.

Parked as measurement-only (Gonza, 2026-10-08), in section 9: 1.1's time
anchors, 4.6, 1.15, 3.17 (resume if the campaign plateaus), 3.12, 3.13.

Former 2.2/2.3 (Vectorised NNUE, `ab-nnue` vs `az`) parked 2026-09-27 are
in §9; trigger in §2/1.12. Other 2026-09-27 moves, and where they went:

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
