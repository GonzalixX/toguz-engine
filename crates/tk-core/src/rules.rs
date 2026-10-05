//! The rules themselves: move generation, sowing, captures, tuzdik creation,
//! atsyrau and game end (brief §2.1, ADR 0005, ADR 0006).
//!
//! Nothing here allocates, so the search can call it hundreds of millions of
//! times.

use crate::moves::{Move, MoveList};
use crate::position::{Color, Outcome, Position, Termination, Undo};
use crate::ruleset::Ruleset;

impl Position {
    // ---------------------------------------------------------------- state
    // Small mutators that keep the incremental Zobrist key in sync (ADR 0004).

    /// Sets pit `i` to `value`, keeping the incremental key in sync.
    #[inline]
    fn set_pit(&mut self, i: usize, value: u8) {
        let tbl = &crate::zobrist::ZOBRIST.pit[i];
        self.key ^= tbl[self.pits[i] as usize] ^ tbl[value as usize];
        self.pits[i] = value;
    }

    /// Adds `n` stones to `color`'s kazan, keeping the key in sync.
    #[inline]
    fn add_to_kazan(&mut self, color: Color, n: u8) {
        if n == 0 {
            return;
        }
        let c = color.index();
        let tbl = &crate::zobrist::ZOBRIST.kazan[c];
        let new = self.kazan[c] + n;
        self.key ^= tbl[self.kazan[c] as usize] ^ tbl[new as usize];
        self.kazan[c] = new;
    }

    /// Records `owner`'s tuzdik at 1-based rival-row index `index`.
    #[inline]
    fn set_tuzdik(&mut self, owner: Color, index: u8) {
        let o = owner.index();
        let tbl = &crate::zobrist::ZOBRIST.tuzdik[o];
        self.key ^= tbl[self.tuzdik[o] as usize] ^ tbl[index as usize];
        self.tuzdik[o] = index;
    }

    /// Flips the side to move, keeping the key in sync.
    #[inline]
    fn flip_side(&mut self) {
        self.side = self.side.opponent();
        self.key ^= crate::zobrist::ZOBRIST.side;
    }

    /// Distributes every stone still on the board between the two kazans,
    /// mutating the position: each pit is emptied and its stones credited to
    /// its tuzdik's owner when it sits inside one, or to `default` otherwise.
    ///
    /// Used by the atsyrau sweep inside [`Position::make_move`] (ADR 0005
    /// step 2): `default` is the player who just moved, who collects both
    /// rows except for stones parked in a tuzdik, which always go to that
    /// tuzdik's owner instead (`docs/rules-open-questions.md` Q2 addendum).
    fn sweep_board_into_kazans(&mut self, rs: &Ruleset, default: Color) {
        let mut white_gain = 0u8;
        let mut black_gain = 0u8;
        for idx in 0..rs.total_pits() {
            let stones = self.pits[idx];
            if stones == 0 {
                continue;
            }
            match self.tuzdik_owner_at(rs, idx).unwrap_or(default) {
                Color::White => white_gain += stones,
                Color::Black => black_gain += stones,
            }
            self.set_pit(idx, 0);
        }
        self.add_to_kazan(Color::White, white_gain);
        self.add_to_kazan(Color::Black, black_gain);
    }

    /// Read-only counterpart of [`Position::sweep_board_into_kazans`]: how the
    /// stones still on the board would split between the two kazans without
    /// mutating anything. `default(abs)` decides the owner of a pit that is
    /// not inside a tuzdik.
    ///
    /// Used by [`Position::is_terminal`] for the two adjudications that must
    /// not mutate: the virtual atsyrau adjudication of a position that was
    /// never played through `make_move`, and the `max_plies` row hand-out.
    fn split_board_stones(&self, rs: &Ruleset, default: impl Fn(usize) -> Color) -> (u16, u16) {
        let mut white = 0u16;
        let mut black = 0u16;
        for idx in 0..rs.total_pits() {
            let stones = u16::from(self.pits[idx]);
            if stones == 0 {
                continue;
            }
            match self
                .tuzdik_owner_at(rs, idx)
                .unwrap_or_else(|| default(idx))
            {
                Color::White => white += stones,
                Color::Black => black += stones,
            }
        }
        (white, black)
    }

    // ----------------------------------------------------------- generation

    /// Appends every legal move to `out`, which is cleared first.
    ///
    /// A pit is a legal source when it belongs to the side to move, holds at
    /// least one stone and is not the rival's tuzdik. When
    /// [`Ruleset::tuzdik_mandatory`] is `false` and the sowing would create a
    /// tuzdik, both the creating move and its
    /// [`Move::DECLINE_TUZDIK`] twin are emitted (ADR 0006); that path
    /// simulates the sowing and is therefore slower, which is why it is not
    /// the default.
    pub fn legal_moves(&self, rs: &Ruleset, out: &mut MoveList) {
        out.clear();
        let base = Self::row_base(rs, self.side);
        let forbidden = self.tuzdik_index(rs, self.side.opponent());
        let optional_tuzdik = rs.tuzdik_enabled && !rs.tuzdik_mandatory;
        for rel in 0..rs.pits_per_side as usize {
            let abs = base + rel;
            if self.pits[abs] == 0 || forbidden == Some(abs) {
                continue;
            }
            let m = Move::new(rel as u8);
            out.push(m);
            if optional_tuzdik {
                let (last, stones) = self.sow_preview(rs, abs);
                if self.tuzdik_created_by(rs, last, stones) {
                    out.push(Move::declining(rel as u8));
                }
            }
        }
    }

    /// Convenience wrapper around [`Position::legal_moves`].
    #[must_use]
    pub fn legal_move_list(&self, rs: &Ruleset) -> MoveList {
        let mut list = MoveList::new();
        self.legal_moves(rs, &mut list);
        list
    }

    /// Whether the side to move has any pit it may empty.
    ///
    /// Equivalent to "its row is not empty" under the default rule sets, where
    /// a tuzdik always holds zero stones; the stricter form also rules out a
    /// deadlock when [`Ruleset::tuzdik_captures_on_creation`] is `false`.
    #[must_use]
    pub fn has_legal_move(&self, rs: &Ruleset) -> bool {
        let base = Self::row_base(rs, self.side);
        let forbidden = self.tuzdik_index(rs, self.side.opponent());
        (0..rs.pits_per_side as usize)
            .any(|rel| self.pits[base + rel] != 0 && forbidden != Some(base + rel))
    }

