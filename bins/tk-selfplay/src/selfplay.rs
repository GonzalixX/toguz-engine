//! Parallel self-play engine (`docs/history/project-brief.md` §5 Fase 5, Paso 5-6).
//!
//! One game = one root index `0..cfg.games`, each with its own reproducible
//! seed derived from [`tk_agents::mix`]. Threading follows the same pattern
//! `tk-arena::tournament::run_match` already uses: an [`AtomicUsize`] work
//! index handed out to a fixed pool of scoped threads, each thread playing a
//! game start to finish and writing its complete result into `slots[i]`;
//! the final [`Vec<Record>`] is the concatenation of `slots` in index order,
//! regardless of how many threads ran or in which order they finished. That
//! is what makes `--threads 1` and `--threads N` produce byte-identical
//! datasets (same invariant `CLAUDE.md` §Invariantes requires of the arena).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use tk_core::{Budget, Color, Game, Move, MoveList, Outcome, Position, Ruleset, Termination};
use tk_net::PolicyValueNet;
use tk_search::mcts::{
    GumbelOptions, LeafEval, LeafEvaluator, MctsOptions, MctsSearcher, Selection, UniformRollout,
};

use crate::selfplay_dataset::Record;

/// Which leaf evaluator every self-play game uses inside its Gumbel search
/// (`docs/history/fase-5.md` Step 6).
#[derive(Debug, Clone)]
pub enum EvalSource {
    /// Evaluate leaves with [`PolicyValueNet`], loaded from this path once
    /// per worker thread by [`run`] -- never once per game, and never one
    /// network shared across threads (see [`run`]'s doc comment for why).
    Net(PathBuf),
    /// Evaluate leaves with [`UniformRollout`] instead of a network: no
    /// `.safetensors` is loaded at all. Each game seeds its rollout the same way it
    /// seeds its own move choices (see [`run`]'s per-game seed derivation),
    /// so the determinism guarantee is unaffected.
    ///
    /// This is a network-free cold start for bootstrapping the very first
    /// dataset before any network has been trained
    /// (`docs/history/fase-5.md` Step 6: "red mínima o `ab-nnue`-guiado como
    /// arranque en frío si hace falta *bootstrap*"), not a substitute for a
    /// trained network: [`UniformRollout`] hands out uniform priors, so the
    /// root's Gumbel top-*k* sampling draws from a uniform distribution too,
    /// and the resulting policy target carries only the signal
    /// `completedQ` (the simulated outcomes) provides, never a learned
    /// policy's.
    Rollout,
}

/// Configuration for one [`run`] call.
pub struct SelfplayConfig {
    /// Rule set every game is played under.
    pub ruleset: Ruleset,
    /// Number of games to play.
    pub games: usize,
    /// Number of worker threads (clamped to at least 1).
    pub threads: usize,
    /// Base seed. Game `i`'s own seed is
    /// `tk_agents::mix(tk_agents::mix(seed) ^ i as u64)`, so the resulting
    /// dataset is reproducible independent of `threads`. The base seed is
    /// mixed once *before* combining it with the index, not folded in
    /// directly with a bare XOR (`experiments/az-training.md` §"Finding --
    /// `--seed` in `tk-selfplay`...", ADR 0016 addendum): XOR is a bijection,
    /// so two base seeds differing only by `d` would otherwise visit the
    /// exact same set of per-game seeds, just permuted across indices --
    /// changing the seed would only reshuffle which game lands at which
    /// index, not produce independent games. Note that `i` itself still
    /// enters the derivation the same way as before: that half of the
    /// mixing is what makes `--threads 1` and `--threads N` byte-identical,
    /// and must not change.
    pub seed: u64,
    /// Which leaf evaluator to use (network or rollout).
    pub source: EvalSource,
    /// Gumbel top-*k* + *sequential halving* parameters used at the root of
    /// every move's search (`tk_search::mcts::MctsSearcher::search_gumbel`).
    pub gumbel: GumbelOptions,
    /// Number of half-moves to play uniformly at random from the legal
    /// moves, with no search at all, at the start of every game; none of
    /// them are recorded in the dataset (Fase 7, Bloque C, sub-paso C2,
    /// `docs/history/fase-7.md`). `0` (the default) reproduces today's
    /// behaviour bit for bit: every one of a run's games starting from
    /// exactly the same opening was the diagnosed lack of diversity this
    /// option exists to fix.
    pub opening_plies: u16,
    /// Softmax temperature for move choice after the opening, applied to
    /// [`tk_search::mcts::GumbelReport::policy_logits`] (not
    /// [`tk_search::mcts::GumbelReport::policy_target`], which already
    /// saturates to an exact one-hot distribution -- see that field's own
    /// doc comment). `0.0` (the default) means argmax, i.e.
    /// `report.best_move`, exactly like before this option existed.
    /// `> 0.0` samples from `softmax(logit / temperature)` instead. Only
    /// the move actually played changes; the recorded policy target is
    /// always the same `policy_target`-derived value regardless of
    /// temperature.
    pub temperature: f32,
    /// Ply ceiling (absolute ply of the game, counting any random opening
    /// plies) under which [`SelfplayConfig::temperature`] sampling applies;
    /// argmax always applies from this ply onward. `0` (the default) means
    /// temperature sampling never applies, regardless of
    /// [`SelfplayConfig::temperature`].
    pub temperature_plies: u16,
}

/// Aggregate statistics over every game played by one [`run`] call.
#[derive(Debug, Clone, Copy, Default)]
pub struct SelfplayStats {
    /// Number of games played.
    pub games: usize,
    /// Number of dataset records produced (one per non-terminal position
    /// visited, across every game); equivalently, total plies played,
    /// summed over every game (one record per ply, `play_game`'s loop body).
    pub positions: usize,
    /// Total number of leaf-evaluator calls, summed over every game -- one
    /// per expanded MCTS node. The evaluator is either the network or
    /// [`UniformRollout`], depending on [`EvalSource`].
    pub evaluations: u64,
    /// Total time spent playing, summed over every game (not a wall-clock
    /// measurement of the whole parallel run: with `threads > 1` several
    /// games overlap in real time, so this sum can exceed the actual
    /// duration of [`run`]).
    pub total_nanos: u128,
    /// Total time spent inside the leaf evaluator (the network, or
    /// [`UniformRollout`]'s random playout with [`EvalSource::Rollout`]),
    /// summed over every game (subset of `total_nanos`); the ratio of the
    /// two is the simulation/evaluator split `docs/history/fase-5.md` Step 5
    /// asks to measure before optimising anything.
    pub inference_nanos: u128,
}

