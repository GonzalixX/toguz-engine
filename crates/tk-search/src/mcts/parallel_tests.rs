//! Tests of the threaded Gumbel search (roadmap 4.3,
//! `docs/plans/single-game-threads.md` §5 tests 2-5): N threads reproduce one
//! thread bit for bit at fixed nodes, the threads really run, the node cap
//! stays deterministic, and a cancel in the middle of a phase neither hangs
//! nor loses a proof.
//!
//! Every searcher here that has helpers also has
//! `with_min_parallel_phase_sims_for_test(0)`, so that even a tiny phase is
//! dealt to the workers ([`gumbel_searcher`]).

use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;
use std::time::Duration;

use super::golden_tests::{all_cases, gumbel_searcher, EXPECTED};
use super::node::combine_proofs;
use super::reuse_tests::{FixedVerdict, HashEval};
use super::tests::{reference_proof, small_endgames};
use super::*;
use tk_core::{Budget, Color, MoveList, Position, Ruleset};

/// Thread counts the equivalence tests run: below, at and above the number
/// of candidates of a phase (up to 9 legal moves in `kazakh`).
const THREADS: [usize; 6] = [2, 3, 4, 8, 9, 16];

#[test]
fn golden_reports_are_identical_at_any_number_of_threads() {
    for threads in THREADS {
        let actual = all_cases(threads);
        assert_eq!(actual.len(), EXPECTED.len(), "the set of cases changed");
        for ((label, hash), &(exp_label, exp_hash)) in actual.iter().zip(EXPECTED) {
            assert_eq!(label, exp_label, "the set of cases changed");
            assert_eq!(
                *hash, exp_hash,
                "{threads} threads differ from the golden hash for {label}"
            );
        }
    }
}

/// [`HashEval`] that remembers which threads called it.
struct ThreadSpy {
    inner: HashEval,
    seen: Arc<Mutex<HashSet<ThreadId>>>,
}

impl LeafEvaluator for ThreadSpy {
    fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval {
        self.seen
            .lock()
            .expect("no thread panics holding the lock")
            .insert(std::thread::current().id());
        self.inner.evaluate(rs, pos, legal)
    }
}

#[test]
fn helper_evaluators_run_on_their_own_threads() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let seen = Arc::new(Mutex::new(HashSet::new()));
    let make = || ThreadSpy {
        inner: HashEval,
        seen: Arc::clone(&seen),
    };
    let mut searcher = gumbel_searcher(4, make);
    assert_eq!(searcher.threads(), 4);
    let report =
        searcher.search_gumbel(&pos, &rs, &[], Budget::nodes(2_000), &gumbel_opts(64, 8), 5);
    let threads_seen = seen.lock().expect("no panic").len();
    assert!(
        threads_seen > 1,
        "all {} simulations ran on one thread",
        report.nodes
    );

    // And the helpers are given back: a second search on the same searcher
    // still has all of them, and still agrees with a single thread.
    assert_eq!(searcher.threads(), 4);
    let again =
        searcher.search_gumbel(&pos, &rs, &[], Budget::nodes(2_000), &gumbel_opts(64, 8), 5);
    assert_eq!(again, report);
    let single = MctsSearcher::for_gumbel(HashEval).search_gumbel(
        &pos,
        &rs,
        &[],
        Budget::nodes(2_000),
        &gumbel_opts(64, 8),
        5,
    );
    assert_eq!(single, report);
}

/// What a session's forest holds that a report does not: per sub-arena its
/// length and budget, and the root's own statistics (bit for bit).
fn forest_shape(session: &GumbelSession) -> (Vec<(usize, usize)>, u32, u32, Option<Proof>) {
    let forest = &session.forest;
    (
        forest
            .subs
            .iter()
            .map(|sub| (sub.nodes.bytes(), sub.budget))
            .collect(),
        forest.root.visits,
        forest.root.value_sum.to_bits(),
        forest.root.proof,
    )
}