    // --------------------------------------------------------------- sowing

    /// Where the last stone of the sowing from `src_abs` lands, and how many
    /// stones that pit would then hold.
    ///
    /// Pure arithmetic, no mutation, nothing is allocated. `src_abs` is an
    /// absolute pit index (see [`Position::row_base`]) of a pit that holds at
    /// least one stone (checked with a `debug_assert!`); it is not checked
    /// against the rival's tuzdik, so a caller that wants only legal moves
    /// must filter first. Returns `(landing_abs, count)`: the absolute index
    /// of the pit the last stone reaches, and the number of stones it would
    /// then hold, counting every stone the sowing itself drops there (a
    /// sowing that goes round the whole ring passes the same pit more than
    /// once).
    ///
    /// The count is only meaningful when the landing pit is not a tuzdik: a
    /// stone falling into a tuzdik goes straight to its owner's kazan and
    /// never increases the pit. Whether the landing pit is a tuzdik is
    /// answered by [`Position::tuzdik_owner_at`]. The count is the one the
    /// capture and tuzdik-creation rules look at, before either is applied.
    #[must_use]
    pub fn sow_preview(&self, rs: &Ruleset, src_abs: usize) -> (usize, u8) {
        let ring = rs.total_pits();
        let n = self.pits[src_abs] as usize;
        debug_assert!(n > 0, "sowing from an empty pit");
        // With a single stone the source stays empty and the stone goes to the
        // next pit; otherwise the first stone falls back into the source.
        let start = if n == 1 {
            (src_abs + 1) % ring
        } else {
            src_abs
        };
        let laps = n / ring;
        let rem = n % ring;
        let last = (start + (n - 1) % ring) % ring;
        let j_last = (n - 1) % ring;
        let added = laps + usize::from(j_last < rem);
        let before = if last == src_abs {
            0
        } else {
            self.pits[last] as usize
        };
        (last, (before + added) as u8)
    }

    /// Whether a last stone landing on `last_abs` and leaving `stones` there
    /// creates a tuzdik for the side to move.
    pub(crate) fn tuzdik_created_by(&self, rs: &Ruleset, last_abs: usize, stones: u8) -> bool {
        if !rs.tuzdik_enabled || stones != rs.tuzdik_target_count {
            return false;
        }
        if self.tuzdik_owner_at(rs, last_abs).is_some() {
            return false; // the stone went straight to a kazan
        }
        let mover = self.side;
        if self.tuzdik[mover.index()] != 0 {
            return false; // at most one tuzdik per player, for the whole game
        }
        let rival = mover.opponent();
        let rival_base = Self::row_base(rs, rival);
        let p = rs.pits_per_side as usize;
        if last_abs < rival_base || last_abs >= rival_base + p {
            return false; // only rival pits can become a tuzdik
        }
        let index1 = last_abs - rival_base + 1;
        if rs.forbid_last_pit_tuzdik && index1 == p {
            return false;
        }
        if rs.forbid_symmetric_tuzdik && usize::from(self.tuzdik[rival.index()]) == index1 {
            return false;
        }
        true
    }

    /// Plays `m` and returns the snapshot needed to take it back.
    ///
    /// Besides sowing, capturing and creating tuzdiks, this applies the
    /// atsyrau sweep (ADR 0005 step 2): if the player about to move has no
    /// move left and the game has not already been won on the threshold, the
    /// player who just moved collects every stone still on the board.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if `m` is not legal in this position or if the
    /// stone-conservation invariant breaks.
    pub fn make_move(&mut self, rs: &Ruleset, m: Move) -> Undo {
        let undo = Undo(*self);
        let ring = rs.total_pits();
        let mover = self.side;
        let src_abs = Self::row_base(rs, mover) + m.source() as usize;

        debug_assert!(
            usize::from(m.source()) < rs.pits_per_side as usize,
            "source pit outside the board"
        );
        debug_assert!(self.pits[src_abs] > 0, "sowing from an empty pit");
        debug_assert!(
            self.tuzdik_index(rs, mover.opponent()) != Some(src_abs),
            "a tuzdik cannot be a source pit"
        );
        debug_assert!(
            !m.declines_tuzdik() || (rs.tuzdik_enabled && !rs.tuzdik_mandatory),
            "DECLINE_TUZDIK is only legal when tuzdik is enabled and optional"
        );

        let n = self.pits[src_abs] as usize;
        let start = if n == 1 {
            (src_abs + 1) % ring
        } else {
            src_abs
        };
        self.set_pit(src_abs, 0);

        // Distribute lap by lap instead of stone by stone: every pit of the
        // ring gets `laps` stones and the first `rem` pits from `start` get
        // one more.
        let laps = (n / ring) as u8;
        let rem = n % ring;
        let touched = if laps > 0 { ring } else { rem };
        let white_tuzdik = self.tuzdik_index(rs, Color::White);
        let black_tuzdik = self.tuzdik_index(rs, Color::Black);
        let mut white_gain = 0u8;
        let mut black_gain = 0u8;
        for j in 0..touched {
            let idx = if start + j >= ring {
                start + j - ring
            } else {
                start + j
            };
            let add = laps + u8::from(j < rem);
            // A tuzdik is never skipped: the stones land in it and go straight
            // to its owner's kazan.
            if white_tuzdik == Some(idx) {
                white_gain += add;
            } else if black_tuzdik == Some(idx) {
                black_gain += add;
            } else {
                self.set_pit(idx, self.pits[idx] + add);
            }
        }
        self.add_to_kazan(Color::White, white_gain);
        self.add_to_kazan(Color::Black, black_gain);

        // Capture or tuzdik creation, decided by the pit the last stone
        // reached.
        let last = (start + (n - 1) % ring) % ring;
        let rival = mover.opponent();
        let rival_base = Self::row_base(rs, rival);
        let in_rival_row = last >= rival_base && last < rival_base + rs.pits_per_side as usize;
        if in_rival_row && white_tuzdik != Some(last) && black_tuzdik != Some(last) {
            let stones = self.pits[last];
            // Declining an available tuzdik must fall through to the
            // capture check below instead of skipping it (Q2): otherwise a
            // decline would silently "swallow" a capture that would
            // otherwise apply.
            let creates_tuzdik = !m.declines_tuzdik() && self.tuzdik_created_by(rs, last, stones);
            if creates_tuzdik {
                self.set_tuzdik(mover, (last - rival_base + 1) as u8);
                if rs.tuzdik_captures_on_creation {
                    self.set_pit(last, 0);
                    self.add_to_kazan(mover, stones);
                }
            } else if stones >= 2 && stones.is_multiple_of(2) {
                if rs.capture_leaves_one {
                    self.set_pit(last, 1);
                    self.add_to_kazan(mover, stones - 1);
                } else {
                    self.set_pit(last, 0);
                    self.add_to_kazan(mover, stones);
                }
            }
        }

        self.ply += 1;
        self.flip_side();

        // ADR 0005: the win threshold is checked before atsyrau, so a move
        // that both wins and empties the rival's row does not sweep the board.
        let threshold = rs.win_threshold();
        let won = u16::from(self.kazan[0]) >= threshold || u16::from(self.kazan[1]) >= threshold;
        if !won && !self.has_legal_move(rs) {
            self.sweep_board_into_kazans(rs, mover);
        }

        debug_assert!(
            self.conserves_stones(rs),
            "stone conservation violated after a move"
        );
        undo
    }

