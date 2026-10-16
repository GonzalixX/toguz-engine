//! One game between the human player and an engine process, driven by `tk-play serve`'s
//! HTTP API.
//!
//! Only one game at a time (the task's own requirement): [`Session`] owns a
//! single optional [`Active`] game, replaced wholesale by
//! [`Session::new_game`]. All rule legality, tuzdik handling and termination
//! come from `tk_core::Game`; the engine's move always comes from
//! [`tk_protocol::ProcessAgent`] — this module only orchestrates the two,
//! exactly like `play.rs` does for the terminal version, rewritten here to
//! return values instead of printing lines.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tk_clock::TimeControl;
use tk_core::{Agent, AgentReport, Budget, Color, Game, Move, Position, Ruleset, Score};
use tk_protocol::{Info, PolicyEntry, ProcessAgent};

use crate::discovery::{self, Discovery};
use crate::engine;
use crate::error::ApiError;
use crate::session_meta;
use crate::tc::ClockState;

/// The error for "no game in progress".
fn no_game() -> ApiError {
    ApiError::new("no-game", "no game is in progress")
}

fn game_over() -> ApiError {
    ApiError::new("game-over", "the game has already ended")
}

fn not_your_turn() -> ApiError {
    ApiError::new("not-your-turn", "it is not your turn")
}

fn not_over() -> ApiError {
    ApiError::new("not-over", "the game has not ended yet")
}

fn engine_failed(message: impl Into<String>) -> ApiError {
    ApiError::new("engine-failed", message)
}

fn undo_unavailable(message: &str) -> ApiError {
    ApiError::new("undo-unavailable", message)
}

/// The strength level a rival is chosen from, from weakest to strongest
/// (the web UI's own menu order).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RivalLevel {
    /// The classical `tk-search`/`tk-eval` searcher, no extra file.
    Classic,
    /// The classical searcher with an NNUE evaluator (`NnueFile`).
    Nnue,
    /// The Gumbel AlphaZero agent (`NetFile`).
    Net,
    /// The Gumbel AlphaZero agent plus an endgame tablebase (`NetFile` +
    /// `TbPath`). The strongest level this page offers on its own; paired
    /// with a book (`NewGameRequest::book`, independent of `level`) it is the
    /// strongest rival buildable at all: champion network, endgame
    /// tablebase and opening book together.
    ///
    /// `bins/tk-engine` used to give `NetFile` exclusive priority over
    /// `TbPath` (accepted but silently ignored while a network was loaded),
    /// which made this level play identically to [`RivalLevel::Net`]; fixed
    /// in commit `25eb52b`, so this level is no longer a placeholder.
    NetTb,
}

impl RivalLevel {
    /// Parses the web form's own level names.
    ///
    /// # Errors
    ///
    /// A string error if `s` is none of `classic`/`nnue`/`net`/`net_tb`.
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "classic" => Ok(RivalLevel::Classic),
            "nnue" => Ok(RivalLevel::Nnue),
            "net" => Ok(RivalLevel::Net),
            "net_tb" => Ok(RivalLevel::NetTb),
            other => Err(format!(
                "unknown rival level {other:?}, expected \
                 classic/nnue/net/net_tb"
            )),
        }
    }

    /// The web form's own name for `self` (the inverse of
    /// [`RivalLevel::parse`]), also used as the machine-readable
    /// `rivalLevel` field of a [`StateSnapshot`]: the embedded page needs
    /// this (not just [`rival_label`]'s free-text description) to decide
    /// how to read [`EngineMoveInfo::score_stones`] honestly -- a stone
    /// margin for `classic`/`nnue`, an outcome estimate rescaled to look
    /// like one for `net`/`net_tb` (`docs/architecture.md`'s own note on
    /// `AgentReport::score` for the `az` agent).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            RivalLevel::Classic => "classic",
            RivalLevel::Nnue => "nnue",
            RivalLevel::Net => "net",
            RivalLevel::NetTb => "net_tb",
        }
    }
}

/// What the web page asked for when starting a new game.
#[derive(Debug)]
pub(crate) struct NewGameRequest {
    /// Rule set name (`tk_core::RULESET_NAMES`).
    pub ruleset: String,
    /// Which colour's moves arrive over `/api/move`. Under an ordinary game
    /// this is simply "which colour the human player plays"; under `external` it is the
    /// external rival's colour instead -- see [`ExternalMeta`]'s own doc
    /// comment for the inversion, computed once at request-parsing time
    /// (`crate::api::parse_mode_and_color`) so nothing downstream has to
    /// redo it.
    pub human_color: Color,
    /// Rival strength level.
    pub level: RivalLevel,
    /// File stem chosen for `level` (required for `Nnue`/`Net`/`NetTb`,
    /// ignored for `Classic`).
    pub file: Option<String>,
    /// File stem of an opening book to also load, independent of `level`
    /// (any level can be paired with a book; the strongest rival on offer is
    /// the champion network plus its endgame tablebase plus a book, see
    /// [`RivalLevel::NetTb`]). Measured by SPRT at **+372,2 Elo [+326,9,
    /// +429,4]** once rebuilt with the fix from `experiments/ELO.md`'s "Phase
    /// 6" section -- no longer the experimental, discouraged option it once
    /// was after an earlier, unrelated bug in the `az` agent's own score
    /// (fixed in commit `092efa4`) had made a book built against it measure
    /// −272 Elo instead.
    pub book: Option<String>,
    /// File stem of the second, long-control network (`LongNetFile`, used on
    /// moves with a time budget of 1 s or more). Only valid for the `Net` and
    /// `NetTb` levels.
    pub long_file: Option<String>,
    /// Time control.
    pub tc: TimeControl,
    /// True for the web form's third time-control choice, "sin límite": `tc`
    /// is still a [`TimeControl::MoveTime`] (the engine always needs a
    /// per-move budget, or it would never return), but the human player's own clock
    /// simply does not exist under this mode, so [`Session::play_human_move`]
    /// can never adjudicate a loss against him on time -- the bug this field
    /// exists to make impossible again (a human game lost by timeout under a
    /// forgotten 5-minute clock default, `docs/history/fase-7.md`'s task for
    /// this file). In practice this only ever changes the time-control
    /// label's own wording (`tc_label`): whenever this is `true`, `tc` is
    /// already
    /// [`TimeControl::MoveTime`] by construction
    /// ([`crate::api::parse_new_game_request`]), and
    /// [`Session::play_human_move`]'s clock check only ever fires for
    /// [`TimeControl::Clock`] in the first place, so no clock ever exists to
    /// check.
    pub no_human_clock: bool,
    /// Set when this game is an external anchor session (brief §7.5): the human player
    /// is relaying moves to and from a real game played on another platform
    /// (another engine, or a person on some platform), not
    /// playing against our own engine directly. `None` is an ordinary game.
    pub external: Option<ExternalMeta>,
}

/// What the web page asked for when resuming a previously saved game
/// (`docs/history/fase-7.md`'s task for this file): the saved game's own file
/// stem, plus everything a fresh [`NewGameRequest`] also needs -- the human player's
/// colour, the rival, the book, the time control -- since a `.tkn` file
/// records only a position and a move history, none of that.
///
/// `ruleset` is deliberately not a field here: it comes from the saved
/// game's own `[Ruleset ...]` header ([`Session::resume_game`] would not
/// even be able to replay its moves under a different one). `external` *is*
/// a field, unlike an earlier version of this type: resuming into an
/// external anchor session was out of scope when this type was first
/// written, and no longer is (`docs/history/fase-7.md`'s task for this file,
/// prompted by the human player's own real archived session being exactly this case).
#[derive(Debug)]
pub(crate) struct ResumeGameRequest {
    /// File stem of the saved `.tkn` under `data/games/tk-play/` (`discovery::saved_games_dir`)
    /// (one of [`crate::discovery::Discovery::resumable_games`]).
    pub tkn_stem: String,
    /// Which colour's moves arrive over `/api/move` going forward.
    /// Independent of the file: a `.tkn`'s `White`/`Black` headers are free
    /// text (typically real names, see the sample this task was written
    /// against), not a machine-readable claim about who plays which side
    /// from here on, so this is asked for again exactly like starting a
    /// fresh game asks for it. See [`NewGameRequest::human_color`]'s own doc
    /// comment for what this means under `external` -- the same inversion
    /// applies here, computed the same way
    /// ([`crate::api::parse_resume_game_request`]).
    pub human_color: Color,
    /// Rival strength level. See [`NewGameRequest::level`].
    pub level: RivalLevel,
    /// See [`NewGameRequest::file`].
    pub file: Option<String>,
    /// See [`NewGameRequest::book`].
    pub book: Option<String>,
    /// See [`NewGameRequest::long_file`].
    pub long_file: Option<String>,
    /// Time control for the game going forward.
    pub tc: TimeControl,
    /// See [`NewGameRequest::no_human_clock`].
    pub no_human_clock: bool,
    /// See [`NewGameRequest::external`]. Never written into the `.tkn`
    /// itself (that file is nothing but the game's own standard notation,
    /// `crate::session_meta`'s own doc comment); only used to build this
    /// session's [`Active::external`] going forward, exactly like
    /// [`Session::new_game`] uses [`NewGameRequest::external`].
    pub external: Option<ExternalMeta>,
}

/// Everything an external anchor session needs beyond an ordinary game: who
/// the human player is actually playing against out there, and which colour he plays it
/// with.
///
/// The one piece of bookkeeping this whole mode exists to get right: in
/// [`NewGameRequest`]/[`Active`]/[`StateSnapshot`], `human_color` still means
/// exactly what it always has -- the colour whose moves arrive over
/// `/api/move` -- but in an external session that is **the external rival's**
/// colour (the human player relays what he sees online into the pit-click UI), while
/// [`ExternalMeta::human_color`] is the colour the human player plays online himself,
/// automatically played by our own engine. The inversion between the two
/// used to be something the human player had to do in his own head before this mode
/// existed; now it happens once, here, at request-parsing time
/// (`api::parse_new_game_request`), not at the board every move.
#[derive(Debug, Clone)]
pub(crate) struct ExternalMeta {
    /// Free-text name of the external rival (a person, or another engine).
    pub rival: String,
    /// Free-text description of where the game is being played.
    pub platform: String,
    /// The colour the human player plays in the real, external game -- played
    /// automatically by our own engine, the opposite of `human_color`.
    pub human_color: Color,
}

/// The result the human player declares when archiving an external anchor session,
/// since an online game can end for reasons `tk_core::Game` never sees (an
/// opponent's resignation on a platform we do not talk to, a dropped
/// connection): it is always asserted explicitly, never inferred.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExternalResult {
    /// The human player won the external game.
    HumanWin,
    /// The human player lost the external game.
    HumanLoss,
    /// The external game was drawn.
    Draw,
    /// The external game was interrupted before a result (a dropped
    /// connection, a session the human player wants to pause and resume later offline).
    Unfinished,
}

impl ExternalResult {
    /// Parses the web form's own result names.
    ///
    /// # Errors
    ///
    /// A string error if `s` is none of `win`/`loss`/`draw`/`unfinished`.
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "win" => Ok(ExternalResult::HumanWin),
            "loss" => Ok(ExternalResult::HumanLoss),
            "draw" => Ok(ExternalResult::Draw),
            "unfinished" => Ok(ExternalResult::Unfinished),
            other => Err(format!(
                "unknown result {other:?}, expected win/loss/draw/unfinished"
            )),
        }
    }

    /// A short label for the archived report.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            ExternalResult::HumanWin => "you won",
            ExternalResult::HumanLoss => "you lost",
            ExternalResult::Draw => "draw",
            ExternalResult::Unfinished => "unfinished game (interrupted)",
        }
    }
}

/// Where an external anchor session's archive ended up.
#[derive(Debug, Clone)]
pub(crate) struct SavedExternalSession {
    /// The human-readable Markdown report.
    pub md_path: PathBuf,
    /// The same game, as `.tkn`, for `tk-play analyse`.
    pub tkn_path: PathBuf,
    /// The companion file recording this session's own rival/platform/
    /// colour, for a later resume to propose back (`crate::session_meta`).
    pub session_path: PathBuf,
}

/// One legal move available from the current position, for the web page to
/// render as a clickable pit (and, when a pit has both an accepting and a
/// declining tuzdik move, as two choices for the same pit).
#[derive(Debug, Clone)]
pub(crate) struct LegalMoveInfo {
    /// 1-based source pit in the mover's own row.
    pub source: u8,
    /// Whether this move declines an optional tuzdik.
    pub declines: bool,
    /// The move in the project's own two-digit notation.
    pub notation: String,
}

