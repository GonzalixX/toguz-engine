use super::*;
use std::collections::VecDeque;
use tk_core::{Budget, Color, Move, MoveList, Position, Ruleset};

/// Stateless evaluator: value and priors derived only from `pos.zobrist()`,
/// so two evaluations of the exact same position always agree regardless of
/// how many times either has already been called -- unlike
/// [`UniformRollout`], whose own RNG stream makes its return value depend on
/// call order. What the tests below that compare a reused search's carried
/// statistics against the position they were built from need.
pub(super) struct HashEval;

impl LeafEvaluator for HashEval {
    fn evaluate(&mut self, _rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval {
        let z = pos.zobrist();
        let value = ((z & 0xffff) as f32 / 65535.0) * 2.0 - 1.0;
        let priors = legal
            .iter()
            .enumerate()
            .map(|(i, &mv)| {
                let h = z.wrapping_add(i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                (mv, (h >> 48) as f32 + 1.0)
            })
            .collect();
        LeafEval { priors, value }
    }
}

/// Leaf values from a fixed verdict, "the mover is ahead by `white_value`
/// stones" (the same shape `mcts::tests`' own `VerdictEval` fixture uses):
/// every unproven line looks alike to the search, so only a real
/// backpropagated proof can pick a move that ends the game over one merely
/// rated well.
pub(super) struct FixedVerdict {
    pub(super) white_value: f32,
}

impl LeafEvaluator for FixedVerdict {
    fn evaluate(&mut self, _rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval {
        let uniform = 1.0 / legal.len().max(1) as f32;
        LeafEval {
            priors: legal.iter().map(|&mv| (mv, uniform)).collect(),
            value: if pos.side() == Color::White {
                self.white_value
            } else {
                -self.white_value
            },
        }
    }
}

/// Rebuilds `pos` with `ply` instead of its own, everything else identical
/// -- `Position` derives `PartialEq` over every field including `ply`, so
/// this is a distinct position by that equality even though the board is
/// the same.
fn with_ply(rs: &Ruleset, pos: &Position, ply: u16) -> Position {
    Position::from_parts(
        rs,
        &pos.pits()[..rs.total_pits()],
        [pos.kazan(Color::White), pos.kazan(Color::Black)],
        [
            pos.tuzdik(Color::White).unwrap_or(0),
            pos.tuzdik(Color::Black).unwrap_or(0),
        ],
        pos.side(),
        ply,
    )
}

/// Rebuilds `pos` with the side to move flipped, everything else identical
/// -- a distinct position from `pos` by the same reasoning as [`with_ply`].
fn with_side_flipped(rs: &Ruleset, pos: &Position) -> Position {
    Position::from_parts(
        rs,
        &pos.pits()[..rs.total_pits()],
        [pos.kazan(Color::White), pos.kazan(Color::Black)],
        [
            pos.tuzdik(Color::White).unwrap_or(0),
            pos.tuzdik(Color::Black).unwrap_or(0),
        ],
        pos.side().opponent(),
        pos.ply(),
    )
}

/// Picks a depth-2 descendant of `nodes[0]` that is itself expanded
/// (`num_children > 0`), preferring the one with the most visits so a test
/// exercises real, deep tree structure rather than a corner case with
/// almost no statistics. `None` if the fixture's own budget never reached
/// depth 2.
fn pick_expanded_grandchild(nodes: &[Node]) -> Option<usize> {
    let mut best: Option<usize> = None;
    for &(_, c1) in &node_children(nodes, 0) {
        if !nodes[c1].is_expanded() {
            continue;
        }
        for &(_, c2) in &node_children(nodes, c1) {
            if nodes[c2].is_expanded() {
                best = Some(match best {
                    Some(b) if nodes[b].visits >= nodes[c2].visits => b,
                    _ => c2,
                });
            }
        }
    }
    best
}

// ---- 1. `retain_subtree` -------------------------------------------------

#[test]
fn retain_subtree_preserves_the_kept_subtree_exactly() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = gumbel_opts(64, 8);
    let mut searcher = MctsSearcher::for_gumbel(HashEval);
    let (_, session) = searcher.search_gumbel_resumable(
        &pos,
        &rs,
        &[],
        Budget::nodes(2_000),
        &opts,
        1,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let session = session.expect("a non-terminal root always returns a session");
    let g = pick_expanded_grandchild(&session.nodes)
        .expect("this budget should reach an expanded grandchild");

    #[derive(Clone, PartialEq, Debug)]
    struct Snap {
        pos: Position,
        visits: u32,
        value_sum_bits: u32,
        proof: Option<Proof>,
        prior_bits: u32,
        num_children: u8,
        mv_from_parent: Move,
    }
    fn snapshot(nodes: &[Node], idx: usize) -> Snap {
        let n = &nodes[idx];
        Snap {
            pos: n.pos,
            visits: n.visits,
            value_sum_bits: n.value_sum.to_bits(),
            proof: n.proof,
            prior_bits: n.prior.to_bits(),
            num_children: n.num_children,
            mv_from_parent: n.mv_from_parent,
        }
    }
    fn bfs_snapshot(nodes: &[Node], root: usize) -> Vec<Snap> {
        let mut out = Vec::new();
        let mut queue = VecDeque::new();
        queue.push_back(root);
        while let Some(idx) = queue.pop_front() {
            out.push(snapshot(nodes, idx));
            if nodes[idx].is_expanded() {
                for &(_, child) in &node_children(nodes, idx) {
                    queue.push_back(child);
                }
            }
        }
        out
    }

    let before = bfs_snapshot(&session.nodes, g);
    let mut nodes = session.nodes;
    retain_subtree(&mut nodes, g);
    let after = bfs_snapshot(&nodes, 0);

    assert_eq!(after.len(), before.len());
    for (i, (b, a)) in before.iter().zip(after.iter()).enumerate() {
        if i == 0 {
            assert_eq!(a.pos, b.pos);
            assert_eq!(a.visits, b.visits);
            assert_eq!(a.value_sum_bits, b.value_sum_bits);
            assert_eq!(a.proof, b.proof);
            assert_eq!(a.num_children, b.num_children);
            assert_eq!(a.prior_bits, 1.0f32.to_bits(), "new root prior must be 1.0");
            assert_eq!(
                a.mv_from_parent,
                Move::NONE,
                "new root mv_from_parent must be NONE"
            );
        } else {
            assert_eq!(a, b, "node {i} differs after retain_subtree");
        }
    }
    assert_eq!(nodes[0].parent, NO_PARENT);
    assert!(tree_is_consistent(&nodes));
}

// ---- 2. `find_reuse_root` ------------------------------------------------

#[test]
fn find_reuse_root_accepts_only_exact_expanded_positions_at_depth_one_or_two() {
    let rs = Ruleset::kazakh();
    let root_pos = Position::initial(&rs);
    let mut nodes = vec![Node::new(root_pos, NO_PARENT, Move::NONE, 1.0, &rs)];

    let legal0 = root_pos.legal_move_list(&rs);
    let mv1 = legal0[0];
    let mut pos1 = root_pos;
    let _ = pos1.make_move(&rs, mv1);
    let child = attach_child(&mut nodes, 0, Node::new(pos1, 0, mv1, 0.5, &rs));

    let legal1 = pos1.legal_move_list(&rs);
    let mv2a = legal1[0];
    let mut pos2a = pos1;
    let _ = pos2a.make_move(&rs, mv2a);
    let expanded_grandchild = attach_child(
        &mut nodes,
        child,
        Node::new(pos2a, child as u32, mv2a, 0.5, &rs),
    );

    // Both of `child`'s own children must be pushed contiguously, right
    // after one another (`attach_child`'s own contract), before either of
    // them grows children of its own -- so the second grandchild is
    // attached here, right away, and `expanded_grandchild`'s own child
    // (below) comes only after both are in place.
    let mv2b = legal1[1.min(legal1.len() - 1)];
    let mut pos2b = pos1;
    let _ = pos2b.make_move(&rs, mv2b);
    let unexpanded_grandchild = attach_child(
        &mut nodes,
        child,
        Node::new(pos2b, child as u32, mv2b, 0.5, &rs),
    );

    let legal2a = pos2a.legal_move_list(&rs);
    let mv3 = legal2a[0];
    let mut pos3 = pos2a;
    let _ = pos3.make_move(&rs, mv3);
    attach_child(
        &mut nodes,
        expanded_grandchild,
        Node::new(pos3, expanded_grandchild as u32, mv3, 1.0, &rs),
    );

    assert_eq!(
        find_reuse_root(&nodes, &root_pos),
        None,
        "the root's own position is never a candidate (depth 0)"
    );
    assert_eq!(find_reuse_root(&nodes, &pos1), Some(child));
    assert_eq!(find_reuse_root(&nodes, &pos2a), Some(expanded_grandchild));
    assert_eq!(
        find_reuse_root(&nodes, &pos2b),
        None,
        "an unexpanded grandchild is never a candidate"
    );
    assert_eq!(nodes[unexpanded_grandchild].pos, pos2b);

    let different_ply = with_ply(&rs, &pos2a, pos2a.ply().wrapping_add(1));
    assert_ne!(different_ply, pos2a);
    assert_eq!(find_reuse_root(&nodes, &different_ply), None);

    let mirrored = with_side_flipped(&rs, &pos2a);
    assert_ne!(mirrored, pos2a);
    assert_eq!(find_reuse_root(&nodes, &mirrored), None);

    // A different ruleset entirely is rejected one level up, by
    // `GumbelSession::into_reuse_arena`, before `find_reuse_root` is ever
    // consulted.
    let opts = gumbel_opts(4, 2);
    let root_children = node_children(&nodes, 0);
    let session = GumbelSession {
        pos: root_pos,
        rs,
        opts,
        nodes,
        root_children,
        gumbel_noise: vec![0.0],
        logits: vec![0.0],
        order: vec![0],
        m_initial: 1,
        num_fases: 1,
        v_root: 0.0,
        carried_visits: 0,
        schedule_n: 1,
        last_rate: None,
        total_simulated: 0,
        result: None,
    };
    assert!(session
        .into_reuse_arena(&pos2a, &Ruleset::bestemshi())
        .is_none());
}

#[test]
fn find_reuse_root_tie_break_prefers_most_visits_then_lowest_index() {
    let rs = Ruleset::kazakh();
    let root_pos = Position::initial(&rs);
    let mut nodes = vec![Node::new(root_pos, NO_PARENT, Move::NONE, 1.0, &rs)];

    let legal0 = root_pos.legal_move_list(&rs);
    let mv_a = legal0[0];
    let mv_b = legal0[1.min(legal0.len() - 1)];
    let mut pos_a = root_pos;
    let _ = pos_a.make_move(&rs, mv_a);
    let mut pos_b = root_pos;
    let _ = pos_b.make_move(&rs, mv_b);

    // Both of the root's own children are pushed contiguously before either
    // grows children of its own (`attach_child`'s own contract).
    let child_a = attach_child(&mut nodes, 0, Node::new(pos_a, 0, mv_a, 0.5, &rs));
    let child_b = attach_child(&mut nodes, 0, Node::new(pos_b, 0, mv_b, 0.5, &rs));

    // Two grandchildren, under two different children, that share the exact
    // same position -- a mirrored sequence of moves reaching the same board
    // twice, the scenario `find_reuse_root`'s own doc comment names as the
    // reason a tie-break exists at all.
    let legal_a = pos_a.legal_move_list(&rs);
    let mv_shared = legal_a[0];
    let mut shared_pos = pos_a;
    let _ = shared_pos.make_move(&rs, mv_shared);

    let grandchild_low = attach_child(
        &mut nodes,
        child_a,
        Node::new(shared_pos, child_a as u32, mv_shared, 0.5, &rs),
    );
    let grandchild_high = attach_child(
        &mut nodes,
        child_b,
        Node::new(shared_pos, child_b as u32, mv_shared, 0.5, &rs),
    );
    assert!(grandchild_low < grandchild_high);

    // Both must be expanded (`num_children > 0`) to be eligible candidates
    // at all.
    let legal_shared = shared_pos.legal_move_list(&rs);
    let mv_leaf = legal_shared[0];
    let mut leaf_pos = shared_pos;
    let _ = leaf_pos.make_move(&rs, mv_leaf);
    attach_child(
        &mut nodes,
        grandchild_low,
        Node::new(leaf_pos, grandchild_low as u32, mv_leaf, 1.0, &rs),
    );
    attach_child(
        &mut nodes,
        grandchild_high,
        Node::new(leaf_pos, grandchild_high as u32, mv_leaf, 1.0, &rs),
    );

    // Most visits wins, regardless of index.
    nodes[grandchild_low].visits = 5;
    nodes[grandchild_high].visits = 9;
    assert_eq!(find_reuse_root(&nodes, &shared_pos), Some(grandchild_high));

    // Equal visits: the lower index wins.
    nodes[grandchild_high].visits = 5;
    assert_eq!(find_reuse_root(&nodes, &shared_pos), Some(grandchild_low));
}

// ---- 3. A search that finds nothing to reuse equals a fresh one ---------

#[test]
fn reuse_that_finds_nothing_equals_a_fresh_search() {
    let rs = Ruleset::kazakh();
    let q = Position::initial(&rs);
    let opts = gumbel_opts(64, 4);

    let mut fresh = MctsSearcher::for_gumbel(UniformRollout::new(7));
    let (report_a, session_a) = fresh.search_gumbel_resumable(
        &q,
        &rs,
        &[],
        Budget::nodes(64),
        &opts,
        5,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let session_a = session_a.expect("a non-terminal root always returns a session");

    // An unrelated position P, searched by a throwaway searcher, becomes
    // `previous` for B: no subtree of it can possibly cover Q.
    let mut p = q;
    let legal = p.legal_move_list(&rs);
    let _ = p.make_move(&rs, legal[0]);
    let mut c = MctsSearcher::for_gumbel(UniformRollout::new(99));
    let (_, session_c) = c.search_gumbel_resumable(
        &p,
        &rs,
        &[],
        Budget::nodes(64),
        &opts,
        9,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let session_c = session_c.expect("session");

    let mut b = MctsSearcher::for_gumbel(UniformRollout::new(7));
    let (report_b, session_b) = b.search_gumbel_resumable(
        &q,
        &rs,
        &[],
        Budget::nodes(64),
        &opts,
        5,
        Some(session_c),
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let session_b = session_b.expect("session");

    assert_eq!(report_a, report_b);
    assert_eq!(report_b.carried_visits, 0);
    assert_eq!(session_a.nodes.len(), session_b.nodes.len());

    // Same story when `previous` was built for an entirely different
    // ruleset.
    let other_rs = Ruleset::bestemshi();
    let other_pos = Position::initial(&other_rs);
    let mut d = MctsSearcher::for_gumbel(UniformRollout::new(123));
    let (_, session_d) = d.search_gumbel_resumable(
        &other_pos,
        &other_rs,
        &[],
        Budget::nodes(64),
        &opts,
        3,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let session_d = session_d.expect("session");

    let mut e = MctsSearcher::for_gumbel(UniformRollout::new(7));
    let (report_e, session_e) = e.search_gumbel_resumable(
        &q,
        &rs,
        &[],
        Budget::nodes(64),
        &opts,
        5,
        Some(session_d),
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let session_e = session_e.expect("session");

    assert_eq!(report_a, report_e);
    assert_eq!(report_e.carried_visits, 0);
    assert_eq!(session_a.nodes.len(), session_e.nodes.len());
}

// ---- 4. A reused search carries the old subtree's visits -----------------

#[test]
fn reused_search_carries_the_old_subtree_visits() {
    let rs = Ruleset::kazakh();
    let p = Position::initial(&rs);
    let opts = gumbel_opts(64, 8);
    let mut searcher = MctsSearcher::for_gumbel(HashEval);
    let (_, session) = searcher.search_gumbel_resumable(
        &p,
        &rs,
        &[],
        Budget::nodes(2_000),
        &opts,
        1,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let session = session.expect("a non-terminal root always returns a session");

    let g = pick_expanded_grandchild(&session.nodes)
        .expect("this budget should reach an expanded grandchild");
    let g_pos = session.nodes[g].pos;
    let expected: Vec<(Move, u32)> = node_children(&session.nodes, g)
        .iter()
        .map(|&(mv, child)| (mv, session.nodes[child].visits))
        .collect();
    let expected_total: u64 = expected.iter().map(|&(_, v)| u64::from(v)).sum();

    let mut resumed = MctsSearcher::for_gumbel(HashEval);
    let (report, _session2) = resumed.search_gumbel_resumable(
        &g_pos,
        &rs,
        &[],
        Budget::nodes(64),
        &opts,
        2,
        Some(session),
        &AtomicBool::new(false),
        &mut |_| {},
    );

    assert_eq!(report.carried_visits, expected_total);
    for &(mv, v) in &expected {
        let reported = report
            .visits
            .iter()
            .find(|&&(m, _)| m == mv)
            .map_or(0, |&(_, v)| v);
        assert!(
            reported >= v,
            "move {mv:?}: reported {reported} visits, less than the {v} it carried over"
        );
    }
    let total_visits: u64 = report.visits.iter().map(|&(_, v)| u64::from(v)).sum();
    assert_eq!(total_visits, report.carried_visits + report.nodes);
    assert!(report.nodes <= 64);

    let mut fresh = MctsSearcher::for_gumbel(HashEval);
    let (fresh_report, _) = fresh.search_gumbel_resumable(
        &g_pos,
        &rs,
        &[],
        Budget::nodes(1),
        &opts,
        999,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    assert_eq!(
        report.root_value.to_bits(),
        fresh_report.root_value.to_bits(),
        "root_value must match a fresh HashEval search at the same position exactly"
    );
    assert!(g_pos.legal_move_list(&rs).contains(report.best_move));
}

// ---- 5. Reuse keeps proven wins -------------------------------------------

#[test]
fn reuse_keeps_proven_wins() {
    let rs = Ruleset::kazakh();

    // The exact "three plies deep, proven through backpropagation" fixture
    // (`mcts::tests`): kazans 80-75, White to move, no winning move on the
    // spot, but `Move(0)`, `3`, `4` or `5` force a win three plies down --
    // the evaluator calls every unproven line lost for White, so only a
    // real backpropagated proof can turn this into a win.
    let fw_pits = [1, 0, 0, 1, 1, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    let fw_pos = Position::from_parts(&rs, &fw_pits, [80, 75], [0, 0], Color::White, 2);

    let mut sub_nodes = vec![Node::new(fw_pos, NO_PARENT, Move::NONE, 1.0, &rs)];
    let mut prover = MctsSearcher::new(
        FixedVerdict { white_value: -0.99 },
        MctsOptions {
            selection: Selection::Puct {
                c_puct: 1.5,
                c_base: None,
            },
        },
    );
    for _ in 0..5_000 {
        prover.simulate(&mut sub_nodes, &rs);
    }
    assert_eq!(sub_nodes[0].proof, Some(Proof::Win { distance: 3 }));

    // Graft that already-proven subtree two plies below a completely
    // unrelated root, as the single grandchild of its single child:
    // `find_reuse_root`/`retain_subtree` only care that a depth-2
    // descendant's own position matches and that the tree around it is
    // well-formed, not how it got there.
    let gp_pos = Position::initial(&rs);
    let legal_gp = gp_pos.legal_move_list(&rs);
    let mv_to_mid = legal_gp[0];
    let mut mid_pos = gp_pos;
    let _ = mid_pos.make_move(&rs, mv_to_mid);

    let mut nodes = vec![Node::new(gp_pos, NO_PARENT, Move::NONE, 1.0, &rs)];
    let mid_idx = attach_child(&mut nodes, 0, Node::new(mid_pos, 0, mv_to_mid, 1.0, &rs));
    let base = nodes.len();
    for (offset, node) in sub_nodes.iter().enumerate() {
        let parent = if offset == 0 {
            mid_idx as u32
        } else {
            node.parent + base as u32
        };
        let first_child = if node.is_expanded() {
            node.first_child + base as u32
        } else {
            0
        };
        nodes.push(Node {
            pos: node.pos,
            parent,
            first_child,
            num_children: node.num_children,
            mv_from_parent: node.mv_from_parent,
            visits: node.visits,
            value_sum: node.value_sum,
            prior: node.prior,
            terminal: node.terminal,
            proof: node.proof,
        });
    }
    nodes[mid_idx].first_child = base as u32;
    nodes[mid_idx].num_children = 1;
    assert!(tree_is_consistent(&nodes));

    let root_children = node_children(&nodes, 0);
    let opts = gumbel_opts(64, 8);
    let session = GumbelSession {
        pos: gp_pos,
        rs,
        opts,
        nodes,
        root_children,
        gumbel_noise: vec![0.0],
        logits: vec![0.0],
        order: vec![0],
        m_initial: 1,
        num_fases: 1,
        v_root: 0.0,
        carried_visits: 0,
        schedule_n: 1,
        last_rate: None,
        total_simulated: 0,
        result: None,
    };

    let mut searcher = MctsSearcher::for_gumbel(FixedVerdict { white_value: -0.99 });
    let (report, _session) = searcher.search_gumbel_resumable(
        &fw_pos,
        &rs,
        &[],
        Budget::nodes(1),
        &opts,
        1,
        Some(session),
        &AtomicBool::new(false),
        &mut |_| {},
    );

    assert!(
        [0u8, 3, 4, 5]
            .into_iter()
            .map(Move::new)
            .any(|mv| mv == report.best_move),
        "best_move {:?} should be one of the proven winning moves",
        report.best_move
    );
    assert_eq!(report.best_value, 1.0);
}

// ---- 6. Reuse stays within a tiny node cap --------------------------------

#[test]
fn reuse_stays_within_a_tiny_node_cap() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    const TINY_CAP: usize = 150;
    let opts = gumbel_opts(64, 8);
    let mut searcher =
        MctsSearcher::for_gumbel(UniformRollout::new(1)).with_node_cap_for_test(TINY_CAP);
    let (_, session) = searcher.search_gumbel_resumable(
        &pos,
        &rs,
        &[],
        Budget::nodes(500),
        &opts,
        1,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let session = session.expect("a non-terminal root always returns a session");
    assert!(session.nodes.len() <= TINY_CAP + tk_core::MAX_PITS_PER_SIDE);

    let g = pick_expanded_grandchild(&session.nodes)
        .expect("this budget should reach an expanded grandchild");
    let g_pos = session.nodes[g].pos;

    let (_, session2) = searcher.search_gumbel_resumable(
        &g_pos,
        &rs,
        &[],
        Budget::nodes(5_000),
        &opts,
        2,
        Some(session),
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let session2 = session2.expect("a non-terminal root always returns a session");
    assert!(session2.nodes.len() <= TINY_CAP + tk_core::MAX_PITS_PER_SIDE);
    assert!(session2.nodes.capacity() <= TINY_CAP + tk_core::MAX_PITS_PER_SIDE);
}

// ---- 7. Reuse is deterministic --------------------------------------------

#[test]
fn reuse_is_deterministic() {
    let rs = Ruleset::kazakh();
    let opts = gumbel_opts(64, 8);

    let run = || {
        let pos = Position::initial(&rs);
        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(3));
        let (first, session) = searcher.search_gumbel_resumable(
            &pos,
            &rs,
            &[],
            Budget::nodes(500),
            &opts,
            1,
            None,
            &AtomicBool::new(false),
            &mut |_| {},
        );
        let session = session.expect("a non-terminal root always returns a session");
        let g = pick_expanded_grandchild(&session.nodes)
            .expect("this budget should reach an expanded grandchild");
        let g_pos = session.nodes[g].pos;
        let (second, _session2) = searcher.search_gumbel_resumable(
            &g_pos,
            &rs,
            &[],
            Budget::nodes(64),
            &opts,
            2,
            Some(session),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        (first, second)
    };

    let (first_a, second_a) = run();
    let (first_b, second_b) = run();
    assert_eq!(first_a, first_b);
    assert_eq!(second_a, second_b);
    assert_eq!(second_a.carried_visits, second_b.carried_visits);
}

// ---- 8. `continue_gumbel_session` after reuse keeps the invariant --------

#[test]
fn continue_after_reuse_keeps_the_invariant() {
    let rs = Ruleset::kazakh();
    let opts = gumbel_opts(64, 8);
    let pos = Position::initial(&rs);
    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(5));
    let (_, session) = searcher.search_gumbel_resumable(
        &pos,
        &rs,
        &[],
        Budget::nodes(500),
        &opts,
        1,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let session = session.expect("a non-terminal root always returns a session");
    let g = pick_expanded_grandchild(&session.nodes)
        .expect("this budget should reach an expanded grandchild");
    let g_pos = session.nodes[g].pos;

    let (reused_report, reused_session) = searcher.search_gumbel_resumable(
        &g_pos,
        &rs,
        &[],
        Budget::nodes(64),
        &opts,
        2,
        Some(session),
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let reused_session = reused_session.expect("a non-terminal root always returns a session");
    assert_eq!(reused_session.carried_visits, reused_report.carried_visits);

    let (continued_report, continued_session) = searcher.continue_gumbel_session(
        reused_session,
        Budget::nodes(64),
        &AtomicBool::new(false),
        &mut |_| {},
    );

    assert_eq!(
        continued_report.carried_visits,
        reused_report.carried_visits
    );
    let total_visits: u64 = continued_report
        .visits
        .iter()
        .map(|&(_, v)| u64::from(v))
        .sum();
    assert_eq!(
        total_visits,
        continued_report.carried_visits + continued_report.nodes
    );
    assert_eq!(
        continued_session.carried_visits,
        reused_report.carried_visits
    );
}

// --------------------------------------------------------- ADR 0023

/// A repetition candidate's status must not change across
/// [`retain_subtree`]: whether the tree is freshly built at root `R` with
/// history `[h0]`, or re-rooted at `R`'s child `C` (as roadmap 4.1's tree
/// reuse does between moves) with the correctly extended history `[h0,
/// R.zobrist()]` (`tk_core::Game::history`'s own contract: the old root's
/// key is still within the capture-free window once its child becomes the
/// new root), [`is_repetition`] must agree on the same candidate grandchild
/// both times.
#[test]
fn tree_reuse_keeps_a_repetition_candidates_status_consistent() {
    let rs = Ruleset::kazakh();
    // `r_pos`/`c_pos`/`g_pos` are not required to be reachable from one
    // another by a real move: `is_repetition` only ever compares Zobrist
    // keys and kazan sums, so three synthetic positions sharing the same
    // kazan sum (153) are enough to exercise the walk deterministically.
    let mut r_pits = [0u8; 18];
    r_pits[8] = 9;
    let r_pos = Position::from_parts(&rs, &r_pits, [153, 0], [0, 0], Color::White, 0);
    let mut pits = [0u8; 18];
    pits[0] = 9;
    let c_pos = Position::from_parts(&rs, &pits, [153, 0], [0, 0], Color::Black, 1);
    let mut pits2 = [0u8; 18];
    pits2[1] = 9;
    let g_pos = Position::from_parts(&rs, &pits2, [153, 0], [0, 0], Color::White, 2);

    let h0 = g_pos.zobrist();
    let unrelated_key = 0xDEAD_BEEFu64;
    let history1 = [h0];

    let mut nodes = vec![Node::new(r_pos, NO_PARENT, Move::NONE, 1.0, &rs)];
    let c_idx = attach_child(&mut nodes, 0, Node::new(c_pos, 0, Move::new(0), 1.0, &rs));
    let g_key = g_pos.zobrist();
    let g_sum = crate::repetition::kazan_sum(&g_pos);

    assert!(
        is_repetition(&nodes, c_idx, &history1, g_key, g_sum),
        "before reuse: G's key must be found via C -> R -> history1"
    );
    assert!(
        !is_repetition(&nodes, c_idx, &history1, unrelated_key, g_sum),
        "an unrelated key must never be a false positive"
    );

    // Tree reuse re-roots the arena at C, discarding R; `Game::history` for
    // the next move extends `history1` with R's own key (no capture
    // happened moving from R to C in this synthetic setup, so it is still
    // within the capture-free window).
    retain_subtree(&mut nodes, c_idx);
    let history2 = [h0, r_pos.zobrist()];
    let new_root = 0; // C is now the arena's own root.

    assert!(
        is_repetition(&nodes, new_root, &history2, g_key, g_sum),
        "after reuse: the same candidate must still be found, now via \
         C (the new root) -> history2"
    );
    assert!(
        !is_repetition(&nodes, new_root, &history2, unrelated_key, g_sum),
        "an unrelated key must never be a false positive after reuse either"
    );
}
