//! `tk-play play`: an interactive game between the human player and a TKP engine
//! (Fase 6 Paso 6).
//!
//! All game logic (legality, tuzdik, termination) comes from `tk-core`
//! (`Game`); all engine logic comes from `tk_protocol::ProcessAgent`. This
//! module only orchestrates the two: it never decides whether a move is
//! legal or what the engine should play.

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::time::Instant;

use tk_clock::TimeControl;
use tk_core::{Agent, Budget, Color, Game, Move, Position, Ruleset, TknWriteOptions, Winner};
use tk_protocol::ProcessAgent;

use crate::board::render;
use crate::tc::ClockState;

/// Everything `run` needs to drive one game.
pub struct PlayConfig {
    /// Rule set the game is played under.
    pub rs: Ruleset,
    /// Which colour the human player plays; the engine plays the other one.
    pub human_color: Color,
    /// Time control (only `MoveTime`/`Clock`; validated by the caller).
    pub tc: TimeControl,
    /// The human player's name, written to the `.tkn` headers.
    pub human_name: String,
    /// Where the finished game is saved, in TKN.
    pub out: PathBuf,
}

/// What the human player typed at their turn.
#[derive(Debug)]
enum HumanInput {
    /// A legal-looking move (still checked for full legality by
    /// [`Game::play`]).
    Move(Move),
    /// `resign`/`quit`: end the game now, the human player loses.
    Resign,
}

/// Parses one line the human player typed at their turn: a move in the project's
/// two-digit notation (`docs/notation.md`), or `resign`/`quit`.
///
/// Pure and side-effect free, so it is unit-tested directly instead of
/// through a real interactive session.
fn parse_human_input(pos: &Position, rs: &Ruleset, text: &str) -> Result<HumanInput, String> {
    let trimmed = text.trim();
    if trimmed.eq_ignore_ascii_case("resign") || trimmed.eq_ignore_ascii_case("quit") {
        return Ok(HumanInput::Resign);
    }
    pos.parse_move(rs, trimmed)
        .map(HumanInput::Move)
        .map_err(|e| e.to_string())
}

fn winner_of(color: Color) -> Winner {
    match color {
        Color::White => Winner::White,
        Color::Black => Winner::Black,
    }
}

fn io_err(e: io::Error) -> String {
    format!("error de E/S: {e}")
}

/// Reads one line, trimmed. `None` on EOF (Ctrl-D/Ctrl-Z).
fn read_line(input: &mut impl BufRead) -> Result<Option<String>, String> {
    let mut line = String::new();
    match input.read_line(&mut line) {
        Ok(0) => Ok(None),
        Ok(_) => Ok(Some(line.trim().to_string())),
        Err(e) => Err(io_err(e)),
    }
}

/// Plays a full game between the human player (via stdin/stdout) and `engine`, then
/// saves it as `.tkn` at `cfg.out`.
///
/// # Errors
///
/// A string error if the engine crashes or stops answering (`ProcessAgent`
/// already bounds this, see its own docs), if stdin closes before the game
/// ends, or if the finished game cannot be written to `cfg.out`.
pub fn run(cfg: PlayConfig, engine: &mut ProcessAgent) -> Result<(), String> {
    engine.new_game(&cfg.rs);

    let mut game = Game::new(cfg.rs);
    let engine_name = engine.name().to_string();
    let (white_name, black_name) = match cfg.human_color {
        Color::White => (cfg.human_name.clone(), engine_name),
        Color::Black => (engine_name, cfg.human_name.clone()),
    };
    game.set_header("Event", "tk-play");
    game.set_header("White", white_name);
    game.set_header("Black", black_name);

    let mut clock = match cfg.tc {
        TimeControl::Clock { base, inc, .. } => Some(ClockState::new(base, inc)),
        _ => None,
    };

    let stdin = io::stdin();
    let mut input = stdin.lock();
    let mut output = io::stdout();

    loop {
        let pos = *game.position();
        let rs = *game.ruleset();
        writeln!(output, "{}", render(&pos, &rs, cfg.human_color)).map_err(io_err)?;

        if game.outcome().is_some() {
            return finish(&game, &cfg, &mut output);
        }

        if pos.side() == cfg.human_color {
            if !human_turn(&mut game, &mut input, &mut output)? {
                return finish(&game, &cfg, &mut output);
            }
        } else if !engine_turn(engine, &mut game, cfg.tc, &mut clock, &mut output)? {
            return finish(&game, &cfg, &mut output);
        }
    }
}