/// What the engine reported for a move it just made, or was asked to
/// suggest without playing (`hint`).
#[derive(Debug, Clone)]
pub(crate) struct EngineMoveInfo {
    /// Which pits gave their stones to a kazan on this move (see
    /// [`crate::gains`]). Empty for a hint, which plays nothing.
    pub gains: Vec<crate::gains::Gain>,
    /// The move, in the project's own two-digit notation.
    pub notation: String,
    /// Expected final margin, in stones, from the engine's own perspective.
    pub score_stones: f32,
    /// Nodes searched.
    pub nodes: u64,
    /// Depth reached, in plies (`0` for agents that do not report one).
    pub depth: u8,
    /// Wall-clock time actually spent.
    pub time_ms: u64,
    /// The root's own policy distribution against the network's prior, one
    /// entry per legal move ([`PolicyEntry`]: move notation, target, logit, visits, Q;
    /// Fase 7 Bloque 2): only `az` ever sets this (`ThinkingProgress::policy`'s
    /// own doc comment), carried over from the last progress line
    /// [`Session::poll_thinking`] saw before the search finished -- the
    /// engine's *final* info line is itself one more progress report, the
    /// one with the complete policy, not a separate message.
    pub policy: Vec<PolicyEntry>,
    /// Whether this actually resumed a previous search's tree instead of
    /// starting a fresh one (Fase 7 Bloque 3, [`ThinkingKind::ThinkMore`]'s
    /// own doc comment): `false` for an ordinary [`ThinkingKind::Hint`]/
    /// [`ThinkingKind::EngineMove`] (`continue` was never requested for
    /// those) and, honestly, also `false` for a [`ThinkingKind::ThinkMore`]
    /// that asked to resume but had nothing cached to resume onto.
    pub resumed: bool,
}

/// One tuzdik on the board, for rendering.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TuzdikInfo {
    /// Its owner.
    pub owner: Color,
    /// Absolute board pit it sits on (`0..2*pits_per_side`).
    pub pit: usize,
}

/// Just the board (no turn, no history, no engine bookkeeping): what the
/// embedded page's move animation needs as a midpoint between the position
/// before the human player's own move and the final position after any engine reply
/// (`Session::play_human_move`'s own doc comment). A subset of
/// [`StateSnapshot`], not a wrapper around it: the fields a mid-move
/// snapshot has no use for (legal moves, termination, clock, ...) would only
/// ever be misleading here, since they are not evaluated at this point in
/// the game.
#[derive(Debug, Clone)]
pub(crate) struct BoardSnapshot {
    /// White's row, index 0 first.
    pub white_pits: Vec<u8>,
    /// Black's row, index 0 first.
    pub black_pits: Vec<u8>,
    /// White's kazan.
    pub white_kazan: u8,
    /// Black's kazan.
    pub black_kazan: u8,
    /// Tuzdiks on the board at this point.
    pub tuzdiks: Vec<TuzdikInfo>,
}

/// Builds the board-only part of a snapshot (used by both
/// [`Session::snapshot`] and the mid-move capture in
/// [`Session::play_human_move`]).
pub(crate) fn board_snapshot(rs: &Ruleset, pos: &Position) -> BoardSnapshot {
    let p = rs.pits_per_side as usize;
    let white_pits: Vec<u8> = (0..p).map(|i| pos.row_pit(rs, Color::White, i)).collect();
    let black_pits: Vec<u8> = (0..p).map(|i| pos.row_pit(rs, Color::Black, i)).collect();
    let mut tuzdiks = Vec::new();
    for owner in [Color::White, Color::Black] {
        if let Some(pit) = pos.tuzdik_index(rs, owner) {
            tuzdiks.push(TuzdikInfo { owner, pit });
        }
    }
    BoardSnapshot {
        white_pits,
        black_pits,
        white_kazan: pos.kazan(Color::White),
        black_kazan: pos.kazan(Color::Black),
        tuzdiks,
    }
}

/// What playing one of the human player's moves produced: the board right after his own
/// sowing (`None` if no move was actually applied), which pits that sowing
/// took stones from, and the state at that same point -- *before* the
/// engine has been asked to reply (see [`Session::play_human_move`]'s own
/// doc comment for why the two are no longer one call).
pub(crate) type MoveOutcome = (
    Option<BoardSnapshot>,
    Vec<crate::gains::Gain>,
    StateSnapshot,
);

/// A full snapshot of the current game, everything the web page needs to
/// redraw the board and its side panels.
pub(crate) struct StateSnapshot {
    /// Whether a game is in progress at all.
    pub has_game: bool,
    /// Rule set name.
    pub ruleset: String,
    /// Pits per row.
    pub pits_per_side: u8,
    /// White's row, index 0 first.
    pub white_pits: Vec<u8>,
    /// Black's row, index 0 first.
    pub black_pits: Vec<u8>,
    /// White's kazan.
    pub white_kazan: u8,
    /// Black's kazan.
    pub black_kazan: u8,
    /// Tuzdiks currently on the board.
    pub tuzdiks: Vec<TuzdikInfo>,
    /// Side to move.
    pub side: Color,
    /// Plies played so far.
    pub ply: u16,
    /// Which colour the human player plays.
    pub human_color: Color,
    /// The name the engine reported at the handshake.
    pub engine_name: String,
    /// A short label describing the rival, for display.
    pub rival_label: String,
    /// The rival's strength level, machine-readable
    /// ([`RivalLevel::as_str`]): `""` when `has_game` is `false`.
    pub rival_level: String,
    /// File stem of the NNUE/network file the rival loaded, if its level
    /// uses one.
    pub rival_file: Option<String>,
    /// File stem of the opening book paired with the rival, if any.
    pub rival_book: Option<String>,
    /// Whether the rival also probes an endgame tablebase
    /// ([`RivalLevel::NetTb`]).
    pub rival_has_tablebase: bool,
    /// A short, human-readable description of the time control in force
    /// (e.g. `"500 ms per move"`, `"clock of 300 s + 3 s increment"`).
    pub tc_label: String,
    /// Every stone in play for this rule set (`Ruleset::total_stones`):
    /// what the embedded page needs to read [`EngineMoveInfo::score_stones`]
    /// honestly for [`RivalLevel::Net`]/[`RivalLevel::NetTb`], whose score is
    /// an outcome estimate rescaled to look like a stone margin, not one
    /// (see [`RivalLevel::as_str`]'s own doc comment).
    pub total_stones: u16,
    /// Legal moves for the side to move, non-empty only when it is the human player's
    /// turn (the page only needs to know its own clickable pits; the
    /// engine's own move is chosen by `tk-play serve` itself, not offered
    /// for the page to pick from).
    pub legal_moves: Vec<LegalMoveInfo>,
    /// Whether the game has ended.
    pub terminal: bool,
    /// Human-readable reason the game ended, if it has (`"threshold"`,
    /// `"board-empty"`, `"atsyrau"`, `"max-plies"`, `"resign"`, `"timeout"`).
    pub termination: Option<String>,
    /// The winner, if the game has ended (`"white"`, `"black"`, `"draw"`).
    pub winner: Option<String>,
    /// Final or current score, `(white, black)`.
    pub score: (u8, u8),
    /// The move history, in notation, one entry per ply already played.
    pub history: Vec<String>,
    /// The last move the engine made (not set for a hint, see
    /// [`Session::hint`]).
    pub last_engine_move: Option<EngineMoveInfo>,
    /// Remaining clock, `(white_ms, black_ms)`, only under
    /// [`TimeControl::Clock`].
    pub clock_ms: Option<(u64, u64)>,
    /// Set when this is an external anchor session (see [`ExternalMeta`]);
    /// `None` for an ordinary game.
    pub external: Option<ExternalMeta>,
    /// Whether a background search ([`Session::start_thinking`]) is running
    /// right now (Fase 7 Bloque 1). The page polls
    /// `POST /api/thinking/poll` while this is `true`; it never carries the
    /// live progress itself (that answer is per-poll, not part of a
    /// snapshot that many other routes also return).
    pub thinking: bool,
    /// What the running search is for, when `thinking`: `"engineMove"` (the
    /// engine's own turn: the page must follow it with
    /// `POST /api/thinking/poll`), `"hint"` or `"thinkMore"`. `None` when no
    /// search is running.
    pub thinking_kind: Option<&'static str>,
}

/// Lower-case English name of `c`, for JSON responses.
#[must_use]
pub(crate) fn color_str(c: Color) -> &'static str {
    match c {
        Color::White => "white",
        Color::Black => "black",
    }
}

fn termination_str(t: tk_core::Termination) -> &'static str {
    match t {
        tk_core::Termination::Threshold => "threshold",
        tk_core::Termination::BoardEmpty => "board-empty",
        tk_core::Termination::Atsyrau => "atsyrau",
        tk_core::Termination::MaxPlies => "max-plies",
        tk_core::Termination::Repetition => "repetition",
    }
}

/// Lower-case English name of `w`, for JSON responses.
#[must_use]
pub(crate) fn winner_str(w: tk_core::Winner) -> &'static str {
    match w {
        tk_core::Winner::White => "white",
        tk_core::Winner::Black => "black",
        tk_core::Winner::Draw => "draw",
    }
}

/// Every move played so far, in the project's own notation, replayed from
/// the game's start.
fn history_notations(rs: &Ruleset, game: &Game) -> Vec<String> {
    let mut pos = *game.start();
    let mut out = Vec::with_capacity(game.moves().len());
    for &m in game.moves() {
        out.push(pos.move_to_notation(rs, m));
        pos.make_move(rs, m);
    }
    out
}

/// The rival a request asks for, as [`build_options`] and [`rival_label`] read it.
#[derive(Debug, Clone, Copy)]
struct RivalChoice<'a> {
    level: RivalLevel,
    file: Option<&'a str>,
    long_file: Option<&'a str>,
    book: Option<&'a str>,
}

/// Builds the `setoption`-style parameters `bins/tk-engine` expects for
/// `req`, validating that every referenced file actually exists in
/// `discovery` first (defensive: the page should only ever submit an option
/// it was itself offered, but the server never trusts that).
fn build_options(
    root: &Path,
    ruleset: &str,
    files: &discovery::RulesetFiles,
    rival: &RivalChoice<'_>,
    catalog: &Discovery,
) -> Result<Vec<(String, String)>, String> {
    let RivalChoice {
        level,
        file,
        long_file,
        book,
    } = *rival;
    if long_file.is_some() && !matches!(level, RivalLevel::Net | RivalLevel::NetTb) {
        return Err(
            "a long-control network needs the network or network + tablebases level".to_string(),
        );
    }
    let mut opts = Vec::new();

    let require_one_of = |file: Option<&str>, available: &[String], what: &str| {
        let stem = file.ok_or_else(|| format!("a file is needed for the {what} level"))?;
        if !available.iter().any(|s| s == stem) {
            return Err(format!("{what} {stem:?} is not among the detected files"));
        }
        Ok(stem.to_string())
    };

    match level {
        RivalLevel::Classic => {}
        RivalLevel::Nnue => {
            let stem = require_one_of(file, &files.nnue, "NNUE")?;
            opts.push((
                "NnueFile".to_string(),
                discovery::nnue_path(root, ruleset, &stem)
                    .to_string_lossy()
                    .into_owned(),
            ));
        }
        RivalLevel::Net => {
            let stem = require_one_of(file, &files.nets, "network")?;
            opts.push((
                "NetFile".to_string(),
                discovery::net_path(root, ruleset, &stem)
                    .to_string_lossy()
                    .into_owned(),
            ));
        }
        RivalLevel::NetTb => {
            let stem = require_one_of(file, &files.nets, "network")?;
            if !files.has_tablebase {
                return Err("no endgame tablebase detected for this ruleset".to_string());
            }
            opts.push((
                "NetFile".to_string(),
                discovery::net_path(root, ruleset, &stem)
                    .to_string_lossy()
                    .into_owned(),
            ));
            opts.push((
                "TbPath".to_string(),
                discovery::tablebase_dir(root, ruleset)
                    .to_string_lossy()
                    .into_owned(),
            ));
        }
    }

    if let Some(stem) = long_file {
        let stem = require_one_of(Some(stem), &files.nets, "long-control network")?;
        opts.push((
            "LongNetFile".to_string(),
            discovery::net_path(root, ruleset, &stem)
                .to_string_lossy()
                .into_owned(),
        ));
    }

    if let Some(stem) = book {
        if !catalog.books.iter().any(|b| b == stem) {
            return Err(format!("book {stem:?} is not among the detected books"));
        }
        opts.push((
            "BookFile".to_string(),
            discovery::book_path(root, stem)
                .to_string_lossy()
                .into_owned(),
        ));
    }

    Ok(opts)
}

fn rival_label(rival: &RivalChoice<'_>) -> String {
    let RivalChoice {
        level,
        file,
        long_file,
        book,
    } = *rival;
    let base = match (level, file) {
        (RivalLevel::Classic, _) => "classic".to_string(),
        (RivalLevel::Nnue, Some(f)) => format!("NNUE ({f})"),
        (RivalLevel::Net, Some(f)) => format!("network ({f})"),
        (RivalLevel::NetTb, Some(f)) => format!("network + tablebases ({f})"),
        _ => "?".to_string(),
    };
    let base = match long_file {
        Some(l) => format!("{base} + long-control network ({l})"),
        None => base,
    };
    match book {
        Some(b) => format!("{base} + book ({b})"),
        None => base,
    }
}

