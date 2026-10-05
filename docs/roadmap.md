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

**Where the Elo is (2026-09-27).** v34 gained ≈ +77 in 30 generations,
then v35a (five more generations, same recipe) screened at +2.0
[−10.1, +14.2] over `v34-gen60` at `nodes=1000` (600 pairs,
`experiments/results/2026-09-27-v35a-gen65-vs-v34-gen60-n1000.json`): the
current recipe has converged, on a 130k-parameter MLP fed ~0.58M games in
`v34-gen60`'s training lineage (v34's 30 generations × 18,000 plus v33's
gen 29/30 seed window); ~1.08M across v33+v34 at 64 simulations, with
self-play inference on the CPU. More generations of the same recipe buy
nothing; the next Elo comes from changing the recipe: (a) a representation that shows
the network the game's tactics, (b) self-play throughput (≤ ~2× today,
more as the network grows), (c) capacity sized to each search budget, and
(d) an instrument that wastes fewer pairs. Search work for long controls
comes after, except where it is a cheap check.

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
pairs and does **not** establish a plateau; 4.7 re-opens it. Still open:
two time anchors under a clock (400 vs 800 ms, 3200 vs 6400 ms), **P2**.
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

### 1.11 The every-control panel and a joint rating (P0, S)

- **Tooling done 2026-09-28.** `experiments/panel.sh` (round robin on
  the suite at `nodes=1000/8000/64000/512000`, resumable) and
  `python/plots/joint_rating.py` (joint maximum-likelihood rating per
  opening set × control, per connected component, never chained across
  them). The panel run itself is in the final measurement batch.
- **What.** (a) A fixed panel of budgets, `nodes=1000/8000/64000/512000`,
  as the cheap, load-immune proxy for "every control"; every new
  champion is rated at all four, the clock only confirms. (b) A joint
  maximum-likelihood rating over every network and pairing measured
  (Python, in `python/plots` or a sibling), replacing chained sums in
  `ELO.md`'s champion ladder.
- **Why.** The ladder is measured at `movetime=100` only and chained;
  the goal is every control.
- **Done when.** `v34-gen60`, `v33-gen30`, `v31-mix075`, `az-p7-gen6`
  rated jointly at the four budgets on the 1.10 suite; `ELO.md` shows
  that table. The joint rating is fit separately per opening set (the
  1.10 suite vs `--opening-plies 8`): the two are different scales and
  are never chained into one figure.

### 1.12 Book and clock portrait of the champion (P2, S, machine idle)

