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

**Where things stand (2026-10-08).** The champion is `fb311c-gen10`
(407-wide input, real-game tablebases): the last net of the 3.11 control
campaign, +197.9 [+177.1, +220.0] over `v35c-gen115` at `movetime=100`
(`experiments/log/2026-10-06-champion-fb311c-gen10.md`; the ladder is
`experiments/ELO.md`). Closed recently: the 407-wide input (3.8), the margin
loss (3.14), the result-scale MCTS terminal (1.14), the every-control panel
(1.11), the book and clock portrait (1.12) and the suite re-balance (1.13,
not adopted). What remains, in order: the batch's `threads-4.3`, 1.15, 3.6's
full sweep, 3.17, and the long controls (§10).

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
pairs and does **not** establish a plateau; 4.7 re-opens it. Still open
(**P2**): two time anchors under a clock (400 vs 800 ms, 3200 vs 6400 ms),
and, **pending**, re-measuring the node-doubling curve with the current
champion (`fb311c-gen10`, 407 wide): the final batch's 750k re-run of this
cell with `az-p7-gen6` (`cell11`, ~20 h) was dropped on 2026-10-07 because it
measures an obsolete 237 net; the champion's long-budget behaviour comes from
4.7's `c750k` cell.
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

### 1.15 A conversion/defence diagnostic set (P3, S)

Gonza, 2026-10-08: clearly unbalanced openings answer a different question
from the balanced suite — does a net convert the good side and hold the bad
one — and can catch a net that is "decent" on balanced play but collapses
when behind. Never in a decision's Elo (pairs on decided openings carry no
strength signal between two nets). **Done when:** a small file (say 100
openings, `|v|` 0.40-0.80 by the champion, from the 1.13 re-scored pool
`kazakh-candidates-fb311c-gen10.txt`, reproducible with the command in the
1.13 record) is versioned, and the per-side score (good side / bad side)
of a champion-vs-rival match on it is reported next to the gate or the
panel. Cheap; pick it up with any change to the gate.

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

### 3.6 A network per budget (P1, M-L)

- **What.** Train a family of 2-3 sizes (the residual option on branch
  `roadmap-3.6-residual`, wider MLPs, and one small transformer over the
  20 board tokens as a screening candidate) on the same data; the engine
  loads the network that fits the budget it is given (network choice by
  budget, not by a clock policy: engine and time manager stay separate).
  Absorbs pre-2026-09-20 item 1.4.
- **Why.** Training and test-time compute trade at a stable rate (Jones
  2021), so no single size is optimal at every control. Model review §3.
- **Order.** Screening of the in-flight `v36-*` networks continues now.
  The size screen itself was a fixed-nodes decision on the 237-wide
  encoding, using the v34/v35 datasets: it decides whether a larger size
  wins and 3.9 is worth building. 3.8 has closed (407-wide input adopted,
  and `python/az` no longer trains 237), so the winning size(s) from this
  screen are re-checked once on 407-wide data before the real, full sweep
  (every size, both sides of the training/test-time compute trade-off) is
  taken as final.
- **Screen, 2026-09-28.** From scratch on the same data: residual (256 +
  3 blocks) +43.7 and 512×512 +37.8 over 256×256 at `nodes=1000`; at
  `movetime=100` −10.4 and −26.7 (both ≈ 2.4× slower per node). The
  residual net is the long-control candidate. Record:
  `experiments/log/2026-09-28-roadmap-3.5-v35-and-size-screen.md`.
- **`movetime=1600` cell, 2026-10-06 (237-wide nets, 300 pairs, suite,
  machine alone):** residual over 256×256 **+8.7 [−16.5, +33.9]**. The gap
  goes −10.4 (100 ms) → +8.7 (1600 ms) → +43.7 (fixed nodes): it narrows
  and turns positive with time, but is a tie at 1600 ms. Nothing deleted.
  Record: `experiments/log/2026-10-07-roadmap-3.6-movetime1600.md`.
