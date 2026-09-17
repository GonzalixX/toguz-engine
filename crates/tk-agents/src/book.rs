//! Weighted random choice among an opening book's recorded moves for a
//! position (ADR 0018 D3). Used by [`crate::ab::AbAgent`] and
//! [`crate::az::AzAgent`] when a loaded book covers the position they are
//! asked to `choose` for: several moves may be recorded for the same
//! position, and picking one at random, weighted by score, is what keeps a
//! repeated pairing from always playing the same opening.
//!
//! The *odds* now come from `tk_book::shares`, next to the unit the weights
//! are in; what is left here is the half that needs an RNG -- drawing one
//! move from them, and the reproducibility that goes with it.

use tk_book::Entry;
use tk_core::Move;

use crate::rng::Rng;

/// Picks one of `entries`' moves at random, weighted by a softmax over
/// [`Entry::weight`] at the book's own default temperature
/// (`tk_book::DEFAULT_TEMPERATURE_STONES`): a higher weight gets
/// proportionally more mass, concentrated on the best entry when the gaps
/// are a real, non-negligible fraction of a stone, and closer to uniform
/// when they are not. The worst-weighted entry in the group still gets at
/// least a share of `1` (never zero chance).
///
/// **This is the measured default.** The book's +372,2 Elo was measured with
/// this temperature; [`pick_with_temperature`] exists for a human who wants
/// variety in his own games, not for changing what gets measured.
///
/// # Panics
///
/// Panics if `entries` is empty.
#[must_use]
pub fn pick(entries: &[Entry], rng: &mut Rng) -> Move {
    pick_with_temperature(entries, rng, tk_book::DEFAULT_TEMPERATURE_STONES)
}

/// [`pick`], at a temperature the caller chooses. Higher spreads the choice
/// onto moves the search rated worse; lower concentrates it on the best one.
///
/// The distribution itself is `tk_book::shares`, so what an explorer shows a
/// human and what this draws from are the same numbers and cannot drift
/// apart.
///
/// # Panics
///
/// Panics if `entries` is empty.
#[must_use]
pub fn pick_with_temperature(entries: &[Entry], rng: &mut Rng, temperature_stones: f32) -> Move {
    assert!(!entries.is_empty(), "pick requires at least one entry");
    let shares = tk_book::shares(entries, temperature_stones);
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
        // A 0.5-stone gap (weights -25/25): softmax gives the worse entry
        // ~11.9% (computed from `tk_book::DEFAULT_TEMPERATURE_STONES`), so it
        // is virtually certain to come up once in 2000 draws. `-100/100` (a
        // 2-stone gap) was the original fixture here, but under this
        // module's softmax that gap alone drives the worse entry's share
        // low enough (~0.03%) that seeing it even once in 2000 draws is not
        // reliable -- a smaller, still real gap is the right fixture for
        // "can still be picked", not a bug in the new formula: a 2-stone
        // difference between two book moves genuinely should be rare to
        // play the worse one.
        let entries = vec![entry(0, -25), entry(1, 25)];
        let mut rng = Rng::new(3);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..2000 {
            seen.insert(pick(&entries, &mut rng));
        }
        assert!(seen.contains(&Move::new(0)));
        assert!(seen.contains(&Move::new(1)));
    }

    #[test]
    fn the_best_weighted_entry_is_still_favoured_with_tight_weights() {
        // Same worked example as `tk_book::DEFAULT_TEMPERATURE_STONES`'s
        // doc comment: three
        // entries only 0.1-0.3 stone apart (tight, but a real, non-
        // negligible margin) should still concentrate roughly half the
        // probability mass on the best one. Under the additive
        // `w - min + 1` scheme this replaced, whether that held depended on
        // the absolute scale of the weights, not just their relative gaps
        // (see the same doc comment for a noise-level counterexample where
        // it stopped holding).
        let entries = vec![entry(0, 20), entry(1, 40), entry(2, 50)];
        let mut rng = Rng::new(5);
        let mut best_count = 0;
        for _ in 0..4000 {
            if pick(&entries, &mut rng) == Move::new(2) {
                best_count += 1;
            }
        }
        let observed = f64::from(best_count) / 4000.0;
        assert!(
            (0.40..0.60).contains(&observed),
            "expected the best entry to be picked roughly half the time (softmax predicts \
             ~50.7%), got {observed:.3}"
        );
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
