//! A played game: rule set, starting position, move history, and TKN
//! (Toguz Kumalak Notation) reading/writing (ADR 0008).
//!
//! `Position` on its own knows nothing about history (ADR 0003); `Game` adds
//! exactly that, on top of `Position` and the move notation from
//! `crate::notation`, so that a whole game can be recorded, replayed and
//! serialised. See `docs/notation.md` for the full TKN specification.

use crate::moves::Move;
use crate::notation::NotationError;
use crate::position::{Outcome, Position, Termination, Undo, Winner};
use crate::ruleset::{Ruleset, RULESET_NAMES};
use core::fmt;

/// A move that is not legal in the position [`Game::play`] tried to play it
/// in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IllegalMoveError(pub Move);

impl fmt::Display for IllegalMoveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "move {:?} is not legal in the current position", self.0)
    }
}

impl std::error::Error for IllegalMoveError {}

/// Sum of both kazans: strictly monotonic across a capture, and unchanged
/// otherwise, used to bound the window a repetition can occur in (ADR 0023
/// D4).
fn kazan_sum(pos: &Position) -> u16 {
    u16::from(pos.kazan(crate::Color::White)) + u16::from(pos.kazan(crate::Color::Black))
}

/// How [`Game::to_tkn`] writes kazan annotations.
///
/// `(k)` after a move records the mover's kazan content right after that
/// move (ADR 0008). The Kazakh sources annotate every move this way, hence
/// the default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TknWriteOptions {
    /// Whether to write the `(k)` kazan annotation after every move.
    pub kazan_annotations: bool,
}

impl Default for TknWriteOptions {
    fn default() -> Self {
        TknWriteOptions {
            kazan_annotations: true,
        }
    }
}

/// A game in progress or finished: a rule set, the position it started
/// from, the current position, and everything needed to write it out as TKN.
///
/// `Position` stays history-free (ADR 0003); `Game` is the layer that adds
/// a move list, the Zobrist key of every position visited (for
/// [`Game::repetition_count`]), per-move comments and PGN-style headers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    rs: Ruleset,
    start: Position,
    current: Position,
    moves: Vec<Move>,
    keys: Vec<u64>,
    /// Index into `keys` where the current capture-free stretch starts: the
    /// earliest key that can still recur, since kazans never decrease and a
    /// capture makes every earlier position unreachable (ADR 0023 D4).
    capture_free_start: usize,
    /// `capture_free_start` before each move, so [`Game::undo`] can restore
    /// it without rescanning.
    capture_free_start_stack: Vec<usize>,
    undo_stack: Vec<Undo>,
    comments: Vec<Option<String>>,
    headers: Vec<(String, String)>,
    adjudication: Option<(Winner, String)>,
}

impl Game {
    /// Starts a new game from the initial position of `rs`.
    #[must_use]
    pub fn new(rs: Ruleset) -> Self {
        Self::from_position(rs, Position::initial(&rs))
    }

    /// Starts a game from an arbitrary position (a TK-FEN start, ADR 0008).
    #[must_use]
    pub fn from_position(rs: Ruleset, pos: Position) -> Self {
        Game {
            rs,
            start: pos,
            current: pos,
            moves: Vec::new(),
            keys: vec![pos.zobrist()],
            capture_free_start: 0,
            capture_free_start_stack: Vec::new(),
            undo_stack: Vec::new(),
            comments: Vec::new(),
            headers: Vec::new(),
            adjudication: None,
        }
    }

    /// Plays `m`, appending it to the history.
    ///
    /// # Errors
    ///
    /// Returns [`IllegalMoveError`] without changing anything if `m` is not
    /// legal in the current position.
    pub fn play(&mut self, m: Move) -> Result<(), IllegalMoveError> {
        if !self.current.legal_move_list(&self.rs).contains(m) {
            return Err(IllegalMoveError(m));
        }
        let kazan_sum_before = kazan_sum(&self.current);
        let undo = self.current.make_move(&self.rs, m);
        self.undo_stack.push(undo);
        self.moves.push(m);
        self.comments.push(None);
        self.keys.push(self.current.zobrist());
        self.capture_free_start_stack.push(self.capture_free_start);
        if kazan_sum(&self.current) != kazan_sum_before {
            // A capture just happened: no position before this one can
            // recur, since kazans never decrease.
            self.capture_free_start = self.keys.len() - 1;
        }
        Ok(())
    }

    /// Takes back the last move played, returning it, or `None` if the game
    /// is already at its starting position.
    pub fn undo(&mut self) -> Option<Move> {
        let undo = self.undo_stack.pop()?;
        let m = self.moves.pop()?;
        self.comments.pop();
        self.keys.pop();
        self.capture_free_start = self.capture_free_start_stack.pop()?;
        self.current.unmake_move(undo);
        Some(m)
    }

    /// How many times the current position's Zobrist key already appeared
    /// earlier in this game's history, within the window [`Game::history`]
    /// returns (ADR 0023: the third occurrence, `>= 2` here, is a
    /// repetition draw when [`Ruleset::repetition_draw`] is set; see
    /// [`Game::outcome`]).
    #[must_use]
    pub fn repetition_count(&self) -> u32 {
        let current = self.current.zobrist();
        self.history().iter().filter(|&&k| k == current).count() as u32
    }

