//! Micro- and macro-benchmarks for the `tk-core` rules engine.
//!
//! Phase 0 acceptance criterion 7 of the brief asks for more than 20 M
//! `make_move` + `unmake_move` pairs per second and per core; the
//! `make_unmake` group below is the one that answers it, reported directly as
//! a throughput in moves per second.
//!
//! # Reproducible position set
//!
//! Micro-benchmarks run over a fixed corpus of positions rather than over the
//! initial position alone, because the cost of a move depends on how many
//! stones the source pit holds (a 40-stone pit sows two full laps) and on
//! whether tuzdiks are on the board. The corpus is built by playing random
//! games from [`Position::initial`] with a hard-coded seed and keeping the
//! position reached at a fixed ply; a game that ends before that ply is
//! discarded and the next one is played. Same seed, same corpus, on every
//! machine and every run, so numbers from different commits are comparable.
//!
//! The sampled plies per rule set come from the observed length of random
//! games (median 119 plies for kazakh, 71 for kozdatu, 57 for bestemshi), so
//! that "midgame" and "endgame" are actually reachable often enough.
//!
//! Criterion is single-threaded on purpose: the criterion of the brief is per
//! core, and the parallel driver lives in `tk-tools`.

use criterion::{black_box, criterion_group, criterion_main, Criterion, Throughput};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use tk_core::perft::{perft, perft_stats};
use tk_core::{MoveList, Position, Ruleset};

/// Base seed for the sampler. Changing it changes the corpus and invalidates
/// any comparison against previously recorded results.
const SEED: u64 = 0x_7047_557A_0000_0001;

/// Positions kept per rule set and phase.
const SAMPLES_PER_PHASE: usize = 64;

/// Depth of the macro-benchmark; `perft(6)` is 360 035 leaves and 409 114
/// visited nodes from the initial kazakh position (see `tests/perft.rs`).
const PERFT_DEPTH: u32 = 6;

/// Labels of the three game phases, in the order of [`Suite::plies`].
const PHASES: [&str; 3] = ["opening", "midgame", "endgame"];

/// A rule set together with the plies at which its corpus is sampled.
struct Suite {
    name: &'static str,
    rs: Ruleset,
    plies: [u16; 3],
}

/// One benchmarked node: a position and every legal move in it.
///
/// Storing the move list alongside the position lets `make_unmake` copy the
/// position once per node and then play and take back each of its moves on
/// that same copy, which is exactly what a search does at an interior node.
type Node = (Position, MoveList);

/// Plays seeded random games and keeps the position reached at `target_ply`.
///
/// Terminal positions are skipped: a search never expands them, and the
/// `make_unmake` loop needs at least one legal move.
fn sample_nodes(rs: &Ruleset, target_ply: u16, count: usize, seed: u64) -> Vec<Node> {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut out = Vec::with_capacity(count);
    let mut moves = MoveList::new();
    let mut games = 0u32;
    while out.len() < count {
        games += 1;
        assert!(
            games < 100_000,
            "could not reach ply {target_ply} often enough with this rule set"
        );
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
                out.push((pos, moves));
                break;
            }
            let m = moves[rng.random_range(0..moves.len())];
            pos.make_move(rs, m);
        }
    }
    out
}

/// The corpus of every suite, sampled once and reused by all the groups.
fn corpora() -> Vec<(&'static Suite, [Vec<Node>; 3])> {
    static SUITES: [Suite; 3] = [
        Suite {
            name: "kazakh",
            rs: Ruleset::kazakh(),
            plies: [4, 40, 100],
        },
        Suite {
            name: "kozdatu",
            rs: Ruleset::kozdatu(),
            plies: [4, 30, 70],
        },
        Suite {
            name: "bestemshi",
            rs: Ruleset::bestemshi(),
            plies: [4, 20, 45],
        },
    ];

    SUITES
        .iter()
        .enumerate()
        .map(|(s, suite)| {
            let sets = std::array::from_fn(|p| {
                let seed = SEED
                    .wrapping_add((s as u64) << 32)
                    .wrapping_add(p as u64 + 1);
                sample_nodes(&suite.rs, suite.plies[p], SAMPLES_PER_PHASE, seed)
            });
            (suite, sets)
        })
        .collect()
}

