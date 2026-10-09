//! [`MctsSearcher`]: the plain UCT/PUCT search loop (`search`) and the
//! descend/expand/backprop machinery shared with the Gumbel path.

use std::time::Instant;

use tk_core::{Budget, Move, MoveList, Position, Ruleset};

use super::evaluator::{LeafEval, LeafEvaluator};
use super::forest::{Forest, Lane, Room};
use super::node::{
    combine_children_proof, fastest_proven_win, node_children, terminal_value, Arena, Edge, Node,
    RepetitionAncestors, TreeBytes, ARENA_BYTE_CAP, CHECK_EVERY, EDGE_BYTES, NODE_BYTES, NO_CHILD,
    NO_PARENT,
};
use super::options::{MctsOptions, Selection};
use super::parallel::MIN_PARALLEL_PHASE_SIMS;
use crate::repetition::kazan_sum;

/// Picks the edge of `parent` whose child maximises `selection`'s formula and
/// returns its absolute edge index. Ties keep the first edge encountered,
/// i.e. the one from the lowest-indexed move (deterministic). Walks
/// `parent`'s edge run directly ([`Node`]'s own doc comment): this runs once
/// per non-leaf ply of every simulation, the hottest reader of a node's
/// children in the whole engine. A child nobody has visited yet has no node:
/// its statistics are `visits == 0`, `Q == 0` and the edge's own prior,
/// exactly what an unvisited node would hold.
///
/// With `allow_new == false` an edge whose child has no node yet is skipped
/// (the arena has no room to build one, [`descend_with`]); the result is then
/// `None` when no edge qualifies. With `true` the result is always `Some`.
pub(super) fn best_edge(
    arena: &Arena,
    parent: usize,
    selection: &Selection,
    allow_new: bool,
) -> Option<usize> {
    let parent_node = &arena[parent];
    let parent_visits = parent_node.visits as f32;
    debug_assert!(
        parent_node.is_expanded(),
        "best_edge() requires an expanded parent"
    );
    let mut best_idx = None;
    let mut best_score = f32::NEG_INFINITY;
    for e in arena.edge_range(parent) {
        let edge = &arena.edges[e];
        // One lookup of the child's node for both statistics: `Q` from the
        // parent's side (the negation of the child's average value, `0.0`
        // for an unvisited child) and the visit count.
        let (q, child_visits) = match edge.child {
            NO_CHILD if !allow_new => continue,
            NO_CHILD => (0.0, 0.0),
            child => {
                let node = &arena.nodes[child as usize];
                let q = if node.visits > 0 {
                    -(node.value_sum / node.visits as f32)
                } else {
                    0.0
                };
                (q, node.visits as f32)
            }
        };
        let explore = match *selection {
            Selection::Uct { c } => c * ((parent_visits + 1.0).ln() / (child_visits + 1.0)).sqrt(),
            Selection::Puct { c_puct, c_base } => {
                let c = match c_base {
                    Some(c_base) => c_puct + ((1.0 + parent_visits + c_base) / c_base).ln(),
                    None => c_puct,
                };
                c * edge.prior * parent_visits.sqrt() / (1.0 + child_visits)
            }
        };
        let score = q + explore;
        if best_idx.is_none() {
            best_idx = Some(e);
        }
        if score > best_score {
            best_score = score;
            best_idx = Some(e);
        }
    }
    best_idx
}

