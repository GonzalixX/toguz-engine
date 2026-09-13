//! Placeholder benchmark so `cargo bench --workspace --no-run` compiles.
//! Real move-generation benchmarks (`legal_moves`, `make_move`/`unmake_move`,
//! `perft(6)`) land alongside the corresponding `tk-core` functionality.

use criterion::{black_box, criterion_group, criterion_main, Criterion};

fn trivial_addition(c: &mut Criterion) {
    c.bench_function("trivial_addition", |b| {
        b.iter(|| black_box(1) + black_box(1))
    });
}

criterion_group!(benches, trivial_addition);
criterion_main!(benches);
