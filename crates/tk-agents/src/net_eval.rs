//! Adapter wiring [`tk_net::PolicyValueNet`] into
//! [`tk_search::mcts::LeafEvaluator`] (Fase 5 Paso 3, ADR 0016 D3).
//!
//! `tk-search` defines the generic MCTS tree without knowing `tk-net`
//! exists (ADR 0016 D3); `tk-net` in turn has no notion of which moves are
//! legal in a given position (it only produces one logit per source pit).
//! [`NetworkEvaluator`] is the piece that sits between the two: it turns a
//! [`tk_net::NetEval`] into the [`tk_search::mcts::LeafEval`] the tree
//! expects, masked and renormalised against the actual legal moves.
//!
//! **Tablebase probe (Fase 6 Paso 3e).** [`NetworkEvaluator::with_tablebase`]
//! additionally wires in a [`tk_tablebase::Probe`]: when a leaf's stones in
//! play fall inside a loaded layer, the table's exact value replaces the
//! network's own value estimate for that leaf, the same "exact beats
//! estimated" substitution `tk-search::Searcher` already does for
//! alpha-beta (ADR 0014 Paso 4) — but the policy priors still come from the
//! network regardless; a tablebase has no notion of "priors", only exact
//! values, and masking/renormalisation is unaffected by whether the value
//! ends up tablebase- or network-sourced. Unlike the alpha-beta searcher,
//! there is no restriction to non-root nodes here:
//! [`tk_search::mcts::MctsSearcher`]'s `expand` always builds every child
//! from `legal` regardless of what
//! `evaluate` returns for `value` (ADR 0014 Paso 4's root restriction exists
//! only because alpha-beta's tablebase cut *skips* move generation
//! entirely at that node, which never happens here).
//!
//! **Scale mismatch, and how this module bridges it.** The tablebase stores
//! a stone margin ([`tk_tablebase::Probe::probe`]'s `Score`, ADR 0014 D2);
//! the network's value head is trained on the game's actual *result*
//! (`+1`/`-1`/an in-between margin-derived value for a draw-like outcome,
//! ADR 0016 addendum "Pasos 6 y 7" — not a stone count) and lives in
//! `[-1, 1]`, the scale [`LeafEval::value`] contracts to. Scaling the raw
//! stone margin by some constant to land in `[-1, 1]` would invent a
//! conversion factor with no principled value (how many stones equal a "sure
//! win"? this varies by ruleset and by how many stones remain in play).
//! Since a tablebase-covered position's outcome is exact game-theoretic
//! truth (perfect play from here to the end), the conversion this module
//! uses instead is the **sign** of the margin: a positive margin becomes
//! `1.0` (a proven win), a negative one `-1.0` (a proven loss), zero stays
//! `0.0` (a proven draw) — exactly the same units the value head itself was
//! trained on, with no invented constant, and it preserves the only
//! ordering that actually matters at this boundary (win > draw > loss); it
//! does collapse every winning margin to the same `1.0` (a 40-stone win and
//! a 1-stone win both saturate), but a proven win is the best possible
//! outcome regardless of margin, so that collapse matches how the rest of
//! this tree already treats a `value` of `1.0` — not distinguishing "how
//! winning", only "winning enough to fully prefer over any subtree with a
//! smaller value" (see `tablebase_value`'s own tests for the exact
//! boundary cases).

use tk_core::{Move, MoveList, Position, Ruleset, Score};
use tk_net::{NetEval, PolicyValueNet};
use tk_search::mcts::{LeafEval, LeafEvaluator};
use tk_tablebase::Probe;

/// Turns a [`PolicyValueNet`]'s raw output into tree-ready priors and a
/// value, for one search (borrows the network rather than owning it, so the
/// same loaded network can back several searches/agents at once, same
/// pattern as `tk_search::Searcher`'s NNUE evaluator).
pub struct NetworkEvaluator<'a> {
    net: &'a PolicyValueNet,
    /// Optional tablebase probe (Fase 6 Paso 3e), see the module doc
    /// comment. `None` when no tablebase was loaded: every leaf then uses
    /// the network's own value, exactly as before this addendum.
    tablebase: Option<&'a mut Probe>,
}

