//! Generic Monte-Carlo tree search engine (`PROJECT_BRIEF.md` §5 Fase 5,
//! ADR 0016 D1-D2).
//!
//! The tree is a plain [`Vec`] arena of nodes addressed by index: no
//! `Rc`/`RefCell`, no `unsafe`. Each node owns a full [`Position`] (33 bytes,
//! `Copy`, ADR 0003) instead of sharing one mutated in place with
//! `make_move`/`unmake_move`, because MCTS explores a tree, not a single
//! line.
//!
//! What a leaf evaluates to (policy priors and a value) is abstracted behind
//! [`LeafEvaluator`], so the same engine drives both the network-free
//! baseline ([`UniformRollout`] + [`Selection::Uct`]) and, from a later
//! phase step, a network-backed evaluator with [`Selection::Puct`].

use std::time::Instant;

use tk_core::{Budget, Color, Move, MoveList, Outcome, Position, Ruleset};

/// What a leaf evaluator returns for one non-terminal, newly expanded node.
pub struct LeafEval {
    /// Priors over the moves of the `legal` list passed to
    /// [`LeafEvaluator::evaluate`]. Not required to be normalised: the tree
    /// normalises them (falling back to a uniform distribution if the sum is
    /// not positive).
    pub priors: Vec<(Move, f32)>,
    /// Value of the position in `[-1, 1]`, from the point of view of the side
    /// to move (positive is good for the mover), same sign convention as
    /// [`tk_eval::evaluate`] and ADR 0016 D2.
    pub value: f32,
}

/// Anything that can evaluate a freshly expanded leaf: policy priors over its
/// legal moves, and a scalar value.
pub trait LeafEvaluator {
    /// Evaluates `pos`, whose legal moves are `legal` (already computed by
    /// the tree, passed in so evaluators that need it do not recompute it).
    fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval;
}

/// A minimal xorshift64 generator, private to this module.
///
/// Duplicated instead of shared with `tk_agents::rng`: `tk-search` cannot
/// depend on `tk-agents`, which already depends on `tk-search` (ADR 0016
/// D2). A 64-bit generator good enough for tie-breaking and rollout move
/// choice is a handful of lines, not worth centralising in `tk-core`.
struct Xorshift64(u64);

impl Xorshift64 {
    /// Seeds the generator. Zero is not a valid xorshift64 state (it would
    /// stay zero forever), so it is remapped to a fixed non-zero constant.
    fn new(seed: u64) -> Self {
        Xorshift64(if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        })
    }

    /// The next pseudo-random `u64`.
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// A uniform value in `0..n`.
    ///
    /// # Panics
    ///
    /// Panics (in debug builds) if `n` is zero.
    fn below(&mut self, n: u32) -> u32 {
        debug_assert!(n > 0, "below() requires a positive bound");
        (((self.next_u64() >> 32) * u64::from(n)) >> 32) as u32
    }
}

/// Converts a terminal [`Outcome`] reached at `pos` into a value in
/// `[-1, 1]` from the point of view of `pos.side()`.
fn outcome_value(rs: &Ruleset, pos: &Position, outcome: &Outcome) -> f32 {
    let raw = outcome.margin();
    let for_mover = if pos.side() == Color::White {
        raw
    } else {
        -raw
    };
    f32::from(for_mover) / f32::from(rs.total_stones())
}

/// The baseline leaf evaluator (ADR 0016 D2): uniform priors over the legal
/// moves, and a value taken from a uniformly random rollout to a terminal
/// position.
pub struct UniformRollout {
    rng: Xorshift64,
}

impl UniformRollout {
    /// Creates a rollout evaluator seeded with `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        UniformRollout {
            rng: Xorshift64::new(seed),
        }
    }
}

