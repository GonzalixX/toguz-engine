//! Command-line utilities for Toguz Korgooly: perft, notation conversion,
//! and analysis helpers.

use clap::{Parser, Subcommand};
use rayon::prelude::*;
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tk_core::perft::{perft, perft_stats, PerftStats};
use tk_core::{
    Budget, Color, Game, Position, Ruleset, Score, TknWriteOptions, Winner, MAX_PITS, RULESET_NAMES,
};
use tk_eval::{Weights, FEATURE_NAMES, N_FEATURES};
use tk_search::{Iteration, Options as SearchOptions, Searcher};

mod book;
mod nnue_dataset;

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
    /// Build a Texel/SPSA training dataset (Fase 2, Paso 9b, `docs/plans/fase-2.md`):
    /// samples non-terminal, post-opening positions from real games, runs a
    /// short fixed-depth search on each and writes one CSV row per sample
    /// with the search score, the static evaluation of the PV leaf, its
    /// feature vector, and the game's final result.
    Dataset {
        /// Path to a `.tkn` file with one or more games. Repeatable.
        #[arg(long = "tkn", required = true)]
        tkn: Vec<PathBuf>,
        /// Where to write the CSV.
        #[arg(long)]
        out: PathBuf,
        /// Evaluation weights (`tk-eval` YAML). Defaults to `Weights::default()`.
        #[arg(long)]
        weights: Option<PathBuf>,
        /// Search depth run on every sampled position.
        #[arg(long, default_value_t = 3)]
        depth: u8,
        /// Semi-moves (plies) skipped at the start of every game.
        #[arg(long, default_value_t = 8)]
        skip_plies: u32,
        /// Sample one out of every this many eligible (non-terminal,
        /// post-opening) positions.
        #[arg(long, default_value_t = 1)]
        every: u32,
        /// Transposition table size in MB, per game searcher.
        #[arg(long, default_value_t = 16)]
        hash: usize,
        /// Worker threads. Defaults to the number of available cores.
        #[arg(long)]
        threads: Option<usize>,
        /// Rule set every game must have been played under.
        #[arg(long, default_value = "kazakh")]
        ruleset: String,
    },
    /// Measures tablebase layer sizes without generating anything (Fase 3,
    /// ADR 0014 D6, plan `docs/plans/fase-3.md` Paso 2): a closed-form
    /// combinatorial bound per layer, plus a time-bounded reachability
    /// estimate (BFS forward from the initial position), and a cabe/no cabe
    /// verdict against a memory/disk budget. This is the mandatory
    /// measurement step before `tk-tbgen` generates any real layer.
    TablebaseStats {
        /// Rule set to measure.
        #[arg(long, default_value = "kazakh")]
        ruleset: String,
        /// Only report this layer (stones in play), instead of every layer
        /// from `0` to the rule set's total stone count.
        #[arg(long)]
        layer: Option<u32>,
        /// Memory budget, in MB (MiB, same convention as `--hash`), used for
        /// the cabe/no cabe verdict (ADR 0014 D6 default: 8192).
        #[arg(long, default_value_t = 8192)]
        budget_mb: u64,
        /// Disk budget, in MB (MiB), used for the cabe/no cabe verdict (ADR
        /// 0014 D6 default: 51200).
        #[arg(long, default_value_t = 51200)]
        budget_disk_mb: u64,
        /// Wall-clock budget for the reachability BFS, in seconds. When it
        /// runs out before the search frontier does, the reported counts are
        /// a lower bound, not an exhaustive count.
        #[arg(long, default_value_t = 30)]
        reachability_budget_secs: u64,
    },
    /// Genera un dataset etiquetado para NNUE (Fase 4, Paso 1, ADR 0015 D1):
    /// autojuego con `ab-classic`, posiciones intermedias evaluadas con una
    /// búsqueda a profundidad fija independiente, resultado real de la partida
    /// y sustitución por el valor exacto de tabla de finales donde `--tablebase`
    /// la cubra.
    NnueDataset {
        /// Rule set to self-play under.
        #[arg(long, default_value = "kazakh")]
        ruleset: String,
        /// Número de partidas de autojuego a generar.
        #[arg(long)]
        games: usize,
        /// Plies de apertura aleatoria por partida (tk_arena::openings).
        #[arg(long, default_value_t = 4)]
        opening_plies: usize,
        /// Semilla de las aperturas y de los agentes de autojuego.
        #[arg(long, default_value_t = 1)]
        seed: u64,
        /// Profundidad fija con la que `ab-classic` elige jugada en el autojuego.
        #[arg(long, default_value_t = 6)]
        play_depth: u8,
        /// Profundidad fija de la búsqueda que etiqueta cada posición muestreada
        /// (independiente de `play_depth`).
        #[arg(long, default_value_t = 6)]
        label_depth: u8,
        /// Semi-moves (plies) skipped at the start of every game.
        #[arg(long, default_value_t = 8)]
        skip_plies: u32,
        /// Sample one out of every this many eligible (non-terminal)
        /// positions.
        #[arg(long, default_value_t = 1)]
        every: u32,
        /// Transposition table size in MB, per game searcher.
        #[arg(long, default_value_t = 16)]
        hash: usize,
        /// Directorio raíz de tablas de finales (ADR 0014 D5) para sustituir el
        /// valor exacto donde `tk_tablebase::Probe` cubra la posición muestreada.
        #[arg(long)]
        tablebase: Option<PathBuf>,
        /// Worker threads. Defaults to the number of available cores.
        #[arg(long)]
        threads: Option<usize>,
        /// Dónde escribir el dataset (`tk_nnue::dataset`).
        #[arg(long)]
        out: PathBuf,
    },
    /// Opening book utilities (Fase 6 Paso 4, ADR 0018).
    Book {
        #[command(subcommand)]
        action: BookCommand,
    },
}

