# Roadmap: the strongest engine at every time control

Pending work only. Anything finished is removed from this file; its record
lives in the ADRs, `experiments/ELO.md` and git history.

**Rewritten on 2026-09-20 from the state-of-the-engine review,
`docs/reviews/2026-09-20-engine-review.md`.** That document holds the
argument for the order below; this file holds only the items, their
closing criteria and the order. Items are renumbered; §10 maps the old
numbers cited elsewhere to the new ones. The same review's §5
(repository health) is the source for the reorganisation recorded in
`docs/adr/0022-repository-layout.md`.

**The goal, stated by Gonza on 2026-09-20: the strongest engine for this
game at *every* time control — short, medium, long, and unlimited.** Not
the strongest at `movetime=100`, which is where almost every rung of
`experiments/ELO.md` happens to have been measured.

**Ordering principle.** Elo per unit of *agentic* effort, at every
control, with machine time treated as cheap (a self-play generation costs
minutes, a 300-pair match under an hour) and the coordinator's attention
as the scarce resource. Long unattended runs beat many short interactive
measurements. Measurement rules are ADR 0019 and its 2026-09-20 addenda:
search quality at fixed nodes, speed on the bench, strength under a clock,
and only fixed-N figures enter `ELO.md`.

**Effort:** **S** = one session, **M** = several, **L** = warrants its own
plan and closing criteria.

---

## 1. Measure first

### 1.1 The time-scaling curve of `az` (S, mostly machine time)

- **What.** `az` at budget 2T against `az` at budget T, same network,
  same binary, for T = 100, 400, 1600, 6400 ms. Fixed N, no `--sprt`,
  100-300 pairs per cell (fewer at the long end, and say so).
- **Why.** Cheapest information for the stated goal: where the +60
  Elo/doubling slope flattens is the ceiling to attack. Full argument:
  the review §3.
- **Caution.** At 6.4 s a single search reserves on the order of 1.5 GB
  (§4.2); do not run twelve of them at once. `--threads 4` or fewer for
  that cell, and record the machine's load per ADR 0019's third addendum.
- **Done when.** A four-row table in `ELO.md`, and this item's entry
  replaced by a one-line pointer to it. Whatever it shows re-orders §4.

### 1.2 `target-cpu` and the inference benches (S)

- **What.** Add `-C target-cpu=x86-64-v3` (AVX2, safe on the CI runners
  and on the reference machine; `native` is not reproducible) through
  `.cargo/config.toml`, and run the existing benches before and after:
  `nnue`, `search_nnue`, `mcts_gumbel_time_budget`, and `movegen` as a
  control.
- **Why.** Both neural evaluators run scalar code on baseline `x86-64`;
  autovectorisation alone may return a large factor. Full argument: the
  review §1.
- **Done when.** `benches/RESULTS.md` records the before/after for every
  group, the flag is adopted or rejected on that evidence, and the
  perft/fixed-node tests confirm results are unchanged.

---

## 2. Speed of the neural evaluation

### 2.1 In-process inference for the `az` network, ORT out of the hot path (M)

- **What.** A forward pass written in Rust for the 237→256→256 trunk and
  its three heads, loading weights the training exports (a `safetensors`
  export next to the ONNX one in `python/az/export.py`; the crate is
  already a dependency of `tk-nnue`). `f32` first; `i16`/`i8`
  quantisation afterwards on the same pattern as `tk_nnue::quant`, only if
  the `f32` version is measured and adopted. The batch API of
  `LeafEvaluator` stays.
- **Why.** Estimated 2-4× simulations per second, +60-120 Elo at every
  control by the measured slope, and it unblocks 4.3 and parks §9's
  evaluation queue. Full argument: the review §1.
- **Precondition, and it is the same test §3.6 needs.** A PyTorch↔Rust
  numerical equivalence fixture (same `input`, `1e-5` tolerance; Phase 4
  has the model in `crates/tk-nnue/tests/correspondence.rs`).
- **Done when.** Fixed-node datasets byte-identical (or within a declared
  tolerance) against the ORT path, simulations/s per regime in
  `benches/RESULTS.md`, an equal-time match in `ELO.md`, and `ort` removed
  from the workspace in the same commit (ADR 0021 D7; ADR 0016 D3 gets an
  addendum).

### 2.2 Vectorised NNUE (S after 1.2, then M)

