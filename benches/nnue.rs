//! Benchmark of the NNUE leaf evaluation (`tk-nnue`, ADR 0015).
//!
//! Measurement (a) of ADR 0015 D5 (Fase 4, Paso 6): the cost of one full
//! recomputation of the network on a position. Today that is the only
//! implementation there is (`QuantizedNetwork::evaluate_position` keeps no
//! state between calls), so this file measures the baseline that any
//! incremental update would have to beat; measurement (b) — nodes per second
//! of a real search — lives in `search_nnue.rs`.
//!
//! The corpus is sampled exactly like in `eval.rs`: seeded random games,
//! positions kept at a fixed ply, so the numbers are directly comparable
//! against the `evaluate` group of that file.
//!
//! Two groups:
//!
//! - `nnue`: `encode` + quantised forward pass, i.e. everything a leaf pays.
//! - `nnue_encode`: `encode` alone. The difference bounds how much of the
//!   cost sits in the forward pass, which is the part an incremental
//!   accumulator could shave (it would save the input encoding and the fc1
//!   matmul, not fc2..fc4).
//!
//! On top of the two groups, `bench_nnue` prints once how many pits and how
//! many input features a single move changes. That is the number the whole
//! D5 decision hangs on: an incremental accumulator only pays off when a move
//! touches few inputs, and in this game a sowing can touch up to 18 pits.

use criterion::{black_box, criterion_group, criterion_main, Criterion, Throughput};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use tk_core::{MoveList, Position, Ruleset};
use tk_nnue::encoding::encode;
use tk_nnue::quant::QuantizedNetwork;

const SEED: u64 = 0x_7047_557A_0000_0004;
const SAMPLES: usize = 256;

/// The full-game network (Fase 4, Paso 3). Gitignored, so it may be absent on
/// a fresh checkout.
const KAZAKH_NET: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../experiments/nets/kazakh/nnue-v1.safetensors"
);

/// The Bestemshi fixture used by `tk-nnue`'s own correspondence tests, always
/// present in the repository; the fallback when `KAZAKH_NET` is missing.
const BESTEMSHI_NET: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../crates/tk-nnue/tests/fixtures/reference.safetensors"
);

/// Picks the network to measure: the full game when its weights are on disk,
/// Bestemshi otherwise. Returns the ruleset that matches the chosen network,
/// because the input encoding is ruleset-dependent.
fn network() -> (Ruleset, QuantizedNetwork, &'static str) {
    if let Ok(net) = QuantizedNetwork::load(KAZAKH_NET) {
        (Ruleset::kazakh(), net, "kazakh/nnue-v1")
    } else {
        let net = QuantizedNetwork::load(BESTEMSHI_NET).expect("reference fixture must load");
        (Ruleset::bestemshi(), net, "bestemshi/reference")
    }
}

fn sample(rs: &Ruleset, target_ply: u16, seed: u64) -> Vec<Position> {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut out = Vec::with_capacity(SAMPLES);
    let mut moves = MoveList::new();
    while out.len() < SAMPLES {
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
                out.push(pos);
                break;
            }
            let m = moves[rng.random_range(0..moves.len())];
            pos.make_move(rs, m);
        }
    }
    out
}

/// Prints how much of the input vector one move invalidates: the number of
/// pits whose stone count changes and the number of the `INPUT_LEN` features
/// whose value changes, averaged over every legal move of a corpus, plus the
/// worst case. Not a criterion group: it is a property of the game and the
/// encoding, not a time, and it is what decides whether an incremental
/// accumulator can ever pay for itself (ADR 0015 D5).
fn report_move_deltas(rs: &Ruleset, corpus: &[Position], label: &str) {
    let pits = usize::from(rs.pits_per_side);
    let (mut moves_seen, mut pits_sum, mut inputs_sum) = (0usize, 0usize, 0usize);
    let (mut pits_max, mut inputs_max) = (0usize, 0usize);

    for pos in corpus {
        let before = encode(rs, pos);
        for &m in pos.legal_move_list(rs).iter() {
            let mut after_pos = *pos;
            after_pos.make_move(rs, m);

            let changed_pits = [tk_core::Color::White, tk_core::Color::Black]
                .into_iter()
                .flat_map(|c| (0..pits).map(move |i| (c, i)))
                .filter(|&(c, i)| pos.row_pit(rs, c, i) != after_pos.row_pit(rs, c, i))
                .count();
            let after = encode(rs, &after_pos);
            let changed_inputs = before
                .iter()
                .zip(after.iter())
                .filter(|(a, b)| a != b)
                .count();

            moves_seen += 1;
            pits_sum += changed_pits;
            inputs_sum += changed_inputs;
            pits_max = pits_max.max(changed_pits);
            inputs_max = inputs_max.max(changed_inputs);
        }
    }

    let n = moves_seen as f64;
    println!(
        "nnue/delta/{label}: {moves_seen} moves; pits changed {:.1} avg, {pits_max} max (of {}); \
         inputs changed {:.1} avg, {inputs_max} max (of {})",
        pits_sum as f64 / n,
        2 * pits,
        inputs_sum as f64 / n,
        tk_nnue::encoding::INPUT_LEN,
    );
}

fn bench_nnue(c: &mut Criterion) {
    let (rs, net, name) = network();
    println!("nnue: network {name}");
    let mut group = c.benchmark_group("nnue");
    for (label, ply) in [("opening", 4u16), ("midgame", 40), ("endgame", 100)] {
        let corpus = sample(&rs, ply, SEED ^ u64::from(ply));
        report_move_deltas(&rs, &corpus, label);
        group.throughput(Throughput::Elements(corpus.len() as u64));
        group.bench_function(label, |b| {
            b.iter(|| {
                let mut acc = 0i32;
                for pos in &corpus {
                    acc += i32::from(net.evaluate_position(&rs, black_box(pos)).raw());
                }
                acc
            })
        });
    }
    group.finish();
}

fn bench_encode(c: &mut Criterion) {
    let (rs, _net, _name) = network();
    let mut group = c.benchmark_group("nnue_encode");
    for (label, ply) in [("opening", 4u16), ("midgame", 40), ("endgame", 100)] {
        let corpus = sample(&rs, ply, SEED ^ u64::from(ply));
        group.throughput(Throughput::Elements(corpus.len() as u64));
        group.bench_function(label, |b| {
            b.iter(|| {
                let mut acc = 0f32;
                for pos in &corpus {
                    acc += encode(&rs, black_box(pos))[0];
                }
                acc
            })
        });
    }
    group.finish();
}

criterion_group!(benches, bench_nnue, bench_encode);
criterion_main!(benches);