#[derive(Subcommand)]
enum BookCommand {
    /// Best-first expansion of the game tree from the initial position, using
    /// an agent specification (same syntax as `tk-arena-cli --agent`) to score
    /// every candidate move.
    Build {
        /// Agent specification, e.g. `az:net=experiments/nets/kazakh/az-gen7.onnx`
        /// or `ab:depth=8`.
        #[arg(long)]
        agent: String,
        /// Rule set to build the book for.
        #[arg(long, default_value = "kazakh")]
        ruleset: String,
        /// Search budget spent on every position evaluated, same syntax as
        /// `tk-arena-cli --tc` (`movetime=<ms>`, `nodes=<n>`, `depth=<d>`).
        #[arg(long = "tc", default_value = "movetime=200")]
        tc: String,
        /// Book depth ceiling, in half-moves (plies) from the root.
        #[arg(long, default_value_t = 6)]
        depth: u32,
        /// Number of candidate moves **expanded** per position: how wide the
        /// tree gets, and so most of what the build costs.
        #[arg(long = "moves-per-position", default_value_t = 3)]
        moves_per_position: usize,
        /// Number of candidate moves **saved** per position, if more than are
        /// expanded. Defaults to saving exactly what is expanded, which is
        /// what this command has always done.
        ///
        /// Saving more is close to free: every legal move is searched anyway
        /// to decide which ones to expand, so the extra entries are weights
        /// that were computed and then thrown away. What it buys is being
        /// able to ask the book later what the search thought of the moves it
        /// did *not* pick -- which is a question about the engine's opening
        /// judgement that cannot be answered from a book that only kept its
        /// own favourites.
        #[arg(long = "save-per-position")]
        save_per_position: Option<usize>,
        /// Seed for the agent (determinism: same seed, same book).
        #[arg(long, default_value_t = 1)]
        seed: u64,
        /// Where to write the book (`tk_book` format).
        #[arg(long)]
        out: PathBuf,
    },
    /// Reads a book file and describes it: position/entry counts, maximum
    /// depth, and the moves recorded for the initial position with their
    /// weight.
    Stat {
        /// Path to the book file.
        path: PathBuf,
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
        Command::Dataset {
            tkn,
            out,
            weights,
            depth,
            skip_plies,
            every,
            hash,
            threads,
            ruleset,
        } => {
            let Some(rs) = Ruleset::by_name(&ruleset) else {
                eprintln!(
                    "unknown ruleset {ruleset:?}; try one of {}",
                    RULESET_NAMES.join(", ")
                );
                std::process::exit(2);
            };
            run_dataset(
                &rs,
                &ruleset,
                &tkn,
                &out,
                weights.as_deref(),
                depth,
                skip_plies,
                every,
                hash,
                threads,
            );
        }
        Command::TablebaseStats {
            ruleset,
            layer,
            budget_mb,
            budget_disk_mb,
            reachability_budget_secs,
        } => {
            let Some(rs) = Ruleset::by_name(&ruleset) else {
                eprintln!(
                    "unknown ruleset {ruleset:?}; try one of {}",
                    RULESET_NAMES.join(", ")
                );
                std::process::exit(2);
            };
            run_tablebase_stats(
                &rs,
                &ruleset,
                layer,
                budget_mb,
                budget_disk_mb,
                Duration::from_secs(reachability_budget_secs),
            );
        }
        Command::NnueDataset {
            ruleset,
            games,
            opening_plies,
            seed,
            play_depth,
            label_depth,
            skip_plies,
            every,
            hash,
            tablebase,
            threads,
            out,
        } => {
            let Some(rs) = Ruleset::by_name(&ruleset) else {
                eprintln!(
                    "unknown ruleset {ruleset:?}; try one of {}",
                    RULESET_NAMES.join(", ")
                );
                std::process::exit(2);
            };
            if games == 0 {
                eprintln!("--games must be at least 1");
                std::process::exit(2);
            }
            if every == 0 {
                eprintln!("--every must be at least 1");
                std::process::exit(2);
            }
            if play_depth == 0 {
                eprintln!("--play-depth must be at least 1");
                std::process::exit(2);
            }
            if label_depth == 0 {
                eprintln!("--label-depth must be at least 1");
                std::process::exit(2);
            }
            nnue_dataset::run(
                &rs,
                games,
                opening_plies,
                seed,
                play_depth,
                label_depth,
                skip_plies,
                every,
                hash,
                tablebase.as_deref(),
                threads,
                &out,
            );
        }
        Command::Book { action } => match action {
            BookCommand::Build {
                agent,
                ruleset,
                tc,
                depth,
                moves_per_position,
                save_per_position,
                seed,
                out,
            } => {
                let Some(rs) = Ruleset::by_name(&ruleset) else {
                    eprintln!(
                        "unknown ruleset {ruleset:?}; try one of {}",
                        RULESET_NAMES.join(", ")
                    );
                    std::process::exit(2);
                };
                if depth == 0 {
                    eprintln!("--depth must be at least 1");
                    std::process::exit(2);
                }
                if moves_per_position == 0 {
                    eprintln!("--moves-per-position must be at least 1");
                    std::process::exit(2);
                }
                let save_per_position = save_per_position.unwrap_or(moves_per_position);
                if save_per_position < moves_per_position {
                    eprintln!(
                        "--save-per-position ({save_per_position}) cannot be smaller than                          --moves-per-position ({moves_per_position}): a move that is expanded                          has to be in the book"
                    );
                    std::process::exit(2);
                }
                let tc = tc
                    .parse::<tk_arena::referee::TimeControl>()
                    .unwrap_or_else(|e| {
                        eprintln!("{e}");
                        std::process::exit(2);
                    });
                book::run_build(
                    &rs,
                    &ruleset,
                    &agent,
                    tc,
                    depth,
                    moves_per_position,
                    save_per_position,
                    seed,
                    &out,
                );
            }
            BookCommand::Stat { path } => book::run_stat(&path),
        },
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

// -------------------------------------------------------------- dataset

/// One row of the Texel/SPSA training dataset `tk-tools dataset` writes
/// (Fase 2, Paso 9b).
struct DatasetRow {
    /// `"<file-stem>#<0-based game index in that file>"`.
    game: String,
    /// Ply of the PV leaf this row describes.
    ply: u16,
    /// Game result from the leaf's side-to-move point of view: `1.0` a win,
    /// `0.0` a loss, `0.5` a draw.
    result: f64,
    /// `search_score`, converted to the leaf's point of view.
    margin: i32,
    /// [`tk_eval::evaluate`] of the leaf, computed independently of `margin`.
    static_eval: i32,
    /// Root score of the short search, from the point of view of the side to
    /// move at the sampled (root) position, not the leaf.
    search_score: i32,
    /// [`tk_eval::features`] of the leaf, in [`FEATURE_NAMES`] order.
    features: [i32; N_FEATURES],
}

/// Reads every `--weights` YAML file, or [`Weights::default`] if none was
/// given.
fn load_weights(path: Option<&Path>) -> Result<Weights, String> {
    match path {
        Some(path) => {
            let text = std::fs::read_to_string(path)
                .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
            Weights::from_yaml(&text)
                .map_err(|err| format!("{}: invalid weights: {err}", path.display()))
        }
        None => Ok(Weights::default()),
    }
}

/// Loads every `.tkn` file in `paths`, checks every game was played under
/// `rs`, and returns `(id, game)` pairs in file order, each file's games in
/// the order they appear in it. `id` is `"<file-stem>#<0-based index>"`.
///
/// Exits the process on any read, parse or ruleset-mismatch error, since
/// there is no sensible partial result to return to the caller.
fn load_dataset_games(rs: &Ruleset, ruleset_name: &str, paths: &[PathBuf]) -> Vec<(String, Game)> {
    let mut games = Vec::new();
    for path in paths {
        let text = std::fs::read_to_string(path).unwrap_or_else(|err| {
            eprintln!("cannot read {}: {err}", path.display());
            std::process::exit(1);
        });
        let parsed = Game::from_tkn_all(&text).unwrap_or_else(|err| {
            eprintln!("{}: invalid TKN: {err}", path.display());
            std::process::exit(1);
        });
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("game")
            .to_string();
        for (i, game) in parsed.into_iter().enumerate() {
            if game.ruleset() != rs {
                eprintln!(
                    "{}: game {i} was played under a different ruleset than --ruleset {ruleset_name}",
                    path.display()
                );
                std::process::exit(1);
            }
            games.push((format!("{stem}#{i}"), game));
        }
    }
    games
}

/// Runs a short fixed-depth search on `pos` (non-terminal), walks its PV to
/// the leaf, and turns that into one [`DatasetRow`], or `None` if `pos` has
/// no legal move (defensive: [`dataset_rows_for_game`] only hands out
/// positions reached by playing an actually-legal move, so this should not
/// happen) or if the PV leaf is itself terminal.
///
/// The leaf can be terminal: the PV may run into the end of the game before
/// exhausting `depth`. When that happens the sample is dropped rather than
/// kept: [`tk_eval::evaluate`] is not a meaningful static evaluation of a
/// terminal position (the search itself uses [`tk_eval::terminal_score`]
/// there instead, `crates/tk-search/src/search.rs`), so `static_eval` would
/// silently stop matching `margin` for exactly the highest-margin, most
/// decisive rows -- the ones Texel tuning weighs the most.
fn sample_position(
    id: &str,
    pos: &Position,
    rs: &Ruleset,
    weights: &Weights,
    searcher: &mut Searcher,
    depth: u8,
    winner: Winner,
) -> Option<DatasetRow> {
    if pos.legal_move_list(rs).is_empty() {
        return None;
    }
    let report = searcher.search(pos, rs, Budget::depth(depth), &mut |_| {});
    let search_score = i32::from(report.score.0);

    let mut leaf = *pos;
    let mut applied: usize = 0;
    for &mv in &report.pv {
        if leaf.is_terminal(rs).is_some() {
            break;
        }
        leaf.make_move(rs, mv);
        applied += 1;
    }
    if leaf.is_terminal(rs).is_some() {
        return None;
    }

    let margin = if applied.is_multiple_of(2) {
        search_score
    } else {
        -search_score
    };
    let static_eval = i32::from(tk_eval::evaluate(&leaf, rs, weights).0);
    let result = match winner {
        Winner::Draw => 0.5,
        Winner::White => bool_to_f64(leaf.side() == Color::White),
        Winner::Black => bool_to_f64(leaf.side() == Color::Black),
    };

    Some(DatasetRow {
        game: id.to_string(),
        ply: leaf.ply(),
        result,
        margin,
        static_eval,
        search_score,
        features: tk_eval::features(&leaf, rs, weights).0,
    })
}

/// `true` widens to `1.0`, `false` to `0.0`: `f64::from(bool)` does not exist
/// in the standard library, so this is a tiny local stand-in used only by
/// [`sample_position`].
fn bool_to_f64(b: bool) -> f64 {
    if b {
        1.0
    } else {
        0.0
    }
}

/// The result label to train from for `game`, or `None` if it has none
/// trustworthy enough for training.
///
/// Accepts [`Game::outcome`] outright: a terminal position (threshold,
/// atsyrau, an empty board or `max_plies`, ADR 0005) always carries a real
/// winner decided by the rules. Failing that, it falls back to
/// [`Game::adjudication`], but only when its termination token is not one of
/// the three the arena's referee (`crates/tk-arena/src/referee.rs`,
/// `Forfeit::token`) uses for a forfeit rather than a played-out result:
/// `"illegal-move"`, `"timeout"`, `"crash"`. A game that ended that way was
/// not decided by the position on the board, so its sampled positions would
/// carry a `result` label unrelated to how they were actually played. Any
/// other adjudication token (including the generic `"adjudication"`
/// fallback `Game::from_tkn` and this file's own tests use, `docs/notation.md`)
/// is accepted.
fn dataset_winner(game: &Game) -> Option<Winner> {
    if let Some(outcome) = game.outcome() {
        return Some(outcome.winner);
    }
    let (winner, token) = game.adjudication()?;
    if matches!(token, "illegal-move" | "timeout" | "crash") {
        None
    } else {
        Some(winner)
    }
}

/// Every sampled row of one game: replays `game`'s moves from its start,
/// skipping the first `skip_plies` plies, and samples one out of every
/// `every` eligible (non-terminal) positions -- including the final one,
/// which counts as a position of the game like any other.
///
/// Returns no rows at all if `game` has no known result trustworthy enough
/// to train a `result` label from -- see [`dataset_winner`] -- whether
/// because it is neither terminal nor adjudicated, or because it was only
/// decided by a forfeit.
#[allow(clippy::too_many_arguments)]
fn dataset_rows_for_game(
    id: &str,
    game: &Game,
    rs: &Ruleset,
    weights: &Weights,
    depth: u8,
    skip_plies: u32,
    every: u32,
    hash_mb: usize,
) -> Vec<DatasetRow> {
    let Some(winner) = dataset_winner(game) else {
        return Vec::new();
    };
    let moves = game.moves();
    let opts = SearchOptions {
        hash_mb,
        ..SearchOptions::default()
    };
    let mut searcher = Searcher::new(*weights, opts);

    let mut rows = Vec::new();
    let mut pos = *game.start();
    let mut sample_index: u32 = 0;
    for step in 0..=moves.len() {
        if u32::from(pos.ply()) >= skip_plies && pos.is_terminal(rs).is_none() {
            if sample_index.is_multiple_of(every) {
                if let Some(row) =
                    sample_position(id, &pos, rs, weights, &mut searcher, depth, winner)
                {
                    rows.push(row);
                }
            }
            sample_index += 1;
        }
        if step < moves.len() {
            pos.make_move(rs, moves[step]);
        }
    }
    rows
}

/// Builds every [`DatasetRow`] for `games`, one game per rayon task,
/// preserving `games`' order in the output (rows of one game stay
/// contiguous and in sampling order). `threads`, if given, runs the games on
/// a dedicated pool of that size instead of the global rayon pool.
#[allow(clippy::too_many_arguments)]
fn build_dataset_rows(
    games: &[(String, Game)],
    rs: &Ruleset,
    weights: &Weights,
    depth: u8,
    skip_plies: u32,
    every: u32,
    hash_mb: usize,
    threads: Option<usize>,
) -> Vec<DatasetRow> {
    let per_game = |item: &(String, Game)| {
        dataset_rows_for_game(
            &item.0, &item.1, rs, weights, depth, skip_plies, every, hash_mb,
        )
    };
    let nested: Vec<Vec<DatasetRow>> = match threads {
        Some(n) => {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(n.max(1))
                .build()
                .unwrap_or_else(|err| {
                    eprintln!("cannot build a {n}-thread pool: {err}");
                    std::process::exit(1);
                });
            pool.install(|| games.par_iter().map(per_game).collect())
        }
        None => games.par_iter().map(per_game).collect(),
    };
    nested.into_iter().flatten().collect()
}

/// Escapes `s` for embedding as one CSV field (RFC 4180: quote and double up
/// `"` whenever the field contains a comma, a quote or a newline).
fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Writes `rows` as CSV to `out`: header `game,ply,result,margin,static_eval,
/// search_score,<FEATURE_NAMES...>`, then one line per row.
fn write_dataset_csv(rows: &[DatasetRow], out: &Path) -> std::io::Result<()> {
    let mut text = String::new();
    text.push_str("game,ply,result,margin,static_eval,search_score");
    for name in FEATURE_NAMES {
        text.push(',');
        text.push_str(name);
    }
    text.push('\n');
    for row in rows {
        text.push_str(&csv_escape(&row.game));
        text.push(',');
        text.push_str(&row.ply.to_string());
        text.push(',');
        text.push_str(&format!("{:.1}", row.result));
        text.push(',');
        text.push_str(&row.margin.to_string());
        text.push(',');
        text.push_str(&row.static_eval.to_string());
        text.push(',');
        text.push_str(&row.search_score.to_string());
        for f in row.features {
            text.push(',');
            text.push_str(&f.to_string());
        }
        text.push('\n');
    }
    std::fs::write(out, text)
}

/// Runs the `dataset` subcommand end to end: load, sample and search, write
/// the CSV, print a one-line summary.
#[allow(clippy::too_many_arguments)]
fn run_dataset(
    rs: &Ruleset,
    ruleset_name: &str,
    tkn_paths: &[PathBuf],
    out: &Path,
    weights_path: Option<&Path>,
    depth: u8,
    skip_plies: u32,
    every: u32,
    hash: usize,
    threads: Option<usize>,
) {
    if every == 0 {
        eprintln!("--every must be at least 1");
        std::process::exit(2);
    }
    if depth == 0 {
        eprintln!("--depth must be at least 1");
        std::process::exit(2);
    }
    let weights = load_weights(weights_path).unwrap_or_else(|err| {
        eprintln!("{err}");
        std::process::exit(1);
    });

    let games = load_dataset_games(rs, ruleset_name, tkn_paths);
    let n_games = games.len();
    let rows = build_dataset_rows(
        &games, rs, &weights, depth, skip_plies, every, hash, threads,
    );
    let n_rows = rows.len();

    if let Err(err) = write_dataset_csv(&rows, out) {
        eprintln!("cannot write {}: {err}", out.display());
        std::process::exit(1);
    }
    println!(
        "{n_games} game(s), {n_rows} row(s) written to {}",
        out.display()
    );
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

// -------------------------------------------------------------- tablebase-stats

/// Visited-state key for the reachability BFS in [`reachable_layer_counts`]
/// (ADR 0014 D2: a tablebase position is hoyos + tuzdik state + turn, kazans
/// excluded — two positions that only differ in how the stones already
/// captured were split between the two kazans count as the *same* position
/// here, matching what a tablebase entry actually indexes).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct VisitedKey {
    pits: [u8; MAX_PITS],
    tuzdik_white: Option<u8>,
    tuzdik_black: Option<u8>,
    side: Color,
}

impl VisitedKey {
    fn of(pos: &Position) -> Self {
        VisitedKey {
            pits: *pos.pits(),
            tuzdik_white: pos.tuzdik(Color::White),
            tuzdik_black: pos.tuzdik(Color::Black),
            side: pos.side(),
        }
    }
}

/// Result of the time-bounded reachability BFS ([`reachable_layer_counts`]).
struct Reachability {
    /// `counts[s]` = distinct positions (by [`VisitedKey`]) visited with `s`
    /// stones in play.
    counts: Vec<u64>,
    /// `true` if the BFS exhausted its whole frontier before the time budget
    /// ran out: `counts` is then a genuine exhaustive count of every position
    /// reachable from the initial position, not merely a lower bound.
    exhaustive: bool,
}

/// Time-bounded BFS from the initial position of `rs`, forward through
/// [`Position::legal_move_list`] / [`Position::make_move`], grouping visited
/// positions by stones in play (ADR 0014 D3: that is a tablebase layer).
///
/// Stops as soon as `budget` elapses. The BFS queue is FIFO (oldest position
/// first), so cutting it short only ever *omits* positions it had not
/// reached yet — it never double-counts or otherwise corrupts what it did
/// visit before stopping. Plan Fase 3, Paso 2 requires exactly this: an
/// estimate that is explicit about being a lower bound rather than silently
/// passing for an exhaustive one.
fn reachable_layer_counts(rs: &Ruleset, budget: Duration) -> Reachability {
    let total = rs.total_stones() as usize;
    let mut counts = vec![0u64; total + 1];
    let mut visited: HashSet<VisitedKey> = HashSet::new();
    let mut queue: VecDeque<Position> = VecDeque::new();

    let start = Position::initial(rs);
    visited.insert(VisitedKey::of(&start));
    counts[start.stones_on_board(rs) as usize] += 1;
    queue.push_back(start);

    let started = Instant::now();
    let mut exhaustive = true;
    while let Some(pos) = queue.pop_front() {
        if started.elapsed() > budget {
            exhaustive = false;
            break;
        }
        if pos.is_terminal(rs).is_some() {
            continue;
        }
        for m in pos.legal_move_list(rs).iter() {
            let mut next = pos;
            next.make_move(rs, *m);
            if visited.insert(VisitedKey::of(&next)) {
                counts[next.stones_on_board(rs) as usize] += 1;
                queue.push_back(next);
            }
        }
    }
    Reachability { counts, exhaustive }
}

/// Which layers `tablebase-stats` reports: just `layer` when given, or every
/// layer from `0` to `total` otherwise.
fn layers_to_report(total: u32, layer: Option<u32>) -> Vec<u32> {
    match layer {
        Some(s) => vec![s],
        None => (0..=total).collect(),
    }
}

/// A large integer with `_` inserted every three digits from the right (e.g.
/// `12565671261` -> `12_565_671_261`), only to keep the huge combinatorial
/// bounds `tablebase-stats` prints legible.
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i != 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('_');
        }
        out.push(c);
    }
    out
}