- **What.** Whatever 1.2 leaves on the table: restructure the `i16`
  accumulation so LLVM vectorises it, then explicit SIMD if 1.2's
  measurement still leaves a gap. Decided 2026-09-20 (`docs/adr/0015-nnue.md`
  dated addendum): the one measured hot spot brief §8 allows `unsafe`
  for is `Layer::dot`, stable intrinsics only (no nightly, no
  `std::simd`); the workspace lint moves `unsafe_code` from `forbid` to
  `deny`, `tk-nnue`'s crate root moves from `#![forbid(unsafe_code)]` to
  `#![deny(unsafe_code)]`, `#[allow(unsafe_code)]` goes on `Layer::dot`
  only, `#![forbid(unsafe_code)]` unchanged in every other crate.
- **Target.** ≤ 3 µs per leaf; `search_nnue` above 1M nodes/s.
- **Done when.** `benches/RESULTS.md` before/after, `correspondence.rs`
  still green.

### 2.3 Re-measure `ab-nnue` against `az` at equal time (S, machine)

- **What.** After 2.1 and 2.2: `ab-nnue` vs `az` at `movetime=100`,
  `1000` and `5000`, fixed N.
- **Why.** `ab-nnue` was measured 15-25× below reachable speed, so the
  earlier "`ab`-only work is out of scope" call turns conditional on this
  re-measurement. Full argument: the review §1.
- **If `ab-nnue` is competitive.** Retrain the NNUE on `az` self-play
  data (labels from a stronger source than `ab-classic` at fixed depth),
  and Lazy SMP comes back from §9.

---

## 3. Training

Plan and sub-item detail: `docs/plans/training-campaign.md` (its status
line points here).

### 3.1 Mix the search value into the value target — done 2026-09-26

`train_az.py --value-mix 0.75` (value target `0.25·z + 0.75·q`) over a
regenerated two-generation window of the champion: `v31-mix075`, +26.1
[+12.1, +40.2] over `az-p7-gen6` at `movetime=100` (600 pairs), new
champion; λ = 0.5 gave +18.3, the λ = 0 control −7 in screening. Record:
`experiments/log/2026-09-25-roadmap-3.1-value-mix.md`. Follow-up: the
opening book's value for this net under a clock (≈0 at `nodes=1000`).

### 3.2 Record the opening — measured 2026-09-26, not adopted

`tk-selfplay --opening-fraction 0.5` (half the games from the initial
position, recorded from ply 0) cut the opening-bin loss 9.26 → 3.72 but
bought no strength over the same training without it (−22.6 Elo
[−45.2, −0.2] at `--opening-plies 2`, −6.1 at 1, +0 at 8). The gap it
targeted is closed by 3.1 instead: at `--opening-plies 2` the book is
worth +32 to the champion, −6 to `v31-mix075`, −34 to the 3.2 candidate.
The branch was not merged (ADR 0021 D7). Record:
`experiments/log/2026-09-26-roadmap-3.2-record-opening.md`.

### 3.3 A long unattended campaign (M, machine time overnight)

- **What.** Thirty to fifty generations without stopping, self-play
  always with the current champion (ADR 0019 D7 keeps that), and a gate
  that **rejects only a candidate clearly worse** (SPRT with
  `elo0 = −20, elo1 = 0`, reject on H0) instead of requiring a proven
  +20. Stage-2 decision at fixed N against `az-p7-gen6` every ten
  generations.
- **Why.** The current gate rejects +10 Elo per generation by design; the
  "plateau" at generation 7-8 is not demonstrated. Full argument: the
  review §2. The asymmetric gate above is decided, 2026-09-20
  (`docs/adr/0019-protocolo-de-medicion-y-seleccion-de-modelo.md`
  dated addendum).
- **Depends on.** 3.1 and 3.2 first; 2.1 makes every generation cheaper
  but is not a hard dependency.

### 3.4 Replay window of 4-8 generations (M)

Disk-backed batching in `python/az/dataset.py`; today capped at 2 by
RAM. Pays most once 3.3 is producing generations.

### 3.5 Self-play simulations, re-measured (S, machine)

64 vs 128 was fixed on 60 pairs with a ±90 Elo interval. Repeat at the
protocol's sample after 3.1 and 3.2; also try KataGo's playout-cap
randomisation if 128 wins.

### 3.6 A bigger network (M-L)

Width/depth sweep (512×512, 4 layers, residual), **only after** 2.1 and
3.1-3.3, and measured at fixed nodes **and** at equal time, never one
alone. Needs the equivalence fixture of 2.1. Absorbs former item 1.4.

---

## 4. Long time controls

### 4.1 Reuse the tree between moves (S-M)

- **What.** Keep the subtree of the move played (and the opponent's
  reply) as the next search's root. Gumbel noise and the candidate
  selection are redrawn at the new root; only visit statistics carry
  over. `crates/tk-agents/src/az.rs` states the tree is not reused today.
- **Done when.** Equal-time match; effective visits per move reported at
  two controls.

### 4.2 A smaller node and a policy at the memory cap (M)

