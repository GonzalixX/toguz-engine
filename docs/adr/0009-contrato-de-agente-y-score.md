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

## Addendum (2026-09-24) — no budget without a limit

Decided by Gonza on 2026-09-20 (roadmap §5), implemented 2026-09-24. The
`Default` = unlimited budget of this ADR is withdrawn: `Budget::UNLIMITED`
and `Budget`'s `Default` are deleted. An unbounded MCTS/Gumbel search was
not unlimited at all but a single silent round of 32 simulations, the
weakest mode the engine has.

- **R1.** Every budget sets at least one of `time`, `nodes`, `depth`.
- **R2.** Agents that ignore depth (`uct`/`mcts`, `az`/`gumbel-az`, and
  `MctsSearcher`'s searches) also need `time` or `nodes`. `ab` accepts a
  depth-only budget; `greedy-*` and `random` ignore the budget.
- `Budget::check(honours_depth) -> Result<(), BudgetError>` states the
  rule once; `BudgetError`'s message says what to pass. Boundaries return
  it as an error (`--tc` parsing, the arena's pre-flight
  `ArenaError::Budget`, TKP `go`); agents and searches `assert` it as a
  release-mode backstop, which the arena turns into a Crash forfeit. The
  `Agent` trait is unchanged.
- `TimeControl::Unlimited` and `--tc unlimited` are gone. The old `ab`
  depth ladders run under `--tc unlimited` with `ab:depth=N` reproduce
  exactly with `--tc depth=255`. The A3b experiment (`az` with
  `simulations=64` against `56` under `--tc unlimited`) cannot be re-run
  as recorded; `simulations=` survives only as the size of the first
  Gumbel round under a time-only budget, and the uct `simulations=` key
  is deleted.
- Self-play now passes `Budget::nodes(root_simulations)`, byte-identical
  to the old unbounded call (verified with a temporary A/B test and
  `.tksp` comparison: rollout, rollout `--threads 4`, dummy network).
- `tk-play analyse` keeps `movetime=500` as a named default
  (`DEFAULT_TC`).

## Addendum (2026-09-28) — `choose` gains `history` (ADR 0023)

The roadmap §5 addendum above says "the `Agent` trait is unchanged"; ADR
0023 changes it once more, the first change to `Agent::choose`'s own
signature since this ADR: `choose(&mut self, pos: &Position, history:
&[u64], budget: Budget) -> AgentReport`. `history` is
`tk_core::Game::history()` for the game `pos` belongs to -- the keys of
the positions before `pos` that can still recur, oldest first, empty
when unknown. Every implementor and call site across the workspace was
updated in the same change (`AzAgent::choose_with_insight`, the trait's
other additive entry point, took the same argument). Agents that do not
search (`random`, the greedy family) ignore it. See ADR 0023 for the
full decision and its own addendum on `ProcessAgent`, which accepts this
argument but cannot forward it over TKP.