/// Which kind of background search is running against
/// [`Active::engine`], and what finishing one means for the session
/// (Fase 7 Bloque 1, extended in Bloque 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ThinkingKind {
    /// The engine's own turn: `Session::poll_thinking` plays the move once
    /// it finishes.
    EngineMove,
    /// The human player asked "what would you play here" without playing it:
    /// `Session::poll_thinking` only reports, the game is untouched.
    Hint,
    /// "Think more" (Fase 7 Bloque 3): the same as [`ThinkingKind::Hint`] --
    /// the game is untouched -- but with a larger budget
    /// (`Session::think_more_budget`) and `continue_thinking: true` on the
    /// `go` this sends, asking the engine to resume the previous search's
    /// tree instead of starting a fresh one. A *request*, not a promise:
    /// the engine only actually resumes when it has something cached for
    /// this exact position (`tk_agents::az::AzAgent::can_continue`'s own doc
    /// comment) and always says which one happened honestly
    /// (`EngineMoveInfo::resumed`) -- never claims a continuation that did
    /// not happen. Only ever meaningful against `az`/`NetFile`: the
    /// classical search path never builds anything resumable, so this
    /// always falls back to an ordinary, if larger, fresh search there.
    ThinkMore,
}

/// What the page can show live while a search is in flight, translated from
/// whatever [`tk_protocol::Info`] lines the engine emits. Independent of
/// which search path produced it: the classical iterative deepening reports
/// one per completed depth; `az`'s `NetFile` path (Fase 6, given a progress
/// hook of its own in Fase 7 Bloque 1+2) reports once per completed anytime
/// round, without ever setting `depth` -- there is no uniform tree depth for
/// that agent to report, the same reason `depth` is always `0` in its
/// finished [`EngineMoveInfo`] too.
#[derive(Debug, Clone, Default)]
pub(crate) struct ThinkingProgress {
    /// Depth reached, in plies (classical path only; `az` never sets this).
    pub depth: Option<u8>,
    /// Nodes/simulations searched so far.
    pub nodes: Option<u64>,
    /// The engine's own score, in stones, from its perspective. Not set on
    /// `az`'s own progress lines (`bins/tk-engine`'s own
    /// `gumbel_progress_to_info` doc comment explains why: rescaling
    /// `root_value` into stones is `AzAgent::choose_with_insight`'s own
    /// arithmetic, not duplicated here).
    pub score_stones: Option<f32>,
    /// Principal variation reported so far, in notation (`az`'s own progress
    /// lines report only the currently preferred move, length 1, same
    /// convention as its finished report).
    pub pv: Vec<String>,
    /// The root's own policy distribution against the network's prior, one
    /// entry per legal move (Fase 7 Bloque 2): `(move notation, policy
    /// target, prior logit, visits, Q)`. Only ever set on `az`'s own *final* info line
    /// (`tk_agents::az::AzAgent::choose_with_insight`'s own `GumbelInsight`
    /// is only available once the search is done); empty on every progress
    /// line before that and on the classical search path entirely.
    pub policy: Vec<PolicyEntry>,
    /// [`Info::resumed`], unchanged (Fase 7 Bloque 3): whether this line's
    /// own round is genuinely a continuation of a previous search.
    pub resumed: bool,
}

impl ThinkingProgress {
    fn from_info(info: &Info) -> Self {
        ThinkingProgress {
            depth: info.depth,
            nodes: info.nodes,
            score_stones: info.score.map(|raw| Score(raw).stones()),
            pv: info.pv.clone(),
            policy: info.policy.clone(),
            resumed: info.resumed,
        }
    }
}

/// What a finished background search resolves to: the [`ProcessAgent`] handed
/// back so the session can reclaim it, or word that it crashed (same
/// contract [`Session`]'s old synchronous `run_engine_move`/`hint` methods
/// had: any protocol failure ends the game, `crates/tk-protocol/src/client.rs`'s
/// own doc comment explains why every such failure is a panic here).
enum ThinkingOutcome {
    /// The engine, its report, and how long the call actually took
    /// (measured around the call itself, not around however long a later
    /// poll took to notice it was done).
    Done(Box<ProcessAgent>, AgentReport, Duration),
    /// The worker thread's call into the engine panicked; the [`ProcessAgent`]
    /// is gone (dropped at the panic boundary, which still runs its own
    /// `Drop` -- sends `quit` -- same as before).
    Crashed,
}

/// Shared between [`Session`]'s request-handling thread and the worker
/// thread a [`ThinkingJob`] owns: the only state either one touches without
/// going through [`Active::engine`] directly, and the only concurrency this
/// module has (`apps/tk-play/src/serve.rs`'s own doc comment on why request
/// handling itself stays single-threaded, Fase 7 Bloque 1).
#[derive(Default)]
struct ThinkingSlot {
    progress: ThinkingProgress,
    /// `Some` once the worker is done. `Session::poll_thinking` takes it,
    /// never just reads it, so it is only ever observed once.
    finished: Option<ThinkingOutcome>,
}

/// Locks `slot`, recovering from poisoning instead of panicking a second
/// time on top of whatever already panicked while holding it (the worker
/// thread's own `catch_unwind` already turns that into
/// [`ThinkingOutcome::Crashed`] before it could ever poison this lock in
/// practice, but recovering here costs nothing and avoids a second, less
/// informative panic if that assumption is ever wrong).
fn lock_slot(slot: &Mutex<ThinkingSlot>) -> MutexGuard<'_, ThinkingSlot> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One background search in flight against `Active::engine`, and the shared
/// state its worker thread reports through.
struct ThinkingJob {
    kind: ThinkingKind,
    /// The position this search was asked about, captured at
    /// `Session::start_thinking` time: by the time it finishes, `active.game`
    /// may already have moved on for a [`ThinkingKind::Hint`] (the human player played
    /// while it was thinking), which is exactly why [`ThinkingKind::Hint`]
    /// never touches `active.game` at all.
    pos: Position,
    /// Set by [`Session::cancel_thinking`]: the caller no longer wants this
    /// job's result. Independent of `cancel` below -- see that field's own
    /// doc comment for why the two are not the same promise.
    abandoned: bool,
    /// Best-effort request to the engine process itself, via TKP's own
    /// `stop`. See [`ProcessAgent::choose_watched`]'s doc comment for
    /// exactly what this can and cannot guarantee. `bins/tk-engine` honours it on
    /// every search path: the `NetFile`/`az` path forwards it to the searcher
    /// (`search_gumbel_watched` watches the flag while it searches) and the
    /// classical path honours it too, so the search returns early.
    cancel: Arc<AtomicBool>,
    slot: Arc<Mutex<ThinkingSlot>>,
}

/// Replacing or dropping a game while a search is running must not leave the
/// engine process computing for nobody: every path that discards a job (a new
/// game, a resume, a finished search being reclaimed) goes through this drop,
/// which asks the search to stop. The flag belongs to this job alone, so
/// raising it after the search already ended is harmless.
impl Drop for ThinkingJob {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// `Active::engine`'s own state machine: idle and available, or lent to a
/// worker thread for the duration of one [`ThinkingJob`].
enum EngineHandle {
    Idle(ProcessAgent),
    Busy(ThinkingJob),
    /// Transient: only observed between taking the engine out of `Idle` to
    /// hand it to a new worker and immediately replacing it with `Busy`,
    /// never left set once a [`Session`] method returns.
    Taken,
}

impl EngineHandle {
    /// Whether a [`ThinkingJob`] currently owns the engine.
    fn is_busy(&self) -> bool {
        matches!(self, EngineHandle::Busy(_))
    }

    /// The page-facing name of the running search's kind
    /// ([`StateSnapshot::thinking_kind`]).
    fn kind_str(&self) -> Option<&'static str> {
        match self {
            EngineHandle::Busy(job) => Some(match job.kind {
                ThinkingKind::EngineMove => "engineMove",
                ThinkingKind::Hint => "hint",
                ThinkingKind::ThinkMore => "thinkMore",
            }),
            _ => None,
        }
    }
}

/// Runs one [`ThinkingJob`]'s search to completion on its own thread, moving
/// `engine` in for the duration and reporting through `slot`/`cancel` -- the
/// two the job keeps a handle to so `Session::poll_thinking`/`cancel_thinking`
/// can watch and interrupt it without touching `engine` itself while it is
/// lent out.
fn spawn_thinking_worker(
    mut engine: ProcessAgent,
    pos: Position,
    history: Vec<u64>,
    budget: Budget,
    continue_thinking: bool,
    cancel: Arc<AtomicBool>,
    slot: Arc<Mutex<ThinkingSlot>>,
) {
    std::thread::spawn(move || {
        let start = Instant::now();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            engine.choose_watched(
                &pos,
                &history,
                budget,
                continue_thinking,
                &cancel,
                &mut |info: &Info| {
                    lock_slot(&slot).progress = ThinkingProgress::from_info(info);
                },
            )
        }));
        let mut guard = lock_slot(&slot);
        guard.finished = Some(match outcome {
            Ok(report) => ThinkingOutcome::Done(Box::new(engine), report, start.elapsed()),
            Err(_) => ThinkingOutcome::Crashed,
        });
    });
}

/// What [`Session::poll_thinking`] answers.
pub(crate) enum ThinkingStatus {
    /// No background search running.
    Idle,
    /// Still working; the best progress reported so far, if any.
    Busy(ThinkingProgress),
    /// Just finished, and already applied/resolved.
    Done(ThinkingDone),
}

/// The payload of a [`ThinkingStatus::Done`].
pub(crate) enum ThinkingDone {
    /// A [`ThinkingKind::Hint`]'s own report; the game is untouched.
    Hint(EngineMoveInfo),
    /// A [`ThinkingKind::EngineMove`]'s move, already played: the full
    /// snapshot right after it. Boxed: `StateSnapshot` is large enough on
    /// its own (many `Vec`/`String`/`Option` fields) that clippy's own
    /// `large_enum_variant` flags leaving it inline, which would otherwise
    /// size every [`ThinkingStatus`]/[`ThinkingDone`] value -- including the
    /// common, cheap `Idle`/`Busy` cases -- to fit the biggest variant.
    EngineMove(Box<StateSnapshot>),
}

/// One game in progress.
struct Active {
    rs: Ruleset,
    game: Game,
    human_color: Color,
    tc: TimeControl,
    /// See [`NewGameRequest::no_human_clock`]. Always paired with `clock ==
    /// None` (checked by a `debug_assert!` wherever `Active` is built): the
    /// two are set from the very same `tc`/`no_human_clock` pair, and
    /// [`TimeControl::MoveTime`] never builds a [`ClockState`] in the first
    /// place.
    no_human_clock: bool,
    clock: Option<ClockState>,
    engine: EngineHandle,
    /// The engine's own name, cached once at spawn time: see
    /// [`EngineHandle::is_busy`]'s own doc comment for why nothing reads it
    /// off `engine` itself.
    engine_name: String,
    rival_label: String,
    /// Kept alongside `rival_label` for [`StateSnapshot`]'s own
    /// machine-readable rival fields (`rival_label` is free text, built once
    /// at `new_game` time and never parsed back).
    level: RivalLevel,
    file: Option<String>,
    book: Option<String>,
    last_engine_move: Option<EngineMoveInfo>,
    /// When control last passed to the human player, for a [`TimeControl::Clock`]
    /// game: how long they take to answer is charged against their clock
    /// exactly like the engine's own thinking time is.
    human_turn_started: Instant,
    /// Set when this is an external anchor session.
    external: Option<ExternalMeta>,
}

/// Drives one game at a time between the human player (through the HTTP API) and a TKP
/// engine process.
pub(crate) struct Session {
    root: PathBuf,
    engine_cmd: String,
    engine_timeout_ms: Option<u64>,
    discovery: Discovery,
    active: Option<Active>,
}

impl Session {
    /// Scans `root` for opponent files and creates an empty session (no
    /// game in progress yet).
    #[must_use]
    pub fn new(root: PathBuf, engine_cmd: String, engine_timeout_ms: Option<u64>) -> Self {
        let discovery = discovery::discover(&root);
        Session {
            root,
            engine_cmd,
            engine_timeout_ms,
            discovery,
            active: None,
        }
    }

    /// The opponents discovered at startup.
    #[must_use]
    pub fn discovery(&self) -> &Discovery {
        &self.discovery
    }

