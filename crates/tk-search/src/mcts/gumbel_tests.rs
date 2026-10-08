use super::*;
use tk_core::{Budget, MoveList, Position, Ruleset};

// ---- `search_gumbel_watched`'s `cancel` (Fase 7 Bloque 1+2) ------

#[test]
fn search_gumbel_watched_with_a_flag_never_set_matches_search_gumbel() {
    // The conservatism property `search_gumbel_watched`'s own doc
    // comment claims for `cancel`: a flag that is never observed set
    // must produce byte-for-byte the same report as `search_gumbel`
    // itself -- exactly what `search_gumbel` delegates to internally,
    // so this is also a regression test for that wrapper.
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = gumbel_opts(64, 4);

    let mut plain = MctsSearcher::for_gumbel(UniformRollout::new(3));
    let report_plain = plain.search_gumbel(&pos, &rs, &[], Budget::nodes(64), &opts, 5);

    let mut watched = MctsSearcher::for_gumbel(UniformRollout::new(3));
    let never_cancel = AtomicBool::new(false);
    let report_watched = watched.search_gumbel_watched(
        &pos,
        &rs,
        &[],
        Budget::nodes(64),
        &opts,
        5,
        &never_cancel,
        &mut |_| {},
    );

    assert_eq!(report_plain, report_watched);
}

#[test]
fn search_gumbel_watched_cancelled_before_it_starts_still_returns_a_legal_move() {
    // Not a heuristic (this is the whole point, see
    // `search_gumbel_watched`'s own doc comment): a `cancel` observed
    // immediately does not skip the search outright, it just cuts the
    // first round short exactly the way a `Budget::time` deadline
    // already does -- there is always a real, legal move to report
    // (the best-effort candidate of whatever the aborted round managed
    // to rank), never a missing one.
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let legal = pos.legal_move_list(&rs);
    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(3));
    let opts = gumbel_opts(64, 4);
    let already_cancelled = AtomicBool::new(true);
    let report = searcher.search_gumbel_watched(
        &pos,
        &rs,
        &[],
        Budget::nodes(64),
        &opts,
        5,
        &already_cancelled,
        &mut |_| {},
    );
    assert!(legal.contains(report.best_move));
}

// ---- `GumbelSession` / `continue_gumbel_session` (Fase 7 Bloque 3) --

#[test]
fn search_gumbel_resumable_matches_search_gumbel_watched_when_the_session_is_discarded() {
    // The refactor Fase 7 Bloque 3 did -- `search_gumbel_watched` is now
    // `search_gumbel_resumable(...).0` -- must not change what a fresh,
    // never-resumed call reports. `search_gumbel_watched`'s own
    // existing test suite already covers this indirectly (every one of
    // those tests still passes unchanged); this is the direct version.
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = gumbel_opts(64, 4);

    let mut watched = MctsSearcher::for_gumbel(UniformRollout::new(3));
    let report_watched = watched.search_gumbel_watched(
        &pos,
        &rs,
        &[],
        Budget::nodes(64),
        &opts,
        5,
        &AtomicBool::new(false),
        &mut |_| {},
    );

    let mut resumable = MctsSearcher::for_gumbel(UniformRollout::new(3));
    let (report_resumable, session) = resumable.search_gumbel_resumable(
        &pos,
        &rs,
        &[],
        Budget::nodes(64),
        &opts,
        5,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );

    assert_eq!(report_watched, report_resumable);
    let session = session.expect("a non-terminal root always returns a session");
    assert_eq!(session.position(), &pos);
    assert_eq!(session.nodes(), report_resumable.nodes);
}

// A terminal-root test analogous to the one above (asserting `None`
// from `search_gumbel_resumable`) is deliberately absent: calling any
// `search_gumbel*` method on a terminal position violates its own
// contract (`debug_assert!` at the top of `search_gumbel_resumable`),
// exactly like `search_gumbel_watched`'s own contract already did
// before this addendum -- a debug test build panics on that
// `debug_assert!` before ever reaching the release-mode degradation
// path this would have exercised. That degradation path (returning
// `(GumbelReport, None)` instead of indexing into an empty candidate
// set) is defensive, release-build-only behaviour for a caller bug,
// not something a well-behaved caller -- or this test suite -- is
// meant to trigger on purpose.

#[test]
fn continue_gumbel_session_spends_real_additional_work_on_the_same_tree() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = gumbel_opts(64, 4);
    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(7));

    let (first_report, session) = searcher.search_gumbel_resumable(
        &pos,
        &rs,
        &[],
        Budget::nodes(64),
        &opts,
        5,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let session = session.expect("a non-terminal root always returns a session");
    assert_eq!(session.nodes(), 64);

    let mut progress_calls = 0u32;
    let (second_report, session) = searcher.continue_gumbel_session(
        session,
        Budget::nodes(256),
        &AtomicBool::new(false),
        &mut |_| progress_calls += 1,
    );

    assert!(
        progress_calls > 0,
        "continuing must report progress the same way a fresh call does"
    );
    assert!(
        session.nodes() > first_report.nodes,
        "continuing must add real simulations on top of the first call's own {}, got {}",
        first_report.nodes,
        session.nodes()
    );
    assert_eq!(
        second_report.nodes,
        session.nodes(),
        "the report's own node count must match the session's running total"
    );
    assert!(pos.legal_move_list(&rs).contains(second_report.best_move));
    assert_eq!(session.position(), &pos);
}

#[test]
fn continue_gumbel_session_on_a_forced_move_is_a_cheap_no_op() {
    // `m_initial < 2` (a single legal move, or `search_gumbel`'s own `m`
    // parameter forced there): nothing to halve on the first call, and
    // nothing to continue either -- more budget cannot change a move
    // that was never in question, so this must not spend any
    // simulations at all, the same conservatism
    // `search_gumbel_watched`'s own single-legal-move tests already
    // check for a fresh call.
    let rs = Ruleset::bestemshi();
    let pos = Position::initial(&rs);
    // `m=1` forces `m_initial < 2` regardless of how many moves are
    // actually legal (`m_initial = opts.m.min(num_legal).max(1)`), which
    // is simpler and just as faithful to what this test checks as
    // finding a real position with only one legal move would be.
    let opts = gumbel_opts(64, 1);
    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(1));

    let (first_report, session) = searcher.search_gumbel_resumable(
        &pos,
        &rs,
        &[],
        Budget::nodes(64),
        &opts,
        1,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let session = session.expect("a non-terminal root always returns a session");
    assert_eq!(first_report.nodes, 0, "m=1 should not simulate anything");

    let (second_report, session) = searcher.continue_gumbel_session(
        session,
        Budget::nodes(10_000),
        &AtomicBool::new(false),
        &mut |_| {},
    );
    assert_eq!(
        second_report.nodes, 0,
        "a forced move has nothing left to search, no matter the extra budget"
    );
    assert_eq!(second_report.best_move, first_report.best_move);
    assert_eq!(session.nodes(), 0);
}

