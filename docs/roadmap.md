# Roadmap: strengthening the AlphaZero agent (`az`)

Pending work only. Anything finished is removed from this file; its record
lives in the ADRs, `experiments/ELO.md` and git history.

**Scope.** Only two kinds of work get scheduled here: (a) anything that
measurably strengthens `az`, and (b) repository health that doesn't compete
with (a). Improvements that only help the classic engine
(`ab`/`ab-classic`/`ab-nnue`) are out of scope — see §5.

**The goal, stated by Gonza on 2026-09-20: the strongest engine for this
game at *every* time control — short, medium, long, and unlimited.** Not
the strongest at `movetime=100`, which is where almost every rung of
`experiments/ELO.md` happens to have been measured. That raises the bar for
anything that converts time into search: more clock has to become more
nodes, and more nodes have to become a better move, at every control. §1.7
is what that turned up when it was checked against the code.

**Effort:** **S** = one session, **M** = several, **L** = warrants its own
plan and closing criteria.

---

## 1. Strengthens `az` directly

### 1.1 Threads for `search_gumbel` (L) — re-costed, and demoted

`docs/plans/search-speed.md` §5 made this item conditional: *"if step 1's
measurement leaves the network below ~50% of search time, 1.1 is worth its
L cost."* Step 1 is measured (2026-09-20). **The criterion is not met, and
not close.** After batching, inference is still **93.3%** of self-play wall
clock — down from 96.9%, but nowhere near 50%. Every design that shares one
`PolicyValueNet` still serialises on its single `Mutex<Session>`, because
`ort`'s `Session::run` needs `&mut Session`.

So the item stands, but behind two cheaper things that attack the same 93%:

- **Bigger batches (M, not L).** Batch size today is the live candidate
  count: `[9, 5, 3, 3, 2, 2, 2, 2]` in a `kazakh` round. Most of those are
  tiny, and the fixed per-call cost is what batching saves — a batch of 2
  saves almost nothing. Batching *across* the repetitions of a halving
  step, or across steps, would give far larger batches. It needs virtual
  loss, which 1.2 deliberately avoided because it was not needed there,
  and it is a real search change that has to be measured, not assumed. But
  it is one crate, no new concurrency, and it attacks the dominant cost
  directly.
- **Per-thread `Session`s**, which are a precondition for this item rather
  than a refinement: memory per session, `intra_op_num_threads` tuning to
  avoid oversubscription, and a decision about who owns them.

And one scoping fact that was never stated and changes who benefits.
Tournaments and self-play already saturate the machine through
`--threads N` at the *game* level — N games in flight, each single-threaded.
Threading one search buys nothing there. It buys something only where a
single game runs alone against a clock: real match play, `tk-play analyse`,
and the PlayStrategy bot. That is a narrower target than "the reference
machine has 16 threads and uses 1" suggested, though it is squarely inside
the scope statement at the top of this file.

- **What.** `search_gumbel` is a sequential loop. Gumbel/AlphaZero side
  only — Lazy SMP for plain alpha-beta is out of scope (§5).
- **Design.** Root-parallel Gumbel (each thread a candidate of the
  sequential-halving round) or virtual loss over the arena tree with a
  per-node `Mutex`; measure which wins at equal time. The candidate axis
  that 1.2 built is the parallel axis too, so the collection structure is
  already there.
- **Done when.** `Threads=N` reachable through TKP for `az`; simulations/s
  scaling measured with `mcts_gumbel_time_budget` for 1, 2, 4, 8, 16
  threads; SPRT at equal wall-clock for `Threads=8` vs `Threads=1`
  (`elo1 = 20`); reproducibility note as an ADR 0010 addendum if
  multi-threaded `az` breaks the arena's identical-games invariant.
- **Depends on.** Per-thread sessions. Do the bigger-batch item first.

### 1.2 Batched inference in `search_gumbel` (M) — do this before 1.1

Design and closing criteria: `docs/plans/search-speed.md`.

- **What.** `tk_net::PolicyValueNet::evaluate_batch` exists and is tested;
  nothing calls it. Every simulation pays a batch-of-1 `Session::run`
  behind a `Mutex<Session>` (`crates/tk-net/src/lib.rs`,
  `crates/tk-agents/src/net_eval.rs`).