    /// Takes back the move that produced `u`, restoring the position bit for
    /// bit (ADR 0003).
    #[inline]
    pub fn unmake_move(&mut self, u: Undo) {
        *self = u.0;
    }

    // ------------------------------------------------------------ game over

    /// The outcome if the game is over, in the order fixed by ADR 0005:
    /// win threshold, atsyrau, empty board, ply limit. Read-only: it never
    /// mutates, even for the two adjudications that hand out stones still on
    /// the board (atsyrau and `max_plies`).
    #[must_use]
    pub fn is_terminal(&self, rs: &Ruleset) -> Option<Outcome> {
        let white = u16::from(self.kazan[0]);
        let black = u16::from(self.kazan[1]);
        let threshold = rs.win_threshold();
        if white >= threshold || black >= threshold {
            return Some(Outcome::from_score(
                (self.kazan[0], self.kazan[1]),
                Termination::Threshold,
            ));
        }
        // Atsyrau, adjudicated virtually: only when stones remain on the
        // board. A position reached through `make_move`'s own atsyrau sweep
        // (ADR 0005 step 2) has already had its board emptied there, so it
        // falls through to the `BoardEmpty` branch below instead --
        // `Position` keeps no record of *why* the board is empty, so the two
        // situations are not distinguishable from state alone once the sweep
        // has happened (see the ADR 0005 addendum and the Q2 addendum in
        // `docs/rules-open-questions.md`).
        if white + black < rs.total_stones() && !self.has_legal_move(rs) {
            let (w_extra, b_extra) = self.split_board_stones(rs, |_| self.side.opponent());
            let w = white + w_extra;
            let b = black + b_extra;
            return Some(Outcome::from_score(
                (w as u8, b as u8),
                Termination::Atsyrau,
            ));
        }
        if white + black == rs.total_stones() {
            return Some(Outcome::from_score(
                (self.kazan[0], self.kazan[1]),
                Termination::BoardEmpty,
            ));
        }
        if self.ply >= rs.max_plies {
            // Virtual adjudication: each pit goes to its row's owner, except
            // a pit sitting inside a tuzdik, which goes to that tuzdik's
            // owner instead (Q2 addendum). Nothing is mutated.
            let (w_extra, b_extra) = self.split_board_stones(rs, |idx| {
                if idx < Self::row_base(rs, Color::Black) {
                    Color::White
                } else {
                    Color::Black
                }
            });
            let w = white + w_extra;
            let b = black + b_extra;
            return Some(Outcome::from_score(
                (w as u8, b as u8),
                Termination::MaxPlies,
            ));
        }
        None
    }
}

/// The core rules contract from `docs/history/project-brief.md` §4.1.
///
/// [`Position`] provides all of these as inherent methods; the trait exists so
/// that downstream code can be written against the contract. Prefer the
/// inherent methods on the hot path.
pub trait PositionOps {
    /// Appends every legal move to `out`, which is cleared first.
    fn legal_moves(&self, rs: &Ruleset, out: &mut MoveList);
    /// Plays `m`, returning the information needed to take it back.
    fn make_move(&mut self, rs: &Ruleset, m: Move) -> Undo;
    /// Takes back the move that produced `u`.
    fn unmake_move(&mut self, u: Undo);
    /// The outcome, if the game is over.
    fn is_terminal(&self, rs: &Ruleset) -> Option<Outcome>;
    /// The Zobrist key.
    fn zobrist(&self) -> u64;
}

impl PositionOps for Position {
    fn legal_moves(&self, rs: &Ruleset, out: &mut MoveList) {
        Position::legal_moves(self, rs, out);
    }

    fn make_move(&mut self, rs: &Ruleset, m: Move) -> Undo {
        Position::make_move(self, rs, m)
    }

    fn unmake_move(&mut self, u: Undo) {
        Position::unmake_move(self, u);
    }

    fn is_terminal(&self, rs: &Ruleset) -> Option<Outcome> {
        Position::is_terminal(self, rs)
    }

