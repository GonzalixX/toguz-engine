# Review: state of the engine and where the effort goes (2026-09-20)

Written at Gonza's request as an honest, external-style review against
the one goal that matters: **the strongest engine for this game at every
time control**, measured with what the project can measure itself
(external opponents are scarce, see `docs/external-contenders.md`),
costed in *agentic* effort, and informed by where chess and Go engines
actually got their strength. `docs/roadmap.md` was rewritten from this
document the same day; the roadmap holds the order, this holds the
argument.

Sources read: `docs/history/project-brief.md`, every ADR, the phase plans, the three
live plans, `experiments/az-training.md`, `experiments/ELO.md`,
`benches/RESULTS.md`, and the code of `tk-search::mcts`, `tk-net`,
`tk-nnue`, `tk-agents::az` and `bins/tk-selfplay`.

## Verdict

The *laboratory* is in a state very few engines of this size reach: a
rules core verified by perft to depth 11, a pair-based pentanomial arena
with a two-stage measurement protocol, negative results logged with their
commands, and an unusually honest record of what was learned. None of
that should change.

The *engine*, measured against the hardware and the state of the art,
is not where the laboratory is:

1. **Both neural evaluators run at roughly a tenth of what the CPU
   allows**, and the slower one is the one that decided the project's
   biggest architectural bet.
2. **The network has been trained with about three hours of machine
   time in total**, with three known defects in the training signal
   that nobody has corrected.
3. **Long time controls are structurally unaddressed**: no tree reuse,
   one thread, and a node arena that exhausts the machine's RAM after
   about a minute of search.
4. The roadmap was spending effort on second-order items (cross-game
   batching queue, ORT thread grids, adjudication analysis, YAML configs,
   translation) while the three above were absent from it.

Everything below is either a number from the repository or an arithmetic
estimate on the hardware, labelled as which.

## 1. Inference is an order of magnitude below the hardware

**Measured.** `tk_nnue::quant::QuantizedNetwork` does 138,784
multiply-accumulates per leaf in **24 µs** (`benches/RESULTS.md`,
2026-09-16): 0.17 ns per MAC, scalar `i16 × i16 → i32`, compiled for
baseline `x86-64` (SSE2), no `target-cpu`, in a crate with
`#![forbid(unsafe_code)]`. `ab-nnue` therefore searches at **72k nodes/s**
against 10M for `ab-classic`. The `az` network (129,547 parameters)
costs about **9 µs per evaluated leaf** through ONNX Runtime with batches
of 2-9 (`benches/RESULTS.md`, 2026-09-20).

**Estimate.** The reference CPU is a Zen 4 (Ryzen 7 8845HS) with AVX2 and
AVX-512 VNNI. An `i16` dot product with AVX2 does 16 lanes per
instruction on two ports; 138k MACs is on the order of 4-5k instructions,
**1-2 µs** per NNUE leaf. The `az` network's weights (516 KB in `f32`)
fit in L2; a hand-written `f32` forward pass is **2-4 µs** per single
position, and `i8`/`i16` quantisation would take it under 2 µs. ONNX
Runtime's fixed per-call cost, amortised over a batch of ~4, is a
large fraction of today's 9 µs.

**Consequences, in order of importance.**

- **The `ab-nnue` line was sidelined on a measurement biased by the
  implementation.** `az` beats `ab-nnue` by +131.6 Elo at `movetime=100`
  (`experiments/log/2026-09-18-phase7-blockE-three-publishable-measurements.md`
  Block E). `ab-nnue` in that match ran 15-25× below reachable
  speed: about four doublings. Alpha-beta gains 50-80 Elo per doubling
  at these depths, so +200-300 Elo is on the table for the classical
  line, more than the current gap. Chess is the precedent: Stockfish
  (alpha-beta + NNUE) beats Leela on CPU at short and medium controls,
  and this game — deterministic, tactical, branching ≤ 9, one capture
  swinging 10+ stones — is the kind of game where deep alpha-beta thrives
  (Kalah was solved with MTD(f)). This does not say the alpha-beta line
  wins. It says the decision to drop it (roadmap §5 before this review)
  was taken on a rigged comparison, and finding out costs little.
- **For `az`, taking ORT out of the hot path** is worth an estimated 2-4×
  in simulations per second, i.e. **+60-120 Elo at every time control**
  at the +60 Elo per doubling slope measured on 2026-09-20, plus self-play
  cheaper by the same factor. It also removes the `Mutex<Session>` that
  blocks threading, keeps the arena's determinism (one session per game
  is no longer a cost), and **makes the cross-game evaluation queue
  (former roadmap 1.8) unnecessary**: that queue speeds up experiments,
  not the engine in a real game, and it was going to cost the
  identical-games invariant.
- **The first step is free**: `-C target-cpu=x86-64-v3` in
  `.cargo/config.toml` lets LLVM autovectorise the `i16` loops, and the
  existing `nnue`, `search_nnue` and `mcts_gumbel_time_budget` benches
  give the number the same afternoon. Explicit SIMD afterwards is the
  one measured hot spot brief §8 allows `unsafe` for — lifting
  `forbid(unsafe_code)` in `tk-nnue` is Gonza's call — or `std::simd`.

## 2. Training is tiny, and three defects in the signal are known

**Measured.** The Phase 7 loop ran eight rounds in 3 h 45 min including
gates; self-play is ~6 min per generation, ~1.9M positions each, replay
window of 2, so each network trained on ~3.8M positions for 48 epochs
(`experiments/log/2026-09-18-phase7-blockD-generational-loop-gate.md`
Block D, `experiments/az-p7-campaign-kazakh.csv`). Campaign 1
before it: fifteen generations of the same order. KataGo and Leela are
orders of magnitude beyond this, and here a generation costs minutes.

