//! Root-parallel threads for one Gumbel search (roadmap 4.3,
//! `docs/plans/single-game-threads.md` §2.4): the group runner, which spends
//! one thread's share of a halving phase, and the worker pool, which runs
//! the other threads' shares.
//!
//! A phase's live candidates are dealt round-robin into groups, one per
//! thread. Each group owns its candidates' sub-arenas (inside their
//! [`Lane`]s) for the phase, so a group never reads or writes anything of
//! another's, and the lanes travel to a worker and back by value over
//! channels. What each lane simulates and how far its sub-arena may grow are
//! fixed before any thread starts, and the results are folded back in
//! candidate order, so the outcome does not depend on the number of threads.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread::Scope;
use std::time::{Duration, Instant};

use tk_core::Ruleset;

use super::evaluator::LeafEvaluator;
use super::forest::Lane;
use super::options::TerminalValue;
use super::searcher::{run_batch, TreeContext};

/// Below this many simulations in a phase, the phase runs on the calling
/// thread alone: handing lanes to workers and waiting for them costs a few
/// microseconds per phase, which a phase this small cannot repay.
/// Correctness does not depend on it (any value gives the same results); to
/// be tuned with the bench.
pub(super) const MIN_PARALLEL_PHASE_SIMS: u64 = 64;

/// The wall-clock limit of a call and when it started, for the per-batch
/// check ([`run_group`]).
#[derive(Clone, Copy)]
pub(super) struct Clock {
    /// `Budget::time`, if any.
    pub(super) limit: Option<Duration>,
    /// When the call began.
    pub(super) start: Instant,
}

/// What a group's batches need that does not change from batch to batch:
/// the ruleset, the repetition context, the PUCT constants and the cancel
/// flag.
pub(super) struct Env<'a> {
    /// The game's ruleset.
    pub(super) rs: &'a Ruleset,
    /// Repetition history and the forest root's key, shared by every
    /// descent.
    pub(super) ctx: &'a TreeContext<'a>,
    /// PUCT exploration constant.
    pub(super) c_puct: f32,
    /// PUCT's optional `c_base`.
    pub(super) c_base: Option<f32>,
    /// How a real terminal position is valued.
    pub(super) terminal_value: TerminalValue,
    /// Cooperative cancellation, checked as often as the clock.
    pub(super) cancel: &'a AtomicBool,
}

/// What a group did.
pub(super) struct GroupOutcome {
    /// Simulations run.
    pub(super) simulated: u64,
    /// Whether the clock or `cancel` stopped the group before its plan was
    /// spent.
    pub(super) cut: bool,
}

/// Spends one group's share of a phase: `lanes` (the group's candidates, in
/// candidate order, so each lane's `sims` is no larger than the one before
/// it) run repetition-major, exactly as a phase on one thread would, one
/// batch per repetition `i` over the prefix of lanes still owed a simulation
/// (`sims > i`).
///
/// The clock and `cancel` are checked before every batch. A batch is atomic
/// (it resolves in full once started), so a thread overshoots a limit by at
/// most its own group's one batch: in `kazakh`, at most `ceil(m / threads)`
/// simulations' worth of work.
pub(super) fn run_group<E: LeafEvaluator>(
    evaluator: &mut E,
    path_pool: &mut Vec<Vec<usize>>,
    env: &Env,
    clock: Clock,
    lanes: &mut [Lane],
) -> GroupOutcome {
    debug_assert!(
        lanes.windows(2).all(|w| w[0].sims >= w[1].sims),
        "a group's lanes must be in non-increasing order of planned simulations"
    );
    let mut outcome = GroupOutcome {
        simulated: 0,
        cut: false,
    };
    let repetitions = lanes.first().map_or(0, |lane| lane.sims);
    for rep in 0..repetitions {
        let timed_out = clock
            .limit
            .is_some_and(|limit| clock.start.elapsed() > limit);
        if timed_out || env.cancel.load(Ordering::Relaxed) {
            outcome.cut = true;
            break;
        }
        let batch_len = lanes.partition_point(|lane| lane.sims > rep);
        run_batch(
            evaluator,
            path_pool,
            env.rs,
            env.ctx,
            &mut lanes[..batch_len],
            env.c_puct,
            env.c_base,
            env.terminal_value,
        );
        outcome.simulated += batch_len as u64;
    }
    outcome
}

/// Spends a whole phase: `lanes` (every live candidate, in candidate order)
/// are dealt round-robin into `threads` groups (position `k` to group
/// `k % threads`, keeping order within a group), group 0 runs here with
/// `evaluator` while groups `1..threads` run on the pool's workers, and the
/// lanes come back in `lanes`, in their original order, with the totals of
/// every group. With `threads == 1` (or no pool) it is [`run_group`] over
/// `lanes` as they are, the batches of a one-thread search.
///
/// `threads` must not exceed `pool.threads()` nor the number of lanes.
pub(super) fn run_phase<E: LeafEvaluator>(
    pool: Option<&Pool>,
    threads: usize,
    evaluator: &mut E,
    path_pool: &mut Vec<Vec<usize>>,
    env: &Env,
    clock: Clock,
    lanes: &mut Vec<Lane>,
) -> GroupOutcome {
    let pool = match pool {
        Some(pool) if threads > 1 => pool,
        _ => return run_group(evaluator, path_pool, env, clock, lanes),
    };
    debug_assert!(threads <= pool.threads() && threads <= lanes.len());
    let count = lanes.len();
    let mut groups: Vec<Vec<Lane>> = (0..threads).map(|_| Vec::new()).collect();
    for (k, lane) in lanes.drain(..).enumerate() {
        groups[k % threads].push(lane);
    }
    let mut groups = groups.into_iter();
    let mut own = groups.next().unwrap_or_default();
    for (worker, group) in groups.enumerate() {
        pool.dispatch(worker, group, clock);
    }
    let mut outcome = run_group(evaluator, path_pool, env, clock, &mut own);
    let mut returned = vec![own.into_iter()];
    for worker in 0..threads - 1 {
        let result = pool.collect(worker);
        outcome.simulated += result.outcome.simulated;
        outcome.cut |= result.outcome.cut;
        returned.push(result.lanes.into_iter());
    }
    // Back into position order: `k` is entry `k / threads` of group
    // `k % threads`.
    for k in 0..count {
        let lane = returned[k % threads]
            .next()
            .expect("every dealt lane comes back from its group");
        lanes.push(lane);
    }
    outcome
}

