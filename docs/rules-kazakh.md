# Rules: togyzqumalaq (Kazakh)

Rules as implemented by `Ruleset::kazakh()` in
`crates/tk-core/src/rules.rs` and `crates/tk-core/src/ruleset.rs` (brief
§2.1, ADR 0002, ADR 0005, ADR 0006). Every point that depends on an
ambiguous source links to its entry in `docs/rules-open-questions.md`.

## Board and starting position

Two rows of 9 pits (`pits_per_side = 9`), one per player, plus a kazan
("cauldron") per player next to the opponent's row. `Position::initial`
fills each pit with 9 stones (`initial_stones`), 162 in total
(`Ruleset::total_stones`), kazans at zero, White to move, `ply = 0`.

## Sowing

`Position::make_move` empties the source pit (which cannot be the
opponent's tuzdik) and distributes its stones counter-clockwise, one per
pit, starting with the pit just emptied:

- **One-stone exception.** If the source pit had exactly 1 stone, that
  stone goes to the **next** pit and the source is left empty (it does
  not sow itself). Implemented in `make_move`: `start = src + 1` when
  `n == 1`, `start = src` in any other case.
- **Full laps.** With `n ≥ 18` stones (the complete ring of
  `2 · pits_per_side` pits), the sowing distributes `n / 18` stones to
  **all** pits of the ring (`laps`) and one extra stone to the first
  `n % 18` pits from the source (`rem`), including the source pit itself
  and any tuzdik the lap passes through. A tuzdik is never skipped: every
  time the lap passes over it, its share is diverted directly to its
  owner's kazan instead of accumulating in the pit (tests
  `a_full_lap_refills_the_source_and_feeds_a_tuzdik` and
  `a_sowing_of_more_than_one_lap_still_feeds_two_live_tuzdiks` in
  `crates/tk-core/src/rules.rs`).

## Capture

If the last stone sown lands in a pit **belonging to the opponent** (not
a tuzdik) and that pit ends up with an **even** number of stones, all of
those stones pass to the mover's kazan and the pit is set to zero. A
player's own pits are never captured, whether even or odd.

## Tuzdik

If the last stone lands in an opponent's pit (not a tuzdik) that ends up
with exactly `tuzdik_target_count` stones (3 by default), that pit can
become the tuzdik of the player who sowed, unless one of the three
prohibitions is violated:

1. **One per player for the whole game** (`self.tuzdik[mover] != 0`
   prevents it).