/// Wraps any [`LeafEvaluator`] (the network-backed
/// [`tk_agents::NetworkEvaluator`], or [`UniformRollout`] for
/// [`EvalSource::Rollout`] cold starts) to measure how much of the search's
/// wall-clock time is spent inside leaf evaluation versus tree bookkeeping.
/// `calls`/`nanos` are shared via `Arc<AtomicU64>` rather than returned
/// directly: [`MctsSearcher`] takes ownership of its [`LeafEvaluator`] and
/// exposes no way to hand it back, so this keeps a second, cheap handle to
/// the same counters alive in the calling scope. They are atomics (with
/// relaxed ordering: they are plain sums, read only after the game ends)
/// because [`MctsSearcher`]'s Gumbel search requires its evaluator to be
/// `Send` (helper evaluators run on worker threads, roadmap 4.3), which an
/// `Rc<Cell<_>>` is not, even though self-play itself never gives a game more
/// than one thread. `nanos` holds nanoseconds as a `u64`, which overflows
/// only after about 584 years of evaluator time.
struct TimedEvaluator<E: LeafEvaluator> {
    inner: E,
    calls: Arc<AtomicU64>,
    nanos: Arc<AtomicU64>,
}

impl<E: LeafEvaluator> LeafEvaluator for TimedEvaluator<E> {
    fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval {
        let start = Instant::now();
        let result = self.inner.evaluate(rs, pos, legal);
        let elapsed = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.nanos.fetch_add(elapsed, Ordering::Relaxed);
        result
    }

    /// Overridden (review fix, 2026-09-20): without this, `MctsSearcher`'s
    /// batched `search_gumbel` path (roadmap 1.2, `docs/plans/search-speed.md`
    /// §4.3) would call `LeafEvaluator::evaluate_batch`'s *default*
    /// implementation here (`TimedEvaluator` did not override it), which
    /// calls `self.evaluate` once per item -- and `TimedEvaluator::evaluate`
    /// in turn calls `self.inner.evaluate`, never `self.inner.evaluate_batch`.
    /// For [`tk_agents::NetworkEvaluator`] (this evaluator's only production
    /// `inner` under [`EvalSource::Net`]), that would silently turn every
    /// batch back into `items.len()` individual network calls: the wrapper
    /// would still *count* correctly, but self-play -- 94-98% of ADR 0016's
    /// own measured time -- would get none of this change's actual benefit,
    /// even though `az`'s arena/engine path (which builds
    /// [`tk_agents::NetworkEvaluator`] directly, unwrapped) does. Delegating
    /// to `self.inner.evaluate_batch` here restores that: one timed call
    /// covers the whole batch, and `items.len()` leaves are credited to
    /// [`SelfplayStats::evaluations`] (not `1`), so that counter keeps
    /// meaning "leaves evaluated", not "evaluator calls made".
    fn evaluate_batch(&mut self, rs: &Ruleset, items: &[(Position, MoveList)]) -> Vec<LeafEval> {
        let start = Instant::now();
        let result = self.inner.evaluate_batch(rs, items);
        let elapsed = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
        self.calls.fetch_add(items.len() as u64, Ordering::Relaxed);
        self.nanos.fetch_add(elapsed, Ordering::Relaxed);
        result
    }
}

/// A dataset record pending its game's real outcome: everything is known
/// except `result`/`margin`, which depend on how the game that hasn't
/// finished yet actually ends.
struct PendingRecord {
    /// The 407-value `az` encoding ([`tk_nnue::az_encoding::encode_az`]),
    /// whichever network plays: a model trained on these files is 407 wide.
    input: Vec<f32>,
    policy: [f32; tk_core::MAX_PITS_PER_SIDE],
    ply: u16,
    side: Color,
    root_value: f32,
}

/// Per-game move-choice options threaded through [`play_game_dispatch`] and
/// [`play_game`], bundled into one struct rather than four more positional
/// parameters (`clippy::too_many_arguments`). `opening_plies`/`temperature`/
/// `temperature_plies` mirror the identically named [`SelfplayConfig`]
/// fields (see their doc comments); `game_id` is the index of this
/// particular game within the run, stamped into every [`Record::game_id`]
/// it produces.
struct GameOptions {
    /// See [`SelfplayConfig::opening_plies`].
    opening_plies: u16,
    /// See [`SelfplayConfig::temperature`].
    temperature: f32,
    /// See [`SelfplayConfig::temperature_plies`].
    temperature_plies: u16,
    /// This game's index within the run.
    game_id: u32,
}

/// Per-game statistics, aggregated into [`SelfplayStats`] by [`run`].
struct GameStats {
    evaluations: u64,
    total_nanos: u128,
    inference_nanos: u128,
}

/// One [`run`] work slot: `None` until the assigned thread finishes that
/// game, then the game's full [`Record`] list plus its [`GameStats`].
type Slot = Option<(Vec<Record>, GameStats)>;

