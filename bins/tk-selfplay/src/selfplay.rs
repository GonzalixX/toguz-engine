//! Parallel self-play engine (`PROJECT_BRIEF.md` §5 Fase 5, Paso 5).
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

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use tk_core::{Budget, Color, Move, MoveList, Outcome, Position, Ruleset};
use tk_net::PolicyValueNet;
use tk_search::mcts::{
    GumbelOptions, LeafEval, LeafEvaluator, MctsOptions, MctsSearcher, Selection,
};

use crate::dataset::Record;

/// Configuration for one [`run`] call.
pub struct SelfplayConfig {
    /// Rule set every game is played under.
    pub ruleset: Ruleset,
    /// Number of games to play.
    pub games: usize,
    /// Number of worker threads (clamped to at least 1).
    pub threads: usize,
    /// Base seed. Game `i`'s own seed is `tk_agents::mix(seed ^ i as u64)`,
    /// so the resulting dataset is reproducible independent of `threads`.
    pub seed: u64,
    /// Gumbel top-*k* + *sequential halving* parameters used at the root of
    /// every move's search (`tk_search::mcts::MctsSearcher::search_gumbel`).
    pub gumbel: GumbelOptions,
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
    /// Total number of leaf-evaluator (network) calls, summed over every
    /// game -- one per expanded MCTS node.
    pub evaluations: u64,
    /// Total time spent playing, summed over every game (not a wall-clock
    /// measurement of the whole parallel run: with `threads > 1` several
    /// games overlap in real time, so this sum can exceed the actual
    /// duration of [`run`]).
    pub total_nanos: u128,
    /// Total time spent inside the network evaluator, summed over every
    /// game (subset of `total_nanos`); the ratio of the two is the
    /// simulation/inference split `docs/plans/fase-5.md` Paso 5 asks to
    /// measure before optimising anything.
    pub inference_nanos: u128,
}

/// Wraps [`tk_agents::NetworkEvaluator`] to measure how much of the search's
/// wall-clock time is spent inside network inference versus tree
/// bookkeeping. `calls`/`nanos` are shared via `Rc<Cell<_>>` (not `Arc`
/// /atomics) rather than returned directly: [`MctsSearcher`] takes ownership
/// of its [`LeafEvaluator`] and exposes no way to hand it back, so this
/// keeps a second, cheap handle to the same counters alive in the calling
/// scope. Each game (and its `TimedEvaluator`) lives entirely on one thread
/// (see [`run`]'s threading model above), so the non-atomic, non-`Send`
/// `Rc<Cell<_>>` never crosses a thread boundary.
struct TimedEvaluator<'a> {
    inner: tk_agents::NetworkEvaluator<'a>,
    calls: Rc<Cell<u64>>,
    nanos: Rc<Cell<u128>>,
}

impl<'a> LeafEvaluator for TimedEvaluator<'a> {
    fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval {
        let start = Instant::now();
        let result = self.inner.evaluate(rs, pos, legal);
        let elapsed = start.elapsed().as_nanos();
        self.calls.set(self.calls.get() + 1);
        self.nanos.set(self.nanos.get() + elapsed);
        result
    }
}

