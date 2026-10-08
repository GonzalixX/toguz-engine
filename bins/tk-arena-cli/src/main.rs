//! Command-line launcher for the Fase 1 arena: `match`, `round-robin` and
//! `gauntlet` tournaments over the baseline agents (ADR 0010).

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use clap::{Args, Parser, Subcommand};

use tk_agents::AgentSpec;
use tk_arena::stats::Sprt;
use tk_arena::{
    parse_opening_suite, random_openings, run as run_tournament, summary_table, to_json, to_tkn,
    MatchConfig, OpeningsFileInfo, Progress, ProgressFn, ReportConfig, TimeControl, Tournament,
};
use tk_core::checksum::{sha256, to_hex};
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
    /// with swapped colours). Defaults to 100 for random openings
    /// (`--opening-plies`), or to the number of openings in the file when
    /// `--openings` is given instead. With `--openings`, asking for more
    /// pairs than the file has openings is an error.
    #[arg(long)]
    pairs: Option<usize>,
    /// Number of half-moves in each random opening. Mutually exclusive with
    /// `--openings`.
    #[arg(
        long = "opening-plies",
        default_value_t = 4,
        conflicts_with = "openings"
    )]
    opening_plies: usize,
    /// A fixed opening-suite file (`tk-tools opening-suite`, roadmap 1.10)
    /// instead of `--opening-plies`'s random draws: opening `i` (1-based
    /// line among the file's non-comment, non-blank lines) is used for pair
    /// `i`, both colours, as usual. Mutually exclusive with
    /// `--opening-plies`.
    #[arg(long)]
    openings: Option<PathBuf>,
    /// Base seed pairs derive their own seeds from.
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Number of worker threads. Defaults to the number of available cores.
    #[arg(long)]
    threads: Option<usize>,
    /// Time control: `movetime=<ms>[+<grace_ms>]`, `nodes=<n>`, `depth=<d>`
    /// or `clock=<base_ms>[+<inc_ms>]` (Fischer clock: each player starts
    /// with `base_ms` for the whole game and gains `inc_ms` after each of
    /// their own moves). `unlimited` is rejected (roadmap §5): a time
    /// control that sets no limit at all is an error.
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

/// Resolves `--threads` against the number of cores the OS reports.
///
/// `None` (the flag was not given) falls back to `available`. Any `Some(n)`
/// is used verbatim, including `0` (the underlying tournament runner clamps
/// to at least one worker internally, see `run_pairing` in
/// `crates/tk-arena/src/tournament.rs`) and values above `available` (no
/// clamping: oversubscription is left to the caller).
fn effective_threads(requested: Option<usize>, available: usize) -> usize {
    requested.unwrap_or(available)
}