The opening book's value for `v34-gen60` under a clock, and its portrait
against the panel at `movetime=100/1000/5000`. Moving the PlayStrategy
bot's default net waits for this (`docs/cli.md`,
`python/playstrategy-bot/USAGE.md`). Also runs the §2 `ab-nnue` revival
trigger here: `az` vs `ab-nnue` at `movetime=100` and a very short
control (e.g. `movetime=20`), fixed N. Revive the `ab-nnue` line (§9) if
`ab-nnue` is within ~30 Elo of `az` at the shorter control.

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
Revival trigger is now a concrete clock measurement, in 1.12: `az` vs
`ab-nnue` at `movetime=100` and a very short control (e.g.
`movetime=20`), fixed N; revive if `ab-nnue` is within ~30 Elo of `az`
at the shorter control. The design (unsafe `Layer::dot`, stable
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

### 3.8 Move-consequence input features (step 0 passed 2026-09-27; the rest: P1, M)

- **Code landed 2026-10-05; the measurement is in the final batch.** The
  `az` network gets its own 407-wide input (`docs/az-encoding.md`, ADR 0016
  addendum 2026-10-05). It holds 9 move-consequence blocks plus a cleaned
  base: no `in_row`, no colour input, counts over `initial_stones`, kazans
  as distance to 82 (review 2026-10-05, roadmap 3.14). 237-wide nets still
  load; `tk-selfplay` records 407. Measurement: the old input trained on
  the v35b window already on disk, the new one on an equal-sized window
  regenerated by `v35b-gen75` (same recipe, same architecture). Then
  `nodes=1000` fixed N on the suite, equal time at `movetime=100`, and the
  1.11 panel for the winner. The loser's code is deleted.
- **What.** A new input for the `az` network with, for the side to
  move's nine moves: landing pit, whether it captures and how many
  stones, whether it creates a tuzdik, the resulting kazan delta (the
  rival's nine only if the side-to-move version wins, since it doubles
  the cost). A separate encoding for `az` (a new module next to
  `tk_nnue::encoding`), not a change to the NNUE layout: `nnue-v3` and
  `ab-nnue` keep theirs. New `INPUT_LEN` in `.tksp`.
- **Why.** The encoding shows exact counts only up to 6; captures and
  tuzdiks depend on the exact count modulo the sowing cycle, which a
  small MLP learns badly. Symptoms: policy top-1 0.61, opening and
  middlegame loss 2.3-2.6× the endgame's. This is confounded with an
  endgame effect (fewer stones, fewer legal moves, an easier prediction
  problem on its own). Full argument: model review §1.
- **Step 0 — done 2026-09-27, passed.** `diagnose.py --net` on
  `v34-gen60`'s validation split: in the endgame, positions whose
  target move sows from a pit above 6 stones are predicted far worse
  (top-1 0.48 vs 0.78, n = 9,863 vs 131,311), and in the middlegame and
  endgame top-1 falls monotonically with the number of large pits
  (middlegame 0.63 → 0.42); the opening shows no effect. The difficulty
  confound is not removed; the full item's own comparison separates it.
  Record: `experiments/log/2026-09-27-roadmap-3.8-step0-encoding-diagnostic.md`.
- **Cost of the rest (M).** There are two cost terms, both paid per
  evaluation:
  - **Sowing.** `encode_az` runs ≈ 9 make/unmake per leaf, ≈ 0.2-0.4 µs
    (make/unmake ≈ 22 ns, `benches/RESULTS.md`).
  - **First layer of the forward pass.** It iterates only over *active*
    inputs (`crates/tk-net/src/mlp.rs`). The 407 input has ≈ 45 active
    base inputs and adds ≈ 10-30 from the move blocks. That is ≈ 55-75
    against today's ≈ 70, because dropping `in_row` (18 inputs, always
    active) pays for most of what the move blocks add. So the first-layer
    term is roughly unchanged and sowing is the main new cost (estimated
    ~2-4 % per simulation).
  These are estimates from counting operations, not a measurement. The
  real check is the equal-time `movetime=100` leg of "Done when".
- **Machine cost.**
  - The 407 input is not an extension of the 237 one, so the first
    407-wide network starts cold: `tk-selfplay` with the current 237
    champion records 407-wide data for one window (four generations,
    ≈ 8-18 min each at today's rate), and the first 407 net trains on it
    without `--init`. Campaigns then warm-start from that net as usual.
  - `experiments/az-campaign.sh` refuses a 237 `SEED_NET` with
    `WARM_START=1`, or a 237 dataset in the window, before any self-play
    runs (bootstrap steps in `python/az/USAGE.md`).
  - Old `.tksp` files are deleted, not converted, once the 237 path is
    gone.
- **Format.** Breaking `.tksp` authorised by Gonza on 2026-09-27, with
  the instruction to weigh effort against benefit (hence step 0 and the
  gating). Recorded as an ADR 0016 addendum when built.
- **Done when.** Same data budget (same number of positions from the same
  champion and recipe; see the ADR 0016 addendum 2026-10-05 for why
  slicing is not possible), same architecture, old vs new input:
  a fixed-N decision at `nodes=1000` on the 1.10 suite, then equal time
  at `movetime=100` (the feature cost is paid at the clock), and the
  1.11 panel for the winner.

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
  fixed-node size screen (current encoding, existing data, independent
  of 3.8, §10 step 3) shows a larger network winning. If
  no size wins, this item stays parked.
- **Done when.** Positions/hour before and after at 64 simulations;
  datasets at fixed seeds reproducible run to run; one v-campaign
  generation produced by it.

### 3.11 Continuous training without a filtering gate (P1, S)

- **Early evidence, 2026-09-28 (recorded 2026-10-06).** Campaign v35c
  (generations 96-115 from `v35b-gen95`, catastrophe-only gate, fixed
  window of 8) screened +35.2 [+16.9, +53.6] over `v35b-gen95` and +59.3
  [+40.6, +78.4] over the champion `v35b-gen75` at `nodes=1000` on the
  suite, where v35b's own preceding 20 generations had bought +18.3.
  Window and gate changed together. Record:
  `experiments/log/2026-10-06-v35b-v35c-campaign-segments.md`. The 3.11
  campaign should start from `v35c-gen115` (or the champion, if the
  decision below crowns it).

- **Code landed 2026-10-05; the campaign is in the final batch.**
  `experiments/az-campaign.sh` gained, all opt-in: `WINDOW=auto`
  (KataGo-style window, `python/az/window.py`, `rows(N) = c·(1 + β((N/c)^α
  − 1)/α)` with `c = 8M`, `α = 0.75`, `β = 0.4`; α and β bounded so a
  dataset deleted from the window is never wanted again) and
  `TRAIN_FROM=latest` (each generation warm-starts from the last trained
  net, accepted or not; self-play stays on the champion). The
  catastrophe gate is the existing `GATE_*` variables; the preset is in
  the script header and `python/az/USAGE.md`. With none of them set, the
  campaign runs exactly as before. Which of `champion`/`latest` and
  fixed/auto window survives is decided by the measurement, and the loser
  is deleted then (ADR 0021 D7).
- **What.** Train continuously on a window that grows with the data
  (KataGo-style), promoting every few steps; the gate becomes a
  catastrophe check (few pairs, e.g. `elo0 = −50`), not a filter.
- **Why.** The gate accepted 29/30 (v33) and 30/30 (v34) and costs a
  600-pair match per generation.
- **Done when.** A campaign run this way against the same machine time
  spent as v34: fixed-N decision of the two end points.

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
  The size screen itself — a fixed-nodes decision on the **current**
  encoding, using the v34/v35 datasets already on disk — does not depend
  on 3.8, so it does not wait for it: it decides whether a larger size
  wins and 3.9 is worth building. The size result may shift once the
  input changes, so if 3.8 passes its
  step 0 and lands, the winning size(s) from this screen are
  re-checked once on 3.8's data before the real, full sweep (every
  size, both sides of the training/test-time compute trade-off) is
  taken as final.