/// Plays out `cfg.games` self-play games under `cfg.ruleset` with
/// `cfg.source`'s leaf evaluator, across `cfg.threads` worker threads, and
/// returns every sampled dataset record plus aggregate statistics.
///
/// With [`EvalSource::Net`], each worker thread loads its own
/// [`PolicyValueNet`] from that path exactly once, when the thread starts --
/// never once per game, and never one network shared across threads. This
/// predates the native backend (roadmap item 2.1): with the ONNX Runtime
/// backend, [`PolicyValueNet`] serialised concurrent `evaluate` calls behind
/// an internal `Mutex` (`ort::Session::run` required `&mut Session`), so
/// sharing a single loaded network across worker threads turned the
/// 94-98% of self-play time spent in the network into one global critical
/// section: measured, that made `--threads 4` slower than `--threads 1`
/// (3,372 vs. 4,930 positions/s). One network per thread keeps inference
/// embarrassingly parallel instead. The native backend holds no interior
/// mutable state, so this constraint no longer applies, but one network per
/// thread is still the simpler design and costs only a few duplicated
/// weight buffers. A load failure inside a
/// worker thread is not silently swallowed: it is reported on `stderr` and
/// the whole process exits with a non-zero status, the same as the
/// pre-flight load `bins/tk-selfplay/src/main.rs` already performs before
/// spawning any thread.
///
/// Deterministic in the sense `CLAUDE.md` §Invariantes requires of the
/// arena: the returned `Vec<Record>` (and its order) depends only on
/// `cfg.seed`/`cfg.games`/`cfg.ruleset`/`cfg.gumbel` and `cfg.source` (the
/// network's weights, or [`UniformRollout`]'s per-game seed), never on
/// `cfg.threads` or on scheduling.
#[must_use]
pub fn run(cfg: &SelfplayConfig) -> (Vec<Record>, SelfplayStats) {
    let n = cfg.games;
    let threads = cfg.threads.max(1);

    let next_index = AtomicUsize::new(0);
    let slots: Mutex<Vec<Slot>> = Mutex::new((0..n).map(|_| None).collect());

    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                // Loaded once per thread (see this function's doc comment
                // above), not once per game: `net` stays `None` for the
                // whole thread under `EvalSource::Rollout`.
                let net = match &cfg.source {
                    EvalSource::Net(path) => match PolicyValueNet::load(path) {
                        Ok(net) => Some(net),
                        Err(err) => {
                            eprintln!(
                                "no se puede cargar la red {} en un hilo de autojuego: {err}",
                                path.display()
                            );
                            std::process::exit(1);
                        }
                    },
                    EvalSource::Rollout => None,
                };

                loop {
                    let i = next_index.fetch_add(1, Ordering::Relaxed);
                    if i >= n {
                        break;
                    }
                    let seed = tk_agents::mix(tk_agents::mix(cfg.seed) ^ i as u64);
                    let opts = GameOptions {
                        opening_plies: cfg.opening_plies,
                        temperature: cfg.temperature,
                        temperature_plies: cfg.temperature_plies,
                        game_id: i as u32,
                    };
                    let (game_records, game_stats, _outcome) = play_game_dispatch(
                        &cfg.ruleset,
                        net.as_ref(),
                        &cfg.gumbel,
                        seed,
                        &opts,
                        None,
                    );
                    let mut guard = slots.lock().unwrap_or_else(|e| e.into_inner());
                    guard[i] = Some((game_records, game_stats));
                }
            });
        }
    });

    let slots = slots
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    let mut records = Vec::new();
    let mut stats = SelfplayStats {
        games: n,
        ..SelfplayStats::default()
    };
    for slot in slots {
        let (game_records, game_stats) =
            slot.expect("every index 0..cfg.games was assigned to exactly one thread");
        stats.positions += game_records.len();
        stats.evaluations += game_stats.evaluations;
        stats.total_nanos += game_stats.total_nanos;
        stats.inference_nanos += game_stats.inference_nanos;
        records.extend(game_records);
    }

    (records, stats)
}

/// Maps a Gumbel-improved policy target (pairs of legal move and target
/// probability, [`tk_search::mcts::GumbelReport::policy_target`]) onto one
/// probability per pit, indexed by [`Move::source`]. When two legal moves
/// share a source pit (the tuzdik-declining case: [`Move::new`] and
/// [`Move::declining`] for the same pit), their target probabilities are
/// summed into that one slot -- the delicate case [`Record::policy`]'s doc
/// comment calls out.
fn policy_from_target(target: &[(Move, f32)]) -> [f32; tk_core::MAX_PITS_PER_SIDE] {
    let mut policy = [0f32; tk_core::MAX_PITS_PER_SIDE];
    for &(mv, p) in target {
        policy[mv.source() as usize] += p;
    }
    policy
}

/// Draws a uniform value in `[0, 1)` from `rng`, at full 53-bit mantissa
/// precision (the same technique `tk_search::mcts`'s private Gumbel-noise
/// sampler uses for its own uniform draws): [`tk_agents::Rng`] only exposes
/// integer draws (`next_u64`/`below`), so [`sample_by_temperature`]'s
/// cumulative-probability walk needs this to turn one into a probability.
///
/// `[0, 1)` holds exactly for the `f64` computed here, but the final cast to
/// `f32` can round it up to exactly `1.0` for `u >= 1 - 2^-25` (about one in
/// 33 million draws, a ~6e-8 bias) -- this is not corrected, and is exactly
/// why [`sample_by_temperature`]'s cumulative-probability walk keeps a
/// fallback return after its loop instead of relying on `u < 1.0` always
/// holding.
fn uniform_open01(rng: &mut tk_agents::Rng) -> f32 {
    ((rng.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)) as f32
}