**The "plateau" is not demonstrated.** The gate is an SPRT `[0, 20]`
with a declared stopping rule of two consecutive rejections. That gate
**rejects +10 Elo per generation by design** (ADR 0019 D2 calls the dead
zone deliberate). Ten such generations are +100 Elo discarded. Neither
KataGo nor Leela gates candidates at all; AlphaGo Zero's 55% gate was
dropped in AlphaZero. ADR 0019 D7's real point — never crown the maximum
of N noisy estimates — survives with an asymmetric gate that only rejects
a candidate clearly worse than the champion.

**Three known defects.**

- **The value target is the pure game result** (`w_result = 1.0`). The
  search's own root value is written to every `.tkds` v2 record
  (`root_value`) and **no line of `train_az.py` reads it**
  (`docs/plans/training-campaign.md` §2(d)). Leela and KataGo both mix
  the result with the search value; it is the cheapest lever in the
  project and the data is already on disk.
- **The four random opening plies are never recorded**
  (`bins/tk-selfplay/src/selfplay.rs`, test
  `opening_plies_are_never_recorded_and_add_position_diversity`). The
  network never sees the starting position or plies 1-3. That is why the
  opening book measures **+372 Elo** over the bare network when a chess
  book is worth +20-50: not a strong book, a hole in the engine, and an
  opponent that leaves the book early lands on the raw network. The
  training monitor already shows it — the opening bin has the worst
  policy loss in every round (`az-training.md`, technical debt §3).
  Randomising openings in a fraction of games and recording from ply 0
  in the rest is a small change.
- **Replay window of 2 by RAM** and **64 self-play simulations** fixed on
  a 60-pair measurement with a ±90 Elo interval (`az-training.md` Round
  6): "≈ 0" there means "not +300", nothing more.

**What this implies.** Fix the value target and the openings, then run a
long *unattended* campaign — thirty to fifty generations overnight with a
reject-only-if-worse gate and a fixed-N stage-2 decision every ten
generations — before spending a single session on a bigger network. A
bigger network is measured at fixed nodes **and** at equal time, never
one alone (ADR 0019 addendum 2026-09-20).

## 3. Long time controls have three structural holes

Everything on the Elo ladder is measured at 100 ms except the Phase 5
curve (up to 2 s, 16-60 pairs). For the stated goal, three facts in the
code matter more than any measurement taken so far:

- **No tree reuse between moves** (`crates/tk-agents/src/az.rs:77`, "the
  Gumbel tree is not reused between moves"). Leela and KataGo reuse it,
  and the fraction of visits recovered grows with the control.
- **One search thread on a 16-thread machine.** Former roadmap 1.1 was
  demoted because "inference is still 93% of search time". That
  criterion is wrong: 93% inside a *shared* `Mutex<Session>` is what
  stops threads from scaling; with per-thread in-process inference, eight
  threads are about three doublings, around **+150 Elo in a single game
  under a clock**, which is exactly where the goal lives.
- **Memory.** A node is **232 bytes** (`e5c40ad`), a simulation adds
  about 7 nodes, and a single search runs ~150k simulations/s: about
  **240 MB/s**. The machine's 15.3 GB are gone in roughly a minute of
  search per move. **No control above ~30 s per move works today**,
  independently of how strong the network is. The node can shrink to
  about 100 bytes without `unsafe` (children as `[u32; 9]` plus
  `[Move; 9]`, parent as `u32`), and the search needs a policy at the
  cap other than growing the `Vec`.

**And the one measurement that should precede all of it**: `az` at
budget 2T against `az` at budget T for T = 100, 400, 1600, 6400 ms. The
slope at 100 ms is +60 Elo per doubling. Where it flattens is the ceiling
to attack — Gumbel schedule, memory, saturation of the network — and it
costs three or four machine-hours with the arena's threads. It is not in
the roadmap and it is the cheapest information the project can buy.

Also relevant at long controls: **Q5**, the repetition rule that is not
implemented; a strong engine under a long clock is the one most likely
to find a cycle.

## 4. Endgame tablebases: frozen is right

`kazakh` `s = 0..7` of 162 stones, +6.5 and +16.5 Elo without
significance, 9.7 GB on disk, RAM-bound at layer 8. Publishable and the
project's original scientific contribution; for strength, sunk cost. The
roadmap already freezes them. Keep it that way and spend nothing on
expansion.

## 5. Process

What works: the measurement protocol, the negative-results log, the
discipline of declaring designs before data. What costs: 13,500 lines of
documentation against 49,000 of code, `experiments/ELO.md` at 3,763 lines
with no one-screen table of the current champion against each rival at
several controls, and a roadmap that re-costed the same items several
times in one day. For a project run by agents, the scarce resource is the
coordinator's attention, not machine time: prefer long unattended runs
(overnight campaigns, long matches) over many short interactive
measurements, and keep the state of the engine on one screen.

One data-hygiene item found on the way: Phase 7 generation 8 is recorded
with **100 pairs** in `experiments/az-p7-campaign-kazakh.csv` and its
JSON, and had been recorded with **431** in
`experiments/log/2026-09-18-phase7-blockD-generational-loop-gate.md`
Block D and `docs/history/fase-7.md` — fixed 2026-09-20 to 100, the
JSON/CSV figure, in both prose locations.

## What was not verified

The speed factors in §1 and §3 are arithmetic on the hardware, not
measurements. The `target-cpu` step turns them into data in an afternoon,
and nothing else in this review should be scheduled as if they were
already true.