#[test]
fn a_binding_node_cap_gives_the_same_forest_at_any_number_of_threads() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = gumbel_opts(64, 8);
    const CAP: usize = 300 * NODE_BYTES;

    // Two calls of one game: a fresh search, then the next move reusing the
    // first call's tree (depth-1 reuse, after the searcher's own move).
    let run = |threads: usize| {
        let mut searcher = gumbel_searcher(threads, || HashEval).with_byte_cap_for_test(CAP);
        let (first, session) = searcher.search_gumbel_resumable(
            &pos,
            &rs,
            &[],
            Budget::nodes(5_000),
            &opts,
            3,
            None,
            &AtomicBool::new(false),
            &mut |_| {},
        );
        let session = session.expect("a non-terminal root returns a session");
        let first_shape = forest_shape(&session);
        assert!(session.forest.total_budget() <= CAP);
        assert!(forest_is_consistent(&session.forest));

        let mut next = pos;
        let _ = next.make_move(&rs, first.best_move);
        let (second, session) = searcher.search_gumbel_resumable(
            &next,
            &rs,
            &[],
            Budget::nodes(5_000),
            &opts,
            4,
            Some(session),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        let session = session.expect("a non-terminal root returns a session");
        assert!(session.forest.total_budget() <= CAP);
        assert!(forest_is_consistent(&session.forest));
        (first, first_shape, second, forest_shape(&session))
    };

    let reference = run(1);
    // The cap really binds: the first tree is as large as the cap lets it be.
    let used: usize = reference.1 .0.iter().map(|&(bytes, _)| bytes).sum();
    assert!(
        used * 10 >= CAP * 8,
        "the cap {CAP} did not bind: only {used} bytes"
    );
    for threads in [2, 4, 9] {
        assert_eq!(run(threads), reference, "{threads} threads");
    }
}

#[test]
fn small_endgames_through_gumbel_agree_at_four_threads() {
    let rs = Ruleset::kazakh();
    let opts = gumbel_opts(64, 16);
    let mut wins = 0;
    for (i, (pos, expected)) in small_endgames(&rs, 12).into_iter().enumerate() {
        let search = |threads: usize| {
            gumbel_searcher(threads, || HashEval).search_gumbel(
                &pos,
                &rs,
                &[],
                Budget::nodes(3_000),
                &opts,
                i as u64,
            )
        };
        let single = search(1);
        let threaded = search(4);
        assert_eq!(threaded, single, "{}", pos.to_tkfen(&rs));
        assert_eq!(threaded.best_value.to_bits(), single.best_value.to_bits());
        for (a, b) in threaded.policy_target.iter().zip(&single.policy_target) {
            assert_eq!(a.1.to_bits(), b.1.to_bits());
        }

        if let Proof::Win { distance } = expected {
            wins += 1;
            // The reference solver says the side to move wins in `distance`
            // plies: the move chosen must be one that wins that fast.
            let mut after = pos;
            let _ = after.make_move(&rs, threaded.best_move);
            assert_eq!(
                reference_proof(&rs, &after, 8),
                Some(Proof::Loss {
                    distance: distance - 1
                }),
                "best_move is not a fastest win in {}: {threaded:?}",
                pos.to_tkfen(&rs)
            );
        }
    }
    assert!(wins > 0, "the sample must contain a win for the mover");
}

/// A [`HashEval`] that raises `flag` once `after` evaluations have been made
/// across every evaluator sharing `count` (the main one and the helpers).
struct CancelAfter<E> {
    inner: E,
    count: Arc<AtomicUsize>,
    after: usize,
    flag: Arc<AtomicBool>,
}

impl<E: LeafEvaluator> LeafEvaluator for CancelAfter<E> {
    fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval {
        if self.count.fetch_add(1, Ordering::Relaxed) + 1 >= self.after {
            self.flag.store(true, Ordering::Relaxed);
        }
        self.inner.evaluate(rs, pos, legal)
    }
}

/// A four-thread searcher whose evaluators cancel after `after` evaluations,
/// with a node cap of `cap` so a lot of simulations stay small in memory.
fn cancelling_searcher<E: LeafEvaluator + Send>(
    after: usize,
    flag: &Arc<AtomicBool>,
    cap: usize,
    make: impl Fn() -> E,
) -> MctsSearcher<CancelAfter<E>> {
    let count = Arc::new(AtomicUsize::new(0));
    gumbel_searcher(4, || CancelAfter {
        inner: make(),
        count: Arc::clone(&count),
        after,
        flag: Arc::clone(flag),
    })
    .with_byte_cap_for_test(cap)
}

