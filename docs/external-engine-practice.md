# How chess and Go engines solve the problems we have

Researched 2026-09-20, with sources, because this project kept reasoning
about "what Leela does" from memory and got it wrong at least once. Three
questions were asked: how MCTS engines batch neural-network evaluations,
whether a GPU pays for a small network, and how engine testing adjudicates
decided games.

Facts are cited. Where a source could not be found, or sources contradict
each other, that is stated rather than filled in.

---

## 1. Batching neural-network evaluations across concurrent searches

### KataGo: one central queue, and it never waits to fill a batch

One `NNEvaluator` per process (`cpp/neuralnet/nneval.cpp`) with a global
`queryQueue` and `numNNServerThreadsPerModel` server threads:

```cpp
int desiredBatchSize = std::min(maxBatchSize, maxRowsToSendPerBatch.load(...));
bool gotAnything = queryQueue.waitPopUpToN(resultBufs, desiredBatchSize);
```

`waitPopUpToN` (`cpp/core/threadsafequeue.h`) blocks **only while the queue
is empty**; once anything is queued it takes `min(size, n)` and dispatches.
No linger timer, no minimum batch size. Batch size is an emergent property
of how many games are in flight, not a policy.

- https://github.com/lightvector/KataGo/blob/master/cpp/neuralnet/nneval.cpp
- https://github.com/lightvector/KataGo/blob/master/cpp/core/threadsafequeue.h

Their sizing rule, stated by the project:
> "(number of GPUs you will use * nnMaxBatchSize) >= (numSearchThreads *
> num-analysis-threads), so that when each thread tries to request a GPU
> eval, your batch size summed across GPUs is large enough to handle them."

— https://github.com/lightvector/KataGo/blob/master/docs/Analysis_Engine.md