- **Done when.** Every size rated on the 1.11 panel and at equal time at
  two controls; the crossover budgets recorded; `tk-engine` picks by
  budget.

### 3.12 Reanalyse (P2, M)

Re-label stored positions with the current network and a deeper search
(MuZero Reanalyse); pairs with 3.6's larger networks. Done when a
reanalysed window vs the raw one screens at fixed N.

### 3.13 Auxiliary heads (P2, S-M)

Opponent's reply policy and short-horizon value targets (KataGo), plus
the discounted value `sign(z)·γ^plies` that Gonza delegated to the
coordinator on 2026-09-27, tested as one more auxiliary target rather
than as the value itself. Heads are dropped at play time, so no
inference cost. Done when each screens at fixed N; losers deleted.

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
  Closed).
- **§6:** finding 10.
- **No action:** finding 9 (residual collinearity, harmless under weight
  decay once 2-4 are fixed).

### 3.17 Win/draw/loss value head (P2, M)

- **What.** Replace the `tanh` + MSE value with three logits trained by
  cross-entropy. The search keeps reading `P(win) − P(loss)`.
- **Why.** Calibrated probabilities, no gradient saturation near ±1, and
  an explicit draw class (81-81, and repetition draws under ADR 0023).
  Review finding 7.
- **Cost.** It changes `tk-net`'s output contract (ADR 0016 D3 addendum).
  After 3.14-3.16.
- **Done when.** Fixed-N screen, same data and architecture; the training
  log reports WDL accuracy as the value metric (review finding 10; the
  `value_mae`, loss-share and target-entropy logging landed 2026-10-05).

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

### 4.3 Threads for a single game (P2, M-L): code done, measurement pending

- **Task 1 of 3 landed 2026-10-05: the forest, no threads yet.** The Gumbel
  tree is now a forest of per-root-child sub-arenas, with logical cap
  budgets and a reservation weighted by the halving schedule. A golden test
  records 85 hashes of `main`'s `GumbelReport`s before the refactor, and
  they are byte-identical after it. The 1-thread bench (±2 % of the
  pre-forest code) goes to the training machine.
- **Task 2 of 3 landed 2026-10-05: threads inside `tk-search`.**
  `MctsSearcher::with_helpers(Vec<E>)` runs each sequential-halving
  phase's candidates on `1 + helpers` threads (`mcts/parallel.rs`: a phase
  plan fixed up front, round-robin groups, one scoped pool per call with
  per-worker channels). The golden hashes come out identical at 2, 3, 4,
  8, 9 and 16 threads, and so do binding-cap, endgame-proof and
  repetition-history cases. Task 3 wires it in (below).
- **Task 3 of 3 landed 2026-10-06: the wiring. The code is complete.**
  `AzAgent::with_threads` and `az:…,threads=N` (1..=64, default 1),
  `tk_agents::search_threads`, the TKP option `Threads` (az path only,
  handled like `Seed`), the `tk-arena-cli` warning when `--threads` × per-game
  threads exceeds the machine under `movetime=`/`clock=` (a warning only;
  `--threads` still means concurrent pairs), and the
  `PolicyValueNet: Send + Sync` assertion. Per-thread tablebase probes cost
  T× the loaded-layer memory (chosen over a `&self + Sync` `Probe`).
  Fixed-node tests: `threads=4` plays exactly what `threads=1` plays for an
  agent, an arena match and the engine. Record: ADR 0016 addendum 2026-10-06
  and `docs/cli.md`.
