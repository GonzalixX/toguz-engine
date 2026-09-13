//! Command-line launcher for the Fase 1 arena: `match`, `round-robin` and
//! `gauntlet` tournaments over the baseline agents (ADR 0010).

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use clap::{Args, Parser, Subcommand};

use tk_agents::AgentSpec;
use tk_arena::stats::Sprt;
use tk_arena::{
    random_openings, run as run_tournament, summary_table, to_json, to_tkn, MatchConfig, Progress,
    ProgressFn, ReportConfig, TimeControl, Tournament,
};
use tk_core::{Ruleset, RULESET_NAMES};

#[derive(Parser)]
#[command(name = "tk-arena-cli", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Play one pairing between exactly two agents.
    Match(CommonArgs),
    /// Play every unordered pairing among a group of agents.
    RoundRobin(CommonArgs),
    /// Play one agent (the challenger, given first) against every member of
    /// a panel.
    Gauntlet(CommonArgs),
}

/// Options shared by every subcommand (ADR 0010).
#[derive(Args)]
struct CommonArgs {
    /// An agent specification, e.g. `random:seed=7`, `greedy-capture`, or an
    /// external TKP engine: `tkp:cmd=path/to/engine,Hash=16` (`args=a;b` for
    /// command-line arguments, `timeout=ms` for the per-response deadline;
    /// any other key is sent to the engine as a `setoption`, ADR 0013).
    /// Repeatable.
    #[arg(long = "agent", required = true)]
    agent: Vec<String>,
    /// Rule set every game is played under.
    #[arg(long, default_value = "kazakh")]
    ruleset: String,
    /// Number of opening pairs per pairing (each opening is played twice,
    /// with swapped colours).
    #[arg(long, default_value_t = 100)]
    pairs: usize,
    /// Number of half-moves in each random opening.
    #[arg(long = "opening-plies", default_value_t = 4)]
    opening_plies: usize,
    /// Base seed pairs derive their own seeds from.
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Number of worker threads. Defaults to the number of available cores.
    #[arg(long)]
    threads: Option<usize>,
    /// Time control: `movetime=<ms>[+<grace_ms>]`, `nodes=<n>`, `depth=<d>`,
    /// `unlimited` or `clock=<base_ms>[+<inc_ms>]` (Fischer clock: each
    /// player starts with `base_ms` for the whole game and gains `inc_ms`
    /// after each of their own moves).
    #[arg(long = "tc", default_value = "depth=1")]
    tc: String,
    /// Stop each pairing as soon as an SPRT decision is reached.
    #[arg(long)]
    sprt: bool,
    /// SPRT null hypothesis, in Elo.
    #[arg(long, default_value_t = 0.0)]
    elo0: f64,
    /// SPRT alternative hypothesis, in Elo.
    #[arg(long, default_value_t = 5.0)]
    elo1: f64,
    /// SPRT type I error rate.
    #[arg(long, default_value_t = 0.05)]
    alpha: f64,
    /// SPRT type II error rate.
    #[arg(long, default_value_t = 0.05)]
    beta: f64,
    /// Minimum number of pairs before the SPRT can decide H0 or H1 (guards
    /// against the LLR approximation exploding on tiny samples).
    #[arg(long = "sprt-min-pairs", default_value_t = 200)]
    sprt_min_pairs: u64,
    /// The `Event` header written on every game.
    #[arg(long, default_value = "tk-arena")]
    event: String,
    /// Base name of the report files to write, if given (`<name>.json` and
    /// `<name>.tkn` inside `--results-dir`).
    #[arg(long)]
    out: Option<String>,
    /// Directory the report files are written into.
    #[arg(long = "results-dir", default_value = "experiments/results")]
    results_dir: String,
    /// Suppress progress output.
    #[arg(long)]
    quiet: bool,
}

fn main() {
    install_panic_hook();
    if let Err(err) = run() {
        eprintln!("{err}");
        std::process::exit(1);
    }
}

/// Replaces the default panic hook with a single concise line, so an agent
/// that panics repeatedly across several worker threads does not flood the
/// console with backtraces (ADR 0010 §Árbitro).
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "<non-string panic payload>".to_string()
        };
        eprintln!("agent panicked: {msg}");
    }));
}

fn parse_specs(agents: &[String]) -> Result<Vec<AgentSpec>, String> {
    agents
        .iter()
        .map(|a| AgentSpec::parse(a).map_err(|e| e.to_string()))
        .collect()
}

