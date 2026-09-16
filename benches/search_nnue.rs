//! Nodes per second of a real search with an NNUE network loaded, against the
//! same search with the classic evaluation (`tk-eval`).
//!
//! Measurement (b) of ADR 0015 D5 (Fase 4, Paso 6): the microbenchmark of
//! `nnue.rs` measures one evaluation in isolation, which need not reflect the
//! cache behaviour of a full search; the decision between full recomputation
//! and an incremental update is taken on the nodes per second measured here.
//!
//! Same corpus as the `search` group of `search.rs` (the initial position plus
//! nine positions sampled from seeded random games at plies 10, 20, …, 90) and
//! the same protocol (fresh searcher state per run, `iter_custom` timing the
//! search itself), with two searchers per position:
//!
//! - `classic`: `tk_eval::evaluate` at every leaf.
//! - `nnue`: the quantised network at every leaf (`Searcher::load_nnue`).
//!
//! The two searchers do **not** explore the same tree: a different leaf
//! evaluation changes the bounds and therefore the cutoffs, so the node counts
//! differ. That is why the figure to compare is nodes per second (cost per
//! node), and the printed node count of each run is kept next to it.

use std::path::Path;
use std::time::{Duration, Instant};

use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use tk_core::{Budget, MoveList, Position, Ruleset};
use tk_eval::Weights;
use tk_search::{Options, Searcher};

/// Same seed as `search.rs`, so the corpus is literally the same one and the
/// `classic` numbers here can be read against the `search` group there.
const SEED: u64 = 0x_7047_557A_0000_0003;

/// Fixed depth of both searchers. Lower than the depth 7 of `search.rs`
/// because the NNUE leaf costs about two orders of magnitude more than
/// `tk_eval::evaluate`, and a depth-7 NNUE search of the ten positions would
/// make a criterion run take tens of minutes; depth 5 keeps every single run
/// under a second while still building a real tree (transposition table,
/// ordering and iterative deepening all active).
const DEPTH: u8 = 5;

/// Transposition table size of every searcher in this file (as in `search.rs`).
const HASH_MB: usize = 16;

/// The full-game network (Fase 4, Paso 3); gitignored, may be absent.
const KAZAKH_NET: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../experiments/nets/kazakh/nnue-v1.safetensors"
);

/// Always-present Bestemshi fixture, used when `KAZAKH_NET` is missing.
const BESTEMSHI_NET: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../crates/tk-nnue/tests/fixtures/reference.safetensors"
);

/// Picks the network to measure and the ruleset it was trained for.
fn network() -> (Ruleset, &'static str, &'static str) {
    if Path::new(KAZAKH_NET).exists() {
        (Ruleset::kazakh(), KAZAKH_NET, "kazakh/nnue-v1")
    } else {
        (Ruleset::bestemshi(), BESTEMSHI_NET, "bestemshi/reference")
    }
}

/// Plays one seeded random game and returns the position at `target_ply`.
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

fn options() -> Options {
    Options {
        hash_mb: HASH_MB,
        ..Options::default()
    }
}

/// Runs one search from a clean state and returns `(elapsed, nodes)`.
fn timed_search(searcher: &mut Searcher, pos: &Position, rs: &Ruleset) -> (Duration, u64) {
    searcher.new_game();
    let start = Instant::now();
    let report = searcher.search(pos, rs, Budget::depth(DEPTH), &mut |_| {});
    (start.elapsed(), report.nodes)
}

fn bench_search_nnue(c: &mut Criterion) {
    let (rs, net_path, net_name) = network();
    println!("search_nnue: network {net_name}, depth {DEPTH}");

    let mut classic = Searcher::new(Weights::default(), options());
    let mut nnue = Searcher::new(Weights::default(), options());
    nnue.load_nnue(net_path).expect("network must load");

    let mut group = c.benchmark_group("search_nnue");
    group.sample_size(10);
    for (label, pos) in corpus(&rs) {
        for engine in ["classic", "nnue"] {
            let searcher = if engine == "classic" {
                &mut classic
            } else {
                &mut nnue
            };
            let (t, nodes) = timed_search(searcher, &pos, &rs);
            println!(
                "search_nnue/{engine}/{label}: {nodes} nodes, {:.1} ms, {:.3} M nodes/s",
                t.as_secs_f64() * 1e3,
                nodes as f64 / t.as_secs_f64() / 1e6
            );
            group.throughput(Throughput::Elements(nodes));
            group.bench_with_input(BenchmarkId::new(engine, &label), &pos, |b, pos| {
                b.iter_custom(|iters| {
                    let mut total = Duration::ZERO;
                    for _ in 0..iters {
                        total += timed_search(searcher, pos, &rs).0;
                    }
                    total
                })
            });
        }
    }
    group.finish();
}

criterion_group!(benches, bench_search_nnue);
criterion_main!(benches);
