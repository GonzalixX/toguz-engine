# Phase 5 Plan — Neural agents via self-play

Reference: `docs/history/project-brief.md` §5 Phase 5, §6 (self-play is the bottleneck, not training), §7 (experimental methodology). ADR: 0016 (Step 0). Phase 4 closed in `docs/history/fase-4.md` §Closing.

## Objective

Two new agents: `mcts`/`uct` (baseline MCTS/UCT without a network, a reference) and `az`/`gumbel-az` (Gumbel AlphaZero: policy/value/margin network + PUCT with Gumbel selection at the root). Brief acceptance criterion: the neural agent beats the best classical agent (`ab-nnue`, Phase 4) **at equal real time**, inference cost included — not at equal nodes.

## GPU training stack

Training the policy/value/margin network uses the same stack as `python/nnue` (Phase 4): PyTorch resolved against an explicit CUDA index via `uv` (`[[tool.uv.index]]`/`[tool.uv.sources]` in `python/nnue/pyproject.toml`, CUDA 12.6, ADR 0015 addendum "training wasn't using GPU..."), same `uv` pattern as the rest of `python/`. Same criterion as ADR 0015's "GPU always for training, never for inference inside the search": `tk-search::mcts`'s inference evaluates one position at a time, with no batch to amortize over; `bins/tk-selfplay`'s self-play, on the other hand, does group many simulations in parallel and is where batched inference against the GPU (via `ort`/ONNX in `tk-net`) pays off.