/// Validates the agent count for `command` and builds the [`Tournament`] it
/// describes.
fn build_tournament(command: Command) -> Result<(CommonArgs, Tournament), String> {
    match command {
        Command::Match(common) => {
            if common.agent.len() != 2 {
                return Err(format!(
                    "match requires exactly 2 --agent, got {}",
                    common.agent.len()
                ));
            }
            let specs = parse_specs(&common.agent)?;
            let t = Tournament::Match(specs[0].clone(), specs[1].clone());
            Ok((common, t))
        }
        Command::RoundRobin(common) => {
            if common.agent.len() < 2 {
                return Err(format!(
                    "round-robin requires at least 2 --agent, got {}",
                    common.agent.len()
                ));
            }
            let specs = parse_specs(&common.agent)?;
            Ok((common, Tournament::RoundRobin(specs)))
        }
        Command::Gauntlet(common) => {
            if common.agent.len() < 2 {
                return Err(format!(
                    "gauntlet requires at least 2 --agent (challenger first, then the panel), got {}",
                    common.agent.len()
                ));
            }
            let mut specs = parse_specs(&common.agent)?;
            let challenger = specs.remove(0);
            Ok((common, Tournament::Gauntlet(challenger, specs)))
        }
    }
}

/// Prints one progress line: `A vs B: 37/100 pairs  score 0.612  elo +79.3
/// [+41.2, +118.0]  llr 1.23` (the `llr` field only when SPRT is on).
fn print_progress(p: &Progress<'_>) {
    let score = p.pentanomial.score_and_variance().map_or(0.0, |(s, _)| s);
    let elo = p
        .pentanomial
        .elo()
        .map_or_else(|| "n/a".to_string(), |e| e.to_string());
    let mut line = format!(
        "{} vs {}: {}/{} pairs  score {score:.3}  elo {elo}",
        p.a, p.b, p.pairs_done, p.pairs_total
    );
    if let Some(s) = &p.sprt {
        line.push_str(&format!("  llr {:.2}", s.llr));
    }
    eprintln!("{line}");
}

/// Builds a progress callback that prints at most once per pair, throttled
/// to at most once per second (always printing the final pair of a match).
fn progress_callback(quiet: bool) -> impl Fn(&Progress<'_>) + Sync {
    let last_print: Mutex<Instant> = Mutex::new(Instant::now() - Duration::from_secs(3600));
    move |p: &Progress<'_>| {
        if quiet {
            return;
        }
        let mut last = last_print.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let is_last = p.pairs_done >= p.pairs_total;
        if !is_last && now.duration_since(*last) < Duration::from_secs(1) {
            return;
        }
        *last = now;
        drop(last);
        print_progress(p);
    }
}

fn run() -> Result<(), String> {
    let cli = Cli::parse();
    let (common, tournament) = build_tournament(cli.command)?;

    let rs = Ruleset::by_name(&common.ruleset).ok_or_else(|| {
        format!(
            "unknown ruleset {:?}; try one of {}",
            common.ruleset,
            RULESET_NAMES.join(", ")
        )
    })?;

    let tc: TimeControl = common.tc.parse()?;

    let threads = common.threads.unwrap_or_else(|| {
        std::thread::available_parallelism()
            .map(std::num::NonZeroUsize::get)
            .unwrap_or(1)
    });

    let openings = random_openings(&rs, common.opening_plies, common.pairs, common.seed);

    let sprt = common.sprt.then_some(Sprt {
        elo0: common.elo0,
        elo1: common.elo1,
        alpha: common.alpha,
        beta: common.beta,
        min_pairs: common.sprt_min_pairs,
    });

    let cfg = MatchConfig {
        rs,
        tc,
        openings,
        seed: common.seed,
        threads,
        sprt,
        event: common.event.clone(),
    };

    let callback = progress_callback(common.quiet);
    let progress_fn: ProgressFn<'_> = &callback;

    let result = run_tournament(&cfg, &tournament, Some(progress_fn)).map_err(|e| e.to_string())?;

    print!("{}", summary_table(&result));

    if let Some(name) = &common.out {
        let dir = PathBuf::from(&common.results_dir);
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("cannot create directory {}: {e}", dir.display()))?;
        let json_path = dir.join(format!("{name}.json"));
        let tkn_path = dir.join(format!("{name}.tkn"));
        let tkn_file_name = format!("{name}.tkn");

        let rc = ReportConfig {
            cfg: &cfg,
            tournament: &tournament,
            ruleset_name: &common.ruleset,
            opening_plies: common.opening_plies,
            games_file: Some(tkn_file_name.as_str()),
        };
        let json = to_json(&result, &rc);
        std::fs::write(&json_path, json)
            .map_err(|e| format!("cannot write {}: {e}", json_path.display()))?;

        let tkn = to_tkn(&result).map_err(|e| e.to_string())?;
        std::fs::write(&tkn_path, tkn)
            .map_err(|e| format!("cannot write {}: {e}", tkn_path.display()))?;

        println!("wrote {}", json_path.display());
        println!("wrote {}", tkn_path.display());
    }

    Ok(())
}
