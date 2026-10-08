# Plan: threads for a single game (roadmap 4.3)

**Status 2026-10-08: measured and closed** (`experiments/log/2026-10-08-roadmap-4.3-threads.md`). The follow-up on the 1 GiB tree cap, the deadline overshoot and threads by default is roadmap 4.8.

**Status 2026-10-06:** tasks 1-3 (§6) have landed, so the code is complete. What is
pending is the measurement of §5 (bench and Elo), in batch step `threads-4.3`
(`docs/plans/final-batch.md`), including its `cap-t8` cell: the `movetime=10000`
run of `tk-engine` at 8 threads that records whether and when the cap is hit
(§5, option E).

Written 2026-10-05 from a read of the code at `718100d`. File:line
citations are to that commit. This plan replaces the old
`docs/plans/search-speed.md` §5. It was written by reading code, not by
measuring; §2.5 and the risks list say what to measure.

**Decision.** Use root-parallel threads over the sequential-halving
candidates, on a **persistent forest**. Each root child owns its own
`Vec<Node>` sub-arena, and that sub-arena moves by value into a worker
thread for one halving phase. One `std::thread::scope` worker pool runs per
search call, and work is handed out over `std::sync::mpsc`.

- There is no `unsafe` and no new dependency.
- With N threads the result is **bit-identical to 1 thread at fixed nodes**,
  for any N. The type system enforces the disjointness that is only a
  `debug_assert` today.
- One thread reproduces today's `GumbelReport`s byte for byte below the
  node cap.

**Expected payoff is lower than the 2026-09-20 review assumed.** With 9
legal moves in kazakh, the ceiling is ≈ 1.72× / 2.55× / 3.19× at
2 / 4 / 8 threads (§2.5). That is about 1.5-1.7 doublings at 8 threads,
not the review's "three doublings, +150 Elo". The final 2-candidate phase
of each round does not parallelise beyond 2 threads.

## 1. Today's round loop and where candidates are disjoint

**Call chain.**
- `search_gumbel_resumable` (gumbel.rs:579-817) expands or re-roots the
  root.
- It draws Gumbel noise, logits and `order` once (gumbel.rs:687-700), and
  computes `num_fases = ceil(log2 m_initial)` (gumbel.rs:706-710).
- `run_anytime_rounds` (gumbel.rs:866-1114) sizes rounds from the clock
  and calls `run_gumbel_round` (gumbel.rs:1137-1256).
- Inside a round, each phase gives every live candidate
  `max(1, round_n / (num_fases·m))` simulations (gumbel.rs:1161-1162). It
  spends them in repetition-major batches (gumbel.rs:1172-1225), checks
  the clock once per batch, and trims the last batch to a prefix of the
  candidates.
- `run_batch` (searcher.rs:504-568) does one forced-root descent per
  candidate, one `evaluate_batch`, and then `finish_simulation` in
  candidate order. With 9 legal moves the batch sizes are
  [9,5,3,3,2,2,2,2], ≈ 3.5 leaves per call.

**Why the subtrees are disjoint.**
- Root steps are forced.
- There is no transposition detection: `finish_expand` always appends
  (searcher.rs:730-754).
- Backpropagation walks only the path.

**The four couplings to remove:**
1. **Root writes.** `visits`, `value_sum` and proof propagation write to
   the root (searcher.rs:873-880). Nothing on the Gumbel path reads the
   root's `value_sum` or `proof`.
2. **The shared append-only `Vec`.** It interleaves candidates' nodes and
   reallocates (searcher.rs:809-813).
3. **The global node-cap test** (searcher.rs:653, 806). It depends on
   every other candidate's growth.
4. **Read-only walks up to the root** in `RepetitionAncestors::new`
   (node.rs:332-354). These are harmless.

## 2. Design

### 2.1 Options considered

