//! Input encoding for the NNUE evaluator (Fase 4, Paso 2, ADR 0015 D1).
//!
//! Implements `docs/nnue-encoding.md` exactly: that document is the source
//! of truth for the layout and every constant below; this module's doc
//! comments summarise it but do not replace it.
//!
//! The vector is always relative to whoever is to move in the given
//! [`Position`] ("us" = [`Position::side`], "rival" = its opponent), never to
//! an absolute colour, so a position and its turn-reflected twin produce
//! vectors with both halves swapped rather than two unrelated inputs the
//! network would have to learn separately (`docs/nnue-encoding.md`
//! §Canonicalización).

use tk_core::{Color, Position, Ruleset};

/// Pits per row the encoding always reserves, independent of the rule set
/// (`tk_core::MAX_PITS_PER_SIDE`): rule sets with fewer real pits
/// (Bestemshi, Kozdatu) leave the rest zeroed and marked absent via
/// `in_row` (`docs/nnue-encoding.md` §Ancho fijo).
pub const PITS_PER_ROW: usize = tk_core::MAX_PITS_PER_SIDE;

/// Total canonical pits, both rows (`docs/nnue-encoding.md` §Ancho fijo).
pub const CANONICAL_PITS: usize = 2 * PITS_PER_ROW;

/// Number of exact/overflow stone-count buckets in the per-pit one-hot
/// (`docs/nnue-encoding.md` §Rasgos por hoyo, point 2): counts `0..=6` are
/// exact, bucket `7` means "7 or more".
pub const COUNT_BINS: usize = 8;

/// Values encoded per canonical pit: normalised count (1), one-hot count
/// bucket ([`COUNT_BINS`]), explicit parity (1), `in_row` (1).
pub const FEATURES_PER_PIT: usize = 1 + COUNT_BINS + 1 + 1;

/// Total length of the encoded input vector
/// (`docs/nnue-encoding.md` §Total): `198` pit features + `36` tuzdik mask
/// values + `2` kazans + `1` turn plane = `237`.
pub const INPUT_LEN: usize = CANONICAL_PITS * FEATURES_PER_PIT + 2 * CANONICAL_PITS + 3;

/// Absolute pit index (`Position`'s own sowing-order layout) of canonical
/// hoyo `canonical` (`0..CANONICAL_PITS`) from `us`'s point of view, or
/// `None` if this rule set has no real pit there (`in_row = 0`).
///
/// Canonical indices `0..PITS_PER_ROW` are `us`'s row, `PITS_PER_ROW..
/// CANONICAL_PITS` are the rival's row, in the same sowing order `tk-core`
/// itself uses within a row (`docs/nnue-encoding.md` §Ancho fijo: no mirror
/// symmetry inside a row). The inverse of
/// [`canonical_index_of_absolute`]; both share the same
/// `Position::row_base` arithmetic so the canonical/absolute mapping is not
/// duplicated.
pub(crate) fn absolute_of_canonical(rs: &Ruleset, us: Color, canonical: usize) -> Option<usize> {
    let (color, local) = if canonical < PITS_PER_ROW {
        (us, canonical)
    } else {
        (us.opponent(), canonical - PITS_PER_ROW)
    };
    if local < rs.pits_per_side as usize {
        Some(Position::row_base(rs, color) + local)
    } else {
        None
    }
}

/// Canonical hoyo index (`0..CANONICAL_PITS`) of absolute pit `abs`, from
/// `us`'s point of view: a pit in `us`'s own row maps to `0..PITS_PER_ROW`,
/// a pit in the rival's row maps to `PITS_PER_ROW..CANONICAL_PITS`.
///
/// `abs` must be a real pit of one of the two rows (always true for a
/// tuzdik index returned by [`Position::tuzdik_index`] or for the landing
/// pit of a sowing, the two callers).
pub(crate) fn canonical_index_of_absolute(rs: &Ruleset, us: Color, abs: usize) -> usize {
    let us_base = Position::row_base(rs, us);
    if abs >= us_base && abs < us_base + rs.pits_per_side as usize {
        abs - us_base
    } else {
        PITS_PER_ROW + (abs - Position::row_base(rs, us.opponent()))
    }
}