impl LeafEvaluator for UniformRollout {
    fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval {
        debug_assert!(!legal.is_empty(), "evaluate() requires a legal move");
        let uniform = 1.0 / legal.len() as f32;
        let priors = legal.iter().map(|&mv| (mv, uniform)).collect();

        let mut sim = *pos;
        let outcome = loop {
            if let Some(outcome) = sim.is_terminal(rs) {
                break outcome;
            }
            let moves = sim.legal_move_list(rs);
            debug_assert!(
                !moves.is_empty(),
                "a non-terminal position has a legal move"
            );
            let idx = self.rng.below(moves.len() as u32) as usize;
            let mv = moves.as_slice()[idx];
            let _ = sim.make_move(rs, mv);
        };
        // The sign convention uses `pos` (before the rollout), not `sim`
        // (the terminal position reached): the value is reported from the
        // point of view of whoever was to move at the leaf being evaluated.
        let value = outcome_value(rs, pos, &outcome);
        LeafEval { priors, value }
    }
}

/// How a node picks the child to descend into (ADR 0016 D2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Selection {
    /// Classic UCT: `Q + c * sqrt(ln(N_parent + 1) / (n_child + 1))`. Used by
    /// the network-free baseline agent.
    Uct {
        /// Exploration constant.
        c: f32,
    },
    /// AlphaZero's PUCT: `Q + c_puct * P(s, a) * sqrt(N_parent) / (1 +
    /// n_child)`. Not wired to any real caller yet (that is a later phase
    /// step); the formula itself is implemented so the engine already
    /// supports both variants.
    Puct {
        /// Exploration constant.
        c_puct: f32,
    },
}

/// One node of the search tree.
struct Node {
    /// Position this node stands for.
    pos: Position,
    /// Parent node index, `None` for the root. Read back only to check tree
    /// consistency in debug builds (see [`MctsSearcher::simulate`]).
    parent: Option<usize>,
    /// `(move, child index)` pairs, in the order [`Position::legal_move_list`]
    /// produced them. Empty until the node is expanded.
    children: Vec<(Move, usize)>,
    /// Number of times this node has been part of a simulation's path.
    visits: u32,
    /// Sum of backpropagated values, from this node's own point of view
    /// (`pos.side()`).
    value_sum: f32,
    /// Prior probability assigned by the parent's evaluation; `1.0` for the
    /// root.
    prior: f32,
    /// Whether [`Node::children`] has been populated.
    expanded: bool,
    /// The outcome if this position is terminal, computed once at creation.
    terminal: Option<Outcome>,
}

impl Node {
    fn new(pos: Position, parent: Option<usize>, prior: f32, rs: &Ruleset) -> Self {
        let terminal = pos.is_terminal(rs);
        Node {
            pos,
            parent,
            children: Vec::new(),
            visits: 0,
            value_sum: 0.0,
            prior,
            expanded: false,
            terminal,
        }
    }
}

/// `Q` of `child`, as seen from its parent: the negation of `child`'s own
/// average value (negamax), or `0.0` for an unvisited child.
fn q_from_parent(nodes: &[Node], child: usize) -> f32 {
    let node = &nodes[child];
    if node.visits > 0 {
        -(node.value_sum / node.visits as f32)
    } else {
        0.0
    }
}