/// Total number of legal moves stored in a corpus slice.
fn move_count(nodes: &[Node]) -> u64 {
    nodes.iter().map(|(_, m)| m.len() as u64).sum()
}

/// `legal_moves` over the whole corpus, reported in positions per second.
fn bench_legal_moves(c: &mut Criterion, corpora: &[(&Suite, [Vec<Node>; 3])]) {
    let mut group = c.benchmark_group("legal_moves");
    for (suite, sets) in corpora {
        for (p, nodes) in sets.iter().enumerate() {
            group.throughput(Throughput::Elements(nodes.len() as u64));
            let id = format!("{}/{}", suite.name, PHASES[p]);
            group.bench_function(id, |b| {
                let mut out = MoveList::new();
                b.iter(|| {
                    for (pos, _) in nodes {
                        pos.legal_moves(&suite.rs, &mut out);
                        black_box(&out);
                    }
                });
            });
        }
    }
    group.finish();
}

/// The acceptance-criterion benchmark: `make_move` + `unmake_move` per legal
/// move, reported in moves per second.
fn bench_make_unmake(c: &mut Criterion, corpora: &[(&Suite, [Vec<Node>; 3])]) {
    let mut group = c.benchmark_group("make_unmake");
    for (suite, sets) in corpora {
        for (p, nodes) in sets.iter().enumerate() {
            group.throughput(Throughput::Elements(move_count(nodes)));
            let id = format!("{}/{}", suite.name, PHASES[p]);
            group.bench_function(id, |b| {
                b.iter(|| {
                    for (node, moves) in nodes {
                        let mut pos = *node;
                        for m in moves.iter() {
                            let undo = pos.make_move(&suite.rs, *m);
                            black_box(&pos);
                            pos.unmake_move(undo);
                        }
                    }
                });
            });
        }
    }
    group.finish();
}

/// Full Zobrist recomputation, for comparison against the incremental update
/// that `make_move` performs (ADR 0004).
fn bench_compute_key(c: &mut Criterion, corpora: &[(&Suite, [Vec<Node>; 3])]) {
    let mut group = c.benchmark_group("compute_key");
    for (suite, sets) in corpora {
        for (p, nodes) in sets.iter().enumerate() {
            group.throughput(Throughput::Elements(nodes.len() as u64));
            let id = format!("{}/{}", suite.name, PHASES[p]);
            group.bench_function(id, |b| {
                b.iter(|| {
                    let mut acc = 0u64;
                    for (pos, _) in nodes {
                        acc ^= pos.compute_key();
                    }
                    black_box(acc)
                });
            });
        }
    }
    group.finish();
}

/// `perft(6)` from the initial kazakh position, reported in nodes per second.
///
/// This is the end-to-end figure: move generation, make, unmake, terminal
/// detection and the recursion itself, with no corpus to keep warm in cache.
fn bench_perft(c: &mut Criterion) {
    let rs = Ruleset::kazakh();
    let start = Position::initial(&rs);
    let nodes = perft_stats(&start, &rs, PERFT_DEPTH).nodes;

    let mut group = c.benchmark_group("perft");
    group.throughput(Throughput::Elements(nodes));
    group.bench_function(format!("kazakh/depth{PERFT_DEPTH}"), |b| {
        b.iter(|| perft(black_box(&start), black_box(&rs), PERFT_DEPTH));
    });
    group.finish();
}

fn benches(c: &mut Criterion) {
    let corpora = corpora();
    bench_legal_moves(c, &corpora);
    bench_make_unmake(c, &corpora);
    bench_compute_key(c, &corpora);
    bench_perft(c);
}

criterion_group!(movegen, benches);
criterion_main!(movegen);
