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
- **Cut 2026-10-07 (Gonza: shorten the remaining ~3 days of the batch
  without losing quality).** With 8 nets a budget has 28 pairings, and a
  512k pairing costs ~2 h, so the remainder was ~80 h, not the ~20 h
  projected earlier. Budgets >= 64000 now play only the champion lineage
  `v34-gen60`, `v35b-gen75`, `v35c-gen115`, `fb311c-gen10` (6 pairings per
  budget); 1000 and 8000 keep all 8 nets. Resume skips
  existing result files by name; the new seed formula equals the old one for a
  fixed net list, but about half of the 1k/8k files carry seeds of the shorter
  6- and 7-net lists they were played with (and at 1000 two pairings share
  K=6106); the results stay valid as fixed-N matches (checked for `v34-gen60` vs
  `v35b-gen75` and vs `v35c-gen115` at 64000). The 64000 results already
  played outside the lineage (`v34-gen60` vs `az-p7-gen6`, `fb38-new407`,
  `v31-mix075`, `v33-gen30`) stay on disk but out of the joint rating. Why:
  the question is whether the ranking changes with the budget; the older
  nets are rated at 1k and 8k. Knobs: `PANEL_LONG_FROM`, `PANEL_NETS_LONG`
  (`experiments/batch/config.sh`).
- **Done when.** `v34-gen60`, `v33-gen30`, `v31-mix075`, `az-p7-gen6`
  rated jointly at 1000 and 8000 nodes, and the champion lineage at all four
  budgets, on the 1.10 suite; `ELO.md` shows
  that table. The joint rating is fit separately per opening set (the
  1.10 suite vs `--opening-plies 8`): the two are different scales and
  are never chained into one figure.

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

### 1.13 Re-balance the suite for today's champion (P2, S; after the final batch)

Found 2026-10-06 in the 1.12 portrait at `movetime=100` (200 pairs per
rival): the champion `fb311c-gen10` lost 7 of 400 games to `ab-classic`
and 2 to `ab-nnue`, every one in a pair it split 1-1 (pentanomial
[0, 0, 7, 7, 186] and [0, 0, 2, 10, 188]: no pair lost). In each, the side
that held the good half of the opening won, sometimes by a lot (102:60,
44:118): the opening, not the rival, decided the game. Suite pairs vs
`ab-classic` 10, 14, 151, 157, 168, 175, 191 and vs `ab-nnue` 36, 38
(`[Pair]` indices of that run). The games file
(`experiments/results/2026-10-05-fb-1.12-portrait-movetime100.tkn`) lives on
the training machine and is not versioned (git ignores `.tkn`), so the
openings, as in each game's `[Opening]` tag, are listed here:

| Rival | Pair | Opening |
| --- | --- | --- |
| `ab-classic` | 10 | 87 11 21 45 45 45 45 89 |
| `ab-classic` | 14 | 76 87 88 23 12 57 36 |
| `ab-classic` | 151 | 65 76 44 12 91 92 91 36x 81 58 |
| `ab-classic` | 157 | 19 76 12 88 35 11x 58x 35 34 |
| `ab-classic` | 168 | 19 19 66 67 91 13 45 37 24 |
| `ab-classic` | 175 | 43 87 22 54 23 77 |
| `ab-classic` | 191 | 43 98 56 87 69 56 47 81 73 |
| `ab-nnue` | 36 | 76 33 65 12 91 56 54 |
| `ab-nnue` | 38 | 19 87 56 99 69 45x 36x 13 |

The
suite was balanced by `v34-gen60`'s value at 20,000 nodes; for a net
~500 Elo stronger some ~3-4 % of those openings are already decided.
Pairing cancels it, so no figure is wrong, but such an opening only adds
a 1-1 pair and dilutes the signal. **Done when:** the suite's openings
are re-scored with the current champion (deep search, both sides), the
decided ones replaced, and the old and new suites compared like 1.10
did (signal-to-noise). A new suite is a new Elo scale: never chained with
the old one (ADR 0019 addendum 2026-09-28).

### 1.14 MCTS terminal value scale (P0, S; decision in the batch's last clock block)

