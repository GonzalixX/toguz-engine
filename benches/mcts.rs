//! Benchmark of `tk-search::mcts`'s wall-clock behaviour under a
//! `movetime`-shaped `Budget::time` (`CHECK_EVERY`, Fase 6 Paso 2, brief §8
//! "medir antes de optimizar").
//!
//! `MctsSearcher::search` and `search_gumbel` only look at the wall clock
//! every `CHECK_EVERY` simulations, and the `uct` agent measured 19 timeouts
//! out of 24 games at `movetime=1000` (`experiments/ELO.md` §"Anomalía: `uct`
//! se pasa de reloj a `movetime=1000`"). This file answers the question the
//! plan asks before choosing a fix: how much does consulting `Instant::now()`
//! on every single simulation actually cost, in throughput terms, against
//! the two extremes of per-simulation cost — [`UniformRollout`] (cheapest:
//! the clock check is *relatively* most expensive here) and a
//! network-sized evaluator? And, once that turned out not to be the
//! dominant cause on its own (see `crates/tk-search/src/mcts.rs`'s
//! `CHECK_EVERY`/`Children` doc comments for the rest of the investigation,
//! which this benchmark's `mcts_clock_overshoot` group also exercises
//! end-to-end), how far past the requested budget does a real search
//! actually return?
//!
//! Two groups:
//!
//! - `mcts_instant_now`: the raw cost of one `Instant::now()` call, for
//!   scale.
//! - `mcts_clock_overshoot`: runs a real `movetime`-shaped search
//!   (`Budget::time(1000 ms)`, the exact control that failed in the arena)
//!   and reports how far past the requested budget the call actually
//!   returns — the number that matters, not an abstract nodes/sec figure.
//!   Measured for `UniformRollout` and for a synthetic "network-shaped"
//!   evaluator whose `evaluate()` is calibrated to burn roughly the ~6.4 µs
//!   per call measured for a real (if minimal-weight) network in
//!   `docs/adr/0016-mcts-gumbel-alphazero.md`'s addendum "Paso 5". A real
//!   network evaluator (`tk_net::PolicyValueNet`) is not used here on
//!   purpose: `tk-net` is the only crate in the workspace meant to link
//!   `ort` (ADR 0016 D3), and pulling that into `tk-benches` just for this
//!   one measurement would be a heavier dependency than the question
//!   warrants; a calibrated busy loop reproduces the *relevant* property
//!   (per-simulation cost roughly 3 orders of magnitude above
//!   `UniformRollout`'s) without it.

use std::time::{Duration, Instant};

use criterion::{criterion_group, criterion_main, Criterion};
use tk_core::{Budget, MoveList, Position, Ruleset};
use tk_search::mcts::{
    LeafEval, LeafEvaluator, MctsOptions, MctsSearcher, Selection, UniformRollout,
};

/// The `movetime` this file mimics: the exact control that produced the 19
/// timeouts out of 24 games recorded in `experiments/ELO.md`.
const MOVETIME: Duration = Duration::from_millis(1000);

/// A leaf evaluator whose `evaluate()` costs roughly as much as a real
/// network's, without linking one (see this file's module doc). Delegates
/// to [`UniformRollout`] for the actual priors/value after burning cycles,
/// so its output is just as usable by the tree as the baseline evaluator.
struct NetworkLikeEvaluator {
    rollout: UniformRollout,
    busy_iters: u64,
}

impl NetworkLikeEvaluator {
    /// Calibrates `busy_iters` so that the burn loop below takes roughly
    /// `target` wall-clock time, timed once at start-up (not inside any
    /// measured closure).
    fn new(seed: u64, target: Duration) -> Self {
        const PROBE_ITERS: u64 = 200_000;
        let start = Instant::now();
        let mut acc = 0u64;
        for i in 0..PROBE_ITERS {
            acc = acc.wrapping_add(i).wrapping_mul(0x_2545_F491_4F6C_DD1D);
        }
        std::hint::black_box(acc);
        let probe_elapsed = start.elapsed();
        let ns_per_iter = (probe_elapsed.as_nanos() as f64 / PROBE_ITERS as f64).max(0.01);
        let busy_iters = (target.as_nanos() as f64 / ns_per_iter).round() as u64;
        NetworkLikeEvaluator {
            rollout: UniformRollout::new(seed),
            busy_iters: busy_iters.max(1),
        }
    }
}

impl LeafEvaluator for NetworkLikeEvaluator {
    fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval {
        let mut acc = 0u64;
        for i in 0..self.busy_iters {
            acc = acc.wrapping_add(i).wrapping_mul(0x_2545_F491_4F6C_DD1D);
        }
        std::hint::black_box(acc);
        self.rollout.evaluate(rs, pos, legal)
    }
}

fn bench_instant_now(c: &mut Criterion) {
    c.bench_function("mcts_instant_now", |b| {
        b.iter(Instant::now);
    });
}

/// Runs one `movetime`-bounded search and returns how far past `MOVETIME`
/// the call actually returned, plus the nodes it reported.
fn timed_overshoot<E: LeafEvaluator>(
    searcher: &mut MctsSearcher<E>,
    pos: &Position,
    rs: &Ruleset,
) -> (Duration, u64) {
    let start = Instant::now();
    let report = searcher.search(pos, rs, Budget::time(MOVETIME));
    let elapsed = start.elapsed();
    (elapsed.saturating_sub(MOVETIME), report.nodes)
}

fn bench_clock_overshoot(c: &mut Criterion) {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let mut group = c.benchmark_group("mcts_clock_overshoot");
    group.sample_size(10); // each iteration is ~1 s by construction

    group.bench_function("uniform_rollout_movetime_1000ms", |b| {
        b.iter_custom(|iters| {
            let mut total = Duration::ZERO;
            for i in 0..iters {
                let mut searcher = MctsSearcher::new(
                    UniformRollout::new(i + 1),
                    MctsOptions {
                        selection: Selection::Uct { c: 1.4 },
                        simulations: 1,
                    },
                );
                let (overshoot, nodes) = timed_overshoot(&mut searcher, &pos, &rs);
                println!(
                    "uniform_rollout movetime=1000ms: overshoot={:?} nodes={nodes}",
                    overshoot
                );
                total += overshoot;
            }
            total
        })
    });

    group.bench_function("network_like_movetime_1000ms", |b| {
        b.iter_custom(|iters| {
            let mut total = Duration::ZERO;
            for i in 0..iters {
                let mut searcher = MctsSearcher::new(
                    NetworkLikeEvaluator::new(i + 1, Duration::from_micros(6)),
                    MctsOptions {
                        selection: Selection::Uct { c: 1.4 },
                        simulations: 1,
                    },
                );
                let (overshoot, nodes) = timed_overshoot(&mut searcher, &pos, &rs);
                println!(
                    "network_like movetime=1000ms: overshoot={:?} nodes={nodes}",
                    overshoot
                );
                total += overshoot;
            }
            total
        })
    });

    group.finish();
}

criterion_group!(benches, bench_instant_now, bench_clock_overshoot);
criterion_main!(benches);
