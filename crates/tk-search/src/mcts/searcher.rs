//! [`MctsSearcher`]: the plain UCT/PUCT search loop (`search`) and the
//! descend/expand/backprop machinery shared with the Gumbel path.

use std::time::Instant;

use tk_core::{Budget, Move, MoveList, Position, Ruleset, MAX_PITS_PER_SIDE};

use super::evaluator::{LeafEval, LeafEvaluator};
use super::node::{
    attach_child, combine_children_proof, fastest_proven_win, margin_value, node_children,
    q_from_parent, time_budget_capacity_hint, Node, RepetitionAncestors, CHECK_EVERY,
    NODE_CAPACITY_CAP, NO_PARENT,
};
use super::options::{MctsOptions, Selection};
use crate::repetition::kazan_sum;

/// Picks the child of `parent` that maximises `selection`'s formula. Ties
/// keep the first child encountered, i.e. the one from the lowest-indexed
/// move (deterministic). Walks `nodes[parent]`'s compact `first_child
/// .. first_child + num_children` range directly (`Node`'s own doc comment)
/// instead of materialising a detached child list: this runs once per
/// non-leaf ply of every simulation, the hottest reader of a node's
/// children in the whole engine.
pub(super) fn best_child(nodes: &[Node], parent: usize, selection: &Selection) -> usize {
    let parent_node = &nodes[parent];
    let parent_visits = parent_node.visits as f32;
    debug_assert!(
        parent_node.is_expanded(),
        "best_child() requires an expanded parent"
    );
    let start = parent_node.first_child as usize;
    let end = start + parent_node.num_children as usize;
    let mut best_idx = start;
    let mut best_score = f32::NEG_INFINITY;
    for child in start..end {
        let q = q_from_parent(nodes, child);
        let child_visits = nodes[child].visits as f32;
        let explore = match *selection {
            Selection::Uct { c } => c * ((parent_visits + 1.0).ln() / (child_visits + 1.0)).sqrt(),
            Selection::Puct { c_puct, c_base } => {
                let c = match c_base {
                    Some(c_base) => c_puct + ((1.0 + parent_visits + c_base) / c_base).ln(),
                    None => c_puct,
                };
                c * nodes[child].prior * parent_visits.sqrt() / (1.0 + child_visits)
            }
        };
        let score = q + explore;
        if score > best_score {
            best_score = score;
            best_idx = child;
        }
    }
    best_idx
}

/// What [`MctsSearcher::search`] reports.
#[derive(Debug, Clone, PartialEq)]
pub struct MctsReport {
    /// The root's fastest proven win if the tree proved one, otherwise the
    /// move with the most visits (ties keep the lowest move index either way).
    pub best_move: Move,
    /// Root value (`Q`), from `pos.side()`'s point of view.
    pub root_value: f32,
    /// Visit count of every root move, in [`Position::legal_move_list`]
    /// order.
    pub visits: Vec<(Move, u32)>,
    /// Principal variation: follows the fastest proven win where there is
    /// one and the most-visited child otherwise, from the root, stopping at an
    /// unexpanded or terminal node, capped at 32 plies.
    pub pv: Vec<Move>,
    /// Simulations actually run.
    pub nodes: u64,
    /// Deepest tree level reached by any single simulation, saturated to
    /// `u8::MAX`.
    pub depth: u8,
}

/// Generic MCTS/PUCT engine over a [`LeafEvaluator`] (ADR 0016 D1-D2).
pub struct MctsSearcher<E: LeafEvaluator> {
    pub(super) evaluator: E,
    opts: MctsOptions,
    /// Scratch buffer for the root-to-leaf path of the simulation in
    /// progress, reused across simulations to avoid a `Vec` allocation per
    /// call to [`MctsSearcher::simulate`].
    path: Vec<usize>,
    /// Pool of reusable, empty root-to-leaf path buffers for
    /// [`MctsSearcher::run_batch`]'s batched descent collection (roadmap 1.2,
    /// `docs/plans/search-speed.md` §4.2-4.3): see
    /// [`MctsSearcher::take_path_buf`]/[`MctsSearcher::return_path_buf`].
    descent_path_pool: Vec<Vec<usize>>,
    /// Hard ceiling on the node arena's length for this searcher's calls
    /// (roadmap 4.2, [`NODE_CAPACITY_CAP`]'s own doc comment): defaults to
    /// [`NODE_CAPACITY_CAP`], overridable only in tests
    /// ([`MctsSearcher::with_node_cap_for_test`]) so a test can exercise the
    /// cap-hit policy without an actual 1 GiB arena. Read by
    /// [`super::gumbel`]'s own arena-sizing code too, not just this file's.
    pub(super) node_cap: usize,
    /// Game key history (`tk_core::Game::history`) for the search in
    /// progress (ADR 0023 D4): the keys of the positions before the search
    /// root that can still recur, oldest first. Set once per top-level call
    /// ([`MctsSearcher::search`]/[`MctsSearcher::search_gumbel_resumable`])
    /// and left untouched by [`MctsSearcher::continue_gumbel_session`], which
    /// resumes the very same root and so the very same history.
    history: Vec<u64>,
    /// `rs.repetition_draw` of the search in progress (ADR 0023 D4): `false`
    /// disables the repetition check entirely, reproducing the pre-ADR-0023
    /// tree bit-for-bit (`history` then stays unread).
    repetition_draw: bool,
}