/// A group of lanes handed to a worker for one phase.
struct Job {
    lanes: Vec<Lane>,
    clock: Clock,
}

/// What a worker hands back: the group's lanes, with their sub-arenas, and
/// what the group did.
pub(super) struct JobResult {
    /// The lanes of the job, in the order they were sent.
    pub(super) lanes: Vec<Lane>,
    /// What the group did.
    pub(super) outcome: GroupOutcome,
}

/// The two ends of one worker's channels. One pair per worker, rather than a
/// shared result channel, so that a worker that panics closes its own result
/// channel and the caller's `recv` fails instead of waiting forever for a
/// result that will never come.
struct WorkerLink {
    jobs: Sender<Job>,
    results: Receiver<JobResult>,
}

/// What a worker keeps for the whole call: constant while the pool lives.
#[derive(Clone, Copy)]
pub(super) struct Shared<'a> {
    /// The game's ruleset.
    pub(super) rs: &'a Ruleset,
    /// Cooperative cancellation.
    pub(super) cancel: &'a AtomicBool,
    /// The forest root's `(key, kazan sum)`.
    pub(super) outer: (u64, u16),
    /// PUCT exploration constant.
    pub(super) c_puct: f32,
    /// PUCT's optional `c_base`.
    pub(super) c_base: Option<f32>,
    /// How a real terminal position is valued.
    pub(super) terminal_value: TerminalValue,
    /// `rs.repetition_draw`.
    pub(super) repetition_draw: bool,
}

/// The worker threads of one `run_anytime_rounds` call: one per helper
/// evaluator, each fed over its own channel pair. Dropping the pool closes
/// the job channels, which ends the workers.
pub(super) struct Pool {
    workers: Vec<WorkerLink>,
}

impl Pool {
    /// Spawns one worker on `scope` per helper evaluator. Each worker owns
    /// `&mut` its helper, its own path pool and its own copy of `history`.
    pub(super) fn spawn<'scope, 'env, E: LeafEvaluator + Send>(
        scope: &'scope Scope<'scope, 'env>,
        helpers: &'env mut [E],
        history: &[u64],
        shared: Shared<'env>,
    ) -> Pool {
        let workers = helpers
            .iter_mut()
            .map(|helper| {
                let (job_tx, job_rx) = channel::<Job>();
                let (result_tx, result_rx) = channel::<JobResult>();
                let history = history.to_vec();
                let Shared {
                    rs,
                    cancel,
                    outer,
                    c_puct,
                    c_base,
                    terminal_value,
                    repetition_draw,
                } = shared;
                scope.spawn(move || {
                    let ctx = TreeContext {
                        history: &history,
                        repetition_draw,
                        outer: Some(outer),
                        root_is_tree_root: false,
                    };
                    let env = Env {
                        rs,
                        ctx: &ctx,
                        c_puct,
                        c_base,
                        terminal_value,
                        cancel,
                    };
                    let mut path_pool = Vec::new();
                    // Ends when the pool (the only sender) is dropped.
                    for Job { mut lanes, clock } in job_rx {
                        let outcome = run_group(helper, &mut path_pool, &env, clock, &mut lanes);
                        if result_tx.send(JobResult { lanes, outcome }).is_err() {
                            break;
                        }
                    }
                });
                WorkerLink {
                    jobs: job_tx,
                    results: result_rx,
                }
            })
            .collect();
        Pool { workers }
    }

    /// Number of threads a phase can use: the workers plus the calling
    /// thread.
    pub(super) fn threads(&self) -> usize {
        1 + self.workers.len()
    }

    /// Hands `lanes` to worker `worker` (`0..threads() - 1`) to run as one
    /// group.
    ///
    /// # Panics
    ///
    /// Panics if the worker has died, which only a panic in it can cause.
    pub(super) fn dispatch(&self, worker: usize, lanes: Vec<Lane>, clock: Clock) {
        if self.workers[worker]
            .jobs
            .send(Job { lanes, clock })
            .is_err()
        {
            panic!("a Gumbel search worker thread died (it panicked) before its phase started");
        }
    }

    /// Waits for worker `worker`'s result for the group it was last
    /// [`Pool::dispatch`]ed.
    ///
    /// # Panics
    ///
    /// Panics if the worker died mid-phase (a panic in its evaluator or its
    /// search). It is this panic, the calling thread's own, that
    /// [`std::thread::scope`] resumes when the scope's closure unwinds; the
    /// worker's own panic message reaches stderr only through the panic hook.
    pub(super) fn collect(&self, worker: usize) -> JobResult {
        match self.workers[worker].results.recv() {
            Ok(result) => result,
            Err(_) => panic!("a Gumbel search worker thread died (it panicked) mid-phase"),
        }
    }
}