**A nuance for this phase, different from ADR 0015 by Gonza's explicit decision:** if CUDA isn't available, this phase's network training warns very visibly and **continues on CPU**, instead of stopping with an error as ADR 0015 decides for `python/nnue`. ADR 0015's reason (Phase 4's three training rounds ran on CPU with nobody noticing, with only one easy-to-miss log line) is respected here too: what isn't tolerated is *silence*, not the *fallback* to CPU itself. It isn't an accidental inconsistency between phases, it's a different criterion adopted on purpose for this one.

Step 6 (the training project in `python/`, the real dataset from `bins/tk-selfplay`, ONNX export) is built by this same line of work, not a parallel session — the two Python↔Rust contracts (the self-play dataset format, D5; the `.onnx` input/output shape, D3-D4) are fixed in ADR 0016 and don't depend on what gets decided here. Steps 1-5 (MCTS/PUCT/Gumbel search, the `tk-net` crate, `tk-selfplay`) also didn't wait on this decision and don't wait on anyone now.

## Scope

**In:**

- Baseline pure MCTS/UCT (UCT formula, no network, random *rollout*) to have a strength reference.
- Generic tree engine in `tk-search` (`LeafEvaluator`, `Selection::{Uct, Puct}`) shared by both agents (ADR 0016 D1-D2).
- New crate `tk-net`: ONNX inference (`ort`, already authorized by brief §1.1) of the policy/value/margin network, with `evaluate`/`evaluate_batch` from day one (ADR 0016 D3).
- Gumbel top-*k* + *sequential halving* selection at the root, simple PUCT elsewhere in the tree (ADR 0016 D7) — the piece that makes playing well with 16-32 simulations viable.
- Network input = `tk_nnue::encoding::encode` reused (ADR 0016 D4); history planes as `[DECISION TO MEASURE]`.
- `bins/tk-selfplay`: parallel self-play in Rust with batched inference, an own columnar dataset with three targets (MCTS-improved policy, result, margin — ADR 0016 D5).
- `mcts`/`uct` and `az`/`gumbel-az` agents in `tk-agents`.
- SPRT `az` vs. `ab-nnue` at equal real time (brief acceptance criterion), recorded in `experiments/ELO.md`.
- Explicit vigilance of the loss by game phase (Phase 4's postponed pending item, the Oware/Neumann and Gros literature warning) before closing this phase.

**Out:** opening book and competitive consolidation (Phase 6), generalizing endgame tablebases to Kozdatu/the full game (Phase 3, closed with that scope), changes to `tk-core`'s public contract (stop and ask if any decision needed them).

## Prerequisites

- `python/` gains the training project for the policy/value/margin network (same stack as `python/nnue`, see "GPU training stack" above) with ONNX export, same `uv` pattern as `python/nnue`/`python/tuning`/`python/alphazero-bridge`.
- New heavy Rust dependency: `ort` (ONNX Runtime bindings), already authorized by brief §1.1, isolated in `crates/tk-net` (ADR 0016 D3) so it doesn't burden the build of anyone who doesn't need it.
- `tk-net` depends on `tk-core` and on `tk-nnue` (only for `encoding::encode`, ADR 0016 D4); it doesn't depend on `tk-search`. `tk-agents` now also depends on `tk-net`.

## Steps

Each step ends with fmt, clippy `-D warnings`, green tests and a conventional commit.

### Step 0 — Plan and ADR (`docs:`)

This plan and `docs/adr/0016-mcts-gumbel-alphazero.md`. Update `docs/adr/README.md` and `docs/architecture.md`.

### Step 1 — Generic tree engine + baseline MCTS/UCT (`feat(search):`)

`crates/tk-search::mcts`: arena-based node/tree (`Vec`, no `Rc`/`RefCell`/`unsafe`), `trait LeafEvaluator`, `enum Selection::{Uct, Puct}`, `UniformRollout` (the module's own RNG, ADR 0016 D2). No network dependency: it can be implemented, tested and measured without waiting for the parallel training session. Tests: stone-conservation invariant in the *rollout*, `mcts` always plays legal moves, matches exhaustive search on Bestemshi for trivial positions (1-2 stones in play), determinism with a fixed seed.

`mcts`/`uct` agent in `tk-agents` (`Selection::Uct` + `UniformRollout`, `simulations`/`c` parameters in the spec, same `name:key=value` pattern as the rest).

### Step 2 — `tk-net` crate (`feat(net):`)

`PolicyValueNet::{load, evaluate, evaluate_batch}` over `ort`, input via `tk_nnue::encoding::encode` (ADR 0016 D4), three named outputs (policy/value/margin) validated on load (same defensive criterion as `tk_nnue::quant::QuantizedNetwork::load` with `safetensors` metadata). Can be tested with a minimal hand-exported network (random weights, fixed architecture) without waiting for the parallel session to train anything real — this step's test is "loads and produces outputs with the right shape", not "plays well".

### Step 3 — `Selection::Puct` + network adapter as `LeafEvaluator` (`feat(search,agents):`)

`Selection::Puct` in `tk-search::mcts` (non-root nodes). An adapter in `tk-agents` implementing `LeafEvaluator` for `tk_net::PolicyValueNet`: masks/renormalizes `policy_logits` over `tk-search`'s legal moves (which `tk-net` doesn't know about), passes `value` through unchanged. With Step 2's minimal network, this is enough to test the end-to-end wiring.

### Step 4 — Gumbel selection at the root (`feat(search):`)

Gumbel top-*k* + *sequential halving* + `completedQ` (ADR 0016 D7), isolated within `tk-search::mcts`'s tree (a root-only parameter, doesn't affect interior nodes). Tests: with `m = legal_moves` (no truncation) and a large budget, the target policy converges toward playing the exact-value-maximizing move on Bestemshi positions where the ground truth is known (the endgame tablebase, Phase 3); determinism with a fixed seed in the Gumbel sampling.

`az`/`gumbel-az` agent in `tk-agents` (D3+D7, `net=<path.onnx>` mandatory, fails fast if it doesn't load — ADR 0016 addendum "Step 4").

### Step 5 — `bins/tk-selfplay` (`feat(selfplay):`)

Parallel self-play (`rayon`, same threading pattern as the arena) with batched inference against `tk-net` (measure the simulation/inference time split first, brief §6, before optimizing anything). Own columnar dataset (ADR 0016 D5) at `experiments/datasets/<ruleset>/selfplay-az-*.tkds`, gitignored. Can be exercised end to end with Step 2's minimal network (not playing well, but validating format/parallelism/*checksum*) before having a really trained network.

### Step 6 — Real training and the first network

With the training stack already decided (see "GPU training stack" above), create the training project in `python/`, generate a real dataset with `tk-selfplay` (a minimal network or `ab-nnue`-guided as a cold-start *bootstrap* if needed), train the three-head network, export to ONNX and validate with `tk-net` that it loads and produces reasonable outputs. Watch the loss by game phase (Phase 4's postponed pending item) from the first round, not at the end.

### Step 7 — SPRT and closing

Brief acceptance criterion: `az` beats `ab-nnue` by SPRT **at equal real time** (not nodes, because network inference has a real cost the criterion requires accounting for), recorded in `experiments/ELO.md`. If it doesn't meet it, diagnose before discarding the architecture (candidates: too few simulations, a self-play dataset too small/not diverse enough, overfitting to endgames — check the loss by phase before anything else).

## Acceptance criteria (brief §5 Phase 5)

| # | Brief criterion | Where it's checked |
| --- | --- | --- |
| 1 | The neural agent beats the best classical agent at equal real time (inference cost included) | Step 7, SPRT `az` vs. `ab-nnue`, `experiments/ELO.md` |

## Risks

- **Overfitting to endgames** (the same Oware literature warning Phase 4 postponed watching explicitly): this time it isn't postponed — Step 6 watches the loss by phase from the first training round.
- **A poorly implemented Gumbel is hard to spot at a glance** (the tree keeps playing reasonable-looking moves even with a subtly wrong `completedQ`): mitigation, Step 4 verifies against the exact ground truth of Bestemshi's endgame tablebases where they exist, not just "plays moves that look reasonable".
- **`ort` is a heavy native dependency** (the ONNX Runtime library, not just Rust): isolated in `tk-net` (ADR 0016 D3) so it doesn't penalize the build of whoever doesn't need it; if in practice it complicates cross-platform builds more than expected, that's a review of the decision, not a reason not to start.
- **The network architecture may change after the first training rounds (Step 6)**: mitigation, ADR 0016's contracts (dataset format, ONNX input/output shape) are the only real coupling between training and the rest of this phase; as long as they're respected, `tk-net`/`tk-search::mcts` don't need to be reopened.

## Closing (2026-09-17)

Phase 5 closed. The brief's only §5 Phase 5 acceptance criterion is
met and measured: **`az` beats `ab-nnue` at equal real time**, with the
network's inference cost included, by SPRT with `elo0=0, elo1=20`
(**+97.1 Elo [+65.2, +130.8]**, 200 pairs at `movetime=100`, H1 verdict, plus
confirmation with inverted labels in the same direction). Full record
in `experiments/log/2026-09-17-phase5-step7-az-gen7-vs-ab-nnue.md` §"Phase 5 — Step 7".

- **Champion network: `experiments/nets/kazakh/az-gen7.onnx`.**
- **Full curve at equal clock** (the brief's criterion doesn't fix a control,
  so the whole range was measured and is reported in full, not just the
  favorable point): +140.4 at 50 ms, +73.5 at 100 ms, +142.1 at 250 ms, +77.2 at
  500 ms, +104.4 at 1000 ms and +124.5 at 2000 ms. All six estimates are
  positive and no control favors `ab-nnue`; four of the six intervals exclude
  zero, and the two that don't (500 and 2000 ms) have the smallest samples, 32
  and 16 pairs, because the cost per game grows with the control.
- **Diagnostic at equal nodes**, which is not the criterion: +168.4 at
  `nodes=5000` and +154.1 at `nodes=20000`. `az` wins there too, and by a
  wider margin —at equal node count it isn't charged for inference—, but the
  criterion **doesn't depend** on that advantage to be met.

### What you need to know to touch this code later

The full lab notebook, with the fifteen training rounds and the
reasoning behind each decision, is in **`experiments/az-training.md`**; the
decisions touching contracts, in ADR 0016's "Steps 6 and 7" addendum. The
summary of what really shapes later work:

1. **The big levers were about data, not architecture.** Self-play simulations
   32 → 64 (+373.6 Elo), gradient split between heads
   (+221.1 Elo) and the generational loop (from −154.1 to +124.5 against `ab-nnue` over
   four rounds: the campaign starts at generation 4, so `az-gen7` is
   the fourth one). Network size didn't change anything measurable, and raising
   simulations from 64 to 128 didn't either; both conclusions were measured with 24 to
   60 pairs, without power to detect less than ~100 Elo (diary round 8),
   and Phase 7 put them back on the table.
2. **The value head learns the game's result, not the margin**
   (`--w-result 1.0`). It's a deviation from ADR 0016 D2, documented in its
   addendum: the type contract doesn't change, but the `Score` `AzAgent`
   reports can no longer be read as stones of advantage.
3. **The repetition window (`WINDOW=2`) is adopted and measured** (+55.5 Elo
   [+7.9, +105.2] against its control). Its limit today is the machine's
   memory, not the criterion.
4. **A 24-pair match doesn't distinguish anything below ~100 Elo.** Measured
   with an accidental null control: two byte-for-byte identical networks gave
   +29.0 Elo [−60.6, +122.8]. It's method rule 7 of the diary and it's worth
   respecting before celebrating any improvement.
5. **Known and unfixed defect: `bins/tk-selfplay`'s `--seed` doesn't generate
   independent data**, it only permutes the same games
   (`mix(cfg.seed ^ i)`, `selfplay.rs:203`). It's the first pending fix of
   the next phase. `tk-arena` doesn't have this problem. **Fixed when
   Phase 6 opened** (`mix(mix(cfg.seed) ^ i)`, with a regression test); the
   datasets generated before and after that change aren't comparable at
   equal seed (`experiments/az-training.md` carries the fix's addendum).
6. **The determinism check Step 5 left pending is done**: with a really
   trained network, `tk-selfplay` at 1, 4 and 12 threads produces byte-for-byte
   identical files. `tk-net`'s *intra-op* threads don't need to be pinned.
7. **Batched inference remains postponed, with its reopening criterion
   untriggered**: a full generation (self-play + training + arena) is
   619-741 s (`experiments/az-campaign-kazakh.csv`, excluding generation 13's
   outlier). The equal-nodes diagnostic bounds what's there at roughly
   50-80 Elo.

### Deviations from the original plan

- **Step 5 called for batched inference against GPU in self-play.** It hasn't
  been implemented, and the reason is measured, not assumed: the reopening
  criterion ADR 0016's "Step 5" addendum set —"if a dataset generation round
  stops fitting in a reasonable time"— hasn't triggered. It's left for
  Phase 6 with a known value bound.
- **Gumbel's D7 values (`c_visit`, `c_scale`, `c_puct`, `m`) are still
  unswept by SPRT**, which is what D7 itself said should be done. It's
  not an oversight: the data levers were worth hundreds of Elo and got used up
  first. Diary round 6 also leaves a concrete lead about `c_visit` for
  whoever picks this back up.
- **The "overfitting to endgames" risk is still alive.** Step 6 did meet
  what the plan required —watching the loss by game phase from the first
  round, which is what Phase 4 had postponed— and that vigilance's
  result is that the bias exists: the policy is noticeably better at
  endgame than at opening, in every round measured. Watched and documented,
  not fixed; weighting opening positions more in the loss is cheap to try and
  wasn't tried.