impl<E: LeafEvaluator> MctsSearcher<E> {
    /// Creates a searcher with `evaluator` and `opts`.
    #[must_use]
    pub fn new(evaluator: E, opts: MctsOptions) -> Self {
        MctsSearcher {
            evaluator,
            opts,
            path: Vec::new(),
            descent_path_pool: Vec::new(),
            node_cap: NODE_CAPACITY_CAP,
            history: Vec::new(),
            repetition_draw: false,
        }
    }

    /// Seeds this searcher's repetition detection for a new top-level search
    /// (ADR 0023 D4): `history` is the game's key history
    /// (`tk_core::Game::history`), `repetition_draw` is `rs.repetition_draw`.
    /// Called once by [`MctsSearcher::search`] and
    /// [`MctsSearcher::search_gumbel_resumable`]; left untouched by
    /// [`MctsSearcher::continue_gumbel_session`], which resumes the same root.
    pub(super) fn set_history(&mut self, history: &[u64], repetition_draw: bool) {
        self.history.clear();
        self.history.extend_from_slice(history);
        self.repetition_draw = repetition_draw;
    }

    /// Overrides this searcher's node-arena cap, for tests that exercise
    /// what happens once a search hits it without needing an actual
    /// [`NODE_CAPACITY_CAP`]-sized (1 GiB) arena to do it.
    #[cfg(test)]
    pub(super) fn with_node_cap_for_test(mut self, cap: usize) -> Self {
        self.node_cap = cap;
        self
    }

    /// Creates a searcher over `evaluator` meant only for
    /// [`MctsSearcher::search_gumbel`] calls.
    ///
    /// `search_gumbel` never reads `self.opts`: it takes its own
    /// [`Selection::Puct`] via [`crate::mcts::GumbelOptions::c_puct`] and its own
    /// simulation budget via the caller's [`tk_core::Budget`] /
    /// [`crate::mcts::GumbelOptions::root_simulations`]. Before this constructor existed,
    /// every caller had to fabricate an [`MctsOptions`] value that meant
    /// nothing just to satisfy [`MctsSearcher::new`]'s signature; this gives
    /// them a placeholder that documents why it is unused instead.
    #[must_use]
    pub fn for_gumbel(evaluator: E) -> Self {
        MctsSearcher::new(
            evaluator,
            MctsOptions {
                selection: Selection::Puct {
                    c_puct: 1.0,
                    c_base: None,
                },
            },
        )
    }