- **What.** `Node` is 232 bytes; ~7 nodes per simulation at ~150k
  simulations/s is ~240 MB/s, so a single search exhausts 15.3 GB in
  about a minute. Shrink to ~100 bytes without `unsafe` (`[u32; 9]`
  children, `[Move; 9]`, `u32` parent), and decide what the search does
  at the cap — stop expanding, or return — instead of growing the `Vec`
  into swap.
- **Done when.** `size_of::<Node>` recorded, a 60 s single search runs
  inside the RAM budget, and the 6.4 s cell of 1.1 is re-run with
  `--threads 12`.

### 4.3 Threads for a single game (M-L)

- **What.** Root-parallel over the sequential-halving candidates first
  (each thread one candidate's simulations; deterministic by
  construction), measured for 1, 2, 4, 8 threads with
  `mcts_gumbel_time_budget`; leaf-parallel with virtual loss only if
  root-parallel flattens at the last halving steps (2 candidates).
  `Threads=N` through TKP.
- **Why.** The earlier demotion only holds with a shared `Mutex<Session>`;
  after 2.1, ~+150 Elo in a single game under a clock. Full argument: the
  review §3.
- **Depends on.** 2.1.

### 4.4 Pondering (S-M)

`ponder`/`ponderhit` in TKP and `tk-engine`; ADR 0013 addendum. After
4.3.

### 4.5 Time manager default (S)

Unchanged from before: Adaptive vs Trivial at `clock=60000+600`, one
measurement, one-line default. Steps 1-3 of
`docs/plans/time-management.md` stay parked until a peer opponent exists.

### 4.6 Long-control measurement of the full pipeline (M, machine)

After 4.1-4.3: `az` (network + book + tablebases) vs `ab-nnue` and
`ab-classic` at `movetime=5000` and `clock=420000+0`, then a small series
at `clock=3600000` for forfeits and memory. Former item 2.2.

---

## 5. Decided by Gonza, pending implementation

- **Explicit budget.** A `Budget` with neither a clock nor a node cap is
  an error, not a silent 32-simulation search (decided 2026-09-20).
  `Budget::UNLIMITED` and every caller go; `tk-play analyse` gets a named
  budget; ADR 0009 addendum; the error says what to pass. **S.**
- **TKP `Seed` option** (approved 2026-09-20). `tk-engine` exposes it,
  `build_agent` passes the per-seat seed to `tkp` agents, ADR 0010
  addendum. Additive. **S.**
- **Round-sizing mechanism, optional.** Count completed halving rounds
  before and after `d6d24cf` at 100 and 1600 ms with
  `gumbel_round_waste.rs`; if the tail adds about the same number of
  rounds at both, the constant-per-round model stands. **S.**

---

## 6. Measurement credibility and data hygiene

- **YAML reproducibility (M).** New subcommand, config schema, new
  dependency — **ask first**. Every experiment is already a literal
  command line in `ELO.md`; this is versioning, not reproducibility.
  Demoted.
- **Tablebase probe hit-rate (S, only if it falls out of other work).**
  Counters in `AgentReport`; decision as an ADR 0014 addendum.

---

## 7. Waiting on Gonza

- **Q5, repetition/draw rule.** Not implemented; matters more the longer
  the control. Implement or wait for a primary source. Evidence in
  `docs/rules-open-questions.md`.
- **Master Pro.** Manual protocol ready and unexecuted in
  `experiments/results/manual/master-pro-protocolo.md`; needs an Android
  device.
- **PlayStrategy.** Outgoing challenges have little reach; the
  alternative is running the bot passively so opponents challenge it.
- **Distance in the tablebases.** Since 2026-09-24 the MCTS tree proves
  wins and plays the shortest (ADR 0016 addendum). Tablebase leaves are
  not proofs because the layers store only a margin; storing
  distance-to-terminal too (like chess DTZ) would make every covered
  position a proof at once. Breaks the `.tbz` format (ADR 0014) and
  means regenerating `kazakh` `s = 0..7`. Discussed, not decided.
- **Discounted value target for the next network generation.** Outside
  what the tree can prove, the network's value is trained on the bare
  result, so it has no reason to prefer a faster win. Training on
  `sign(z) · γ^(plies to the end)` would give it one. Gonza deferred it
  on 2026-09-24: first see whether proofs alone are enough.

---

## 8. Repository health

### 8.1 Finish the English migration

`experiments/ELO.md` is migrated: 102 lines, one screen, index and
reference machine, English. What is still Spanish is the per-measurement
detail it now points to, `experiments/log/*.md`, one file per dated
measurement, plus the reports under `experiments/results/`, the dangling
citations in Rust and Python comments listed in the previous version of
this file (git history, `docs(roadmap)` commits of 2026-09-20), and what
the binaries print. `git mv` and translation in one commit; never two
language copies.

