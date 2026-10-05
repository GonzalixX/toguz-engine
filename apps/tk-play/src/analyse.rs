//! `tk-play analyse`: replays a `.tkn` game move by move, asking a TKP engine
//! what it prefers at every position (Fase 6 Paso 6).
//!
//! The "swing" flagged for a mismatch is the classic engine-analysis trick:
//! the engine's own value `V_i` at the position before move `i` (an estimate
//! of the best achievable margin) plus its value `V_{i+1}` at the position
//! actually reached (from the *other* side's perspective) should be about
//! zero when the played move was the best one, since an optimal move neither
//! creates nor destroys value. A positive `V_i + V_{i+1}` is exactly the
//! margin the played move handed to the opponent beyond what was
//! unavoidable. When move `i` is the last one analysed and the game actually
//! ended there, `V_{i+1}` comes from the real [`tk_core::Outcome`] instead of another
//! search: it is then exact, not an estimate.

use std::fmt::Write as _;
use std::path::PathBuf;

use tk_clock::TimeControl;
use tk_core::{Agent, AgentReport, Budget, Color, Game, Position};
use tk_protocol::ProcessAgent;

/// Default `--tc` for `analyse` (roadmap §5 keeps this at 500 ms: `analyse`
/// runs one independent search per position, not a running game, so there is
/// no clock to size it from; `movetime=500` was already the default before
/// an unbounded budget became an error, and stays the default now).
pub const DEFAULT_TC: &str = "movetime=500";

/// A one-shot [`Budget`] for `tc`, ignoring any clock bookkeeping.
///
/// Every position `analyse` looks at is an independent analysis, not a
/// running game, so a [`TimeControl::Clock`] degrades to a flat per-position
/// budget of `base` (the increment has nothing to apply to). `play` and
/// `serve` use [`crate::tc::ClockState`] instead, to track a running clock.
/// This is not [`TimeControl::budget`], which divides `base` for a reference
/// per-move share.
#[must_use]
fn flat_budget(tc: TimeControl) -> Budget {
    match tc {
        TimeControl::MoveTime { per_move, .. } => Budget::time(per_move),
        TimeControl::Clock { base, .. } => Budget::time(base),
        TimeControl::Nodes(n) => Budget::nodes(n),
        TimeControl::Depth(d) => Budget::depth(d),
    }
}

/// Everything `run` needs to analyse one or more games out of a `.tkn` file.
pub struct AnalyseConfig {
    /// Path to the `.tkn` file.
    pub tkn_path: PathBuf,
    /// Which game to analyse (1-based), if the file has more than one.
    /// Ignored when `all_games` is set. Defaults to the first game.
    pub game_index: Option<usize>,
    /// Analyse every game in the file, instead of just one.
    pub all_games: bool,
    /// Budget given to the engine at every position.
    pub tc: TimeControl,
    /// First ply to analyse (1-based, inclusive). Defaults to the start.
    pub from: Option<usize>,
    /// Last ply to analyse (1-based, inclusive). Defaults to the end.
    pub to: Option<usize>,
    /// Stone-value swing from which a mismatch is flagged as worth a second
    /// look.
    pub threshold: f32,
    /// Also write the report to this file (it is always printed to stdout).
    pub out: Option<PathBuf>,
}

/// Reads `cfg.tkn_path`, analyses the selected game(s) with `engine`, prints
/// the report to stdout and, if `cfg.out` is set, writes it there too.
///
/// # Errors
///
/// A string error if the file cannot be read or parsed, if `--game`/
/// `--from`/`--to` is out of range, or if the engine crashes or stops
/// answering mid-analysis.
pub fn run(cfg: &AnalyseConfig, engine: &mut ProcessAgent) -> Result<(), String> {
    let text = std::fs::read_to_string(&cfg.tkn_path)
        .map_err(|e| format!("no se pudo leer {}: {e}", cfg.tkn_path.display()))?;
    let games = Game::from_tkn_all(&text)
        .map_err(|e| format!("{} no es un TKN válido: {e}", cfg.tkn_path.display()))?;
    if games.is_empty() {
        return Err(format!(
            "{} no contiene ninguna partida",
            cfg.tkn_path.display()
        ));
    }

    let indices: Vec<usize> = if cfg.all_games {
        (0..games.len()).collect()
    } else {
        let idx = cfg.game_index.unwrap_or(1);
        if idx == 0 || idx > games.len() {
            return Err(format!(
                "--game {idx} fuera de rango: el fichero tiene {} partida(s)",
                games.len()
            ));
        }
        vec![idx - 1]
    };

    let mut report = String::new();
    let mut total_flagged = 0usize;
    for &gi in &indices {
        let game = &games[gi];
        if games.len() > 1 {
            let _ = writeln!(report, "== partida {} de {} ==", gi + 1, games.len());
        }
        engine.new_game(game.ruleset());
        total_flagged += analyse_one_game(game, engine, cfg, &mut report)?;
    }

    print!("{report}");
    if let Some(path) = &cfg.out {
        std::fs::write(path, &report)
            .map_err(|e| format!("no se pudo escribir {}: {e}", path.display()))?;
    }
    if total_flagged > 0 {
        eprintln!("{total_flagged} jugada(s) señalada(s) para revisar");
    }
    Ok(())
}

