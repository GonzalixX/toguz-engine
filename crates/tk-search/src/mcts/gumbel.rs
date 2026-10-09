//! Gumbel top-*k* + *sequential halving* at the root
//! ([`MctsSearcher::search_gumbel`] and friends), ADR 0016 D7.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tk_core::{Budget, Move, Position, Ruleset};

use super::evaluator::{LeafEvaluator, Xorshift64};
use super::forest::Forest;
use super::node::{
    bytes_per_simulation, terminal_value, time_budget_capacity_hint, Arena, Node, Proof, NO_PARENT,
};
use super::options::{GumbelOptions, QScale};
use super::parallel::{run_phase, Clock, Env, Pool, Shared};
use super::searcher::{MctsSearcher, TreeContext};
use super::session::GumbelSession;

/// `completedQ(a)` for a root child, in [`MctsSearcher::search_gumbel`]'s
/// sense (ADR 0016 addendum "Paso 4"): the child's own average value
/// (negated, negamax convention) if it has been visited at least once, or
/// the root's own evaluated value `v_root` if it has never been visited.
/// Deliberately simpler than the Gumbel MuZero paper's `v_mix` (see the ADR
/// addendum for why).
fn completed_q(node: &Node, v_root: f32) -> f32 {
    if node.visits > 0 {
        -(node.value_sum / node.visits as f32)
    } else {
        v_root
    }
}

/// `Some(1.0)`, the value of a won game, when `child` is proven lost for its
/// own mover; its visit average would understate an exact result, or not
/// exist at all for a child never visited.
fn proven_win_value(child: &Node) -> Option<f32> {
    matches!(child.proof, Some(Proof::Loss { .. })).then_some(1.0)
}

/// Points `result` at the root's fastest proven win when the tree holds one
/// and `result` names another move. Only `best_value` follows it:
/// `policy_target`, `policy_logits` and `visits` stay those of the last
/// completed round, so a round the clock cut short still skews none of them
/// (ADR 0016 addendum "Paso 4 (corrección)"), while its exact proof is kept.
fn adopt_proven_win(forest: &Forest, result: &mut Option<(usize, GumbelSnapshot)>) {
    if let (Some((idx, snapshot)), Some(win)) = (result.as_mut(), forest.fastest_proven_win()) {
        if *idx != win {
            *idx = win;
            snapshot.best_value = 1.0;
        }
    }
}

/// Gumbel's monotonic transform, `sigma(q) = (c_visit + max_n) * c_scale *
/// q` (ADR 0016 addendum "Paso 4"), where `max_n` is the maximum visit count
/// among the candidate set the caller is scoring.
fn sigma(q: f32, max_n: u32, c_visit: f32, c_scale: f32) -> f32 {
    (c_visit + max_n as f32) * c_scale * q
}

/// Scores every entry of `candidates` by `gumbel_a + logit_a +
/// sigma(completedQ(a))` and returns the top `keep` (ADR 0016 addendum "Paso
/// 4"): the halving step [`MctsSearcher::run_gumbel_round`] applies after
/// every batch of new simulations.
///
/// A free function, not a method, because it touches no evaluator state,
/// only `forest`'s already-updated statistics -- which is also why it is
/// factored out at all (review fix, 2026-09-20): a test-only candidate-major
/// reference implementation of one halving round (kept solely to check that
/// roadmap 1.2's repetition-major batching does not change a *deterministic*
/// evaluator's output, `search_gumbel` test module) needs the exact same
/// scoring/halving arithmetic `run_gumbel_round` uses, so both call this
/// instead of each keeping their own copy that could silently drift apart.
pub(super) fn halve_candidates(
    forest: &Forest,
    candidates: &[usize],
    gumbel_noise: &[f32],
    logits: &[f32],
    opts: &GumbelOptions,
    v_root: f32,
    keep: usize,
) -> Vec<usize> {
    let max_n = candidates
        .iter()
        .map(|&idx| forest.child(idx).visits)
        .max()
        .unwrap_or(0);
    // Scale over the *live* candidate set of this halving step, not every
    // root child (`gumbel_policy_snapshot`'s own scale) — the same ADR 0016
    // D7 asymmetry `max_n` above already follows.
    let scale = if opts.normalise_q {
        QScale::from_values(
            candidates
                .iter()
                .map(|&idx| completed_q(forest.child(idx), v_root)),
            v_root,
        )
    } else {
        QScale::IDENTITY
    };
    let mut scored: Vec<(usize, f32)> = candidates
        .iter()
        .map(|&idx| {
            let q = completed_q(forest.child(idx), v_root);
            let s = gumbel_noise[idx]
                + logits[idx]
                + sigma(scale.apply(q), max_n, opts.c_visit, opts.c_scale);
            (idx, s)
        })
        .collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    scored.into_iter().take(keep).map(|(idx, _)| idx).collect()
}

/// [`MctsSearcher::search_gumbel`]'s `policy_target`, `policy_logits`, raw
/// visit counts and the search value of the surviving candidate, all
/// derived from every root child except `best_value`
/// (`policy_target`/`policy_logits`/`visits`/`best_value` of
/// [`GumbelReport`]).
///
/// `Clone` (Fase 7 Bloque 3): [`GumbelSession`] keeps its own copy of the
/// last completed round's snapshot alongside the one
/// [`MctsSearcher::search_gumbel_resumable`]/[`MctsSearcher::continue_gumbel_session`]
/// hand back as a [`GumbelReport`] -- cheap (a handful of small `Vec`s, one
/// per top-level call, not per simulation), and avoids the alternative of
/// making the report borrow from a session it is not supposed to outlive.
#[derive(Clone)]
pub(super) struct GumbelSnapshot {
    pub(super) policy_target: Vec<(Move, f32)>,
    pub(super) policy_logits: Vec<(Move, f32)>,
    pub(super) visits: Vec<(Move, u32)>,
    pub(super) policy_q: Vec<(Move, f32)>,
    pub(super) best_value: f32,
}

