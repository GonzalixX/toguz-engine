//! Weighted random choice among an opening book's recorded moves for a
//! position (ADR 0018 D3). Used by [`crate::ab::AbAgent`] and
//! [`crate::az::AzAgent`] when a loaded book covers the position they are
//! asked to `choose` for: several moves may be recorded for the same
//! position, and picking one at random, weighted by score, is what keeps a
//! repeated pairing from always playing the same opening.

use tk_book::Entry;
use tk_core::Move;

use crate::rng::Rng;

/// Picks one of `entries`' moves at random, weighted so that a higher
/// [`Entry::weight`] gets proportionally more mass; the worst-weighted entry
/// in the group still gets at least a share of `1` (never zero chance).
///
/// # Panics
///
/// Panics if `entries` is empty.
#[must_use]
pub fn pick(entries: &[Entry], rng: &mut Rng) -> Move {
    assert!(!entries.is_empty(), "pick requires at least one entry");
    let min = entries
        .iter()
        .map(|e| e.weight)
        .min()
        .expect("non-empty, checked above");
    let shares: Vec<u32> = entries
        .iter()
        .map(|e| (i32::from(e.weight) - i32::from(min)) as u32 + 1)
        .collect();
    let total: u32 = shares.iter().sum();
    let mut roll = rng.below(total);
    for (entry, share) in entries.iter().zip(shares.iter()) {
        if roll < *share {
            return entry.mv;
        }
        roll -= *share;
    }
    // Unreachable given `total == shares.iter().sum()` and `rng.below(total)`
    // never returning `total` itself; kept as a safe fallback instead of
    // `unreachable!()` so a future rounding tweak cannot turn a benign
    // off-by-one into a library panic.
    entries[entries.len() - 1].mv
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
    fn a_single_entry_is_always_picked() {
        let entries = vec![entry(3, 42)];
        let mut rng = Rng::new(7);
        for _ in 0..20 {
            assert_eq!(pick(&entries, &mut rng), Move::new(3));
        }
    }

    #[test]
    fn the_best_weighted_entry_is_picked_far_more_often() {
        let entries = vec![entry(0, -1000), entry(1, 1000)];
        let mut rng = Rng::new(1);
        let mut best_count = 0;
        for _ in 0..2000 {
            if pick(&entries, &mut rng) == Move::new(1) {
                best_count += 1;
            }
        }
        assert!(
            best_count > 1900,
            "expected the dominant entry to be picked almost always, got {best_count}/2000"
        );
    }

    #[test]
    fn negative_weights_do_not_panic() {
        // The gap between `i16::MIN` and `i16::MAX` is the extreme case for
        // the `i32` arithmetic in `pick`: it must not overflow or panic, even
        // though it makes the worse entry astronomically unlikely to be
        // picked in any realistic number of draws.
        let entries = vec![entry(0, i16::MIN), entry(1, i16::MAX)];
        let mut rng = Rng::new(3);
        for _ in 0..2000 {
            let mv = pick(&entries, &mut rng);
            assert!(mv == Move::new(0) || mv == Move::new(1));
        }
    }

    #[test]
    fn every_entry_can_still_be_picked_with_a_moderate_weight_gap() {
        let entries = vec![entry(0, -100), entry(1, 100)];
        let mut rng = Rng::new(3);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..2000 {
            seen.insert(pick(&entries, &mut rng));
        }
        assert!(seen.contains(&Move::new(0)));
        assert!(seen.contains(&Move::new(1)));
    }

    #[test]
    fn same_seed_picks_the_same_sequence() {
        let entries = vec![entry(0, 5), entry(1, 8), entry(2, 3)];
        let mut rng_a = Rng::new(99);
        let mut rng_b = Rng::new(99);
        let seq_a: Vec<Move> = (0..10).map(|_| pick(&entries, &mut rng_a)).collect();
        let seq_b: Vec<Move> = (0..10).map(|_| pick(&entries, &mut rng_b)).collect();
        assert_eq!(seq_a, seq_b);
    }
}