#[test]
fn continue_gumbel_session_first_round_uses_the_carried_rate_instead_of_wasting_the_whole_budget() {
    // Review finding (`docs/roadmap.md` item 1.7, second half): a
    // continuation's own first round has nothing of *this* call's own
    // to measure a rate from -- only `GumbelSession::last_rate`, carried
    // from the previous call, can size it. Without that, the first
    // round of a continuation runs unsized, at whatever `schedule_n`
    // had grown to; if the clock cannot fit that (a real risk after
    // several earlier calls have doubled `schedule_n` a long way), the
    // clock cuts it, and since the session already has a `result` from
    // an earlier call, ADR 0016 "Paso 4 (corrección)" discards it --
    // spending the *entire* new budget on a round that contributes
    // nothing.
    //
    // This is a white-box test (`mod tests` is a child of the module
    // that defines `GumbelSession`, so its private fields are visible
    // here): it forces exactly the two conditions above -- `schedule_n`
    // grown far past what a tiny continuation budget could ever run
    // unsized, and `last_rate` present or absent -- instead of racing
    // real wall-clock timing to reproduce them, which real timing
    // cannot do reliably for a rate this fast (real hardware would need
    // a fresh call's own schedule to have already doubled dozens of
    // times, minutes of continued search, to reach a `schedule_n` this
    // large).
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = gumbel_opts(64, 9);

    let build_session = || {
        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(3));
        let (report, session) = searcher.search_gumbel_resumable(
            &pos,
            &rs,
            &[],
            Budget::nodes(5_000),
            &opts,
            1,
            None,
            &AtomicBool::new(false),
            &mut |_| {},
        );
        let session =
            session.expect("a non-terminal root with several candidates returns a session");
        (searcher, report, session)
    };
    let visited_of =
        |report: &GumbelReport| -> u64 { report.visits.iter().map(|&(_, v)| u64::from(v)).sum() };

    // `Budget::nodes` still runs real simulations over real (tiny) wall
    // time, so `run_anytime_rounds` already leaves a real `last_rate`
    // behind for it -- confirms the mechanism fires at all before case
    // B below overrides the value with a controlled one of its own
    // (real wall-clock timing is noisy enough under a parallel test
    // run's own CPU contention that racing the real, just-measured rate
    // against a fresh continuation call was flaky; a synthetic rate
    // deliberately far below anything this evaluator could plausibly
    // fall to keeps the case deterministic instead).
    let (_, setup_report, setup_session) = build_session();
    assert!(
        setup_session.last_rate.is_some(),
        "a nodes-budget call should still leave a measured rate behind for the next call"
    );
    let visited_before = visited_of(&setup_report);

    const HUGE_SCHEDULE: u32 = 100_000_000;
    // Deliberately pessimistic: real `UniformRollout` throughput on
    // this position stays several orders of magnitude above this even
    // under heavy contention (measured elsewhere in this module in the
    // hundred-thousands to millions of simulations/sec), so sizing
    // against it asks for far fewer simulations than the clock below
    // could actually deliver -- the round is guaranteed to complete,
    // not merely likely to.
    const CONSERVATIVE_RATE: f64 = 5_000.0;
    // Generous relative to `CONSERVATIVE_RATE`: sizing targets roughly
    // `CONSERVATIVE_RATE * CONTINUATION_BUDGET * 0.8 = 200` simulations
    // in case B, comfortably above the `num_fases * m_initial` floor
    // (`opts.m = 9` here) with room to spare.
    const CONTINUATION_BUDGET: Duration = Duration::from_millis(50);

    // Case A: no carried rate (the gap this item closes) -- the
    // continuation's first round runs `HUGE_SCHEDULE` unsized, the
    // clock cuts it long before it could finish, and it gets discarded
    // wholesale: no new work reaches the report.
    {
        let (mut searcher, _, mut session) = build_session();
        session.schedule_n = HUGE_SCHEDULE;
        session.last_rate = None;
        let (report, _) = searcher.continue_gumbel_session(
            session,
            Budget::time(CONTINUATION_BUDGET),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert_eq!(
            visited_of(&report),
            visited_before,
            "with no carried rate, an unsized first round should get cut and discarded, \
                 contributing nothing on top of the setup call"
        );
    }

    // Case B: same `HUGE_SCHEDULE`, but with a (conservatively low)
    // carried rate in place -- the fix. The first round now sizes
    // itself against `CONTINUATION_BUDGET` instead of running
    // `HUGE_SCHEDULE` unsized, completes well within the clock, and its
    // work reaches the report.
    {
        let (mut searcher, _, mut session) = build_session();
        session.schedule_n = HUGE_SCHEDULE;
        session.last_rate = Some(CONSERVATIVE_RATE);
        let (report, _) = searcher.continue_gumbel_session(
            session,
            Budget::time(CONTINUATION_BUDGET),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert!(
            visited_of(&report) > visited_before,
            "with a carried rate, the continuation's sized first round should complete \
                 and add real visits on top of the setup call's {visited_before}, got {}",
            visited_of(&report)
        );
    }
}

#[test]
fn search_gumbel_time_budget_spends_across_multiple_root_candidates_via_anytime_rounds() {
    // Regression test for the critical review finding (ADR 0016
    // addendum "Paso 1 para Gumbel"): with only a time budget, the
    // search must actually spend the available time across successive
    // anytime rounds, not blow the whole budget on the very first
    // Gumbel candidate of a single, never-repeated round. This test
    // fails against the pre-addendum implementation, which visited
    // exactly one root child and reported `nodes` close to
    // `opts.root_simulations`.
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(1));
    let opts = gumbel_opts(8, 8);
    let report = searcher.search_gumbel(
        &pos,
        &rs,
        &[],
        Budget::time(std::time::Duration::from_millis(40)),
        &opts,
        1,
    );
    let visited = report.visits.iter().filter(|&&(_, v)| v > 0).count();
    assert!(
        visited > 1,
        "more than one root move should have been visited across rounds, got {visited}: {:?}",
        report.visits
    );
    assert!(
        report.nodes > u64::from(opts.root_simulations) * 4,
        "nodes ({}) should far exceed a single round's root_simulations ({}) once the \
             clock is actually used across rounds",
        report.nodes,
        opts.root_simulations
    );
}