    /// Runs simulations from `pos` and returns the resulting statistics.
    ///
    /// `history` is the game's key history (`tk_core::Game::history`): the
    /// keys of the positions before `pos` that can still recur, oldest
    /// first. It seeds the repetition detection this search applies while
    /// building the tree (ADR 0023 D4); pass an empty slice when unknown or
    /// when `rs.repetition_draw` is `false` (in which case it is never
    /// read).
    ///
    /// `budget.depth` is deliberately ignored: MCTS depth is emergent, not a
    /// search parameter.
    ///
    /// # Panics
    ///
    /// Debug builds assert that `pos` is not already terminal: the caller
    /// (an [`tk_core::Agent`] implementation) guarantees this by contract.
    /// Every build also asserts `budget.check(false)` (roadmap §5): a budget
    /// with neither time nor nodes is an error here, not a silent fallback.
    pub fn search(
        &mut self,
        pos: &Position,
        rs: &Ruleset,
        history: &[u64],
        budget: Budget,
    ) -> MctsReport {
        debug_assert!(
            pos.is_terminal(rs).is_none(),
            "MctsSearcher::search called on a terminal position"
        );
        if let Err(err) = budget.check(false) {
            panic!("MctsSearcher::search: {err}");
        }
        self.set_history(history, rs.repetition_draw);

        // `budget.nodes` is a hard cap that stands on its own (saturates
        // only towards `u32::MAX`); a time-only budget has no node cap at
        // all short of `u32::MAX`, since the wall-clock check below is the
        // only thing meant to stop it -- `budget.check` above rules out the
        // case that used to fall back to `opts.simulations` here. This makes
        // a real-time control like `movetime=1000` actually spend that time
        // (Fase 5 Paso 7 acceptance criterion), instead of always returning
        // after a fixed number of simulations.
        let effective = match budget.nodes {
            Some(n) => (n.min(u64::from(u32::MAX)) as u32).max(1),
            None => u32::MAX,
        };

        // A time-only budget sizes the arena from `budget.time` itself
        // (`time_budget_capacity_hint`, `CHECK_EVERY`'s doc comment):
        // `effective == u32::MAX` here is just a "run until the clock cuts
        // it" marker, not a usable node-count estimate, and using it
        // directly (as before Fase 6 Paso 2) saturated straight past
        // `NODE_CAPACITY_CAP` regardless of how short `budget.time` was,
        // which is what caused the arena's `Vec<Node>` reallocation spike
        // in the first place.
        let capacity_hint = match (budget.nodes, budget.time) {
            (None, Some(limit)) => {
                time_budget_capacity_hint(limit, rs.pits_per_side, self.node_cap)
            }
            _ => (effective as usize)
                .saturating_mul(rs.pits_per_side as usize)
                .clamp(1, self.node_cap),
        };
        let mut nodes = Vec::with_capacity(capacity_hint);
        nodes.push(Node::new(*pos, NO_PARENT, Move::NONE, 1.0, rs));

        let start = Instant::now();
        let mut max_depth: u8 = 0;
        let mut simulated: u32 = 0;
        while simulated < effective {
            let depth = self.simulate(&mut nodes, rs);
            max_depth = max_depth.max(depth);
            simulated += 1;
            if let Some(limit) = budget.time {
                if simulated.is_multiple_of(CHECK_EVERY) && start.elapsed() > limit {
                    break;
                }
            }
        }

        let root_children = node_children(&nodes, 0);
        let root = &nodes[0];
        let mut visits = Vec::with_capacity(root_children.len());
        let mut best_move = Move::NONE;
        let mut best_visits: i64 = -1;
        for &(mv, child) in &root_children {
            let v = nodes[child].visits;
            visits.push((mv, v));
            if i64::from(v) > best_visits {
                best_visits = i64::from(v);
                best_move = mv;
            }
        }
        if let Some(i) = fastest_proven_win(&nodes, &root_children) {
            best_move = root_children[i].0;
        }
        let root_value = if root.visits > 0 {
            root.value_sum / root.visits as f32
        } else {
            0.0
        };

        let mut pv = Vec::new();
        let mut current = 0usize;
        while pv.len() < 32 {
            let node = &nodes[current];
            if !node.is_expanded() {
                break;
            }
            let children = node_children(&nodes, current);
            let mut best_mv = children[0].0;
            let mut best_child_idx = children[0].1;
            let mut best_v: i64 = -1;
            for &(mv, child) in &children {
                let v = nodes[child].visits;
                if i64::from(v) > best_v {
                    best_v = i64::from(v);
                    best_mv = mv;
                    best_child_idx = child;
                }
            }
            if let Some(i) = fastest_proven_win(&nodes, &children) {
                (best_mv, best_child_idx) = children[i];
            } else if best_v <= 0 {
                // The best next child has never been visited (the node was
                // just expanded but no simulation has descended past it
                // yet): stop the PV here instead of reporting an
                // arbitrarily-chosen, never-explored continuation.
                break;
            }
            pv.push(best_mv);
            current = best_child_idx;
        }

        debug_assert!(
            pos.legal_move_list(rs).contains(best_move),
            "MCTS best_move must be legal"
        );
        debug_assert!(
            (-1.0..=1.0).contains(&root_value),
            "root value must stay within [-1, 1]"
        );

        MctsReport {
            best_move,
            root_value,
            visits,
            pv,
            nodes: u64::from(simulated),
            depth: max_depth,
        }
    }

    /// Runs one simulation: descends from the root to a terminal or
    /// unexpanded node, evaluates it, and backpropagates. Returns the depth
    /// (in plies from the root) reached by this simulation.
    pub(super) fn simulate(&mut self, nodes: &mut Vec<Node>, rs: &Ruleset) -> u8 {
        let selection = self.opts.selection;
        self.simulate_with(nodes, rs, selection, None)
    }