/// Builds [`MctsSearcher::search_gumbel`]'s `policy_target`, `policy_logits`,
/// `visits` and `best_value` outputs (the first three over *every* root
/// child, ADR 0016 addendum "Paso 4"; `best_value` for root child `best_idx`
/// only) from the current state of `forest`, for the round that survived down
/// to `best_idx`.
///
/// Called once per completed round rather than once at the very end of the
/// call (ADR 0016 addendum "Paso 4 (corrección)"): the tree keeps growing
/// across rounds, so recomputing this only after the whole call finishes
/// would fold in a round the clock cut short and its asymmetric spread of
/// simulations, which the addendum says must not happen — the caller
/// freezes this function's output every time a round completes and simply
/// discards it if the *next* round is the one the clock aborts. `forest` has
/// one sub-arena per legal move (at most a few dozen even for the largest
/// ruleset), so this is a handful of allocations per round, not per
/// simulation: cheap next to the simulations themselves.
///
/// When `opts.normalise_q` is set, the [`QScale`] applied here is built over
/// *every* root child — unlike [`MctsSearcher::run_gumbel_round`]'s own
/// scale, built only over the live candidate set of that round's halving
/// step. This mirrors the asymmetry ADR 0016 D7 already fixes for `max_n`
/// (every child here, only the survivors there): deliberate, so that this
/// function's `policy_target` always reflects the full root, while
/// `run_gumbel_round`'s ranking reflects only the candidates it is actually
/// choosing among.
pub(super) fn gumbel_policy_snapshot(
    forest: &Forest,
    logits: &[f32],
    v_root: f32,
    opts: &GumbelOptions,
    best_idx: usize,
) -> GumbelSnapshot {
    let children = || forest.subs.iter().map(|sub| &sub.nodes[0]);
    let max_n = children().map(|child| child.visits).max().unwrap_or(0);
    // Scale over every root child; see this function's doc comment for why
    // that differs from `run_gumbel_round`'s own scale.
    let scale = if opts.normalise_q {
        QScale::from_values(children().map(|child| completed_q(child, v_root)), v_root)
    } else {
        QScale::IDENTITY
    };
    let target_logits: Vec<f32> = children()
        .zip(logits.iter())
        .map(|(child, &logit)| {
            let q = completed_q(child, v_root);
            logit + sigma(scale.apply(q), max_n, opts.c_visit, opts.c_scale)
        })
        .collect();
    let moves = || forest.subs.iter().map(|sub| sub.edge.mv);
    let policy_logits: Vec<(Move, f32)> = moves()
        .zip(target_logits.iter())
        .map(|(mv, &l)| (mv, l))
        .collect();
    let max_logit = target_logits
        .iter()
        .copied()
        .fold(f32::NEG_INFINITY, f32::max);
    let exp_sum: f32 = target_logits.iter().map(|&l| (l - max_logit).exp()).sum();
    let policy_target: Vec<(Move, f32)> = moves()
        .zip(target_logits.iter())
        .map(|(mv, &l)| (mv, (l - max_logit).exp() / exp_sum))
        .collect();
    let visits: Vec<(Move, u32)> = moves()
        .zip(children())
        .map(|(mv, child)| (mv, child.visits))
        .collect();
    let policy_q: Vec<(Move, f32)> = moves()
        .zip(children())
        .map(|(mv, child)| {
            let q = proven_win_value(child).unwrap_or_else(|| completed_q(child, v_root));
            (mv, q)
        })
        .collect();
    let best = forest.child(best_idx);
    let best_value = proven_win_value(best).unwrap_or_else(|| completed_q(best, v_root));
    GumbelSnapshot {
        policy_target,
        policy_logits,
        visits,
        policy_q,
        best_value,
    }
}

/// Turns the last completed round's own frozen `result` into a
/// [`GumbelReport`] -- shared by [`MctsSearcher::search_gumbel_resumable`]
/// and [`MctsSearcher::continue_gumbel_session`] (Fase 7 Bloque 3), the only
/// two places a `GumbelReport` gets built from now on.
///
/// # Panics
///
/// Debug builds assert `best_move` is legal for `pos` and that `v_root`/
/// `best_value` stay within `[-1, 1]` -- the same invariants
/// `search_gumbel_watched` always checked before this was factored out of
/// it.
pub(super) fn finish_gumbel_report(
    pos: &Position,
    rs: &Ruleset,
    forest: &Forest,
    v_root: f32,
    total_simulated: u64,
    carried_visits: u64,
    result: Option<(usize, GumbelSnapshot)>,
) -> GumbelReport {
    let (
        best_idx,
        GumbelSnapshot {
            policy_target,
            policy_logits,
            visits,
            policy_q,
            best_value,
        },
    ) = result.expect("either branch of search_gumbel_resumable always produces a result");
    let best_move = forest.child_move(best_idx);

    debug_assert!(
        pos.legal_move_list(rs).contains(best_move),
        "Gumbel best_move must be legal"
    );
    debug_assert!(
        (-1.0..=1.0).contains(&v_root),
        "root value must stay within [-1, 1]"
    );
    debug_assert!(
        (-1.0..=1.0).contains(&best_value),
        "best value must stay within [-1, 1]"
    );
    // Not a `debug_assert!`: the equality this might otherwise check only
    // holds in the common case, not in general -- see `GumbelReport::carried_visits`'s
    // own doc comment for exactly when and why.

    GumbelReport {
        best_move,
        policy_target,
        policy_logits,
        root_value: v_root,
        best_value,
        visits,
        policy_q,
        nodes: total_simulated,
        carried_visits,
    }
}

/// What [`MctsSearcher::search_gumbel`] reports.
#[derive(Debug, Clone, PartialEq)]
pub struct GumbelReport {
    /// The root's fastest proven win if the tree proved one, otherwise the
    /// single candidate surviving *sequential halving* (or the only legal
    /// move, if there was just one).
    pub best_move: Move,
    /// `softmax(logit_a + sigma(completedQ(a)))` over *every* legal move at
    /// the root, not just the `m` candidates sampled initially (ADR 0016
    /// addendum "Paso 4") — the improved policy target `bins/tk-selfplay`
    /// (a later phase step) will train against.
    pub policy_target: Vec<(Move, f32)>,
    /// `logit_a + sigma(completedQ(a))` over *every* legal move at the root,
    /// in the same order as `policy_target` — the exact pre-softmax values
    /// `policy_target` is computed from.
    ///
    /// Exists because `policy_target` itself underflows to an exact one-hot
    /// distribution (some entries land on `0.0_f32` exactly) with this
    /// project's default Gumbel parameters (`c_visit = 50`, `c_scale = 1.0`,
    /// `completedQ` in `[-1, 1]`, a margin around 134 nats between the best
    /// and second-best logit): a caller that wants to sample from the policy
    /// at some temperature `tau` cannot start from `policy_target`, because
    /// `target.powf(1.0 / tau)` can never give a nonzero entry back its mass
    /// once it has already rounded to `0.0`. `policy_logits` lets such a
    /// caller redo the softmax at whatever temperature it needs instead.
    pub policy_logits: Vec<(Move, f32)>,
    /// Root value, from `pos.side()`'s point of view: the network's (or
    /// evaluator's) own value at the root, not a visit-weighted average.
    /// Copied once from the root's own evaluation before the first
    /// simulation and never updated by any round; see [`GumbelReport::best_value`]
    /// for a value that actually reflects the search.
    pub root_value: f32,
    /// `completedQ(best_move)` (ADR 0016 addendum "Paso 4"): the search's own
    /// value for the surviving candidate, from `pos.side()`'s point of view
    /// (negamax already applied), at the last *completed* round — unlike
    /// [`GumbelReport::root_value`], this changes as the search budget
    /// grows, since it reflects `best_move`'s own average backpropagated
    /// value once visited, falling back to `root_value` only if `best_move`
    /// itself was never visited (forced-move case, `m_initial < 2`). This is
    /// the field a caller that wants "how good does the search think this
    /// move is" should read; `root_value` is for callers that specifically
    /// want the evaluator's raw opinion of the position itself (e.g. a
    /// tablebase-probe sanity check), not the search's refinement of it.
    pub best_value: f32,
    /// Visit count of every root move, in [`Position::legal_move_list`]
    /// order (`0` for a move never sampled by Gumbel top-*k* or dropped by
    /// an earlier halving phase), same convention as [`crate::mcts::MctsReport::visits`].
    pub visits: Vec<(Move, u32)>,
    /// Search value of every root move, in the same order as `visits`, from
    /// `pos.side()`'s point of view in `[-1, 1]`: `1.0` for a proven win,
    /// otherwise `completedQ` (the move's visit-averaged value, or
    /// `root_value` when never visited). The same value
    /// [`GumbelReport::best_value`] takes for `best_move`.
    pub policy_q: Vec<(Move, f32)>,
    /// Root-forced simulations actually run, summed over every anytime
    /// round (ADR 0016 addendum "Paso 1 para Gumbel"): the real amount of
    /// work done, including a round that was ultimately discarded because
    /// the clock cut it short. Root expansion (evaluating the root itself to
    /// get its priors and `root_value`) happens once, unconditionally,
    /// before the first round starts, and is not counted here — unlike
    /// [`MctsSearcher::search`], where the very first simulation also
    /// happens to be the one that expands the root and so counts towards its
    /// `nodes`.
    pub nodes: u64,
    /// Sum of the root's own children's visits inherited from a reused
    /// subtree of an earlier search (roadmap 4.1), before this call's own
    /// simulations ran; `0` for a fresh search (no `previous` session given,
    /// or none of its subtrees matched `pos`). When every round this call
    /// ran completed (no round discarded by a `Budget::time` deadline, ADR
    /// 0016 addendum "Paso 4 (corrección)" -- always true of a
    /// `Budget::nodes` call, which only ever runs one round), the sum of
    /// every root child's own [`GumbelReport::visits`] equals `carried_visits
    /// + nodes` exactly: every root child's final visit count is exactly
    /// what it carried over plus what this call itself simulated. A
    /// discarded round breaks that equality (its simulations count towards
    /// `nodes` but never reach `visits`, the same reporting rule every other
    /// `Budget::time` call already follows), not something reuse changes.
    pub carried_visits: u64,
}

