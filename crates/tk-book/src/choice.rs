//! Turning the weights recorded for a position into the odds of each move
//! being the one played.
//!
//! The *lottery* itself -- drawing one move at random -- stays where it
//! always was, in `tk_agents::book`, because it needs an RNG and a policy
//! about reproducibility. What lives here is only the arithmetic before it:
//! weights, in the unit this crate defines them in (hundredths of a stone,
//! see [`crate::Entry::weight`]), become a probability distribution at a
//! given temperature. It is here rather than in the agent because the unit
//! is this crate's own contract, and because two very different callers have
//! to agree on it to the last decimal: the engine, which plays the move, and
//! `tk-play`'s book explorer, which tells the human player how likely each move was.
//! Two copies of one formula would eventually disagree, and the explorer's
//! whole purpose is to be believed.

use tk_core::Score;

use crate::Entry;

/// Temperature, in stones, of the softmax the engine uses by default.
///
/// **This is a measured default.** The book passed its SPRT (+372,2 Elo)
/// with this value, so changing it changes a measured strength and would
/// have to be measured again. Widening the choice for a human's own games is
/// what [`VARIED_TEMPERATURE_STONES`] is for, and it is opt-in.
///
/// `weight` is "a signed margin, the same scale as [`tk_core::Score`]"
/// (`crate::format`'s own doc comment): a physical unit, not an arbitrary
/// one, so a *fixed* temperature in that same unit is meaningful regardless
/// of what produced the weights.
///
/// `0.25` stone was chosen by requiring two things of the same worked
/// example: a modest but real quarter-to-full-stone spread between
/// alternatives should already put most of the probability mass on the best
/// one, while a spread an order of magnitude smaller (a couple of hundredths
/// of a stone -- noise level, given search values are themselves noisy at low
/// simulation counts) should stay close to uniform, because the entries are
/// then genuinely indistinguishable and forcing determinism on them would be
/// inventing information the search never produced.
///
/// Worked example (three entries, weights 50/40/20, i.e. stone gaps of 0.1
/// and 0.3 from the best): approximately 50.7%/34.0%/15.3%.
pub const DEFAULT_TEMPERATURE_STONES: f32 = 0.25;

/// Temperature for "play a different opening for once", ten times the
/// default and **never the default itself**.
///
/// It exists because at [`DEFAULT_TEMPERATURE_STONES`] a book whose recorded
/// moves are whole stones apart is deterministic in practice -- the second
/// choice comes up once in a few hundred thousand games -- so a human who
/// plays the same configuration twice sees the same opening twice and
/// reasonably concludes the variety is not there. It is not: the numbers say
/// so, and this is the knob that makes it real when it is wanted.
///
/// The value is set by what the actual champion book looks like: its three
/// recorded first moves are about 3.1 and 9.7 stones apart, and at this
/// temperature that becomes roughly 77%/22%/2% instead of
/// 99.9995%/0.0003%/0.0001%. Anything much smaller would not change what
/// happens; anything much larger would start playing the third choice, which
/// the search rates nearly ten stones worse, as often as not.
///
/// Whoever offers this has to say plainly what it does: it spreads the
/// choice onto moves the search considers **worse**.
pub const VARIED_TEMPERATURE_STONES: f32 = 2.5;

/// Scale applied to each softmax probability before rounding it to an
/// integer share for the caller's lottery. Large enough that `u32` rounding
/// does not perceptibly distort the softmax at any realistic entry count (a
/// book position never records more than a handful of moves), and small
/// enough that the summed shares stay far below `u32::MAX` even for an
/// implausibly large entry group.
const SHARE_SCALE: f32 = 1_000_000.0;

/// The integer shares a weighted lottery draws over: one per entry, in the
/// same order, each at least `1` so that no recorded move is ever impossible
/// to play.
///
/// # Panics
///
/// Panics if `entries` is empty.
#[must_use]
pub fn shares(entries: &[Entry], temperature_stones: f32) -> Vec<u32> {
    assert!(!entries.is_empty(), "shares requires at least one entry");
    let best = entries
        .iter()
        .map(|e| e.weight)
        .max()
        .expect("non-empty, checked above");
    entries
        .iter()
        .map(|e| {
            // `i32` on purpose: the gap between `i16::MIN` and `i16::MAX` is
            // the extreme case, and it must not overflow.
            let diff_stones =
                (i32::from(e.weight) - i32::from(best)) as f32 / f32::from(Score::PER_STONE);
            let softmax_weight = (diff_stones / temperature_stones).exp();
            (softmax_weight * SHARE_SCALE).round().max(1.0) as u32
        })
        .collect()
}

/// The same distribution as [`shares`], normalised: what fraction of games
/// each recorded move would actually be played in.
///
/// Derived from `shares` and not recomputed, so what the explorer shows is
/// what the lottery does, rounding included.
///
/// # Panics
///
/// Panics if `entries` is empty.
#[must_use]
pub fn probabilities(entries: &[Entry], temperature_stones: f32) -> Vec<f64> {
    let shares = shares(entries, temperature_stones);
    let total: f64 = shares.iter().map(|&s| f64::from(s)).sum();
    shares.iter().map(|&s| f64::from(s) / total).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_core::Move;

    fn entry(mv: u8, weight: i16) -> Entry {
        Entry {
            key: 0,
            mv: Move::new(mv),
            weight,
        }
    }

    #[test]
    fn probabilities_sum_to_one_and_favour_the_best() {
        let entries = vec![entry(0, 20), entry(1, 40), entry(2, 50)];
        let p = probabilities(&entries, DEFAULT_TEMPERATURE_STONES);
        let total: f64 = p.iter().sum();
        assert!((total - 1.0).abs() < 1e-9, "probabilities sum to {total}");
        assert!(p[2] > p[1] && p[1] > p[0]);
        // Same worked example as `DEFAULT_TEMPERATURE_STONES`'s doc comment.
        assert!((p[2] - 0.507).abs() < 0.01, "best entry got {}", p[2]);
    }

    /// The real champion book's first position, whose numbers are the reason
    /// the explorer and the widened temperature exist at all: at the default,
    /// the best move is played essentially always.
    #[test]
    fn the_champion_books_opening_is_deterministic_by_default() {
        let entries = vec![entry(4, 2082), entry(2, 1768), entry(5, 1113)];
        let p = probabilities(&entries, DEFAULT_TEMPERATURE_STONES);
        assert!(p[0] > 0.9999, "best move got {}", p[0]);
        assert!(p[1] < 0.0001, "second move got {}", p[1]);
    }

    /// ...and at the widened temperature it is a real choice, without ever
    /// pretending the three moves are equally good.
    #[test]
    fn the_widened_temperature_makes_the_same_position_a_real_choice() {
        let entries = vec![entry(4, 2082), entry(2, 1768), entry(5, 1113)];
        let p = probabilities(&entries, VARIED_TEMPERATURE_STONES);
        assert!(p[0] > 0.6 && p[0] < 0.9, "best move got {}", p[0]);
        assert!(p[1] > 0.1, "second move got {}", p[1]);
        assert!(p[0] > p[1] && p[1] > p[2], "order is still by weight");
    }

    #[test]
    fn no_recorded_move_is_ever_impossible() {
        let entries = vec![entry(0, i16::MIN), entry(1, i16::MAX)];
        for share in shares(&entries, DEFAULT_TEMPERATURE_STONES) {
            assert!(share >= 1);
        }
    }
}
