//! Board position, game outcome and undo information (ADR 0003, ADR 0005).

use crate::ruleset::{Ruleset, MAX_PITS};
use core::fmt;

/// The two players.
///
/// `White` always moves first from the initial position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Color {
    /// The player who moves first; owns board pits `0..P-1`.
    White = 0,
    /// The player who moves second; owns board pits `P..2P-1`.
    Black = 1,
}

impl Color {
    /// Index into the two-element per-colour arrays.
    #[inline]
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The other player.
    #[inline]
    #[must_use]
    pub const fn opponent(self) -> Color {
        match self {
            Color::White => Color::Black,
            Color::Black => Color::White,
        }
    }

    /// Lower-case English name, as used by TK-FEN and the CLI.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Color::White => "white",
            Color::Black => "black",
        }
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Who won a finished game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Winner {
    /// White won.
    White,
    /// Black won.
    Black,
    /// The game was drawn (equal scores).
    Draw,
}

/// Why a game is over (ADR 0005).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Termination {
    /// One kazan reached [`Ruleset::win_threshold`].
    Threshold,
    /// No stones are left on the board. Reached either naturally, or through
    /// the atsyrau sweep applied inside [`make_move`](Position::make_move);
    /// the two are not distinguishable from the position alone once the
    /// sweep has happened, so both report `BoardEmpty` (ADR 0005 addendum).
    BoardEmpty,
    /// The side to move had no legal move while stones remained on the
    /// board, adjudicated virtually by [`Position::is_terminal`] (it does not
    /// mutate): every stone goes to the rival of the side stuck without a
    /// move, except stones sitting inside a tuzdik, which go to that
    /// tuzdik's owner instead (`docs/rules-open-questions.md` Q2 addendum).
    Atsyrau,
    /// [`Ruleset::max_plies`] was reached; each pit was adjudicated to its
    /// row's owner, or to its tuzdik's owner when it sits inside one.
    MaxPlies,
    /// The current position's Zobrist key occurred for the third time in the
    /// game (ADR 0023, [`Ruleset::repetition_draw`]). Never produced by
    /// [`Position::is_terminal`], which knows no history (ADR 0003); only
    /// [`crate::Game::outcome`] can report it. The score is the kazans as
    /// they stand and the winner is always [`Winner::Draw`].
    Repetition,
}

/// The result of a finished game: winner and final score.
///
/// The score is `(white, black)`. For [`Termination::Threshold`] it is the raw
/// kazan content, which need not add up to the total number of stones (open
/// question Q3); for [`Termination::MaxPlies`] each row has been added to its
/// owner's kazan, so the two values do add up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Outcome {
    /// Winning side, or a draw.
    pub winner: Winner,
    /// Final score as `(white, black)`.
    pub score: (u8, u8),
    /// How the game ended.
    pub termination: Termination,
}

impl Outcome {
    /// Builds an outcome, deriving the winner from the score.
    #[must_use]
    pub const fn from_score(score: (u8, u8), termination: Termination) -> Self {
        let winner = if score.0 > score.1 {
            Winner::White
        } else if score.1 > score.0 {
            Winner::Black
        } else {
            Winner::Draw
        };
        Outcome {
            winner,
            score,
            termination,
        }
    }

    /// Stone margin from White's point of view.
    #[must_use]
    pub const fn margin(&self) -> i16 {
        self.score.0 as i16 - self.score.1 as i16
    }
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let result = match self.winner {
            Winner::White => "1-0",
            Winner::Black => "0-1",
            Winner::Draw => "1/2-1/2",
        };
        write!(
            f,
            "{result} {}:{} ({:?})",
            self.score.0, self.score.1, self.termination
        )
    }
}

/// Everything needed to undo a move: a snapshot of the previous position
/// (ADR 0003).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Undo(pub(crate) Position);