- **What remains: the measurement, batch step `threads-4.3`**
  (`docs/plans/final-batch.md` §4, step 11; part of the §10 final batch).
  (1) A fixed-node sanity cell (`nodes=8600`, `threads=8` vs `threads=1`,
  and the reference `threads=1` vs `threads=1` on the same seed; their TKN
  files must be identical once the agent and event lines are stripped). (2) The bench
  `mcts_gumbel_threads` (1/2/4/8/16 threads, 20k and 200k simulations, fresh
  and reused tree) against the plan §2.5 ceiling (≈ 1.72 / 2.55 / 3.19× at
  2 / 4 / 8 threads) and the 1-thread forest against `main` (±2 %). (3) The
  Elo of `threads=8` over `threads=1` at `movetime=1000` (100 pairs) and
  `movetime=100` (200 pairs), one game at a time, fixed N. **Protocol decided
  2026-10-07:** `CELLS="sanity bench m1000-t8 m100-t8 cap-t8"`; the 2- and
  4-thread clock cells are dropped (8 threads is what would be deployed; the
  bench gives the scaling curve), cutting the step from ~21 h to ~8 h.
  (4) `cap-t8`: `tk-engine` at 8 threads, `go movetime 10000`, to record
  whether and when the 1 GiB tree cap binds (plan §5, option E).
  Close the item (ADR 0016 addendum, `experiments/ELO.md`,
  `benches/RESULTS.md`, a CLAUDE.md update of the gotcha) only when measured;
  open a §4 follow-up (leaf-parallel, or cross-round pipelining) iff the
  bench's 8-thread speedup is ≤ 1.15× its 4-thread one (flatness is decided by
  the bench alone: with only the t8 clock cell left, no Elo comparison of t4
  and t8 exists, and 100 pairs (±35 Elo) could not separate them anyway).
- **Plan: `docs/plans/single-game-threads.md` (2026-10-05).**
  Root-parallel over the sequential-halving candidates, on a forest of
  per-root-child sub-arenas moved into worker threads (no `unsafe`, no
  new dependency). `Threads=N` reproduces `Threads=1` bit for bit at fixed
  nodes. `Threads=N` goes through TKP and `az:…,threads=N`.