impl<'a> NetworkEvaluator<'a> {
    /// Creates an evaluator over `net`, with no tablebase.
    #[must_use]
    pub fn new(net: &'a PolicyValueNet) -> Self {
        NetworkEvaluator {
            net,
            tablebase: None,
        }
    }

    /// Creates an evaluator over `net` that additionally consults
    /// `tablebase` for an exact value at every leaf whose stones in play
    /// fall inside a loaded layer (Fase 6 Paso 3e, module doc comment).
    #[must_use]
    pub fn with_tablebase(net: &'a PolicyValueNet, tablebase: &'a mut Probe) -> Self {
        NetworkEvaluator {
            net,
            tablebase: Some(tablebase),
        }
    }

    /// Turns one [`tk_net::NetEval`] into a [`LeafEval`]: masks the policy
    /// head's logits down to `legal`'s moves and softmaxes only over those
    /// (the pits with no legal move in this position are not real
    /// alternatives here and must not compete for probability mass, ADR 0016
    /// D3 consequences), then substitutes the tablebase's exact value for
    /// `net_eval.value` when one is loaded and covers `pos` (module doc
    /// comment).
    ///
    /// Shared by [`NetworkEvaluator::evaluate`] (one leaf, one network call)
    /// and [`NetworkEvaluator::evaluate_batch`] (one row of a batched
    /// network call) so this masking/renormalisation/tablebase logic exists
    /// in exactly one place, applied per row exactly as it always was
    /// applied per leaf (roadmap 1.2, `docs/plans/search-speed.md` §4.1).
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
    fn finish_leaf_eval(
        &mut self,
        rs: &Ruleset,
        pos: &Position,
        legal: &MoveList,
        net_eval: &NetEval,
    ) -> LeafEval {
        debug_assert!(!legal.is_empty(), "finish_leaf_eval requires a legal move");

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

        let value = match self.tablebase.as_mut().and_then(|tb| tb.probe(rs, pos)) {
            Some(score) => tablebase_value(score),
            None => {
                // `tk-net` documents (`crates/tk-net/src/lib.rs`) that
                // `value` is passed through from the network's own output
                // *unclipped* (the head might not end in `tanh`), while
                // `LeafEval::value` is contractually in `[-1, 1]` (the
                // tree's own `debug_assert` enforces it). This is exactly
                // the seam where those two contracts meet, so this is
                // where the clamp belongs: a network whose value head is
                // not bounded must not panic every debug build or MCTS test
                // that touches it.
                net_eval.value.clamp(-1.0, 1.0)
            }
        };

        LeafEval { priors, value }
    }
}

/// Converts a tablebase [`Score`] (a stone margin, ADR 0014 D2) into the
/// `[-1, 1]` scale [`LeafEval::value`] contracts to: the sign of the margin
/// (module doc comment explains why sign, not a scaled magnitude).
fn tablebase_value(score: Score) -> f32 {
    match score.raw().signum() {
        1 => 1.0,
        -1 => -1.0,
        _ => 0.0,
    }
}

impl<'a> LeafEvaluator for NetworkEvaluator<'a> {
    /// Evaluates `pos` with a single network call; see
    /// `NetworkEvaluator::finish_leaf_eval` (private, so written in
    /// backticks rather than as a doc link that would never resolve) for
    /// the masking, renormalisation and tablebase substitution applied to
    /// its output.
    fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval {
        debug_assert!(!legal.is_empty(), "evaluate() requires a legal move");
        let net_eval = self.net.evaluate(rs, pos);
        self.finish_leaf_eval(rs, pos, legal, &net_eval)
    }

