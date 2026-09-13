//! Static evaluation for Toguz Korgool positions (`PROJECT_BRIEF.md` §4.2 and
//! §5 Fase 2, ADR 0009, ADR 0012).
//!
//! A single linear evaluation over the features listed in
//! `docs/evaluation-features.md`, plus the helper that turns a finished
//! game's [`Outcome`] into a [`Score`]. No search lives here: `tk-agents` and
//! `tk-search` build on top of these primitives.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod weights;

pub use weights::{Weights, WeightsError, KEYS};

use tk_core::{Color, Outcome, Position, Ruleset, Score, MAX_PITS_PER_SIDE};

/// Per-side feature counts, gathered in one pass over that side's row.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct SideFeatures {
    row_stones: i32,
    odd_pits: i32,
    playable_pits: i32,
    transit_stones: i32,
    big_pits: i32,
    /// Weight of this side's tuzdik (sitting in the rival's row), or 0.
    tuzdik_value: i32,
}

#[inline]
fn side_features(pos: &Position, rs: &Ruleset, w: &Weights, color: Color) -> SideFeatures {
    let n = rs.pits_per_side as usize;
    let base = Position::row_base(rs, color);
    // The rival's tuzdik sits in our row and can never be sown from.
    let forbidden = pos.tuzdik_index(rs, color.opponent());
    // Public fields bypass `Weights::set` validation: saturate rather than wrap.
    let transit_from = n.saturating_sub(w.transit_pits.clamp(0, MAX_PITS_PER_SIDE as i16) as usize);
    let big = w.big_pit_threshold.clamp(0, i16::from(u8::MAX)) as u8;

    let mut f = SideFeatures::default();
    for rel in 0..n {
        let abs = base + rel;
        let stones = pos.pit(abs);
        f.row_stones += i32::from(stones);
        f.odd_pits += i32::from(stones & 1);
        if stones != 0 && forbidden != Some(abs) {
            f.playable_pits += 1;
        }
        if rel >= transit_from {
            f.transit_stones += i32::from(stones);
        }
        if stones >= big {
            f.big_pits += 1;
        }
    }
    if let Some(k) = pos.tuzdik(color) {
        f.tuzdik_value = i32::from(w.tuzdik_pit[usize::from(k) - 1]);
    }
    f
}

/// Static evaluation of `pos`, from the point of view of the side to move.
///
/// Antisymmetric by construction: every term is `f(us) - f(them)`, so the
/// mirrored position with the other side to move evaluates to the negation.
/// Does not check whether the game is over; call [`Position::is_terminal`]
/// (via `tk_core::PositionOps`) first and use [`terminal_score`] instead
/// when it returns `Some`.
#[must_use]
pub fn evaluate(pos: &Position, rs: &Ruleset, w: &Weights) -> Score {
    let me = pos.side();
    let them = me.opponent();
    let us = side_features(pos, rs, w, me);
    let op = side_features(pos, rs, w, them);

    let kazan_diff = i32::from(pos.kazan(me)) - i32::from(pos.kazan(them));
    let threshold = i32::from(w.atsyrau_threshold);
    let atsyrau_diff = (threshold - op.row_stones).max(0) - (threshold - us.row_stones).max(0);

    let mut total: i32 = 0;
    total += i32::from(w.kazan) * kazan_diff;
    total += i32::from(w.row_stones) * (us.row_stones - op.row_stones);
    total += us.tuzdik_value - op.tuzdik_value;
    total += i32::from(w.parity) * (op.odd_pits - us.odd_pits);
    total += i32::from(w.mobility) * (us.playable_pits - op.playable_pits);
    total += i32::from(w.atsyrau) * atsyrau_diff;
    total += i32::from(w.transit) * (us.transit_stones - op.transit_stones);
    total += i32::from(w.big_pit) * (us.big_pits - op.big_pits);

    Score(total.clamp(
        -i32::from(Score::MAX_MARGIN.raw()),
        i32::from(Score::MAX_MARGIN.raw()),
    ) as i16)
}

