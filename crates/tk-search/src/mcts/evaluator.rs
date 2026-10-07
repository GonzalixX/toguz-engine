//! Leaf evaluation: the [`LeafEvaluator`] trait and the network-free
//! [`UniformRollout`] baseline.

use tk_core::{Move, MoveList, Position, Ruleset};

use super::node::terminal_value;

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
pub(super) struct Xorshift64(u64);

impl Xorshift64 {
    /// Seeds the generator. Zero is not a valid xorshift64 state (it would
    /// stay zero forever), so it is remapped to a fixed non-zero constant.
    pub(super) fn new(seed: u64) -> Self {
        Xorshift64(if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        })
    }

    /// The next pseudo-random `u64`.
    pub(super) fn next_u64(&mut self) -> u64 {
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
    pub(super) fn below(&mut self, n: u32) -> u32 {
        debug_assert!(n > 0, "below() requires a positive bound");
        (((self.next_u64() >> 32) * u64::from(n)) >> 32) as u32
    }

    /// A sample from the standard Gumbel distribution (`-ln(-ln(U))`, `U`
    /// uniform in `(0, 1)`), used only by [`MctsSearcher::search_gumbel`]'s
    /// root sampling (ADR 0016 addendum "Paso 4"). `U` is clamped away from
    /// the open interval's edges so this never evaluates `ln(0.0)`.
    pub(super) fn gumbel(&mut self) -> f32 {
        let u = (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64);
        let u = u.clamp(1e-12, 1.0 - 1e-12);
        (-(-u.ln()).ln()) as f32
    }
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
        let value = terminal_value(pos, outcome.margin());
        LeafEval { priors, value }
    }
}