- **Screen, 2026-09-28.** From scratch on the same data: residual (256 +
  3 blocks) +43.7 and 512×512 +37.8 over 256×256 at `nodes=1000`; at
  `movetime=100` −10.4 and −26.7 (both ≈ 2.4× slower per node). The
  residual net is the long-control candidate; its `movetime=1600` cell
  runs in the final batch. Record:
  `experiments/log/2026-09-28-roadmap-3.5-v35-and-size-screen.md`.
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

- **3.14:** finding 1.
- **3.8:** findings 2-4 (dead inputs, count representation, scaling).
  3.8's 407-wide input carries them, so they cost no second format break.
- **3.15 and 3.16:** findings 5 and 6, both measured in 3.11's campaign.
- **3.17 and 3.18:** findings 7 and 8 (3.18's code has landed; its screen is
  in the final batch).
- **§6:** finding 10.
- **No action:** finding 9 (residual collinearity, harmless under weight
  decay once 2-4 are fixed).

### 3.14 Margin loss that does not drown the value (P0, S, training only)

- **Code landed 2026-10-05 (switches `--margin-scale`, `--margin-huber`,
  `--select-on` of `train_az.py`, defaults = the old loss); measured in the
  final batch (`batch.sh screen-3.14`).** The candidate preset is in
  `python/az/USAGE.md` and `experiments/batch/config.sh`; the loser is
  deleted after the decision.
- **What.** Normalise the margin target (÷ 12 stones, ≈ the champion's
  margin RMSE; at ÷ 81, the winning threshold, a δ = 1 Huber would never
  leave its quadratic zone), regress it with a Huber loss, and set
  `w_margin` so the term is ≈ 5-10 % of the total (candidate: 0.2, ≈ 6 %
  by estimate; the logged `margin_share` confirms it). Select the best epoch on policy + value only. Behind a
  `train_az.py` switch until measured; the loser is then deleted.
- **Why.** In the champion's own record the unnormalised margin MSE (in
  stones², weight 0.01) is **55 %** of the validation loss and the value
  term **1.5 %**. A head the search never reads drives most of the
  trunk's gradient and picks the best epoch. `w_margin = 0.01` comes from
  a 24-pair Phase 5 factorial on another network. Review finding 1.
- **Order.** First of the training items. It changes how every later
  network is trained, so 3.8's and 3.11's comparisons should run on the
  corrected loss.
