# ADR 0008 — Concrete decisions for TK-FEN and TKN

- **Status:** Accepted
- **Date:** 2026-09-13
- **Phase:** 0

## Current status (2026-09-20)

TK-FEN and TKN stand as decided. The 2026-09-13 addendum adds
adjudication support (`set_adjudication`/`adjudication`/`winner`) for
games ending by forfeit rather than by rules, plus free-form headers
(`Seed`, `Opening`, `Pair`, ...) written after the known optional ones
in alphabetical order — both required by Phase 1's arena and covered by
round-trip tests. No open item.

## Context

The brief (§2.4) gives the example
`9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 - - w 1` and asks for a
PGN-like format. Some details remain unfixed: which numbering is used
to write the tuzdik index, what "move number" means, how to indicate a
game that does not start from the initial position, and whether the
writer emits kazan annotations. The full specification lives in
`docs/notation.md`; here only the decisions.

## Decision

**TK-FEN** — seven fields separated by spaces:

1. White's pits, `1..P`, comma-separated, in sowing order.
2. Black's pits, `1..P`, after `/`.
3. White's kazan. 4. Black's kazan.
5. White's tuzdik: `-` or the index `1..P` of the pit **in black's row**
   where it sits (same numbering as move notation). 6. Black's tuzdik,
   analogous, on white's row.
7. Turn `w`/`b`. 8. Full move number, starting at 1 (as in chess);
   `ply = 2·(n−1) + (turn == b)`.

The number of pits per side is inferred from the string; the ruleset
does not travel in the FEN. The parser rejects stone sums that do not
match the ruleset it is being interpreted with.

**TKN** — PGN-like text:

- Headers `[Key "value"]`, one per line. Required: `Event`, `White`,
  `Black`, `Ruleset`, `Result`. Recognized optional ones:
  `TimeControl`, `Date`, `Round`, `Score` (final score `88:10`),
  `TKFEN` (initial position other than the standard one),
  `Termination` (`threshold`, `atsyrau`, `max-plies`, `time`,
  `illegal-move`, `crash`, `adjudication`).
- Moves: `N. ab[x] [(k)] cd[x] [(k)]`; `x` = a tuzdik was created;
  `(k)` = the kazan of the player who just moved, after the move.
  Final result `1-0`, `0-1`, `1/2-1/2`, `*`. Comments `{...}` are kept
  as text attached to the preceding move; `;` runs to the end of the
  line and is ignored.
- The writer is deterministic: it always emits `x` when it applies and
  emits `(k)` only if `TknWriteOptions::kazan_annotations` is on (on by
  default, which is what the Kazakh sources use). The parser accepts
  both forms and validates every move against the rules engine, so an
  inconsistent TKN is never silently imported.
- Headers are written in a fixed order (required ones first, then
  optional ones in alphabetical order) so that write → read → write is
  byte-for-byte identical.

## Consequences

- A game with `tuzdik_mandatory = false` is reproducible from TKN
  because the `x` suffix disambiguates it (ADR 0006).
- `Ruleset` is serialized by name in the header; a custom ruleset
  (changed options) will need an additional header once it exists
  (`RulesetOptions`), not yet defined.

## Addendum (2026-09-13)

Phase 1's arena produces games that end by forfeit (illegal move, time,
agent crash): the position is not terminal for the engine but there is
a winner. `Game` gains `set_adjudication(winner, termination)` /
`adjudication()` / `clear_adjudication()` / `winner()` (`termination`
is free-form lowercase kebab-case text, e.g. `illegal-move`, `timeout`,
`crash`, `adjudication`); it is fully ignored, including when writing,
as soon as the position becomes terminal for the engine. `to_tkn`
writes `Result`/`Termination` derived from the adjudication when there
is no `Outcome`, with no `Score` (there is no score to derive from an
adjudication); `from_tkn` reconstructs the adjudication when the final
token is not `*` and the final position is not terminal. The arena also
needs free-form headers (`Seed`, `Opening`, `Pair`, ...) that the reader
already preserved; the writer now emits them too, after the known
optional ones, in alphabetical order by key. Write → read → write
remains byte-for-byte identical, adjudication and free-form headers
included (`tests/notation.rs`).