/// A board position.
///
/// Layout (ADR 0003): `pits` holds both rows in sowing order, White's pits at
/// `0..P-1` and Black's at `P..2P-1`, where `P` is
/// [`Ruleset::pits_per_side`]. Pits beyond `2P` are unused and stay zero.
///
/// A `Position` does not know its own rule set; pass the same [`Ruleset`] to
/// every operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Position {
    /// Stones per board pit, absolute index in sowing order.
    pub(crate) pits: [u8; MAX_PITS],
    /// Stones captured by each player, indexed by [`Color::index`].
    pub(crate) kazan: [u8; 2],
    /// Tuzdik of each player: `0` = none, `k` in `1..=P` = the owner's tuzdik
    /// is pit `k` (1-based) of the **rival's** row.
    pub(crate) tuzdik: [u8; 2],
    /// Side to move.
    pub(crate) side: Color,
    /// Plies played since the start of the game.
    pub(crate) ply: u16,
    /// Incrementally maintained Zobrist key (ADR 0004).
    pub(crate) key: u64,
}

impl Position {
    /// The starting position of `rs`: every pit filled with
    /// [`Ruleset::initial_stones`], empty kazans, White to move.
    #[must_use]
    pub fn initial(rs: &Ruleset) -> Self {
        let mut pits = [0u8; MAX_PITS];
        for pit in pits.iter_mut().take(rs.total_pits()) {
            *pit = rs.initial_stones;
        }
        let mut pos = Position {
            pits,
            kazan: [0, 0],
            tuzdik: [0, 0],
            side: Color::White,
            ply: 0,
            key: 0,
        };
        pos.key = pos.compute_key();
        pos
    }

    /// Builds a position from its parts, for tests, tools and notation
    /// parsers. The Zobrist key is computed from scratch.
    ///
    /// `pits` is in absolute sowing order and must have exactly
    /// `2 * rs.pits_per_side` entries.
    ///
    /// # Panics
    ///
    /// Panics if `pits` has the wrong length, if a tuzdik index is out of
    /// range, or if the total number of stones does not match the rule set.
    #[must_use]
    pub fn from_parts(
        rs: &Ruleset,
        pits: &[u8],
        kazan: [u8; 2],
        tuzdik: [u8; 2],
        side: Color,
        ply: u16,
    ) -> Self {
        assert_eq!(
            pits.len(),
            rs.total_pits(),
            "pit slice does not match the rule set"
        );
        let mut board = [0u8; MAX_PITS];
        board[..pits.len()].copy_from_slice(pits);
        for t in tuzdik {
            assert!(
                t as usize <= rs.pits_per_side as usize,
                "tuzdik out of range"
            );
        }
        let total: u16 = pits.iter().map(|&p| u16::from(p)).sum::<u16>()
            + u16::from(kazan[0])
            + u16::from(kazan[1]);
        assert_eq!(total, rs.total_stones(), "stone count does not conserve");
        let mut pos = Position {
            pits: board,
            kazan,
            tuzdik,
            side,
            ply,
            key: 0,
        };
        pos.key = pos.compute_key();
        pos
    }

    /// All board pits, absolute sowing order. Entries past `2P` are zero.
    #[inline]
    #[must_use]
    pub const fn pits(&self) -> &[u8; MAX_PITS] {
        &self.pits
    }

    /// Stones in the board pit with absolute index `i`.
    #[inline]
    #[must_use]
    pub const fn pit(&self, i: usize) -> u8 {
        self.pits[i]
    }

    /// Stones in pit `index` (0-based) of `color`'s own row.
    #[inline]
    #[must_use]
    pub fn row_pit(&self, rs: &Ruleset, color: Color, index: usize) -> u8 {
        self.pits[Self::row_base(rs, color) + index]
    }

    /// Stones captured by `color`.
    #[inline]
    #[must_use]
    pub const fn kazan(&self, color: Color) -> u8 {
        self.kazan[color.index()]
    }

    /// `color`'s tuzdik as a 1-based index into the rival's row, or `None`.
    #[inline]
    #[must_use]
    pub const fn tuzdik(&self, color: Color) -> Option<u8> {
        match self.tuzdik[color.index()] {
            0 => None,
            k => Some(k),
        }
    }

