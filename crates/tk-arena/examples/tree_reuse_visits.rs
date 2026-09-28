//! How much of the previous move's own tree survives into the next one under
//! tree reuse (roadmap 4.1, always on for `az`)? Self-plays `az:net=…`
//! against itself over random openings at one or more `movetime` controls
//! and records,
//! move by move, how many simulations came fresh out of that move's own
//! search versus carried over from the opponent's reply already having
//! landed inside the previous move's own subtree
//! ([`tk_search::mcts::GumbelReport::carried_visits`]).
//!
//! ```text
//! cargo build --release -p tk-arena --example tree_reuse_visits
//! cargo run -p tk-arena --release --example tree_reuse_visits -- \
//!     --net data/nets/kazakh/v34-gen60.safetensors --movetime-ms 100,1600 --games 20
//! ```
//!
//! A clock-bound harness (`Budget::time`, not `Budget::nodes`): run alone,
//! never alongside another wall-clock-sensitive measurement (ADR 0019).

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use tk_agents::{build_az, AgentSpec, AzAgent};
use tk_arena::random_openings;
use tk_core::{Agent, Budget, Color, Move, Position, Ruleset};

/// One recorded move: how deep into the game it happened, and how many
/// simulations were fresh versus carried over from the previous search on
/// that same side's own tree.
#[derive(Clone, Copy)]
struct MoveSample {
    ply: u16,
    new_sims: u64,
    carried: u64,
}

/// `--key value` and `--key=value` both work.
struct Args {
    net: PathBuf,
    tb: Option<String>,
    movetime_ms: Vec<u64>,
    games: usize,
    seed: u64,
    opening_plies: usize,
}

impl Args {
    fn parse() -> Args {
        let mut args = Args {
            net: PathBuf::from("data/nets/kazakh/v34-gen60.safetensors"),
            tb: None,
            movetime_ms: vec![100, 1600],
            games: 20,
            seed: 1_048_576,
            opening_plies: 2,
        };
        let mut raw = std::env::args().skip(1).collect::<Vec<_>>();
        raw = raw
            .into_iter()
            .flat_map(|a| match a.split_once('=') {
                Some((k, v)) if k.starts_with("--") => vec![k.to_string(), v.to_string()],
                _ => vec![a],
            })
            .collect();
        let mut it = raw.into_iter();
        while let Some(key) = it.next() {
            match key.as_str() {
                "--net" => args.net = PathBuf::from(next_value(&mut it, &key)),
                "--tb" => args.tb = Some(next_value(&mut it, &key)),
                "--movetime-ms" => {
                    args.movetime_ms = next_list(&mut it, &key)
                        .iter()
                        .map(|s| s.parse().expect("movetime is a number of milliseconds"))
                        .collect();
                }
                "--games" => args.games = next_parsed(&mut it, &key),
                "--seed" => args.seed = next_parsed(&mut it, &key),
                "--opening-plies" => args.opening_plies = next_parsed(&mut it, &key),
                other => panic!("unknown argument {other}"),
            }
        }
        args
    }
}

fn next_value(it: &mut impl Iterator<Item = String>, key: &str) -> String {
    it.next().unwrap_or_else(|| panic!("{key} needs a value"))
}

fn next_parsed<T: std::str::FromStr>(it: &mut impl Iterator<Item = String>, key: &str) -> T {
    next_value(it, key)
        .parse()
        .unwrap_or_else(|_| panic!("{key} needs a valid value"))
}

fn next_list(it: &mut impl Iterator<Item = String>, key: &str) -> Vec<String> {
    next_value(it, key)
        .split(',')
        .map(|s| s.trim().to_string())
        .collect()
}

/// Builds one `az:net=…[,tb=…]` agent for game `seed` (tree reuse between
/// moves is always on for `az`, roadmap 4.1).
fn build_reuse_agent(net: &std::path::Path, tb: Option<&str>, seed: u64) -> AzAgent {
    let mut text = format!("az:net={}", net.display());
    if let Some(tb) = tb {
        text.push_str(&format!(",tb={tb}"));
    }
    let spec = AgentSpec::parse(&text).expect("valid spec");
    build_az(&spec, seed).expect("agent should build")
}

