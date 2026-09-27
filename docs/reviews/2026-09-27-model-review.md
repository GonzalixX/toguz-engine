# Review: where the next Elo comes from (2026-09-27)

Written at Gonza's request as a data-science review of scope, remaining
plan and approach, after campaign v34 crowned `v34-gen60`. The 2026-09-20
review (`2026-09-20-engine-review.md`) fixed the engine's speed and
training-signal defects; most of its items are closed. This one looks at
the model and the data loop. `docs/roadmap.md` was re-ordered from it the
same day: this file holds the argument, the roadmap holds the items.

Everything below is either a figure already in the repository (cited) or
an estimate, labelled as such. Nothing here was measured for this review.

## Verdict

The laboratory is sound and should not change. The model is in the
regime where Elo comes from scaling the data loop and from giving the
network the right representation, and the project is under-invested in
both:

- The network is a 237 → 256 → 256 MLP, ~130k parameters
  (`python/az/model.py`).
- Everything it has learned is ~0.58M games in `v34-gen60`'s training
  lineage (v34's 30 generations × 18,000 plus v33's gen 29/30 seed
  window); ~1.08M across v33+v34, at 64 simulations.
- v34 gained ≈ +77 at `movetime=100` in 30 generations
  (`experiments/log/2026-09-27-roadmap-3.4-v34-warm-start-campaign.md`).
  *Update, same day:* v35a, five more generations of the same recipe,
  screened at +2.0 [−10.1, +14.2] over `v34-gen60` at `nodes=1000`
  (600 pairs, `experiments/results/2026-09-27-v35a-gen65-vs-v34-gen60-n1000.json`):
  the recipe has converged, which strengthens the case below for
  changing it rather than running it longer.
- The GPU (RTX 4060) is used only for training; self-play inference runs
  on the CPU at ~3.5 leaves per `evaluate_batch` call (roadmap 2.1,
  `benches/RESULTS.md`) and takes 52 % of self-play time
  (`experiments/log/2026-09-27-model-review-evidence.md`, quoting
  `experiments/log/v35-sims.log`, untracked).

v34's rise and v35a's flat line together say the same thing: the
recipe, not the number of generations, is what limits the model now. The
levers are representation, throughput, capacity and the training signal.

## 1. The input hides the game's tactics

`tk_nnue::encoding` gives each pit a one-hot count for 0..6, a "7 or more"
bucket, a normalised count, parity and a row flag. In this game the
landing pit of a sowing, whether it captures (even count in an opponent
pit) and whether it makes a tuzdik all depend on the **exact** count
modulo the sowing cycle. At 7 stones or more the MLP only sees a linear
normalised count and has to learn modular arithmetic from it, which small
MLPs do badly. Symptoms consistent with this: policy top-1 0.61, and a
validation loss in the opening (6.15) and middlegame (5.41) far above the
endgame (2.33)
(`experiments/log/2026-09-27-model-review-evidence.md`, quoting
`experiments/log/v36-res3-train.log`, untracked). **Confound**: opening
and middlegame positions also have more stones per pit and more legal
moves than the endgame, which is an easier prediction problem on its own
regardless of encoding; the phase split alone does not separate the two
causes. Roadmap 3.8's first step splits validation loss by whether any
pit holds more than 6 stones, to check the encoding hypothesis
independently of the phase confound before treating it as established.

Proposal: per-move consequence features for the side to move's nine
moves (landing pit, captures and how many, tuzdik created, resulting
kazan delta); the rival's own nine only if that doubled-cost version
wins, aligned with roadmap 3.8. They cost a handful of `make_move` per
evaluation, and they are
this game's counterpart of KataGo's ladder features. Potentially a
large gain, since it would help every network size and every control,
but unproven: the confound above may explain the symptom alone. Gonza
authorised breaking `.tksp` for it on 2026-09-27, asking to weigh effort
against benefit, so roadmap 3.8 is gated on a one-hour Python diagnostic
(step 0) before its M of implementation is spent.

## 2. Self-play throughput is capped by the CPU