2. **The last pit of the opponent's row can never be a tuzdik**
   (`forbid_last_pit_tuzdik = true`; in the full game this is the ninth
   pit —
   [Q8](rules-open-questions.md#q8--ninth-pit-in-reduced-variants)).
3. **It cannot be symmetric to the opponent's tuzdik**: if the opponent
   has their tuzdik in pit `k` of my row, I cannot create mine in pit `k`
   of theirs (`forbid_symmetric_tuzdik = true`).

If `tuzdik_mandatory = true` (the default), the conversion is automatic
when the conditions are met —
[Q1](rules-open-questions.md#q1--mandatory-or-optional-tuzdik-conversion).
With `false`, `legal_moves` generates two moves from the same source:
create the tuzdik (`Move::new`) or decline it (`Move::declining`, suffix
absent in the notation, ADR 0006); declining does not cancel a capture
that would apply separately if the pit ends up with an even number of
stones other than 3 (test
`declining_a_tuzdik_still_captures_when_the_pit_is_even`).

**Full lap over the destination pit.** Only the number of stones in the
pit after the whole sowing finishes matters, not whether the lap passed
over it more than once —
[Q7](rules-open-questions.md#q7--tuzdik-with-a-full-lap).

**Effect.** A tuzdik is never skipped during sowing: any stone that lands
on it goes directly to its owner's kazan, never accumulating in the pit.
It cannot be used as a source pit (`legal_moves` excludes the opponent's
tuzdik). **Capture of the 3 stones on creation:** with
`tuzdik_captures_on_creation = true` (default value), the stones that
triggered the creation also pass to the new owner's kazan at the same
instant —
[Q2](rules-open-questions.md#q2--capture-of-the-3-stones-when-creating-the-tuzdik).
With `false`, those stones stay in the pit forever (no one can sow from
another player's tuzdik and a tuzdik never empties on its own); if that
pit has to be distributed in a later sweep (atsyrau or `max_plies`), it
always goes to its owner, never to whoever sweeps or to the owner of the
row where it physically sits (see the addendum to Q2 and to ADR 0005).

## Atsyrau

If the player to move has no legal move left (no own pit with stones
that is not the opponent's tuzdik) while stones remain on the board, the
player who **just moved** collects into their kazan everything left on
the board, except for stones parked in an opponent's tuzdik, which go to
its owner. Two paths, same outcome:

- **Inside `make_move`** (ADR 0005 step 2): the sweep mutates the
  position immediately after the move that leaves the opponent without a
  move, so `unmake_move` (a complete snapshot, ADR 0003) undoes it
  without any additional logic. The board is left empty.
- **Virtual adjudication in `is_terminal`** (addendum to ADR 0005): a
  position built from outside `make_move` (for example a future
  `from_tkfen`) that is already stuck is detected without mutating
  anything, and is assigned the `Termination::Atsyrau` variant.

The two situations are indistinguishable once the sweep in `make_move`
has already emptied the board: `Position` does not store any flag for
"why" it is empty (ADR 0003), so `is_terminal` reports `BoardEmpty` in
that case, not `Atsyrau`.

## End of game and check order

`Position::is_terminal` evaluates, in this fixed order (ADR 0005),
without ever mutating the position:

1. **Win threshold.** `win_threshold = total_stones / 2 + 1` (82 for 162
   stones). **Both** kazans are checked, because a sowing can make the
   opponent win during my own move (by sowing onto their tuzdik). If it
   is reached, `Termination::Threshold` applies and nothing else is
   distributed, even if the move would also have left the opponent
   without moves
   ([Q4](rules-open-questions.md#q4--threshold--atsyrau-order)).
2. **Atsyrau** (virtual adjudication, see above): only if stones still
   remain on the board. `Termination::Atsyrau`.
3. **Empty board.** If no stones remain, `Termination::BoardEmpty`; the
   result compares the kazans as they stand (82:80, 81:81 a draw, etc.).
4. **Ply limit.** If `ply >= max_plies`
   ([Q5](rules-open-questions.md#q5--repetitions-cycles-and-ply-limit)),
   `Termination::MaxPlies`: each pit is adjudicated **virtually**
   (without mutating) to its row owner, or to the tuzdik owner if the
   pit is inside one.

## Score

`Outcome::score` is always `(White, Black)`. For `Threshold` it is the
kazans as they stand at the moment the threshold is reached — they do
not necessarily add up to `total_stones`, because the stones left on the
board are not distributed
([Q3](rules-open-questions.md#q3--score-when-the-threshold-is-reached)).
For `BoardEmpty`, `Atsyrau` and `MaxPlies` they do add up to the total,
because all three terminations distribute (actually or virtually) the
whole board.

## Table of `Ruleset` fields (values in `kazakh()`)

| Field | Value in `kazakh()` | Meaning |
| --- | --- | --- |
| `pits_per_side` | `9` | Pits per row. |
| `initial_stones` | `9` | Stones per pit at the start. |
| `tuzdik_enabled` | `true` | The tuzdik exists under this ruleset. |
| `tuzdik_mandatory` | `true` | Mandatory if the conditions are met ([Q1](rules-open-questions.md#q1--mandatory-or-optional-tuzdik-conversion)). |
| `tuzdik_target_count` | `3` | Stones the destination pit must have. |
| `forbid_last_pit_tuzdik` | `true` | The last pit of the opponent's row is never a tuzdik. |
| `forbid_symmetric_tuzdik` | `true` | The tuzdik symmetric to the opponent's is forbidden. |
| `tuzdik_captures_on_creation` | `true` | The stones that create the tuzdik go to the new owner's kazan ([Q2](rules-open-questions.md#q2--capture-of-the-3-stones-when-creating-the-tuzdik)). |
| `capture_leaves_one` | `false` | A capture empties the whole pit, it does not leave any stone behind ([Q6](rules-open-questions.md#q6--kyrgyz-rule-one-stone-remains)). |
| `max_plies` | `500` | Ply limit before adjudicating by rows ([Q5](rules-open-questions.md#q5--repetitions-cycles-and-ply-limit)). |

## Arithmetic verification of the opening (brief §2.4)

From the starting position (9 stones per pit), moving own pit `i`
(`i = 1..9`) sows its 9 stones, leaving the first one in `i` and the
remaining 8 in `i+1 … i+8` (numbering within the mover's row, wrapping
into the opponent's row): the last one lands in `i+8`.

- For `i = 2..9`, `i+8` lands in a **rival** pit that had 9 stones and
  becomes **10** (even) → a capture of exactly **10** stones.
- For `i = 1`, `i+8 = 9` lands in the mover's **own** pit 9, which ends
  up with 2 stones: no capture (own pits are never captured).

That is why there are exactly 9 legal moves in the opening, eight of
them capture exactly 10 stones, and move `19` captures none. Verified by
the test `opening_move_count_and_captures` in
`crates/tk-core/src/rules.rs` and by perft
(`docs/adr/0007-verificacion-por-perft.md`, addendum): `perft(1) = 9`,
`perft(2) = 73 = 9 + 8·8` (each of the eight capturing moves leaves the
opponent with exactly 8 sources that have stones).

## The four rulesets

| Ruleset | Pits/row | Stones/pit | Total | Tuzdik | Win threshold |
| --- | --- | --- | --- | --- | --- |
| `kazakh` (togyzqumalaq) | 9 | 9 | 162 | yes | 82 |
| `kyrgyz` (toguz korgool) | 9 | 9 | 162 | yes | 82 |
| `kozdatu` | 7 | 7 | 98 | yes | 50 |
| `bestemshi` | 5 | 5 | 50 | no | 26 |

`kyrgyz` is documented separately in `docs/rules-kyrgyz.md`. `kozdatu` is
`kazakh()` with `pits_per_side = initial_stones = 7` and the rest of the
fields unchanged (including the tuzdik). `bestemshi` additionally sets
`tuzdik_enabled = false`; it has no tuzdik at all, so the tuzdik
sections and their prohibitions do not apply.