    /// The engine behind [`MctsSearcher::simulate`] and
    /// [`MctsSearcher::search_gumbel`]: descends from the root to a terminal
    /// or unexpanded node using `selection`'s formula, evaluates it, and
    /// backpropagates. Returns the depth (in plies from the root) reached by
    /// this simulation.
    ///
    /// `forced_root_child`, when set, overrides the very first step (the
    /// root's own choice of child) with that node index instead of applying
    /// `selection` there; every step after that (including deeper root
    /// visits within the same simulation, which cannot happen since the root
    /// is only visited once per simulation) still uses `selection` normally.
    /// This is how [`MctsSearcher::search_gumbel`] pins one simulation to a
    /// specific root candidate (ADR 0016 addendum "Paso 4") while reusing
    /// this exact same descent/expand/backprop machinery.
    ///
    /// Kept as a single call (roadmap 1.2, `docs/plans/search-speed.md` §4.2)
    /// so [`MctsSearcher::search`] (plain UCT/PUCT, not Gumbel) does not
    /// change behaviour at all: it is now exactly [`descend_with`] +
    /// [`LeafEvaluator::evaluate`] + [`finish_simulation`], the same three
    /// steps [`MctsSearcher::run_batch`] runs across several simulations at
    /// once for [`MctsSearcher::search_gumbel`].
    pub(super) fn simulate_with(
        &mut self,
        nodes: &mut Vec<Node>,
        rs: &Ruleset,
        selection: Selection,
        forced_root_child: Option<usize>,
    ) -> u8 {
        let path = std::mem::take(&mut self.path);
        let descent = descend_with(nodes, rs, selection, forced_root_child, path, self.node_cap);
        let leaf_eval = match &descent.leaf {
            DescentLeaf::Terminal(_) | DescentLeaf::CappedMean(_) => None,
            DescentLeaf::Eval(pos, legal) => Some(self.evaluator.evaluate(rs, pos, legal)),
        };
        let (depth, path) = finish_simulation(
            nodes,
            rs,
            descent,
            leaf_eval,
            self.node_cap,
            &self.history,
            self.repetition_draw,
        );
        // Give the path buffer back so the next single-simulation call (the
        // common case: `MctsSearcher::search`'s whole simulation loop) does
        // not allocate afresh every time -- the same scratch-buffer reuse
        // this field always provided, just relayed through `Descent` now
        // that batched callers (`run_batch`) need their own buffers too
        // (`take_path_buf`/`return_path_buf`'s own doc comments).
        self.path = path;
        depth
    }

    /// Expands the unexpanded, non-terminal node `idx`: evaluates it with
    /// [`LeafEvaluator::evaluate`], normalises the priors, and creates one
    /// child per legal move. Returns the node's own value.
    pub(super) fn expand(&mut self, nodes: &mut Vec<Node>, idx: usize, rs: &Ruleset) -> f32 {
        let pos = nodes[idx].pos;
        let legal = pos.legal_move_list(rs);
        let leaf = self.evaluator.evaluate(rs, &pos, &legal);
        finish_expand(
            nodes,
            idx,
            &pos,
            &legal,
            leaf,
            rs,
            &self.history,
            self.repetition_draw,
        )
    }

    /// Re-evaluates the already-expanded root `nodes[0]` (roadmap 4.1: the
    /// root of a search that reused a subtree of an earlier tree). This root
    /// was expanded from its own position by that earlier search, so its
    /// existing children's priors are already correct for the same
    /// evaluator; re-evaluating happens only because [`Node`] does not itself
    /// store `v_root`, not because the priors were ever wrong. Overwrites the
    /// children's `prior` with the freshly normalised values regardless --
    /// the exact normalisation [`finish_expand`] itself applies, via
    /// [`normalised_priors`], so the result is bit-for-bit what a fresh
    /// expansion would have produced. Does not touch `num_children`,
    /// `first_child` or any child's own subtree: the children already exist
    /// (this is only ever called on an expanded root) and keep every
    /// statistic they carried over. Returns the root's own freshly evaluated
    /// value (`v_root`).
    ///
    /// # Panics
    ///
    /// Debug builds assert that the root's existing children, in arena
    /// order, are exactly `pos.legal_move_list(rs)`, in that same order --
    /// true by construction for any subtree [`super::reuse::retain_subtree`]
    /// produced (it discards nothing about a kept node's own children), so a
    /// failure here means the caller handed this a root that was not really
    /// re-rooted onto `pos` by that path.
    pub(super) fn reevaluate_root(&mut self, nodes: &mut [Node], rs: &Ruleset) -> f32 {
        let pos = nodes[0].pos;
        let legal = pos.legal_move_list(rs);
        let leaf = self.evaluator.evaluate(rs, &pos, &legal);
        let priors = normalised_priors(&legal, &leaf);

        let start = nodes[0].first_child as usize;
        let end = start + nodes[0].num_children as usize;
        debug_assert_eq!(
            end - start,
            legal.len(),
            "reevaluate_root: the reused root's own children count must match its legal moves"
        );
        for (i, mv) in legal.iter().enumerate() {
            debug_assert_eq!(
                nodes[start + i].mv_from_parent,
                *mv,
                "reevaluate_root: the reused root's children must already be in legal_move_list order"
            );
            nodes[start + i].prior = priors[i];
        }
        leaf.value
    }