/// A dataset record pending its game's real outcome: everything is known
/// except `result`/`margin`, which depend on how the game that hasn't
/// finished yet actually ends.
struct PendingRecord {
    input: [f32; tk_nnue::encoding::INPUT_LEN],
    policy: [f32; tk_core::MAX_PITS_PER_SIDE],
    ply: u16,
    side: Color,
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

/// Plays out `cfg.games` self-play games under `cfg.ruleset` with `net`,
/// across `cfg.threads` worker threads, and returns every sampled dataset
/// record plus aggregate statistics.
///
/// Deterministic in the sense `CLAUDE.md` §Invariantes requires of the
/// arena: the returned `Vec<Record>` (and its order) depends only on
/// `cfg.seed`/`cfg.games`/`cfg.ruleset`/`cfg.gumbel` and `net`'s weights,
/// never on `cfg.threads` or on scheduling.
#[must_use]
pub fn run(cfg: &SelfplayConfig, net: &PolicyValueNet) -> (Vec<Record>, SelfplayStats) {
    let n = cfg.games;
    let threads = cfg.threads.max(1);

    let next_index = AtomicUsize::new(0);
    let slots: Mutex<Vec<Slot>> = Mutex::new((0..n).map(|_| None).collect());

    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let i = next_index.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    break;
                }
                let seed = tk_agents::mix(cfg.seed ^ i as u64);
                let (game_records, game_stats, _outcome) =
                    play_game(&cfg.ruleset, net, &cfg.gumbel, seed, None);
                let mut guard = slots.lock().unwrap_or_else(|e| e.into_inner());
                guard[i] = Some((game_records, game_stats));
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
fn play_game(
    rs: &Ruleset,
    net: &PolicyValueNet,
    gumbel: &GumbelOptions,
    seed: u64,
    mut positions: Option<&mut Vec<Position>>,
) -> (Vec<Record>, GameStats, Outcome) {
    let start = Instant::now();
    let mut rng = tk_agents::Rng::new(seed);

    let calls = Rc::new(Cell::new(0u64));
    let nanos = Rc::new(Cell::new(0u128));
    let timed = TimedEvaluator {
        inner: tk_agents::NetworkEvaluator::new(net),
        calls: Rc::clone(&calls),
        nanos: Rc::clone(&nanos),
    };
    // `search_gumbel` takes its own `Selection::Puct { c_puct }` and its own
    // simulation budget from `GumbelOptions` explicitly; `mcts_opts` only
    // has to be well-formed, same as `tk_agents::AzAgent::choose`.
    let mcts_opts = MctsOptions {
        selection: Selection::Puct {
            c_puct: gumbel.c_puct,
        },
        simulations: gumbel.root_simulations,
    };
    let mut searcher = MctsSearcher::new(timed, mcts_opts);

    let mut pos = Position::initial(rs);
    let mut pending: Vec<PendingRecord> = Vec::new();

    while pos.is_terminal(rs).is_none() {
        if let Some(positions) = positions.as_deref_mut() {
            positions.push(pos);
        }

        let move_seed = rng.next_u64();
        let report = searcher.search_gumbel(&pos, rs, Budget::UNLIMITED, gumbel, move_seed);

        let input = tk_nnue::encoding::encode(rs, &pos);
        let policy = policy_from_target(&report.policy_target);
        pending.push(PendingRecord {
            input,
            policy,
            ply: pos.ply(),
            side: pos.side(),
        });

        pos.make_move(rs, report.best_move);
    }

    let outcome = pos
        .is_terminal(rs)
        .expect("the loop above only exits once pos.is_terminal(rs) is Some");
    let margin_from_white = outcome.margin();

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
            }
        })
        .collect();

    let stats = GameStats {
        evaluations: calls.get(),
        total_nanos: start.elapsed().as_nanos(),
        inference_nanos: nanos.get(),
    };
    (records, stats, outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/tk-net/tests/fixtures/dummy.onnx")
    }

    fn small_gumbel() -> GumbelOptions {
        GumbelOptions {
            root_simulations: 8,
            m: 16,
            c_visit: 50.0,
            c_scale: 1.0,
            c_puct: 1.5,
        }
    }

    fn make_cfg(threads: usize, seed: u64, games: usize) -> SelfplayConfig {
        SelfplayConfig {
            ruleset: Ruleset::bestemshi(),
            games,
            threads,
            seed,
            gumbel: small_gumbel(),
        }
    }

    #[test]
    fn same_seed_is_deterministic_regardless_of_thread_count() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");

        let (records_single, _) = run(&make_cfg(1, 42, 4), &net);
        let (records_multi, _) = run(&make_cfg(4, 42, 4), &net);

        assert_eq!(records_single.len(), records_multi.len());
        assert_eq!(records_single, records_multi);
    }

    #[test]
    fn every_record_has_a_well_formed_policy() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let rs = Ruleset::bestemshi();
        let seed = tk_agents::mix(7u64);
        let mut positions = Vec::new();
        let (records, _stats, _outcome) =
            play_game(&rs, &net, &small_gumbel(), seed, Some(&mut positions));

        assert!(!records.is_empty());
        assert_eq!(records.len(), positions.len());

        for (rec, pos) in records.iter().zip(positions.iter()) {
            let sum: f32 = rec.policy.iter().sum();
            assert!(
                (sum - 1.0).abs() < 1e-4,
                "policy should sum to ~1.0, got {sum}"
            );

            let legal = pos.legal_move_list(&rs);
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
    }

    #[test]
    fn record_margin_matches_the_real_outcome_from_the_movers_perspective() {
        // A tautological version of this test would compare `rec.margin`
        // against `rec.result`, which is literally the expression that
        // derived `result` in the first place: it would pass just as well
        // if `play_game`'s per-side negation were deleted and every margin
        // were left from White's perspective. Instead, this anchors against
        // `outcome` (the real, independently computed terminal result) and
        // the fact that the side to move alternates every ply.
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let rs = Ruleset::bestemshi();
        let seed = tk_agents::mix(11u64);
        let (records, _stats, outcome) = play_game(&rs, &net, &small_gumbel(), seed, None);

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
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let (records, stats) = run(&make_cfg(1, 3, 2), &net);

        assert_eq!(stats.positions, records.len());
        assert_eq!(stats.games, 2);
    }
}
