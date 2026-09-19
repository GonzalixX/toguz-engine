# ADR 0004 — Zobrist key: what gets hashed, compile-time-generated tables, incremental update

- **Status:** Accepted
- **Date:** 2026-09-13
- **Phase:** 0

## Context

The key will be used in the transposition table (Phase 2), in
repetition detection, and as a position identifier in the arena. The
brief requires incremental updates with a test against full
recomputation. Game-specific quirk: a sowing move changes up to 18
pits, so the incremental update costs almost as much as recomputing;
we still keep it because the marginal cost inside the sowing loop is
one XOR per stone, and it guarantees the key never drifts out of sync.

## What goes into the key

| Component | Table entries | Comment |
| --- | --- | --- |
| Stones in each pit | `18 × 163` | One entry per (pit, stone count `0..=162`). The old and new entry are XORed when a pit changes. |
| Kazans | `2 × 163` | Per color and amount. Two positions with the same board and different kazan splits are distinct positions for the search. |
| Tuzdiks | `2 × 10` | Per owner and pit (`0` = none). |
| Turn | `1` | XORed when black moves. |
| `ply` | — | **Not** hashed: two identical positions reached in a different number of moves are the same position. |

Total ≈ 3,300 64-bit values (26 KB), resident in `.rodata`.

## Table generation

`const fn` with a SplitMix64 generator and a fixed seed, evaluated at
compile time into a `static`. Advantages: zero dependencies, no lazy
initialization on the hot path, the same key on every machine and
build (necessary for endgame tables and books saved to disk to be
portable).

## Decision

- `Position::key` is maintained incrementally in `make_move` (pits
  touched by sowing, capture, tuzdik, kazans, and turn).
- `Position::compute_key()` recomputes from scratch; the tests check
  `key == compute_key()` after every fuzzing move.
- `board_key()` is also exposed (pits + tuzdiks + turn, without
  kazans) for future use by the endgame tables, where the positional
  value is independent of stones already captured (brief §5, Phase 3).
  It is not used in Phase 0.

## Consequences

- Changing the seed or the table order invalidates any binary file
  that contains keys. The seed and the order are considered part of
  the format and are versioned.
- 26 KB of tables compete for L1 cache with the rest of the engine; if
  the benchmark flags it, the range of hashed amounts can be reduced
  (e.g., `0..=63` with modulo overflow) at the cost of more collisions.
  This is not done without measuring it.
