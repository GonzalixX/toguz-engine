//! Command-line utilities for Toguz Korgooly: perft, notation conversion,
//! and analysis helpers.

use clap::{Parser, Subcommand};
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tk_core::perft::{perft, perft_stats, PerftStats};
use tk_core::{Budget, Game, Position, Ruleset, Score, TknWriteOptions, RULESET_NAMES};
use tk_eval::Weights;
use tk_search::{Iteration, Options as SearchOptions, Searcher};

#[derive(Parser)]
#[command(name = "tk-tools", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print the crate version.
    Version,
    /// Enumerate the game tree from the initial position, one depth at a time.
    Perft {
        /// Rule set to play by.
        #[arg(long, default_value = "kazakh")]
        ruleset: String,
        /// Deepest ply count to enumerate.
        #[arg(long, short)]
        depth: u32,
        /// Also report the games that finish within the deepest enumeration:
        /// how many end at each ply and with which final scores.
        #[arg(long)]
        stats: bool,
        /// Only run the deepest enumeration, skipping the shallower ones.
        #[arg(long)]
        final_only: bool,
    },
    /// Read a TK-FEN string, print the board and its legal moves.
    Tkfen {
        /// The TK-FEN string (quote it: it contains spaces).
        tkfen: String,
        /// Rule set to interpret it under.
        #[arg(long, default_value = "kazakh")]
        ruleset: String,
    },
    /// TKN (whole-game notation) utilities.
    Tkn {
        #[command(subcommand)]
        action: TknCommand,
    },
    /// Search a position to a proven exact value, if the budget allows it
    /// (Fase 2, D9): a single iterative-deepening run in proof mode, reporting
    /// as soon as a completed iteration evaluated no static leaf (every line
    /// ended in a terminal position, so the root score is game-theoretically
    /// exact).
    Solve {
        /// Rule set to play by.
        #[arg(long, default_value = "kazakh")]
        ruleset: String,
        /// The position to solve, as TK-FEN (quote it: it contains spaces).
        /// Defaults to the initial position of the rule set.
        #[arg(long)]
        tkfen: Option<String>,
        /// Transposition table size in MB.
        #[arg(long, default_value_t = 1024)]
        hash: usize,
        /// Deepest ply the search may reach.
        #[arg(long, default_value_t = 126)]
        max_depth: u8,
        /// Wall-clock budget, in seconds. Unlimited if omitted. The search
        /// never starts a new iteration once it has already spent more than
        /// half of this budget, since the next iteration typically costs
        /// several times as much as the last one.
        #[arg(long)]
        time_limit_secs: Option<u64>,
        /// Write a JSON report to this path.
        #[arg(long)]
        json: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum TknCommand {
    /// Parse a TKN file, validate every move against the rule engine, and
    /// reprint it. Exits with status 1 if it does not parse or validate.
    Check {
        /// Path to the `.tkn` file.
        file: PathBuf,
        /// Only report the number of games; do not reprint them.
        #[arg(short, long)]
        quiet: bool,
    },
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Command::Version => println!("tk-tools {}", env!("CARGO_PKG_VERSION")),
        Command::Perft {
            ruleset,
            depth,
            stats,
            final_only,
        } => {
            let Some(rs) = Ruleset::by_name(&ruleset) else {
                eprintln!(
                    "unknown ruleset {ruleset:?}; try one of {}",
                    RULESET_NAMES.join(", ")
                );
                std::process::exit(2);
            };
            run_perft(&rs, &ruleset, depth, stats, final_only);
        }
        Command::Tkfen { tkfen, ruleset } => {
            let Some(rs) = Ruleset::by_name(&ruleset) else {
                eprintln!(
                    "unknown ruleset {ruleset:?}; try one of {}",
                    RULESET_NAMES.join(", ")
                );
                std::process::exit(2);
            };
            run_tkfen(&rs, &tkfen);
        }
        Command::Tkn {
            action: TknCommand::Check { file, quiet },
        } => run_tkn_check(&file, quiet),
        Command::Solve {
            ruleset,
            tkfen,
            hash,
            max_depth,
            time_limit_secs,
            json,
        } => {
            let Some(rs) = Ruleset::by_name(&ruleset) else {
                eprintln!(
                    "unknown ruleset {ruleset:?}; try one of {}",
                    RULESET_NAMES.join(", ")
                );
                std::process::exit(2);
            };
            run_solve(
                &rs,
                &ruleset,
                tkfen.as_deref(),
                hash,
                max_depth,
                time_limit_secs,
                json.as_deref(),
            );
        }
    }
}

