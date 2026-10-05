//! [`GumbelSession`]: the resumable "think more" tree state, and
//! [`MctsSearcher::continue_gumbel_session`].

use std::sync::atomic::AtomicBool;

use tk_core::{Budget, Position, Ruleset};

use super::evaluator::LeafEvaluator;
use super::gumbel::{finish_gumbel_report, GumbelProgress, GumbelReport, GumbelSnapshot};
use super::node::{Children, Node};
use super::options::GumbelOptions;
use super::reuse::{find_reuse_root, retain_subtree};
use super::searcher::MctsSearcher;

/// A Gumbel AlphaZero search's own tree and per-round bookkeeping, kept
/// alive across calls so [`MctsSearcher::continue_gumbel_session`] can spend
/// more budget on the exact same tree instead of starting over (Fase 7
/// Bloque 3, ADR 0016 addendum "Bloque 3"). Returned by
/// [`MctsSearcher::search_gumbel_resumable`]; see that method's own doc
/// comment for how it is built, and [`MctsSearcher::continue_gumbel_session`]'s
/// for exactly what resuming onto it preserves and what it does not.
///
/// Every field is private: this is an opaque token a caller passes back
/// in, not something meant to be inspected or reconstructed by hand.
/// [`GumbelSession::position`] is the one thing worth reading from the
/// outside -- a caller deciding whether it is even valid to resume onto
/// (the position must be the exact one the session was built for) needs
/// it, and nothing else.
pub struct GumbelSession {
    /// The exact position this session's tree was built for. Checking this
    /// against whatever position a caller currently has in hand, before
    /// calling `continue_gumbel_session`, is the caller's job -- this type
    /// does not (and, tied to one tree already built for one specific
    /// position, structurally cannot) enforce it itself.
    pub(super) pos: Position,
    pub(super) rs: Ruleset,
    /// Locked in at session creation ([`MctsSearcher::search_gumbel_resumable`]):
    /// `continue_gumbel_session` never takes a fresh `&GumbelOptions`, on
    /// purpose. Changing Gumbel/PUCT parameters mid-session would make the
    /// round schedule and candidate ranking incoherent with the rounds
    /// already run. When this session was built by reusing a subtree of an
    /// *earlier* session (roadmap 4.1), these are always the new call's own
    /// `opts` -- never carried over from the session the subtree came from,
    /// which may even have used different Gumbel/PUCT parameters.
    pub(super) opts: GumbelOptions,
    pub(super) nodes: Vec<Node>,
    pub(super) root_children: Children,
    /// Sum of the root's own children's visits at the moment this session
    /// was created (roadmap 4.1): `0` for a fresh search, or the visits
    /// inherited from the subtree a `search_gumbel_resumable` call reused
    /// from an earlier session's tree. Frozen at creation, the same as every
    /// other field a `continue_gumbel_session` call on this session must not
    /// silently redefine -- see [`GumbelReport::carried_visits`]'s own doc
    /// comment for the invariant this feeds.
    pub(super) carried_visits: u64,
    /// Drawn once, when the session was created: resuming reuses it rather
    /// than re-sampling, so "think more" spends more effort on the same
    /// candidates instead of drawing a different set to favour (see
    /// [`MctsSearcher::continue_gumbel_session`]'s own doc comment).
    pub(super) gumbel_noise: Vec<f32>,
    pub(super) logits: Vec<f32>,
    pub(super) order: Vec<usize>,
    pub(super) m_initial: usize,
    pub(super) num_fases: u32,
    pub(super) v_root: f32,
    /// The pure doubling schedule's own position: keeps doubling across
    /// `continue_gumbel_session` calls rather than resetting to
    /// `opts.root_simulations`, so the schedule reads as one continuously
    /// deepening search split across several calls, not several unrelated
    /// small ones.
    ///
    /// This is deliberately *not* the size of whatever round actually last
    /// ran. Round-sizing (`docs/roadmap.md` item 1.7, second half) can
    /// shrink an individual round to fit the clock left in one call, but
    /// that must never leak into where the *schedule* itself is: shrinking
    /// this field to match would silently reset the doubling progression
    /// every time a call happened to end on a clock-constrained round,
    /// contradicting this field's own contract above. `run_anytime_rounds`
    /// reads this field to size the round it is about to run, but only
    /// ever writes back `schedule_n.saturating_mul(2)` to it -- see the
    /// comment at that call site.
    pub(super) schedule_n: u32,
    /// Simulations-per-second measured over the *previous* call on this
    /// session (`docs/roadmap.md` item 1.7, second half), used to size the
    /// very first round of the *next* `continue_gumbel_session` call before
    /// that call has completed a round of its own to measure a fresher rate
    /// from. Without this, a continuation's first round ran at whatever
    /// `schedule_n` had grown to, unsized, and if the clock could not fit
    /// it the *entire* new budget was spent on a round that got discarded
    /// (`run_anytime_rounds`'s own doc comment covers why this is not a
    /// correctness bug -- `result` still falls back to the previous call's
    /// -- but it defeats the point of this item for exactly the calls
    /// `ThinkingKind::ThinkMore` exists for). `None` until some call on this
    /// session has completed at least one round with nonzero elapsed time.
    pub(super) last_rate: Option<f64>,
    pub(super) total_simulated: u64,
    pub(super) result: Option<(usize, GumbelSnapshot)>,
}