#[test]
fn continue_gumbel_session_discards_a_clock_cut_first_round_from_policy_target_and_visits() {
    // Regression test for ADR 0016 addendum "Paso 4 (corrección)": when
    // the clock cuts a round short, `best_move`, `policy_target` and
    // `visits` must all come from the *previous*, completed round, not
    // from the live tree state at the moment of the cut (which already
    // includes the aborted round's own, partial simulations, since
    // rounds share one tree and mutate it directly).
    //
    // This is *not* tested by asserting `argmax(policy_target) ==
    // best_move`: that equality is not a general property of Gumbel top-
    // *k* + sequential halving even for a single, uncut round (verified
    // directly: of 20 seeds run with `Budget::nodes` -- no clock, no
    // rounds, nothing to discard -- only 10 had a matching argmax). The
    // two are computed by genuinely different formulas (ADR 0016
    // addendum "Paso 4"'s "Dos aclaraciones": the halving schedule's own
    // internal ranking uses a *phase-local* `max_n` over the live
    // candidate set, while `policy_target`'s `sigma` uses the *global*
    // `max_n` over every root move), so they are allowed to disagree
    // regardless of any clock.
    //
    // 2026-09-20 (`docs/roadmap.md` item 1.7, second half): this used to
    // sweep 40 seeds of `search_gumbel` with `Budget::time(40ms)`,
    // relying on the pre-item-1.7 schedule's blind doubling to land mid-
    // round reliably enough that at least one of the 40 would show a
    // real discard. Once round-sizing started fitting rounds to the
    // clock instead of doubling past it, that scenario went from
    // "reliably triggers a cut" to "occasionally does, under real
    // system jitter" -- the discard path stayed exactly as important
    // (arguably more so: a rarely-exercised path is exactly the one
    // that rots unnoticed), but the *scenario* reaching it stopped
    // being deterministic, so the test itself became flaky. This is
    // now a white-box test instead (`mod tests` is a child of the
    // module defining `GumbelSession`, so its private fields are
    // visible here), forcing the cut directly rather than racing wall-
    // clock timing to reproduce it: `session.last_rate` is set
    // deliberately *optimistic* (mirroring
    // `continue_gumbel_session_first_round_uses_the_carried_rate_instead_of_wasting_the_whole_budget`'s
    // own technique, with the opposite bias) so that sizing predicts a
    // huge `schedule_n` round fits and runs it unsized, and the real
    // clock then cuts it for real. This is exactly the "rate
    // overestimated" branch of the benign-failure-mode the sizing
    // comment promises ("if the rate is overestimated, the round
    // doesn't fit, it gets cut and discarded -- exactly what happened
    // before this item, never worse") -- this test is what checks that
    // promise, not just states it.
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = gumbel_opts(8, 8);
    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(1));

    let (first_report, session) = searcher.search_gumbel_resumable(
        &pos,
        &rs,
        &[],
        Budget::nodes(2_000),
        &opts,
        1,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let mut session =
        session.expect("a non-terminal root with several candidates returns a session");
    assert_eq!(
        first_report.nodes,
        first_report
            .visits
            .iter()
            .map(|&(_, v)| u64::from(v))
            .sum::<u64>(),
        "setup call has no clock at all (Budget::nodes), so nothing here should already \
             be discarded"
    );

    // Deliberately huge and deliberately optimistic: `fits`, computed
    // from `OPTIMISTIC_RATE`, comes out far above `HUGE_SCHEDULE`, so
    // sizing predicts the round fits and runs it unsized -- the
    // "overestimated" branch above. No real evaluator gets anywhere
    // near `OPTIMISTIC_RATE` (`UniformRollout` on `kazakh` runs in the
    // hundred-thousands to low millions of simulations/sec, measured
    // elsewhere in this module), so `HUGE_SCHEDULE` simulations cannot
    // possibly complete inside `CONTINUATION_BUDGET`: the clock cuts
    // the round for real, every time, regardless of machine speed.
    const HUGE_SCHEDULE: u32 = 100_000_000;
    const OPTIMISTIC_RATE: f64 = 1e15;
    const CONTINUATION_BUDGET: Duration = Duration::from_millis(2);
    session.schedule_n = HUGE_SCHEDULE;
    session.last_rate = Some(OPTIMISTIC_RATE);

    let (report, session) = searcher.continue_gumbel_session(
        session,
        Budget::time(CONTINUATION_BUDGET),
        &AtomicBool::new(false),
        &mut |_| {},
    );

    // The property this test exists for: the cut round must not leak
    // into what gets reported.
    assert_eq!(report.best_move, first_report.best_move);
    assert_eq!(report.policy_target, first_report.policy_target);
    assert_eq!(
        report.visits, first_report.visits,
        "the clock-cut round's simulations must not appear in report.visits"
    );

    // The other half, just as important: `report.nodes` (which counts
    // every simulation, discarded ones included --
    // `GumbelReport::nodes`'s own contract) must show real, nonzero
    // work happened before the cut, or this construction would not
    // actually be exercising the discard path at all -- it would just
    // be a no-op continuation.
    assert!(
        report.nodes > first_report.nodes,
        "the clock-cut round should have run some real simulations before being cut (got \
             report.nodes = {}, setup call's own = {}) -- otherwise this construction isn't \
             actually forcing a cut mid-round",
        report.nodes,
        first_report.nodes
    );
    assert_eq!(session.nodes(), report.nodes);
}

// ---- Round-sizing to the clock left (docs/roadmap.md item 1.7,
// second half) -------------------------------------------------------

#[test]
fn search_gumbel_node_budget_schedule_is_untouched_by_round_sizing() {
    // `run_anytime_rounds`'s round-sizing (item 1.7, second half) only
    // ever reads `budget.time`; with `Budget::nodes`, `single_round`
    // (`budget.nodes.is_some() || budget.time.is_none()`) is true and
    // the loop breaks right after its one and only round, before the
    // sizing code this change added is ever reached. Pin that down
    // directly: exactly one `on_progress` callback, regardless of how
    // large the node budget is (large enough here to span every
    // halving phase several times over, so a schedule -- if one
    // existed -- would have had room to run more than one round).
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = gumbel_opts(8, 9);
    for node_budget in [8u64, 64, 10_000] {
        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(1));
        let mut rounds = 0u32;
        let report = searcher.search_gumbel_watched(
            &pos,
            &rs,
            &[],
            Budget::nodes(node_budget),
            &opts,
            7,
            &AtomicBool::new(false),
            &mut |_| rounds += 1,
        );
        assert_eq!(
            rounds, 1,
            "a node budget of {node_budget} should run exactly one round (single_round), \
                 got {rounds}"
        );
        assert!(pos.legal_move_list(&rs).contains(report.best_move));
    }
}

#[test]
fn search_gumbel_time_budget_does_not_overrun_the_grace_margin() {
    // Same property `search_time_budget_does_not_overrun_the_grace_margin_with_a_large_tree`
    // already pins for `search`, here for `search_gumbel`'s own anytime
    // rounds: round-sizing must never make the search take meaningfully
    // longer than before. `run_anytime_rounds`'s own sizing at the top
    // of its loop only ever produces `this_round_n <= schedule_n` at
    // that point (`scheduled` unsized when there is slack, `fits` --
    // which is only chosen once it is below `scheduled` -- when there
    // is not, or the loop stops before starting a round at all), never
    // a round bigger than plain doubling would already have asked for,
    // so this budget/margin pair -- picked before this change, for
    // `search` -- should hold for `search_gumbel` unchanged too.
    const MOVETIME: Duration = Duration::from_millis(300);
    const MARGIN: Duration = Duration::from_millis(200);
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = gumbel_opts(32, 9);
    for seed in 0..5u64 {
        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(seed + 1));
        let start = Instant::now();
        let report = searcher.search_gumbel(&pos, &rs, &[], Budget::time(MOVETIME), &opts, seed);
        let elapsed = start.elapsed();
        assert!(pos.legal_move_list(&rs).contains(report.best_move));
        assert!(
            elapsed <= MOVETIME + MARGIN,
            "seed {seed}: search_gumbel took {elapsed:?}, more than the {MOVETIME:?} \
                 budget plus a {MARGIN:?} margin (tree size: {} nodes)",
            report.nodes
        );
    }
}

#[test]
fn search_gumbel_time_budget_uses_most_of_the_clock() {
    // Review finding: neither the waste test below nor the grace-margin
    // one above rules out a degenerate implementation that just stops
    // the moment `fits < scheduled` once, instead of actually sizing
    // and running a (queue of) smaller round(s). That degenerate
    // version would report 0% waste (nothing ever gets discarded, since
    // nothing past the first shrink ever runs) and would trivially
    // respect the time margin (it returns early) -- both tests above
    // would pass it. Pin the property those two miss directly: the
    // search has to spend most of what it was given, not give up on
    // it. With the geometric schedule this item relies on, real
    // utilisation is above 99% (each round costs roughly as much as
    // every round before it combined, so even a search that stops one
    // round short of the deadline has already spent almost all of it);
    // 80% leaves generous room for scheduling overhead and measurement
    // noise while still failing the "shrink once and stop" degenerate
    // case, which spends only a small, arbitrary fraction of the clock.
    const MOVETIME: Duration = Duration::from_millis(200);
    const MIN_UTILISATION: f64 = 0.8;
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = gumbel_opts(32, 9);
    for seed in 0..5u64 {
        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(seed + 1));
        let start = Instant::now();
        let report = searcher.search_gumbel(&pos, &rs, &[], Budget::time(MOVETIME), &opts, seed);
        let elapsed = start.elapsed();
        assert!(pos.legal_move_list(&rs).contains(report.best_move));
        assert!(
            elapsed.as_secs_f64() >= MOVETIME.as_secs_f64() * MIN_UTILISATION,
            "seed {seed}: search_gumbel used only {elapsed:?} of the {MOVETIME:?} budget \
                 ({} nodes) -- round-sizing must shrink/queue rounds to fit the clock, not \
                 give up on spending it",
            report.nodes
        );
    }
}

