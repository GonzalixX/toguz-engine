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
//! Groups:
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
//!   purpose: this group only needs a per-simulation cost roughly 3 orders
//!   of magnitude above `UniformRollout`'s, and a calibrated busy loop
//!   reproduces that without depending on a real trained network file
//!   being present.
//! - `net_evaluate`: one `PolicyValueNet` call, single and batched, on the
//!   same positions.
//! - `mcts_gumbel_breakdown`: where one fixed-node `search_gumbel`
//!   simulation spends its time (network stages against tree), see
//!   [`bench_gumbel_breakdown`].
//! - `mcts_gumbel_time_budget`: simulations/second of
//!   [`tk_search::mcts::MctsSearcher::search_gumbel`] as a function of the
//!   wall-clock budget it is given, with the champion network on `kazakh`
//!   (`docs/roadmap.md` item 1.2). This one *does* link `tk-net`, unlike
//!   `mcts_clock_overshoot` above: the question it answers (where the node
//!   arena stops being pre-sized for the budget, see
//!   [`bench_gumbel_time_budget`]) depends on the real per-simulation cost
//!   of the real network, since that is what fixes how fast the arena
//!   fills. A calibrated busy loop could not place that threshold.
//! - `mcts_gumbel_threads` and `mcts_gumbel_threads_200k`: wall clock of one
//!   fixed-node `search_gumbel` on 1/2/4/8/16 threads
//!   ([`MctsSearcher::with_helpers`], roadmap 4.3), see
//!   [`bench_gumbel_threads`].

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion, SamplingMode};
use rand::{rngs::StdRng, Rng, SeedableRng};
use tk_agents::az;
use tk_agents::net_eval::NetworkEvaluator;
use tk_core::{Budget, Move, MoveList, Position, Ruleset};
use tk_net::PolicyValueNet;
use tk_search::mcts::{
    GumbelOptions, GumbelReport, LeafEval, LeafEvaluator, MctsOptions, MctsSearcher, Selection,
    UniformRollout,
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
    /// `docs/plans/search-speed.md` §4.1) is that a real network's batched
    /// forward pass amortises its per-call cost across a batch instead of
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
    let report = searcher.search(pos, rs, &[], Budget::time(MOVETIME));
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
/// `ARENA_BYTE_CAP / (200_000 * 180) = 29 ms` per thread (roadmap 4.8: 180
/// bytes per simulation, a node and nine edges), so the curve needs points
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

/// Id suffix every network-comparison group's benchmark ids carry, kept from
/// when this compared the native forward pass against ONNX Runtime (removed
/// by roadmap item 2.1's later step) so ids stay stable if another backend
/// is ever added and compared again.
const NATIVE_BACKEND_ID: &str = "native";

/// Loads the champion network, or `None` (after saying why) if it is
/// missing: a missing model is not a benchmark failure.
fn load_champion(group: &str) -> Option<PolicyValueNet> {
    let path = champion_net_path();
    match PolicyValueNet::load(&path) {
        Ok(net) => Some(net),
        Err(e) => {
            println!(
                "{group}: SKIPPED, no usable network at {} ({e}; set TK_BENCH_NET to override)",
                path.display()
            );
            None
        }
    }
}

/// Where the champion network lives, relative to this package. Overridable
/// with `TK_BENCH_NET` for anyone who wants the curve for a different net.
fn champion_net_path() -> PathBuf {
    match std::env::var_os("TK_BENCH_NET") {
        Some(p) => PathBuf::from(p),
        None => {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/nets/kazakh/az-p7-gen6.safetensors")
        }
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
        c_base: az::DEFAULT_C_BASE,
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
    let report = searcher.search_gumbel(pos, rs, &[], Budget::time(limit), opts, GUMBEL_SEED);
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
/// clamped to a fixed `ARENA_BYTE_CAP`, so past a certain budget the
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
    let Some(net) = load_champion("mcts_gumbel_time_budget") else {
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
            let label = format!("{label}_{NATIVE_BACKEND_ID}");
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
                        let (elapsed, sims) = timed_gumbel(&net, pos, &rs, &opts, limit);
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

/// Batch sizes `net_evaluate` times. On `kazakh` a root has at most 9
/// legal moves, so `search_gumbel` never sends more than 9 leaves at once
/// even though [`az::DEFAULT_M`] is 16: its halving phases send batches of
/// 9, 5, 3 and 2 with the same number of simulations each, 3.5 leaves per
/// batch on average (`benches/RESULTS.md`, 2026-09-25). 16 stays as the
/// figure earlier sections quote.
const NET_BATCH_SIZES: [usize; 5] = [2, 3, 5, 9, 16];

/// Cost of one `PolicyValueNet::evaluate` (encoding plus a batch-of-one
/// forward pass), on the same positions as `mcts_gumbel_time_budget`, and of
/// one `evaluate_batch` of each size in [`NET_BATCH_SIZES`].
fn bench_net_evaluate(c: &mut Criterion) {
    let Some(net) = load_champion("net_evaluate") else {
        return;
    };
    let rs = Ruleset::kazakh();
    let positions = bench_positions(&rs);
    let mut group = c.benchmark_group("net_evaluate");
    for (label, pos) in &positions {
        group.bench_function(BenchmarkId::new(NATIVE_BACKEND_ID, label), |b| {
            b.iter(|| net.evaluate(&rs, std::hint::black_box(pos)))
        });
        for size in NET_BATCH_SIZES {
            let batch = vec![*pos; size];
            let id = BenchmarkId::new(format!("{NATIVE_BACKEND_ID}_batch{size}"), label);
            group.bench_function(id, |b| {
                b.iter(|| net.evaluate_batch(&rs, std::hint::black_box(&batch)))
            });
        }
    }
    group.finish();
}

// ---------------------------------------------------------------------------
// `mcts_gumbel_breakdown`: where one `search_gumbel` simulation spends its
// time in the network-bound regime (`benches/RESULTS.md`, 2026-09-25).
// ---------------------------------------------------------------------------

/// Simulations per `search_gumbel` call of the breakdown group, at fixed
/// nodes (one round, so the tree does not depend on the clock). Roughly a
/// half-second search on an idle machine. `TK_BENCH_BREAKDOWN_NODES`
/// overrides it: the tree's share of a simulation grows with the tree.
const BREAKDOWN_NODES: u64 = 60_000;

/// [`BREAKDOWN_NODES`], or `TK_BENCH_BREAKDOWN_NODES` when set.
fn breakdown_nodes() -> u64 {
    std::env::var("TK_BENCH_BREAKDOWN_NODES").map_or(BREAKDOWN_NODES, |s| {
        s.parse()
            .expect("TK_BENCH_BREAKDOWN_NODES must be a node count")
    })
}

/// Leaf table recorded from the real network, keyed by Zobrist key.
type LeafTable = HashMap<u64, (Vec<(Move, f32)>, f32)>;

/// Accumulated wall clock inside [`ProfiledNet`]'s three stages.
#[derive(Default, Clone, Copy)]
struct EvalProfile {
    encode: Duration,
    forward: Duration,
    finish: Duration,
    leaves: u64,
    batches: u64,
}

/// Masked softmax over the legal moves, exactly as
/// `tk_agents::net_eval::NetworkEvaluator` does it (no tablebase).
fn softmax_leaf(legal: &MoveList, eval: &tk_net::NetEval) -> LeafEval {
    let logits: Vec<f32> = legal
        .iter()
        .map(|mv| eval.policy_logits[mv.source() as usize])
        .collect();
    let max_logit = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let exps: Vec<f32> = logits.iter().map(|&l| (l - max_logit).exp()).collect();
    let sum: f32 = exps.iter().sum();
    let priors = legal
        .iter()
        .zip(exps.iter())
        .map(|(&mv, &e)| (mv, e / sum))
        .collect();
    LeafEval {
        priors,
        value: eval.value.clamp(-1.0, 1.0),
    }
}

/// A copy of `NetworkEvaluator` (no tablebase) that times its own stages.
/// `encode` is run once more on its own, purely to time it: the search's
/// total minus `encode` is what the unprofiled evaluator costs, and
/// `forward` (which encodes again inside `PolicyValueNet::evaluate_batch`)
/// minus `encode` is the forward pass. Its `GumbelReport` is checked against
/// the real evaluator's, so the copy cannot drift silently.
struct ProfiledNet<'a> {
    net: &'a PolicyValueNet,
    profile: &'a mut EvalProfile,
}

impl LeafEvaluator for ProfiledNet<'_> {
    fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval {
        self.evaluate_batch(rs, &[(*pos, *legal)])
            .pop()
            .expect("one item")
    }

    fn evaluate_batch(&mut self, rs: &Ruleset, items: &[(Position, MoveList)]) -> Vec<LeafEval> {
        let t0 = Instant::now();
        let positions: Vec<Position> = items.iter().map(|&(pos, _)| pos).collect();
        for pos in &positions {
            if self.net.input_len() == tk_nnue::az_encoding::AZ_INPUT_LEN {
                std::hint::black_box(tk_nnue::az_encoding::encode_az(rs, pos));
            } else {
                std::hint::black_box(tk_nnue::encoding::encode(rs, pos));
            }
        }
        let t1 = Instant::now();
        let evals = self.net.evaluate_batch(rs, &positions);
        let t2 = Instant::now();
        let out = items
            .iter()
            .zip(evals.iter())
            .map(|((_, legal), eval)| softmax_leaf(legal, eval))
            .collect();
        let t3 = Instant::now();
        self.profile.encode += t1 - t0;
        self.profile.forward += t2 - t1;
        self.profile.finish += t3 - t2;
        self.profile.leaves += items.len() as u64;
        self.profile.batches += 1;
        out
    }
}

/// Answers every leaf from a table recorded on an earlier search of the
/// same position with the real network, so the tree it grows is the real
/// one (checked by comparing reports) while evaluation costs one hash
/// lookup: what is left is the tree and the rules.
struct MemoEval<'a> {
    table: &'a LeafTable,
    lookup: &'a mut Duration,
}

impl LeafEvaluator for MemoEval<'_> {
    fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval {
        self.evaluate_batch(rs, &[(*pos, *legal)])
            .pop()
            .expect("one item")
    }

    fn evaluate_batch(&mut self, _rs: &Ruleset, items: &[(Position, MoveList)]) -> Vec<LeafEval> {
        let t0 = Instant::now();
        let out = items
            .iter()
            .map(|(pos, _)| {
                let (priors, value) = &self.table[&pos.zobrist()];
                LeafEval {
                    priors: priors.clone(),
                    value: *value,
                }
            })
            .collect();
        *self.lookup += t0.elapsed();
        out
    }
}