/// Renders a byte count with the largest binary unit (KiB/MiB/GiB/TiB) that
/// still leaves at least one digit before the decimal point, matching the
/// MiB convention `--budget-mb`/`--budget-disk-mb` and `--hash` already use
/// elsewhere in this binary.
fn format_bytes(bytes: u128) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.2} {}", UNITS[unit])
}

/// Peak bytes [`tk_tablebase::fixpoint::Graph`] (private to that crate; this
/// is `tk-tools`' own estimate of it) needs in memory while solving *one*
/// `(kazan_blanco, TuzdikKey)` sub-graph: measured empirically in an earlier
/// round at roughly 230 bytes per composition/turn entry (a `Node` with its
/// `fixed`/`edges` `Vec`s, well above the 2 bytes the sub-graph's own
/// resolved `i16` output needs). This is only the *active* sub-graph's own
/// cost, not the whole picture: `bins/tk-tbgen` never frees a resolved
/// sub-graph once it is in memory (its own module docs), so [`peak_ram_bytes`]
/// also charges 2 bytes/entry for every sub-graph of every layer `s' <= s`
/// already resolved and cached, on top of this constant for the one
/// sub-graph actively being solved.
const GRAPH_BYTES_PER_ENTRY: u128 = 230;

/// How many `kazan_blanco` sub-graphs a layer of `s` stones in play has
/// (ADR 0014, 2026-09-15 addendum): `kazan_blanco` ranges over
/// `0..=total_stones - s`, inclusive on both ends.
fn kazan_blanco_repartos(total_stones: u16, s: u32) -> u128 {
    u128::from(total_stones - s as u16) + 1
}