impl GumbelSession {
    /// The exact position this session's tree was built for. A caller must
    /// check this equals whatever position it currently has in hand before
    /// calling [`MctsSearcher::continue_gumbel_session`] on this session --
    /// resuming onto a session built for a different position makes no
    /// sense (the tree's own root would not even be that position).
    #[must_use]
    pub fn position(&self) -> &Position {
        &self.pos
    }

    /// Root-forced simulations spent so far, summed over every round across
    /// every call that has touched this session -- the same accounting as
    /// [`GumbelReport::nodes`].
    #[must_use]
    pub fn nodes(&self) -> u64 {
        self.total_simulated
    }

    /// Number of nodes the tree holds, root included: what the golden test
    /// compares to check the tree's shape, not just the reports it produced.
    #[cfg(test)]
    pub(super) fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Turns this session's own arena into the starting point of a *new*
    /// search at `pos` under `rs` (roadmap 4.1), reusing whatever subtree of
    /// it already covers `pos` instead of throwing the whole tree away --
    /// `None` when `rs` does not match this session's own ruleset, or when
    /// no depth-1/depth-2 descendant of the old root matches `pos`
    /// ([`find_reuse_root`]'s own doc comment covers exactly which
    /// candidates qualify). Consumes `self`: an unmatched tree is freed here,
    /// before the caller goes on to allocate a fresh arena, rather than kept
    /// alive for nothing.
    pub(super) fn into_reuse_arena(self, pos: &Position, rs: &Ruleset) -> Option<Vec<Node>> {
        if self.rs != *rs {
            return None;
        }
        let r = find_reuse_root(&self.nodes, pos)?;
        let mut nodes = self.nodes;
        retain_subtree(&mut nodes, r);
        Some(nodes)
    }
}