/// Plays one game at `movetime_ms` from `opening`, alternating searches
/// between two independent `az` agents, and records every move searched by
/// either side.
fn play_one(
    rs: &Ruleset,
    net: &std::path::Path,
    tb: Option<&str>,
    opening: &[Move],
    movetime_ms: u64,
    seed: u64,
) -> Vec<MoveSample> {
    let mut white = build_reuse_agent(net, tb, seed);
    let mut black = build_reuse_agent(net, tb, seed.wrapping_add(1));
    white.new_game(rs);
    black.new_game(rs);

    let mut pos = Position::initial(rs);
    for &mv in opening {
        if pos.is_terminal(rs).is_some() {
            break;
        }
        let _ = pos.make_move(rs, mv);
    }

    let mut samples = Vec::new();
    let budget = Budget::time(Duration::from_millis(movetime_ms));
    while pos.is_terminal(rs).is_none() {
        let ply = pos.ply();
        let mover = if pos.side() == Color::White {
            &mut white
        } else {
            &mut black
        };
        let (report, insight) =
            mover.choose_with_insight(&pos, &[], budget, &AtomicBool::new(false), &mut |_| {});
        let insight = insight.expect("a real search always reports an insight here");
        samples.push(MoveSample {
            ply,
            new_sims: report.nodes,
            carried: insight.carried_visits,
        });
        let _ = pos.make_move(rs, report.best_move);
    }
    samples
}

/// Which ply bucket `ply` belongs to, for the per-bucket rows
/// [`summarize`] prints alongside the overall one.
fn bucket(ply: u16) -> &'static str {
    if ply < 40 {
        "< 40"
    } else if ply < 100 {
        "40-99"
    } else {
        ">= 100"
    }
}

/// Median of a slice, by the usual "lower of the two middles for an even
/// count" convention.
fn median(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.partial_cmp(b).expect("no NaNs in measured values"));
    values[values.len() / 2]
}

/// Prints one markdown table for `label`, one row per ply bucket (plus
/// "overall"): moves searched, mean new/carried/effective simulations,
/// median `carried/(carried+new)`, and the share of moves with any carried
/// visits at all.
fn summarize(label: &str, samples: &[MoveSample]) {
    println!("\n### {label}\n");
    println!(
        "| bucket | moves | mean new | mean carried | mean effective | median carried/(carried+new) | share carried>0 |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- |");
    for group in ["overall", "< 40", "40-99", ">= 100"] {
        let subset: Vec<&MoveSample> = if group == "overall" {
            samples.iter().collect()
        } else {
            samples.iter().filter(|s| bucket(s.ply) == group).collect()
        };
        if subset.is_empty() {
            println!("| {group} | 0 | - | - | - | - | - |");
            continue;
        }
        let n = subset.len() as f64;
        let mean_new = subset.iter().map(|s| s.new_sims as f64).sum::<f64>() / n;
        let mean_carried = subset.iter().map(|s| s.carried as f64).sum::<f64>() / n;
        let mean_effective = mean_new + mean_carried;
        let mut ratios: Vec<f64> = subset
            .iter()
            .map(|s| {
                let total = s.carried + s.new_sims;
                if total == 0 {
                    0.0
                } else {
                    s.carried as f64 / total as f64
                }
            })
            .collect();
        let median_ratio = median(&mut ratios);
        let share_carried = subset.iter().filter(|s| s.carried > 0).count() as f64 / n;
        println!(
            "| {group} | {} | {mean_new:.1} | {mean_carried:.1} | {mean_effective:.1} | \
             {median_ratio:.3} | {share_carried:.3} |",
            subset.len()
        );
    }
}

fn main() {
    let args = Args::parse();
    if !args.net.exists() {
        println!(
            "tree_reuse_visits: SKIPPED, no usable network at {} (pass --net to override)",
            args.net.display()
        );
        return;
    }

    let rs = Ruleset::kazakh();
    let openings = random_openings(&rs, args.opening_plies, args.games, args.seed);

    println!("network: {}", args.net.display());
    println!("games per control: {}", args.games);
    println!("opening plies: {}", args.opening_plies);
    println!("movetimes (ms): {:?}", args.movetime_ms);

    for &ms in &args.movetime_ms {
        let mut samples = Vec::new();
        for (i, opening) in openings.iter().enumerate() {
            let game_seed = args.seed.wrapping_add(i as u64);
            samples.extend(play_one(
                &rs,
                &args.net,
                args.tb.as_deref(),
                opening,
                ms,
                game_seed,
            ));
        }
        summarize(&format!("movetime={ms}ms"), &samples);
    }
}