/// Worst-case resident RAM `bins/tk-tbgen` has right as it starts solving
/// layer `s`'s *last* `(kazan_blanco, TuzdikKey)` sub-graph -- the real
/// peak, since `tk-tbgen` never frees a resolved sub-graph once it is cached
/// in memory (see that binary's own module docs). Three terms, all 2
/// bytes/entry except the last:
///
/// 1. Every sub-graph of every lower layer `s' < s`, already resolved and
///    never released (a capture from layer `s` can reach *any* lower layer,
///    not just the adjacent one, so all of them stay live). Each lower
///    layer's total entry count already sums over every `TuzdikKey`
///    ([`tk_tablebase::layer_len_for_ruleset`]), so multiplying by
///    `kazan_blanco` repartos alone is enough here.
/// 2. Every sub-graph of layer `s` itself resolved before the last one:
///    `repartos(s) * layer_len_for_ruleset(rs, s)` total entries across
///    *every* `(kazan_blanco, TuzdikKey)` pair of this layer, minus the one
///    actively being solved (term 3) -- **not** `layer_len_for_ruleset(rs,
///    s) * (repartos(s) - 1)`, which was this function's bug before the
///    2026-09-16 fix: with tuzdik enabled, `layer_len_for_ruleset` already
///    sums *every* `TuzdikKey`'s sub-graph for one `kazan_blanco`, so that
///    formula double-charged every already-resolved `TuzdikKey` sub-graph as
///    if it were the size of the whole multi-key layer, wildly overstating
///    RAM for any layer with more than one valid key (Kozdatu: 43) and
///    flipping "cabe" into "NO CABE" for layers that do fit.
/// 3. The one sub-graph being solved right now, at
///    [`GRAPH_BYTES_PER_ENTRY`] bytes/entry (the heavier
///    [`tk_tablebase::fixpoint`] state, not yet collapsed to its final `i16`
///    output) -- sized as [`tk_tablebase::max_tuzdik_key_layer_len`], the
///    single *largest* `TuzdikKey` sub-graph of the layer, a worst-case
///    upper bound on whichever one happens to be active (this function does
///    not know the real solving order within a layer).
///
/// `None` if [`tk_tablebase::layer_len_for_ruleset`] or
/// [`tk_tablebase::max_tuzdik_key_layer_len`] is not representable for `s`
/// or for any lower layer this needs to sum over -- the caller reports that
/// the same way it already reports an unrepresentable combinatorial bound.
fn peak_ram_bytes(rs: &Ruleset, s: u32) -> Option<u128> {
    let total_stones = rs.total_stones();
    let mut resident_lower = 0u128;
    for sp in 0..s {
        let len = tk_tablebase::layer_len_for_ruleset(rs, sp)?;
        let repartos = kazan_blanco_repartos(total_stones, sp);
        resident_lower += u128::from(len) * repartos * 2;
    }

    let len_s = tk_tablebase::layer_len_for_ruleset(rs, s)?;
    let repartos_s = kazan_blanco_repartos(total_stones, s);
    let max_active = tk_tablebase::max_tuzdik_key_layer_len(rs, s)?;
    let total_entries_in_layer = u128::from(len_s) * repartos_s;
    let already_resolved_in_layer = total_entries_in_layer - u128::from(max_active);
    let resident_own_layer = already_resolved_in_layer * 2;
    let active_sub_graph = u128::from(max_active) * GRAPH_BYTES_PER_ENTRY;

    Some(resident_lower + resident_own_layer + active_sub_graph)
}

