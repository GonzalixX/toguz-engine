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

### 1.1 The time-scaling curve of `az` — measured at fixed nodes 2026-09-27

2N vs N: +42.5 [+25.2, +60.0] at 8.6k simulations (≈100 ms), +53.7
[+36.3, +71.4] at 38k (≈400 ms), +28.7 [+10.8, +46.8] at 180k (≈1.6 s),
−13.9 [−53.8, +25.7] at 750k (≈6.4 s, 50 pairs): the curve flattens
between 1.6 and 6.4 s. Still open: two time anchors under a clock (400 vs
800 ms, 3200 vs 6400 ms). Record:
`experiments/log/2026-09-25-roadmap-1.1-az-node-scaling.md`.

### 1.2 `target-cpu` — done 2026-09-25

Adopted: `.cargo/config.toml` builds x86_64 with `x86-64-v3`. NNUE leaf
13.8 → 8.8 µs (1.55×), `search_nnue` 1.6×, `az` unchanged (ORT picks its
own kernels), results identical at fixed nodes. Record:
`benches/RESULTS.md`, section 2026-09-25.

---

## 2. Speed of the neural evaluation

### 2.1 In-process inference — done 2026-09-26

ONNX Runtime is gone; `tk-net` runs the network in safe Rust from a
`.safetensors` state dict (`crates/tk-net/src/mlp.rs`: sparse active-input
list, 64 outputs held in registers, FMA). Equal time against ORT with the
same net: +22.0 [+5.7, +38.4] at `movetime=100`, +52.5 [+27.4, +78.2] at
`movetime=1000`. Simulations/s 1.3-1.4× (chained, `benches/RESULTS.md`
2026-09-25/26); the review's 2-4× assumed batch-16 calls, but the search
sends ~3.5 leaves per call. Datasets at fixed nodes match ORT within
atol = rtol = 1e-4 (same games, results and margins). Records:
`experiments/log/2026-09-26-roadmap-2.1-native-vs-ort-equal-time.md`,
ADR 0016 addendum 2026-09-26 (D3). Not done: `i16`/`i8` weights (they
change the search's outputs; only if a later measurement asks for it).

### 2.2 Vectorised NNUE (S after 1.2, then M)

- **What.** Whatever 1.2 left on the table (a leaf is 8.8 µs with
  `x86-64-v3`, about 3× the target below): restructure the `i16`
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

### 3.3 A long unattended campaign — done 2026-09-27

Campaign v33: 30 generations from `v31-mix075`, training from scratch
on a two-generation window, asymmetric gate (`elo0 = −20, elo1 = 0`,
accept unless H0) at `nodes=1000`. The gate accepted 29 of 30, with
point estimates from −10.4 to +27.9 per step (three accepted undecided
at 600 pairs with negative estimates); their chained sum, +204, is not
strength. Stage 2 at `movetime=100`: `v33-gen30` +24.4 [+11.5, +37.3]
over `v31-mix075` and +54.9 [+41.4, +68.6] over `az-p7-gen6`, new
champion; but `gen10` (+25.5) and `gen20` (+30.8) are level with it, so
nothing measurable was gained after generation 10. Record:
`experiments/log/2026-09-27-roadmap-3.3-v33-campaign.md`. Follow-up:
campaign v34 warm-starts from the champion with a four-generation
window (3.4) to test whether the plateau is the from-scratch training.

### 3.4 Replay window of 4-8 generations — done 2026-09-26

`train_az.py --init` (warm start from the champion) and a disk-backed
window (`numpy.memmap`), wired into `experiments/az-campaign.sh` as
`WARM_START=1` and `WINDOW=N` (PR #15). First used by campaign v34.

**Campaign v34 result (2026-09-27).** Warm start plus a four-generation
window broke v33's plateau: 30 generations from `v33-gen30`,
`v34-gen60` +76.5 [+63.4, +89.8] over `v33-gen30` at `movetime=100`
(600 pairs, fixed N, decision), new champion; ≈+131 chained to
`az-p7-gen6`, +99.0 [+73.7, +125.4] measured directly in a round robin
(200 pairs). Record:
`experiments/log/2026-09-27-roadmap-3.4-v34-warm-start-campaign.md`.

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

### 4.1 Reuse the tree between moves — done 2026-09-27

Always on for `az` and `tk-engine` (not self-play): the next search
resumes from the subtree of the position reached, found at depth 1 or 2;
noise, candidates and schedule are redrawn. +15.9 [+6.1, +25.8] at
`nodes=8600` (600 pairs, fixed N); under a clock +8.3 at `movetime=100`
(400 pairs) and +5.2 at `movetime=1600` (100 pairs), neither significant
alone. ADR 0016 addendum 2026-09-27. Still open: the effective visits per
move at two controls (`tree_reuse_visits` example, clock-bound, machine
alone), and whether self-play should reuse too (it changes the training
targets; measure as a campaign variant).

### 4.2 A smaller node and a policy at the memory cap — done 2026-09-27

`Node` 232 → 72 bytes, hard 1 GiB cap per search (ADR 0016 addendum
2026-09-26). 1.1's 6.4 s cell now runs: 2N over N at 750k simulations is
−13.9 [−53.8, +25.7], so search scaling flattens between ≈1.6 s and
≈6.4 s per move; long controls are limited by the network.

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

Status 2026-09-27: 1.1 (nodes; time anchors open), 1.2, 2.1, 3.1, 3.2
(not adopted), 3.3, 3.4 (campaign v34 and its round robin done,
`v34-gen60` crowned), 4.2 and §5 are closed; 3.6 is being built, since
a v35 campaign continuing from `v34-gen60` is all fixed-node work.

1. **3.5**, then a v35 campaign continuing warm-start training from
   `v34-gen60` (window 4, same machinery as 3.4) to see whether the
   gain keeps compounding or v34 has already converged.
2. **3.6** — alongside v35 (fixed-node quality first, equal time with
   the machine free). 1.1 flattened between 1.6 and 6.4 s, so at long
   controls the network is the lever.
3. **1.1's time anchors** and the opening book's value for the new
   champion, whenever the machine is idle.
4. **4.1**, then **2.2 and 2.3** — decide whether the alpha-beta line
   lives.
5. **4.3**, then **4.4**, **4.6**.
6. **§6** first bullet early, it is an hour; **§7** as Gonza answers;
   **§8** opportunistically.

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