    /// The keys of the positions before the current one that can still
    /// recur, oldest first: those since the last capture, i.e. since the sum
    /// of both kazans last changed (ADR 0023 D4). Kazans never decrease, so
    /// earlier positions are unreachable and are not included.
    ///
    /// This is exactly the `history` argument [`crate::Agent::choose`]
    /// expects for the game this position belongs to.
    #[must_use]
    pub fn history(&self) -> &[u64] {
        let last = self.keys.len() - 1;
        &self.keys[self.capture_free_start..last]
    }

    /// The outcome, if the game is over.
    ///
    /// Checked in the order ADR 0023 D1 fixes: a terminal
    /// [`Position`] outcome other than
    /// [`Termination::MaxPlies`] always wins (a move that ends the game on
    /// the board takes precedence); otherwise, with
    /// [`Ruleset::repetition_draw`] set, a third occurrence of the current
    /// key reports [`Termination::Repetition`] with the kazans as they
    /// stand; otherwise the position's own outcome (a [`Termination::MaxPlies`]
    /// adjudication, or `None`).
    #[must_use]
    pub fn outcome(&self) -> Option<Outcome> {
        let terminal = self.current.is_terminal(&self.rs);
        if let Some(o) = terminal {
            if o.termination != Termination::MaxPlies {
                return Some(o);
            }
        }
        if self.rs.repetition_draw && self.repetition_count() >= 2 {
            let score = (
                self.current.kazan(crate::Color::White),
                self.current.kazan(crate::Color::Black),
            );
            return Some(Outcome {
                winner: Winner::Draw,
                score,
                termination: Termination::Repetition,
            });
        }
        terminal
    }

    /// Records a result decided outside the rules engine: forfeit,
    /// adjudication, a crash, a timeout -- anything the arena (Fase 1) needs
    /// to record for a game whose position is not terminal.
    ///
    /// `termination` is a free-text token, by convention lowercase
    /// kebab-case (`"illegal-move"`, `"timeout"`, `"crash"`,
    /// `"adjudication"`); it must not contain `"`, a newline or a space.
    ///
    /// This has no effect on [`Game::outcome`], and is ignored entirely
    /// (including by [`Game::to_tkn`]) once the position becomes terminal:
    /// the engine's own outcome always takes precedence. [`Game::play`] and
    /// [`Game::undo`] do not touch it; clearing it is the caller's
    /// responsibility.
    pub fn set_adjudication(&mut self, winner: Winner, termination: impl Into<String>) {
        let termination = termination.into();
        debug_assert!(
            !termination.contains('"') && !termination.contains('\n') && !termination.contains(' '),
            "adjudication termination token must not contain quotes, newlines or spaces"
        );
        self.adjudication = Some((winner, termination));
    }

    /// Clears a result set by [`Game::set_adjudication`], if any.
    pub fn clear_adjudication(&mut self) {
        self.adjudication = None;
    }

    /// The result set by [`Game::set_adjudication`], if any and if it has
    /// not been superseded by an [`Game::outcome`].
    #[must_use]
    pub fn adjudication(&self) -> Option<(Winner, &str)> {
        self.adjudication.as_ref().map(|(w, t)| (*w, t.as_str()))
    }

    /// The winner of this game: from [`Game::outcome`] if the position is
    /// terminal, otherwise from [`Game::adjudication`], otherwise `None`.
    #[must_use]
    pub fn winner(&self) -> Option<Winner> {
        self.outcome()
            .map(|o| o.winner)
            .or_else(|| self.adjudication.as_ref().map(|(w, _)| *w))
    }

    /// The moves played so far, in order.
    #[must_use]
    pub fn moves(&self) -> &[Move] {
        &self.moves
    }

    /// The rule set this game is played under.
    #[must_use]
    pub const fn ruleset(&self) -> &Ruleset {
        &self.rs
    }

    /// The position the game started from.
    #[must_use]
    pub const fn start(&self) -> &Position {
        &self.start
    }

    /// The current position.
    #[must_use]
    pub const fn position(&self) -> &Position {
        &self.current
    }

    /// The value of header `key` (`Event`, `White`, `TimeControl`, ...), if
    /// set.
    #[must_use]
    pub fn header(&self, key: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Sets (or replaces) a header. `Ruleset`, `Result`, `Score` and
    /// `Termination` are derived by [`Game::to_tkn`] from the game itself
    /// and are not stored here; setting them has no effect on writing.
    pub fn set_header(&mut self, key: impl Into<String>, value: impl Into<String>) {
        let key = key.into();
        let value = value.into();
        match self.headers.iter_mut().find(|(k, _)| *k == key) {
            Some(entry) => entry.1 = value,
            None => self.headers.push((key, value)),
        }
    }

    /// Every header currently set, in no particular order.
    #[must_use]
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// The comment attached to the move at `ply` (0-based), if any.
    #[must_use]
    pub fn comment(&self, ply: usize) -> Option<&str> {
        self.comments.get(ply).and_then(|c| c.as_deref())
    }

    /// Attaches (or replaces) a comment on the move at `ply` (0-based). Does
    /// nothing if `ply` is out of range.
    pub fn set_comment(&mut self, ply: usize, text: impl Into<String>) {
        if let Some(slot) = self.comments.get_mut(ply) {
            *slot = Some(text.into());
        }
    }
}

// ------------------------------------------------------------------- names

/// The canonical TKN name for `rs`, if it matches one of the four rule sets
/// [`Ruleset::by_name`] recognises.
///
/// `Ruleset::kyrgyz()` and `Ruleset::kazakh()` are equal by value until open
/// question Q6 is closed (`docs/rules-open-questions.md`), so a game built
/// with `Ruleset::kyrgyz()` currently resolves to `"kazakh"` here -- the
/// first matching name -- rather than losing the information some other
/// way; see `docs/notation.md`.
fn ruleset_name(rs: &Ruleset) -> Option<&'static str> {
    RULESET_NAMES
        .iter()
        .copied()
        .find(|&name| Ruleset::by_name(name).as_ref() == Some(rs))
}

