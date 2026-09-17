//! Adapter wiring [`tk_net::PolicyValueNet`] into
//! [`tk_search::mcts::LeafEvaluator`] (Fase 5 Paso 3, ADR 0016 D3).
//!
//! `tk-search` defines the generic MCTS tree without knowing `tk-net`/`ort`
//! exist (ADR 0016 D3); `tk-net` in turn has no notion of which moves are
//! legal in a given position (it only produces one logit per source pit).
//! [`NetworkEvaluator`] is the piece that sits between the two: it turns a
//! [`tk_net::NetEval`] into the [`tk_search::mcts::LeafEval`] the tree
//! expects, masked and renormalised against the actual legal moves.

use tk_core::{Move, MoveList, Position, Ruleset};
use tk_net::PolicyValueNet;
use tk_search::mcts::{LeafEval, LeafEvaluator};

/// Turns a [`PolicyValueNet`]'s raw output into tree-ready priors and a
/// value, for one search (borrows the network rather than owning it, so the
/// same loaded network can back several searches/agents at once, same
/// pattern as `tk_search::Searcher`'s NNUE evaluator).
pub struct NetworkEvaluator<'a> {
    net: &'a PolicyValueNet,
}

impl<'a> NetworkEvaluator<'a> {
    /// Creates an evaluator over `net`.
    #[must_use]
    pub fn new(net: &'a PolicyValueNet) -> Self {
        NetworkEvaluator { net }
    }
}