/// Records every leaf the real network evaluates, for [`MemoEval`].
struct RecordingNet<'a> {
    net: &'a PolicyValueNet,
    table: &'a mut LeafTable,
}

impl LeafEvaluator for RecordingNet<'_> {
    fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval {
        self.evaluate_batch(rs, &[(*pos, *legal)])
            .pop()
            .expect("one item")
    }

    fn evaluate_batch(&mut self, rs: &Ruleset, items: &[(Position, MoveList)]) -> Vec<LeafEval> {
        let positions: Vec<Position> = items.iter().map(|&(pos, _)| pos).collect();
        let evals = self.net.evaluate_batch(rs, &positions);
        items
            .iter()
            .zip(evals.iter())
            .map(|((pos, legal), eval)| {
                let leaf = softmax_leaf(legal, eval);
                self.table
                    .insert(pos.zobrist(), (leaf.priors.clone(), leaf.value));
                leaf
            })
            .collect()
    }
}

/// Uniform priors and value 0 at no cost: the cheapest possible evaluator.
/// It grows a different (flatter) tree from the network's, so it bounds the
/// tree overhead rather than measuring it.
struct ZeroEval;

impl LeafEvaluator for ZeroEval {
    fn evaluate(&mut self, _rs: &Ruleset, _pos: &Position, legal: &MoveList) -> LeafEval {
        let uniform = 1.0 / legal.len() as f32;
        LeafEval {
            priors: legal.iter().map(|&mv| (mv, uniform)).collect(),
            value: 0.0,
        }
    }
}