#[test]
#[ignore = "wall-clock measurement: flaky on loaded or shared machines (CI); run with --ignored on an idle machine"]
fn search_gumbel_wastes_much_less_at_a_budget_that_used_to_land_mid_round() {
    // docs/roadmap.md item 1.7, second half; measured 2026-09-20
    // (`benches/RESULTS.md`): blind doubling discards up to 49.7% of
    // the budget when the clock lands shortly before the round it
    // cannot finish, in a sawtooth with one-octave period. This
    // reproduces that "unlucky" landing spot from this engine's own
    // timing -- the whole reason 1.7 measures a rate instead of
    // assuming one -- rather than hard-coding a simulation rate that
    // would be wrong on a different machine.
    //
    // Phase 1 calibrates: any run with a time budget eventually reaches
    // a tail where round-sizing shrinks or queues rounds (that tail is
    // the whole point of this item), so *some* suffix of these
    // timestamps already reflects sizing, not plain doubling -- picking
    // a boundary by counting back a fixed number of rounds from the end
    // risks landing inside that already-sized tail instead of on a
    // genuinely doubled round. Pick by structural signature instead:
    // the schedule's defining property is that each round costs
    // roughly as much as every round before it combined
    // (`docs/roadmap.md` item 1.7's own argument for why the old,
    // unsized schedule wastes up to ~50%), so the boundary used below
    // is the *last* consecutive pair of timestamps whose interval is at
    // least the sum of every interval before it -- i.e. the last round
    // this calibration run can show that plain doubling, not sizing,
    // produced.
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = gumbel_opts(8, 9);
    let seed = 12_345u64;

    const CALIBRATION_BUDGET: Duration = Duration::from_millis(400);
    let mut round_times = Vec::new();
    let calib_start = Instant::now();
    let mut calibrator = MctsSearcher::for_gumbel(UniformRollout::new(seed + 1));
    let _ = calibrator.search_gumbel_watched(
        &pos,
        &rs,
        &[],
        Budget::time(CALIBRATION_BUDGET),
        &opts,
        seed,
        &AtomicBool::new(false),
        &mut |_progress| round_times.push(calib_start.elapsed()),
    );
    assert!(
        round_times.len() >= 5,
        "need several completed rounds to pick a mid-schedule budget, got only {}",
        round_times.len()
    );

    // `round_times[i]` is cumulative elapsed time after round `i + 1`;
    // `round_times[i] - round_times[i - 1]` (with `round_times[-1] ==
    // 0`) is that round's own interval, i.e. its own cost. A round
    // whose own cost is at least the sum of every earlier round's cost
    // (`round_times[i] >= 2 * round_times[i - 1]`) is a doubled one.
    let doubled_boundary =
        (1..round_times.len()).rfind(|&i| round_times[i] >= round_times[i - 1].saturating_mul(2));
    let r = doubled_boundary.unwrap_or_else(|| {
        panic!(
            "no round in the calibration run cost at least as much as every round before \
                 it combined (the geometric schedule's own defining property) -- \
                 round_times = {round_times:?}"
        )
    });
    let t_r = round_times[r - 1];
    let t_next = round_times[r];
    // Median of a few repetitions per point, not a single sample: a
    // sized round's own rate estimate comes from *this call's* earlier
    // rounds (`run_anytime_rounds`'s own sizing comment), so a transient
    // CPU stall between measuring that rate and spending it -- real
    // under a parallel test run's own contention, not hypothetical --
    // can occasionally overestimate and get a round cut anyway (the
    // explicitly accepted "benign failure mode" documented at the
    // sizing site: this never behaves *worse* than the old schedule,
    // just not better that one time). `crates/tk-arena/examples/gumbel_round_waste.rs`
    // takes a median over repetitions for the exact same reason;
    // mirrored here at a smaller scale instead of tolerating a wider
    // single-sample threshold, which would hide a real regression
    // instead of just noise.
    const REPS: usize = 5;
    for frac in [0.5, 0.7, 0.85, 0.95] {
        let target = t_r + (t_next - t_r).mul_f64(frac);
        let mut waste_samples = [0.0f64; REPS];
        for sample in &mut waste_samples {
            let mut kept = 0u64;
            let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(seed + 1));
            let report = searcher.search_gumbel_watched(
                &pos,
                &rs,
                &[],
                Budget::time(target),
                &opts,
                seed,
                &AtomicBool::new(false),
                &mut |progress| kept = progress.nodes,
            );
            let discarded = report.nodes.saturating_sub(kept);
            *sample = if report.nodes == 0 {
                0.0
            } else {
                100.0 * discarded as f64 / report.nodes as f64
            };
        }
        waste_samples.sort_by(|a, b| a.partial_cmp(b).expect("waste_pct is never NaN"));
        let median_waste = waste_samples[REPS / 2];
        assert!(
            median_waste < 25.0,
            "{:.0}% into a round boundary (budget {target:?}, t_r={t_r:?}, \
                 t_next={t_next:?}): median waste over {REPS} reps should be far below the \
                 ~50% the old blind-doubling schedule could leave there, got {median_waste:.1}% \
                 (samples: {waste_samples:?})",
            frac * 100.0,
        );
    }
}

// ---- `EarlyStopHeuristic` (Fase 7 Bloque 4) -----------------------

/// A `LeafEvaluator` test double returning the same value (already in
/// `[-1, 1]`) and uniform priors for every position, regardless of who
/// is to move or how deep the simulation is. Unlike [`UniformRollout`],
/// this makes `completedQ` saturate immediately and identically on
/// every round, which is exactly what a test of the early-stop
/// heuristic itself needs: something to trigger on deterministically,
/// without depending on the heuristic's own target scenario (a real,
/// decided middlegame position) to reproduce reliably under a rollout.
struct ConstEval {
    value: f32,
}

impl LeafEvaluator for ConstEval {
    fn evaluate(&mut self, _rs: &Ruleset, _pos: &Position, legal: &MoveList) -> LeafEval {
        let uniform = 1.0 / legal.len().max(1) as f32;
        LeafEval {
            priors: legal.iter().map(|&mv| (mv, uniform)).collect(),
            value: self.value,
        }
    }
}

#[test]
fn early_stop_is_off_by_default_and_none_matches_the_pre_bloque_4_behaviour() {
    // `GumbelOptions::early_stop: None` (`gumbel_opts`'s own default)
    // must behave exactly like `search_gumbel` did before this option
    // existed: spend the whole time budget across anytime rounds. This
    // is the same scenario/assertions as
    // `search_gumbel_time_budget_spends_across_multiple_root_candidates_via_anytime_rounds`,
    // restated here so a future change to the early-stop code path
    // cannot silently affect the `None` case without a local test
    // failing right next to it.
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let mut searcher = MctsSearcher::for_gumbel(ConstEval { value: 0.3 });
    let opts = gumbel_opts(8, 8);
    assert!(opts.early_stop.is_none());
    let report = searcher.search_gumbel(
        &pos,
        &rs,
        &[],
        Budget::time(std::time::Duration::from_millis(40)),
        &opts,
        1,
    );
    assert!(
        report.nodes > u64::from(opts.root_simulations) * 4,
        "nodes ({}) should far exceed a single round's root_simulations ({}) when \
             early_stop is None, same as before this option existed",
        report.nodes,
        opts.root_simulations
    );
}

