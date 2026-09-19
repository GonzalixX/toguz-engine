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

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tk_core::{Budget, Color, Move, MoveList, Outcome, Position, Ruleset, MAX_PITS_PER_SIDE};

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

    /// A sample from the standard Gumbel distribution (`-ln(-ln(U))`, `U`
    /// uniform in `(0, 1)`), used only by [`MctsSearcher::search_gumbel`]'s
    /// root sampling (ADR 0016 addendum "Paso 4"). `U` is clamped away from
    /// the open interval's edges so this never evaluates `ln(0.0)`.
    fn gumbel(&mut self) -> f32 {
        let u = (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64);
        let u = u.clamp(1e-12, 1.0 - 1e-12);
        (-(-u.ln()).ln()) as f32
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

/// Fixed-capacity list of `(move, child node index)` pairs for one
/// [`Node`]'s children: capacity [`tk_core::MAX_PITS_PER_SIDE`] (one child
/// per legal move; the same bound [`tk_core::MoveList`] already assumes for
/// the same reason), stack-allocated instead of a heap-allocated `Vec`.
///
/// This is not tidiness: profiling the arena's timeouts (Fase 6 Paso 2,
/// `mcts::tests::diag_arena_drop_cost`, an `#[ignore]`d one-off diagnostic
/// kept for anyone who needs to re-derive this) found that the *dominant*
/// cost of a `movetime`-bounded search overrunning its
/// [`tk_core::Budget::time`] grace margin was neither the wall-clock check
/// cadence nor the arena `Vec<Node>` reallocating while growing (both
/// investigated and ruled out first, see [`CHECK_EVERY`]'s doc comment) but
/// *dropping* that same arena at the end of the call: with one
/// heap-allocated `Vec` per expanded node (what this field used to be),
/// dropping a real ~850k-node arena (measured: a 1-second `UniformRollout`
/// search on `kazakh`) cost ~16 ms on its own, entirely inside the timed
/// `MctsSearcher::search` call. A node's own children own no heap memory of
/// their own, so `Node` as a whole no longer does either, which makes
/// `Vec<Node>` itself trivial to drop (the standard library skips the
/// per-element destructor pass entirely for a type that does not need
/// dropping) instead of paying for one small `free()` per node.
#[derive(Clone, Copy)]
struct Children {
    entries: [(Move, usize); MAX_PITS_PER_SIDE],
    len: u8,
}

impl Children {
    /// An empty child list.
    fn new() -> Self {
        Children {
            entries: [(Move::NONE, 0); MAX_PITS_PER_SIDE],
            len: 0,
        }
    }

    /// Appends `entry`.
    ///
    /// # Panics
    ///
    /// Debug builds assert the list has not already reached
    /// [`tk_core::MAX_PITS_PER_SIDE`] entries: a node cannot have more
    /// legal moves than that in any ruleset this project supports.
    fn push(&mut self, entry: (Move, usize)) {
        debug_assert!(
            (self.len as usize) < MAX_PITS_PER_SIDE,
            "Children::push overflowed MAX_PITS_PER_SIDE"
        );
        self.entries[self.len as usize] = entry;
        self.len += 1;
    }
}

impl std::ops::Deref for Children {
    type Target = [(Move, usize)];

    fn deref(&self) -> &[(Move, usize)] {
        &self.entries[..self.len as usize]
    }
}

impl<'a> IntoIterator for &'a Children {
    type Item = &'a (Move, usize);
    type IntoIter = std::slice::Iter<'a, (Move, usize)>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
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
    children: Children,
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
            children: Children::new(),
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

/// `completedQ(a)` for a root child, in [`MctsSearcher::search_gumbel`]'s
/// sense (ADR 0016 addendum "Paso 4"): the child's own average value
/// (negated, negamax convention) if it has been visited at least once, or
/// the root's own evaluated value `v_root` if it has never been visited.
/// Deliberately simpler than the Gumbel MuZero paper's `v_mix` (see the ADR
/// addendum for why).
fn completed_q(nodes: &[Node], child: usize, v_root: f32) -> f32 {
    let node = &nodes[child];
    if node.visits > 0 {
        -(node.value_sum / node.visits as f32)
    } else {
        v_root
    }
}

/// Gumbel's monotonic transform, `sigma(q) = (c_visit + max_n) * c_scale *
/// q` (ADR 0016 addendum "Paso 4"), where `max_n` is the maximum visit count
/// among the candidate set the caller is scoring.
fn sigma(q: f32, max_n: u32, c_visit: f32, c_scale: f32) -> f32 {
    (c_visit + max_n as f32) * c_scale * q
}

/// Lower bound on a [`QScale`]'s denominator (`max - min` of the values it
/// was built from): a position where every `completedQ` and `v_root` happen
/// to coincide (a common case — an untouched round, or a position with no
/// signal at all) would otherwise divide by zero.
const Q_RANGE_EPSILON: f32 = 1e-6;

/// An affine rescaling of `completedQ` values applied before
/// [`sigma`] (Fase 7 Paso… "normalización de q", `docs/adr/0016-*.md`
/// addendum): `apply(q) = (q - min) / den`, `den = max(max - min,
/// [`Q_RANGE_EPSILON`])`.
///
/// This is deliberately **not** a cosmetic change to `sigma`'s output range:
/// per this module's top-level doc comment on `normalise_q`
/// (see [`GumbelOptions::normalise_q`]), rescaling `q` into `[0, 1]` before
/// `sigma` is exactly equivalent to using `sigma` with an adaptive `c_scale`
/// of `c_scale / den` — the `-min/den` shift cancels inside the softmax
/// ([`gumbel_policy_snapshot`]) and inside the argmax
/// ([`MctsSearcher::run_gumbel_round`]), since both only ever compare
/// `sigma`'s output across candidates scored with the same `QScale`, never
/// against an absolute threshold.
#[derive(Debug, Clone, Copy, PartialEq)]
struct QScale {
    min: f32,
    inv_den: f32,
}

impl QScale {
    /// The identity: `apply(q)` returns `q` **bit for bit**, for every
    /// finite `q`. This is what [`GumbelOptions::normalise_q`]`== false`
    /// uses, so that turning normalisation on/off never perturbs a single
    /// bit of the pre-Fase-7 output (a hard requirement: an Elo comparison
    /// or an SPRT run under the old behaviour must stay reproducible).
    const IDENTITY: QScale = QScale {
        min: 0.0,
        inv_den: 1.0,
    };

    /// Builds the min-max scale over every value in `qs` together with
    /// `v_root`, which is *always* folded into the range regardless of
    /// whether any candidate happens to be unvisited (unlike `completedQ`'s
    /// own fallback to `v_root` only for unvisited children): omitting it
    /// would let the scale collapse to a single point whenever every
    /// candidate has been visited at least once, even though the root's own
    /// value is exactly what an unvisited candidate would have contributed.
    fn from_values(qs: impl IntoIterator<Item = f32>, v_root: f32) -> Self {
        let mut min = v_root;
        let mut max = v_root;
        for q in qs {
            min = min.min(q);
            max = max.max(q);
        }
        let den = (max - min).max(Q_RANGE_EPSILON);
        QScale {
            min,
            inv_den: 1.0 / den,
        }
    }

    /// Rescales `q` into (approximately) `[0, 1]`.
    fn apply(self, q: f32) -> f32 {
        (q - self.min) * self.inv_den
    }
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
struct GumbelSnapshot {
    policy_target: Vec<(Move, f32)>,
    policy_logits: Vec<(Move, f32)>,
    visits: Vec<(Move, u32)>,
    best_value: f32,
}

/// Builds [`MctsSearcher::search_gumbel`]'s `policy_target`, `policy_logits`,
/// `visits` and `best_value` outputs (the first three over *every* root
/// child, ADR 0016 addendum "Paso 4"; `best_value` for
/// `root_children[best_idx]` only) from the current state of `nodes`, for
/// the round that survived down to `best_idx`.
///
/// Called once per completed round rather than once at the very end of the
/// call (ADR 0016 addendum "Paso 4 (corrección)"): the tree keeps growing
/// across rounds, so recomputing this only after the whole call finishes
/// would fold in a round the clock cut short and its asymmetric spread of
/// simulations, which the addendum says must not happen — the caller
/// freezes this function's output every time a round completes and simply
/// discards it if the *next* round is the one the clock aborts. `nodes` and
/// `root_children` are already sized to the root's legal move count (at
/// most a few dozen even for the largest ruleset), so this is a handful of
/// allocations per round, not per simulation: cheap next to the simulations
/// themselves.
///
/// When `opts.normalise_q` is set, the [`QScale`] applied here is built over
/// *every* root child — unlike [`MctsSearcher::run_gumbel_round`]'s own
/// scale, built only over the live candidate set of that round's halving
/// step. This mirrors the asymmetry ADR 0016 D7 already fixes for `max_n`
/// (every child here, only the survivors there): deliberate, so that this
/// function's `policy_target` always reflects the full root, while
/// `run_gumbel_round`'s ranking reflects only the candidates it is actually
/// choosing among.
fn gumbel_policy_snapshot(
    nodes: &[Node],
    root_children: &[(Move, usize)],
    logits: &[f32],
    v_root: f32,
    opts: &GumbelOptions,
    best_idx: usize,
) -> GumbelSnapshot {
    let max_n = root_children
        .iter()
        .map(|&(_, child)| nodes[child].visits)
        .max()
        .unwrap_or(0);
    // Scale over every root child; see this function's doc comment for why
    // that differs from `run_gumbel_round`'s own scale.
    let scale = if opts.normalise_q {
        QScale::from_values(
            root_children
                .iter()
                .map(|&(_, child)| completed_q(nodes, child, v_root)),
            v_root,
        )
    } else {
        QScale::IDENTITY
    };
    let target_logits: Vec<f32> = root_children
        .iter()
        .zip(logits.iter())
        .map(|(&(_, child), &logit)| {
            let q = completed_q(nodes, child, v_root);
            logit + sigma(scale.apply(q), max_n, opts.c_visit, opts.c_scale)
        })
        .collect();
    let policy_logits: Vec<(Move, f32)> = root_children
        .iter()
        .zip(target_logits.iter())
        .map(|(&(mv, _), &l)| (mv, l))
        .collect();
    let max_logit = target_logits
        .iter()
        .copied()
        .fold(f32::NEG_INFINITY, f32::max);
    let exp_sum: f32 = target_logits.iter().map(|&l| (l - max_logit).exp()).sum();
    let policy_target: Vec<(Move, f32)> = root_children
        .iter()
        .zip(target_logits.iter())
        .map(|(&(mv, _), &l)| (mv, (l - max_logit).exp() / exp_sum))
        .collect();
    let visits: Vec<(Move, u32)> = root_children
        .iter()
        .map(|&(mv, child)| (mv, nodes[child].visits))
        .collect();
    let best_value = completed_q(nodes, root_children[best_idx].1, v_root);
    GumbelSnapshot {
        policy_target,
        policy_logits,
        visits,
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
fn finish_gumbel_report(
    pos: &Position,
    rs: &Ruleset,
    root_children: &Children,
    v_root: f32,
    total_simulated: u64,
    result: Option<(usize, GumbelSnapshot)>,
) -> GumbelReport {
    let (
        best_idx,
        GumbelSnapshot {
            policy_target,
            policy_logits,
            visits,
            best_value,
        },
    ) = result.expect("either branch of search_gumbel_resumable always produces a result");
    let best_move = root_children[best_idx].0;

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

    GumbelReport {
        best_move,
        policy_target,
        policy_logits,
        root_value: v_root,
        best_value,
        visits,
        nodes: total_simulated,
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

/// Options for [`MctsSearcher::search_gumbel`] (ADR 0016 D7, addendum "Paso
/// 4"): Gumbel top-*k* + *sequential halving* in the root, [`Selection::Puct`]
/// (without Gumbel noise) everywhere else in the tree.
#[derive(Debug, Clone, Copy)]
pub struct GumbelOptions {
    /// Total root simulation budget `N` used when the caller's
    /// [`tk_core::Budget`] does not itself bound the search, same fallback
    /// role as [`MctsOptions::simulations`] plays for [`MctsSearcher::search`].
    pub root_simulations: u32,
    /// Ceiling `m` on the number of candidates sampled at the root via the
    /// Gumbel-top-*k* trick; the actual candidate count is
    /// `min(m, legal_moves)`.
    pub m: usize,
    /// `c_visit` term of Gumbel's monotonic transform `sigma`.
    pub c_visit: f32,
    /// `c_scale` term of Gumbel's monotonic transform `sigma`.
    pub c_scale: f32,
    /// PUCT exploration constant used at every non-root node (plain
    /// [`Selection::Puct`], no Gumbel noise there).
    pub c_puct: f32,
    /// Whether to rescale `completedQ` into (approximately) `[0, 1]`
    /// (`QScale`) before `sigma`, matching the Gumbel MuZero paper
    /// (Danihelka et al., ICLR 2022) and DeepMind's reference implementation
    /// (`mctx/_src/qtransforms.py`, `rescale_values=True`) — this project's
    /// engine omitted that step (ADR 0016 addendum "Paso 4").
    ///
    /// Defaults to `false` everywhere in this codebase, and that default is
    /// deliberate, not merely unreviewed: normalising is mathematically an
    /// adaptive `c_scale` (see `QScale`'s doc comment), i.e. a real change
    /// of search behaviour, and this project's rule is that a change of
    /// playing strength moves only behind an SPRT (`CLAUDE.md` "Reglas de
    /// trabajo"). Flipping this default without one would silently make
    /// every existing `experiments/ELO.md` measurement irreproducible.
    pub normalise_q: bool,
    /// Heuristic early-stop for the anytime round loop (Fase 7 Bloque 4, ADR
    /// 0016 addendum "Bloque 4"): `None` disables it, which is what every
    /// construction site in this codebase's own agents/tools uses — see
    /// [`EarlyStopHeuristic`]'s own doc comment for why turning it on needs
    /// its own SPRT first, not just a flag flip.
    pub early_stop: Option<EarlyStopHeuristic>,
}

/// Heuristic early-stop for [`MctsSearcher::search_gumbel`]'s anytime round
/// loop (Fase 7 Bloque 4, ADR 0016 addendum "Bloque 4"): once the winning
/// candidate has held for `stable_rounds` consecutive *completed* rounds
/// (a round the clock or `cancel` cut short never counts, same rule
/// `RoundOutcome::time_cut` already applies to whether a round's own
/// result is kept at all), with `completedQ` for that candidate saturated
/// past `±saturation` in every one of those rounds, the round loop stops
/// asking for another one instead of spending the rest of the budget on a
/// position the search already treats as settled.
///
/// **This is a heuristic, not a proof, and nothing in this codebase may
/// describe it as conservative.** A saturated, stable value is strong
/// evidence the position is effectively decided, not a certificate of it:
/// nothing here checks that against a tablebase or an exhaustive search,
/// and a further round remains free, in principle, to change the winning
/// candidate — *sequential halving* is exactly the mechanism that could do
/// that, by spending simulations on a candidate this heuristic had already
/// stopped looking at. Contrast [`MctsSearcher::search_gumbel_resumable`]'s
/// own `cancel` flag, which is documented as *not* a heuristic because it
/// provably cannot change which move a completed search would have
/// returned; this can.
///
/// Motivated by a real analysed game where the search's own value stayed
/// saturated (`|best_value| >= 161/162` once rescaled to stones,
/// `tk_agents::az::report_and_insight`'s own scale) from ply 63 onward —
/// 44% of the game — while the engine kept spending its full 10s budget on
/// every one of those plies regardless.
///
/// `None` by default everywhere ([`GumbelOptions::early_stop`]'s own doc
/// comment) and **must stay off by default until an SPRT says it does not
/// cost playing strength** (`CLAUDE.md` "Reglas de trabajo": a change of
/// playing strength moves only behind one) — enabling it trades some amount
/// of search depth for search time on the positions it triggers on, and
/// nothing in this module measures how much that costs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EarlyStopHeuristic {
    /// Number of consecutive completed, saturated rounds (same winning
    /// candidate throughout) required before the round loop stops early.
    /// Clamped to at least `1` (a single saturated round is then enough).
    /// Reset to `0` by any round that changes the winner or is not
    /// saturated; also reset at the start of every call to
    /// [`MctsSearcher::search_gumbel_resumable`]/[`MctsSearcher::continue_gumbel_session`]
    /// — a "think more" call re-establishes stability on its own rounds
    /// rather than trusting a count carried over from before it, since the
    /// larger round sizes a continuation runs can behave differently from
    /// the smaller ones that came before it.
    pub stable_rounds: u32,
    /// Saturation threshold on `completedQ`'s own `[-1, 1]` scale: a round
    /// counts as saturated when `completedQ(best_move).abs() >= saturation`.
    pub saturation: f32,
}

/// What [`MctsSearcher::search_gumbel`] reports.
#[derive(Debug, Clone, PartialEq)]
pub struct GumbelReport {
    /// The single candidate surviving *sequential halving* (or the only
    /// legal move, if there was just one).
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
    /// an earlier halving phase), same convention as [`MctsReport::visits`].
    pub visits: Vec<(Move, u32)>,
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
    pos: Position,
    rs: Ruleset,
    /// Locked in at session creation ([`MctsSearcher::search_gumbel_resumable`]):
    /// `continue_gumbel_session` never takes a fresh `&GumbelOptions`, on
    /// purpose. Changing Gumbel/PUCT parameters mid-session would make the
    /// round schedule and candidate ranking incoherent with the rounds
    /// already run.
    opts: GumbelOptions,
    nodes: Vec<Node>,
    root_children: Children,
    /// Drawn once, when the session was created: resuming reuses it rather
    /// than re-sampling, so "think more" spends more effort on the same
    /// candidates instead of drawing a different set to favour (see
    /// [`MctsSearcher::continue_gumbel_session`]'s own doc comment).
    gumbel_noise: Vec<f32>,
    logits: Vec<f32>,
    order: Vec<usize>,
    m_initial: usize,
    num_fases: u32,
    v_root: f32,
    /// Next round's own simulation budget: keeps doubling across
    /// `continue_gumbel_session` calls rather than resetting to
    /// `opts.root_simulations`, so the schedule reads as one continuously
    /// deepening search split across several calls, not several unrelated
    /// small ones.
    round_n: u32,
    total_simulated: u64,
    result: Option<(usize, GumbelSnapshot)>,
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
}

/// What [`MctsSearcher::run_gumbel_round`] returns: the surviving root
/// candidate and whether the wall clock (as opposed to the round's own
/// simulation budget) is what cut the round short.
struct RoundOutcome {
    /// Index into `root_children` of the candidate that survived this
    /// round's *sequential halving*.
    best_idx: usize,
    /// `true` if [`tk_core::Budget::time`] cut this round short before it
    /// could finish its own schedule.
    time_cut: bool,
}

/// Number of simulations between two wall-clock checks against
/// [`tk_core::Budget::time`].
///
/// `1` (check on every simulation), not a batch: measured (`benches/mcts.rs`,
/// Fase 6 Paso 2) at `movetime=1000 ms` on `UniformRollout` (the cheapest,
/// worst-relative-case evaluator), a single `Instant::now()` call costs
/// ~40 ns against a per-simulation cost in the tens of microseconds by the
/// time the tree is large — three orders of magnitude apart, so checking
/// every simulation instead of every 32 does not cost a measurable dent in
/// nodes/sec (before: ~80k-116k nodes/movetime; after: same range, well
/// within noise).
///
/// Checking more often alone turned out **not** to be the dominant fix for
/// the `uct` agent's 19 timeouts out of 24 games at `movetime=1000`
/// (`experiments/ELO.md` §"Anomalía: `uct` se pasa de reloj a
/// `movetime=1000`"): measured with the old `CHECK_EVERY = 32`, overshoot
/// past the requested budget was ~11-28 ms (mean ~16.6 ms); with
/// `CHECK_EVERY = 1` alone, still ~11-18 ms (mean ~13.8 ms, not a
/// statistically significant drop per `benches/mcts.rs`'s own criterion
/// comparison). A dedicated diagnostic
/// (`mcts::tests::diag_single_simulation_latency`, `#[ignore]`d, not a
/// regression test — a one-off measurement kept for anyone who needs to
/// re-derive this) found the real cause: individual calls to
/// [`MctsSearcher::simulate`] occasionally take multiple milliseconds (up
/// to ~13-19 ms observed) regardless of `CHECK_EVERY`, because the node
/// arena (`Vec<Node>`, 232 bytes/node) occasionally has to grow past its
/// current capacity mid-search, and a single `Vec` reallocation's cost is
/// proportional to the arena's *entire* current size (every existing
/// element has to move) — several hundred thousand nodes into a
/// `movetime`-bounded search, that is tens of megabytes copied in one call.
/// A *smaller* fixed growth increment (tried first, `reserve_exact` in
/// fixed 50,000-node chunks) does not fix this: each reallocation still
/// moves the *entire* current length regardless of how much new capacity is
/// requested, so smaller chunks only mean paying that same O(length) cost
/// more often (measured: worse, both a higher max latency and more
/// occurrences over 1 ms). What actually removes the spike, measured in the
/// same diagnostic, is avoiding the reallocation altogether by sizing the
/// arena's initial capacity from the requested [`tk_core::Budget::time`]
/// itself (see [`NODE_CAPACITY_CAP`] and [`ASSUMED_SIMS_PER_SEC`]): max
/// single-call latency dropped from ~13-19 ms to ~0.6 µs once the arena
/// never needed to grow during the search at all. `CHECK_EVERY = 1` is kept
/// anyway: it is free (see the throughput numbers above) and removes one
/// real, if now minor, remaining contributor for searches whose actual
/// duration exceeds the capacity estimate's assumption.
const CHECK_EVERY: u32 = 1;

/// Upper bound on the node-arena capacity preallocated by
/// [`MctsSearcher::search`] and [`MctsSearcher::search_gumbel`], however
/// large a [`tk_core::Budget::time`]-derived estimate
/// ([`ASSUMED_SIMS_PER_SEC`]) or a [`tk_core::Budget::nodes`] value would
/// otherwise ask for: caps worst-case memory (`NODE_CAPACITY_CAP * 232`
/// bytes, ~442 MiB at the value below -- per concurrent search, so ~5.3
/// GiB reserved at `--threads 12`) instead of eagerly reserving
/// gigabytes for a pathologically long control; beyond this the arena still
/// grows correctly, just back to paying [`Vec`]'s normal amortised-doubling
/// cost for it (see [`CHECK_EVERY`]'s doc comment for why that is a real,
/// if bounded-in-practice, cost). Sized at 2,000,000: comfortably above the
/// ~80k-116k nodes a 1-second `UniformRollout` search on `kazakh` was
/// measured to reach (`benches/mcts.rs`), the exact control that produced
/// the arena's timeouts.
///
/// Re-measured 2026-09-20 against the champion network under a real time
/// budget (`benches/RESULTS.md`): this cap never binds at the controls the
/// project plays. Peak arena occupancy was 78.6% and **zero** reallocations
/// happened across 231 searches; at the measured 7.13 nodes per simulation
/// and ~42k simulations/s, 2,000,000 nodes is reached at a budget of about
/// 6.7 s, well past the 3.3 s longest single budget of a `60000+600` game.
/// The value stays as it is. What that measurement did expose is that
/// [`ASSUMED_SIMS_PER_SEC`] overestimates the real rate by ~4x, so every
/// short-budget search reserves about four times the arena it uses; that is
/// a memory question, not a speed one, and it is filed in
/// `docs/roadmap.md` rather than changed here.
const NODE_CAPACITY_CAP: usize = 2_000_000;

/// Conservative estimate of [`MctsSearcher::simulate`] calls per second,
/// used only to size the node arena's initial capacity for a
/// [`tk_core::Budget::time`]-only search ([`CHECK_EVERY`]'s doc comment
/// explains why this matters): deliberately above the ~85k-116k/s measured
/// for `UniformRollout` on `kazakh` (`benches/mcts.rs`), the cheapest
/// evaluator and so the one that reaches the largest tree for a given
/// amount of wall-clock time — a network-backed evaluator is slower per
/// call and so needs less capacity for the same duration, not more.
/// Over-estimating costs a larger upfront allocation (bounded by
/// [`NODE_CAPACITY_CAP`] regardless); under-estimating brings back the
/// reallocation spike this constant exists to avoid.
const ASSUMED_SIMS_PER_SEC: u64 = 200_000;

/// Estimates how many [`Node`] slots to reserve up front for a
/// [`tk_core::Budget::time`]-only search of `limit`, so the arena does not
/// need to grow mid-search (see [`CHECK_EVERY`]'s doc comment): converts
/// [`ASSUMED_SIMS_PER_SEC`] and `limit` into an expected simulation count,
/// then applies the same `simulations * pits_per_side` proxy for total node
/// count that [`tk_core::Budget::nodes`] already uses, clamped to
/// [`NODE_CAPACITY_CAP`].
fn time_budget_capacity_hint(limit: Duration, pits_per_side: u8) -> usize {
    let estimated_sims = (ASSUMED_SIMS_PER_SEC as f64 * limit.as_secs_f64()).max(1.0) as u64;
    (estimated_sims as usize)
        .saturating_mul(pits_per_side as usize)
        .clamp(1, NODE_CAPACITY_CAP)
}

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

    /// Creates a searcher over `evaluator` meant only for
    /// [`MctsSearcher::search_gumbel`] calls.
    ///
    /// `search_gumbel` never reads `self.opts`: it takes its own
    /// [`Selection::Puct`] via [`GumbelOptions::c_puct`] and its own
    /// simulation budget via the caller's [`tk_core::Budget`] /
    /// [`GumbelOptions::root_simulations`]. Before this constructor existed,
    /// every caller had to fabricate an [`MctsOptions`] value that meant
    /// nothing just to satisfy [`MctsSearcher::new`]'s signature; this gives
    /// them a placeholder that documents why it is unused instead.
    #[must_use]
    pub fn for_gumbel(evaluator: E) -> Self {
        MctsSearcher::new(
            evaluator,
            MctsOptions {
                selection: Selection::Puct { c_puct: 1.0 },
                simulations: 1,
            },
        )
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

        // A time-only budget sizes the arena from `budget.time` itself
        // (`time_budget_capacity_hint`, `CHECK_EVERY`'s doc comment):
        // `effective == u32::MAX` here is just a "run until the clock cuts
        // it" marker, not a usable node-count estimate, and using it
        // directly (as before Fase 6 Paso 2) saturated straight past
        // `NODE_CAPACITY_CAP` regardless of how short `budget.time` was,
        // which is what caused the arena's `Vec<Node>` reallocation spike
        // in the first place.
        let capacity_hint = match (budget.nodes, budget.time) {
            (None, Some(limit)) => time_budget_capacity_hint(limit, rs.pits_per_side),
            _ => (effective as usize)
                .saturating_mul(rs.pits_per_side as usize)
                .clamp(1, NODE_CAPACITY_CAP),
        };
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

    /// Gumbel top-*k* + *sequential halving* at the root, plain
    /// [`Selection::Puct`] everywhere else (ADR 0016 D7, addendum "Paso 4").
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
    /// - Neither `nodes` nor `time` set (a fully unbounded budget, or one
    ///   MCTS ignores such as depth-only): a single round of
    ///   `opts.root_simulations`.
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
        budget: Budget,
        opts: &GumbelOptions,
        seed: u64,
    ) -> GumbelReport {
        self.search_gumbel_resumable(
            pos,
            rs,
            budget,
            opts,
            seed,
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
    /// `CHECK_EVERY` (1) simulations, plus once between rounds): once
    /// observed set, the round in progress is cut short exactly the way a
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
    /// to offer: a single-round call (`Budget::nodes`, or no time/node
    /// budget at all) reports at most once, at/near the very end -- there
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
        budget: Budget,
        opts: &GumbelOptions,
        seed: u64,
        cancel: &AtomicBool,
        on_progress: &mut dyn FnMut(&GumbelProgress),
    ) -> GumbelReport {
        self.search_gumbel_resumable(pos, rs, budget, opts, seed, cancel, on_progress)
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
    #[allow(clippy::too_many_arguments)]
    pub fn search_gumbel_resumable(
        &mut self,
        pos: &Position,
        rs: &Ruleset,
        budget: Budget,
        opts: &GumbelOptions,
        seed: u64,
        cancel: &AtomicBool,
        on_progress: &mut dyn FnMut(&GumbelProgress),
    ) -> (GumbelReport, Option<GumbelSession>) {
        debug_assert!(
            pos.is_terminal(rs).is_none(),
            "MctsSearcher::search_gumbel called on a terminal position"
        );
        // Release-mode degradation for a terminal root (a contract
        // violation the debug_assert above already flags): unlike `search`,
        // this function unconditionally expands the root to build its
        // candidate set, and `expand` assumes at least one legal move, so it
        // cannot simply run through with an empty `legal` list the way
        // `search`'s own loop happens to tolerate. Returning early here
        // mirrors `search`'s own degrade-to-`Move::NONE` outcome instead of
        // panicking on an out-of-range slice index. No session either: there
        // is no tree here to resume.
        if let Some(outcome) = pos.is_terminal(rs) {
            let value = outcome_value(rs, pos, &outcome);
            return (
                GumbelReport {
                    best_move: Move::NONE,
                    policy_target: Vec::new(),
                    policy_logits: Vec::new(),
                    root_value: value,
                    best_value: value,
                    visits: Vec::new(),
                    nodes: 0,
                },
                None,
            );
        }

        // Same arena-sizing rationale as `search` (`CHECK_EVERY`'s doc
        // comment): without it this arena started from `Vec::new()`, i.e.
        // capacity zero, and grew by `Vec`'s own amortised doubling for
        // every single call regardless of budget, which is worse than
        // `search`'s pre-Fase-6 behaviour, not just as good.
        let capacity_hint = match (budget.nodes, budget.time) {
            (Some(n), _) => (n.min(u64::from(u32::MAX)) as usize)
                .saturating_mul(rs.pits_per_side as usize)
                .clamp(1, NODE_CAPACITY_CAP),
            (None, Some(limit)) => time_budget_capacity_hint(limit, rs.pits_per_side),
            (None, None) => (opts.root_simulations.max(1) as usize)
                .saturating_mul(rs.pits_per_side as usize)
                .clamp(1, NODE_CAPACITY_CAP),
        };
        let mut nodes = Vec::with_capacity(capacity_hint);
        nodes.push(Node::new(*pos, None, 1.0, rs));

        // Root expansion: same `expand` path `search` uses when it first
        // reaches an unexpanded node, reused rather than duplicated.
        let v_root = self.expand(&mut nodes, 0, rs);
        let root_children = nodes[0].children;
        let num_legal = root_children.len();
        debug_assert!(
            num_legal > 0,
            "search_gumbel requires at least one legal move"
        );

        let mut grng = Xorshift64::new(seed);
        let gumbel_noise: Vec<f32> = (0..num_legal).map(|_| grng.gumbel()).collect();
        let logits: Vec<f32> = root_children
            .iter()
            .map(|&(_, child)| nodes[child].prior.max(1e-9).ln())
            .collect();

        let m_initial = opts.m.min(num_legal).max(1);
        let mut order: Vec<usize> = (0..num_legal).collect();
        order.sort_by(|&a, &b| {
            (gumbel_noise[b] + logits[b])
                .partial_cmp(&(gumbel_noise[a] + logits[a]))
                .unwrap_or(std::cmp::Ordering::Equal)
        });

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
        let mut round_n: u32 = match (budget.nodes, budget.time) {
            (Some(n), _) => (n.min(u64::from(u32::MAX)) as u32).max(1),
            (None, Some(_)) => opts
                .root_simulations
                .max(u32::try_from(m_initial).unwrap_or(u32::MAX))
                .max(1),
            (None, None) => opts.root_simulations.max(1),
        };

        let mut total_simulated: u64 = 0;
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
            // below would just keep doubling `round_n` and calling it again
            // for nothing, burning the entire time budget spinning without
            // simulating a single node (Fase 6 Paso 2 finding, measured in
            // the arena as forced endgame moves eating their full
            // `movetime`). Skip the round mechanism outright: the sole
            // candidate wins without playing a simulation. Also true of
            // every `continue_gumbel_session` call on this same session
            // (`GumbelSession::no_halving`): a forced move stays forced no
            // matter how much longer anyone thinks about it.
            let idx = order[0];
            let snapshot =
                gumbel_policy_snapshot(&nodes, &root_children, &logits, v_root, opts, idx);
            result = Some((idx, snapshot));
        } else {
            self.run_anytime_rounds(
                &mut nodes,
                rs,
                &root_children,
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
                &mut round_n,
                &mut total_simulated,
                &mut result,
            );
        }

        let report = finish_gumbel_report(
            pos,
            rs,
            &root_children,
            v_root,
            total_simulated,
            result.clone(),
        );
        let session = GumbelSession {
            pos: *pos,
            rs: *rs,
            opts: *opts,
            nodes,
            root_children,
            gumbel_noise,
            logits,
            order,
            m_initial,
            num_fases,
            v_root,
            round_n,
            total_simulated,
            result,
        };
        (report, Some(session))
    }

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
    /// round-size schedule *when `budget` is itself time-based* (`round_n`
    /// keeps doubling from wherever the session left off, rather than
    /// resetting to `opts.root_simulations` — the exact rule is in this
    /// method's own body, right where `round_n` is recomputed). A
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
    /// least one real way — a fresh call's `round_n` schedule is timed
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
        if session.m_initial >= 2 {
            session.round_n = match (budget.nodes, budget.time) {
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
                // uninterrupted single call would already be by now).
                (None, Some(_)) => session
                    .round_n
                    .saturating_mul(2)
                    .max(u32::try_from(session.m_initial).unwrap_or(u32::MAX))
                    .max(1),
                // No explicit new budget at all: nothing tells this call to
                // grow the schedule, so it does not -- one more round the
                // same size as the last.
                (None, None) => session.round_n.max(1),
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
                &mut session.round_n,
                &mut session.total_simulated,
                &mut session.result,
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
            session.result.clone(),
        );
        (report, session)
    }

    /// Runs anytime rounds against `budget` until the schedule says to stop,
    /// shared by [`MctsSearcher::search_gumbel_resumable`] (a fresh
    /// `round_n`/`total_simulated`/`result`) and
    /// [`MctsSearcher::continue_gumbel_session`] (the same three, carried
    /// over from a previous call) — the exact loop `search_gumbel_watched`
    /// used to run inline before Fase 7 Bloque 3 factored it out so both
    /// callers share one copy of it, not two that could drift apart.
    ///
    /// `single_round` (`budget.nodes.is_some() || budget.time.is_none()`) is
    /// recomputed from `budget` every call, deliberately: whether *this*
    /// call's own extra budget is a single round or several anytime ones is
    /// a property of the budget just given to it, independent of what kind
    /// of budget any earlier call on the same session used.
    #[allow(clippy::too_many_arguments)]
    fn run_anytime_rounds(
        &mut self,
        nodes: &mut Vec<Node>,
        rs: &Ruleset,
        root_children: &[(Move, usize)],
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
        round_n: &mut u32,
        total_simulated: &mut u64,
        result: &mut Option<(usize, GumbelSnapshot)>,
    ) {
        let single_round = budget.nodes.is_some() || budget.time.is_none();
        let start = Instant::now();
        // Early-stop bookkeeping (Fase 7 Bloque 4, only touched when
        // `opts.early_stop.is_some()`): starts fresh on every call, on
        // purpose (`EarlyStopHeuristic::stable_rounds`'s own doc comment).
        let mut stable_idx: Option<usize> = None;
        let mut stable_rounds_seen: u32 = 0;
        loop {
            let outcome = self.run_gumbel_round(
                nodes,
                rs,
                root_children,
                gumbel_noise,
                logits,
                order,
                m_initial,
                num_fases,
                *round_n,
                opts,
                v_root,
                budget.time,
                cancel,
                start,
                total_simulated,
            );

            if outcome.time_cut && result.is_some() {
                // The clock (or `cancel`) cut this round short and a
                // previous round already completed: discard this one, keep
                // the previous snapshot (it is real work, but not one this
                // call reports).
                break;
            }

            let snapshot = gumbel_policy_snapshot(
                nodes,
                root_children,
                logits,
                v_root,
                opts,
                outcome.best_idx,
            );
            let best_value = snapshot.best_value;
            *result = Some((outcome.best_idx, snapshot));
            on_progress(&GumbelProgress {
                nodes: *total_simulated,
                root_value: v_root,
                best_move: root_children[outcome.best_idx].0,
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
                // Only a real, *completed* round updates this (the
                // `outcome.time_cut` branch above already returned before
                // reaching here) — see `EarlyStopHeuristic::stable_rounds`'s
                // own doc comment for why a cut-short round must not count.
                if Some(outcome.best_idx) == stable_idx && best_value.abs() >= stop.saturation {
                    stable_rounds_seen += 1;
                } else {
                    stable_idx = Some(outcome.best_idx);
                    stable_rounds_seen = 1;
                }
                if stable_rounds_seen >= stop.stable_rounds.max(1) {
                    // Heuristic stop (`EarlyStopHeuristic`'s own doc
                    // comment): this is not the same as the `cancel`/clock
                    // breaks above, which cannot change the move a
                    // completed search would have returned. This one can.
                    break;
                }
            }
            *round_n = round_n.saturating_mul(2);
        }
    }

    /// Runs one *sequential halving* round of [`MctsSearcher::search_gumbel`]
    /// (ADR 0016 addendum "Paso 1 para Gumbel"): candidates are reset to the
    /// initial top-`m_initial` (by `gumbel_noise + logits`, i.e. `order`'s
    /// first `m_initial` entries) and narrowed down to one by repeated
    /// halving, spending up to `round_n` new simulations in total (plus up
    /// to `current_m - 1` extra ones from `max(1, ...)` flooring at very
    /// small `round_n`).
    ///
    /// `total_simulated` is a running counter shared across every round of
    /// the same [`MctsSearcher::search_gumbel`] call: this function adds to
    /// it and also uses it (not a per-round-local counter) to keep
    /// [`CHECK_EVERY`]'s wall-clock check cadence unchanged by the
    /// introduction of rounds.
    ///
    /// Returns the surviving candidate (an index into `root_children`) and
    /// whether the round was cut short by `time_limit` or `cancel` (Fase 7
    /// Bloque 1+2: the two are checked together, at the same cadence, and
    /// reported the same way) as opposed to simply running out of its own
    /// `round_n` budget, which is a normal way for a round to end and is not
    /// reported as a cut.
    #[allow(clippy::too_many_arguments)]
    fn run_gumbel_round(
        &mut self,
        nodes: &mut Vec<Node>,
        rs: &Ruleset,
        root_children: &[(Move, usize)],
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
    ) -> RoundOutcome {
        let mut candidates: Vec<usize> = order[..m_initial].to_vec();
        let mut round_simulated: u32 = 0;
        let mut time_cut = false;

        while candidates.len() > 1 {
            let current_m = candidates.len();
            let sims_per_candidate =
                (u64::from(round_n) / (u64::from(num_fases) * current_m as u64)).max(1) as u32;
            let mut round_budget_hit = false;

            'candidate_loop: for &cand in &candidates {
                for _ in 0..sims_per_candidate {
                    if round_simulated >= round_n {
                        round_budget_hit = true;
                        break 'candidate_loop;
                    }
                    if (*total_simulated + 1).is_multiple_of(u64::from(CHECK_EVERY)) {
                        let timed_out = time_limit.is_some_and(|limit| start.elapsed() > limit);
                        // Fase 7 Bloque 1+2: `cancel` is checked at exactly
                        // the same cadence as the wall clock and treated
                        // identically (`time_cut` covers both from here on)
                        // -- see `run_gumbel_round`'s own doc comment for
                        // why folding the two together is deliberate, not a
                        // naming shortcut.
                        if timed_out || cancel.load(Ordering::Relaxed) {
                            time_cut = true;
                            break 'candidate_loop;
                        }
                    }
                    let root_child = root_children[cand].1;
                    self.simulate_with(
                        nodes,
                        rs,
                        Selection::Puct {
                            c_puct: opts.c_puct,
                        },
                        Some(root_child),
                    );
                    round_simulated += 1;
                    *total_simulated += 1;
                }
            }

            let max_n = candidates
                .iter()
                .map(|&idx| nodes[root_children[idx].1].visits)
                .max()
                .unwrap_or(0);
            // Scale over the *live* candidate set of this halving step, not
            // every root child (`gumbel_policy_snapshot`'s own scale) — the
            // same ADR 0016 D7 asymmetry `max_n` above already follows.
            let scale = if opts.normalise_q {
                QScale::from_values(
                    candidates
                        .iter()
                        .map(|&idx| completed_q(nodes, root_children[idx].1, v_root)),
                    v_root,
                )
            } else {
                QScale::IDENTITY
            };
            let mut scored: Vec<(usize, f32)> = candidates
                .iter()
                .map(|&idx| {
                    let child = root_children[idx].1;
                    let q = completed_q(nodes, child, v_root);
                    let s = gumbel_noise[idx]
                        + logits[idx]
                        + sigma(scale.apply(q), max_n, opts.c_visit, opts.c_scale);
                    (idx, s)
                })
                .collect();
            scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

            // Best-effort cutoff (ADR 0016 addendum "Paso 4"): once this
            // round's budget or the wall clock cuts it short, the surviving
            // candidate is whichever ranks best right now, regardless of how
            // far the normal halving schedule would otherwise have gone.
            let cut_short = time_cut || round_budget_hit;
            let keep = if cut_short { 1 } else { current_m.div_ceil(2) };
            candidates = scored.into_iter().take(keep).map(|(idx, _)| idx).collect();

            if cut_short {
                break;
            }
        }

        RoundOutcome {
            best_idx: candidates[0],
            time_cut,
        }
    }

    /// Runs one simulation: descends from the root to a terminal or
    /// unexpanded node, evaluates it, and backpropagates. Returns the depth
    /// (in plies from the root) reached by this simulation.
    fn simulate(&mut self, nodes: &mut Vec<Node>, rs: &Ruleset) -> u8 {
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
    fn simulate_with(
        &mut self,
        nodes: &mut Vec<Node>,
        rs: &Ruleset,
        selection: Selection,
        forced_root_child: Option<usize>,
    ) -> u8 {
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
            let child = if current == 0 {
                forced_root_child.unwrap_or_else(|| best_child(nodes, current, &selection))
            } else {
                best_child(nodes, current, &selection)
            };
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

    /// Diagnostic (Fase 6 Paso 2), not a regression test: runs
    /// [`MctsSearcher::simulate`] directly (bypassing [`MctsSearcher::search`]
    /// entirely) for 2 continuous seconds from an arena with **no**
    /// pre-reserved capacity, to show the tail latency `Vec<Node>`'s own
    /// amortised (doubling) growth causes when the arena is left to grow
    /// unbounded — the effect a real, `Budget::time`-driven `search` call
    /// avoids by sizing its capacity up front (`NODE_CAPACITY_CAP`,
    /// `time_budget_capacity_hint`), which is why this test constructs the
    /// arena by hand instead of going through `search`. `#[ignore]`d: not
    /// deterministic (depends on this machine's allocator and clock), kept
    /// for anyone who needs to re-derive these numbers.
    #[test]
    #[ignore]
    fn diag_single_simulation_latency() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let mut searcher = MctsSearcher::new(
            UniformRollout::new(1),
            MctsOptions {
                selection: Selection::Uct { c: 1.4 },
                simulations: 1,
            },
        );
        let mut nodes = vec![Node::new(pos, None, 1.0, &rs)];
        eprintln!(
            "diag: size_of::<Node> = {}, needs_drop::<Node> = {}",
            std::mem::size_of::<Node>(),
            std::mem::needs_drop::<Node>()
        );
        let start = std::time::Instant::now();
        let mut max_call = std::time::Duration::ZERO;
        let mut count = 0u64;
        let mut over_1ms = 0u64;
        while start.elapsed() < std::time::Duration::from_secs(2) {
            let t0 = std::time::Instant::now();
            searcher.simulate(&mut nodes, &rs);
            let d = t0.elapsed();
            if d > max_call {
                max_call = d;
            }
            if d > std::time::Duration::from_millis(1) {
                over_1ms += 1;
            }
            count += 1;
        }
        eprintln!(
            "diag: {count} simulations in 2s, max single call = {:?}, nodes arena len = {}, over_1ms = {over_1ms}",
            max_call,
            nodes.len()
        );
    }

    /// Diagnostic (Fase 6 Paso 2), not a regression test: builds an arena the
    /// same size a real `movetime=1000` [`MctsSearcher::search`] call
    /// reaches (with capacity pre-reserved, matching `search`'s own
    /// behaviour), then times dropping it in isolation. This is what
    /// actually found the dominant contributor to the `uct` agent's
    /// timeouts — see [`Children`]'s doc comment. `#[ignore]`d: not
    /// deterministic, kept for anyone who needs to re-derive these numbers.
    #[test]
    #[ignore]
    fn diag_arena_drop_cost() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let mut searcher = MctsSearcher::new(
            UniformRollout::new(1),
            MctsOptions {
                selection: Selection::Uct { c: 1.4 },
                simulations: 1,
            },
        );
        let mut nodes = Vec::with_capacity(1_800_000);
        nodes.push(Node::new(pos, None, 1.0, &rs));
        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_millis(1000) {
            searcher.simulate(&mut nodes, &rs);
        }
        eprintln!(
            "diag: built arena of {} nodes in ~1s, now dropping",
            nodes.len()
        );
        let t0 = std::time::Instant::now();
        drop(nodes);
        eprintln!("diag: drop(nodes) took {:?}", t0.elapsed());
    }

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

    #[test]
    fn search_time_budget_does_not_overrun_the_grace_margin_with_a_large_tree() {
        // Regression test for Fase 6 Paso 2: the `uct` agent measured 19
        // timeouts out of 24 games at `movetime=1000` in the arena
        // (`experiments/ELO.md` §"Anomalía: `uct` se pasa de reloj a
        // `movetime=1000`") because `UniformRollout`'s cheap simulations grow
        // a large tree quickly, and the arena used to overrun its
        // `Budget::time` by lopping off a large chunk (checking the clock
        // every 32 simulations, and — the dominant contributor, found only
        // once that turned out not to be enough on its own — dropping the
        // whole node arena at the end of the call). `MOVETIME` and `MARGIN`
        // below are deliberately smaller than the arena's own 1000 ms/50 ms
        // control so this test stays fast; what matters is the tree still
        // gets large enough (tens of thousands of nodes) to exercise the
        // same code paths.
        const MOVETIME: Duration = Duration::from_millis(300);
        const MARGIN: Duration = Duration::from_millis(200);
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let mut searcher = MctsSearcher::new(
            UniformRollout::new(1),
            MctsOptions {
                selection: Selection::Uct {
                    c: std::f32::consts::SQRT_2,
                },
                simulations: 1,
            },
        );
        let start = Instant::now();
        let report = searcher.search(&pos, &rs, Budget::time(MOVETIME));
        let elapsed = start.elapsed();
        assert!(pos.legal_move_list(&rs).contains(report.best_move));
        assert!(
            elapsed <= MOVETIME + MARGIN,
            "search took {elapsed:?}, more than the {MOVETIME:?} budget plus a {MARGIN:?} \
             margin (tree size: {} nodes)",
            report.nodes
        );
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

    /// A [`GumbelOptions`] with the ADR 0016 addendum "Paso 4" defaults
    /// except for `root_simulations`/`m`, which every test picks explicitly.
    fn gumbel_opts(root_simulations: u32, m: usize) -> GumbelOptions {
        GumbelOptions {
            root_simulations,
            m,
            c_visit: 50.0,
            c_scale: 1.0,
            c_puct: 1.5,
            normalise_q: false,
            early_stop: None,
        }
    }

    /// Builds a bare root node plus one child per `entries[i] = (q, visits)`,
    /// for tests that need to feed [`gumbel_policy_snapshot`] specific
    /// `completedQ` values directly instead of growing a real tree. `visits
    /// == 0` produces an unvisited child (`completed_q` then falls back to
    /// whatever `v_root` the caller passes to `gumbel_policy_snapshot`,
    /// ignoring `q`); `visits > 0` picks `value_sum` so that
    /// `completed_q(&nodes, child, _)` returns exactly `q`.
    fn synthetic_root_children(
        rs: &Ruleset,
        pos: &Position,
        entries: &[(f32, u32)],
    ) -> (Vec<Node>, Vec<(Move, usize)>) {
        let legal = pos.legal_move_list(rs);
        assert!(
            entries.len() <= legal.len(),
            "synthetic_root_children needs at most as many entries as legal moves"
        );
        let mut nodes = vec![Node::new(*pos, None, 1.0, rs)];
        let mut root_children = Vec::new();
        let uniform_prior = 1.0 / entries.len() as f32;
        for (i, &mv) in legal.iter().enumerate().take(entries.len()) {
            let (q, visits) = entries[i];
            let mut child_pos = *pos;
            let _ = child_pos.make_move(rs, mv);
            let mut node = Node::new(child_pos, Some(0), uniform_prior, rs);
            if visits > 0 {
                node.visits = visits;
                // completed_q(...) = -(value_sum / visits); solved for
                // value_sum so completed_q comes out to exactly `q`.
                node.value_sum = -q * visits as f32;
            }
            let idx = nodes.len();
            nodes.push(node);
            root_children.push((mv, idx));
        }
        (nodes, root_children)
    }

    #[test]
    fn q_scale_identity_is_bit_identical() {
        for q in [-1.0f32, -0.0, 0.0, 1e-9, 0.5, 1.0] {
            assert_eq!(
                QScale::IDENTITY.apply(q).to_bits(),
                q.to_bits(),
                "QScale::IDENTITY must reproduce {q} bit for bit"
            );
        }
    }

    #[test]
    fn q_scale_maps_the_extremes_to_zero_and_one() {
        let scale = QScale::from_values([0.2, -0.4, 0.9], 0.9);
        assert!(
            (scale.apply(-0.4) - 0.0).abs() < 1e-6,
            "the minimum must map to 0.0"
        );
        assert!(
            (scale.apply(0.9) - 1.0).abs() < 1e-6,
            "the maximum must map to 1.0"
        );
    }

    #[test]
    fn q_scale_includes_the_root_value_in_the_range() {
        // Every child's completedQ is 0.5, but v_root = -0.5 must still
        // widen the range to den = 0.5 - (-0.5) = 1.0: omitting v_root from
        // the range here would instead collapse it to a single point.
        let scale = QScale::from_values([0.5, 0.5], -0.5);
        assert!(
            (scale.inv_den - 1.0).abs() < 1e-6,
            "den must be 1.0 (root value widens the range), got den = {}",
            1.0 / scale.inv_den
        );
    }

    #[test]
    fn q_scale_degenerate_range_never_divides_by_zero() {
        let scale = QScale::from_values([0.3, 0.3, 0.3], 0.3);
        let applied = scale.apply(0.3);
        assert!(
            applied.is_finite(),
            "a degenerate (zero-width) range must not produce NaN/Inf, got {applied}"
        );

        // With every candidate unvisited (completedQ falls back to v_root
        // for all of them, so the range is degenerate) and equal priors,
        // the resulting policy_target must still come out uniform.
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let legal = pos.legal_move_list(&rs);
        let entries = vec![(0.0, 0); legal.len()];
        let (nodes, root_children) = synthetic_root_children(&rs, &pos, &entries);
        let logits = vec![0.0f32; legal.len()];
        let opts = GumbelOptions {
            normalise_q: true,
            ..gumbel_opts(1, legal.len())
        };
        let snapshot = gumbel_policy_snapshot(&nodes, &root_children, &logits, 0.3, &opts, 0);
        let uniform = 1.0 / legal.len() as f32;
        for &(mv, p) in &snapshot.policy_target {
            assert!(
                (p - uniform).abs() < 1e-4,
                "expected a uniform target ({uniform}), got {p} for {mv:?}"
            );
        }
    }

    #[test]
    fn normalisation_is_an_adaptive_c_scale() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        // A mix of visited (real completedQ) and unvisited (falls back to
        // v_root) candidates, so the range calculation exercises both.
        let entries = vec![(0.6, 5), (0.1, 3), (-0.4, 1), (0.0, 0)];
        let (nodes, root_children) = synthetic_root_children(&rs, &pos, &entries);
        let logits: Vec<f32> = (0..entries.len()).map(|i| i as f32 * 0.1).collect();
        let v_root = 0.2f32;

        // `den` computed by hand, the same definition `QScale::from_values`
        // uses, to keep this test independent of `QScale`'s own
        // implementation.
        let mut min = v_root;
        let mut max = v_root;
        for &(q, visits) in &entries {
            let completed = if visits > 0 { q } else { v_root };
            min = min.min(completed);
            max = max.max(completed);
        }
        let den = (max - min).max(Q_RANGE_EPSILON);

        let c = 1.3f32;
        let opts_norm = GumbelOptions {
            c_scale: c,
            normalise_q: true,
            ..gumbel_opts(1, entries.len())
        };
        let opts_raw = GumbelOptions {
            c_scale: c / den,
            normalise_q: false,
            ..gumbel_opts(1, entries.len())
        };

        let snap_norm =
            gumbel_policy_snapshot(&nodes, &root_children, &logits, v_root, &opts_norm, 0);
        let snap_raw =
            gumbel_policy_snapshot(&nodes, &root_children, &logits, v_root, &opts_raw, 0);

        for (&(mv_norm, p_norm), &(mv_raw, p_raw)) in snap_norm
            .policy_target
            .iter()
            .zip(snap_raw.policy_target.iter())
        {
            assert_eq!(mv_norm, mv_raw);
            assert!(
                (p_norm - p_raw).abs() < 1e-5,
                "normalise_q=true with c_scale={c} must match normalise_q=false with \
                 c_scale={}: got {p_norm} vs {p_raw} for {mv_norm:?}",
                c / den
            );
        }
    }

    #[test]
    fn a_raw_target_underflows_to_exact_zeros_and_a_normalised_one_does_not() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        // Δq = 2 (the widest possible span, completedQ in [-1, 1]), max_n =
        // 17: with the default c_visit = 50, the raw sigma gap is
        // (50 + 17) * 1.0 * 2 = 134 nats, which subdesborda (underflows) to
        // an exact 0.0 in f32 (exp(-134) is far below the smallest
        // subnormal); normalising rescales the gap down to (50 + 17) * 1.0 *
        // 1.0 = 67 nats, and exp(-67) is still representable.
        let entries = vec![(1.0, 17), (-1.0, 1)];
        let (nodes, root_children) = synthetic_root_children(&rs, &pos, &entries);
        let logits = vec![0.0f32, 0.0f32];
        let v_root = 0.0f32;

        let opts_raw = GumbelOptions {
            normalise_q: false,
            ..gumbel_opts(1, 2)
        };
        let opts_norm = GumbelOptions {
            normalise_q: true,
            ..gumbel_opts(1, 2)
        };

        let snap_raw =
            gumbel_policy_snapshot(&nodes, &root_children, &logits, v_root, &opts_raw, 0);
        let snap_norm =
            gumbel_policy_snapshot(&nodes, &root_children, &logits, v_root, &opts_norm, 0);

        let raw_min = snap_raw
            .policy_target
            .iter()
            .map(|&(_, p)| p)
            .fold(f32::INFINITY, f32::min);
        assert_eq!(
            raw_min, 0.0,
            "the raw (non-normalised) target must underflow to an exact zero"
        );

        let norm_min = snap_norm
            .policy_target
            .iter()
            .map(|&(_, p)| p)
            .fold(f32::INFINITY, f32::min);
        assert!(
            norm_min > 0.0,
            "the normalised target must not underflow to zero, got {norm_min}"
        );
    }

    #[test]
    fn normalisation_raises_the_max_probability_when_the_range_is_small() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        // den = 0.6 - 0.5 = 0.1 < 1: normalising should sharpen (not
        // flatten) the target, since it is equivalent to a 10x larger
        // c_scale here.
        let entries = vec![(0.6, 4), (0.5, 4)];
        let (nodes, root_children) = synthetic_root_children(&rs, &pos, &entries);
        let logits = vec![0.0f32, 0.0f32];
        let v_root = 0.55f32;

        let opts_raw = GumbelOptions {
            normalise_q: false,
            ..gumbel_opts(1, 2)
        };
        let opts_norm = GumbelOptions {
            normalise_q: true,
            ..gumbel_opts(1, 2)
        };

        let snap_raw =
            gumbel_policy_snapshot(&nodes, &root_children, &logits, v_root, &opts_raw, 0);
        let snap_norm =
            gumbel_policy_snapshot(&nodes, &root_children, &logits, v_root, &opts_norm, 0);

        let max_raw = snap_raw
            .policy_target
            .iter()
            .map(|&(_, p)| p)
            .fold(f32::NEG_INFINITY, f32::max);
        let max_norm = snap_norm
            .policy_target
            .iter()
            .map(|&(_, p)| p)
            .fold(f32::NEG_INFINITY, f32::max);

        assert!(
            max_norm > max_raw,
            "normalising a small range should raise the max probability: raw={max_raw}, \
             norm={max_norm}"
        );
    }

    #[test]
    fn normalise_q_false_reproduces_the_pre_fase_7_target() {
        // Reference values captured from the implementation exactly as it
        // stood immediately before this module gained `QScale`/
        // `normalise_q` (Fase 7): same scenario as
        // `search_gumbel_policy_target_is_a_distribution_over_every_legal_move`
        // for `kazakh` -- `UniformRollout::new(3)`, `Position::initial`,
        // `Budget::nodes(64)`, `gumbel_opts(64, 4)`, move seed `5`. Captured
        // by temporarily restoring the pre-change file and printing
        // `to_bits()` for every field checked here (see this task's
        // hand-off report for how). This is the test that stands for the
        // hard requirement that `normalise_q = false` behaves byte for byte
        // like the code before it existed.
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let legal = pos.legal_move_list(&rs);
        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(3));
        let report = searcher.search_gumbel(&pos, &rs, Budget::nodes(64), &gumbel_opts(64, 4), 5);

        assert_eq!(report.best_move, legal.as_slice()[8]);
        assert_eq!(report.best_value.to_bits(), 1_026_482_548u32);
        assert_eq!(report.root_value.to_bits(), 1_050_129_446u32);
        assert_eq!(report.nodes, 64);

        let expected_policy_bits: [u32; 9] = [
            1_045_220_557,
            1_045_220_557,
            792_011_690,
            1_045_220_557,
            1_045_220_557,
            748_217_256,
            798_081_509,
            1_045_220_557,
            818_054_564,
        ];
        let expected_visits: [u32; 9] = [0, 0, 24, 0, 0, 8, 8, 0, 24];

        assert_eq!(report.policy_target.len(), 9);
        assert_eq!(report.visits.len(), 9);
        for (i, (&(mv_p, p), &(mv_v, v))) in report
            .policy_target
            .iter()
            .zip(report.visits.iter())
            .enumerate()
        {
            assert_eq!(
                mv_p,
                legal.as_slice()[i],
                "policy_target move order mismatch at {i}"
            );
            assert_eq!(
                mv_v,
                legal.as_slice()[i],
                "visits move order mismatch at {i}"
            );
            assert_eq!(
                p.to_bits(),
                expected_policy_bits[i],
                "policy_target[{i}] diverges from the pre-Fase-7 reference"
            );
            assert_eq!(
                v, expected_visits[i],
                "visits[{i}] diverges from the pre-Fase-7 reference"
            );
        }
    }

    #[test]
    fn search_gumbel_always_plays_a_legal_move() {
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
            let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(7));
            let report =
                searcher.search_gumbel(&pos, &rs, Budget::nodes(64), &gumbel_opts(64, 16), 42);
            assert!(pos.legal_move_list(&rs).contains(report.best_move));
        }
    }

    #[test]
    fn search_gumbel_is_deterministic_given_the_same_seed() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let opts = gumbel_opts(64, 9);
        let mut a = MctsSearcher::for_gumbel(UniformRollout::new(1));
        let mut b = MctsSearcher::for_gumbel(UniformRollout::new(1));
        let report_a = a.search_gumbel(&pos, &rs, Budget::nodes(64), &opts, 999);
        let report_b = b.search_gumbel(&pos, &rs, Budget::nodes(64), &opts, 999);
        assert_eq!(report_a.best_move, report_b.best_move);
        assert_eq!(report_a.policy_target, report_b.policy_target);
    }

    #[test]
    fn search_gumbel_policy_target_is_a_distribution_over_every_legal_move() {
        for rs in [Ruleset::kazakh(), Ruleset::bestemshi()] {
            let pos = Position::initial(&rs);
            let legal = pos.legal_move_list(&rs);
            let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(3));
            let report =
                searcher.search_gumbel(&pos, &rs, Budget::nodes(64), &gumbel_opts(64, 4), 5);
            assert_eq!(report.policy_target.len(), legal.len());
            for &(mv, _) in &report.policy_target {
                assert!(legal.contains(mv));
            }
            let sum: f32 = report.policy_target.iter().map(|&(_, p)| p).sum();
            assert!(
                (sum - 1.0).abs() < 1e-4,
                "policy_target should sum to ~1.0, got {sum}"
            );
        }
    }

    #[test]
    fn search_gumbel_matches_exhaustive_optimum_on_a_near_terminal_bestemshi_position_white_to_move(
    ) {
        // Same fixture as `matches_exhaustive_search_on_a_near_terminal_bestemshi_position`
        // above: 3 stones left in play, small enough for exhaustive minimax
        // to be instant and for the two legal moves to have genuinely
        // different values (independently cross-checked there).
        let rs = Ruleset::bestemshi();
        let mut pits = [0u8; 10];
        pits[0] = 1;
        pits[1] = 1;
        pits[9] = 1;
        let pos = Position::from_parts(&rs, &pits, [23, 24], [0, 0], Color::White, 10);
        let (exp_mv, exp_val) = exhaustive_best(&rs, &pos);

        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(1));
        let report =
            searcher.search_gumbel(&pos, &rs, Budget::nodes(3000), &gumbel_opts(3000, 16), 1);

        if report.best_move != exp_mv {
            let mut child = pos;
            let _ = child.make_move(&rs, report.best_move);
            let got_val = -exhaustive_value(&rs, &child);
            assert!(
                (got_val - exp_val).abs() < 1e-4,
                "Gumbel move {report:?} disagrees in value with exhaustive optimum \
                 {exp_mv:?} ({exp_val}): got {got_val}"
            );
        }
    }

    #[test]
    fn search_gumbel_matches_exhaustive_optimum_on_a_near_terminal_bestemshi_position_black_to_move(
    ) {
        // Mirror image of the fixture above, Black to move (same fixture as
        // `matches_exhaustive_search_on_a_near_terminal_bestemshi_position_black_to_move`).
        let rs = Ruleset::bestemshi();
        let mut pits = [0u8; 10];
        pits[4] = 1;
        pits[5] = 1;
        pits[6] = 1;
        let pos = Position::from_parts(&rs, &pits, [24, 23], [0, 0], Color::Black, 10);
        let (exp_mv, exp_val) = exhaustive_best(&rs, &pos);

        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(1));
        let report =
            searcher.search_gumbel(&pos, &rs, Budget::nodes(3000), &gumbel_opts(3000, 16), 1);

        if report.best_move != exp_mv {
            let mut child = pos;
            let _ = child.make_move(&rs, report.best_move);
            let got_val = -exhaustive_value(&rs, &child);
            assert!(
                (got_val - exp_val).abs() < 1e-4,
                "Gumbel move {report:?} disagrees in value with exhaustive optimum \
                 {exp_mv:?} ({exp_val}): got {got_val}"
            );
        }
    }

    #[test]
    fn search_gumbel_nodes_budget_caps_reported_nodes() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(1));
        let report = searcher.search_gumbel(&pos, &rs, Budget::nodes(50), &gumbel_opts(200, 9), 1);
        assert!(report.nodes <= 50);
    }

    #[test]
    fn search_gumbel_unlimited_budget_terminates() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(1));
        let report = searcher.search_gumbel(&pos, &rs, Budget::UNLIMITED, &gumbel_opts(64, 9), 1);
        assert!(pos.legal_move_list(&rs).contains(report.best_move));
        assert!(report.nodes <= 64);
    }

    #[test]
    fn search_gumbel_with_a_single_legal_move_does_not_panic() {
        // White has a single stone (pit 0), everywhere else on its own row
        // is empty, so `legal_move_list` has exactly one entry: `m` collapses
        // to 1, one phase, no halving needed (ADR 0016 addendum "Paso 4"
        // says this needs no special case, only a test).
        let rs = Ruleset::bestemshi();
        let mut pits = [0u8; 10];
        pits[0] = 1;
        pits[6] = 1;
        let pos = Position::from_parts(&rs, &pits, [24, 24], [0, 0], Color::White, 10);
        let legal = pos.legal_move_list(&rs);
        assert_eq!(legal.len(), 1);

        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(1));
        let report = searcher.search_gumbel(&pos, &rs, Budget::nodes(64), &gumbel_opts(64, 16), 1);
        assert_eq!(report.best_move, legal.as_slice()[0]);
        assert_eq!(report.policy_target.len(), 1);
        assert!((report.policy_target[0].1 - 1.0).abs() < 1e-4);
    }

    #[test]
    fn search_gumbel_with_a_single_legal_move_and_time_budget_returns_promptly() {
        // Regression test for Fase 6 Paso 2: with `m_initial < 2` (here,
        // `num_legal == 1`, a forced move — common in endgames, exactly
        // where the clock is tightest) and a time-only budget,
        // `run_gumbel_round` used to return instantly without simulating
        // anything, and the caller's own round loop would then just double
        // `round_n` and call it again forever, burning the whole `movetime`
        // spinning on zero work. A fixed move should instead win without
        // spending anywhere near the full budget below.
        let rs = Ruleset::bestemshi();
        let mut pits = [0u8; 10];
        pits[0] = 1;
        pits[6] = 1;
        let pos = Position::from_parts(&rs, &pits, [24, 24], [0, 0], Color::White, 10);
        let legal = pos.legal_move_list(&rs);
        assert_eq!(legal.len(), 1);

        const MOVETIME: Duration = Duration::from_secs(2);
        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(1));
        let start = Instant::now();
        let report =
            searcher.search_gumbel(&pos, &rs, Budget::time(MOVETIME), &gumbel_opts(64, 16), 1);
        let elapsed = start.elapsed();
        assert_eq!(report.best_move, legal.as_slice()[0]);
        assert_eq!(report.nodes, 0, "a single candidate needs no simulation");
        assert!(
            elapsed < Duration::from_millis(200),
            "a forced move should return promptly instead of spinning for the whole \
             {MOVETIME:?} budget: took {elapsed:?}"
        );
    }

    #[test]
    fn search_gumbel_policy_target_argmax_matches_exhaustive_optimum_with_four_root_candidates() {
        // Kazakh fixture with 4 legal root moves that each resolve the game
        // by themselves, in a single ply (matching
        // `docs/plans/fase-5.md:59`'s requirement to check the *policy
        // target*, not just `best_move`, against the true optimum when
        // every legal move is a Gumbel candidate, while keeping the toy
        // exhaustive minimax below tractable: a fixture where some branches
        // stay non-terminal invites an unbounded, un-memoised search, which
        // was measured to explode past 10^8 nodes without finishing).
        //
        // White has 5 stones in each of pits 5, 6, 7 and 8; Black has 1, 3,
        // 5 and 7 stones (all odd) in pits 9, 10, 11 and 12 respectively.
        // Playing White's pit `5 + k` (k = 0..3) sows exactly far enough to
        // land its last stone on Black's pit `9 + k`, adding exactly one
        // stone there (independently cross-checked below) and capturing it
        // (odd + 1 = even). With `kazan_white = 80` and `win_threshold =
        // 82`, every one of the four captures (2, 4, 6, 8 stones) alone
        // pushes White over the threshold, so [`tk_core::Position::is_terminal`]
        // fires on White's own move regardless of anything else on the
        // board -- no continuation, no atsyrau sweep, no dependency on what
        // Black would have done. The four resulting margins (White's kazan
        // rises by a different amount each time, Black's stays fixed at 46)
        // are therefore strictly ordered, with pit 8's capture (+8) uniquely
        // best.
        let rs = Ruleset::kazakh();
        let mut pits = [0u8; 18];
        pits[5] = 5;
        pits[6] = 5;
        pits[7] = 5;
        pits[8] = 5;
        pits[9] = 1;
        pits[10] = 3;
        pits[11] = 5;
        pits[12] = 7;
        let pos = Position::from_parts(&rs, &pits, [80, 46], [0, 0], Color::White, 0);
        let legal = pos.legal_move_list(&rs);
        assert_eq!(legal.len(), 4, "fixture must offer exactly 4 legal moves");
        for &mv in legal.iter() {
            let mut child = pos;
            let _ = child.make_move(&rs, mv);
            assert!(
                child.is_terminal(&rs).is_some(),
                "every branch of this fixture must resolve in a single ply: {mv:?}"
            );
        }

        let (exp_mv, exp_val) = exhaustive_best(&rs, &pos);
        for &mv in legal.iter() {
            if mv == exp_mv {
                continue;
            }
            let mut child = pos;
            let _ = child.make_move(&rs, mv);
            let other_val = -exhaustive_value(&rs, &child);
            assert!(
                other_val < exp_val - 1e-4,
                "fixture must have a strictly unique optimum: {mv:?} ({other_val}) is not \
                 worse than {exp_mv:?} ({exp_val})"
            );
        }

        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(11));
        let report = searcher.search_gumbel(
            &pos,
            &rs,
            Budget::nodes(20_000),
            &gumbel_opts(20_000, legal.len()),
            7,
        );

        let argmax = report
            .policy_target
            .iter()
            .copied()
            .fold((Move::NONE, f32::NEG_INFINITY), |best, (mv, p)| {
                if p > best.1 {
                    (mv, p)
                } else {
                    best
                }
            })
            .0;
        assert_eq!(
            argmax, exp_mv,
            "policy_target argmax {argmax:?} should match the exhaustive optimum {exp_mv:?}: \
             {:?}",
            report.policy_target
        );
    }

    #[test]
    fn search_gumbel_with_m_below_the_legal_move_count_only_visits_the_sampled_candidates() {
        // Kazakh initial position, 9 legal root moves, m = 2: the Gumbel
        // top-k trick samples exactly 2 of the 9 as real candidates; the
        // other 7 are never forced through a simulation, so they must show
        // zero visits and, since `UniformRollout` gives every move the exact
        // same prior (hence the same logit), the exact same policy_target
        // value as each other (their completedQ falls back to v_root
        // uniformly, ADR 0016 addendum "Paso 4").
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let legal = pos.legal_move_list(&rs);
        assert_eq!(legal.len(), 9);

        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(4));
        let report = searcher.search_gumbel(&pos, &rs, Budget::nodes(200), &gumbel_opts(200, 2), 3);
        assert_eq!(report.visits.len(), 9);

        let visited_count = report.visits.iter().filter(|&&(_, v)| v > 0).count();
        assert_eq!(
            visited_count, 2,
            "exactly m=2 root children should have been sampled: {:?}",
            report.visits
        );

        let unvisited_moves: Vec<Move> = report
            .visits
            .iter()
            .filter(|&&(_, v)| v == 0)
            .map(|&(mv, _)| mv)
            .collect();
        assert_eq!(unvisited_moves.len(), 7);
        let unvisited_probs: Vec<f32> = report
            .policy_target
            .iter()
            .filter(|&(mv, _)| unvisited_moves.contains(mv))
            .map(|&(_, p)| p)
            .collect();
        let first = unvisited_probs[0];
        for &p in &unvisited_probs {
            assert!(
                (p - first).abs() < 1e-6,
                "unvisited moves should share the same policy_target value: {unvisited_probs:?}"
            );
        }
    }

    #[test]
    fn search_gumbel_nodes_budget_matches_the_exact_schedule_for_a_known_n_m_pair() {
        // N = 64, m = 4 on the kazakh opening position (9 legal moves, so
        // m_initial = 4): num_fases = ceil(log2(4)) = 2. Phase 0 spends
        // floor(64 / (2*4)) = 8 sims per candidate * 4 candidates = 32;
        // phase 1 (2 survivors) spends floor(64 / (2*2)) = 16 * 2 = 32.
        // Total = 64 exactly, with no early cutoff (a single round,
        // `Budget::nodes`).
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(2));
        let report = searcher.search_gumbel(&pos, &rs, Budget::nodes(64), &gumbel_opts(64, 4), 9);
        assert_eq!(report.nodes, 64);
    }

    #[test]
    fn search_gumbel_root_value_is_the_evaluators_own_value_not_a_visit_average() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let legal = pos.legal_move_list(&rs);
        let expected = UniformRollout::new(6).evaluate(&rs, &pos, &legal).value;

        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(6));
        let report = searcher.search_gumbel(&pos, &rs, Budget::nodes(200), &gumbel_opts(200, 9), 1);
        assert!(
            (report.root_value - expected).abs() < 1e-6,
            "root_value {} should equal the root's own evaluated value {expected}, not a \
             visit-weighted average",
            report.root_value
        );
    }

    #[test]
    fn search_gumbel_best_value_moves_with_the_search_budget_unlike_root_value() {
        // The fix this test guards: before it, `AzAgent`'s reported `Score`
        // came straight from `root_value`, which is fixed the moment the
        // root is expanded and never touched by any simulation -- the same
        // position at `movetime=20` and `movetime=2000` (115x the nodes)
        // reported the identical score. `root_value` must keep doing that
        // (it has its own test and its own real consumer, the tablebase
        // probe); `best_value` is the new field that must not.
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let opts = gumbel_opts(4096, 9);

        let mut small = MctsSearcher::for_gumbel(UniformRollout::new(1));
        let small_report = small.search_gumbel(&pos, &rs, Budget::nodes(8), &opts, 1);

        let mut large = MctsSearcher::for_gumbel(UniformRollout::new(1));
        let large_report = large.search_gumbel(&pos, &rs, Budget::nodes(4096), &opts, 1);

        assert!(
            (small_report.root_value - large_report.root_value).abs() < 1e-6,
            "root_value must stay the evaluator's own root value regardless of the node \
             budget: {} at 8 nodes vs {} at 4096 nodes",
            small_report.root_value,
            large_report.root_value
        );
        assert!(
            (small_report.best_value - large_report.best_value).abs() > 1e-3,
            "best_value should be refined by real simulations and so differ between a search \
             given 8 nodes and one given 4096, got {} vs {}",
            small_report.best_value,
            large_report.best_value
        );
    }

    #[test]
    fn search_gumbel_best_value_freezes_at_the_last_completed_round_not_a_later_one() {
        // Regression test for `GumbelReport::best_value`'s round-freezing
        // rule (ADR 0016 addendum "Paso 4 (corrección)", now covering this
        // field too via the same `GumbelSnapshot` tuple as `policy_target`
        // and `visits`): the value reported must come from the snapshot
        // taken at the end of the last *completed* round, not from the tree
        // after a later round that the clock cut short.
        //
        // Exercised directly against the private round machinery
        // `search_gumbel` itself composes (`MctsSearcher::run_gumbel_round`,
        // `gumbel_policy_snapshot`) with a deliberately backdated `Instant`
        // in place of a real `Budget::time` race: an `Instant` an hour in
        // the past against a 1 ms limit is never, on any machine or under
        // any load, going to fail to register as "cut", so which round gets
        // cut is fully deterministic here -- unlike racing the real wall
        // clock the way `search_gumbel_discards_a_clock_cut_rounds_simulations_from_policy_target_and_visits`
        // does for the same rule on `policy_target`/`visits`.
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let opts = gumbel_opts(8, 4);

        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(3));
        let mut nodes = vec![Node::new(pos, None, 1.0, &rs)];
        let v_root = searcher.expand(&mut nodes, 0, &rs);
        let root_children = nodes[0].children;
        let num_legal = root_children.len();

        let mut grng = Xorshift64::new(11);
        let gumbel_noise: Vec<f32> = (0..num_legal).map(|_| grng.gumbel()).collect();
        let logits: Vec<f32> = root_children
            .iter()
            .map(|&(_, child)| nodes[child].prior.max(1e-9).ln())
            .collect();
        let m_initial = opts.m.min(num_legal).max(1);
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
        let start = Instant::now();
        let mut total_simulated: u64 = 0;

        // Round 1: no time limit at all, so it always runs to completion.
        let outcome1 = searcher.run_gumbel_round(
            &mut nodes,
            &rs,
            &root_children,
            &gumbel_noise,
            &logits,
            &order,
            m_initial,
            num_fases,
            8,
            &opts,
            v_root,
            None,
            &AtomicBool::new(false),
            start,
            &mut total_simulated,
        );
        assert!(
            !outcome1.time_cut,
            "round 1 must complete for this test to mean anything"
        );
        let best_value_1 = gumbel_policy_snapshot(
            &nodes,
            &root_children,
            &logits,
            v_root,
            &opts,
            outcome1.best_idx,
        )
        .best_value;

        // Round 2: shares the same tree (rounds always do) but is forced to
        // be cut on its very first simulation by a backdated clock --
        // deterministic, not a race.
        let backdated = Instant::now() - Duration::from_secs(3600);
        let outcome2 = searcher.run_gumbel_round(
            &mut nodes,
            &rs,
            &root_children,
            &gumbel_noise,
            &logits,
            &order,
            m_initial,
            num_fases,
            16,
            &opts,
            v_root,
            Some(Duration::from_millis(1)),
            &AtomicBool::new(false),
            backdated,
            &mut total_simulated,
        );
        assert!(
            outcome2.time_cut,
            "round 2 must be cut for this test to exercise the discard path"
        );
        let best_value_2 = gumbel_policy_snapshot(
            &nodes,
            &root_children,
            &logits,
            v_root,
            &opts,
            outcome2.best_idx,
        )
        .best_value;

        // The two must actually differ: round 2 forced a few more
        // simulations through the tree before being cut. If it did not move
        // `best_value` at all, this test would pass even against the bug it
        // exists to catch (reading `best_value` from whatever the tree looks
        // like when the call returns, rather than from the frozen snapshot
        // of the last completed round).
        assert!(
            (best_value_1 - best_value_2).abs() > 1e-6,
            "round 2 must move best_value for this fixture, or this test does not exercise the \
             freeze rule at all: {best_value_1} vs {best_value_2}"
        );

        // What `search_gumbel`'s own loop does when a round's outcome has
        // `time_cut == true` and a previous round already completed is
        // `if outcome.time_cut && result.is_some() { break; }`: `best_value_2`
        // and the rest of its snapshot are simply never looked at again, and
        // the call reports `best_value_1` -- exactly the value captured
        // above, before round 2 ran at all.
    }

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
        let report_plain = plain.search_gumbel(&pos, &rs, Budget::nodes(64), &opts, 5);

        let mut watched = MctsSearcher::for_gumbel(UniformRollout::new(3));
        let never_cancel = AtomicBool::new(false);
        let report_watched = watched.search_gumbel_watched(
            &pos,
            &rs,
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
            Budget::nodes(64),
            &opts,
            5,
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
            Budget::nodes(64),
            &opts,
            5,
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
            Budget::nodes(64),
            &opts,
            1,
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
    fn search_gumbel_discards_a_clock_cut_rounds_simulations_from_policy_target_and_visits() {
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
        // What *does* distinguish "the aborted round's work was discarded"
        // from "it leaked into the report" is `report.nodes` (total
        // simulations run across every round, including a discarded one,
        // per `GumbelReport::nodes`'s own contract) versus the total visits
        // reflected in `report.visits` (every simulation forces exactly one
        // root child, so this sum equals the total simulations run across
        // only the *completed* rounds folded into the frozen snapshot).
        // Before this fix, the two were always equal (the report always
        // reflected the live tree, aborted round included); after it, a
        // real discard makes `report.nodes` strictly greater. Run across
        // many seeds so the assertion does not depend on any one of them
        // happening to hit a cut mid-round.
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let opts = gumbel_opts(8, 8);
        let mut saw_a_real_discard = false;
        for seed in 0..40u64 {
            let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(seed + 1));
            let report = searcher.search_gumbel(
                &pos,
                &rs,
                Budget::time(std::time::Duration::from_millis(40)),
                &opts,
                seed,
            );
            let visited_total: u64 = report.visits.iter().map(|&(_, v)| u64::from(v)).sum();
            assert!(
                visited_total <= report.nodes,
                "seed {seed}: visited_total ({visited_total}) must never exceed report.nodes \
                 ({}), which counts every simulation including a discarded round's",
                report.nodes
            );
            if visited_total < report.nodes {
                saw_a_real_discard = true;
            }
        }
        assert!(
            saw_a_real_discard,
            "none of the 40 seeds showed a discarded round's simulations excluded from \
             report.visits -- the scenario needs adjusting to actually exercise the discard path"
        );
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
        let report_without = without_stop.search_gumbel(&pos, &rs, budget, &opts_without, 1);

        let mut with_stop = MctsSearcher::for_gumbel(ConstEval { value: 1.0 });
        let opts_with = GumbelOptions {
            early_stop: Some(EarlyStopHeuristic {
                stable_rounds: 2,
                saturation: 0.5,
            }),
            ..gumbel_opts(4, 8)
        };
        let report_with = with_stop.search_gumbel(&pos, &rs, budget, &opts_with, 1);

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
}