| Option | Verdict |
| --- | --- |
| **A. Persistent forest**, one sub-arena per root child | **Chosen.** Copies nothing during search; the cap stays a true memory bound; reductions in candidate order make it deterministic. |
| B. Split the arena and re-merge every phase or call | Copies the whole tree twice per phase or move (≈ 0.1-0.2 s/GiB) and peaks at 2× memory. |
| C. One arena with `split_at_mut` | Subtrees are not contiguous, so it needs compaction or guessed slabs, and that conflicts with reuse. |
| D. One arena with atomic fields | Growing the arena needs a lock or `&mut Vec`, and the growth order breaks determinism. |
| E. Chunked sub-arenas (4096-node chunks) | Fallback for A, only if measured cap usage is poor. It removes doubling slack and lets `time_budget_capacity_hint` go, at the cost of one more indirection. |

### 2.2 Forest representation (`mcts/forest.rs`)

**Data structures.**
- `Forest { root: Node, subs: Vec<SubArena> }`, in legal-move order.
- `SubArena { nodes: Vec<Node>, budget: usize }`. Local index 0 is the
  root child, and its local `parent` is `NO_PARENT`.
- `GumbelSession.nodes` becomes `forest`, and `root_children` keeps only
  the moves.
- `completed_q`, `halve_candidates`, `gumbel_policy_snapshot`,
  `fastest_proven_win` and `adopt_proven_win` read `subs[i].nodes[0]`.
- `Node` derives `Clone, Copy`.

**The shared machinery stays single (ADR 0021 D7).**
- `descend_with`, `finish_simulation`, `finish_expand`,
  `expand_within_cap` and `RepetitionAncestors` keep working on "an arena
  whose index 0 is its local root". Plain UCT `search` uses them
  unchanged.
- `forced_root_child`, `simulate_with`'s `Option` and `run_batch`'s
  duplicate-candidate `debug_assert` are deleted. Gumbel descents simply
  start at a sub-arena's local 0.
- The root-only exemptions (searcher.rs:653, 806) become a parameter:
  `root_is_tree_root`, true for plain search and false for sub-arenas.
  The cap test uses the sub-arena's `limit`.
- `RepetitionAncestors::new` takes an `outer: Option<(key, kazan_sum)>`
  for the forest root, so the step back from local 0 reaches it, and the
  chain checked is the same as today's.

**The root.**
- Expand the root in a temporary one-node arena with the existing
  `finish_expand`. That gives byte-identical priors, terminal values and
  repetition flags.
- Move each child into its own `SubArena`, and compute `root.proof` over
  the sub-roots.
- `reevaluate_root` (searcher.rs:427-449) writes priors to
  `subs[i].nodes[0]`.

**Cap accounting (deterministic).**
- The invariant is `1 + Σ budget ≤ node_cap`. `budget` is a logical
  count, never `Vec::capacity()`.
- At each phase start: `spare = node_cap − 1 − Σ budget`, and each live
  candidate gets `allowance = spare / m_j`.
- Growth: `new_budget = min(max(2·budget, need), budget + allowance_left)`.
  If that is still below `need`, the leaf stays unexpanded or capped,
  exactly as today. This depends only on the phase-start state, so it is
  the same for any number of threads.
- **One behaviour change at 1 thread:** near the cap, a candidate is
  limited to its share instead of the shared remainder. Record this in the
  ADR addendum.
- **The up-front reservation is weighted by the halving schedule**
  (amended 2026-10-05 after review). This plan first claimed that below
  ≈ 90 % of the cap the allowance cannot bind. That only held with a
  reservation weighted by each candidate's simulation share. An even split
  over the sub-arenas left the finalists with ≈ 83 % of today's nodes near
  the cap. After reuse it bound at ≈ 78 % fill, and finalists reallocated
  mid-search. Task 1 implements the weighted reservation (`halving_weights`
  in `forest.rs`). A test at a 20,000-node cap fills ≥ 85 % fresh and after
  reuse; it measured 19,978 and 18,527 nodes.

### 2.3 Tree reuse on the forest (`reuse.rs` rewritten)

- `find_reuse_root` returns `(sub, local)`. Depth 1 is `local == 0`;
  depth 2 is a child of local 0. Ties go to the most visits, then the
  lowest `(sub, local)`. Today's tie-break is the lowest arena index
  (reuse.rs:52-54). The two differ only on exact visit ties between
  transposed nodes; record this in the addendum.