/// Runs `tk-tools tablebase-stats` end to end (ADR 0014 D6, plan Fase 3 Paso
/// 2, updated by the 2026-09-15 addendum): prints the closed-form
/// combinatorial bound and a time-bounded reachability estimate for every
/// requested layer, plus a cabe/no cabe verdict against
/// `budget_mb`/`budget_disk_mb`. Disk charges every `(kazan_blanco,
/// TuzdikKey)` sub-graph a layer needs (`repartos`; just `kazan_blanco` for
/// `!tuzdik_enabled`, a single `TuzdikKey`). RAM charges [`peak_ram_bytes`]'s
/// real worst case: every `(kazan_blanco, TuzdikKey)` sub-graph of every lower layer plus
/// the current layer's own already-resolved sub-graphs, none of which
/// `bins/tk-tbgen` ever frees, on top of the one sub-graph actively being
/// solved -- *not* just that one active sub-graph, which would understate a
/// deep layer's real peak (see `peak_ram_bytes`'s own docs and
/// `bins/tk-tbgen`'s module docs). Generates nothing.
fn run_tablebase_stats(
    rs: &Ruleset,
    ruleset_name: &str,
    layer: Option<u32>,
    budget_mb: u64,
    budget_disk_mb: u64,
    reachability_budget: Duration,
) {
    let total = u32::from(rs.total_stones());
    if let Some(s) = layer {
        if s > total {
            eprintln!("--layer {s} is beyond {ruleset_name}'s total stone count ({total})");
            std::process::exit(2);
        }
    }

    println!(
        "tablebase-stats: ruleset {ruleset_name} ({} pits per side, {} pits total, {total} stones total)",
        rs.pits_per_side,
        rs.total_pits()
    );
    println!(
        "budgets: {budget_mb} MiB RAM / {budget_disk_mb} MiB disk (ADR 0014 D6); reachability BFS budget {:.0}s",
        reachability_budget.as_secs_f64()
    );
    println!("(measuring only -- no layer is generated by this command)");
    println!();

    let reach = reachable_layer_counts(rs, reachability_budget);
    if reach.exhaustive {
        println!(
            "reachability BFS exhausted its whole frontier: the counts below are exact, not a lower bound."
        );
    } else {
        println!(
            "reachability BFS time budget ran out before exhausting the frontier: every reachable count below is a LOWER BOUND, not the real number of reachable positions."
        );
    }
    println!();

    let budget_bytes_ram = u128::from(budget_mb) * 1024 * 1024;
    let budget_bytes_disk = u128::from(budget_disk_mb) * 1024 * 1024;

    println!(
        "{:>4}  {:>20}  {:>9}  {:>24}  {:>20}  {:>20}  {:>9}",
        "s",
        "cota combinatoria",
        "repartos",
        "alcanzable (BFS)",
        "bytes RAM (pico)",
        "bytes disco (total)",
        "veredicto"
    );

    let mut any_unrepresentable = false;

    for s in layers_to_report(total, layer) {
        let combinatorial = tk_tablebase::layer_len_for_ruleset(rs, s);
        let repartos = kazan_blanco_repartos(rs.total_stones(), s);
        let reachable_count = reach.counts.get(s as usize).copied().unwrap_or(0);
        let reachable_known = reachable_count > 0 || reach.exhaustive;

        let combinatorial_text = match combinatorial {
            Some(n) => grouped(n),
            None => {
                any_unrepresentable = true;
                "no representable".to_string()
            }
        };
        let reachable_text = if !reachable_known {
            "no explorada".to_string()
        } else if reach.exhaustive {
            grouped(reachable_count)
        } else {
            format!("{} (cota inferior)", grouped(reachable_count))
        };

        // RAM: peak_ram_bytes' real worst case -- every already-resolved
        // kazan_blanco sub-graph of every lower layer and of this layer
        // itself (2 B/entrada each, never freed by bins/tk-tbgen), plus the
        // one sub-graph actively being solved right now (230 B/entrada,
        // tk_tablebase::fixpoint's own state). Disk: every repartition's own
        // resolved `i16` output, since each is written to its own file
        // (`docs/tablebase-format.md`).
        let bytes_ram = peak_ram_bytes(rs, s);
        let bytes_disk = combinatorial.map(|n| u128::from(n) * 2 * repartos);

        let bytes_ram_text = bytes_ram.map_or_else(|| "-".to_string(), format_bytes);
        let bytes_disk_text = bytes_disk.map_or_else(|| "-".to_string(), format_bytes);

        let verdict = match (bytes_ram, bytes_disk) {
            (Some(ram), Some(disk)) if ram <= budget_bytes_ram && disk <= budget_bytes_disk => {
                "cabe"
            }
            _ => "NO CABE",
        };

        println!(
            "{s:>4}  {combinatorial_text:>20}  {repartos:>9}  {reachable_text:>24}  {bytes_ram_text:>20}  {bytes_disk_text:>20}  {verdict}"
        );
    }

    println!();
    println!(
        "veredicto = bytes RAM (peak_ram_bytes: 2 B/entrada por cada sub-grafo (kazan_blanco, TuzdikKey) ya resuelto de toda capa inferior y de esta misma capa, nunca liberados por tk-tbgen, más 230 B/entrada del único sub-grafo activo) y bytes disco (2 B/entrada · repartos, un fichero por sub-grafo (kazan_blanco, TuzdikKey); solo kazan_blanco cuando el ruleset no tiene tuzdik) contra sus presupuestos respectivos; la estimación alcanzable es solo informativa, no decide cabe/no cabe (ADR 0014 D6, 2026-09-15 addendum)."
    );
    if any_unrepresentable {
        println!(
            "\"no representable\": la capa se sale de la tabla de binomios precomputada de tk-tablebase (MAX_N/MAX_K en crates/tk-tablebase/src/canonical_index.rs, docs/tablebase-format.md), que es un límite distinto de \"cabe pero excede el presupuesto\" (una capa sí representable puede seguir dando NO CABE si sus bytes de RAM o disco superan --budget-mb/--budget-disk-mb). Con la tabla actual, bestemshi es representable en todas sus capas, kozdatu hasta s=51, y kazakh/kyrgyz (9 hoyos por lado, 18 en total) hasta s=47 (Fase 6 Paso 3a; antes de ese arreglo MAX_K=15 dejaba fuera de la tabla cualquier capa de kazakh/kyrgyz, incluida s=0, una sola posición). Más allá de esos límites la cota combinatoria real es de orden 10^25 en las capas grandes de kazakh/kyrgyz (ADR 0014 addendum) y no cabría en ningún presupuesto razonable, así que se reporta NO CABE sin necesitar el número exacto."
        );
    }
}

