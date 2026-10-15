//! `tk-play`'s thin binary entry point: command-line parsing (`clap`) and
//! dispatch into the `tk-play` library crate (`src/lib.rs`), which holds all
//! the actual logic for `play`, `analyse` and `serve`.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

use tk_clock::{ClockManager, TimeControl};
use tk_core::{Color, Ruleset, RULESET_NAMES};

use tk_play::{analyse, engine, play, serve};

#[derive(Parser)]
#[command(name = "tk-play", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Play a full game against an engine.
    Play(PlayArgs),
    /// Replay a `.tkn` game, showing what the engine prefers at each move.
    Analyse(AnalyseArgs),
    /// Serve a graphical, browser-based version of `play`.
    Serve(ServeArgs),
}

#[derive(Args)]
struct ServeArgs {
    /// Path to the TKP engine binary (or command) spawned for each new game.
    #[arg(long)]
    engine: String,
    /// Port to listen on, on `127.0.0.1` only (never `0.0.0.0`: this is a
    /// local tool for one person, not a service). `0` picks a free port,
    /// printed at startup.
    #[arg(long, default_value_t = 8080)]
    port: u16,
    /// Milliseconds to wait for the engine's handshake and moves beyond its
    /// own time budget (same meaning as `play`/`analyse`'s own flag).
    #[arg(long = "timeout-ms")]
    timeout_ms: Option<u64>,
}

/// Options shared by `play` and `analyse` to reach the engine process.
#[derive(Args)]
struct EngineArgs {
    /// Path to the TKP engine binary (or command) to talk to.
    #[arg(long)]
    engine: String,
    /// Extra command-line arguments passed to the engine process.
    /// Repeatable.
    #[arg(long = "engine-arg")]
    engine_arg: Vec<String>,
    /// Engine option as `Name=Value` (e.g. `NetFile=path.safetensors`, `Hash=256`,
    /// `TbPath=...`). Repeatable.
    #[arg(long = "opt")]
    opt: Vec<String>,
    /// Milliseconds to wait for the engine beyond its own move budget, and
    /// for the handshake.
    #[arg(long = "timeout-ms")]
    timeout_ms: Option<u64>,
}

/// Which colour the human player plays in `play`.
#[derive(Clone, Copy, ValueEnum)]
enum HumanColor {
    /// The human player plays first.
    White,
    /// The human player plays second.
    Black,
}

#[derive(Args)]
struct PlayArgs {
    #[command(flatten)]
    engine: EngineArgs,
    /// Rule set the game is played under.
    #[arg(long, default_value = "kazakh")]
    ruleset: String,
    /// Time control: `movetime=<ms>[+<grace_ms>]` or
    /// `clock=<base_ms>[+<inc_ms>]`.
    #[arg(long = "tc", default_value = "movetime=2000")]
    tc: String,
    /// Which colour the human player plays.
    #[arg(long, value_enum, default_value_t = HumanColor::White)]
    color: HumanColor,
    /// The human player's name, written to the `.tkn` headers.
    #[arg(long, default_value = tk_play::HUMAN_NAME)]
    name: String,
    /// Where the finished game is saved, in TKN.
    #[arg(long)]
    out: PathBuf,
}

#[derive(Args)]
struct AnalyseArgs {
    /// Path to the `.tkn` file to analyse.
    #[arg(long)]
    tkn: PathBuf,
    #[command(flatten)]
    engine: EngineArgs,
    /// Budget given to the engine for each position: `movetime=<ms>`,
    /// `nodes=<n>` or `depth=<d>` (`clock=<base>` is accepted too, but
    /// treated as a flat `movetime=<base>` for every position, ignoring the
    /// increment: there is no running clock across independent analyses).
    #[arg(long = "tc", default_value = analyse::DEFAULT_TC)]
    tc: String,
    /// Which game to analyse (1-based), if the file has more than one.
    #[arg(long = "game")]
    game_index: Option<usize>,
    /// Analyse every game in the file, instead of just one.
    #[arg(long = "all-games")]
    all_games: bool,
    /// First ply to analyse (1-based, inclusive). Defaults to the start.
    #[arg(long)]
    from: Option<usize>,
    /// Last ply to analyse (1-based, inclusive). Defaults to the end.
    #[arg(long)]
    to: Option<usize>,
    /// Stone-value swing from which a mismatch is flagged as worth a second
    /// look.
    #[arg(long, default_value_t = 1.0)]
    threshold: f32,
    /// Also write the report to this file.
    #[arg(long)]
    out: Option<PathBuf>,
}