    /// Evaluates every position in `items` with a single batched network
    /// call ([`tk_net::PolicyValueNet::evaluate_batch`], roadmap 1.2,
    /// `docs/plans/search-speed.md` §4.1) instead of one call per leaf, then
    /// applies the same masking/renormalisation/tablebase logic
    /// (`NetworkEvaluator::finish_leaf_eval`, private) to each row exactly as
    /// [`NetworkEvaluator::evaluate`] does for a single leaf.
    fn evaluate_batch(&mut self, rs: &Ruleset, items: &[(Position, MoveList)]) -> Vec<LeafEval> {
        if items.is_empty() {
            return Vec::new();
        }
        let positions: Vec<Position> = items.iter().map(|&(pos, _)| pos).collect();
        let net_evals = self.net.evaluate_batch(rs, &positions);
        debug_assert_eq!(
            net_evals.len(),
            items.len(),
            "evaluate_batch must return exactly one row per input position"
        );
        items
            .iter()
            .zip(net_evals.iter())
            .map(|(&(pos, legal), net_eval)| self.finish_leaf_eval(rs, &pos, &legal, net_eval))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_search::mcts::{MctsOptions, MctsSearcher, Selection};

    fn fixture_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tk-net/tests/fixtures/dummy.safetensors")
    }