    /// A pooled, empty path buffer for [`descend_with`] to fill (roadmap 1.2,
    /// `docs/plans/search-speed.md` §4.2-4.3): pops one from
    /// [`MctsSearcher::descent_path_pool`] if the pool has one spare (left
    /// there by an earlier [`MctsSearcher::return_path_buf`] call), or
    /// allocates a fresh, empty [`Vec`] otherwise. [`MctsSearcher::run_batch`]
    /// needs up to `m` (at most [`tk_core::MAX_PITS_PER_SIDE`]) of these
    /// outstanding at once -- one per live candidate's in-flight descent --
    /// unlike [`MctsSearcher::simulate_with`]'s single reused `self.path`,
    /// which only ever has one descent in flight. The pool converges to that
    /// same small size after its first round and is reused for the rest of
    /// the search, so this only allocates during the first few batches.
    pub(super) fn take_path_buf(&mut self) -> Vec<usize> {
        self.descent_path_pool.pop().unwrap_or_default()
    }

    /// Returns a path buffer emptied by [`finish_simulation`] to the pool for
    /// [`MctsSearcher::take_path_buf`] to hand out again, keeping its
    /// already-grown capacity instead of dropping it.
    pub(super) fn return_path_buf(&mut self, buf: Vec<usize>) {
        self.descent_path_pool.push(buf);
    }

    /// Runs one *batch* of simulations for [`MctsSearcher::search_gumbel`]:
    /// one forced-root-child descent per entry of `candidates`, evaluated in
    /// a single [`LeafEvaluator::evaluate_batch`] call (terminal leaves are
    /// filtered out first: they need no evaluation), then backpropagated in
    /// `candidates` order (roadmap 1.2, `docs/plans/search-speed.md` §4.3).
    ///
    /// This is exact, not an approximation of the one-leaf-at-a-time loop it
    /// replaces: sequential halving forces each of these simulations down a
    /// *different* root child, and nothing below the root reads another
    /// candidate's statistics (`best_child` is only ever consulted past the
    /// forced first step), so every candidate's subtree here is disjoint from
    /// every other's. Backpropagation touches only the path from a leaf up to
    /// the root and never reads *from* another candidate's subtree, and
    /// [`descend_with`] itself performs no evaluation, so collecting every
    /// descent before resolving any of them (instead of resolving each one
    /// immediately, the way [`MctsSearcher::simulate_with`] does) cannot
    /// change what any individual simulation sees or computes -- it only
    /// changes how many [`LeafEvaluator`] calls this makes.
    ///
    /// # Panics
    ///
    /// Debug builds assert `candidates` holds no repeated index: two
    /// simulations forced to the *same* root child would no longer have
    /// disjoint subtrees (the second would read statistics the first just
    /// wrote), which is exactly the sharing this batch's lack of virtual loss
    /// depends on not happening. `run_gumbel_round`'s own candidate sets are
    /// always built without duplicates, so this should never fire; if a
    /// future change ever batches *across* `sims_per_candidate` repeats of
    /// the *same* candidate instead of just across live candidates, virtual
    /// loss becomes necessary and this invariant stops holding by
    /// construction.
    pub(super) fn run_batch(
        &mut self,
        nodes: &mut Vec<Node>,
        rs: &Ruleset,
        root_children: &[(Move, usize)],
        candidates: &[usize],
        c_puct: f32,
        c_base: Option<f32>,
    ) {
        debug_assert!(
            {
                let mut seen = [false; MAX_PITS_PER_SIDE];
                candidates
                    .iter()
                    .all(|&c| !std::mem::replace(&mut seen[c], true))
            },
            "run_batch's candidates must not repeat: a batch shares only the \
             root, and every simulation in it skips best_child there, so \
             disjoint subtrees (and no virtual loss) depend on each live \
             candidate appearing at most once per batch"
        );

        let selection = Selection::Puct { c_puct, c_base };
        let mut descents: Vec<Descent> = Vec::with_capacity(candidates.len());
        for &cand in candidates {
            let path = self.take_path_buf();
            let root_child = root_children[cand].1;
            descents.push(descend_with(
                nodes,
                rs,
                selection,
                Some(root_child),
                path,
                self.node_cap,
            ));
        }

        let eval_items: Vec<(Position, MoveList)> = descents
            .iter()
            .filter_map(|d| match &d.leaf {
                DescentLeaf::Eval(pos, legal) => Some((*pos, *legal)),
                DescentLeaf::Terminal(_) | DescentLeaf::CappedMean(_) => None,
            })
            .collect();
        let mut eval_results = self.evaluator.evaluate_batch(rs, &eval_items).into_iter();

        for descent in descents {
            let leaf_eval = match &descent.leaf {
                DescentLeaf::Terminal(_) | DescentLeaf::CappedMean(_) => None,
                DescentLeaf::Eval(..) => Some(eval_results.next().expect(
                    "evaluate_batch must return exactly one LeafEval per input item, in order",
                )),
            };
            let (_, path) = finish_simulation(
                nodes,
                rs,
                descent,
                leaf_eval,
                self.node_cap,
                &self.history,
                self.repetition_draw,
            );
            self.return_path_buf(path);
        }
    }
}

