# Phase 4 Plan — NNUE

Reference: `docs/history/project-brief.md` §5 Phase 4, §6 (GPU training, self-play/data generation is the bottleneck, not training), §7 (experimental methodology: SPRT mandatory, Elo ladder). ADR that will justify it: 0015 (to be written in Step 0). Phase 3 closed in `docs/history/fase-3.md` §Closing.

## Objective

Replace the manual linear-feature evaluation (`tk-eval`, Phase 2) with a small neural network evaluated on CPU inside the alpha-beta search (NNUE), without touching `tk-search`'s or `tk-core`'s other contracts more than necessary. Brief acceptance criterion: `ab-nnue` beats `ab-classic` by SPRT with `elo1 = 20`.

## Why this phase and not going deeper into Phase 3

Phase 3's three acceptance criteria are already met (`docs/history/fase-3.md` §Closing): Bestemshi solved and cross-checked up to `s = 20`, the probe at +263.4 Elo by SPRT, a documented format with a checksum. Kozdatu was left **measured, not generated** (`s = 0..9` fits, `s = 10` onward doesn't): actually generating those 9 layers would require a three-level file layout and a generalization of `solve_layer` with the same kind of subtle-bug risk that already cost several rounds of ADR 0014 addenda for the simpler case (only `kazan_blanco`), in exchange for covering only the endgame of a reduced ruleset that isn't the target game. The brief itself describes NNUE as "the best effort-to-gain path" for playing the full game well (kazakh/kyrgyz, 9×9) — which is the ultimate goal — so this phase moves straight there instead of continuing to invest in a technique (exhaustive endgame tablebases) that the brief itself already acknowledges doesn't scale to the full board (order 10²⁵).

## Scope

**In:**

- A data pipeline: positions labeled with (a) `ab-classic`'s evaluation at fixed depth (Phase 2), (b) the real result of the game that produced them, and (c) the exact tablebase value when the position falls within what's already generated of Bestemshi (`experiments/tablebases/bestemshi/{0..20}`) — a mix of all three, as the brief requires.
- Network input spec: stone count per pit with mixed encoding (normalized value + one-hot by bucket), tuzdik mask, kazans, turn, and an explicit per-pit parity plane (the brief insists: "parity is the essence of the game, hand it over pre-chewed").
- Small architecture (roughly 512→32→32→1, per the brief) trained in PyTorch with GPU, exported to `safetensors`.
- Inference implemented by hand in Rust (new crate, `tk-nnue`), quantized to integers, no heavy dependencies in production (same criterion as the rest of the workspace).
- `[DECISION TO MEASURE, brief]`: full recompute with SIMD vs. partial incremental update after a move (which here touches up to 18 pits, unlike chess) — measure with `criterion`, keep whichever gives more nodes per second.
- An abstraction point in `tk-search` so `Searcher` can evaluate with `tk-eval` (linear, `ab-classic`) or with `tk-nnue` (`ab-nnue`) without duplicating the rest of the search.
- New `ab-nnue` agent in `tk-agents`, same path-based option pattern as `EvalFile`/`TbPath` (ADR 0012/0014).
- SPRT `ab-nnue` vs `ab-classic` (brief acceptance criterion, `elo1 = 20`), recorded in `experiments/ELO.md`.

