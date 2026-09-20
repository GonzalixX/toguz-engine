//! Reading an opening book back out, for a human to look at.
//!
//! The engine consults the book to *play*; this consults the same file to
//! *explain*. It answers one question for one position: which moves does the
//! book record here, what weight does it give them, and — the part that
//! actually settles arguments — with what probability would each one be
//! played.
//!
//! Three things it deliberately does not do:
//!
//! * **It does not invent entries.** A book file records a handful of moves
//!   per position, not every legal one. The others are listed, because a
//!   move that is legal and absent is a fact worth seeing, but they are
//!   listed as absent: no weight, no probability, no guess.
//! * **It does not recompute the odds.** The probabilities come from
//!   `tk_book::probabilities`, the very function whose integer shares the
//!   engine's lottery draws over. An explainer that derived its own numbers
//!   would eventually disagree with the thing it explains, and then it would
//!   be worse than nothing.
//! * **It does not need a game.** It is a reference tool: it replays a line
//!   from the initial position of the book's own rule set, with no engine
//!   process anywhere near it.

use tk_core::{Color, Move, Position, Ruleset};

use crate::session::{board_snapshot, BoardSnapshot};

/// One legal move of the position being looked at, and what the book has to
/// say about it (which may be nothing).
pub(crate) struct BookMoveInfo {
    /// The move in the project's own two-digit notation.
    pub notation: String,
    /// 1-based source pit in the mover's own row.
    pub source: u8,
    /// Whether this move declines an optional tuzdik.
    pub declines: bool,
    /// The recorded weight, in hundredths of a stone, or `None` when the
    /// book does not record this move for this position.
    pub weight: Option<i16>,
    /// Chance of being played at the engine's default temperature, or `None`
    /// when not recorded (which is a certainty of zero, said honestly).
    pub probability: Option<f64>,
    /// Chance of being played with "vary openings" turned on.
    pub varied_probability: Option<f64>,
}

/// Everything the explorer shows for one position.
pub(crate) struct BookViewSnapshot {
    /// File stem of the book being read.
    pub book: String,
    /// Rule set the book was built for.
    pub ruleset: String,
    /// Book-depth ceiling the file was built with, in plies.
    pub max_ply: u32,
    /// Distinct positions in the file.
    pub positions: usize,
    /// Total entries (moves) in the file.
    pub entries: usize,
    /// The moves played to get here, in notation.
    pub line: Vec<String>,
    /// Plies played from the initial position.
    pub ply: u16,
    /// Side to move.
    pub side: Color,
    /// Whether the book records anything at all for this position.
    pub in_book: bool,
    /// How many of this position's moves the book records.
    pub recorded: usize,
    /// Every legal move, book moves first (by descending weight) and the
    /// rest after, so the whole position can be compared in one list.
    pub moves: Vec<BookMoveInfo>,
    /// Pits per row.
    pub pits_per_side: u8,
    /// The board itself, for drawing it.
    pub board: BoardSnapshot,
}

fn ruleset_of(tag: tk_book::RulesetTag) -> (Ruleset, &'static str) {
    match tag {
        tk_book::RulesetTag::Kazakh => (Ruleset::kazakh(), "kazakh"),
        tk_book::RulesetTag::Kyrgyz => (Ruleset::kyrgyz(), "kyrgyz"),
        tk_book::RulesetTag::Kozdatu => (Ruleset::kozdatu(), "kozdatu"),
        tk_book::RulesetTag::Bestemshi => (Ruleset::bestemshi(), "bestemshi"),
    }
}

/// Reads `path` and answers for the position reached by playing `line` from
/// the start.
///
/// # Errors
///
/// A string error if the file cannot be read, or if a move in `line` is not
/// notation for a legal move of the position it is played from (which is how
/// a stale link or a hand-typed line fails, rather than by showing the wrong
/// position).
pub(crate) fn view(
    stem: &str,
    path: &std::path::Path,
    line: &[String],
) -> Result<BookViewSnapshot, String> {
    let book = tk_book::Book::load(path).map_err(|e| e.to_string())?;
    let (rs, ruleset_name) = ruleset_of(book.ruleset());

    let mut pos = Position::initial(&rs);
    let mut played = Vec::new();
    for text in line {
        let mv = pos
            .parse_move(&rs, text)
            .map_err(|e| format!("jugada {text:?} inválida en esta línea: {e}"))?;
        played.push(pos.move_to_notation(&rs, mv));
        pos.make_move(&rs, mv);
    }

    let recorded = book.moves(pos.zobrist());
    let owned: Vec<tk_book::Entry> = recorded.to_vec();
    // The very same numbers the engine's lottery draws over, not a second
    // derivation of them.
    let default_p = if owned.is_empty() {
        Vec::new()
    } else {
        tk_book::probabilities(&owned, tk_book::DEFAULT_TEMPERATURE_STONES)
    };
    let varied_p = if owned.is_empty() {
        Vec::new()
    } else {
        tk_book::probabilities(&owned, tk_book::VARIED_TEMPERATURE_STONES)
    };

    let legal = pos.legal_move_list(&rs);
    let info_of = |m: Move, weight: Option<i16>, p: Option<f64>, vp: Option<f64>| BookMoveInfo {
        notation: pos.move_to_notation(&rs, m),
        source: m.source() + 1,
        declines: m.declines_tuzdik(),
        weight,
        probability: p,
        varied_probability: vp,
    };

    let mut moves: Vec<BookMoveInfo> = Vec::with_capacity(legal.len());
    for (i, entry) in owned.iter().enumerate() {
        if legal.iter().any(|m| *m == entry.mv) {
            moves.push(info_of(
                entry.mv,
                Some(entry.weight),
                default_p.get(i).copied(),
                varied_p.get(i).copied(),
            ));
        }
    }
    for m in &legal {
        if !owned.iter().any(|e| e.mv == *m) {
            moves.push(info_of(*m, None, None, None));
        }
    }

    let distinct = {
        let mut keys: Vec<u64> = book.entries().iter().map(|e| e.key).collect();
        keys.dedup();
        keys.len()
    };

    Ok(BookViewSnapshot {
        book: stem.to_string(),
        ruleset: ruleset_name.to_string(),
        max_ply: book.max_ply(),
        positions: distinct,
        entries: book.len(),
        line: played,
        ply: pos.ply(),
        side: pos.side(),
        in_book: !owned.is_empty(),
        recorded: owned.len(),
        moves,
        pits_per_side: rs.pits_per_side,
        board: board_snapshot(&rs, &pos),
    })
}
