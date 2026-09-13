//! Move notation: the two-digit form used by the Kazakh literature, plus
//! TK-FEN, the compact position string (ADR 0008, brief §2.4).
//!
//! A move is written as the source pit followed by the pit where the last
//! stone lands, each numbered `1..P` **inside its own row**, plus an `x`
//! suffix when the move creates a tuzdik. From the initial position, pit 7
//! gives `76` and pit 1 gives `19` (brief §2.4).
//!
//! TKN, the whole-game format built on top of this and of [`crate::game`],
//! lives in `crate::game`; see `docs/notation.md` for the full specification
//! of all three formats.

use crate::moves::Move;
use crate::position::{Color, Position};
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

/// Why a TK-FEN or TKN string could not be read, or why a `Game` could not
/// be written as one.
///
/// Covers both formats in one type (ADR 0008): TK-FEN parsing never produces
/// the TKN-only variants and vice versa, but callers that accept either
/// format (e.g. a `[TKFEN "..."]` header inside a TKN file) only need to
/// handle one error type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotationError {
    /// A TK-FEN string does not have exactly seven space-separated fields.
    TkfenFieldCount {
        /// Fields a valid TK-FEN always has.
        expected: usize,
        /// Fields actually found.
        found: usize,
    },
    /// The first TK-FEN field is missing its `/` row separator.
    MissingRowSeparator,
    /// A pit row does not have exactly [`Ruleset::pits_per_side`] entries.
    WrongPitCount {
        /// `"white"` or `"black"`.
        row: &'static str,
        /// Entries the rule set requires.
        expected: usize,
        /// Entries actually found.
        found: usize,
    },
    /// A field that must be a non-negative integer is not one.
    InvalidNumber {
        /// Which field failed to parse.
        field: &'static str,
        /// The text that was found there.
        text: String,
    },
    /// The stones in the pits and kazans do not add up to
    /// [`Ruleset::total_stones`].
    StoneCountMismatch {
        /// What the rule set requires.
        expected: u16,
        /// What the TK-FEN actually adds up to.
        found: u16,
    },
    /// A tuzdik field is neither `-` nor a valid `1..=pits_per_side` index.
    TuzdikOutOfRange {
        /// The text that was found there.
        text: String,
    },
    /// A tuzdik sits on the rule set's forbidden last pit
    /// ([`Ruleset::forbid_last_pit_tuzdik`]).
    TuzdikOnLastPit,
    /// A tuzdik mirrors the rival's, forbidden by
    /// [`Ruleset::forbid_symmetric_tuzdik`].
    SymmetricTuzdik,
    /// A tuzdik pit is not empty although
    /// [`Ruleset::tuzdik_captures_on_creation`] requires it to be.
    TuzdikPitNotEmpty,
    /// The turn field is neither `w` nor `b`.
    InvalidTurn {
        /// The text that was found there.
        text: String,
    },
    /// The move-number field is not a positive integer.
    InvalidMoveNumber {
        /// The text that was found there.
        text: String,
    },
    /// A mandatory TKN header (`Event`, `White`, `Black`, `Ruleset` or
    /// `Result`) is missing.
    MissingHeader(&'static str),
    /// A header line does not match `[Key "value"]`.
    MalformedHeader {
        /// One-based line number.
        line: usize,
    },
    /// The `[Ruleset "..."]` header names a rule set
    /// [`Ruleset::by_name`] does not recognise, or the `Game` being written
    /// carries a rule set with no known name (ADR 0008 consequences).
    UnknownRuleset(String),
    /// A movetext line has a token that is neither a move number, a move, a
    /// kazan annotation, nor a comment.
    MalformedMove {
        /// One-based line number.
        line: usize,
        /// The offending token.
        text: String,
    },
    /// A move could not be parsed or is not legal in the position it was
    /// found in.
    IllegalMove {
        /// One-based line number.
        line: usize,
        /// The move text, as written.
        text: String,
        /// Why [`Position::parse_move`] rejected it.
        source: ParseMoveError,
    },
    /// The `N.` move-number marker does not match the running count of move
    /// pairs.
    MoveNumberMismatch {
        /// One-based line number.
        line: usize,
        /// The move-pair number the reader expected next.
        expected: u32,
        /// The number actually written.
        found: u32,
    },
    /// A `(k)` kazan annotation does not match the mover's kazan after the
    /// move it follows.
    KazanMismatch {
        /// One-based line number.
        line: usize,
        /// The kazan content actually reached.
        expected: u8,
        /// The annotated value.
        found: u8,
    },
    /// The result token is not one of `1-0`, `0-1`, `1/2-1/2`, `*`.
    InvalidResult {
        /// The text that was found there.
        text: String,
    },
    /// The `[Result "..."]` header and the trailing result token disagree.
    ResultHeaderMismatch {
        /// The header's value.
        header: String,
        /// The trailing token's value.
        trailing: String,
    },
    /// The written result does not match the outcome the engine computes by
    /// replaying every move (only checked when the final position is
    /// terminal; see `docs/notation.md`).
    ResultMismatch {
        /// The result as written in the file.
        written: String,
        /// The result [`crate::position::Outcome`] computes.
        computed: String,
    },
    /// A TKN file has no movetext at all (not even a bare result).
    MissingResult,
}