/// Prints the board a TK-FEN string describes, then every legal move in it
/// with its two-digit notation.
fn run_tkfen(rs: &Ruleset, tkfen: &str) {
    let pos = match Position::from_tkfen(rs, tkfen) {
        Ok(pos) => pos,
        Err(err) => {
            eprintln!("invalid TK-FEN: {err}");
            std::process::exit(1);
        }
    };
    println!("{}", pos.display(rs));
    println!();
    let moves = pos.legal_move_list(rs);
    println!("{} legal move(s):", moves.len());
    for m in moves.iter() {
        println!("  {}", pos.move_to_notation(rs, *m));
    }
}

/// Parses `file` as TKN (possibly containing several games back to back,
/// `Game::from_tkn_all`), validating every move against the rule engine,
/// and reprints each game canonically. Exits with status 1 on any parse
/// error, reporting which game (1-based) failed.
fn run_tkn_check(file: &PathBuf, quiet: bool) {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("cannot read {}: {err}", file.display());
            std::process::exit(1);
        }
    };
    let games = match Game::from_tkn_all(&text) {
        Ok(games) => games,
        Err(err) => {
            eprintln!("game {}: invalid TKN: {err}", failing_game_index(&text));
            std::process::exit(1);
        }
    };
    for (i, game) in games.iter().enumerate() {
        if quiet {
            continue;
        }
        match game.to_tkn(&TknWriteOptions::default()) {
            Ok(reprinted) => print!("{reprinted}"),
            Err(err) => {
                eprintln!(
                    "game {}: parsed correctly but could not reprint it: {err}",
                    i + 1
                );
                std::process::exit(1);
            }
        }
    }
    eprintln!("{} games OK", games.len());
}

/// Splits `text` into per-game chunks using the same rule as
/// `Game::from_tkn_all` (a new game starts on a `[` line once movetext has
/// been seen), then returns the 1-based index of the first chunk that does
/// not parse on its own. Used only to enrich the error message, since
/// `Game::from_tkn_all` itself does not report which game failed.
fn failing_game_index(text: &str) -> usize {
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut seen_movetext = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && seen_movetext {
            chunks.push(std::mem::take(&mut current));
            seen_movetext = false;
        }
        if !trimmed.is_empty() && !trimmed.starts_with('[') {
            seen_movetext = true;
        }
        current.push_str(line);
        current.push('\n');
    }
    if !current.trim().is_empty() {
        chunks.push(current);
    }
    chunks
        .iter()
        .position(|chunk| Game::from_tkn(chunk).is_err())
        .map_or(chunks.len(), |i| i + 1)
}

/// Enumerates depths `1..=depth` (or only `depth`), printing one row each.
fn run_perft(rs: &Ruleset, name: &str, depth: u32, want_stats: bool, final_only: bool) {
    let root = Position::initial(rs);
    println!(
        "perft from the initial position of {name} ({} pits per side, {} stones), {} threads",
        rs.pits_per_side,
        rs.total_stones(),
        rayon::current_num_threads()
    );
    println!(
        "{:>5} {:>16} {:>12} {:>16}",
        "depth", "leaves", "time", "nodes/s"
    );

    let first = if final_only { depth } else { 1 };
    for d in first..=depth {
        let collect = want_stats && d == depth;
        let started = Instant::now();
        let stats = if collect {
            Some(parallel_perft_stats(&root, rs, d))
        } else {
            None
        };
        let leaves = match &stats {
            Some(s) => s.leaves,
            None => parallel_perft(&root, rs, d),
        };
        let elapsed = started.elapsed();
        println!(
            "{d:>5} {leaves:>16} {:>12} {:>16}",
            format!("{:.3}s", elapsed.as_secs_f64()),
            rate(leaves, elapsed)
        );
        if let Some(stats) = stats {
            report_stats(&stats);
        }
    }
}

/// Leaves per second, or `-` when the run was too short to measure.
fn rate(leaves: u64, elapsed: Duration) -> String {
    let seconds = elapsed.as_secs_f64();
    if seconds <= 0.0 {
        return "-".to_string();
    }
    format!("{:.0}", leaves as f64 / seconds)
}

