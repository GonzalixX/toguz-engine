//! Zobrist hashing (ADR 0004).
//!
//! The tables are produced at compile time by a `const fn` SplitMix64 with a
//! fixed seed and live in `.rodata`: no lazy initialisation on the hot path,
//! and the same key on every machine and every build, which is what makes
//! endgame tables and opening books portable. Changing [`ZOBRIST_SEED`] or the
//! order in which the tables are filled invalidates every stored key, so both
//! are part of the on-disk format and are frozen by a test.

use crate::position::{Color, Position};
use crate::ruleset::{MAX_PITS, MAX_PITS_PER_SIDE};

/// Number of distinct stone counts a pit or a kazan can hold, `0..=162`.
pub const MAX_COUNT: usize = 163;

/// Number of distinct tuzdik states per player: `0` (none) plus `1..=9`.
pub const TUZDIK_STATES: usize = MAX_PITS_PER_SIDE + 1;

/// Seed of the SplitMix64 generator that fills the tables. Part of the
/// on-disk format: do not change it without versioning every binary artefact
/// that stores Zobrist keys.
pub const ZOBRIST_SEED: u64 = 0x9E37_79B9_7F4A_7C15;

/// The compile-time Zobrist tables.
#[derive(Debug)]
pub struct ZobristTables {
    /// One key per (absolute pit, stone count).
    pub pit: [[u64; MAX_COUNT]; MAX_PITS],
    /// One key per (colour, kazan content).
    pub kazan: [[u64; MAX_COUNT]; 2],
    /// One key per (tuzdik owner, 1-based pit index in the rival row, `0` =
    /// no tuzdik).
    pub tuzdik: [[u64; TUZDIK_STATES]; 2],
    /// XOR-ed into the key when Black is to move.
    pub side: u64,
}

/// One step of SplitMix64.
const fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Fills the tables in a fixed order: pits, kazans, tuzdiks, side.
const fn build_tables() -> ZobristTables {
    let mut state = ZOBRIST_SEED;
    let mut pit = [[0u64; MAX_COUNT]; MAX_PITS];
    let mut i = 0;
    while i < MAX_PITS {
        let mut c = 0;
        while c < MAX_COUNT {
            pit[i][c] = splitmix64(&mut state);
            c += 1;
        }
        i += 1;
    }
    let mut kazan = [[0u64; MAX_COUNT]; 2];
    let mut s = 0;
    while s < 2 {
        let mut c = 0;
        while c < MAX_COUNT {
            kazan[s][c] = splitmix64(&mut state);
            c += 1;
        }
        s += 1;
    }
    let mut tuzdik = [[0u64; TUZDIK_STATES]; 2];
    let mut s = 0;
    while s < 2 {
        let mut c = 0;
        while c < TUZDIK_STATES {
            tuzdik[s][c] = splitmix64(&mut state);
            c += 1;
        }
        s += 1;
    }
    let side = splitmix64(&mut state);
    ZobristTables {
        pit,
        kazan,
        tuzdik,
        side,
    }
}

/// The tables, evaluated at compile time.
pub static ZOBRIST: ZobristTables = build_tables();

impl Position {
    /// Recomputes the Zobrist key from scratch.
    ///
    /// Pits beyond the rule set's board contribute a constant (their count is
    /// always zero), so the value stays consistent with the incremental
    /// updates of [`Position::make_move`].
    #[must_use]
    pub fn compute_key(&self) -> u64 {
        let mut key = 0u64;
        let mut i = 0;
        while i < MAX_PITS {
            key ^= ZOBRIST.pit[i][self.pits[i] as usize];
            i += 1;
        }
        key ^= ZOBRIST.kazan[0][self.kazan[0] as usize];
        key ^= ZOBRIST.kazan[1][self.kazan[1] as usize];
        key ^= ZOBRIST.tuzdik[0][self.tuzdik[0] as usize];
        key ^= ZOBRIST.tuzdik[1][self.tuzdik[1] as usize];
        if matches!(self.side, Color::Black) {
            key ^= ZOBRIST.side;
        }
        key
    }