- **Done when.** One warm-started generation from `v35b-gen75` with and
  without the switch, same data, fixed-N decision at `nodes=1000` on the
  1.10 suite.

### 3.15 Phase balance of the training positions (P1, S)

- **Code landed 2026-10-05 (switch `--late-keep`, `--late-ply`; defaults = no
  effect); measured in the final batch (`batch.sh screen-3.15-3.18`, and
  inside 3.11's campaign via `CAMPAIGN_TREATMENT_EXTRA_ARGS`).**
- **What.** Keep every self-play position up to ply 30 and a fraction
  after it, KataGo-style, or weight the loss by phase. Pick one by a
  screen.
- **Why.** 75 % of the positions are at ply ≥ 30, where the policy is
  easy (top-1 0.73); the opening and middlegame (top-1 ≈ 0.46, ≈ 1.5
  nats) get a quarter of the gradient. These late positions are not
  solved endgames (0.14 % reach the tablebases, 3.10). Review finding 5.
- **Done when.** A fixed-N screen at equal machine time, inside 3.11's
  campaign comparison.

### 3.16 Replay ratio: train in samples per new row (P1, S)

- **Code landed 2026-10-05 (switch `--samples-per-new-row`, exclusive with
  `--epochs`; default = epochs as before); measured in the final batch
  (`batch.sh 3.11-campaigns`, the treatment campaign).**
- **What.** Budget each generation's training as a fixed number of
  samples per newly generated row (for example 4-8), not as epochs over
  the window.
- **Why.** Six epochs over a four-generation window train each position
  ≈ 24 times over its life. That is several times AlphaZero's and
  KataGo's reuse, and it is on stale, self-correlated data (≈ 105
  positions per game, one result label). The small train/val gap cannot
  show it, because validation comes from the same window. Review
  finding 6.
- **Done when.** Measured in the same campaign comparison as 3.11, whose
  growing window it complements.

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

### 3.18 Mask illegal pits in the policy loss (P2, S)

- **Code landed 2026-10-05 (switch `--mask-illegal-policy`; default = the plain
  9-way cross-entropy); measured in the final batch
  (`batch.sh screen-3.15-3.18`).**
- **What.** Apply the softmax of the policy loss over legal pits only, as
  inference already does (`net_eval.rs`). The legal mask is in 3.8's
  input.
- **Why.** Today capacity goes into pushing illegal logits down, which
  play never uses. Review finding 8.
- **Done when.** Fixed-N screen; adopt if not worse, since it is the
  consistent choice.

---

## 4. Long time controls

### 4.7 PUCT exploration that grows with visits (P0, S, fixed nodes)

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
- **Done when.** Fixed-N screen at both budgets, then the 1.1 cell at
  750k re-run at 200 pairs with the winner.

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

### 4.3 Threads for a single game (P2, M-L)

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
  repetition-history cases. Nothing calls it yet: task 3 adds
  `az:…,threads=N`, the TKP `Threads` option, the arena oversubscription
  warning and the `PolicyValueNet: Sync` assertion.
- **Plan: `docs/plans/single-game-threads.md` (2026-10-05).**
  Root-parallel over the sequential-halving candidates, on a forest of
  per-root-child sub-arenas moved into worker threads (no `unsafe`, no
  new dependency). `Threads=N` reproduces `Threads=1` bit for bit at fixed
  nodes. `Threads=N` goes through TKP and `az:…,threads=N`.
- **Expected payoff, revised.** The 2026-09-20 review's "three doublings,
  +150 Elo" assumed linear scaling. Sequential halving caps root-parallel
  speedup at ≈ 1.7× / 2.55× / 3.2× at 2 / 4 / 8 threads with 9 legal
  moves (plan §2.5), so expect ≈ 1.5 doublings. Leaf-parallel with
  virtual loss, or cross-round pipelining, only if 4 → 8 threads is flat.
