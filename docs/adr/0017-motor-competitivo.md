# ADR 0017 — Competitive engine: neural network in `tk-engine` and time management

- **Status:** Accepted
- **Date:** 2026-09-17
- **Phase:** 6

## Context

The project's strongest agent (`az`, with the champion network
`experiments/nets/kazakh/az-gen7.onnx`) only exists inside `tk-arena-cli`.
`bins/tk-engine` builds a `Searcher` (alpha-beta, `tk-search`) and exposes
over TKP the options `Hash`, `EvalFile`, `TbPath` and `NnueFile`
(`bins/tk-engine/src/main.rs`), but there is no way for the engine that
speaks the protocol to play with the network. Everything else in Phase 6
(opening book, interface, game analysis, external anchors) goes through this
binary, so it comes first (`docs/plans/fase-6.md` §Paso 1).

The mapping from `go` to `Budget` already exists and covers `movetime`,
`depth`, `nodes` and the clock (`wtime`/`btime`/`winc`/`binc` via
`clock_budget`, `crates/tk-protocol/src/server.rs:78-86`); it doesn't need
touching for the engine to have a new agent behind it.

The clock-based time manager (`clock_budget`,
`crates/tk-arena/src/referee.rs:54`) is, by ADR 0013's design, a
never-measured placeholder: `remaining / 20 + inc / 2`. Separately, the
cadence at which `tk-search::mcts` checks the clock (`CHECK_EVERY = 32`
simulations, `crates/tk-search/src/mcts.rs:370`) already produced 19 time
losses for `uct` out of 24 games at `movetime=1000`
(`experiments/ELO.md` §"Anomalía: `uct` se pasa de reloj a `movetime=1000`").
With controls of up to 3 h per player and 7-minute blitz (brief §2.1), both
risks matter more, not less.

## Options

- **How the network enters `tk-engine`.** (a) A new TKP option exclusive to
  another evaluator (`NetFile`), same pattern as
  `NnueFile`/`TbPath`/`EvalFile`. (b) Reuse `NnueFile` to also point to a
  `.onnx`, distinguishing by extension. (b) is discarded: it would mix two
  formats and two crates (`tk-nnue::quant` vs. `tk-net`) under a single
  option name, exactly what ADR 0016 (addendum "Paso 4") already avoided by
  not calling the `az` agent's parameter `nnue=`.
- **Priority among evaluators if several are configured at once.** (a)
  Combine them somehow (e.g. NNUE as fallback if the network fails to
  load). (b) Strict exclusion: `NetFile` wins if it has a value, and a load
  failure is a hard error, not a silent degradation. (b) is chosen, same
  criterion as `tb=`/`nnue=`/`net=` in `tk-agents` (ADR 0014 Paso 4, ADR
  0015 addendum "Paso 5", ADR 0016 D8): the evaluator choice is explicit,
  and a load failure never turns into playing worse without warning.
- **`ort` dependency in the engine binary.** (a) `tk-engine` links
  `tk-agents` (and transitively `tk-net`/`ort`) just like any other agent
  consumer. (b) A Cargo *feature* that allows building `tk-engine` without
  the network branch, for anyone who only wants alpha-beta without the
  native dependency. (a) is chosen now; (b) is noted as a documented escape
  hatch, not as work for this round.
- **Time management.** (a) Leave `clock_budget` as-is, relying on the
  safety margin. (b) A manager that estimates remaining moves from the
  position, not from a constant. (b) is chosen: in this game stones only
  leave the board (they never return to the pits), so the stones still in
  play are a cheap, monotonic estimator of how much game remains.
- **Clock-check cadence in `mcts`.** (a) Leave `CHECK_EVERY` constant and
  rely on the grace margin. (b) Check on every simulation. (c) Adapt the
  cadence to the measured cost of the last block. The choice between
  (b)/(c) is deferred until there is a bench: it is a hot path and
  CLAUDE.md requires measuring with `criterion` before optimizing.

## Decision

- **D1.** `tk-engine` gains the TKP option `NetFile` (string, empty by
  default, same declaration pattern as `NnueFile`). With a non-empty value,
  the engine builds and plays with `tk-agents`' Gumbel AlphaZero agent
  (`az:net=<path>`); with an empty value, the engine behaves exactly as
  today (alpha-beta `Searcher`). The default behavior does not change.
- **D2.** `NetFile` has exclusive priority over `NnueFile`/`EvalFile`:
  there is no mixing of evaluators. If `NetFile` has a value and the
  network fails to load, the engine fails with the real error
  (`NetError`/`BuildError` from `tk-agents`) instead of silently degrading
  to alpha-beta — same criterion as `net=` in the `az` agent and as
  `tb=`/`nnue=`.