impl fmt::Display for NotationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotationError::TkfenFieldCount { expected, found } => write!(
                f,
                "TK-FEN must have {expected} space-separated fields, found {found}"
            ),
            NotationError::MissingRowSeparator => {
                f.write_str("TK-FEN's first field is missing the '/' between the two rows")
            }
            NotationError::WrongPitCount {
                row,
                expected,
                found,
            } => write!(
                f,
                "{row}'s row has {found} pits, this rule set needs {expected}"
            ),
            NotationError::InvalidNumber { field, text } => {
                write!(f, "{field} is not a valid non-negative integer: {text:?}")
            }
            NotationError::StoneCountMismatch { expected, found } => write!(
                f,
                "stones do not conserve: found {found}, this rule set needs {expected}"
            ),
            NotationError::TuzdikOutOfRange { text } => {
                write!(f, "tuzdik index out of range: {text:?}")
            }
            NotationError::TuzdikOnLastPit => {
                f.write_str("a tuzdik cannot sit on this rule set's forbidden last pit")
            }
            NotationError::SymmetricTuzdik => {
                f.write_str("a tuzdik cannot mirror the rival's tuzdik under this rule set")
            }
            NotationError::TuzdikPitNotEmpty => f.write_str(
                "a tuzdik pit must be empty under this rule set's tuzdik_captures_on_creation",
            ),
            NotationError::InvalidTurn { text } => {
                write!(f, "turn must be 'w' or 'b', found {text:?}")
            }
            NotationError::InvalidMoveNumber { text } => {
                write!(f, "move number must be a positive integer, found {text:?}")
            }
            NotationError::MissingHeader(key) => write!(f, "missing mandatory header [{key}]"),
            NotationError::MalformedHeader { line } => {
                write!(f, "line {line}: malformed header, expected [Key \"value\"]")
            }
            NotationError::UnknownRuleset(name) => {
                write!(f, "unknown rule set: {name:?}")
            }
            NotationError::MalformedMove { line, text } => {
                write!(f, "line {line}: not a move, kazan annotation or comment: {text:?}")
            }
            NotationError::IllegalMove { line, text, source } => {
                write!(f, "line {line}: illegal move {text:?}: {source}")
            }
            NotationError::MoveNumberMismatch {
                line,
                expected,
                found,
            } => write!(
                f,
                "line {line}: move number {found} found, expected {expected}"
            ),
            NotationError::KazanMismatch {
                line,
                expected,
                found,
            } => write!(
                f,
                "line {line}: kazan annotation ({found}) does not match the actual kazan ({expected})"
            ),
            NotationError::InvalidResult { text } => {
                write!(f, "invalid result token: {text:?}")
            }
            NotationError::ResultHeaderMismatch { header, trailing } => write!(
                f,
                "[Result \"{header}\"] does not match the trailing result {trailing:?}"
            ),
            NotationError::ResultMismatch { written, computed } => write!(
                f,
                "result {written:?} does not match the outcome computed by replaying the game ({computed:?})"
            ),
            NotationError::MissingResult => f.write_str("no result token found"),
        }
    }
}