/// Picks the child of `parent` that maximises `selection`'s formula. Ties
/// keep the first child encountered, i.e. the one from the lowest-indexed
/// move (deterministic).
fn best_child(nodes: &[Node], parent: usize, selection: &Selection) -> usize {
    let parent_visits = nodes[parent].visits as f32;
    debug_assert!(
        !nodes[parent].children.is_empty(),
        "best_child() requires an expanded parent"
    );
    let mut best_idx = nodes[parent].children[0].1;
    let mut best_score = f32::NEG_INFINITY;
    for &(_, child) in &nodes[parent].children {
        let q = q_from_parent(nodes, child);
        let child_visits = nodes[child].visits as f32;
        let explore = match *selection {
            Selection::Uct { c } => c * ((parent_visits + 1.0).ln() / (child_visits + 1.0)).sqrt(),
            Selection::Puct { c_puct } => {
                c_puct * nodes[child].prior * parent_visits.sqrt() / (1.0 + child_visits)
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

/// Options for [`MctsSearcher`].
#[derive(Debug, Clone, Copy)]
pub struct MctsOptions {
    /// Node-selection formula.
    pub selection: Selection,
    /// Number of simulations to run per [`MctsSearcher::search`] call when
    /// the caller's [`tk_core::Budget`] does not itself bound the search
    /// (i.e. [`tk_core::Budget::UNLIMITED`], or a depth-only budget, which
    /// MCTS ignores). A [`tk_core::Budget::nodes`] budget overrides this
    /// value outright (it is not merely a ceiling on it) and a
    /// [`tk_core::Budget::time`] budget makes the search run until the clock
    /// runs out instead, both regardless of `simulations`.
    pub simulations: u32,
}

/// What [`MctsSearcher::search`] reports.
#[derive(Debug, Clone, PartialEq)]
pub struct MctsReport {
    /// The move with the most visits at the root (ties keep the lowest move
    /// index).
    pub best_move: Move,
    /// Root value (`Q`), from `pos.side()`'s point of view.
    pub root_value: f32,
    /// Visit count of every root move, in [`Position::legal_move_list`]
    /// order.
    pub visits: Vec<(Move, u32)>,
    /// Principal variation: follows the most-visited child from the root,
    /// stopping at an unexpanded or terminal node, capped at 32 plies.
    pub pv: Vec<Move>,
    /// Simulations actually run.
    pub nodes: u64,
    /// Deepest tree level reached by any single simulation, saturated to
    /// `u8::MAX`.
    pub depth: u8,
}

/// Number of simulations between two wall-clock checks against
/// [`tk_core::Budget::time`].
const CHECK_EVERY: u32 = 32;

/// Upper bound on the node-arena capacity preallocated by
/// [`MctsSearcher::search`] from its simulation-count estimate. A time-only
/// budget has no node cap short of `u32::MAX` (see `search`'s `effective`
/// computation), so the estimate is capped here to a generous-but-bounded
/// figure instead of eagerly reserving gigabytes; beyond this the arena
/// still grows correctly, just with [`Vec`]'s normal amortised doubling.
const NODE_CAPACITY_CAP: usize = 100_000;

/// Generic MCTS/PUCT engine over a [`LeafEvaluator`] (ADR 0016 D1-D2).
pub struct MctsSearcher<E: LeafEvaluator> {
    evaluator: E,
    opts: MctsOptions,
    /// Scratch buffer for the root-to-leaf path of the simulation in
    /// progress, reused across simulations to avoid a `Vec` allocation per
    /// call to [`MctsSearcher::simulate`].
    path: Vec<usize>,
}

impl<E: LeafEvaluator> MctsSearcher<E> {
    /// Creates a searcher with `evaluator` and `opts`.
    #[must_use]
    pub fn new(evaluator: E, opts: MctsOptions) -> Self {
        MctsSearcher {
            evaluator,
            opts,
            path: Vec::new(),
        }
    }

    /// Runs simulations from `pos` and returns the resulting statistics.
    ///
    /// `budget.depth` is deliberately ignored: MCTS depth is emergent, not a
    /// search parameter.
    ///
    /// # Panics
    ///
    /// Debug builds assert that `pos` is not already terminal: the caller
    /// (an [`tk_core::Agent`] implementation) guarantees this by contract.
    pub fn search(&mut self, pos: &Position, rs: &Ruleset, budget: Budget) -> MctsReport {
        debug_assert!(
            pos.is_terminal(rs).is_none(),
            "MctsSearcher::search called on a terminal position"
        );

        // `budget.nodes` is a hard cap that stands on its own (does not
        // shrink towards `opts.simulations`, only towards `u32::MAX`); a
        // time-only budget has no node cap at all short of `u32::MAX`, since
        // the wall-clock check below is the only thing meant to stop it;
        // only the fully unbounded case (`Budget::UNLIMITED`, or a
        // depth-only budget, which MCTS ignores) falls back to the agent's
        // own `opts.simulations` default. This makes a real-time control
        // like `movetime=1000` actually spend that time (Fase 5 Paso 7
        // acceptance criterion), instead of always returning after exactly
        // `opts.simulations` simulations.
        let effective = match (budget.nodes, budget.time) {
            (Some(n), _) => (n.min(u64::from(u32::MAX)) as u32).max(1),
            (None, Some(_)) => u32::MAX,
            (None, None) => self.opts.simulations.max(1),
        };

        let capacity_hint = (effective as usize)
            .saturating_mul(rs.pits_per_side as usize)
            .clamp(1, NODE_CAPACITY_CAP);
        let mut nodes = Vec::with_capacity(capacity_hint);
        nodes.push(Node::new(*pos, None, 1.0, rs));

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

        let root = &nodes[0];
        let mut visits = Vec::with_capacity(root.children.len());
        let mut best_move = Move::NONE;
        let mut best_visits: i64 = -1;
        for &(mv, child) in &root.children {
            let v = nodes[child].visits;
            visits.push((mv, v));
            if i64::from(v) > best_visits {
                best_visits = i64::from(v);
                best_move = mv;
            }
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
            if !node.expanded || node.children.is_empty() {
                break;
            }
            let mut best_mv = node.children[0].0;
            let mut best_child_idx = node.children[0].1;
            let mut best_v: i64 = -1;
            for &(mv, child) in &node.children {
                let v = nodes[child].visits;
                if i64::from(v) > best_v {
                    best_v = i64::from(v);
                    best_mv = mv;
                    best_child_idx = child;
                }
            }
            if best_v <= 0 {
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
    fn simulate(&mut self, nodes: &mut Vec<Node>, rs: &Ruleset) -> u8 {
        self.path.clear();
        self.path.push(0usize);
        let mut current = 0usize;
        let mut depth: u8 = 0;

        let leaf_value = loop {
            if let Some(outcome) = nodes[current].terminal {
                break outcome_value(rs, &nodes[current].pos, &outcome);
            }
            if !nodes[current].expanded {
                break self.expand(nodes, current, rs);
            }
            let child = best_child(nodes, current, &self.opts.selection);
            debug_assert_eq!(
                nodes[child].parent,
                Some(current),
                "child's parent pointer must match the tree structure"
            );
            current = child;
            self.path.push(current);
            depth = depth.saturating_add(1);
        };

        let mut value = leaf_value;
        for &idx in self.path.iter().rev() {
            nodes[idx].visits += 1;
            nodes[idx].value_sum += value;
            value = -value;
        }
        depth
    }

    /// Expands the unexpanded, non-terminal node `idx`: evaluates it with
    /// [`LeafEvaluator::evaluate`], normalises the priors, and creates one
    /// child per legal move. Returns the node's own value.
    fn expand(&mut self, nodes: &mut Vec<Node>, idx: usize, rs: &Ruleset) -> f32 {
        let pos = nodes[idx].pos;
        let legal = pos.legal_move_list(rs);
        let leaf = self.evaluator.evaluate(rs, &pos, &legal);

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

        for (i, mv) in legal.iter().enumerate() {
            let mut child_pos = pos;
            let _ = child_pos.make_move(rs, *mv);
            let child = Node::new(child_pos, Some(idx), priors[i], rs);
            let child_idx = nodes.len();
            nodes.push(child);
            nodes[idx].children.push((*mv, child_idx));
        }
        nodes[idx].expanded = true;
        leaf.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_core::{Color, Position, Ruleset, Termination};

    fn root_with_two_children(visits: [(u32, f32); 2], parent_visits: u32) -> Vec<Node> {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let mut nodes = vec![Node::new(pos, None, 1.0, &rs)];
        for &(v, value_sum) in &visits {
            let mut child = Node::new(pos, Some(0), 0.5, &rs);
            child.visits = v;
            child.value_sum = value_sum;
            let idx = nodes.len();
            nodes.push(child);
            nodes[0].children.push((Move::new(idx as u8 - 1), idx));
        }
        nodes[0].visits = parent_visits;
        nodes
    }

    #[test]
    fn uct_selects_the_child_with_higher_formula_value() {
        // Child 0: 3 visits, value_sum = 1.5 -> Q_from_parent = -0.5.
        // Child 1: 1 visit, value_sum = -0.2 -> Q_from_parent = 0.2.
        let nodes = root_with_two_children([(3, 1.5), (1, -0.2)], 10);
        let c = 1.0f32;
        let q0 = -(1.5 / 3.0);
        let explore0 = c * ((10.0f32 + 1.0).ln() / (3.0 + 1.0)).sqrt();
        let q1 = -(-0.2 / 1.0);
        let explore1 = c * ((10.0f32 + 1.0).ln() / (1.0 + 1.0)).sqrt();
        let expected = if q0 + explore0 >= q1 + explore1 { 1 } else { 2 };
        let chosen = best_child(&nodes, 0, &Selection::Uct { c });
        assert_eq!(chosen, expected);
        // Sanity: this hand-picked example favours the less-visited child.
        assert_eq!(chosen, 2);
    }

    #[test]
    fn puct_selects_the_child_with_higher_formula_value() {
        // Both children unvisited: PUCT reduces to c_puct * prior *
        // sqrt(N_parent), so the higher-prior child wins.
        let mut nodes = root_with_two_children([(0, 0.0), (0, 0.0)], 4);
        nodes[1].prior = 0.2;
        nodes[2].prior = 0.8;
        let chosen = best_child(&nodes, 0, &Selection::Puct { c_puct: 1.0 });
        assert_eq!(chosen, 2);
    }

    #[test]
    fn puct_needs_the_q_term_to_predict_the_winner_when_visited() {
        // Both children visited, so the exploration term alone (prior *
        // sqrt(N_parent) / (1 + n_child)) is not the whole story: this case
        // is built so that term alone favours child 2, but the `Q` term
        // (omitted from a buggy implementation) flips the winner to child 1.
        //
        // Child 1: 3 visits, always lost from its own point of view
        // (value_sum = -3.0) -> Q_from_parent = -(-3.0 / 3.0) = 1.0, low
        // prior (0.2).
        // Child 2: 3 visits, mildly good from its own point of view
        // (value_sum = 0.6) -> Q_from_parent = -(0.6 / 3.0) = -0.2, high
        // prior (0.6).
        let mut nodes = root_with_two_children([(3, -3.0), (3, 0.6)], 16);
        nodes[1].prior = 0.2;
        nodes[2].prior = 0.6;

        let c_puct = 1.0f32;
        let q1 = 1.0f32;
        let explore1 = c_puct * 0.2 * 16.0f32.sqrt() / (1.0 + 3.0);
        let q2 = -0.2f32;
        let explore2 = c_puct * 0.6 * 16.0f32.sqrt() / (1.0 + 3.0);
        // Exploration term alone favours child 2 (the higher prior); the Q
        // term must be what flips the overall pick to child 1.
        assert!(explore2 > explore1);
        let expected = if q1 + explore1 >= q2 + explore2 { 1 } else { 2 };

        let chosen = best_child(&nodes, 0, &Selection::Puct { c_puct });
        assert_eq!(chosen, expected);
        assert_eq!(chosen, 1);
    }

    #[test]
    fn uniform_rollout_conserves_stones_and_always_terminates() {
        for rs in [
            Ruleset::kazakh(),
            Ruleset::kyrgyz(),
            Ruleset::kozdatu(),
            Ruleset::bestemshi(),
        ] {
            for seed in 0..50u64 {
                let mut rng = Xorshift64::new(seed);
                let mut pos = Position::initial(&rs);
                let mut plies = 0u32;
                loop {
                    if pos.is_terminal(&rs).is_some() {
                        break;
                    }
                    let moves = pos.legal_move_list(&rs);
                    assert!(!moves.is_empty());
                    let idx = rng.below(moves.len() as u32) as usize;
                    let mv = moves.as_slice()[idx];
                    let _ = pos.make_move(&rs, mv);
                    let total: u32 = pos.pits().iter().map(|&p| u32::from(p)).sum::<u32>()
                        + u32::from(pos.kazan(Color::White))
                        + u32::from(pos.kazan(Color::Black));
                    assert_eq!(total, u32::from(rs.total_stones()));
                    plies += 1;
                    assert!(plies < 10_000, "rollout should terminate quickly");
                }
            }
        }

        // Also exercise `UniformRollout::evaluate` itself (the actual
        // production path), not just the hand-rolled loop above.
        for rs in [
            Ruleset::kazakh(),
            Ruleset::kyrgyz(),
            Ruleset::kozdatu(),
            Ruleset::bestemshi(),
        ] {
            let pos = Position::initial(&rs);
            let legal = pos.legal_move_list(&rs);
            for seed in 0..50u64 {
                let mut eval = UniformRollout::new(seed);
                let leaf = eval.evaluate(&rs, &pos, &legal);
                assert!((-1.0..=1.0).contains(&leaf.value));
                assert_eq!(leaf.priors.len(), legal.len());
            }
        }
    }

    #[test]
    fn searcher_always_plays_a_legal_move() {
        let positions = [
            (Ruleset::kazakh(), Position::initial(&Ruleset::kazakh())),
            (Ruleset::kyrgyz(), Position::initial(&Ruleset::kyrgyz())),
            (Ruleset::kozdatu(), Position::initial(&Ruleset::kozdatu())),
            (
                Ruleset::bestemshi(),
                Position::initial(&Ruleset::bestemshi()),
            ),
        ];
        for (rs, pos) in positions {
            let mut searcher = MctsSearcher::new(
                UniformRollout::new(7),
                MctsOptions {
                    selection: Selection::Uct {
                        c: std::f32::consts::SQRT_2,
                    },
                    simulations: 64,
                },
            );
            let report = searcher.search(&pos, &rs, Budget::nodes(64));
            assert!(pos.legal_move_list(&rs).contains(report.best_move));
            for &mv in &report.pv {
                assert!(!mv.is_none());
            }
        }
    }

    #[test]
    fn same_seed_same_position_is_deterministic() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let opts = MctsOptions {
            selection: Selection::Uct {
                c: std::f32::consts::SQRT_2,
            },
            simulations: 200,
        };
        let mut a = MctsSearcher::new(UniformRollout::new(123), opts);
        let mut b = MctsSearcher::new(UniformRollout::new(123), opts);
        let report_a = a.search(&pos, &rs, Budget::nodes(200));
        let report_b = b.search(&pos, &rs, Budget::nodes(200));
        assert_eq!(report_a.best_move, report_b.best_move);
        assert_eq!(report_a.visits, report_b.visits);
    }

    /// Exhaustive minimax over `legal_move_list`/`make_move`/`is_terminal`,
    /// used only to cross-check `MctsSearcher` on tiny positions -- not a
    /// dependency on `tk-tablebase` (ADR 0014 stays untouched by `tk-search`).
    fn exhaustive_value(rs: &Ruleset, pos: &Position) -> f32 {
        if let Some(outcome) = pos.is_terminal(rs) {
            return outcome_value(rs, pos, &outcome);
        }
        let legal = pos.legal_move_list(rs);
        let mut best = f32::NEG_INFINITY;
        for &mv in legal.iter() {
            let mut child = *pos;
            let _ = child.make_move(rs, mv);
            let v = -exhaustive_value(rs, &child);
            if v > best {
                best = v;
            }
        }
        best
    }

    fn exhaustive_best(rs: &Ruleset, pos: &Position) -> (Move, f32) {
        let legal = pos.legal_move_list(rs);
        let mut best_mv = legal.as_slice()[0];
        let mut best_val = f32::NEG_INFINITY;
        for &mv in legal.iter() {
            let mut child = *pos;
            let _ = child.make_move(rs, mv);
            let v = -exhaustive_value(rs, &child);
            if v > best_val {
                best_val = v;
                best_mv = mv;
            }
        }
        (best_mv, best_val)
    }

    #[test]
    fn matches_exhaustive_search_on_a_near_terminal_bestemshi_position() {
        let rs = Ruleset::bestemshi();
        // 3 stones left in play (2 in White's row, 1 in Black's), the rest
        // already banked: a couple of plies from a terminal position, small
        // enough for the exhaustive minimax below to be instant. The two
        // legal moves (White's pits 0 and 1) are *not* interchangeable here
        // (independently cross-checked: Move(0) = +0.04, Move(1) = -0.06),
        // unlike an earlier version of this fixture that put the third
        // stone in pit 7: that made both moves worth exactly the same,
        // which made the assertion below pass even with `backprop`'s sign
        // inverted.
        let mut pits = [0u8; 10];
        pits[0] = 1;
        pits[1] = 1;
        pits[9] = 1;
        let pos = Position::from_parts(&rs, &pits, [23, 24], [0, 0], Color::White, 10);

        let (exp_mv, exp_val) = exhaustive_best(&rs, &pos);

        let mut searcher = MctsSearcher::new(
            UniformRollout::new(1),
            MctsOptions {
                selection: Selection::Uct {
                    c: std::f32::consts::SQRT_2,
                },
                simulations: 3000,
            },
        );
        let report = searcher.search(&pos, &rs, Budget::nodes(3000));

        if report.best_move != exp_mv {
            let mut child = pos;
            let _ = child.make_move(&rs, report.best_move);
            let got_val = -exhaustive_value(&rs, &child);
            assert!(
                (got_val - exp_val).abs() < 1e-4,
                "MCTS move {report:?} disagrees in value with exhaustive optimum \
                 {exp_mv:?} ({exp_val}): got {got_val}"
            );
        }
    }

    #[test]
    fn matches_exhaustive_search_on_a_near_terminal_bestemshi_position_black_to_move() {
        let rs = Ruleset::bestemshi();
        // Mirror image of the fixture above -- rows and kazans swapped, and
        // Black to move instead of White -- so this exercises the
        // `pos.side() == Black` branch of `outcome_value` inside a real
        // search tree (not just the hand-fabricated `Outcome` in
        // `outcome_value_*` below), and a negamax alternation that starts on
        // the black side.
        let mut pits = [0u8; 10];
        pits[4] = 1;
        pits[5] = 1;
        pits[6] = 1;
        let pos = Position::from_parts(&rs, &pits, [24, 23], [0, 0], Color::Black, 10);

        let (exp_mv, exp_val) = exhaustive_best(&rs, &pos);

        let mut searcher = MctsSearcher::new(
            UniformRollout::new(1),
            MctsOptions {
                selection: Selection::Uct {
                    c: std::f32::consts::SQRT_2,
                },
                simulations: 3000,
            },
        );
        let report = searcher.search(&pos, &rs, Budget::nodes(3000));

        if report.best_move != exp_mv {
            let mut child = pos;
            let _ = child.make_move(&rs, report.best_move);
            let got_val = -exhaustive_value(&rs, &child);
            assert!(
                (got_val - exp_val).abs() < 1e-4,
                "MCTS move {report:?} disagrees in value with exhaustive optimum \
                 {exp_mv:?} ({exp_val}): got {got_val}"
            );
        }
    }

    #[test]
    fn outcome_value_is_positive_for_white_when_white_leads_and_white_is_to_move() {
        let rs = Ruleset::bestemshi();
        let pos = Position::from_parts(&rs, &[0u8; 10], [25, 25], [0, 0], Color::White, 0);
        // White leads by 10 stones; `outcome.margin()` is always from
        // White's point of view, and `pos.side() == White` here, so the
        // value should come out positive (good for the mover) and equal to
        // the margin normalised by the total stone count.
        let outcome = Outcome::from_score((30, 20), Termination::Threshold);
        let value = outcome_value(&rs, &pos, &outcome);
        assert!((value - 10.0 / f32::from(rs.total_stones())).abs() < 1e-6);
        assert!(value > 0.0);
    }

    #[test]
    fn outcome_value_flips_sign_for_black_to_move() {
        let rs = Ruleset::bestemshi();
        let pos = Position::from_parts(&rs, &[0u8; 10], [25, 25], [0, 0], Color::Black, 0);
        // Same outcome as above (White still leads by 10), but now it is
        // Black's turn: from the mover's point of view this is bad, so the
        // sign must flip relative to the White-to-move case.
        let outcome = Outcome::from_score((30, 20), Termination::Threshold);
        let value = outcome_value(&rs, &pos, &outcome);
        assert!((value - (-10.0 / f32::from(rs.total_stones()))).abs() < 1e-6);
        assert!(value < 0.0);
    }
}