- **D3.** `bins/tk-engine` starts depending on `tk-agents` (and therefore,
  transitively, on `tk-net` and `ort`) as a normal dependency, not only a
  development one. Accepted consequence: the engine binary drags in ONNX
  Runtime, the first time that native dependency leaves `tk-net` towards a
  binary (`docs/plans/fase-6.md` §Prerrequisitos). The option of a Cargo
  *feature* to build the engine without the network stays documented as an
  escape hatch if cross-platform compilation becomes a practical problem;
  it is not implemented now.
- **D4.** The mapping from `go` to `Budget` is not rewritten:
  `crates/tk-protocol/src/server.rs` already covers `movetime`, `depth`,
  `nodes` and the clock (`wtime`/`btime`/`winc`/`binc` via `clock_budget`).
  The only thing D1 changes is which agent is on the other side.
- **D5.** Time management stops being ADR 0013's placeholder
  `remaining / 20 + inc / 2`. The new manager estimates how many moves
  remain **from the position**, using the stones still in play as a cheap
  monotonic estimator, instead of assuming a constant. It keeps the
  current `clock_budget` safety margin and the 1 ms minimum. It does not
  go in without beating the trivial manager by SPRT (`elo1 = 5`) at a
  clock control; if it doesn't win, it is reverted and the negative result
  is still recorded in `experiments/ELO.md` (brief §7.1).
- **D6.** The `CHECK_EVERY = 32` cadence stops being a fixed, unmeasured
  constant. The concrete decision — checking on every simulation, or
  adapting the cadence to the measured cost of the last block — is made
  with `criterion` in front, because it affects a hot path of
  `tk-search::mcts`: the criterion is "the one that does not lose
  measurable nodes per second and guarantees not exceeding the grace
  margin", and the bench comes before the change.

## Consequences

- The protocol engine starts playing with the project's real strength, not
  just alpha-beta: it unlocks the opening book, the interface and the
  external anchors of Phase 6, all built on top of `tk-engine`.
- Accepted cost: `tk-engine` drags in ONNX Runtime even when `NetFile` is
  left empty. Mitigated by D1 (default behavior unchanged) and documented
  as a risk with its escape hatch (Cargo *feature*) in
  `docs/plans/fase-6.md` §Riesgos.
- Check that D1-D4 do not introduce protocol overhead: an arena control
  match between `tkp:cmd=tk-engine,NetFile=…` and `az:net=…` (same network
  file, same clock control) should not show a significant strength
  difference. If a difference appears, it is protocol overhead
  (serialization, process latency) and it has to be explained before
  continuing with the rest of the phase.
- D5 and D6 are strength and robustness improvements, not contract
  changes: each is measured separately (SPRT for D5, `criterion` for D6)
  and neither goes in without passing its own criterion, following the
  project's general rule that no strength change goes in without
  measurement.

## Addendum (2026-09-17) — D6 measured: clock cadence was not the dominant cause

D6 assumed that the clock overrun that took down `uct` at `movetime=1000`
(19 `timeout` out of 24 games, `experiments/ELO.md` §"Anomalía") came from
`mcts` only checking the clock every 32 simulations. Measured with
`criterion` before touching anything, as D6 itself required, **that
hypothesis was incomplete**, and it's worth writing down why so nobody
reopens it down the same path:

- A call to `Instant::now()` costs about **40 ns**, three orders of
  magnitude below a simulation (tens of µs). Lowering `CHECK_EVERY` from
  32 to 1 does not cost measurable nodes per second, but **on its own it
  does not fix the overrun either**: 16.6 ms → 13.8 ms on average, without
  statistical significance.
- The real cause is that each tree node had its children list allocated on
  the heap. Dropping an arena of ~850,000 nodes — the real size of a
  one-second search with *rollout* — cost about **16 ms** in individual
  deallocations, and that cost fell **inside** the timed call, after the
  search had already decided to stop. With the children in a
  fixed-capacity array, `Node` no longer needs `Drop` and dropping the
  whole arena becomes practically free.
- Result: average overrun of **16.6 ms to 5.7 ms** with *rollout* and
  **4.3 ms** with network evaluation, against a default grace margin of
  50 ms. `CHECK_EVERY = 1` is kept because it is free and removes a
  residual contributor, but **it is not what fixed the problem**.
- Known and unaddressed residual ceiling: the ~5 ms left over is the
  deallocation of the arena's own buffer at the end of the call. Removing
  it would require reusing the arena between searches; it hasn't been done
  because it is already seven times below the grace margin.

Methodological lesson, which is what justifies this addendum: the
plausible explanation and the measured cause did not coincide, and the
"measure before optimizing" order from brief §8 is exactly what prevented
changing the constant, declaring it fixed, and continuing to lose games on
time.

## Addendum (2026-09-17) — D2 referred to evaluators, not to complements