impl std::error::Error for NotationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            NotationError::IllegalMove { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Parses one comma-separated row of `expected` pit counts.
fn parse_row(text: &str, row: &'static str, expected: usize) -> Result<Vec<u8>, NotationError> {
    let mut values = Vec::with_capacity(expected);
    for part in text.split(',') {
        let value = part
            .trim()
            .parse::<u8>()
            .map_err(|_| NotationError::InvalidNumber {
                field: row,
                text: part.to_string(),
            })?;
        values.push(value);
    }
    if values.len() != expected {
        return Err(NotationError::WrongPitCount {
            row,
            expected,
            found: values.len(),
        });
    }
    Ok(values)
}

/// Parses a TK-FEN tuzdik field: `-` or a `1..=pits_per_side` index.
fn parse_tuzdik_field(text: &str, pits_per_side: u8) -> Result<u8, NotationError> {
    if text == "-" {
        return Ok(0);
    }
    let index: u8 = text.parse().map_err(|_| NotationError::TuzdikOutOfRange {
        text: text.to_string(),
    })?;
    if index == 0 || index > pits_per_side {
        return Err(NotationError::TuzdikOutOfRange {
            text: text.to_string(),
        });
    }
    Ok(index)
}

impl Position {
    /// Writes this position as TK-FEN (ADR 0008): pits of each row
    /// (comma-separated, sowing order), both kazans, both tuzdik indices (or
    /// `-`), the side to move, and the full move number.
    #[must_use]
    pub fn to_tkfen(&self, rs: &Ruleset) -> String {
        let p = rs.pits_per_side as usize;
        let row = |pits: &[u8]| -> String {
            pits.iter().map(u8::to_string).collect::<Vec<_>>().join(",")
        };
        let tuzdik = |k: Option<u8>| k.map_or_else(|| "-".to_string(), |k| k.to_string());
        let turn = if self.side == Color::White { "w" } else { "b" };
        let move_number = self.ply / 2 + 1;
        format!(
            "{}/{} {} {} {} {} {turn} {move_number}",
            row(&self.pits[..p]),
            row(&self.pits[p..2 * p]),
            self.kazan[0],
            self.kazan[1],
            tuzdik(self.tuzdik(Color::White)),
            tuzdik(self.tuzdik(Color::Black)),
        )
    }

    /// Reads a TK-FEN string under rule set `rs`.
    ///
    /// The number of pits per side is not read from the string; it is taken
    /// from `rs` and the row lengths are validated against it (ADR 0008: the
    /// rule set never travels inside the TK-FEN itself).
    ///
    /// # Errors
    ///
    /// See [`NotationError`]: field count, row length, non-numeric fields,
    /// stone conservation, tuzdik range and the rule set's tuzdik
    /// restrictions are all validated before the position is built.
    pub fn from_tkfen(rs: &Ruleset, text: &str) -> Result<Position, NotationError> {
        let fields: Vec<&str> = text.split_whitespace().collect();
        if fields.len() != 7 {
            return Err(NotationError::TkfenFieldCount {
                expected: 7,
                found: fields.len(),
            });
        }
        let (white_text, black_text) = fields[0]
            .split_once('/')
            .ok_or(NotationError::MissingRowSeparator)?;
        let p = rs.pits_per_side as usize;
        let white = parse_row(white_text, "white", p)?;
        let black = parse_row(black_text, "black", p)?;

        let parse_kazan = |field: &'static str, text: &str| -> Result<u8, NotationError> {
            text.parse().map_err(|_| NotationError::InvalidNumber {
                field,
                text: text.to_string(),
            })
        };
        let kazan_white = parse_kazan("kazan (white)", fields[1])?;
        let kazan_black = parse_kazan("kazan (black)", fields[2])?;

        let on_board: u16 = white
            .iter()
            .chain(black.iter())
            .map(|&s| u16::from(s))
            .sum();
        let total = on_board + u16::from(kazan_white) + u16::from(kazan_black);
        if total != rs.total_stones() {
            return Err(NotationError::StoneCountMismatch {
                expected: rs.total_stones(),
                found: total,
            });
        }