/// Encodes `pos` (under rule set `rs`) into the fixed-width NNUE input
/// vector, relative to `pos.side()` (`docs/nnue-encoding.md`).
///
/// Layout, in order: `CANONICAL_PITS` hoyos ([`FEATURES_PER_PIT`] values
/// each: normalised count, one-hot count bucket, parity, `in_row`), then
/// `us`'s tuzdik mask (`CANONICAL_PITS` values), then the rival's tuzdik
/// mask (`CANONICAL_PITS` values), then `us`'s kazan, the rival's kazan,
/// then `is_white_to_move`.
#[must_use]
pub fn encode(rs: &Ruleset, pos: &Position) -> [f32; INPUT_LEN] {
    let mut out = [0f32; INPUT_LEN];
    let us = pos.side();
    let rival = us.opponent();
    let total = f32::from(rs.total_stones());

    let mut offset = 0usize;
    for canonical in 0..CANONICAL_PITS {
        let (n, in_row) = match absolute_of_canonical(rs, us, canonical) {
            Some(abs) => (pos.pit(abs), true),
            None => (0u8, false),
        };

        out[offset] = f32::from(n) / total;
        offset += 1;

        let bin = usize::from(n).min(COUNT_BINS - 1);
        for (b, slot) in out[offset..offset + COUNT_BINS].iter_mut().enumerate() {
            *slot = if b == bin { 1.0 } else { 0.0 };
        }
        offset += COUNT_BINS;

        out[offset] = if n % 2 == 1 { 1.0 } else { 0.0 };
        offset += 1;

        out[offset] = if in_row { 1.0 } else { 0.0 };
        offset += 1;
    }
    debug_assert_eq!(offset, CANONICAL_PITS * FEATURES_PER_PIT);

    if let Some(abs) = pos.tuzdik_index(rs, us) {
        out[offset + canonical_index_of_absolute(rs, us, abs)] = 1.0;
    }
    offset += CANONICAL_PITS;

    if let Some(abs) = pos.tuzdik_index(rs, rival) {
        out[offset + canonical_index_of_absolute(rs, us, abs)] = 1.0;
    }
    offset += CANONICAL_PITS;

    out[offset] = f32::from(pos.kazan(us)) / total;
    offset += 1;
    out[offset] = f32::from(pos.kazan(rival)) / total;
    offset += 1;
    out[offset] = if pos.side() == Color::White { 1.0 } else { 0.0 };
    offset += 1;

    debug_assert_eq!(offset, INPUT_LEN);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Start of `us_tuzdik_mask` within an encoded vector.
    const TUZDIK_US_START: usize = CANONICAL_PITS * FEATURES_PER_PIT;
    /// Start of `rival_tuzdik_mask` within an encoded vector.
    const TUZDIK_RIVAL_START: usize = TUZDIK_US_START + CANONICAL_PITS;
    const US_KAZAN: usize = TUZDIK_RIVAL_START + CANONICAL_PITS;
    const RIVAL_KAZAN: usize = US_KAZAN + 1;
    const TURN: usize = RIVAL_KAZAN + 1;

    #[test]
    fn input_len_matches_the_documented_layout() {
        assert_eq!(INPUT_LEN, 237);
        assert_eq!(TURN, INPUT_LEN - 1);
    }

    /// The 11 feature values a canonical pit with `n` stones and `in_row`
    /// should have, in the order `encode` writes them.
    fn expected_pit_features(n: u8, total: u16, in_row: bool) -> [f32; FEATURES_PER_PIT] {
        let mut f = [0f32; FEATURES_PER_PIT];
        f[0] = f32::from(n) / f32::from(total);
        let bin = usize::from(n).min(COUNT_BINS - 1);
        f[1 + bin] = 1.0;
        f[1 + COUNT_BINS] = if n % 2 == 1 { 1.0 } else { 0.0 };
        f[1 + COUNT_BINS + 1] = if in_row { 1.0 } else { 0.0 };
        f
    }

    #[test]
    fn kazakh_initial_position_matches_hand_computed_values() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let v = encode(&rs, &pos);

        // Canonical pit 0 (our row, local 0) and pit 9 (rival row, local 0):
        // both start with 9 stones out of 162 total, in_row for every pit
        // (pits_per_side == PITS_PER_ROW == 9 for the full game).
        let expected = expected_pit_features(9, rs.total_stones(), true);
        assert_eq!(&v[0..FEATURES_PER_PIT], &expected);
        assert_eq!(&v[9 * FEATURES_PER_PIT..10 * FEATURES_PER_PIT], &expected);
        // A middle pit of our row, same value.
        assert_eq!(&v[4 * FEATURES_PER_PIT..5 * FEATURES_PER_PIT], &expected);

        // No tuzdik has been created yet.
        assert!(v[TUZDIK_US_START..TUZDIK_US_START + CANONICAL_PITS]
            .iter()
            .all(|&x| x == 0.0));
        assert!(v[TUZDIK_RIVAL_START..TUZDIK_RIVAL_START + CANONICAL_PITS]
            .iter()
            .all(|&x| x == 0.0));

        assert_eq!(v[US_KAZAN], 0.0);
        assert_eq!(v[RIVAL_KAZAN], 0.0);
        // `Position::initial` starts with White to move.
        assert_eq!(v[TURN], 1.0);
    }

    #[test]
    fn bestemshi_has_no_tuzdik_and_marks_padding_pits_absent() {
        let rs = Ruleset::bestemshi();
        assert!(!rs.tuzdik_enabled);
        let pos = Position::initial(&rs);
        let v = encode(&rs, &pos);

        // Real pits (local 0..5 of each row) carry the initial 5 stones.
        let real = expected_pit_features(5, rs.total_stones(), true);
        assert_eq!(&v[0..FEATURES_PER_PIT], &real);
        assert_eq!(&v[9 * FEATURES_PER_PIT..10 * FEATURES_PER_PIT], &real);

        // Padding pits (local 5..9 of each row, canonical 5..9 and 14..18)
        // are all-zero including `in_row`.
        let absent = expected_pit_features(0, rs.total_stones(), false);
        for local in 5..PITS_PER_ROW {
            let start = local * FEATURES_PER_PIT;
            assert_eq!(
                &v[start..start + FEATURES_PER_PIT],
                &absent,
                "own pit {local}"
            );
            let start = (PITS_PER_ROW + local) * FEATURES_PER_PIT;
            assert_eq!(
                &v[start..start + FEATURES_PER_PIT],
                &absent,
                "rival pit {local}"
            );
        }

        // Bestemshi has no tuzdik at all: both masks are always zero.
        assert!(v[TUZDIK_US_START..TUZDIK_US_START + 2 * CANONICAL_PITS]
            .iter()
            .all(|&x| x == 0.0));
    }

    #[test]
    fn tuzdik_mask_lands_on_the_hand_computed_canonical_index() {
        let rs = Ruleset::kazakh();
        // Same fixture as `tk_core::position::tests` (see
        // `crates/tk-core/src/position.rs`): White's tuzdik is pit 3 of
        // Black's row (absolute 9 + 2 = 11), Black's is pit 5 of White's
        // row (absolute 4).
        let pos = Position::from_parts(&rs, &[9; 18], [0, 0], [3, 5], Color::White, 0);
        assert_eq!(pos.tuzdik_index(&rs, Color::White), Some(11));
        assert_eq!(pos.tuzdik_index(&rs, Color::Black), Some(4));

        let v = encode(&rs, &pos);
        // us = White: `us_tuzdik_mask` covers White's own tuzdik, absolute
        // 11 sits at local offset 2 of Black's (the rival's) row, so
        // canonical index PITS_PER_ROW + 2 = 11.
        let mut expected_us = [0.0f32; CANONICAL_PITS];
        expected_us[11] = 1.0;
        assert_eq!(
            &v[TUZDIK_US_START..TUZDIK_US_START + CANONICAL_PITS],
            &expected_us
        );

        // `rival_tuzdik_mask` covers Black's tuzdik, absolute 4 sits at
        // local offset 4 of White's (our) row, canonical index 4.
        let mut expected_rival = [0.0f32; CANONICAL_PITS];
        expected_rival[4] = 1.0;
        assert_eq!(
            &v[TUZDIK_RIVAL_START..TUZDIK_RIVAL_START + CANONICAL_PITS],
            &expected_rival
        );
    }

    #[test]
    fn turn_reflection_swaps_both_halves_and_flips_only_the_turn_plane() {
        let rs = Ruleset::kazakh();
        // The exact same board, kazans and tuzdiks; only `side` differs.
        // Because canonicalisation is entirely relative to `pos.side()`,
        // this must swap which stored row/kazan/tuzdik plays "us" vs
        // "rival" (`docs/nnue-encoding.md` §Reflejo de turno).
        let mut pits = [0u8; 18];
        for (i, p) in pits.iter_mut().enumerate().take(9) {
            *p = 9 - i as u8; // White's row: 9,8,..,1
        }
        for (i, p) in pits.iter_mut().enumerate().skip(9) {
            *p = (i - 9) as u8 + 1; // Black's row: 1,2,..,9
        }
        let kazan = [30u8, 42u8]; // sums to 162 with the rows above (45+45)
        let tuzdik = [3u8, 5u8];

        let white_to_move = Position::from_parts(&rs, &pits, kazan, tuzdik, Color::White, 0);
        let black_to_move = Position::from_parts(&rs, &pits, kazan, tuzdik, Color::Black, 0);

        let ew = encode(&rs, &white_to_move);
        let eb = encode(&rs, &black_to_move);

        // Hoyo section: our row and the rival's row trade places.
        let half = PITS_PER_ROW * FEATURES_PER_PIT;
        assert_eq!(&ew[0..half], &eb[half..2 * half]);
        assert_eq!(&ew[half..2 * half], &eb[0..half]);

        // Kazans trade places too.
        assert_eq!(ew[US_KAZAN], eb[RIVAL_KAZAN]);
        assert_eq!(ew[RIVAL_KAZAN], eb[US_KAZAN]);

        // Only the turn plane differs between the two vectors' scalar tail;
        // everything else about "which side is which" has already been
        // exercised above and in `tuzdik_mask_lands_on_the_hand_computed_canonical_index`.
        assert_eq!(ew[TURN], 1.0);
        assert_eq!(eb[TURN], 0.0);

        // Tuzdiks: a player's own tuzdik always sits in the *rival's*
        // canonical half (`docs/nnue-encoding.md` §Tuzdiks), so flipping
        // `side` moves each physical tuzdik to the other mask *and* the
        // other half at once, landing on the same local offset within that
        // half rather than at the mirrored raw index (hand-derived below,
        // matching the fixture used in the previous test).
        // White's tuzdik (absolute 11, local 2 of Black's row):
        //   as White's own tuzdik (white_to_move) -> us_mask[9 + 2] = 11.
        //   as the rival's tuzdik (black_to_move) -> rival_mask[2] = 2.
        let mut expected_ew_us = [0.0f32; CANONICAL_PITS];
        expected_ew_us[11] = 1.0;
        assert_eq!(
            &ew[TUZDIK_US_START..TUZDIK_US_START + CANONICAL_PITS],
            &expected_ew_us
        );
        let mut expected_eb_rival = [0.0f32; CANONICAL_PITS];
        expected_eb_rival[2] = 1.0;
        assert_eq!(
            &eb[TUZDIK_RIVAL_START..TUZDIK_RIVAL_START + CANONICAL_PITS],
            &expected_eb_rival
        );
        // Black's tuzdik (absolute 4, local 4 of White's row):
        //   as the rival's tuzdik (white_to_move) -> rival_mask[4] = 4.
        //   as Black's own tuzdik (black_to_move) -> us_mask[9 + 4] = 13.
        let mut expected_ew_rival = [0.0f32; CANONICAL_PITS];
        expected_ew_rival[4] = 1.0;
        assert_eq!(
            &ew[TUZDIK_RIVAL_START..TUZDIK_RIVAL_START + CANONICAL_PITS],
            &expected_ew_rival
        );
        let mut expected_eb_us = [0.0f32; CANONICAL_PITS];
        expected_eb_us[13] = 1.0;
        assert_eq!(
            &eb[TUZDIK_US_START..TUZDIK_US_START + CANONICAL_PITS],
            &expected_eb_us
        );
    }
}
