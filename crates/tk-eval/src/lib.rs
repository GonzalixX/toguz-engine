//! Static evaluation for Toguz Korgool positions (`PROJECT_BRIEF.md` §4.2,
//! ADR 0009).
//!
//! This crate holds a single, simple linear evaluation and the helper that
//! turns a finished game's [`Outcome`] into a [`Score`]. No search lives
//! here: `tk-agents` and `tk-search` build on top of these primitives.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use tk_core::{Color, Outcome, Position, Ruleset, Score};

/// Linear weights for [`evaluate`], in hundredths of a stone per unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weights {
    /// Weight per stone of kazan difference.
    pub kazan: i16,
    /// Weight per stone of own-row difference.
    pub row_stones: i16,
    /// Weight for owning a tuzdik the rival does not.
    pub tuzdik: i16,
}

impl Default for Weights {
    fn default() -> Self {
        Weights {
            kazan: 100,
            row_stones: 10,
            tuzdik: 300,
        }
    }
}

/// Static evaluation of `pos`, from the point of view of the side to move.
///
/// Does not check whether the game is over; call [`Position::is_terminal`]
/// first and use [`terminal_score`] instead when it returns `Some`.
#[must_use]
pub fn evaluate(pos: &Position, rs: &Ruleset, w: &Weights) -> Score {
    let me = pos.side();
    let them = me.opponent();

    let kazan_diff = i16::from(pos.kazan(me)) - i16::from(pos.kazan(them));
    let row_diff = (pos.row_stones(rs, me) as i32 - pos.row_stones(rs, them) as i32) as i16;
    let own_tuzdik = i16::from(pos.tuzdik(me).is_some());
    let their_tuzdik = i16::from(pos.tuzdik(them).is_some());
    let tuzdik_diff = own_tuzdik - their_tuzdik;

    let kazan_term = Score(w.kazan.saturating_mul(kazan_diff));
    let row_term = Score(w.row_stones.saturating_mul(row_diff));
    let tuzdik_term = Score(w.tuzdik.saturating_mul(tuzdik_diff));

    kazan_term + row_term + tuzdik_term
}

/// The final [`Score`] of a finished game, from `side`'s point of view.
///
/// [`Outcome::margin`] is White's stone margin; this negates it for Black.
#[must_use]
pub fn terminal_score(outcome: &Outcome, side: Color) -> Score {
    let margin = Score::from_stones(outcome.margin());
    match side {
        Color::White => margin,
        Color::Black => -margin,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_core::Termination;

    #[test]
    fn initial_position_evaluates_to_zero() {
        let w = Weights::default();
        for rs in [
            Ruleset::kazakh(),
            Ruleset::kyrgyz(),
            Ruleset::kozdatu(),
            Ruleset::bestemshi(),
        ] {
            let pos = Position::initial(&rs);
            assert_eq!(evaluate(&pos, &rs, &w), Score::ZERO);
        }
    }

    #[test]
    fn evaluate_is_antisymmetric() {
        let rs = Ruleset::kazakh();
        let w = Weights::default();
        // 18 pits: 17 hold 3 stones each (51) plus one pit with 5 (54 total),
        // leaving 108 for the two kazans.
        let mut pits = [3u8; 18];
        pits[0] = 5;
        let white_pos = Position::from_parts(&rs, &pits, [86, 20], [2, 0], Color::White, 4);
        let black_pos = Position::from_parts(&rs, &pits, [86, 20], [2, 0], Color::Black, 4);
        assert_eq!(
            evaluate(&white_pos, &rs, &w),
            -evaluate(&black_pos, &rs, &w)
        );
    }

    #[test]
    fn terminal_score_reads_margin_per_side() {
        let outcome = Outcome::from_score((90, 72), Termination::Threshold);
        assert_eq!(
            terminal_score(&outcome, Color::White),
            Score::from_stones(18)
        );
        assert_eq!(
            terminal_score(&outcome, Color::Black),
            Score::from_stones(-18)
        );
    }

    #[test]
    fn zero_weights_give_zero_score() {
        let rs = Ruleset::kazakh();
        let w = Weights {
            kazan: 0,
            row_stones: 0,
            tuzdik: 0,
        };
        let mut pits = [3u8; 18];
        pits[0] = 9;
        let pos = Position::from_parts(&rs, &pits, [70, 32], [1, 0], Color::White, 2);
        assert_eq!(evaluate(&pos, &rs, &w), Score::ZERO);
    }
}
