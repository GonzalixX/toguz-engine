//! Cost per evaluation of the two `az` network inputs: the 237-wide NNUE
//! `encode` and the 407-wide `encode_az` (roadmap 3.8), each with its own
//! network, at the batch sizes a Gumbel search sends (about 3.5 leaves per
//! `evaluate_batch` on kazakh, so batches 1 to 5).
//!
//! Every iteration evaluates the whole fixed corpus ([`CORPUS_LEN`]
//! positions, divisible by every batch size) in consecutive batches of `n`,
//! so the work per iteration is identical across batch sizes and the
//! per-evaluation cost is the iteration time divided by [`CORPUS_LEN`]
//! (criterion's `Throughput::Elements` prints it as elements per second).
//!
//! Groups, one benchmark id per network and batch size:
//!
//! - `net_inputs_total`: `PolicyValueNet::evaluate_batch`, i.e. encode plus
//!   forward pass, exactly what the search pays per leaf.
//! - `net_inputs_encode`: the encoding alone, written into a per-batch
//!   buffer the way `evaluate_batch` does. Depends on the input width only,
//!   so it runs once per width, not per network.
//! - `net_inputs_forward_b1`: `PolicyValueNet::evaluate_input` on inputs
//!   encoded beforehand, the forward pass alone at batch 1. A batch runs the
//!   same per-input kernel with one shared scratch buffer, so the forward
//!   cost at batch `n` is `total - encode`.
//!
//! The corpus: the end positions of the balanced opening suite
//! (`data/openings/kazakh-balanced-600.txt`), and each of them played on by
//! seeded random moves for [`PLAYOUT_PLIES`], terminals skipped, the first
//! [`CORPUS_LEN`] kept in file order. The forward pass skips zero inputs, so
//! the cost depends on the positions: real-game ones, not only the opening.
//!
//! Networks are loaded from `data/nets/kazakh/` (see [`NETS`]); a missing
//! file skips that network with a message.

use std::hint::black_box;
use std::path::Path;

use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use tk_arena::parse_opening_suite;
use tk_core::{MoveList, Position, Ruleset};
use tk_net::PolicyValueNet;
use tk_nnue::az_encoding::{encode_az, AZ_INPUT_LEN};
use tk_nnue::encoding::{encode, INPUT_LEN};

/// Networks measured, as file names under `data/nets/kazakh/`.
const NETS: [&str; 4] = [
    "fb38-control237.safetensors",
    "fb38-control237-w344.safetensors",
    "fb38-new407.safetensors",
    "fb311c-gen20.safetensors",
];

/// Batch sizes measured: where a Gumbel search lives on kazakh.
const BATCH_SIZES: [usize; 5] = [1, 2, 3, 4, 5];

/// Positions per iteration; a multiple of every size in [`BATCH_SIZES`].
const CORPUS_LEN: usize = 240;

/// Random plies played on from each opening's end position (0 = the
/// opening position itself).
const PLAYOUT_PLIES: [u16; 4] = [0, 10, 30, 60];

/// Seed of the random playouts (ADR 0019: seeds are `1048576 * K`).
const SEED: u64 = 1_048_576;

fn repo_path(rel: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(rel)
}

/// The fixed corpus described in the module documentation.
fn corpus(rs: &Ruleset) -> Vec<Position> {
    let text = std::fs::read_to_string(repo_path("data/openings/kazakh-balanced-600.txt"))
        .expect("the balanced opening suite is versioned in data/openings");
    let openings = parse_opening_suite(rs, &text).expect("the balanced suite parses");
    let mut moves = MoveList::new();
    let mut out = Vec::with_capacity(CORPUS_LEN);
    'outer: for (i, line) in openings.iter().enumerate() {
        let mut start = Position::initial(rs);
        for &mv in line {
            start.make_move(rs, mv);
        }
        for plies in PLAYOUT_PLIES {
            let mut rng = StdRng::seed_from_u64(SEED ^ ((i as u64) << 8) ^ u64::from(plies));
            let mut pos = start;
            for _ in 0..plies {
                if pos.is_terminal(rs).is_some() {
                    break;
                }
                pos.legal_moves(rs, &mut moves);
                pos.make_move(rs, moves[rng.random_range(0..moves.len())]);
            }
            if pos.is_terminal(rs).is_none() {
                out.push(pos);
                if out.len() == CORPUS_LEN {
                    break 'outer;
                }
            }
        }
    }
    assert_eq!(out.len(), CORPUS_LEN, "the suite yields enough positions");
    out
}

/// Encodes `chunk` into one freshly allocated batch buffer, as
/// `PolicyValueNet::evaluate_batch` does before its forward pass.
fn encode_batch(rs: &Ruleset, chunk: &[Position], width: usize) -> Vec<f32> {
    let mut inputs = vec![0f32; chunk.len() * width];
    let rows = chunk.iter().zip(inputs.chunks_exact_mut(width));
    if width == AZ_INPUT_LEN {
        for (pos, row) in rows {
            row.copy_from_slice(&encode_az(rs, pos));
        }
    } else {
        for (pos, row) in rows {
            row.copy_from_slice(&encode(rs, pos));
        }
    }
    inputs
}

fn bench_net_inputs(c: &mut Criterion) {
    let rs = Ruleset::kazakh();
    let positions = corpus(&rs);
    let nets: Vec<(&str, PolicyValueNet)> = NETS
        .iter()
        .filter_map(|name| {
            let path = repo_path(&format!("data/nets/kazakh/{name}"));
            match PolicyValueNet::load(&path) {
                Ok(net) => Some((name.trim_end_matches(".safetensors"), net)),
                Err(e) => {
                    println!("net_inputs: SKIPPED {name} ({e})");
                    None
                }
            }
        })
        .collect();

    let mut group = c.benchmark_group("net_inputs_encode");
    group.throughput(Throughput::Elements(CORPUS_LEN as u64));
    for (label, width) in [("encode237", INPUT_LEN), ("encode_az407", AZ_INPUT_LEN)] {
        for n in BATCH_SIZES {
            group.bench_function(BenchmarkId::new(label, format!("batch{n}")), |b| {
                b.iter(|| {
                    for chunk in black_box(&positions).chunks_exact(n) {
                        black_box(encode_batch(&rs, chunk, width));
                    }
                })
            });
        }
    }
    group.finish();

    let mut group = c.benchmark_group("net_inputs_forward_b1");
    group.throughput(Throughput::Elements(CORPUS_LEN as u64));
    for (label, net) in &nets {
        let inputs = encode_batch(&rs, &positions, net.input_len());
        group.bench_function(*label, |b| {
            b.iter(|| {
                for input in black_box(&inputs).chunks_exact(net.input_len()) {
                    black_box(net.evaluate_input(input));
                }
            })
        });
    }
    group.finish();

    let mut group = c.benchmark_group("net_inputs_total");
    group.throughput(Throughput::Elements(CORPUS_LEN as u64));
    for (label, net) in &nets {
        for n in BATCH_SIZES {
            group.bench_function(BenchmarkId::new(*label, format!("batch{n}")), |b| {
                b.iter(|| {
                    for chunk in black_box(&positions).chunks_exact(n) {
                        black_box(net.evaluate_batch(&rs, chunk));
                    }
                })
            });
        }
    }
    group.finish();
}

criterion_group!(benches, bench_net_inputs);
criterion_main!(benches);