- **Expected payoff, revised.** The 2026-09-20 review's "three doublings,
  +150 Elo" assumed linear scaling. Sequential halving caps root-parallel
  speedup at ≈ 1.7× / 2.55× / 3.2× at 2 / 4 / 8 threads with 9 legal
  moves (plan §2.5), so expect ≈ 1.5 doublings. Leaf-parallel with
  virtual loss, or cross-round pipelining, only if 4 → 8 threads is flat
  (the bench's 8-thread speedup ≤ 1.15× the 4-thread one).
- **Order.** Three implementer tasks (done: the forest with no threads,
  then threads, then wiring); the bench and Elo go to the training machine.

### 4.4 Pondering (P3, S-M)

`ponder`/`ponderhit` in TKP and `tk-engine`; ADR 0013 addendum. After
4.3.

### 4.5 Time manager default (P3, S)

Adaptive vs Trivial at `clock=60000+600`, one measurement, one-line
default. Steps 1-3 of `docs/plans/time-management.md` stay parked.

### 4.6 Long-control measurement of the full pipeline (P2, M, machine)

After 4.3 and 4.7 (4.1 is done): the champion (network + tablebases; the
book lost −292.9 in 1.12 and is out) at `clock=420000+0`, then a small
series at `clock=3600000` for forfeits and memory, against `ab-nnue` and
`ab-classic`. The `movetime=1000` and `movetime=5000` cells against those
two were filled by 1.12's portrait (2026-10-07, `experiments/ELO.md`).
Former item 2.2.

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
- **3.12 reanalyse, 3.13 auxiliary heads** (P2): no measured motive yet.
- **4.4 pondering** (P3): only pays against a human or a clocked
  opponent over TKP; no such opponent is scheduled.
- **Distance in the tablebases** (§5, L, `.tbz` break authorised):
  proofs at tablebase leaves buy conversion speed, not results; the
  repetition rule (ADR 0023) already stops cycling in won positions.
- **Playout-cap randomisation** (3.5 follow-up), **§6** (YAML
  reproducibility, tablebase hit-rate) and **8.1** (English migration of
  the per-measurement logs).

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

Status 2026-10-08. The champion is `fb311c-gen10` (407 wide, +197.9
[+177.1, +220.0] over `v35c-gen115` at `movetime=100`, 2026-10-06). Closed
since the 2026-09-27 order: 1.10, 1.11, 1.12, 1.13 (not adopted), 1.14,
3.5, 3.7, 3.8, 3.10, 3.14, 3.15 (not adopted), 3.16 (not adopted), 3.18,
3.11 (not adopted), 4.7, Q5 (ADR 0023) and 3.6's size screen with its
`movetime=1600` cell. 3.9, 3.12, 3.13 and 4.4 were cut on 2026-09-28 (§9).
The batch's only step left is `threads-4.3`.

**The final measurement batch.** Several closings left their confirming runs
for one batch on the training machine (the only one with the GPU, the
tablebases and a machine idle enough for clocks). Its steps:

- **1.11** panel and joint rating: done 2026-10-08, same ranking at every
  budget (`experiments/log/2026-10-08-roadmap-1.11-panel.md`).
- **4.7** `c_base` confirmation: done 2026-10-07, 2000 stays
  (`experiments/log/2026-10-07-roadmap-4.7-confirmation.md`).
- **1.14** terminal-value scale: done 2026-10-07, `result` adopted
  (`experiments/log/2026-10-07-mcts-terminal-value-screen.md`).
- **3.11** (with 3.16): done 2026-10-06, not adopted
  (`experiments/log/2026-10-06-roadmap-3.11-campaign-preset.md`).
- **Champion decision:** done 2026-10-06, `fb311c-gen10`
  (`experiments/log/2026-10-06-champion-fb311c-gen10.md`).
- **3.6's `movetime=1600` cell** and **1.12's portrait:** done 2026-10-07
  (`experiments/log/2026-10-07-roadmap-3.6-movetime1600.md`,
  `experiments/log/2026-10-07-roadmap-1.12-book-and-portrait.md`).
- **4.3** threads for a single game: **pending**, step `threads-4.3` (the
  fixed-node TKN-exactness check against a `threads=1` reference, the
  `mcts_gumbel_threads` bench, and `threads=8` against `threads=1` at
  `movetime=1000` and `movetime=100`;
  `CELLS="sanity bench m1000-t8 m100-t8 cap-t8"`, cut 2026-10-07; machine
  alone, about 8 h).

**Runbook for the training machine.** Every item above runs through
`experiments/batch/batch.sh`, one step at a time, each with a short pilot that
projects the full duration and shows how the machine is used, then the full run
as an independent process, and a status view. The runbook (order, exact
commands, what each step feeds, what to delete after each decision, resuming,
sharing the machine) is `docs/plans/final-batch.md`.

```
experiments/batch/batch.sh list               # the steps, in order
experiments/batch/batch.sh <step> pilot       # ~5-15 min, small scale
experiments/batch/batch.sh <step> full        # detached; returns at once
experiments/batch/batch.sh status             # every step (or: <step> status)
```

Order from here:

1. **Finish the final measurement batch** above (`threads-4.3`).
2. **1.15** (P3) whenever the gate is next touched.
3. **3.6's full sweep** (on 3.8's 407-wide input, re-checking the
   screen's winner on it) and `tk-engine` choosing the network by budget.
4. **3.17**, then the long controls: 4.3's close, 1.1's time anchors and its
   re-measurement with the current champion, 4.6, then 4.5.
5. §5's round-sizing, §6 and §8 opportunistically.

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
| 2.2 | Long time controls | 4.6 |
| 2.3 | YAML reproducibility | §6 |
| 2.4 | Tablebase hit-rate | §6 |
| 3 | Waiting on Gonza | §7 |
| 4.1 / 4.2 | English migration / delete what lost | 8.1 / 8.2 |
| 5 | Out of scope | §9 |