#[test]
fn early_stop_spends_far_fewer_nodes_than_an_equivalent_search_without_it() {
    // The whole point of the heuristic: on a position the search
    // considers thoroughly decided from the very first round (constant
    // `value = 1.0`, so `completedQ` saturates to `1.0` immediately and
    // never changes), stop asking for more rounds instead of spending
    // the rest of a generous time budget on it.
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let budget = Budget::time(std::time::Duration::from_millis(60));

    let mut without_stop = MctsSearcher::for_gumbel(ConstEval { value: 1.0 });
    let opts_without = gumbel_opts(4, 8);
    let report_without = without_stop.search_gumbel(&pos, &rs, &[], budget, &opts_without, 1);

    let mut with_stop = MctsSearcher::for_gumbel(ConstEval { value: 1.0 });
    let opts_with = GumbelOptions {
        early_stop: Some(EarlyStopHeuristic {
            stable_rounds: 2,
            saturation: 0.5,
        }),
        ..gumbel_opts(4, 8)
    };
    let report_with = with_stop.search_gumbel(&pos, &rs, &[], budget, &opts_with, 1);

    assert!(
        report_with.nodes < report_without.nodes,
        "early_stop should have cut the search well short of the {}ms budget: without it \
             spent {} nodes, with it spent {}",
        budget
            .time
            .expect("this test sets a time budget")
            .as_millis(),
        report_without.nodes,
        report_with.nodes
    );
    assert!(pos.legal_move_list(&rs).contains(report_with.best_move));
}

#[test]
fn early_stop_with_an_unreachable_target_never_fires() {
    // A `stable_rounds` target far beyond what a 60ms budget could ever
    // accumulate must behave exactly like `early_stop` being off: the
    // search keeps spending its whole time budget across anytime
    // rounds instead of stopping early. This checks the same "spent
    // far more than one round's worth" property
    // `early_stop_is_off_by_default_and_none_matches_the_pre_bloque_4_behaviour`
    // checks for `None`, rather than comparing node counts against a
    // second, independently-timed run: wall-clock-bound searches do
    // not reproduce an exact node count run to run, so an equality
    // assertion between two separate `Budget::time` calls is
    // inherently flaky (found by running this suite: an earlier
    // version of this test asserted exactly that and failed under
    // ordinary system jitter, not because the code was wrong).
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let mut searcher = MctsSearcher::for_gumbel(ConstEval { value: 1.0 });
    let opts = GumbelOptions {
        early_stop: Some(EarlyStopHeuristic {
            stable_rounds: 1_000_000,
            saturation: 0.5,
        }),
        ..gumbel_opts(4, 8)
    };
    let report = searcher.search_gumbel(
        &pos,
        &rs,
        &[],
        Budget::time(std::time::Duration::from_millis(60)),
        &opts,
        1,
    );
    assert!(
        report.nodes > u64::from(opts.root_simulations) * 4,
        "nodes ({}) should far exceed a single round's root_simulations ({}) when \
             early_stop's own target is unreachable in the time given",
        report.nodes,
        opts.root_simulations
    );
}

// --- Roadmap 1.2 (`docs/plans/search-speed.md` §4): batched inference ---

/// Compares every [`Node`] two mirrored forests hold, field by field,
/// `f32` fields compared by [`f32::to_bits`] so this is a bit-exact
/// check, not an approximate one: what
/// `run_batch_matches_evaluating_one_descent_at_a_time` needs to tell
/// "batched and one-at-a-time produced literally the same tree" from
/// "close enough". The forest root is compared too: what the simulations
/// back up to it (`visits`, `value_sum`) is part of what a batch computes.
fn assert_forests_match_exactly(a: &Forest, b: &Forest) {
    assert_eq!(a.root.visits, b.root.visits, "root visits differ");
    assert_eq!(
        a.root.value_sum.to_bits(),
        b.root.value_sum.to_bits(),
        "root value_sum differs"
    );
    assert_eq!(a.root.proof, b.root.proof, "root proof differs");
    assert_eq!(a.subs.len(), b.subs.len());
    for (sub_a, sub_b) in a.subs.iter().zip(&b.subs) {
        assert_eq!(sub_a.budget, sub_b.budget, "sub-arena budgets differ");
        assert_node_arenas_match_exactly(&sub_a.nodes, &sub_b.nodes);
    }
}

/// Compares every [`Node`] two mirrored arenas hold (see
/// [`assert_forests_match_exactly`]).
fn assert_node_arenas_match_exactly(a: &Arena, b: &Arena) {
    assert_eq!(a.len(), b.len(), "node arenas have different sizes");
    for (i, (na, nb)) in a.iter().zip(b.iter()).enumerate() {
        assert_eq!(na.pos, nb.pos, "node {i}: position differs");
        assert_eq!(na.parent, nb.parent, "node {i}: parent differs");
        assert_eq!(na.visits, nb.visits, "node {i}: visits differ");
        assert_eq!(
            na.value_sum.to_bits(),
            nb.value_sum.to_bits(),
            "node {i}: value_sum differs"
        );
        assert_eq!(
            na.is_expanded(),
            nb.is_expanded(),
            "node {i}: expanded differs"
        );
        assert_eq!(na.terminal, nb.terminal, "node {i}: terminal differs");
        assert_eq!(
            node_children(a, i).iter().copied().collect::<Vec<_>>(),
            node_children(b, i).iter().copied().collect::<Vec<_>>(),
            "node {i}: children differ"
        );
    }
    assert_eq!(
        a.edges.len(),
        b.edges.len(),
        "edge arrays have different sizes"
    );
    for (i, (ea, eb)) in a.edges.iter().zip(b.edges.iter()).enumerate() {
        assert_eq!(ea.mv, eb.mv, "edge {i}: move differs");
        assert_eq!(
            ea.prior.to_bits(),
            eb.prior.to_bits(),
            "edge {i}: prior differs"
        );
        assert_eq!(ea.child, eb.child, "edge {i}: child differs");
        assert_eq!(ea.terminal(), eb.terminal(), "edge {i}: terminal differs");
        assert_eq!(ea.proof(), eb.proof(), "edge {i}: proof differs");
    }
}