- Drop the other sub-arenas first. Pass 1 assigns each kept node to the
  new root's child it descends from, with a new local index. Pass 2 copies
  every group except the largest. Pass 3 compacts the largest group in
  place with today's swap loop (reuse.rs:115-132).
- Budgets are set to the lengths, with `shrink_to_fit` if `Σ budget`
  would exceed the cap.
- Peak memory is the old sub-arena plus the non-largest groups.

### 2.4 Threads (`mcts/parallel.rs`, driven from `run_gumbel_round`)

**Phase plan, computed up front.**
- For the live candidate at position `k`: `n_k = 0` if
  `r0 + k ≥ round_n`, else `min(s, ceil((round_n − r0 − k)/m))`.
- `round_budget_hit = r0 + s·m > round_n`.
- This reproduces today's prefix trimming exactly (gumbel.rs:1173-1215).

**Groups.**
- Effective threads are `min(T, m_j)`, or 1 if
  `Σ n_k < MIN_PARALLEL_PHASE_SIMS` (start around 64 and tune it with the
  bench; correctness does not depend on it).
- Position `k` goes to thread `k mod T_eff`.
- Each worker runs repetition-major batches over its own candidates in
  group order. With one thread the batches are exactly today's.

**Worker pool.**
- One `std::thread::scope` per `run_anytime_rounds` call spawns T−1
  workers, each with its own evaluator.
- Jobs travel over `mpsc` as owned `(cand, SubArena, n_k, allowance)`;
  moving a `Vec` is O(1).
- The main thread runs group 0 and collects:
  - the sub-arena back;
  - the simulations done and a cut flag;
  - the root delta `(visits, value_sum)`.
- Dropping the sender ends the pool, and a worker panic propagates
  through the scope.

**Reduction after the join, in candidate order.**
- Re-insert the sub-arenas.
- Add to `root.visits`, and add to `root.value_sum` per candidate. The
  float order differs from today, but nothing reads it.
- Recompute `root.proof` over the sub-roots.
- Then halving runs exactly as today.

**Clock.**
- Workers check the deadline and `cancel` once per batch, as today. A cut
  round is discarded as today.
- Proofs found in a cut round survive, because the sub-arenas always come
  back.
- Rate-based round sizing (gumbel.rs:935-1012) measures the threaded rate
  by itself.

**`E: Send`** is added on the Gumbel `impl`. `tk-selfplay`'s
`TimedEvaluator` moves from `Rc<Cell>` to `Arc<AtomicU64>`.

**Determinism contract.** N threads reproduce 1 thread bit for bit at
fixed nodes whenever the evaluator's output depends only on
`(rs, pos, legal)`. That covers `NetworkEvaluator` with or without
tablebases. It holds because:
- per-candidate work and the cap allowance are fixed at phase start;
- a worker owns only its own sub-arena;
- reductions run in candidate order;
- the native network is per-row bit-identical whatever the batch holds
  (mlp.rs:718-728).

`UniformRollout`, which has a stateful RNG, is not invariant above 1
thread. It is used only in tests and in self-play's rollout cold start,
which stays at 1 thread.

### 2.5 Load balance: the ceiling

Each phase spends `round_n / num_fases`, and with T threads it takes
`ceil(m_j/T)/m_j` of its 1-thread time:

`S(T) = num_fases / Σ_j ceil(m_j/T)/m_j`

| Legal moves (phases) | T = 2 | T = 4 | T = 8 | T = 9 |
| --- | ---: | ---: | ---: | ---: |
| 9 ([9,5,3,2]) | 1.72 | 2.55 | 3.19 | 3.50 |
| 5 ([5,3,2]) | 1.70 | 2.43 | 2.90 | — |

At 8 threads the 2-candidate final phase alone is ≈ 40 % of each round's
wall time.

If 4 → 8 threads flattens (expected: ≈ +25 %), two follow-ups compete,
decided by Elo:
- **Leaf-parallel with virtual loss, only in phases with `m_j < T`,** and
  a fixed batch size K that does not depend on T. This changes the
  search, so it must also apply at 1 thread, measured at fixed nodes.
