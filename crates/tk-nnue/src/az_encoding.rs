//! Input encoding of the AlphaZero (`az`) network (roadmap 3.8).
//!
//! A self-contained [`AZ_INPUT_LEN`]-value vector, independent of the NNUE's
//! [`crate::encoding::encode`] (which stays the input of the NNUE and of
//! `az` networks that are [`crate::encoding::INPUT_LEN`] wide). It has two
//! blocks:
//!
//! * a base block ([`BASE_LEN`] values) describing the position: per
//!   canonical pit its count (normalised by `rs.initial_stones`), a bucket
//!   one-hot and its parity; the two tuzdiks as one-hots of their local
//!   index; and each side's distance to the winning kazan. There is no turn
//!   or colour input: the whole vector is relative to the side to move.
//! * a move block ([`MOVE_BLOCK_LEN`] values) with [`MOVE_FEATURES`] values
//!   for each of the side to move's [`PITS_PER_ROW`] canonical pits,
//!   describing what playing that pit would do: where the last stone lands,
//!   whether it captures, how the two kazans change, whether it creates a
//!   tuzdik and whether it ends the game.
//!
//! `docs/az-encoding.md` is the source of truth for the layout.
//!
//! Everything about a move's consequences except the capture flag comes from
//! the rules themselves: the landing pit from [`Position::sow_preview`], the
//! kazan deltas, tuzdik creation and game end from [`Position::make_move`]
//! on a local copy. The capture flag restates the even-count rule (it is not
//! read back from `make_move`), see [`encode_az`].

use tk_core::{MoveList, Position, Ruleset};

use crate::encoding::{
    absolute_of_canonical, canonical_index_of_absolute, CANONICAL_PITS, COUNT_BINS, PITS_PER_ROW,
};

/// Values per canonical pit in the base block: normalised count (1), count
/// bucket one-hot ([`COUNT_BINS`]), parity (1).
const PIT_FEATURES: usize = 1 + COUNT_BINS + 1;

/// Offset of the tuzdik one-hots in the base block: right after the pits.
const TUZDIK_START: usize = CANONICAL_PITS * PIT_FEATURES;
/// Offset of the distance-to-victory pair in the base block.
const DISTANCE_START: usize = TUZDIK_START + 2 * PITS_PER_ROW;

/// Length of the base block: `18 * 10` pit values, two tuzdik one-hots of
/// `9` values and two distances to victory.
pub const BASE_LEN: usize = DISTANCE_START + 2;

/// Values per own pit in the move block: landing pit one-hot
/// ([`CANONICAL_PITS`]), captures (1), own kazan delta (1), rival kazan
/// delta (1), creates a tuzdik (1), ends the game (1).
pub const MOVE_FEATURES: usize = CANONICAL_PITS + 5;

/// Length of the move block: [`MOVE_FEATURES`] values for each of the
/// [`PITS_PER_ROW`] canonical own pits.
pub const MOVE_BLOCK_LEN: usize = PITS_PER_ROW * MOVE_FEATURES;

/// Total length of the vector: the base block followed by the move block.
pub const AZ_INPUT_LEN: usize = BASE_LEN + MOVE_BLOCK_LEN;

/// Offset of the capture flag within one pit's [`MOVE_FEATURES`].
const CAPTURES: usize = CANONICAL_PITS;
/// Offset of the own-kazan delta within one pit's [`MOVE_FEATURES`].
const US_DELTA: usize = CAPTURES + 1;
/// Offset of the rival-kazan delta within one pit's [`MOVE_FEATURES`].
const RIVAL_DELTA: usize = US_DELTA + 1;
/// Offset of the tuzdik-creation flag within one pit's [`MOVE_FEATURES`].
const CREATES_TUZDIK: usize = RIVAL_DELTA + 1;
/// Offset of the game-ending flag within one pit's [`MOVE_FEATURES`].
const ENDS_GAME: usize = CREATES_TUZDIK + 1;

const _: () = assert!(ENDS_GAME + 1 == MOVE_FEATURES);
const _: () = assert!(BASE_LEN == 200 && MOVE_FEATURES == 23);
const _: () = assert!(MOVE_BLOCK_LEN == 207 && AZ_INPUT_LEN == 407);

