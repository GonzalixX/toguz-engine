//! One game between Gonza and an engine process, driven by `tk-play serve`'s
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
use std::time::Instant;

use tk_core::{Agent, Budget, Color, Game, Move, Ruleset};
use tk_protocol::ProcessAgent;

use crate::discovery::{self, Discovery};
use crate::engine;
use crate::tc::{ClockState, TimeControl, DEFAULT_GRACE};

/// The strength level a rival is chosen from, from weakest to strongest
/// (the web UI's own menu order).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RivalLevel {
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
                "nivel de rival desconocido {other:?}, se esperaba \
                 classic/nnue/net/net_tb"
            )),
        }
    }
}

/// What the web page asked for when starting a new game.
#[derive(Debug)]
pub struct NewGameRequest {
    /// Rule set name (`tk_core::RULESET_NAMES`).
    pub ruleset: String,
    /// Which colour Gonza plays.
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
    /// +429,4]** once rebuilt with the fix from `experiments/ELO.md`'s "Fase
    /// 6" section -- no longer the experimental, discouraged option it once
    /// was after an earlier, unrelated bug in the `az` agent's own score
    /// (fixed in commit `092efa4`) had made a book built against it measure
    /// −272 Elo instead.
    pub book: Option<String>,
    /// Time control.
    pub tc: TimeControl,
}

/// One legal move available from the current position, for the web page to
/// render as a clickable pit (and, when a pit has both an accepting and a
/// declining tuzdik move, as two choices for the same pit).
#[derive(Debug, Clone)]
pub struct LegalMoveInfo {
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
pub struct EngineMoveInfo {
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
}

/// One tuzdik on the board, for rendering.
#[derive(Debug, Clone, Copy)]
pub struct TuzdikInfo {
    /// Its owner.
    pub owner: Color,
    /// Absolute board pit it sits on (`0..2*pits_per_side`).
    pub pit: usize,
}

/// A full snapshot of the current game, everything the web page needs to
/// redraw the board and its side panels.
pub struct StateSnapshot {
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
    /// Which colour Gonza plays.
    pub human_color: Color,
    /// The name the engine reported at the handshake.
    pub engine_name: String,
    /// A short label describing the rival, for display.
    pub rival_label: String,
    /// Legal moves for the side to move, non-empty only when it is Gonza's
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
}

/// Lower-case English name of `c`, for JSON responses.
#[must_use]
pub fn color_str(c: Color) -> &'static str {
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
    }
}

/// Lower-case English name of `w`, for JSON responses.
#[must_use]
pub fn winner_str(w: tk_core::Winner) -> &'static str {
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