fn report_stats(stats: &PerftStats) {
    println!("  positions visited: {}", stats.nodes);
    println!("  games finished:    {}", stats.games_ended());
    for (ply, count) in stats.games_ended_at_ply.iter().enumerate() {
        if *count != 0 {
            println!("    ending at ply {ply:>2}: {count}");
        }
    }
    println!("  final scores of the finished games:");
    for ((white, black), count) in &stats.final_scores {
        println!("    {white:>3}:{black:<3} {count}");
    }
}

/// Splits the tree at ply 2 and shares the subtrees out with rayon.
fn parallel_perft(root: &Position, rs: &Ruleset, depth: u32) -> u64 {
    if depth < 2 {
        return perft(root, rs, depth);
    }
    let mut discarded = PerftStats::default();
    let nodes = ply2_nodes(root, rs, &mut discarded);
    nodes.par_iter().map(|p| perft(p, rs, depth - 2)).sum()
}

/// Same split, merging the histograms the workers collect.
fn parallel_perft_stats(root: &Position, rs: &Ruleset, depth: u32) -> PerftStats {
    if depth < 2 {
        return perft_stats(root, rs, depth);
    }
    let mut merged = PerftStats::default();
    let nodes = ply2_nodes(root, rs, &mut merged);
    let partials: Vec<PerftStats> = nodes
        .par_iter()
        .map(|p| perft_stats(p, rs, depth - 2))
        .collect();
    for partial in &partials {
        merged.merge(partial);
    }
    merged
}

/// Solves `tkfen` (or the initial position of `rs` when absent) with a
/// single iterative-deepening run in proof mode, printing one line per
/// completed iteration and, when the search proves a value or exhausts its
/// budget, a final `solved:` / `unsolved:` line. Writes a JSON report to
/// `json` when given.
#[allow(clippy::too_many_arguments)]
fn run_solve(
    rs: &Ruleset,
    ruleset_name: &str,
    tkfen: Option<&str>,
    hash: usize,
    max_depth: u8,
    time_limit_secs: Option<u64>,
    json: Option<&Path>,
) {
    let root = match tkfen {
        Some(text) => match Position::from_tkfen(rs, text) {
            Ok(pos) => pos,
            Err(err) => {
                eprintln!("invalid TK-FEN: {err}");
                std::process::exit(1);
            }
        },
        None => Position::initial(rs),
    };
    if root.is_terminal(rs).is_some() {
        eprintln!("position is already terminal, nothing to solve");
        std::process::exit(1);
    }
    let tkfen_string = root.to_tkfen(rs);

    let opts = SearchOptions {
        hash_mb: hash,
        prove: true,
        extend_capture: 0,
        // Proof mode wants an exact score, not a fast approximate one: a
        // full window never re-searches because of a failed aspiration
        // guess (plan D9).
        aspiration: false,
        ..SearchOptions::default()
    };
    let mut searcher = Searcher::new(Weights::default(), opts);
    let stop = searcher.stop_flag();

    let mut solved_iter: Option<Iteration> = None;
    let mut last_iter: Option<Iteration> = None;
    let budget = Budget {
        depth: Some(max_depth),
        time: time_limit_secs.map(Duration::from_secs),
        nodes: None,
    };

    let report = searcher.search(&root, rs, budget, &mut |it: &Iteration| {
        print_solve_iteration(rs, &root, it);
        last_iter = Some(it.clone());
        if solved_iter.is_none() && it.depth >= 1 && it.evals == 0 {
            solved_iter = Some(it.clone());
            stop.store(true, Ordering::Relaxed);
        }
    });

    let pv_notation = pv_to_notation(rs, &root, &report.pv);

    let solved = solved_iter.is_some();
    let (value, depth, nodes, evals, time_ms) = match &solved_iter {
        Some(it) => (
            it.score,
            it.depth,
            it.nodes,
            it.evals,
            it.elapsed.as_millis(),
        ),
        None => {
            let (depth, evals, time_ms) = match &last_iter {
                Some(it) => (it.depth, it.evals, it.elapsed.as_millis()),
                None => (report.depth, searcher.stats().evals, 0),
            };
            (report.score, depth, report.nodes, evals, time_ms)
        }
    };

    if let Some(it) = &solved_iter {
        println!(
            "solved: value {} ({}) depth {} nodes {} time {:.3}s",
            it.score,
            root.side(),
            it.depth,
            it.nodes,
            it.elapsed.as_secs_f64()
        );
    } else {
        println!(
            "unsolved: best guess {} at depth {} (evals {})",
            report.score, depth, evals
        );
    }

    if let Some(path) = json {
        if let Err(err) = write_json_report(
            path,
            ruleset_name,
            &tkfen_string,
            solved,
            value,
            depth,
            nodes,
            evals,
            time_ms,
            hash,
            &pv_notation,
        ) {
            eprintln!("cannot write {}: {err}", path.display());
            std::process::exit(1);
        }
    }
}

