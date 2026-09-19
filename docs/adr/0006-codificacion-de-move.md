# ADR 0006 — 1-byte `Move` with an optional bit to decline tuzdik; heap-free `MoveList`

- **Status:** Accepted
- **Date:** 2026-09-13
- **Phase:** 0

## Context

The brief fixes `pub struct Move(u8)` as "source pit index, compact". A
move is fully determined by the source pit **except** when
`tuzdik_mandatory = false`: then, if the last stone leaves 3 in an
eligible opponent pit, the player may or may not create the tuzdik,
and these are two distinct moves with the same source. Standard
notation (`76`, `36x`) also includes the destination pit, which is
redundant but serves as a check.

## Decision

- `Move(u8)`: bits `0..=3` = source pit relative to the player to move
  (`0..P-1`); bit `4` = `DECLINE_TUZDIK` ("the last stone meets the
  tuzdik condition and the player declines to create it"). Bits 5–7
  stay at zero. `Move::NONE = 0xFF` as a sentinel value.
- With `tuzdik_mandatory = true` (default) bit 4 is never generated and
  `legal_moves` only checks which own pits have stones (and are not
  the opponent's tuzdik): O(P) cost without simulating the sowing.
- With `tuzdik_mandatory = false`, `legal_moves` simulates every sowing
  to know whether both variants should be offered. This is more
  expensive, but it is a research option, not the default hot path.
- `MoveList`: `[Move; 18]` + `len: u8`, on the stack, no heap. Capacity
  18 = 9 sources × 2 variants.
- Notation (`76`, `36x`) is computed from `Position` + `Move` with
  `Position::move_to_notation`; the parser (`Position::parse_move`)
  accepts `ab`, `abx` and checks that the destination matches the one
  produced by the sowing, returning an error otherwise.

## Consequences

- `Move` remains 1 byte; a main variant of 64 moves fits in a cache
  line.
- The TKP protocol and TKN carry the two-digit notation; the `x` suffix
  distinguishes the two variants when `tuzdik_mandatory = false` (no
  `x` = move with the `DECLINE_TUZDIK` bit when tuzdik would have
  applied).
- Changing the meaning of the bits is a change to `tk-core`'s public
  contract and requires asking first (brief §8).