- **Why.** ADR 0016 measured 94-98% of selfplay time inside the network.
  Batching 8-32 leaves per call is the single biggest lever for making
  every future `az` generation cheaper.
- **Design.** Collect pending leaves with virtual loss, evaluate as a
  batch, backpropagate. `LeafEvaluator` gains `evaluate_batch` with a
  default impl that iterates, so `UniformRollout` keeps working unchanged.
- **Done when.** Simulations/s measured before/after in `benches/mcts.rs`;
  SPRT at equal time with batching vs without; `tk-selfplay --stats` shows
  the simulation/inference time split.
- **A measurement criterion this item has to respect.** Measuring 1.6
  step 0 threw up what looked like a throughput difference — the same
  agent, same network, differing only in clock manager, reporting 134,962
  vs 104,541 nodes/s. It is not one. Benchmarked on 2026-09-20
  (`benches/RESULTS.md`): the simulation rate does not depend on the time
  budget at all (flat within 3% from 0.25 s to 4 s), but it depends on the
  *position* by three orders of magnitude — 42k sim/s from the opening,
  333k at `ply150`, **14.2M at `ply130`** — because a simulation that ends
  on an already-expanded terminal node never calls the network. The two
  managers spend their clock very differently across that divide, so the
  32% is composition of the average, not speed.

  > **Aggregate nodes/s over games is not a valid performance metric for
  > this engine.** It is only comparable when both sides played the same
  > positions with the same per-move budget — which holds under
  > `movetime=`, and does not hold under `clock=`.

  So `benches/mcts.rs`'s new `mcts_gumbel_time_budget` group, not arena
  totals, is what measures this item's speedup: simulations/s at a fixed
  budget on fixed positions, with the regimes kept apart.
- **Two things that measurement exposed, neither urgent.**
  - `ASSUMED_SIMS_PER_SEC = 200_000` against a measured ~42,000: every
    short-budget search reserves about 4x the node arena it uses. With
    `size_of::<Node>` at 232 bytes (the doc comments said 104 until
    2026-09-20), `NODE_CAPACITY_CAP` reserves 442 MiB per concurrent
    search, ~5.3 GiB at `--threads 12`. Nothing is slow because of it and
    the cap itself never binds below a ~6.7 s budget, so this is a memory
    question to settle alongside the batching work, not before it.
  - At `ply130` a 4-second search runs 63M simulations on a tree that
    stopped growing seconds earlier — 70,342 nodes, frozen. That is the
    case `EarlyStopHeuristic` was written for, and it is still off by
    default because it measured H0 (−11.4 Elo). Worth revisiting only with
    the regime split above in hand, since the earlier measurement could not
    see it.
- **Depends on.** Nothing. The batch axis is the Gumbel candidate axis, so
  this is a single-threaded change that does not alter what the search
  visits: 28 network calls become 8 in a default `kazakh` round.

### 1.8 One session, one queue: cross-game batching (M) — and *not* the GPU

Researched against KataGo, Leela Chess Zero and fishtest on 2026-09-20.
Two conclusions, and the second reverses what this item first said.

**Do this: collapse N sessions into one, behind a central queue.** Today
`AzAgent` owns its own `PolicyValueNet` and the arena builds one agent per
game (`tournament.rs:237`), so a 12-thread run holds 12 independent ONNX
sessions each issuing batches of 2-9. KataGo's answer is a single
`NNEvaluator` per process (`cpp/neuralnet/nneval.cpp`) with a global
`queryQueue` and server threads running:

```cpp
bool gotAnything = queryQueue.waitPopUpToN(resultBufs, desiredBatchSize);
```

`waitPopUpToN` blocks **only while the queue is empty** — it never waits to
fill a batch, it takes whatever is there. The batch size emerges from how
many games are in flight, not from a timer. And their self-play config sets
`numSearchThreads = 1` per game with `numGameThreads = 128`: **all** of
their batching is across games, none within a search. Leela reaches the
same place from the other side, with a `multiplexing` backend that
"combines NN eval requests from several threads (in selfplay case, those
threads come from different games)".

That is exactly the shape of our problem, and it converts batches of 2-9
into batches of N×(2..9) without touching the search.