impl<E: LeafEvaluator> MctsSearcher<E> {
    /// Spends `budget` more searching [`GumbelSession`], continuing the same
    /// *anytime-round* doubling schedule instead of restarting it (Fase 7
    /// Bloque 3, ADR 0016 addendum "Bloque 3" — see that addendum for the
    /// full design discussion this doc comment summarises).
    ///
    /// **What this preserves:** the tree (`GumbelSession`'s own `nodes`,
    /// so a round's simulations start from everything already learned, not
    /// from scratch), the Gumbel noise and root candidate order (drawn once
    /// when the session was created, in
    /// [`MctsSearcher::search_gumbel_resumable`] — re-sampling them here
    /// would make "think more" pick a *different* set of candidates to
    /// favour, not just spend more effort on the same ones), and the
    /// round-size schedule *when `budget` is itself time-based*
    /// (`GumbelSession::schedule_n` keeps doubling from wherever the
    /// session left off, rather than resetting to `opts.root_simulations`
    /// — the exact rule is in this method's own body, right where
    /// `schedule_n` is recomputed). A
    /// nodes-based `budget` is different on purpose: it sizes its round
    /// directly from the number given, the same rule a fresh call already
    /// follows, since a caller naming an exact node count means exactly
    /// that regardless of the session's own history. Each round still
    /// resets its own live
    /// candidate set to the initial top-`m_initial` and re-runs *sequential
    /// halving* over it, exactly like every round inside one
    /// `search_gumbel_resumable` call already does — nothing here is new
    /// mechanism, it is the same mechanism, invoked again.
    ///
    /// **What this does not promise:** the same result as a single
    /// `search_gumbel_resumable` call given `budget` *plus* every budget
    /// already spent on this session, from the start. The two differ in at
    /// least one real way — a fresh call's `schedule_n` schedule is timed
    /// against one continuous `Instant::now()`, so how many rounds fit
    /// depends on wall-clock pacing across the *whole* accumulated budget;
    /// resuming instead re-anchors elapsed-time checks to a new
    /// `Instant::now()` at the start of *this* call, so the boundary between
    /// "this many rounds fit" and "one more did not" can fall in a
    /// different place purely from having been split into two calls with a
    /// real pause between them. Nothing about this makes either report
    /// *wrong* — both are legitimate anytime-search results over the same
    /// tree — but a caller must not present "pensé más" as "esto es lo que
    /// habría salido con el presupuesto total desde el principio": it is a
    /// genuine continuation, not a reproduction. This is why this exists
    /// as its own method instead of `search_gumbel_resumable` silently
    /// accepting a pre-built session: the two are different enough
    /// operations that conflating them into one call would hide exactly
    /// the distinction this paragraph exists to keep visible.
    ///
    /// Takes `session` by value (not `&mut`): the caller gets an updated one
    /// back (same tree, extended), so chaining another `continue_gumbel_session`
    /// call ("piensa más, otra vez") is just calling this again with the
    /// value this returned.
    pub fn continue_gumbel_session(
        &mut self,
        mut session: GumbelSession,
        budget: Budget,
        cancel: &AtomicBool,
        on_progress: &mut dyn FnMut(&GumbelProgress),
    ) -> (GumbelReport, GumbelSession) {
        if let Err(err) = budget.check(false) {
            panic!("MctsSearcher::continue_gumbel_session: {err}");
        }
        if session.m_initial >= 2 {
            session.schedule_n = match (budget.nodes, budget.time) {
                // A nodes-based continuation budget sizes its own round
                // directly, the exact same rule a fresh call already
                // follows for this case (`search_gumbel_resumable`'s own
                // round-budget schedule): it names a concrete number of
                // simulations, so that is what this round spends,
                // regardless of whatever size the session's own rounds
                // happened to be before. (`Budget::nodes` is a cap, not a
                // target either way -- *sequential halving*'s own flooring
                // can converge to one surviving candidate, and stop, before
                // spending every simulation it was allotted.)
                (Some(n), _) => (n.min(u64::from(u32::MAX)) as u32).max(1),
                // A time-based continuation -- `ThinkingKind::ThinkMore`'s
                // own real use case -- picks the doubling schedule up where
                // the session left off, one step further along: not reset
                // to `opts.root_simulations` (that would throw away how far
                // the schedule had already grown across every earlier call
                // on this session), and not left at exactly its last value
                // either (a round of that size already ran; the next one in
                // the sequence is double it, the same place an
                // uninterrupted single call would already be by now). This
                // is `schedule_n`, not the size of whatever round last
                // actually ran (`GumbelSession::schedule_n`'s own doc
                // comment) -- doubling from the schedule keeps this correct
                // even when the previous call's last round was sized down
                // to fit its own clock.
                // `budget.check(false)` above guarantees `nodes` or `time`
                // is set, so this is really `(None, Some(_))`.
                (None, _) => session
                    .schedule_n
                    .saturating_mul(2)
                    .max(u32::try_from(session.m_initial).unwrap_or(u32::MAX))
                    .max(1),
            };
            self.run_anytime_rounds(
                &mut session.nodes,
                &session.rs,
                &session.root_children,
                &session.gumbel_noise,
                &session.logits,
                &session.order,
                session.m_initial,
                session.num_fases,
                &session.opts,
                session.v_root,
                budget,
                cancel,
                on_progress,
                &mut session.schedule_n,
                &mut session.total_simulated,
                &mut session.result,
                &mut session.last_rate,
            );
        }
        // `session.m_initial < 2`: nothing to do, `session.result` from
        // `search_gumbel_resumable`'s own forced-move fast path already
        // stands (see that branch's own comment) -- `report` below just
        // reads it back unchanged.
        let report = finish_gumbel_report(
            &session.pos,
            &session.rs,
            &session.root_children,
            session.v_root,
            session.total_simulated,
            session.carried_visits,
            session.result.clone(),
        );
        (report, session)
    }
}