    fn zobrist(&self) -> u64 {
        Position::zobrist(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::position::Winner;

    /// Builds a test position from the two rows, parking the stones that are
    /// missing from the board in the kazans, split as evenly as possible so
    /// that neither side is accidentally past the win threshold.
    fn board(rs: &Ruleset, white: &[u8], black: &[u8], tuzdik: [u8; 2], side: Color) -> Position {
        let mut pits = Vec::with_capacity(rs.total_pits());
        pits.extend_from_slice(white);
        pits.extend_from_slice(black);
        let on_board: u16 = pits.iter().map(|&p| u16::from(p)).sum();
        let slack = rs.total_stones() - on_board;
        let kazan = [(slack / 2) as u8, (slack - slack / 2) as u8];
        Position::from_parts(rs, &pits, kazan, tuzdik, side, 0)
    }

    fn play(pos: &mut Position, rs: &Ruleset, pit1: u8) -> Undo {
        pos.make_move(rs, Move::new(pit1 - 1))
    }

    // ------------------------------------------------------------- openings

    #[test]
    fn opening_move_count_and_captures() {
        for rs in [Ruleset::kazakh(), Ruleset::kozdatu(), Ruleset::bestemshi()] {
            let p = rs.pits_per_side;
            let start = Position::initial(&rs);
            let moves = start.legal_move_list(&rs);
            assert_eq!(moves.len(), p as usize);

            for pit1 in 1..=p {
                let mut pos = start;
                play(&mut pos, &rs, pit1);
                let captured = pos.kazan(Color::White);
                if pit1 == 1 {
                    assert_eq!(captured, 0, "pit 1 must not capture ({p} pits)");
                } else {
                    assert_eq!(
                        captured,
                        rs.initial_stones + 1,
                        "pit {pit1} must capture one full pit ({p} pits)"
                    );
                }
            }
        }
    }

    #[test]
    fn opening_notation() {
        let rs = Ruleset::kazakh();
        let start = Position::initial(&rs);
        let expected = ["19", "21", "32", "43", "54", "65", "76", "87", "98"];
        for (i, want) in expected.iter().enumerate() {
            let m = Move::new(i as u8);
            assert_eq!(&start.move_to_notation(&rs, m), want);
            assert_eq!(start.parse_move(&rs, want).unwrap(), m);
        }
    }

    // -------------------------------------------------------------- sowing

    #[test]
    fn a_single_stone_goes_to_the_next_pit() {
        let rs = Ruleset::kazakh();
        let mut pos = board(
            &rs,
            &[1, 0, 0, 0, 0, 0, 0, 0, 0],
            &[1, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 0],
            Color::White,
        );
        play(&mut pos, &rs, 1);
        assert_eq!(pos.pit(0), 0, "the source is left empty");
        assert_eq!(pos.pit(1), 1, "the stone moved on to the next pit");
    }

    #[test]
    fn the_first_stone_stays_in_the_source() {
        let rs = Ruleset::kazakh();
        let mut pos = board(
            &rs,
            &[3, 0, 0, 0, 0, 0, 0, 0, 0],
            &[1, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 0],
            Color::White,
        );
        play(&mut pos, &rs, 1);
        assert_eq!(pos.pit(0), 1);
        assert_eq!(pos.pit(1), 1);
        assert_eq!(pos.pit(2), 1);
    }

    #[test]
    fn a_full_lap_refills_the_source_and_feeds_a_tuzdik() {
        let rs = Ruleset::kazakh();
        // Black owns a tuzdik at White's pit 5 (absolute index 4).
        let mut pos = board(
            &rs,
            &[19, 0, 0, 0, 0, 0, 0, 0, 0],
            &[1, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 5],
            Color::White,
        );
        let black_before = pos.kazan(Color::Black);
        play(&mut pos, &rs, 1);
        // 19 stones over 18 pits: one lap for everybody plus one extra for the
        // first pit, which is the source itself.
        assert_eq!(pos.pit(0), 2, "the source receives stones on a full lap");
        assert_eq!(pos.pit(4), 0, "the tuzdik never keeps a stone");
        assert_eq!(
            pos.kazan(Color::Black),
            black_before + 1,
            "the stone that fell into Black's tuzdik went to Black's kazan"
        );
        assert_eq!(pos.pit(9), 1 + 1, "Black's first pit got its lap stone");
    }

    #[test]
    fn a_tuzdik_of_the_mover_also_collects_during_their_own_move() {
        let rs = Ruleset::kazakh();
        // White owns a tuzdik at Black's pit 2 (absolute index 10).
        let mut pos = board(
            &rs,
            &[0, 0, 0, 0, 0, 0, 0, 0, 4],
            &[1, 0, 0, 0, 0, 0, 0, 0, 0],
            [2, 0],
            Color::White,
        );
        let white_before = pos.kazan(Color::White);
        play(&mut pos, &rs, 9);
        assert_eq!(pos.pit(10), 0);
        assert_eq!(pos.kazan(Color::White), white_before + 1);
    }

    // ------------------------------------------------------------- captures

    #[test]
    fn an_even_rival_pit_is_captured() {
        let rs = Ruleset::kazakh();
        let mut pos = board(
            &rs,
            &[0, 0, 0, 0, 0, 0, 0, 0, 2],
            &[7, 1, 0, 0, 0, 0, 0, 0, 0],
            [0, 0],
            Color::White,
        );
        let before = pos.kazan(Color::White);
        play(&mut pos, &rs, 9); // 2 stones: one stays, one lands on black pit 1
        assert_eq!(pos.pit(9), 0);
        assert_eq!(pos.kazan(Color::White), before + 8);
    }

    #[test]
    fn an_odd_rival_pit_is_not_captured() {
        let rs = Ruleset::kazakh();
        let mut pos = board(
            &rs,
            &[0, 0, 0, 0, 0, 0, 0, 0, 2],
            &[6, 1, 0, 0, 0, 0, 0, 0, 0],
            [0, 0],
            Color::White,
        );
        let before = pos.kazan(Color::White);
        play(&mut pos, &rs, 9);
        assert_eq!(pos.pit(9), 7);
        assert_eq!(pos.kazan(Color::White), before);
    }

    #[test]
    fn own_pits_are_never_captured() {
        let rs = Ruleset::kazakh();
        let mut pos = board(
            &rs,
            &[2, 1, 0, 0, 0, 0, 0, 0, 0],
            &[1, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 0],
            Color::White,
        );
        let before = pos.kazan(Color::White);
        play(&mut pos, &rs, 1); // last stone lands on own pit 2, leaving 2
        assert_eq!(pos.pit(1), 2);
        assert_eq!(pos.kazan(Color::White), before);
    }

    #[test]
    fn capture_leaves_one_when_the_option_is_set() {
        let rs = Ruleset {
            capture_leaves_one: true,
            ..Ruleset::kazakh()
        };
        let mut pos = board(
            &rs,
            &[0, 0, 0, 0, 0, 0, 0, 0, 2],
            &[7, 1, 0, 0, 0, 0, 0, 0, 0],
            [0, 0],
            Color::White,
        );
        let before = pos.kazan(Color::White);
        play(&mut pos, &rs, 9);
        assert_eq!(pos.pit(9), 1, "one stone stays behind");
        assert_eq!(pos.kazan(Color::White), before + 7);
    }

    // --------------------------------------------------------------- tuzdik

    /// White sows 8 stones from pit 3; the last lands on Black's pit 1, which
    /// held 2 and now holds 3.
    fn tuzdik_setup(rs: &Ruleset, tuzdik: [u8; 2]) -> Position {
        board(
            rs,
            &[0, 0, 8, 0, 0, 0, 0, 0, 0],
            &[2, 0, 0, 0, 0, 0, 0, 0, 1],
            tuzdik,
            Color::White,
        )
    }

    #[test]
    fn a_tuzdik_is_created_and_takes_its_stones() {
        let rs = Ruleset::kazakh();
        let mut pos = tuzdik_setup(&rs, [0, 0]);
        let before = pos.kazan(Color::White);
        assert_eq!(pos.move_to_notation(&rs, Move::new(2)), "31x");
        play(&mut pos, &rs, 3);
        assert_eq!(pos.tuzdik(Color::White), Some(1));
        assert_eq!(pos.pit(9), 0);
        assert_eq!(
            pos.kazan(Color::White),
            before + 3,
            "Q2: the three stones go to the new owner's kazan"
        );
    }

    #[test]
    fn a_tuzdik_can_keep_its_stones_when_q2_is_answered_the_other_way() {
        let rs = Ruleset {
            tuzdik_captures_on_creation: false,
            ..Ruleset::kazakh()
        };
        let mut pos = tuzdik_setup(&rs, [0, 0]);
        let before = pos.kazan(Color::White);
        play(&mut pos, &rs, 3);
        assert_eq!(pos.tuzdik(Color::White), Some(1));
        assert_eq!(pos.pit(9), 3);
        assert_eq!(pos.kazan(Color::White), before);
    }

    #[test]
    fn only_one_tuzdik_per_player() {
        let rs = Ruleset::kazakh();
        let mut pos = tuzdik_setup(&rs, [5, 0]);
        play(&mut pos, &rs, 3);
        assert_eq!(pos.tuzdik(Color::White), Some(5), "the old one is kept");
        assert_eq!(pos.pit(9), 3, "no capture either: 3 is odd");
    }

    #[test]
    fn a_symmetric_tuzdik_is_forbidden() {
        let rs = Ruleset::kazakh();
        // Black's tuzdik sits at White's pit 1, so White may not take Black's
        // pit 1.
        let mut pos = tuzdik_setup(&rs, [0, 1]);
        play(&mut pos, &rs, 3);
        assert_eq!(pos.tuzdik(Color::White), None);

        let relaxed = Ruleset {
            forbid_symmetric_tuzdik: false,
            ..rs
        };
        let mut pos = tuzdik_setup(&relaxed, [0, 1]);
        play(&mut pos, &relaxed, 3);
        assert_eq!(pos.tuzdik(Color::White), Some(1));
    }

    #[test]
    fn the_last_pit_can_never_be_a_tuzdik() {
        let rs = Ruleset::kazakh();
        // 18 stones from White's pit 1: a full lap, the last stone landing on
        // Black's pit 9, which held 2.
        let mut pos = board(
            &rs,
            &[18, 0, 0, 0, 0, 0, 0, 0, 0],
            &[0, 0, 0, 0, 0, 0, 0, 0, 2],
            [0, 0],
            Color::White,
        );
        play(&mut pos, &rs, 1);
        assert_eq!(pos.pit(17), 3, "Q7: the pit does end up with three stones");
        assert_eq!(pos.tuzdik(Color::White), None);

        let relaxed = Ruleset {
            forbid_last_pit_tuzdik: false,
            ..rs
        };
        let mut pos = board(
            &relaxed,
            &[18, 0, 0, 0, 0, 0, 0, 0, 0],
            &[0, 0, 0, 0, 0, 0, 0, 0, 2],
            [0, 0],
            Color::White,
        );
        play(&mut pos, &relaxed, 1);
        assert_eq!(pos.tuzdik(Color::White), Some(9));
    }

    #[test]
    fn own_pits_never_become_a_tuzdik() {
        let rs = Ruleset::kazakh();
        let mut pos = board(
            &rs,
            &[2, 2, 0, 0, 0, 0, 0, 0, 0],
            &[1, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 0],
            Color::White,
        );
        play(&mut pos, &rs, 1); // the last stone leaves three in my own pit 2
        assert_eq!(pos.pit(1), 3);
        assert_eq!(pos.tuzdik(Color::White), None);
    }

    #[test]
    fn bestemshi_has_no_tuzdik_at_all() {
        let rs = Ruleset::bestemshi();
        // Four stones from pit 3: the last lands on Black's pit 1, which held
        // two and now holds three -- a tuzdik everywhere except here.
        let mut pos = board(
            &rs,
            &[0, 0, 4, 0, 0],
            &[2, 0, 0, 0, 1],
            [0, 0],
            Color::White,
        );
        play(&mut pos, &rs, 3);
        assert_eq!(pos.pit(5), 3);
        assert_eq!(pos.tuzdik(Color::White), None);
    }

    #[test]
    fn a_tuzdik_pit_cannot_be_a_source() {
        let rs = Ruleset::kazakh();
        // Black's tuzdik is White's pit 3; it holds stones only because the
        // position was built that way.
        let pos = board(
            &rs,
            &[1, 1, 5, 0, 0, 0, 0, 0, 0],
            &[1, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 3],
            Color::White,
        );
        let moves = pos.legal_move_list(&rs);
        assert!(moves.contains(Move::new(0)));
        assert!(moves.contains(Move::new(1)));
        assert!(!moves.contains(Move::new(2)));
    }

    #[test]
    fn an_optional_tuzdik_produces_two_moves() {
        let rs = Ruleset {
            tuzdik_mandatory: false,
            ..Ruleset::kazakh()
        };
        let pos = tuzdik_setup(&rs, [0, 0]);
        let moves = pos.legal_move_list(&rs);
        assert!(moves.contains(Move::new(2)));
        assert!(moves.contains(Move::declining(2)));
        assert_eq!(
            moves.len(),
            2,
            "pit 3 is the only source, with two variants"
        );

        let mut declined = pos;
        declined.make_move(&rs, Move::declining(2));
        assert_eq!(declined.tuzdik(Color::White), None);
        assert_eq!(declined.pit(9), 3);
        assert_eq!(
            pos.move_to_notation(&rs, Move::declining(2)),
            "31",
            "the missing suffix is what distinguishes the declining move"
        );
        assert_eq!(pos.parse_move(&rs, "31").unwrap(), Move::declining(2));
        assert_eq!(pos.parse_move(&rs, "31x").unwrap(), Move::new(2));
    }

    // ------------------------------------------------------------ game over

    #[test]
    fn atsyrau_sweeps_the_board_and_can_end_in_a_draw() {
        let rs = Ruleset::kazakh();
        // 21 stones on the board, kazans 60 and 81: after the sweep it is
        // 81-81, the only balanced way an atsyrau can end in the full game.
        let mut pits = [0u8; 18];
        pits[0] = 1;
        pits[8] = 20;
        let mut pos = Position::from_parts(&rs, &pits, [60, 81], [0, 0], Color::White, 0);
        assert_eq!(pos.is_terminal(&rs), None);
        play(&mut pos, &rs, 1);
        assert_eq!(pos.stones_on_board(&rs), 0, "the mover swept the board");
        assert_eq!(pos.kazan(Color::White), 81);
        assert_eq!(pos.kazan(Color::Black), 81);
        let outcome = pos.is_terminal(&rs).expect("the game is over");
        assert_eq!(outcome.winner, Winner::Draw);
        assert_eq!(outcome.termination, Termination::BoardEmpty);
        assert_eq!(outcome.score, (81, 81));
    }

    #[test]
    fn the_win_threshold_is_checked_before_atsyrau() {
        let rs = Ruleset::kazakh();
        // White sows two stones from pit 9: the last captures Black's only
        // stone-bearing pit, reaching 82 and emptying Black's row at once.
        let mut pits = [0u8; 18];
        pits[8] = 2;
        pits[9] = 1;
        let mut pos = Position::from_parts(&rs, &pits, [80, 79], [0, 0], Color::White, 0);
        play(&mut pos, &rs, 9);
        assert_eq!(pos.kazan(Color::White), 82);
        assert_eq!(
            pos.stones_on_board(&rs),
            1,
            "ADR 0005: the game was already won, so nothing was swept"
        );
        let outcome = pos.is_terminal(&rs).expect("the game is over");
        assert_eq!(outcome.winner, Winner::White);
        assert_eq!(outcome.termination, Termination::Threshold);
        assert_eq!(outcome.score, (82, 79));

        // Same move one stone short of the threshold: now the atsyrau sweep
        // does run and hands White the last stone.
        let mut pos = Position::from_parts(&rs, &pits, [79, 80], [0, 0], Color::White, 0);
        play(&mut pos, &rs, 9);
        assert_eq!(pos.stones_on_board(&rs), 0, "the board was swept");
        assert_eq!(pos.kazan(Color::White), 82);
        assert_eq!(pos.kazan(Color::Black), 80);
    }

    #[test]
    fn the_rival_can_reach_the_threshold_during_my_move() {
        let rs = Ruleset::kazakh();
        // Black's tuzdik is White's pit 3; White's second stone falls into it
        // and hands Black the win.
        let mut pits = [0u8; 18];
        pits[1] = 2;
        pits[9] = 8;
        let mut pos = Position::from_parts(&rs, &pits, [71, 81], [0, 3], Color::White, 0);
        play(&mut pos, &rs, 2);
        assert_eq!(pos.kazan(Color::Black), 82);
        let outcome = pos.is_terminal(&rs).expect("the game is over");
        assert_eq!(outcome.winner, Winner::Black);
        assert_eq!(outcome.termination, Termination::Threshold);
    }

    #[test]
    fn max_plies_adjudicates_each_row_to_its_owner() {
        let rs = Ruleset {
            max_plies: 4,
            ..Ruleset::kazakh()
        };
        let mut pits = [0u8; 18];
        pits[0] = 10;
        pits[9] = 20;
        let pos = Position::from_parts(&rs, &pits, [70, 62], [0, 0], Color::White, 4);
        let outcome = pos.is_terminal(&rs).expect("the ply limit was reached");
        assert_eq!(outcome.termination, Termination::MaxPlies);
        assert_eq!(outcome.score, (80, 82));
        assert_eq!(outcome.winner, Winner::Black);

        let earlier = Position::from_parts(&rs, &pits, [70, 62], [0, 0], Color::White, 3);
        assert_eq!(earlier.is_terminal(&rs), None);
    }

    // ----------------------------------------------------------- mechanical

    #[test]
    fn make_and_unmake_restore_the_position_bit_for_bit() {
        for rs in [Ruleset::kazakh(), Ruleset::kozdatu(), Ruleset::bestemshi()] {
            let start = Position::initial(&rs);
            for m in start.legal_move_list(&rs).iter() {
                let mut pos = start;
                let undo = pos.make_move(&rs, *m);
                assert_ne!(pos, start);
                assert_eq!(pos.zobrist(), pos.compute_key());
                pos.unmake_move(undo);
                assert_eq!(pos, start);
                assert_eq!(pos.zobrist(), start.zobrist());
            }
        }
    }

    #[test]
    fn every_move_conserves_stones() {
        let rs = Ruleset::kazakh();
        let mut pos = Position::initial(&rs);
        let mut state = 12_345u64;
        for _ in 0..2_000 {
            if pos.is_terminal(&rs).is_some() {
                pos = Position::initial(&rs);
            }
            let moves = pos.legal_move_list(&rs);
            assert!(
                !moves.is_empty(),
                "a non-terminal position always has moves"
            );
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let m = moves[(state >> 33) as usize % moves.len()];
            let before = pos;
            let undo = pos.make_move(&rs, m);
            assert!(pos.conserves_stones(&rs));
            assert_eq!(pos.zobrist(), pos.compute_key());
            // `unmake_move` must restore the pre-move position bit for bit,
            // not just conserve the stone count (code review fix A5).
            pos.unmake_move(undo);
            assert_eq!(pos, before, "unmake_move did not restore the position");
            assert_eq!(pos.zobrist(), before.zobrist());
            // Advance for the next iteration exactly as before this fix.
            pos.make_move(&rs, m);
        }
    }

    // ------------------------------------------------- code review fixes (A)

    /// A1: a position built directly (not through `make_move`), where the
    /// side to move has no legal move, must be reported as terminal by
    /// `is_terminal` with a virtual atsyrau adjudication -- so that a
    /// position coming from a future `from_tkfen` in that state is not stuck
    /// "neither terminal nor playable".
    #[test]
    fn is_terminal_adjudicates_atsyrau_for_a_position_built_from_outside() {
        let rs = Ruleset::kazakh();
        let mut pits = [0u8; 18];
        pits[9] = 20; // Black's own first pit; White's row is empty.
        let pos = Position::from_parts(&rs, &pits, [71, 71], [0, 0], Color::White, 0);
        assert!(
            pos.legal_move_list(&rs).is_empty(),
            "White has no stones to sow"
        );
        let outcome = pos
            .is_terminal(&rs)
            .expect("a position stuck without a legal move is terminal");
        assert_eq!(outcome.termination, Termination::Atsyrau);
        assert_eq!(outcome.score, (71, 91));
        assert_eq!(outcome.winner, Winner::Black);
    }

    /// A2: `DECLINE_TUZDIK` is only meaningful when the rule set allows
    /// declining a tuzdik at all. Playing it under the default (mandatory)
    /// rules must panic in debug builds.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "DECLINE_TUZDIK")]
    fn decline_tuzdik_panics_when_tuzdik_is_mandatory() {
        let rs = Ruleset::kazakh();
        let mut pos = tuzdik_setup(&rs, [0, 0]);
        pos.make_move(&rs, Move::declining(2));
    }

    /// A3: declining an available tuzdik must not swallow the capture check.
    /// With `tuzdik_target_count = 4`, the landing pit ends up with 4 stones
    /// (even), so declining the tuzdik still captures them.
    #[test]
    fn declining_a_tuzdik_still_captures_when_the_pit_is_even() {
        let rs = Ruleset {
            tuzdik_mandatory: false,
            tuzdik_target_count: 4,
            ..Ruleset::kazakh()
        };
        // Black keeps an untouched stone at pit 9 (absolute 17) so losing
        // pit 1 to the capture does not also leave it without a legal move,
        // which would otherwise trigger atsyrau and confuse the count.
        let mut pos = board(
            &rs,
            &[0, 0, 8, 0, 0, 0, 0, 0, 0],
            &[3, 0, 0, 0, 0, 0, 0, 0, 1],
            [0, 0],
            Color::White,
        );
        let before = pos.kazan(Color::White);
        pos.make_move(&rs, Move::declining(2));
        assert_eq!(pos.tuzdik(Color::White), None, "the tuzdik was declined");
        assert_eq!(pos.pit(9), 0, "the 4 stones were captured instead");
        assert_eq!(pos.kazan(Color::White), before + 4);
    }

    /// A4: stones stuck inside a tuzdik (only possible with
    /// `tuzdik_captures_on_creation = false`) go to that tuzdik's owner when
    /// the board is swept, not to whoever is sweeping. Black's tuzdik sits on
    /// White's pit 3 and already holds its 3 stones; White's row is
    /// otherwise empty, so sowing pit 1 leaves White without a next move and
    /// triggers atsyrau inside `make_move`.
    #[test]
    fn atsyrau_credits_stuck_tuzdik_stones_to_their_owner() {
        let rs = Ruleset {
            tuzdik_captures_on_creation: false,
            ..Ruleset::kazakh()
        };
        let mut pits = [0u8; 18];
        pits[0] = 1;
        pits[2] = 3;
        let mut pos = Position::from_parts(&rs, &pits, [79, 79], [0, 3], Color::White, 0);
        play(&mut pos, &rs, 1);
        assert_eq!(pos.stones_on_board(&rs), 0, "the board was swept");
        assert_eq!(pos.kazan(Color::White), 80, "White swept its own stone");
        assert_eq!(
            pos.kazan(Color::Black),
            82,
            "the 3 stones parked in Black's tuzdik went to Black, not to White"
        );
    }

    // -------------------------------------------------- blackboard tests (6)

    /// 6a: the last stone of a sowing can land in the mover's own tuzdik. It
    /// is diverted straight to the mover's kazan during the sowing itself
    /// (never held in the pit), so the capture/tuzdik-creation check that
    /// looks at the landing pit's final count never runs for it.
    #[test]
    fn last_stone_landing_in_own_tuzdik_goes_straight_to_the_kazan() {
        let rs = Ruleset::kazakh();
        // White's tuzdik (index 2) sits on Black's pit 2, absolute 10, which
        // already holds a stray stone (only possible with
        // `tuzdik_captures_on_creation = false` in a real game, but the raw
        // state is legal to construct for this test).
        let mut pos = board(
            &rs,
            &[0, 0, 0, 0, 0, 0, 0, 0, 3],
            &[0, 1, 0, 0, 0, 0, 0, 0, 0],
            [2, 0],
            Color::White,
        );
        let before = pos.kazan(Color::White);
        assert_eq!(pos.move_to_notation(&rs, Move::new(8)), "92");
        play(&mut pos, &rs, 9);
        assert_eq!(pos.pit(10), 1, "the tuzdik pit itself is left untouched");
        assert_eq!(pos.kazan(Color::White), before + 1);
    }

    /// 6b: a sowing of more than one full lap (40 stones over 18 pits: two
    /// full laps plus 4) with two live tuzdiks. Every pit gets the base 2
    /// stones (`laps`); the first 4 pits from the source additionally get a
    /// third stone, except that Black's tuzdik (absolute 4) and White's
    /// tuzdik (absolute 11) never accumulate a pit count at all -- their
    /// share is diverted straight to their owner's kazan on every lap that
    /// touches them, here exactly once each.
    #[test]
    fn a_sowing_of_more_than_one_lap_still_feeds_two_live_tuzdiks() {
        let rs = Ruleset::kazakh();
        let mut pos = board(
            &rs,
            &[40, 0, 0, 0, 0, 0, 0, 0, 0],
            &[0, 0, 0, 0, 0, 0, 0, 0, 0],
            [3, 5],
            Color::White,
        );
        let white_before = pos.kazan(Color::White);
        let black_before = pos.kazan(Color::Black);
        play(&mut pos, &rs, 1);
        for abs in [0usize, 1, 2, 3] {
            assert_eq!(pos.pit(abs), 3, "pit {abs} got the extra lap stone");
        }
        for abs in [5usize, 6, 7, 8, 9, 10, 12, 13, 14, 15, 16, 17] {
            assert_eq!(pos.pit(abs), 2, "pit {abs} got only the base two laps");
        }
        assert_eq!(pos.pit(4), 0, "Black's tuzdik never holds a stone");
        assert_eq!(pos.pit(11), 0, "White's tuzdik never holds a stone");
        assert_eq!(
            pos.kazan(Color::Black),
            black_before + 2,
            "Black's tuzdik at absolute 4 received one lap's worth"
        );
        assert_eq!(
            pos.kazan(Color::White),
            white_before + 2,
            "White's tuzdik at absolute 11 received one lap's worth"
        );
    }

    /// 6c (Q7): the landing pit can receive more than one stone within the
    /// same sowing when the sowing wraps a full lap, and still count as
    /// "exactly 3" for tuzdik purposes. 20 stones from White's pit 9 (a full
    /// lap of 18 plus 2) land their last stone back on Black's pit 1, which
    /// receives 2 stones in that single lap (1 from the lap itself, 1 more
    /// from the two-pit remainder) on top of the 1 it already held.
    #[test]
    fn a_landing_pit_can_gain_two_stones_in_one_sowing_and_still_tuzdik() {
        let rs = Ruleset::kazakh();
        let mut pos = board(
            &rs,
            &[0, 0, 0, 0, 0, 0, 0, 0, 20],
            &[1, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 0],
            Color::White,
        );
        assert_eq!(pos.move_to_notation(&rs, Move::new(8)), "91x");
        play(&mut pos, &rs, 9);
        assert_eq!(pos.tuzdik(Color::White), Some(1));
        assert_eq!(pos.pit(9), 0, "captured on creation, the default");
    }

    /// 6d: when the only stones left for the side to move sit inside the
    /// rival's tuzdik, that side has no legal move at all (a tuzdik pit can
    /// never be a source), so the position is terminal by atsyrau -- even
    /// though there are stones on the board that are not swept to the
    /// stuck side's rival, because they belong to a tuzdik.
    #[test]
    fn atsyrau_when_the_only_remaining_pit_is_the_rivals_tuzdik() {
        let rs = Ruleset {
            tuzdik_captures_on_creation: false,
            ..Ruleset::kazakh()
        };
        // Black's tuzdik sits on White's pit 3 (absolute 2) and holds 5
        // stones; the rest of White's row is empty, so White has no legal
        // move. Black still holds stones elsewhere.
        let mut pits = [0u8; 18];
        pits[2] = 5;
        pits[9] = 4;
        let on_board: u16 = 9;
        let slack = rs.total_stones() - on_board;
        let kazan = [(slack / 2) as u8, (slack - slack / 2) as u8];
        let pos = Position::from_parts(&rs, &pits, kazan, [0, 3], Color::White, 0);
        assert!(
            pos.legal_move_list(&rs).is_empty(),
            "the only nonzero pit is the rival's tuzdik"
        );
        let outcome = pos.is_terminal(&rs).expect("White is stuck: atsyrau");
        assert_eq!(outcome.termination, Termination::Atsyrau);
        assert_eq!(
            outcome.score,
            (kazan[0], kazan[1] + 9),
            "everything, tuzdik included, ends up owned by Black here"
        );
    }

    // ---------------------------------------- 6e: parametrized over rulesets

    /// 6e: the basic sowing/capture/atsyrau shapes, replayed against every
    /// rule set they apply to (kazakh, kozdatu and, where tuzdik is not
    /// involved, bestemshi).
    #[test]
    fn simple_sowing_capture_and_atsyrau_hold_for_every_ruleset() {
        for rs in [Ruleset::kazakh(), Ruleset::kozdatu(), Ruleset::bestemshi()] {
            let p = rs.pits_per_side as usize;

            // Simple sowing: a single stone in the last pit moves to the
            // rival's first pit.
            let mut white = vec![0u8; p];
            white[p - 1] = 1;
            let mut pos = board(&rs, &white, &vec![0u8; p], [0, 0], Color::White);
            play(&mut pos, &rs, p as u8);
            assert_eq!(pos.pit(p - 1), 0, "{p}-pit: source left empty");
            assert_eq!(pos.pit(p), 1, "{p}-pit: stone moved to rival's first pit");

            // Capture: the last stone lands on a rival pit that ends up even.
            // Black keeps an untouched stone in its last pit so losing the
            // captured pit does not also leave it without a legal move
            // (which would trigger atsyrau and confuse the count).
            let mut white = vec![0u8; p];
            white[p - 1] = 2;
            let mut black = vec![0u8; p];
            black[0] = 1;
            black[p - 1] = 1;
            let mut pos = board(&rs, &white, &black, [0, 0], Color::White);
            let before = pos.kazan(Color::White);
            play(&mut pos, &rs, p as u8);
            assert_eq!(pos.pit(p), 0, "{p}-pit: the rival pit was captured");
            assert_eq!(pos.kazan(Color::White), before + 2);

            // Atsyrau: White's row is a single pit, Black's is empty; once
            // White sows it, Black has no legal move and the sweep runs.
            let mut white = vec![0u8; p];
            white[0] = 1;
            let mut pos = board(&rs, &white, &vec![0u8; p], [0, 0], Color::White);
            play(&mut pos, &rs, 1);
            assert_eq!(
                pos.stones_on_board(&rs),
                0,
                "{p}-pit: atsyrau swept the board"
            );
            let outcome = pos
                .is_terminal(&rs)
                .unwrap_or_else(|| panic!("{p}-pit: game must be over"));
            assert_eq!(outcome.termination, Termination::BoardEmpty);
        }
    }
}
