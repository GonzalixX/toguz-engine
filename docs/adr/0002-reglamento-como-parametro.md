# ADR 0002 — The ruleset is a runtime value, not a type parameter

- **Status:** Accepted
- **Date:** 2026-09-13
- **Phase:** 0

## Current status (2026-09-20)

The design (`Ruleset` as a runtime value, `Position` sized for the
largest board) stands unchanged. The 2026-09-19 addendum adds a policy
unrelated to this design: training and strength-measurement campaigns
target the `kazakh` ruleset only (ADR 0021 D6). `Ruleset::kyrgyz()`
stays available in `tk-core` for perft and tests, not as a campaign
target.

## Context

There are four rulesets (togyzqumalaq, toguz korgool, kozdatu,
bestemshi) with different numbers of pits (9/7/5), starting stones, and
tuzdik activation, plus `[VERIFY]` options that must be changeable via
configuration. The whole engine, the arena, the endgame tables, and the
networks all have to work with any of them.

## Options considered

1. **Const generics** (`Position<const P: usize>`): board size known at
   compile time, unrollable modules and loops, maximum performance.
   Cost: all downstream code (agents, protocol, PyO3, arena) becomes
   generic or needs a dispatch `enum` per variant; and the ruleset's
   boolean options would still be runtime values regardless.
2. **`Ruleset` as a value**, passed by reference (`&Ruleset`) to every
   operation, with `Position` sized for the largest board (9 pits per
   side, 18 total). This is the contract the brief fixes (§4.1).
3. **Trait object** (`dyn Ruleset`) with dynamic dispatch: flexible but
   with indirect calls on the hot path and no gain over option 2.

## Decision

Option 2. `Ruleset` is a `Copy` `struct` with exactly the fields from
the brief plus the derived ones (`total_stones()`,
`win_threshold()`), and named constructors: `Ruleset::kazakh()`,
`kyrgyz()`, `kozdatu()`, `bestemshi()`, `by_name(&str)`. `Position`
stores `[u8; 18]` and uses `rs.pits_per_side` to know how many pits are
active.

## Consequences

- A single code path for the four variants; invariant tests run over
  all of them.
- Sowing uses runtime arithmetic with `2 * pits_per_side`. If Phase 0's
  benchmark does not reach 20 M make/unmake per second, the first
  optimization to measure is monomorphizing sowing internally
  (`fn sow<const N: usize>`) while keeping the public API generic-free.
- `Position` does not know its ruleset: it is the caller's
  responsibility to always pass the same `&Ruleset`. In debug mode the
  conservation invariant (`sum = initial_stones * 2 * pits_per_side`)
  is checked after every move, which catches an accidental mix of
  rulesets.

## Addendum (2026-09-19) — the sole training and measurement target is `kazakh`

The ruleset remains a runtime value exactly as this ADR decides: none
of this reopens it. What is fixed now, in ADR 0021 D6, is a project
policy unrelated to `Ruleset`'s design: training and strength
measurement campaigns have the `kazakh` ruleset as their sole target.
`Ruleset::kyrgyz()` remains available in `tk-core` for perft and tests,
unchanged; it simply is not the target of any self-play or measurement
campaign. Detail and rationale in
`docs/adr/0021-convenciones-de-documentacion-y-repositorio.md`.
