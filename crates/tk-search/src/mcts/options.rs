//! Search options: [`Selection`], [`MctsOptions`], [`GumbelOptions`],
//! [`EarlyStopHeuristic`] and the [`QScale`] rescaling helper.

/// How a node picks the child to descend into (ADR 0016 D2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Selection {
    /// Classic UCT: `Q + c * sqrt(ln(N_parent + 1) / (n_child + 1))`. Used by
    /// the network-free baseline agent.
    Uct {
        /// Exploration constant.
        c: f32,
    },
    /// AlphaZero's PUCT: `Q + c(N_parent) * P(s, a) * sqrt(N_parent) / (1 +
    /// n_child)`. With `c_base = None`, `c(N_parent) = c_puct` (constant,
    /// the original, bit-identical behaviour). With `c_base = Some(base)`,
    /// `c(N_parent) = c_puct + ln((1 + N_parent + base) / base)`
    /// (AlphaZero's own growing-exploration schedule, roadmap 4.7): the
    /// coefficient grows (very slowly, logarithmically) with the parent's
    /// visit count instead of staying fixed for the whole search.
    Puct {
        /// `c_init`: the exploration constant at `N_parent = 0`, and the
        /// constant coefficient for every `N_parent` when `c_base` is
        /// `None`.
        c_puct: f32,
        /// `c_base` of AlphaZero's growing-exploration schedule. `None`
        /// keeps the coefficient constant at `c_puct` (today's behaviour,
        /// bit-identical); this is a measured-experiment switch (roadmap
        /// 4.7) and stays `None` by default everywhere in this codebase
        /// until an SPRT picks a winner.
        c_base: Option<f32>,
    },
}

/// How a real terminal position is valued inside the MCTS tree (temporary
/// measurement switch, ADR 0021 D7: a match decides it and the loser is
/// deleted).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TerminalValue {
    /// The stone margin over the total stones (`margin_for_mover / total`),
    /// e.g. a win by 4 stones is `+0.025`. What the plain [`MctsOptions`]
    /// search and the UCT rollouts always use.
    Margin,
    /// The game result from the mover's point of view: `+1` win, `-1` loss,
    /// `0` draw; the semantics the AlphaZero network's value head is trained
    /// on.
    #[default]
    Result,
}

/// Options for [`crate::mcts::MctsSearcher`].
#[derive(Debug, Clone, Copy)]
pub struct MctsOptions {
    /// Node-selection formula.
    pub selection: Selection,
}

/// Options for [`crate::mcts::MctsSearcher::search_gumbel`] (ADR 0016 D7, addendum "Paso
/// 4"): Gumbel top-*k* + *sequential halving* in the root, [`Selection::Puct`]
/// (without Gumbel noise) everywhere else in the tree.
#[derive(Debug, Clone, Copy)]
pub struct GumbelOptions {
    /// Size of the first round under a time-only budget (roadmap §5): with
    /// no node cap, `search_gumbel` doubles the round size until one would
    /// not fit the clock, then sizes the last round to what fits, starting
    /// from `max(root_simulations, m_initial)`. A [`tk_core::Budget::nodes`]
    /// budget uses that node cap directly instead and ignores this field.
    pub root_simulations: u32,
    /// Ceiling `m` on the number of candidates sampled at the root via the
    /// Gumbel-top-*k* trick; the actual candidate count is
    /// `min(m, legal_moves)`.
    pub m: usize,
    /// `c_visit` term of Gumbel's monotonic transform `sigma`.
    pub c_visit: f32,
    /// `c_scale` term of Gumbel's monotonic transform `sigma`.
    pub c_scale: f32,
    /// PUCT exploration constant (`c_init`) used at every non-root node
    /// (plain [`Selection::Puct`], no Gumbel noise there).
    pub c_puct: f32,
    /// `c_base` of AlphaZero's growing-exploration schedule, forwarded to
    /// [`Selection::Puct::c_base`] at every non-root node. `None` (the
    /// default everywhere in this codebase) keeps the coefficient constant
    /// at `c_puct`, bit-identical to the behaviour before this field
    /// existed; see [`Selection::Puct`]'s own doc comment for the formula.
    pub c_base: Option<f32>,
    /// How a real terminal position met in the tree (or at the root) is
    /// valued; see [`TerminalValue`]. The MCTS-Solver proofs are unaffected.
    pub terminal_value: TerminalValue,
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

/// Heuristic early-stop for [`crate::mcts::MctsSearcher::search_gumbel`]'s anytime round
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
/// stopped looking at. Contrast [`crate::mcts::MctsSearcher::search_gumbel_resumable`]'s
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
    /// [`crate::mcts::MctsSearcher::search_gumbel_resumable`]/[`crate::mcts::MctsSearcher::continue_gumbel_session`]
    /// — a "think more" call re-establishes stability on its own rounds
    /// rather than trusting a count carried over from before it, since the
    /// larger round sizes a continuation runs can behave differently from
    /// the smaller ones that came before it.
    pub stable_rounds: u32,
    /// Saturation threshold on `completedQ`'s own `[-1, 1]` scale: a round
    /// counts as saturated when `completedQ(best_move).abs() >= saturation`.
    pub saturation: f32,
}

/// Lower bound on a [`QScale`]'s denominator (`max - min` of the values it
/// was built from): a position where every `completedQ` and `v_root` happen
/// to coincide (a common case — an untouched round, or a position with no
/// signal at all) would otherwise divide by zero.
pub(super) const Q_RANGE_EPSILON: f32 = 1e-6;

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
pub(super) struct QScale {
    min: f32,
    pub(super) inv_den: f32,
}

impl QScale {
    /// The identity: `apply(q)` returns `q` **bit for bit**, for every
    /// finite `q`. This is what [`GumbelOptions::normalise_q`]`== false`
    /// uses, so that turning normalisation on/off never perturbs a single
    /// bit of the pre-Fase-7 output (a hard requirement: an Elo comparison
    /// or an SPRT run under the old behaviour must stay reproducible).
    pub(super) const IDENTITY: QScale = QScale {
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
    pub(super) fn from_values(qs: impl IntoIterator<Item = f32>, v_root: f32) -> Self {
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
    pub(super) fn apply(self, q: f32) -> f32 {
        (q - self.min) * self.inv_den
    }
}