Raised by Gonza 2026-10-07. In the MCTS tree
(`crates/tk-search/src/mcts/node.rs`, `outcome_value` / `margin_value`) a
real terminal position is valued `margin_for_mover / 162` (a win by 4
stones is +0.025), while network leaves are in result scale (the value head
trains on the game result, `w_result = 1`, about ±1) and tablebase-probed
leaves are already ±1/0 (`crates/tk-agents/src/net_eval.rs` converts the
probe's score to its sign). In the unproven part of the tree, finishing a
won game looks much worse than continuing it; the MCTS-Solver (ADR 0016
addendum 2026-09-24) only fixes it once a win is proven.

- **Training implication.** The value target is 75 % root value
  (`--value-mix 0.75`), so late-game root values are pulled towards
  `margin / 162`. If the fix is adopted, self-play data from then on carries
  result-valued terminals; the existing datasets and nets do not.
- **Under measurement.** Branch `fix-terminal-value-result`: a temporary
  `az` option `terminal=margin|result` (default `result`; plain `uct` and
  its rollouts untouched). Screening, `nodes=1000`, 600 pairs, balanced
  suite: `terminal=result` over `terminal=margin` **+13.9 [−0.1, +27.9]**,
  pentanomial [56, 32, 400, 32, 80]. At 1000 nodes few terminals are
  reached. Record:
  `experiments/log/2026-10-07-mcts-terminal-value-screen.md`.
- **Done when.** `terminal=result` vs `terminal=margin` decided at
  `movetime=100` (machine alone, balanced suite, fixed N, no `--sprt`), run
  in the final batch's last clock block; then the loser is deleted (the
  option, and the margin path if `result` wins), with an ADR 0016 addendum
  and this item removed. If adopted, note in the next campaign's record that
  its data uses result-valued terminals.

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
- **Confirmation cut 2026-10-07.** `confirm-4.7` runs `c180k` and `c750k`
  only: `cell11` (the 1.1 750k cell with `az-p7-gen6`, ~20 h at 100 pairs)
  is dropped, since it measures an obsolete 237 net (see 1.1). A watcher
  (`experiments/batch/runs/confirm-4.7/stop-after-c750k.sh`) stops the step
  once `c750k` has a result. Partial, screening scale (the scale is decided
  in the record): `c180k`, `fb311c-gen10` `c_base=2000` vs `c_base=1e12` at
  `nodes=180000`, 150 pairs: +68.0 [+32.7, +104.8], pentanomial
  [16, 7, 73, 11, 43] (binary built at 9072bd0, with #57 threads and #58's
  in-tree repetition fix). `c750k` is running. **The 4.7 record is pending**
  until it ends.
- **Done when.** Fixed-N screen at both budgets (done), then the champion's
  180k and 750k confirmation (`c180k`, `c750k`; the 1.1 750k re-run with
  `az-p7-gen6` is dropped).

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

Status 2026-10-07 (1.12 and 3.6's `movetime=1600` cell closed: the book is
out, `ab-nnue` stays parked, the residual net ties at 1600 ms; the batch's
remaining steps are `panel-1.11`, `confirm-4.7` and `threads-4.3`). Status
2026-10-06 (3.11 and 3.16 closed today: the campaign preset is not
adopted and the control campaign's `fb311c-gen10` is the champion, +197.9
[+177.1, +220.0] over `v35c-gen115` at `movetime=100`; 3.14, 3.15 and 3.18 closed today: the margin-loss preset is
the default loss, +18.3 at `nodes=1000`; the illegal-pit policy mask is always
on; `--late-keep` not adopted, see §3 Closed; 3.8 closed: the 407-wide input
is adopted, +167.3 at `nodes=1000`, +182.8 at `movetime=100`; `v35c-gen115`
was champion for part of the day, superseded by `fb311c-gen10`). Status 2026-10-05: closed since the 2026-09-27 order was written: 1.10
(balanced suite), 3.5 (`v35b-gen75` champion), 3.7 (EMA), 4.7 (`c_base =
2000` adopted), Q5 (ADR 0023), 1.11's tooling and 3.6's size screen;
3.9, 3.12, 3.13 and 4.4 were cut on 2026-09-28 (§9).

