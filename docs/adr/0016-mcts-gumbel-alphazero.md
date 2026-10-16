# ADR 0016 — Phase 5: MCTS/UCT, policy/value/margin network, and Gumbel AlphaZero

- **Status:** Accepted
- **Date:** 2026-09-16
- **Phase:** 5

## Current status (2026-09-20)

D1 (tree in `tk-search`) and D2 (`LeafEvaluator`) stand; `mcts.rs`
became the module directory `crates/tk-search/src/mcts/` (2026-09-20,
D1's design unaffected). D3's `evaluate_batch` went unused until
2026-09-20, when batched inference was wired into `search_gumbel`
(candidate-axis batching; deterministic evaluators unaffected,
`UniformRollout`'s output reordered but `best_move` is not). D5's
dataset format gained a `TKSP` magic and a `ply` field (2026-09-17),
moved to `tk-formats::selfplay_dataset` (2026-09-20), and gained its
own `.tksp` extension in place of the shared `.tkds` (2026-09-20,
later; same bytes). D6 stands,
but training switched the value head's target from normalized margin
to game result (`--w-result 1.0`, worth +221 Elo) — the type contract
is unchanged, only what the number means. D7's schedule was fixed
twice: rounds now double only while a full round still fits the clock,
and the last round sizes itself to what remains rather than being
cut and discarded (both 2026-09-20). `normalise_q` stays `false` by
default (measured 2026-09-18: passes screening, fails decision). The
whole constant sweep closed on 2026-09-20 (roadmap 1.3):
`m` is inert at 9 root children, `c_visit` is near-redundant with
`c_scale`, `c_puct` is flat-to-negative across a 5x range, and
`c_puct = 1.5` stays (`experiments/log/2026-09-20-roadmap-1.3-closing-gumbel-sweep.md`).
Since 2026-09-24 the tree proves wins (MCTS-Solver) and a proven win
decides the move, fastest first, whatever D6's value, the visits or D7's
halving say (addendum 2026-09-24).
Since 2026-10-06 the Gumbel tree is a forest of per-root-child sub-arenas and
one game can run on several threads with exactly 1 thread's result at fixed
nodes (addendum 2026-10-06, roadmap 4.3; strength not measured yet).

## Context

`docs/history/fase-5.md` (Paso 0) leaves open the implementation decisions the brief (§5 Phase 5, §3) does not fix: the brief says *what* to build (a baseline MCTS/UCT with no network, the main Gumbel AlphaZero agent, a network with three heads, parallel self-play in Rust with batched inference) but not *how* it fits into the already-existing workspace (Phases 0-4 closed: `tk-core`, `tk-search` with PVS/MTD(f), `tk-eval`, `tk-tablebase`, `tk-nnue`, `tk-agents`).

Important starting constraint: **a parallel session of Gonza's is deciding, on its own, which GPU library to use to train the network in Python** (training framework/backend choice). This ADR and the Phase 5 plan decide nothing about that piece: they fix the data contract (self-play dataset format) and the weight contract (ONNX) that connect it to the Rust side, so both lines of work can move forward without blocking each other or stepping on each other's files.

New heavy dependency: the brief (§1.1) already authorizes `ort` (ONNX Runtime bindings) to run the policy/value networks in Rust — this is not a decision this ADR reopens, it only decides **where** in the workspace it is linked.

## Options

- **Where the MCTS/PUCT search tree lives.** (a) A new crate (`tk-mcts`), isolated from `tk-search`. (b) Inside `tk-search`, as a new module next to `search`/`tt` — the brief (§3) already places it there explicitly (`tk-search/ # alpha-beta (PVS), transposition table, MCTS/PUCT`), and it shares `tk-core`/`tk-eval` with the classic search without gaining anything from being separate.
- **How MCTS/UCT (baseline, no network) and PUCT/Gumbel (main, with network) coexist.** (a) Two independent tree implementations, one per agent. (b) A single generic tree engine over an evaluable leaf (`LeafEvaluator`): the baseline uses a uniform random rollout + the classic UCT formula; the main agent uses the network (policy + value, no rollout) + PUCT/Gumbel selection. They share the node, expansion, backpropagation, and visit accounting.
- **Where `ort` is linked.** (a) Directly in `tk-search`, next to the tree. (b) `tk-search` defines the `trait LeafEvaluator` and the generic tree, with no dependency on `ort` at all; a new crate `tk-net` (dependency on `ort` + `tk-nnue` to reuse `encoding::encode`) implements the network evaluator; `tk-agents` is the one that connects `tk-net` to `tk-search::mcts` when building the `az` agent. `ort` is a considerably heavier dependency than `safetensors` (it links a native ONNX Runtime library, not just pure Rust) — keeping it out of `tk-search` avoids every binary that already depends on `tk-search` today (benches, `tk-engine` with no network, classic search tests) dragging in that native library without needing it.
- **Network input format.** (a) Specify a new encoding from scratch for Phase 5. (b) Reuse `tk_nnue::encoding::encode` (237 values, ADR 0015 D1) as the base input, plus optional history planes — this avoids divergence between what was already verified in Phase 4 and the new work, and AlphaZero does not need a very different input from NNUE (both are "current state encoded", the difference is in the output heads, not the input).
- **Self-play dataset format.** (a) A real columnar format (Arrow/Parquet), faithful to the letter of the brief but a new heavy dependency in a Rust binary just to write it. (b) Same spirit as `tk_nnue::dataset` (ADR 0015 D1): a bespoke binary file of fixed-size records, CRC-32 checksum, no new dependency, read from Python with structured NumPy — an already-accepted precedent, already written once in this same repository.
- **Root selection for Gumbel AlphaZero.** (a) Implement standard AlphaZero PUCT at the root too (classic Dirichlet noise). (b) Gumbel top-*k* + sequential halving at the root (Danihelka et al., *Policy improvement by planning with Gumbel*, ICLR 2022) — this is the piece the brief explicitly asks for because it works well with few simulations (16-32), which is this game's case (branching ≤ 9). Interior (non-root) nodes use simple deterministic PUCT, with no noise — the paper's Gumbel mechanism applies only at the root.

## Decision

- **D1 — Tree location.** Option (b): a new module `crates/tk-search/src/mcts.rs`. `Position` is cloned at each node (33 bytes, ADR 0003 already assumes copying `Position` is cheap — `Undo` is already a full snapshot) instead of keeping a `make_move`/`unmake_move` stack shared across tree branches, which does not fit non-linear exploration. There is no transposition table shared with PVS: MCTS keeps its own tree in a `Vec` (an index-based node arena, no `Rc`/`RefCell`, no `unsafe`).
- **D2 — Generic engine + `LeafEvaluator`.** Option (b):

  ```rust
  pub trait LeafEvaluator {
      /// Priors sobre las jugadas legales (no necesariamente normalizados;
      /// el árbol los normaliza) y valor de la posición desde el punto de
      /// vista de quien mueve, en `[-1, 1]` (margen normalizado:
      /// `(kazan_propio - kazan_rival) / total_stones`, mismo signo que
      /// `tk_core::Score`, pero flotante y acotado para estabilidad de
      /// entrenamiento — igual convención que AlphaZero).
      fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval;
  }
  pub struct LeafEval { pub priors: Vec<(Move, f32)>, pub value: f32 }
  ```

  Two implementations:
  - `UniformRollout` (baseline, lives in `tk-search`, no new dependencies): uniform `priors` (`1/n` over legal moves), `value` = the result of a uniform random rollout down to a terminal position, using a module-local xorshift64 (same pattern as `tk_agents::rng`, deliberately duplicated rather than shared — `tk-search` cannot depend on `tk-agents`, which already depends on `tk-search`, and a 15-line utility does not justify touching `tk-core`'s public contract to centralize it, see ADR 0009).
  - Network evaluator: outside `tk-search` (D-ort below), implements the same `trait LeafEvaluator` but with no rollout — it uses the network's policy and value directly.
  - Node selection: parameterized by an `enum Selection { Uct { c: f32 }, Puct { c_puct: f32 } }`. `Uct` is the classic formula `Q + c·√(ln(N_padre+1)/(n_hijo+1))` (baseline). `Puct` is AlphaZero's formula `Q + c_puct·P(s,a)·√(N_padre)/(1+n_hijo)` (main agent, non-root nodes).
  - `mcts`/`uct` agent (baseline, `tk-agents`): `Selection::Uct` + `UniformRollout`, no network, zero dependency on `ort`/`tk-net`.

- **D3 — `ort` isolated in `tk-net`.** Option (b): new crate `crates/tk-net`, dependencies `tk-core`, `tk-nnue` (only for `encoding::encode`) and `ort`. It exposes:

  ```rust
  pub struct PolicyValueNet { /* ort::Session */ }
  pub struct NetEval { pub policy_logits: [f32; MAX_PITS_PER_SIDE], pub value: f32, pub margin: f32 }
  impl PolicyValueNet {
      pub fn load(path: &Path) -> Result<Self, NetError>;
      pub fn evaluate(&self, rs: &Ruleset, pos: &Position) -> NetEval;
      pub fn evaluate_batch(&self, rs: &Ruleset, positions: &[Position]) -> Vec<NetEval>;
  }
  ```

  `evaluate_batch` exists from day one (not as a late optimization): the brief requires "batched inference against the GPU" for Rust self-play to be cheap, and designing the API without batching would force a rewrite later. `tk-search` does not depend on `tk-net` or `ort`; `tk-agents` does, and it is the one that implements `LeafEvaluator` for `PolicyValueNet` (adapter: it interprets `policy_logits` with the legal-move mask that `tk-search::mcts` does have, applies softmax only over those, and passes `value` through as is — `margin` is not used by the tree for now, see D6).
- **D4 — Network input: reuses `tk_nnue::encoding`.** Option (b): `PolicyValueNet` builds its input with `tk_nnue::encoding::encode` (237 values, already specified in `docs/nnue-encoding.md` and verified in Phase 4), without duplicating it. History planes (positions from earlier moves) remain `[DECISIÓN A MEDIR]`: the training step measures whether they add Elo before committing to them — if added, it is an additive extension of `tk-nnue::encoding` (a new `encode_with_history`), not a rewrite.
- **D5 — Self-play dataset format.** Option (b): same spirit as `tk_nnue::dataset` (ADR 0015 D1), a bespoke binary file with header + fixed-size records + CRC-32. It lives in `bins/tk-selfplay` (not in a shared crate: neither `tk-search` nor `tk-net` needs to read it back, only Python consumes it, same criterion by which `nnue-dataset` in `bins/tk-tools` did not justify its own crate). Each record: the already-encoded input vector (237 values, D4) + the MCTS-improved target policy (`π` over up to 9 moves, D7) + the game's real result (`z`) + the final margin (`m`) — same "three targets" criterion the brief asks for the three heads. Path: `experiments/datasets/<ruleset>/selfplay-az-*.tkds`, gitignored (same pattern as Phase 4).
- **D6 — Three heads and how the tree uses them.** Policy (≤ 9 logits, one per possible pit, same index convention as `tk_core::Move`) feeds PUCT's priors; value (`[-1,1]`) is what the tree backpropagates; margin (auxiliary, predicts the exact final stone difference) is an additional training signal the tree does **not** consume directly — it only improves the network's gradient during training (same role as `eval_score`/`tablebase_value` in Phase 4: it densifies the signal, it does not change the search). This is deliberately a simple decision for the first round; if measurement shows that mixing `margin` into the backpropagated value helps, it is an additive extension, not a rewrite.
- **D7 — Gumbel at the root, simple PUCT elsewhere.** Option (b), following Danihelka et al. 2022: at the root, with a total simulation budget `N` (16-32 by default) and `m = min(16, jugadas_legales)`, `m` moves are sampled without replacement via the Gumbel-top-*k* trick over `logit_a + gumbel_a`, and `N` is split among them by sequential halving (each phase discards the worse half by `completedQ`, doubling the simulations for each surviving move). `completedQ(a)` uses the child's mean value if it has been visited, or the network's value at `a` if it has never been visited (this avoids wasting a simulation just to "try" every move). The target policy saved in the dataset (D5) is `softmax(logit_a + σ(completedQ(a)))` over **all** legal moves, not just the root's `m` — this is the improved target the paper uses to train the policy head, and it is what makes 16-32 simulations enough. Non-root nodes use simple `Selection::Puct` (no Gumbel, no noise) — it would waste simulation budget re-exploring depth with a technique meant only to decide among a few root alternatives.
- **D8 — New agents in `tk-agents`.** `mcts`/`uct` (baseline, D2, no network) and `az`/`gumbel-az` (D3+D7, network mandatory by path — fails fast at construction if it does not load, same criterion as `tb=`/`nnue=`). Neither is the default agent for any binary (same criterion as `ab-nnue` and the tablebase probe, Phases 3-4).

## Consequences

- `tk-search` gains a module (`mcts`) and no new dependency: it keeps compiling and weighing the same for anything that does not use MCTS (PVS/MTD(f), classic `tk-engine`, existing benches).
- `tk-net` is the only crate in the workspace that links `ort`/ONNX Runtime; a `cargo build` that does not touch `tk-agents:az` or `bins/tk-selfplay` does not pay that build/link cost.
- `tk-agents` now also depends on `tk-net` (previously only on `tk-core`/`tk-search`/`tk-eval`/`tk-tablebase`/`tk-nnue`) — a new dependency, but consistent with `tk-agents` already being the point where agents are assembled from lower-level crate pieces.
- The Python↔Rust contract is fixed at two points, independent of which GPU library is used for training: (1) the self-play dataset (D5, file format) and (2) the weights exported to ONNX that `tk-net::PolicyValueNet::load` expects (input shape = `tk_nnue::encoding::INPUT_LEN`, three named outputs policy/value/margin) — the parallel session deciding the training library in Python only needs to respect these two contracts, with nothing else to coordinate with this ADR.
- Risk of overfitting to endgames (a warning from the brief, from the Oware/Neumann and Gros literature): same mitigator as Phase 4 (using the tablebase as the label instead of the game result where it exists) plus explicit vigilance on the loss by game phase — an explicit pending item from Phase 4 that this phase must actually check before closing (not repeat the postponement).

## Addendum 2026-09-16 — Paso 1: *anytime* budget in `MctsSearcher::search`

Not fixed in D2: the first implementation let `budget.nodes`/`budget.time` only **trim** below `MctsOptions::simulations`, never extend it — with a real time control (`movetime=1000`) the tree stopped after its default `simulations` (e.g. 200) in microseconds, without spending the available time. A `reviewer` flagged it as incompatible with Paso 7's acceptance criterion ("at equal real time"). Fixed: `budget.nodes = Some(n)` is now the real cap (saturated at `u32::MAX`, not trimmed by `simulations`); with only `budget.time = Some(t)` the simulation cap is `u32::MAX` and the clock is the only brake; only `Budget::UNLIMITED` (or a budget MCTS ignores, such as one that is depth-only) uses `opts.simulations` by default. Documented in `MctsOptions::simulations`'s doc comment and in `docs/architecture.md`.

## Addendum 2026-09-16 — Paso 2: `PolicyValueNet::evaluate`/`evaluate_batch` are infallible by contract, they do not degrade silently

D3 fixed the signature of `evaluate`/`evaluate_batch` with no `Result`, but did not say what to do if `ort::Session::run` failed at runtime (it should not, if `load` validated shapes correctly, but it would be possible in the face of a validation bug). The first implementation degraded to a `NetEval` with everything set to zero. A `reviewer` flagged it as the most dangerous kind of silent failure possible for this agent: the tree would keep playing legal and "reasonable" moves with a uniform policy and zero value, indistinguishable at a glance from a network that is simply weak (the same risk `docs/history/fase-5.md` already noted for a poorly implemented Gumbel). Fixed: `evaluate`/`evaluate_batch` keep the `Result`-free signature but `panic!` with the real `NetError` if inference fails — it is a programming error (`load`'s validation should have prevented it), not an expected condition in normal use, and its `# Panics` documents this. `try_evaluate_batch(&self, rs, positions) -> Result<Vec<NetEval>, NetError>` was also added as a recoverable variant for whoever needs it. In passing, `load()` was made stricter: the batch dimension must be dynamic (not a fixed integer) in both the input and the three outputs, and the graph must declare exactly one input — before, an `.onnx` exported with a static batch size passed `load` and only failed (silently, with the bug above) on the first `evaluate_batch` call with more than one position.

## Addendum 2026-09-16 — Paso 4: exact formulas for Gumbel top-*k* + sequential halving

D7 fixed the mechanism in prose (Danihelka et al. 2022) but not the exact formulas needed to implement it unambiguously. This is the concrete specification Paso 4 uses, with two deliberate simplifications relative to the original paper (documented as such, not as a literal transcription):

- **Gumbel logits from `LeafEval.priors`, not a separate raw logit**: the generic tree (`tk-search::mcts`) only knows `LeafEval.priors: Vec<(Move, f32)>` (already restricted to legal moves and normalized by the tree itself, D2), never an unnormalized logit. `logit_a := ln(max(prior_a, ε))` is used (`ε = 1e-9`, a guard against `ln(0)`). This is mathematically equivalent to using the real unnormalized logit for everything Gumbel top-*k* and sequential halving need (ranking and sampling without replacement via `gumbel_a + logit_a`): the two differ only by an additive constant independent of `a` (the softmax normalization's), and that family of algorithms is invariant to a common additive shift. Practical consequence: Gumbel needs no change in `tk-net`/`NetworkEvaluator`, it is purely a mechanism of the generic `tk-search::mcts` over any `LeafEvaluator` (though it only makes real sense with one that gives informative priors, not with `UniformRollout`).
- **`completedQ(a)` for a move with no simulation assigned yet**: `v_root` (the value returned by the root's own `LeafEval` when it is expanded), not a weighted average of the values of already-visited moves (the paper's exact `v_mix`). A deliberate simplification — it avoids a second aggregated state per node without changing the qualitative behavior (favoring moves with more simulations and a better measured `Q`), verified empirically in Paso 4 against Bestemshi's tablebases before being accepted.
  - A move with `n(a) > 0`: `q_hat(a) = -(value_sum(a) / n(a))` (the same negamax convention as the rest of the tree, D2).
  - A move with `n(a) = 0`: `q_hat(a) = v_root`.
- **Monotonic transform**: `σ(q) = (c_visit + max_n) · c_scale · q`, with `max_n` = the maximum visit count among the moves in the currently live candidate set (not all of the root's legal moves). Starting values from the paper, exposed as agent parameters, not hardwired: `c_visit = 50.0`, `c_scale = 1.0` — a starting point to be measured/tuned by SPRT like any other search hyperparameter in the project (ADR 0011 already fixes this same criterion for `window`/`extend`), not a final value.
- **Simulation split per phase**: with `m` initial candidates (`m = min(16, jugadas_legales)`) and a total budget `N` for the root phase, `num_fases = max(1, ⌈log2(m)⌉)`. In phase `p` (0-indexed) with `current_m` live candidates, each receives `max(1, ⌊N / (num_fases · current_m)⌋)` **new** simulations (one simulation = descending by forcing the root's first move to that candidate, then normal `Selection::Puct` with no Gumbel for the rest of the path — the same expansion/backprop engine as the rest of the tree). After each phase, the live candidates are reordered by `gumbel_a + logit_a + σ(completedQ(a))` and the better half survives (`⌈current_m/2⌉`), down to a single one — that is the move played. If the budget `N` runs out before all phases complete, the final cut is made with whatever values exist at that point (best effort), not an error.
- **Policy target for the self-play dataset** (Paso 5, `tk-selfplay` consumes it, Paso 4 only computes and exposes it): `softmax(logit_a + σ(completedQ(a)))` over **all** legal root moves, not just the `m` candidates — moves outside the Gumbel sample are never visited, so their `completedQ` also falls back to `v_root` (the same value for all of them, D7 already anticipated this).
- **Agent parameter name**: the new agent (`az`/`gumbel-az`) uses `net=<ruta.onnx>` for the network, not `nnue=<ruta>` as D8 literally said — `nnue=` already means "`safetensors` weights for `tk_nnue::quant`" in `ab`/`ab-classic`/`ab-nnue` (Phase 4); reusing the same name for an `.onnx` file of a different format and crate (`tk-net`) would be confusing even if it were not ambiguous in code, because each agent parses its own parameters separately.

## Addendum 2026-09-17 — There is no longer any parallel session deciding the GPU library; Paso 6 moves to this line of work

The starting constraint from §Context ("a parallel session of Gonza's is deciding, on its own, which GPU library to use to train the network in Python") no longer applies: no such session exists. The training stack for this phase's policy/value/margin network is the same one Phase 4 already decided and documented for `python/nnue` (ADR 0015, addendum "el entrenamiento no usaba GPU, y el fallo no era el índice de PyPI"): PyTorch, resolved against an explicit CUDA index via `uv` (`[[tool.uv.index]]`/`[tool.uv.sources]` in `python/nnue/pyproject.toml`, CUDA 12.6), the same `uv` pattern as the rest of `python/`.

**New nuance relative to ADR 0015, deliberately adopted only for this phase:** if CUDA is not available, this phase's training warns very visibly and continues on CPU, instead of stopping with an error as ADR 0015 decides (`resolve_device`, `python/nnue/train_nnue.py`) for `python/nnue`. ADR 0015's underlying reason still holds — what is not tolerated is training running on CPU without anyone noticing, as happened with no clear warning in Phase 4's three rounds — but here the adopted criterion is to warn visibly, not to stop. It is a real difference in criteria between phases, not an accidental inconsistency: it is made explicit here so that whoever picks up either training project does not read it as an oversight.

Paso 6 of the plan (`docs/history/fase-5.md`: create the training project in `python/`, train the first network from a `bins/tk-selfplay` dataset, and export it to ONNX) becomes work for this same line of work, not an external delivery being waited on.

**What does not change:** the two Python↔Rust contracts fixed in this ADR — D5 (self-play dataset file format) and D3/D4 (input/output shape of the `.onnx` that `tk-net::PolicyValueNet::load` validates) — stay exactly the same. Nothing already implemented in Pasos 1-5 (generic tree engine, `tk-net`, `LeafEvaluator` adapter, Gumbel top-*k* + sequential halving) is reopened by this change.

## Addendum 2026-09-17 — Paso 4 (corrección): with only a clock, Gumbel's schedule proceeds in rounds of doubled budget

Addendum "Paso 4" fixes the simulation split as a function of an `N` **known in advance**, and addendum "Paso 1" says that a time-only budget is equivalent to a cap of `u32::MAX` simulations. The two rules together are incompatible: a `reviewer` caught it before the commit. With `budget.time = Some(t)` and `budget.nodes = None`, `sims_per_candidate = ⌊u32::MAX / (num_fases · current_m)⌋ ≈ 10⁸`, so **the entire search was consumed within the first phase, on the first candidate**: zero sequential halving, an exact one-hot `policy_target`, and `best_move` degraded to a sample of the policy contrasted against `v_root`. Measured before the fix (kazakh, starting position, `UniformRollout`, `m = 16`): `movetime=1000` spent 131,488 nodes with only **one** of the root's 9 moves visited. This is exactly the failure mode `docs/history/fase-5.md` §Risks anticipates for Gumbel (it plays legally and plausibly, it is not visible at a glance), and it affects precisely the time control used to measure the brief's acceptance criterion in Paso 7 ("at equal real time").

Addendum "Paso 1"'s rule cannot be carried over here as is: `search` (UCT) does not need to know `N` in advance, each simulation is independent of the others; Gumbel's schedule, by contrast, **splits `N` in advance** among candidates and phases.

**Decision:** `N` stops being "the call's total budget" and becomes "the budget for **this round**", with *anytime* rounds of doubled budget.

- `budget.nodes = Some(n)`: `N = n` saturated at `u32::MAX`, **a single round** (no change from what was already specified). If there is also a clock, it still cuts things short.
- `budget.nodes = None` and `budget.time = None` (`Budget::UNLIMITED`, or depth-only, which MCTS ignores): **a single round** with `N = opts.root_simulations` (no change).
- `budget.nodes = None` and `budget.time = Some(t)`: successive rounds. The first with `N₁ = max(opts.root_simulations, m_inicial)`; each **completed** round doubles `N` (`saturating_mul(2)`) while there is clock left.
- **What is sampled only once for the whole call**: the tree (the visits and `value_sum` accumulated from earlier rounds are kept, which is what lets each round estimate better than the last), the Gumbel noise, and the logits — resampling the noise mid-search would change the candidate set, and the noise is *one* sample of the policy for *this* position. What does get reset each round is the candidate set back to the initial top-*m*, just as iterative deepening restarts from depth 1.
- **Incomplete-round discipline**, the same as `tk-search::search`'s iterative deepening: running out of a round's *own* budget is a normal end and discards nothing; a real clock cutoff mid-round **discards that round**, and the result from the last completed one (`best_move`, `policy_target`, `root_value`) is used. Exception: if it is the first round that fails to complete, its best effort is returned, as addendum "Paso 4" already said.
- `report.nodes` accumulates the real work of all rounds, including a discarded one.

Measured after the fix (kazakh, starting position, `Budget::time(40 ms)`, `m = 8`): **4,351 nodes and 8 of the 9 root moves visited**, versus 1 of 9 before. The corresponding regression test is in `crates/tk-search/src/mcts.rs`'s test module and fails with the previous implementation (checked by deliberately forcing the old behavior).

**Accompanying decisions from the same batch**, all flagged by the same review:

- `GumbelReport` gains `visits: Vec<(Move, u32)>` (visit counts for each root child, same convention as `MctsReport::visits`). Without this, the top-*k* sampling and the halving schedule are **unobservable from the outside**: the tests that check the candidate pruning actually happens could not be written, and Paso 5's self-play had nothing to diagnose with.
- The `az` agent **rejects** `m < 2` and `simulations = 0` at construction (`BuildError::BadValue`). They were outside D7's specification (`m = min(16, jugadas_legales)`) and silently produced an agent that searches nothing: `m_inicial = 1`, the phase loop never runs even once, `nodes = 0`, and the move comes from a pure sample of the policy.
- `NetworkEvaluator::evaluate` **clamps** `value` to `[-1, 1]`. `tk-net` documents that it passes the network's value unclamped, and `LeafEval::value` requires `[-1, 1]` (with a `debug_assert` in the tree): `tk-agents`'s adapter is the exact point where the two contracts meet, so an `.onnx` exported without a `tanh` on the value head no longer breaks everything at compile time in *debug*. `tk-net` is not touched.
- With a terminal root (a caller contract violation, already covered by a `debug_assert`), `search_gumbel` degrades the same way `search` does in release, instead of panicking on an out-of-range index.
- `MctsSearcher::for_gumbel(evaluator)` as a new constructor: `search_gumbel` never reads `MctsOptions`, and forcing the caller to build a dummy one was an API wart that also made it impossible to detect via tests if the engine used it by mistake. `MctsSearcher::new` does not change.

**Two clarifications to addendum "Paso 4"** that the original text left ambiguous and that the implementation resolves as follows:

- The final `policy_target`'s `σ` uses `max_n` over **all** of the root's moves, not over the live candidate set. The original phrase ("the maximum visit count among the moves in the currently live candidate set") describes `σ`'s use *within* the schedule; when computing the policy target, the live set already has a single element, so it does not apply. The value chosen is the paper's `max_b N(b)`, and in practice it coincides, because non-candidate moves always have 0 visits.
- **A known property, not a defect**: with `c_visit = 50` and large budgets, the `policy_target` saturates to an **exact** one-hot in `f32` (as soon as `(c_visit + max_n)·Δq` exceeds ≈ 88, the other terms underflow to zero; measured: with `N = 3000`, seven of nine entries come out exactly `0.0`). This is faithful to the formula, and D7 already says `c_visit`/`c_scale` are starting values to be tuned by SPRT — but it matters for Paso 6: a KL divergence against a target with exact zeros does not behave the same as a cross-entropy, and the policy head's loss has to account for it.

## Addendum 2026-09-17 — Paso 5: real dataset format, threads, and why batched inference is postponed

D5 fixes the self-play dataset format in prose ("header + fixed-size records + CRC-32, each record = encoded input + improved policy + result + margin"). This is what ended up implemented in `bins/tk-selfplay`, with two additions relative to D5 documented here because they touch the Python↔Rust contract:

- **A 4-byte `TKSP` magic number at the start**, which `tk_nnue::dataset` (ADR 0015 D1) does not have. The two formats share an extension (`.tkds`) and directory (`experiments/datasets/<ruleset>/`), so the magic number turns "feeding a self-play dataset to the NNUE reader", or the reverse, into a loud error instead of a garbage read.
- **A `ply: u16` field per record** (the ply number of the position within its game, 0 = starting position), which D5 did not foresee. Without it, the **loss-by-game-phase vigilance** `docs/history/fase-5.md` §Risks requires for Paso 6 — the pending item Phase 4 postponed and this phase committed to not repeating — cannot be computed from Python without replaying the games.

Header (29 bytes, little-endian): magic (4) + `version: u32` (1) + `ruleset: u8` + `input_len: u32` + `policy_len: u32` + `record_count: u64` + `checksum: u32` (CRC-32 IEEE 802.3 of the body). Record (990 bytes): `input: [f32; 237]` (`tk_nnue::encoding::encode`, D4) + `policy: [f32; 9]` + `result: i16` + `margin: i16` + `ply: u16`. The policy is indexed by `Move::source()`, the same convention `NetworkEvaluator` uses to read `policy_logits`, and the probabilities of two legal moves that share an origin pit (the `declining` case with `tuzdik_mandatory = false`) are **summed** into the same slot. `result` and `margin` are from the point of view of whoever moves in that position, not from White's. `result ∈ {-1, 0, 1}` (result) and `margin` in stones (final margin) are two separate labels on purpose: D6 asks for three heads and leaves it to the training phase to choose which mix to use as the value target, so the dataset carries both and does not prejudge.

**Threads: the plan said `rayon`, the implementation uses `std::thread::scope`.** The plan asks for "`rayon`, the same thread pattern as the arena", but the arena (`tk-arena::tournament::run_match`) does not use `rayon`: it uses scoped threads, an `AtomicUsize` for work distribution, and writes each result into `slots[i]` by index. That is what has been copied, because it is what actually guarantees the repository's non-negotiable invariant (running with `T` threads and with 1 thread produces exactly the same games): each game's seed comes from its index, and the file's order does not depend on which thread finishes first. Verified in a real run: the `.tkds` files from `--threads 1` and `--threads 4` come out byte-for-byte identical. Good side effect: one less binary dragging in `rayon`.

**Batched inference is postponed, with measurement and an explicit reopening criterion.** The plan asks for it in Paso 5 ("measure the simulation/inference time split first, brief §6, before optimizing anything"), and `--stats` measures exactly that. Real figures (bestemshi, 4 games, a minimal network with random weights `crates/tk-net/tests/fixtures/dummy.onnx`, `--simulations 32`): **94.5% of the time inside the network with 1 thread and 98.2% with 4**, ≈ 6.4 µs per evaluation, ≈ 4,900 positions/s per thread. The decision, with those numbers in front:

- The natural batching axis is **between games**, not within one: a Gumbel search evaluates one leaf at a time and has nothing to group with itself. Exploiting this requires the search to be able to **suspend at the leaves** (virtual loss + pending evaluations), which is a redesign of `tk-search::mcts`, not a local optimization of `bins/tk-selfplay`.
- That 94-98% is measured against a toy network with random weights, where **per-call cost** dominates, not computation. In absolute terms, self-play is not today the bottleneck the brief §6 anticipated: generating the first dataset of this size takes minutes, not hours.
- Redesigning the tree engine against that number would be optimizing against a ghost. **Reopening criterion**: it is remeasured with Paso 6's first real network; if a dataset-generation round stops fitting in a reasonable time, the redesign enters this phase and is not pushed to the next one.

**Pending check, noted for Paso 6:** determinism with respect to thread count is guaranteed on the Rust side, but `PolicyValueNet` is shared by reference and several calls to `Session::run` run concurrently on the same ONNX Runtime session. With the minimal network (tiny GEMMs) the files come out identical; with a real network, the intra-op partitioning of a large matmul is where a thread-split-dependent floating-point reduction could appear. The byte-for-byte comparison of `--threads 1` against `--threads N` has to be repeated with the first trained network and, if it diverges, the intra-op threads need to be fixed to 1 in `tk-net`.

**Python dataset reader**: not delivered in this step. Phase 4 did deliver its own (`python/nnue/dataset.py`) alongside the training project; here the format is specified above and the reader will live in Paso 6's training project, its only consumer.

## Addendum 2026-09-17 — Pasos 6 y 7: what the training campaign changes relative to what was decided here

Closing of Pasos 6 y 7. The full lab notebook, with all fifteen
rounds and their reasoning, is in `experiments/az-training.md`; here go
only the decisions that touch what this ADR fixed, plus the ones that
need to be written down because they condition any later work on this code.

**Deviation from D2: the value head's target stops being the normalized
margin and becomes the game result.** D2 defines `LeafEval::value`'s
semantics as "margin normalized to `[-1, 1]` from the point of view of
whoever moves". From round 3 onward, training uses `--w-result 1.0`, so the
value head learns the `{-1, 0, 1}` result instead of the margin. The reason
is measured: with the margin-derived target, the value head — the only one
the tree consumes — received **0.04%** of the gradient, because its MSE
lived around ≈ 0.0085 while the margin head's lived around ≈ 216; the
change, together with lowering `--w-margin` from 0.1 to 0.01, is worth
**+221.1 Elo** [+124.6, +364.1] in a factorial experiment on the same
dataset.

What changes and what does not:

- **The type contract does not change.** It is still a scalar in `[-1, 1]`
  from the mover's perspective, which is all the tree needs to
  backpropagate. `tk-search::mcts`, `tk-net`, and `NetworkEvaluator` are not
  touched.
- **What changes is what the number means.** `AzAgent`'s conversion to
  `Score` (`root_value × total_stones × Score::PER_STONE`) can no longer be
  read as "stones of advantage". It was checked that the effect is only
  cosmetic: the arena does not use `AgentReport::score` for anything
  decisive — it does not adjudicate with it, does not sort with it, and it
  does not enter its statistics, which have their own pentanomial scoreboard
  — so it affects only the logs and TKP's `info score`, and nothing else.
- **D6 still stands**: the margin head remains an auxiliary signal the tree
  does not read. What has been corrected is its **weight**, not its role.

**Batched inference remains postponed, now with the real-network
measurement addendum "Paso 5" required to reopen the question.** That
addendum fixed the criterion: remeasure with the first real network and,
if a dataset-generation round stopped fitting in a reasonable time, the
redesign would enter this phase. The figures with a trained network: **31.3
µs per leaf evaluation, 77% of the time inside the network, ~5,150
positions/s with 12 threads**, and a full generation run (18,000 games at
64 simulations, ~2.2 M positions, plus training and the arena match) in
**642-741 s**. It fits comfortably, so the reopening criterion is not
triggered and the redesign does not enter. In addition, Paso 7's
equal-nodes diagnostic bounds what is there: `az` wins by +154 to +168 Elo
at equal nodes versus +73 to +142 at equal clock, so the total cost of
inference is worth on the order of 50-80 Elo. It is real Elo, but **it is
no longer a requirement for the phase's criterion**, which is met while
paying that cost.

**The determinism check addendum "Paso 5" left pending is done, and it
comes out fine.** That text warned that `PolicyValueNet` is shared by
reference across threads and that, with a real network, the intra-op
partitioning of a large matmul could introduce a thread-split-dependent
floating-point reduction. The byte-for-byte comparison was repeated with a
trained network (`az-gen11.onnx`, 200 games, 64 simulations): the files for
**1, 4, and 12 threads are identical** (same MD5). Intra-op threads do
**not** need to be fixed to 1 in `tk-net`, and the repository's invariant
holds with a real network too.

**D7's starting values that are still unswept, and why it matters to say
so.** `c_visit = 50`, `c_scale = 1`, `c_puct = 1.5`, and `m = 16` have been
used as is throughout the whole campaign; none has been tuned by SPRT, which
is what D7 and addendum "Paso 4" said would need to happen. This is not an
oversight but a prioritization: the data levers (self-play simulations,
gradient weighting, the generational loop) turned out to be worth hundreds
of Elo and were exhausted first. There is also a **concrete lead on
`c_visit`**: raising self-play simulations from 64 to 128 did not add
anything measurable (60 pairs, +58 =4 −58), and the explanation that fits
is the one addendum "Paso 4" already anticipated — with `c_visit = 50` the
`policy_target` saturates toward one-hot the larger the budget is — so more
simulations improve the *ordering* of moves but stop adding information to
the policy head. It is a hypothesis, not a fact, and it is the first place
to look if anyone returns to that lever.

**Training decisions that were not in this ADR and are now fixed**
(detail and figures in `experiments/az-training.md`):

- **64 self-play simulations** per position. 32 → 64 is worth +373.6 Elo;
  64 → 128, nothing.
- **A 256×256 trunk.** 128×128 was measured twice at 60 pairs and both
  times the interval crossed zero. It matters that the match is at equal
  clock time, so the small network's speed advantage is already priced
  into the result.
- **A 2-generation replay window** in training (+55.5 Elo
  [+7.9, +105.2] against its control). Its limit today is machine memory,
  not the criterion: extending it requires loading from disk in batches.
- **`--epochs 16` with early stopping.** Raising the ceiling changes
  nothing: early stopping already picked the optimum, and the 30-epoch
  `.onnx` came out byte-for-byte identical to the 12-epoch one.

**A known defect in `bins/tk-selfplay`, not fixed this phase.** The
per-game seed is `mix(cfg.seed ^ i)` (`selfplay.rs:203`), and since XOR is
a bijection, two base seeds that differ by less than the number of games
walk through **the same set of games**, just assigned to different indices.
Checked: three self-play runs with seeds 778, 779, and 780 produce files of
exactly the same size, with the same game lengths permuted two at a time.
Practical consequence: a second, independent self-play batch cannot be
obtained with the same network just by changing the seed. This does not
invalidate anything measured — each generation uses a different network,
which is the source of variation that matters — but it does invalidate
"repeat with another seed" as a way to replicate. It was not fixed during
the campaign so as not to break its internal comparability. `tk-arena`
does **not** have this problem: its openings come from a single stream
seeded with `mix(seed)` (`openings.rs:14`), and two seeds give genuinely
different openings.

---

## Addendum 2026-09-18 — Two findings from the training audit, recorded without touching anything

A correctness audit of the whole training pipeline (`python/az`,
`bins/tk-selfplay`, `crates/tk-net`, `crates/tk-nnue`) done while preparing
the repository for publication. No hyperparameter or constant was
changed: the two findings below touch decisions this ADR measured, and the
project's rule is that those move with an SPRT in front of them, not with
reasoning alone. They are written down here so whoever picks this work back
up does not have to find them again.

### 1. `sigma` saturates the policy target to a one-hot at every budget, not just the large ones

D7 fixes `sigma(q) = (c_visit + max_n) · c_scale · q` with `c_visit = 50`
and `c_scale = 1.0`, and the `policy_target` saved to the dataset is
`softmax(logit + sigma(completedQ))` over all legal moves
(`crates/tk-search/src/mcts.rs`, `sigma` and `search_gumbel`).

Addendum "Paso 4" already recorded the one-hot saturation as "a known
property, not a defect", but **it measured it under different conditions**:
with `UniformRollout` and `LeafEval::value = margin / total_stones`, where
`|q| ≈ 0.05-0.2` and the range of `sigma` between siblings stayed in the
units. Addendum "Pasos 6 y 7" later changed the value head's target to the
game's **result** (`--w-result 1.0`), so `|q|` approaches 1 and the
typical difference between siblings becomes `(50 + max_n) · Δq` ≈ 30-120,
above the threshold where `f32` underflows to exact zero. **The interaction
between the two decisions had not been recorded anywhere.**

This is not a conjecture: the repository's own contract fixture, generated
with `--rollout --simulations 8 --m 4` on bestemshi, already stores a
`policy = [2.7e-17, 1.0, 6.2e-10, 2.2e-16, 1.0e-8, 0, 0, 0, 0]`
(`bins/tk-selfplay/src/dataset.rs`, the shared-fixture test). With the
champion network and values close to ±1 the degeneration is bigger, not
smaller.

Consequence for the data product: the policy head is trained against a
**hard argmax**, not against Gumbel's improved policy. The mass split
between near-equivalent moves is lost, which is exactly what `--w-policy`
was meant to distill. Put another way: the campaign that produced
`az-gen7` worked **despite** this, not because of it, and there is
unexplored room here.

**What to do, and in what order.** Do not change `c_scale` by guesswork. D7
already committed to an SPRT sweep of `c_visit`/`c_scale`/`c_puct`/`m` that
is still **undone**; this finding gives it its first concrete, targeted
hypothesis: lower `c_scale` (the original paper applies it on an already
rescaled `Q`) or normalize `q` to the observed range before `sigma`,
measured against the current champion. It is also the "concrete lead on
`c_visit`" `experiments/az-training.md` left open.

### 2. Phase 5 does not have the PyTorch↔Rust numeric anchor Phase 4 does

`python/az/export.py` assigns `output_names = ["policy", "value", "margin"]`
**by position** over the tuple `PolicyValueMarginNet.forward` returns, and
nothing checks afterward that each name carries the tensor it claims to.
Scenario that triggers it: someone reorders that `return` or inserts a new
head in the middle. Then the `.onnx` labels the margin as `"value"`; since
both are `[batch, 1]` `f32` tensors, they **pass** `onnx.checker`,
`python/az`'s contract test, `tk_net::PolicyValueNet::load`'s shape/type
validation, and leaf evaluation — which just does `clamp(-1, 1)`, so a
margin in stones is silently saturated to ±1 and used as the value. The
engine would keep playing legal moves and only lose strength: exactly the
kind of silent failure this ADR meant to avoid in its addendum "Paso 2".

Phase 4 **does** have the equivalent safety net
(`crates/tk-nnue/tests/correspondence.rs`: 300 real cases from PyTorch
checked against Rust inference, with a versioned fixture). Phase 5 does
not: `crates/tk-net`'s tests check finiteness and batch-vs-individual
consistency, not values.

**What to do.** The `correspondence.rs` analog for `tk-net`: a small,
really-exported network plus a file of N inputs with their
`(policy, value, margin)` computed in PyTorch, and a test that compares
`PolicyValueNet::evaluate` against those values within a tight tolerance.
It is bounded work and does not depend on any pending decision.

### What the audit checked and found fine

So it does not need to be looked at again: the policy head's index is the
same (`Move::source()`) in the generator, in training, and in masking
legal moves at inference; the sign and perspective of `result`/`margin` are
consistent across `.tkds`, the mover-canonicalized encoding, the tree's
negamax, and the NNUE probe, with no turn-dependent sign out of place; the
`.tkds` record layout matches byte-for-byte between the Rust writer and the
Python reader, with the shared fixture anchoring `result`/`margin`; the
replay window cuts each file separately before concatenating, so
validation does not fall entirely on the most recent generation; the
`bins/tk-selfplay` seed fix is in place and no other spot has the
defective pattern left; and NNUE quantization has plenty of headroom in
the `i32` accumulator (real measured bound ≈ 7.8·10⁷ against 2.1·10⁹).

## Addendum 2026-09-18 — Closes §1 of the previous addendum: the algebra of normalizing `q`

Addendum 2026-09-18 "Two findings from the training audit, recorded
without touching anything" (§1, above) recorded the policy target's
saturation to a one-hot and pointed, without working it out, to
normalizing `q` as the first targeted hypothesis. This closes that
hypothesis with the complete algebra and its implementation (Phase 7,
commit `d326257`, `crates/tk-search/src/mcts.rs`).

**The central result**: normalizing `q` with the paper's min-max
(Danihelka et al., ICLR 2022; `mctx/_src/qtransforms.py`,
`rescale_values=True`) is **exactly equivalent** to using `sigma` with a
per-position adaptive `c_scale` equal to `c_scale/den`, where
`den = max(max(q) - min(q), [`Q_RANGE_EPSILON`])` is the range of
`completedQ` (together with `v_root`) at that specific position. The proof
is direct from the definition: let
`apply(q) = (q - min) / den` be the rescaling and `sigma(q) = (c_visit + max_n) ·
c_scale · q` be D7/addendum "Paso 4"'s monotonic transform. Then

```
sigma(apply(q)) = (c_visit + max_n) · c_scale · (q - min) / den
                 = (c_visit + max_n) · (c_scale / den) · q  −  (c_visit + max_n) · c_scale · min / den
                 =        sigma with c_scale' = c_scale/den        −         a term constant in q
```

The term `-(c_visit + max_n) · c_scale · min / den` does not depend on `q`
(it depends only on `min`, `den`, `max_n`, which are the same for every
candidate move evaluated with the same `QScale`), so it is a common
additive shift. Two of the three places where `sigma` is used are
invariant to a common additive shift by construction:

- **The softmax in `gumbel_policy_snapshot`** (`policy_target =
  softmax(logit_a + sigma(completedQ(a)))`): adding the same constant to
  all of a softmax's arguments does not change the result (`softmax(x + c) =
  softmax(x)`).
- **The argmax/ranking in `MctsSearcher::run_gumbel_round`** (which
  candidates survive each sequential-halving phase, ordered by
  `gumbel_a + logit_a + sigma(completedQ(a))`): adding the same constant to
  every candidate does not change their relative order.

That is why normalizing is not a qualitative change to the formula: it is,
bit-for-bit aside from floating-point rounding error, a `c_scale` that
instead of being fixed (`1.0`) adapts to `q`'s actual spread at each
position. The implementation (`QScale`, `crates/tk-search/src/mcts.rs`)
encodes this literally: `QScale::IDENTITY` (`min = 0.0, inv_den = 1.0`)
reproduces the behavior from before this phase bit for bit, and the test
`normalisation_is_an_adaptive_c_scale` checks the full equivalence
(normalizing with `c_scale = c` gives the same result, aside from the
already-cancelled shift, as not normalizing with `c_scale = c / den`).

**Numeric consequence with the project's real values.** With 64 self-play
simulations, ~9 legal moves, `max_n ≈ 17`, and `c_visit = 50` (the same
values addendum 2026-09-18 §1 already used), the typical margin between
`sigma` of two siblings goes from **~134 nats unnormalized** (implicit
`den` = 2, `q`'s full `[-1, 1]` range) to **~67 nats when normalizing**
(the real `den`, typically smaller than 2 because `q` does not cover all
of `[-1, 1]` at a given position). The change is enough that **exact zeros
in `f32` stop appearing** (`exp(-x)`'s underflow threshold sits around
`x ≈ 88`, and 67 is below it while 134 exceeds it with margin) — the test
`a_raw_target_underflows_to_exact_zeros_and_a_normalised_one_does_not`
checks it with a concrete case. But **the target is still a one-hot for
practical gradient purposes**: a margin of 67 nats between the best move
and the rest still concentrates the softmax on a single component down to
the last representable digit of a normal `f32`, far from "mass split
between near-equivalent moves". Normalizing fixes the exact symptom
(hard zeros in the saved target) but not the underlying problem (the
target's hardness).

**What actually desaturates** the target, by this same algebra, is
lowering the product `(c_visit + max_n) · c_scale` by a full order of
magnitude, not rescaling `q` to `[0, 1]`. And `--c-scale` is already a CLI
flag (`bins/tk-selfplay/src/main.rs`, `crates/tk-agents/src/spec.rs` for
the `az`/`gumbel-az` agent), available to be measured by SPRT without
touching a single extra line of code — the lowest-cost path to explore
this hypothesis, flagged as such in `docs/history/fase-7.md` §"Out of
scope, and why".

**An uncomfortable corollary, which has to be said without softening it.**
With the values published for board games (`c_visit = 50`, `c_scale =
1.0`) applied on a `q` that is **already normalized** to `[0, 1]` — which
is exactly what DeepMind's reference implementation does —, Gumbel
AlphaZero's target **also** ends up nearly greedy, by the same
order-of-magnitude argument above. This project's real deviation from the
paper is narrower than the previous addendum suggested: it is not that
this project normalizes incorrectly or excessively, it is that by not
normalizing, `c_scale = 1.0` stops being in the units the published values
assume (`q` in `[-1, 1]` instead of `[0, 1]`), and the target's hardness
ended up tied to `q`'s scale without anyone reviewing it — which is
exactly what changed, also without anyone reviewing it, when `--w-result`
went from `0.0` to `1.0` in Round 3 of `experiments/az-training.md`
(ADR 0016 addendum "Pasos 6 y 7"): `|q|` went from living in `[0.05, 0.2]`
(normalized margin) to approaching `±1` (game result), and the product
`(c_visit + max_n) · Δq` crossed the `f32` underflow threshold as a side
effect of a decision about a completely different head of the network.

**A counterintuitive effect, also recorded and tested.** Normalizing
**hardens**, rather than softens, quiet positions — the ones where `den`
(the real range of `q` among the candidates) is small. With `den` small,
`inv_den = 1/den` is large, so the effective `c_scale` (`c_scale/den`)
spikes precisely where the differences in `q` are finest and would deserve
more nuance, not less. The test
`normalisation_raises_the_max_probability_when_the_range_is_small` encodes
this with `den = 0.1 < 1`: normalizing raises the target's maximum
probability instead of lowering it. This is why `normalise_q`'s default
stays `false` even knowing the equivalence: it is not a guaranteed
improvement, it is a change in behavior whose effect flips sign depending
on the position.

**What was implemented, and why the default stays `false`.** `normalise_q`
becomes a boolean field of `GumbelOptions` (Phase 7, commit `d326257`),
opt-in at the two points where `search_gumbel` calls `sigma` — the ranking
computation for each sequential-halving phase
(`MctsSearcher::run_gumbel_round`) and the `policy_target`/`policy_logits`
saved to the dataset (`gumbel_policy_snapshot`) — required to share the
same `QScale` per `search_gumbel` call, so the saved target and the move
actually chosen by the search always come from the same formula (the same
deliberate asymmetry D7 already fixes for `max_n`: all of the root's moves
in one place, only the live candidates in the other — documented so no one
"fixes" it thinking it is an oversight). The default is `false` by the same
rule that governs the whole project: a change in playing strength only
moves behind an SPRT (`CLAUDE.md` "Reglas de trabajo"), and turning it on
without measuring would have made every figure in `experiments/ELO.md`
before this phase irreproducible, with the same command and no warning at
all. The test `normalise_q_false_reproduces_the_pre_fase_7_target` anchors
this guarantee: it compares bit for bit the result with `normalise_q =
false` against the behavior before Phase 7. It remains pending, as it was
before this addendum, to measure `normalise_q = true` (and the `c_scale`
sweep, which is the lower-cost alternative) by SPRT against the current
champion — `docs/history/fase-7.md` §"Out of scope, and why" records why
it does not enter this phase's Block A.

## Addendum 2026-09-18 — Bloque C (sub-step C3): `.tkds` moves up to version 2, eight fields per record

This hangs off D5 and the two 2026-09-17 addenda titled "Paso 5", which
fixed the record at 990 bytes and five fields (`input`, `policy`,
`result`, `margin`, `ply`). Phase 7, Block C, has added diversity to
self-play (`--opening-plies`, `--temperature`, `--temperature-plies`) and
three fields to the record; the documentation published so far (this ADR
and `docs/architecture.md`) still described v1 and contradicted the code.
This addendum does not reopen D5: it records what is there, sourced from
`bins/tk-selfplay/src/dataset.rs` and `python/az/dataset.py` (both sides
duplicate the contract by hand, with no shared crate, the same criterion
as `tk_nnue::dataset`).

**1. Version 2's real layout, field by field.** The header does not change
shape, only value: it is still 29 bytes little-endian (magic `TKSP` (4) +
`version: u32` (4, now `2`) + `ruleset: u8` (1) + `input_len: u32` (4) +
`policy_len: u32` (4) + `record_count: u64` (8) + `checksum: u32` (4)). The
record grows from 990 to **997 bytes**: v1's five fields, in the same
order and with the same size (`input: [f32; 237]`, `policy: [f32; 9]`,
`result: i16`, `margin: i16`, `ply: u16`), followed by three new fields,
in this exact order:

- `game_id: u32` little-endian.
- `root_value: i16` little-endian (quantized; see point 2).
- `flags: u8`.

`RECORD_LEN` in Rust is literally that sum:
`INPUT_LEN * 4 + MAX_PITS_PER_SIDE * 4 + 2 + 2 + 2 + 4 + 2 + 1` = 997
(`bins/tk-selfplay/src/dataset.rs:65`). `FORMAT_VERSION = 2`
(`dataset.rs:48`).

**2. What each new field is for.**

- `game_id`: the index (within the `tk-selfplay` run that wrote the file)
  of the game that record comes from. It exists to split
  training/validation by **whole game**, not by loose position: positions
  from the same game are strongly correlated (they share almost all of the
  board and, above all, the same final result/margin), and splitting them
  across the two sides is information leakage that makes the validation
  loss look better than it is. Phase 7's opening diagnosis points to the
  2-6% train/val gap measured in the previous campaign being underestimated
  precisely because of this. In Python, `train_val_split`/
  `train_val_split_many` (`python/az/dataset.py`) use `game_id` to cut at
  the game boundary closest to the requested `val_fraction` when the file
  is v2 (`has_game_id = True`); with a v1 file they fall back to the
  usual approximate contiguous cut.
- `root_value`: stores `GumbelReport::best_value` — the **search's** value
  for the surviving move (`completedQ(best_move)` in the last completed
  round), not `GumbelReport::root_value` (a different, real field of the
  same report: the raw evaluator opinion at the root, copied once before
  the first simulation and never updated; see both fields' doc comments
  in `crates/tk-search/src/mcts.rs`). **The dataset field's name is
  misleading** — it is called `root_value` but stores `best_value` — and
  `bins/tk-selfplay/src/dataset.rs::Record::root_value`'s own doc comment
  says so explicitly ("despite the name, this is `GumbelReport::best_value`,
  not `GumbelReport::root_value`"): that comment is the source of truth,
  not the field's name. It is written from `selfplay.rs::play_game`
  (`root_value: report.best_value`, `selfplay.rs:519`). Quantized on disk
  as `i16` at scale `ROOT_VALUE_SCALE = 10_000.0`
  (`(v.clamp(-1.0, 1.0) * ROOT_VALUE_SCALE).round() as i16` on write,
  `i16 as f32 / ROOT_VALUE_SCALE` on read), with round-trip error
  `<= 1e-4`. It exists for a future mix of result/search for the value
  target, which D2 and its addendum "Pasos 6 y 7" leave pending; nothing
  reads it yet.
- `flags`: a per-position bitmap, always `0` today. Bit 0
  (`FLAG_PCR_LOW_PLAYOUTS`, `dataset.rs:228`) is **reserved** for
  playout cap randomization (a fraction of moves searched with a much
  smaller simulation budget than the rest, to make self-play cheaper
  without losing the full-strength search a network occasionally needs to
  learn from) — deliberately out of scope for Phase 7
  (`docs/history/fase-7.md`, table "Out of scope, and why"). It is
  reserved now so adopting it later does not cost another format version
  bump.

**3. Version policy, deliberately asymmetric.** The Rust writer and reader
only understand version 2: `FORMAT_VERSION = 2` is the only value
`parse_header` accepts (`DatasetError::UnsupportedVersion` for anything
else), and `bins/tk-selfplay` in production **only writes** — its reader
(`read_dataset`) is `#[cfg(test)]`, unreachable from `main`. The Python
reader (`python/az/dataset.py::read_tksp`/`read_tksp_header`) understands
both 1 and 2 (`SUPPORTED_VERSIONS = (1, 2)`), because it is the only side
that genuinely needs to be able to read old files: datasets generated
before this Block C are not going to be regenerated just because the
format changed. There are two contract files in `python/az/tests/fixtures/`:
`selfplay-fixture.tksp` (v1) and `selfplay-fixture-v2.tksp` (v2), generated
with the same command, the same seed, and the same parameters. The version
1 one is **deliberately frozen** — it is not regenerated — because it is
the only real proof (not synthetic, unlike `test_dataset.py`, which builds
its own v1 files with a test packer) that the Python reader's backward
compatibility still works against an artifact that can no longer be
produced again with the current binary.

**4. The default values did not change by a single bit.** This is the most
important part for whoever touches this later. The test
`test_v2_conserva_bit_a_bit_los_campos_que_ya_existian_en_v1`
(`python/az/tests/test_selfplay_fixture.py`) reads the two fixtures above
and compares, record by record, the five fields that already existed in
version 1 (`inputs`, `policy`, `result`, `margin`, `ply`) with
`np.array_equal` — exact, no tolerance. It is not a unit test against
itself: `selfplay-fixture.tksp` and `selfplay-fixture-v2.tksp` are two real
artifacts, produced by two different versions of the `tk-selfplay` binary,
with the new options at their default values. That the test is green is
the proof that bumping the format and adding diversity to self-play are
two independent changes: the second did not sneak in inside the first.

**5. New `bins/tk-selfplay` options and their three per-game RNG
streams.**

- `--opening-plies` (`u16`, default `0`): number of half-moves played at
  the start of each game uniformly at random among the legal moves, with
  no search, and not recorded in the dataset.
- `--temperature` (`f32`, default `0.0`): the temperature of the softmax
  sampling that decides which move is **played** after the opening; `0.0`
  means argmax (`report.best_move`), the same as before this option
  existed.
- `--temperature-plies` (`u16`, default `0`): the ply ceiling (counting
  the random opening) below which `--temperature` applies; `0` means
  temperature sampling is never applied, regardless of `--temperature`.

`play_game` (`bins/tk-selfplay/src/selfplay.rs`) derives **three**
independent `tk_agents::Rng` streams from the game seed, not three draws
from a single generator:

```
rng             = Rng::new(seed)                    // búsqueda (sin cambios)
opening_rng     = Rng::new(mix(seed))                // apertura aleatoria
temperature_rng = Rng::new(mix(mix(seed)))           // muestreo por temperatura
```

The reason to separate them is that, with the default values
(`opening_plies = 0`, `temperature = 0.0`), the two new streams are
**never consumed** (the opening loop does not iterate, the temperature
branch is never taken) and the sequence of calls to the search stream
stays identical to what it was before this change — which is exactly what
point 4 verifies with the two fixtures. If the three streams shared a
single `Rng`, turning on `--opening-plies`/`--temperature` would shift
which numbers the search sees even in games where those options change no
move, and the bit-for-bit preservation test could not exist. The
derivation uses `mix`/`mix∘mix` (`tk_agents::rng::mix`, SplitMix64), not
XOR with a stream tag, for the same reason the per-game seed is no longer
`mix(cfg.seed ^ i)`: Phase 5's seed-independence bug
(`mix(cfg.seed ^ i)` only permuted the same set of games across indices,
since XOR is a bijection — `experiments/az-training.md` §"Finding —
`--seed` in `tk-selfplay` does not generate independent data, it only
shuffles it", already cited in addendum "Paso 5").
Applying XOR against a stream tag to separate `rng`/`opening_rng`/
`temperature_rng` would be the same bug with a different name: it would
permute which stream sees which state without giving them genuinely
independent trajectories.

**6. Temperature sampling starts from `GumbelReport::policy_logits`, not
from `policy_target`.** `sample_by_temperature`
(`bins/tk-selfplay/src/selfplay.rs`) computes `softmax(logit / temperature)`
over `report.policy_logits`. The reason is in `GumbelReport::policy_logits`'s
own doc comment (`crates/tk-search/src/mcts.rs`): `policy_target` can
saturate to an exact one-hot in `f32` with this project's default Gumbel
parameters, and once an entry has rounded to `0.0` no temperature gives it
mass back (`target.powf(1.0 / tau)` of a `0.0` is still `0.0`).
`policy_target`/`policy_logits` are consistent with each other (same
order, one is the pre-normalization softmax of the other), but only
`policy_logits` retains enough information to redo the softmax at another
temperature. The move **recorded** as the training target
(`Record::policy`, via `policy_from_target(&report.policy_target)`) does
not change with temperature; only which move is **played** changes.

A nuance measured this phase, which corrects the scope of the opening
diagnosis Phase 7 started with: over a real dataset of 2,165,446 positions
generated with the champion network, the exact one-hot target appears in
**2.38%** of positions, and in **none** of the opening or middlegame
positions. The saturation is real, but it is an endgame phenomenon, not the
general policy-target degeneration the opening diagnosis assumed.

## Addendum 2026-09-18 — Phase 7 closing: `normalise_q` measured, `c_scale` falsified in both directions, and `search_gumbel_watched`

This closes the two questions the previous addendum explicitly left
pending ("it remains pending ... to measure `normalise_q = true` ... by
SPRT") and adds a code hook that did not exist when it was written: the
observable, cancellable search the interface uses. Full figures and
commands are in `experiments/log/2026-09-18-phase7-blockB-offline-diagnosis-retraining.md`
("Phase 7 — Block B") and `experiments/log/2026-09-18-phase7-blockD-generational-loop-gate.md`
("Phase 7 — Block D"); the plan's verdict is in `docs/history/fase-7.md`
§Closing.

**1. `normalise_q`: it passes the screening, it does not pass the
decision.** Under the two-stage P7-SPRT protocol (ADR 0019 D1): stage 1
(`nodes=1000`, SPRT `[0, 20]`) gives **H1, +18.0 Elo [+3.6, +32.4]**, 464
of 600 pairs (`experiments/log/2026-09-18-phase7-blockB-offline-diagnosis-retraining.md`
§"Phase 7 — Block B", B2); stage 2
(`movetime=100`, fixed N, 600 pairs, no `--sprt`) gives **−2.32 Elo, 95%
CI [−13.76, +9.12]** (`experiments/log/2026-09-18-phase7-blockE-three-publishable-measurements.md`
§"Phase 7 — Block E", E3), with
zero inside the interval. `normalise_q` **stays at `false`**, the same
decision already in force by default — but now it is a measured decision,
not a wait. A nuance that has to be left unresolved: the two stages differ
in **two** things at once, the stopping method (SPRT versus fixed N) and
the time control (`nodes=1000` versus `movetime=100`), so the cheap
screening SPRT's optional-stopping bias (D3 of ADR 0019) is the most
likely explanation for the flip — `normalise_q` is an arithmetic rescale
over already-computed values, it should not cost measurable time per node
— but it is not proven with what was measured here; separating the two
causes would require another run this phase did not launch (for example,
repeating B2 at `movetime=100`, or E3 at `nodes=1000`).

**2. `c_scale`, the only one of D7's four constants with a targeted
hypothesis (the previous addendum, §"An uncomfortable corollary"), ends up
falsified in both directions.** `c_scale = 0.5` gives H0 (−4.1 Elo
[−23.1, +14.9], 254 of 600 pairs) and `c_scale = 2.0` also gives H0
(−14.7 Elo [−39.7, +10.2], 166 of 600 pairs) — neither halving nor
doubling the default value (`1.0`) changes the strength in a way the
screening detects (`experiments/log/2026-09-18-phase7-blockB-offline-diagnosis-retraining.md`
§"Phase 7 — Block B", B1a/B1b).
The explanation is not that the instrument lacks power (the same screening
does detect Block A's synthetic simulation control, +37.5 Elo, and
`normalise_q`'s own +18.0 Elo above): it is that the premise that
motivated measuring `c_scale` — that the policy target saturates to a
one-hot in general — is narrower than this ADR led one to believe. Block
B's offline diagnosis (`python/az/diagnose.py` over 2,165,446 real
positions) measures **2.38%** exact one-hot over the whole dataset and
**0.00%** in the opening and middlegame
(`experiments/log/2026-09-18-phase7-blockB-offline-diagnosis-retraining.md`
§"Phase 7 — Block B", B0): if there is no mass already concentrated on a single point
in the vast majority of positions, there is nothing for `c_scale`'s
scaling to spread out or compress, and the result stops being surprising.
D7's other three candidates (`c_visit`, `c_puct`, `m`) still have no
targeted hypothesis and remain unmeasured.

**3. `MctsSearcher::search_gumbel_watched` (Phase 7, `crates/tk-search/src/mcts.rs`).**
The same computation as `search_gumbel`, with two additive additions: an
`&AtomicBool` cancellation flag, checked at the same cadence as
`Budget::time` (every `CHECK_EVERY` simulations, plus once between
*anytime* rounds), and an `on_progress: &mut dyn FnMut(&GumbelProgress)`
called once per completed round. **Cancellation is not a heuristic**: it
does not change which move is chosen if the search is left to finish — it
cuts the in-progress round exactly the way a `Budget::time` expiration
already does (the candidate on hand at that point, or the last *complete*
round if there was one), it just lets the caller stop waiting sooner. The
callback is purely observational (no `&mut self` access, the values it
receives were already computed for the search's own bookkeeping, not
derived separately): calling this function instead of `search_gumbel`
changes what is reported and when it can be stopped, never what is
searched or what is returned if left to finish. Its only caller:
`tk_agents::az::AzAgent::choose_with_insight`, which in turn feeds the TKP
protocol's `policy` field (ADR 0013, Phase-7-closing addendum) — the piece
of data that turns `bins/tk-play`'s board into an experimentation tool,
not just a playing one. `search_gumbel` (the non-*watched* version)
remains what `bins/tk-selfplay` and the arena use, without the extra cost
of checking `cancel`.

## Addendum (2026-09-20) — batched inference in `search_gumbel`: the batch axis is the candidate axis

D3 fixed `PolicyValueNet` with an `evaluate_batch` that nothing called:
every simulation paid a batch-of-one `Session::run`. This addendum records
how batching was introduced without changing what the search does. Design
and closing criteria: `docs/plans/search-speed.md`. Measurements:
`benches/RESULTS.md`.

**The observation the whole change rests on.** Within one sequential-halving
step, a simulation is pinned to a root candidate through
`forced_root_child`, which overrides selection at the root. So two
simulations pinned to *different* candidates share only the root node, and
they never read its statistics on the way down — `best_child`, the only
function that reads `visits`/`value_sum`, is skipped at step 0. Below the
root their subtrees are disjoint, and they stay disjoint because this tree
has no transposition detection at all: `finish_expand` always pushes a new
node, so a position reached by two paths is two nodes with one parent each.

Therefore **collecting one descent per live candidate, evaluating them as a
single batch, and resolving them afterwards visits exactly the same leaves
in the same order** as the sequential loop. No virtual loss is needed, and
none was added. The invariant that makes this true — a batch never carries
the same candidate twice — is guarded by a `debug_assert`; if it were
violated the failure would not be benign, since two descents would reach the
same unexpanded leaf and `finish_expand` would duplicate its children.

In `kazakh` a default round's batch sizes are `[9, 5, 3, 3, 2, 2, 2, 2]`:
28 simulations in 8 network calls instead of 28. `m = 16` never binds,
because `m_initial = min(opts.m, num_legal)` and the board has 9 pits.

**The one behavioural change, and its exact scope.** Batching on the
candidate axis forces the loop from *candidate-major* (all repetitions of
one candidate, then the next) to *repetition-major* (one repetition of each
candidate, then the next round of repetitions). When
`sims_per_candidate > 1`, that reorders the global sequence of simulations.

- For a **deterministic** evaluator — `NetworkEvaluator`, the production
  one, which holds no random state — nothing changes. Each candidate's
  subtree is touched only by that candidate's own simulations and its
  descents read nothing outside it, so the subtree is identical in both
  orders. `search_gumbel_reordering_does_not_change_a_deterministic_evaluators_output`
  asserts this against a hand-written candidate-major reference. Two things
  do differ and neither is observable: arena indices (the tree is
  isomorphic, not identical as an array) and the accumulation order of
  `nodes[0].value_sum`, which nothing reads on the Gumbel path.
- For `UniformRollout`, which has one shared stateful RNG, the reordering
  changes which random numbers each rollout consumes.
  `normalise_q_false_reproduces_the_pre_fase_7_target` pinned exact `f32`
  bits from such a search and was **re-pinned** on this date. `best_move`
  did not change; `best_value` did, and so did `policy_target` — visits
  `[0,0,24,0,0,8,8,0,24]` became `[0,0,8,0,0,8,24,0,24]`, a different
  candidate surviving as runner-up, not float drift. Re-seeding
  `UniformRollout` per leaf from the position's Zobrist key would have kept
  the test green, and was rejected: `UniformRollout` is the `uct` agent's
  evaluator and `uct` has its own rungs on the Elo ladder, so changing how
  it samples changes how a measured agent plays. Not worth it for a test.

**Two contracts kept deliberately.** `Budget::nodes` stays a hard cap: the
batch is clipped to `round_n - round_simulated`, which cannot introduce a
repeated candidate, and a small-budget test fixes it (the previous test used
`nodes(50)` and passed by luck, not coverage). The wall-clock and `cancel`
check moves to batch granularity; the overshoot grows by at most
`current_m - 1` simulations, at most 8 in `kazakh`, and for `az` that is
one network call, not eight.

**What batching is not.** It is not bit-exact against the unbatched path:
ONNX Runtime may pick a different kernel for batch-N than for batch-1, so a
move decided by a last-ulp tie can flip. `az` stays deterministic — batch
composition is deterministic — but "same moves as before" is a claim about
the reordering, not about the arithmetic.

**Where it applies.** `MctsSearcher::search` (plain UCT/PUCT) keeps its
one-leaf-at-a-time path untouched. `LeafEvaluator::evaluate_batch` has a
default implementation that iterates, so every existing evaluator kept
working — which is also how the change nearly missed its own target:
`tk-selfplay`'s `TimedEvaluator` wraps the network evaluator on every game
and fell through to that default, silently keeping self-play unbatched,
where this ADR measured 94-98% of the time. It now forwards to the inner
evaluator's batch method, and `tk-selfplay --stats` reports the
inference/search split.

## Addendum (2026-09-20) — the last round is sized to the clock left, instead of doubling into a cut

The "Paso 4 (corrección)" addendum fixed two rules together: rounds double
(`saturating_mul(2)`) while there is clock left, and a round the clock cuts
mid-way is **discarded**, with the last completed round's result used
instead. The discard rule was reasoned: a half-finished round hands some
candidates more simulations than others, and a lopsided partial round can
flip the winner unfairly.

**The discard rule stands, untouched. The doubling rule does not.** What
this addendum changes is that a round is no longer started knowing it
cannot finish.

**What it cost.** Measured 2026-09-20 over 19 budgets spaced by √2
(`benches/RESULTS.md`, harness
`crates/tk-arena/examples/gumbel_round_waste.rs`): **28.2% of every move's
budget, on average, went into a round that was then thrown away**, ranging
from 1.3% to 49.7%. The waste is a sawtooth with a period of exactly one
octave — because each round costs as much as every round before it
combined, so where a budget falls on that staircase decides everything —
and the measured average lands on the `1 − 1/(2 ln 2) = 27.87%` that theory
predicts for a log-uniform budget. The 50% maximum is structural. (A grid
spaced by octaves would have sampled one phase of that sawtooth and
reported 20.4%; the measurement brief asked for exactly that grid and was
wrong.)

**The rule now.** Before starting a round, estimate whether the doubled
size fits in the clock that is left, using a rate **measured inside this
same search** — simulations and elapsed time of the rounds already
completed — because the simulation rate spans three orders of magnitude
between the opening and a frozen endgame tree, so no constant would do.
If the doubled size fits, double exactly as before. If it does not, size
the round to `remaining × rate × 0.8` so that it **completes**, and keep
it. Below a floor of `num_fases × m_initial`, start nothing and return the
last completed round.

**Why this is the discard rule's own logic, not an exception to it.** The
addendum discards a cut round because its halving is unbalanced. Sizing the
round removes the cut, so the halving is balanced and there is nothing to
discard. And that is provable rather than hoped for: with
`round_n ≥ num_fases × m_initial` every phase gets
`⌊round_n / (num_fases × m_j)⌋ ≥ 1` and the total spend is
`Σ ⌊round_n/(num_fases·m_j)⌋·m_j ≤ round_n`, so a sized round **never**
trips `round_budget_hit` and therefore never ends in the `keep = 1`
best-effort collapse. It completes the whole ladder with an equal share per
live candidate. That is exactly the property the discard rule protects.
Below the floor the guarantee fails, which is what the floor is for.

**The failure mode is a tie, never a loss.** If the rate is overestimated
the sized round gets cut and discarded — precisely the old behaviour, and
the clock overrun stays bounded by one batch, as before. If it is
underestimated, some clock goes unused, which is still less waste than the
28% it replaces.

**What it changes that the previous rules did not.** At equal clock, the
move returned can differ: a final round that is not a power of two splits
the sequential halving differently. That is the intended effect — more
search reaches the answer — and it makes this the first of the day's three
speed changes that is *not* neutral. Batched inference and the ONNX thread
configuration both left the search bit-identical; this one does not, and it
has to be measured as a strength change rather than as a speedup.

Measured after the change: waste falls to essentially zero at every budget
and in both rate regimes.

**An accidental confirmation worth recording.** The test that guards the
discard rule itself —
`search_gumbel_discards_a_clock_cut_rounds_simulations_from_policy_target_and_visits`,
written for the "Paso 4 (corrección)" addendum — became intermittent after
this change, failing 10-25% of runs with *"none of the 40 seeds showed a
discarded round"*. Its scenario had been chosen because blind doubling
produced a cut reliably; sizing made cuts rare, so the test could no longer
find one. That is the change working, observed from an angle nobody aimed
at.

The test was rewritten as a white-box one that hands the session a
deliberately **optimistic** carried rate, so the sized round is launched,
does not fit, and is cut — deterministically. It now also pins the benign
failure mode this addendum claims ("if the rate is overestimated the sized
round gets cut and discarded"), which until then was only an assertion in a
comment. A path that is now rarely taken is exactly the one that rots
unnoticed, so it gets a deterministic test rather than a relaxed one.

## Addendum (2026-09-20) — D1: `mcts.rs` became a module directory; D5: the self-play dataset format left this crate's binary

**D1.** `crates/tk-search/src/mcts.rs` had grown to 5,194 lines. Split
into `crates/tk-search/src/mcts/{mod, node, evaluator, options,
searcher, gumbel, session, tests, gumbel_tests}.rs`
(`docs/adr/0022-repository-layout.md` D7: a module past ~1,500 lines
becomes a directory), with no change to the public API — the same
twelve `pub` items re-export from `mod.rs`, and everything D1's design
described (the arena tree, `LeafEvaluator`, `UniformRollout`, the
`Uct`/`Puct` selection formulas) is unaffected, just relocated within
the crate.

**D5.** The self-play dataset format (`.tkds`, the `TKSP`-tagged 997-byte
v2 record this ADR's D5 specifies) moved out of
`bins/tk-selfplay/src/dataset.rs` into `crates/tk-formats::selfplay_dataset`,
bytes and version unchanged. D5's original criterion for keeping the
format inside the binary that writes it was "only Python consumes it,
and only one Python project at that" — by Phase 7 that was no longer
true: `python/az` and `python/nnue` had each grown their own copy of
the reader (header parsing, CRC-32 check, record layout), the same
duplication ADR 0015's dataset format had against `tk-tablebase::format`
and `tk-nnue`'s own. `tk-formats` (`docs/adr/0022-repository-layout.md`
D4) now holds both dataset formats verbatim, and `python/tkformats`
holds the one Python reader each format needs. `bins/tk-selfplay` keeps
writing the format, just no longer defining it.

## Addendum (2026-09-20, later) — D5: the self-play dataset gets its own `.tksp` extension

Gonza's decision, closing `docs/adr/0022-repository-layout.md` D4's
deferred question (`docs/roadmap.md` §7): the self-play dataset format
this ADR's D5 specifies moves from the shared `.tkds` extension to its
own `.tksp` extension. Bytes are unchanged: same 29-byte header, same
997-byte v2 record, same 4-byte `TKSP` magic this ADR already writes
at the start of the file (2026-09-17 addendum) — only the file suffix
changes, from `selfplay-az-*.tkds` to `selfplay-az-*.tksp`. NNUE
datasets (ADR 0015 D1, now `tk-formats::nnue_dataset`) keep `.tkds`;
the two formats were never the same format, only the same extension,
and the `TKSP` magic already existed precisely so a reader fed the
wrong one would fail loudly instead of misreading it. Readers keep
accepting any path — they check the magic, not the extension — so this
is a rename, not a new compatibility mode (ADR 0021 D7's disk-format
exception; renaming existing files on disk, if any exist outside a
regenerable dataset, is implementation, not part of this decision).

## Addendum 2026-09-24 — MCTS-Solver: a proven win decides the move

**Problem.** A player testing the champion reported that `az` sometimes
does not take a win it has: it avoids reaching 82 and plays on. D2 and
the "Pasos 6 y 7" addendum left `outcome_value` (the value of a real
terminal reached inside the tree) as the normalised stone margin, while
the value head moved to the game result. So a win found in the tree was
worth `margin / 162`, often less than what the network said about lines
that decide nothing yet, and neither `search`'s most-visited rule nor
D7's halving had any notion of "this move ends the game". Measured in
self-play at `nodes=1000`: 679 half-moves in 200 games where the side to
move had an immediate win and played something else.

**Decision (Gonza, 2026-09-24): win first, then the shortest path, the
margin ignored**, the way a chess engine ranks mates. Implemented as
MCTS-Solver (Winands, Björnsson & Saito, *Monte-Carlo Tree Search
Solver*, 2008), in `crates/tk-search/src/mcts/`, so it applies to `az`
and `uct` alike:

- `Node::proof: Option<Proof>`, `Proof::{Win, Draw, Loss} { distance }`
  from the node's own mover's view, `distance` = plies to the proven
  terminal. Set at `Node::new` for a real terminal, from
  `Outcome::winner` (never the margin).
- `combine_children_proof`, negamax over proofs: one child lost for its
  mover makes the node a win at `1 + ` the smallest such distance;
  otherwise the node is open while any child is; with every child
  proven, a draw at `1 + ` the smallest draw distance if any child
  draws, else a loss at `1 + ` the longest defence. Run when a node is
  expanded (children are created eagerly, so a move that ends the game
  is proven with no simulation at all) and up the backpropagation path
  while each ancestor's proof keeps changing.
- `fastest_proven_win` overrides the move choice whenever a root child is
  proven lost for its mover: `search`'s most-visited `best_move` (and its
  PV), and `search_gumbel`'s halving survivor, in `run_gumbel_round` and
  again after the anytime round loop. The second point matters under a
  clock: "Paso 4 (corrección)" discards a round the clock cuts short, and
  a proof found in that round is exact, so it is kept; only `best_value`
  follows it, `policy_target`/`policy_logits`/`visits` stay from the last
  completed round, so the skew that addendum guards against does not
  reach the dataset. A proven win reports `best_value = 1.0`.

**What does not change.** `best_child` (PUCT/UCT selection), D7's
ranking and `sigma`, `outcome_value`, the network and its training
target, the tablebase format, alpha-beta. With nothing proven the search
is bit-for-bit what it was. Tablebase leaves are not proofs: the layers
store a margin, not a distance, and `net_eval` passes only its sign.
No time-discount factor in the tree or in training (Gonza's call; the
discounted value target and tablebase distance are listed in
`docs/roadmap.md` §7 as open).

**Evidence** (`experiments/log/2026-09-24-mcts-solver-proven-wins.md`,
not an ADR 0019 decision measurement): self-play before/after at
`nodes=1000`, 200 games: missed immediate wins 679 → 0, mean length
151.8 → 122.0 plies, draws 15 → 10, ten results changed and all ten in
favour of the side that took the proven win. New against old at
`nodes=2000`, 300 games: Elo +4.6 [−0.9, +10.2], pentanomial
`[0, 0, 147, 2, 1]`, no pair worse, time per half-move unchanged. Tests
in `crates/tk-search/src/mcts/tests.rs` include a regression that picks
the losing line with the override disabled and a cross-check of tree
proofs, outcome and distance, against a depth-limited negamax on random
`kazakh` endgames covering wins, draws and losses.

## Addendum 2026-09-26 — D3: the network runs in Rust, from a `.safetensors` state dict

Roadmap 2.1. The ONNX contract of D3 (graph with input `"input"` and
outputs `"policy"`/`"value"`/`"margin"`, run by ONNX Runtime) is replaced
by a state dict: `trunk.{2k}.weight/.bias`, `policy_head.*`, `value_head.*`,
`margin_head.*`, f32, PyTorch names and layouts, written by
`python/az/export.py` and read by `tk_net::PolicyValueNet::load`, which
validates every tensor and the chained widths. The forward pass is safe
Rust (`crates/tk-net/src/mlp.rs`); `evaluate_batch` is bit-identical to
`evaluate`, and PyTorch equivalence is a test (max error ~1e-7 against a
1e-5 tolerance, 256 real positions). `ort`, `SessionThreads` and every
`.onnx` network are deleted in the same change (ADR 0021 D7); the tracked
nets were converted from their ONNX initializers, whose names already
matched.

Measured with the same network at equal time: +22.0 [+5.7, +38.4] at
`movetime=100` and +52.5 [+27.4, +78.2] at `movetime=1000` over ONNX
Runtime. A search's batches average ~3.5 leaves (`m ≤ 9` in kazakh), where
ORT paid a fixed ~12 µs per call; the kernel shape that won, and the two
that lost, are in `benches/RESULTS.md` (2026-09-25/26). Output bits differ
from ORT's (FMA, summation order): self-play at fixed nodes reproduces
ORT's games, results and margins, with policy targets within 3e-5.

## Addendum 2026-09-26 — the value target mixes in the search value

Roadmap 3.1. The value head was trained on the game result alone
(`w_result = 1.0`); `.tksp` v2 already stored the search's root value
(`root_value`, `completedQ(best_move)` from the mover's point of view, a
proven win reporting 1.0) and nothing read it. `train_az.py --value-mix λ`
trains on `(1 − λ)·z + λ·q`. Over the same regenerated window and seed:
λ = 0 −7 (control, screening H0), λ = 0.5 +18.3 and λ = 0.75 +26.1
[+12.1, +40.2] over `az-p7-gen6` at `movetime=100`, 600 pairs. λ = 0.75
is adopted for the next generations and `v31-mix075` is the champion. A
`.tksp` v1 file (no `root_value`) is rejected when λ > 0.

## Addendum 2026-09-26 — the node is 72 bytes and the tree has a hard memory cap

Roadmap 4.2. `Node` went from 232 to 72 bytes: children are contiguous,
so a node stores `first_child: u32` and `num_children: u8` instead of an
inline list; `parent` is a `u32` with a `NO_PARENT` sentinel; a terminal
keeps only its `i16` stone margin (the winner is read from the `Outcome`
before it is dropped, so proofs and the "margin never ranks wins" rule are
unchanged). Below the cap every report is byte-identical to before.

`NODE_CAPACITY_CAP` is now a hard cap: 1 GiB of nodes per search
(~14.9M nodes, reached after ~14 s of search today), never exceeded by
the arena's reservation either. Past it a newly reached non-terminal leaf
is not expanded: its first visit is evaluated and backed up, later visits
back up its stored mean without calling the network, and it is never
proven. The root always expands. The root statistics keep improving, so a
long search degrades gracefully instead of failing an allocation, which is
what ended roadmap 1.1's 6.4 s cell at `--threads 12` (3.7 GB per search
with the old node). Cost recorded as a worst case: any time budget of
≥ ~8.3 s, and `go infinite`, reserves the full 1 GiB up front.

## Addendum 2026-09-27 — tree reuse between moves, always on for `az`/`tk-engine`

Roadmap 4.1. `az` (and `bins/tk-engine`'s `NetFile` path) always keeps the
tree its most recent search left behind and tries to resume onto it for
the *next* move, instead of always expanding a fresh arena from scratch:
measured a real win (+15.9 [+6.1, +25.8] Elo at fixed `nodes=8600`, 600
pairs; +8.3 at `movetime=100`, 400 pairs; +5.2 at `movetime=1600`, 100
pairs, all under a clock, machine alone), so per ADR 0021 D7 this is the
only behaviour — there is no `reuse=` parameter to turn it off. Not
`bins/tk-selfplay`: self-play keeps a fresh search per move on purpose,
a separate decision.

**Matching.** The new position is looked for as an exact match of a
depth-1 or depth-2 descendant of the kept tree's own root
(`reuse::find_reuse_root`): depth 1 covers the opponent's own reply to the
move this agent just played; depth 2 covers this agent's own next move
already having been searched once via `continue_thinking`/a previous
call. No match (a different opening line, the first move of a game, a
network/ruleset change) discards the held tree and searches fresh, same
as before this addendum existed.

**What carries over, what does not.** Only visit statistics
(`visits`/`value_sum`/`prior`/`proof`/`terminal`) of the matched subtree's
nodes carry over ([`GumbelReport::carried_visits`] reports how much). The
new root is re-evaluated (`MctsSearcher::reevaluate_root`) purely because
`Node` does not store `v_root`, not because its priors were ever wrong for
the position it stands for — it was expanded from that very position by
the earlier search, under the same evaluator. Gumbel noise, the initial
candidate set and the anytime-round halving schedule are always freshly
drawn/computed for the new call, exactly as they would be for a fresh
search: only the tree's own statistics and any MCTS-Solver proof carry
over. The caller must pass a tree built by the same evaluator the new
call runs with; `search_gumbel_resumable` checks the ruleset, not the
evaluator, so mixing networks between calls would silently carry over
statistics gathered under a different policy/value function.

**Budget accounting.** `Budget::nodes(N)` counts only the new call's own
simulations, not whatever was carried over — the same convention
`GumbelReport::nodes` already used before this addendum. Under a clock,
the time spent compacting the previous tree into the new root
(`GumbelSession::into_reuse_arena`) is real wall-clock work and comes out
of the move's own budget, same as any other pre-search bookkeeping.

**Memory.** An `AzAgent` holds its most recently searched tree (up to the
1 GiB `NODE_CAPACITY_CAP`, ADR 0016's 2026-09-26 addendum) for as long as
it is not asked to search again, including while the opponent is
thinking: an arena game between two `az` agents therefore holds up to two
such trees concurrently, and `--threads T` up to `2T` — the same RAM
budgeting `docs/roadmap.md` §4.2 already accounts for per search, now
multiplied by however many idle agents are holding one.

**Reproducibility.** `--threads T` still reproduces `--threads 1`
byte-for-byte for `az` (`crates/tk-arena/src/tournament.rs`'s own test):
reuse only changes what one searcher carries over between its own moves,
never how threads share state, which they still do not.

**Engine/session integration.** `bins/tk-engine`'s ordinary `go` (not just
`go continue`) resumes onto the kept tree exactly the way `AzAgent` itself
does, since `TkEngine::search` calls `AzAgent::choose_with_insight` either
way when `go continue` does not itself apply (a different position, or the
first `go` of the session); `go continue`'s own semantics (an *intra*-move
continuation of the exact same position via `AzAgent::continue_thinking`)
are unchanged. `newgame` clears the held tree, same as `AzAgent::new_game`.
`apps/tk-play`'s session drives `AzAgent` the same way and needed no
separate change.

Evidence: `experiments/results/2026-09-27-reuse-vs-fresh-n8600.json`,
`experiments/results/2026-09-27-reuse-vs-fresh-mt100.json`,
`experiments/results/2026-09-27-reuse-vs-fresh-mt1600.json`.

## Addendum 2026-09-27 — D3: optional residual blocks after the trunk

Roadmap 3.6. The `.safetensors` state dict of D3's 2026-09-26 addendum may
additionally carry `res.{i}.fc1.{weight,bias}` and `res.{i}.fc2.{weight,bias}`
for `i = 0..N-1`, contiguous from `0` (`python/az/model.py`'s
`ResidualBlock`, `N = res_blocks`). Each block computes
`h ← relu(h + fc2(relu(fc1(h))))`, inserted after the trunk's last `ReLU`
and before the three heads; both `fc1` and `fc2` operate on the width of the
last trunk layer (no width change). `fc2`'s weight and bias are
zero-initialised in training, so a freshly appended block starts as the
identity map (`relu(h + 0) == h` for `h ≥ 0`, guaranteed by the trunk's own
final `ReLU`) — this is what lets `train_az.py --init <checkpoint>
--res-blocks N` grow `N` fresh blocks onto a warm-started net (`N` greater
than the checkpoint's own block count) and start training from a net that
computes exactly the checkpoint's own outputs at step 0, loaded with
`load_state_dict(strict=False)` after asserting the only missing keys are
the new blocks' four tensors each. `res_blocks = 0` (the default, every
network trained before this addendum) registers no `res.*` tensor and is
byte-for-byte what D3 already specified.

The Rust forward pass (`crates/tk-net/src/mlp.rs`, `ResBlock::forward`)
evaluates `fc1` through the same sparse `TrunkLayer` path as any other
trunk layer, `fc2` through a dense variant (`accumulate_dense`) since its
output feeds a residual sum rather than the next layer's sparse active
list, then applies the residual add and `ReLU` in place before gathering
the block's own active entries for whatever comes next (the next block, or
a head). `evaluate_batch` stays bit-identical to `evaluate` with residual
blocks present, proven by the same numerical-equivalence fixture approach
as the trunk-only case: `equiv_res_net.safetensors`/
`equiv_res_cases.safetensors` (`crates/tk-net/tests/fixtures/`), a
`PolicyValueMarginNet(hidden=(256, 256), res_blocks=2)` — the champion's own
trunk width — with non-zero `fc2` weights (so the fixture exercises the
residual sum, not the identity map a fresh block starts as), checked
against the Rust forward pass within the same tolerance as the trunk-only
fixture.

## Addendum 2026-10-05 — D3/D4/D5: the `az` network gets its own 407-wide input (roadmap 3.8)

**Decision.** The `az` network no longer has to read the NNUE encoding
(`tk_nnue::encoding::encode`, 237 values). It gets its own encoding,
`tk_nnue::az_encoding::encode_az`, 407 values, laid out exactly in
`docs/az-encoding.md`. Both encodings are from the side to move.

- **Base block (200).** For each of the 18 canonical pits: the count
  divided by `initial_stones`, an exact one-hot bucket for 0-6 with a
  7-or-more bucket, and parity. Then the two tuzdik one-hots, 9 slots each
  (a tuzdik can only stand in the other side's row). Then each side's
  distance to victory, `clamp((W − kazan) / W, 0, 1)` with
  `W = total / 2 + 1`.
- **Move blocks (9 × 23).** One block per move of the side to move: the
  landing pit one-hot, captures, both kazan deltas over `initial_stones`,
  creates-a-tuzdik, and ends-the-game.
- **Not carried over from the 237 encoding** (findings of
  `docs/reviews/2026-10-05-network-and-training-review.md`):
  - `in_row` is constant in kazakh, and an absent pit is already all zeros;
  - the colour input cannot matter, since the rules are colour-symmetric;
  - the 20 tuzdik slots no rule can reach;
  - the `/162` scaling;
  - a `legal` flag, which would equal the sum of the landing one-hot.

**Who reads what.**
- The width of a network's first layer selects its encoder in `tk-net`:
  237 → `encode`, 407 → `encode_az`, anything else is a load error. 237-wide
  networks, the champion among them, therefore load and play bit for bit
  as before.
- `.tksp` keeps format version 2. Its header's `input_len` (which already
  existed) may now be 237 or 407, and the record size follows it: 997 or
  1677 bytes.
- `tk-selfplay` always records `encode_az`, whichever network plays, and
  `write_dataset` takes the width explicitly.
- In Python, the model's input width is its training window's width.
  Windows that mix widths are rejected, and so is an `--init` checkpoint of
  a different width.

**Consequences.**
- The 237 path (`encode` for `az`, 237-wide `.tksp` and the model width)
  stays only until the 407 input wins the 3.8 measurement. It is then
  deleted (ADR 0021 D7); NNUE keeps `encode`.
- The 407 input is not an extension of the 237 one, so the 3.8 control
  cannot be trained by slicing the same data. "Same data budget" therefore
  means the same number of positions, generated by the same champion with
  the same recipe: the old input trains on the v35b window already on disk,
  the new one on an equal window regenerated by that champion.
- `tk_core::Position::sow_preview` became `pub` (additive, read-only). It
  is needed to name the landing pit. The captures flag restates the
  even-count rule on its result; every other move feature is read from
  `make_move`.
- `encode_az` is tested against an independent stone-by-stone oracle,
  across every ruleset and rule variant. A reviewer's separate oracle
  agreed on about 10M moves of the earlier prefix version.


## Addendum 2026-10-06 — roadmap 3.14: the margin loss that does not drown the value

**Decision.** The margin head is trained on `margin / 12` (12 stones is about
the champion's margin RMSE) with a Huber loss (delta 1.0 in those units),
`w_margin` is 0.2, and the best epoch is selected on policy + value only
(`w_policy * policy + w_value * value`, EMA validation). This is the only
behaviour of `python/az/train_az.py` since 2026-10-06. It replaces D6's
training side as implemented: margin MSE in stones with weight 0.01, which
spent 55-57 % of the validation loss on a head the search never reads
(`margin_share` 0.57 legacy against 0.06 with the preset).

**Evidence.** One generation warm-started from `v35b-gen75`, same window and
recipe, with and without the preset: **+18.3 [+5.7, +30.9]** at `nodes=1000`
(1,200 pairs: 600 planned, +17.7 [-0.2, +35.6], plus a 600-pair extension
decided after seeing the planned leg, +18.8 [+1.1, +36.6]). Fixed N, no
`--sprt`, balanced suite; a screening-scale figure, not chained with clock
figures. Record: `experiments/log/2026-10-06-roadmap-3.14-margin-loss.md`.

**Deleted (ADR 0021 D7).** The switches `--margin-scale`, `--margin-huber` and
`--select-on`, the legacy loss path with its tests, and the batch step
`screen-3.14`.

**Compatibility.** The exported `.safetensors` still speaks stones: the margin
head's weight and bias are multiplied by 12 on export. The `.pt` checkpoints
record `margin_scale` in their `config`; `python/az/export.py` reads it and
defaults to 1.0 for checkpoints written before this change. A network trained
before 2026-10-06 used the old loss, so comparisons against it mix two
recipes.


## Addendum 2026-10-06 — roadmap 3.15 and 3.18

**Decision.** 3.18 adopted: the policy loss of `python/az/train_az.py` is the
softmax cross-entropy over legal pits only (the mask comes from the input row,
as inference already does), always on. 3.15 not adopted: the phase-balance
switch `--late-keep` (keep every position up to ply 30 and a fraction after it)
does not earn a place, and it does not ride along in 3.11's campaign.

**Evidence.** Two one-generation warm starts from `v35b-gen75` against the same
base generation (same window, 3.14 preset), `nodes=1000`, balanced suite, 600
pairs each, fixed N, no `--sprt`; screening scale, not chained with clock
figures:

| Arm vs base | Elo |
| --- | ---: |
| 3.18 mask illegal policy | -0.6 [-16.7, +15.5] |
| 3.15 `--late-keep 0.5`, equal samples (10 epochs against 6) | +0.6 [-16.3, +17.4] |

Masking is not worse and is the consistent choice, so it is adopted. Late-keep
tied at equal samples and its training took twice the wall clock (1,080 s
against 533 s, on a shared machine). Record:
`experiments/log/2026-10-06-roadmap-3.15-3.18-screens.md`.

**Deleted (ADR 0021 D7).** `--mask-illegal-policy` and the unmasked policy
loss path, `--late-keep` and `--late-ply` with their code and tests, the batch
step `screen-3.15-3.18` with its config (`LATEKEEP_EPOCH_SCALE`, `SEEDK_315/318`,
`DATASETS`, `INIT_NET`) and `CAMPAIGN_TREATMENT_EXTRA_ARGS`. A network trained
before 2026-10-06 used the unmasked loss.

## Addendum 2026-10-06 — roadmap 3.8: the 407-wide input adopted for training

**Decision.** The 407-wide `az` input of the 2026-10-05 addendum is adopted.
`python/az` trains on 407-wide windows only, and the 237-wide NNUE input is no
longer a training input for `az`. `tk-net`'s inference of 237-wide networks
stays for now (deferred deletion, below).

**Evidence.** Two networks trained cold with the same recipe, 24 epochs, 256×256
architecture, seed 0 and the same data budget (four generations of 18,000 games,
~1.9 M rows each): one on 407-wide rows, one on 237-wide rows. Balanced suite,
600 pairs each, fixed N, no `--sprt` (decision):

| Control | Elo of the 407 net |
| --- | ---: |
| `nodes=1000` (shared machine) | +167.3 [+145.9, +190.0] |
| `movetime=100` (machine alone) | +182.8 [+162.0, +205.0] |

The gain survives the clock: the cost of building the move features does not
take it back. The two windows differ in who self-played them (the 407 data by
`v35b-gen75`, the 237 data by later networks of the v35b campaign); an effect
this size is not plausibly a data-source artefact, but it is a confound.
Record: `experiments/log/2026-10-06-roadmap-3.8-move-features.md`.

**Deleted (ADR 0021 D7).** The training-side 237 paths of `python/az` (a 237
window or a 237 `--init` is now an error), the batch steps `3.8-data`,
`3.8-train` and `3.8-match` and their config.

**Deferred deletion.** `tk-net`'s 237-wide inference (the `INPUT_LEN` branch of
`PolicyValueNet::load`) stays while a champion, panel or bot network is 237:
`v35c-gen115` (the champion), `v35b-gen75`, `az-p7-gen6`, the `v36-*` nets and
the PlayStrategy bot's net. It goes in the commit that retires the last of
them. `tk-nnue`'s NNUE `encode` (`ab-nnue`) is never deleted.

**Consequences.** `fb38-new407` seeds roadmap 3.11's campaigns
(`SEED_NET_311`) and joins the 1.11 panel. A 237 net cannot warm-start a
campaign. The 237 datasets on disk are read by no training path.

## Addendum 2026-10-06 — roadmap 3.11 and 3.16: campaign preset not adopted

**Decision.** The 3.11 campaign preset (growing replay window, each generation
warm-started from the last trained net, catastrophe-only gate) with 3.16's
replay ratio (`--samples-per-new-row`) is not adopted. The current recipe stays:
fixed window of 4, warm start from the champion, the v34/v35b asymmetric gate,
`--epochs`.

**Evidence.** Ten generations of each campaign from the same 407-wide seed
(`fb38-new407`), 18,000 games at 128 simulations per generation. Balanced suite,
600 pairs, `nodes=1000`, fixed N, no `--sprt` (screening scale):

| Match | Elo of the preset's final net |
| --- | ---: |
| vs the control's, equal generations | −31.6 [−49.5, −14.0] |
| vs the control's generation 6, equal machine time (6,946 s vs 7,008 s) | −4.6 [−21.9, +12.6] |

The preset halves the compute per generation (6,946 s against 13,836 s over ten)
but does not turn it into strength per hour. The window, `latest` and the
replay ratio were confounded by design and were not ablated. Record:
`experiments/log/2026-10-06-roadmap-3.11-campaign-preset.md`.

**Consequence.** The control's last net, `fb311c-gen10`, beat `v35c-gen115` by
+197.9 [+177.1, +220.0] at `movetime=100` and is the champion
(`experiments/log/2026-10-06-champion-fb311c-gen10.md`). It is the first
407-wide champion; `tk-net`'s 237 inference deferred deletion (addendum
2026-10-06 above) now depends only on the panel nets and the bot net.

**Deleted (ADR 0021 D7).** `python/az/window.py` and `WINDOW=auto`, `TRAIN_FROM`
in `experiments/az-campaign.sh`, `--samples-per-new-row` in `train_az.py`, their
tests, the batch step `3.11-campaigns` and its config (`SEED_NET_311`,
`CAMPAIGN_*`). `fb38-new407` no longer seeds a campaign; it stays in the panel.

## Addendum 2026-10-06 — roadmap 4.3: the Gumbel tree is a forest, and one game can use several threads

Plan: `docs/plans/single-game-threads.md`. Code on `main` (tasks 1 and 2) and on
the wiring branch (task 3). D1 stands (the tree lives in `tk-search`); what
changed is the tree's shape inside a Gumbel search and who may run on it.

**The forest (task 1).** A Gumbel search no longer grows one arena. The root is
a lone node and each root child owns its own `Vec<Node>` sub-arena
(`mcts/forest.rs`, local index 0 is the root child). Sequential halving forces
every simulation of a phase down one root child and nothing reads another's
statistics, so the subtrees were already disjoint; now the types say so.
Descent, expansion and backup stay single (plain UCT `search` runs them on its
one arena). A golden test froze 85 hashes of `main`'s `GumbelReport`s before the
refactor and they are byte-identical after it, below the cap.

**Cap accounting, and the one behaviour change at 1 thread.** The invariant is
`1 + Σ budget <= node_cap`, with `budget` a logical count per sub-arena (never
`Vec::capacity()`). At the start of each phase every live candidate gets an
allowance of `(cap - 1 - Σ budget) / live candidates`, fixed for the phase, so
the cap decision does not depend on the number of threads. Near the cap a
candidate is therefore limited to its share instead of the shared remainder:
this differs from the single arena only at the cap (ADR 0016's 2026-09-26 cap
semantics, a leaf past it is evaluated but not expanded, are unchanged). The
up-front reservation for a time budget is weighted by the halving schedule
(`halving_weights`, `reserve_for_call`: the candidate at position `k` weighs
`Σ 1/m_j` over the phases it survives), not split evenly: an even split left the
finalists with about 83 % of the single arena's nodes near the cap and
reallocating mid-search. At a 20,000-node cap a search several times larger
fills 19,978 nodes fresh and 18,527 after a depth-1 reuse (99.9 % / 92.6 %).

**Root-parallel threads (task 2).** `MctsSearcher::with_helpers(Vec<E>)` runs
each phase's candidates on `1 + helpers` threads (`mcts/parallel.rs`): the phase
plan is fixed up front, candidates are dealt round-robin into `min(T, m)`
groups, each group's sub-arenas move by value to a worker over `mpsc` inside one
`std::thread::scope` per call, and the results are folded back in candidate
order. Phases under `MIN_PARALLEL_PHASE_SIMS = 64` simulations run inline. No
`unsafe`, no new dependency; the Gumbel `impl` now requires `E: Send`.
**Determinism contract:** `N` threads give exactly 1 thread's result at fixed
nodes whenever the evaluator's output depends only on `(rs, pos, legal)`, which
covers `NetworkEvaluator` with or without tablebases (the native network is
per-row bit-identical whatever the batch holds). `UniformRollout`, whose RNG is
stateful, does not meet it above 1 thread; it exists only in tests and in
self-play's rollout cold start, which stays at 1 thread. The golden hashes come
out identical at 2, 3, 4, 8, 9 and 16 threads, including a binding cap,
endgame proofs and repetition history. The ceiling is sequential halving's load
balance: about 1.72x / 2.55x / 3.19x at 2 / 4 / 8 threads with 9 legal moves
(plan §2.5), not linear.

**Tree reuse on the forest: a tie-break change.** `find_reuse_root` returns
`(sub, local)` and prefers the most visits; a tie goes to the lowest
`(sub, local)`, where it used to go to the lowest arena index. The two differ
only when two transposed nodes tie exactly on visits. Nothing else about reuse
changed (ADR 0016 addendum 2026-09-27).

**Wiring (task 3).** `AzAgent::with_threads(n)` and the spec parameter
`az:...,threads=N` (1..=64, default 1), the TKP option `Threads` (spin, default
1, 1..64, `NetFile` path only, handled like `Seed`; additive, not a protocol
break), `tk_agents::search_threads` and a `tk-arena-cli` warning when a clocked
match asks for `--threads` x per-game threads above the machine's threads
(`--threads` keeps its meaning of concurrent pairs, ADR 0010; only a warning, no
refusal). The plan (§4) asked to compare against physical cores, but
`available_parallelism` counts logical threads (SMT) and no dependency was added
to count physical cores, so the warning is looser than the plan wanted. Each helper thread owns a tablebase `Probe` (it caches layers and
needs `&mut`), so a threaded agent with `tb=` costs `T` times the loaded-layer
memory. That was chosen over making `Probe` `&self + Sync`; probed values are
identical either way, and the choice can be reopened if the memory shows up in
a measurement. `PolicyValueNet: Send + Sync` is asserted in a `tk-net` test.
Tests: `az:...,threads=4` plays exactly what `threads=1` plays over ten plies
with tree reuse, `tk-arena` plays a fixed-node match with `threads=4` against
`threads=1` to identical games, and `tk-engine` returns the same `bestmove` and
`info` at `Threads 4` and `Threads 1` for `go nodes 2000`.

**Not measured yet.** No speed or strength claim stands on this addendum. Still
to do, in batch step `threads-4.3` (`docs/plans/final-batch.md` §4, step 11): the
bench (`mcts_gumbel_threads`, `mcts_gumbel_threads_200k`) against the plan's
ceiling and against `main` at 1 thread (the forest must stay within ±2 %), a
fixed-node check at `nodes=8600` that threads=8 plays a TKN identical to a
`threads=1` vs `threads=1` reference on the same seed, and the Elo of
`threads=N` over `threads=1` at `movetime=1000` for N = 2, 4, 8 and at
`movetime=100` for N = 8 (machine alone, one game at a time), plus a
`movetime=10000` run at 8 threads (`cap-t8`) that records whether the 1 GiB tree
cap binds. The record goes
into a further addendum and `experiments/ELO.md`.

## Addendum 2026-10-07 — roadmap 1.14: MCTS terminals are valued by the game result

**Finding.** The "Pasos 6 y 7" addendum left `outcome_value`, the value of a
real terminal position, as `margin_for_mover / 162`: a win by 4 stones was
+0.025. Network leaves are in result scale (about ±1, the value head trains on
the game result) and tablebase leaves are ±1/0. In the unproven part of the tree,
finishing a won game looked worse than continuing it; the MCTS-Solver (addendum
2026-09-24) only fixed it once a win was proven.

**Decision (measured).** `az:net=fb311c-gen10,tb=kazakh,terminal=result` over
`terminal=margin`, `--tc movetime=100`, balanced suite, 600 pairs, fixed N, no
`--sprt`, seed `1048576*6501`, 8 threads, machine alone (idle 7 / 2 / 6 %):
**+22.0 [+7.8, +36.3]**, pentanomial [53, 31, 392, 35, 89], +595 =86 −519, no
forfeits. Screening at `nodes=1000`: +13.9 [−0.1, +27.9]. Record:
`experiments/log/2026-10-07-mcts-terminal-value-screen.md`.

**Adopted.** One function, `terminal_value` in `crates/tk-search/src/mcts/node.rs`:
the result for the mover, +1 / −1 / 0. It serves Gumbel, plain MCTS/UCT and the
uniform-rollout evaluator. Max-plies adjudication is by score, so its result is
the sign of the margin (consistent).

**Measured narrower than adopted.** The measurement switched only the Gumbel
tree and the Gumbel terminal root (plain `search` was hard-coded to the margin,
`UniformRollout` untouched). Plain MCTS/UCT terminals and `UniformRollout` also
changed, for consistency and **not measured**: the `uct`/`mcts` agents'
strength changed unmeasured, and earlier `uct` ladder rows are on the margin
scale.

**Deleted (ADR 0021 D7).** The margin path and the `az` option `terminal=`
(it existed only for the measurement). The stone margin remains in
`Outcome::margin()`, in self-play margin targets and in the stored
`Node::terminal`. Golden hashes of `mcts/golden_tests.rs` were regenerated (51
of 85 changed: search behaviour changed, expected).

**Implication for training data.** Self-play from now on records root values on
the result scale at terminals. Networks trained before 2026-10-07 learned root
values pulled towards `margin / 162` near the end of the game (value target 75 %
root value); the next campaign trains on result-scale targets, and datasets
recorded earlier are not comparable with it.

## Addendum 2026-10-08 - roadmap 4.3: threads measured, and the tree cap binds at long controls

**Decision.** `threads=N` (root-parallel over the sequential-halving
candidates, addendum 2026-10-06) is adopted as the engine's future default.
Measured with `fb311c-gen10` and tablebases on both sides, balanced suite,
fixed N, one game at a time: the fixed-node sanity is exact (`threads=8` and
`threads=1` write identical TKN); `threads=8` over `threads=1` is **+120.1
[+89.4, +152.6]** at `movetime=100` (200 pairs) and **+65.0 [+23.8, +108.1]**
at `movetime=1000` (100 pairs, 81 reconstructed from `run.log` after a power
cut). The bench gives about 2x at 8 threads and nothing past 8.

**Deadline overshoot.** At `movetime=1000` `threads=8` lost 2 games on time
(none at 100 ms, none for `threads=1`). A threaded search must not overshoot its
deadline: fixed in roadmap 4.8 before threads become the default.

**The 1 GiB cap binds.** `NODE_CAPACITY_CAP` (addendum 2026-09-26) is reached
at about 4.5 s per move with 8 threads (about 14 s with 1). Past it the search
keeps counting simulations in `nodes` but stops expanding (`CappedMean`), so
about 85-90 % of them add little. At 100 ms and 1000 ms it does not bind.
Memory-bound long controls and the fix (lazy children, freeing eliminated
candidates, configurable tree memory) are roadmap 4.8.

Records: `experiments/log/2026-10-08-roadmap-4.3-threads.md`; bench in
`benches/RESULTS.md`.

## Addendum 2026-10-09 - roadmap 4.8: hardware-adaptive defaults

Gonza's mandate (2026-10-08): the engine adapts to the machine, a modest
machine gets the best that fits and a big one is used fully, while
measurement contexts keep their resources explicit.

- `tk-engine`'s `Threads` becomes `0` = automatic by default:
  `min(available_parallelism, 8)`. The cap is the roadmap 4.3 bench
  (`experiments/log/2026-10-08-roadmap-4.3-threads.md`): root-parallel threads
  over at most 9 Gumbel candidates scale about 2x up to 8 and are flat
  beyond. An explicit `Threads N` works as before.
- New TKP option `TreeMB` (`0` = automatic, default), passed to `az` as
  `tree_mb=`. Automatic is `clamp(available RAM at engine start x 0.5, 256
  MiB, largest addressable tree)`; the other half is left for tablebase
  probes (which load layer files lazily; the kazakh directory is 5.9 GB in
  subdirectories, so a file-size estimate would be wrong either way), the OS
  and the network. If the memory cannot be read it is 1024 MiB. Decision: the
  `sysinfo` crate (`default-features = false`, feature `system`) in
  `bins/tk-engine` only reads the available RAM.
- The first `go` with a network reports the resolved values in an `info
  string config ...` line.
- Everything else stays explicit: `az:` specs keep `threads=1`,
  `tree_mb=1024`; `tk-arena-cli`, `tk-selfplay` and the batch scripts do not
  use the new defaults; the arena pins `Threads 1` and `TreeMB 1024` on a
  `tkp:` agent whose spec does not set them (tolerating engines that do not
  know the options). `tk-play` and `python/playstrategy-bot` set neither
  option, so they get the automatic values.

## Addendum (2026-10-10) — tree memory (roadmap 4.8)

The tree stores a 12-byte edge per legal move (prior, child index, terminal
margin, move, flags) and materialises a 72-byte `Node` only on the first
descent into it: about 172 bytes per simulation instead of about 601, so the
same memory holds about 3.5× the simulations. The cap is a byte budget
(`TreeBytes`, `az` `tree_mb=`, default 1024 MiB; `tk-engine` `TreeMB` auto =
half the free RAM). Storage is a sequence of fixed segments (`Chunked`), so
growing never copies the tree during a search (the cause of the 4.3 time
forfeits). A candidate eliminated by sequential halving releases its subtree
only when the bytes in use approach the cap. Below the cap the search is
bit-for-bit identical to before (goldens recorded from the previous code, 1
to 16 threads). Cost: 2-5 % per simulation (`benches/RESULTS.md`, roadmap
4.8); no Elo measurement (Gonza, 2026-10-08: better by construction).

## Addendum (2026-10-15) — a safety reserve on the `az` time budget

`az` does not search its caller's whole time budget: `AzAgent::effective_budget`
gives the search `t - max(10 ms, 10 % of t)` (at most half of `t`), the
same rule for `movetime=` and for the per-move share of a `clock=` budget.
A budget with no time (`nodes=`, `depth=`) is untouched, so every fixed-node
result stays identical. The agent's own `movetime=` cap (roadmap 1.1) is not
reserved: it is a smaller budget the agent chose, not the referee's deadline.

Why: the search checks its deadline between batches and still returns past
it. A 2026-10-15 match (`fb36-res3` vs `fb311c-gen20`, both with `tb=`,
`--tc movetime=10000`, arena `--threads 8`) lost 34 of 40 games on time.
Earlier clock matches lost a few games the same way at `movetime=1000` to
`5000`, so the overshoot grows with the budget. Measured with the same
agents and 8 pairs at `movetime=10000`, `--threads 8` (8 games at once),
time past the search's own target per move:

| reserve | moves | p50 | p95 | p99 | max | moves > 50 ms past the deadline |
|---|---|---|---|---|---|---|
| none (main 822afdd) | 125 | 0 ms | 99 ms | 132 ms | 544 ms | 12 |
| 5 % (target 9500 ms) | 320 | 0 ms | 163 ms | 314 ms | 717 ms | 2 |
| 10 % (target 9000 ms) | 415 | 0 ms | 124 ms | 321 ms | 937 ms | 0 |

The 10 % row leaves out the first 70 moves of its run: the machine was
unplugged and then went into modern standby on a lid close (event log,
10:31:16 to 10:32:30), which froze all 8 games for 36 s. The other two runs
saw no power events. At the start of the 10 % run, before the standby and
while unplugged, four moves landed 460 to 606 ms past the target, still
inside the reserve. The first two rows explain the original match: 12
forfeits in 125 moves is 9.6 % per move, and over about 20 searched moves
a game that predicts 87 % of games lost on time, against the 85 % (34/40)
observed.

The tail is heavy: a few moves stall hundreds of milliseconds past the
target, and the largest value seen grew with the sample (544, 717, 937 ms).
5 % plus the 50 ms grace (550 ms) did not cover it; 10 % (1050 ms) did in
415 moves, with 113 ms to spare over the worst one, so it is a mitigation
with a measured margin, not a guarantee. The 10 ms floor
covers short budgets. The root cause of the overshoot itself was not
diagnosed (Gonza, 2026-10-15: a buffer instead of a deep diagnosis). One
lead for whoever takes it up: the overshoots come in clusters across the
concurrent games (consecutive moves in the referee's order, games whose
moves end at the same moment), which points to something shared by the
process or the machine rather than to one search's arithmetic. The claim in
roadmap 4.8 that the engine never overshoots a deadline does not hold
without this reserve, and with it only up to the margin above. Cost: 10 % less search per move under a clock; its Elo
was not measured.

## Addendum (2026-10-15, later) — root cause of the overshoot: the heap lock; the reserve shrinks to 10 ms + 1 %

Supersedes the rule of the previous addendum (its 10 % reserve cost Gonza a
second per move at 10 s). The search now gets `t - min(10 ms + 1 % of t,
t/2)`: 9890 ms of 10 s, 980 ms of 1 s, 89 ms of 100 ms. Same scope as
before: caller time budgets only, never `nodes=`/`depth=` or the agent's own
`movetime=` cap.

Root cause. Per-move timing of `az` (same agents, 8 pairs at
`movetime=10000`, arena `--threads 8`, reserve 0) split each move into
before the search loop, the loop past its deadline, and after it. All three
had multi-second outliers in code that touches the tree: the tree-reuse
rebuild (`into_reuse_forest`) took p50 142 ms, p95 1.0 s, max 4.7 s on trees
of only 80 to 340 MB, and the few lines after the search (report, keeping
the session, dropping the searcher) once took 2.4 s. The slow rebuilds came
in groups: several games stalled for the same 0.8 to 4.7 s at the same
moment, whatever their tree size. There was no paging (no hard faults, 1.4 GB
in the arena process, 4 GB free), but about 10,000 demand-zero faults per
second. The tree's `Chunked` segments were 72 KiB (nodes) and 48 KiB
(edges): below the Windows heap's threshold for allocating straight from
the OS (about 1 MiB on x64), so tens of thousands of them per tree were
allocated and freed through the process heap's single lock, shared by every
game of the process. Raising the segments to 2^14 nodes (1.125 MiB) and
2^17 edges (1.5 MiB) and changing nothing else, with the same reserve 0:

| segments | moves | overshoot p95 | p99 | max | reuse p50 | p95 | max |
|---|---|---|---|---|---|---|---|
| 72 / 48 KiB | 278 | 27 ms | 326 ms | 2442 ms | 142 ms | 1039 ms | 4694 ms |
| 1.125 / 1.5 MiB | 280 | 0.6 ms | 1.4 ms | 1.8 ms | 55 ms | 163 ms | 327 ms |

Simulations per move did not fall (810 k against 778 k, games diverging, so
only a rough check). Storage layout only: fixed-node results are unchanged.
A sub-arena now allocates at least one segment of each kind, about 2.6 MiB
of address space per root child (untouched pages cost no physical memory (they still count against the Windows commit limit, RAM plus pagefile: about 26 MiB of commit per tree, about 420 MiB for an 8-pair `az` against `az` arena)).

The reserve keeps a margin for what that sample did not show (scheduler
hiccups, a slower machine), well inside the arena's 50 ms grace. Verification
with this rule, same match setup, 8 games at once on an otherwise idle
machine on mains power: 1447 moves, none past 10 000 ms (slowest 9890.4
ms), time past the search's own target p95 0.1 ms, p99 0.2 ms, max 0.4 ms;
no forfeit. The same setup had lost 34 of 40 games on time with the old
segments and no reserve.

## Addendum (2026-10-16) — network by time budget (roadmap §10 item 5)

Decision: `az` takes an optional second network (`long_net=<path>`,
`long_ms=<ms>`, default 1000; TKP `LongNetFile`/`LongNetMs`) used for a
search whose time budget is at least the threshold: the caller's
`Budget::time`, capped by the agent's own `movetime=`, before the safety
reserve. A budget without caller time (nodes/depth) always uses the main
network, so fixed-node results are unchanged. When the network chosen for a
search differs from the one that built the held tree, the tree is dropped;
`continue_thinking` keeps the tree's network; helper threads use the same
network as the main thread.

Evidence: `fb36-res3` against `fb311c-gen20` is -19.4 at 100 ms, +19.1 at
300 ms, +8.7 at 1 s, +45.4 at 3 s and +88.7 [+28.9, +154.2] at 10 s
(`experiments/log/2026-10-13-paper-queues-part2.md`,
`experiments/log/2026-10-15-res3-vs-gen20-10s.md`); the post hoc five-cell
fit crosses zero near 0.32 s. The threshold is set at 1 s, where the 1 s
cell is level and every longer cell is positive.

A bare `tk-engine` that finds the repo's `data/` loads
`data/nets/kazakh/fb36-res3.safetensors` as the long network when present
(optional: if it fails, the v1 stays loaded with a warning). The arena and
`tk-play serve` pin `LongNetFile` empty like the other file options; the
PlayStrategy bot pins it to its `--long-net` flag (empty by default) and
sends it only to an engine that advertises the option.

Verification (2026-10-16): the adaptive agent against the champion at
`clock=120000+1000`, whose per-move budgets cross the threshold in every
game, 100 pairs, machine alone: +34.9 [-1.6, +72.1], 0 forfeits
(`experiments/log/2026-10-16-netbudget-verify.md`).