/// One simulation's root-to-leaf descent, collected without evaluating or
/// backpropagating so several can be gathered into a batch before either
/// happens (roadmap 1.2, `docs/plans/search-speed.md` §4.2). Performs no
/// evaluation and no backpropagation itself: [`finish_simulation`] does both,
/// once the leaf's value (from [`LeafEvaluator::evaluate`] or
/// [`LeafEvaluator::evaluate_batch`], for a leaf that needs evaluating) is
/// known.
pub(super) struct Descent {
    /// Root-to-leaf path of node indices, in descent order (root first).
    path: Vec<usize>,
    /// The leaf reached: `path`'s last entry. Kept alongside `path` (instead
    /// of read back from it) because [`DescentLeaf::Eval`] already needs to
    /// borrow this exact node's own `pos`/legal moves, computed once here
    /// rather than re-read from `nodes[*path.last()]` later.
    leaf_idx: usize,
    /// What was found at the leaf.
    pub(super) leaf: DescentLeaf,
}

/// What [`descend_with`] found at the end of one descent.
pub(super) enum DescentLeaf {
    /// The leaf was already terminal: its value, from the terminal
    /// position's own point of view (`pos.side()` at that node).
    Terminal(f32),
    /// The leaf is unexpanded, past the node cap, and has already been
    /// visited at least once (roadmap 4.2): its own already-known mean
    /// value (`value_sum / visits`, the same convention as `Terminal`'s
    /// value and every other backpropagated value in this engine), backed
    /// up without calling [`LeafEvaluator::evaluate`] again. Once a leaf is
    /// past the cap it never expands (the arena only grows, so "past the
    /// cap" never reverts to "within it" for the same node), so every
    /// revisit past the first would otherwise re-run a full evaluator call
    /// (a network, for any evaluator that is not free like
    /// [`super::UniformRollout`]) for a value this engine already has an
    /// estimate of.
    CappedMean(f32),
    /// The leaf is unexpanded and needs evaluation: its position and legal
    /// moves, exactly what [`LeafEvaluator::evaluate`]/`evaluate_batch`
    /// expect.
    Eval(Position, MoveList),
}

/// Descends from the root to a terminal or unexpanded node using
/// `selection`'s formula (`forced_root_child`, when set, overrides only the
/// very first step, same convention [`MctsSearcher::simulate_with`] already
/// documents), filling and returning `path` as the visited node indices.
/// Performs no evaluation and no backpropagation: see [`finish_simulation`]
/// for the rest of what a full simulation does.
///
/// `path` is caller-supplied (instead of allocated here) so a caller with
/// several outstanding descents at once (roadmap 1.2's batch collection,
/// [`MctsSearcher::run_batch`]) can hand each one its own buffer -- typically
/// pulled from [`MctsSearcher::descent_path_pool`] via
/// [`MctsSearcher::take_path_buf`] -- without every descent allocating
/// afresh. It is cleared here regardless of what it held on entry.
///
/// `node_cap` (the same cap [`expand_within_cap`] enforces) lets this avoid
/// a wasted [`LeafEvaluator::evaluate`] call on a leaf it already knows
/// [`expand_within_cap`] will refuse to expand: an unexpanded, non-root leaf
/// with at least one visit already, reached again once the arena is past
/// `node_cap`, backs up its own stored mean instead
/// ([`DescentLeaf::CappedMean`]'s own doc comment).
pub(super) fn descend_with(
    nodes: &[Node],
    rs: &Ruleset,
    selection: Selection,
    forced_root_child: Option<usize>,
    mut path: Vec<usize>,
    node_cap: usize,
) -> Descent {
    path.clear();
    path.push(0usize);
    let mut current = 0usize;

    let leaf = loop {
        if let Some(margin) = nodes[current].terminal {
            break DescentLeaf::Terminal(margin_value(rs, &nodes[current].pos, margin));
        }
        if !nodes[current].is_expanded() {
            let node = &nodes[current];
            let pos = node.pos;
            let legal = pos.legal_move_list(rs);
            if current != 0 && node.visits > 0 && nodes.len() + legal.len() > node_cap {
                break DescentLeaf::CappedMean(node.value_sum / node.visits as f32);
            }
            break DescentLeaf::Eval(pos, legal);
        }
        let child = if current == 0 {
            forced_root_child.unwrap_or_else(|| best_child(nodes, current, &selection))
        } else {
            best_child(nodes, current, &selection)
        };
        debug_assert_eq!(
            nodes[child].parent, current as u32,
            "child's parent pointer must match the tree structure"
        );
        current = child;
        path.push(current);
    };

    Descent {
        leaf_idx: current,
        path,
        leaf,
    }
}