    /// Where an opening book lives, given its file stem, refusing any stem
    /// that was not discovered at startup.
    ///
    /// The page only ever asks for a book it was itself offered, but the
    /// stem arrives over HTTP and turns into a path, so this is the one
    /// place that has to say no -- and it says no by allow-list, not by
    /// inspecting the string for anything clever.
    ///
    /// # Errors
    ///
    /// A string error if `stem` is not one of the discovered books.
    pub fn book_path(&self, stem: &str) -> Result<std::path::PathBuf, String> {
        if !self.discovery.books.iter().any(|b| b == stem) {
            return Err(format!("book {stem:?} is not among the detected books"));
        }
        Ok(discovery::book_path(&self.root, stem))
    }

    /// Starts a new game, replacing any game in progress (its engine
    /// process, if any, is dropped, which sends it `quit`).
    ///
    /// # Errors
    ///
    /// A string error if `req.ruleset` is unknown, if `req.file`/`req.book`
    /// does not name a discovered file, or if the engine process fails to
    /// spawn or handshake.
    pub fn new_game(&mut self, req: NewGameRequest) -> Result<StateSnapshot, ApiError> {
        let rs = Ruleset::by_name(&req.ruleset)
            .ok_or_else(|| format!("unknown ruleset: {}", req.ruleset))?;
        let files = self
            .discovery
            .for_ruleset(&req.ruleset)
            .cloned()
            .unwrap_or_default();
        let options = build_options(
            &self.root,
            &req.ruleset,
            &files,
            &RivalChoice {
                level: req.level,
                file: req.file.as_deref(),
                long_file: req.long_file.as_deref(),
                book: req.book.as_deref(),
            },
            &self.discovery,
        )?;
        let opts_strings: Vec<String> = options.iter().map(|(k, v)| format!("{k}={v}")).collect();

        // Drop any previous game's engine process first (its `Drop` sends
        // `quit`) before spawning the new one.
        self.active = None;

        let mut agent =
            engine::spawn_explicit(&self.engine_cmd, &[], &opts_strings, self.engine_timeout_ms)
                .map_err(|e| ApiError::new("engine-failed", e))?;
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| agent.new_game(&rs)))
            .map_err(|_| engine_failed("the engine did not answer when the game started"))?;
        let engine_name = agent.name().to_string();

        let mut game = Game::new(rs);
        let human_name = discovery::HUMAN_NAME.to_string();
        // In an external session `human_color` is the *rival's* colour (see
        // `ExternalMeta`'s own doc comment), so the TKN headers name the human player by
        // his real, declared colour (`human_color`), not by `human_color`.
        let (white_name, black_name) = match req.external.as_ref() {
            Some(ext) => match ext.human_color {
                Color::White => (human_name, ext.rival.clone()),
                Color::Black => (ext.rival.clone(), human_name),
            },
            None => match req.human_color {
                Color::White => (human_name, engine_name.clone()),
                Color::Black => (engine_name.clone(), human_name),
            },
        };
        game.set_header("Event", "tk-play serve");
        game.set_header("White", white_name);
        game.set_header("Black", black_name);

        let clock = match req.tc {
            TimeControl::Clock { base, inc, .. } => Some(ClockState::new(base, inc)),
            _ => None,
        };
        debug_assert!(
            !(req.no_human_clock && clock.is_some()),
            "'no limit' (no_human_clock) must never coexist with a real clock"
        );

        self.active = Some(Active {
            rs,
            game,
            human_color: req.human_color,
            tc: req.tc,
            no_human_clock: req.no_human_clock,
            clock,
            engine: EngineHandle::Idle(agent),
            engine_name,
            rival_label: rival_label(&RivalChoice {
                level: req.level,
                file: req.file.as_deref(),
                long_file: req.long_file.as_deref(),
                book: req.book.as_deref(),
            }),
            level: req.level,
            file: req.file.clone(),
            book: req.book.clone(),
            last_engine_move: None,
            human_turn_started: Instant::now(),
            external: req.external,
        });

        // The initial position always has White to move (`Position::initial`),
        // so the engine opens exactly when the human player plays Black. Starts the
        // search and returns without waiting on it (Fase 7 Bloque 1): the
        // snapshot below reports `thinking: true`, and the caller polls
        // `Session::poll_thinking` the same way it would after any other
        // engine turn.
        if req.human_color == Color::Black {
            self.start_thinking(ThinkingKind::EngineMove)?;
        }
        Ok(self.snapshot())
    }

    /// Resumes a previously saved game from `data/games/tk-play/` (`discovery::saved_games_dir`)
    /// (`req.tkn_stem`, one of [`crate::discovery::Discovery::resumable_games`]):
    /// replays it internally with [`Game::from_tkn`] (the same reader
    /// [`Session::save_tkn`]'s output round-trips through) to reach the
    /// position it left off at, then continues play with a freshly spawned
    /// engine and rival exactly as [`Session::new_game`] would build one for
    /// a fresh game -- only the position and move history are inherited from
    /// the file; the rival, the book and the time control are asked for
    /// again in `req`, exactly like starting a new game.
    ///
    /// The ruleset comes from the saved file's own `[Ruleset ...]` header,
    /// never from `req`: the file's moves were played under that rule set,
    /// and there is no `req.ruleset` field to disagree with it in the first
    /// place ([`ResumeGameRequest`]'s own doc comment).
    ///
    /// Any adjudication the file records (a resignation, a timeout, ...) is
    /// deliberately discarded before play resumes: it is typically this same
    /// interface's own earlier bookkeeping for a session that is being
    /// reopened precisely because that bookkeeping should not have ended it,
    /// and either way nothing about *why* a game was set aside should keep
    /// it from continuing. Only a real termination by the rule engine itself
    /// (threshold, atsyrau, an empty board, `max_plies`) blocks a resume.
    ///
    /// Resuming into an external anchor session (`req.external`) is
    /// supported like [`Session::new_game`] supports starting one
    /// (`docs/history/fase-7.md`'s task for this file): `req.external` becomes
    /// this session's own [`Active::external`] going forward, exactly like a
    /// fresh game. Nothing about it is read from or written to the `.tkn`
    /// itself here -- see `crate::session_meta`'s own doc comment for why,
    /// and [`Session::save_external`] for where the companion file that
    /// *does* record it gets (re)written.
    ///
    /// # Errors
    ///
    /// A string error if `req.tkn_stem` is not one of the discovered,
    /// parseable games, if the file cannot be read after all, if the saved
    /// position is already terminal by the rule engine itself (as opposed to
    /// merely adjudicated), if `req.file`/`req.book` does not name a
    /// discovered file, or if the engine process fails to spawn or
    /// handshake.
    pub fn resume_game(&mut self, req: ResumeGameRequest) -> Result<StateSnapshot, ApiError> {
        if !self
            .discovery
            .resumable_games
            .iter()
            .any(|g| g.stem == req.tkn_stem)
        {
            return Err(ApiError::from(format!(
                "the game {:?} is not among the detected saved games",
                req.tkn_stem
            )));
        }
        let path = discovery::saved_game_path(&self.root, &req.tkn_stem);
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let mut saved = Game::from_tkn(&text).map_err(|e| e.to_string())?;
        if saved.outcome().is_some() {
            return Err(ApiError::new(
                "game-over",
                "that game already ended by the rules of the game; it cannot be resumed",
            ));
        }
        saved.clear_adjudication();

        let rs = *saved.ruleset();
        let ruleset = ruleset_name(&rs);
        let files = self
            .discovery
            .for_ruleset(&ruleset)
            .cloned()
            .unwrap_or_default();
        let options = build_options(
            &self.root,
            &ruleset,
            &files,
            &RivalChoice {
                level: req.level,
                file: req.file.as_deref(),
                long_file: req.long_file.as_deref(),
                book: req.book.as_deref(),
            },
            &self.discovery,
        )?;
        let opts_strings: Vec<String> = options.iter().map(|(k, v)| format!("{k}={v}")).collect();

        self.active = None;

        let mut agent =
            engine::spawn_explicit(&self.engine_cmd, &[], &opts_strings, self.engine_timeout_ms)
                .map_err(|e| ApiError::new("engine-failed", e))?;
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| agent.new_game(&rs)))
            .map_err(|_| engine_failed("the engine did not answer when the game started"))?;
        let engine_name = agent.name().to_string();

        let clock = match req.tc {
            TimeControl::Clock { base, inc, .. } => Some(ClockState::new(base, inc)),
            _ => None,
        };
        debug_assert!(
            !(req.no_human_clock && clock.is_some()),
            "'no limit' (no_human_clock) must never coexist with a real clock"
        );

        let side_to_move = saved.position().side();
        self.active = Some(Active {
            rs,
            game: saved,
            human_color: req.human_color,
            tc: req.tc,
            no_human_clock: req.no_human_clock,
            clock,
            engine: EngineHandle::Idle(agent),
            engine_name,
            rival_label: rival_label(&RivalChoice {
                level: req.level,
                file: req.file.as_deref(),
                long_file: req.long_file.as_deref(),
                book: req.book.as_deref(),
            }),
            level: req.level,
            file: req.file.clone(),
            book: req.book.clone(),
            last_engine_move: None,
            human_turn_started: Instant::now(),
            external: req.external,
        });

        if side_to_move != req.human_color {
            self.start_thinking(ThinkingKind::EngineMove)?;
        }
        Ok(self.snapshot())
    }

    /// Re-reads the saved-games folder: the list the setup screen offers to
    /// resume is built once at startup, and a game saved during this run
    /// must show up in it (and be accepted by [`Session::resume_game`]).
    fn refresh_saved_games(&mut self) {
        self.discovery.resumable_games =
            discovery::list_resumable_games(&discovery::saved_games_dir(&self.root));
    }

    fn active_mut(&mut self) -> Result<&mut Active, ApiError> {
        self.active.as_mut().ok_or_else(no_game)
    }

    fn active(&self) -> Result<&Active, ApiError> {
        self.active.as_ref().ok_or_else(no_game)
    }

    /// The budget for the engine's next call, whether it is about to play a
    /// real move or is only being consulted for a [`Session::hint`]: the two
    /// use the same time control, just one plays the result and the other
    /// does not.
    fn budget_for(active: &Active, mover: Color) -> Budget {
        match (active.tc, active.clock.as_ref()) {
            (TimeControl::MoveTime { per_move, .. }, _) => Budget::time(per_move),
            (TimeControl::Clock { .. }, Some(c)) => c.budget(mover),
            (TimeControl::Clock { .. }, None) => {
                unreachable!("a Clock time control always carries a ClockState")
            }
            (TimeControl::Nodes(n), _) => Budget::nodes(n),
            (TimeControl::Depth(d), _) => Budget::depth(d),
        }
    }

    /// How much bigger [`ThinkingKind::ThinkMore`]'s own budget is than an
    /// ordinary move's -- the whole point of the button is to spend past
    /// what real play affords.
    const THINK_MORE_MULTIPLIER: u32 = 4;

    /// The fixed reference [`Session::think_more_budget`] scales instead of
    /// the live clock, under [`TimeControl::Clock`] (see that method's own
    /// doc comment for why it does not touch the clock at all).
    const THINK_MORE_CLOCK_REFERENCE: Duration = Duration::from_secs(2);

    /// The budget [`ThinkingKind::ThinkMore`] spends: `Session::budget_for`'s
    /// own figure, scaled up by [`Session::THINK_MORE_MULTIPLIER`] --
    /// deliberately decoupled from a live [`TimeControl::Clock`]'s own
    /// remaining time (an analysis click must never cost the human player's or the
    /// engine's own clock anything, so this reads `active.tc` directly
    /// rather than going through `budget_for`, which would ask
    /// `ClockState` for a real, clock-backed figure). `Budget::depth` is
    /// left unscaled: `az` -- the only agent [`ThinkingKind::ThinkMore`]
    /// is ever meaningful against, `ThinkingKind::ThinkMore`'s own doc
    /// comment -- ignores `budget.depth` entirely, so there is nothing
    /// real to multiply there.
    fn think_more_budget(active: &Active) -> Budget {
        match active.tc {
            TimeControl::MoveTime { per_move, .. } => {
                Budget::time(per_move * Self::THINK_MORE_MULTIPLIER)
            }
            TimeControl::Clock { .. } => {
                Budget::time(Self::THINK_MORE_CLOCK_REFERENCE * Self::THINK_MORE_MULTIPLIER)
            }
            TimeControl::Nodes(n) => Budget::nodes(n * u64::from(Self::THINK_MORE_MULTIPLIER)),
            TimeControl::Depth(d) => Budget::depth(d),
        }
    }

    /// Starts a background search of `kind` against the position the active
    /// game is at right now, and returns immediately (Fase 7 Bloque 1): the
    /// actual `go` runs on a worker thread ([`spawn_thinking_worker`]),
    /// never inside this call or any other request-handling call --
    /// `apps/tk-play/src/serve.rs`'s own doc comment explains why that
    /// matters. [`Session::poll_thinking`] is how a caller later learns what
    /// happened and, for [`ThinkingKind::EngineMove`], is also where the
    /// move actually gets played.
    ///
    /// # Errors
    ///
    /// A string error if there is no game in progress, the game is already
    /// over, it is not the right side's turn for `kind` (the engine's own
    /// for [`ThinkingKind::EngineMove`], the human player's for [`ThinkingKind::Hint`]),
    /// or a search is already running.
    fn start_thinking(&mut self, kind: ThinkingKind) -> Result<(), ApiError> {
        let active = self.active_mut()?;
        // `Game::winner` already covers `Game::outcome` (a real termination,
        // including a repetition draw, ADR 0023) and `Game::adjudication`, so
        // it alone is the right end-of-game check here; `Position::is_terminal`
        // on its own would miss a repetition (ADR 0003: it knows no history).
        if active.game.winner().is_some() {
            return Err(game_over());
        }
        let pos = *active.game.position();
        let history = active.game.history().to_vec();
        match kind {
            ThinkingKind::EngineMove if pos.side() == active.human_color => {
                return Err(ApiError::new(
                    "not-engine-turn",
                    "it is not the engine's turn yet",
                ));
            }
            ThinkingKind::Hint | ThinkingKind::ThinkMore if pos.side() != active.human_color => {
                return Err(not_your_turn());
            }
            ThinkingKind::EngineMove | ThinkingKind::Hint | ThinkingKind::ThinkMore => {}
        }

        let engine = match std::mem::replace(&mut active.engine, EngineHandle::Taken) {
            EngineHandle::Idle(engine) => engine,
            busy @ EngineHandle::Busy(_) => {
                active.engine = busy;
                return Err(ApiError::new(
                    "engine-busy",
                    "the engine is still busy with a previous request",
                ));
            }
            EngineHandle::Taken => {
                unreachable!("EngineHandle::Taken is never observed between calls")
            }
        };
        let budget = match kind {
            ThinkingKind::ThinkMore => Self::think_more_budget(active),
            ThinkingKind::EngineMove | ThinkingKind::Hint => Self::budget_for(active, pos.side()),
        };
        // Only `ThinkMore` ever asks the engine to resume (`ThinkingKind::ThinkMore`'s
        // own doc comment): an ordinary move or hint always searches fresh,
        // exactly as before Fase 7 Bloque 3 existed.
        let continue_thinking = kind == ThinkingKind::ThinkMore;
        let cancel = Arc::new(AtomicBool::new(false));
        let slot = Arc::new(Mutex::new(ThinkingSlot::default()));
        spawn_thinking_worker(
            engine,
            pos,
            history,
            budget,
            continue_thinking,
            Arc::clone(&cancel),
            Arc::clone(&slot),
        );
        active.engine = EngineHandle::Busy(ThinkingJob {
            kind,
            pos,
            abandoned: false,
            cancel,
            slot,
        });
        Ok(())
    }

    /// The status of whatever background search [`Session::start_thinking`]
    /// last started, if any -- and, when one has just finished, this is also
    /// where it gets applied ([`ThinkingKind::EngineMove`] plays the move;
    /// [`ThinkingKind::Hint`] leaves the game untouched) and the engine
    /// reclaimed back to idle. The embedded page calls this in a short poll
    /// loop after starting a search (`docs/history/fase-7.md`'s Bloque 1 task).
    ///
    /// A search abandoned by [`Session::cancel_thinking`] is reclaimed the
    /// same way once its worker thread actually finishes, but resolves to
    /// [`ThinkingStatus::Idle`] instead of [`ThinkingStatus::Done`]: whatever
    /// it returned is discarded, never applied or shown.
    ///
    /// # Errors
    ///
    /// A string error if there is no game in progress, or if the search
    /// crashed (the game is abandoned, same as before Bloque 1: the caller
    /// must start a new one).
    pub fn poll_thinking(&mut self) -> Result<ThinkingStatus, ApiError> {
        let active = self.active_mut()?;
        let (kind, pos, abandoned, slot) = match &active.engine {
            EngineHandle::Idle(_) => return Ok(ThinkingStatus::Idle),
            EngineHandle::Busy(job) => (job.kind, job.pos, job.abandoned, Arc::clone(&job.slot)),
            EngineHandle::Taken => {
                unreachable!("EngineHandle::Taken is never observed between calls")
            }
        };

        let Some(outcome) = lock_slot(&slot).finished.take() else {
            return Ok(ThinkingStatus::Busy(lock_slot(&slot).progress.clone()));
        };

        let (engine, report, elapsed) = match outcome {
            ThinkingOutcome::Crashed => {
                self.active = None;
                return Err(engine_failed(
                    "the engine failed or is not responding; start a new game",
                ));
            }
            ThinkingOutcome::Done(engine, report, elapsed) => (*engine, report, elapsed),
        };
        // The engine's own *final* info line is itself one more progress
        // report -- the one `ThinkingProgress::policy`'s own doc comment
        // says carries the complete policy -- so whatever `on_info` last
        // wrote into `slot.progress` (untouched by `finished.take()` above)
        // is exactly what a finished report should carry forward too. Same
        // reasoning for `resumed` (Fase 7 Bloque 3).
        let (policy, resumed) = {
            let progress = &lock_slot(&slot).progress;
            (progress.policy.clone(), progress.resumed)
        };

        let active = self.active_mut()?;
        active.engine = EngineHandle::Idle(engine);
        if abandoned {
            return Ok(ThinkingStatus::Idle);
        }

        match kind {
            // `ThinkMore` reports exactly like `Hint` -- neither touches the
            // game -- distinguished from an ordinary hint only by having
            // asked for a bigger, possibly-resumed search
            // (`ThinkingKind::ThinkMore`'s own doc comment); the caller
            // reads `resumed` to tell which one actually happened, the same
            // way it would for a plain hint that (today) never resumes.
            ThinkingKind::Hint | ThinkingKind::ThinkMore => {
                let notation = pos.move_to_notation(&active.rs, report.best_move);
                Ok(ThinkingStatus::Done(ThinkingDone::Hint(EngineMoveInfo {
                    // Neither a hint nor thinking more plays anything, so
                    // nothing was taken.
                    gains: Vec::new(),
                    notation,
                    score_stones: report.score.stones(),
                    nodes: report.nodes,
                    depth: report.depth,
                    time_ms: elapsed.as_millis() as u64,
                    policy,
                    resumed,
                })))
            }
            ThinkingKind::EngineMove => {
                let mover = pos.side();
                // Overrunning a per-move budget does **not** end the game
                // here, and that is a deliberate difference from `tk-arena`.
                //
                // In the arena, an engine that blows its budget has
                // forfeited: the whole point of the measurement is that both
                // sides answer within the control they were given. In this
                // UI there is no competition to protect -- there is one
                // human analysing one position against an assistant that
                // runs on the same laptop. Adjudicating the game against the
                // side the engine just moved for means a busy machine can
                // take a game away from the human player while he is winning it, which
                // is exactly what happened on 2026-09-18: a training
                // campaign was saturating all twelve threads, the engine
                // overran its 10 s budget, and a 34-ply game he was leading
                // 44-33 was handed to the opponent with `Termination
                // "timeout"`.
                //
                // A real clock is different, and still enforced below: if
                // the game was *set up* as a clock game, running out of time
                // is the result, not an accident of machine load.
                let timed_out = match (active.tc, active.clock.as_mut()) {
                    (TimeControl::MoveTime { .. }, _) => false,
                    (TimeControl::Clock { grace, .. }, Some(c)) => !c.apply(mover, elapsed, grace),
                    _ => false,
                };
                if timed_out {
                    active.game.set_adjudication(
                        match mover {
                            Color::White => tk_core::Winner::Black,
                            Color::Black => tk_core::Winner::White,
                        },
                        "timeout",
                    );
                    return Ok(ThinkingStatus::Done(ThinkingDone::EngineMove(Box::new(
                        self.snapshot(),
                    ))));
                }

                let notation = pos.move_to_notation(&active.rs, report.best_move);
                active.game.play(report.best_move).map_err(|e| {
                    engine_failed(format!(
                        "the engine returned an illegal move ({notation}): {e}"
                    ))
                })?;
                let gains = crate::gains::of_move(
                    &active.rs,
                    &pos,
                    active.game.position(),
                    mover,
                    report.best_move.source() as usize,
                );
                active.last_engine_move = Some(EngineMoveInfo {
                    gains,
                    notation,
                    score_stones: report.score.stones(),
                    nodes: report.nodes,
                    depth: report.depth,
                    time_ms: elapsed.as_millis() as u64,
                    policy,
                    resumed,
                });
                active.human_turn_started = Instant::now();
                Ok(ThinkingStatus::Done(ThinkingDone::EngineMove(Box::new(
                    self.snapshot(),
                ))))
            }
        }
    }

    /// Abandons whatever background search is running: a best-effort TKP
    /// `stop` reaches the engine process, and [`Session::poll_thinking`]
    /// will report [`ThinkingStatus::Idle`] once it reclaims the engine,
    /// discarding whatever that search returns instead of applying or
    /// showing it. See [`ProcessAgent::choose_watched`]'s own doc comment
    /// for exactly what the `stop` part can and cannot guarantee. The engine
    /// honours `stop` on every search path (the `az` path via
    /// `search_gumbel_watched`), so the search is cut short and the engine is
    /// reclaimed quickly; the result of a cancelled search is discarded.
    ///
    /// # Errors
    ///
    /// A string error if there is no game in progress, or nothing is
    /// currently running.
    pub fn cancel_thinking(&mut self) -> Result<(), ApiError> {
        let active = self.active_mut()?;
        match &mut active.engine {
            EngineHandle::Busy(job) => {
                job.abandoned = true;
                job.cancel.store(true, Ordering::Relaxed);
                Ok(())
            }
            EngineHandle::Idle(_) => Err(ApiError::new("no-search", "no search is running")),
            EngineHandle::Taken => {
                unreachable!("EngineHandle::Taken is never observed between calls")
            }
        }
    }

    /// Plays the human player's move `source` (1-based, own row). Does **not** ask the
    /// engine to reply -- that is [`Session::play_engine_reply`]'s own job,
    /// a separate call the embedded page makes right after this one answers.
    ///
    /// The two used to be one call, with the engine's reply computed (and
    /// its own per-move budget spent) before either the board or a move
    /// history entry for the human player's own move ever reached the page. That left
    /// the pit his move actually landed in showing one stone short on
    /// screen for however long the engine took to think -- up to its whole
    /// budget, worse under a loaded machine -- because the confirmed board
    /// only ever arrived bundled with the engine's own answer
    /// (`docs/history/fase-7.md`'s task for this file, the bug it exists to
    /// close). Splitting the two calls means the truth about the human player's own
    /// move reaches the page the moment it is known, not whenever the
    /// engine happens to finish.
    ///
    /// Returns the board immediately after the human player's own move (`None` if no
    /// move was actually applied, i.e. a clock timeout), which pits that
    /// move took stones from ([`crate::gains`]), and the snapshot of the
    /// game at that same point: the embedded page uses the midpoint to
    /// paint the human player's own sowing as soon as this answers, then separately
    /// asks for and animates the engine's reply, instead of jumping straight
    /// from the pre-move board to a fully-resolved final one only once the
    /// engine is done thinking.
    ///
    /// # Errors
    ///
    /// A string error if there is no game in progress, it is not the human player's
    /// turn, or the move is illegal.
    pub fn play_human_move(&mut self, source: u8, decline: bool) -> Result<MoveOutcome, ApiError> {
        let mut timed_out = false;
        let mut mid = None;
        let mut human_gains = Vec::new();
        {
            let active = self.active_mut()?;
            // See `Session::start_thinking`'s own comment: `Game::winner`
            // alone already covers a repetition draw (ADR 0023).
            if active.game.winner().is_some() {
                return Err(game_over());
            }
            if active.game.position().side() != active.human_color {
                return Err(not_your_turn());
            }
            let elapsed = active.human_turn_started.elapsed();
            if let (TimeControl::Clock { grace, .. }, Some(clock)) =
                (active.tc, active.clock.as_mut())
            {
                if !clock.apply(active.human_color, elapsed, grace) {
                    active.game.set_adjudication(
                        match active.human_color {
                            Color::White => tk_core::Winner::Black,
                            Color::Black => tk_core::Winner::White,
                        },
                        "timeout",
                    );
                    timed_out = true;
                }
            }
            if !timed_out {
                if source == 0 {
                    return Err(ApiError::from("invalid source pit".to_string()));
                }
                let m = if decline {
                    Move::declining(source - 1)
                } else {
                    Move::new(source - 1)
                };
                let before = *active.game.position();
                active
                    .game
                    .play(m)
                    .map_err(|_| ApiError::new("illegal-move", "illegal move"))?;
                mid = Some(board_snapshot(&active.rs, active.game.position()));
                human_gains = crate::gains::of_move(
                    &active.rs,
                    &before,
                    active.game.position(),
                    active.human_color,
                    usize::from(source - 1),
                );
            }
        }
        if timed_out {
            return Ok((None, Vec::new(), self.snapshot()));
        }

        Ok((mid, human_gains, self.snapshot()))
    }

    /// Starts the engine thinking about its own reply to the move
    /// [`Session::play_human_move`] just applied -- the second half of what
    /// used to be one call (that method's own doc comment explains why they
    /// were split), and, since Fase 7 Bloque 1, no longer waits for the
    /// engine either: the caller polls [`Session::poll_thinking`] for the
    /// answer, the same way it would for a [`Session::hint`] request.
    ///
    /// Does nothing but return the current snapshot when the game already
    /// ended on the human player's own move: there is nothing left for the engine to
    /// answer.
    ///
    /// # Errors
    ///
    /// A string error if there is no game in progress, or if it is not
    /// actually the engine's turn to move (the game is not terminal and the
    /// side to move is still the human player's own -- this was called out of order).
    pub fn play_engine_reply(&mut self) -> Result<StateSnapshot, ApiError> {
        let terminal = {
            let active = self.active()?;
            active.game.winner().is_some()
        };
        if !terminal {
            self.start_thinking(ThinkingKind::EngineMove)?;
        }
        Ok(self.snapshot())
    }

    /// Starts the engine thinking about what it would play in the current
    /// position, without playing it. Since Fase 7 Bloque 1, returns
    /// immediately; the caller polls [`Session::poll_thinking`] for the
    /// report.
    ///
    /// # Errors
    ///
    /// A string error if there is no game in progress, the game is over, it
    /// is not the human player's turn, or a search is already running.
    pub fn hint(&mut self) -> Result<(), ApiError> {
        self.start_thinking(ThinkingKind::Hint)
    }

    /// "Pensar más" (Fase 7 Bloque 3): asks the engine to spend
    /// [`Session::think_more_budget`] -- larger than an ordinary hint's own
    /// budget -- on the current position, requesting that it resume its
    /// previous search's tree rather than start fresh
    /// ([`ThinkingKind::ThinkMore`]'s own doc comment covers exactly what
    /// this can and cannot guarantee). Returns immediately, same as
    /// [`Session::hint`]; the caller polls [`Session::poll_thinking`] for
    /// the report, which carries `resumed` honestly either way.
    ///
    /// # Errors
    ///
    /// Same as [`Session::hint`].
    pub fn think_more(&mut self) -> Result<(), ApiError> {
        self.start_thinking(ThinkingKind::ThinkMore)
    }

    /// Takes back the human player's last move and every engine reply played
    /// after it, so it is the human player's turn again in the position
    /// they last moved from. Undoing a finished game is allowed when it
    /// ended on the board (a capture majority, a repetition, the ply cap);
    /// a resignation or a flag fall is a decision, not a position, and stays.
    ///
    /// Not offered under a real clock (the time already charged cannot be
    /// given back honestly) nor in an external session (it logs a game
    /// played elsewhere, where the move did happen). A hint still running is
    /// abandoned; the engine's own reply still running is not, the caller
    /// waits for it like for any other move.
    ///
    /// # Errors
    ///
    /// A string error if there is no game, the engine is choosing its own
    /// move, the game has a clock or is external, it was adjudicated, or the
    /// human player has not moved yet.
    pub fn undo(&mut self) -> Result<StateSnapshot, ApiError> {
        let active = self.active_mut()?;
        if active.external.is_some() {
            return Err(undo_unavailable(
                "an external session cannot undo moves: they were really played",
            ));
        }
        if active.clock.is_some() {
            return Err(undo_unavailable("moves cannot be undone under a clock"));
        }
        if active.game.adjudication().is_some() {
            return Err(undo_unavailable(
                "the game ended by resignation or time: it cannot be undone",
            ));
        }
        if let EngineHandle::Busy(job) = &mut active.engine {
            if matches!(job.kind, ThinkingKind::EngineMove) {
                return Err(undo_unavailable("wait for the engine to move"));
            }
            job.abandoned = true;
            job.cancel.store(true, Ordering::Relaxed);
        }
        // How many plies back the human player's own last move is: the
        // first one, counting from the end, played from a position where it
        // was their turn.
        let mut probe = active.game.clone();
        let mut plies = 0;
        loop {
            if probe.undo().is_none() {
                return Err(undo_unavailable("you have not moved yet"));
            }
            plies += 1;
            if probe.position().side() == active.human_color {
                break;
            }
        }
        for _ in 0..plies {
            active.game.undo();
        }
        active.last_engine_move = None;
        active.human_turn_started = Instant::now();
        Ok(self.snapshot())
    }

    /// The board after the first `ply` moves of the game in progress, for
    /// looking back through the move list without touching the game.
    ///
    /// # Errors
    ///
    /// A string error if there is no game or `ply` is past its last move.
    pub fn board_at(&self, ply: usize) -> Result<BoardSnapshot, ApiError> {
        let active = self.active()?;
        let played = active.game.moves().len();
        if ply > played {
            return Err(ApiError::from(format!("the game only has {played} plies")));
        }
        let mut g = active.game.clone();
        for _ in ply..played {
            g.undo();
        }
        Ok(board_snapshot(&active.rs, g.position()))
    }

    /// The human player resigns; the engine (or, in a two-human sense, the opponent)
    /// wins.
    ///
    /// # Errors
    ///
    /// A string error if there is no game in progress.
    pub fn resign(&mut self) -> Result<StateSnapshot, ApiError> {
        let active = self.active_mut()?;
        active.game.set_adjudication(
            match active.human_color {
                Color::White => tk_core::Winner::Black,
                Color::Black => tk_core::Winner::White,
            },
            "resign",
        );
        Ok(self.snapshot())
    }

    /// The finished or in-progress game, written as TKN.
    ///
    /// Used by the low-level `GET /api/tkn` route only (unrestricted, for
    /// scripting/debugging); the embedded page's own "save" button goes
    /// through [`Session::save_game`]/[`Session::save_external`] instead,
    /// which gate on the game actually being over and choose the file name
    /// themselves (Fase 6, "la interfaz gráfica" redesign task).
    ///
    /// # Errors
    ///
    /// A string error if there is no game in progress, or if the game's
    /// headers are somehow invalid for `to_tkn` (should not happen: this
    /// module always sets `Event`/`White`/`Black`).
    pub fn save_tkn(&self) -> Result<String, ApiError> {
        let active = self.active()?;
        active
            .game
            .to_tkn(&tk_core::TknWriteOptions::default())
            .map_err(|e| ApiError::from(e.to_string()))
    }

    /// Saves the current **ordinary** (non-external) game as `.tkn` under
    /// `data/games/tk-play/` (`discovery::saved_games_dir`), once it is actually over (a real
    /// termination or an adjudication, e.g. resignation): the human player chooses the
    /// file's own name, sanitised for the filesystem but kept readable
    /// (`sanitize_name`); a name that would collide with an existing file is
    /// disambiguated (`unique_path`), never overwritten. Ends the session,
    /// like [`Session::save_external`] does.
    ///
    /// # Errors
    ///
    /// A string error if there is no game in progress, if it is an external
    /// anchor session (use [`Session::save_external`] instead), if the game
    /// is not over yet, or if the file cannot be written to disk.
    pub fn save_game(&mut self, name: &str) -> Result<PathBuf, ApiError> {
        let active = self.active()?;
        if active.external.is_some() {
            return Err(ApiError::new(
                "external-session",
                "this game is an external session; save it as an external session",
            ));
        }
        if !game_is_over(active) {
            return Err(not_over());
        }
        let tkn = active
            .game
            .to_tkn(&tk_core::TknWriteOptions::default())
            .map_err(|e| e.to_string())?;

        let dir = discovery::saved_games_dir(&self.root);
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        let sanitized = sanitize_name(name);
        let name_part = if sanitized.is_empty() {
            "game".to_string()
        } else {
            sanitized
        };
        let base = format!("{}_{name_part}", timestamp_prefix(SystemTime::now()));
        let path = unique_path(&dir, &base, "tkn");
        std::fs::write(&path, tkn).map_err(|e| format!("cannot write {}: {e}", path.display()))?;

        self.active = None;
        self.refresh_saved_games();
        Ok(path)
    }

    /// Archives the current external anchor session (brief §7.5) to
    /// `data/games/tk-play/` (`discovery::saved_games_dir`): a human-readable Markdown report, the
    /// same game as `.tkn`, and the [`session_meta`] companion file that
    /// records this session's own rival/platform/colour for a later resume
    /// to propose back ([`crate::discovery::ExternalHint`]) -- all three
    /// under a shared, timestamped name (with `name`, the human player's own name for
    /// the session, appended when given: the report already carries the
    /// rival, the platform and the declared result, so a blank `name` still
    /// leaves a perfectly identifiable file). Ends the session (the whole
    /// point is to close out one real, external game; `result` is what
    /// the human player declares it ended as, see [`ExternalResult`]'s own doc comment
    /// for why that can never be inferred here).
    ///
    /// Only allowed once the session is actually over: either our own copy
    /// of the game already ended on its own (a real termination or an
    /// adjudication), or the human player declares a definitive `result`
    /// (win/loss/draw) -- [`ExternalResult::Unfinished`] on a game that is
    /// not over yet is rejected, exactly like [`Session::save_game`] rejects
    /// saving before an ordinary game is over.
    ///
    /// # Errors
    ///
    /// A string error if there is no game in progress, if it is not an
    /// external session (`new_game` was never given an
    /// [`NewGameRequest::external`]), if `result` is
    /// [`ExternalResult::Unfinished`] and the session is not actually over,
    /// or if the report cannot be written to disk.
    pub fn save_external(
        &mut self,
        result: ExternalResult,
        name: &str,
    ) -> Result<SavedExternalSession, ApiError> {
        let active = self.active()?;
        let external = active
            .external
            .clone()
            .ok_or_else(|| ApiError::new("not-external", "this game is not an external session"))?;
        if result == ExternalResult::Unfinished && !game_is_over(active) {
            return Err(ApiError::new(
                "not-over",
                "an unfinished session can only be archived once it has ended, or by \
                 declaring a definitive result (win/loss/draw)",
            ));
        }

        let rs = active.rs;
        let pos = *active.game.position();
        let history = history_notations(&rs, &active.game);
        let tkn = active
            .game
            .to_tkn(&tk_core::TknWriteOptions::default())
            .map_err(|e| e.to_string())?;
        let internal_outcome = active.game.outcome().map_or_else(
            || {
                active
                    .game
                    .adjudication()
                    .map(|(w, why)| (why.to_string(), winner_str(w).to_string()))
            },
            |o| {
                Some((
                    termination_str(o.termination).to_string(),
                    winner_str(o.winner).to_string(),
                ))
            },
        );

        let report = ManualReport {
            now: SystemTime::now(),
            external: &external,
            ruleset: ruleset_name(&rs),
            tc_label: tc_label(active.tc, active.no_human_clock),
            engine_config: active.rival_label.clone(),
            engine_name: active.engine_name.clone(),
            history: &history,
            score: (pos.kazan(Color::White), pos.kazan(Color::Black)),
            internal_outcome,
            declared_result: result,
        };

        let dir = discovery::saved_games_dir(&self.root);
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        let mut base = manual_session_base_name(report.now, &external.rival);
        let sanitized_name = sanitize_name(name);
        if !sanitized_name.is_empty() {
            base = format!("{base}_{sanitized_name}");
        }
        let base = unique_shared_base(&dir, &base, &["md", "tkn", "session.json"]);
        let md_path = dir.join(format!("{base}.md"));
        let tkn_path = dir.join(format!("{base}.tkn"));

        std::fs::write(&md_path, report.render())
            .map_err(|e| format!("cannot write {}: {e}", md_path.display()))?;
        std::fs::write(&tkn_path, tkn)
            .map_err(|e| format!("cannot write {}: {e}", tkn_path.display()))?;
        session_meta::write(
            &dir,
            &base,
            &session_meta::SessionMeta {
                rival: external.rival.clone(),
                platform: external.platform.clone(),
                human_color: external.human_color,
            },
        )?;
        let session_path = session_meta::path_for(&dir, &base);

        self.active = None;
        self.refresh_saved_games();
        Ok(SavedExternalSession {
            md_path,
            tkn_path,
            session_path,
        })
    }

    /// A snapshot of the current state, or of "no game in progress" if
    /// `new_game` was never called (or the last game's engine crashed).
    #[must_use]
    pub fn snapshot(&self) -> StateSnapshot {
        let Some(active) = &self.active else {
            return StateSnapshot {
                has_game: false,
                ruleset: String::new(),
                pits_per_side: 0,
                white_pits: Vec::new(),
                black_pits: Vec::new(),
                white_kazan: 0,
                black_kazan: 0,
                tuzdiks: Vec::new(),
                side: Color::White,
                ply: 0,
                human_color: Color::White,
                engine_name: String::new(),
                rival_label: String::new(),
                rival_level: String::new(),
                rival_file: None,
                rival_book: None,
                rival_has_tablebase: false,
                tc_label: String::new(),
                total_stones: 0,
                legal_moves: Vec::new(),
                terminal: false,
                termination: None,
                winner: None,
                score: (0, 0),
                history: Vec::new(),
                last_engine_move: None,
                clock_ms: None,
                external: None,
                thinking: false,
                thinking_kind: None,
            };
        };

        let rs = active.rs;
        let pos = *active.game.position();
        let board = board_snapshot(&rs, &pos);

        let outcome = active.game.outcome();
        let legal_moves = if outcome.is_none() && pos.side() == active.human_color {
            let list = pos.legal_move_list(&rs);
            list.iter()
                .map(|&m| LegalMoveInfo {
                    source: m.source() + 1,
                    declines: m.declines_tuzdik(),
                    notation: pos.move_to_notation(&rs, m),
                })
                .collect()
        } else {
            Vec::new()
        };

        let (terminal, termination, winner, score) = match outcome {
            Some(o) => (
                true,
                Some(termination_str(o.termination).to_string()),
                Some(winner_str(o.winner).to_string()),
                o.score,
            ),
            None => match active.game.adjudication() {
                Some((w, why)) => (
                    true,
                    Some(why.to_string()),
                    Some(winner_str(w).to_string()),
                    (pos.kazan(Color::White), pos.kazan(Color::Black)),
                ),
                None => (
                    false,
                    None,
                    None,
                    (pos.kazan(Color::White), pos.kazan(Color::Black)),
                ),
            },
        };

        let clock_ms = active.clock.as_ref().map(|c| {
            (
                c.remaining(Color::White).as_millis() as u64,
                c.remaining(Color::Black).as_millis() as u64,
            )
        });

        StateSnapshot {
            has_game: true,
            ruleset: ruleset_name(&rs),
            pits_per_side: rs.pits_per_side,
            white_pits: board.white_pits,
            black_pits: board.black_pits,
            white_kazan: board.white_kazan,
            black_kazan: board.black_kazan,
            tuzdiks: board.tuzdiks,
            side: pos.side(),
            ply: pos.ply(),
            human_color: active.human_color,
            engine_name: active.engine_name.clone(),
            rival_label: active.rival_label.clone(),
            rival_level: active.level.as_str().to_string(),
            rival_file: active.file.clone(),
            rival_book: active.book.clone(),
            rival_has_tablebase: matches!(active.level, RivalLevel::NetTb),
            tc_label: tc_label(active.tc, active.no_human_clock),
            total_stones: rs.total_stones(),
            legal_moves,
            terminal,
            termination,
            winner,
            score,
            history: history_notations(&rs, &active.game),
            last_engine_move: active.last_engine_move.clone(),
            clock_ms,
            external: active.external.clone(),
            thinking: active.engine.is_busy(),
            thinking_kind: active.engine.kind_str(),
        }
    }
}

