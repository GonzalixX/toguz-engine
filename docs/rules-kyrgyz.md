# Rules: toguz korgool (Kyrgyz)

`Ruleset::kyrgyz()` (`crates/tk-core/src/ruleset.rs`) is today, field by
field, a copy of `Ruleset::kazakh()`:

```rust
pub const fn kyrgyz() -> Self {
    Self {
        capture_leaves_one: false,
        ..Self::kazakh()
    }
}
```

The only difference declared in the code is the `capture_leaves_one`
field, and in both rulesets it is `false`. That is why
`Ruleset::kyrgyz() == Ruleset::kazakh()` (test
`kyrgyz_matches_kazakh_until_q6_is_closed` in `ruleset.rs`) and the
perft of `kyrgyz` reproduces exactly the tree of `kazakh` (test
`kyrgyz_matches_kazakh_while_q6_is_open` in `tests/perft.rs`, depths
1–6). All rules in `docs/rules-kazakh.md` apply as they are.

## What would change if `capture_leaves_one = true`

This is the answer to
[Q6](rules-open-questions.md#q6--kyrgyz-rule-one-stone-remains), the
phrase from the English Wikipedia "when capturing stones from a pit, one
stone remains". If it were enabled, in `make_move`
(`crates/tk-core/src/rules.rs`) a capture would leave **one stone** in
the captured pit instead of emptying it completely:

```rust
if rs.capture_leaves_one {
    self.set_pit(last, 1);
    self.add_to_kazan(mover, stones - 1);
} else {
    self.set_pit(last, 0);
    self.add_to_kazan(mover, stones);
}
```

That is, from a pit with `n` (even) stones, `n - 1` would be captured,
not `n`, and the pit would be left with 1 instead of 0. It is already
implemented and tested (test `capture_leaves_one_when_the_option_is_set`
in `rules.rs`); the only thing missing to enable it by default is
documentary confirmation from the federation. The brief suspects that
the original phrase actually describes the sowing rule common to both
rulesets (the first stone returns to the emptied pit,
`docs/rules-kazakh.md` §Sowing), not a distinct capture rule — it has
not been implemented as such without that confirmation.

## Competition format

Under the Kyrgyz ruleset, competition is held under the Swiss system, in
teams of 5 people (2 men, 2 women, 1 coach), over 7 rounds (Kyrgyz
Toguz Korgool federation, `docs/rules-open-questions.md`).

## Notation: why Kyrgyz games are written as `[Ruleset "kazakh"]`

`Game::to_tkn` derives the `Ruleset` header by looking, in the order of
`RULESET_NAMES` (`["kazakh", "kyrgyz", "kozdatu", "bestemshi"]`), for the
first name whose `Ruleset::by_name` is equal **by value** to that of the
game (`crates/tk-core/src/game.rs`, function `ruleset_name`). Since
`Ruleset::kyrgyz() == Ruleset::kazakh()` while Q6 remains open, a game
played with `Ruleset::kyrgyz()` is written with `[Ruleset "kazakh"]`,
not `[Ruleset "kyrgyz"]` — it is the first name that matches, not a
deliberate loss of information. As soon as Q6 is closed with
`capture_leaves_one = true` for Kyrgyz, the two rulesets stop being
equal by value and `to_tkn` will go back to writing
`[Ruleset "kyrgyz"]` for those games without any code change. See
`docs/notation.md` §3.1 and ADR 0008.
