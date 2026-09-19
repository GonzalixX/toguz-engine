# ADR 0009 — Agent contract (`Agent`, `Budget`, `AgentReport`) and `Score` in hundredths of a stone

- **Status:** Accepted
- **Date:** 2026-09-13
- **Phase:** 1

## Context

Brief §4.2 fixes the `Agent` trait and its types, and says the score is
an "expected stone margin at the end", not centipawns. It leaves two
points open: **where** the contract lives and **what concrete type**
`Score` is.

Where it lives matters because of dependencies: `tk-search` (Phase 2)
implements `Agent`, and `tk-agents` is the registry that builds agents
from `tk-search` by name. If the trait lived in `tk-agents`, there
would be a cycle `tk-agents` → `tk-search` → `tk-agents`.

## Options

1. `tk_core::agent`: the trait alongside the types it uses
   (`Position`, `Ruleset`, `Move`). The brief defines it in §4, "key
   contracts", next to `tk-core`'s contract.
2. A `tk-agent` (singular) crate with just the trait. One more crate
   for three types and a trait.
3. In `tk-eval`. Semantically forced: evaluation has no reason to know
   what an agent is.

For `Score`: (a) `i16` in whole stones — insufficient for the
evaluation's fractional weights; (b) `f32` — no total order, awkward
comparisons in search and transposition tables; (c) `i16` in
hundredths of a stone — total order, fits in a transposition table
entry, ±162 stones = ±16,200 with headroom up to ±32,767 for sentinel
values.

## Decision

- New public module `tk_core::agent` with `Score`, `Budget`,
  `AgentReport`, and `Agent`. `tk-core` still has no AI logic: the
  module holds definitions, no agent implementations. It is an
  **addition** to the public contract, not a change.
- `pub struct Score(i16)`: hundredths of a stone from the mover's point
  of view. `Score::from_stones(i16)`, `Score::stones() -> f32`,
  `Score::ZERO`, arithmetic and negation are **saturating**. Reserved
  range: `Score::MAX_MARGIN = 16_200`; values above that are left for
  search sentinels (`INFINITE`, "no value") that `tk-search` will
  define in its own ADR.
- `Budget { time: Option<Duration>, nodes: Option<u64>, depth: Option<u8> }`,
  `Default` = unlimited; the agent must honor whichever present limit
  is most restrictive.
- `AgentReport { best_move, score, pv, nodes, depth }` as in the brief.
  For trivial agents `pv = [best_move]`, `depth = 1` or `0`.
- `trait Agent: Send { name, new_game(&Ruleset), choose(&Position, Budget) -> AgentReport }`.
  `choose` receives just the `Position`: the game has no repetition
  rule (ADR 0005), so no history is needed. It is only called on
  non-terminal positions with at least one legal move; returning an
  illegal move is a forfeit the referee penalizes (ADR 0010).

## Consequences

- `tk-search`, `tk-agents`, `tk-arena`, `tk-protocol` depend only on
  `tk-core` to talk to each other.
- A `Score` of `+300` reads as "the mover expects to finish 3 stones
  ahead". The endgame tables (Phase 3) return the exact margin in the
  same unit.
- Changing `Score`'s unit or width, or `choose`'s signature, is a
  change to `tk-core`'s public contract and requires asking first
  (brief §8).