/// Best-effort canonical name for `rs`, for display. Falls back to
/// `"unknown"` rather than panicking: this is a label, not a protocol value.
fn ruleset_name(rs: &Ruleset) -> String {
    tk_core::RULESET_NAMES
        .iter()
        .find(|&&name| Ruleset::by_name(name).as_ref() == Some(rs))
        .map(|s| (*s).to_string())
        .unwrap_or_else(|| "unknown".to_string())
}

/// A short description of `tc`, for both the state snapshot's own
/// `tcLabel` and the archived report (not a machine format: `tk_clock::TimeControl`'s
/// `FromStr`/`Display` already cover that). When `no_human_clock` is set (the
/// web form's "no limit" choice, [`NewGameRequest::no_human_clock`]), the
/// label says so explicitly instead of reading like a real per-move deadline
/// for the human player too -- the confusion the whole feature exists to remove.
fn tc_label(tc: TimeControl, no_human_clock: bool) -> String {
    let base = match tc {
        TimeControl::MoveTime { per_move, .. } => format!("{} ms per move", per_move.as_millis()),
        TimeControl::Clock { base, inc, .. } => format!(
            "clock of {} s + {} s increment",
            base.as_secs(),
            inc.as_secs()
        ),
        TimeControl::Nodes(n) => format!("{n} nodes per move"),
        TimeControl::Depth(d) => format!("depth {d}"),
    };
    if no_human_clock {
        format!("no limit for you (the engine uses {base})")
    } else {
        base
    }
}

