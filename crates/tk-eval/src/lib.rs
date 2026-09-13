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

/// Number of entries in [`Features`] and [`FEATURE_NAMES`].
pub const N_FEATURES: usize = 2 + MAX_PITS_PER_SIDE + 5;

/// Names of the linear features in [`Features`], in the order [`features`]
/// and [`linear_weights`] use. They match the corresponding keys of
/// [`weights::KEYS`] (the three threshold keys are not features: they shape
/// how `atsyrau`, `transit` and `big_pit` are computed, per D5).
pub const FEATURE_NAMES: [&str; N_FEATURES] = [
    "kazan",
    "row_stones",
    "tuzdik_pit_1",
    "tuzdik_pit_2",
    "tuzdik_pit_3",
    "tuzdik_pit_4",
    "tuzdik_pit_5",
    "tuzdik_pit_6",
    "tuzdik_pit_7",
    "tuzdik_pit_8",
    "tuzdik_pit_9",
    "parity",
    "mobility",
    "atsyrau",
    "transit",
    "big_pit",
];

/// The linear feature vector of a position, from the point of view of the
/// side to move (Paso 9b, `docs/evaluation-features.md`).
///
/// `i32` rather than `i16`: every entry already fits comfortably in `i16`
/// (the widest, `row_stones`, is bounded by `total_stones`, at most a few
/// hundred), but the dot product against [`linear_weights`] is computed in
/// `i32` regardless to avoid overflow, so keeping the vector itself in `i32`
/// avoids a per-element cast at every use site for no measured cost (see
/// `benches/eval.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Features(pub [i32; N_FEATURES]);

/// The feature vector for `me` against `them`, in [`FEATURE_NAMES`] order.
///
/// Used only by [`features`]: [`evaluate`] does not call this (or
/// [`linear_weights`]) at all, and computes its own total directly from
/// [`side_features`] instead -- see its own doc comment for why.
#[inline]
fn raw_features(
    pos: &Position,
    rs: &Ruleset,
    w: &Weights,
    me: Color,
    them: Color,
) -> [i32; N_FEATURES] {
    let us = side_features(pos, rs, w, me);
    let op = side_features(pos, rs, w, them);

    let kazan_diff = i32::from(pos.kazan(me)) - i32::from(pos.kazan(them));
    let threshold = i32::from(w.atsyrau_threshold);
    let atsyrau_diff = (threshold - op.row_stones).max(0) - (threshold - us.row_stones).max(0);

    let mut f = [0i32; N_FEATURES];
    f[0] = kazan_diff;
    f[1] = us.row_stones - op.row_stones;
    for k in 1..=MAX_PITS_PER_SIDE {
        let mine = pos.tuzdik(me) == Some(k as u8);
        let rival = pos.tuzdik(them) == Some(k as u8);
        f[1 + k] = i32::from(mine) - i32::from(rival);
    }
    f[11] = op.odd_pits - us.odd_pits;
    f[12] = us.playable_pits - op.playable_pits;
    f[13] = atsyrau_diff;
    f[14] = us.transit_stones - op.transit_stones;
    f[15] = us.big_pits - op.big_pits;
    f
}

/// The feature vector of `pos`, from the point of view of the side to move.
/// `w` is used only for the thresholds that shape `atsyrau`, `transit` and
/// `big_pit`: [`linear_weights`] carries the actual per-feature weights.
#[must_use]
pub fn features(pos: &Position, rs: &Ruleset, w: &Weights) -> Features {
    let me = pos.side();
    Features(raw_features(pos, rs, w, me, me.opponent()))
}

/// `w`'s weights, in the same order as [`FEATURE_NAMES`] and [`features`],
/// so that `evaluate(pos, rs, w) == clamp(Σ linear_weights(w) · features(pos, rs, w).0)`.
#[must_use]
pub fn linear_weights(w: &Weights) -> [i32; N_FEATURES] {
    let mut out = [0i32; N_FEATURES];
    out[0] = i32::from(w.kazan);
    out[1] = i32::from(w.row_stones);
    for k in 0..MAX_PITS_PER_SIDE {
        out[2 + k] = i32::from(w.tuzdik_pit[k]);
    }
    out[11] = i32::from(w.parity);
    out[12] = i32::from(w.mobility);
    out[13] = i32::from(w.atsyrau);
    out[14] = i32::from(w.transit);
    out[15] = i32::from(w.big_pit);
    out
}