The cross-game evaluation queue was parked to keep the
`--threads T == --threads 1` invariant. A different design keeps it:
**lockstep self-play**, where K games advance one simulation step
together and their leaves go to the GPU as one batch in a fixed order. The
batch composition is deterministic, so the games are too (up to the GPU
kernel's own determinism, which has to be pinned and checked).

**Verdict revised (2026-09-27, after the v35 pilot measured the actual
split, not estimated it).** `experiments/log/v35-sims.log` (main
checkout, gitignored; excerpted in
`experiments/log/2026-09-27-model-review-evidence.md`) reports 52 %
inference / 48 % search, with 12 self-play threads on 8 cores / 16
hardware threads (4 spare, not measured as saturated; reference machine,
`experiments/ELO.md` §Reference machine). The Amdahl bound below assumes
the 12-thread figure is representative of a fully loaded run and ignores
whatever ≤ SMT-sized gain (at most ~4/12 more throughput) those spare
threads could still give the CPU side, which would only make the ceiling
looser, not tighter. Amdahl's law caps the achievable speedup from moving
inference to the GPU at 1 / (1 − 0.52) ≈ **2.1×** with today's
~130k-parameter network, not the ">10×" this section first estimated
from leaf-per-call cost alone without accounting for the search-time
share. The real value of this item is not raw throughput today: it is
making a **bigger** network affordable in self-play, since a bigger
network's inference share of that split would otherwise dominate and pay
its cost twice, at play time and in data generation. Roadmap: 3.9 is now
conditional on 3.6's fixed-node size screen — which does not need 3.8,
since it runs on the current encoding with data already on disk —
showing a larger network wins; only then is the GPU bridge worth
building. Play-time inference stays on the CPU, as decided.

## 3. One network cannot be optimal at every control

Jones (2021, *Scaling Scaling Laws with Board Games*) shows training and
test-time compute trade at a stable rate, so the compute-optimal network
size depends on the search budget. The goal is "strongest at every
control": the natural answer is a **family** of 2-3 sizes trained on the
same data, the engine picking by the budget it receives (not by a clock
policy, so engine and time manager stay separate). A small transformer
over the 20 board tokens (18 pits, 2 kazans) is worth one screening
candidate: sowing effects are long-range and circular, which is the bias
attention has and an MLP lacks.

## 4. Cheap training fixes

- **Weight averaging (EMA/SWA).** Generation-to-generation noise is
  visible (gen 45 screened above gens 50 and 55 at 300 pairs). Standard
  near-free Elo in Leela Chess Zero and KataGo.
- **The gate does not filter.** It accepted 29/30 (v33) and 30/30 (v34)
  and costs a 600-pair match per generation. Keep it only as a
  catastrophe detector; train continuously, as AlphaZero and KataGo do.
- **Window that grows with the data**, not fixed at four generations.
- **Tablebases in self-play.** `tk-selfplay` does not use them today, yet
  75 % of validation positions are at ply ≥ 30. Adjudicate at tablebase
  entry and label with the exact result: less compute on solved
  endgames, zero label noise there.
- **Reanalyse** (MuZero): re-label stored positions with the current
  network and a deeper search; pairs naturally with a bigger network.
- **Auxiliary heads** (KataGo): opponent's reply policy, short-horizon
  value targets. Better data efficiency at zero inference cost (the
  heads are dropped at play time). The discounted value target Gonza
  delegated on 2026-09-27 is tested here as one more auxiliary target,
  not as a replacement of the value.

## 5. The long-control plateau is not established

2N vs N at 750k simulations is −13.9 [−53.8, +25.7] on 50 pairs
(`experiments/log/2026-09-25-roadmap-1.1-az-node-scaling.md`): that does
not show saturation, and its upper bound (+25.7) overlaps the 180k cell's
own estimate (+28.7). The log's reading — "at long controls the ceiling
is the network's knowledge, not the search" — is **withdrawn** pending
4.7's sweep below; a 50-pair CI that wide cannot distinguish a plateau
from noise. And `c_puct = 1.5` is a constant (`DEFAULT_C_PUCT`,
`crates/tk-agents/src/az.rs`, fed into the PUCT formula in
`crates/tk-search/src/mcts/searcher.rs`); AlphaZero grows exploration as
`log((1 + N + c_base) / c_base) + c_init`. At hundreds of thousands of
visits a fixed `c_puct` is a plausible cause of a flattening curve. This
constant was already swept (0.75-4.0) at a short control and kept at 1.5
(`experiments/log/2026-09-20-roadmap-1.3-closing-gumbel-sweep.md`); 4.7
differs because it changes the functional form, not just the constant,
and sweeps at long-control node counts (180k, 750k). Sweep it before
concluding that at long controls only the network matters. Then tree
reuse (branch `roadmap-4.1-tree-reuse`) and root-parallel threads are the
cheapest long-control Elo left.

## 6. The instrument wastes most pairs

In the v34 stage-2 decision, 426 of 600 pairs fell in the pentanomial's
middle bin (`12 5 426 25 132`): one win each (or two draws), so in most pairs the
opening and the colour decided and the pair said nothing about the
networks. An opening suite of positions that are moderately unbalanced
but not decided (the UHO idea in computer chess) should cut the pairs per
decision by 2-3× (estimate). Add a joint rating over every network
(maximum-likelihood over all pairings, not chained sums) and a fixed
panel at `nodes=1k/8k/64k/512k` as the cheap proxy for "every control",
with the clock reserved for confirmation.

## 7. What to stop doing

- **The `ab-nnue` line (2.2, 2.3).** `az` was already +131.6 over
  `ab-nnue` with a network three champions ago, and the gap grows with
  time per move (screening on 12-24 pairs with wide intervals: +81 →
  +150 → +232,
  `experiments/log/2026-09-17-champion-network-duel-whole-panel.md`).
  Parked; revival trigger is now concrete (roadmap 1.12): `az` vs
  `ab-nnue` at `movetime=100` and a very short control (e.g.
  `movetime=20`), fixed N, revived if `ab-nnue` is within ~30 Elo of `az`
  at the shorter control.
- Repository health and the time manager stay opportunistic.
