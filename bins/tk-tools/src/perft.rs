//! `perft` subcommand: enumerates the game tree from the initial position,
//! one depth at a time, splitting the tree at ply 2 and sharing the subtrees
//! out with rayon.

use std::time::{Duration, Instant};

use rayon::prelude::*;

use tk_core::perft::{perft, perft_stats, PerftStats};
use tk_core::{Position, Ruleset};

/// Enumerates depths `1..=depth` (or only `depth`), printing one row each.
pub(crate) fn run(rs: &Ruleset, name: &str, depth: u32, want_stats: bool, final_only: bool) {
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