/// Normalises `leaf`'s priors over `legal` (falling back to a uniform
/// distribution if they do not sum to something positive,
/// [`LeafEval::priors`]'s own doc comment), in `legal`'s own order. Split out
/// of [`finish_expand`] (roadmap 4.1) so [`MctsSearcher::reevaluate_root`] can
/// reuse the exact same normalisation without also creating new children.
fn normalised_priors(legal: &MoveList, leaf: &LeafEval) -> Vec<f32> {
    let mut priors: Vec<f32> = legal
        .iter()
        .map(|mv| {
            leaf.priors
                .iter()
                .find(|&&(m, _)| m == *mv)
                .map_or(0.0, |&(_, p)| p)
        })
        .collect();
    let total: f32 = priors.iter().sum();
    if total > 0.0 {
        for p in &mut priors {
            *p /= total;
        }
    } else {
        let uniform = 1.0 / legal.len() as f32;
        priors.fill(uniform);
    }
    priors
}

/// Builds `idx`'s children from `leaf`'s priors (normalising them via
/// [`normalised_priors`]) and marks `idx` expanded. Returns the node's own
/// value.
///
/// Shared by [`MctsSearcher::expand`] (the single-leaf path `search` and
/// `search_gumbel`'s own root expansion use) and [`finish_simulation`] (the
/// batched path) so this logic exists in exactly one place.
#[allow(clippy::too_many_arguments)]
fn finish_expand(
    nodes: &mut Vec<Node>,
    idx: usize,
    pos: &Position,
    legal: &MoveList,
    leaf: LeafEval,
    rs: &Ruleset,
    history: &[u64],
    repetition_draw: bool,
) -> f32 {
    let priors = normalised_priors(legal, &leaf);
    // Computed once per expansion, not once per legal move: every child of
    // `idx` shares the exact same same-side ancestor chain
    // (`RepetitionAncestors`'s own doc comment), only the child's own key
    // and kazan sum differ below.
    let ancestors =
        (repetition_draw && !legal.is_empty()).then(|| RepetitionAncestors::new(nodes, idx));
    for (i, mv) in legal.iter().enumerate() {
        let mut child_pos = *pos;
        let _ = child_pos.make_move(rs, *mv);
        let mut child = Node::new(child_pos, idx as u32, *mv, priors[i], rs);
        // ADR 0023 D4: a child whose own position is already a genuine
        // terminal (`child.terminal.is_some()`) keeps that real outcome and
        // its real proof -- the repetition heuristic never overrides the
        // rules engine's own answer. Otherwise, a repeated key is treated as
        // a drawn leaf that is never proven (`proof` stays `None`, already
        // its value here): the MCTS-Solver only ever proves a node from its
        // *children*, and this node never gets any (`terminal.is_some()`
        // stops `descend_with` before expansion is even considered), so a
        // parent can still prove a win through another child but never a
        // loss through this one alone.
        if child.terminal.is_none() {
            if let Some(ancestors) = &ancestors {
                let child_key = child_pos.zobrist();
                let child_sum = kazan_sum(&child_pos);
                if ancestors.is_repetition(history, child_key, child_sum) {
                    child.terminal = Some(0);
                }
            }
        }
        attach_child(nodes, idx, child);
    }
    nodes[idx].proof = combine_children_proof(nodes, idx);
    leaf.value
}