impl<'a> LeafEvaluator for NetworkEvaluator<'a> {
    /// Evaluates `pos` with the network, masks the policy head's logits down
    /// to `legal`'s moves, and softmaxes only over those (the pits with no
    /// legal move in this position are not real alternatives here and must
    /// not compete for probability mass, ADR 0016 D3 consequences).
    ///
    /// `margin` from [`tk_net::NetEval`] is deliberately ignored, not just
    /// discarded into a bare `_`: it is a training-time auxiliary signal
    /// only (ADR 0016 D6), the tree never consumes it, so there is nothing
    /// for this adapter to do with it.
    ///
    /// **Known limitation, not a bug to fix here:** when
    /// `rs.tuzdik_mandatory` is `false`, `legal` can contain two moves with
    /// the same [`Move::source`] (the normal move and [`Move::declining`],
    /// which turns down an available tuzdik). The network has only one
    /// logit per source pit and cannot tell those two apart, so both moves
    /// read the same logit and that source pit ends up with twice the
    /// prior mass of a pit with a single available move. The policy head
    /// has at most [`tk_core::MAX_PITS_PER_SIDE`] outputs (brief §5 Fase 5)
    /// and this first version does not attempt to work around that; the
    /// main target rule set, `kazakh`, has `tuzdik_mandatory = true` by
    /// default, so this does not arise in the primary case.
    fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval {
        debug_assert!(!legal.is_empty(), "evaluate() requires a legal move");
        let net_eval = self.net.evaluate(rs, pos);

        let logits: Vec<f32> = legal
            .iter()
            .map(|mv| net_eval.policy_logits[mv.source() as usize])
            .collect();
        // Numerically stable softmax: subtract the max before exponentiating.
        let max_logit = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let exps: Vec<f32> = logits.iter().map(|&l| (l - max_logit).exp()).collect();
        let sum: f32 = exps.iter().sum();

        let priors: Vec<(Move, f32)> = legal
            .iter()
            .zip(exps.iter())
            .map(|(&mv, &e)| (mv, e / sum))
            .collect();

        LeafEval {
            priors,
            // `tk-net` documents (`crates/tk-net/src/lib.rs`) that `value`
            // is passed through from the network's own output *unclipped*
            // (the head might not end in `tanh`), while `LeafEval::value`
            // is contractually in `[-1, 1]` (the tree's own `debug_assert`
            // enforces it). This is exactly the seam where those two
            // contracts meet, so this is where the clamp belongs: an
            // `.onnx` exported without a bounded value head must not panic
            // every debug build or MCTS test that touches it.
            value: net_eval.value.clamp(-1.0, 1.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_search::mcts::{MctsOptions, MctsSearcher, Selection};

    fn fixture_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tk-net/tests/fixtures/dummy.onnx")
    }

    fn search_from(rs: &Ruleset, pos: &Position) {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let mut searcher = MctsSearcher::new(
            NetworkEvaluator::new(&net),
            MctsOptions {
                selection: Selection::Puct { c_puct: 1.5 },
                simulations: 50,
            },
        );
        let report = searcher.search(pos, rs, tk_core::Budget::nodes(50));
        assert!(
            pos.legal_move_list(rs).contains(report.best_move),
            "NetworkEvaluator-backed search must return a legal move"
        );
    }

    #[test]
    fn end_to_end_search_from_the_initial_position_plays_legally() {
        for rs in [Ruleset::kazakh(), Ruleset::bestemshi()] {
            let pos = Position::initial(&rs);
            search_from(&rs, &pos);
        }
    }

    #[test]
    fn end_to_end_search_after_a_few_moves_plays_legally() {
        for rs in [Ruleset::kazakh(), Ruleset::bestemshi()] {
            let mut pos = Position::initial(&rs);
            for _ in 0..3 {
                let legal = pos.legal_move_list(&rs);
                if legal.is_empty() || pos.is_terminal(&rs).is_some() {
                    break;
                }
                let mv = legal.as_slice()[0];
                let _ = pos.make_move(&rs, mv);
            }
            if pos.is_terminal(&rs).is_some() {
                continue;
            }
            search_from(&rs, &pos);
        }
    }
}

/// Direct tests of [`NetworkEvaluator::evaluate`]'s masking and
/// renormalisation, as opposed to `tests` above, which only checks
/// indirectly (through a full search) that the resulting move is legal --
/// that would not catch a masking bug that merely misplaces probability mass
/// among legal moves rather than producing an illegal one.
#[cfg(test)]
mod prior_masking_tests {
    use super::*;
    use std::collections::HashSet;
    use tk_core::Color;

    fn fixture_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tk-net/tests/fixtures/dummy.onnx")
    }

    /// Absolute tolerance for the priors summing to 1: the dummy fixture
    /// network is untrained (arbitrary weights), but a softmax over a
    /// non-empty set is exact in principle; this only allows for `f32`
    /// rounding.
    const SUM_TOLERANCE: f32 = 1e-4;

    /// Evaluates `pos` with `net` and checks every masking/renormalisation
    /// invariant `NetworkEvaluator::evaluate` must uphold, regardless of the
    /// (untrained, arbitrary) weights behind `net`: the priors cover exactly
    /// the legal moves -- neither more nor fewer --, they sum to 1 within
    /// `SUM_TOLERANCE`, none is negative, and no prior lands on a source pit
    /// that has no legal move.
    fn assert_priors_exactly_mask_and_renormalise(
        rs: &Ruleset,
        pos: &Position,
        net: &PolicyValueNet,
    ) {
        let legal = pos.legal_move_list(rs);
        assert!(!legal.is_empty(), "test position must have legal moves");

        let mut evaluator = NetworkEvaluator::new(net);
        let leaf = evaluator.evaluate(rs, pos, &legal);

        assert_eq!(
            leaf.priors.len(),
            legal.len(),
            "priors must have exactly one entry per legal move"
        );

        let legal_moves: HashSet<Move> = legal.iter().copied().collect();
        let prior_moves: HashSet<Move> = leaf.priors.iter().map(|&(mv, _)| mv).collect();
        assert_eq!(
            legal_moves, prior_moves,
            "priors must cover exactly the legal moves: no legal move missing, no illegal move present"
        );

        let sum: f32 = leaf.priors.iter().map(|&(_, p)| p).sum();
        assert!(
            (sum - 1.0).abs() <= SUM_TOLERANCE,
            "priors must sum to 1 (within tolerance), got {sum}"
        );

        let legal_sources: HashSet<u8> = legal.iter().map(|mv| mv.source()).collect();
        for &(mv, p) in &leaf.priors {
            assert!(p >= 0.0, "prior probability must not be negative: {p}");
            assert!(
                legal_sources.contains(&mv.source()),
                "prior on source pit {} which has no legal move",
                mv.source()
            );
        }
    }

    #[test]
    fn priors_exactly_mask_and_renormalise_from_the_initial_position() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        for rs in [Ruleset::kazakh(), Ruleset::bestemshi()] {
            let pos = Position::initial(&rs);
            assert_priors_exactly_mask_and_renormalise(&rs, &pos, &net);
        }
    }