/// Test helper: the node index of the child [`best_edge`] picks, for an arena
/// whose children are all materialised.
#[cfg(test)]
pub(super) fn best_child(arena: &Arena, parent: usize, selection: &Selection) -> usize {
    let edge = best_edge(arena, parent, selection, true).expect("an unrestricted pick exists");
    arena.edges[edge].child as usize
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
    /// [`run_batch`]'s batched descent collection (roadmap 1.2,
    /// `docs/plans/search-speed.md` §4.2-4.3): a batch needs up to `m` (at
    /// most [`tk_core::MAX_PITS_PER_SIDE`]) of them outstanding at once, one
    /// per live candidate's in-flight descent, unlike
    /// [`MctsSearcher::simulate`]'s single reused `self.path`. The pool
    /// converges to that small size after the first few batches and is
    /// reused for the rest of the search.
    pub(super) descent_path_pool: Vec<Vec<usize>>,
    /// Hard ceiling, in bytes of nodes and edges, on the tree of this
    /// searcher's calls (roadmap 4.2 and 4.8, [`ARENA_BYTE_CAP`]'s own doc
    /// comment): defaults to [`ARENA_BYTE_CAP`], overridable only in tests
    /// ([`MctsSearcher::with_byte_cap_for_test`]) so a test can exercise the
    /// cap-hit policy without an actual 1 GiB tree. Read by
    /// [`super::gumbel`]'s own arena-sizing code too, not just this file's.
    pub(super) byte_cap: usize,
    /// Game key history (`tk_core::Game::history`) for the search in
    /// progress (ADR 0023 D4): the keys of the positions before the search
    /// root that can still recur, oldest first. Set once per top-level call
    /// ([`MctsSearcher::search`]/[`MctsSearcher::search_gumbel_resumable`])
    /// and left untouched by [`MctsSearcher::continue_gumbel_session`], which
    /// resumes the very same root and so the very same history.
    pub(super) history: Vec<u64>,
    /// `rs.repetition_draw` of the search in progress (ADR 0023 D4): `false`
    /// disables the repetition check entirely, reproducing the pre-ADR-0023
    /// tree bit-for-bit (`history` then stays unread).
    pub(super) repetition_draw: bool,
    /// Extra evaluators for [`MctsSearcher::search_gumbel`]'s worker threads
    /// ([`MctsSearcher::with_helpers`]): empty means one thread.
    pub(super) helpers: Vec<E>,
    /// Phases of fewer simulations than this run on the calling thread alone
    /// ([`MIN_PARALLEL_PHASE_SIMS`]'s own doc comment).
    pub(super) min_parallel_phase_sims: u64,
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
            byte_cap: ARENA_BYTE_CAP,
            history: Vec::new(),
            repetition_draw: false,
            helpers: Vec::new(),
            min_parallel_phase_sims: MIN_PARALLEL_PHASE_SIMS,
        }
    }

    /// Gives [`MctsSearcher::search_gumbel`] (and its resumable and
    /// continuing forms) worker threads: the thread count becomes
    /// `1 + helpers.len()`, and each helper evaluator runs on its own worker
    /// thread for the duration of one call, while `self`'s own evaluator
    /// runs on the calling thread. Plain [`MctsSearcher::search`] (UCT/PUCT)
    /// ignores them.
    ///
    /// N threads reproduce one thread bit for bit at fixed nodes whenever the
    /// evaluator's output depends only on `(rs, pos, legal)`: a phase's work
    /// and the node-cap allowance are fixed before any thread starts, each
    /// worker owns only its own candidates' sub-arenas, and the results are
    /// folded in candidate order (`docs/plans/single-game-threads.md` §2.4).
    /// An evaluator with hidden state, such as [`UniformRollout`]'s RNG, does
    /// not have that property above one thread.
    ///
    /// [`UniformRollout`]: super::UniformRollout
    #[must_use]
    pub fn with_helpers(mut self, helpers: Vec<E>) -> Self {
        self.helpers = helpers;
        self
    }

    /// Number of threads a Gumbel search runs on: `1 + helpers`
    /// ([`MctsSearcher::with_helpers`]).
    #[must_use]
    pub fn threads(&self) -> usize {
        1 + self.helpers.len()
    }

    /// Overrides [`MIN_PARALLEL_PHASE_SIMS`], so a test can make even a tiny
    /// phase run on every thread.
    #[cfg(test)]
    pub(super) fn with_min_parallel_phase_sims_for_test(mut self, n: u64) -> Self {
        self.min_parallel_phase_sims = n;
        self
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

    /// Sets how many bytes of nodes and edges one search may hold, per tree
    /// (default `ARENA_BYTE_CAP`, 1 GiB): the memory a search uses beyond
    /// it is the evaluator's, never the tree's. Past the cap the search keeps
    /// running but stops growing its tree (the policy of roadmap 4.2, in
    /// bytes since roadmap 4.8), so a smaller cap changes what a long search
    /// does; below it nothing changes. A gumbel search with
    /// `threads=N` holds one tree per game, not per thread.
    ///
    #[must_use]
    pub fn with_tree_bytes(mut self, bytes: TreeBytes) -> Self {
        self.byte_cap = bytes.get();
        self
    }

    /// Overrides this searcher's byte cap, for tests that exercise what
    /// happens once a search hits it without needing an actual
    /// [`ARENA_BYTE_CAP`]-sized (1 GiB) tree to do it.
    #[cfg(test)]
    pub(super) fn with_byte_cap_for_test(mut self, cap: usize) -> Self {
        self.byte_cap = cap;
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

        let mut nodes = Arena::new(Node::new(*pos, NO_PARENT, rs));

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
        for &(mv, edge) in &root_children {
            let v = nodes.edge_visits(edge);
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
            let mut best_edge_idx = children[0].1;
            let mut best_v: i64 = -1;
            for &(mv, edge) in &children {
                let v = nodes.edge_visits(edge);
                if i64::from(v) > best_v {
                    best_v = i64::from(v);
                    best_mv = mv;
                    best_edge_idx = edge;
                }
            }
            if let Some(i) = fastest_proven_win(&nodes, &children) {
                (best_mv, best_edge_idx) = children[i];
            } else if best_v <= 0 {
                // The best next child has never been visited (the node was
                // just expanded but no simulation has descended past it
                // yet): stop the PV here instead of reporting an
                // arbitrarily-chosen, never-explored continuation.
                break;
            }
            pv.push(best_mv);
            // A proven win may be a child nobody has visited yet: it has no
            // node, and so nothing to follow.
            match nodes.edges[best_edge_idx].child {
                NO_CHILD => break,
                child => current = child as usize,
            }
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

    /// Runs one simulation of the plain search: descends from the root
    /// (`nodes[0]`, the whole tree's root) to a terminal or unexpanded node
    /// using `self.opts.selection`, evaluates it, and backpropagates.
    /// Returns the depth (in plies from the root) reached by this
    /// simulation.
    ///
    /// Exactly [`descend_with`] + [`LeafEvaluator::evaluate`] +
    /// [`finish_simulation`], the same three steps [`run_batch`]
    /// runs across several simulations at once for
    /// [`MctsSearcher::search_gumbel`], there on a sub-arena instead of the
    /// whole tree.
    pub(super) fn simulate(&mut self, nodes: &mut Arena, rs: &Ruleset) -> u8 {
        let selection = self.opts.selection;
        let mut room = Room::plain(nodes.bytes(), self.byte_cap);
        let path = std::mem::take(&mut self.path);
        let descent = descend_with(nodes, rs, selection, path, &mut room, true);
        let leaf_eval = match &descent.leaf {
            DescentLeaf::Terminal(_) | DescentLeaf::CappedMean(_) => None,
            DescentLeaf::Eval(pos, legal) => Some(self.evaluator.evaluate(rs, pos, legal)),
        };
        let ctx = TreeContext {
            history: &self.history,
            repetition_draw: self.repetition_draw,
            outer: None,
            root_is_tree_root: true,
        };
        let finished = finish_simulation(nodes, rs, descent, leaf_eval, &mut room, &ctx);
        // Give the path buffer back so the next call (the common case:
        // `MctsSearcher::search`'s whole simulation loop) does not allocate
        // afresh every time.
        self.path = finished.path;
        finished.depth
    }

    /// Expands the unexpanded, non-terminal node `idx` of the tree-root
    /// arena `nodes`: evaluates it with [`LeafEvaluator::evaluate`],
    /// normalises the priors, and creates one child per legal move. Returns
    /// the node's own value.
    pub(super) fn expand(&mut self, nodes: &mut Arena, idx: usize, rs: &Ruleset) -> f32 {
        let pos = nodes[idx].pos;
        let legal = pos.legal_move_list(rs);
        let leaf = self.evaluator.evaluate(rs, &pos, &legal);
        let ctx = TreeContext {
            history: &self.history,
            repetition_draw: self.repetition_draw,
            outer: None,
            root_is_tree_root: true,
        };
        finish_expand(nodes, idx, &pos, &legal, leaf, rs, &ctx)
    }

    /// Re-evaluates the already-expanded root of `forest` (roadmap 4.1: the
    /// root of a search that reused a subtree of an earlier tree). This root
    /// was expanded from its own position by that earlier search, so its
    /// existing children's priors are already correct for the same
    /// evaluator; re-evaluating happens only because [`Node`] does not itself
    /// store `v_root`, not because the priors were ever wrong. Overwrites the
    /// children's `prior` with the freshly normalised values regardless --
    /// the exact normalisation [`finish_expand`] itself applies, via
    /// [`normalised_priors`], so the result is bit-for-bit what a fresh
    /// expansion would have produced. Does not touch any child's own subtree:
    /// the children already exist and keep every statistic they carried
    /// over. Returns the root's own freshly evaluated value (`v_root`).
    ///
    /// # Panics
    ///
    /// Debug builds assert that the root's existing children, in order, are
    /// exactly `pos.legal_move_list(rs)`, in that same order -- true by
    /// construction for any forest [`super::reuse::retain_forest`] produced
    /// (it discards nothing about a kept node's own children), so a failure
    /// here means the caller handed this a root that was not really
    /// re-rooted onto `pos` by that path.
    pub(super) fn reevaluate_root(&mut self, forest: &mut Forest, rs: &Ruleset) -> f32 {
        let pos = forest.root.pos;
        let legal = pos.legal_move_list(rs);
        let leaf = self.evaluator.evaluate(rs, &pos, &legal);
        let priors = normalised_priors(&legal, &leaf);

        debug_assert_eq!(
            forest.num_children(),
            legal.len(),
            "reevaluate_root: the reused root's own children count must match its legal moves"
        );
        for (i, mv) in legal.iter().enumerate() {
            debug_assert_eq!(
                forest.child_move(i),
                *mv,
                "reevaluate_root: the reused root's children must already be in legal_move_list order"
            );
            forest.subs[i].edge.prior = priors[i];
        }
        leaf.value
    }
}

/// Runs one *batch* of simulations for [`MctsSearcher::search_gumbel`]:
/// one descent per entry of `lanes` -- each into that lane's own
/// sub-arena, starting at its local root -- evaluated in a single
/// [`LeafEvaluator::evaluate_batch`] call of `evaluator` (terminal leaves
/// are filtered out first: they need no evaluation), then backpropagated in
/// `lanes` order (roadmap 1.2, `docs/plans/search-speed.md` §4.3).
///
/// This is exact, not an approximation of the one-leaf-at-a-time loop it
/// replaces: every lane works in its own sub-arena, which no other lane
/// can read or write, and [`descend_with`] itself performs no
/// evaluation, so collecting every descent before resolving any of them
/// (instead of resolving each one immediately) cannot change what any
/// individual simulation sees or computes -- it only changes how many
/// [`LeafEvaluator`] calls this makes.
///
/// A free function over just what it touches (not a method) so that each
/// thread of a parallel phase can run it with its own evaluator and path
/// pool ([`super::parallel`]). Each lane's `room` says how far its sub-arena
/// may still grow; its `root_visits`/`root_value` accumulate what the
/// simulations it ran contribute to the forest root, for the caller to fold
/// in once the phase is over. `ctx.outer` is the forest root's `(key, kazan
/// sum)`, the step beyond a sub-arena's local root that repetition detection
/// needs. `path_pool` supplies and takes back the descents' path buffers
/// ([`MctsSearcher::descent_path_pool`]'s own doc comment).
pub(super) fn run_batch<E: LeafEvaluator>(
    evaluator: &mut E,
    path_pool: &mut Vec<Vec<usize>>,
    rs: &Ruleset,
    ctx: &TreeContext,
    lanes: &mut [Lane],
    c_puct: f32,
    c_base: Option<f32>,
) {
    debug_assert!(
        !ctx.root_is_tree_root,
        "run_batch descends into sub-arenas, never a whole tree"
    );
    let selection = Selection::Puct { c_puct, c_base };
    let mut descents: Vec<Descent> = Vec::with_capacity(lanes.len());
    for lane in lanes.iter_mut() {
        let path = path_pool.pop().unwrap_or_default();
        descents.push(descend_with(
            &mut lane.sub.nodes,
            rs,
            selection,
            path,
            &mut lane.room,
            false,
        ));
    }

    let eval_items: Vec<(Position, MoveList)> = descents
        .iter()
        .filter_map(|d| match &d.leaf {
            DescentLeaf::Eval(pos, legal) => Some((*pos, *legal)),
            DescentLeaf::Terminal(_) | DescentLeaf::CappedMean(_) => None,
        })
        .collect();
    let mut eval_results = evaluator.evaluate_batch(rs, &eval_items).into_iter();

    for (descent, lane) in descents.into_iter().zip(lanes.iter_mut()) {
        let leaf_eval = match &descent.leaf {
            DescentLeaf::Terminal(_) | DescentLeaf::CappedMean(_) => None,
            DescentLeaf::Eval(..) => Some(eval_results.next().expect(
                "evaluate_batch must return exactly one LeafEval per input item, in order",
            )),
        };
        let finished = finish_simulation(
            &mut lane.sub.nodes,
            rs,
            descent,
            leaf_eval,
            &mut lane.room,
            ctx,
        );
        lane.root_visits += 1;
        lane.root_value += finished.root_value;
        path_pool.push(finished.path);
    }
}

/// What every expansion and backpropagation needs to know about where in a
/// tree its arena sits.
pub(super) struct TreeContext<'a> {
    /// Game key history (`tk_core::Game::history`), oldest first (ADR 0023
    /// D4).
    pub(super) history: &'a [u64],
    /// `rs.repetition_draw`: `false` disables the repetition check.
    pub(super) repetition_draw: bool,
    /// For a sub-arena, the forest root's `(zobrist key, kazan sum)`: the
    /// step beyond the arena's local root ([`RepetitionAncestors::new`]).
    /// `None` for an arena whose index `0` is the whole tree's root.
    pub(super) outer: Option<(u64, u16)>,
    /// Whether the arena's index `0` is the whole tree's root (a plain
    /// search) rather than a sub-arena's root child: the tree root is exempt
    /// from the byte cap (a search needs its children to report any move at
    /// all), a root child is not.
    pub(super) root_is_tree_root: bool,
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
    /// The leaf is unexpanded, past the byte cap, and has already been
    /// visited at least once (roadmap 4.2): its own already-known mean
    /// value (`value_sum / visits`, the same convention as `Terminal`'s
    /// value and every other backpropagated value in this engine), backed
    /// up without calling [`LeafEvaluator::evaluate`] again. Once a leaf is
    /// past the cap it never expands (an arena only grows, so "past the
    /// cap" never reverts to "within it" for the same node), so every
    /// revisit past the first would otherwise re-run a full evaluator call
    /// (a network, for any evaluator that is not free like
    /// [`super::UniformRollout`]) for a value this engine already has an
    /// estimate of. Also the end of a descent through an expanded node whose
    /// every child still lacks a node when the cap leaves no room for one
    /// (roadmap 4.8): the node's own mean is backed up instead.
    CappedMean(f32),
    /// The leaf is unexpanded and needs evaluation: its position and legal
    /// moves, exactly what [`LeafEvaluator::evaluate`]/`evaluate_batch`
    /// expect.
    Eval(Position, MoveList),
}

/// Descends from the arena's local root (`nodes[0]`) to a terminal or
/// unexpanded node using `selection`'s formula, filling and returning `path`
/// as the visited node indices. Performs no evaluation and no
/// backpropagation: see [`finish_simulation`] for the rest of what a full
/// simulation does.
///
/// Descending into a child nobody has visited yet builds its [`Node`]
/// ([`Arena::materialise`], roadmap 4.8): the only mutation a descent makes,
/// and one that touches nothing but its own arena (so lanes of a batch stay
/// independent). It reserves room for it through `room` first.
///
/// `path` is caller-supplied (instead of allocated here) so a caller with
/// several outstanding descents at once (roadmap 1.2's batch collection,
/// [`run_batch`]) can hand each one its own buffer -- typically
/// pulled from [`MctsSearcher::descent_path_pool`] -- without every descent
/// allocating afresh. It is cleared here regardless of what it held on
/// entry.
///
/// `room.limit()` (the most bytes the arena may reach) lets this avoid a
/// wasted [`LeafEvaluator::evaluate`] call on a leaf it already knows
/// [`expand_within_cap`] will refuse to expand: an unexpanded leaf with at
/// least one visit already, reached again once its edges would pass the
/// limit, backs up its own stored mean instead ([`DescentLeaf::CappedMean`]'s
/// own doc comment). When even one more node would pass it, selection skips
/// the children that have none; if every child is such, the expanded node
/// itself ends the descent with its own mean. The arena's local root is
/// exempt from all of this only when it is the whole tree's root
/// (`root_is_tree_root`).
pub(super) fn descend_with(
    nodes: &mut Arena,
    rs: &Ruleset,
    selection: Selection,
    mut path: Vec<usize>,
    room: &mut Room,
    root_is_tree_root: bool,
) -> Descent {
    path.clear();
    path.push(0usize);
    let mut current = 0usize;

    let leaf = loop {
        if let Some(margin) = nodes[current].terminal {
            break DescentLeaf::Terminal(terminal_value(&nodes[current].pos, margin));
        }
        let exempt = root_is_tree_root && current == 0;
        if !nodes[current].is_expanded() {
            let node = &nodes[current];
            let pos = node.pos;
            let legal = pos.legal_move_list(rs);
            if !exempt && node.visits > 0 && nodes.bytes() + legal.len() * EDGE_BYTES > room.limit()
            {
                break DescentLeaf::CappedMean(node.value_sum / node.visits as f32);
            }
            break DescentLeaf::Eval(pos, legal);
        }
        let allow_new = exempt || nodes.bytes() + NODE_BYTES <= room.limit();
        let Some(edge) = best_edge(nodes, current, &selection, allow_new) else {
            let node = &nodes[current];
            let mean = if node.visits > 0 {
                node.value_sum / node.visits as f32
            } else {
                0.0
            };
            break DescentLeaf::CappedMean(mean);
        };
        let child = if nodes.edges[edge].child == NO_CHILD {
            room.claim(nodes.bytes() + NODE_BYTES, exempt);
            nodes.materialise(current, edge, rs)
        } else {
            nodes.edges[edge].child as usize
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

/// Builds `idx`'s children as edges from `leaf`'s priors (normalising them
/// via [`normalised_priors`]) and marks `idx` expanded. Returns the node's
/// own value. No child node is built here ([`Node`]'s own doc comment): each
/// edge carries what [`Node::new`] used to compute for its child -- the
/// terminal margin and the creation-time proof, from applying the move.
///
/// Shared by [`MctsSearcher::expand`] (the single-leaf path `search` and
/// `search_gumbel`'s own root expansion use) and [`finish_simulation`] (the
/// batched path) so this logic exists in exactly one place.
fn finish_expand(
    nodes: &mut Arena,
    idx: usize,
    pos: &Position,
    legal: &MoveList,
    leaf: LeafEval,
    rs: &Ruleset,
    ctx: &TreeContext,
) -> f32 {
    let priors = normalised_priors(legal, &leaf);
    // Computed once per expansion, not once per legal move: every child of
    // `idx` shares the exact same same-side ancestor chain
    // (`RepetitionAncestors`'s own doc comment), only the child's own key
    // and kazan sum differ below.
    let ancestors = (ctx.repetition_draw && !legal.is_empty())
        .then(|| RepetitionAncestors::new(nodes, idx, ctx.outer));
    for (i, mv) in legal.iter().enumerate() {
        let mut child_pos = *pos;
        let _ = child_pos.make_move(rs, *mv);
        let mut edge = Edge::for_child(&child_pos, *mv, priors[i], rs);
        // ADR 0023 D4: a child whose own position is already a genuine
        // terminal (`edge.terminal().is_some()`) keeps that real outcome and
        // its real proof -- the repetition heuristic never overrides the
        // rules engine's own answer. Otherwise, a repeated key is treated as
        // a drawn leaf that is never proven (`proof` stays `None`, already
        // its value here): the MCTS-Solver only ever proves a node from its
        // *children*, and this node never gets any (`terminal.is_some()`
        // stops `descend_with` before expansion is even considered), so a
        // parent can still prove a win through another child but never a
        // loss through this one alone.
        if edge.terminal().is_none() {
            if let Some(ancestors) = &ancestors {
                let child_key = child_pos.zobrist();
                let child_sum = kazan_sum(&child_pos);
                if ancestors.is_repetition(ctx.history, child_key, child_sum) {
                    edge.set_repetition_draw();
                }
            }
        }
        nodes.push_edge(idx, edge);
    }
    nodes[idx].proof = combine_children_proof(nodes, idx);
    leaf.value
}

/// Cap-aware wrapper around [`finish_expand`] for a leaf reached mid-search
/// (as opposed to [`MctsSearcher::expand`]'s unconditional root expansion,
/// which must always succeed so the search has at least one candidate move):
/// once the arena has reached the most bytes `room` allows
/// ([`ARENA_BYTE_CAP`]'s own doc comment covers the policy this
/// implements), a newly reached, non-terminal leaf is left unexpanded and its
/// evaluator value is returned as-is, exactly as if its evaluation result
/// belonged to a leaf that simply never gets to grow a subtree -- later
/// simulations that redescend into it still update its own
/// `visits`/`value_sum` (backpropagation does not distinguish an expanded
/// node from one this stopped short of expanding), so the search keeps
/// refining the root's statistics, it just never grows the tree past this
/// point again. The check happens before any edge is pushed, so the arena
/// never exceeds the limit even by the handful of edges one expansion would
/// otherwise add.
///
/// The arena's local root is exempt from the cap check when it is the whole
/// tree's root (`ctx.root_is_tree_root`): reached only through
/// [`MctsSearcher::search`]'s own simulation loop, which -- unlike
/// `search_gumbel`'s explicit, always-unconditional root
/// [`MctsSearcher::expand`] call before any simulation runs -- expands the
/// root through this same cap-checked path on its very first simulation. A
/// search needs the root's own children to report any move at all, so this
/// exempts it exactly the way `search_gumbel`'s separate root expansion call
/// already is; the root only ever adds up to
/// [`tk_core::MAX_PITS_PER_SIDE`] edges (and, in `descend_with`, as many
/// nodes) once, so this cannot itself blow the cap by more than that fixed,
/// bounded amount.
///
/// Claims budget explicitly ([`Room::claim`]: doubling the budget, clamped to
/// what the arena may still claim) whenever the new edges would not fit in
/// what it already holds.
#[allow(clippy::too_many_arguments)]
fn expand_within_cap(
    nodes: &mut Arena,
    idx: usize,
    pos: &Position,
    legal: &MoveList,
    leaf: LeafEval,
    rs: &Ruleset,
    room: &mut Room,
    ctx: &TreeContext,
) -> f32 {
    let need = nodes.bytes() + legal.len() * EDGE_BYTES;
    let exempt = ctx.root_is_tree_root && idx == 0;
    if !exempt && need > room.limit() {
        return leaf.value;
    }
    room.claim(need, exempt);
    finish_expand(nodes, idx, pos, legal, leaf, rs, ctx)
}

/// What [`finish_simulation`] hands back.
pub(super) struct Finished {
    /// Depth (in plies from the arena's local root, saturated to `u8::MAX`)
    /// this simulation reached.
    pub(super) depth: u8,
    /// The descent's path buffer, for the caller to pool instead of drop
    /// (roadmap 1.2, `docs/plans/search-speed.md` §4.2).
    pub(super) path: Vec<usize>,
    /// The value the simulation backs up to the *parent* of the arena's
    /// local root, from that parent's point of view: for a sub-arena, what
    /// this simulation adds to the forest root's `value_sum`.
    pub(super) root_value: f32,
}

/// Finishes what [`descend_with`] started: expands `descent`'s leaf (if it
/// needed evaluating -- `leaf_eval` must be `Some` in that case, built by the
/// caller from [`LeafEvaluator::evaluate`] or `evaluate_batch`) via
/// [`expand_within_cap`], then backpropagates the resulting value up
/// `descent.path`.
///
/// # Panics
///
/// Panics if `descent.leaf` is [`DescentLeaf::Eval`] and `leaf_eval` is
/// `None`: every eval leaf collected by [`run_batch`] or
/// [`MctsSearcher::simulate`] must be evaluated before this is called.
pub(super) fn finish_simulation(
    nodes: &mut Arena,
    rs: &Ruleset,
    descent: Descent,
    leaf_eval: Option<LeafEval>,
    room: &mut Room,
    ctx: &TreeContext,
) -> Finished {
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
            let v = expand_within_cap(nodes, leaf_idx, &pos, &legal, leaf_eval, rs, room, ctx);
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
    Finished {
        depth,
        path,
        root_value: value,
    }
}
