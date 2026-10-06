# ADR 0023 — Draw by threefold repetition

- **Status:** Accepted (2026-09-27)
- **Closes:** `docs/rules-open-questions.md` Q5 (the repetition half; the
  500 half-move cap stays as a backstop).
- **Decided by:** Gonza, 2026-09-27: "use the rules of the game; if they
  are not clear, the most universal or widespread form, or one that allows
  playing both ways without harming training or the final model". The
  coordinator chose the form below under that mandate.

## Context

Until now the played game had no repetition rule: a cycle ran until
`max_plies = 500` and was adjudicated row by row (Q5). The only evidence
found (Q5 addendum of 2026-09-19) is secondary but consistent: the Mind
Sports Olympiad rules (§1.5.5) and toguzkumalak.com both describe a draw
when the same position has appeared three times and a player claims it.
No primary source (WTF, Kyrgyz federation) contradicts it; none states it
either.

Two further facts shape the decision:

- **Kazans never decrease**, so a position can only recur inside a
  capture-free stretch. Repetitions are rare: 7 of ≈164 000 recorded
  arena games ended at `max_plies`, the only termination a cycle can
  produce today. The rule is about correctness, not Elo.
- **The tablebases already score a cycle with no forced escape as a draw**
  (ADR 0014 D4). The played game and the endgame tables disagreed; with
  this rule they agree.

## Decision

1. **The rule.** A game is drawn when the current position (same board,
   kazans, tuzdiks and side to move, i.e. the same Zobrist key) has
   occurred for the third time. The draw is **automatic**: between engines
   a claimable draw is always claimed by whichever side it favours, so the
   claim adds nothing but a protocol message. It is checked after the
   rules-engine terminations (threshold, atsyrau, empty board) and before
   `max_plies`: a move that ends the game on the board takes precedence.
   The score recorded is the kazans as they stand; the winner is `Draw`.
2. **Where it lives.** `Position` stays history-free (ADR 0003). The rule
   belongs to `Game`, which already stores every key: `Game::outcome`
   reports `Termination::Repetition`. Every referee (arena, self-play, TKP
   server, `tk-play`) ends games through `Game`.
3. **Both ways of playing.** `Ruleset::repetition_draw: bool`, `true` for
   every built-in rule set. With `false` the game behaves exactly as
   before this ADR (cycles run to `max_plies`), for opponents or servers
   that do not apply the rule (PlayStrategy, ADR 0020, does not). TKP
   exposes it as the engine option `RepetitionDraw` (default `true`).
4. **Search.** Agents receive the game's history as Zobrist keys, not only
   the position (`Agent::choose` gains a `history: &[u64]` argument: the
   keys of the positions before `pos` that can still recur, i.e. those
   since the last capture -- oldest first, empty right after one, since
   kazans never decrease and so make every earlier position unreachable;
   `Game::history` is the canonical source). Inside a search, a position
   whose key already occurs in the history or earlier on the
   current path is scored as a draw, the universal engine convention
   (chess engines and Leela Chess Zero): if repeating once is the best
   either side can do, it can repeat again. This is a heuristic inside the
   search, not the rule; the rule is the threefold of D1. The MCTS-Solver
   does not treat such a draw as a proof, so a proven value never depends
   on the path. With `repetition_draw = false` the search does neither.
5. **`max_plies` stays** at 500, as the backstop for long capture-free
   play without an exact threefold repetition.

## Consequences

- Training data: self-play games ended by repetition carry `z = 0`. No
  on-disk format changes (`.tksp`, `.tkn` gain only a new `Termination`
  token, `repetition`).
- Perft and the brief §5 histograms are untouched: they enumerate
  `Position`s, which have no history.
- A search result can now depend on the history passed in, which the
  arena, self-play and TKP (`position … moves …`) all have. Callers that
  only have a position pass an empty history.

## Addendum (2026-09-28) — `ProcessAgent` cannot forward history over TKP

`tk_protocol::client::ProcessAgent` (the in-process `Agent` that drives an
external `tk-engine`-or-compatible process, used by the arena's `tkp:`
agent spec and by `apps/tk-play`'s analysis mode) accepts D4's `history:
&[u64]` argument but does not send it: `ProcessAgent::choose`/
`choose_watched` always send `position tkfen <fen>` for the position
itself, never `moves`, so there is no TKP message this could ride on
without extending the protocol (a wire-format change, consulted rather
than made in this ADR). `apps/tk-play/src/analyse.rs` always passes `&[]`
to it for exactly this reason, rather than replaying a `tk_core::Game`
whose `history()` nothing downstream would read.

This is not a gap in the *rule*: a remote engine driven through
`tk_protocol::server::serve` with its own real `position … moves …` (the
arena's TKP referee path, and `tk-engine` itself) still reconstructs a
correct key history independently, on the server side, regardless of
what `ProcessAgent` on the client side does or does not forward. The gap
is specific to the search-side *heuristic* (D4) when a caller reaches an
engine only through `ProcessAgent`: such a caller's own repetition
awareness, if any, has to come from the rule itself (the position it
sends already reflects a threefold-repeated key drawing the game before
any further search would matter) rather than from the heuristic inside
that remote search.

## Addendum (2026-10-06) — in-tree repetitions: the parity of D4's ancestor walk

The roadmap §5 bug found on 2026-09-28 is fixed. `RepetitionAncestors::new`
(`crates/tk-search/src/mcts/node.rs`) recorded the ancestors at even distance
from the node being expanded, but it is queried with that node's prospective
children, one ply later. `Position::zobrist` hashes the side to move, so none
of those entries could ever match. D4's heuristic only fired against `history`,
and against the tree root when the root sat at odd distance. The walk now
records the odd-distance ancestors, which have the child's side to move,
including the tree root or a Gumbel sub-arena's forest root. The kazan-sum stop
and the `root_sum` guard on the hand-off into `history` are unchanged.
Alpha-beta's `KeyStack` (`crates/tk-search/src/repetition.rs`) had no such
off-by-one.

**Reach.** A capture-free in-tree repetition is rare in kazakh. Exhaustive
enumeration found no 4- or 6-ply cycle with up to 9 stones on the board and no
8-ply cycle with up to 7 (the `#[ignore]`d test
`no_short_capture_free_cycles_exist_with_few_stones`); the shortest found is 18
plies with two stones. Only 3 of the 85 golden search
cases met one (`fresh/bestemshi/ply140/n2000/o0..o2`), and their hashes were
recomputed on this date. No strength measurement: this is a correctness fix of
D4's decided behaviour, not a tunable, so there is no switch to A/B
(ADR 0021 D7).

**Tests.** The new tests in `crates/tk-search/src/mcts/tests.rs` fail on the
old parity:
- a hand-built 18-ply cycle checked at odd distance;
- a capture stopping the walk;
- a plain search and a Gumbel search whose tree stops at a repetition 18-19
  plies deep.