/// Runs a four-thread search on a one-hour time budget (so its anytime
/// rounds double, 64, 128, ..., until something stops them) that cancels
/// itself after `after` evaluations, and checks what a cancel must leave
/// behind: a report that is the last *completed* round's (never the cut
/// one's), unless the tree proved a win, in which case the fastest proven
/// win; a valid policy; consistent sub-arenas within the cap; and a root
/// that summarises its children. Returns the report and the forest for
/// further checks.
///
/// The cancel is what stops it; as a safety net against a tree that never
/// evaluates `after` leaves (a fully proven endgame), the progress callback
/// also cancels once the rounds pass 100,000 simulations.
fn cancelled_four_thread_search<E: LeafEvaluator + Send>(
    pos: &Position,
    after: usize,
    make: impl Fn() -> E,
) -> (GumbelReport, GumbelSession) {
    // Room for far more expansions than the largest `after`, so the cap
    // never starves the evaluator of leaves to count.
    const CAP: usize = 200_000 * NODE_BYTES;
    let rs = Ruleset::kazakh();
    let flag = Arc::new(AtomicBool::new(false));
    let mut searcher = cancelling_searcher(after, &flag, CAP, make);
    let mut rounds: Vec<GumbelProgress> = Vec::new();
    let (report, session) = searcher.search_gumbel_resumable(
        pos,
        &rs,
        &[],
        Budget::time(Duration::from_secs(3600)),
        &gumbel_opts(64, 8),
        9,
        None,
        &flag,
        &mut |progress| {
            rounds.push(progress.clone());
            if progress.nodes > 100_000 {
                flag.store(true, Ordering::Relaxed);
            }
        },
    );
    let session = session.expect("a non-terminal root returns a session");
    let forest = &session.forest;
    assert_eq!(searcher.threads(), 4);

    let last = rounds
        .last()
        .unwrap_or_else(|| panic!("after {after}: no round completed"));
    assert!(
        report.nodes >= last.nodes,
        "after {after}: {} < {}",
        report.nodes,
        last.nodes
    );
    match forest.fastest_proven_win() {
        Some(win) => {
            assert_eq!(report.best_move, forest.child_move(win), "after {after}");
            assert_eq!(report.best_value, 1.0, "after {after}");
        }
        None => assert_eq!(report.best_move, last.best_move, "after {after}"),
    }
    assert!(
        pos.legal_move_list(&rs).contains(report.best_move),
        "after {after}: {report:?}"
    );
    assert!(report.policy_target.iter().all(|&(_, p)| p.is_finite()));
    let sum: f32 = report.policy_target.iter().map(|&(_, p)| p).sum();
    assert!(
        (sum - 1.0).abs() < 1e-5,
        "after {after}: policy sums to {sum}"
    );

    assert!(forest_is_consistent(forest), "after {after}");
    assert!(forest.total_budget() <= CAP, "after {after}");
    assert!(forest.used_bytes() <= forest.total_budget());
    assert_eq!(
        forest.root.proof,
        combine_proofs(forest.subs.iter().map(|s| s.nodes[0].proof)),
        "after {after}: no sub-arena came back stale"
    );
    assert_eq!(
        u64::from(forest.root.visits),
        session.nodes(),
        "after {after}: every simulation of a cut round still backs up to the root"
    );
    (report, session)
}

#[test]
fn a_cancel_in_the_middle_of_a_threaded_phase_returns_a_sound_report() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    for after in [300, 2_000, 9_000] {
        let (report, _) = cancelled_four_thread_search(&pos, after, || HashEval);
        // The cancel, not the safety net, ended it.
        assert!(report.nodes < 100_000, "after {after}: {report:?}");
    }
}