fn color_label(c: Color) -> &'static str {
    match c {
        Color::White => "White",
        Color::Black => "Black",
    }
}

/// Everything [`Session::save_external`] needs to render one archived
/// report; bundled into one type rather than a long argument list.
struct ManualReport<'a> {
    now: SystemTime,
    external: &'a ExternalMeta,
    ruleset: String,
    tc_label: String,
    engine_config: String,
    engine_name: String,
    history: &'a [String],
    score: (u8, u8),
    /// What `tk_core`/`Game` itself thinks happened, if anything: `(reason,
    /// winner)`, either a real termination (`termination_str`) or an
    /// in-session adjudication (`resign`/`timeout`). `None` if the session
    /// was still open, from `tk_core`'s own point of view, when it was
    /// archived (the ordinary case for `ExternalResult::Unfinished`, but also
    /// possible if the human player declares a result the external platform reported
    /// before our own copy of the game ever reached one).
    internal_outcome: Option<(String, String)>,
    declared_result: ExternalResult,
}

impl ManualReport<'_> {
    fn render(&self) -> String {
        let (year, month, day, hour, minute, _second) = civil_from_unix(unix_secs(self.now));
        let human_color = self.external.human_color;
        let rival_color = human_color.opponent();

        let mut out = String::new();
        out.push_str(&format!(
            "# External session: {} ({})\n\n",
            self.external.rival, self.external.platform
        ));
        out.push_str(&format!(
            "Date: {year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC. \
             Ruleset: {}. Time control: {}.\n\n",
            self.ruleset, self.tc_label
        ));
        out.push_str(&format!(
            "You played {} in the real game, against {} ({}), who played \
             {}. Our rival: {} (the engine reported its name as \"{}\").\n\n",
            color_label(human_color),
            self.external.rival,
            self.external.platform,
            color_label(rival_color),
            self.engine_config,
            self.engine_name,
        ));

        out.push_str("## Result\n\n");
        out.push_str(&format!(
            "Declared by you when archiving the session: {}.\n",
            self.declared_result.label()
        ));
        match &self.internal_outcome {
            Some((reason, winner)) => out.push_str(&format!(
                "Our own copy of the game also considered it finished: \
                 winner {winner} ({reason}).\n"
            )),
            None => out.push_str(
                "Our own copy of the game was still open when it was archived \
                 (normal if it was interrupted, or if the result came through the \
                 external platform before reaching us).\n",
            ),
        }
        out.push_str(&format!(
            "Final kazan score: White {}, Black {}.\n\n",
            self.score.0, self.score.1
        ));

        out.push_str("## Game\n\n");
        if self.history.is_empty() {
            out.push_str("(no moves)\n\n");
        } else {
            for (i, notation) in self.history.iter().enumerate() {
                let mover = if i % 2 == 0 { "W" } else { "B" };
                out.push_str(&format!("{}. {mover}: {notation}\n", i + 1));
            }
            out.push('\n');
        }

        out.push_str("## Notes\n\n(space for your own notes)\n");
        out
    }
}