/// **The equivalence test roadmap 1.2 asks for** (`docs/plans/search-speed.md`
/// §4.4), at the exact granularity where it is actually provable and not
/// just empirically true: [`run_batch`] collects one
/// descent per live candidate, evaluates all of them in a single
/// [`LeafEvaluator::evaluate_batch`] call, and only *then* backpropagates
/// every one of them, in candidate order. This is exact, not
/// approximate: [`descend_with`] performs no evaluation, and
/// backpropagation only ever touches the path from a leaf up to the
/// root; since sequential halving forces each of these simulations down
/// a *different* root child and nothing below the root reads another
/// candidate's statistics (`run_batch`'s own doc comment), every
/// candidate's subtree here is disjoint, so deferring every resolution
/// until the whole batch has been evaluated cannot change what any one
/// of them sees or computes -- it only changes how many
/// [`LeafEvaluator`] calls are made. This test demonstrates it with
/// [`UniformRollout`], the one evaluator in this module whose own state
/// (a single shared, mutable RNG stream) would actually make the
/// *values* it returns depend on call order if that proof were wrong,
/// and gets **exact** (`to_bits`) equality out of it, not a
/// float-tolerant one.
///
/// **What this test deliberately does not claim:** that
/// [`MctsSearcher::search_gumbel`] as a whole is byte-identical to a
/// hypothetical un-batched version of *itself* whenever a halving step's
/// `sims_per_candidate > 1`. It provably is not, and not from a bug: the
/// old, pre-1.2 loop processed one candidate's *entire* allotment of
/// repeated simulations before moving to the next (candidate-major), so
/// candidate A's second repetition consumed whatever
/// [`UniformRollout`]'s shared RNG stream had left after candidate A's
/// first -- untouched by any other candidate. The batch axis this task
/// specifies (`docs/plans/search-speed.md` §4.3's own invariant: a batch
/// never holds two entries for the same candidate) is necessarily
/// repetition-major instead (one descent per live candidate, repeated
/// `sims_per_candidate` times), because batching *within* one
/// candidate's own repeats would need virtual loss
/// (`run_batch`'s own doc comment) -- so candidate A's
/// second repetition now runs after every *other* candidate's first,
/// consuming a different slice of the same shared stream and so
/// returning different rollout values, even though A's own subtree
/// structure and simulation count end up identical either way. This is
/// real, observed behaviour, not a hypothesis:
/// `normalise_q_false_reproduces_the_pre_fase_7_target` (below) pins
/// exact pre-Fase-7 `f32` bits for a `UniformRollout`-backed
/// `search_gumbel` call whose halving schedule includes
/// `sims_per_candidate > 1` steps, and it now fails on `best_value`
/// after this task's change -- expected, given the paragraph above, and
/// reported rather than "fixed" per this task's own instructions (a
/// hand-off report explains why in full). This test's own candidate set
/// is a single batch (one repetition, no cross-repetition interleaving
/// to speak of), which is exactly the scope the proof above covers.
#[test]
fn run_batch_matches_evaluating_one_descent_at_a_time() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let seed = 7;

    let build_root = || {
        let mut nodes = Arena::new(Node::new(pos, NO_PARENT, &rs));
        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(seed));
        searcher.expand(&mut nodes, 0, &rs);
        (Forest::from_expanded_root(nodes, &rs), searcher)
    };

    let (mut forest_batched, mut searcher_batched) = build_root();
    let (mut forest_sequential, mut searcher_sequential) = build_root();

    // A handful of live candidates, not every legal move: the same
    // "some but not all root children" shape a real halving step has.
    let candidates: Vec<usize> = (0..forest_batched.num_children().min(4)).collect();
    let c_puct = 1.5;
    let outer = forest_batched.outer();

    // One `run_batch`/sequential-equivalent round per iteration, run on
    // both mirrored trees identically. Review fix (2026-09-20): a single
    // round straight after root expansion never calls `best_child` at
    // all -- every candidate's own root child is still unexpanded on its
    // first visit, so `descend_with` stops there immediately
    // (`DescentLeaf::Eval`), and the "nothing below the root reads
    // another candidate's statistics" argument this test exists to
    // demonstrate never gets to exercise the one thing that argument is
    // actually about (reading `nodes[..]` while descending past the
    // first ply). Three warm-up rounds first (this loop runs four in
    // total) push every candidate's own subtree to depth >= 2, so the
    // final round's descents actually call `best_child`.
    let sequential_round = |searcher: &mut MctsSearcher<UniformRollout>, forest: &mut Forest| {
        let mut lanes = forest.lanes(&candidates, ARENA_BYTE_CAP);
        let ctx = TreeContext {
            history: &[],
            repetition_draw: false,
            outer: Some(outer),
            root_is_tree_root: false,
        };
        for lane in &mut lanes {
            let sub = &mut lane.sub;
            let descent = descend_with(
                &mut sub.nodes,
                &rs,
                Selection::Puct {
                    c_puct,
                    c_base: None,
                },
                Vec::new(),
                &mut lane.room,
                false,
            );
            let leaf_eval = match &descent.leaf {
                DescentLeaf::Terminal(_) | DescentLeaf::CappedMean(_) => None,
                DescentLeaf::Eval(p, l) => Some(searcher.evaluator.evaluate(&rs, p, l)),
            };
            let finished = finish_simulation(
                &mut sub.nodes,
                &rs,
                descent,
                leaf_eval,
                &mut lane.room,
                &ctx,
            );
            lane.root_visits += 1;
            lane.root_value += finished.root_value;
        }
        forest.fold_phase(lanes);
    };

    for round in 0..4 {
        let mut lanes = forest_batched.lanes(&candidates, ARENA_BYTE_CAP);
        let ctx = TreeContext {
            history: &[],
            repetition_draw: false,
            outer: Some(outer),
            root_is_tree_root: false,
        };
        run_batch(
            &mut searcher_batched.evaluator,
            &mut Vec::new(),
            &rs,
            &ctx,
            &mut lanes,
            c_puct,
            None,
        );
        forest_batched.fold_phase(lanes);
        sequential_round(&mut searcher_sequential, &mut forest_sequential);
        assert_forests_match_exactly(&forest_batched, &forest_sequential);
        // Sanity check on the warm-up itself: by the last round, at
        // least one candidate's subtree must be deep enough that
        // `best_child` was actually consulted (a sub-arena holding more
        // than its root child), otherwise this test would still only be
        // exercising depth-1 descents and the fix above would be a no-op.
        if round == 3 {
            assert!(
                forest_batched
                    .subs
                    .iter()
                    .flat_map(|sub| sub.nodes.iter())
                    .any(|n| n.parent != NO_PARENT),
                "warm-up did not reach depth >= 2; best_child was never exercised"
            );
        }
    }
}

/// Candidate-major reference implementation of one *sequential halving*
/// round, reproducing exactly the loop `run_gumbel_round` used before
/// roadmap 1.2 (batched inference, `docs/plans/search-speed.md` §4.3):
/// for each live candidate, in order, finishes its *entire*
/// `sims_per_candidate` allotment (one descend-evaluate-resolve at a
/// time, via [`descend_with`]/[`LeafEvaluator::evaluate`]/
/// [`finish_simulation`], never [`LeafEvaluator::evaluate_batch`])
/// before moving to the next candidate. Test-only: kept solely so
/// `search_gumbel_reordering_does_not_change_a_deterministic_evaluators_output`
/// (below) has something to compare the real, repetition-major
/// `run_gumbel_round` against. Shares [`halve_candidates`] with the
/// production method, so the only thing this isolates is *which order
/// simulations run in* -- not a second copy of the scoring/halving
/// arithmetic that could silently drift from it. No time/`cancel`
/// handling: this is only ever driven by a single, uncut round in
/// these tests.
#[allow(clippy::too_many_arguments)]
fn run_gumbel_round_candidate_major<E: LeafEvaluator + Send>(
    searcher: &mut MctsSearcher<E>,
    forest: &mut Forest,
    rs: &Ruleset,
    gumbel_noise: &[f32],
    logits: &[f32],
    order: &[usize],
    m_initial: usize,
    num_fases: u32,
    round_n: u32,
    opts: &GumbelOptions,
    v_root: f32,
) -> usize {
    let mut candidates: Vec<usize> = order[..m_initial].to_vec();
    let mut round_simulated: u32 = 0;

    while candidates.len() > 1 {
        let current_m = candidates.len();
        let sims_per_candidate =
            (u64::from(round_n) / (u64::from(num_fases) * current_m as u64)).max(1) as u32;

        'candidate_loop: for &cand in &candidates {
            for _ in 0..sims_per_candidate {
                if round_simulated >= round_n {
                    break 'candidate_loop;
                }
                let mut lanes = forest.lanes(&[cand], ARENA_BYTE_CAP);
                let lane = &mut lanes[0];
                let descent = descend_with(
                    &mut lane.sub.nodes,
                    rs,
                    Selection::Puct {
                        c_puct: opts.c_puct,
                        c_base: opts.c_base,
                    },
                    Vec::new(),
                    &mut lane.room,
                    false,
                );
                let leaf_eval = match &descent.leaf {
                    DescentLeaf::Terminal(_) | DescentLeaf::CappedMean(_) => None,
                    DescentLeaf::Eval(p, l) => Some(searcher.evaluator.evaluate(rs, p, l)),
                };
                let ctx = TreeContext {
                    history: &[],
                    repetition_draw: false,
                    outer: None,
                    root_is_tree_root: false,
                };
                finish_simulation(
                    &mut lane.sub.nodes,
                    rs,
                    descent,
                    leaf_eval,
                    &mut lane.room,
                    &ctx,
                );
                forest.fold_phase(lanes);
                round_simulated += 1;
            }
        }

        let keep = current_m.div_ceil(2);
        candidates = halve_candidates(
            forest,
            &candidates,
            gumbel_noise,
            logits,
            opts,
            v_root,
            keep,
        );
    }

    candidates[0]
}