/// Static evaluation of `pos`, from the point of view of the side to move.
///
/// Antisymmetric by construction: every term is `f(us) - f(them)`, so the
/// mirrored position with the other side to move evaluates to the negation.
/// Does not check whether the game is over; call [`Position::is_terminal`]
/// (via `tk_core::PositionOps`) first and use [`terminal_score`] instead
/// when it returns `Some`.
///
/// Equal to `clamp(Σ linear_weights(w) · features(pos, rs, w).0)` (checked by
/// `evaluate_matches_linear_weights_dot_product` below), but kept as its own
/// independent computation rather than calling [`features`] and
/// [`linear_weights`]: this is the hot path (one call per search leaf), and
/// [`raw_features`]'s per-pit tuzdik loop and the dot product's
/// multiplications measured slower here (see `benches/eval.rs`).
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

    #[test]
    fn features_are_antisymmetric_when_side_flips() {
        let rs = Ruleset::kazakh();
        let w = Weights::default();
        let pits = [5, 0, 3, 12, 1, 0, 7, 2, 9, 4, 4, 0, 13, 1, 1, 6, 0, 2];
        let total: u16 = pits.iter().map(|&p| u16::from(p)).sum();
        let kaz = [(162 - total - 20) as u8, 20];
        let a = pos(&rs, &pits, kaz, [3, 6], Color::White);
        let b = pos(&rs, &pits, kaz, [3, 6], Color::Black);
        let fa = features(&a, &rs, &w).0;
        let fb = features(&b, &rs, &w).0;
        for (x, y) in fa.iter().zip(fb.iter()) {
            assert_eq!(*x, -*y);
        }
    }

    #[test]
    fn features_are_mirror_invariant() {
        let rs = Ruleset::kazakh();
        let w = Weights::default();
        let pits = [5, 0, 3, 12, 1, 0, 7, 2, 9, 4, 4, 0, 13, 1, 1, 6, 0, 2];
        let total: u16 = pits.iter().map(|&p| u16::from(p)).sum();
        let kaz = [(162 - total - 20) as u8, 20];
        let a = pos(&rs, &pits, kaz, [3, 6], Color::White);
        let mut mirror = [0u8; 18];
        mirror[..9].copy_from_slice(&pits[9..]);
        mirror[9..].copy_from_slice(&pits[..9]);
        let c = pos(&rs, &mirror, [kaz[1], kaz[0]], [6, 3], Color::Black);
        assert_eq!(features(&a, &rs, &w), features(&c, &rs, &w));
    }

    /// A tiny deterministic splitmix64 generator, used only so the random
    /// games and weights below are reproducible without adding a `rand`
    /// dev-dependency to `tk-eval` (the workspace already reserves that for
    /// `tk-benches` and `tk-agents` has its own for the same reason).
    struct SplitMix64(u64);

    impl SplitMix64 {
        fn next_u64(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }

        fn below(&mut self, n: usize) -> usize {
            (self.next_u64() % n as u64) as usize
        }

        /// A signed value in `-bound..=bound`.
        fn signed(&mut self, bound: i32) -> i16 {
            (self.below(2 * bound as usize + 1) as i32 - bound) as i16
        }
    }

    /// Plays a random game from the initial position and returns every
    /// non-terminal position visited, up to `max_plies`.
    fn random_positions(rs: &Ruleset, rng: &mut SplitMix64, max_plies: usize) -> Vec<Position> {
        use tk_core::MoveList;
        let mut out = Vec::with_capacity(max_plies);
        let mut moves = MoveList::new();
        let mut p = Position::initial(rs);
        for _ in 0..max_plies {
            if p.is_terminal(rs).is_some() {
                break;
            }
            p.legal_moves(rs, &mut moves);
            if moves.is_empty() {
                break;
            }
            out.push(p);
            let m = moves[rng.below(moves.len())];
            p.make_move(rs, m);
        }
        out
    }

    fn random_weights(rng: &mut SplitMix64) -> Weights {
        let mut tuzdik_pit = [0i16; MAX_PITS_PER_SIDE];
        for t in &mut tuzdik_pit {
            *t = rng.signed(500);
        }
        Weights {
            kazan: rng.signed(500),
            row_stones: rng.signed(500),
            tuzdik_pit,
            parity: rng.signed(500),
            mobility: rng.signed(500),
            atsyrau: rng.signed(500),
            atsyrau_threshold: rng.below(30) as i16,
            transit: rng.signed(500),
            transit_pits: rng.below(MAX_PITS_PER_SIDE + 1) as i16,
            big_pit: rng.signed(500),
            big_pit_threshold: rng.below(30) as i16,
        }
    }

    /// `evaluate` is `clamp(Σ linear_weights(w) · features(pos, rs, w).0)`
    /// (Paso 9b): checked on random games in both directions the plan asks
    /// for (Kazakh and Bestemshi rulesets), with the default weights and
    /// with random ones in range, over more than 2,000 positions.
    #[test]
    fn evaluate_matches_linear_weights_dot_product() {
        let mut rng = SplitMix64(0xF00D_CAFE_1234_5678);
        let mut checked = 0usize;
        for rs in [Ruleset::kazakh(), Ruleset::bestemshi()] {
            for _ in 0..15 {
                let positions = random_positions(&rs, &mut rng, 120);
                for p in &positions {
                    for w in [Weights::default(), random_weights(&mut rng)] {
                        let feats = features(p, &rs, &w).0;
                        let lw = linear_weights(&w);
                        let dot: i64 = feats
                            .iter()
                            .zip(lw.iter())
                            .map(|(&f, &wt)| i64::from(f) * i64::from(wt))
                            .sum();
                        let bound = i64::from(Score::MAX_MARGIN.raw());
                        let expected = Score(dot.clamp(-bound, bound) as i16);
                        assert_eq!(evaluate(p, &rs, &w), expected);
                        checked += 1;
                    }
                }
            }
        }
        assert!(
            checked >= 2_000,
            "expected at least 2,000 checked positions, got {checked}"
        );
    }
}
