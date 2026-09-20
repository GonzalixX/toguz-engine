# ADR 0007 — Shambayev's perft as an executable specification; what to do if it does not match

- **Status:** Accepted
- **Date:** 2026-09-13
- **Phase:** 0

## Current status (2026-09-20)

The protocol for a discrepancy (never patch the code, try configuration
alternatives, stop and consult) was never triggered: the 2026-09-13
addendum records perft depths 1-11 for `kazakh` matching Shambayev's
figures exactly, including the 1,391 short games and the 4 with score
88:10 — Q2 (`tuzdik_captures_on_creation = true`) confirmed
empirically, Q4 (threshold/atsyrau order) left unexercised at this
depth. Kozdatu and Bestemshi figures are self-generated, with no
external reference. Closed, no open item.

## Context

The only external verification numbers we have are Yernar Shambayev's
(brief §5, Phase 0): perft leaf counts 1–11 from togyzqumalaq's initial
position, 1,391 games ending in exactly 11 half-moves, and 4 of them
with an 88:10 score. These are third-party figures with no public code;
a discrepancy could come from our generator or from a differing rules
nuance.

## Definitions we adopt

- `perft(n)` = number of legal sequences of exactly `n` half-moves. A
  terminal position has no children: a game that ends at half-move
  `k < n` contributes 0 to `perft(n)`; one that ends exactly at
  half-move `n` contributes 1.
- `perft` also collects, over the same traversal, a histogram of games
  ended per half-move and a histogram of final scores. That yields the
  "1,391" and "4 with 88:10" counts without a separate traversal.
- We have already checked by hand that `perft(1) = 9` and
  `perft(2) = 73` (9 + 8·8: every move `2..9` captures 10 stones from
  the opponent pit it lands in and leaves the opponent with 8 sources).
  The code checks the rest.

## Protocol for a discrepancy

1. **The code is not touched to make it match.** The depth at which the
   discrepancy appears and the difference are recorded.
2. Which ruleset options might explain it are enumerated (order of the
   lists in `docs/rules-open-questions.md`): capturing the 3 stones on
   tuzdik creation, threshold/atsyrau order, tuzdik mandatoriness,
   tuzdik restrictions, treatment of the ninth pit.
3. Perft is recomputed with each alternative **via configuration**,
   never by editing the code. If one alternative matches at every
   depth, it is proposed as the default and documented here in an
   addendum with the evidence.
4. If none matches, work stops and the project's author is consulted
   before continuing.

## Execution

- Depths 1–8 in `cargo test` (CI): ~28 M nodes, on the order of
  seconds.
- Depths 9–11 in `#[ignore]` tests and in `tk-tools perft --depth 11`,
  which splits the ply-2 subtrees across threads with `rayon` (≈
  16 · 10⁹ nodes; at 20 M/s per core and 16 threads, on the order of a
  minute).
- For kozdatu and bestemshi there are no external figures: our own are
  generated down to the depth that runs in under a second, frozen as a
  regression test, and labeled "self-generated, no external
  verification".

## Consequences

- The move generator is validated against an independent
  implementation (Shambayev's) up to 14.8 · 10⁹ leaves. It does not
  cover positions with a tuzdik in unusual pits or long endgames; the
  invariant tests and fuzzing exist for that.
- The reduced-variant figures are regression-only; bestemshi's
  retrograde analysis (Phase 3) will be the first real external
  verification of those variants.

## Addendum (2026-09-13) — Result: everything matches with the default configuration

Run with `tk-tools perft --ruleset kazakh --depth 11` in release mode
(16 threads, Windows 11 / MSVC, Rust 1.98.1) on `Ruleset::kazakh()`'s
default configuration: `tuzdik_mandatory = true`,
`tuzdik_captures_on_creation = true` (Q2), threshold before atsyrau
(Q4), `forbid_last_pit_tuzdik = true`, `forbid_symmetric_tuzdik = true`.

| Half-moves | Leaves obtained | Shambayev | |
| ---: | ---: | ---: | :--- |
| 1 | 9 | 9 | ✔ |
| 2 | 73 | 73 | ✔ |
| 3 | 613 | 613 | ✔ |
| 4 | 5,199 | 5,199 | ✔ |
| 5 | 43,184 | 43,184 | ✔ |
| 6 | 360,035 | 360,035 | ✔ |
| 7 | 3,003,052 | 3,003,052 | ✔ |
| 8 | 25,166,174 | 25,166,174 | ✔ |
| 9 | 210,521,787 | 210,521,787 | ✔ |
| 10 | 1,766,804,407 | 1,766,804,407 | ✔ |
| 11 | 14,811,651,049 | 14,811,651,049 | ✔ |

Depth 11 completes in 10.1 s (≈ 1.47 · 10⁹ leaves/s with 16 threads);
with histograms, 66.7 s and 16,817,555,583 positions visited.

**Short games.** No game ends before half-move 11; at 11, **1,391**
end, all by threshold. Score breakdown:

| Score | Games | | Score | Games |
| --- | ---: | --- | --- | ---: |
| 82:10 | 690 | | 82:24 | 4 |
| 82:12 | 61 | | 84:10 | 153 |
| 82:13 | 5 | | 84:20 | 44 |
| 82:14 | 14 | | 86:10 | 30 |
| 82:15 | 6 | | 86:20 | 4 |
| 82:16 | 18 | | **88:10** | **4** |
| 82:17 | 1 | | | |
| 82:20 | 273 | | | |
| 82:22 | 67 | | | |
| 82:23 | 17 | | | |

This matches both criteria from the brief (1,391 and 4 with 88:10). No
need arose to try alternative configurations: **Q2 is empirically
confirmed** (`tuzdik_captures_on_creation = true`) and **Q4 is not
exercised** in these 11 half-moves (no game ends by atsyrau), so the
threshold/atsyrau order remains without external verification. The
scores confirm the Q3 reading: the recorded score is the kazans as-is
and does not add up to 162.

**Reduced variants** (self-generated, no external verification):

| Half-moves | Kozdatu (7×7) | Bestemshi (5×5) |
| ---: | ---: | ---: |
| 1 | 7 | 5 |
| 2 | 43 | 21 |
| 3 | 274 | 91 |
| 4 | 1,775 | 407 |
| 5 | 11,158 | 1,761 |
| 6 | 70,797 | 7,782 |
| 7 | 447,649 | 34,285 |
| 8 | 2,857,234 | 153,588 |
| 9 | 18,157,320 | 685,630 |
| 10 | 116,107,644 | 3,084,201 |
| 11 | 740,155,204 | 13,861,250 |
| 12 | 4,737,283,466 | 62,304,736 |
| 13 | — | 279,934,773 |
| 14 | — | 1,252,958,921 |