**Do not do this: the GPU.** The brief asks for "batched inference against
the GPU" and this item first assumed that was the goal. The evidence says
otherwise for a network this small:

- lc0's CUDA backend picks its batch size from the device:
  `opt_batch_size = SMs / (model_size - 4)`, which for width 256 on a
  24-SM RTX 4060 gives **~24** — not hundreds. And it sets
  `min_batch = 4` with the comment that below 4 "there is no performance
  gain, but there is variance in the outputs". Our 2-9 sits in that zone.
- lc0's own benchmarks put GPU at only **2.5-3x** over a desktop CPU for a
  10x128 residual net — a model 20-30x larger than ours in FLOPs. Scaled
  down, the margin disappears.
- No published measurement exists for a dense ~130k-parameter MLP on GPU
  vs CPU. Nobody has needed one, which is itself the answer.

So the GPU stays unused for inference, and that is now a measured-adjacent
decision rather than an unexamined gap. Revisit only if the network grows
by an order of magnitude (roadmap 1.4).

- **Done when.** One session per process behind a queue; batch-size
  distribution and aggregate simulations/s reported for 1, 4, 8, 12
  concurrent games, against today's per-game sessions.
- **Depends on.** Do the ORT threading measurement first: if per-session
  thread pools are the real cost, the queue's benefit has to be measured
  on top of that fix, not conflated with it.

### 1.9 Recording per-move evaluations, and the adjudication question (S, then M)

Chess engine testing cuts decided games short and buys a large multiple of
games per hour for it (`cutechess-cli`'s resign/draw adjudication,
`fishtest`). This arena has adjudication only for **faults** — timeout,
illegal move, crash — and nothing that stops a decided game. Measured on
2026-09-20 on the whole saved corpus (150,374 games, 21.1M plies), and the
answer splits in two.

**Score-based adjudication: measured and rejected.** Simulating "stop when
the kazan margin reaches M, sustained H plies, and award the leader":

| M | plies saved | games given the wrong winner |
| --- | --- | --- |
| 20 | 53.7% | 15.3% |
| 30 | 17.5% | 3.2% |
| 40 | 3.8% | 0.37% |
| 50 | 0.8% | 0.02% |

