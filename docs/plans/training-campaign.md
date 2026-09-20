# Plan: the next training campaign (roadmap §3, formerly item 1.4)

Written 2026-09-20, after the day's speed work. Status: plan, not started.
**Roadmap rewritten later the same day** (`docs/reviews/2026-09-20-engine-review.md`):
the sub-items below are now roadmap 3.1 (value target), 3.2 (record the
opening, new), 3.3 (long unattended campaign, new), 3.4 (replay window),
3.5 (self-play simulations) and 3.6 (bigger network); the equivalence
fixture of §2(a) is a precondition shared with roadmap 2.1. Item numbers
cited in the body are the old ones.

The champion `az-p7-gen6` is a 237→256→256 perceptron with three heads,
about 130k parameters. This is the item that changes the model rather than
how fast it runs, and it is the only remaining one measured in days.

---

## 1. What changed today, and why it matters here

Three speedups landed, all measured:

| Change | Effect | Neutral? |
| --- | --- | --- |
| Batched inference | 2.0-2.2x; self-play 1.81x | yes, byte-identical datasets |
| One intra-op ONNX thread per session | 2.1x | yes, verified at fixed nodes |
| Sizing the last round to the clock | waste 28.2% → ~0% | **no**, changes the move |

Self-play generation — the bottleneck the brief §6 named — is now several
times cheaper than it was yesterday. **That is the whole reason this item
waited behind 1.2.** A campaign that was priced against yesterday's
generation cost should be re-priced before it is planned in detail, and the
first thing to do is measure the new cost per generation rather than
assume it.

Two of the three speedups are also *strength* gains at equal time
(+59.6 Elo each), which matters for a different reason: the self-play
opponent is the network itself, so stronger and faster self-play produces
better-labelled data per hour on both counts.

## 2. Status of the four sub-items, checked 2026-09-20

**(a) PyTorch↔`ort` numerical equivalence test — not done, and it is the
precondition for everything else.** There is no test that the network
PyTorch trains and the network `ort` runs agree. Phase 4 has the analogous
thing for NNUE (`crates/tk-nnue/tests/correspondence.rs`, 300 real cases
from PyTorch), and ADR 0016's 2026-09-18 addendum §2 already records that
Phase 5 never built its equivalent. Until it exists, **any change to the
architecture risks a silent export bug** that would look like a training
failure. Do this first, before touching width or depth.

**(b) Width/depth sweep — not started.** 512×512, 4 layers, residual
blocks. Under ADR 0019's 2026-09-20 addendum this is a search-quality
question and gets measured at fixed nodes, not at `movetime=`. Note the
interaction with today's work: a larger network changes the batch economics
that item 1.8 rests on, and it is the one thing that could make the GPU
worth revisiting (item 1.8 rules it out at 130k parameters).

**(c) Replay window — capped at 2 generations by 15.3 GB of RAM**
(`python/az/dataset.py`), where the roadmap wants 4-8 loaded from disk in
batches. Unchanged.

**(d) Mixing search value into the value target — confirmed unread.**
`train_az.py`'s value target is
`(1 - w_result)·margin_normalized + w_result·target_result` with
`w_result = 1.0` adopted, i.e. **pure game outcome**. The `.tkds` v2
`root_value` field is written by self-play and no line of `train_az.py`
reads it (grepped). This is the cheapest of the four to try and the one
with the clearest prior: a value head trained only on the final result
learns from a very noisy label, and the search's own root value is a
lower-variance estimate of the same quantity. Phase 4 already learned this
lesson once in the opposite direction — ADR 0015's `w_result` history is
the record of it.

## 3. Order, and why

1. **(a) The equivalence test.** Cheap, and it is the safety net. Nothing
   else in this item should start without it.
2. **Re-measure the cost of one generation** with today's engine. Every
   decision below is a budget decision, and the budget changed by a large
   factor this morning.
3. **(d) The value target.** One training run against the current
   architecture, no new infrastructure, and the data it needs is already
   on disk and unused. If it works it improves every later generation,
   including the bigger networks of (b).
4. **(b) The width/depth sweep**, now with a safety net and a better value
   target.
5. **(c) The replay window**, which is an infrastructure change (disk-backed
   batching) and pays off most once (b) has made generations expensive
   again.

## 4. How it gets measured

- **Network quality: at fixed nodes.** ADR 0019's 2026-09-20 addendum. A
  bigger network is slower per simulation, so `movetime=` would conflate
  "better network" with "fewer simulations" — exactly the confusion that
  addendum exists to prevent. Measure quality at fixed nodes, speed on the
  bench, and only then the product under a clock.
- **Champion selection: unchanged**, ADR 0019's stage-2 criterion
  (`elo_ci95[0] > 0` against `az-p7-gen6`).
- **The Elo-by-generation curve** regenerated via `python/plots`.

## 5. What this plan does not decide

- The self-play visit count per move, which trades label quality against
  games per hour. It is in roadmap 1.3's entry as belonging here, and it
  has never been swept. KataGo uses 600 visits with playout-cap
  randomization; this project uses 32 simulations with the anytime
  schedule. Those are not comparable numbers, and the gap is large enough
  that it deserves its own measurement rather than a guess.
- Whether to adopt KataGo's approach to decided positions in self-play —
  keep playing with reduced visits and a 0.1 training weight, rather than
  resigning — which the 2026-09-20 research found is what they do and why
  (cutting biases the data: the network never sees won endgames). That is
  roadmap 1.9's territory and needs the per-move evaluations that are not
  recorded yet.