/// Cap-aware wrapper around [`finish_expand`] for a leaf reached mid-search
/// (as opposed to [`MctsSearcher::expand`]'s unconditional root expansion,
/// which must always succeed so the search has at least one candidate move):
/// once the arena has reached `node_cap` [`Node`]s ([`NODE_CAPACITY_CAP`]'s
/// own doc comment covers the policy this implements), a newly reached,
/// non-terminal leaf is left unexpanded and its evaluator value is returned
/// as-is, exactly as if its evaluation result belonged to a leaf that simply
/// never gets to grow a subtree -- later simulations that redescend into it
/// still update its own `visits`/`value_sum` (backpropagation does not
/// distinguish an expanded node from one this stopped short of expanding),
/// so the search keeps refining the root's statistics, it just never grows
/// the tree past this point again. The length check happens before any
/// child is pushed, so the arena's length never exceeds `node_cap` even by
/// the handful of children one expansion would otherwise add.
///
/// `idx == 0` (the root) is exempt from the cap check: reached only through
/// [`MctsSearcher::search`]'s own simulation loop, which -- unlike
/// `search_gumbel`'s explicit, always-unconditional root
/// [`MctsSearcher::expand`] call before any simulation runs -- expands the
/// root through this same cap-checked path on its very first simulation. A
/// search needs the root's own children to report any move at all, so this
/// exempts it exactly the way `search_gumbel`'s separate root expansion call
/// already is; the root only ever adds up to
/// [`tk_core::MAX_PITS_PER_SIDE`] nodes once, so this cannot itself blow the
/// cap by more than that fixed, bounded amount.
///
/// Reserves capacity explicitly (`reserve_exact`, doubling but clamped to
/// `node_cap`) whenever the new children would not fit in what is already
/// reserved, instead of leaving it to [`Vec::push`]'s own default growth:
/// unchecked, that growth doubles the arena's *entire current capacity*
/// regardless of `node_cap`, which for a resumed [`super::GumbelSession`]
/// (whose arena keeps growing call after call, never restarting from a
/// sized reservation the way a fresh [`MctsSearcher::search`] call does) can
/// reserve close to twice `node_cap` worth of memory for a search meant to
/// be bounded to exactly that much.
#[allow(clippy::too_many_arguments)]
fn expand_within_cap(
    nodes: &mut Vec<Node>,
    idx: usize,
    pos: &Position,
    legal: &MoveList,
    leaf: LeafEval,
    rs: &Ruleset,
    node_cap: usize,
    history: &[u64],
    repetition_draw: bool,
) -> f32 {
    if idx != 0 && nodes.len() + legal.len() > node_cap {
        return leaf.value;
    }
    if nodes.len() + legal.len() > nodes.capacity() {
        let capacity = nodes.capacity();
        let target = capacity.saturating_mul(2).min(node_cap);
        nodes.reserve_exact(target.saturating_sub(nodes.len()));
    }
    finish_expand(nodes, idx, pos, legal, leaf, rs, history, repetition_draw)
}

/// Finishes what [`descend_with`] started: expands `descent`'s leaf (if it
/// needed evaluating -- `leaf_eval` must be `Some` in that case, built by the
/// caller from [`LeafEvaluator::evaluate`] or `evaluate_batch`) via
/// [`finish_expand`], then backpropagates the resulting value up
/// `descent.path`. Returns the depth (in plies from the root, saturated to
/// `u8::MAX`) this simulation reached, together with `descent.path` handed
/// back so the caller can return it to a buffer pool instead of dropping it
/// (roadmap 1.2, `docs/plans/search-speed.md` §4.2).
///
/// # Panics
///
/// Panics if `descent.leaf` is [`DescentLeaf::Eval`] and `leaf_eval` is
/// `None`: every eval leaf collected by [`MctsSearcher::run_batch`] or
/// [`MctsSearcher::simulate_with`] must be evaluated before this is called.
#[allow(clippy::too_many_arguments)]
pub(super) fn finish_simulation(
    nodes: &mut Vec<Node>,
    rs: &Ruleset,
    descent: Descent,
    leaf_eval: Option<LeafEval>,
    node_cap: usize,
    history: &[u64],
    repetition_draw: bool,
) -> (u8, Vec<usize>) {
    let Descent {
        path,
        leaf_idx,
        leaf,
    } = descent;

    // A proof can only appear where a node is expanded: a terminal leaf's
    // was already counted when its parent was expanded, and a node's proof
    // is a function of its children's alone. So it climbs from a leaf proven
    // just now, and only as far as each ancestor's proof keeps changing.
    let (leaf_value, mut proof_changed) = match leaf {
        DescentLeaf::Terminal(v) | DescentLeaf::CappedMean(v) => (v, false),
        DescentLeaf::Eval(pos, legal) => {
            let leaf_eval = leaf_eval
                .expect("finish_simulation: an Eval leaf requires a LeafEval to finish it");
            let v = expand_within_cap(
                nodes,
                leaf_idx,
                &pos,
                &legal,
                leaf_eval,
                rs,
                node_cap,
                history,
                repetition_draw,
            );
            (v, nodes[leaf_idx].proof.is_some())
        }
    };

    let mut value = leaf_value;
    for &idx in path.iter().rev() {
        nodes[idx].visits += 1;
        nodes[idx].value_sum += value;
        value = -value;
        if proof_changed && idx != leaf_idx {
            let proof = combine_children_proof(nodes, idx);
            proof_changed = proof != nodes[idx].proof;
            nodes[idx].proof = proof;
        }
    }
    let depth = u8::try_from(path.len() - 1).unwrap_or(u8::MAX);
    (depth, path)
}