/// What [`MctsSearcher::search_gumbel_watched`] reports once per completed
/// anytime round (Fase 7 Bloque 2): a live snapshot of the same bookkeeping
/// [`GumbelReport`] is eventually built from, not a separate computation.
#[derive(Debug, Clone, PartialEq)]
pub struct GumbelProgress {
    /// Simulations run across every round so far, including the one that
    /// just completed -- same accounting as [`GumbelReport::nodes`].
    pub nodes: u64,
    /// The evaluator's own value at the root, unchanged between rounds; see
    /// [`GumbelReport::root_value`]'s own doc comment.
    pub root_value: f32,
    /// The candidate this round's own *sequential halving* is currently
    /// preferring -- what [`GumbelReport::best_move`] would be if the search
    /// stopped right now.
    pub best_move: Move,
}

/// What [`MctsSearcher::run_gumbel_round`] returns: the surviving root
/// candidate and whether the wall clock (as opposed to the round's own
/// simulation budget) is what cut the round short.
pub(super) struct RoundOutcome {
    /// Index of the root child (candidate) that survived this
    /// round's *sequential halving*.
    pub(super) best_idx: usize,
    /// `true` if [`tk_core::Budget::time`] cut this round short before it
    /// could finish its own schedule.
    pub(super) time_cut: bool,
}

impl<E: LeafEvaluator + Send> MctsSearcher<E> {
    /// Gumbel top-*k* + *sequential halving* at the root, plain
    /// [`crate::mcts::Selection::Puct`] everywhere else (ADR 0016 D7, addendum "Paso 4").
    ///
    /// The root is expanded once via the same `MctsSearcher::expand` path
    /// `search` uses, its (already move-normalised) priors become
    /// `logit_a = ln(max(prior_a, 1e-9))`, and up to `opts.m` candidates are
    /// drawn without replacement by the Gumbel-top-*k* trick
    /// (`gumbel_a + logit_a`, `gumbel_a` sampled from a xorshift64 seeded
    /// with `seed`, independent of any evaluator-owned RNG). The Gumbel
    /// noise and the logits are sampled/computed exactly once for the whole
    /// call: they are a single draw from the policy for *this* position, and
    /// re-sampling them partway through would change the candidate set
    /// mid-search.
    ///
    /// **Anytime rounds (ADR 0016 addendum "Paso 1 para Gumbel"):** candidates
    /// are narrowed by repeated *sequential halving* within a "round" of
    /// simulations — each live candidate gets a batch of new simulations
    /// forced through its root child, the survivors are re-ranked by
    /// `gumbel_a + logit_a + sigma(completedQ(a))`, and the worse half is
    /// dropped, until one candidate remains or the round's own budget runs
    /// out (best-effort cutoff within that round, not an error). What a
    /// "round" means depends on `budget`:
    ///
    /// - [`Budget::nodes`]: a single round with that many simulations, same
    ///   behaviour as before this addendum. A simultaneous [`Budget::time`]
    ///   can still cut it short.
    /// - [`Budget::time`] alone: *successive* rounds, reusing the same tree
    ///   (so later rounds start from better statistics) and the same
    ///   candidate set (reset to the initial top-*m* at the start of every
    ///   round, like iterative deepening restarts from depth 1). The first
    ///   round gets `max(opts.root_simulations, m_initial)` simulations;
    ///   every following round doubles the previous round's budget, for as
    ///   long as the clock allows another one. If the clock cuts a round
    ///   short, that round's result is discarded and the previous,
    ///   *completed* round's result is returned instead — unless it is the
    ///   very first round that does not complete, in which case its own
    ///   best effort is returned (nothing came before it to fall back to).
    ///   Running out of a round's own simulation budget (as opposed to the
    ///   wall clock) is a normal way for a round to end, not a "the clock
    ///   cut it" event, and does not trigger this fallback.
    ///
    /// [`GumbelReport::nodes`] is the sum of simulations actually run across
    /// every round, including a discarded one (real work was still done, and
    /// the tree still holds it): this is the fix for a real bug found in
    /// review — before it, a time-only budget spent its entire budget on the
    /// very first candidate of a single, never-repeated round, so the search
    /// never actually used the time it was given.
    ///
    /// `budget.depth` is ignored, same as `search`.
    ///
    /// # Panics
    ///
    /// Debug builds assert that `pos` is not already terminal: the caller
    /// (an [`tk_core::Agent`] implementation) guarantees this by contract.
    /// Release builds degrade instead, the same way `search` does: see the
    /// early return below.
    ///
    /// Reports no progress along the way and cannot be cancelled early: see
    /// [`MctsSearcher::search_gumbel_watched`] for a version that does both.
    pub fn search_gumbel(
        &mut self,
        pos: &Position,
        rs: &Ruleset,
        history: &[u64],
        budget: Budget,
        opts: &GumbelOptions,
        seed: u64,
    ) -> GumbelReport {
        self.search_gumbel_resumable(
            pos,
            rs,
            history,
            budget,
            opts,
            seed,
            None,
            &AtomicBool::new(false),
            &mut |_| {},
        )
        .0
    }