**Out:** MCTS/neural self-play (Phase 5), opening book and competitive consolidation (Phase 6), real generation of Kozdatu/full-game endgame tablebases (Phase 3, closed with that scope — its exact values where they exist feed this phase's dataset as one more source, not extended here), changes to `tk-core`'s public contract (if any input-encoding decision needed them, stop and ask first, as CLAUDE.md requires).

## Prerequisites

- New `python/nnue/` (PyTorch training + `safetensors` export), with `uv`, same pattern as `python/tuning/` and `python/alphazero-bridge/` already established in the repo.
- New heavy Rust dependency to read `safetensors` in `tk-nnue` (or an own parser if the format is simple enough not to justify it — to be decided in Step 0/ADR 0015, CLAUDE.md asks to ask before adding a heavy dependency). PyTorch/training lives only in Python, doesn't enter as a Rust dependency.
- `tk-nnue` depends only on what it needs to read weights and evaluate (without `tk-search`, to avoid cycles, same criterion as ADR 0014 D1 with `tk-tablebase`); `tk-search` depends on `tk-nnue` just as it already depends on `tk-eval` and `tk-tablebase`.

## Decisions to make (Step 0, ADR 0015)

Unlike Phase 3 (where the design arrived already practically closed from the brief), here the brief fixes architecture/input/training pipeline but leaves several implementation decisions open that need their own ADR before writing code:

- Exact format of the labeled-position dataset (columnar, same spirit as what the brief asks for Phase 5) and where it lives (`experiments/` gitignored, like the endgame tablebases and the Phase 2 corpus).
- Abstraction point in `tk-search`: an `Evaluator` trait that `tk-eval`/`tk-nnue` implement, or a closed enum inside `Searcher`? Affects an already-public contract.
- Integer quantization scheme (which bits, which scale, rounding) and how to verify that the integer inference in Rust matches PyTorch's in floats within a tolerance — needs its own round-trip test, along the lines of how ADR 0012 verified `tk-eval`'s weights format.
- Weights↔Rust communication format: `safetensors` directly, or an own export layer (YAML/binary) analogous to `tk-eval`'s `Weights::to_yaml` — to be decided by how simple it is to read `safetensors` without a heavy dependency.
- Exact methodology to measure "full recompute vs. incremental" (which positions, which depth, criterion or nodes/second in a real game) before committing to either.

## Steps

Each step ends with fmt, clippy `-D warnings`, green tests and a conventional commit.

### Step 0 — Plan and ADR (`docs:`)

This plan and `docs/adr/0015-nnue.md` with the decisions above. Update `docs/adr/README.md`.

**Sequencing note (ADR 0015 D1):** Step 1's dataset stores the already-encoded input vector, not the raw board (so the encoding lives in one place, `tk-nnue`, and Python never reimplements it). That forces building Step 2's input-encoding core (`tk-nnue::encoding`, with its round-trip tests) first and using it from Step 1's record writer; the two steps run as a single batch of work, in this internal order, even though scope and commits stay separate as each step describes below.

### Step 1 — Data pipeline (`feat(nnue):` or a tool under `bins/tk-tools`) — done

Generates the labeled dataset: `ab-classic` self-play games (self-play with balanced openings, same criterion as the arena), intermediate positions evaluated at fixed depth, each game's real result, and substitution with the exact tablebase value where `experiments/tablebases/bestemshi/{0..20}` covers the position (via the same `Probe` from ADR 0014 Step 4). Measure the dataset's size before generating it at scale (same spirit as ADR 0014's D6, though here the limiting resource is self-play time, not memory).

Implemented as `bins/tk-tools nnue-dataset`. Measured before generating at scale: ~12,000 positions/second at depth 6-8 (the brief's §6 bottleneck, "generate data, not train", doesn't show up at this scale). Real datasets generated: `experiments/datasets/kazakh/selfplay-v1.tkds` (312,441 positions) and `experiments/datasets/bestemshi/selfplay-v1.tkds` (265,265 positions, with `tablebase_value` covered for most via `--tablebase`), both gitignored and regenerable.

### Step 2 — Input encoding (`feat(nnue):`) — done

Specifies and tests (round-trip tests, whiteboard cases) the exact encoding: stones per pit (normalized + one-hot by bucket), tuzdik mask, kazans, turn, parity planes. Lives wherever both the dataset exporter (Rust or Python) and inference use it — avoiding two implementations that could diverge.

Implemented in `crates/tk-nnue::encoding` (237 values, byte-for-byte spec in `docs/nnue-encoding.md`), canonicalized to the mover's perspective. Step 1's dataset stores the already-encoded vector (ADR 0015 D1), so Python never reimplements this part — it only reads arrays.

### Step 3 — Training (`python/nnue/`) — done

PyTorch + GPU, initial architecture 512→32→32→1 (brief, a starting point, not fixed), mixed loss over the dataset's three targets. Export to `safetensors`. Watch the literature's warning about Oware (brief §5 Phase 5, applies equally here): larger networks overfit to endgames; don't grow the network without checking the loss curve by game phase.

`python/nnue/` project (`uv`), a 512-32-32-1 network with a `[0,1]`-bounded activation (chosen so Step 4's integer quantization has a reachable float/integer correspondence, not a precision decision in itself). First real round: Bestemshi converges with MAE ≈ 2.0 stones against `tablebase_value` on validation (±30 range, a gold-standard test bench, health criterion met before trusting Kazakh); Kazakh trains without that anchor (MAE ≈ 7.8 stones against `eval_score` on validation, ±82 range). The per-game-phase loss (Oware's warning) hasn't been checked yet, nor has any hyperparameter been tuned beyond Step 3's reasonable defaults — a small network (~250K parameters) with no obvious overfitting signal in this first round, but that's a pending check before calling the architecture settled, not an already-verified guarantee. Weights at `experiments/nets/{kazakh,bestemshi}/nnue-v1.{pt,safetensors}`, gitignored.

### Step 4 — Inference in Rust (`feat(nnue):`, crate `tk-nnue`) — done

Reads the exported weights, quantizes to integers per ADR 0015's decision, evaluates a position. Correspondence test against PyTorch inference (same positions, floats vs. integers, within tolerance) before wiring anything to the search.

Implemented in `crates/tk-nnue::quant` (`QuantizedNetwork::{load, evaluate, evaluate_position}`, new `safetensors` dependency but already authorized by ADR 0015 D4/brief §1.1, only in this crate). `QSCALE` raised from `64` (the ADR's starting point) to `256` after measuring with the correspondence test (`crates/tk-nnue/tests/correspondence.rs`, a frozen fixture of 300 real positions in `crates/tk-nnue/tests/fixtures/`, generated by `python/nnue/dump_reference_fixture.py`): with `QSCALE=64` ADR 0015 D3's tolerance wasn't met (MAE 1.05 stones); `256` meets it with margin (MAE 0.175, max error 1.18, against the 1/3-stone limit).

### Step 5 — Search integration (`feat(search):`, `feat(agents):`) — done

Abstraction point in `tk-search` (ADR 0015) to choose the evaluator; `ab-nnue` agent in `tk-agents`, same path-based option pattern as `EvalFile`/`TbPath`.

Implemented as `Searcher::{load_nnue, nnue_loaded}` (`Option<tk_nnue::quant::QuantizedNetwork>`, same pattern as `tablebase: Option<Probe>`, ADR 0015 addendum "Step 5" — not the named `Evaluator` enum the original D2 text proposed). `ab`/`ab-classic`/`ab-nnue` are three pure aliases in `tk-agents`; `nnue=<path>` is an optional parameter on all three, and `Agent::name()` reports `"ab-nnue"` only when a network is actually loaded. TKP `NnueFile` option in `bins/tk-engine`, same pattern as `TbPath`. Tested end to end with `tk-arena-cli match --agent "ab-nnue:nnue=<path>" --agent ab-classic` over the real Kazakh network.

### Step 6 — Measure full recompute vs. incremental (`perf(nnue):`) — done

The brief's `[DECISION TO MEASURE]`, with `criterion`, methodology fixed in ADR 0015. Document in `benches/RESULTS.md` and keep whichever variant gives more nodes per second.

Without incremental (analytical ceiling 3.1×, far below what would be needed). The benchmark revealed a real performance problem in Step 4's implementation (unvectorized `i64` accumulator + a `Vec` per call), fixed separately (`benches/nnue.rs`, `benches/search_nnue.rs`, `docs/adr/0015-nnue.md` addendum "Step 6"): a 3.0× improvement, the ratio against the classical engine going from 433× to 145×. Step 7 uses a fixed depth/node count as the main control, not fixed time, for this same reason.

### Step 7 — SPRT and closing (`experiment-runner`, `docs:`) — done

Brief acceptance criterion: SPRT `ab-nnue` vs `ab-classic`, `elo1 = 20`, recorded in `experiments/ELO.md`. Documentation and phase closing if met; if not, diagnosis (likely `bug-hunter` work on the input encoding or the quantization before discarding the architecture).

**Met**: +194.3 Elo [+160.9, +231.4] by SPRT (`--tc nodes=5000`, `elo0=0`/`elo1=20`, direct H1 verdict on confirmation, `experiments/log/2026-09-16-phase4-step7-ab-nnue-vs-ab-classic.md` "Phase 4 — Step 7"). No `bug-hunter` diagnosis of the encoding/quantization was needed — both were already verified (Steps 2 and 4); the real problem was a training hyperparameter, not the architecture: the first two networks (`nnue-v1`, `nnue-v2`) lost to `ab-classic` with `--w-result 1.0` (the noisy game result weighted the same as the search evaluation), a third one with `--w-result 0.2` did meet it — full detail in `docs/adr/0015-nnue.md` addendum "Step 7", already applied as the new default in `python/nnue/train_nnue.py`.

## Closing

**Phase 4 closed (2026-09-16).** The brief's only §5 Phase 4 acceptance criterion is met: `ab-nnue` beats `ab-classic` by SPRT with `elo1 = 20` (Step 7, above). All seven plan steps are done: data pipeline and input encoding (Steps 1-2, `crates/tk-nnue`, `bins/tk-tools nnue-dataset`), training (Step 3, `python/nnue`, `512-32-32-1` network), quantized inference in Rust with a correspondence test against PyTorch (Step 4, `QSCALE=256`, MAE 0.175/max error 1.18 stones), search integration and the `ab-nnue` agent (Step 5), the recompute-vs-incremental decision with a real performance fix along the way (Step 6, without incremental, 3.0× improvement in the recompute implementation), and the closing SPRT (Step 7).

Status of `ab-nnue` at closing: **not the default agent** of any binary nor of the arena — it remains opt-in via `nnue=<path>`/`ab-nnue:nnue=<path>`/the TKP `NnueFile` option, exactly like `tb=`/`TbPath` for endgame tablebases (ADR 0014). Turning it on by default, if ever decided, is a separate coordinator decision, not automatic from passing the SPRT (same criterion Phase 3 made explicit for the tablebase probe).

Explicit future work, not blocking the closing:
- **Hyperparameter search for `python/nnue`** beyond `--w-result` (architecture, learning rate, batch size, self-play diversity — today always the same `ab-classic` at the same fixed depth): `0.2` is the first `--w-result` value that worked, not a searched optimum.
- **Watch the loss by game phase** (Oware overfitting-to-endgames warning from the literature, Neumann and Gros, brief §5 Phase 5): not explicitly checked in this phase; Kazakh has no endgame tablebase to serve as an anchor to detect it the way Bestemshi did.
- **A `target-cpu` other than generic** for NNUE inference (ADR 0015 addendum "Step 6"): another 1.7-2.2× available, set aside as a portability decision for the whole workspace, not this phase.
- **`ab-nnue` has only been measured on Kazakh** (the real game, the brief's target) with the `nnue-v3` network; the SPRT hasn't been repeated on Bestemshi/Kozdatu nor has it been retrained with the Bestemshi dataset beyond Step 3's pipeline validation.

## Acceptance criteria (brief §5 Phase 4)

| # | Brief criterion | Where it's checked |
| --- | --- | --- |
| 1 | `ab-nnue` beats `ab-classic` by SPRT with `elo1 = 20` | **Met.** Step 7, `experiments/log/2026-09-16-phase4-step7-ab-nnue-vs-ab-classic.md` "Phase 4 — Step 7": +194.3 Elo [+160.9, +231.4] |

## Risks

- **Overfitting to endgames** (an explicit brief warning, drawn from the Oware/Neumann and Gros literature): mitigation already planned, using exact endgame tablebase values as labels near the end instead of the game result, and watching the loss by phase. The tablebase substitution was implemented (Bestemshi); explicit vigilance of the loss by phase remains future work (see §Closing).
- **Incremental updates may not pay off** compared to full recompute with SIMD, given that a sowing move touches up to 18 pits (unlike chess). Mitigation: it's exactly Step 6's decision to measure, not a prior bet. **Confirmed**: analytical ceiling 3.1×, not implemented.
- **The bottleneck is generating self-play data, not training** (brief §6): Step 1 could be the slowest step of the phase in real machine time, even if not in design effort. **Not confirmed in practice**: generation turned out cheap (~12,000 positions/second); training itself (several rounds of up to 50 epochs over ~2M positions) was the slowest step in real machine time of the whole phase.
- **Integer quantization could lose enough precision to change the chosen move** near close positions: mitigation, Step 4's correspondence test against PyTorch in floats, with an explicit tolerance to decide (not "zero discrepancies" blindly, which could be unreachable with real quantization). **Didn't materialize**: tolerance met with a wide margin (D3), and the closing SPRT confirms the quantized network plays better than the classical one in practice, not just that it resembles its own float version.