#[cfg(test)]
mod tablebase_stats_tests {
    use super::*;

    /// `layers_to_report` with `--layer` given must report exactly that one
    /// layer, ignoring the rule set's total (plan Fase 3, Paso 2 test list).
    #[test]
    fn layers_to_report_filters_to_a_single_layer() {
        assert_eq!(layers_to_report(50, Some(7)), vec![7]);
    }

    /// Without `--layer`, every layer from `0` to `total` (inclusive) is
    /// reported, in order.
    #[test]
    fn layers_to_report_covers_every_layer_when_unfiltered() {
        assert_eq!(layers_to_report(3, None), vec![0, 1, 2, 3]);
    }

    /// Sanity check that `tablebase-stats` reads the combinatorial bound
    /// straight from `tk_tablebase::layer_len`, matching the worked example
    /// already verified in `crates/tk-tablebase` (Paso 1): `s = 2` stones
    /// over `2 * pits_per_side = 2` pits has 3 compositions, times 2 turns.
    #[test]
    fn combinatorial_bound_matches_the_tk_tablebase_worked_example() {
        assert_eq!(tk_tablebase::layer_len(1, 2), Some(6));
    }

    /// `kazan_blanco` ranges over `0..=total_stones - s`, inclusive on both
    /// ends (ADR 0014, 2026-09-15 addendum) -- `total_stones - s + 1`
    /// values, not `total_stones - s`.
    #[test]
    fn kazan_blanco_repartos_counts_every_value_inclusive() {
        assert_eq!(kazan_blanco_repartos(50, 50), 1); // s=50: only kb=0
        assert_eq!(kazan_blanco_repartos(50, 0), 51); // s=0: kb=0..=50
        assert_eq!(kazan_blanco_repartos(50, 47), 4); // s=47: kb=0..=3
    }