fn winner_token(winner: Winner) -> &'static str {
    match winner {
        Winner::White => "1-0",
        Winner::Black => "0-1",
        Winner::Draw => "1/2-1/2",
    }
}

fn result_token(outcome: &Outcome) -> &'static str {
    winner_token(outcome.winner)
}

/// The inverse of [`winner_token`]: `None` for `"*"`, which is not a winner.
fn winner_from_token(token: &str) -> Option<Winner> {
    match token {
        "1-0" => Some(Winner::White),
        "0-1" => Some(Winner::Black),
        "1/2-1/2" => Some(Winner::Draw),
        _ => None,
    }
}

/// Header keys [`Game::to_tkn`] always derives itself, and therefore never
/// takes from [`Game::headers`] (either because they are mandatory and
/// written first, or because [`Game::set_header`] ignores them, ADR 0008
/// addendum 2026-09-13).
const RESERVED_HEADER_KEYS: [&str; 11] = [
    "Event",
    "White",
    "Black",
    "Ruleset",
    "Result",
    "Date",
    "Round",
    "Score",
    "Termination",
    "TimeControl",
    "TKFEN",
];

fn termination_token(t: Termination) -> &'static str {
    match t {
        Termination::Threshold => "threshold",
        Termination::Atsyrau => "atsyrau",
        Termination::BoardEmpty => "board-empty",
        Termination::MaxPlies => "max-plies",
        Termination::Repetition => "repetition",
    }
}

const RESULT_TOKENS: [&str; 4] = ["1-0", "0-1", "1/2-1/2", "*"];

// ------------------------------------------------------------------- write

impl Game {
    /// Writes the game as TKN (ADR 0008): headers, then movetext, then the
    /// result token.
    ///
    /// Headers are written in a fixed order so that write -> read -> write
    /// is byte-identical: the five mandatory ones (`Event`, `White`,
    /// `Black`, `Ruleset`, `Result`), then the applicable optional ones in
    /// alphabetical order (`Date`, `Round`, `Score`, `Termination`,
    /// `TimeControl`, `TKFEN`), then any other header set with
    /// [`Game::set_header`] (free headers such as `Opening` or `Seed`,
    /// alphabetical by key). `Ruleset`, `Result`, `Score` and `Termination`
    /// are always derived from the game itself, never from a header set
    /// with [`Game::set_header`].
    ///
    /// `Result` and `Termination` come from [`Game::outcome`] when the
    /// position is terminal; otherwise, from [`Game::adjudication`] if one
    /// was set (`Result` becomes the adjudicated winner's token,
    /// `Termination` its termination token), or `Result "*"` and no
    /// `Termination` header at all if neither applies.
    ///
    /// # Errors
    ///
    /// [`NotationError::MissingHeader`] if `Event`, `White` or `Black` was
    /// never set; [`NotationError::UnknownRuleset`] if this game's rule set
    /// does not match the name of any of the four [`Ruleset::by_name`]
    /// knows (a custom rule set has no name to write yet, ADR 0008).
    pub fn to_tkn(&self, opts: &TknWriteOptions) -> Result<String, NotationError> {
        let mut out = String::new();
        for key in ["Event", "White", "Black"] {
            let value = self.header(key).ok_or(NotationError::MissingHeader(key))?;
            write_header(&mut out, key, value);
        }
        let ruleset = ruleset_name(&self.rs).ok_or_else(|| {
            NotationError::UnknownRuleset("<rule set has no known name>".to_string())
        })?;
        write_header(&mut out, "Ruleset", ruleset);
        let outcome = self.outcome();
        let result = match (&outcome, &self.adjudication) {
            (Some(o), _) => result_token(o),
            (None, Some((winner, _))) => winner_token(*winner),
            (None, None) => "*",
        };
        write_header(&mut out, "Result", result);

        if let Some(v) = self.header("Date") {
            write_header(&mut out, "Date", v);
        }
        if let Some(v) = self.header("Round") {
            write_header(&mut out, "Round", v);
        }
        if let Some(o) = &outcome {
            write_header(&mut out, "Score", &format!("{}:{}", o.score.0, o.score.1));
        }
        match (&outcome, &self.adjudication) {
            (Some(o), _) => write_header(&mut out, "Termination", termination_token(o.termination)),
            (None, Some((_, termination))) => write_header(&mut out, "Termination", termination),
            (None, None) => {}
        }
        if let Some(v) = self.header("TimeControl") {
            write_header(&mut out, "TimeControl", v);
        }
        if self.start != Position::initial(&self.rs) {
            write_header(&mut out, "TKFEN", &self.start.to_tkfen(&self.rs));
        }

        let mut free_headers: Vec<&(String, String)> = self
            .headers
            .iter()
            .filter(|(k, _)| !RESERVED_HEADER_KEYS.contains(&k.as_str()))
            .collect();
        free_headers.sort_by(|a, b| a.0.cmp(&b.0));
        for (key, value) in free_headers {
            write_header(&mut out, key, value);
        }

        out.push('\n');

        let mut pos = self.start;
        for (i, pair) in self.moves.chunks(2).enumerate() {
            out.push_str(&format!("{}.", i + 1));
            for (j, &m) in pair.iter().enumerate() {
                let ply = i * 2 + j;
                let mover = pos.side();
                let text = pos.move_to_notation(&self.rs, m);
                out.push(' ');
                out.push_str(&text);
                pos.make_move(&self.rs, m);
                if opts.kazan_annotations {
                    out.push_str(&format!(" ({})", pos.kazan(mover)));
                }
                if let Some(comment) = self.comment(ply) {
                    out.push_str(&format!(" {{{comment}}}"));
                }
            }
            out.push('\n');
        }
        out.push_str(result);
        out.push('\n');
        Ok(out)
    }
}