#[test]
fn a_cancelled_threaded_search_keeps_the_proofs_it_found() {
    // Three plies down a forced line: only the exact result can pick the
    // winning move over the evaluator's pessimism (`golden_tests`' fixture).
    let rs = Ruleset::kazakh();
    let fw_pits = [1, 0, 0, 1, 1, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    let fw_pos = Position::from_parts(&rs, &fw_pits, [80, 75], [0, 0], Color::White, 2);
    let mut proven_somewhere = false;
    for after in [300, 2_000, 9_000] {
        let (_, session) =
            cancelled_four_thread_search(&fw_pos, after, || FixedVerdict { white_value: -0.99 });
        proven_somewhere |= session.forest.fastest_proven_win().is_some();
    }
    assert!(
        proven_somewhere,
        "the fixture never proved a win, even after 9,000 evaluations"
    );
}

#[test]
fn workers_keep_the_repetition_context() {
    // A history holding every position two plies on from the start: any
    // simulation that gets back to the mover's side two plies deeper meets
    // one of them and sees a repetition. A worker that searched without the
    // history (or with `repetition_draw` off) would grow a different tree.
    let rs = Ruleset::kazakh();
    assert!(rs.repetition_draw);
    let pos = Position::initial(&rs);
    let mut history = Vec::new();
    for &first in pos.legal_move_list(&rs).iter() {
        let mut one = pos;
        let _ = one.make_move(&rs, first);
        if one.is_terminal(&rs).is_some() {
            continue;
        }
        for &second in one.legal_move_list(&rs).iter() {
            let mut two = one;
            let _ = two.make_move(&rs, second);
            history.push(two.zobrist());
        }
    }

    let run = |threads: usize, history: &[u64]| {
        let mut searcher = gumbel_searcher(threads, || HashEval);
        let (report, session) = searcher.search_gumbel_resumable(
            &pos,
            &rs,
            history,
            Budget::nodes(2_000),
            &gumbel_opts(64, 8),
            5,
            None,
            &AtomicBool::new(false),
            &mut |_| {},
        );
        let session = session.expect("a non-terminal root returns a session");
        (report, forest_shape(&session))
    };

    let with_history = run(1, &history);
    assert_ne!(
        with_history,
        run(1, &[]),
        "the history changes nothing, so this test could not tell a worker that ignores it"
    );
    for threads in [2, 4, 9] {
        assert_eq!(run(threads, &history), with_history, "{threads} threads");
    }
}

/// A [`HashEval`] that panics on its `nth` evaluation.
struct PanicOn {
    inner: HashEval,
    nth: usize,
    calls: usize,
}

impl LeafEvaluator for PanicOn {
    fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval {
        self.calls += 1;
        assert!(self.calls != self.nth, "the test evaluator panics here");
        self.inner.evaluate(rs, pos, legal)
    }
}

#[test]
fn a_panicking_evaluator_does_not_deadlock_the_search() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let search = |main_panics: bool| {
        let make = |panics: bool| PanicOn {
            inner: HashEval,
            nth: if panics { 20 } else { usize::MAX },
            calls: 0,
        };
        let mut searcher = MctsSearcher::for_gumbel(make(main_panics))
            .with_helpers(vec![make(!main_panics), make(false), make(false)])
            .with_min_parallel_phase_sims_for_test(0);
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            searcher.search_gumbel(&pos, &rs, &[], Budget::nodes(2_000), &gumbel_opts(64, 8), 5)
        }))
    };
    // A helper's panic (case a) and the main thread's own (case b) both end
    // the search with a panic instead of waiting forever for a result.
    assert!(search(false).is_err(), "a helper panicked");
    assert!(search(true).is_err(), "the main evaluator panicked");
}

#[test]
fn plain_search_ignores_helpers() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = || MctsOptions {
        selection: Selection::Puct {
            c_puct: 1.5,
            c_base: None,
        },
    };
    let alone = MctsSearcher::new(HashEval, opts()).search(&pos, &rs, &[], Budget::nodes(800));
    let helped = MctsSearcher::new(HashEval, opts())
        .with_helpers(vec![HashEval, HashEval, HashEval])
        .search(&pos, &rs, &[], Budget::nodes(800));
    assert_eq!(helped, alone);
}