/// One fixed-node `search_gumbel` from a fresh tree: `(elapsed, report)`.
fn gumbel_nodes<E: LeafEvaluator + Send>(
    eval: E,
    pos: &Position,
    rs: &Ruleset,
    opts: &GumbelOptions,
) -> (Duration, GumbelReport) {
    let mut searcher = MctsSearcher::for_gumbel(eval);
    let start = Instant::now();
    let report = searcher.search_gumbel(
        pos,
        rs,
        &[],
        Budget::nodes(breakdown_nodes()),
        opts,
        GUMBEL_SEED,
    );
    (start.elapsed(), report)
}

/// Columns of one breakdown sample, in µs per simulation.
const BREAKDOWN_COLUMNS: usize = 9;

/// Per-simulation breakdown of `search_gumbel` at fixed nodes with the
/// native champion. Each criterion iteration runs, back to back on one
/// position, the real evaluator, [`ProfiledNet`], [`MemoEval`] and
/// [`ZeroEval`]; the printed table takes the median of every column over
/// the iterations. Absolute figures move with machine load; the columns of
/// one row are comparable with each other because they interleave.
///
/// Columns, in µs per simulation: `real` is the unprofiled search;
/// `prof-enc` the profiled one minus its extra `encode` (should match
/// `real`, which bounds the profiling overhead); `encode`, `forward` and
/// `finish` (masked softmax and `LeafEval`) its evaluator's stages;
/// `tree(prof)` everything outside the evaluator; `tree(memo)` the same
/// tree grown by [`MemoEval`], minus its `lookup`; `zero` the whole search
/// with [`ZeroEval`]. `batch` is the mean number of leaves per
/// `evaluate_batch` call.
fn bench_gumbel_breakdown(c: &mut Criterion) {
    let Some(net) = load_champion("mcts_gumbel_breakdown") else {
        return;
    };
    let net = &net;
    let rs = Ruleset::kazakh();
    let opts = az_default_gumbel_options();
    let positions = bench_positions(&rs);

    let mut group = c.benchmark_group("mcts_gumbel_breakdown");
    group.sampling_mode(SamplingMode::Flat);
    group.sample_size(10);
    group.warm_up_time(Duration::from_millis(1));
    group.measurement_time(Duration::from_millis(1));

    let mut rows: Vec<(String, Vec<[f64; BREAKDOWN_COLUMNS]>, f64)> = Vec::new();
    for (label, pos) in &positions {
        let mut table = LeafTable::new();
        let (_, reference) = gumbel_nodes(
            RecordingNet {
                net,
                table: &mut table,
            },
            pos,
            &rs,
            &opts,
        );
        let mut samples: Vec<[f64; BREAKDOWN_COLUMNS]> = Vec::new();
        let mut mean_batch = 0.0;
        group.bench_function(label.as_str(), |b| {
            b.iter_custom(|iters| {
                let mut total = Duration::ZERO;
                for _ in 0..iters {
                    let (t_real, r_real) =
                        gumbel_nodes(NetworkEvaluator::new(net), pos, &rs, &opts);
                    let mut p = EvalProfile::default();
                    let (t_prof, r_prof) = gumbel_nodes(
                        ProfiledNet {
                            net,
                            profile: &mut p,
                        },
                        pos,
                        &rs,
                        &opts,
                    );
                    let mut lookup = Duration::ZERO;
                    let (t_memo, r_memo) = gumbel_nodes(
                        MemoEval {
                            table: &table,
                            lookup: &mut lookup,
                        },
                        pos,
                        &rs,
                        &opts,
                    );
                    let (t_zero, _) = gumbel_nodes(ZeroEval, pos, &rs, &opts);
                    assert_eq!(r_real, reference, "{label}: real run not reproducible");
                    assert_eq!(r_prof, reference, "{label}: ProfiledNet drifted");
                    assert_eq!(r_memo, reference, "{label}: MemoEval grew another tree");
                    let n = r_real.nodes as f64;
                    let us = |d: Duration| d.as_secs_f64() * 1e6 / n;
                    mean_batch = p.leaves as f64 / p.batches as f64;
                    samples.push([
                        us(t_real),
                        us(t_prof.saturating_sub(p.encode)),
                        us(p.encode),
                        us(p.forward.saturating_sub(p.encode)),
                        us(p.finish),
                        us(t_prof.saturating_sub(p.encode + p.forward + p.finish)),
                        us(t_memo.saturating_sub(lookup)),
                        us(lookup),
                        us(t_zero),
                    ]);
                    total += t_real;
                }
                total
            })
        });
        if !samples.is_empty() {
            rows.push((label.clone(), samples, mean_batch));
        }
    }
    group.finish();

    println!(
        "\nmcts_gumbel_breakdown ({} nodes, native, median µs/simulation):",
        breakdown_nodes()
    );
    println!(
        "  position  runs  batch    real  prof-enc  encode  forward  finish  tree(prof)  tree(memo)  lookup   zero"
    );
    for (label, samples, mean_batch) in &rows {
        let median = |k: usize| {
            let mut v: Vec<f64> = samples.iter().map(|s| s[k]).collect();
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        println!(
            "  {label:<9} {:>4}  {mean_batch:>5.2}  {:>6.3}  {:>8.3}  {:>6.3}  {:>7.3}  {:>6.3}  {:>10.3}  {:>10.3}  {:>6.3}  {:>5.3}",
            samples.len(),
            median(0),
            median(1),
            median(2),
            median(3),
            median(4),
            median(5),
            median(6),
            median(7),
            median(8),
        );
    }
}

// ---------------------------------------------------------------------------
// `mcts_gumbel_threads`: one game's search on N threads (roadmap 4.3,
// `docs/plans/single-game-threads.md` §5).
// ---------------------------------------------------------------------------

/// Thread counts of `mcts_gumbel_threads`.
const THREAD_COUNTS: [usize; 5] = [1, 2, 4, 8, 16];

/// Simulations per search of the `mcts_gumbel_threads` group.
const THREADS_NODES: u64 = 20_000;

/// Simulations per search of the `mcts_gumbel_threads_200k` group, a separate
/// group so a filter can skip it.
const THREADS_NODES_LONG: u64 = 200_000;

/// Seed of the second search of a reused-tree sample (the first uses
/// [`GUMBEL_SEED`]).
const GUMBEL_SEED_REPLY: u64 = GUMBEL_SEED + 1;

/// One fixed-node `search_gumbel` on `threads` threads, each with its own
/// [`NetworkEvaluator`] over the shared network, from a fresh tree.
///
/// With `reuse` it then plays the best move and the first legal reply (a
/// fixed, deterministic choice) and searches again with the first search's
/// session as `previous`, which is what `AzAgent` does between moves
/// (roadmap 4.1). The reply search is skipped, not failed, if either position
/// is terminal. Returns the wall clock of everything and the reports in call
/// order. N threads must give exactly the reports of one thread, so the
/// caller compares them.
fn threaded_gumbel(
    net: &PolicyValueNet,
    pos: &Position,
    rs: &Ruleset,
    opts: &GumbelOptions,
    threads: usize,
    nodes: u64,
    reuse: bool,
) -> (Duration, Vec<GumbelReport>) {
    let start = Instant::now();
    let helpers = (1..threads).map(|_| NetworkEvaluator::new(net)).collect();
    let mut searcher = MctsSearcher::for_gumbel(NetworkEvaluator::new(net)).with_helpers(helpers);
    let cancel = AtomicBool::new(false);
    let mut reports = Vec::new();
    let (first, session) = searcher.search_gumbel_resumable(
        pos,
        rs,
        &[],
        Budget::nodes(nodes),
        opts,
        GUMBEL_SEED,
        None,
        &cancel,
        &mut |_| {},
    );
    if reuse {
        let mut after = *pos;
        after.make_move(rs, first.best_move);
        if after.is_terminal(rs).is_none() {
            let reply = after.legal_move_list(rs)[0];
            after.make_move(rs, reply);
        }
        if after.is_terminal(rs).is_none() {
            let (second, _) = searcher.search_gumbel_resumable(
                &after,
                rs,
                &[],
                Budget::nodes(nodes),
                opts,
                GUMBEL_SEED_REPLY,
                session,
                &cancel,
                &mut |_| {},
            );
            reports.push(first);
            reports.push(second);
            return (start.elapsed(), reports);
        }
    }
    reports.push(first);
    (start.elapsed(), reports)
}

/// One of the two `mcts_gumbel_threads` groups: ids
/// `<group>/<position>/<threads>` (a fresh tree) and
/// `<group>/<position>_reuse/<threads>` (search, best move, fixed reply,
/// search again on the session). Prints a table of mean ms per call and the
/// speedup over the one-thread row afterwards, and asserts that every sample
/// of a position and variant produced the reports of the first one: N
/// threads reproduce one thread exactly, so a difference is a bug, not noise.
fn threads_group(c: &mut Criterion, group_name: &str, nodes: u64) {
    let Some(net) = load_champion(group_name) else {
        return;
    };
    let net = &net;
    let rs = Ruleset::kazakh();
    let opts = az_default_gumbel_options();
    let positions = bench_positions(&rs);

    let mut group = c.benchmark_group(group_name);
    // One search per sample, as in `mcts_gumbel_breakdown`: the cost of a
    // sample is the search itself, so criterion must not repeat it.
    group.sampling_mode(SamplingMode::Flat);
    group.sample_size(10);
    group.warm_up_time(Duration::from_millis(1));
    group.measurement_time(Duration::from_millis(1));

    let mut summary: Vec<(String, usize, SimTally)> = Vec::new();
    for (label, pos) in &positions {
        // The 130-ply position sits in the terminal regime: not a thread
        // scaling case, and the plan asks for ply 0/40/90.
        if !matches!(label.as_str(), "startpos" | "ply040" | "ply090") {
            continue;
        }
        for reuse in [false, true] {
            let name = if reuse {
                format!("{label}_reuse")
            } else {
                label.clone()
            };
            let reference: RefCell<Option<Vec<GumbelReport>>> = RefCell::new(None);
            for threads in THREAD_COUNTS {
                let tally = Cell::new(SimTally::default());
                group.bench_function(BenchmarkId::new(&name, threads), |b| {
                    b.iter_custom(|iters| {
                        let mut total = Duration::ZERO;
                        for _ in 0..iters {
                            let (elapsed, reports) =
                                threaded_gumbel(net, pos, &rs, &opts, threads, nodes, reuse);
                            let mut r = reference.borrow_mut();
                            match r.as_ref() {
                                None => *r = Some(reports.clone()),
                                Some(first) => assert_eq!(
                                    &reports, first,
                                    "{group_name}/{name}/{threads}: reports differ from the \
                                     first sample's (threads must not change the result)"
                                ),
                            }
                            let mut t = tally.get();
                            t.add(reports.iter().map(|rep| rep.nodes).sum(), elapsed);
                            tally.set(t);
                            total += elapsed;
                        }
                        total
                    })
                });
                // Points a criterion filter skipped never ran.
                if tally.get().searches > 0 {
                    summary.push((name.clone(), threads, tally.get()));
                }
            }
        }
    }
    group.finish();

    println!("\n{group_name} summary ({nodes} simulations per search, native):");
    println!("  position          threads   ms/call    speedup    sims/s");
    for (name, threads, t) in &summary {
        let base = summary
            .iter()
            .find(|(n, th, _)| n == name && *th == 1)
            .map(|(_, _, b)| b.ms_per_search());
        let speedup = base.map_or_else(
            || "-".to_string(),
            |b| format!("{:.2}x", b / t.ms_per_search()),
        );
        println!(
            "  {name:<17} {threads:>7}   {:>7.1}   {speedup:>8}   {:>7.0}",
            t.ms_per_search(),
            t.sims_per_sec(),
        );
    }
}

/// Wall clock of one fixed-node Gumbel search on 1, 2, 4, 8 and 16 threads
/// (`MctsSearcher::with_helpers`, roadmap 4.3), on the opening and the ply 40
/// and ply 90 positions of the other network groups, from a fresh tree and
/// reusing the tree across a played move and reply. 20k simulations here, a
/// 200k variant in its own group (`mcts_gumbel_threads_200k`) so a filter
/// (`-- mcts_gumbel_threads/`) can skip it. Compare against the ceiling of
/// `docs/plans/single-game-threads.md` §2.5. Needs the machine alone, with
/// as many idle cores as the largest thread count.
fn bench_gumbel_threads(c: &mut Criterion) {
    threads_group(c, "mcts_gumbel_threads", THREADS_NODES);
}

/// The 200k-simulation variant of [`bench_gumbel_threads`].
fn bench_gumbel_threads_200k(c: &mut Criterion) {
    threads_group(c, "mcts_gumbel_threads_200k", THREADS_NODES_LONG);
}

criterion_group!(
    benches,
    bench_instant_now,
    bench_clock_overshoot,
    bench_net_evaluate,
    bench_gumbel_time_budget,
    bench_gumbel_breakdown,
    bench_gumbel_threads,
    bench_gumbel_threads_200k
);
criterion_main!(benches);
