//! Benchmark of the search (`tk-search`, ADR 0011).
//!
//! Phase 2 asks for more than 2 M nodes per second per core in the full game
//! (kazakh, single thread, release). Two groups:
//!
//! - `search`: ten kazakh positions (the initial one plus nine sampled from
//!   seeded random games at plies 10, 20, …, 90) searched to a fixed depth
//!   with the default options. Criterion reports nodes per second; the node
//!   count of each position is printed once so that a change that alters the
//!   tree (ordering, pruning) is visible next to one that only makes the
//!   same tree faster.
//! - `search_components`: the initial position searched one ply deeper with
//!   every ordering component switched off in turn (plus the static-gain
//!   preview restricted to deeper nodes). What matters here is the
//!   wall-clock time at fixed depth, not nodes per second: a heuristic that
//!   halves the nodes but costs more than it saves is a net loss.
//!
//! Every measurement starts from a fresh searcher state (`new_game`, which
//! clears the table, killers and history) so that consecutive iterations
//! search exactly the same tree.

use std::time::{Duration, Instant};

use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use tk_core::{Budget, MoveList, Position, Ruleset};
use tk_eval::Weights;
use tk_search::{Options, Searcher};

/// Base seed for the sampler. Changing it changes the corpus and invalidates
/// any comparison against previously recorded results.
const SEED: u64 = 0x_7047_557A_0000_0003;

/// Nominal depth of the `search` group.
const DEPTH: u8 = 7;

/// Nominal depth of the `search_components` group.
const COMPONENTS_DEPTH: u8 = 8;

/// Transposition table size of every searcher in this file.
const HASH_MB: usize = 16;

/// Plays one seeded random game and returns the position at `target_ply`
/// (retrying with the next game when the game ends earlier).
fn sample(rs: &Ruleset, target_ply: u16, seed: u64) -> Position {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut moves = MoveList::new();
    loop {
        let mut pos = Position::initial(rs);
        loop {
            if pos.is_terminal(rs).is_some() {
                break;
            }
            pos.legal_moves(rs, &mut moves);
            if moves.is_empty() {
                break;
            }
            if pos.ply() == target_ply {
                return pos;
            }
            let m = moves[rng.random_range(0..moves.len())];
            pos.make_move(rs, m);
        }
    }
}

/// The ten positions of the `search` group with their labels.
fn corpus(rs: &Ruleset) -> Vec<(String, Position)> {
    let mut out = vec![("ply000".to_string(), Position::initial(rs))];
    for ply in (10u16..=90).step_by(10) {
        out.push((
            format!("ply{ply:03}"),
            sample(rs, ply, SEED ^ u64::from(ply)),
        ));
    }
    out
}

fn options(hash_mb: usize) -> Options {
    Options {
        hash_mb,
        ..Options::default()
    }
}

/// Runs one search from a clean state and returns `(elapsed, nodes)`.
fn timed_search(
    searcher: &mut Searcher,
    pos: &Position,
    rs: &Ruleset,
    depth: u8,
) -> (Duration, u64) {
    searcher.new_game();
    let start = Instant::now();
    let report = searcher.search(pos, rs, Budget::depth(depth), &mut |_| {});
    (start.elapsed(), report.nodes)
}

fn bench_search(c: &mut Criterion) {
    let rs = Ruleset::kazakh();
    let mut group = c.benchmark_group("search");
    group.sample_size(20);
    let mut searcher = Searcher::new(Weights::default(), options(HASH_MB));
    let mut total_nodes = 0u64;
    let mut total_time = Duration::ZERO;
    for (label, pos) in corpus(&rs) {
        let (t, nodes) = timed_search(&mut searcher, &pos, &rs, DEPTH);
        println!(
            "search/{label}: depth {DEPTH}, {nodes} nodes, {:.1} ms, {:.3} M nodes/s  [{}]",
            t.as_secs_f64() * 1e3,
            nodes as f64 / t.as_secs_f64() / 1e6,
            pos.to_tkfen(&rs)
        );
        total_nodes += nodes;
        total_time += t;
        group.throughput(Throughput::Elements(nodes));
        group.bench_with_input(BenchmarkId::from_parameter(&label), &pos, |b, pos| {
            b.iter_custom(|iters| {
                let mut total = Duration::ZERO;
                for _ in 0..iters {
                    total += timed_search(&mut searcher, pos, &rs, DEPTH).0;
                }
                total
            })
        });
    }
    println!(
        "search/total: {total_nodes} nodes in {:.1} ms (single run each), {:.3} M nodes/s",
        total_time.as_secs_f64() * 1e3,
        total_nodes as f64 / total_time.as_secs_f64() / 1e6
    );
    group.finish();
}

fn bench_components(c: &mut Criterion) {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let base = options(HASH_MB);
    let variants: [(&str, Options); 7] = [
        ("all", base),
        (
            "static_min_depth_3",
            Options {
                static_order_min_depth: 3,
                ..base
            },
        ),
        (
            "static_min_depth_4",
            Options {
                static_order_min_depth: 4,
                ..base
            },
        ),
        (
            "no_static_order",
            Options {
                static_order: false,
                ..base
            },
        ),
        (
            "no_killers",
            Options {
                killers: false,
                ..base
            },
        ),
        (
            "no_history",
            Options {
                history: false,
                ..base
            },
        ),
        (
            "no_tt_move",
            Options {
                tt_move: false,
                ..base
            },
        ),
    ];
    let mut group = c.benchmark_group("search_components");
    group.sample_size(10);
    for (label, opts) in variants {
        let mut searcher = Searcher::new(Weights::default(), opts);
        let (t, nodes) = timed_search(&mut searcher, &pos, &rs, COMPONENTS_DEPTH);
        println!(
            "search_components/{label}: depth {COMPONENTS_DEPTH}, {nodes} nodes, {:.1} ms, {:.3} M nodes/s",
            t.as_secs_f64() * 1e3,
            nodes as f64 / t.as_secs_f64() / 1e6
        );
        group.bench_function(label, |b| {
            b.iter_custom(|iters| {
                let mut total = Duration::ZERO;
                for _ in 0..iters {
                    total += timed_search(&mut searcher, &pos, &rs, COMPONENTS_DEPTH).0;
                }
                total
            })
        });
    }
    group.finish();
}

criterion_group!(benches, bench_search, bench_components);
criterion_main!(benches);