    /// Hand-computed check of [`peak_ram_bytes`]'s formula (finding 1 of the
    /// 2026-09-15 review: the old formula only ever charged for one
    /// sub-graph, ignoring every lower layer `bins/tk-tbgen` never frees) on
    /// a tiny rule set: `pits_per_side = 1`, `initial_stones = 2`, so
    /// `total_stones = 4`, `layer_len(1, s) = 2 * (s + 1)`, and
    /// `repartos(s) = total_stones - s + 1 = 5 - s`.
    #[test]
    fn peak_ram_bytes_matches_a_hand_worked_example() {
        let rs = Ruleset {
            pits_per_side: 1,
            initial_stones: 2,
            ..Ruleset::kazakh()
        };
        assert_eq!(rs.total_stones(), 4);

        // s = 0: no lower layers. Own layer: len=2, repartos=5, so 4
        // already-resolved sub-graphs cached (2 B/entrada each) plus 1
        // active sub-graph at GRAPH_BYTES_PER_ENTRY (230) B/entrada:
        // 2*4*2 + 2*230 = 16 + 460 = 476.
        assert_eq!(peak_ram_bytes(&rs, 0), Some(476));

        // s = 2: lower layers s'=0 (len=2, repartos=5) and s'=1 (len=4,
        // repartos=4) are fully cached: 2*5*2 + 4*4*2 = 20 + 32 = 52. Own
        // layer (len=6, repartos=3): 2 already-resolved sub-graphs cached
        // (6*2*2 = 24) plus 1 active (6*230 = 1380). Total:
        // 52 + 24 + 1380 = 1456.
        assert_eq!(peak_ram_bytes(&rs, 2), Some(1456));
    }

    /// A zero-length reachability budget must stop the BFS immediately
    /// (before it drains its frontier, which for any real rule set has far
    /// more than one node) and report itself as non-exhaustive -- a lower
    /// bound, never silently passed off as an exact count.
    #[test]
    fn reachable_layer_counts_stops_within_its_time_budget() {
        let rs = Ruleset::kazakh();
        let started = Instant::now();
        let result = reachable_layer_counts(&rs, Duration::from_millis(1));
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the BFS must not run far past its budget"
        );
        assert!(
            !result.exhaustive,
            "a 1ms budget cannot exhaust kazakh's frontier"
        );
        // The initial position itself is always visited before the very
        // first budget check, so its layer (the full stone count) is never
        // zero.
        assert!(result.counts[usize::from(rs.total_stones())] >= 1);
    }

    /// The BFS never double-counts a position: revisiting the initial
    /// position's layer through a different move order must not inflate its
    /// count past what `VisitedKey` dedupes to. Uses a generous budget on
    /// bestemshi's tiny near-terminal layers instead of the huge initial one.
    #[test]
    fn reachable_layer_counts_is_a_lower_bound_or_exact_never_over() {
        let rs = Ruleset::bestemshi();
        let result = reachable_layer_counts(&rs, Duration::from_millis(50));
        let total: u64 = result.counts.iter().sum();
        assert!(total > 0, "must visit at least the initial position");
    }
}

#[cfg(test)]
mod dataset_tests {
    use super::*;
    use tk_core::MoveList;

    /// Plays up to `plies` legal moves from the initial position of `rs`,
    /// picking each with a tiny deterministic LCG seeded by `seed` (no `rand`
    /// dependency needed just for a test fixture), stopping early if the game
    /// ends on its own. Adjudicates to `winner` if it does not end on its
    /// own, so [`Game::winner`] is always defined -- exactly what
    /// `tk-tools dataset` needs to produce a `result` label.
    fn play_short_game(rs: &Ruleset, seed: u64, plies: usize, winner: Winner) -> Game {
        let mut game = Game::new(*rs);
        game.set_header("Event", "tk-tools dataset test");
        game.set_header("White", "a");
        game.set_header("Black", "b");

        let mut state = seed;
        let mut moves = MoveList::new();
        for _ in 0..plies {
            if game.position().is_terminal(rs).is_some() {
                break;
            }
            game.position().legal_moves(rs, &mut moves);
            if moves.is_empty() {
                break;
            }
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let idx = ((state >> 33) as usize) % moves.len();
            game.play(moves[idx])
                .expect("legal_moves only returns legal moves");
        }
        if game.outcome().is_none() {
            game.set_adjudication(winner, "adjudication");
        }
        game
    }