### 8.2 Delete what was measured and not adopted

ADR 0021 D7 makes deleting the default. Two cases predate it and need an
explicit call, not neglect:

- **`ClockManager::Adaptive`** — measured twice, never distinguished
  itself; entangled with 4.5. Decide with Gonza.
- **`EarlyStopHeuristic`** — H0 as a strength feature under a clock;
  never measured as *test-bench wall-clock saved at `movetime=`*, which
  is the one use where it could pay. Run that as a throughput
  experiment (time saved, and how many games differ), then delete or
  adopt.

---

## 9. Parked or out of scope

Kept so nothing is silently forgotten; none of it is scheduled:

- **Cross-game evaluation queue** (former 1.8, `docs/plans/evaluation-queue.md`).
  Stays parked behind in-process inference (2.1), Gonza's final call
  2026-09-20 (ADR 0010's later dated addendum): the identical-games
  invariant is not given up. Researched against KataGo, Leela Chess
  Zero and fishtest on 2026-09-20; sources and numbers in
  `docs/external-engine-practice.md`.
- **Adjudication and per-move evaluations in `.tkn`** (former 1.9).
  Score-based adjudication measured and rejected; evaluation-based
  needs a `.tkn` change Gonza declined for now. Chess-engine practice
  (`cutechess-cli`, fishtest) and the Go practice this was checked
  against: `docs/external-engine-practice.md`.
- **Tablebase expansion beyond `s = 7`**, Kozdatu and kyrgyz generation.
  +6.5/+16.5 Elo without significance, RAM-bound, 9.7 GB. Frozen: the
  scientific contribution stands, the strength case does not.
- **GPU inference.** Ruled out for a network this size; revisit only if
  3.6 grows it by an order of magnitude.
- **Lazy SMP / shared TT for alpha-beta.** Only if 2.3 revives the line.
- **Any `kyrgyz` or other secondary-ruleset self-play campaign.**
- **Code-quality backlog:** `ort`/`tk-net` feature-gating (moot after
  2.1), merging the two `TimeControl` implementations, magic numbers in
  `.tkb`/`.tkds`/`.tksp`/`.tbz`, `missing_docs` lint, `python/plots` tests,
  CPU-only Torch in CI, `tablebase-stats` RAM model, missing MCTS/Gumbel
  benchmarks. (Splitting `tk-tools`/`mcts.rs` and `tk-play` as its own
  crate/app and a shared `python/common` are done,
  `docs/adr/0022-repository-layout.md`; the `.tksp` extension split was
  decided 2026-09-20 (`docs/adr/0016-mcts-gumbel-alphazero.md` dated
  addendum) — renaming the files on disk is the implementation still
  pending.)

---

## 10. Order, and the renumbering map

1. **1.1 and 1.2** — one afternoon of machine time each, and they price
   everything below.
2. **2.1** — the multiplier: every control, self-play, threads,
   determinism kept.
3. **3.1 and 3.2** — one session each, data already on disk.
4. **2.2 and 2.3** — decide whether the alpha-beta line lives.
5. **3.3**, overnight, then **3.4** and **3.5**.
6. **4.1 and 4.2** — what 1.1 says is binding first.
7. **4.3**, then **4.4**, **4.6**.
8. **3.6** — only with 2.1's fixture and 3.3's data behind it.
9. **§5** whenever a session has slack; **§6** first bullet early, it is
   an hour.
10. **§7** as Gonza answers; **§8** opportunistically.

Old numbers cited in ADRs, plans and code comments, and where they went:

| Old | Item | Now |
| --- | --- | --- |
| 1.1 | Threads for `search_gumbel` | 4.3 |
| 1.2 | Batched inference | done; record in `ELO.md` and `benches/RESULTS.md` |
| 1.3 | Gumbel constants | done; nothing changed |
| 1.4 | Bigger network and training at scale | 3.6 (and 3.1-3.5) |
| 1.5 | Pondering | 4.4 |
| 1.6 | Time management default | 4.5 |
| 1.7 | Clock into search / explicit budget | done (sizing); §5 (budget) |
| 1.8 | Cross-game evaluation queue | §9, parked |
| 1.9 | Per-move evaluations, adjudication | §9, parked |
| 2.1 | TKP seed | §5 |
| 2.2 | Long time controls | 4.6 |
| 2.3 | YAML reproducibility | §6 |
| 2.4 | Tablebase hit-rate | §6 |
| 3 | Waiting on Gonza | §7 |
| 4.1 / 4.2 | English migration / delete what lost | 8.1 / 8.2 |
| 5 | Out of scope | §9 (with `ab` work now conditional on 2.3) |