- **Order.** Three implementer tasks: the forest with no threads (with a
  golden test that freezes today's reports), then threads, then wiring.
  The bench and Elo go to the training machine.

### 4.4 Pondering (P3, S-M)

`ponder`/`ponderhit` in TKP and `tk-engine`; ADR 0013 addendum. After
4.3.

### 4.5 Time manager default (P3, S)

Adaptive vs Trivial at `clock=60000+600`, one measurement, one-line
default. Steps 1-3 of `docs/plans/time-management.md` stay parked.

### 4.6 Long-control measurement of the full pipeline (P2, M, machine)

After 4.3 and 4.7 (4.1 is done): the champion (network + book + tablebases) at
`movetime=1000`, `movetime=5000` and `clock=420000+0`, then a small
series at `clock=3600000` for forfeits and memory, against `ab-nnue` and
`ab-classic` (`movetime=1000` and `movetime=5000` fill the 1 s and 5 s
columns of those two rows, restoring `experiments/ELO.md`'s "not
measured — roadmap 4.6" cells). Former item 2.2.

---

## 5. Decided, pending implementation

- **Bug: in-tree repetitions are missed (found 2026-09-28 by review,
  still present 2026-10-06; P1, S).** `RepetitionAncestors::new`
  (`crates/tk-search/src/mcts/node.rs`) pushes the ancestors at even
  distance from `idx`, the node being expanded, i.e. the ones with
  `idx`'s side to move. The keys it is queried with are `idx`'s
  prospective children, which have the other side to move, and
  `Position::zobrist` hashes the side, so those entries never match: a
  repetition is caught only against `history` (and the root when it sits
  at odd distance). Fix: push the ancestors at odd distance from `idx`
  (same parity as the child), keep the kazan-sum stop, and add a test
  with a repetition at depth ≥ 3 inside the tree (today only depth 1 is
  tested, in `reuse_tests.rs`). ADR 0023 D4.

Q5 (repetition draw) closed 2026-09-28 in ADR 0023; distance in the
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
  and 2.3, parked 2026-09-27; trigger in §2).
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

Status 2026-10-05: closed since the 2026-09-27 order was written: 1.10
(balanced suite), 3.5 (`v35b-gen75` champion), 3.7 (EMA), 4.7 (`c_base =
2000` adopted), Q5 (ADR 0023), 1.11's tooling and 3.6's size screen;
3.9, 3.12, 3.13 and 4.4 were cut on 2026-09-28 (§9).

**The final measurement batch.** Several closings above left their
confirming runs for one batch on the training machine (the only one with
the GPU, the tablebases and a machine idle enough for clocks). It is,
in full:

- **1.11** the panel run (`experiments/panel.sh`) with the joint rating;
  `v35b-gen75` joins the networks its "Done when" lists.
- **4.7** the `c_base` confirmation at 180k and 750k simulations, and
  the 1.1 750k cell re-run at 200 pairs with `c_base = 2000`.
- **3.6** the residual network's `movetime=1600` cell.
- **3.14** one generation with and without the margin-loss switch
  (fixed N, `nodes=1000`), before any other training comparison.
- **3.15 and 3.18** one-generation screens of `--late-keep` (at equal
  samples) and `--mask-illegal-policy` against the base recipe
  (`screen-3.15-3.18`; 3.15 is also screened inside 3.11's campaign).
- **3.8** old vs new input (its "Done when").
- **3.11** a campaign run with its preset, with 3.15 and 3.16 screened
  inside it.
- **Champion decision:** `v35c-gen115` vs `v35b-gen75`, `movetime=100`,
  balanced suite, both with tablebases, 600 pairs, fixed N (screened
  +59.3 at `nodes=1000`, 2026-10-06).
- **1.12** the book and clock portrait, with the `ab-nnue` trigger
  (machine idle).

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

1. **Code for 3.11, 3.8 and 3.14.** No machine time; their
   measurements join the batch. (3.10 closed 2026-10-05, see §3.)
2. **The final measurement batch** above, training items in this order:
   3.14 first (it changes how every later network is trained), then 3.8
   (it changes the data every later item trains on), then the 3.11
   campaign with 3.15 and 3.16 inside it.
3. **3.6's full sweep** (on 3.8's input if it landed, re-checking the
   screen's winner on it) and `tk-engine` choosing the network by budget.
4. **3.17**, then the long controls: 4.3, 1.1's time anchors,
   4.6, then 4.5.
5. §5's round-sizing, §6 and §8 opportunistically.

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
| 2.2 | Long time controls | 4.6 |
| 2.3 | YAML reproducibility | §6 |
| 2.4 | Tablebase hit-rate | §6 |
| 3 | Waiting on Gonza | §7 |
| 4.1 / 4.2 | English migration / delete what lost | 8.1 / 8.2 |
| 5 | Out of scope | §9 |