/// The equivalence claim behind
/// `run_batch_matches_evaluating_one_descent_at_a_time`, extended from a
/// single batch to a *whole* round with `sims_per_candidate > 1` in more
/// than one halving step (review fix, 2026-09-20): with a
/// **deterministic** evaluator ([`ConstEval`], no shared mutable state an
/// interleaving order could perturb, unlike [`UniformRollout`]'s RNG --
/// see `normalise_q_false_reproduces_the_pre_fase_7_target`'s own
/// comment for the case where that assumption fails), candidate-major
/// (`run_gumbel_round_candidate_major`, reconstructed from the pre-1.2
/// loop) and repetition-major (the real `search_gumbel`, batched) reach
/// the exact same *outputs*: `best_move`, `visits`, `policy_target`,
/// `best_value`.
///
/// Compares outputs, not the forests themselves (unlike
/// `run_batch_matches_evaluating_one_descent_at_a_time`): the two loops
/// visit the same leaves in a different relative order across
/// candidates, and what a caller of `search_gumbel` actually sees are
/// the move-keyed outputs.
///
/// `gumbel_opts(64, 4)` on `kazakh`'s initial position gives
/// `m_initial = 4`, `num_fases = 2`, and `sims_per_candidate = 8` then
/// `16` across its two halving steps -- both greater than 1, which is
/// exactly where `run_gumbel_round`'s candidate-major and
/// repetition-major loops actually interleave differently (a single
/// repetition per step, `sims_per_candidate == 1`, is the same order
/// either way and would prove nothing about reordering).
#[test]
fn search_gumbel_reordering_does_not_change_a_deterministic_evaluators_output() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = gumbel_opts(64, 4);
    let seed = 9;
    let round_n = opts.root_simulations;

    // Root expansion plus the Gumbel top-k setup `search_gumbel_resumable`
    // performs before any halving round runs (candidate order, initial
    // candidate count, number of halving phases) -- reproduced here by
    // hand, over a fresh tree/searcher, so the candidate-major reference
    // below starts from exactly the same state a real `search_gumbel`
    // call would.
    let mut nodes_ref = Arena::new(Node::new(pos, NO_PARENT, &rs));
    let mut searcher_ref = MctsSearcher::for_gumbel(ConstEval { value: 0.3 });
    let v_root = searcher_ref.expand(&mut nodes_ref, 0, &rs);
    let mut forest_ref = Forest::from_expanded_root(nodes_ref, &rs);
    let num_legal = forest_ref.num_children();
    let mut grng = Xorshift64::new(seed);
    let gumbel_noise: Vec<f32> = (0..num_legal).map(|_| grng.gumbel()).collect();
    let logits: Vec<f32> = forest_ref
        .subs
        .iter()
        .map(|sub| sub.edge.prior.max(1e-9).ln())
        .collect();
    let m_initial = opts.m.min(num_legal).max(1);
    assert!(
        m_initial >= 2,
        "test needs at least 2 initial candidates to halve"
    );
    let mut order: Vec<usize> = (0..num_legal).collect();
    order.sort_by(|&a, &b| {
        (gumbel_noise[b] + logits[b])
            .partial_cmp(&(gumbel_noise[a] + logits[a]))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let num_fases: u32 = if m_initial <= 1 {
        1
    } else {
        (m_initial as f64).log2().ceil() as u32
    };

    let best_idx_ref = run_gumbel_round_candidate_major(
        &mut searcher_ref,
        &mut forest_ref,
        &rs,
        &gumbel_noise,
        &logits,
        &order,
        m_initial,
        num_fases,
        round_n,
        &opts,
        v_root,
    );
    let snapshot_ref = gumbel_policy_snapshot(&forest_ref, &logits, v_root, &opts, best_idx_ref);

    let mut searcher_real = MctsSearcher::for_gumbel(ConstEval { value: 0.3 });
    let report = searcher_real.search_gumbel(
        &pos,
        &rs,
        &[],
        Budget::nodes(u64::from(round_n)),
        &opts,
        seed,
    );

    assert_eq!(
        report.best_move,
        forest_ref.child_move(best_idx_ref),
        "best_move must match the candidate-major reference"
    );
    assert_eq!(
        report.best_value, snapshot_ref.best_value,
        "best_value must match the candidate-major reference exactly (deterministic evaluator)"
    );
    assert_eq!(
        report.visits, snapshot_ref.visits,
        "visits must match the candidate-major reference exactly"
    );
    assert_eq!(
        report.policy_target, snapshot_ref.policy_target,
        "policy_target must match the candidate-major reference exactly"
    );
}

/// [`LeafEvaluator::evaluate_batch`]'s default implementation
/// ([`UniformRollout`] does not override it) must call
/// [`LeafEvaluator::evaluate`] once per item, in `items` order: exact
/// (`to_bits`) equality against a separately-seeded, one-at-a-time
/// reference sequence, item by item.
#[test]
fn evaluate_batch_default_matches_per_item_evaluate() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let legal = pos.legal_move_list(&rs);

    let mut items: Vec<(Position, MoveList)> = Vec::new();
    for &mv in legal.as_slice().iter().take(3) {
        let mut child = pos;
        let _ = child.make_move(&rs, mv);
        let child_legal = child.legal_move_list(&rs);
        items.push((child, child_legal));
    }

    let seed = 42;
    let batch_results = UniformRollout::new(seed).evaluate_batch(&rs, &items);

    let mut sequential = UniformRollout::new(seed);
    let sequential_results: Vec<LeafEval> = items
        .iter()
        .map(|(p, l)| sequential.evaluate(&rs, p, l))
        .collect();

    assert_eq!(batch_results.len(), sequential_results.len());
    for (i, (b, s)) in batch_results
        .iter()
        .zip(sequential_results.iter())
        .enumerate()
    {
        assert_eq!(
            b.value.to_bits(),
            s.value.to_bits(),
            "value differs at item {i}"
        );
        assert_eq!(b.priors, s.priors, "priors differ at item {i}");
    }
}

/// Wraps a [`LeafEvaluator`], recording every [`LeafEvaluator::evaluate_batch`]
/// call's own item count while delegating to `inner` unchanged -- lets a
/// test observe that real batching happened (more than one item per
/// call) without reaching into [`MctsSearcher::run_gumbel_round`]'s own
/// internals.
struct BatchSizeSpy<E> {
    inner: E,
    batch_sizes: Vec<usize>,
}