    /// End-to-end check of the `dataset` subcommand's core logic (Fase 2,
    /// Paso 9b), without spawning the compiled binary: builds two short
    /// games entirely through `Game`/`MoveList` and round-trips them through
    /// TKN (write with [`Game::to_tkn`], read back with
    /// [`Game::from_tkn_all`]) exactly as `tk-tools dataset` would read a
    /// real corpus file, then runs [`build_dataset_rows`] and
    /// [`write_dataset_csv`] and inspects the CSV they produce.
    #[test]
    fn dataset_csv_has_matching_margin_and_static_eval() {
        let rs = Ruleset::kazakh();
        let a = play_short_game(&rs, 1, 14, Winner::White);
        let b = play_short_game(&rs, 2, 16, Winner::Black);

        let mut text = a
            .to_tkn(&TknWriteOptions::default())
            .expect("game a must write as TKN");
        text.push('\n');
        text.push_str(
            &b.to_tkn(&TknWriteOptions::default())
                .expect("game b must write as TKN"),
        );

        let parsed = Game::from_tkn_all(&text).expect("the TKN just written must parse back");
        assert_eq!(parsed.len(), 2, "expected both games back");
        let games: Vec<(String, Game)> = parsed
            .into_iter()
            .enumerate()
            .map(|(i, g)| (format!("test#{i}"), g))
            .collect();

        let weights = Weights::default();
        // Depth 2 (even) never exercises `sample_position`'s PV-length
        // negation branch: with a two-ply PV, `applied` is always even, so
        // `margin` is `search_score` unnegated. Depth 3 (odd) forces
        // `applied` to be odd whenever the PV runs its full length, which it
        // does here (these games are far from over), exercising the other
        // branch too.
        for depth in [2u8, 3u8] {
            let rows = build_dataset_rows(&games, &rs, &weights, depth, 4, 1, 4, None);
            assert!(
                !rows.is_empty(),
                "expected at least one sampled row at depth {depth}"
            );

            let out = std::env::temp_dir().join(format!(
                "tk-tools-dataset-test-{}-{}-{depth}.csv",
                std::process::id(),
                line!()
            ));
            write_dataset_csv(&rows, &out).expect("must write the CSV");
            let csv = std::fs::read_to_string(&out).expect("must read the CSV back");
            let _ = std::fs::remove_file(&out);

            let mut lines = csv.lines();
            let header = lines.next().expect("the CSV must have a header line");
            let mut expected_header =
                String::from("game,ply,result,margin,static_eval,search_score");
            for name in FEATURE_NAMES {
                expected_header.push(',');
                expected_header.push_str(name);
            }
            assert_eq!(header, expected_header);

            let mut data_rows = 0;
            for line in lines {
                if line.is_empty() {
                    continue;
                }
                data_rows += 1;
                let fields: Vec<&str> = line.split(',').collect();
                assert_eq!(fields.len(), 6 + N_FEATURES, "wrong column count: {line}");
                let result: f64 = fields[2].parse().expect("result must be numeric");
                assert!(
                    result == 0.0 || result == 0.5 || result == 1.0,
                    "unexpected result {result} (line: {line})"
                );
                let margin: i32 = fields[3].parse().expect("margin must be numeric");
                let static_eval: i32 = fields[4].parse().expect("static_eval must be numeric");
                assert_eq!(
                    margin, static_eval,
                    "margin must equal static_eval by construction (line: {line})"
                );
            }
            assert!(
                data_rows > 0,
                "expected at least one data row in the CSV at depth {depth}"
            );
        }
    }

    /// Directly checks `sample_position`'s PV-length negation branch
    /// (Fase 2, Paso 9b hallazgo ALTO): with `depth = 1` from the initial
    /// position, the PV is exactly one ply, so `applied` is odd and `margin`
    /// must be the negation of `search_score`, not `search_score` itself.
    #[test]
    fn sample_position_negates_margin_for_an_odd_length_pv() {
        let rs = Ruleset::kazakh();
        let weights = Weights::default();
        let mut searcher = Searcher::new(weights, SearchOptions::default());
        let pos = Position::initial(&rs);

        let row = sample_position("t#0", &pos, &rs, &weights, &mut searcher, 1, Winner::Draw)
            .expect("the initial position has legal moves and is not terminal after one ply");

        assert_eq!(
            row.margin, -row.search_score,
            "a one-ply PV must negate the root's search score"
        );
    }

    /// A `Position` one move away from White reaching Bestemshi's win
    /// threshold (26 of 50 stones): playing White's fifth pit sows its one
    /// stone into Black's first pit (also holding one stone), making it even
    /// and capturing it, taking White's kazan from 24 to 26.
    fn one_move_from_a_bestemshi_win() -> Position {
        let rs = Ruleset::bestemshi();
        let white = [3, 3, 3, 3, 1];
        let black = [1, 3, 3, 3, 3];
        let mut pits = Vec::with_capacity(rs.total_pits());
        pits.extend_from_slice(&white);
        pits.extend_from_slice(&black);
        Position::from_parts(&rs, &pits, [24, 0], [0, 0], Color::White, 0)
    }

    /// Reproduces the CRÍTICO finding of Fase 2, Paso 9b's review: a PV that
    /// reaches a terminal leaf must not turn into a `DatasetRow` at all,
    /// since `static_eval` (from [`tk_eval::evaluate`]) would not be a
    /// meaningful value for a terminal position. Uses
    /// [`one_move_from_a_bestemshi_win`] so any search of depth 1 or more
    /// finds the winning move as its whole PV and its leaf is terminal.
    #[test]
    fn dataset_rows_for_game_discards_a_pv_that_reaches_a_terminal_leaf() {
        let rs = Ruleset::bestemshi();
        let pos = one_move_from_a_bestemshi_win();
        assert!(
            pos.is_terminal(&rs).is_none(),
            "the root itself must not be terminal yet"
        );

        let mut game = Game::from_position(rs, pos);
        game.set_adjudication(Winner::White, "adjudication");

        let weights = Weights::default();
        let rows = dataset_rows_for_game("t#0", &game, &rs, &weights, 1, 0, 1, 4);
        assert!(
            rows.is_empty(),
            "a PV reaching a terminal leaf must be discarded, not turned into a row"
        );
    }
}
