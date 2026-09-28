//! Command-line utilities for Toguz Korgooly: perft, notation conversion,
//! and analysis helpers.

use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::time::Duration;
use tk_core::{Ruleset, RULESET_NAMES};

mod book;
mod dataset;
mod nnue_dataset;
mod opening_suite;
mod perft;
mod solve;
mod tablebase_stats;
mod tkfen;
mod tkn;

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
    /// Build a Texel/SPSA training dataset (Fase 2, Paso 9b, `docs/history/fase-2.md`):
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
    /// ADR 0014 D6, plan `docs/history/fase-3.md` Step 2): a closed-form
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
    /// Generates a labelled NNUE dataset (Fase 4, Paso 1, ADR 0015 D1):
    /// self-play with `ab-classic`, intermediate positions labelled by an
    /// independent fixed-depth search, the game's real result, and
    /// substitution with the exact tablebase value where `--tablebase`
    /// covers it.
    NnueDataset {
        /// Rule set to self-play under.
        #[arg(long, default_value = "kazakh")]
        ruleset: String,
        /// Number of self-play games to generate.
        #[arg(long)]
        games: usize,
        /// Random opening plies per game (`tk_arena::openings`).
        #[arg(long, default_value_t = 4)]
        opening_plies: usize,
        /// Seed for the openings and the self-play agents.
        #[arg(long, default_value_t = 1)]
        seed: u64,
        /// Fixed depth `ab-classic` picks moves at during self-play.
        #[arg(long, default_value_t = 6)]
        play_depth: u8,
        /// Fixed depth of the search that labels each sampled position
        /// (independent of `play_depth`).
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
        /// Tablebase root directory (ADR 0014 D5) to substitute the exact
        /// value where `tk_tablebase::Probe` covers the sampled position.
        #[arg(long)]
        tablebase: Option<PathBuf>,
        /// Worker threads. Defaults to the number of available cores.
        #[arg(long)]
        threads: Option<usize>,
        /// Where to write the dataset (`tk_formats::nnue_dataset`).
        #[arg(long)]
        out: PathBuf,
    },
    /// Opening book utilities (Fase 6 Paso 4, ADR 0018).
    Book {
        #[command(subcommand)]
        action: BookCommand,
    },
    /// Fixed opening suite for measurement (roadmap 1.10): generates
    /// candidates scored by the champion's own deep search, and selects a
    /// band of them by how unbalanced that score judges each one.
    OpeningSuite {
        #[command(subcommand)]
        action: OpeningSuiteCommand,
    },
}

#[derive(Subcommand)]
enum OpeningSuiteCommand {
    /// Draws random legal opening candidates and scores each one with the
    /// `az` agent's own search from White's perspective.
    Generate {
        /// Rule set to draw and search candidates under.
        #[arg(long, default_value = "kazakh")]
        ruleset: String,
        /// The `az` network (`tk_agents` `net=` convention).
        #[arg(long)]
        net: PathBuf,
        /// Optional tablebase root directory (`tk_agents` `tb=` convention).
        #[arg(long)]
        tb: Option<PathBuf>,
        /// Search budget spent on every candidate, in nodes.
        #[arg(long, default_value_t = 20_000)]
        nodes: u64,
        /// Number of candidates to draw and score.
        #[arg(long)]
        candidates: usize,
        /// Minimum half-moves in a candidate's own opening (its length is
        /// drawn uniformly from `min-plies..=max-plies`, independently per
        /// candidate).
        #[arg(long = "min-plies", default_value_t = 6)]
        min_plies: usize,
        /// Maximum half-moves in a candidate's own opening.
        #[arg(long = "max-plies", default_value_t = 10)]
        max_plies: usize,
        /// Seed for candidate generation.
        #[arg(long, default_value_t = 1)]
        seed: u64,
        /// Worker threads scoring candidates. Defaults to the number of
        /// available cores. The output is identical for any thread count
        /// given the same seed.
        #[arg(long)]
        threads: Option<usize>,
        /// Where to write the generated file.
        #[arg(long)]
        out: PathBuf,
    },
    /// Reads a generated (or already-selected) file and keeps only the
    /// openings whose recorded White value falls in an absolute-value band.
    Select {
        /// Path to a file `generate` (or a previous `select`) wrote.
        #[arg(long = "in")]
        input: PathBuf,
        /// Where to write the selected suite.
        #[arg(long)]
        out: PathBuf,
        /// Lower bound (inclusive) of `|value|`.
        #[arg(long, default_value_t = 0.0)]
        min_abs: f64,
        /// Upper bound (inclusive) of `|value|`.
        #[arg(long)]
        max_abs: f64,
        /// Keep at most this many matching openings, in file order.
        #[arg(long)]
        count: Option<usize>,
    },
}

#[derive(Subcommand)]
enum BookCommand {
    /// Best-first expansion of the game tree from the initial position, using
    /// an agent specification (same syntax as `tk-arena-cli --agent`) to score
    /// every candidate move.
    Build {
        /// Agent specification, e.g. `az:net=data/nets/kazakh/az-gen7.safetensors`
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
            let rs = ruleset_or_exit(&ruleset);
            perft::run(&rs, &ruleset, depth, stats, final_only);
        }
        Command::Tkfen { tkfen, ruleset } => {
            let rs = ruleset_or_exit(&ruleset);
            tkfen::run(&rs, &tkfen);
        }
        Command::Tkn {
            action: TknCommand::Check { file, quiet },
        } => tkn::run_check(&file, quiet),
        Command::Solve {
            ruleset,
            tkfen,
            hash,
            max_depth,
            time_limit_secs,
            json,
        } => {
            let rs = ruleset_or_exit(&ruleset);
            solve::run(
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
            let rs = ruleset_or_exit(&ruleset);
            dataset::run(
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
            let rs = ruleset_or_exit(&ruleset);
            tablebase_stats::run(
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
            let rs = ruleset_or_exit(&ruleset);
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
                let rs = ruleset_or_exit(&ruleset);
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
        Command::OpeningSuite { action } => match action {
            OpeningSuiteCommand::Generate {
                ruleset,
                net,
                tb,
                nodes,
                candidates,
                min_plies,
                max_plies,
                seed,
                threads,
                out,
            } => {
                let rs = ruleset_or_exit(&ruleset);
                let command_line = std::env::args().collect::<Vec<_>>().join(" ");
                let net_str = net.to_string_lossy().into_owned();
                let tb_str = tb.map(|p| p.to_string_lossy().into_owned());
                opening_suite::run_generate(
                    &rs,
                    &ruleset,
                    &net_str,
                    tb_str.as_deref(),
                    nodes,
                    candidates,
                    min_plies,
                    max_plies,
                    seed,
                    threads,
                    &out,
                    &command_line,
                );
            }
            OpeningSuiteCommand::Select {
                input,
                out,
                min_abs,
                max_abs,
                count,
            } => {
                opening_suite::run_select(&input, &out, min_abs, max_abs, count);
            }
        },
    }
}

/// Resolves `name` to a [`Ruleset`] with [`Ruleset::by_name`], or prints the
/// same "unknown ruleset" message every subcommand shares and exits the
/// process with status 2.
fn ruleset_or_exit(name: &str) -> Ruleset {
    Ruleset::by_name(name).unwrap_or_else(|| {
        eprintln!(
            "unknown ruleset {name:?}; try one of {}",
            RULESET_NAMES.join(", ")
        );
        std::process::exit(2);
    })
}