**The final measurement batch.** Several closings above left their
confirming runs for one batch on the training machine (the only one with
the GPU, the tablebases and a machine idle enough for clocks). It is,
in full:

- **1.11** the panel run (`experiments/panel.sh`) with the joint rating;
  `v35b-gen75`, `v35c-gen115`, `fb38-new407` and `fb311c-gen10` join the
  networks its "Done when" lists. Cut 2026-10-07: budgets >= 64000 play only
  the champion lineage (6 pairings per budget instead of 28).
- **4.7** the `c_base` confirmation at 180k and 750k simulations with the
  champion (cut 2026-10-07: the 1.1 750k cell re-run, `cell11`, is dropped;
  1.1's curve is to be re-measured with the current champion later). The
  record is pending: `c180k` is in, `c750k` is running.
- **1.14** (P0) the MCTS terminal-value scale: `terminal=result` vs
  `terminal=margin` at `movetime=100`, in the batch's last clock block
  (screen +13.9 [−0.1, +27.9] at `nodes=1000`).
- **3.11** (with 3.16) — done 2026-10-06, preset not adopted (§3 Closed).
- **Champion decision — done 2026-10-06:** `v35c-gen115` beat `v35b-gen75`
  by +62.3 [+44.0, +81.0] at `movetime=100` (balanced suite, both with
  tablebases, 600 pairs, fixed N;
  `experiments/log/2026-10-06-champion-v35c-gen115.md`), and the same day
  **`fb311c-gen10`** (407 wide, the 3.11 control campaign) beat `v35c-gen115`
  by +197.9 [+177.1, +220.0] under the same protocol. New champion
  (`experiments/log/2026-10-06-champion-fb311c-gen10.md`).
- **3.6's `movetime=1600` cell** and **1.12's book and clock portrait**
  (with the `ab-nnue` trigger) — done 2026-10-06/07: residual over MLP
  +8.7 [−16.5, +33.9] (a tie, §3.6); the book −292.9 [−339.3, −253.8], the
  champion plays without it, and `ab-nnue` is +636 to +684 Elo behind at
  100 and 20 ms, trigger not fired (§1.12;
  `experiments/log/2026-10-07-roadmap-3.6-movetime1600.md`,
  `experiments/log/2026-10-07-roadmap-1.12-book-and-portrait.md`).
- **4.3** threads for a single game: step `threads-4.3` (the fixed-node
  TKN-exactness check against a `threads=1` reference, the `mcts_gumbel_threads`
  bench, and `threads=8` against `threads=1` at `movetime=1000` and
  `movetime=100`; `CELLS="sanity bench m1000-t8 m100-t8 cap-t8"`, cut
  2026-10-07; machine alone, about 8 h).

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

1. (Code for 3.11 and its campaign: closed 2026-10-06, see §3.)
2. **The final measurement batch** above, training items in this order:
   3.14, 3.15 and 3.18 are done (2026-10-06; the 3.14 preset is the default
   loss and the policy mask is always on for everything below;
   `experiments/log/2026-10-06-roadmap-3.14-margin-loss.md`,
   `experiments/log/2026-10-06-roadmap-3.15-3.18-screens.md`), 3.8 is
   done too (2026-10-06; the 407-wide input is what everything below trains
   on; `experiments/log/2026-10-06-roadmap-3.8-move-features.md`), and so are
   3.11 and 3.16 (2026-10-06; preset not adopted, the control's `fb311c-gen10`
   is the champion).
3. **1.14** (P0, the terminal-value decision at `movetime=100`; it needs the
   machine alone, so it goes in the batch's last clock block, and it changes
   what self-play records, so it comes before any new campaign).
4. **1.13** (P2, re-balance the suite once the batch is done; a new suite
   is a new Elo scale, so it goes in before 3.6's full sweep).
5. **3.6's full sweep** (on 3.8's 407-wide input, re-checking the
   screen's winner on it) and `tk-engine` choosing the network by budget.
6. **3.17**, then the long controls: 4.3, 1.1's time anchors,
   4.6, then 4.5.
7. §5's round-sizing, §6 and §8 opportunistically.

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