        let tuzdik_white = parse_tuzdik_field(fields[3], rs.pits_per_side)?;
        let tuzdik_black = parse_tuzdik_field(fields[4], rs.pits_per_side)?;
        if rs.forbid_last_pit_tuzdik {
            let last = rs.pits_per_side;
            if tuzdik_white == last || tuzdik_black == last {
                return Err(NotationError::TuzdikOnLastPit);
            }
        }
        if rs.forbid_symmetric_tuzdik
            && tuzdik_white != 0
            && tuzdik_black != 0
            && tuzdik_white == tuzdik_black
        {
            return Err(NotationError::SymmetricTuzdik);
        }
        if rs.tuzdik_captures_on_creation {
            if tuzdik_white != 0 && black[tuzdik_white as usize - 1] != 0 {
                return Err(NotationError::TuzdikPitNotEmpty);
            }
            if tuzdik_black != 0 && white[tuzdik_black as usize - 1] != 0 {
                return Err(NotationError::TuzdikPitNotEmpty);
            }
        }

        let side = match fields[5] {
            "w" => Color::White,
            "b" => Color::Black,
            other => {
                return Err(NotationError::InvalidTurn {
                    text: other.to_string(),
                })
            }
        };
        let move_number: u16 = fields[6]
            .parse()
            .map_err(|_| NotationError::InvalidMoveNumber {
                text: fields[6].to_string(),
            })?;
        if move_number == 0 {
            return Err(NotationError::InvalidMoveNumber {
                text: fields[6].to_string(),
            });
        }
        let ply = 2 * (move_number - 1) + u16::from(side == Color::Black);

        let mut pits = white;
        pits.extend_from_slice(&black);
        // Every check `Position::from_parts` itself performs (length, tuzdik
        // range, conservation) was already validated above with a proper
        // `NotationError`, so this cannot panic.
        Ok(Position::from_parts(
            rs,
            &pits,
            [kazan_white, kazan_black],
            [tuzdik_white, tuzdik_black],
            side,
            ply,
        ))
    }
}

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

    // ------------------------------------------------------------- TK-FEN

    #[test]
    fn initial_position_matches_the_brief_example() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        assert_eq!(
            pos.to_tkfen(&rs),
            "9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 - - w 1"
        );
    }

    #[test]
    fn tkfen_round_trips_over_a_whole_game() {
        for rs in [Ruleset::kazakh(), Ruleset::kozdatu(), Ruleset::bestemshi()] {
            let mut pos = Position::initial(&rs);
            let mut state = 42u64;
            for _ in 0..250 {
                let text = pos.to_tkfen(&rs);
                let back = Position::from_tkfen(&rs, &text).expect("valid TK-FEN");
                assert_eq!(back, pos, "round trip of {text}");
                assert_eq!(back.to_tkfen(&rs), text, "write . read . write");
                if pos.is_terminal(&rs).is_some() {
                    break;
                }
                let moves = pos.legal_move_list(&rs);
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                let m = moves[(state >> 33) as usize % moves.len()];
                pos.make_move(&rs, m);
            }
        }
    }

    #[test]
    fn tkfen_rejects_a_stone_count_mismatch() {
        let rs = Ruleset::kazakh();
        let text = "9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,8 0 0 - - w 1";
        assert_eq!(
            Position::from_tkfen(&rs, text),
            Err(NotationError::StoneCountMismatch {
                expected: 162,
                found: 161
            })
        );
    }

    #[test]
    fn tkfen_rejects_a_tuzdik_on_the_forbidden_last_pit() {
        let rs = Ruleset::kazakh();
        let text = "9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 9 - w 1";
        assert_eq!(
            Position::from_tkfen(&rs, text),
            Err(NotationError::TuzdikOnLastPit)
        );
    }

    #[test]
    fn tkfen_rejects_a_wrong_field_count() {
        let rs = Ruleset::kazakh();
        assert_eq!(
            Position::from_tkfen(&rs, "9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 - - w"),
            Err(NotationError::TkfenFieldCount {
                expected: 7,
                found: 6
            })
        );
    }
}