/// Seconds since the Unix epoch, UTC (negative if `t` is somehow before it --
/// not expected in practice, just not a reason to panic in a report writer).
fn unix_secs(t: SystemTime) -> i64 {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    }
}

/// Converts a Unix timestamp into `(year, month, day, hour, minute, second)`,
/// UTC, proleptic Gregorian. The civil-calendar algorithm is Howard
/// Hinnant's (public domain,
/// <http://howardhinnant.github.io/date_algorithms.html>), reimplemented
/// here rather than pulling in `chrono`/`time` for one report's timestamp.
fn civil_from_unix(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let time_of_day = secs.rem_euclid(86_400);
    let hour = (time_of_day / 3600) as u32;
    let minute = ((time_of_day / 60) % 60) as u32;
    let second = (time_of_day % 60) as u32;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = if month <= 2 { y + 1 } else { y };
    (year, month, day, hour, minute, second)
}

/// A filesystem- and Markdown-friendly slug of `s` (lower-case ASCII
/// alphanumerics, runs of anything else collapsed to one `-`), never empty.
fn slugify(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last_dash = false;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "rival".to_string()
    } else {
        out
    }
}

/// `now`, as `YYYY-MM-DD_HHMMSS` (UTC): the timestamp prefix shared by every
/// file this module saves, so two saves in the same session sort next to
/// each other and never collide down to the second.
fn timestamp_prefix(now: SystemTime) -> String {
    let (year, month, day, hour, minute, second) = civil_from_unix(unix_secs(now));
    format!("{year:04}-{month:02}-{day:02}_{hour:02}{minute:02}{second:02}")
}

/// The shared file stem (no extension) for one archived external session's
/// report and `.tkn`, unique enough that two sessions saved the same second
/// against a differently-named rival never collide, and that even the same
/// rival twice in one second (unlikely outside a test) still gets distinct
/// names via the full timestamp.
fn manual_session_base_name(now: SystemTime, rival: &str) -> String {
    format!("{}_vs-{}", timestamp_prefix(now), slugify(rival))
}

/// A filesystem-safe rendering of a free-text name the human player chooses for a saved
/// game or session, kept readable rather than turned into a slug (case and
/// spaces survive; only characters invalid as a filename on Windows or
/// POSIX -- and control characters -- are replaced, and a leading/trailing
/// space or dot is trimmed, a Windows quirk). May return an empty string
/// (e.g. for `""` or `"   "`); callers decide their own fallback for that
/// case, since it means something different for [`Session::save_game`]
/// (a name is mandatory, so falls back to `"game"`) than for
/// [`Session::save_external`] (a name is optional, so an empty one is left
/// out of the file name entirely rather than replaced).
#[must_use]
fn sanitize_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.trim().chars() {
        if c.is_control() {
            continue;
        }
        if "<>:\"/\\|?*".contains(c) {
            out.push('_');
        } else {
            out.push(c);
        }
    }
    let trimmed = out.trim_matches(|c: char| c == ' ' || c == '.');
    trimmed.chars().take(80).collect()
}

/// `dir/<base>.<ext>`, or `dir/<base>-2.<ext>`, `-3`, ... if that already
/// exists: an existing file is never overwritten.
#[must_use]
fn unique_path(dir: &Path, base: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{base}.{ext}"));
    if !first.exists() {
        return first;
    }
    let mut n = 2u32;
    loop {
        let candidate = dir.join(format!("{base}-{n}.{ext}"));
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
    }
}