/// Builds the `setoption`-style parameters `bins/tk-engine` expects for
/// `req`, validating that every referenced file actually exists in
/// `discovery` first (defensive: the page should only ever submit an option
/// it was itself offered, but the server never trusts that).
fn build_options(
    root: &Path,
    ruleset: &str,
    files: &discovery::RulesetFiles,
    level: RivalLevel,
    file: Option<&str>,
    book: Option<&str>,
    catalog: &Discovery,
) -> Result<Vec<(String, String)>, String> {
    let mut opts = Vec::new();

    let require_one_of = |file: Option<&str>, available: &[String], what: &str| {
        let stem = file.ok_or_else(|| format!("falta el fichero para el nivel {what}"))?;
        if !available.iter().any(|s| s == stem) {
            return Err(format!(
                "{what} {stem:?} no está entre los ficheros detectados"
            ));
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
            let stem = require_one_of(file, &files.nets, "red neuronal")?;
            opts.push((
                "NetFile".to_string(),
                discovery::net_path(root, ruleset, &stem)
                    .to_string_lossy()
                    .into_owned(),
            ));
        }
        RivalLevel::NetTb => {
            let stem = require_one_of(file, &files.nets, "red neuronal")?;
            if !files.has_tablebase {
                return Err("no hay tabla de finales detectada para este reglamento".to_string());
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

    if let Some(stem) = book {
        if !catalog.books.iter().any(|b| b == stem) {
            return Err(format!("libro {stem:?} no está entre los detectados"));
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

fn rival_label(level: RivalLevel, file: Option<&str>, book: Option<&str>) -> String {
    let base = match (level, file) {
        (RivalLevel::Classic, _) => "clásico".to_string(),
        (RivalLevel::Nnue, Some(f)) => format!("NNUE ({f})"),
        (RivalLevel::Net, Some(f)) => format!("red neuronal ({f})"),
        (RivalLevel::NetTb, Some(f)) => format!("red neuronal + tablas ({f})"),
        _ => "?".to_string(),
    };
    match book {
        Some(b) => format!("{base} + libro ({b})"),
        None => base,
    }
}

/// One game in progress.
struct Active {
    rs: Ruleset,
    game: Game,
    human_color: Color,
    tc: TimeControl,
    clock: Option<ClockState>,
    engine: ProcessAgent,
    rival_label: String,
    last_engine_move: Option<EngineMoveInfo>,
    /// When control last passed to Gonza, for a [`TimeControl::Clock`]
    /// game: how long they take to answer is charged against their clock
    /// exactly like the engine's own thinking time is.
    human_turn_started: Instant,
}

/// Drives one game at a time between Gonza (through the HTTP API) and a TKP
/// engine process.
pub struct Session {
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

    /// Starts a new game, replacing any game in progress (its engine
    /// process, if any, is dropped, which sends it `quit`).
    ///
    /// # Errors
    ///
    /// A string error if `req.ruleset` is unknown, if `req.file`/`req.book`
    /// does not name a discovered file, or if the engine process fails to
    /// spawn or handshake.
    pub fn new_game(&mut self, req: NewGameRequest) -> Result<StateSnapshot, String> {
        let rs = Ruleset::by_name(&req.ruleset)
            .ok_or_else(|| format!("reglamento desconocido: {}", req.ruleset))?;
        let files = self
            .discovery
            .for_ruleset(&req.ruleset)
            .cloned()
            .unwrap_or_default();
        let options = build_options(
            &self.root,
            &req.ruleset,
            &files,
            req.level,
            req.file.as_deref(),
            req.book.as_deref(),
            &self.discovery,
        )?;
        let opts_strings: Vec<String> = options.iter().map(|(k, v)| format!("{k}={v}")).collect();

        // Drop any previous game's engine process first (its `Drop` sends
        // `quit`) before spawning the new one.
        self.active = None;

        let mut agent =
            engine::spawn(&self.engine_cmd, &[], &opts_strings, self.engine_timeout_ms)?;
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| agent.new_game(&rs)))
            .map_err(|_| "el motor no respondió al iniciar la partida".to_string())?;
        let engine_name = agent.name().to_string();

        let mut game = Game::new(rs);
        let human_name = "Gonza".to_string();
        let (white_name, black_name) = match req.human_color {
            Color::White => (human_name, engine_name.clone()),
            Color::Black => (engine_name.clone(), human_name),
        };
        game.set_header("Event", "tk-play serve");
        game.set_header("White", white_name);
        game.set_header("Black", black_name);

        let clock = match req.tc {
            TimeControl::Clock { base, inc } => Some(ClockState::new(base, inc)),
            _ => None,
        };

        self.active = Some(Active {
            rs,
            game,
            human_color: req.human_color,
            tc: req.tc,
            clock,
            engine: agent,
            rival_label: rival_label(req.level, req.file.as_deref(), req.book.as_deref()),
            last_engine_move: None,
            human_turn_started: Instant::now(),
        });

        // The initial position always has White to move (`Position::initial`),
        // so the engine opens exactly when Gonza plays Black.
        if req.human_color == Color::Black {
            self.run_engine_move()?;
        }
        Ok(self.snapshot())
    }

    fn active_mut(&mut self) -> Result<&mut Active, String> {
        self.active
            .as_mut()
            .ok_or_else(|| "no hay ninguna partida en curso".to_string())
    }

    fn active(&self) -> Result<&Active, String> {
        self.active
            .as_ref()
            .ok_or_else(|| "no hay ninguna partida en curso".to_string())
    }

    /// The budget for the engine's next call, whether it is about to play a
    /// real move or is only being consulted for a [`Session::hint`]: the two
    /// use the same time control, just one plays the result and the other
    /// does not.
    fn budget_for(active: &Active, mover: Color) -> Budget {
        let pos = *active.game.position();
        match (active.tc, active.clock.as_ref()) {
            (TimeControl::MoveTime { per_move, .. }, _) => Budget::time(per_move),
            (TimeControl::Clock { .. }, Some(c)) => c.budget(
                mover,
                pos.stones_on_board(&active.rs),
                active.rs.total_stones(),
            ),
            (TimeControl::Clock { .. }, None) => {
                unreachable!("a Clock time control always carries a ClockState")
            }
            (TimeControl::Nodes(n), _) => Budget::nodes(n),
            (TimeControl::Depth(d), _) => Budget::depth(d),
        }
    }

    /// Asks the engine to move in the current position and plays it.
    ///
    /// On a timeout, adjudicates the game to Gonza instead of playing
    /// anything. On a crashed/unresponsive engine, the game is abandoned
    /// (the caller must start a new one).
    fn run_engine_move(&mut self) -> Result<(), String> {
        let active = self.active_mut()?;
        let pos = *active.game.position();
        let mover = pos.side();
        let budget = Self::budget_for(active, mover);

        let start = Instant::now();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            active.engine.choose(&pos, budget)
        }));
        let elapsed = start.elapsed();
        let report = match outcome {
            Ok(r) => r,
            Err(_) => {
                self.active = None;
                return Err(
                    "el motor ha fallado o no responde; empieza una partida nueva".to_string(),
                );
            }
        };

        let active = self.active_mut()?;
        let timed_out = match (active.tc, active.clock.as_mut()) {
            (TimeControl::MoveTime { per_move, grace }, _) => elapsed > per_move + grace,
            (TimeControl::Clock { .. }, Some(c)) => !c.apply(mover, elapsed, DEFAULT_GRACE),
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
            return Ok(());
        }

        let notation = pos.move_to_notation(&active.rs, report.best_move);
        active
            .game
            .play(report.best_move)
            .map_err(|e| format!("el motor devolvió una jugada ilegal ({notation}): {e}"))?;
        active.last_engine_move = Some(EngineMoveInfo {
            notation,
            score_stones: report.score.stones(),
            nodes: report.nodes,
            depth: report.depth,
            time_ms: elapsed.as_millis() as u64,
        });
        active.human_turn_started = Instant::now();
        Ok(())
    }

    /// Plays Gonza's move `source` (1-based, own row), then the engine's
    /// reply if the game did not just end.
    ///
    /// # Errors
    ///
    /// A string error if there is no game in progress, it is not Gonza's
    /// turn, the move is illegal, or the engine crashes answering.
    pub fn play_human_move(&mut self, source: u8, decline: bool) -> Result<StateSnapshot, String> {
        let mut timed_out = false;
        {
            let active = self.active_mut()?;
            if active.game.position().is_terminal(&active.rs).is_some()
                || active.game.winner().is_some()
            {
                return Err("la partida ya ha terminado".to_string());
            }
            if active.game.position().side() != active.human_color {
                return Err("no es tu turno".to_string());
            }
            let elapsed = active.human_turn_started.elapsed();
            if let (TimeControl::Clock { .. }, Some(clock)) = (active.tc, active.clock.as_mut()) {
                if !clock.apply(active.human_color, elapsed, DEFAULT_GRACE) {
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
                    return Err("hoyo de origen inválido".to_string());
                }
                let m = if decline {
                    Move::declining(source - 1)
                } else {
                    Move::new(source - 1)
                };
                active
                    .game
                    .play(m)
                    .map_err(|_| "jugada ilegal".to_string())?;
            }
        }
        if timed_out {
            return Ok(self.snapshot());
        }

        let terminal = {
            let active = self.active()?;
            active.game.position().is_terminal(&active.rs).is_some()
        };
        if !terminal {
            self.run_engine_move()?;
        }
        Ok(self.snapshot())
    }

    /// Asks the engine what it would play in the current position, without
    /// playing it.
    ///
    /// # Errors
    ///
    /// A string error if there is no game in progress, the game is over, it
    /// is not Gonza's turn, or the engine crashes answering.
    pub fn hint(&mut self) -> Result<EngineMoveInfo, String> {
        let active = self.active_mut()?;
        if active.game.position().is_terminal(&active.rs).is_some()
            || active.game.winner().is_some()
        {
            return Err("la partida ya ha terminado".to_string());
        }
        if active.game.position().side() != active.human_color {
            return Err("no es tu turno".to_string());
        }
        let pos = *active.game.position();
        let mover = pos.side();
        let budget = Self::budget_for(active, mover);
        let start = Instant::now();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            active.engine.choose(&pos, budget)
        }));
        let elapsed = start.elapsed();
        let report = match outcome {
            Ok(r) => r,
            Err(_) => {
                self.active = None;
                return Err(
                    "el motor ha fallado o no responde; empieza una partida nueva".to_string(),
                );
            }
        };
        let notation = pos.move_to_notation(&self.active()?.rs, report.best_move);
        Ok(EngineMoveInfo {
            notation,
            score_stones: report.score.stones(),
            nodes: report.nodes,
            depth: report.depth,
            time_ms: elapsed.as_millis() as u64,
        })
    }

    /// Gonza resigns; the engine (or, in a two-human sense, the opponent)
    /// wins.
    ///
    /// # Errors
    ///
    /// A string error if there is no game in progress.
    pub fn resign(&mut self) -> Result<StateSnapshot, String> {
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
    /// # Errors
    ///
    /// A string error if there is no game in progress, or if the game's
    /// headers are somehow invalid for `to_tkn` (should not happen: this
    /// module always sets `Event`/`White`/`Black`).
    pub fn save_tkn(&self) -> Result<String, String> {
        let active = self.active()?;
        active
            .game
            .to_tkn(&tk_core::TknWriteOptions::default())
            .map_err(|e| e.to_string())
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
                legal_moves: Vec::new(),
                terminal: false,
                termination: None,
                winner: None,
                score: (0, 0),
                history: Vec::new(),
                last_engine_move: None,
                clock_ms: None,
            };
        };

        let rs = active.rs;
        let pos = *active.game.position();
        let p = rs.pits_per_side as usize;
        let white_pits: Vec<u8> = (0..p).map(|i| pos.row_pit(&rs, Color::White, i)).collect();
        let black_pits: Vec<u8> = (0..p).map(|i| pos.row_pit(&rs, Color::Black, i)).collect();

        let mut tuzdiks = Vec::new();
        for owner in [Color::White, Color::Black] {
            if let Some(pit) = pos.tuzdik_index(&rs, owner) {
                tuzdiks.push(TuzdikInfo { owner, pit });
            }
        }

        let outcome = pos.is_terminal(&rs);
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
            white_pits,
            black_pits,
            white_kazan: pos.kazan(Color::White),
            black_kazan: pos.kazan(Color::Black),
            tuzdiks,
            side: pos.side(),
            ply: pos.ply(),
            human_color: active.human_color,
            engine_name: active.engine.name().to_string(),
            rival_label: active.rival_label.clone(),
            legal_moves,
            terminal,
            termination,
            winner,
            score,
            history: history_notations(&rs, &active.game),
            last_engine_move: active.last_engine_move.clone(),
            clock_ms,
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

