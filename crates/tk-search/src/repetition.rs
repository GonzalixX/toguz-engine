//! Shared in-search repetition detection (ADR 0023 D4).
//!
//! The threefold-repetition *rule* lives in `tk_core::Game::outcome`, which
//! knows the whole game history; a search only ever sees one position plus
//! the keys that came before it. [`KeyStack`] is the common heuristic every
//! search (alpha-beta, MCTS) applies on top of that: a position whose key
//! already occurred in the caller's history or earlier on the current search
//! path is scored as a draw, the universal engine convention (chess engines
//! and Leela Chess Zero both do this) -- it is not a proof, only a
//! reasonable default when repeating is the best either side can do.

use tk_core::{Color, Position};

/// Sum of both kazans: strictly increasing across a capture, unchanged
/// otherwise. Used to bound how far back a repetition can be found, since a
/// capture makes every earlier position unreachable (kazans never decrease).
#[must_use]
pub fn kazan_sum(pos: &Position) -> u16 {
    u16::from(pos.kazan(Color::White)) + u16::from(pos.kazan(Color::Black))
}

/// The stack of Zobrist keys (with the kazan sum at each) that make up the
/// current search path, seeded from the game history passed to the agent.
///
/// Seeded with `history` plus the root key (`KeyStack::new`), then pushed and
/// popped alongside the kazan sum of every position the search actually
/// descends into (`KeyStack::push`/`KeyStack::pop`). The root itself is
/// never checked for repetition through this stack: a search only ever calls
/// [`KeyStack::is_repetition`] for a *child* of the root or deeper (ADR 0023
/// D4's "the root is never a repetition draw by itself").
#[derive(Debug, Clone)]
pub struct KeyStack {
    /// `(key, kazan_sum)` for every position from the oldest history entry
    /// down to the deepest position currently on the search path.
    entries: Vec<(u64, u16)>,
}

impl Default for KeyStack {
    /// An empty stack that matches nothing: a placeholder before the first
    /// real [`KeyStack::new`] of a search.
    fn default() -> Self {
        KeyStack {
            entries: Vec::new(),
        }
    }
}

impl KeyStack {
    /// Seeds a stack from `history` (oldest first, as returned by
    /// [`tk_core::Game::history`]) and `root`, the position the search
    /// starts from.
    ///
    /// Every history entry shares `root`'s kazan sum by construction of
    /// [`tk_core::Game::history`] (it only ever returns keys since the last
    /// capture), so the sum is computed once from `root` and reused for all
    /// of them.
    #[must_use]
    pub fn new(history: &[u64], root: &Position) -> Self {
        let sum = kazan_sum(root);
        let mut entries = Vec::with_capacity(history.len() + 1);
        entries.extend(history.iter().map(|&key| (key, sum)));
        entries.push((root.zobrist(), sum));
        KeyStack { entries }
    }

    /// Pushes the position the search just descended into.
    pub fn push(&mut self, key: u64, kazan_sum: u16) {
        self.entries.push((key, kazan_sum));
    }

    /// Pops the position pushed by the matching [`KeyStack::push`].
    pub fn pop(&mut self) {
        self.entries.pop();
    }