Where it saves, it lies; where it does not lie, it saves nothing. The
reason is specific to this game and worth keeping: one capture swings the
margin by 10+ stones and a tuzdik yields every turn, so **stone margin is
not monotone in information** until the endgame. In chess material is, and
that is why the practice does not transfer. Two further facts from the
same measurement: "mathematically decided" (winner's kazan ≥ 81) arrives
on average 4.2 plies before the end, useless as a trigger; and the two
time controls that dominate the corpus are the ones that would save least.
**Do not re-propose this without a different signal.**

**Evaluation-based adjudication is the version chess actually uses, and it
cannot be answered yet.** `.tkn` stores moves and the kazan annotation and
**no evaluations at all** — `Game::set_comment` exists, and the only caller
is the TKN *reader* (`game.rs:700`); neither the arena nor the engine ever
writes one. So the analysis above could only use the score, and the right
signal was unavailable.

The arena already *has* the signal: `Agent::choose` returns an
`AgentReport` with a `score` for every move, and it is thrown away after
being aggregated. Persisting it is small, and it unlocks three things at
once: the adjudication curve against the signal chess actually uses;
"how much of a game is played with the evaluation saturated" answered with
n in the thousands instead of **n = 1** (the 44% figure quoted in
`ELO.md` comes from one manual game, and its own source document says in
bold that a value of ±162 means "result practically certain per the
network", **not** a 162-stone margin); and per-move evaluation data for
analysis.

- **Done when.** Per-move scores are written to `.tkn` and read back, and
  the adjudication curve is recomputed against evaluation agreement
  between the two engines rather than against the score.
- **Ask first.** `.tkn` is an on-disk format, which ADR 0021 D7 names as
  one of its two exceptions. The comment slot already exists in the
  grammar and the reader already parses it, so this is additive — but ADR
  0008 says the field is "fully ignored, including when writing", and that
  is a decision to revisit explicitly.
- **Depends on.** Nothing.

### 1.3 Gumbel hyperparameters — narrowed to the two that are not argued inert (S-M)

The original entry said `c_visit`, `c_puct`, `m` and `simulations` "are
still the paper's defaults, never swept for this game". True, but not for
lack of thought: `docs/plans/fase-7.md` (table, §224) and ADR 0016's
2026-09-18 addendum ruled three of them out with arguments, and Phase 7
swept the fourth constant, `c_scale`, which came back **falsified in both
directions** (H0 at 0.5 and at 2.0). Re-reading those arguments on
2026-09-20, against what has been measured since:

- **`m` is inert as configured, and that argument only runs one way.**
  `m_initial = min(opts.m = 16, num_legal)` and `kazakh` has 9 pits, so 16
  never binds — confirmed again by 1.2's batch-size test. But *lowering*
  `m` (4, 6) is not inert: it changes the whole halving schedule, trading
  candidate breadth for depth per candidate. Never tried in either
  direction. Cheap.
- **`c_visit` is probably already answered by `c_scale`.**
  `sigma(q) = (c_visit + max_n) · c_scale · q`, so at the `max_n ≈ 17` the
  argument assumed, the two are the same knob and `c_scale`'s
  falsification transfers. Two caveats now: 1.2 doubled the simulations, so
  `max_n` roughly doubled and the two are slightly less redundant than
  they were; and the transfer only covers the multiplicative range
  `c_scale` was tested over (0.5x to 2x), which maps to roughly
  `c_visit ∈ [25, 100]`. **Lowest priority**: only worth a screen if
  something else suggests the target scale is wrong.
- **`c_puct` is the one with no argument against it.** It was excluded for
  having "no directed hypothesis", which is a reason to deprioritise, not
  evidence of inertness. It is the exploration constant, the Leela
  community retunes it per network, and it has never been touched here.
  **This is where the machine time goes.**
- **`simulations` is two different questions and only one is interesting.**
  Under a time budget it is nearly inert — the anytime schedule doubles
  from it, so 64 and 128 converge on the same rounds and spend the same
  total (which is why `2026-09-17_az-sims128-vs-sims64` measured a
  schedule permutation, not a slope). Under a **nodes** budget it is the
  budget. And in **self-play** it is the real knob: simulations per move
  trades target quality against games per hour, the classic AlphaZero
  tradeoff, and it has never been swept. That belongs with 1.4, not here.

- **Done when.** `c_puct` screened and, if it passes, decided; `m` screened
  downward. Both **at fixed nodes**, per ADR 0019's 2026-09-20 addendum:
  this is a search-quality question, so the measurement must not depend on
  the machine or the clock. Logged in `ELO.md` under the two-stage
  protocol.
- **Depends on.** Nothing. Cheaper after 1.8.

### 1.4 Bigger network and training at scale (L)

- **What.** The champion `az-p7-gen6` is a 237→256→256 perceptron with
  three heads (~130k parameters).
- **Why.** The external state of the art was trained with the same order of
  magnitude of data. There's no reason to expect to be strongest at the
  current network size and budget.
- **Design.**
  (a) PyTorch↔`ort` numerical equivalence test on a fixture (same `input`,
      `1e-5` tolerance) so the architecture can change without risking a
      silent export bug.
  (b) Width/depth sweep (512×512, 4 layers, residual blocks) under ADR
      0019's two-stage protocol.
  (c) Replay window of 4-8 generations loaded from disk in batches
      (`python/az/dataset.py`), currently capped at 2 by 15.3 GB of RAM.
  (d) Mix result/search in the value target: the `.tkds` v2 `root_value`
      field is written and nothing reads it (ADR 0016 addendum "Bloque C").
- **Done when.** New champion by ADR 0019's stage-2 criterion
  (`elo_ci95[0] > 0` vs `az-p7-gen6`), Elo-by-generation curve regenerated
  via `python/plots`.
- **Depends on.** 1.2 makes every generation cheaper; not a hard
  dependency.

### 1.5 Pondering for `az` match play (S-M)

- **What.** Neither `tk-engine` nor TKP
  (`crates/tk-protocol/src/message.rs`) have `ponder`/`ponderhit`.
- **Why.** Up to half the available compute against a clocked opponent.
- **Done when.** ADR 0013 addendum with the command; `tk-play` and
  `tk-arena` use it under `clock=`; a real-clock match measures the gain.
- **Depends on.** 1.1.

### 1.6 Time management: pick a default, then stop (S)

Full analysis and the original four-step plan:
`docs/time-management-plan.md`. **That plan is deliberately not being
followed past step 0**, by Gonza's call on 2026-09-19; §"Why this got cut
back" below is the reasoning.

- **What.** Two managers exist and both are already what the state of the
  art does. `clock_budget_trivial` (the default) is
  `remaining/20 + inc/2`. `clock_budget` (Adaptive) is
  `remaining/estimate_moves_left(stones_on_board) + inc`, capped at
  `remaining − 30 ms` and at `remaining/3` — time per move from the clock
  left and the moves expected to remain, tightening by itself as the clock
  runs down. There is no third design worth writing before one of these
  two is chosen on evidence.
- **Step 0, and it is now the whole item.** Adaptive vs Trivial by SPRT,
  same agent both sides, at `clock=60000+600`. Zero code: the outcome is
  which manager is the default, a one-line change. The existing null result
  (−2.2 Elo [−23.0, +18.6]) was measured at `clock=8000+80`, a base 37×
  shorter than real play.
- **`clock=300000+2000` stays unmeasured, by decision.** ~5 h of machine
  time to refine the same one-line decision the 60 s control already
  answers. Revisit only if the 60 s result is a near miss worth resolving.
- **Steps 1-3 of the original plan are parked.** Saturating-value budget
  cuts, early exit on root dominance, and re-fitting the moves-left
  estimator on `az` selfplay. Not cancelled, just below 1.2 and 1.4.

**Why this got cut back.**

- The lever is small **here**, specifically. Time management pays off in
  close matches; this engine wins by +350 Elo over the bare network and
  +707 over the external anchor. No amount of better clock policy changes
  those results. It starts to matter against a genuine peer, and that
  opponent is not in the test bench yet.
- The safety case is already closed: zero time forfeits in 1600 games at
  3 s and 8 s bases, plus zero in the 600 games of the 2.1 re-measurement.
- The "stop early when the position is decided" family — which is where
  Leela and KataGo get their extra Elo — **was already measured here and
  failed**: `early_stop_rounds=3` gave H0, −11.4 Elo [−34.4, +11.5] at
  `clock=10000+100`. There is a structural reason to expect that:
  `search_gumbel` is sequential halving, and a round that gets cut is
  exactly the one that could still flip the winner. Leela's smart pruning
  relies on visits concentrating monotonically under PUCT, which Gumbel
  does not do.
- Against that, 1.2 turns 28 network calls per round into 8 without
  changing what the search visits, and makes every future generation
  cheaper. That is the multiplier; this is a trim.
- **Depends on.** Nothing.

### 1.7 Turn clock into search at long and unlimited controls (M)

Found on 2026-09-20 while checking the scope statement above against the
code. Two separate gaps, both in how `search_gumbel` converts a budget
into a reported answer. Neither is a clock-policy question, which is why
neither belongs in 1.6.

- **An unlimited budget searches 32 simulations.** In
  `run_anytime_rounds`, `single_round = budget.nodes.is_some() ||
  budget.time.is_none()`, so with no clock and no node cap the search runs
  **one** round of `root_simulations = 32` and returns. The mode that
  should play strongest is today the weakest of all. The `single_round`
  doc comment justifies the *recomputation* of the flag per call, not this
  consequence — it reads as an oversight, not a decision. Analysis mode
  (`tk-play analyse`) and any unlimited-time game get this.
  What it needs is a rule for "unlimited" that is neither 32 simulations
  nor an infinite loop: a large default simulation cap, a convergence
  criterion, or an explicit required budget. **Ask Gonza which**, since it
  is a user-visible behaviour, not an internal one.

- **A round the clock cuts short is discarded, and rounds double.**
  `run_anytime_rounds` schedules 32, 64, 128, 256… and
  `run_gumbel_round`'s caller drops an unfinished round wholesale — a
  deliberate ADR 0016 decision ("Paso 4 (corrección)"), so that a lopsided
  partial round cannot flip the winner. The tree it built survives, but
  the answer returned is the previous round's. Since each round costs as
  much as every round before it combined, a budget landing at an arbitrary
  point on that staircase spends, on average, something like a quarter to
  a third of the move on work that never reaches the answer — and the
  longer the control, the larger that slice is in absolute terms.
  The fix is not to keep the partial round (ADR 0016 has its reason): it
  is to **stop doubling blindly and size the last round to the clock
  left**, using the measured simulation rate, so the budget ends on a
  completed round. That turns more time into a better answer continuously
  instead of in powers of two.
  **This is arithmetic from reading the schedule, not a measurement.**
  Measure it first — `benches/mcts.rs`'s `mcts_gumbel_time_budget` already
  reports simulations, and what is needed on top is how many of them fell
  in the discarded round at each budget.

- **Depends on.** Nothing, but measure after 1.2's SPRT so the rate the
  round-sizing uses is the batched one.

---

## 2. Measurement credibility for `az`

### 2.1 An external engine cannot be given a seed (S)

- **What.** `bins/tk-engine` builds its agent with `build_az(&spec, 0)` and
  exposes no TKP option for the search seed (`BookSeed` only seeds the
  book's RNG), while `tk-arena::agents::build_agent` deliberately drops the
  per-seat seed for `tkp` agents because "external engines seed
  themselves". So `tk-engine`'s `az` plays every game of a tournament with
  the same Gumbel noise stream, in both seats of every pair.
- **Why.** ADR 0010's addendum promises a seed per seat precisely so two
  agents with the same spec do not share an RNG stream. For external
  engines that promise is not kept, which correlates the two games of a
  pair on that side and shrinks the effective sample of any measurement
  involving a `tkp` agent. Found while closing the +62 Elo anomaly (ADR
  0017 addendum 2026-09-19); it did not explain that anomaly and does not
  invalidate any published figure, but it makes every `tkp` measurement
  weaker than its pair count suggests.
- **Done when.** A TKP `Seed` option exists, `build_agent` passes the
  per-seat seed to `tkp` agents as one more `setoption`, and ADR 0010's
  addendum says so. It changes TKP's public surface, so **ask Gonza before
  implementing** (`CLAUDE.md`: ask before changing a public contract).
- **Depends on.** Nothing.

### 2.2 Long time controls for `az` (M)

- **What.** Every rung of `ELO.md` is at `movetime=100` except the Phase 5
  curve (up to 2000 ms) and the time manager (3s/8s base).
- **Why.** A deep-search engine and a 32-simulation one swap rankings as
  time changes; the current ladder doesn't extrapolate.
- **Done when.** At least `movetime=5000` and `clock=420000+0` for `az`
  (full pipeline) vs `ab-nnue`/`ab-classic`, ADR 0019 protocol, even at 100
  pairs with high `--threads`. Then a small series at `clock=3600000` to
  confirm no timeouts or degradation.
- **Depends on.** 1.1, 1.5 and 1.6 change the result; measure before and
  after.

### 2.3 YAML reproducibility (M, and it is not filler)

- **What.** Brief §7.6 asks that every experiment be a versioned YAML.
  Checked on 2026-09-20, and the earlier description of this item was wrong
  on both counts:
  - The ten files in `experiments/configs/` are **evaluation weight**
    YAMLs (`eval-*.yaml`, ADR 0012), not experiment configs. The number of
    versioned experiment configs is **zero**.
  - `tk-arena-cli` has three subcommands — `match`, `round-robin`,
    `gauntlet` — and **no `run`, no `--config`, and no YAML dependency at
    all**. The workspace does not depend on a YAML crate anywhere.

  So this is not transcription: it is a new subcommand, a config schema
  covering everything `CommonArgs` accepts, and a new dependency for the
  arena CLI. Every experiment still lives as a command inside `ELO.md` and
  `experiments/az-campaign.sh`, which *are* reproducible — they are
  literal, complete command lines — just not versioned as configs.
- **Done when.** `tk-arena-cli run --config experiments/configs/<x>.yaml`
  reproduces any `ELO.md` row from Phase 3 onward, and
  `experiments/results/index.md` links each JSON to its YAML.
- **Ask first.** Adding a YAML crate to the arena CLI is a dependency
  decision (`CLAUDE.md`), and the config schema is a public surface that
  has to stay in step with the CLI flags.
- **Depends on.** Nothing.

### 2.4 Tablebase probe hit-rate for `az` (S, only if cheap)

- **What.** `kazakh s=0..7` (5.75 GiB). The probe gave `az` +6.5 and +16.5
  Elo without significance. No hit-rate statistic from real games.
- **Why low.** Even a good hit rate mostly informs whether to expand
  tablebase coverage (§5), not whether `az` gets stronger.
- **Done when.** Probe/hit counters in `AgentReport` and the arena report;
  decision as an ADR 0014 addendum (expand, publish separately, or freeze).

---

## 3. Waiting on Gonza

- **Q5, repetition/draw rule.** Two secondary sources describe a claimable
  threefold-repetition draw that the engine does not implement at all
  (`max_plies = 500` has no repetition rule). Nothing was implemented, per
  the rule that a genuine rules question is never resolved unilaterally.
  The call: implement it (touches terminal detection in the search, the
  arena, and possibly the tablebase cycle convention of ADR 0014 D4) or
  wait for a primary source. Not scheduled either way until decided.
  Evidence in `docs/rules-open-questions.md`.
- **Master Pro.** The manual measurement against the world computer
  champion program needs an Android device; protocol ready and unexecuted
  in `experiments/results/manual/master-pro-protocolo.md`.
- **PlayStrategy.** The bot works and has won its first game, but outgoing
  challenges have limited reach: of four candidates, two had incoming
  challenges disabled and one never answered. The alternative is running it
  passively so opponents challenge it instead.

---

## 4. Repository health

### 4.1 Finish the English migration: `experiments/ELO.md` and the code comments

Everything else migrated on 2026-09-19 (ADR 0021 D1/D2): all 21 ADRs and
the index, the eight phase plans, `PROJECT_BRIEF.md`,
`docs/architecture.md`, every other `docs/*.md`, `experiments/az-training.md`,
`CHANGELOG.md`, the five `python/*/USAGE.md` and `docs/img/graphs.md`. What
is left:

- **`experiments/ELO.md`.** The last Spanish document, and the biggest.
  Every ADR and plan cites its section headings, so migrating it means
  updating those citations in the same commit.
- **`experiments/results/index.md`** and the Markdown reports under
  `experiments/results/`.
- **Citations left in code.** Rust and Python comments cite headings of
  documents that have since migrated; the doc batches could not touch them
  (a code edit needs a compile, and the machine was measuring). Known
  dangling ones: `bins/tk-selfplay/src/selfplay.rs` (three doc comments
  citing `az-training.md` §"Hallazgo — `--seed` de `tk-selfplay`…"),
  `crates/tk-agents/src/spec.rs` (`fase-6.md §Cierre`),
  `crates/tk-arena/examples/time_calibration.rs` (`fase-6.md §"Paso 2"`),
  `crates/tk-tablebase/tests/kazakh_layer_consistency.rs` and
  `bins/tk-tbgen/src/main.rs` (`fase-3.md "Paso 3"`),
  `bins/tk-selfplay/src/dataset.rs`, `python/az/train_az.py` and
  `python/az/dataset.py` (`fase-5.md §Riesgos`). One commit with the whole
  sweep, verified by `cargo check` and `pytest`.
- **What the binaries print.** `tk-play`'s frontend copy, the Markdown
  report `session.rs` generates, and the Spanish strings `tk-tools book
  build`/`book stat` print — `docs/cli.md` quotes that output verbatim and
  so stays Spanish until the binary changes.

- **Approach.** `git mv` and translation in the same commit so history
  stays attached to content; never two language copies of one document,
  even mid-migration.
- **Cross-references.** Two cases, and they are not the same.
  - A *name other files cite as an identifier* — an ADR addendum called
    `"Paso 4"`, quoted from other ADRs and from Rust comments — keeps its
    original spelling. Translating it breaks the citation.
  - A *section heading* may be translated as prose or left quoted in
    Spanish; batches so far have done both and neither is worth redoing.
    What is **not** optional: when a document migrates, `rg` for citations
    of its old headings and update them in the same commit. That check is
    what keeps either convention from leaving dead references behind.
- **Non-goal.** No rule, number or technical claim changes. If a
  translation surfaces a real inconsistency, that is a separate fix.

### 4.2 Delete what was measured and not adopted (S)

ADR 0021 D7 (2026-09-20) makes deleting the default: when a change
supersedes something, the old thing goes in the same commit, and an option
that was measured and did not win is not kept as a selectable alternative.
Two things in the tree predate that rule and are exactly what it describes:

- **`ClockManager::Adaptive`** (`crates/tk-arena/src/referee.rs`, ADR 0017
  D5). Measured twice against the trivial manager, never distinguishing
  itself: −2.2 Elo [−23.0, +18.6] at `clock=8000+80`, +8.7 [−9.0, +26.4]
  at `clock=60000+600`, neither a decision. Entangled with 1.6, which is
  parked rather than closed — if 1.6's steps 1-3 ever run, this is the
  baseline they would rebuild from, so deleting it is not obviously right.
  **Decide with Gonza**, do not delete by default.
- **`EarlyStopHeuristic`** (`crates/tk-search/src/mcts.rs`). Off by default
  since it measured H0 (−11.4 Elo [−34.4, +11.5]). But the 2026-09-20 bench
  found the case it was written for and could not previously see: at
  `ply130` a 4-second search runs 63M simulations on a tree frozen at
  70,342 nodes. That earlier measurement could not separate regimes. So
  this one has a live reason to be re-measured before being deleted, and
  deleting it now would throw away work that is about to become testable.

Both are named so the call is made explicitly rather than by neglect. The
honest position is that D7 is right in general and these two are its two
least obvious cases, which is why they are an item and not a commit.

---

## 5. Out of scope for now

Kept so it is not silently forgotten; none of it gets scheduled while `az`
is the focus:

- Lazy SMP / shared atomic transposition table for plain alpha-beta.
- Any `ab`/`ab-classic`/`ab-nnue`-only tuning or verification.
- Tablebase expansion beyond `s=7` (disk-backed lower-layer reads, Kozdatu
  and kyrgyz generation) — no ROI shown, and depends on 2.4 first.
- Any `kyrgyz` or other secondary-ruleset selfplay campaign.
- Code-quality backlog: `ort`/`tk-net` feature-gating, merging the two
  `TimeControl` implementations, magic numbers in `.tkb`/`.tkds`/`.tbz`,
  `.tksp` extension split, `missing_docs` lint, splitting
  `tk-tools`/`mcts.rs`, `tk-play` as its own crate, `python/common`,
  `python/plots` tests, CPU-only Torch in CI, `tablebase-stats` RAM model,
  missing MCTS/Gumbel benchmarks. All real, none of it moves `az`'s
  strength; revisit opportunistically, never as a scheduled item.

---

## 6. Order

1. 1.2 → 1.1 — the search-speed foundation everything in §1 rides on. The
   order is the reverse of the one these two items were first written in;
   `docs/plans/search-speed.md` §3 is the argument. 1.2 is measured
   (2.0-2.2x, `benches/RESULTS.md` 2026-09-20); its SPRT is what is left.
   1.1 itself is re-costed and demoted — read its entry before starting it.
2. 1.8 — cross-game batching. The biggest remaining speed lever: it is
   what would make the GPU the brief asks for worth enabling, it attacks
   the same 93% of time that 1.1 cannot, and unlike 1.1 it speeds up
   self-play and the experiments themselves, not just single-game play.
3. 1.7 — measure how much of a move the discarded round eats, then settle
   the unlimited-budget rule with Gonza. Cheap, and it is the direct
   consequence of the scope statement at the top of this file.
4. 1.3 — cheap relative to 1.4, benefits from the speedup in step 1, and
   under ADR 0019's 2026-09-20 addendum it is measured at fixed nodes.
5. 1.4 — the next training campaign proper.
6. 2.2 to validate the new campaign under realistic clocks; 1.5 once match
   play under a real clock matters.
7. 2.3 whenever its dependency question is settled; it is a small feature,
   not the transcription job it was first written up as.
8. 2.1 and 4.2 whenever they get asked about; both need Gonza's call.
9. 4.1 whenever a session has slack.
10. 2.4 only if it falls out cheaply from other work.
11. 1.6 steps 1-3 only once there is a peer opponent close enough for clock
    policy to decide a game. Step 0 is a one-line default, not a project.
