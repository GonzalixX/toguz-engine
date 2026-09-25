//! Benchmark of `tk-search::mcts`'s wall-clock behaviour under a
//! `movetime`-shaped `Budget::time` (`CHECK_EVERY`, Fase 6 Paso 2, brief §8
//! "medir antes de optimizar").
//!
//! `MctsSearcher::search` and `search_gumbel` only look at the wall clock
//! every `CHECK_EVERY` simulations, and the `uct` agent measured 19 timeouts
//! out of 24 games at `movetime=1000`
//! (`experiments/log/2026-09-17-champion-network-duel-whole-panel.md`
//! §"Anomaly: `uct` runs out of clock at `movetime=1000`"). This file
//! answers the question the
//! plan asks before choosing a fix: how much does consulting `Instant::now()`
//! on every single simulation actually cost, in throughput terms, against
//! the two extremes of per-simulation cost — [`UniformRollout`] (cheapest:
//! the clock check is *relatively* most expensive here) and a
//! network-sized evaluator? And, once that turned out not to be the
//! dominant cause on its own (see `crates/tk-search/src/mcts/node.rs`'s
//! `CHECK_EVERY`/`Children` doc comments for the rest of the investigation,
//! which this benchmark's `mcts_clock_overshoot` group also exercises
//! end-to-end), how far past the requested budget does a real search
//! actually return?
//!
//! Three groups:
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
//! - `mcts_gumbel_time_budget`: simulations/second of
//!   [`tk_search::mcts::MctsSearcher::search_gumbel`] as a function of the
//!   wall-clock budget it is given, with the champion network on `kazakh`
//!   (`docs/roadmap.md` item 1.2). This one *does* link `tk-net`, unlike
//!   `mcts_clock_overshoot` above: the question it answers (where the node
//!   arena stops being pre-sized for the budget, see
//!   [`bench_gumbel_time_budget`]) depends on the real per-simulation cost
//!   of the real network, since that is what fixes how fast the arena
//!   fills. A calibrated busy loop could not place that threshold.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion, SamplingMode};
use rand::{rngs::StdRng, Rng, SeedableRng};
use tk_agents::az;
use tk_agents::net_eval::NetworkEvaluator;
use tk_core::{Budget, MoveList, Position, Ruleset};
use tk_net::PolicyValueNet;
use tk_search::mcts::{
    GumbelOptions, LeafEval, LeafEvaluator, MctsOptions, MctsSearcher, Selection, UniformRollout,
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

    /// Overridden (review fix, 2026-09-20) so this evaluator stays
    /// representative if a future benchmark ever points `search_gumbel` at
    /// it: burns the busy-loop *once for the whole batch*, not once per
    /// item, because the entire point of `evaluate_batch` (roadmap 1.2,
    /// `docs/plans/search-speed.md` §4.1) is that a real network's
    /// `Session::run` amortises its per-call cost across a batch instead of
    /// paying it once per item -- the trait's default implementation
    /// (iterate `evaluate`) would pay the full busy-loop for every item
    /// regardless of batch size, silently making any curve built on this
    /// evaluator show *zero* benefit from batching. No group in this file
    /// exercises this path today: `NetworkLikeEvaluator` is only ever handed
    /// to [`MctsSearcher::search`] (`bench_clock_overshoot`), which never
    /// batches; `mcts_gumbel_time_budget` uses the real
    /// [`tk_agents::net_eval::NetworkEvaluator`] instead.
    fn evaluate_batch(&mut self, rs: &Ruleset, items: &[(Position, MoveList)]) -> Vec<LeafEval> {
        if items.is_empty() {
            return Vec::new();
        }
        let mut acc = 0u64;
        for i in 0..self.busy_iters {
            acc = acc.wrapping_add(i).wrapping_mul(0x_2545_F491_4F6C_DD1D);
        }
        std::hint::black_box(acc);
        items
            .iter()
            .map(|(pos, legal)| self.rollout.evaluate(rs, pos, legal))
            .collect()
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

// ---------------------------------------------------------------------------
// `mcts_gumbel_time_budget`: simulations/second of `search_gumbel` against the
// size of the wall-clock budget it is given.
// ---------------------------------------------------------------------------

/// Wall-clock budgets the `mcts_gumbel_time_budget` curve is sampled at.
///
/// Chosen to bracket `time_budget_capacity_hint`'s own saturation point on
/// `kazakh`: with `ASSUMED_SIMS_PER_SEC = 200_000` and 9 pits per side, the
/// pre-reserved arena stops growing with the budget at
/// `NODE_CAPACITY_CAP / (200_000 * 9) = 1.11 s`, so the curve needs points
/// well below and well above that.
const GUMBEL_BUDGETS_MS: [u64; 7] = [250, 500, 1000, 1500, 2000, 3000, 4000];

/// Samples criterion takes per point of the `mcts_gumbel_time_budget`
/// curve. Criterion's own minimum; each sample costs a full budget's worth
/// of wall clock, so the whole group already runs for roughly
/// `3 * sum(GUMBEL_BUDGETS_MS) * (GUMBEL_SAMPLES + 1)` ~ 7 minutes at this
/// value.
const GUMBEL_SAMPLES: usize = 10;

/// Seed for the `search_gumbel` calls of the `mcts_gumbel_time_budget`
/// group: fixed, so every sample of a given point draws the same Gumbel
/// noise and the same root candidate set, and only the clock varies between
/// them.
const GUMBEL_SEED: u64 = 0x_7047_557A_0000_0007;

/// Base seed of the random games the non-opening positions are sampled
/// from. Changing it changes the positions and invalidates comparisons
/// against previously recorded results.
const MIDGAME_SEED: u64 = 0x_7047_557A_0000_0028;

/// Half-moves the non-opening positions of the curve are taken at (median
/// random-game length in `kazakh` is 119 half-moves, `benches/RESULTS.md`):
/// by ply 40 the board has shed roughly half its stones into the kazans, by
/// ply 90 most of what is left is in the kazans, and ply 130 is past the
/// median, deep enough that the tree runs into terminal positions almost
/// immediately.
///
/// That last point is not decoration. A simulation that ends on a node
/// already expanded as terminal never calls the network, so its cost is a
/// tree descent and nothing else, and the *rate* differs by three orders of
/// magnitude from the opening's (see `benches/RESULTS.md`, 2026-09-20). Any
/// statement of the form "this agent does N simulations per second" is
/// meaningless without saying which of these three regimes it was measured
/// in, and a per-game average of it is dominated entirely by the cheapest
/// plies.
const SAMPLED_PLIES: [u16; 3] = [40, 90, 130];

/// Inference backends the network groups run against, as `(id suffix,
/// file extension)`: `tk_net::PolicyValueNet::load` picks the backend from
/// the extension, and the champion exists under both (roadmap item 2.1).
/// The entries are interleaved within one run so both see the same machine
/// state; when ONNX Runtime goes, its entry goes and nothing else changes.
const BACKENDS: [(&str, &str); 2] = [("ort", "onnx"), ("native", "safetensors")];

/// Loads the champion once per entry of [`BACKENDS`], or `None` (after
/// saying why) if any of them is missing: a missing model is not a
/// benchmark failure.
fn load_backends(group: &str) -> Option<Vec<(&'static str, PolicyValueNet)>> {
    let base = champion_net_path();
    let mut nets = Vec::new();
    for (id, ext) in BACKENDS {
        let path = base.with_extension(ext);
        match PolicyValueNet::load(&path) {
            Ok(net) => nets.push((id, net)),
            Err(e) => {
                println!(
                    "{group}: SKIPPED, no usable network at {} ({e}; set TK_BENCH_NET to override)",
                    path.display()
                );
                return None;
            }
        }
    }
    Some(nets)
}

/// Where the champion network lives, relative to this package; each entry
/// of [`BACKENDS`] substitutes its own extension. Overridable with
/// `TK_BENCH_NET` for anyone who wants the curve for a different net.
fn champion_net_path() -> PathBuf {
    match std::env::var_os("TK_BENCH_NET") {
        Some(p) => PathBuf::from(p),
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/nets/kazakh/az-p7-gen6.onnx"),
    }
}

/// The Gumbel parameters the `az` agent actually plays with, read from
/// `tk_agents::az`'s own defaults rather than copied, so this benchmark
/// cannot silently drift away from the agent it is supposed to model.
fn az_default_gumbel_options() -> GumbelOptions {
    GumbelOptions {
        root_simulations: az::DEFAULT_ROOT_SIMULATIONS,
        m: az::DEFAULT_M,
        c_visit: az::DEFAULT_C_VISIT,
        c_scale: az::DEFAULT_C_SCALE,
        c_puct: az::DEFAULT_C_PUCT,
        normalise_q: az::DEFAULT_NORMALISE_Q,
        early_stop: None,
    }
}

/// Plays one seeded random game and returns the position at `target_ply`
/// (retrying with the next game when the game ends earlier) -- the same
/// sampler `benches/search.rs` uses to build its own corpus.
fn sample_position(rs: &Ruleset, target_ply: u16, seed: u64) -> Position {
    let mut moves = MoveList::new();
    let mut game_seed = seed;
    loop {
        let mut rng = StdRng::seed_from_u64(game_seed);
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
        game_seed = game_seed.wrapping_add(1);
    }
}

/// Running total of the work one point of the curve did, so the group can
/// report simulations/second -- the number this benchmark exists for, and
/// the one criterion's own "time per iteration" cannot show (a
/// `Budget::time` search pins that to the requested budget by
/// construction).
#[derive(Default, Clone, Copy)]
struct SimTally {
    sims: u64,
    elapsed: Duration,
    searches: u32,
}

impl SimTally {
    fn add(&mut self, sims: u64, elapsed: Duration) {
        self.sims += sims;
        self.elapsed += elapsed;
        self.searches += 1;
    }

    fn searches_or_one(self) -> f64 {
        f64::from(self.searches.max(1))
    }

    fn sims_per_search(self) -> f64 {
        self.sims as f64 / self.searches_or_one()
    }

    fn ms_per_search(self) -> f64 {
        self.elapsed.as_secs_f64() * 1e3 / self.searches_or_one()
    }

    fn sims_per_sec(self) -> f64 {
        if self.elapsed.is_zero() {
            0.0
        } else {
            self.sims as f64 / self.elapsed.as_secs_f64()
        }
    }
}

/// Runs one `Budget::time`-bounded `search_gumbel` from scratch (fresh
/// arena, fresh tree, exactly what `AzAgent::choose` does for every move)
/// and returns `(elapsed, simulations)`.
fn timed_gumbel(
    net: &PolicyValueNet,
    pos: &Position,
    rs: &Ruleset,
    opts: &GumbelOptions,
    limit: Duration,
) -> (Duration, u64) {
    let mut searcher = MctsSearcher::for_gumbel(NetworkEvaluator::new(net));
    let start = Instant::now();
    let report = searcher.search_gumbel(pos, rs, Budget::time(limit), opts, GUMBEL_SEED);
    (start.elapsed(), report.nodes)
}

/// Simulations/second of `search_gumbel` as a function of the wall-clock
/// budget it is handed, with the champion network, on `kazakh`
/// (`docs/roadmap.md` item 1.2: there was no Gumbel throughput benchmark at
/// all before this one).
///
/// The question it was written to answer: `search_gumbel` preallocates its
/// node arena from the requested budget
/// (`tk_search::mcts`'s `time_budget_capacity_hint`), but that estimate is
/// clamped to a fixed `NODE_CAPACITY_CAP`, so past a certain budget the
/// arena stops being sized for the search and falls back to `Vec`'s
/// amortised doubling, each doubling copying the entire arena. If that
/// costs anything measurable it shows up here as a **knee**: throughput
/// flat (or gently decaying, which a deepening tree alone would already
/// produce) below the saturation point and falling faster above it.
///
/// This group prints its own simulations/second table because criterion
/// cannot: the quantity criterion measures is wall-clock time per search,
/// which a `Budget::time` search pins to the requested budget, so
/// criterion's own output here only says something about overshoot. The
/// printed table is the result.
///
/// Skipped, loudly, when the network is not available (see
/// [`champion_net_path`]): a missing model is not a benchmark failure.
fn bench_gumbel_time_budget(c: &mut Criterion) {
    let Some(nets) = load_backends("mcts_gumbel_time_budget") else {
        return;
    };

    let rs = Ruleset::kazakh();
    let opts = az_default_gumbel_options();
    let positions = bench_positions(&rs);

    for (label, pos) in &positions {
        println!(
            "mcts_gumbel_time_budget/{label}: {} legal moves  [{}]",
            pos.legal_move_list(&rs).len(),
            pos.to_tkfen(&rs)
        );
    }

    let mut group = c.benchmark_group("mcts_gumbel_time_budget");
    // One search per sample: the default linear sampling would ask for
    // 1+2+...+GUMBEL_SAMPLES searches per point, i.e. 55 budgets' worth of
    // wall clock for a curve that only needs GUMBEL_SAMPLES of them.
    group.sampling_mode(SamplingMode::Flat);
    group.sample_size(GUMBEL_SAMPLES);
    // Criterion still runs at least one full search to warm up, which is
    // all the warm-up there is to have: every search starts from a fresh
    // arena and a fresh tree, so further warm-up iterations buy nothing and
    // cost a whole budget each.
    group.warm_up_time(Duration::from_millis(1));

    let mut summary: Vec<(String, u64, SimTally)> = Vec::new();

    for (label, pos) in &positions {
        for ms in GUMBEL_BUDGETS_MS {
            for (backend, net) in &nets {
                let label = format!("{label}_{backend}");
                let limit = Duration::from_millis(ms);
                // Exactly one search per sample: criterion's flat sampling
                // derives iterations-per-sample from
                // `measurement_time / (sample_size * warm_up_mean)`, and
                // `warm_up_mean` here *is* `limit`, so any slack added on top of
                // `limit * GUMBEL_SAMPLES` rounds that ratio up to 2 and doubles
                // the cost of the whole group for nothing.
                group.measurement_time(limit * (GUMBEL_SAMPLES as u32));
                let tally = Cell::new(SimTally::default());
                let id = BenchmarkId::new(&label, format!("{ms}ms"));
                group.bench_function(id, |b| {
                    b.iter_custom(|iters| {
                        let mut total = Duration::ZERO;
                        for _ in 0..iters {
                            let (elapsed, sims) = timed_gumbel(net, pos, &rs, &opts, limit);
                            let mut t = tally.get();
                            t.add(sims, elapsed);
                            tally.set(t);
                            total += elapsed;
                        }
                        total
                    })
                });
                let t = tally.get();
                // Points a criterion filter skipped never ran.
                if t.searches == 0 {
                    continue;
                }
                println!(
                    "mcts_gumbel_time_budget/{label}/{ms}ms: {} searches, {:.0} sims/search, \
                 {:.1} ms/search, {:.0} sims/s",
                    t.searches,
                    t.sims_per_search(),
                    t.ms_per_search(),
                    t.sims_per_sec(),
                );
                summary.push((label, ms, t));
            }
        }
    }

    group.finish();

    println!("\nmcts_gumbel_time_budget summary (simulations/second vs budget):");
    println!("  position         budget   sims/search   ms/search    sims/s");
    for (label, ms, t) in &summary {
        println!(
            "  {label:<16} {ms:>5}ms   {:>11.0}   {:>9.1}   {:>7.0}",
            t.sims_per_search(),
            t.ms_per_search(),
            t.sims_per_sec(),
        );
    }
}

/// The positions both network groups run on: the opening, then one
/// seeded random-game position at each of [`SAMPLED_PLIES`].
fn bench_positions(rs: &Ruleset) -> Vec<(String, Position)> {
    let mut positions = vec![("startpos".to_string(), Position::initial(rs))];
    for ply in SAMPLED_PLIES {
        positions.push((
            format!("ply{ply:03}"),
            sample_position(rs, ply, MIDGAME_SEED ^ u64::from(ply)),
        ));
    }
    positions
}

/// Cost of one `PolicyValueNet::evaluate` (encoding plus a batch-of-one
/// forward pass) per backend, on the same positions as
/// `mcts_gumbel_time_budget`, and of one `evaluate_batch` of
/// [`az::DEFAULT_M`] copies of each: the widest batch `search_gumbel` hands
/// the network, so per position the price the search actually pays.
fn bench_net_evaluate(c: &mut Criterion) {
    let Some(nets) = load_backends("net_evaluate") else {
        return;
    };
    let rs = Ruleset::kazakh();
    let positions = bench_positions(&rs);
    let mut group = c.benchmark_group("net_evaluate");
    for (label, pos) in &positions {
        for (backend, net) in &nets {
            group.bench_function(BenchmarkId::new(*backend, label), |b| {
                b.iter(|| net.evaluate(&rs, std::hint::black_box(pos)))
            });
            let batch = vec![*pos; az::DEFAULT_M];
            let id = BenchmarkId::new(format!("{backend}_batch{}", az::DEFAULT_M), label);
            group.bench_function(id, |b| {
                b.iter(|| net.evaluate_batch(&rs, std::hint::black_box(&batch)))
            });
        }
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_instant_now,
    bench_clock_overshoot,
    bench_net_evaluate,
    bench_gumbel_time_budget
);
criterion_main!(benches);