fn main() {
    install_panic_hook();
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Play(args) => run_play(args),
        Command::Analyse(args) => run_analyse(args),
        Command::Serve(args) => serve::run(args.engine, args.port, args.timeout_ms),
    };
    if let Err(err) = result {
        eprintln!("tk-play: {err}");
        std::process::exit(1);
    }
}

/// Replaces the default panic hook with a single concise line: `ProcessAgent`
/// reports a dead or unresponsive engine as a panic (per its own docs), and
/// this is an interactive tool, not a multi-threaded arena, so there is no
/// need for a backtrace across a dozen worker threads (same rationale as
/// `tk-arena-cli`'s own hook).
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "<non-string panic payload>".to_string()
        };
        eprintln!("tk-play: {msg}");
    }));
}

fn resolve_ruleset(name: &str) -> Result<Ruleset, String> {
    Ruleset::by_name(name).ok_or_else(|| {
        format!(
            "unknown ruleset {name:?}; try one of {}",
            RULESET_NAMES.join(", ")
        )
    })
}

/// Parses `--tc` with `tk-clock`'s parser and rejects a clock with a
/// non-default time manager: `tk-play` only implements
/// [`ClockManager::Trivial`] (`tc::ClockState::budget`).
fn parse_tc(text: &str) -> Result<TimeControl, String> {
    let tc: TimeControl = text.parse()?;
    if let TimeControl::Clock {
        white_manager,
        black_manager,
        ..
    } = tc
    {
        if white_manager != ClockManager::Trivial || black_manager != ClockManager::Trivial {
            return Err(
                "tk-play only implements the trivial clock manager: remove the \
                 ,manager=... suffix from --tc"
                    .to_string(),
            );
        }
    }
    Ok(tc)
}

fn run_play(args: PlayArgs) -> Result<(), String> {
    let rs = resolve_ruleset(&args.ruleset)?;
    let tc = parse_tc(&args.tc)?;
    if matches!(tc, TimeControl::Nodes(_) | TimeControl::Depth(_)) {
        return Err(
            "play only accepts --tc movetime=... or clock=...; use 'analyse' for nodes=/depth="
                .to_string(),
        );
    }
    let human_color = match args.color {
        HumanColor::White => Color::White,
        HumanColor::Black => Color::Black,
    };
    let mut agent = engine::spawn(
        &args.engine.engine,
        &args.engine.engine_arg,
        &args.engine.opt,
        args.engine.timeout_ms,
    )?;
    let cfg = play::PlayConfig {
        rs,
        human_color,
        tc,
        human_name: args.name,
        out: args.out,
    };
    play::run(cfg, &mut agent)
}

fn run_analyse(args: AnalyseArgs) -> Result<(), String> {
    let tc = parse_tc(&args.tc)?;
    let mut agent = engine::spawn(
        &args.engine.engine,
        &args.engine.engine_arg,
        &args.engine.opt,
        args.engine.timeout_ms,
    )?;
    let cfg = analyse::AnalyseConfig {
        tkn_path: args.tkn,
        game_index: args.game_index,
        all_games: args.all_games,
        tc,
        from: args.from,
        to: args.to,
        threshold: args.threshold,
        out: args.out,
    };
    analyse::run(&cfg, &mut agent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_tc_accepts_the_trivial_clock_and_rejects_other_managers() {
        assert!(parse_tc("movetime=500").is_ok());
        assert!(parse_tc("clock=60000+1000").is_ok());
        assert!(parse_tc("clock=60000+1000,manager=trivial").is_ok());
        let err = parse_tc("clock=60000,manager=adaptive").unwrap_err();
        assert!(err.contains("trivial clock manager"), "{err}");
        assert!(parse_tc("clock=60000,manager=trivial:adaptive").is_err());
    }
}
