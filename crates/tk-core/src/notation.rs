//! Move notation: the two-digit form used by the Kazakh literature.
//!
//! A move is written as the source pit followed by the pit where the last
//! stone lands, each numbered `1..P` **inside its own row**, plus an `x`
//! suffix when the move creates a tuzdik. From the initial position, pit 7
//! gives `76` and pit 1 gives `19` (brief §2.4).
//!
//! TK-FEN and TKN (whole games) are a later step of Phase 0; only move
//! notation lives here.

use crate::moves::Move;
use crate::position::Position;
use crate::ruleset::Ruleset;
use core::fmt;

/// Why a move string could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseMoveError {
    /// The string is not two digits plus an optional `x`.
    Malformed,
    /// A digit is outside `1..=pits_per_side`.
    OutOfRange,
    /// The source pit is empty, or is the rival's tuzdik.
    IllegalSource,
    /// The destination digit does not match where the last stone lands.
    DestinationMismatch {
        /// Digit the sowing actually produces.
        expected: u8,
        /// Digit found in the string.
        found: u8,
    },
    /// The string carries an `x` but the move creates no tuzdik.
    SpuriousTuzdikSuffix,
}

impl fmt::Display for ParseMoveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseMoveError::Malformed => {
                f.write_str("a move is two digits plus an optional 'x' suffix")
            }
            ParseMoveError::OutOfRange => f.write_str("pit number outside the board"),
            ParseMoveError::IllegalSource => f.write_str("the source pit is empty or is a tuzdik"),
            ParseMoveError::DestinationMismatch { expected, found } => {
                write!(f, "the last stone lands in pit {expected}, not {found}")
            }
            ParseMoveError::SpuriousTuzdikSuffix => {
                f.write_str("the 'x' suffix is written only when a tuzdik is created")
            }
        }
    }
}

impl std::error::Error for ParseMoveError {}

impl Position {
    /// Writes `m` in the standard two-digit notation.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if `m` is not legal in this position.
    #[must_use]
    pub fn move_to_notation(&self, rs: &Ruleset, m: Move) -> String {
        let src_abs = Self::row_base(rs, self.side) + m.source() as usize;
        let (last, stones) = self.sow_preview(rs, src_abs);
        let destination = last % rs.pits_per_side as usize + 1;
        let mut text = String::with_capacity(3);
        text.push(char::from(b'0' + m.source() + 1));
        text.push(char::from(b'0' + destination as u8));
        if !m.declines_tuzdik() && self.tuzdik_created_by(rs, last, stones) {
            text.push('x');
        }
        text
    }

    /// Reads a move in the standard two-digit notation, checking that the
    /// destination digit matches the sowing this position produces.
    ///
    /// A missing `x` is tolerated when the tuzdik is compulsory, because the
    /// move is then forced; when it is optional, the absent suffix is exactly
    /// what selects the [`Move::DECLINE_TUZDIK`] variant (ADR 0006).
    ///
    /// # Errors
    ///
    /// See [`ParseMoveError`].
    pub fn parse_move(&self, rs: &Ruleset, text: &str) -> Result<Move, ParseMoveError> {
        let trimmed = text.trim();
        let (digits, suffix) = match trimmed.strip_suffix(['x', 'X']) {
            Some(rest) => (rest, true),
            None => (trimmed, false),
        };
        let bytes = digits.as_bytes();
        if bytes.len() != 2 || !bytes[0].is_ascii_digit() || !bytes[1].is_ascii_digit() {
            return Err(ParseMoveError::Malformed);
        }
        let p = rs.pits_per_side;
        let source1 = bytes[0] - b'0';
        let destination1 = bytes[1] - b'0';
        if source1 < 1 || source1 > p || destination1 < 1 || destination1 > p {
            return Err(ParseMoveError::OutOfRange);
        }

        let source = source1 - 1;
        let src_abs = Self::row_base(rs, self.side) + source as usize;
        if self.pit(src_abs) == 0 || self.tuzdik_index(rs, self.side.opponent()) == Some(src_abs) {
            return Err(ParseMoveError::IllegalSource);
        }

        let (last, stones) = self.sow_preview(rs, src_abs);
        let expected = (last % p as usize + 1) as u8;
        if expected != destination1 {
            return Err(ParseMoveError::DestinationMismatch {
                expected,
                found: destination1,
            });
        }

        let creates = self.tuzdik_created_by(rs, last, stones);
        if suffix && !creates {
            return Err(ParseMoveError::SpuriousTuzdikSuffix);
        }
        if creates && !suffix && !rs.tuzdik_mandatory {
            return Ok(Move::declining(source));
        }
        Ok(Move::new(source))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::position::Color;

    #[test]
    fn notation_round_trips_over_a_whole_game() {
        let rs = Ruleset::kazakh();
        let mut pos = Position::initial(&rs);
        let mut state = 987_654_321u64;
        for _ in 0..300 {
            if pos.is_terminal(&rs).is_some() {
                break;
            }
            let moves = pos.legal_move_list(&rs);
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let m = moves[(state >> 33) as usize % moves.len()];
            let text = pos.move_to_notation(&rs, m);
            assert_eq!(pos.parse_move(&rs, &text), Ok(m), "round trip of {text}");
            pos.make_move(&rs, m);
        }
    }

    #[test]
    fn notation_is_relative_to_each_row() {
        let rs = Ruleset::kazakh();
        let mut pos = Position::initial(&rs);
        assert_eq!(pos.move_to_notation(&rs, Move::new(6)), "76");
        pos.make_move(&rs, Move::new(6));
        assert_eq!(pos.side(), Color::Black);
        // Black's pit 1 now holds ten stones, so the sowing wraps round and
        // the last one lands in White's pit 1.
        assert_eq!(pos.move_to_notation(&rs, Move::new(0)), "11");
    }

    #[test]
    fn parser_rejects_bad_input() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        assert_eq!(pos.parse_move(&rs, ""), Err(ParseMoveError::Malformed));
        assert_eq!(pos.parse_move(&rs, "7"), Err(ParseMoveError::Malformed));
        assert_eq!(pos.parse_move(&rs, "7a"), Err(ParseMoveError::Malformed));
        assert_eq!(pos.parse_move(&rs, "0 1"), Err(ParseMoveError::Malformed));
        assert_eq!(pos.parse_move(&rs, "07"), Err(ParseMoveError::OutOfRange));
        assert_eq!(
            pos.parse_move(&rs, "75"),
            Err(ParseMoveError::DestinationMismatch {
                expected: 6,
                found: 5
            })
        );
        assert_eq!(
            pos.parse_move(&rs, "76x"),
            Err(ParseMoveError::SpuriousTuzdikSuffix)
        );
        assert!(!ParseMoveError::Malformed.to_string().is_empty());
    }

    #[test]
    fn parser_rejects_an_empty_source() {
        let rs = Ruleset::kazakh();
        let mut pits = [9u8; 18];
        pits[0] = 0;
        let pos = Position::from_parts(&rs, &pits, [9, 0], [0, 0], Color::White, 0);
        assert_eq!(
            pos.parse_move(&rs, "19"),
            Err(ParseMoveError::IllegalSource)
        );
    }

    #[test]
    fn whitespace_is_tolerated() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        assert_eq!(pos.parse_move(&rs, " 76 "), Ok(Move::new(6)));
    }
}
