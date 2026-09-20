# Plan: one evaluation service, one queue (roadmap item 1.8)

Closing criteria for collapsing the per-game ONNX sessions into a single
evaluation service with a central batching queue, so that batches come from
*concurrent games* instead of from within one search.

Written 2026-09-20, after the threading measurement of the same day. Status:
design, not implemented. **Parked later the same day** (roadmap §9, from
`docs/reviews/2026-09-20-engine-review.md`): superseded in intent by
in-process inference (roadmap 2.1), which attacks the same cost without
giving up the identical-games invariant. Revisit only if 2.1 does not
deliver its factor.

---

## 1. Where this sits

Two speedups landed on 2026-09-20 and they multiply to about 4.4x over the
day before:

| Change | Gain | What it did |
| --- | --- | --- |
| Batched inference (item 1.2) | 2.0-2.2x | 28 network calls per round became 8 |
| One intra-op thread per session | 2.1x | stopped 12 sessions splitting a 237x256 GEMM across 16 cores each |

Both left the search bit-identical. What neither touched is the *shape* of
the workload: **one ONNX session per concurrent game**, each issuing batches
of 2 to 9 positions. `AzAgent` owns its `PolicyValueNet`
(`crates/tk-agents/src/az.rs`) and the arena builds an agent per game
(`crates/tk-arena/src/tournament.rs:237`).

## 2. What the state of the art does

Researched 2026-09-20; sources in the roadmap's §1.8 entry.

**KataGo** has one `NNEvaluator` per process
(`cpp/neuralnet/nneval.cpp`) with a global `queryQueue` and
`numNNServerThreadsPerModel` server threads running:

```cpp
int desiredBatchSize = std::min(maxBatchSize, maxRowsToSendPerBatch.load(...));
bool gotAnything = queryQueue.waitPopUpToN(resultBufs, desiredBatchSize);
```

`waitPopUpToN` blocks **only while the queue is empty**. It never waits to
fill a batch and there is no linger timer: it takes whatever is queued and
dispatches. The batch size is an emergent property of how many games are in
flight, not a policy.

And their self-play config sets `numSearchThreads = 1` with
`numGameThreads = 128`. **All of their batching is across games; none is
within a search.** Leela Chess Zero reaches the same place from the other
direction, with a `multiplexing` backend that "combines NN eval requests
from several threads (in selfplay case, those threads come from different
games)".

## 3. The design

- **One `PolicyValueNet` per process.** `AzAgent` stops owning it and takes
  a handle to a shared service instead.
- **A queue of requests.** A request is one game's current batch — already
  2 to 9 positions after item 1.2 — plus a channel to return its results.
- **One or more server threads.** Each pops up to `max_batch` requests
  without waiting, concatenates their positions into one `Session::run`,
  and scatters the rows back to each waiting caller. Never wait to fill:
  a lone game must not pay latency for an empty queue.
- **The search stays single-threaded per game**, exactly as it is now.
  Concurrency stays where it already is: `--threads N` at the game level.

With `--threads 12` that turns batches of 2-9 into runs of up to ~108
positions, without changing what any search visits.

## 4. The question this plan cannot answer in advance

**How many intra-op threads should the shared session use?**

The measurement that justified `SessionThreads::SINGLE_THREADED` was taken
against *today's* shape: many sessions, each with a tiny GEMM. One
intra-op thread won in every cell of that grid. This plan changes the shape
to one session with a GEMM roughly twenty times larger, and **the optimum
almost certainly moves.** A single-threaded session serving twelve games
could easily be a worse bottleneck than what it replaces.

So the grid has to be re-run for the new shape, over:

- intra-op threads for the shared session: 1, 2, 4, 8, 16;
- server threads: 1, 2, 4 (KataGo's `numNNServerThreadsPerModel`, each
  needing its own session — sessions are `&mut` for `run`);
- concurrent games: 1, 4, 8, 12.

`crates/tk-arena/examples/ort_thread_scaling.rs` already sweeps the first
and the third; it needs the second axis and a mode that routes through the
service.

**Do not ship this without that grid.** The whole item is a throughput
change, and it replaces a configuration that was measured with one that was
not.

## 5. Risks worth naming before they bite

- **Blocking and the thread pool.** Each game thread blocks while its batch
  is in flight. Server threads must be outside the pool that runs games, or
  a full pool deadlocks. The arena uses `rayon`; the service must own its
  own threads.
- **Determinism — decided, and it is now a requirement rather than a
  risk.** Gonza chose on 2026-09-20 to accept the loss: batch composition
  depends on which games are queued together, ONNX may pick a different
  kernel per batch size, and a near-tied root can therefore flip. The
  consequence is that **re-running an experiment no longer reproduces it
  game for game** — the seventh-decimal difference is the cause, not the
  effect. Elo stays valid; exact replay does not. ADR 0010's addendum of
  that date records it.

  What that decision *requires* of this implementation: **`--threads 1`
  must stay bit-exact.** With one game in flight there is nothing to batch
  across, so the service has to degenerate to today's behaviour by
  construction, not merely usually. It costs nothing and it keeps the two
  things worth keeping — replaying a suspicious game, and a deterministic
  mode for tests that assert exact games. An implementation without it has
  not implemented the decision.
- **Where it does not help.** The terminal regime never calls the network,
  so it gains nothing here — and item 1.2's own measurement shows batching
  *loses* 13-35% there. Report the two regimes separately, as
  `benches/RESULTS.md` now does.
- **The GPU stays out.** lc0's own heuristic puts the optimal batch for a
  256-wide model on a 24-SM card at about 24, and sets `min_batch = 4`
  because below that there is no gain and there is output variance. Even
  at 108 the case is not made. Revisit only if the network grows by an
  order of magnitude (item 1.4).

## 6. Done when

- One session per process, batch-size distribution reported for 1, 4, 8, 12
  concurrent games.
- The thread grid of §4 re-run, and the chosen configuration justified by
  it rather than inherited.
- Aggregate simulations/s before and after, **split by regime**, in
  `benches/RESULTS.md`.
- The ADR 0010 determinism question answered explicitly, either by
  construction or by a dated addendum.
- An Elo measurement at equal time, like the two speedups before it — by
  the slope measured on 2026-09-20, roughly +60 Elo per doubling of search
  in the phase that decides games.
