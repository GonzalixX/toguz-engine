# ADR 0003 — Compact `Position` (33 bytes) and `Undo` as a full snapshot

- **Status:** Accepted
- **Date:** 2026-09-13
- **Phase:** 0

## Context

The brief requires `make_move`/`unmake_move` with no memory allocation,
`Position` ≤ 48 bytes, and bit-for-bit restoration (including the
Zobrist key) checked by fuzzing. A sowing move can modify up to 18
pits, two kazans, possibly a tuzdik, and the key: an "undo by deltas"
would have to record almost the entire state anyway.

## `Position` layout

| Field | Type | Bytes | Notes |
| --- | --- | --- | --- |
| `pits` | `[u8; 18]` | 18 | Absolute index in sowing order: white's pits `0..P-1`, black's `P..2P-1`. Theoretical maximum 162 per pit, fits in `u8`. |
| `kazan` | `[u8; 2]` | 2 | Per color. |
| `tuzdik` | `[u8; 2]` | 2 | Per owner: `0` = no tuzdik; `k` in `1..=P` = the player's tuzdik is in pit `k` (1-based numbering) of the **opponent's** row. |
| `side` | `u8` (`Color`) | 1 | Player to move. |
| `ply` | `u16` | 2 | Half-moves played since the start of the game. |
| `key` | `u64` | 8 | Zobrist key (ADR 0004). |

Total 33 bytes; with 8-byte alignment it occupies 40. It is `Copy`,
`Eq`, `Hash`.

## Options for `Undo`

1. **Deltas**: store the list of modified pits and their previous
   values. Variable size (up to 18 pairs), more logic, more branches.
2. **Snapshot**: `Undo` contains the full previous `Position`;
   `unmake_move` is a 40-byte assignment.

## Decision

Option 2. `pub struct Undo(Position)`; `unmake_move(&mut self, u: Undo)`
does `*self = u.0`. Bit-for-bit restoration is guaranteed by
construction, and the fuzzing test of 10⁶ positions instead checks that
`make_move` corrupts nothing and that the incremental key matches the
recomputed one.

## Consequences

- Cost of `make_move` ≈ 40-byte copy + sowing; `unmake` ≈ 40-byte copy.
  This is the minimum possible for this state size.
- A search stack of depth 64 takes up 2.5 KB of `Undo`: irrelevant.
- If `Position` grows later (e.g., history for repetitions), this ADR
  must be revisited. History does **not** go in `Position`: it goes in
  `Game` (ADR 0005).