/// Like [`unique_path`], but for a base name shared by more than one
/// extension at once (an external session's `.md` and `.tkn`): resolves one
/// disambiguated base that is free under *every* extension in `exts`, so the
/// report and the game never end up under mismatched suffixes.
#[must_use]
fn unique_shared_base(dir: &Path, base: &str, exts: &[&str]) -> String {
    let taken = |candidate: &str| {
        exts.iter()
            .any(|ext| dir.join(format!("{candidate}.{ext}")).exists())
    };
    if !taken(base) {
        return base.to_string();
    }
    let mut n = 2u32;
    loop {
        let candidate = format!("{base}-{n}");
        if !taken(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// Whether `active`'s game is over: a real termination or an in-session
/// adjudication (resignation, timeout) -- exactly [`StateSnapshot::terminal`]
/// without building a whole snapshot for it, used to gate
/// [`Session::save_game`]/[`Session::save_external`] (only savable once the
/// game has actually ended, per the task this gate was added for).
#[must_use]
fn game_is_over(active: &Active) -> bool {
    active.game.winner().is_some()
}

/// A small non-cryptographic randomiser for temp-dir names in tests, so
/// parallel test runs never collide (`std::process::id()` alone is
/// constant across a run's own several tests).
#[cfg(test)]
fn rand_suffix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn discovery_with_kazakh_net() -> (tempfile_root::TempRoot, Discovery) {
        let root = tempfile_root::TempRoot::new();
        root.write_az_net("data/nets/kazakh/az-test.safetensors");
        root.write_nnue_net("data/nets/kazakh/nnue-test.safetensors");
        root.mkdir("data/tablebases/kazakh/0");
        root.write_book("data/books/test-book.tkb");
        let d = discovery::discover(root.path());
        (root, d)
    }

    /// A tiny throwaway-directory helper for tests, local to this module
    /// (not worth its own file for three call sites).
    mod tempfile_root {
        use std::path::{Path, PathBuf};

        pub struct TempRoot(PathBuf);

        impl TempRoot {
            pub fn new() -> Self {
                let dir = std::env::temp_dir().join(format!(
                    "tk-play-session-test-{}-{}",
                    std::process::id(),
                    super::super::rand_suffix()
                ));
                let _ = std::fs::remove_dir_all(&dir);
                std::fs::create_dir_all(&dir).unwrap();
                TempRoot(dir)
            }

            pub fn path(&self) -> &Path {
                &self.0
            }

            /// Writes a `.safetensors` file at `rel` whose header names a
            /// `policy_head.weight` tensor: `discovery::discover` (roadmap
            /// item 2.1) classifies a `.safetensors` file as a Gumbel
            /// AlphaZero network or NNUE weights by its own header, not by
            /// an empty `touch`ed file or its name, so tests that expect a
            /// file to be discovered as a network need a real, if minimal,
            /// header.
            pub fn write_az_net(&self, rel: &str) {
                self.write_safetensors_header(rel, "policy_head.weight");
            }

            /// Same as [`Self::write_az_net`], but with an `fc1.weight`
            /// header, so `discovery::discover` classifies it as NNUE
            /// weights.
            pub fn write_nnue_net(&self, rel: &str) {
                self.write_safetensors_header(rel, "fc1.weight");
            }

            fn write_safetensors_header(&self, rel: &str, tensor_name: &str) {
                let path = self.0.join(rel);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                let header = format!(
                    "{{\"{tensor_name}\":{{\"dtype\":\"F32\",\"shape\":[1],\"data_offsets\":[0,4]}}}}"
                );
                let mut bytes = (header.len() as u64).to_le_bytes().to_vec();
                bytes.extend_from_slice(header.as_bytes());
                std::fs::write(&path, bytes).unwrap();
            }

            /// Writes a real, parseable book file at `rel`, covering more
            /// than just the root position: `discovery::list_books`
            /// (`discovery.rs`) does not offer a `.tkb` file that is empty or
            /// a root-only probe, unlike every other file kind `touch`
            /// covers.
            pub fn write_book(&self, rel: &str) {
                let path = self.0.join(rel);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                let entries = vec![tk_book::Entry {
                    key: 1,
                    mv: tk_core::Move::new(0),
                    weight: 0,
                }];
                tk_book::write_book(&path, tk_book::RulesetTag::Kazakh, 1, &entries).unwrap();
            }

            pub fn mkdir(&self, rel: &str) {
                std::fs::create_dir_all(self.0.join(rel)).unwrap();
            }
        }

        impl Drop for TempRoot {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    #[test]
    fn build_options_rejects_a_file_not_in_the_discovered_list() {
        let (_root, d) = discovery_with_kazakh_net();
        let files = d.for_ruleset("kazakh").unwrap().clone();
        let err = build_options(
            Path::new("."),
            "kazakh",
            &files,
            &choice(RivalLevel::Net, Some("does-not-exist"), None, None),
            &d,
        )
        .unwrap_err();
        assert!(err.contains("not among the detected files"), "{err}");
    }

    #[test]
    fn build_options_accepts_a_discovered_net_and_book() {
        let (root, d) = discovery_with_kazakh_net();
        let files = d.for_ruleset("kazakh").unwrap().clone();
        let opts = build_options(
            root.path(),
            "kazakh",
            &files,
            &choice(RivalLevel::Net, Some("az-test"), None, Some("test-book")),
            &d,
        )
        .unwrap();
        assert!(opts.iter().any(|(k, _)| k == "NetFile"));
        assert!(opts.iter().any(|(k, _)| k == "BookFile"));
    }

    fn choice<'a>(
        level: RivalLevel,
        file: Option<&'a str>,
        long_file: Option<&'a str>,
        book: Option<&'a str>,
    ) -> RivalChoice<'a> {
        RivalChoice {
            level,
            file,
            long_file,
            book,
        }
    }

    #[test]
    fn build_options_adds_the_long_control_network() {
        let (root, d) = discovery_with_kazakh_net();
        let files = d.for_ruleset("kazakh").unwrap().clone();
        let opts = build_options(
            root.path(),
            "kazakh",
            &files,
            &choice(RivalLevel::Net, Some("az-test"), Some("az-test"), None),
            &d,
        )
        .unwrap();
        let long = opts.iter().find(|(k, _)| k == "LongNetFile").unwrap();
        assert!(long.1.ends_with("az-test.safetensors"), "{long:?}");
        let without = build_options(
            root.path(),
            "kazakh",
            &files,
            &choice(RivalLevel::Net, Some("az-test"), None, None),
            &d,
        )
        .unwrap();
        assert!(!without.iter().any(|(k, _)| k == "LongNetFile"));
    }

    #[test]
    fn build_options_rejects_a_long_network_for_classic_and_nnue() {
        let (root, d) = discovery_with_kazakh_net();
        let files = d.for_ruleset("kazakh").unwrap().clone();
        for level in [RivalLevel::Classic, RivalLevel::Nnue] {
            let err = build_options(
                root.path(),
                "kazakh",
                &files,
                &choice(level, None, Some("az-test"), None),
                &d,
            )
            .unwrap_err();
            assert!(err.contains("long-control"), "{err}");
        }
    }

    #[test]
    fn build_options_rejects_an_unknown_long_network() {
        let (root, d) = discovery_with_kazakh_net();
        let files = d.for_ruleset("kazakh").unwrap().clone();
        let err = build_options(
            root.path(),
            "kazakh",
            &files,
            &choice(RivalLevel::Net, Some("az-test"), Some("nope"), None),
            &d,
        )
        .unwrap_err();
        assert!(err.contains("not among the detected files"), "{err}");
    }

    #[test]
    fn build_options_for_net_tb_requires_both_files() {
        let (root, d) = discovery_with_kazakh_net();
        let files = d.for_ruleset("kazakh").unwrap().clone();
        let opts = build_options(
            root.path(),
            "kazakh",
            &files,
            &choice(RivalLevel::NetTb, Some("az-test"), None, None),
            &d,
        )
        .unwrap();
        assert!(opts.iter().any(|(k, _)| k == "NetFile"));
        assert!(opts.iter().any(|(k, _)| k == "TbPath"));
    }

    #[test]
    fn dropping_a_thinking_job_cancels_its_search() {
        let cancel = Arc::new(AtomicBool::new(false));
        let job = ThinkingJob {
            kind: ThinkingKind::EngineMove,
            pos: Position::initial(&Ruleset::kazakh()),
            abandoned: false,
            cancel: Arc::clone(&cancel),
            slot: Arc::new(Mutex::new(ThinkingSlot::default())),
        };
        assert!(!cancel.load(Ordering::Relaxed));
        drop(job);
        assert!(cancel.load(Ordering::Relaxed));
    }

    #[test]
    fn rival_level_parses_the_four_names() {
        assert!(matches!(
            RivalLevel::parse("classic"),
            Ok(RivalLevel::Classic)
        ));
        assert!(matches!(RivalLevel::parse("nnue"), Ok(RivalLevel::Nnue)));
        assert!(matches!(RivalLevel::parse("net"), Ok(RivalLevel::Net)));
        assert!(matches!(RivalLevel::parse("net_tb"), Ok(RivalLevel::NetTb)));
        assert!(RivalLevel::parse("bogus").is_err());
    }

    #[test]
    fn external_result_parses_the_four_names() {
        assert!(matches!(
            ExternalResult::parse("win"),
            Ok(ExternalResult::HumanWin)
        ));
        assert!(matches!(
            ExternalResult::parse("loss"),
            Ok(ExternalResult::HumanLoss)
        ));
        assert!(matches!(
            ExternalResult::parse("draw"),
            Ok(ExternalResult::Draw)
        ));
        assert!(matches!(
            ExternalResult::parse("unfinished"),
            Ok(ExternalResult::Unfinished)
        ));
        assert!(ExternalResult::parse("bogus").is_err());
    }

    #[test]
    fn civil_from_unix_matches_two_well_known_anchors() {
        // 1970-01-01T00:00:00Z, the epoch itself.
        assert_eq!(civil_from_unix(0), (1970, 1, 1, 0, 0, 0));
        // 2000-01-01T00:00:00Z, a commonly cited round-number anchor.
        assert_eq!(civil_from_unix(946_684_800), (2000, 1, 1, 0, 0, 0));
        // 2026-09-17T12:34:56Z, an arbitrary later date with a non-zero time
        // of day, to exercise the hour/minute/second decomposition too
        // (epoch value cross-checked against `date -u -d ... +%s`).
        assert_eq!(civil_from_unix(1_789_648_496), (2026, 9, 17, 12, 34, 56));
    }

    #[test]
    fn slugify_lowercases_and_collapses_separators() {
        assert_eq!(slugify("Rival Engine"), "rival-engine");
        assert_eq!(slugify("Example Site (web)"), "example-site-web");
        assert_eq!(slugify("   "), "rival");
        assert_eq!(slugify(""), "rival");
    }

    #[test]
    fn sanitize_name_keeps_case_and_spaces_but_replaces_invalid_characters() {
        assert_eq!(
            sanitize_name("Mi partida buena"),
            "Mi partida buena",
            "case and spaces are legible and valid in a filename, so both survive"
        );
        assert_eq!(
            sanitize_name("¿ganada? 3/4 <final>"),
            "¿ganada_ 3_4 _final_",
            "only characters actually invalid in a filename are replaced"
        );
        assert_eq!(sanitize_name("   "), "", "blank input has no fallback here");
        assert_eq!(sanitize_name(""), "");
        assert_eq!(
            sanitize_name("  .partida.  "),
            "partida",
            "boundary spaces and dots are trimmed (a Windows filename quirk)"
        );
    }

    #[test]
    fn unique_path_disambiguates_an_existing_file_without_touching_it() {
        let root = tempfile_root::TempRoot::new();
        let dir = root.path();
        std::fs::write(dir.join("partida.tkn"), b"original").unwrap();

        let path = unique_path(dir, "partida", "tkn");
        assert_eq!(path, dir.join("partida-2.tkn"));
        assert!(!path.exists(), "must not create or touch anything itself");
        assert_eq!(
            std::fs::read_to_string(dir.join("partida.tkn")).unwrap(),
            "original",
            "the original file must be untouched"
        );

        // A second existing file bumps the counter again.
        std::fs::write(dir.join("partida-2.tkn"), b"also there").unwrap();
        assert_eq!(
            unique_path(dir, "partida", "tkn"),
            dir.join("partida-3.tkn")
        );
    }

    #[test]
    fn unique_path_leaves_a_free_name_alone() {
        let root = tempfile_root::TempRoot::new();
        assert_eq!(
            unique_path(root.path(), "fresh", "tkn"),
            root.path().join("fresh.tkn")
        );
    }

    #[test]
    fn unique_shared_base_avoids_either_extension_colliding() {
        let root = tempfile_root::TempRoot::new();
        let dir = root.path();
        // Only the `.md` half of the pair exists yet: the shared base must
        // still move on to `-2`, or the `.tkn` write would be fine but the
        // `.md` write would clobber this file.
        std::fs::write(dir.join("sesion.md"), b"old report").unwrap();

        assert_eq!(
            unique_shared_base(dir, "sesion", &["md", "tkn"]),
            "sesion-2"
        );
    }

    #[test]
    fn manual_session_base_name_embeds_date_time_and_slug() {
        let now = UNIX_EPOCH + std::time::Duration::from_secs(946_684_800);
        assert_eq!(
            manual_session_base_name(now, "Rival Engine"),
            "2000-01-01_000000_vs-rival-engine"
        );
    }

    #[test]
    fn manual_report_renders_the_expected_sections() {
        let external = ExternalMeta {
            rival: "Rival Engine".to_string(),
            platform: "Android".to_string(),
            human_color: Color::White,
        };
        let report = ManualReport {
            now: UNIX_EPOCH + std::time::Duration::from_secs(946_684_800),
            external: &external,
            ruleset: "kazakh".to_string(),
            tc_label: "1000 ms per move".to_string(),
            engine_config: "network + tablebases (az-gen7)".to_string(),
            engine_name: "tk-engine az-gen7".to_string(),
            history: &["76".to_string(), "34".to_string()],
            score: (5, 3),
            internal_outcome: None,
            declared_result: ExternalResult::HumanWin,
        };
        let text = report.render();
        assert!(text.starts_with("# External session: Rival Engine (Android)\n"));
        assert!(text.contains("Date: 2000-01-01 00:00 UTC"), "{text}");
        assert!(text.contains("Ruleset: kazakh"), "{text}");
        assert!(text.contains("1000 ms per move"), "{text}");
        assert!(text.contains("You played White"), "{text}");
        assert!(text.contains("network + tablebases (az-gen7)"), "{text}");
        assert!(text.contains("you won"), "{text}");
        assert!(text.contains("White 5, Black 3"), "{text}");
        assert!(text.contains("1. W: 76\n2. B: 34\n"), "{text}");
        assert!(text.contains("## Notes"), "{text}");
    }
}
