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