    /// Side to move.
    #[inline]
    #[must_use]
    pub const fn side(&self) -> Color {
        self.side
    }

    /// Plies played since the start of the game.
    #[inline]
    #[must_use]
    pub const fn ply(&self) -> u16 {
        self.ply
    }

    /// The Zobrist key (ADR 0004).
    #[inline]
    #[must_use]
    pub const fn zobrist(&self) -> u64 {
        self.key
    }

    /// Absolute index of the first pit of `color`'s row.
    #[inline]
    #[must_use]
    pub const fn row_base(rs: &Ruleset, color: Color) -> usize {
        match color {
            Color::White => 0,
            Color::Black => rs.pits_per_side as usize,
        }
    }

    /// Absolute index of `owner`'s tuzdik, if they have one. The tuzdik always
    /// sits in the rival's row.
    #[inline]
    #[must_use]
    pub fn tuzdik_index(&self, rs: &Ruleset, owner: Color) -> Option<usize> {
        match self.tuzdik[owner.index()] {
            0 => None,
            k => Some(Self::row_base(rs, owner.opponent()) + usize::from(k) - 1),
        }
    }

    /// Which player, if any, owns the tuzdik sitting at absolute pit `i`.
    #[inline]
    #[must_use]
    pub fn tuzdik_owner_at(&self, rs: &Ruleset, i: usize) -> Option<Color> {
        if self.tuzdik_index(rs, Color::White) == Some(i) {
            Some(Color::White)
        } else if self.tuzdik_index(rs, Color::Black) == Some(i) {
            Some(Color::Black)
        } else {
            None
        }
    }

    /// Stones still on the board (both rows).
    ///
    /// Derived from the kazans, so it is `O(1)`: stones never leave a kazan.
    #[inline]
    #[must_use]
    pub const fn stones_on_board(&self, rs: &Ruleset) -> u16 {
        rs.total_stones() - self.kazan[0] as u16 - self.kazan[1] as u16
    }

    /// Stones in `color`'s own row.
    #[must_use]
    pub fn row_stones(&self, rs: &Ruleset, color: Color) -> u16 {
        let base = Self::row_base(rs, color);
        self.pits[base..base + rs.pits_per_side as usize]
            .iter()
            .map(|&p| u16::from(p))
            .sum()
    }

    /// Whether the stone-conservation invariant holds.
    #[must_use]
    pub fn conserves_stones(&self, rs: &Ruleset) -> bool {
        let board: u16 = self.pits[..rs.total_pits()]
            .iter()
            .map(|&p| u16::from(p))
            .sum();
        board + u16::from(self.kazan[0]) + u16::from(self.kazan[1]) == rs.total_stones()
    }

    /// A renderer for the board, to be used with `{}`.
    ///
    /// `Position` itself has no `Display` implementation because it does not
    /// know how many pits per side its rule set has.
    #[must_use]
    pub fn display<'a>(&'a self, rs: &'a Ruleset) -> BoardDisplay<'a> {
        BoardDisplay { pos: self, rs }
    }
}

/// Human-readable board rendering produced by [`Position::display`].
#[derive(Debug, Clone, Copy)]
pub struct BoardDisplay<'a> {
    pos: &'a Position,
    rs: &'a Ruleset,
}