Real config values (https://github.com/lightvector/KataGo/tree/master/cpp/configs):

| Config | Use | `numGameThreads` | `numSearchThreads` | `nnMaxBatchSize` | `maxVisits` |
| --- | --- | ---: | ---: | ---: | ---: |
| `training/selfplay1.cfg` | self-play | 128 | **1** | 128 | 600 |
| `training/selfplay8b.cfg` | self-play, 8 GPU | **1600** | **1** | 400 | 1000 |
| `training/gatekeeper1.cfg` | gating | 128 | **1** | 128 | 150 |
| `configs/match_example.cfg` | tournament | 8 | 1 | 32 | 500 |

**The load-bearing observation: `numSearchThreads = 1` everywhere.** Each
game contributes one pending leaf at a time, and the batch is built
**entirely by grouping across games**. Virtual loss is nearly irrelevant to
their batching (it only acts within a multi-threaded search).

### Leela Chess Zero: per-search collection, plus a batching backend

`SearchWorker::ExecuteOneIteration` gathers a per-worker `minibatch_`
(`src/search/classic/search.cc`). Defaults in
`src/search/classic/params.cc`: `minibatch-size = 0` (means "whatever the
backend recommends"), `max-collision-events = 917`,
`max-collision-visits = 80000`, `out-of-order-eval = true`.

> **The lc0 wiki contradicts the code** — it still documents
> `minibatch-size 256`, `max-collision-events 32`,
> `max-collision-visits 9999`. Cite the code, not the wiki.
> https://github.com/LeelaChessZero/lc0/wiki/Lc0-options

Cross-game batching is a *backend*, not part of the search: the
`multiplexing` backend "combines NN eval requests from several threads (in
selfplay case, those threads come from different games), and sends them
further to child backend as a single batch."
— https://lczero.org/blog/2019/04/backend-configuration/

Self-play defaults: `--parallelism = 8` (games in parallel), `--threads = 1`
(CPU workers per game) — the same shape as KataGo.

### Bigger batches cost strength, and virtual loss does not fix it

lc0's own strength testing: *"1024 batchsize never wins. Non-default node
collisions never wins."* — 1024bs/256nc vs default measured
**−25.01 ± 36.08 Elo**.
— https://lczero.org/dev/wiki/batchsize-node-collisions-testing/

And from their design notes: lc0 reaches batches of ~1200 in practice;
allowing 10,000,000 collisions only got to ~1800, with the conclusion
**"virtual loss doesn't help to prevent collisions"**.
— https://lczero.org/dev/old/lc2/batching/

**So the way to a bigger batch is more concurrent games, not waiting
longer or forcing collisions.**

---

## 2. GPU versus CPU for a small network

### The only published threshold heuristic found

lc0's CUDA backend derives its batch size from the device
(`src/neural/backends/cuda/network_cuda.cc`):

```cpp
min_batch_size_ = options.GetOrDefault<int>("min_batch", std::min(4, max_batch_size_));
// "it is common that for sizes less than 4 there is no performance gain,
//  but there is variance in the outputs"
size_t model_size = (std::bit_width(kNumFilters) + 1) / 2;
if (model_size > 5) opt_batch_size_ = deviceProp.multiProcessorCount / (model_size - 4);
else                opt_batch_size_ = deviceProp.multiProcessorCount * (6 - model_size);
```

Applied to this project's hardware — an RTX 4060 Laptop has **24 SMs**, and
a width of 256 gives `model_size = 5` — the heuristic yields an optimal
batch of about **24**. Caveat: it is calibrated for convolutional and
transformer models on 8×8 boards, not a dense 130k-parameter MLP, so treat
the direction (optimal batch ∝ SMs, shrinking with model size) as the
transferable part.

### GPU's margin over CPU is small even for a much larger network

lc0 benchmarks for a 10×128 residual net (≈2-3M parameters, 2018 hardware):
CPU with OpenBLAS/MKL reached 300-1010 nps; a GTX 1060 reached 2650 and a
1080 Ti 2500. **A ratio of about 2.5-3x**, for a model 20-30x larger in
FLOPs than this project's.
— https://github.com/LeelaChessZero/lc0/wiki/Benchmarks

KataGo ships an Eigen (pure CPU) backend and reports *"10 to 20 playouts
per second"* with small networks, described as "quite significantly slower"
than GPU — but without a controlled side-by-side table.
— https://github.com/lightvector/KataGo/blob/master/README.md

### Declared gaps

- **No published CPU-vs-GPU curve exists for a dense ~130k-parameter MLP.**
  Nobody has needed one.
- No controlled benchmark of KataGo `b6`/`b10` on Eigen versus GPU.
- The "2-10 µs per CUDA kernel launch" figure circulates only in secondary
  sources, not in NVIDIA or ONNX Runtime documentation. Treat it as an
  order of magnitude.

### The ONNX Runtime threading fact that mattered most

> `intra_op_num_threads = 0` (the default) creates *"extra threads per
> additional physical core … affinitized to that core"* — **per session** —
> and `allow_spinning` defaults to 1: *"controls whether additional INTRA
> or INTER threads spin waiting for work."*

— https://onnxruntime.ai/docs/performance/tune-performance/threading.html

This project ran one session per concurrent game with those defaults. The
measurement that followed (`benches/RESULTS.md`, 2026-09-20) found **2.1x**
from setting one intra-op thread — and that disabling spinning alone gained
nothing, so the cost is splitting the GEMM, not the spin-wait.

---

## 3. Adjudicating decided games in engine testing

### cutechess-cli

- `-resign movecount=N score=S [twosided=…]` — resign when a score stays
  at least S centipawns below zero for N consecutive moves. `twosided`
  defaults to `false`.
- `-draw movenumber=N movecount=M score=S` — draw when **both** engines
  stay within S of zero for M moves, after move N. **Captures and pawn
  moves reset the counters**, so it only fires in static positions.
- `-maxmoves n` — defaults to 0, i.e. disabled.
- **No defaults**: without the options, cutechess-cli does not adjudicate.

— https://github.com/cutechess/cutechess (`docs/cutechess-cli.6.txt`)

### fishtest removed resign adjudication in 2026

The current worker (`worker/games.py`) passes only:

```python
["-draw", "movenumber=34", "movecount=8", "score=20"]
```

Resign adjudication was removed in
https://github.com/official-stockfish/fishtest/pull/2589, with the
measurement that motivated it:

> *"did an analysis on a long test seems like this adds about **3.8%
> additional time**. Adjudication was generally very accurate (**1 wrong
> game out of 144429**)."*

So resign adjudication saved 3.8% of test time at an error rate of ~7×10⁻⁶,
and they judged that not worth the loss of mate-finding validation. **The
public fishtest documentation still shows `-resign movecount=3 score=600`
and is out of date.**

> **A correction worth keeping, because automated summaries get it wrong.**
> Stockfish issue #1904 contains three figures near 71-73 Elo. Those are
> **not** the bias introduced by adjudication — they are SF-dev vs SF10
> measured *without* adjudication, so that the same difference could be
> compared against the adjudicated measurement. Their consistency is the
> argument that adjudication is *not* distorting much.
> https://github.com/official-stockfish/Stockfish/issues/1904

**No controlled study quantifying adjudication's Elo bias, with confidence
intervals, could be found.** What exists is the error rate above and a
theoretical argument.

### Go: self-play and strength measurement adjudicate differently

| | Self-play (generating data) | Gating / tournament (measuring strength) |
| --- | --- | --- |
| **KataGo** | **No resignation.** Keeps playing with reduced visits (`reduceVisitsThreshold = 0.9`, lookback 3, floor 100) and **down-weights those positions to 0.1** in training | **Resigns**: `-0.90` / 5 turns (gating), `-0.95` / 6 turns (match) |
| **Leela / AlphaZero** | **Resigns**, but the threshold is calibrated to keep false positives under 5%, measured on the 10-20% of games played out | cutechess-style adjudication, outside the training loop |
| **Stockfish/fishtest** | n/a | Draw adjudication only, since 2026 |

KataGo's stated reason for not cutting self-play games:

> *"continued play with reduced visit caps costs only slightly more but
> results in cleaner and less biased training targets, reduces
> infrastructural complexity [such as monitoring for the rate of incorrect
> resignations], and enables the final ownership and final score targets to
> be easily computed."* — https://arxiv.org/pdf/1902.10565 (Appendix D)

And AlphaGo Zero's calibration, which Leela implements
(`--resign-playthrough`, reporting `GetWorstEvalForWinnerOrDraw`):

> *"The resignation threshold is selected automatically to keep the
> fraction of false positives … below 5%. To measure false positives,
> resignation is disabled in 10% of self-play games and played until
> termination."* — https://augmentingcognition.com/assets/Silver2017a.pdf

**Why they differ.** When *measuring strength*, an adjudication error is
bounded, symmetric noise. When *generating data*, cutting games biases the
distribution systematically: the network never sees won endgames, so it
never learns to convert them, which degrades the evaluations that decide
the cut.

---

## 4. What this implies for this project

Recorded so the reasoning is not redone from memory:

- **Cross-game batching is the design** (roadmap 1.8), not
  waiting-to-fill and not bigger within-search batches.
- **The GPU is not worth enabling at 130k parameters**, and the lc0
  `min_batch = 4` note says batches of 2-9 are actively counterproductive
  there. Revisit only if the network grows by an order of magnitude.
- **Score-based adjudication was measured and rejected here** (roadmap
  1.9): in this game one capture swings the margin by 10+ stones, so stone
  margin is not monotone in information the way chess material is.
  Evaluation-based adjudication remains untested because `.tkn` records no
  evaluations, and Gonza declined to change that format on 2026-09-20.
- **If adjudication is ever revisited for self-play**, KataGo's answer —
  keep playing with reduced visits and a 0.1 training weight — is the one
  with a published rationale, and it avoids the false-positive monitoring
  that AlphaZero's approach requires.