fn write_header(out: &mut String, key: &str, value: &str) {
    out.push_str(&format!("[{key} \"{value}\"]\n"));
}

// -------------------------------------------------------------------- read

/// One token of TKN movetext, with the 1-based line it came from.
enum Token {
    /// `N.`
    MoveNumber(u32),
    /// A move in the standard two-digit notation, with optional `x`.
    Move(String),
    /// `(k)`: a kazan annotation.
    Kazan(u8),
    /// `{...}`: a comment.
    Comment(String),
    /// One of `1-0`, `0-1`, `1/2-1/2`, `*`.
    Result(String),
}

fn classify(text: &str) -> Token {
    if let Some(digits) = text.strip_suffix('.') {
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(n) = digits.parse() {
                return Token::MoveNumber(n);
            }
        }
    }
    if RESULT_TOKENS.contains(&text) {
        return Token::Result(text.to_string());
    }
    Token::Move(text.to_string())
}

/// Splits one movetext line into tokens, honouring `{...}` comments, `(...)`
/// kazan annotations and a `;` line comment. UTF-8 safe: everything is
/// sliced on character boundaries found by [`str::find`].
fn tokenize_line(line_no: usize, line: &str) -> Result<Vec<(usize, Token)>, NotationError> {
    let mut tokens = Vec::new();
    let mut chars = line.char_indices().peekable();
    while let Some(&(i, c)) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        if c == ';' {
            break;
        }
        if c == '{' || c == '(' {
            let close = if c == '{' { '}' } else { ')' };
            let Some(rel_end) = line[i..].find(close) else {
                return Err(NotationError::MalformedMove {
                    line: line_no,
                    text: line[i..].to_string(),
                });
            };
            let end = i + rel_end + close.len_utf8();
            let raw = &line[i..end];
            let token = if c == '{' {
                Token::Comment(raw[1..raw.len() - 1].to_string())
            } else {
                let inner = &raw[1..raw.len() - 1];
                let value = inner
                    .parse::<u8>()
                    .map_err(|_| NotationError::MalformedMove {
                        line: line_no,
                        text: raw.to_string(),
                    })?;
                Token::Kazan(value)
            };
            tokens.push((line_no, token));
            while let Some(&(j, _)) = chars.peek() {
                if j >= end {
                    break;
                }
                chars.next();
            }
            continue;
        }
        let start = i;
        let mut end = i;
        while let Some(&(j, cc)) = chars.peek() {
            if cc.is_whitespace() || cc == '{' || cc == '(' || cc == ';' {
                break;
            }
            end = j + cc.len_utf8();
            chars.next();
        }
        tokens.push((line_no, classify(&line[start..end])));
    }
    Ok(tokens)
}

fn parse_header_line(trimmed: &str, line_no: usize) -> Result<(String, String), NotationError> {
    if !trimmed.ends_with(']') {
        return Err(NotationError::MalformedHeader { line: line_no });
    }
    let inner = &trimmed[1..trimmed.len() - 1];
    let first_quote = inner
        .find('"')
        .ok_or(NotationError::MalformedHeader { line: line_no })?;
    let last_quote = inner
        .rfind('"')
        .ok_or(NotationError::MalformedHeader { line: line_no })?;
    if last_quote <= first_quote {
        return Err(NotationError::MalformedHeader { line: line_no });
    }
    let key = inner[..first_quote].trim().to_string();
    if key.is_empty() {
        return Err(NotationError::MalformedHeader { line: line_no });
    }
    let value = inner[first_quote + 1..last_quote].to_string();
    Ok((key, value))
}