/// The final [`Score`] of a finished game, from `side`'s point of view.
///
/// [`Outcome::margin`] is White's stone margin as the core records it (kazans
/// as they stand when the threshold is reached, ADR 0012); this negates it
/// for Black.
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

    fn zero() -> Weights {
        Weights::from_yaml(&KEYS.iter().map(|k| format!("{k}: 0\n")).collect::<String>()).unwrap()
    }

    fn pos(rs: &Ruleset, pits: &[u8], kazan: [u8; 2], tuzdik: [u8; 2], side: Color) -> Position {
        Position::from_parts(rs, pits, kazan, tuzdik, side, 4)
    }

    #[test]
    fn initial_position_evaluates_to_zero() {
        let w = Weights::default();
        for rs in [
            Ruleset::kazakh(),
            Ruleset::kyrgyz(),
            Ruleset::kozdatu(),
            Ruleset::bestemshi(),
        ] {
            let p = Position::initial(&rs);
            assert_eq!(evaluate(&p, &rs, &w), Score::ZERO);
        }
    }

    #[test]
    fn evaluate_is_antisymmetric_and_mirror_invariant() {
        let rs = Ruleset::kazakh();
        let w = Weights::default();
        let pits = [5, 0, 3, 12, 1, 0, 7, 2, 9, 4, 4, 0, 13, 1, 1, 6, 0, 2];
        let total: u16 = pits.iter().map(|&p| u16::from(p)).sum();
        let kaz = [(162 - total - 20) as u8, 20];
        let a = pos(&rs, &pits, kaz, [3, 6], Color::White);
        // Same board, other side to move: the score flips sign.
        let b = pos(&rs, &pits, kaz, [3, 6], Color::Black);
        assert_eq!(evaluate(&a, &rs, &w), -evaluate(&b, &rs, &w));
        assert_ne!(evaluate(&a, &rs, &w), Score::ZERO);
        // Mirror (rows, kazans, tuzdiks and turn swapped) is the same
        // position from the mover's point of view: same score.
        let mut mirror = [0u8; 18];
        mirror[..9].copy_from_slice(&pits[9..]);
        mirror[9..].copy_from_slice(&pits[..9]);
        let c = pos(&rs, &mirror, [kaz[1], kaz[0]], [6, 3], Color::Black);
        assert_eq!(evaluate(&a, &rs, &w), evaluate(&c, &rs, &w));
    }

    #[test]
    fn zero_weights_give_zero_score() {
        let rs = Ruleset::kazakh();
        let mut pits = [3u8; 18];
        pits[0] = 9;
        let p = pos(&rs, &pits, [70, 32], [1, 0], Color::White);
        assert_eq!(evaluate(&p, &rs, &zero()), Score::ZERO);
    }

    #[test]
    fn kazan_feature() {
        let rs = Ruleset::kazakh();
        let mut w = zero();
        w.kazan = 100;
        let p = pos(&rs, &[3; 18], [70, 38], [0, 0], Color::White);
        assert_eq!(evaluate(&p, &rs, &w), Score::from_stones(32));
        let p = pos(&rs, &[3; 18], [70, 38], [0, 0], Color::Black);
        assert_eq!(evaluate(&p, &rs, &w), Score::from_stones(-32));
    }

    #[test]
    fn row_stones_feature() {
        let rs = Ruleset::kazakh();
        let mut w = zero();
        w.row_stones = 10;
        let mut pits = [3u8; 18];
        pits[0] = 8; // white row 32, black row 27
        let p = pos(&rs, &pits, [60, 43], [0, 0], Color::White);
        assert_eq!(evaluate(&p, &rs, &w), Score(50));
    }

    #[test]
    fn tuzdik_feature_is_per_pit() {
        let rs = Ruleset::kazakh();
        let mut w = zero();
        w.tuzdik_pit = [1, 2, 3, 4, 5, 6, 7, 8, 9];
        // White owns a tuzdik in Black's pit 7, Black one in White's pit 2.
        let mut pits = [3u8; 18];
        pits[1] = 0; // White's pit 2 (Black's tuzdik) is empty
        pits[9 + 6] = 0; // Black's pit 7 (White's tuzdik) is empty
        let p = pos(&rs, &pits, [60, 54], [7, 2], Color::White);
        assert_eq!(evaluate(&p, &rs, &w), Score(7 - 2));
    }

    #[test]
    fn parity_feature_counts_odd_pits() {
        let rs = Ruleset::kazakh();
        let mut w = zero();
        w.parity = 15;
        // White row: all even (2s); Black row: 9 odd (3s).
        let mut pits = [2u8; 18];
        for p in &mut pits[9..] {
            *p = 3;
        }
        let p = pos(&rs, &pits, [60, 57], [0, 0], Color::White);
        assert_eq!(evaluate(&p, &rs, &w), Score(15 * 9));
    }

    #[test]
    fn mobility_feature_counts_playable_pits() {
        let rs = Ruleset::kazakh();
        let mut w = zero();
        w.mobility = 20;
        // White: 9 playable pits; Black: 4 (five empty pits).
        let mut pits = [3u8; 18];
        for p in &mut pits[9..14] {
            *p = 0;
        }
        let p = pos(&rs, &pits, [60, 63], [0, 0], Color::White);
        assert_eq!(evaluate(&p, &rs, &w), Score(20 * 5));
        // A rival tuzdik in our row is not playable even if it held stones.
        let mut pits = [3u8; 18];
        pits[1] = 0;
        let p = pos(&rs, &pits, [60, 51], [0, 2], Color::White);
        assert_eq!(evaluate(&p, &rs, &w), Score(-20));
    }

    #[test]
    fn atsyrau_feature_rewards_starving_the_rival() {
        let rs = Ruleset::kazakh();
        let mut w = zero();
        w.atsyrau = 30;
        w.atsyrau_threshold = 12;
        // Black row holds 4 stones (8 below threshold); White holds 30.
        let mut pits = [0u8; 18];
        pits[0] = 30;
        pits[9] = 4;
        let p = pos(&rs, &pits, [64, 64], [0, 0], Color::White);
        assert_eq!(evaluate(&p, &rs, &w), Score(30 * 8));
    }

    #[test]
    fn transit_feature_counts_trailing_pits() {
        let rs = Ruleset::kazakh();
        let mut w = zero();
        w.transit = 5;
        w.transit_pits = 3;
        // White: pits 7,8,9 hold 4,5,6 (15). Black: 1,1,1 (3).
        let mut pits = [1u8; 18];
        pits[6] = 4;
        pits[7] = 5;
        pits[8] = 6;
        let total: u16 = pits.iter().map(|&p| u16::from(p)).sum();
        let p = pos(&rs, &pits, [(162 - total) as u8, 0], [0, 0], Color::White);
        assert_eq!(evaluate(&p, &rs, &w), Score(5 * 12));
    }

    #[test]
    fn big_pit_feature() {
        let rs = Ruleset::kazakh();
        let mut w = zero();
        w.big_pit = 10;
        w.big_pit_threshold = 12;
        let mut pits = [1u8; 18];
        pits[9] = 12;
        pits[10] = 20;
        let total: u16 = pits.iter().map(|&p| u16::from(p)).sum();
        let p = pos(&rs, &pits, [(162 - total) as u8, 0], [0, 0], Color::White);
        assert_eq!(evaluate(&p, &rs, &w), Score(-20));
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
}
