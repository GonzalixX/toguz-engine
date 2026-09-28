# ADR 0005 — End-of-game semantics, atsyrau, score, and move limit

- **Status:** Accepted, with open questions (see `docs/rules-open-questions.md`, Q2–Q5)
- **Date:** 2026-09-13
- **Phase:** 0

## Current status (2026-09-20)

The end-of-game order (win threshold → atsyrau → empty board → move
limit) and the "kazans as-is, no board distribution" score convention
stand as decided. The 2026-09-13 addendum refines step 2 from "no
stones in own row" to "no legal move at all" and adds
`Termination::Atsyrau` for virtual adjudication outside `make_move`,
plus the rule that stones swept during atsyrau/move-limit adjudication
go to a tuzdik's owner, not to whoever is sweeping — both implemented
and tested, not just proposed. No open item.

## Context

The brief describes three ways a game can end (≥ 82 stones, 81–81,
atsyrau) and asks for a configurable `max_plies` rule and repetition
detection. It does not explicitly state the order in which these are
evaluated, whether the remaining stones are distributed on reaching 82,
or what result a repetition produces. Phase 0's tests fix part of the
answer: "4 games end 88:10 in 11 half-moves" is only possible if the
recorded score is the kazans exactly as they stand at the moment 82 is
reached, without awarding the 64 stones still on the board.

## Decision

After `make_move`, in this order:

1. **Win threshold.** `win_threshold = total_stones / 2 + 1` (82, 50,
   and 26 for 162, 98, and 50 stones). If **either** of the two kazans
   reaches the threshold, the position is terminal. Both are checked
   because, when sowing into the opponent's tuzdik, the opponent gains
   stones during my move. No additional distribution takes place.
2. **Atsyrau.** If the position is not terminal and the player to move
   has no stones in their row, the player who just moved collects into
   their kazan every stone remaining on the board. This is applied
   **inside `make_move`** (mutating the position) so that snapshot-based
   `unmake_move` (ADR 0003) undoes it without extra logic. The board
   ends up empty.
3. **Empty board.** If no stone remains on the board, the position is
   terminal; the result is decided by comparing kazans (81–81 is a
   draw).
4. **Move limit.** If `ply >= max_plies`, the position is terminal and
   is awarded **virtually** (without mutating) to each player based on
   the stones in their own row; the result is decided by comparing
   those sums.

`is_terminal(&self, rs) -> Option<Outcome>` only reads state; it does
not mutate. `Outcome` carries the winner (or draw) and the final score
`(white, black)` exactly as recorded in TKN.

**Repetitions.** `Position` does not store history. A `Game` type
(position + ruleset + move history and Zobrist keys) offers
`repetition_count()`. By default there is **no** draw-by-repetition
rule; `max_plies` is the only firewall against loops. Once question Q5
is resolved, a `repetition_rule` will be added to `Ruleset` without
changing the contract.

## Consequences

- The recorded score of a game ended by threshold does not add up to
  162. Agents that optimize "expected stone margin" (brief §4.2) have
  to decide how to value the stones still on the board at the end; that
  is a Phase 2 decision (evaluation), not the core's. It is recorded
  in Q3.
- Since atsyrau mutates inside `make_move`, the conservation invariant
  holds at all times, and `Position` is always a "consistent" state
  with no "game over" flags.
- The order 1 → 2 means that if a player reaches the threshold and
  simultaneously leaves the opponent with no stones, they do **not**
  also collect the remainder. This is the literal reading of the rules
  (the game has already ended). Phase 0's counts (1,391 and 4) will be
  checked against it; if they do not match, this is revisited and
  documented (ADR 0007).

## Addendum (2026-09-13) — code review

Step 2 is reworded with more precision: "the player to move has **no
legal move at all** (no own pit with stones other than the opponent's
tuzdik)" instead of "has no stones in their row". The difference only
matters when `tuzdik_captures_on_creation = false`: in that case an own
pit can end up with stones trapped forever inside the opponent's tuzdik
(nobody can sow from someone else's tuzdik, and the tuzdik never
releases them), so "empty row" and "no legal move" stop coinciding.

Two consequences, both already implemented and tested:

1. **Virtual atsyrau adjudication outside `make_move`.** `is_terminal(&self, rs) -> Option<Outcome>` also detects, without mutating, the case where a position built from outside (for example a future `from_tkfen`, or any test position) has the player to move with no legal move while stones remain on the board. In that case it is adjudicated with a new `Termination::Atsyrau` variant: all stones on the board go to the stuck player's opponent, except those inside a tuzdik, which go to its owner (see point 2). This is only distinguishable from `BoardEmpty` when the board is **not** empty; if `make_move`'s sweep already emptied the board, `is_terminal` reports `BoardEmpty` as before, because `Position` keeps no memory of *why* it is empty (ADR 0003: no state flags) and the two situations are indistinguishable once the sweep has happened.
2. **Stones trapped in a tuzdik during a sweep.** Both the atsyrau sweep inside `make_move` and the two virtual adjudications of `is_terminal` (`Termination::Atsyrau` and `Termination::MaxPlies`) distribute the board pit by pit: if a pit is inside a tuzdik, its stones go to **its owner**, never to whoever is sweeping nor to the owner of the row where it physically sits. See also the Q2 entry in `docs/rules-open-questions.md`, which documents this convention with its test case.

## Addendum (2026-09-28) — a fifth termination, decided by ADR 0023

This ADR's end-of-game order (threshold, atsyrau, empty board, `max_plies`) is
`Position::is_terminal`'s own order and stays exactly as written: `Position`
still knows no history (ADR 0003), so it still cannot detect a repetition.
ADR 0023 adds a rule *above* this one, at the `Game` level: `Game::outcome`
checks `Position::is_terminal` first (any outcome here other than
`MaxPlies` wins outright) and only then, with `Ruleset::repetition_draw` set,
a third occurrence of the current Zobrist key (`Termination::Repetition`).
The "no repetition rule in the played game" premise this ADR (and Q5) were
written under no longer holds; see ADR 0023 for the closed decision.