    fn search_from(rs: &Ruleset, pos: &Position) {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let mut searcher = MctsSearcher::new(
            NetworkEvaluator::new(&net),
            MctsOptions {
                selection: Selection::Puct {
                    c_puct: 1.5,
                    c_base: None,
                },
            },
        );
        let report = searcher.search(pos, rs, &[], tk_core::Budget::nodes(50));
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

    /// Direct demonstration of the Fase 6 Paso 3e wiring: with a tablebase
    /// loaded that covers the root position, the tree's root value
    /// ([`tk_search::mcts::MctsSearcher::search_gumbel`]'s `report.root_value`,
    /// which is contractually the root's own [`LeafEvaluator::evaluate`]
    /// output, not a visit-weighted average -- see `tk-search`'s own
    /// `search_gumbel_root_value_is_the_evaluators_own_value_not_a_visit_average`
    /// test) is the tablebase's exact value, not whatever the (untrained,
    /// arbitrary-weight) fixture network alone would have produced for the
    /// same position.
    #[test]
    fn tree_uses_the_tablebases_exact_value_not_the_networks_own_estimate() {
        use tk_core::{Budget, Color};
        use tk_search::mcts::GumbelOptions;
        use tk_tablebase::format::{write_layer, Header, RulesetTag, FORMAT_VERSION};
        use tk_tablebase::{layer_file_path, solve_layer, Probe, TuzdikKey};

        let rs = Ruleset::bestemshi();
        let s = 1u32;
        // Both kazans stay under win_threshold (26): a real fixed-point
        // sub-graph, not a trivial all-zero one by threshold.
        let kazan_blanco = 24u16;
        let kazan_negro = rs.total_stones() - s as u16 - kazan_blanco;
        let no_tuzdik = TuzdikKey(None, None);

        // s = 0 is a dependency of s = 1's capturing moves.
        let mut layers: Vec<Vec<Vec<Vec<i16>>>> = Vec::new();
        let max_kb0 = rs.total_stones();
        let mut per_kazan0 = Vec::new();
        for kb in 0..=max_kb0 {
            per_kazan0.push(vec![solve_layer(&rs, 0, kb, no_tuzdik, &layers)]);
        }
        layers.push(per_kazan0);

        let values = solve_layer(&rs, s, kazan_blanco, no_tuzdik, &layers);
        let header = Header {
            version: FORMAT_VERSION,
            ruleset: RulesetTag::Bestemshi,
            s,
            entries: values.len() as u64,
            checksum: 0,
        };
        let root = std::env::temp_dir().join(format!(
            "tk-agents-net-eval-tb-{}-{}",
            std::process::id(),
            line!()
        ));
        let path = layer_file_path(&root, s, kazan_blanco);
        std::fs::create_dir_all(path.parent().expect("has a parent")).expect("mkdir");
        write_layer(&path, &header, &values).expect("write");

        let pits = [1u8, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let pos = Position::from_parts(
            &rs,
            &pits,
            [kazan_blanco as u8, kazan_negro as u8],
            [0, 0],
            Color::White,
            0,
        );
        assert!(
            pos.is_terminal(&rs).is_none(),
            "test position must not be terminal"
        );

        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");

        // Baseline observed independently, before the tablebase-backed
        // search runs: whatever the network alone produces for this exact
        // position, so the comparison below is against a fixed, observed
        // number rather than a hand-picked constant.
        let legal = pos.legal_move_list(&rs);
        let bare_value = NetworkEvaluator::new(&net)
            .evaluate(&rs, &pos, &legal)
            .value;

        // The tablebase's own answer, computed independently of the search
        // below, as this test's expectation.
        let mut probe = Probe::new(&root);
        let score = probe.probe(&rs, &pos).expect("position must be covered");
        let expected = tablebase_value(score);

        let mut probe_for_search = Probe::new(&root);
        let evaluator = NetworkEvaluator::with_tablebase(&net, &mut probe_for_search);
        let mut searcher = MctsSearcher::for_gumbel(evaluator);
        let opts = GumbelOptions {
            root_simulations: 32,
            m: 4,
            c_visit: 50.0,
            c_scale: 1.0,
            c_puct: 1.5,
            c_base: None,
            terminal_value: tk_search::mcts::TerminalValue::default(),
            normalise_q: false,
            early_stop: None,
        };
        let report = searcher.search_gumbel(&pos, &rs, &[], Budget::nodes(64), &opts, 1);

        assert_eq!(
            report.root_value, expected,
            "the tree's root value must be the tablebase's exact value, not the network's"
        );
        assert_ne!(
            report.root_value, bare_value,
            "the tablebase must actually override the network's own estimate"
        );

        std::fs::remove_dir_all(&root).ok();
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
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tk-net/tests/fixtures/dummy.safetensors")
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
    /// expansion (`crates/tk-search/src/mcts/searcher.rs`), not in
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

    /// Order test for roadmap 1.2's batched inference
    /// (`docs/plans/search-speed.md` §4.1, `NetworkEvaluator::evaluate_batch`):
    /// row `i` of the result must correspond to `items[i]`, checked via each
    /// item's own legal-move set (each item here is a different position
    /// with different legal moves) rather than by comparing floats against a
    /// separate per-item `evaluate` call -- `docs/plans/search-speed.md`
    /// §4.4 notes ONNX Runtime may pick a different kernel per batch size,
    /// so a batch-of-`N` value is not guaranteed bit-identical to the same
    /// leaf evaluated alone; what must never change, regardless of that, is
    /// which legal moves each row's priors are over.
    #[test]
    fn evaluate_batch_returns_rows_in_input_order() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let legal = pos.legal_move_list(&rs);
        assert!(
            legal.len() >= 4,
            "test needs at least 4 distinct legal moves from the initial position"
        );

        let items: Vec<(Position, MoveList)> = legal
            .as_slice()
            .iter()
            .take(4)
            .map(|&mv| {
                let mut child = pos;
                let _ = child.make_move(&rs, mv);
                let child_legal = child.legal_move_list(&rs);
                (child, child_legal)
            })
            .collect();

        let mut evaluator = NetworkEvaluator::new(&net);
        let rows = evaluator.evaluate_batch(&rs, &items);
        assert_eq!(
            rows.len(),
            items.len(),
            "evaluate_batch must return exactly one row per input item"
        );

        for (i, (row, &(_, legal_i))) in rows.iter().zip(items.iter()).enumerate() {
            let row_moves: HashSet<Move> = row.priors.iter().map(|&(mv, _)| mv).collect();
            let expected_moves: HashSet<Move> = legal_i.iter().copied().collect();
            assert_eq!(
                row_moves, expected_moves,
                "row {i} does not correspond to item {i}'s own legal moves"
            );
        }
    }
}
