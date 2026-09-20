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

    /// Evaluates several leaves at once (roadmap 1.2,
    /// `docs/plans/search-speed.md` §4.1). The default implementation calls
    /// [`LeafEvaluator::evaluate`] per item, in `items` order, so existing
    /// evaluators (e.g. [`UniformRollout`]) keep working unchanged; a
    /// network-backed evaluator overrides this with a single batched
    /// inference call instead of one per leaf (`tk_agents::net_eval::NetworkEvaluator`).
    fn evaluate_batch(&mut self, rs: &Ruleset, items: &[(Position, MoveList)]) -> Vec<LeafEval> {
        items.iter().map(|(p, l)| self.evaluate(rs, p, l)).collect()
    }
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

/// Scores every entry of `candidates` by `gumbel_a + logit_a +
/// sigma(completedQ(a))` and returns the top `keep` (ADR 0016 addendum "Paso
/// 4"): the halving step [`MctsSearcher::run_gumbel_round`] applies after
/// every batch of new simulations.
///
/// A free function, not a method, because it touches no evaluator state,
/// only `nodes`' already-updated statistics -- which is also why it is
/// factored out at all (review fix, 2026-09-20): a test-only candidate-major
/// reference implementation of one halving round (kept solely to check that
/// roadmap 1.2's repetition-major batching does not change a *deterministic*
/// evaluator's output, `search_gumbel` test module) needs the exact same
/// scoring/halving arithmetic `run_gumbel_round` uses, so both call this
/// instead of each keeping their own copy that could silently drift apart.
#[allow(clippy::too_many_arguments)]
fn halve_candidates(
    nodes: &[Node],
    root_children: &[(Move, usize)],
    candidates: &[usize],
    gumbel_noise: &[f32],
    logits: &[f32],
    opts: &GumbelOptions,
    v_root: f32,
    keep: usize,
) -> Vec<usize> {
    let max_n = candidates
        .iter()
        .map(|&idx| nodes[root_children[idx].1].visits)
        .max()
        .unwrap_or(0);
    // Scale over the *live* candidate set of this halving step, not every
    // root child (`gumbel_policy_snapshot`'s own scale) — the same ADR 0016
    // D7 asymmetry `max_n` above already follows.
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
    schedule_n: u32,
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
    last_rate: Option<f64>,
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
/// (`experiments/ELO.md` §"Anomaly: `uct` runs out of clock at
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
/// and ~42k simulations/s, 2,000,000 nodes was reached at a budget of about
/// 6.7 s, well past the 3.3 s longest single budget of a `60000+600` game.
/// **Batched inference (same day) doubled the rate to ~85k simulations/s,
/// which halves that threshold to about 3.4 s** — no longer comfortably
/// past the budgets this project plays. The cap still did not bind in any
/// measured search, but it is now close enough that the next speedup is
/// the point to re-check it, not something to assume.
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
    /// Pool of reusable, empty root-to-leaf path buffers for
    /// [`MctsSearcher::run_batch`]'s batched descent collection (roadmap 1.2,
    /// `docs/plans/search-speed.md` §4.2-4.3): see
    /// [`MctsSearcher::take_path_buf`]/[`MctsSearcher::return_path_buf`].
    descent_path_pool: Vec<Vec<usize>>,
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
    /// `CHECK_EVERY` (1) simulations for [`MctsSearcher::search`]'s plain
    /// UCT/PUCT loop; once per *batch* of up to `current_m` simulations for
    /// this Gumbel path, since roadmap 1.2 collects a whole batch's worth of
    /// descents before any of them resolves -- see the check's own site in
    /// [`MctsSearcher::run_gumbel_round`] for the worst-case overshoot this
    /// implies -- plus once between rounds): once observed set, the round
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
        // `schedule_n` (not `round_n`): this is the pure doubling
        // progression `GumbelSession` persists, kept separate from
        // whatever size a clock-constrained round actually runs
        // (`GumbelSession::schedule_n`'s own doc comment; `docs/roadmap.md`
        // item 1.7, second half).
        let mut schedule_n: u32 = match (budget.nodes, budget.time) {
            (Some(n), _) => (n.min(u64::from(u32::MAX)) as u32).max(1),
            (None, Some(_)) => opts
                .root_simulations
                .max(u32::try_from(m_initial).unwrap_or(u32::MAX))
                .max(1),
            (None, None) => opts.root_simulations.max(1),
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
                &mut schedule_n,
                &mut total_simulated,
                &mut result,
                &mut last_rate,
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
            schedule_n,
            last_rate,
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
                (None, Some(_)) => session
                    .schedule_n
                    .saturating_mul(2)
                    .max(u32::try_from(session.m_initial).unwrap_or(u32::MAX))
                    .max(1),
                // No explicit new budget at all: nothing tells this call to
                // grow the schedule, so it does not -- one more round the
                // same size as the last.
                (None, None) => session.schedule_n.max(1),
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
            session.result.clone(),
        );
        (report, session)
    }

    /// Runs anytime rounds against `budget` until the schedule says to stop,
    /// shared by [`MctsSearcher::search_gumbel_resumable`] (a fresh
    /// `schedule_n`/`total_simulated`/`result`/`last_rate`) and
    /// [`MctsSearcher::continue_gumbel_session`] (the same four, carried
    /// over from a previous call) — the exact loop `search_gumbel_watched`
    /// used to run inline before Fase 7 Bloque 3 factored it out so both
    /// callers share one copy of it, not two that could drift apart.
    ///
    /// `single_round` (`budget.nodes.is_some() || budget.time.is_none()`) is
    /// recomputed from `budget` every call, deliberately: whether *this*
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
        schedule_n: &mut u32,
        total_simulated: &mut u64,
        result: &mut Option<(usize, GumbelSnapshot)>,
        last_rate: &mut Option<f64>,
    ) {
        let single_round = budget.nodes.is_some() || budget.time.is_none();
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
                nodes,
                rs,
                root_children,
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

            // One batch per repetition, one descent per live candidate
            // (roadmap 1.2, `docs/plans/search-speed.md` §4.3): this is the
            // candidate axis §2 of that plan identifies as the batch axis,
            // repeated `sims_per_candidate` times. Grouping *within* one
            // candidate's own repeats instead would need virtual loss
            // (`MctsSearcher::run_batch`'s own doc comment); grouping across
            // live candidates does not, because they share only the root.
            'rep_loop: for _ in 0..sims_per_candidate {
                if round_simulated >= round_n {
                    round_budget_hit = true;
                    break 'rep_loop;
                }
                // Wall-clock/`cancel` check, now at batch granularity
                // instead of every `CHECK_EVERY` (1) simulation: before this
                // change, a check preceded *every* simulation, so a deadline
                // could only be missed by the last simulation's own latency.
                // A batch now resolves `candidates.len()` simulations (up to
                // `current_m`) before the next point this can be observed,
                // so the worst-case overshoot past `time_limit`/`cancel`
                // grows by at most `current_m - 1` simulations' worth of
                // work versus before -- in `kazakh`, `current_m <= 9`.
                let timed_out = time_limit.is_some_and(|limit| start.elapsed() > limit);
                // Fase 7 Bloque 1+2: `cancel` is checked at exactly the same
                // cadence as the wall clock and treated identically
                // (`time_cut` covers both from here on) -- see
                // `run_gumbel_round`'s own doc comment for why folding the
                // two together is deliberate, not a naming shortcut.
                if timed_out || cancel.load(Ordering::Relaxed) {
                    time_cut = true;
                    break 'rep_loop;
                }

                // Trim this batch to `round_n`'s remaining budget (review
                // fix, 2026-09-20): `round_n` need not be a multiple of
                // `current_m`, and a batch is atomic (it always resolves in
                // full once started, `run_batch`'s own doc comment), so
                // whenever fewer than `current_m` simulations remain, only
                // the first `remaining` live candidates get one this
                // repetition -- `report.nodes` must never exceed `round_n`
                // by more than this loop's own wall-clock/`cancel` check
                // already allows, the same guarantee the pre-batching,
                // one-simulation-at-a-time loop gave. A prefix of
                // `candidates` still holds no duplicate, so `run_batch`'s
                // own invariant is unaffected.
                let remaining = (round_n - round_simulated) as usize;
                let batch: &[usize] = if remaining < candidates.len() {
                    round_budget_hit = true;
                    &candidates[..remaining]
                } else {
                    &candidates
                };
                let batch_len = batch.len() as u32;

                self.run_batch(nodes, rs, root_children, batch, opts.c_puct);
                round_simulated += batch_len;
                *total_simulated += u64::from(batch_len);

                if round_budget_hit {
                    break 'rep_loop;
                }
            }

            // Best-effort cutoff (ADR 0016 addendum "Paso 4"): once this
            // round's budget or the wall clock cuts it short, the surviving
            // candidate is whichever ranks best right now, regardless of how
            // far the normal halving schedule would otherwise have gone.
            let cut_short = time_cut || round_budget_hit;
            let keep = if cut_short { 1 } else { current_m.div_ceil(2) };
            candidates = halve_candidates(
                nodes,
                root_children,
                &candidates,
                gumbel_noise,
                logits,
                opts,
                v_root,
                keep,
            );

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
    ///
    /// Kept as a single call (roadmap 1.2, `docs/plans/search-speed.md` §4.2)
    /// so [`MctsSearcher::search`] (plain UCT/PUCT, not Gumbel) does not
    /// change behaviour at all: it is now exactly [`descend_with`] +
    /// [`LeafEvaluator::evaluate`] + [`finish_simulation`], the same three
    /// steps [`MctsSearcher::run_batch`] runs across several simulations at
    /// once for [`MctsSearcher::search_gumbel`].
    fn simulate_with(
        &mut self,
        nodes: &mut Vec<Node>,
        rs: &Ruleset,
        selection: Selection,
        forced_root_child: Option<usize>,
    ) -> u8 {
        let path = std::mem::take(&mut self.path);
        let descent = descend_with(nodes, rs, selection, forced_root_child, path);
        let leaf_eval = match &descent.leaf {
            DescentLeaf::Terminal(_) => None,
            DescentLeaf::Eval(pos, legal) => Some(self.evaluator.evaluate(rs, pos, legal)),
        };
        let (depth, path) = finish_simulation(nodes, rs, descent, leaf_eval);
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
    fn expand(&mut self, nodes: &mut Vec<Node>, idx: usize, rs: &Ruleset) -> f32 {
        let pos = nodes[idx].pos;
        let legal = pos.legal_move_list(rs);
        let leaf = self.evaluator.evaluate(rs, &pos, &legal);
        finish_expand(nodes, idx, &pos, &legal, leaf, rs)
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
    fn take_path_buf(&mut self) -> Vec<usize> {
        self.descent_path_pool.pop().unwrap_or_default()
    }

    /// Returns a path buffer emptied by [`finish_simulation`] to the pool for
    /// [`MctsSearcher::take_path_buf`] to hand out again, keeping its
    /// already-grown capacity instead of dropping it.
    fn return_path_buf(&mut self, buf: Vec<usize>) {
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
    fn run_batch(
        &mut self,
        nodes: &mut Vec<Node>,
        rs: &Ruleset,
        root_children: &[(Move, usize)],
        candidates: &[usize],
        c_puct: f32,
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

        let selection = Selection::Puct { c_puct };
        let mut descents: Vec<Descent> = Vec::with_capacity(candidates.len());
        for &cand in candidates {
            let path = self.take_path_buf();
            let root_child = root_children[cand].1;
            descents.push(descend_with(nodes, rs, selection, Some(root_child), path));
        }

        let eval_items: Vec<(Position, MoveList)> = descents
            .iter()
            .filter_map(|d| match &d.leaf {
                DescentLeaf::Eval(pos, legal) => Some((*pos, *legal)),
                DescentLeaf::Terminal(_) => None,
            })
            .collect();
        let mut eval_results = self.evaluator.evaluate_batch(rs, &eval_items).into_iter();

        for descent in descents {
            let leaf_eval = match &descent.leaf {
                DescentLeaf::Terminal(_) => None,
                DescentLeaf::Eval(..) => Some(eval_results.next().expect(
                    "evaluate_batch must return exactly one LeafEval per input item, in order",
                )),
            };
            let (_, path) = finish_simulation(nodes, rs, descent, leaf_eval);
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
struct Descent {
    /// Root-to-leaf path of node indices, in descent order (root first).
    path: Vec<usize>,
    /// The leaf reached: `path`'s last entry. Kept alongside `path` (instead
    /// of read back from it) because [`DescentLeaf::Eval`] already needs to
    /// borrow this exact node's own `pos`/legal moves, computed once here
    /// rather than re-read from `nodes[*path.last()]` later.
    leaf_idx: usize,
    /// What was found at the leaf.
    leaf: DescentLeaf,
}

/// What [`descend_with`] found at the end of one descent.
enum DescentLeaf {
    /// The leaf was already terminal: its value, from the terminal
    /// position's own point of view (`pos.side()` at that node).
    Terminal(f32),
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
fn descend_with(
    nodes: &[Node],
    rs: &Ruleset,
    selection: Selection,
    forced_root_child: Option<usize>,
    mut path: Vec<usize>,
) -> Descent {
    path.clear();
    path.push(0usize);
    let mut current = 0usize;

    let leaf = loop {
        if let Some(outcome) = nodes[current].terminal {
            break DescentLeaf::Terminal(outcome_value(rs, &nodes[current].pos, &outcome));
        }
        if !nodes[current].expanded {
            let pos = nodes[current].pos;
            let legal = pos.legal_move_list(rs);
            break DescentLeaf::Eval(pos, legal);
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
        path.push(current);
    };

    Descent {
        leaf_idx: current,
        path,
        leaf,
    }
}

/// Builds `idx`'s children from `leaf`'s priors (normalising them, falling
/// back to a uniform distribution over `legal` if they do not sum to
/// something positive, [`LeafEval::priors`]'s own doc comment) and marks
/// `idx` expanded. Returns the node's own value.
///
/// Shared by [`MctsSearcher::expand`] (the single-leaf path `search` and
/// `search_gumbel`'s own root expansion use) and [`finish_simulation`] (the
/// batched path) so this logic exists in exactly one place.
fn finish_expand(
    nodes: &mut Vec<Node>,
    idx: usize,
    pos: &Position,
    legal: &MoveList,
    leaf: LeafEval,
    rs: &Ruleset,
) -> f32 {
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
        let mut child_pos = *pos;
        let _ = child_pos.make_move(rs, *mv);
        let child = Node::new(child_pos, Some(idx), priors[i], rs);
        let child_idx = nodes.len();
        nodes.push(child);
        nodes[idx].children.push((*mv, child_idx));
    }
    nodes[idx].expanded = true;
    leaf.value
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
fn finish_simulation(
    nodes: &mut Vec<Node>,
    rs: &Ruleset,
    descent: Descent,
    leaf_eval: Option<LeafEval>,
) -> (u8, Vec<usize>) {
    let Descent {
        path,
        leaf_idx,
        leaf,
    } = descent;

    let leaf_value = match leaf {
        DescentLeaf::Terminal(v) => v,
        DescentLeaf::Eval(pos, legal) => {
            let leaf_eval = leaf_eval
                .expect("finish_simulation: an Eval leaf requires a LeafEval to finish it");
            finish_expand(nodes, leaf_idx, &pos, &legal, leaf_eval, rs)
        }
    };

    let mut value = leaf_value;
    for &idx in path.iter().rev() {
        nodes[idx].visits += 1;
        nodes[idx].value_sum += value;
        value = -value;
    }
    let depth = u8::try_from(path.len() - 1).unwrap_or(u8::MAX);
    (depth, path)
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
        // (`experiments/ELO.md` §"Anomaly: `uct` runs out of clock at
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
        //
        // **Re-pinned 2026-09-20 (roadmap 1.2, batched inference,
        // `docs/plans/search-speed.md` §4):** `best_value` and every
        // non-zero entry of `policy_target`/`visits` changed from the
        // values above this comment's original capture. This is not
        // `normalise_q` regressing: it is `run_gumbel_round`'s own loop
        // changing from candidate-major (exhaust one candidate's entire
        // `sims_per_candidate` allotment, then move to the next) to
        // repetition-major (one descent per live candidate, repeated
        // `sims_per_candidate` times -- the batch axis roadmap 1.2 needs so
        // several candidates' leaves can share one `evaluate_batch` call).
        // Both halving steps of this exact scenario have `sims_per_candidate
        // > 1` (8, then 16), so interleaving candidates differently changes
        // which slice of `UniformRollout`'s single shared, stateful
        // `Xorshift64` stream each candidate's *later* repetitions draw
        // their random rollout from -- even though every candidate's own
        // subtree stays disjoint from every other's, the actual numbers a
        // rollout returns depend on where in that one shared stream it
        // happened to start. `completed_q`, and so `best_value`, is an
        // average of those backpropagated values, so it moves; `visits`
        // moves too because *which* candidate looks best mid-halving (and so
        // survives to the next step, where it gets far more visits) is
        // decided by those same noisy estimates -- indices 2 and 6 swap
        // which one ends up with 24 visits instead of 8 here, a real
        // structural difference, not rounding. What does **not** change is
        // the move actually chosen (`best_move`, asserted first, right
        // below, unchanged), `root_value` (computed once at root expansion,
        // before any halving round runs) and `report.nodes` (still exactly
        // 64: the round completes its full schedule, unaffected).
        // `NetworkEvaluator` (the production evaluator) has no RNG of its
        // own, so none of this applies to it -- `evaluate`/`evaluate_batch`
        // are pure functions of their input there, and
        // `run_batch_matches_evaluating_one_descent_at_a_time` above proves
        // batching cannot perturb a stateless evaluator's result at all.
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let legal = pos.legal_move_list(&rs);
        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(3));
        let report = searcher.search_gumbel(&pos, &rs, Budget::nodes(64), &gumbel_opts(64, 4), 5);

        assert_eq!(report.best_move, legal.as_slice()[8]);
        assert_eq!(report.best_value.to_bits(), 1_030_763_152u32);
        assert_eq!(report.root_value.to_bits(), 1_050_129_446u32);
        assert_eq!(report.nodes, 64);

        let expected_policy_bits: [u32; 9] = [
            1_045_220_557,
            1_045_220_557,
            745_756_554,
            1_045_220_557,
            1_045_220_557,
            750_089_380,
            773_334_574,
            1_045_220_557,
            832_455_853,
        ];
        let expected_visits: [u32; 9] = [0, 0, 8, 0, 0, 8, 24, 0, 24];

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
    fn continue_gumbel_session_first_round_uses_the_carried_rate_instead_of_wasting_the_whole_budget(
    ) {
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
                Budget::nodes(5_000),
                &opts,
                1,
                &AtomicBool::new(false),
                &mut |_| {},
            );
            let session =
                session.expect("a non-terminal root with several candidates returns a session");
            (searcher, report, session)
        };
        let visited_of = |report: &GumbelReport| -> u64 {
            report.visits.iter().map(|&(_, v)| u64::from(v)).sum()
        };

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
            Budget::nodes(2_000),
            &opts,
            1,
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
            let report = searcher.search_gumbel(&pos, &rs, Budget::time(MOVETIME), &opts, seed);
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
            let report = searcher.search_gumbel(&pos, &rs, Budget::time(MOVETIME), &opts, seed);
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
        let doubled_boundary = (1..round_times.len())
            .rfind(|&i| round_times[i] >= round_times[i - 1].saturating_mul(2));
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

    // --- Roadmap 1.2 (`docs/plans/search-speed.md` §4): batched inference ---

    /// Compares every [`Node`] two mirrored arenas hold, field by field,
    /// `f32` fields compared by [`f32::to_bits`] so this is a bit-exact
    /// check, not an approximate one: what
    /// `run_batch_matches_evaluating_one_descent_at_a_time` needs to tell
    /// "batched and one-at-a-time produced literally the same tree" from
    /// "close enough".
    fn assert_node_arenas_match_exactly(a: &[Node], b: &[Node]) {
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
                na.prior.to_bits(),
                nb.prior.to_bits(),
                "node {i}: prior differs"
            );
            assert_eq!(na.expanded, nb.expanded, "node {i}: expanded differs");
            assert_eq!(na.terminal, nb.terminal, "node {i}: terminal differs");
            assert_eq!(
                na.children.iter().copied().collect::<Vec<_>>(),
                nb.children.iter().copied().collect::<Vec<_>>(),
                "node {i}: children differ"
            );
        }
    }

    /// **The equivalence test roadmap 1.2 asks for** (`docs/plans/search-speed.md`
    /// §4.4), at the exact granularity where it is actually provable and not
    /// just empirically true: [`MctsSearcher::run_batch`] collects one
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
    /// (`MctsSearcher::run_batch`'s own doc comment) -- so candidate A's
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
            let mut nodes = vec![Node::new(pos, None, 1.0, &rs)];
            let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(seed));
            searcher.expand(&mut nodes, 0, &rs);
            let root_children: Vec<(Move, usize)> = nodes[0].children.iter().copied().collect();
            (nodes, searcher, root_children)
        };

        let (mut nodes_batched, mut searcher_batched, root_children) = build_root();
        let (mut nodes_sequential, mut searcher_sequential, root_children_seq) = build_root();
        assert_eq!(
            root_children, root_children_seq,
            "both mirrored root expansions must produce the same tree"
        );

        // A handful of live candidates, not every legal move: the same
        // "some but not all root children" shape a real halving step has.
        let candidates: Vec<usize> = (0..root_children.len().min(4)).collect();
        let c_puct = 1.5;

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
        let sequential_round = |searcher: &mut MctsSearcher<UniformRollout>,
                                nodes: &mut Vec<Node>| {
            for &cand in &candidates {
                let path = searcher.take_path_buf();
                let root_child = root_children_seq[cand].1;
                let descent = descend_with(
                    nodes,
                    &rs,
                    Selection::Puct { c_puct },
                    Some(root_child),
                    path,
                );
                let leaf_eval = match &descent.leaf {
                    DescentLeaf::Terminal(_) => None,
                    DescentLeaf::Eval(p, l) => Some(searcher.evaluator.evaluate(&rs, p, l)),
                };
                let (_, path) = finish_simulation(nodes, &rs, descent, leaf_eval);
                searcher.return_path_buf(path);
            }
        };

        for round in 0..4 {
            searcher_batched.run_batch(
                &mut nodes_batched,
                &rs,
                &root_children,
                &candidates,
                c_puct,
            );
            sequential_round(&mut searcher_sequential, &mut nodes_sequential);
            assert_node_arenas_match_exactly(&nodes_batched, &nodes_sequential);
            // Sanity check on the warm-up itself: by the last round, at
            // least one candidate's subtree must be deep enough that
            // `best_child` was actually consulted (parent index != 0),
            // otherwise this test would still only be exercising depth-1
            // descents and the fix above would be a no-op.
            if round == 3 {
                assert!(
                    nodes_batched
                        .iter()
                        .any(|n| matches!(n.parent, Some(p) if p != 0)),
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
    fn run_gumbel_round_candidate_major<E: LeafEvaluator>(
        searcher: &mut MctsSearcher<E>,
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
                    let path = searcher.take_path_buf();
                    let root_child = root_children[cand].1;
                    let descent = descend_with(
                        nodes,
                        rs,
                        Selection::Puct {
                            c_puct: opts.c_puct,
                        },
                        Some(root_child),
                        path,
                    );
                    let leaf_eval = match &descent.leaf {
                        DescentLeaf::Terminal(_) => None,
                        DescentLeaf::Eval(p, l) => Some(searcher.evaluator.evaluate(rs, p, l)),
                    };
                    let (_, path) = finish_simulation(nodes, rs, descent, leaf_eval);
                    searcher.return_path_buf(path);
                    round_simulated += 1;
                }
            }

            let keep = current_m.div_ceil(2);
            candidates = halve_candidates(
                nodes,
                root_children,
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
    /// Deliberately compares outputs, not node arenas (unlike
    /// `run_batch_matches_evaluating_one_descent_at_a_time`): the two loops
    /// visit the same leaves in a different relative order across
    /// candidates, so `expand`'s `nodes.push` calls land at different arena
    /// indices between the two -- the trees are isomorphic, not identical as
    /// arrays. Only the move-keyed outputs are guaranteed to agree, and
    /// those are what a caller of `search_gumbel` actually sees.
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
        let mut nodes_ref = vec![Node::new(pos, None, 1.0, &rs)];
        let mut searcher_ref = MctsSearcher::for_gumbel(ConstEval { value: 0.3 });
        let v_root = searcher_ref.expand(&mut nodes_ref, 0, &rs);
        let root_children_ref: Vec<(Move, usize)> = nodes_ref[0].children.iter().copied().collect();
        let num_legal = root_children_ref.len();
        let mut grng = Xorshift64::new(seed);
        let gumbel_noise: Vec<f32> = (0..num_legal).map(|_| grng.gumbel()).collect();
        let logits: Vec<f32> = root_children_ref
            .iter()
            .map(|&(_, child)| nodes_ref[child].prior.max(1e-9).ln())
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
            &mut nodes_ref,
            &rs,
            &root_children_ref,
            &gumbel_noise,
            &logits,
            &order,
            m_initial,
            num_fases,
            round_n,
            &opts,
            v_root,
        );
        let snapshot_ref = gumbel_policy_snapshot(
            &nodes_ref,
            &root_children_ref,
            &logits,
            v_root,
            &opts,
            best_idx_ref,
        );

        let mut searcher_real = MctsSearcher::for_gumbel(ConstEval { value: 0.3 });
        let report =
            searcher_real.search_gumbel(&pos, &rs, Budget::nodes(u64::from(round_n)), &opts, seed);

        assert_eq!(
            report.best_move, root_children_ref[best_idx_ref].0,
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

        fn evaluate_batch(
            &mut self,
            rs: &Ruleset,
            items: &[(Position, MoveList)],
        ) -> Vec<LeafEval> {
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
            let report = searcher.search_gumbel(&pos, &rs, Budget::UNLIMITED, &opts, seed);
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
    /// above does not catch this: its `Budget::UNLIMITED` config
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
        let report = searcher.search_gumbel(&pos, &rs, Budget::nodes(10), &opts, seed);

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
}
