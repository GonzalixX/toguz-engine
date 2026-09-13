//! Benchmark of the static evaluation (`tk-eval`, ADR 0012).
//!
//! Phase 2 asks for more than 2 M nodes per second per core; the evaluation
//! runs once per leaf, so its cost bounds the whole search. The corpus is
//! sampled like in `movegen.rs`: seeded random games, positions kept at a
//! fixed ply, so numbers across commits are comparable.

use criterion::{black_box, criterion_group, criterion_main, Criterion, Throughput};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use tk_core::{MoveList, Position, Ruleset};
use tk_eval::{evaluate, Weights};

const SEED: u64 = 0x_7047_557A_0000_0002;
const SAMPLES: usize = 256;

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

fn bench_evaluate(c: &mut Criterion) {
    let rs = Ruleset::kazakh();
    let w = Weights::default();
    let mut group = c.benchmark_group("evaluate");
    for (label, ply) in [("opening", 4u16), ("midgame", 40), ("endgame", 100)] {
        let corpus = sample(&rs, ply, SEED ^ u64::from(ply));
        group.throughput(Throughput::Elements(corpus.len() as u64));
        group.bench_function(label, |b| {
            b.iter(|| {
                let mut acc = 0i32;
                for pos in &corpus {
                    acc += i32::from(evaluate(black_box(pos), &rs, &w).raw());
                }
                acc
            })
        });
    }
    group.finish();
}

criterion_group!(benches, bench_evaluate);
criterion_main!(benches);