/// Prompts the human player until a legal move (or a resignation) is entered. Returns
/// `Ok(true)` if a move was played, `Ok(false)` if the human player resigned (the game
/// is already adjudicated when this returns).
fn human_turn(
    game: &mut Game,
    input: &mut impl BufRead,
    output: &mut impl Write,
) -> Result<bool, String> {
    loop {
        write!(output, "tu jugada (o 'resign')> ").map_err(io_err)?;
        output.flush().map_err(io_err)?;
        let Some(line) = read_line(input)? else {
            return Err("entrada terminada (EOF) antes de que acabara la partida".to_string());
        };
        let pos = *game.position();
        let rs = *game.ruleset();
        match parse_human_input(&pos, &rs, &line) {
            Ok(HumanInput::Resign) => {
                game.set_adjudication(winner_of(pos.side().opponent()), "resign");
                return Ok(false);
            }
            Ok(HumanInput::Move(m)) => match game.play(m) {
                Ok(()) => return Ok(true),
                Err(e) => writeln!(output, "jugada ilegal: {e}").map_err(io_err)?,
            },
            Err(e) => writeln!(output, "no se entiende esa jugada: {e}").map_err(io_err)?,
        }
    }
}

/// Asks `engine` for its move and plays it. Returns `Ok(true)` if it played,
/// `Ok(false)` if it ran out of time (the game is already adjudicated when
/// this returns).
///
/// # Errors
///
/// A string error if the engine process crashed or stopped answering
/// (`ProcessAgent::choose` panics in that case; caught here rather than
/// unwinding out of `main`, per its own documented contract).
fn engine_turn(
    engine: &mut ProcessAgent,
    game: &mut Game,
    tc: TimeControl,
    clock: &mut Option<ClockState>,
    output: &mut impl Write,
) -> Result<bool, String> {
    let pos = *game.position();
    let history = game.history().to_vec();
    let rs = *game.ruleset();
    let mover = pos.side();

    let budget = match (tc, clock.as_ref()) {
        (TimeControl::MoveTime { per_move, .. }, _) => Budget::time(per_move),
        (TimeControl::Clock { .. }, Some(c)) => c.budget(mover),
        (TimeControl::Clock { .. }, None) => {
            unreachable!("a Clock time control always carries a ClockState")
        }
        (TimeControl::Nodes(_) | TimeControl::Depth(_), _) => {
            unreachable!("play only accepts MoveTime/Clock, validated by the caller")
        }
    };

    let start = Instant::now();
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        engine.choose(&pos, &history, budget)
    }));
    let elapsed = start.elapsed();
    let report = outcome
        .map_err(|_| "el motor ha fallado o no responde; abortando la partida".to_string())?;

    let timed_out = match (tc, clock.as_mut()) {
        (TimeControl::MoveTime { per_move, grace }, _) => elapsed > per_move + grace,
        (TimeControl::Clock { grace, .. }, Some(c)) => !c.apply(mover, elapsed, grace),
        _ => false,
    };
    if timed_out {
        game.set_adjudication(winner_of(mover.opponent()), "timeout");
        return Ok(false);
    }

    let notation = pos.move_to_notation(&rs, report.best_move);
    writeln!(
        output,
        "el motor juega {notation}  valor {}  nodos {}  profundidad {}  tiempo {} ms",
        report.score,
        report.nodes,
        report.depth,
        elapsed.as_millis()
    )
    .map_err(io_err)?;

    game.play(report.best_move)
        .map_err(|e| format!("el motor devolvió una jugada ilegal ({notation}): {e}"))?;
    Ok(true)
}

/// Prints the final result and saves the game to `cfg.out` as TKN.
fn finish(game: &Game, cfg: &PlayConfig, output: &mut impl Write) -> Result<(), String> {
    match game.winner() {
        Some(Winner::Draw) => writeln!(output, "partida terminada: empate").map_err(io_err)?,
        Some(w) if winner_of(cfg.human_color) == w => {
            writeln!(output, "partida terminada: ¡ganas tú!").map_err(io_err)?;
        }
        Some(_) => writeln!(output, "partida terminada: gana el motor").map_err(io_err)?,
        None => writeln!(output, "partida terminada sin resultado").map_err(io_err)?,
    }
    let tkn = game
        .to_tkn(&TknWriteOptions::default())
        .map_err(|e| e.to_string())?;
    std::fs::write(&cfg.out, tkn)
        .map_err(|e| format!("no se pudo escribir {}: {e}", cfg.out.display()))?;
    writeln!(output, "partida guardada en {}", cfg.out.display()).map_err(io_err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resign_and_quit_are_recognised_case_insensitively() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        assert!(matches!(
            parse_human_input(&pos, &rs, "resign"),
            Ok(HumanInput::Resign)
        ));
        assert!(matches!(
            parse_human_input(&pos, &rs, "QUIT"),
            Ok(HumanInput::Resign)
        ));
    }

    #[test]
    fn a_well_formed_legal_move_parses() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        match parse_human_input(&pos, &rs, "76") {
            Ok(HumanInput::Move(m)) => assert_eq!(m, Move::new(6)),
            other => panic!("expected a move, got {other:?}"),
        }
    }

    #[test]
    fn a_malformed_move_is_rejected_without_panicking() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        assert!(parse_human_input(&pos, &rs, "not a move").is_err());
        assert!(parse_human_input(&pos, &rs, "99").is_err());
        assert!(parse_human_input(&pos, &rs, "").is_err());
    }
}