/// Samples one move from `softmax(logit / temperature)` over `logits`
/// (`report.policy_logits`; see [`SelfplayConfig::temperature`]'s doc
/// comment for why this reads from `policy_logits` and not
/// `policy_target`), drawing from `rng`. Only the move returned here is
/// affected by temperature -- the dataset's own recorded policy target is
/// always computed from `policy_target`, regardless.
///
/// # Panics
///
/// Panics (in debug builds) if `logits` is empty; [`play_game`] never calls
/// this with an empty slice, since [`tk_search::mcts::GumbelReport::policy_logits`]
/// covers every legal move at the root and a non-terminal position always
/// has at least one.
fn sample_by_temperature(
    logits: &[(Move, f32)],
    temperature: f32,
    rng: &mut tk_agents::Rng,
) -> Move {
    debug_assert!(
        !logits.is_empty(),
        "a non-terminal position has a legal move"
    );
    debug_assert!(
        temperature > 0.0,
        "temperature sampling requires temperature > 0"
    );

    let max_logit = logits
        .iter()
        .map(|&(_, l)| l)
        .fold(f32::NEG_INFINITY, f32::max);
    let mut weights: Vec<f32> = logits
        .iter()
        .map(|&(_, l)| ((l - max_logit) / temperature).exp())
        .collect();
    let total: f32 = weights.iter().sum();
    for w in &mut weights {
        *w /= total;
    }

    let mut u = uniform_open01(rng);
    for (i, &w) in weights.iter().enumerate() {
        if u < w {
            return logits[i].0;
        }
        u -= w;
    }
    // Unreachable given `total == weights.iter().sum()` (before normalising)
    // and `u < 1.0`, which `uniform_open01` guarantees at `f64` precision but
    // not always after its cast to `f32` (see that function's doc comment);
    // kept as a safe fallback against float rounding instead of
    // `unreachable!()`, same criterion `tk_agents::book::pick_with_temperature`
    // already uses for its own cumulative-weight walk.
    logits[logits.len() - 1].0
}

/// Picks [`play_game`]'s leaf evaluator based on whether a network is
/// available: [`tk_agents::NetworkEvaluator`] over `net` when `Some`
/// (`EvalSource::Net`, one [`PolicyValueNet`] already loaded by the caller),
/// or [`UniformRollout`] seeded with `seed` when `None` (`EvalSource::Rollout`).
/// Reusing `seed` for the rollout too (rather than deriving a second,
/// independent seed) keeps it on the same per-game-index derivation path
/// already used for Gumbel's own move seeds, so the determinism invariant
/// (`--threads 1` and `--threads N` must produce byte-identical datasets)
/// covers it for free.
fn play_game_dispatch(
    rs: &Ruleset,
    net: Option<&PolicyValueNet>,
    gumbel: &GumbelOptions,
    seed: u64,
    opts: &GameOptions,
    positions: Option<&mut Vec<Position>>,
) -> (Vec<Record>, GameStats, Outcome) {
    match net {
        Some(net) => play_game(
            rs,
            tk_agents::NetworkEvaluator::new(net),
            gumbel,
            seed,
            opts,
            positions,
        ),
        None => play_game(rs, UniformRollout::new(seed), gumbel, seed, opts, positions),
    }
}