    /// Key of the board alone: pits, tuzdiks and side to move, without the
    /// kazans.
    ///
    /// Endgame tables index positions by what is still in play, because the
    /// stones already captured only shift the final score (brief §5, Phase 3).
    /// Unused in Phase 0.
    #[must_use]
    pub fn board_key(&self) -> u64 {
        let mut key = 0u64;
        let mut i = 0;
        while i < MAX_PITS {
            key ^= ZOBRIST.pit[i][self.pits[i] as usize];
            i += 1;
        }
        key ^= ZOBRIST.tuzdik[0][self.tuzdik[0] as usize];
        key ^= ZOBRIST.tuzdik[1][self.tuzdik[1] as usize];
        if matches!(self.side, Color::Black) {
            key ^= ZOBRIST.side;
        }
        key
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ruleset::Ruleset;

    #[test]
    fn tables_have_no_repeated_or_zero_entries() {
        let mut all = Vec::with_capacity(MAX_PITS * MAX_COUNT + 2 * MAX_COUNT + 20 + 1);
        for row in &ZOBRIST.pit {
            all.extend_from_slice(row);
        }
        for row in &ZOBRIST.kazan {
            all.extend_from_slice(row);
        }
        for row in &ZOBRIST.tuzdik {
            all.extend_from_slice(row);
        }
        all.push(ZOBRIST.side);
        assert!(all.iter().all(|&k| k != 0));
        let before = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(before, all.len(), "duplicate Zobrist entries");
    }

    #[test]
    fn initial_key_of_the_kazakh_ruleset_is_frozen() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        assert_eq!(
            pos.zobrist(),
            0x4386_D7AF_30EE_BA47,
            "the Zobrist seed or table order changed; every stored key is invalid"
        );
        assert_eq!(pos.zobrist(), pos.compute_key());
    }

    #[test]
    fn a_single_stone_changes_the_key() {
        let rs = Ruleset::kazakh();
        let a = Position::initial(&rs);
        let mut pits = [9u8; 18];
        pits[0] = 8;
        pits[1] = 10;
        let b = Position::from_parts(&rs, &pits, [0, 0], [0, 0], Color::White, 0);
        assert_ne!(a.zobrist(), b.zobrist());
    }

    #[test]
    fn side_to_move_is_part_of_the_key() {
        let rs = Ruleset::kazakh();
        let white = Position::from_parts(&rs, &[9; 18], [0, 0], [0, 0], Color::White, 0);
        let black = Position::from_parts(&rs, &[9; 18], [0, 0], [0, 0], Color::Black, 0);
        assert_ne!(white.zobrist(), black.zobrist());
        assert_eq!(white.zobrist() ^ black.zobrist(), ZOBRIST.side);
    }

    #[test]
    fn kazans_are_part_of_the_key_but_not_of_the_board_key() {
        let rs = Ruleset::kazakh();
        let mut pits = [9u8; 18];
        pits[0] = 0;
        let a = Position::from_parts(&rs, &pits, [9, 0], [0, 0], Color::White, 0);
        let b = Position::from_parts(&rs, &pits, [0, 9], [0, 0], Color::White, 0);
        assert_ne!(a.zobrist(), b.zobrist());
        assert_eq!(a.board_key(), b.board_key());
    }

    #[test]
    fn tuzdiks_are_part_of_the_key() {
        let rs = Ruleset::kazakh();
        let a = Position::from_parts(&rs, &[9; 18], [0, 0], [0, 0], Color::White, 0);
        let b = Position::from_parts(&rs, &[9; 18], [0, 0], [3, 0], Color::White, 0);
        assert_ne!(a.zobrist(), b.zobrist());
        assert_ne!(a.board_key(), b.board_key());
    }

    #[test]
    fn ply_is_not_part_of_the_key() {
        let rs = Ruleset::kazakh();
        let a = Position::from_parts(&rs, &[9; 18], [0, 0], [0, 0], Color::White, 0);
        let b = Position::from_parts(&rs, &[9; 18], [0, 0], [0, 0], Color::White, 40);
        assert_eq!(a.zobrist(), b.zobrist());
    }
}