impl fmt::Display for BoardDisplay<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let p = self.rs.pits_per_side as usize;
        let pos = self.pos;

        // Black's row is printed right-to-left so that the sowing direction
        // reads clockwise around the printed board.
        write!(f, "       ")?;
        for i in (0..p).rev() {
            write!(f, "{:>4}", i + 1)?;
        }
        writeln!(f)?;

        write!(f, "black  ")?;
        for i in (0..p).rev() {
            let abs = p + i;
            write!(f, "{:>4}", Self::cell(pos, self.rs, abs))?;
        }
        writeln!(f, "   kazan {:>3}", pos.kazan(Color::Black))?;

        write!(f, "white  ")?;
        for i in 0..p {
            write!(f, "{:>4}", Self::cell(pos, self.rs, i))?;
        }
        writeln!(f, "   kazan {:>3}", pos.kazan(Color::White))?;

        write!(f, "       ")?;
        for i in 0..p {
            write!(f, "{:>4}", i + 1)?;
        }
        writeln!(f)?;

        write!(f, "{} to move, ply {}", pos.side(), pos.ply())?;
        if let Some(k) = pos.tuzdik(Color::White) {
            write!(f, ", white tuzdik at black {k}")?;
        }
        if let Some(k) = pos.tuzdik(Color::Black) {
            write!(f, ", black tuzdik at white {k}")?;
        }
        Ok(())
    }
}

impl BoardDisplay<'_> {
    /// Renders one pit, marking tuzdiks with a leading `*`.
    fn cell(pos: &Position, rs: &Ruleset, abs: usize) -> String {
        match pos.tuzdik_owner_at(rs, abs) {
            Some(_) => format!("*{}", pos.pit(abs)),
            None => format!("{}", pos.pit(abs)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_fits_in_a_cache_friendly_footprint() {
        assert!(
            core::mem::size_of::<Position>() <= 48,
            "Position grew to {} bytes, the brief caps it at 48",
            core::mem::size_of::<Position>()
        );
    }

    #[test]
    fn initial_positions_conserve_stones() {
        for rs in [
            Ruleset::kazakh(),
            Ruleset::kyrgyz(),
            Ruleset::kozdatu(),
            Ruleset::bestemshi(),
        ] {
            let pos = Position::initial(&rs);
            assert!(pos.conserves_stones(&rs));
            assert_eq!(pos.stones_on_board(&rs), rs.total_stones());
            assert_eq!(pos.side(), Color::White);
            assert_eq!(pos.ply(), 0);
            assert_eq!(pos.tuzdik(Color::White), None);
            assert_eq!(pos.tuzdik(Color::Black), None);
        }
        assert_eq!(
            Position::initial(&Ruleset::kazakh()).stones_on_board(&Ruleset::kazakh()),
            162
        );
        assert_eq!(
            Position::initial(&Ruleset::kozdatu()).stones_on_board(&Ruleset::kozdatu()),
            98
        );
        assert_eq!(
            Position::initial(&Ruleset::bestemshi()).stones_on_board(&Ruleset::bestemshi()),
            50
        );
    }

    #[test]
    fn unused_pits_stay_zero_in_reduced_variants() {
        let rs = Ruleset::bestemshi();
        let pos = Position::initial(&rs);
        for i in rs.total_pits()..MAX_PITS {
            assert_eq!(pos.pit(i), 0);
        }
    }

    #[test]
    fn tuzdik_index_points_into_the_rival_row() {
        let rs = Ruleset::kazakh();
        let pos = Position::from_parts(&rs, &[9; 18], [0, 0], [3, 5], Color::White, 0);
        // White's tuzdik is pit 3 of Black's row -> absolute 9 + 2 = 11.
        assert_eq!(pos.tuzdik_index(&rs, Color::White), Some(11));
        // Black's tuzdik is pit 5 of White's row -> absolute 4.
        assert_eq!(pos.tuzdik_index(&rs, Color::Black), Some(4));
        assert_eq!(pos.tuzdik_owner_at(&rs, 11), Some(Color::White));
        assert_eq!(pos.tuzdik_owner_at(&rs, 4), Some(Color::Black));
        assert_eq!(pos.tuzdik_owner_at(&rs, 0), None);
    }

    #[test]
    fn board_renders() {
        let rs = Ruleset::kazakh();
        let text = Position::initial(&rs).display(&rs).to_string();
        assert!(text.contains("white"));
        assert!(text.contains("kazan"));
        assert!(text.contains("white to move, ply 0"));
    }
}