/// Plays one game from the initial position of `rs` to a terminal position,
/// using Gumbel top-*k* + *sequential halving* (`gumbel`) at every move,
/// seeded from `seed` (same per-move seed derivation as
/// [`tk_agents::AzAgent`]: a fresh [`tk_agents::Rng`] built from `seed`,
/// advanced once per move). Returns the game's records, its per-game
/// [`GameStats`], and the real terminal [`Outcome`] (from White's
/// perspective, as [`Outcome::margin`] always is).
///
/// One [`MctsSearcher`]/[`TimedEvaluator`] is built once for the whole game,
/// not once per move: `search_gumbel` already starts a fresh search arena
/// from scratch on every call (ADR 0016 D7), so nothing is lost by reusing
/// the searcher, and this lets `TimedEvaluator`'s counters accumulate over
/// every move of the game.
///
/// When `positions` is `Some`, every position visited (in order, before its
/// move is applied) is pushed to it. Tests use this to check a record's
/// `policy` against that exact position's actual legal moves, and to check
/// a record's `margin` against the position's real side to move, without a
/// second copy of this loop (`Record` itself does not store which move was
/// played or whose turn it was, only the resulting training targets, ADR
/// 0016 D5); production callers ([`run`]) pass `None`.
///
/// Generic over `E: LeafEvaluator + Send` (what the Gumbel search asks of an
/// evaluator) rather than tied to [`tk_agents::NetworkEvaluator`]:
/// [`EvalSource::Rollout`] needs the same game loop with [`UniformRollout`]
/// instead, and the two evaluators cannot share a concrete type. See [`play_game_dispatch`] for the callers that
/// pick between them.
fn play_game<E: LeafEvaluator + Send>(
    rs: &Ruleset,
    evaluator: E,
    gumbel: &GumbelOptions,
    seed: u64,
    opts: &GameOptions,
    mut positions: Option<&mut Vec<Position>>,
) -> (Vec<Record>, GameStats, Outcome) {
    let start = Instant::now();
    // Three independent RNG streams derived from the same per-game `seed`,
    // not three draws from one shared stream: `search`'s own stream must
    // stay exactly as it was before this function grew opening/temperature
    // options (`mix(mix(cfg.seed) ^ i)` is still the only thing that decides
    // the per-game seed), so with the defaults (`opening_plies = 0`,
    // `temperature = 0.0`) the two new streams below are simply never drawn
    // from and every move played is byte-identical to before this change.
    // `mix`/`mix . mix` (not XOR) derive the other two, for the same reason
    // the per-game seed itself is no longer `mix(cfg.seed ^ i)`: XOR is a
    // bijection, so folding `seed` in with a bare XOR against a stream tag
    // would only permute which stream sees which state, not give the three
    // streams independent trajectories (the Fase 5 bug this project already
    // hit once, `experiments/az-training.md` §"Finding -- `--seed` in
    // `tk-selfplay`...", ADR 0016 addendum).
    let mut rng = tk_agents::Rng::new(seed);
    let mut opening_rng = tk_agents::Rng::new(tk_agents::mix(seed));
    let mut temperature_rng = tk_agents::Rng::new(tk_agents::mix(tk_agents::mix(seed)));

    let calls = Arc::new(AtomicU64::new(0));
    let nanos = Arc::new(AtomicU64::new(0));
    let timed = TimedEvaluator {
        inner: evaluator,
        calls: Arc::clone(&calls),
        nanos: Arc::clone(&nanos),
    };
    // `search_gumbel` takes its own `Selection::Puct { c_puct }` and its own
    // simulation budget from `GumbelOptions` explicitly; `mcts_opts` only
    // has to be well-formed, same as `tk_agents::AzAgent::choose`.
    let mcts_opts = MctsOptions {
        selection: Selection::Puct {
            c_puct: gumbel.c_puct,
            c_base: gumbel.c_base,
        },
    };
    let mut searcher = MctsSearcher::new(timed, mcts_opts);

    // A `Game`, not a bare `Position`, so this game ends on a threefold
    // repetition too (ADR 0023): `Position::is_terminal` alone knows no
    // history (ADR 0003), only `Game::outcome` can report
    // `Termination::Repetition`. This also gives every move's search its key
    // history (`Game::history`) for free.
    let mut game = Game::from_position(*rs, Position::initial(rs));

    // Opening: `opts.opening_plies` uniformly random half-moves, no search,
    // nothing recorded. If the game ends inside the opening itself (a real
    // possibility with enough random plies), the loop below never runs and
    // this game contributes zero records -- it is still counted as one
    // played game in `SelfplayStats::games` (set once in `run`, from
    // `cfg.games`, independent of how many records any single game
    // produces).
    while game.position().ply() < opts.opening_plies && game.outcome().is_none() {
        let legal = game.position().legal_move_list(rs);
        debug_assert!(
            !legal.is_empty(),
            "a non-terminal position has a legal move"
        );
        let idx = opening_rng.below(legal.len() as u32) as usize;
        let mv = legal.as_slice()[idx];
        let _ = game.play(mv);
    }

    let mut pending: Vec<PendingRecord> = Vec::new();

    // A node cap of exactly `root_simulations`, not an unbounded budget
    // (roadmap §5, no longer expressible at all): `search_gumbel` never ran
    // more than `root_simulations` root simulations on its own even before
    // this change, so this is not a new limit, only an explicit one --
    // verified by a temporary A/B test and a `.tksp` byte comparison when
    // this change was made.
    let budget = Budget::nodes(u64::from(gumbel.root_simulations));

    while game.outcome().is_none() {
        let pos = *game.position();
        if let Some(positions) = positions.as_deref_mut() {
            positions.push(pos);
        }

        let move_seed = rng.next_u64();
        let report = searcher.search_gumbel(&pos, rs, game.history(), budget, gumbel, move_seed);

        let input = tk_nnue::az_encoding::encode_az(rs, &pos).to_vec();
        let policy = policy_from_target(&report.policy_target);
        pending.push(PendingRecord {
            input,
            policy,
            ply: pos.ply(),
            side: pos.side(),
            root_value: report.best_value,
        });

        // Temperature sampling picks which move is *played*; the recorded
        // policy target above is always `policy_from_target(&report.policy_target)`
        // regardless (`SelfplayConfig::temperature`'s doc comment).
        let mv = if opts.temperature > 0.0 && pos.ply() < opts.temperature_plies {
            sample_by_temperature(
                &report.policy_logits,
                opts.temperature,
                &mut temperature_rng,
            )
        } else {
            report.best_move
        };

        let _ = game.play(mv);
    }

    let outcome = game
        .outcome()
        .expect("the loop above only exits once game.outcome() is Some");
    // ADR 0023 consequences: a game ended by threefold repetition carries
    // `z = 0` regardless of the raw kazan difference at that point -- it is
    // an officially drawn game, not a stone-margin win, so both `result` and
    // `margin` are forced to zero here (keeping the `result ==
    // margin.signum()` invariant every other termination already satisfies).
    let margin_from_white = if outcome.termination == Termination::Repetition {
        0
    } else {
        outcome.margin()
    };

    let records: Vec<Record> = pending
        .into_iter()
        .map(|p| {
            let margin = if p.side == Color::White {
                margin_from_white
            } else {
                -margin_from_white
            };
            Record {
                input: p.input,
                policy: p.policy,
                result: margin.signum(),
                margin,
                ply: p.ply,
                game_id: opts.game_id,
                root_value: p.root_value,
                flags: 0,
            }
        })
        .collect();

    let stats = GameStats {
        evaluations: calls.load(Ordering::Relaxed),
        total_nanos: start.elapsed().as_nanos(),
        inference_nanos: u128::from(nanos.load(Ordering::Relaxed)),
    };
    (records, stats, outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/tk-net/tests/fixtures/dummy.safetensors")
    }

    fn default_game_opts(game_id: u32) -> GameOptions {
        GameOptions {
            opening_plies: 0,
            temperature: 0.0,
            temperature_plies: 0,
            game_id,
        }
    }

    fn small_gumbel() -> GumbelOptions {
        GumbelOptions {
            root_simulations: 8,
            m: 16,
            c_visit: 50.0,
            c_scale: 1.0,
            c_puct: 1.5,
            c_base: None,
            terminal_value: tk_search::mcts::TerminalValue::default(),
            normalise_q: false,
            early_stop: None,
        }
    }

    fn make_cfg(threads: usize, seed: u64, games: usize, source: EvalSource) -> SelfplayConfig {
        make_cfg_with_options(threads, seed, games, source, 0, 0.0, 0)
    }

    #[allow(clippy::too_many_arguments)]
    fn make_cfg_with_options(
        threads: usize,
        seed: u64,
        games: usize,
        source: EvalSource,
        opening_plies: u16,
        temperature: f32,
        temperature_plies: u16,
    ) -> SelfplayConfig {
        SelfplayConfig {
            ruleset: Ruleset::bestemshi(),
            games,
            threads,
            seed,
            source,
            gumbel: small_gumbel(),
            opening_plies,
            temperature,
            temperature_plies,
        }
    }

    /// Shared assertions for one record/position pair: `Record::policy` sums
    /// to ~1 and is zero outside `pos`'s actual legal moves. Used by both
    /// the network-backed and [`EvalSource::Rollout`] variants of this test,
    /// which otherwise only differ in which evaluator [`play_game_dispatch`]
    /// picks.
    fn assert_policy_well_formed(rec: &Record, pos: &Position, rs: &Ruleset) {
        let sum: f32 = rec.policy.iter().sum();
        assert!(
            (sum - 1.0).abs() < 1e-4,
            "policy should sum to ~1.0, got {sum}"
        );

        let legal = pos.legal_move_list(rs);
        let mut legal_sources = [false; tk_core::MAX_PITS_PER_SIDE];
        for mv in legal.iter() {
            legal_sources[mv.source() as usize] = true;
        }
        for (pit, &p) in rec.policy.iter().enumerate() {
            if p != 0.0 {
                assert!(legal_sources[pit], "pit {pit} has no legal move but p={p}");
            }
        }
    }

    /// Shared assertions anchoring `records`' per-mover `margin`/`result`
    /// against the game's real, independently computed terminal `outcome`
    /// (a tautological version of this check would compare `rec.margin`
    /// against `rec.result`, which is literally the expression that derived
    /// `result` in the first place). Used by both the network-backed and
    /// [`EvalSource::Rollout`] variants of this test.
    fn assert_margin_matches_outcome(records: &[Record], outcome: Outcome) {
        assert!(!records.is_empty());
        assert_eq!(records[0].ply, 0);
        assert_eq!(
            records[0].margin,
            outcome.margin(),
            "ply 0 is White to move, and Outcome::margin() is already from White's perspective"
        );

        for (i, rec) in records.iter().enumerate() {
            assert!((-1..=1).contains(&rec.result));
            assert_eq!(rec.result, rec.margin.signum());
            assert_eq!(rec.ply, i as u16);
            if let Some(next) = records.get(i + 1) {
                assert_eq!(
                    rec.margin, -next.margin,
                    "the side to move alternates every ply, so the same terminal outcome, seen \
                     from each mover's own perspective, must flip sign every record"
                );
            }
        }
    }

    #[test]
    fn same_seed_is_deterministic_regardless_of_thread_count() {
        let source = EvalSource::Net(fixture_path());

        let (records_single, _) = run(&make_cfg(1, 42, 4, source.clone()));
        let (records_multi, _) = run(&make_cfg(4, 42, 4, source));

        assert_eq!(records_single.len(), records_multi.len());
        assert_eq!(records_single, records_multi);
    }

    #[test]
    fn same_seed_is_deterministic_regardless_of_thread_count_with_rollout() {
        let (records_single, _) = run(&make_cfg(1, 42, 4, EvalSource::Rollout));
        let (records_multi, _) = run(&make_cfg(4, 42, 4, EvalSource::Rollout));

        assert_eq!(records_single.len(), records_multi.len());
        assert_eq!(records_single, records_multi);
    }

    /// Guards against the bug the seed derivation used to have (bare
    /// `tk_agents::mix(cfg.seed ^ i as u64)`, `experiments/az-training.md`
    /// §"Finding -- `--seed` in `tk-selfplay`..."): since XOR is a
    /// bijection, two base seeds differing only by `d` used to visit
    /// exactly the same set of per-game seeds, just permuted across indices
    /// -- different base seeds would produce the same games reshuffled, not
    /// independent ones. Checks two things a mere `!=` on the record vectors
    /// would not catch on its own: the two datasets differ (not the same
    /// games in a different order -- compared by sorted-by-length game
    /// lengths, a cheap multiset proxy for "the same games repeated"), and
    /// neither is empty.
    #[test]
    fn different_base_seeds_produce_independent_games_not_a_reshuffle() {
        let (records_a, _) = run(&make_cfg(1, 1, 6, EvalSource::Rollout));
        let (records_b, _) = run(&make_cfg(1, 2, 6, EvalSource::Rollout));

        assert!(!records_a.is_empty());
        assert!(!records_b.is_empty());
        assert_ne!(
            records_a, records_b,
            "different base seeds should not produce byte-identical datasets"
        );

        // Per-game record counts (game lengths), recovered from `ply`
        // resetting to 0 at the start of every game -- the same reshuffle
        // that a bare XOR derivation would produce (same games, permuted
        // across indices) would leave this multiset of lengths unchanged
        // even though the flattened record order differs.
        fn game_lengths(records: &[Record]) -> Vec<usize> {
            let mut lengths = Vec::new();
            let mut current = 0usize;
            for rec in records {
                if rec.ply == 0 && current > 0 {
                    lengths.push(current);
                    current = 0;
                }
                current += 1;
            }
            if current > 0 {
                lengths.push(current);
            }
            lengths.sort_unstable();
            lengths
        }

        let lengths_a = game_lengths(&records_a);
        let lengths_b = game_lengths(&records_b);
        assert_ne!(
            lengths_a, lengths_b,
            "different base seeds should not just reshuffle the same set of games \
             across indices (same multiset of game lengths): {lengths_a:?} vs {lengths_b:?}"
        );
    }

    #[test]
    fn every_record_has_a_well_formed_policy() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let rs = Ruleset::bestemshi();
        let seed = tk_agents::mix(7u64);
        let mut positions = Vec::new();
        let (records, _stats, _outcome) = play_game_dispatch(
            &rs,
            Some(&net),
            &small_gumbel(),
            seed,
            &default_game_opts(0),
            Some(&mut positions),
        );

        assert!(!records.is_empty());
        assert_eq!(records.len(), positions.len());

        for (rec, pos) in records.iter().zip(positions.iter()) {
            assert_policy_well_formed(rec, pos, &rs);
        }
    }

    #[test]
    fn rollout_mode_has_well_formed_policies_too() {
        let rs = Ruleset::bestemshi();
        let seed = tk_agents::mix(7u64);
        let mut positions = Vec::new();
        let (records, _stats, _outcome) = play_game_dispatch(
            &rs,
            None,
            &small_gumbel(),
            seed,
            &default_game_opts(0),
            Some(&mut positions),
        );

        assert!(!records.is_empty());
        assert_eq!(records.len(), positions.len());

        for (rec, pos) in records.iter().zip(positions.iter()) {
            assert_policy_well_formed(rec, pos, &rs);
        }
    }

    #[test]
    fn record_margin_matches_the_real_outcome_from_the_movers_perspective() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let rs = Ruleset::bestemshi();
        let seed = tk_agents::mix(11u64);
        let (records, _stats, outcome) = play_game_dispatch(
            &rs,
            Some(&net),
            &small_gumbel(),
            seed,
            &default_game_opts(0),
            None,
        );

        assert_margin_matches_outcome(&records, outcome);
    }

    #[test]
    fn rollout_mode_margin_matches_the_real_outcome_too() {
        let rs = Ruleset::bestemshi();
        let seed = tk_agents::mix(11u64);
        let (records, _stats, outcome) = play_game_dispatch(
            &rs,
            None,
            &small_gumbel(),
            seed,
            &default_game_opts(0),
            None,
        );

        assert_margin_matches_outcome(&records, outcome);
    }

    #[test]
    fn policy_from_target_sums_shared_source_pits() {
        // `Move::new(3)` and `Move::declining(3)` share `source() == 3`
        // (declining a tuzdik at the same pit): `Record::policy`'s doc
        // comment calls this the delicate case that a Bestemshi game (which
        // never offers a tuzdik choice) cannot exercise end to end.
        let target = [
            (Move::new(3), 0.3f32),
            (Move::declining(3), 0.2f32),
            (Move::new(5), 0.5f32),
        ];

        let policy = policy_from_target(&target);

        assert!(
            (policy[3] - 0.5).abs() < 1e-6,
            "pit 3 should sum both shares: {policy:?}"
        );
        assert!(
            (policy[5] - 0.5).abs() < 1e-6,
            "pit 5 should keep its own share: {policy:?}"
        );
        let sum: f32 = policy.iter().sum();
        assert!(
            (sum - 1.0).abs() < 1e-6,
            "total probability should be preserved: {sum}"
        );
    }

    #[test]
    fn a_full_game_terminates_and_stats_match_records() {
        let (records, stats) = run(&make_cfg(1, 3, 2, EvalSource::Net(fixture_path())));

        assert_eq!(stats.positions, records.len());
        assert_eq!(stats.games, 2);
    }

    #[test]
    fn a_full_rollout_game_terminates_and_stats_match_records() {
        let (records, stats) = run(&make_cfg(1, 3, 2, EvalSource::Rollout));

        assert_eq!(stats.positions, records.len());
        assert_eq!(stats.games, 2);
    }

    /// Same determinism invariant as
    /// [`same_seed_is_deterministic_regardless_of_thread_count`], but with
    /// [`SelfplayConfig::opening_plies`]/[`SelfplayConfig::temperature`]/
    /// [`SelfplayConfig::temperature_plies`] all active (Fase 7, Bloque C,
    /// sub-paso C2): the three per-game RNG streams `play_game` derives must
    /// stay independent of scheduling, exactly like the search-only stream
    /// already did.
    #[test]
    fn determinism_holds_with_opening_and_temperature_active() {
        let source = EvalSource::Rollout;
        let cfg_single = make_cfg_with_options(1, 77, 6, source.clone(), 4, 1.0, 10);
        let cfg_multi = make_cfg_with_options(4, 77, 6, source, 4, 1.0, 10);

        let (records_single, _) = run(&cfg_single);
        let (records_multi, _) = run(&cfg_multi);

        assert_eq!(records_single.len(), records_multi.len());
        assert_eq!(records_single, records_multi);
    }

    /// [`SelfplayConfig::opening_plies`]: no record is ever produced for a
    /// ply earlier than the opening (the random opening moves themselves are
    /// never recorded), and playing several games produces at least two
    /// different recorded starting positions -- the diversity the option
    /// exists to add (today every game starts from the exact same position).
    #[test]
    fn opening_plies_are_never_recorded_and_add_position_diversity() {
        let opening_plies = 4u16;
        let (records, _stats) = run(&make_cfg_with_options(
            1,
            99,
            8,
            EvalSource::Rollout,
            opening_plies,
            0.0,
            0,
        ));

        assert!(!records.is_empty());
        for rec in &records {
            assert!(
                rec.ply >= opening_plies,
                "no record should have ply < opening_plies ({opening_plies}), got {}",
                rec.ply
            );
        }

        // The first recorded position of every game has `ply == opening_plies`
        // exactly (ply increases monotonically within a game and resets to
        // `opening_plies`, not `0`, at the start of the next one).
        let first_inputs: Vec<_> = records
            .iter()
            .filter(|rec| rec.ply == opening_plies)
            .map(|rec| rec.input.clone())
            .collect();
        assert!(
            first_inputs.len() >= 2,
            "expected several games' worth of opening positions, got {}",
            first_inputs.len()
        );
        let all_identical = first_inputs.windows(2).all(|w| w[0] == w[1]);
        assert!(
            !all_identical,
            "expected at least two distinct recorded opening positions among {} games",
            first_inputs.len()
        );
    }

    /// [`SelfplayConfig::temperature`]: sampling from
    /// `softmax(policy_logits / temperature)` picks a different sequence of
    /// moves than argmax (`temperature = 0.0`), same seed and everything
    /// else held fixed.
    #[test]
    fn temperature_sampling_changes_the_games_played() {
        let argmax = make_cfg_with_options(1, 55, 6, EvalSource::Rollout, 0, 0.0, 0);
        let sampled = make_cfg_with_options(1, 55, 6, EvalSource::Rollout, 0, 1.0, 10);

        let (records_argmax, _) = run(&argmax);
        let (records_sampled, _) = run(&sampled);

        assert!(!records_argmax.is_empty());
        assert!(!records_sampled.is_empty());
        assert_ne!(
            records_argmax, records_sampled,
            "temperature sampling should diverge from argmax with the same seed"
        );
    }

    /// [`Record::game_id`] is the index of the game a record was sampled
    /// from, and the flattened `Vec<Record>` [`run`] returns is
    /// non-decreasing in `game_id` (games are concatenated in index order,
    /// [`run`]'s own doc comment).
    #[test]
    fn game_id_is_the_games_index_and_non_decreasing() {
        let games = 5usize;
        let (records, _stats) = run(&make_cfg(1, 7, games, EvalSource::Rollout));

        assert!(!records.is_empty());
        for w in records.windows(2) {
            assert!(
                w[0].game_id <= w[1].game_id,
                "game_id must be non-decreasing: {} then {}",
                w[0].game_id,
                w[1].game_id
            );
        }
        for rec in &records {
            assert!((rec.game_id as usize) < games);
        }
        for g in 0..games as u32 {
            assert!(
                records.iter().any(|r| r.game_id == g),
                "expected at least one record with game_id {g}"
            );
        }
    }

    /// [`Record::root_value`] is always in `[-1, 1]`, and survives a write
    /// to disk and back (`selfplay_dataset::write_dataset`/
    /// `selfplay_dataset::read_dataset`) within the `<= 1e-4` error
    /// [`crate::selfplay_dataset::ROOT_VALUE_SCALE`]'s doc comment promises.
    #[test]
    fn root_value_is_bounded_and_survives_disk_round_trip() {
        let (records, _stats) = run(&make_cfg(1, 21, 3, EvalSource::Rollout));
        assert!(!records.is_empty());
        for rec in &records {
            assert!(
                (-1.0..=1.0).contains(&rec.root_value),
                "root_value out of range: {}",
                rec.root_value
            );
        }

        let path = std::env::temp_dir().join(format!(
            "tk-selfplay-root-value-roundtrip-{}-{}.tksp",
            std::process::id(),
            line!()
        ));
        let tag = crate::selfplay_dataset::RulesetTag::of(&Ruleset::bestemshi())
            .expect("bestemshi has a tag");
        crate::selfplay_dataset::write_dataset(
            &path,
            tag,
            tk_nnue::az_encoding::AZ_INPUT_LEN,
            &records,
        )
        .expect("write");
        let (_header, read_back) = crate::selfplay_dataset::read_dataset(&path).expect("read");

        for (orig, back) in records.iter().zip(read_back.iter()) {
            assert!(
                (orig.root_value - back.root_value).abs() <= 1e-4,
                "root_value round trip error too big: {} vs {}",
                orig.root_value,
                back.root_value
            );
        }

        std::fs::remove_file(&path).ok();
    }

    /// [`Record::flags`]: no writer in this codebase sets any bit yet, so
    /// every record produced by [`run`] today has `flags == 0`
    /// ([`crate::selfplay_dataset::FLAG_PCR_LOW_PLAYOUTS`] is reserved, unused).
    #[test]
    fn every_record_has_flags_zero_today() {
        let (records, _stats) = run(&make_cfg(1, 33, 3, EvalSource::Rollout));
        assert!(!records.is_empty());
        for rec in &records {
            assert_eq!(rec.flags, 0);
        }
    }

    /// [`SelfplayConfig::temperature_plies`] `= 0` disables temperature
    /// sampling regardless of [`SelfplayConfig::temperature`]: the CLI
    /// allows setting a positive temperature together with
    /// `--temperature-plies 0`, and `play_game`'s contract promises that
    /// combination plays exact argmax, byte for byte like
    /// `temperature = 0.0` (`SelfplayConfig::temperature`'s doc comment:
    /// "argmax always applies from this ply onward" when
    /// `temperature_plies == 0`).
    #[test]
    fn temperature_plies_zero_disables_sampling_even_with_temperature_set() {
        let argmax = make_cfg_with_options(1, 55, 6, EvalSource::Rollout, 0, 0.0, 0);
        let temperature_but_no_plies =
            make_cfg_with_options(1, 55, 6, EvalSource::Rollout, 0, 1.0, 0);

        let (records_argmax, _) = run(&argmax);
        let (records_with_temperature, _) = run(&temperature_but_no_plies);

        assert_eq!(
            records_argmax, records_with_temperature,
            "temperature_plies = 0 must play exact argmax regardless of temperature"
        );
    }

    /// A game that ends *during* the random opening (before `play_game`'s
    /// main recording loop ever runs, because `pos.is_terminal(rs)` is
    /// already `Some` once the opening's random plies are done) contributes
    /// zero records to the dataset, leaving a hole in [`Record::game_id`]'s
    /// numbering -- `play_game`'s own doc comment already documents this as
    /// a real, not hypothetical, case ("If the game ends inside the opening
    /// itself ... this game contributes zero records"), and the Python
    /// reader on the training side is relied upon to tolerate it.
    /// `bestemshi` (5 pits/side, 50 stones, a win threshold of 26) with the
    /// CLI's maximum `--opening-plies` (`bins/tk-selfplay/src/main.rs`'s
    /// `MAX_OPENING_PLIES`) and pure random play reaches that threshold
    /// inside the opening often enough that seed `0` already exhibits it,
    /// found empirically rather than constructed by hand.
    #[test]
    fn a_game_ending_inside_the_opening_leaves_a_game_id_gap_without_breaking_anything() {
        let cfg = make_cfg_with_options(1, 0, 6, EvalSource::Rollout, 40, 0.0, 0);
        let (records, stats) = run(&cfg);

        assert_eq!(stats.games, 6);
        assert!(!records.is_empty());

        let mut distinct_game_ids = std::collections::HashSet::new();
        for rec in &records {
            distinct_game_ids.insert(rec.game_id);
        }
        assert!(
            distinct_game_ids.len() < stats.games,
            "expected at least one of {} games to end inside the opening (seed 0, \
             opening_plies 40) and leave a gap in game_id, but every game produced records",
            stats.games
        );

        for w in records.windows(2) {
            assert!(
                w[0].game_id <= w[1].game_id,
                "game_id must stay non-decreasing even across a gap: {} then {}",
                w[0].game_id,
                w[1].game_id
            );
        }
        for rec in &records {
            assert!((rec.game_id as usize) < stats.games);
        }
    }
}