    /// Same as [`MctsSearcher::search_gumbel`], plus a cancellation flag and
    /// a callback invoked once per completed *anytime round* (Fase 7 Bloque
    /// 1+2, ADR 0016 addendum "Bloque 1+2").
    ///
    /// `cancel`, checked at the same cadence as [`Budget::time`] (every
    /// `CHECK_EVERY` (1) simulations for [`MctsSearcher::search`]'s plain
    /// UCT/PUCT loop; once per *batch* of up to `current_m` simulations for
    /// this Gumbel path, since roadmap 1.2 collects a whole batch's worth of
    /// descents before any of them resolves, by each thread before each batch
    /// of its own group -- see `run_group`'s doc comment for the worst-case
    /// overshoot this implies -- plus once between rounds): once observed set, the round
    /// in progress is cut short exactly the way a
    /// `Budget::time` deadline already cuts one short (best-effort
    /// candidate at that point, previous *completed* round kept instead if
    /// there was one) — **this is not a heuristic**: it cannot change which
    /// move gets returned when the search is left to run to completion, it
    /// only lets a caller stop waiting for that early. Unlike
    /// `tk_protocol::ProcessAgent::choose_watched`'s own `cancel` (which
    /// can only ask the far side of a pipe to stop and otherwise keeps
    /// waiting for it regardless), this one reaches all the way into the
    /// simulation loop, so a caller inside the same process actually gets a
    /// shorter search, not just a shorter wait.
    ///
    /// `on_progress` reports the only granularity this search actually has
    /// to offer: a single-round call (`Budget::nodes`) reports at most once,
    /// at/near the very end -- there
    /// is no meaningful "in progress" to report before that, and this does
    /// not invent one. This callback is purely observational: it cannot
    /// influence the search (no `&mut self` access), and the value it is
    /// handed (`GumbelProgress`) is copied out of state the search already
    /// computed for its own bookkeeping, not derived specially for this
    /// purpose -- calling this instead of `search_gumbel` changes what gets
    /// reported/how early the search can stop, never what gets searched or
    /// returned when it is left to finish.
    ///
    /// `tk_agents::az::AzAgent::choose_with_insight` (in `tk-agents`,
    /// additive alongside [`tk_core::Agent::choose`]) is the only caller;
    /// `bins/tk-engine`'s `NetFile` path calls that in turn, so a `movetime`-
    /// bounded `go` on that path now has real progress to stream back over
    /// TKP (Fase 7 Bloque 1+2 report).
    #[allow(clippy::too_many_arguments)]
    pub fn search_gumbel_watched(
        &mut self,
        pos: &Position,
        rs: &Ruleset,
        history: &[u64],
        budget: Budget,
        opts: &GumbelOptions,
        seed: u64,
        cancel: &AtomicBool,
        on_progress: &mut dyn FnMut(&GumbelProgress),
    ) -> GumbelReport {
        self.search_gumbel_resumable(
            pos,
            rs,
            history,
            budget,
            opts,
            seed,
            None,
            cancel,
            on_progress,
        )
        .0
    }