/// Encodes `pos` (under rule set `rs`) into the AlphaZero input vector,
/// relative to `pos.side()` (`docs/az-encoding.md`).
///
/// Base block: for each canonical pit `c` (`0..9` our row, `9..18` the
/// rival's), at offset `10 * c`, its count divided by `rs.initial_stones`, a
/// one-hot of `min(count, 7)` and its parity; a pit this rule set does not
/// have is all zero (a real empty pit has bucket 0 set, so absence stays
/// distinguishable). Then a one-hot of the local index of our tuzdik (always
/// in the rival's row), one of the rival's tuzdik (in our row), and each
/// side's distance to victory `clamp((W - kazan) / W, 0, 1)` with `W =
/// rs.win_threshold()`.
///
/// Move block: block `i` (offset `BASE_LEN + MOVE_FEATURES * i`) describes
/// the move from our canonical pit `i`, and is all zero when that pit has no
/// legal move (empty, the rival's tuzdik, or past `rs.pits_per_side`). When
/// the rule set makes tuzdik creation optional it describes the
/// non-declining move.
///
/// The capture flag is the even-count rule restated here, not read back from
/// the played move: the landing pit is on the rival's row, was not a tuzdik,
/// the move does not create a tuzdik, and `sow_preview` says the pit would
/// hold an even number of stones (at least 2). Under
/// `capture_leaves_one` the flag is still set, the kazan delta is then the
/// count minus one and the pit keeps one stone. Kazan deltas are read from
/// `make_move`, so they include a capture, a tuzdik-creation capture, stones
/// sown into a tuzdik and an atsyrau sweep, divided by `rs.initial_stones`.
#[must_use]
pub fn encode_az(rs: &Ruleset, pos: &Position) -> [f32; AZ_INPUT_LEN] {
    let mut out = [0f32; AZ_INPUT_LEN];
    let us = pos.side();
    let rival = us.opponent();
    let unit = f32::from(rs.initial_stones);

    for canonical in 0..CANONICAL_PITS {
        let Some(abs) = absolute_of_canonical(rs, us, canonical) else {
            continue;
        };
        let n = pos.pit(abs);
        let block = &mut out[canonical * PIT_FEATURES..][..PIT_FEATURES];
        block[0] = f32::from(n) / unit;
        block[1 + usize::from(n).min(COUNT_BINS - 1)] = 1.0;
        block[1 + COUNT_BINS] = f32::from(n % 2);
    }

    // `Position::tuzdik` is a 1-based index into the owner's rival row.
    if let Some(k) = pos.tuzdik(us) {
        out[TUZDIK_START + usize::from(k) - 1] = 1.0;
    }
    if let Some(k) = pos.tuzdik(rival) {
        out[TUZDIK_START + PITS_PER_ROW + usize::from(k) - 1] = 1.0;
    }

    let win = f32::from(rs.win_threshold());
    for (slot, color) in [us, rival].into_iter().enumerate() {
        let to_go = (win - f32::from(pos.kazan(color))) / win;
        out[DISTANCE_START + slot] = to_go.clamp(0.0, 1.0);
    }

    let rival_base = Position::row_base(rs, rival);
    let rival_row = rival_base..rival_base + rs.pits_per_side as usize;
    let mut moves = MoveList::new();
    pos.legal_moves(rs, &mut moves);
    for &m in moves.iter().filter(|m| !m.declines_tuzdik()) {
        let src = usize::from(m.source());
        let src_abs = Position::row_base(rs, us) + src;
        let block = &mut out[BASE_LEN + src * MOVE_FEATURES..][..MOVE_FEATURES];

        let (landing, count) = pos.sow_preview(rs, src_abs);
        block[canonical_index_of_absolute(rs, us, landing)] = 1.0;

        let mut after = *pos;
        let _ = after.make_move(rs, m);
        let creates_tuzdik = pos.tuzdik(us).is_none() && after.tuzdik(us).is_some();
        let captures = rival_row.contains(&landing)
            && pos.tuzdik_owner_at(rs, landing).is_none()
            && !creates_tuzdik
            && count >= 2
            && count % 2 == 0;

        block[CAPTURES] = f32::from(u8::from(captures));
        block[US_DELTA] = f32::from(i16::from(after.kazan(us)) - i16::from(pos.kazan(us))) / unit;
        block[RIVAL_DELTA] =
            f32::from(i16::from(after.kazan(rival)) - i16::from(pos.kazan(rival))) / unit;
        block[CREATES_TUZDIK] = f32::from(u8::from(creates_tuzdik));
        block[ENDS_GAME] = f32::from(u8::from(after.is_terminal(rs).is_some()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_core::rng::splitmix64;
    use tk_core::Color;

    const M: usize = MOVE_FEATURES;

    /// Rule sets exercised: the three families plus variants that change
    /// how captures and tuzdiks work.
    fn rulesets() -> Vec<Ruleset> {
        vec![
            Ruleset::kazakh(),
            Ruleset::kozdatu(),
            Ruleset::bestemshi(),
            Ruleset {
                capture_leaves_one: true,
                ..Ruleset::kazakh()
            },
            Ruleset {
                capture_leaves_one: true,
                ..Ruleset::bestemshi()
            },
            Ruleset {
                tuzdik_captures_on_creation: false,
                ..Ruleset::kazakh()
            },
            Ruleset {
                tuzdik_mandatory: false,
                ..Ruleset::kazakh()
            },
            Ruleset {
                tuzdik_mandatory: false,
                tuzdik_captures_on_creation: false,
                ..Ruleset::kozdatu()
            },
        ]
    }

    // ------------------------------------------------------------ oracle
    //
    // A stone-by-stone model of one move written for these tests only. It
    // reads a position through its accessors but calls neither `make_move`,
    // `sow_preview` nor any encoding helper.

    /// What the oracle says about one move.
    struct Expected {
        /// Canonical index of the pit the last stone lands in.
        landing: usize,
        captures: bool,
        us_delta: i32,
        rival_delta: i32,
        creates: bool,
        ends: bool,
    }

    /// Whether the oracle considers pit `local` of `us`'s row playable.
    fn oracle_legal(rs: &Ruleset, pos: &Position, local: usize) -> bool {
        let p = rs.pits_per_side as usize;
        if local >= p {
            return false;
        }
        let us = pos.side();
        let base = if us == Color::White { 0 } else { p };
        let forbidden = pos.tuzdik(us.opponent()).map(|k| base + usize::from(k) - 1);
        pos.pit(base + local) > 0 && forbidden != Some(base + local)
    }

    /// Plays the (non-declining) move from `local` stone by stone.
    fn oracle_move(rs: &Ruleset, pos: &Position, local: usize) -> Expected {
        let p = rs.pits_per_side as usize;
        let ring = 2 * p;
        let us = pos.side();
        let (us_i, rv_i) = if us == Color::White { (0, 1) } else { (1, 0) };
        let base = [0, p];
        let mut pits: Vec<i32> = (0..ring).map(|i| i32::from(pos.pit(i))).collect();
        let mut kazan = [
            i32::from(pos.kazan(Color::White)),
            i32::from(pos.kazan(Color::Black)),
        ];
        // Absolute index of each colour's tuzdik: it sits in the other row.
        let mut tuzdik: [Option<usize>; 2] = [
            pos.tuzdik(Color::White).map(|k| p + usize::from(k) - 1),
            pos.tuzdik(Color::Black).map(|k| usize::from(k) - 1),
        ];
        let before = [kazan[us_i], kazan[rv_i]];
        let tuzdik_at = |t: &[Option<usize>; 2], i: usize| t.iter().position(|&x| x == Some(i));

        let src = base[us_i] + local;
        let n = pits[src];
        pits[src] = 0;
        let mut at = src;
        for k in 0..n {
            if k > 0 || n == 1 {
                at = (at + 1) % ring;
            }
            match tuzdik_at(&tuzdik, at) {
                Some(owner) => kazan[owner] += 1,
                None => pits[at] += 1,
            }
        }

        let in_rival_row = at >= base[rv_i] && at < base[rv_i] + p;
        let mut captures = false;
        let mut creates = false;
        if in_rival_row && tuzdik_at(&tuzdik, at).is_none() {
            let count = pits[at];
            let local_rival = at - base[rv_i];
            let rival_tuzdik_local = pos.tuzdik(us.opponent()).map(|k| usize::from(k) - 1);
            let can_create = rs.tuzdik_enabled
                && count == i32::from(rs.tuzdik_target_count)
                && tuzdik[us_i].is_none()
                && !(rs.forbid_last_pit_tuzdik && local_rival == p - 1)
                && !(rs.forbid_symmetric_tuzdik && rival_tuzdik_local == Some(local_rival));
            if can_create {
                creates = true;
                tuzdik[us_i] = Some(at);
                if rs.tuzdik_captures_on_creation {
                    kazan[us_i] += count;
                    pits[at] = 0;
                }
            } else if count >= 2 && count % 2 == 0 {
                captures = true;
                if rs.capture_leaves_one {
                    kazan[us_i] += count - 1;
                    pits[at] = 1;
                } else {
                    kazan[us_i] += count;
                    pits[at] = 0;
                }
            }
        }

        // Atsyrau: unless the move already won, a rival with nothing to play
        // loses the stones left on the board to the mover (a stone in a
        // tuzdik goes to its owner).
        let threshold = i32::from(rs.win_threshold());
        let won = kazan[0] >= threshold || kazan[1] >= threshold;
        let rival_can_move =
            (base[rv_i]..base[rv_i] + p).any(|i| pits[i] > 0 && tuzdik[us_i] != Some(i));
        if !won && !rival_can_move {
            for (i, stones) in pits.iter_mut().enumerate() {
                let owner = tuzdik_at(&tuzdik, i).unwrap_or(us_i);
                kazan[owner] += *stones;
                *stones = 0;
            }
        }
        let ends = kazan[0] >= threshold
            || kazan[1] >= threshold
            || kazan[0] + kazan[1] == i32::from(rs.total_stones())
            || pos.ply() + 1 >= rs.max_plies;

        let landing = if at >= base[us_i] && at < base[us_i] + p {
            at - base[us_i]
        } else {
            PITS_PER_ROW + (at - base[rv_i])
        };
        Expected {
            landing,
            captures,
            us_delta: kazan[us_i] - before[0],
            rival_delta: kazan[rv_i] - before[1],
            creates,
            ends,
        }
    }

    /// The base block as the layout in `docs/az-encoding.md` defines it.
    fn oracle_base(rs: &Ruleset, pos: &Position) -> Vec<f32> {
        let p = rs.pits_per_side as usize;
        let us = pos.side();
        let rival = us.opponent();
        let base_of = |c: Color| if c == Color::White { 0 } else { p };
        let mut v = vec![0f32; BASE_LEN];
        for c in 0..18 {
            let (color, local) = if c < 9 { (us, c) } else { (rival, c - 9) };
            if local >= p {
                continue;
            }
            let n = pos.pit(base_of(color) + local);
            v[c * 10] = f32::from(n) / f32::from(rs.initial_stones);
            v[c * 10 + 1 + usize::from(n.min(7))] = 1.0;
            v[c * 10 + 9] = if n % 2 == 1 { 1.0 } else { 0.0 };
        }
        if let Some(k) = pos.tuzdik(us) {
            v[180 + usize::from(k) - 1] = 1.0;
        }
        if let Some(k) = pos.tuzdik(rival) {
            v[189 + usize::from(k) - 1] = 1.0;
        }
        let w = f32::from(rs.total_stones() / 2 + 1);
        v[198] = ((w - f32::from(pos.kazan(us))) / w).clamp(0.0, 1.0);
        v[199] = ((w - f32::from(pos.kazan(rival))) / w).clamp(0.0, 1.0);
        v
    }

    /// Compares the whole vector for `pos` against the oracle.
    fn check_position(rs: &Ruleset, pos: &Position) {
        let v = encode_az(rs, pos);
        let unit = f32::from(rs.initial_stones);
        assert_eq!(&v[..BASE_LEN], &oracle_base(rs, pos)[..], "base block");

        for i in 0..PITS_PER_ROW {
            let block = &v[BASE_LEN + i * M..][..M];
            if !oracle_legal(rs, pos, i) {
                assert!(block.iter().all(|&x| x == 0.0), "block {i} must be zero");
                continue;
            }
            let e = oracle_move(rs, pos, i);
            let mut one_hot = [0f32; CANONICAL_PITS];
            one_hot[e.landing] = 1.0;
            assert_eq!(&block[..CANONICAL_PITS], &one_hot, "landing of pit {i}");
            assert_eq!(
                block[CAPTURES],
                f32::from(u8::from(e.captures)),
                "captures {i}"
            );
            assert_eq!(block[US_DELTA], e.us_delta as f32 / unit, "us delta {i}");
            assert_eq!(
                block[RIVAL_DELTA],
                e.rival_delta as f32 / unit,
                "rival delta {i}"
            );
            assert_eq!(
                block[CREATES_TUZDIK],
                f32::from(u8::from(e.creates)),
                "creates {i}"
            );
            assert_eq!(block[ENDS_GAME], f32::from(u8::from(e.ends)), "ends {i}");
        }
    }

    // ----------------------------------------------------------- samples

    /// Positions from fixed-seed random playouts of `rs`, every third ply.
    fn playout_positions(rs: &Ruleset) -> Vec<Position> {
        let mut out = Vec::new();
        for seed in 0..12u64 {
            let mut state = 0x5eed_0000 + seed;
            let mut pos = Position::initial(rs);
            let mut moves = MoveList::new();
            for ply in 0..400 {
                if pos.is_terminal(rs).is_some() {
                    break;
                }
                if ply % 3 == 0 {
                    out.push(pos);
                }
                pos.legal_moves(rs, &mut moves);
                let m = moves[(splitmix64(&mut state) % moves.len() as u64) as usize];
                let _ = pos.make_move(rs, m);
            }
        }
        out
    }

    /// Arbitrary stone-conserving positions built with `from_parts`: random
    /// kazans below the winning threshold, tuzdiks, side and ply, and a few
    /// heavy pits (often 18 stones or more, so sowings wrap the ring).
    fn random_positions(rs: &Ruleset, seed: u64, n: usize) -> Vec<Position> {
        let mut state = seed;
        let mut next = |bound: u64| splitmix64(&mut state) % bound;
        let p = rs.pits_per_side as usize;
        let thr = u64::from(rs.win_threshold());
        let mut out = Vec::new();
        for _ in 0..n {
            let kazan = [next(thr) as u8, next(thr) as u8];
            let mut tuzdik = [0u8; 2];
            if rs.tuzdik_enabled {
                for t in &mut tuzdik {
                    if next(2) == 0 {
                        *t = 1 + next(p as u64) as u8;
                    }
                }
            }
            // A tuzdik pit is empty unless creation does not capture.
            let mut allowed: Vec<usize> = (0..2 * p).collect();
            if rs.tuzdik_captures_on_creation {
                allowed.retain(|&i| {
                    !(tuzdik[0] != 0 && i == p + usize::from(tuzdik[0]) - 1)
                        && !(tuzdik[1] != 0 && i == usize::from(tuzdik[1]) - 1)
                });
            }
            let hot = [
                allowed[next(allowed.len() as u64) as usize],
                allowed[next(allowed.len() as u64) as usize],
            ];
            let mut pits = vec![0u8; 2 * p];
            let on_board = rs.total_stones() - u16::from(kazan[0]) - u16::from(kazan[1]);
            for _ in 0..on_board {
                let at = if next(2) == 0 {
                    hot[next(2) as usize]
                } else {
                    allowed[next(allowed.len() as u64) as usize]
                };
                pits[at] += 1;
            }
            let side = if next(2) == 0 {
                Color::White
            } else {
                Color::Black
            };
            let ply = if next(4) == 0 {
                rs.max_plies - 1
            } else {
                next(u64::from(rs.max_plies)) as u16
            };
            out.push(Position::from_parts(rs, &pits, kazan, tuzdik, side, ply));
        }
        out
    }

    #[test]
    fn layout_constants_match_the_documented_layout() {
        assert_eq!(BASE_LEN, 200);
        assert_eq!(MOVE_FEATURES, 23);
        assert_eq!(MOVE_BLOCK_LEN, 207);
        assert_eq!(AZ_INPUT_LEN, 407);
    }

    #[test]
    fn every_block_matches_the_oracle_on_random_playouts() {
        let mut checked = 0;
        for rs in rulesets() {
            for pos in playout_positions(&rs) {
                check_position(&rs, &pos);
                checked += 1;
            }
        }
        assert!(checked > 2000, "only {checked} positions sampled");
    }

    #[test]
    fn every_block_matches_the_oracle_on_random_from_parts_positions() {
        let mut heavy = 0;
        let mut checked = 0;
        for (k, rs) in rulesets().iter().enumerate() {
            for pos in random_positions(rs, 0xA2_0000 + k as u64, 1500) {
                check_position(rs, &pos);
                checked += 1;
                heavy += usize::from(pos.pits().iter().any(|&n| n >= 18));
            }
        }
        assert!(checked >= 12_000);
        assert!(
            heavy > 1000,
            "only {heavy} positions had a pit of 18+ stones"
        );
    }

    #[test]
    fn samples_exercise_captures_tuzdiks_and_game_ends() {
        let mut seen = [false; 3];
        for rs in rulesets() {
            let samples = playout_positions(&rs)
                .into_iter()
                .chain(random_positions(&rs, 77, 500));
            for pos in samples {
                let v = encode_az(&rs, &pos);
                for i in 0..PITS_PER_ROW {
                    let block = &v[BASE_LEN + i * M..][..M];
                    seen[0] |= block[CAPTURES] == 1.0;
                    seen[1] |= block[CREATES_TUZDIK] == 1.0;
                    seen[2] |= block[ENDS_GAME] == 1.0;
                }
            }
        }
        assert_eq!(seen, [true; 3], "captures, tuzdik creations, game ends");
    }

    // ------------------------------------------------- hand-built cases

    /// The move block of canonical pit `i`.
    fn block(v: &[f32; AZ_INPUT_LEN], i: usize) -> &[f32] {
        &v[BASE_LEN + i * M..][..M]
    }

    /// A one-hot landing vector with the given canonical index.
    fn landing(c: usize) -> [f32; CANONICAL_PITS] {
        let mut l = [0f32; CANONICAL_PITS];
        l[c] = 1.0;
        l
    }

    /// Kazakh position with White to move from the given `(abs, stones)`
    /// pits (all others empty), the given kazans and tuzdiks.
    fn kazakh(pits: &[(usize, u8)], kazan: [u8; 2], tuzdik: [u8; 2], rs: &Ruleset) -> Position {
        let mut board = vec![0u8; rs.total_pits()];
        for &(i, n) in pits {
            board[i] = n;
        }
        Position::from_parts(rs, &board, kazan, tuzdik, Color::White, 10)
    }

    #[test]
    fn three_stones_on_a_rival_pit_create_a_tuzdik_but_not_on_the_last_pit() {
        let rs = Ruleset::kazakh();
        // Pit 8 holds 2: one stone back into pit 8, the last on black pit 0
        // (abs 9), which holds 2 and becomes 3: a tuzdik, 3 stones taken.
        let pos = kazakh(&[(8, 2), (9, 2), (15, 4), (0, 20)], [67, 67], [0, 0], &rs);
        let v = encode_az(&rs, &pos);
        let b = block(&v, 8);
        assert_eq!(&b[..18], &landing(9));
        assert_eq!(b[CAPTURES], 0.0);
        assert_eq!(b[US_DELTA], 3.0 / 9.0);
        assert_eq!(b[RIVAL_DELTA], 0.0);
        assert_eq!(b[CREATES_TUZDIK], 1.0);
        assert_eq!(b[ENDS_GAME], 0.0);

        // 10 stones from pit 8 end on black's last pit (abs 17), which holds
        // 2 and becomes 3: forbidden as a tuzdik in kazakh, odd so no capture.
        let pos = kazakh(&[(8, 10), (17, 2), (0, 20)], [65, 65], [0, 0], &rs);
        let v = encode_az(&rs, &pos);
        let b = block(&v, 8);
        assert_eq!(&b[..18], &landing(17));
        assert_eq!(b[CAPTURES], 0.0);
        assert_eq!(b[US_DELTA], 0.0);
        assert_eq!(b[CREATES_TUZDIK], 0.0);
        assert_eq!(b[ENDS_GAME], 0.0);
    }

    #[test]
    fn the_last_stone_into_our_own_tuzdik_is_never_a_capture() {
        // Creation keeps the stones in the pit here, so the tuzdik pit
        // holds 1 and the count the sowing sees is an even 2.
        let rs = Ruleset {
            tuzdik_captures_on_creation: false,
            ..Ruleset::kazakh()
        };
        // Our tuzdik is black pit 2 (abs 11). Pit 8 holds 4: pits 8, 9, 10
        // and then the tuzdik, whose stone goes to our kazan.
        let pos = kazakh(&[(8, 4), (11, 1), (0, 20)], [68, 69], [3, 0], &rs);
        let v = encode_az(&rs, &pos);
        let b = block(&v, 8);
        assert_eq!(&b[..18], &landing(11));
        assert_eq!(b[CAPTURES], 0.0);
        assert_eq!(b[US_DELTA], 1.0 / 9.0);
        assert_eq!(b[RIVAL_DELTA], 0.0);
        assert_eq!(b[CREATES_TUZDIK], 0.0);
        assert_eq!(b[ENDS_GAME], 0.0);
    }

    #[test]
    fn emptying_the_rival_row_adds_the_atsyrau_sweep_and_ends_the_game() {
        let rs = Ruleset::kazakh();
        // Pit 8 holds 1: it moves to black pit 0 (abs 9), which holds 1 and
        // becomes an even 2, captured. Black then has nothing to play, so
        // white sweeps its remaining 5 stones from pit 0: 2 + 5 = 7.
        let pos = kazakh(&[(8, 1), (9, 1), (0, 5)], [77, 78], [0, 0], &rs);
        let v = encode_az(&rs, &pos);
        let b = block(&v, 8);
        assert_eq!(&b[..18], &landing(9));
        assert_eq!(b[CAPTURES], 1.0);
        assert_eq!(b[US_DELTA], 7.0 / 9.0);
        assert_eq!(b[RIVAL_DELTA], 0.0);
        assert_eq!(b[CREATES_TUZDIK], 0.0);
        assert_eq!(b[ENDS_GAME], 1.0);
    }

    #[test]
    fn capture_leaves_one_still_flags_the_capture_with_one_stone_less() {
        let rs = Ruleset {
            capture_leaves_one: true,
            ..Ruleset::kazakh()
        };
        // As above but black keeps a stone elsewhere: the capture of 2
        // leaves one behind, so we gain 1.
        let pos = kazakh(&[(8, 1), (9, 1), (14, 3), (0, 5)], [76, 76], [0, 0], &rs);
        let v = encode_az(&rs, &pos);
        let b = block(&v, 8);
        assert_eq!(b[CAPTURES], 1.0);
        assert_eq!(b[US_DELTA], 1.0 / 9.0);
    }

    #[test]
    fn absent_and_empty_pits_leave_their_move_block_zero() {
        let rs = Ruleset::bestemshi();
        let v = encode_az(&rs, &Position::initial(&rs));
        for i in 0..PITS_PER_ROW {
            let b = block(&v, i);
            if i < 5 {
                assert_eq!(b[..18].iter().sum::<f32>(), 1.0, "legal pit {i}");
            } else {
                assert!(b.iter().all(|&x| x == 0.0), "absent pit {i}");
            }
        }
        // An empty real pit has no move either.
        let pos = Position::from_parts(
            &rs,
            &[0, 5, 5, 5, 5, 5, 5, 5, 5, 5],
            [5, 0],
            [0, 0],
            Color::White,
            0,
        );
        assert!(block(&encode_az(&rs, &pos), 0).iter().all(|&x| x == 0.0));
    }

    #[test]
    fn initial_kazakh_position_has_the_hand_computed_base_block() {
        let rs = Ruleset::kazakh();
        let v = encode_az(&rs, &Position::initial(&rs));
        // 9 stones: count 1.0, bucket "7 or more" (index 1 + 7), odd.
        let pit = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0];
        for c in 0..18 {
            assert_eq!(&v[c * 10..c * 10 + 10], &pit, "pit {c}");
        }
        assert!(v[180..198].iter().all(|&x| x == 0.0), "no tuzdik yet");
        assert_eq!(v[198], 1.0);
        assert_eq!(v[199], 1.0);
        // Pit 0: 9 stones from pit 0 end on our own pit 8; no capture.
        let b = block(&v, 0);
        assert_eq!(&b[..18], &landing(8));
        assert_eq!(b[CAPTURES], 0.0);
        // Pit 1 ends on rival pit 0 (canonical 9), 10 stones, captured.
        let b = block(&v, 1);
        assert_eq!(&b[..18], &landing(9));
        assert_eq!(b[CAPTURES], 1.0);
        assert_eq!(b[US_DELTA], 10.0 / 9.0);
    }

    #[test]
    fn a_position_with_both_tuzdiks_has_the_hand_computed_base_block() {
        let rs = Ruleset::kazakh();
        // 5 stones everywhere (90), kazans 30 and 42. White's tuzdik is
        // black pit 3 (local index 2), black's is white pit 5 (local 4).
        let pos = Position::from_parts(&rs, &[5; 18], [30, 42], [3, 5], Color::White, 0);
        let v = encode_az(&rs, &pos);
        let pit = [5.0 / 9.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0];
        for c in 0..18 {
            assert_eq!(&v[c * 10..c * 10 + 10], &pit, "pit {c}");
        }
        let mut ours = [0f32; 9];
        ours[2] = 1.0;
        let mut theirs = [0f32; 9];
        theirs[4] = 1.0;
        assert_eq!(&v[180..189], &ours);
        assert_eq!(&v[189..198], &theirs);
        assert_eq!(v[198], 52.0 / 82.0);
        assert_eq!(v[199], 40.0 / 82.0);

        // Seen from Black the roles swap and the distances too.
        let pos = Position::from_parts(&rs, &[5; 18], [30, 42], [3, 5], Color::Black, 0);
        let v = encode_az(&rs, &pos);
        let mut ours = [0f32; 9];
        ours[4] = 1.0;
        let mut theirs = [0f32; 9];
        theirs[2] = 1.0;
        assert_eq!(&v[180..189], &ours);
        assert_eq!(&v[189..198], &theirs);
        assert_eq!(v[198], 40.0 / 82.0);
        assert_eq!(v[199], 52.0 / 82.0);
    }

    #[test]
    fn distance_to_victory_is_clamped_at_zero() {
        let rs = Ruleset::kazakh();
        let mut pits = [0u8; 18];
        pits[0] = 62;
        let pos = Position::from_parts(&rs, &pits, [90, 10], [0, 0], Color::White, 0);
        let v = encode_az(&rs, &pos);
        assert_eq!(v[198], 0.0);
        assert_eq!(v[199], 72.0 / 82.0);
    }

    #[test]
    fn absent_pits_are_all_zero_and_empty_real_pits_set_bucket_zero() {
        let rs = Ruleset::bestemshi();
        let pos = Position::from_parts(
            &rs,
            &[0, 5, 5, 5, 5, 5, 5, 5, 5, 5],
            [5, 0],
            [0, 0],
            Color::White,
            0,
        );
        let v = encode_az(&rs, &pos);
        // Real empty pit: count 0, bucket 0 set, even.
        assert_eq!(
            &v[0..10],
            &[0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]
        );
        // Pits past the fifth of either row: all ten values zero.
        for local in 5..9 {
            assert!(v[local * 10..local * 10 + 10].iter().all(|&x| x == 0.0));
            assert!(v[(9 + local) * 10..(9 + local) * 10 + 10]
                .iter()
                .all(|&x| x == 0.0));
        }
        assert_eq!(v[10], 1.0, "5 stones out of an initial 5");
    }

    // -------------------------------------------------------------- twin

    /// The same physical position seen from the other colour: rows, kazans
    /// and tuzdik slots swapped and the side to move flipped.
    fn colour_swapped_twin(rs: &Ruleset, pos: &Position) -> Position {
        let p = rs.pits_per_side as usize;
        let mut pits = vec![0u8; 2 * p];
        for color in [Color::White, Color::Black] {
            for j in 0..p {
                pits[Position::row_base(rs, color.opponent()) + j] =
                    pos.pit(Position::row_base(rs, color) + j);
            }
        }
        let tuz = |c: Color| pos.tuzdik(c).unwrap_or(0);
        Position::from_parts(
            rs,
            &pits,
            [pos.kazan(Color::Black), pos.kazan(Color::White)],
            [tuz(Color::Black), tuz(Color::White)],
            pos.side().opponent(),
            pos.ply(),
        )
    }

    #[test]
    fn colour_swapped_twin_gives_the_identical_vector() {
        for rs in rulesets() {
            let samples = playout_positions(&rs)
                .into_iter()
                .chain(random_positions(&rs, 99, 300));
            for pos in samples {
                let twin = colour_swapped_twin(&rs, &pos);
                assert_eq!(
                    encode_az(&rs, &pos)[..],
                    encode_az(&rs, &twin)[..],
                    "the vector depends on colour"
                );
            }
        }
    }
}