    /// Whether `key` (at `kazan_sum`) already occurred earlier on this stack:
    /// in the caller's history, or earlier on the current search path.
    ///
    /// `key` is assumed to belong to a position exactly one real ply deeper
    /// than the top of the stack (`self.entries.last()`), the only way this
    /// is ever called (a prospective child, not yet pushed): every real move
    /// flips side to move (`tk_core::Position::zobrist` hashes it in, ADR
    /// 0004), so only an ancestor an *even* number of plies back can ever
    /// share `key` (ADR 0023 D4). The top of the stack itself (one ply
    /// back, the opposite side) is therefore always skipped, and every
    /// entry after that is stepped over two at a time instead of one --
    /// roughly halving the work this does.
    ///
    /// Stops as soon as a checked entry's kazan sum differs from
    /// `kazan_sum`: a capture happened between that entry and now, so
    /// nothing before it can still recur.
    #[must_use]
    pub fn is_repetition(&self, key: u64, kazan_sum: u16) -> bool {
        let len = self.entries.len();
        if len < 2 {
            return false;
        }
        let mut i = len - 2;
        loop {
            let (k, s) = self.entries[i];
            if s != kazan_sum {
                return false;
            }
            if k == key {
                return true;
            }
            if i < 2 {
                return false;
            }
            i -= 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_core::Ruleset;

    #[test]
    fn empty_or_single_entry_stacks_match_nothing() {
        // A query always represents a position one real ply deeper than the
        // stack's own top, so it takes at least two entries (something at
        // two plies back, the nearest possible same-side match) before
        // anything can ever be found.
        let root = Position::initial(&Ruleset::kazakh());
        let empty = KeyStack::default();
        assert!(!empty.is_repetition(root.zobrist(), kazan_sum(&root)));

        let one = KeyStack::new(&[], &root);
        assert!(!one.is_repetition(root.zobrist(), kazan_sum(&root)));
        assert!(!one.is_repetition(12345, kazan_sum(&root)));
    }

    #[test]
    fn a_key_two_plies_back_on_the_path_is_a_repetition() {
        let root = Position::initial(&Ruleset::kazakh());
        let mut stack = KeyStack::new(&[], &root);
        // `root` (the only entry so far) sits one ply back once `500` is
        // pushed; `root`'s own key is therefore the nearest possible
        // same-side match for a query representing the position one more
        // ply past `500`.
        stack.push(500, kazan_sum(&root));
        assert!(stack.is_repetition(root.zobrist(), kazan_sum(&root)));
        // One ply back (`500` itself, the opposite side) is never a match,
        // even queried directly.
        assert!(!stack.is_repetition(500, kazan_sum(&root)));
        stack.pop();
        // With `500` gone, `root` is one ply back again (opposite side):
        // no same-side entry remains.
        assert!(!stack.is_repetition(root.zobrist(), kazan_sum(&root)));
    }

    #[test]
    fn a_key_from_history_two_plies_back_is_a_repetition() {
        let root = Position::initial(&Ruleset::kazakh());
        // `history = [42, 43]` (oldest first), then `root`: `root` itself
        // is one ply back from a query one ply past `root`, so `43` (the
        // entry right before `root`, two plies back) is the nearest
        // possible same-side match, not `42` (three plies back).
        let stack = KeyStack::new(&[42, 43], &root);
        assert!(stack.is_repetition(43, kazan_sum(&root)));
        assert!(!stack.is_repetition(42, kazan_sum(&root)));
    }

    #[test]
    fn a_different_kazan_sum_stops_the_scan() {
        let root = Position::initial(&Ruleset::kazakh());
        let mut stack = KeyStack::new(&[7, 8], &root);
        // A capture happened: the pushed entry's kazan sum is higher than
        // history's own, so scanning for it at the post-capture sum must
        // stop (and find nothing) once it reaches `8`, the nearest entry at
        // the old, lower sum.
        stack.push(100, kazan_sum(&root) + 2);
        assert!(!stack.is_repetition(7, kazan_sum(&root) + 2));
        // `9`, at the pushed entry's own (higher) sum, two plies back from a
        // query past `9` itself, is found normally.
        stack.push(9, kazan_sum(&root) + 2);
        assert!(stack.is_repetition(100, kazan_sum(&root) + 2));
    }

    #[test]
    fn push_and_pop_are_balanced() {
        let root = Position::initial(&Ruleset::kazakh());
        let mut stack = KeyStack::new(&[1, 2], &root);
        stack.push(3, kazan_sum(&root));
        stack.push(4, kazan_sum(&root));
        stack.pop();
        stack.pop();
        // Back to `[1, 2, root]`: two plies back from a query past `root`
        // is `2`.
        assert!(stack.is_repetition(2, kazan_sum(&root)));
        assert!(!stack.is_repetition(3, kazan_sum(&root)));
        assert!(!stack.is_repetition(4, kazan_sum(&root)));
    }

    /// The optimisation this module's own doc comment on
    /// [`KeyStack::is_repetition`] describes (only an even ply-distance
    /// ancestor is ever checked) must not produce a false positive for a
    /// coincidental key match at an *odd* distance (the opposite side to
    /// move): real Zobrist keys always differ there (side is hashed in,
    /// ADR 0004), but nothing stops two unrelated `u64`s from colliding in a
    /// unit test that hands them in by hand.
    #[test]
    fn an_odd_distance_match_is_never_a_repetition() {
        let root = Position::initial(&Ruleset::kazakh());
        let mut stack = KeyStack::new(&[], &root);
        stack.push(11, kazan_sum(&root));
        stack.push(22, kazan_sum(&root));
        // One ply back from a query past `22` is `22` itself; three plies
        // back is `root`. Neither is ever checked.
        assert!(!stack.is_repetition(22, kazan_sum(&root)));
        assert!(!stack.is_repetition(root.zobrist(), kazan_sum(&root)));
        // Two plies back, `11`, is the only one that can match.
        assert!(stack.is_repetition(11, kazan_sum(&root)));
    }
}