D2 says `NetFile` has "exclusive priority" over the other options. The
phrase was written thinking about the **evaluators**, which are mutually
exclusive alternatives: `EvalFile` (features), `NnueFile` (small network
in classical search) and `NetFile` (policy/value network with Gumbel).
Choosing one rules out the others, and that still holds.

**`TbPath` and `BookFile` were never inside that exclusivity**, and
reading it that way had consequences: the engine only applied `TbPath` to
the classical `Searcher`, which with `NetFile` active is not used for
anything, so asking for "neural network plus endgame tablebases" gave
exactly the same result as asking for the network alone, **silently**.
That emptied out much of the point of Paso 1 — that the protocol engine
plays with the project's real strength — and of Paso 3e, which exists
precisely so the real-game tablebases reach the strongest agent. It was
discovered by setting up the web board, not by measuring: no measurement
would have caught it, because both configurations played the same.

Fixed: when `NetFile` has a value, the agent is built with `tb=` and
`book=` if those options have a value. Since `setoption` can arrive in
any order over the protocol, the agent is rebuilt whenever any of the
three changes, and there is a test that requires the arrival order not to
change the move chosen.

The correct reading of D2, then: `EvalFile`, `NnueFile` and `NetFile` are
**alternatives**; `TbPath` and `BookFile` are **complements** that add
onto any of them.

## Addendum (2026-09-17) — D5 measured: the adaptive manager doesn't pass, and is reverted

D5 set itself the condition of beating ADR 0013's trivial manager by SPRT
before being adopted. It was measured twice.

The first could not decide, and the reason was one of design: since the
manager was symmetric per game, it was only possible to compare **two
independent series** of the same agent against a common reference (+146.2
and +136.0 Elo, heavily overlapping intervals). That has no power to
distinguish a clock allocation.

To be able to decide it, the arena implemented a **per-side** manager,
tied to the agent and not to the color, so it swaps together with the
colors in the second game of the pair — if it were tied to the color, the
white advantage would contaminate the measurement. With that, the direct
comparison: **-2.2 Elo [-23.0, +18.6]**, 400 pairs at `clock=8000+80`,
SPRT with no decision, LLR -0.21, which never got close to either bound.
**Zero time forfeits in the 800 games with both managers**, which is
Paso 2's hard criterion, and it is indeed met.

**Decision: the default manager goes back to the trivial one.** Not
because it wins — it doesn't — but because brief §7.1 says that without
SPRT it doesn't go in, and the incumbent stays. The adaptive one remains
implemented, selectable and with its calibration documented: it isn't
wasted work, it's work not adopted.

**What this measurement does not answer, and is worth not forgetting:**
it was measured at 8 seconds base. The official controls go up to 3 hours
per player and 7-minute blitz, which is exactly where a remaining-moves
estimator should show up. A single game at that control lasts longer than
all 800 of this measurement combined, so the question of whether it
matters in a real tournament remains open and this machine cannot answer
it. The reopening criterion is having a way to measure at a realistic
control, not another round at the same one.

Minor consequence noted: `bins/tk-play` calls the adaptive estimator
directly, so for now it does not follow this default. It's inconsistent
and needs aligning.

## Closing note (2026-09-18) — the `tk-play` inconsistency is now aligned

The previous addendum noted that `bins/tk-play` called the adaptive
estimator directly and therefore did not follow the reversion to the
trivial manager. It is now aligned: it uses `clock_budget_trivial`, the
same one used by the protocol server and the arena's default manager.

**No manager selector has been added** like the one the arena has, and
that is a decision, not an oversight: `tk-play` is an interactive tool
for playing against the engine, not a measurement bench, and the use
case that would justify the selector — comparing the two managers or
recalibrating one — already lives in `tk-arena-cli`, which is where they
were measured. Duplicating that surface here would have no consumer.

## Addendum (2026-09-18) — D3 was not the first time `ort` left `tk-net`

D3 said that `bins/tk-engine` dragging in ONNX Runtime was "the first
time that native dependency leaves `tk-net` towards a binary". That's
false since Phase 5: `bins/tk-selfplay` already depends on `tk-net`
directly, and `bins/tk-arena-cli`/`bins/tk-tools` already dragged it in
transitively via `tk-agents`. With `tk-engine` added in this phase,
**four of the workspace's six binaries link ONNX Runtime** (`tk-tools`,
`tk-arena-cli`, `tk-engine` and `tk-selfplay`); the two that don't are
`bins/tk-tbgen` — only `tk-core` and `tk-tablebase` — and `bins/tk-play`.
Checked with `cargo tree -p <binary> -e normal | grep tk-net`. The risk
D3 described — compilation cost and native linking — is still real, but
it wasn't new to Phase 6: it had already been accepted in Phase 5 when
`tk-net`/`ort` was introduced (ADR 0016).