- **Clock-only cross-round pipelining:** start round r+1's phase 1 for
  candidates already eliminated in round r, whose sub-arenas are frozen.

## 3. Evaluator side

- **One evaluator per thread.** `NetworkEvaluator<'a>` is two references
  (net_eval.rs:59-66).
- **One shared network.** All threads share one `&PolicyValueNet`. It has
  no interior mutability (lib.rs:99-101, mlp.rs:374-385), so it is
  `Send + Sync`. Add a compile-time `assert_sync` test in `tk-net`.
- **Small batches cost nothing.** Smaller per-thread batches lose no
  speed: per-position cost does not fall with batch size (single 5.7 µs
  vs 6.4 µs per position at batch 3, `benches/RESULTS.md` `net_evaluate`
  table).
- **Tablebase.** `Probe::probe(&mut self)` (probe.rs:134) is per agent.
  - If `Probe` becomes `&self + Sync`, hold one shared probe.
  - Otherwise hold one probe per thread, kept across moves, which costs
    T× layer memory.
  - Values are identical either way.

## 4. API changes

- **`tk-search`.**
  - New `MctsSearcher::with_helpers(Vec<E>)`; the thread count is
    `1 + helpers.len()`. Plain `search` ignores the helpers.
  - `GumbelOptions` is unchanged: threads do not change results, so they
    are not a search parameter.
- **`tk-agents`.**
  - New `AzAgent::with_threads(n)` and a spec parameter `threads=N`
    (1..=64, default 1) (spec.rs:234, 677).
- **`tk-engine`.**
  - New TKP option `Threads` (spin, default 1, 1..=64), handled like
    `Seed` (main.rs:215-285, 400-421). It applies to the az path only.
  - This is additive, not a protocol break.
- **`tk-arena-cli`.**
  - `--threads` keeps its meaning: concurrent pairs (ADR 0010). Threads
    per game come from `az:…,threads=N` or `tkp:…,Threads=N`.
  - Under `movetime=`/`clock=`, keep `arena_threads × N` ≤ physical cores,
    and print a warning when a clocked match exceeds it.
  - At `nodes=`, oversubscription cannot change results.
- **`tk-selfplay`.** No flag, since it already parallelises across games.
  The only change is the `Send` fix.
- **Defaults.** 1 everywhere. The PlayStrategy bot and roadmap 4.6 set
  `Threads` explicitly once the measurement exists.

## 5. Tests and measurement

### Tests

1. **Golden test, written first, on `main`'s behaviour.** Hash every
   `GumbelReport` field (f32 bits) for:
   - fresh searches at `nodes = 64 / 2000` on several positions;
   - a 20-move `AzAgent` sequence with reuse;
   - a `continue_gumbel_session` chain;
   - the repetition fixture (tests.rs:1872).

   Use `HashEval` (reuse_tests.rs:13) and `dummy.safetensors`. Task 1
   keeps it green.
2. **N vs 1 for T ∈ {2, 3, 4, 8, 9, 16}.** Byte-identical reports and
   forest statistics on item 1's cases, plus:
   - a tiny node cap, so the allowance binds;
   - reuse at depth 1 and depth 2;
   - small endgames through Gumbel (tests.rs:1535): the same proofs, and
     `best_move` is the fastest win.

   A test hook sets `MIN_PARALLEL_PHASE_SIMS = 0` so the phases really
   run threaded.
3. **Cap and memory.** Assert `1 + Σ budget ≤ cap` after every phase and
   every reuse. Run `tree_is_consistent` per sub-arena, and port the cap
   tests to `forest.total_nodes()`.
4. **Cancel mid-phase at T = 4.** Check a legal move, the last completed
   round's policy, and that the cut round's proofs are kept.
5. **Repetition fixture at T = 4.** It must give the same draw-leaf flags
   as T = 1.
6. **`tk-arena`.** `az:…,threads=4` vs `threads=1` must give an identical
   TKN, modelled on tournament.rs:934-965.
7. **`tk-engine`.** `setoption Threads 4` followed by `go nodes 2000` must
   give the same `bestmove` and final `info` as Threads 1.