    /// Same as [`MctsSearcher::search_gumbel_watched`], plus the resumable
    /// tree state ([`GumbelSession`], Fase 7 Bloque 3, ADR 0016 addendum
    /// "Bloque 3") — `None` exactly when [`MctsSearcher::search_gumbel_watched`]
    /// itself degrades on an already-terminal root (there is no tree to
    /// resume in that case). Pass the session to
    /// [`MctsSearcher::continue_gumbel_session`] to spend more budget on the
    /// exact same tree instead of starting over; drop it to get
    /// [`MctsSearcher::search_gumbel_watched`]'s own behaviour exactly (that
    /// is what it delegates to this method for, discarding the session).
    ///
    /// `previous` (roadmap 4.1): a session from an earlier call, whose tree
    /// this call tries to reuse instead of expanding `pos` from scratch --
    /// `None` (what [`MctsSearcher::search_gumbel`]/`search_gumbel_watched`
    /// always pass) means "always fresh", the behaviour this method always
    /// had before this addendum. The caller must pass a session built by the
    /// same evaluator this call itself runs with -- the ruleset is checked
    /// (`reuse::find_reuse_root`), the evaluator is not, so a `previous` from
    /// a different network would carry over visit statistics gathered under
    /// a different policy/value function without any error. When given,
    /// `previous` is consumed either way: `GumbelSession::into_reuse_forest`
    /// frees an unmatched tree immediately rather than leaving it to sit
    /// unused for the rest of this call. A depth-1/depth-2 descendant of
    /// `previous`'s own root matching `pos` exactly
    /// (`GumbelSession::into_reuse_forest`/`reuse::find_reuse_root`'s own doc
    /// comments) becomes this call's new root instead of a freshly expanded
    /// one, keeping every carried descendant's `visits`/`value_sum`/`prior`/
    /// `proof`/`terminal`. That reused root was itself expanded from its own
    /// position by the earlier search, so its existing children's priors are
    /// already correct for this call's evaluator; it is re-evaluated anyway
    /// (`MctsSearcher::reevaluate_root`) only because `Node`
    /// does not store `v_root`. Gumbel noise, logits, candidate order and the
    /// round schedule are always freshly drawn/computed for *this* call
    /// regardless of reuse -- only tree statistics carry over, never those.
    /// [`GumbelReport::carried_visits`] reports how much (`0` with no match,
    /// or no `previous` at all).
    #[allow(clippy::too_many_arguments)]
    pub fn search_gumbel_resumable(
        &mut self,
        pos: &Position,
        rs: &Ruleset,
        history: &[u64],
        mut budget: Budget,
        opts: &GumbelOptions,
        seed: u64,
        previous: Option<GumbelSession>,
        cancel: &AtomicBool,
        on_progress: &mut dyn FnMut(&GumbelProgress),
    ) -> (GumbelReport, Option<GumbelSession>) {
        let call_start = Instant::now();
        debug_assert!(
            pos.is_terminal(rs).is_none(),
            "MctsSearcher::search_gumbel called on a terminal position"
        );
        if let Err(err) = budget.check(false) {
            panic!("MctsSearcher::search_gumbel: {err}");
        }
        self.set_history(history, rs.repetition_draw);
        // Release-mode degradation for a terminal root (a contract
        // violation the debug_assert above already flags): unlike `search`,
        // this function unconditionally expands the root to build its
        // candidate set, and `expand` assumes at least one legal move, so it
        // cannot simply run through with an empty `legal` list the way
        // `search`'s own loop happens to tolerate. Returning early here
        // mirrors `search`'s own degrade-to-`Move::NONE` outcome instead of
        // panicking on an out-of-range slice index. No session either: there
        // is no tree here to resume (`previous`, if any, is simply dropped).
        if let Some(outcome) = pos.is_terminal(rs) {
            let value = terminal_value(pos, outcome.margin());
            return (
                GumbelReport {
                    best_move: Move::NONE,
                    policy_target: Vec::new(),
                    policy_logits: Vec::new(),
                    root_value: value,
                    best_value: value,
                    visits: Vec::new(),
                    policy_q: Vec::new(),
                    nodes: 0,
                    carried_visits: 0,
                },
                None,
            );
        }

        // The budget this call expects to need, which
        // `Forest::reserve_for_call` spreads over the sub-arenas (the memory
        // itself is allocated segment by segment as it fills).
        let capacity_hint = match (budget.nodes, budget.time) {
            (Some(n), _) => (n.min(u64::from(u32::MAX)) as usize)
                .saturating_mul(bytes_per_simulation(rs.pits_per_side))
                .clamp(1, self.byte_cap),
            (None, Some(limit)) => {
                time_budget_capacity_hint(limit, rs.pits_per_side, self.threads(), self.byte_cap)
            }
            // `budget.check(false)` above guarantees `nodes` or `time` is
            // set, so this arm is unreachable in practice; kept exhaustive
            // rather than folded into the one above, since there is no
            // `limit` value to fall back to here.
            (None, None) => unreachable!("budget.check(false) above rejects this case"),
        };

        let reused = previous.and_then(|s| s.into_reuse_forest(pos, rs));
        let (mut forest, v_root, carried_visits) = match reused {
            None => {
                // Root expansion: same `expand` path `search` uses when it
                // first reaches an unexpanded node, reused rather than
                // duplicated, in a temporary one-node arena; the forest is
                // then split off it.
                let mut nodes = Arena::new(Node::new(*pos, NO_PARENT, rs));
                let v_root = self.expand(&mut nodes, 0, rs);
                (Forest::from_expanded_root(nodes, rs), v_root, 0u64)
            }
            Some(mut forest) => {
                let v_root = self.reevaluate_root(&mut forest, rs);
                let carried_visits = forest.children_visits();
                (forest, v_root, carried_visits)
            }
        };
        let num_legal = forest.num_children();
        debug_assert!(
            num_legal > 0,
            "search_gumbel requires at least one legal move"
        );

        let mut grng = Xorshift64::new(seed);
        let gumbel_noise: Vec<f32> = (0..num_legal).map(|_| grng.gumbel()).collect();
        let logits: Vec<f32> = forest
            .subs
            .iter()
            .map(|sub| sub.edge.prior.max(1e-9).ln())
            .collect();

        let m_initial = opts.m.min(num_legal).max(1);
        let mut order: Vec<usize> = (0..num_legal).collect();
        order.sort_by(|&a, &b| {
            (gumbel_noise[b] + logits[b])
                .partial_cmp(&(gumbel_noise[a] + logits[a]))
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        // Reserve this call's expected growth up front, fresh or reused
        // alike, weighted by each candidate's share of the halving schedule
        // (`Forest::reserve_for_call`).
        forest.reserve_for_call(capacity_hint, self.byte_cap, &order, m_initial);
        forest.debug_assert_within_cap(self.byte_cap);
        // Everything since the call began (freeing the previous forest, the
        // compaction `retain_forest`, the root expansion or the
        // re-evaluation, the reservation) took real wall-clock time before a
        // single new simulation could run; a time budget must not silently
        // give this call more clock than it was asked for, reused tree or
        // not.
        if let Some(t) = budget.time {
            budget.time = Some(t.saturating_sub(call_start.elapsed()));
        }

        // num_fases = max(1, ceil(log2(m_initial))), fixed for the whole
        // session (this call, and every `continue_gumbel_session` call after
        // it): it only depends on m_initial, which never changes once the
        // root's candidate set has been drawn.
        let num_fases: u32 = if m_initial <= 1 {
            1
        } else {
            (m_initial as f64).log2().ceil() as u32
        };

        // Round-budget schedule (ADR 0016 addendum "Paso 1 para Gumbel"):
        // see this function's doc comment for the three cases. The starting
        // point for `continue_gumbel_session`'s own doubling later, too.
        // `schedule_n` (not `round_n`): this is the pure doubling
        // progression `GumbelSession` persists, kept separate from
        // whatever size a clock-constrained round actually runs
        // (`GumbelSession::schedule_n`'s own doc comment; `docs/roadmap.md`
        // item 1.7, second half).
        let mut schedule_n: u32 = match (budget.nodes, budget.time) {
            (Some(n), _) => (n.min(u64::from(u32::MAX)) as u32).max(1),
            // `budget.check(false)` above guarantees `nodes` or `time` is
            // set, so this is really `(None, Some(_))`.
            (None, _) => opts
                .root_simulations
                .max(u32::try_from(m_initial).unwrap_or(u32::MAX))
                .max(1),
        };

        let mut total_simulated: u64 = 0;
        // No earlier call on this (about to be created) session to measure
        // a rate from yet -- `GumbelSession::last_rate`'s own doc comment.
        // `run_anytime_rounds`'s round-sizing degrades to running
        // `schedule_n` unsized whenever no rate is available, which is
        // exactly the desired behaviour for a session's very first round:
        // it was never thrown away, so there is nothing item 1.7's second
        // half needs to fix here.
        let mut last_rate: Option<f64> = None;
        // `(best_idx, policy_target, visits, best_value)` frozen at the end
        // of the last *completed* round (ADR 0016 addendum "Paso 4
        // (corrección)", extended to `best_value` by the "el Score de az no
        // depende del presupuesto" fix): a round the clock cuts short is
        // discarded wholesale, not just its `best_move`, so a lopsided
        // halving schedule from an aborted round can never skew what this
        // call reports.
        let mut result: Option<(usize, GumbelSnapshot)> = None;

        if m_initial < 2 {
            // Nothing to halve: a single Gumbel candidate, the common case
            // being `num_legal == 1` (a forced move, frequent right where
            // the clock is tightest, in endgames). `run_gumbel_round`'s own
            // `while candidates.len() > 1` loop would never execute and
            // return instantly, every time, with `time_cut = false`; looping
            // below would just keep doubling `schedule_n` and calling it
            // again for nothing, burning the entire time budget spinning without
            // simulating a single node (Fase 6 Paso 2 finding, measured in
            // the arena as forced endgame moves eating their full
            // `movetime`). Skip the round mechanism outright: the sole
            // candidate wins without playing a simulation. Also true of
            // every `continue_gumbel_session` call on this same session
            // (`GumbelSession::no_halving`): a forced move stays forced no
            // matter how much longer anyone thinks about it.
            let idx = forest.fastest_proven_win().unwrap_or(order[0]);
            let snapshot = gumbel_policy_snapshot(&forest, &logits, v_root, opts, idx);
            result = Some((idx, snapshot));
        } else {
            self.run_anytime_rounds(
                &mut forest,
                rs,
                &gumbel_noise,
                &logits,
                &order,
                m_initial,
                num_fases,
                opts,
                v_root,
                budget,
                cancel,
                on_progress,
                &mut schedule_n,
                &mut total_simulated,
                &mut result,
                &mut last_rate,
            );
        }

        let report = finish_gumbel_report(
            pos,
            rs,
            &forest,
            v_root,
            total_simulated,
            carried_visits,
            result.clone(),
        );
        let session = GumbelSession {
            pos: *pos,
            rs: *rs,
            opts: *opts,
            forest,
            gumbel_noise,
            logits,
            order,
            m_initial,
            num_fases,
            v_root,
            carried_visits,
            schedule_n,
            last_rate,
            total_simulated,
            result,
        };
        (report, Some(session))
    }

    /// Runs anytime rounds against `budget` until the schedule says to stop,
    /// shared by [`MctsSearcher::search_gumbel_resumable`] (a fresh
    /// `schedule_n`/`total_simulated`/`result`/`last_rate`) and
    /// [`MctsSearcher::continue_gumbel_session`] (the same four, carried
    /// over from a previous call) — the exact loop `search_gumbel_watched`
    /// used to run inline before Fase 7 Bloque 3 factored it out so both
    /// callers share one copy of it, not two that could drift apart.
    ///
    /// `single_round` (`budget.nodes.is_some()`, given that `budget.check`
    /// already guarantees `nodes` or `time` is set) is recomputed from
    /// `budget` every call, deliberately: whether *this*
    /// call's own extra budget is a single round or several anytime ones is
    /// a property of the budget just given to it, independent of what kind
    /// of budget any earlier call on the same session used.
    ///
    /// When there *are* several rounds (`budget.time` only, `single_round`
    /// false), each round is sized to what the clock has left instead of
    /// unconditionally doubling (`docs/roadmap.md` item 1.7, second half;
    /// see the comment at the sizing site, right at the top of the loop
    /// below, for the full argument and why it does not reopen ADR 0016's
    /// "Paso 4 (corrección)"). With plenty of clock left this reduces to
    /// the old doubling exactly; only near the deadline does a *queue* of
    /// progressively smaller rounds take over -- the geometric schedule
    /// means that tail is naturally several rounds long, not one, each
    /// smaller than the last -- shrinking each of them, or stopping
    /// outright, instead of letting the clock cut one short and throw it
    /// away. `on_progress` fires once per round in that queue too, i.e.
    /// more often near the end of a search than the old doubling schedule
    /// did; harmless here (`GumbelProgress` is a read-only copy handed
    /// out), but worth knowing for a caller that feeds those callbacks back
    /// into its own rate estimate -- `bins/tk-engine`'s `info` lines,
    /// written inside the same timed budget, are one such caller. That
    /// feedback is conservative, not the reverse: more, smaller samples
    /// pull a rate estimate down, and a round that undershoots its clock
    /// leaves slack unused rather than overrunning it.
    ///
    /// `schedule_n` is the pure doubling progression: read here to size a
    /// round, but only ever written back as `schedule_n.saturating_mul(2)`
    /// (`GumbelSession::schedule_n`'s own doc comment explains why sizing
    /// must never leak into it). `last_rate` carries this call's own
    /// aggregate simulation rate out for the *next* call on the same
    /// session (`GumbelSession::last_rate`'s own doc comment) -- without
    /// it, a continuation's first round has nothing of its own yet to
    /// measure a rate from and would run unsized, at whatever `schedule_n`
    /// had grown to, risking the clock cutting it and discarding the
    /// *entire* new budget for nothing.
    ///
    /// With helper evaluators ([`MctsSearcher::with_helpers`]) every round of
    /// the call shares one set of worker threads, spawned here and joined
    /// before returning ([`super::parallel`]).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_anytime_rounds(
        &mut self,
        forest: &mut Forest,
        rs: &Ruleset,
        gumbel_noise: &[f32],
        logits: &[f32],
        order: &[usize],
        m_initial: usize,
        num_fases: u32,
        opts: &GumbelOptions,
        v_root: f32,
        budget: Budget,
        cancel: &AtomicBool,
        on_progress: &mut dyn FnMut(&GumbelProgress),
        schedule_n: &mut u32,
        total_simulated: &mut u64,
        result: &mut Option<(usize, GumbelSnapshot)>,
        last_rate: &mut Option<f64>,
    ) {
        // What a worker needs besides its evaluator is constant for the
        // call: the ruleset, the cancel flag, the forest root's key (the
        // root never changes during a call) and the PUCT constants.
        let shared = Shared {
            rs,
            cancel,
            outer: forest.outer(),
            c_puct: opts.c_puct,
            c_base: opts.c_base,
            repetition_draw: self.repetition_draw,
        };
        let mut rounds = |this: &mut Self, pool: Option<&Pool>| {
            this.run_rounds(
                forest,
                rs,
                gumbel_noise,
                logits,
                order,
                m_initial,
                num_fases,
                opts,
                v_root,
                budget,
                cancel,
                on_progress,
                schedule_n,
                total_simulated,
                result,
                last_rate,
                pool,
            );
        };
        if self.helpers.is_empty() {
            return rounds(self, None);
        }
        // One scope, one set of workers, for every round of this call: the
        // helpers move out of `self` into the workers (each owns `&mut` its
        // evaluator) and come back once the scope has joined them.
        let mut helpers = std::mem::take(&mut self.helpers);
        std::thread::scope(|scope| {
            let pool = Pool::spawn(scope, &mut helpers, &self.history, shared);
            rounds(self, Some(&pool));
            // `pool` drops here, closing the job channels: the workers end
            // and the scope joins them.
        });
        self.helpers = helpers;
    }

    /// The round loop of [`MctsSearcher::run_anytime_rounds`], on whatever
    /// `pool` it has (`None`: the calling thread alone).
    #[allow(clippy::too_many_arguments)]
    fn run_rounds(
        &mut self,
        forest: &mut Forest,
        rs: &Ruleset,
        gumbel_noise: &[f32],
        logits: &[f32],
        order: &[usize],
        m_initial: usize,
        num_fases: u32,
        opts: &GumbelOptions,
        v_root: f32,
        budget: Budget,
        cancel: &AtomicBool,
        on_progress: &mut dyn FnMut(&GumbelProgress),
        schedule_n: &mut u32,
        total_simulated: &mut u64,
        result: &mut Option<(usize, GumbelSnapshot)>,
        last_rate: &mut Option<f64>,
        pool: Option<&Pool>,
    ) {
        let single_round = budget.nodes.is_some();
        let start = Instant::now();
        // Baseline for the round-sizing rate estimate below: `total_simulated`
        // is a session-wide counter (`GumbelSession`), so on a
        // `continue_gumbel_session` call it can already be non-zero before
        // this call's own first round runs. The rate has to be "simulations
        // this call has run" over "time this call has taken", not the
        // session's lifetime average.
        let total_simulated_at_start = *total_simulated;
        // Margin below 1: the measured rate itself drifts (13% between a
        // 100ms and a 4s round in `startpos`, RESULTS.md 2026-09-20) as the
        // tree grows, and a round has some fixed overhead (halving
        // bookkeeping, node-vector growth) beyond pure simulate time that
        // the rate alone doesn't capture. 0.8 covers that drift and
        // overhead with a bit to spare. Either failure direction stays
        // benign: overestimating means the round gets cut and discarded
        // exactly as today (never worse than the status quo); underestimating
        // just leaves some clock unused, which is still less waste than
        // today's 28% average.
        const RATE_MARGIN: f64 = 0.8;
        // Early-stop bookkeeping (Fase 7 Bloque 4, only touched when
        // `opts.early_stop.is_some()`): starts fresh on every call, on
        // purpose (`EarlyStopHeuristic::stable_rounds`'s own doc comment).
        let mut stable_idx: Option<usize> = None;
        let mut stable_rounds_seen: u32 = 0;
        loop {
            // Size *this* round from the clock left instead of always
            // running `schedule_n` unsized and letting the clock cut it
            // short (`docs/roadmap.md` item 1.7, second half; measured
            // 2026-09-20, `benches/RESULTS.md`: blind doubling wastes 28.2%
            // of the budget on average, up to 49.7%, in a sawtooth with
            // one-octave period). This does not reopen ADR 0016's "Paso 4
            // (corrección)" -- that decision discards an unfinished round
            // because its halving is unfairly lopsided, and this change
            // never keeps one of those. It removes the reason a round gets
            // cut in the first place: a round sized to fit completes, and a
            // *completed* round's sequential halving is as fair as any
            // other. What does change, honestly: a round that lands on a
            // non-power-of-two size splits the halving differently than
            // today, so the move returned at a given clock can differ --
            // expected, not a bug (RESULTS.md's own caveat).
            //
            // The rate is measured from this call's own rounds so far, or,
            // if this call has none of its own yet, from `last_rate`
            // carried over from the previous call on this session -- not a
            // constant: `benches/RESULTS.md`'s ONNX-threads entry alone
            // spans opening (~172k sims/s) to a frozen terminal tree
            // (~18M sims/s), three orders of magnitude, so no fixed number
            // would be right almost anywhere.
            let (this_round_n, was_sized) = if single_round {
                (*schedule_n, false)
            } else {
                let elapsed = start.elapsed();
                let sims_this_call = *total_simulated - total_simulated_at_start;
                let rate = if sims_this_call > 0 && elapsed > Duration::ZERO {
                    Some(sims_this_call as f64 / elapsed.as_secs_f64())
                } else {
                    *last_rate
                };
                match (budget.time, rate) {
                    (Some(limit), Some(rate)) => match limit.checked_sub(elapsed) {
                        Some(remaining) => {
                            let scheduled = u64::from(*schedule_n);
                            let fits = (remaining.as_secs_f64() * rate * RATE_MARGIN) as u64;
                            if fits >= scheduled {
                                // Plenty of clock left for the normal
                                // schedule: run it unsized, exactly as
                                // before. The floor below only matters once
                                // the clock itself is the constraint -- it
                                // must never cut short a round the old
                                // schedule would have run anyway.
                                (scheduled.clamp(1, u64::from(u32::MAX)) as u32, false)
                            } else {
                                // Floor: below `num_fases * m_initial`, a
                                // sized round no longer has room to give
                                // every phase's live candidates at least
                                // one simulation each before its own
                                // `round_simulated` budget (inside
                                // `run_gumbel_round`) runs out mid-phase --
                                // `round_budget_hit` fires, forcing
                                // `cut_short` and `keep = 1`: the same
                                // lopsided halving ADR 0016 "Paso 4
                                // (corrección)" exists to prevent, now
                                // self-inflicted by a round the clock never
                                // even touched. At or above the floor this
                                // cannot happen: in phase `j` (live
                                // candidates `current_m = m_j <=
                                // m_initial`), `sims_per_candidate =
                                // floor(round_n / (num_fases * m_j)) >= 1`
                                // once `round_n >= num_fases * m_initial`,
                                // and the round's total spend across every
                                // phase, `sum_j floor(round_n /
                                // (num_fases * m_j)) * m_j`, is then bounded
                                // above by `sum_j round_n / num_fases =
                                // round_n` -- so a round sized at or above
                                // this floor never trips `round_budget_hit`
                                // and always completes the full halving
                                // schedule with an even split among the
                                // candidates still alive at each phase.
                                // Below the floor there is nothing sizing
                                // can offer: stop instead of starting a
                                // round that would corrupt its own
                                // fairness.
                                let floor = u64::from(num_fases) * m_initial as u64;
                                if fits < floor {
                                    break;
                                }
                                (fits.clamp(1, u64::from(u32::MAX)) as u32, true)
                            }
                        }
                        // The clock ran out between the checks that already
                        // let this loop iteration start and here: nothing
                        // left to size a round into.
                        None => break,
                    },
                    // No rate to size with yet -- either this call's very
                    // first round (nothing of its own to measure, and no
                    // earlier call on this session left a `last_rate`
                    // behind either) or a nodes/no-time budget, already
                    // covered by `single_round` above: run `schedule_n`
                    // unsized, the old behaviour. A brand-new session's
                    // very first round always lands here, which is
                    // intentional -- it was never thrown away by anything,
                    // so item 1.7's second half has nothing to fix for it.
                    _ => (*schedule_n, false),
                }
            };

            let outcome = self.run_gumbel_round(
                forest,
                rs,
                gumbel_noise,
                logits,
                order,
                m_initial,
                num_fases,
                this_round_n,
                opts,
                v_root,
                budget.time,
                cancel,
                start,
                total_simulated,
                pool,
            );

            if outcome.time_cut && result.is_some() {
                // The clock (or `cancel`) cut this round short and a
                // previous round already completed: discard this one, keep
                // the previous snapshot (it is real work, but not one this
                // call reports).
                break;
            }

            let snapshot = gumbel_policy_snapshot(forest, logits, v_root, opts, outcome.best_idx);
            let best_value = snapshot.best_value;
            *result = Some((outcome.best_idx, snapshot));
            on_progress(&GumbelProgress {
                nodes: *total_simulated,
                root_value: v_root,
                best_move: forest.child_move(outcome.best_idx),
            });

            if single_round || outcome.time_cut {
                break;
            }
            if cancel.load(Ordering::Relaxed) {
                // Same treatment as a `Budget::time` deadline crossed right
                // between two rounds (the check below): stop starting new
                // work, report the last *completed* round's own result --
                // never a partial one.
                break;
            }
            if let Some(limit) = budget.time {
                if start.elapsed() >= limit {
                    break;
                }
            }
            if let Some(stop) = opts.early_stop {
                // Only a real, *completed*, *unsized* round updates this --
                // `EarlyStopHeuristic::stable_rounds`'s own doc comment
                // already covers why a clock-cut round must not count (the
                // `outcome.time_cut` branch above already returned before
                // reaching here for one of those), and the same argument
                // applies to a round item 1.7's sizing shrank: a handful of
                // rounds of a few dozen simulations each, right at the tail
                // of the clock, are not evidence of a stable answer, and
                // counting them would let that tail manufacture a stop this
                // heuristic never intended.
                if !was_sized {
                    if Some(outcome.best_idx) == stable_idx && best_value.abs() >= stop.saturation {
                        stable_rounds_seen += 1;
                    } else {
                        stable_idx = Some(outcome.best_idx);
                        stable_rounds_seen = 1;
                    }
                    if stable_rounds_seen >= stop.stable_rounds.max(1) {
                        // Heuristic stop (`EarlyStopHeuristic`'s own doc
                        // comment): this is not the same as the
                        // `cancel`/clock breaks above, which cannot change
                        // the move a completed search would have returned.
                        // This one can.
                        break;
                    }
                }
            }
            *schedule_n = schedule_n.saturating_mul(2);
        }
        adopt_proven_win(forest, result);

        // Hand this call's own aggregate rate to whatever
        // `continue_gumbel_session` call comes next on this session
        // (`GumbelSession::last_rate`'s own doc comment), computed over
        // every round this call ran -- sized or not -- rather than only
        // the last one, for the same reason the sizing rate above averages
        // over the whole call instead of a single round: less noisy.
        let final_elapsed = start.elapsed();
        let sims_this_call = *total_simulated - total_simulated_at_start;
        if sims_this_call > 0 && final_elapsed > Duration::ZERO {
            *last_rate = Some(sims_this_call as f64 / final_elapsed.as_secs_f64());
        }
    }

    /// Runs one *sequential halving* round of [`MctsSearcher::search_gumbel`]
    /// (ADR 0016 addendum "Paso 1 para Gumbel"): candidates are reset to the
    /// initial top-`m_initial` (by `gumbel_noise + logits`, i.e. `order`'s
    /// first `m_initial` entries) and narrowed down to one by repeated
    /// halving, spending at most `round_n` new simulations in total (each
    /// phase's plan is trimmed to what is left of `round_n`, so a round
    /// that cannot give every live candidate its share ends there, as cut
    /// short).
    ///
    /// `total_simulated` is a running counter shared across every round of
    /// the same [`MctsSearcher::search_gumbel`] call: this function adds to
    /// it.
    ///
    /// With a `pool`, the candidates of a phase big enough to repay it are
    /// spread over its threads ([`run_phase`]); what each candidate
    /// simulates is planned before any thread starts, so the result does not
    /// depend on how many there are.
    ///
    /// Returns the surviving candidate (a root child index) and
    /// whether the round was cut short by `time_limit` or `cancel` (Fase 7
    /// Bloque 1+2: the two are checked together, at the same cadence, and
    /// reported the same way) as opposed to simply running out of its own
    /// `round_n` budget, which is a normal way for a round to end and is not
    /// reported as a cut.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_gumbel_round(
        &mut self,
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
        time_limit: Option<Duration>,
        cancel: &AtomicBool,
        start: Instant,
        total_simulated: &mut u64,
        pool: Option<&Pool>,
    ) -> RoundOutcome {
        let mut candidates: Vec<usize> = order[..m_initial].to_vec();
        let mut round_simulated: u32 = 0;
        let mut time_cut = false;
        let clock = Clock {
            limit: time_limit,
            start,
        };
        let ctx = TreeContext {
            history: &self.history,
            repetition_draw: self.repetition_draw,
            outer: Some(forest.outer()),
            root_is_tree_root: false,
        };
        let env = Env {
            rs,
            ctx: &ctx,
            c_puct: opts.c_puct,
            c_base: opts.c_base,
            cancel,
        };

        while candidates.len() > 1 {
            let current_m = candidates.len();
            let sims_per_candidate =
                (u64::from(round_n) / (u64::from(num_fases) * current_m as u64)).max(1) as u32;

            // What the cap still leaves free at the start of the phase,
            // split evenly over the live candidates: fixed here, from the
            // phase-start state alone, so that how far a candidate may grow
            // never depends on what the others do meanwhile (the byte cap
            // stays deterministic whatever the number of threads,
            // `docs/plans/single-game-threads.md` §2.2).
            let spare = self.byte_cap.saturating_sub(forest.total_budget());
            let allowance = spare / current_m;
            let mut lanes = forest.lanes(&candidates, allowance);

            // The phase plan, fixed before anything runs. The candidate at
            // position `k` gets a simulation in repetition `i` iff
            // `round_simulated + i * m + k < round_n`: `round_n` need not be
            // a multiple of `m`, and a batch is atomic, so once fewer than
            // `m` simulations remain only the first `remaining` candidates
            // get one (`report.nodes` never exceeds `round_n` by more than
            // the wall-clock/`cancel` check already allows). That makes
            // candidate `k`'s share `min(s, ceil((round_n - r0 - k) / m))`,
            // non-increasing in `k`.
            let done = u64::from(round_simulated);
            let sims = u64::from(sims_per_candidate);
            let m = current_m as u64;
            let round_budget_hit = done + sims * m > u64::from(round_n);
            let mut planned = 0u64;
            for (k, lane) in lanes.iter_mut().enumerate() {
                let remaining = u64::from(round_n).saturating_sub(done + k as u64);
                lane.sims = sims.min(remaining.div_ceil(m)) as u32;
                planned += u64::from(lane.sims);
            }

            // One batch per repetition, one descent per live candidate
            // (roadmap 1.2, `docs/plans/search-speed.md` §4.3): this is the
            // candidate axis §2 of that plan identifies as the batch axis,
            // repeated `sims_per_candidate` times. Grouping *within* one
            // candidate's own repeats instead would need virtual loss
            // (`run_batch`'s own doc comment); grouping across live
            // candidates does not, because each owns its own sub-arena.
            //
            // The candidates are dealt round-robin into one group per thread
            // (position `k` to group `k % threads`), and each group runs its
            // own repetition-major batches ([`run_group`]). A phase too small
            // to repay the hand-off, or a searcher without helpers, is a
            // single group on this thread: exactly the batches of a
            // one-thread search.
            let threads = match pool {
                Some(pool) if planned >= self.min_parallel_phase_sims => {
                    pool.threads().min(current_m)
                }
                _ => 1,
            };
            let outcome = run_phase(
                pool,
                threads,
                &mut self.evaluator,
                &mut self.descent_path_pool,
                &env,
                clock,
                &mut lanes,
            );
            round_simulated += outcome.simulated as u32;
            *total_simulated += outcome.simulated;
            time_cut |= outcome.cut;

            forest.fold_phase(lanes);
            forest.debug_assert_within_cap(self.byte_cap);

            // Best-effort cutoff (ADR 0016 addendum "Paso 4"): once this
            // round's budget or the wall clock cuts it short, the surviving
            // candidate is whichever ranks best right now, regardless of how
            // far the normal halving schedule would otherwise have gone.
            let cut_short = time_cut || round_budget_hit;
            let keep = if cut_short { 1 } else { current_m.div_ceil(2) };
            let survivors = halve_candidates(
                forest,
                &candidates,
                gumbel_noise,
                logits,
                opts,
                v_root,
                keep,
            );
            // What the eliminated candidates built below their root child
            // goes back to the spare the next phase divides, once the cap is
            // closing in (roadmap 4.8, `Forest::release_eliminated`); with a
            // single survivor no phase follows to use it.
            let eliminated: Vec<usize> = candidates
                .iter()
                .copied()
                .filter(|c| !survivors.contains(c))
                .collect();
            if survivors.len() > 1 {
                forest.release_eliminated(&eliminated, self.byte_cap);
            }
            candidates = survivors;

            if cut_short {
                break;
            }
        }

        // A proven win outranks whatever halving kept, even a root child
        // halving never sampled: one that ends the game at once is proven by
        // the root's own expansion, without a single simulation.
        RoundOutcome {
            best_idx: forest.fastest_proven_win().unwrap_or(candidates[0]),
            time_cut,
        }
    }
}
