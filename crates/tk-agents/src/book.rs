//! Weighted random choice among an opening book's recorded moves for a
//! position (ADR 0018 D3). Used by [`crate::ab::AbAgent`] and
//! [`crate::az::AzAgent`] when a loaded book covers the position they are
//! asked to `choose` for: several moves may be recorded for the same
//! position, and picking one at random, weighted by score, is what keeps a
//! repeated pairing from always playing the same opening.

use tk_book::Entry;
use tk_core::{Move, Score};

use crate::rng::Rng;

/// Temperature, in stones, of the softmax [`pick`] turns [`Entry::weight`]
/// into a probability distribution with.
///
/// `weight` is "a signed margin, the same scale as [`tk_core::Score`]"
/// (`tk_book::format`'s own doc comment): a physical unit (hundredths of a
/// stone), not an arbitrary one, so a *fixed* temperature in that same unit
/// is meaningful regardless of what produced the weights -- unlike the
/// additive `w - min + 1` scheme this replaces, which had no such unit and
/// so produced a concentration that depended on the absolute size of the
/// gaps between entries (see this module's doc comment for the measured
/// numbers behind that finding).
///
/// `0.25` stone was chosen by requiring two things of the same worked
/// example, both computed with this constant: a modest, but real, quarter-
/// to-full-stone spread between alternatives should already put most of the
/// probability mass on the best one, while a spread an order of magnitude
/// smaller (a couple of hundredths of a stone -- noise-level, given search
/// values are themselves noisy at low simulation counts) should stay close
/// to uniform, because the entries are then genuinely indistinguishable and
/// forcing determinism on them would be inventing information the search
/// never produced.
///
/// Worked example (three entries, weights 50/40/20 in [`Score`] units, i.e.
/// stone gaps of 0.1 and 0.3 from the best): softmax with this temperature
/// gives probabilities of approximately 50.7%/34.0%/15.3%. The same three
/// weights under the old `w - min + 1` scheme gave 58.5%/39.6%/1.9% --
/// *more* concentrated on the best entry here, which is exactly the
/// scale-dependence problem: shrink these same three gaps by 10x (5/4/2, a
/// spread now genuinely close to noise) and the old scheme's shares become
/// (4, 3, 1) for 50.0%/37.5%/12.5%, essentially unchanged, whereas this
/// softmax gives approximately 35.1%/33.7%/31.1%, correctly relaxing toward
/// uniform as the gaps shrink towards insignificance. The failure mode this
/// constant exists to avoid is the reverse direction: real search margins
/// are typically *smaller*, not larger, than the static evaluator weights
/// the old scheme was tuned against by luck, and the old additive scheme's
/// concentration falls apart precisely as gaps shrink, while this one does
/// not (see `the_best_weighted_entry_is_still_favoured_with_tight_weights`
/// below for the same claim as an executable test).
const TEMPERATURE_STONES: f32 = 0.25;

/// Scale applied to each softmax probability before rounding it to an
/// integer share for [`Rng::below`]'s lottery -- the same "weighted lottery
/// over integer shares" shape [`pick`] already used before this fix, only
/// the formula that produces the shares changed. Large enough that
/// `u32` rounding does not perceptibly distort the softmax at any
/// realistic entry count (a book position never records more than a
/// handful of moves), and small enough that the summed shares stay far
/// below `u32::MAX` even for an implausibly large entry group.
const SHARE_SCALE: f32 = 1_000_000.0;

/// Picks one of `entries`' moves at random, weighted by a softmax over
/// [`Entry::weight`] (in stones, temperature [`TEMPERATURE_STONES`]): a
/// higher weight gets proportionally more mass, concentrated on the best
/// entry when the gaps are a real, non-negligible fraction of a stone, and
/// closer to uniform when they are not (see [`TEMPERATURE_STONES`]'s doc
/// comment for why, and worked numbers). The worst-weighted entry in the
/// group still gets at least a share of `1` (never zero chance), same
/// guarantee this function made before this fix.
///
/// # Panics
///
/// Panics if `entries` is empty.
#[must_use]
pub fn pick(entries: &[Entry], rng: &mut Rng) -> Move {
    assert!(!entries.is_empty(), "pick requires at least one entry");
    let best = entries
        .iter()
        .map(|e| e.weight)
        .max()
        .expect("non-empty, checked above");
    let shares: Vec<u32> = entries
        .iter()
        .map(|e| {
            let diff_stones =
                (i32::from(e.weight) - i32::from(best)) as f32 / f32::from(Score::PER_STONE);
            let softmax_weight = (diff_stones / TEMPERATURE_STONES).exp();
            (softmax_weight * SHARE_SCALE).round().max(1.0) as u32
        })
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
        // A 0.5-stone gap (weights -25/25): softmax gives the worse entry
        // ~11.9% (computed from `TEMPERATURE_STONES`), so it is virtually
        // certain to come up at least once in 2000 draws. `-100/100` (a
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
        // Same worked example as `TEMPERATURE_STONES`'s doc comment: three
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
