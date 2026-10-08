//! Choosing among an opening book's recorded moves for a position (ADR 0018
//! D3, addendum 2026-10-09). Used by [`crate::ab::AbAgent`] and
//! [`crate::az::AzAgent`] when a loaded book covers the position they are
//! asked to `choose` for.
//!
//! The choice is deterministic: the recorded move with the highest weight.
//! A book weight is the search's completed-Q value of that move (see
//! `tk_book::Entry::weight`), so the best weight is the move the deep search
//! preferred; drawing anything else would be playing a move the book itself
//! rates worse.

use tk_book::Entry;
use tk_core::Move;

/// The move of `entries` with the highest [`Entry::weight`]; on a tie, the
/// first of them in the order given (file order for a slice taken from
/// [`tk_book::Book::moves`]).
///
/// # Panics
///
/// Panics if `entries` is empty.
#[must_use]
pub fn pick(entries: &[Entry]) -> Move {
    assert!(!entries.is_empty(), "pick requires at least one entry");
    let mut best = &entries[0];
    for e in &entries[1..] {
        if e.weight > best.weight {
            best = e;
        }
    }
    best.mv
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(mv: u8, weight: i16) -> Entry {
        Entry {
            key: 0,
            mv: Move::new(mv),
            weight,
        }
    }

    #[test]
    fn a_single_entry_is_picked() {
        assert_eq!(pick(&[entry(3, 42)]), Move::new(3));
    }

    #[test]
    fn the_max_weight_entry_is_picked_wherever_it_sits() {
        let entries = [entry(0, -1000), entry(1, 1000), entry(2, 999)];
        assert_eq!(pick(&entries), Move::new(1));
        let entries = [entry(0, i16::MAX), entry(1, i16::MIN)];
        assert_eq!(pick(&entries), Move::new(0));
    }

    #[test]
    fn ties_go_to_the_first_in_file_order() {
        let entries = [entry(4, 7), entry(2, 7), entry(5, 1)];
        assert_eq!(pick(&entries), Move::new(4));
    }
}