impl Game {
    /// Reads a whole game from TKN (ADR 0008).
    ///
    /// Every move is validated against the rule engine: the text must parse
    /// (`Position::parse_move`), and a `(k)` kazan annotation must match the
    /// mover's kazan right after that move. The `[Result "..."]` header,
    /// the trailing result token, and (when the final position is terminal)
    /// the engine's own [`Outcome`] must all agree; `Score` and
    /// `Termination`, when present, are checked the same way.
    ///
    /// If the final position is *not* terminal and the trailing token is not
    /// `*`, the game is not rejected: the result is recorded as an
    /// adjudication ([`Game::set_adjudication`]), with `Termination`
    /// (defaulting to `"adjudication"`) as its token. A `Termination`
    /// header alongside a `*` result is ignored, since there is nothing to
    /// adjudicate.
    ///
    /// # Errors
    ///
    /// See [`NotationError`].
    pub fn from_tkn(text: &str) -> Result<Game, NotationError> {
        let mut headers: Vec<(String, String)> = Vec::new();
        let mut ruleset_value: Option<Ruleset> = None;
        let mut tkfen_value: Option<String> = None;
        let mut result_header: Option<String> = None;
        let mut score_header: Option<String> = None;
        let mut termination_header: Option<String> = None;
        let mut movetext_lines: Vec<(usize, &str)> = Vec::new();
        let mut in_movetext = false;

        for (i, raw_line) in text.lines().enumerate() {
            let line_no = i + 1;
            let trimmed = raw_line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if !in_movetext && trimmed.starts_with('[') {
                let (key, value) = parse_header_line(trimmed, line_no)?;
                match key.as_str() {
                    "Ruleset" => {
                        ruleset_value = Some(
                            Ruleset::by_name(&value)
                                .ok_or_else(|| NotationError::UnknownRuleset(value.clone()))?,
                        );
                    }
                    "TKFEN" => tkfen_value = Some(value),
                    "Result" => result_header = Some(value),
                    "Score" => score_header = Some(value),
                    "Termination" => termination_header = Some(value),
                    _ => match headers.iter_mut().find(|(k, _)| *k == key) {
                        Some(entry) => entry.1 = value,
                        None => headers.push((key, value)),
                    },
                }
                continue;
            }
            in_movetext = true;
            movetext_lines.push((line_no, trimmed));
        }

        for key in ["Event", "White", "Black"] {
            if !headers.iter().any(|(k, _)| k == key) {
                return Err(NotationError::MissingHeader(key));
            }
        }
        let rs = ruleset_value.ok_or(NotationError::MissingHeader("Ruleset"))?;
        let result_header = result_header.ok_or(NotationError::MissingHeader("Result"))?;

        let start = match &tkfen_value {
            Some(text) => Position::from_tkfen(&rs, text)?,
            None => Position::initial(&rs),
        };
        let start_side = start.side();

        let mut tokens = Vec::new();
        for (line_no, line) in &movetext_lines {
            tokens.extend(tokenize_line(*line_no, line)?);
        }

        let mut pos = start;
        let mut moves: Vec<Move> = Vec::new();
        let mut move_comments: Vec<Option<String>> = Vec::new();
        let mut result_token_found: Option<(usize, String)> = None;
        let mut i = 0;
        while i < tokens.len() {
            let (line_no, token) = &tokens[i];
            match token {
                Token::MoveNumber(n) => {
                    let expected = moves.len() as u32 / 2 + 1;
                    if *n != expected {
                        return Err(NotationError::MoveNumberMismatch {
                            line: *line_no,
                            expected,
                            found: *n,
                        });
                    }
                }
                Token::Comment(text) => {
                    if let Some(slot) = move_comments.last_mut() {
                        *slot = Some(text.clone());
                    }
                }
                Token::Kazan(value) => {
                    let idx =
                        moves
                            .len()
                            .checked_sub(1)
                            .ok_or_else(|| NotationError::MalformedMove {
                                line: *line_no,
                                text: format!("({value})"),
                            })?;
                    let mover = if idx % 2 == 0 {
                        start_side
                    } else {
                        start_side.opponent()
                    };
                    if pos.kazan(mover) != *value {
                        return Err(NotationError::KazanMismatch {
                            line: *line_no,
                            expected: pos.kazan(mover),
                            found: *value,
                        });
                    }
                }
                Token::Result(text) => {
                    result_token_found = Some((*line_no, text.clone()));
                    i += 1;
                    break;
                }
                Token::Move(text) => {
                    let m =
                        pos.parse_move(&rs, text)
                            .map_err(|source| NotationError::IllegalMove {
                                line: *line_no,
                                text: text.clone(),
                                source,
                            })?;
                    pos.make_move(&rs, m);
                    moves.push(m);
                    move_comments.push(None);
                }
            }
            i += 1;
        }

        let (result_line, trailing) = result_token_found.ok_or(NotationError::MissingResult)?;
        if i != tokens.len() {
            return Err(NotationError::MalformedMove {
                line: result_line,
                text: "content after the result token".to_string(),
            });
        }
        if result_header != trailing {
            return Err(NotationError::ResultHeaderMismatch {
                header: result_header,
                trailing,
            });
        }

        let mut game = Game::from_position(rs, start);
        game.headers = headers;
        for m in &moves {
            game.play(*m).map_err(|_| NotationError::MalformedMove {
                line: result_line,
                text: "a move validated by parse_move was rejected by play".to_string(),
            })?;
        }
        for (idx, comment) in move_comments.into_iter().enumerate() {
            if let Some(text) = comment {
                game.set_comment(idx, text);
            }
        }

        if let Some(outcome) = game.outcome() {
            let computed = result_token(&outcome);
            if trailing != computed {
                return Err(NotationError::ResultMismatch {
                    written: trailing,
                    computed: computed.to_string(),
                });
            }
            if let Some(score) = score_header {
                let expected = format!("{}:{}", outcome.score.0, outcome.score.1);
                if score != expected {
                    return Err(NotationError::ResultMismatch {
                        written: score,
                        computed: expected,
                    });
                }
            }
            if let Some(term) = termination_header {
                let expected = termination_token(outcome.termination);
                if term != expected {
                    return Err(NotationError::ResultMismatch {
                        written: term,
                        computed: expected.to_string(),
                    });
                }
            }
        } else if let Some(winner) = winner_from_token(&trailing) {
            let termination = termination_header.unwrap_or_else(|| "adjudication".to_string());
            game.set_adjudication(winner, termination);
        }

        Ok(game)
    }
}