    /// A hand-built ("pizarra") position where only one pit of the side to
    /// move has any stones: exactly one legal move. This is the sharpest
    /// possible check that masking does not leak probability mass onto the
    /// (many) pits with no legal move -- with only one legal move, that
    /// single prior must carry the entire mass (1.0) regardless of what the
    /// network's raw logits say about the other, illegal, pits.
    #[test]
    fn priors_exactly_mask_and_renormalise_with_a_single_legal_move() {
        let rs = Ruleset::bestemshi();
        // White row (absolute indices 0..5): only pit 0 has stones.
        // Black row (absolute indices 5..10): 5 stones in each of its pits.
        // Kazans split the remainder so the total stone count still adds up
        // to `rs.total_stones()` (50).
        let pits = [3, 0, 0, 0, 0, 5, 5, 5, 5, 5];
        let pos = Position::from_parts(&rs, &pits, [11, 11], [0, 0], Color::White, 40);
        assert!(
            pos.is_terminal(&rs).is_none(),
            "test position must not be terminal"
        );
        assert_eq!(
            pos.legal_move_list(&rs).len(),
            1,
            "test position must have exactly one legal move"
        );

        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        assert_priors_exactly_mask_and_renormalise(&rs, &pos, &net);
    }

    /// A hand-built near-terminal position: almost every stone already sits
    /// in a kazan, only a handful remain on the board, split across a
    /// couple of pits on each side.
    #[test]
    fn priors_exactly_mask_and_renormalise_near_the_end_of_the_game() {
        let rs = Ruleset::bestemshi();
        // White row: pits 0 and 1 hold one stone each, the rest are empty.
        // Black row: only pit 7 (absolute index) holds one stone.
        // Kazans hold the remaining 47 stones (24 + 23), well short of the
        // 26-stone majority threshold (`rs.total_stones() / 2 + 1`), so this
        // is not yet terminal.
        let pits = [1, 1, 0, 0, 0, 0, 0, 1, 0, 0];
        let pos = Position::from_parts(&rs, &pits, [24, 23], [0, 0], Color::White, 80);
        assert!(
            pos.is_terminal(&rs).is_none(),
            "test position must not be terminal"
        );
        assert_eq!(
            pos.legal_move_list(&rs).len(),
            2,
            "test position must have exactly two legal moves"
        );

        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        assert_priors_exactly_mask_and_renormalise(&rs, &pos, &net);
    }

    /// **Fallback-to-uniform path, not exercised here:** `LeafEval::priors`'
    /// own doc comment (`tk_search::mcts`) says the *tree* falls back to a
    /// uniform distribution if the sum of priors it receives is not
    /// positive -- but that fallback lives in `MctsSearcher`'s node
    /// expansion (`crates/tk-search/src/mcts.rs`), not in
    /// `NetworkEvaluator::evaluate` itself. `evaluate`'s own softmax always
    /// includes the logit equal to `max_logit`, whose term is `exp(0) =
    /// 1.0` exactly, so its `sum` is always `>= 1.0` and can never be
    /// non-positive -- there is no reachable input to `evaluate` (short of
    /// modifying `evaluate` itself, out of scope for this test file) that
    /// drives it into that fallback. See this task's final report for the
    /// same conclusion spelled out.
    #[test]
    fn evaluate_itself_can_never_produce_a_non_positive_sum() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let legal = pos.legal_move_list(&rs);
        let mut evaluator = NetworkEvaluator::new(&net);
        let leaf = evaluator.evaluate(&rs, &pos, &legal);
        let sum: f32 = leaf.priors.iter().map(|&(_, p)| p).sum();
        assert!(
            sum > 0.0,
            "evaluate's own softmax sum was non-positive: {sum}"
        );
    }
}
