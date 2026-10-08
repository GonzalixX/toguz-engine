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
every earlier net at every budget of the 1.11 panel. The final measurement
batch is closed. Threads inside a game are measured (+120.1 at 100 ms,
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
4. **A sensible clock default** (4.5, no sweep), so that a game under a
   real clock spends its time sensibly with no tuning.
5. **Deployed**: the PlayStrategy bot runs that engine; README, CLAUDE.md,
   `docs/architecture.md` and `experiments/ELO.md` describe it.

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
by `v34-gen60` at 20,000 nodes, out of 30,000 random ones, 78 % of which
were above 0.4) and `tk-arena-cli --openings`. Same pairing as random
openings: signal-to-noise (Elo / CI width) 3.70 vs 2.33, ≈ 2.5× the
pairs' worth; the moderately unbalanced band did worse (3.43). Suite Elo
is a different scale from random-opening Elo and is never chained (ADR
0019 addendum 2026-09-28). Record:
`experiments/log/2026-09-28-roadmap-1.10-opening-suite.md`. The campaign
gate (`experiments/az-campaign.sh`) plays the suite too.

### 1.11 The every-control panel and a joint rating — done 2026-10-08

Measured 2026-10-05 to 2026-10-08 (`experiments/panel.sh`, fixed N, no
`--sprt`, balanced suite, no tablebases, `tk-arena-cli` built at 952a23f,
pre-#58 search and pre-1.14 terminal value). Joint rating by
`python/plots/joint_rating.py`, per opening set x budget, never chained.
Record: `experiments/log/2026-10-08-roadmap-1.11-panel.md` (the fit's tables:
`experiments/log/2026-10-05-panel.md`); the table is in `experiments/ELO.md`.

- **Same ranking at every budget:** `fb311c-gen10` > `fb38-new407` >
  `v35c-gen115` > `v35b-gen75` > `v34-gen60` > `v33-gen30` > `v31-mix075` >
  `az-p7-gen6` at `nodes=1000` and `8000` (600/300 pairs per pairing); the
  four lineage nets keep the order at `64000` and `512000` (150/50 pairs).
- **The champion's lead over `v35c-gen115` holds:** +187 / +202 / +242 / +238
  at 1k / 8k / 64k / 512k. The 512k interval is about ±63, so the gaps
  between budgets are not resolved.
- **Cut 2026-10-07:** budgets >= 64000 play only the lineage (6 pairings
  instead of 28). Seed caveat: about half of the 1k/8k files carry seeds of
  the shorter net lists they were played with, and two 1k pairings share
  K=6106; valid as fixed-N matches, not independent in openings.
- **Note:** a later champion must join `PANEL_NETS_LONG` to be rated at
  64k/512k; the panel was not re-run on the post-#58 / post-1.14 binary.

### 1.12 Book and clock portrait of the champion — done 2026-10-07

Measured 2026-10-06/07 for `fb311c-gen10` (machine alone, balanced suite,
fixed N, no `--sprt`; `tk-arena-cli` built at 952a23f, pre-#58 search).
Record: `experiments/log/2026-10-07-roadmap-1.12-book-and-portrait.md`.

- **The `az-gen7` book is harmful: −292.9 [−339.3, −253.8] at
  `movetime=100`** (200 pairs, `--opening-plies 0`; its 1000 ms pilot lost
  all 8 pairs, so that leg was dropped). The champion plays without it; the
  PlayStrategy bot's default is now `fb311c-gen10` with no book. A new book
  would have to be built with the current champion and measured (not
  scheduled). A probe bug is ruled out: a fixed-node check (`nodes=1000`, 100
  pairs) gives the same book +157.6 [+111.8, +209.3] for `az-gen7` and −407.2
  [−509.3, −338.9] for `fb311c-gen10`.
- **Portrait** (`az:net,tb`, rivals without tablebases; Elo of the champion):
  `ab-nnue` +699.6 / +655.0 at 100 ms / 1 s; `ab-classic` +627.6 / +636.3;
  at 5 s the champion loses no game to `ab-nnue` (99-1-0) and 2 to
  `ab-classic` (97-1-2, one a timeout), no finite estimate; `uct`, `greedy-*` and `random` sweep it at 100 ms. Tablebases
  are worth nothing measurable (+22.6 [−1.3, +46.7] at 100 ms, −1.7 at 1 s,
  −6.9 at 5 s).
- **Forfeits: 7 timeouts, all in the 5 s run** (none at 100 ms or 1 s; probable
  cause peak RAM 13.4 of 15.3 GB with eight concurrent clocked pairs). The
  5 s tablebase row (−6.9) includes 6 of them, and 1 of the 2 losses to
  `ab-classic` at 5 s is a timeout: the 5 s rows are not clean.
- **`ab-nnue` trigger: not fired.** `az` bare vs `ab-nnue` is +636.4
  [+575.1, +729.3] at 100 ms and +683.5 [+616.1, +792.4] at 20 ms; the line
  stays parked (§9).

### 1.13 Re-balance the suite for today's champion — done 2026-10-08, not adopted

The same 30,000 candidates re-scored by `fb311c-gen10` at 50,000 nodes: no
opening of the balanced suite is decided for the champion (28 of 600 above
`|v| = 0.40`, none above 0.90), and the nine 1-1 pairs of the 1.12
portrait sit at `|v|` 0.02-0.39 — a weak rival converting a mildly
unbalanced opening, not decided ones. A suite re-balanced by the champion
measured `fb311c-gen10` vs `fb38-new407` at `nodes=1000` with Elo/width
2.85 against the old suite's 2.73 (600 pairs each): +4.4 %, inside the
noise, not worth a new Elo scale. The old suite stays; revisit if a future
champion sees `|v| > 0.9` openings in it. Record:
`experiments/log/2026-10-08-roadmap-1.13-suite-rebalance.md`.

### 1.14 MCTS terminal value scale — done 2026-10-07

- **Finding (Gonza, 2026-10-07).** A real terminal in the MCTS tree was
  valued `margin_for_mover / 162` (a 4-stone win +0.025) while network leaves
  are in result scale (about ±1) and tablebase leaves already ±1/0. In the
  unproven tree, finishing a won game looked worse than continuing it.
- **Decision.** `terminal=result` over `terminal=margin`, `fb311c-gen10` with
  tablebases, `movetime=100`, balanced suite, 600 pairs, fixed N, no `--sprt`,
  8 threads, machine alone: **+22.0 [+7.8, +36.3]**, pentanomial
  [53, 31, 392, 35, 89]. Screening at `nodes=1000`: +13.9 [−0.1, +27.9].
  Record: `experiments/log/2026-10-07-mcts-terminal-value-screen.md`; ADR 0016
  addendum 2026-10-07.
- **Adopted and deleted.** One function, `terminal_value`
  (`crates/tk-search/src/mcts/node.rs`): result for the mover, +1/-1/0, used
  by Gumbel, plain MCTS/UCT and the uniform-rollout evaluator. The margin path
  and the `az` option `terminal=` are gone (ADR 0021 D7). Golden hashes
  regenerated. **Measured narrower than adopted:** the measurement switched
  only the Gumbel tree and its terminal root; plain MCTS/UCT terminals and
  `UniformRollout` changed too, for consistency and unmeasured, so the
  `uct`/`mcts` agents' strength changed unmeasured and earlier `uct` ladder
  rows are on the margin scale.
- **Training implication.** Networks trained before 2026-10-07 learned root
  values pulled towards `margin / 162` near the end of the game (the value
  target is 75 % root value, `--value-mix 0.75`). Self-play from now on
  records result-scale root values at terminals, so the next campaign trains on
  result-scale targets; earlier datasets are not comparable.

---

## 2. Speed of the neural evaluation

### 2.1 In-process inference — done 2026-09-26

`tk-net` runs the network in safe Rust from `.safetensors`; +22.0 at
`movetime=100`, +52.5 at `movetime=1000` over ORT with the same net.
Records: `experiments/log/2026-09-26-roadmap-2.1-native-vs-ort-equal-time.md`,
ADR 0016 addendum 2026-09-26 (D3). `i16`/`i8` weights only if 3.6 makes
the forward pass the bottleneck at play time.

### 2.2 Vectorised NNUE and 2.3 `ab-nnue` vs `az` — parked 2026-09-27

Moved to §9. `az` was +131.6 over `ab-nnue` with a network three
champions ago, and the gap grows with time per move (screening on 12-24
pairs with wide intervals: +81 → +150 → +232,
`experiments/log/2026-09-17-champion-network-duel-whole-panel.md`).
Revival trigger was a concrete clock measurement, run in 1.12 (2026-10-07):
`az` vs `ab-nnue` at `movetime=100` and `movetime=20`, fixed N; revive if
`ab-nnue` was within ~30 Elo of `az` at the shorter control. **It did not
fire:** +636.4 and +683.5 for `az`. The design (unsafe `Layer::dot`, stable
intrinsics, ADR 0015 addendum 2026-09-20) stays decided on record.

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
- **3.4 Warm start and a four-generation window (v34)** — done
  2026-09-27; `v34-gen60` +76.5 [+63.4, +89.8] over `v33-gen30`, new
  champion (`experiments/log/2026-09-27-roadmap-3.4-v34-warm-start-campaign.md`).
- **3.10 Tablebases in self-play** — closed 2026-10-05 without being
  built: only 0.14 % of champion self-play positions (45 of 32,349, 300
  games at 128 nodes) are non-terminal with `s ≤ 7`; ply ≥ 30 is not
  tablebase coverage
  (`experiments/log/2026-10-05-roadmap-3.10-tablebase-reach.md`).
- **3.8 Move-consequence input features** — done 2026-10-06: the 407-wide
  `az` input (`docs/az-encoding.md`, ADR 0016 addenda 2026-10-05 and
  2026-10-06) beat the 237-wide NNUE input by +167.3 [+145.9, +190.0] at
  `nodes=1000` and +182.8 [+162.0, +205.0] at `movetime=100` (machine alone),
  600 pairs each, balanced suite, fixed N, decision; same recipe, epochs and
  data budget, trained cold. `python/az` trains 407 only; the 237 training
  paths and the batch's 3.8 steps are deleted. `tk-net`'s 237 inference stays
  while the panel nets and the bot net are 237 (deferred deletion).
  `fb38-new407` seeded 3.11 and joins the panel
  (`experiments/log/2026-10-06-roadmap-3.8-move-features.md`).
- **3.14 Margin loss that does not drown the value** — done 2026-10-06:
  margin scale 12, Huber, `w_margin` 0.2, selection on policy + value beat
  the v35b loss by +18.3 [+5.7, +30.9] (1,200 pairs, `nodes=1000`,
  screening scale, balanced suite); now the only loss of `train_az.py`
  (`experiments/log/2026-10-06-roadmap-3.14-margin-loss.md`).
- **3.15 Phase balance of the training positions** — not adopted
  2026-10-06: `--late-keep 0.5` ties the base at equal samples, +0.6
  [−16.3, +17.4] (600 pairs, `nodes=1000`, screening scale, balanced
  suite), with twice the training wall clock; the switch is deleted and
  did not ride along in 3.11's campaign
  (`experiments/log/2026-10-06-roadmap-3.15-3.18-screens.md`).
- **3.18 Mask illegal pits in the policy loss** — done 2026-10-06:
  masking is not worse, −0.6 [−16.7, +15.5] (600 pairs, `nodes=1000`,
  screening scale), and is the consistent choice; now the only policy
  loss of `train_az.py` (same log).
- **3.11 Continuous training without a filtering gate** — not adopted
  2026-10-06: ten generations from `fb38-new407` with the preset (growing
  window, `TRAIN_FROM=latest`, catastrophe gate) lose to the control (window
  4, v34/v35b asymmetric gate) by −31.6 [−49.5, −14.0] at equal generations
  and tie at equal machine time, −4.6 [−21.9, +12.6] (600 pairs each,
  `nodes=1000`, screening scale, balanced suite). The control's last net,
  `fb311c-gen10`, became the champion the same day (+197.9 [+177.1, +220.0]
  over `v35c-gen115` at `movetime=100`). `python/az/window.py`
  (`WINDOW=auto`) and `TRAIN_FROM` are deleted
  (`experiments/log/2026-10-06-roadmap-3.11-campaign-preset.md`,
  `experiments/log/2026-10-06-champion-fb311c-gen10.md`).
- **3.16 Replay ratio: train in samples per new row** — not adopted
  2026-10-06, measured inside 3.11's treatment campaign (which lost, same
  record); `--samples-per-new-row` is deleted (ADR 0016 addendum
  2026-10-06).

### 3.5 Self-play simulations and campaign v35 — done 2026-09-28

128 self-play simulations beat 64: from `v34-gen60`, five generations at
64 gained nothing (+2.0) while five at 128 gained +14.8, and ten more at
128 reached `v35b-gen75`, **new champion: +104.4 [+85.4, +124.0] over
`v34-gen60` at `movetime=100`** on the balanced suite (600 pairs, fixed
N, both with tablebases). Record:
`experiments/log/2026-09-28-roadmap-3.5-v35-and-size-screen.md`.
Campaign v35b continues at 128 simulations with EMA and the suite gate
(generations 76-95). Playout-cap randomisation: not pursued (cut
2026-09-28, see §9).

### 3.7 Weight averaging — done 2026-09-27

EMA of the weights (`train_az.py --ema-decay`, default 0.9995), always
on: the EMA export beat the raw weights of the same run by +14.5
[+3.6, +25.4] at `nodes=1000` (600 pairs, fixed N). Record:
`experiments/log/2026-09-27-roadmap-3.7-ema.md`. Decay not swept.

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
  fixed-node size screen (237-wide input, v34/v35 data; 3.8 is closed
  and 407 is now the input, §10 step 3) shows a larger network winning. If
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

---

## 4. Long time controls

### 4.7 PUCT exploration that grows with visits — done 2026-10-07

- **Adopted 2026-09-28 (`c_base = 2000` default for `az`).** Champion
  vs itself, balanced suite, fixed N: `c_base` 500 / 2000 / 19652 at
  `nodes=64000` (150 pairs) +24.4 / **+41.9 [+7.0, +77.6]** / +12.7;
  2000 at `nodes=1000` (600 pairs) −2.6 [−18.2, +13.0] and `nodes=8000`
  (300) −9.8 [−33.5, +13.7]. The 180k/750k confirmation and the 1.1
  750k cell are in the final batch. Record:
  `experiments/log/2026-09-28-roadmap-4.7-puct-growth.md`.
- **What.** `c(N) = c_init + log((1 + N + c_base) / c_base)` (AlphaZero)
  instead of the constant `c_puct = 1.5` (`DEFAULT_C_PUCT`,
  `crates/tk-agents/src/az.rs`; the PUCT formula it feeds is in
  `crates/tk-search/src/mcts/searcher.rs`); sweep `c_base` at 180k and
  750k simulations.
- **Why.** The 1.1 curve's last cell is 50 pairs, and its upper bound
  (+25.7) overlaps the 180k cell (+28.7): the 2026-09-25 log's reading
  ("at long controls the ceiling is the network's knowledge, not the
  search") is withdrawn pending this item. `c_puct` was already swept
  0.75-4.0 at a short control and kept at 1.5
  (`experiments/log/2026-09-20-roadmap-1.3-closing-gumbel-sweep.md`);
  this item differs because it changes the functional form (constant to
  visit-growing) and sweeps at long-control node counts (180k, 750k)
  instead of the short control the earlier sweep used, so it is not a
  repeat of that closed sweep.
- **Confirmed 2026-10-07 (decision, final batch `confirm-4.7`).** With the
  champion `fb311c-gen10` against itself, `c_base=2000` vs the constant
  coefficient (`c_base=1e12`), balanced suite, fixed N: **+68.0
  [+32.7, +104.8]** at `nodes=180000` (150 pairs) and **+59.6 [+18.4,
  +102.6]** at `nodes=750000` (100 pairs); 2000 stays the default. The 1.1
  750k cell with `az-p7-gen6` (`cell11`) was dropped and deleted (see 1.1).
  Record: `experiments/log/2026-10-07-roadmap-4.7-confirmation.md`.

### 4.1 Reuse the tree between moves — done 2026-09-27

Always on for `az` and `tk-engine` (not self-play): the next search
resumes from the subtree of the position reached, found at depth 1 or 2;
noise, candidates and schedule are redrawn. +15.9 [+6.1, +25.8] at
`nodes=8600` (600 pairs, fixed N); under a clock +8.3 at `movetime=100`
(400 pairs) and +5.2 at `movetime=1600` (100 pairs), neither significant
alone. ADR 0016 addendum 2026-09-27; record
`experiments/log/2026-09-27-roadmap-4.1-tree-reuse.md`. Still open
(P2): the effective visits per move at two controls
(`tree_reuse_visits` example, clock-bound, machine alone), and whether
self-play should reuse too (it changes the training targets; measure as
a campaign variant).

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

### 4.5 Time manager default (P3, S)

Set a sensible default without a sweep (adaptive vs trivial was to be one
measurement at `clock=60000+600`). Steps 1-3 of `docs/plans/time-management.md`
stay parked.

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
5. Opportunistic: 4.5 (a sensible default, no sweep), 4.4 (optional, no
   measurement), section 5's round-sizing, sections 6 and 8.

Parked as measurement-only (Gonza, 2026-10-08), in section 9: 1.1's time
anchors, 4.6, 1.15, 3.17 (resume if the campaign plateaus), 3.12, 3.13.

Former 2.2/2.3 (Vectorised NNUE, `ab-nnue` vs `az`) parked 2026-09-27 are
in §9; trigger in §2/1.12. Other 2026-09-27 moves, and where they went:

| Old (until 2026-09-27) | Item | Now |
| --- | --- | --- |
| §7 | Q5, repetition/draw rule | §5 (Gonza decided; §10 step 7) |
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