impl Game {
    /// Reads every game out of a multi-game TKN text (ADR 0010, Fase 1
    /// arena output).
    ///
    /// A new game starts on any line beginning with `[`, once movetext
    /// (a non-empty line that does not start with `[`) has already been
    /// seen for the game in progress; this lets consecutive games be
    /// separated by a blank line, but does not require it. Each chunk is
    /// parsed with [`Game::from_tkn`]. An empty (or all-whitespace) `text`
    /// returns an empty vector.
    ///
    /// # Errors
    ///
    /// The first game that fails to parse aborts the whole read; see
    /// [`NotationError`].
    pub fn from_tkn_all(text: &str) -> Result<Vec<Game>, NotationError> {
        let mut games = Vec::new();
        let mut current = String::new();
        let mut seen_movetext = false;

        for line in text.lines() {
            let trimmed = line.trim();
            let starts_new_game = trimmed.starts_with('[') && seen_movetext;
            if starts_new_game {
                games.push(Game::from_tkn(&current)?);
                current.clear();
                seen_movetext = false;
            }
            if !trimmed.is_empty() && !trimmed.starts_with('[') {
                seen_movetext = true;
            }
            current.push_str(line);
            current.push('\n');
        }
        if !current.trim().is_empty() {
            games.push(Game::from_tkn(&current)?);
        }
        Ok(games)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ruleset::{Ruleset, MAX_PITS_PER_SIDE};

    fn sample_game() -> Game {
        let mut game = Game::new(Ruleset::kazakh());
        game.set_header("Event", "Test game");
        game.set_header("White", "Alice");
        game.set_header("Black", "Bob");
        let m1 = game.position().legal_move_list(game.ruleset())[0];
        game.play(m1).unwrap();
        let m2 = game.position().legal_move_list(game.ruleset())[0];
        game.play(m2).unwrap();
        game
    }

    #[test]
    fn play_rejects_an_illegal_move() {
        let mut game = Game::new(Ruleset::kazakh());
        // Pit 1 (index 0) is legal at the start, so index 9 (out of a
        // 9-pit row) obviously is not.
        let illegal = Move::new(9);
        assert_eq!(game.play(illegal), Err(IllegalMoveError(illegal)));
    }

    #[test]
    fn undo_restores_the_previous_position() {
        let mut game = Game::new(Ruleset::kazakh());
        let before = *game.position();
        let m = game.position().legal_move_list(game.ruleset())[0];
        game.play(m).unwrap();
        assert_ne!(*game.position(), before);
        assert_eq!(game.undo(), Some(m));
        assert_eq!(*game.position(), before);
        assert_eq!(game.undo(), None);
    }

    #[test]
    fn to_tkn_requires_the_mandatory_headers() {
        let game = Game::new(Ruleset::kazakh());
        assert_eq!(
            game.to_tkn(&TknWriteOptions::default()),
            Err(NotationError::MissingHeader("Event"))
        );
    }

    #[test]
    fn to_tkn_then_from_tkn_round_trips() {
        let game = sample_game();
        let text = game.to_tkn(&TknWriteOptions::default()).unwrap();
        let parsed = Game::from_tkn(&text).unwrap();
        assert_eq!(parsed.moves(), game.moves());
        assert_eq!(*parsed.position(), *game.position());
        let text2 = parsed.to_tkn(&TknWriteOptions::default()).unwrap();
        assert_eq!(text, text2, "write . read . write must be identical");
    }

    #[test]
    fn from_tkn_rejects_an_illegal_move() {
        let text = "[Event \"e\"]\n[White \"w\"]\n[Black \"b\"]\n[Ruleset \"kazakh\"]\n[Result \"*\"]\n\n1. 99\n*\n";
        let err = Game::from_tkn(text).unwrap_err();
        assert!(matches!(err, NotationError::IllegalMove { .. }));
    }

    #[test]
    fn from_tkn_rejects_a_missing_header() {
        let text = "[White \"w\"]\n[Black \"b\"]\n[Ruleset \"kazakh\"]\n[Result \"*\"]\n\n*\n";
        assert_eq!(
            Game::from_tkn(text),
            Err(NotationError::MissingHeader("Event"))
        );
    }

    #[test]
    fn from_tkn_all_reads_two_concatenated_games() {
        let game_a = sample_game();
        let game_b = sample_game();
        let text_a = game_a.to_tkn(&TknWriteOptions::default()).unwrap();
        let text_b = game_b.to_tkn(&TknWriteOptions::default()).unwrap();
        let combined = format!("{text_a}\n\n{text_b}");

        let games = Game::from_tkn_all(&combined).unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!(
            games[0].to_tkn(&TknWriteOptions::default()).unwrap(),
            text_a
        );
        assert_eq!(
            games[1].to_tkn(&TknWriteOptions::default()).unwrap(),
            text_b
        );
    }

    #[test]
    fn from_tkn_all_reads_a_single_game_as_a_vec_of_one() {
        let game = sample_game();
        let text = game.to_tkn(&TknWriteOptions::default()).unwrap();
        let games = Game::from_tkn_all(&text).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].moves(), game.moves());
    }

    #[test]
    fn from_tkn_all_of_empty_text_is_empty() {
        assert_eq!(Game::from_tkn_all("").unwrap(), Vec::new());
        assert_eq!(Game::from_tkn_all("   \n  \n").unwrap(), Vec::new());
    }

    // --------------------------------------------------------- ADR 0023

    /// Breadth-first search from `start` for the shortest sequence of moves
    /// that returns to its Zobrist key without ever changing the kazan sum
    /// (i.e. a capture-free cycle), bounded so the test stays fast.
    fn find_capture_free_cycle(rs: &Ruleset, start: Position) -> Option<Vec<Move>> {
        use std::collections::{HashSet, VecDeque};

        let start_key = start.zobrist();
        let start_sum = kazan_sum(&start);

        let mut queue: VecDeque<(Position, Vec<Move>)> = VecDeque::new();
        let mut seen: HashSet<u64> = HashSet::new();
        queue.push_back((start, Vec::new()));
        seen.insert(start_key);

        const MAX_DEPTH: usize = 40;
        const MAX_VISITED: usize = 2_000_000;
        while let Some((pos, path)) = queue.pop_front() {
            if path.len() >= MAX_DEPTH || seen.len() >= MAX_VISITED {
                continue;
            }
            if pos.is_terminal(rs).is_some() {
                continue;
            }
            for &m in &pos.legal_move_list(rs) {
                let mut next = pos;
                next.make_move(rs, m);
                if kazan_sum(&next) != start_sum {
                    continue;
                }
                let mut next_path = path.clone();
                next_path.push(m);
                if next.zobrist() == start_key && !next_path.is_empty() {
                    return Some(next_path);
                }
                if seen.insert(next.zobrist()) {
                    queue.push_back((next, next_path));
                }
            }
        }
        None
    }

    /// A tiny custom rule set (three pits per side, one stone each) whose
    /// capture-free reachable subgraph from the initial position is small
    /// enough for [`find_capture_free_cycle`] to explore exhaustively and
    /// find a return to the start (ADR 0023 test): with a single stone per
    /// pit almost every sow shifts one stone by one pit, rarely piling two
    /// stones into a rival pit (the only way to capture).
    fn tiny_ruleset() -> Ruleset {
        Ruleset {
            pits_per_side: 3,
            initial_stones: 1,
            tuzdik_enabled: false,
            tuzdik_mandatory: false,
            tuzdik_target_count: 3,
            forbid_last_pit_tuzdik: true,
            forbid_symmetric_tuzdik: true,
            tuzdik_captures_on_creation: true,
            capture_leaves_one: false,
            max_plies: 500,
            repetition_draw: true,
        }
    }

    #[test]
    fn threefold_repetition_draws_the_game() {
        let rs = tiny_ruleset();
        let start = Position::initial(&rs);
        let cycle = find_capture_free_cycle(&rs, start).expect("no capture-free cycle found");

        let mut game = Game::new(rs);
        let start_key = game.position().zobrist();

        // First pass: back to the start position, second occurrence overall.
        // Not yet a repetition draw (a third occurrence is required).
        for &m in &cycle {
            game.play(m).unwrap();
        }
        assert_eq!(game.position().zobrist(), start_key);
        assert_eq!(game.repetition_count(), 1);
        assert!(
            game.outcome().is_none(),
            "a second occurrence alone must not draw the game"
        );

        // Second pass: third occurrence, the automatic draw.
        for &m in &cycle {
            game.play(m).unwrap();
        }
        assert_eq!(game.position().zobrist(), start_key);
        assert_eq!(game.repetition_count(), 2);
        let outcome = game.outcome().expect("third occurrence must end the game");
        assert_eq!(outcome.termination, Termination::Repetition);
        assert_eq!(outcome.winner, Winner::Draw);
        assert_eq!(
            outcome.score,
            (
                game.position().kazan(crate::Color::White),
                game.position().kazan(crate::Color::Black)
            )
        );
    }

    #[test]
    fn repetition_draw_false_keeps_the_pre_adr_0023_behaviour() {
        let mut rs = tiny_ruleset();
        rs.repetition_draw = false;
        let start = Position::initial(&rs);
        let cycle = find_capture_free_cycle(&rs, start).expect("no capture-free cycle found");

        let mut game = Game::new(rs);
        for _ in 0..3 {
            for &m in &cycle {
                game.play(m).unwrap();
            }
        }
        assert!(
            game.outcome().is_none(),
            "with repetition_draw = false, repetition never ends the game"
        );
    }

    #[test]
    fn history_is_the_capture_free_window() {
        let rs = tiny_ruleset();
        let start = Position::initial(&rs);
        let cycle = find_capture_free_cycle(&rs, start).expect("no capture-free cycle found");

        let mut game = Game::new(rs);
        assert!(game.history().is_empty(), "no history before the start");

        let mut expected_keys = vec![game.position().zobrist()];
        for &m in &cycle {
            game.play(m).unwrap();
            expected_keys.push(game.position().zobrist());
        }
        // history() excludes the current key itself.
        expected_keys.pop();
        assert_eq!(game.history(), expected_keys.as_slice());

        // undo must restore the capture-free window exactly.
        game.undo();
        expected_keys.pop();
        assert_eq!(game.history(), expected_keys.as_slice());
    }

    #[test]
    fn history_resets_on_a_real_capture_and_undo_restores_the_old_window() {
        let rs = Ruleset::kazakh();
        let mut game = Game::new(rs);

        // Walk forward from the initial position, always playing the first
        // legal move, until one is available that actually captures (the
        // mover's own kazan would increase) -- deterministic given a fixed
        // ruleset and starting position, so this always finds the exact
        // same real capture. At least two plies are forced first (playing
        // `legal[0]` unconditionally) so the window has something in it to
        // reset, in case a capturing move is already available at the
        // initial position itself.
        const FORCED_PLIES_FIRST: u32 = 2;
        let capture_move = loop {
            let pos = *game.position();
            let legal = pos.legal_move_list(&rs);
            let captured_by = (game.moves().len() as u32 >= FORCED_PLIES_FIRST)
                .then(|| {
                    legal.iter().find(|&&m| {
                        let mut child = pos;
                        child.make_move(&rs, m);
                        child.kazan(pos.side()) > pos.kazan(pos.side())
                    })
                })
                .flatten();
            if let Some(&m) = captured_by {
                break m;
            }
            game.play(legal[0]).unwrap();
        };
        let history_before_capture = game.history().to_vec();
        assert!(
            !history_before_capture.is_empty(),
            "some history must have accumulated before the first real capture from the \
             initial position"
        );

        game.play(capture_move).unwrap();
        assert!(
            game.history().is_empty(),
            "history must reset to empty right after a real capture"
        );

        // One more move: history grows from the post-capture position, not
        // from anything before it.
        let next = game.position().legal_move_list(&rs)[0];
        game.play(next).unwrap();
        assert_eq!(game.history().len(), 1);

        // `undo` restores the exact pre-undo window at every step.
        game.undo();
        assert!(game.history().is_empty());
        game.undo();
        assert_eq!(game.history(), history_before_capture.as_slice());
    }

    #[test]
    fn a_game_ending_by_repetition_round_trips_through_tkn() {
        // A named rule set is required here (to_tkn writes [Ruleset "..."]),
        // unlike the other ADR 0023 tests above which only need a cycle to
        // exist, not a canonical name. `bestemshi`'s own initial position
        // admits no short capture-free cycle, so this searches a handful of
        // sparse (near-endgame) starting positions instead: almost every
        // stone already sits in a kazan, and the couple of stones left on
        // the board hop around without piling up in a rival pit, the only
        // way to capture.
        let rs = Ruleset::bestemshi();
        let p = rs.pits_per_side as usize;
        let (start, cycle) = (0..p)
            .flat_map(|i| (0..p).map(move |j| (i, j)))
            .find_map(|(i, j)| {
                let mut white = [0u8; MAX_PITS_PER_SIDE];
                let mut black = [0u8; MAX_PITS_PER_SIDE];
                white[i] = 1;
                black[j] = 1;
                let mut pits = [0u8; 2 * MAX_PITS_PER_SIDE];
                pits[..p].copy_from_slice(&white[..p]);
                pits[p..2 * p].copy_from_slice(&black[..p]);
                let start = Position::from_parts(
                    &rs,
                    &pits[..2 * p],
                    [24, 24],
                    [0, 0],
                    crate::Color::White,
                    0,
                );
                find_capture_free_cycle(&rs, start).map(|cycle| (start, cycle))
            })
            .expect("no capture-free cycle found from any single-stone-per-side start");

        let mut game = Game::from_position(rs, start);
        game.set_header("Event", "Repetition test");
        game.set_header("White", "Alice");
        game.set_header("Black", "Bob");
        for _ in 0..2 {
            for &m in &cycle {
                game.play(m).unwrap();
            }
        }
        assert_eq!(game.outcome().unwrap().termination, Termination::Repetition);

        let text = game.to_tkn(&TknWriteOptions::default()).unwrap();
        assert!(text.contains("[Termination \"repetition\"]"));
        assert!(text.contains("1/2-1/2"));

        let parsed = Game::from_tkn(&text).unwrap();
        assert_eq!(parsed.moves(), game.moves());
        assert_eq!(
            parsed.outcome().unwrap().termination,
            Termination::Repetition
        );
        let text2 = parsed.to_tkn(&TknWriteOptions::default()).unwrap();
        assert_eq!(text, text2, "write . read . write must be identical");
    }

    #[test]
    fn from_tkn_tolerates_semicolon_and_brace_comments() {
        let text = concat!(
            "[Event \"e\"]\n",
            "[White \"w\"]\n",
            "[Black \"b\"]\n",
            "[Ruleset \"kazakh\"]\n",
            "[Result \"*\"]\n",
            "\n",
            "1. 76 {a fine opening} ; rest of the line is ignored\n",
            "*\n",
        );
        let game = Game::from_tkn(text).unwrap();
        assert_eq!(game.moves().len(), 1);
        assert_eq!(game.comment(0), Some("a fine opening"));
    }
}