/// The warning printed before a clocked match that asks for more threads than
/// the machine has, or `None` when there is nothing to warn about (roadmap
/// 4.3).
///
/// The requested load is `arena_threads` concurrent games times
/// `per_game_threads` search threads each (the largest
/// [`tk_agents::search_threads`] among the agents). Only wall-clock time
/// controls (`movetime=`, `clock=`) are affected: at `nodes=`/`depth=` the
/// result does not depend on how fast each thread runs, so oversubscription
/// costs nothing but time and no warning is given. The match is never
/// refused.
fn oversubscription_warning(
    tc: &TimeControl,
    arena_threads: usize,
    per_game_threads: usize,
    available: usize,
) -> Option<String> {
    if !matches!(tc, TimeControl::MoveTime { .. } | TimeControl::Clock { .. }) {
        return None;
    }
    let per_game = per_game_threads.max(1);
    let arena = arena_threads.max(1);
    if arena.saturating_mul(per_game) <= available {
        return None;
    }
    Some(format!(
        "warning: --threads {arena} x {per_game} search threads per game = {} threads, \
         but only {available} are available; oversubscribing a clocked match \
         (movetime=/clock=) corrupts the measurement. \
         Use --threads <= {} (available threads / search threads per game), \
         or measure at --tc nodes=.",
        arena.saturating_mul(per_game),
        (available / per_game).max(1),
    ))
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

    let available = std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1);
    let threads = effective_threads(common.threads, available);

    let per_game_threads = parse_specs(&common.agent)?
        .iter()
        .map(tk_agents::search_threads)
        .max()
        .unwrap_or(1);
    if let Some(warning) = oversubscription_warning(&tc, threads, per_game_threads, available) {
        eprintln!("{warning}");
    }

    let openings_hash: Option<String>;
    let mut openings = match &common.openings {
        Some(path) => {
            let bytes =
                std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            openings_hash = Some(to_hex(&sha256(&bytes)));
            let text = String::from_utf8(bytes)
                .map_err(|e| format!("{} is not valid UTF-8: {e}", path.display()))?;
            parse_opening_suite(&rs, &text).map_err(|e| e.to_string())?
        }
        None => {
            openings_hash = None;
            random_openings(
                &rs,
                common.opening_plies,
                common.pairs.unwrap_or(100),
                common.seed,
            )
        }
    };

    if let Some(path) = &common.openings {
        let pairs = common.pairs.unwrap_or(openings.len());
        if pairs > openings.len() {
            return Err(format!(
                "--pairs {pairs} exceeds the {} opening(s) in {}",
                openings.len(),
                path.display()
            ));
        }
        openings.truncate(pairs);
    }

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
        journal: None,
    };
    // Reports are written, so the run is resumable: every finished pair goes
    // to `<results-dir>/<name>.journal[.<k>]`, replayed when the identical
    // command is run again, and deleted once the reports are on disk.
    let mut cfg = cfg;
    let mut journal_paths: Vec<PathBuf> = Vec::new();
    if let Some(name) = &common.out {
        let dir = PathBuf::from(&common.results_dir);
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("cannot create directory {}: {e}", dir.display()))?;
        let base = dir.join(format!("{name}.journal"));
        for k in 0..tournament.pairings().len() {
            let mut p = base.clone().into_os_string();
            p.push(format!(".{k}"));
            journal_paths.push(PathBuf::from(p));
        }
        cfg.journal = Some(base);
    }

    let callback = progress_callback(common.quiet);
    let progress_fn: ProgressFn<'_> = &callback;

    let result = run_tournament(&cfg, &tournament, Some(progress_fn)).map_err(|e| e.to_string())?;

    for (m, path) in result.matches.iter().zip(&journal_paths) {
        if m.resumed_pairs > 0 {
            eprintln!(
                "resumed {} pair(s) from {}",
                m.resumed_pairs,
                path.display()
            );
        }
    }
    print!("{}", summary_table(&result));

    if let Some(name) = &common.out {
        let dir = PathBuf::from(&common.results_dir);
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("cannot create directory {}: {e}", dir.display()))?;
        let json_path = dir.join(format!("{name}.json"));
        let tkn_path = dir.join(format!("{name}.tkn"));
        let tkn_file_name = format!("{name}.tkn");

        let openings_path = common.openings.as_ref().map(|p| p.display().to_string());
        let rc = ReportConfig {
            cfg: &cfg,
            tournament: &tournament,
            ruleset_name: &common.ruleset,
            opening_plies: openings_hash.is_none().then_some(common.opening_plies),
            openings_file: match (&openings_path, &openings_hash) {
                (Some(path), Some(hash)) => Some(OpeningsFileInfo {
                    path: path.as_str(),
                    sha256: hash.as_str(),
                }),
                _ => None,
            },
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

        for p in &journal_paths {
            if let Err(e) = std::fs::remove_file(p) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    eprintln!("warning: cannot delete {}: {e}", p.display());
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------- CLI parsing

    /// `match` with two `--agent`, the time control, SPRT bounds and the
    /// opening length all parse into the fields `run()` reads.
    #[test]
    fn match_parses_two_agents_and_common_options() {
        let cli = Cli::try_parse_from([
            "tk-arena-cli",
            "match",
            "--agent",
            "random",
            "--agent",
            "greedy-capture",
            "--pairs",
            "50",
            "--seed",
            "7",
            "--out",
            "my-run",
            "--tc",
            "movetime=100",
            "--sprt",
            "--elo0",
            "0",
            "--elo1",
            "20",
            "--opening-plies",
            "6",
        ])
        .expect("valid match invocation");
        let Command::Match(common) = cli.command else {
            panic!("expected Command::Match");
        };
        assert_eq!(common.agent, vec!["random", "greedy-capture"]);
        assert_eq!(common.pairs, Some(50));
        assert_eq!(common.seed, 7);
        assert_eq!(common.out.as_deref(), Some("my-run"));
        assert_eq!(common.tc, "movetime=100");
        assert!(common.sprt);
        assert_eq!(common.elo0, 0.0);
        assert_eq!(common.elo1, 20.0);
        assert_eq!(common.opening_plies, 6);
    }

    /// `gauntlet` accepts three or more `--agent` (challenger plus panel).
    #[test]
    fn gauntlet_parses_three_agents() {
        let cli = Cli::try_parse_from([
            "tk-arena-cli",
            "gauntlet",
            "--agent",
            "greedy-capture",
            "--agent",
            "random",
            "--agent",
            "greedy-eval",
        ])
        .expect("valid gauntlet invocation");
        let Command::Gauntlet(common) = cli.command else {
            panic!("expected Command::Gauntlet");
        };
        assert_eq!(common.agent.len(), 3);
    }

    /// `round-robin` parses like the other two subcommands.
    #[test]
    fn round_robin_parses() {
        let cli = Cli::try_parse_from([
            "tk-arena-cli",
            "round-robin",
            "--agent",
            "random",
            "--agent",
            "greedy-capture",
        ])
        .expect("valid round-robin invocation");
        assert!(matches!(cli.command, Command::RoundRobin(_)));
    }

    /// A single `--agent` is accepted by `clap` (the flag is merely
    /// repeatable, not bounded); the count is enforced afterwards by
    /// [`build_tournament`], not by the parser.
    #[test]
    fn single_agent_parses_but_build_tournament_rejects_match() {
        let cli = Cli::try_parse_from(["tk-arena-cli", "match", "--agent", "random"])
            .unwrap_or_else(|e| panic!("clap does not bound --agent's repetitions: {e}"));
        match build_tournament(cli.command) {
            Err(err) => assert!(err.contains("exactly 2"), "unexpected message: {err}"),
            Ok(_) => panic!("match with a single --agent should be rejected"),
        }
    }

    /// `round-robin` and `gauntlet` need at least 2 agents too.
    #[test]
    fn single_agent_build_tournament_rejects_round_robin_and_gauntlet() {
        let cli = Cli::try_parse_from(["tk-arena-cli", "round-robin", "--agent", "random"])
            .unwrap_or_else(|e| panic!("clap does not bound --agent's repetitions: {e}"));
        match build_tournament(cli.command) {
            Err(err) => assert!(err.contains("at least 2"), "unexpected message: {err}"),
            Ok(_) => panic!("round-robin with a single --agent should be rejected"),
        }

        let cli = Cli::try_parse_from(["tk-arena-cli", "gauntlet", "--agent", "random"])
            .unwrap_or_else(|e| panic!("clap does not bound --agent's repetitions: {e}"));
        match build_tournament(cli.command) {
            Err(err) => assert!(err.contains("at least 2"), "unexpected message: {err}"),
            Ok(_) => panic!("gauntlet with a single --agent should be rejected"),
        }
    }

    /// Missing `--agent` entirely is rejected by `clap` itself
    /// (`required = true`), before `build_tournament` ever runs.
    #[test]
    fn missing_agent_is_a_clap_error() {
        match Cli::try_parse_from(["tk-arena-cli", "match"]) {
            Err(err) => assert_eq!(err.kind(), clap::error::ErrorKind::MissingRequiredArgument),
            Ok(_) => panic!("--agent is required"),
        }
    }

    /// `--openings` and `--opening-plies` are mutually exclusive (roadmap
    /// 1.10): `clap` rejects the combination before `run()` ever sees it.
    #[test]
    fn openings_and_opening_plies_conflict() {
        match Cli::try_parse_from([
            "tk-arena-cli",
            "match",
            "--agent",
            "random",
            "--agent",
            "greedy-capture",
            "--openings",
            "some-suite.txt",
            "--opening-plies",
            "6",
        ]) {
            Err(err) => assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict),
            Ok(_) => panic!("--openings and --opening-plies should conflict"),
        }
    }

    /// `--openings` alone parses fine, leaving `--opening-plies` at its own
    /// default (unused once `--openings` is given, `run()`'s own concern,
    /// not `clap`'s).
    #[test]
    fn openings_alone_parses() {
        let cli = Cli::try_parse_from([
            "tk-arena-cli",
            "match",
            "--agent",
            "random",
            "--agent",
            "greedy-capture",
            "--openings",
            "some-suite.txt",
        ])
        .expect("--openings alone should parse");
        let Command::Match(common) = cli.command else {
            panic!("expected Command::Match");
        };
        assert_eq!(common.openings, Some(PathBuf::from("some-suite.txt")));
    }

    /// An unknown subcommand is rejected by `clap`.
    #[test]
    fn unknown_subcommand_is_a_clap_error() {
        match Cli::try_parse_from(["tk-arena-cli", "swiss", "--agent", "random"]) {
            Err(err) => assert_eq!(err.kind(), clap::error::ErrorKind::InvalidSubcommand),
            Ok(_) => panic!("no such subcommand"),
        }
    }

    /// `clap` happily parses `--pairs 0` (it is a plain `usize` with no
    /// range validator); nothing downstream rejects it either — the
    /// tournament would simply be scheduled with zero openings. Documented
    /// here so a future range check is a deliberate, tested decision.
    #[test]
    fn pairs_zero_is_accepted_by_clap() {
        let cli = Cli::try_parse_from([
            "tk-arena-cli",
            "match",
            "--agent",
            "random",
            "--agent",
            "greedy-capture",
            "--pairs",
            "0",
        ])
        .expect("clap does not reject --pairs 0");
        let Command::Match(common) = cli.command else {
            panic!("expected Command::Match");
        };
        assert_eq!(common.pairs, Some(0));
    }

    /// `--tc` is a plain string at the `clap` level: validation happens
    /// later, in `TimeControl::from_str`, when `run()` calls
    /// `common.tc.parse()`. So an "invalid" time control still parses fine
    /// through `clap`, and only fails once actually parsed as a
    /// `TimeControl`.
    #[test]
    fn invalid_tc_parses_through_clap_but_fails_as_a_time_control() {
        let cli = Cli::try_parse_from([
            "tk-arena-cli",
            "match",
            "--agent",
            "random",
            "--agent",
            "greedy-capture",
            "--tc",
            "not-a-time-control",
        ])
        .expect("--tc is an untyped string at the clap level");
        let Command::Match(common) = cli.command else {
            panic!("expected Command::Match");
        };
        assert_eq!(common.tc, "not-a-time-control");
        let parsed: Result<TimeControl, String> = common.tc.parse();
        assert!(parsed.is_err(), "expected a parse error, got {parsed:?}");
    }

    /// Documented defaults (`docs/cli.md`), asserted straight from the
    /// parser so a drifted default is caught here rather than only in the
    /// docs.
    #[test]
    fn documented_defaults_match_the_code() {
        let cli = Cli::try_parse_from([
            "tk-arena-cli",
            "match",
            "--agent",
            "random",
            "--agent",
            "greedy-capture",
        ])
        .expect("minimal valid match invocation");
        let Command::Match(common) = cli.command else {
            panic!("expected Command::Match");
        };
        assert_eq!(common.ruleset, "kazakh");
        // No `default_value_t` any more: `None` means "not given", resolved
        // to 100 at runtime in `run()` only when `--openings` was not given
        // either (`--openings`' own default is the number of openings in
        // the file).
        assert_eq!(common.pairs, None);
        assert_eq!(common.opening_plies, 4);
        assert_eq!(common.openings, None);
        assert_eq!(common.seed, 1);
        assert_eq!(common.threads, None);
        assert_eq!(common.tc, "depth=1");
        assert!(!common.sprt);
        assert_eq!(common.elo0, 0.0);
        assert_eq!(common.elo1, 5.0);
        assert_eq!(common.alpha, 0.05);
        assert_eq!(common.beta, 0.05);
        assert_eq!(common.sprt_min_pairs, 200);
        assert_eq!(common.event, "tk-arena");
        assert_eq!(common.out, None);
        assert_eq!(common.results_dir, "experiments/results");
        assert!(!common.quiet);
    }

    // ------------------------------------------------------ thread count

    #[test]
    fn effective_threads_defaults_to_available_when_not_requested() {
        assert_eq!(effective_threads(None, 8), 8);
        assert_eq!(effective_threads(None, 1), 1);
    }

    #[test]
    fn effective_threads_uses_the_requested_value_verbatim() {
        assert_eq!(effective_threads(Some(4), 8), 4);
    }

    /// `Some(0)` is passed through unchanged today: nothing in this binary
    /// clamps it. `crates/tk-arena::tournament::run_pairing` is the one
    /// that guards against a zero-thread pool (`cfg.threads.max(1)`).
    #[test]
    fn effective_threads_passes_through_zero_unclamped() {
        assert_eq!(effective_threads(Some(0), 8), 0);
    }

    /// A request above the available core count is honoured as-is: no
    /// clamping to `available` either.
    #[test]
    fn effective_threads_does_not_clamp_to_available() {
        assert_eq!(effective_threads(Some(64), 4), 64);
    }

    #[test]
    fn oversubscribing_a_clocked_match_warns_naming_both_numbers() {
        let tc: TimeControl = "movetime=100".parse().unwrap();
        let warning = oversubscription_warning(&tc, 4, 4, 8).expect("16 > 8 must warn");
        assert!(warning.contains("--threads 4 x 4"), "{warning}");
        assert!(warning.contains("= 16 threads"), "{warning}");
        assert!(warning.contains("only 8 are available"), "{warning}");
        assert!(warning.contains("corrupts the measurement"), "{warning}");
        assert!(warning.contains("--threads <= 2"), "{warning}");
        let clock: TimeControl = "clock=60000+1000".parse().unwrap();
        assert!(oversubscription_warning(&clock, 8, 2, 8).is_some());
    }

    #[test]
    fn no_warning_when_the_load_fits_or_the_control_is_not_wall_clock() {
        let movetime: TimeControl = "movetime=100".parse().unwrap();
        assert_eq!(oversubscription_warning(&movetime, 4, 2, 8), None);
        assert_eq!(oversubscription_warning(&movetime, 8, 1, 8), None);
        for tc in ["nodes=2000", "depth=4"] {
            let tc: TimeControl = tc.parse().unwrap();
            assert_eq!(oversubscription_warning(&tc, 64, 64, 8), None, "{tc:?}");
        }
    }

    #[test]
    fn the_suggested_arena_threads_never_drops_below_one() {
        let movetime: TimeControl = "movetime=100".parse().unwrap();
        let warning = oversubscription_warning(&movetime, 1, 16, 8).unwrap();
        assert!(warning.contains("--threads <= 1 "), "{warning}");
        assert_eq!(oversubscription_warning(&movetime, 0, 1, 8), None);
    }
}