/// A small non-cryptographic randomiser for temp-dir names in tests, so
/// parallel test runs never collide (`std::process::id()` alone is
/// constant across a run's own several tests).
#[cfg(test)]
fn rand_suffix() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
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
        root.touch("experiments/nets/kazakh/az-test.onnx");
        root.touch("experiments/nets/kazakh/nnue-test.safetensors");
        root.mkdir("experiments/tablebases/kazakh/0");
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

            pub fn touch(&self, rel: &str) {
                let path = self.0.join(rel);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, b"").unwrap();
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
            RivalLevel::Net,
            Some("does-not-exist"),
            None,
            &d,
        )
        .unwrap_err();
        assert!(err.contains("no está entre los ficheros"), "{err}");
    }

    #[test]
    fn build_options_accepts_a_discovered_net_and_book() {
        let (root, d) = discovery_with_kazakh_net();
        let files = d.for_ruleset("kazakh").unwrap().clone();
        let opts = build_options(
            root.path(),
            "kazakh",
            &files,
            RivalLevel::Net,
            Some("az-test"),
            Some("test-book"),
            &d,
        )
        .unwrap();
        assert!(opts.iter().any(|(k, _)| k == "NetFile"));
        assert!(opts.iter().any(|(k, _)| k == "BookFile"));
    }

    #[test]
    fn build_options_for_net_tb_requires_both_files() {
        let (root, d) = discovery_with_kazakh_net();
        let files = d.for_ruleset("kazakh").unwrap().clone();
        let opts = build_options(
            root.path(),
            "kazakh",
            &files,
            RivalLevel::NetTb,
            Some("az-test"),
            None,
            &d,
        )
        .unwrap();
        assert!(opts.iter().any(|(k, _)| k == "NetFile"));
        assert!(opts.iter().any(|(k, _)| k == "TbPath"));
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
}