/// Per-ply data gathered by one pass over the game.
struct PlyInfo {
    ply: usize,
    mover: Color,
    played_notation: String,
    preferred_notation: String,
    /// Engine value at the position *before* this move, in stones, from
    /// `mover`'s perspective.
    value: f32,
    matches_preferred: bool,
}

/// Analyses one game, appending human-readable lines to `report`. Returns
/// how many plies were flagged.
fn analyse_one_game(
    game: &Game,
    engine: &mut ProcessAgent,
    cfg: &AnalyseConfig,
    report: &mut String,
) -> Result<usize, String> {
    let rs = *game.ruleset();
    let moves = game.moves();
    let total = moves.len();
    if total == 0 {
        let _ = writeln!(report, "(la partida no tiene jugadas)");
        return Ok(0);
    }

    let from = cfg.from.unwrap_or(1);
    let to = cfg.to.unwrap_or(total);
    if from == 0 {
        return Err("--from debe ser >= 1".to_string());
    }
    if to > total {
        return Err(format!(
            "--to {to} está más allá del final de la partida ({total} jugadas)"
        ));
    }
    if from > to {
        return Err(format!("--from {from} es mayor que --to {to}"));
    }

    // A bare `Position`, not a `Game`: `ProcessAgent::choose` drops its own
    // `history` argument on the floor and always sends a bare TK-FEN with no
    // `moves` (ADR 0023 addendum "`ProcessAgent` cannot forward history"),
    // so a `Game` replay here would only ever compute a history nothing
    // downstream reads. `choose` below is always given `&[]`, honestly
    // rather than pretending otherwise.
    let mut pos = *game.start();
    for &m in &moves[..from - 1] {
        pos.make_move(&rs, m);
    }

    let budget = flat_budget(cfg.tc);
    let mut infos: Vec<PlyInfo> = Vec::with_capacity(to - from + 1);
    for ply in from..=to {
        let played = moves[ply - 1];
        let mover = pos.side();
        let played_notation = pos.move_to_notation(&rs, played);

        let report_here = choose(engine, &pos, &[], budget)?;
        let preferred_notation = pos.move_to_notation(&rs, report_here.best_move);

        infos.push(PlyInfo {
            ply,
            mover,
            played_notation,
            preferred_notation,
            value: report_here.score.stones(),
            matches_preferred: played == report_here.best_move,
        });
        pos.make_move(&rs, played);
    }

    // The value of the position reached after the last analysed move, used
    // as `V_{i+1}` for that move's swing. Exact (from the real outcome) if
    // the game actually ended there; otherwise one more search.
    let final_value = match pos.is_terminal(&rs) {
        Some(outcome) => {
            let margin = f32::from(outcome.margin());
            if pos.side() == Color::White {
                margin
            } else {
                -margin
            }
        }
        None => choose(engine, &pos, &[], budget)?.score.stones(),
    };

    let mut flagged = 0usize;
    for (i, info) in infos.iter().enumerate() {
        let next_value = infos.get(i + 1).map_or(final_value, |n| n.value);
        let swing = info.value + next_value;
        let flag = !info.matches_preferred && swing >= cfg.threshold;
        if flag {
            flagged += 1;
        }
        let _ = writeln!(
            report,
            "{:>4}. {:<5} juega {:<4} (motor prefiere {:<4} valor {:+.2}){}",
            info.ply,
            info.mover,
            info.played_notation,
            info.preferred_notation,
            info.value,
            if flag {
                format!("  <-- revisar (swing {swing:+.2})")
            } else {
                String::new()
            }
        );
    }
    let _ = writeln!(
        report,
        "{flagged} de {} jugada(s) señalada(s) (umbral {:.2} piedras)",
        infos.len(),
        cfg.threshold
    );
    Ok(flagged)
}

/// Calls `engine.choose`, turning a crashed/unresponsive process (a panic
/// from `ProcessAgent`, per its own documented contract) into a clean error
/// instead of unwinding out of `main`. The panic's own message (e.g. a
/// [`Budget`] this engine rejects, roadmap §5) is included when it downcasts
/// to `String` or `&str`, which every panic site in `ProcessAgent` uses; a
/// panic payload of any other type (not something this codebase produces
/// itself) falls back to a generic message instead of losing the error
/// entirely.
fn choose(
    engine: &mut ProcessAgent,
    pos: &Position,
    history: &[u64],
    budget: Budget,
) -> Result<AgentReport, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        engine.choose(pos, history, budget)
    }))
    .map_err(|payload| {
        let text = payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_string()));
        match text {
            Some(text) => format!("el motor ha fallado durante el análisis: {text}"),
            None => "el motor ha fallado o no responde durante el análisis".to_string(),
        }
    })
}