### Bench and Elo (on the training machine; these steps join the final batch)

**Bench** (`perf-optimizer`; the machine alone, with load checked).
- Run `mcts_gumbel_threads/{startpos,ply040,ply090}/{1,2,4,8,16}` at a
  fixed 20k and 200k simulations, plus a reused-tree variant. Compare
  against the §2.5 ceiling.
- The 1-thread forest must stay within ±2 % of `main`.
- Run 8 threads at `movetime=10000` to record when the cap is hit and how
  much of it is used; option E depends on that.

**Elo** (`experiment-runner`, ADR 0019, under a clock, the machine alone).
- `az threads=N` vs `threads=1`, with the champion on the balanced suite:
  - at `movetime=1000` for N = 2, 4, 8, with arena `--threads 1`;
  - at `movetime=100` for N = 8, to measure dispatch overhead.
- Each is an SPRT screen first, then a decision at fixed pairs (200-400).
- First, a fixed-node sanity check at `nodes=8600`: TKN with threads 8 is
  identical to threads 1, compared against a `threads=1` vs `threads=1`
  reference with the same seed (the `[White `, `[Black ` and `[Event ` lines
  stripped; pairs are not mirrors, because each seat has its own seed).
- Whether 4 → 8 threads is flat (§2.5's follow-ups) is decided by the bench:
  the 8-thread speedup ≤ 1.15× the 4-thread one. The 100-pair `movetime=1000`
  cells measure each N's gain over 1 thread and cannot separate t4 from t8.

## 6. Implementation order

1. **Task 1 (M), `tk-search` only: the forest, no threads.**
   - The golden test goes first, as its own commit.
   - Then:
     - `forest.rs`;
     - parametrised descend/finish/`RepetitionAncestors`;
     - delete `forced_root_child`;
     - logical budgets with the per-phase allowance;
     - Gumbel, session and reuse on the forest;
     - port the ≈ 77 node-index references in the tests.
   - Done when the golden test is green, fmt, clippy and tests pass, and
     the bench (on the training machine) shows the 1-thread cost within
     ±2 %.
2. **Task 2 (M): threads.**
   - `parallel.rs`: the phase plan, groups, the scoped pool with `mpsc`,
     the reduction, `with_helpers`, the `Send` bound, `TimedEvaluator` on
     atomics, and `MIN_PARALLEL_PHASE_SIMS`.
   - Tests 2-5.
3. **Task 3 (S-M): wiring.**
   - `AzAgent::with_threads` and `threads=`, probes (shared or per
     thread), the `tk-engine` `Threads` option, the arena warning,
     `docs/cli.md`, and tests 6-7.
   - Then the bench and Elo on the training machine.
   - Close with:
     - an ADR 0016 addendum (the forest, the determinism contract, the
       near-cap allowance, the reuse tie-break);
     - a CLAUDE.md gotcha ("`Threads=N` reproduces `Threads=1` at fixed
       nodes; arena `--threads` × per-game threads ≤ cores under a
       clock");
     - a roadmap §4 follow-up if 4 → 8 threads is flat.

## Risks

- **Payoff.** ≈ 3.2× at 8 threads in the opening and middlegame, under 2×
  with 2-3 legal moves, nothing for forced moves.
- **Dispatch overhead at short controls.** The first rounds give ≈ 8
  simulations per phase. The inline threshold and the per-call pool
  handle this, and the `movetime=100` cell measures it.
- **Memory.**
  - The tree grows ≈ 3× faster, so the 1 GiB cap binds after ≈ 4.5 s
    instead of ≈ 14 s (node.rs:540-550). Roadmap 4.6's long cells will
    hit it; that may need a `TreeMB` option like `Hash`.
  - Doubling slack in eliminated candidates may sit idle (option E).
- **Tablebase.** Per-thread probes multiply layer memory by T until
  `Probe` is `&self`.
- **Oversubscription in clocked arena runs** silently corrupts
  measurements; hence the warning and the gotcha.
- **Determinism depends on the evaluator.** A stateful evaluator would
  break it. Code that reads another candidate's state mid-phase fails to
  compile with owned sub-arenas.