impl<E: LeafEvaluator> LeafEvaluator for BatchSizeSpy<E> {
    fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval {
        self.inner.evaluate(rs, pos, legal)
    }

    fn evaluate_batch(&mut self, rs: &Ruleset, items: &[(Position, MoveList)]) -> Vec<LeafEval> {
        self.batch_sizes.push(items.len());
        self.inner.evaluate_batch(rs, items)
    }
}

/// End-to-end version of the equivalence test, at
/// [`MctsSearcher::search_gumbel`]'s own public API (`docs/plans/search-speed.md`
/// §4.4): two independent calls with the same seed and the same
/// [`UniformRollout`] seed reproduce the exact same move and visit
/// distribution, and the batch sizes [`BatchSizeSpy`] observed match the
/// worked example `docs/plans/search-speed.md` §2 computes by hand for
/// this exact configuration (`root_simulations = 32`, `m = 9`, `kazakh`'s
/// initial position): 9, 5, 3, 3, 2, 2, 2, 2 -- 8 batched calls instead
/// of 28 one-at-a-time ones.
#[test]
fn search_gumbel_batches_root_candidates_and_reproduces_deterministically() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = gumbel_opts(32, 9);
    let seed = 11;

    let run = || {
        let spy = BatchSizeSpy {
            inner: UniformRollout::new(seed),
            batch_sizes: Vec::new(),
        };
        let mut searcher = MctsSearcher::for_gumbel(spy);
        let report = searcher.search_gumbel(&pos, &rs, &[], Budget::nodes(32), &opts, seed);
        (report, searcher.evaluator.batch_sizes)
    };

    let (report_a, batch_sizes_a) = run();
    let (report_b, batch_sizes_b) = run();

    assert_eq!(
        report_a.best_move, report_b.best_move,
        "same seed must reproduce the same move"
    );
    assert_eq!(
        report_a.visits, report_b.visits,
        "same seed must reproduce the same visit distribution"
    );
    assert_eq!(
        report_a.policy_target, report_b.policy_target,
        "same seed must reproduce the same policy target"
    );
    assert_eq!(
        batch_sizes_a,
        vec![9usize, 5, 3, 3, 2, 2, 2, 2],
        "batch sizes must match docs/plans/search-speed.md §2's own worked example"
    );
    assert_eq!(
        batch_sizes_a, batch_sizes_b,
        "batching itself must be deterministic across repeated calls"
    );
}

/// Roadmap 1.2's batch-granularity budget check must still enforce
/// [`Budget::nodes`] as a genuine cap, not just a target the schedule
/// happens to hit exactly (review fix, 2026-09-20): before this fix,
/// `round_n` was only compared against `round_simulated` at the *start*
/// of a repetition, and the whole live candidate set always ran in full
/// once started -- so `kazakh`'s `m = 9` at `Budget::nodes(10)` ran one
/// batch of 9 (`round_simulated = 9 < 10`, so the check let the *next*
/// batch start), then a second, *untrimmed* batch of 5 unconditionally,
/// reaching `report.nodes == 14`, not the requested `10`.
/// `search_gumbel_batches_root_candidates_and_reproduces_deterministically`
/// above does not catch this: its `Budget::nodes(32)` config
/// (`root_simulations = 32`) is, by construction of that worked example,
/// an exact multiple of every batch size along the way, so it never
/// needs trimming to land exactly on budget.
#[test]
fn search_gumbel_respects_a_small_nodes_budget_even_mid_batch() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = gumbel_opts(10, 9);
    let seed = 13;

    let spy = BatchSizeSpy {
        inner: UniformRollout::new(seed),
        batch_sizes: Vec::new(),
    };
    let mut searcher = MctsSearcher::for_gumbel(spy);
    let report = searcher.search_gumbel(&pos, &rs, &[], Budget::nodes(10), &opts, seed);

    assert_eq!(
        report.nodes, 10,
        "Budget::nodes(10) must cap report.nodes at exactly 10, not overshoot into \
             running the next whole batch unconditionally"
    );
    assert_eq!(
        searcher.evaluator.batch_sizes.iter().sum::<usize>(),
        10,
        "the sum of every batch's own size must equal the node budget, batches: {:?}",
        searcher.evaluator.batch_sizes
    );
    assert!(
        pos.legal_move_list(&rs).contains(report.best_move),
        "must still return a legal move"
    );
}

// ---- `GumbelOptions::c_base` (roadmap 4.7) ------

#[test]
fn search_gumbel_c_base_none_reproduces_the_constant_coefficient() {
    // `c_base = None` must stay bit-identical to the behaviour before
    // this field existed: `gumbel_opts` already defaults to `None`, so
    // this is the same scenario `normalise_q_false_reproduces_the_pre_fase_7_target`
    // (`tests.rs`) pins, run again here as a direct regression check on
    // the field `search_gumbel` actually reads (`GumbelOptions::c_base`),
    // not just on `best_child`'s formula in isolation.
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let legal = pos.legal_move_list(&rs);
    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(3));
    let report = searcher.search_gumbel(&pos, &rs, &[], Budget::nodes(64), &gumbel_opts(64, 4), 5);

    assert_eq!(report.best_move, legal.as_slice()[8]);
    assert_eq!(report.best_value.to_bits(), 1_042_983_595u32);
    assert_eq!(report.root_value.to_bits(), 1_065_353_216u32);
    assert_eq!(report.nodes, 64);
}

#[test]
fn search_gumbel_huge_c_base_matches_none() {
    // `c_base = Some(1e12)` makes the growing-exploration term vanish to
    // float precision for the small visit counts a `Budget::nodes(64)`
    // search reaches, so the whole report must match `c_base = None`
    // byte for byte, not just the coefficient in isolation
    // (`puct_huge_c_base_matches_the_constant_coefficient`, `tests.rs`).
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let budget = Budget::nodes(64);

    let opts_none = gumbel_opts(64, 4);
    let mut searcher_none = MctsSearcher::for_gumbel(UniformRollout::new(3));
    let report_none = searcher_none.search_gumbel(&pos, &rs, &[], budget, &opts_none, 5);

    let opts_huge = GumbelOptions {
        c_base: Some(1e12),
        ..gumbel_opts(64, 4)
    };
    let mut searcher_huge = MctsSearcher::for_gumbel(UniformRollout::new(3));
    let report_huge = searcher_huge.search_gumbel(&pos, &rs, &[], budget, &opts_huge, 5);

    assert_eq!(report_none, report_huge);
}

#[test]
fn search_gumbel_small_c_base_can_change_the_report() {
    // Sanity check that `c_base` is actually wired through the search
    // loop (`run_batch`/`best_child`), not just accepted and ignored: a
    // small `c_base` grows the exploration coefficient enough, at this
    // scenario's visit counts, to move at least one field of the report
    // away from the `c_base = None` baseline.
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let budget = Budget::nodes(64);

    let opts_none = gumbel_opts(64, 4);
    let mut searcher_none = MctsSearcher::for_gumbel(UniformRollout::new(3));
    let report_none = searcher_none.search_gumbel(&pos, &rs, &[], budget, &opts_none, 5);

    let opts_small = GumbelOptions {
        c_base: Some(0.01),
        ..gumbel_opts(64, 4)
    };
    let mut searcher_small = MctsSearcher::for_gumbel(UniformRollout::new(3));
    let report_small = searcher_small.search_gumbel(&pos, &rs, &[], budget, &opts_small, 5);

    assert_ne!(
        report_none, report_small,
        "a small c_base must perturb the search relative to the constant-coefficient baseline"
    );
}