/// Prints one `depth ...` line for a completed iteration.
fn print_solve_iteration(rs: &Ruleset, root: &Position, it: &Iteration) {
    let elapsed = it.elapsed.as_secs_f64();
    let nps = if elapsed > 0.0 {
        (it.nodes as f64 / elapsed) as u64
    } else {
        0
    };
    let pv = pv_to_notation(rs, root, &it.pv);
    println!(
        "depth {} score {} nodes {} evals {} time {:.3}s nps {} pv {}",
        it.depth,
        it.score,
        it.nodes,
        it.evals,
        elapsed,
        nps,
        pv.join(" ")
    );
}

/// Renders `moves`, played one after another from `root`, in move notation.
fn pv_to_notation(rs: &Ruleset, root: &Position, moves: &[tk_core::Move]) -> Vec<String> {
    let mut pos = *root;
    let mut out = Vec::with_capacity(moves.len());
    for &m in moves {
        if pos.is_terminal(rs).is_some() {
            break;
        }
        out.push(pos.move_to_notation(rs, m));
        pos.make_move(rs, m);
    }
    out
}

/// Escapes `s` for embedding in a JSON string literal.
fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Writes the flat, hand-rolled JSON report `tk-tools solve --json` produces.
#[allow(clippy::too_many_arguments)]
fn write_json_report(
    path: &Path,
    ruleset: &str,
    tkfen: &str,
    solved: bool,
    value: Score,
    depth: u8,
    nodes: u64,
    evals: u64,
    time_ms: u128,
    hash_mb: usize,
    pv: &[String],
) -> std::io::Result<()> {
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str(&format!("  \"ruleset\": \"{}\",\n", json_escape(ruleset)));
    out.push_str(&format!("  \"tkfen\": \"{}\",\n", json_escape(tkfen)));
    out.push_str(&format!("  \"solved\": {solved},\n"));
    out.push_str(&format!("  \"value\": {},\n", value.raw()));
    out.push_str(&format!("  \"value_stones\": {},\n", value.stones()));
    out.push_str(&format!("  \"depth\": {depth},\n"));
    out.push_str(&format!("  \"nodes\": {nodes},\n"));
    out.push_str(&format!("  \"evals\": {evals},\n"));
    out.push_str(&format!("  \"time_ms\": {time_ms},\n"));
    out.push_str(&format!("  \"hash_mb\": {hash_mb},\n"));
    out.push_str("  \"pv\": [");
    if pv.is_empty() {
        out.push(']');
    } else {
        out.push('\n');
        for (i, mv) in pv.iter().enumerate() {
            out.push_str(&format!("    \"{}\"", json_escape(mv)));
            if i + 1 != pv.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  ]");
    }
    out.push_str(",\n");
    out.push_str(&format!(
        "  \"commit\": \"{}\"\n",
        json_escape(&git_commit())
    ));
    out.push_str("}\n");
    std::fs::write(path, out)
}

/// The short hash of the current commit (`git rev-parse --short HEAD`), or
/// an empty string if `git` is not available or the working directory is
/// not a repository.
fn git_commit() -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// Every position two plies below `root`.
///
/// Games that end at ply 1 have no children and are recorded in `stats` here;
/// the ply-2 nodes themselves are counted by the worker that expands them.
fn ply2_nodes(root: &Position, rs: &Ruleset, stats: &mut PerftStats) -> Vec<Position> {
    let mut out = Vec::new();
    stats.nodes += 1;
    if let Some(outcome) = root.is_terminal(rs) {
        stats.record_end(root.ply() as usize, &outcome);
        return out;
    }
    let mut first = *root;
    for m in root.legal_move_list(rs).iter() {
        let undo = first.make_move(rs, *m);
        stats.nodes += 1;
        if let Some(outcome) = first.is_terminal(rs) {
            stats.record_end(first.ply() as usize, &outcome);
        } else {
            let mut second = first;
            for reply in first.legal_move_list(rs).iter() {
                let undo2 = second.make_move(rs, *reply);
                out.push(second);
                second.unmake_move(undo2);
            }
        }
        first.unmake_move(undo);
    }
    out
}
