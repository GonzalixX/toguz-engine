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

/// Picks a depth-2 descendant of `forest.root` that is itself expanded
/// (`num_children > 0`), as `(sub, local)`, preferring the one with the most
/// visits so a test exercises real, deep tree structure rather than a corner
/// case with almost no statistics. `None` if the fixture's own budget never
/// reached depth 2.
fn pick_expanded_grandchild(forest: &Forest) -> Option<(usize, usize)> {
    let mut best: Option<(usize, usize)> = None;
    for (s, sub) in forest.subs.iter().enumerate() {
        if !sub.nodes[0].is_expanded() {
            continue;
        }
        for &(_, e2) in &node_children(&sub.nodes, 0) {
            let c2 = match sub.nodes.edges[e2].child {
                NO_CHILD => continue,
                c => c as usize,
            };
            if sub.nodes[c2].is_expanded() {
                best = Some(match best {
                    Some((bs, bl)) if forest.subs[bs].nodes[bl].visits >= sub.nodes[c2].visits => {
                        (bs, bl)
                    }
                    _ => (s, c2),
                });
            }
        }
    }
    best
}

/// Sets every sub-arena's budget to its length, after a test grew them by
/// hand.
fn settle_budgets(forest: &mut Forest) {
    for sub in &mut forest.subs {
        sub.budget = sub.nodes.bytes();
    }
}

/// A forest holding just a root and the given root children, for tests that
/// build their trees by hand: `children` are `(position, move, prior)`.
fn hand_built_forest(rs: &Ruleset, root: Position, children: &[(Position, Move, f32)]) -> Forest {
    let mut nodes = Arena::new(Node::new(root, NO_PARENT, rs));
    for &(pos, mv, prior) in children {
        attach_child(&mut nodes, 0, pos, mv, prior, rs);
    }
    Forest::from_expanded_root(nodes, rs)
}

// ---- 1. `retain_forest` -------------------------------------------------

#[test]
fn retain_forest_preserves_the_kept_subtree_exactly() {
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
    let (gs, gl) = pick_expanded_grandchild(&session.forest)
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
    /// `n` as seen from its parent's `edge` (`None` for the forest root,
    /// which has neither a move nor a prior).
    fn snapshot(n: &Node, edge: Option<&Edge>) -> Snap {
        Snap {
            pos: n.pos,
            visits: n.visits,
            value_sum_bits: n.value_sum.to_bits(),
            proof: n.proof,
            prior_bits: edge.map_or(1.0f32, |e| e.prior).to_bits(),
            num_children: n.num_children,
            mv_from_parent: edge.map_or(Move::NONE, |e| e.mv),
        }
    }
    /// One entry of the breadth-first walk below.
    enum At {
        /// The forest root.
        Root,
        /// Node `.1` of sub-arena `.0`.
        Node(usize, usize),
        /// A child nobody has visited: edge `.2` of node `.1` of sub-arena
        /// `.0`, which a tree of eager children would hold as a fresh node.
        Lazy(usize, usize, usize),
    }
    /// Breadth-first snapshot of the subtree under `start`, where a
    /// position is `(sub, local)` and `None` stands for the forest root,
    /// whose children are the sub-arenas' own roots. Children nobody has
    /// visited are listed too, as the fresh nodes they stand for.
    fn bfs_snapshot(forest: &Forest, start: Option<(usize, usize)>, rs: &Ruleset) -> Vec<Snap> {
        let mut out = Vec::new();
        let mut queue = VecDeque::new();
        queue.push_back(start.map_or(At::Root, |(s, i)| At::Node(s, i)));
        while let Some(at) = queue.pop_front() {
            match at {
                At::Root => {
                    out.push(snapshot(&forest.root, None));
                    for s in 0..forest.num_children() {
                        queue.push_back(At::Node(s, 0));
                    }
                }
                At::Node(s, idx) => {
                    let nodes = &forest.subs[s].nodes;
                    let edge = if idx == 0 {
                        Some(&forest.subs[s].edge)
                    } else {
                        nodes.edges.iter().find(|e| e.child as usize == idx)
                    };
                    out.push(snapshot(&nodes[idx], edge));
                    if nodes[idx].is_expanded() {
                        for &(_, e) in &node_children(nodes, idx) {
                            queue.push_back(match nodes.edges[e].child {
                                NO_CHILD => At::Lazy(s, idx, e),
                                c => At::Node(s, c as usize),
                            });
                        }
                    }
                }
                At::Lazy(s, idx, e) => {
                    let nodes = &forest.subs[s].nodes;
                    let edge = &nodes.edges[e];
                    let node = Node::from_edge(&nodes[idx].pos, edge, idx as u32, rs);
                    out.push(snapshot(&node, Some(edge)));
                }
            }
        }
        out
    }

    let before = bfs_snapshot(&session.forest, Some((gs, gl)), &rs);
    let forest = retain_forest(session.forest, gs, gl, &rs);
    let after = bfs_snapshot(&forest, None, &rs);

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
            assert_eq!(a, b, "node {i} differs after retain_forest");
        }
    }
    assert_eq!(forest.root.parent, NO_PARENT);
    assert!(forest_is_consistent(&forest));
    for sub in &forest.subs {
        assert_eq!(sub.budget, sub.nodes.bytes());
    }
}

// ---- 2. `find_reuse_root` ------------------------------------------------

#[test]
fn find_reuse_root_accepts_only_exact_expanded_positions_at_depth_one_or_two() {
    let rs = Ruleset::kazakh();
    let root_pos = Position::initial(&rs);

    let legal0 = root_pos.legal_move_list(&rs);
    let mv1 = legal0[0];
    let mut pos1 = root_pos;
    let _ = pos1.make_move(&rs, mv1);
    let mut forest = hand_built_forest(&rs, root_pos, &[(pos1, mv1, 0.5)]);
    let nodes = &mut forest.subs[0].nodes;
    let child = 0;

    let legal1 = pos1.legal_move_list(&rs);
    let mv2a = legal1[0];
    let mut pos2a = pos1;
    let _ = pos2a.make_move(&rs, mv2a);
    let expanded_grandchild = attach_child(nodes, child, pos2a, mv2a, 0.5, &rs);

    // Both of `child`'s own children must be pushed contiguously, right
    // after one another (`attach_child`'s own contract), before either of
    // them grows children of its own -- so the second grandchild is
    // attached here, right away, and `expanded_grandchild`'s own child
    // (below) comes only after both are in place.
    let mv2b = legal1[1.min(legal1.len() - 1)];
    let mut pos2b = pos1;
    let _ = pos2b.make_move(&rs, mv2b);
    let unexpanded_grandchild = attach_child(nodes, child, pos2b, mv2b, 0.5, &rs);

    let legal2a = pos2a.legal_move_list(&rs);
    let mv3 = legal2a[0];
    let mut pos3 = pos2a;
    let _ = pos3.make_move(&rs, mv3);
    attach_child(nodes, expanded_grandchild, pos3, mv3, 1.0, &rs);
    let unexpanded_pos = nodes[unexpanded_grandchild].pos;
    settle_budgets(&mut forest);
    assert!(forest_is_consistent(&forest));

    assert_eq!(
        find_reuse_root(&forest, &root_pos),
        None,
        "the root's own position is never a candidate (depth 0)"
    );
    assert_eq!(find_reuse_root(&forest, &pos1), Some((0, child)));
    assert_eq!(
        find_reuse_root(&forest, &pos2a),
        Some((0, expanded_grandchild))
    );
    assert_eq!(
        find_reuse_root(&forest, &pos2b),
        None,
        "an unexpanded grandchild is never a candidate"
    );
    assert_eq!(unexpanded_pos, pos2b);

    let different_ply = with_ply(&rs, &pos2a, pos2a.ply().wrapping_add(1));
    assert_ne!(different_ply, pos2a);
    assert_eq!(find_reuse_root(&forest, &different_ply), None);

    let mirrored = with_side_flipped(&rs, &pos2a);
    assert_ne!(mirrored, pos2a);
    assert_eq!(find_reuse_root(&forest, &mirrored), None);

    // A different ruleset entirely is rejected one level up, by
    // `GumbelSession::into_reuse_forest`, before `find_reuse_root` is ever
    // consulted.
    let opts = gumbel_opts(4, 2);
    let session = GumbelSession {
        pos: root_pos,
        rs,
        opts,
        forest,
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
        .into_reuse_forest(&pos2a, &Ruleset::bestemshi())
        .is_none());
}

#[test]
fn find_reuse_root_tie_break_prefers_most_visits_then_lowest_position() {
    let rs = Ruleset::kazakh();
    let root_pos = Position::initial(&rs);

    let legal0 = root_pos.legal_move_list(&rs);
    let mv_a = legal0[0];
    let mv_b = legal0[1.min(legal0.len() - 1)];
    let mut pos_a = root_pos;
    let _ = pos_a.make_move(&rs, mv_a);
    let mut pos_b = root_pos;
    let _ = pos_b.make_move(&rs, mv_b);

    let mut forest = hand_built_forest(&rs, root_pos, &[(pos_a, mv_a, 0.5), (pos_b, mv_b, 0.5)]);

    // Two grandchildren, under two different children, that share the exact
    // same position -- a mirrored sequence of moves reaching the same board
    // twice, the scenario `find_reuse_root`'s own doc comment names as the
    // reason a tie-break exists at all.
    let legal_a = pos_a.legal_move_list(&rs);
    let mv_shared = legal_a[0];
    let mut shared_pos = pos_a;
    let _ = shared_pos.make_move(&rs, mv_shared);

    let grandchild_low = attach_child(
        &mut forest.subs[0].nodes,
        0,
        shared_pos,
        mv_shared,
        0.5,
        &rs,
    );
    let grandchild_high = attach_child(
        &mut forest.subs[1].nodes,
        0,
        shared_pos,
        mv_shared,
        0.5,
        &rs,
    );

    // Both must be expanded (`num_children > 0`) to be eligible candidates
    // at all.
    let legal_shared = shared_pos.legal_move_list(&rs);
    let mv_leaf = legal_shared[0];
    let mut leaf_pos = shared_pos;
    let _ = leaf_pos.make_move(&rs, mv_leaf);
    for (sub, grandchild) in [(0, grandchild_low), (1, grandchild_high)] {
        attach_child(
            &mut forest.subs[sub].nodes,
            grandchild,
            leaf_pos,
            mv_leaf,
            1.0,
            &rs,
        );
    }
    settle_budgets(&mut forest);
    assert!(forest_is_consistent(&forest));

    // Most visits wins, regardless of position.
    forest.subs[0].nodes[grandchild_low].visits = 5;
    forest.subs[1].nodes[grandchild_high].visits = 9;
    assert_eq!(
        find_reuse_root(&forest, &shared_pos),
        Some((1, grandchild_high))
    );

    // Equal visits: the lower `(sub, local)` wins.
    forest.subs[1].nodes[grandchild_high].visits = 5;
    assert_eq!(
        find_reuse_root(&forest, &shared_pos),
        Some((0, grandchild_low))
    );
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
    assert_eq!(session_a.node_count(), session_b.node_count());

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
    assert_eq!(session_a.node_count(), session_e.node_count());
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

    let (gs, gl) = pick_expanded_grandchild(&session.forest)
        .expect("this budget should reach an expanded grandchild");
    let g_nodes = &session.forest.subs[gs].nodes;
    let g_pos = g_nodes[gl].pos;
    let expected: Vec<(Move, u32)> = node_children(g_nodes, gl)
        .iter()
        .map(|&(mv, edge)| (mv, g_nodes.edge_visits(edge)))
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

    let mut sub_nodes = Arena::new(Node::new(fw_pos, NO_PARENT, &rs));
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
    // `find_reuse_root`/`retain_forest` only care that a depth-2
    // descendant's own position matches and that the tree around it is
    // well-formed, not how it got there.
    let gp_pos = Position::initial(&rs);
    let legal_gp = gp_pos.legal_move_list(&rs);
    let mv_to_mid = legal_gp[0];
    let mut mid_pos = gp_pos;
    let _ = mid_pos.make_move(&rs, mv_to_mid);

    let mut forest = hand_built_forest(&rs, gp_pos, &[(mid_pos, mv_to_mid, 1.0)]);
    let mid_sub = &mut forest.subs[0];
    let base = mid_sub.nodes.len();
    let edge_base = mid_sub.nodes.edges.len();
    for (offset, node) in sub_nodes.iter().enumerate() {
        let parent = if offset == 0 {
            0
        } else {
            node.parent + base as u32
        };
        // The mid node's own edge to the grafted root comes first.
        let first_edge = if node.is_expanded() {
            node.first_edge + edge_base as u32 + 1
        } else {
            0
        };
        mid_sub.nodes.nodes.push(Node {
            parent,
            first_edge,
            ..*node
        });
    }
    let mut graft = Edge::new(Move::new(0), 1.0, None, None);
    graft.child = base as u32;
    mid_sub.nodes.push_edge(0, graft);
    for e in 0..sub_nodes.edges.len() {
        let mut edge = sub_nodes.edges[e];
        if edge.child != NO_CHILD {
            edge.child += base as u32;
        }
        mid_sub.nodes.edges.push(edge);
    }
    mid_sub.budget = mid_sub.nodes.bytes();
    assert!(forest_is_consistent(&forest));

    let opts = gumbel_opts(64, 8);
    let session = GumbelSession {
        pos: gp_pos,
        rs,
        opts,
        forest,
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
    const TINY_CAP: usize = 150 * NODE_BYTES;
    let opts = gumbel_opts(64, 8);
    let mut searcher =
        MctsSearcher::for_gumbel(UniformRollout::new(1)).with_byte_cap_for_test(TINY_CAP);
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
    assert!(session.forest.total_budget() <= TINY_CAP);
    assert!(session.forest.used_bytes() <= TINY_CAP);

    let (gs, gl) = pick_expanded_grandchild(&session.forest)
        .expect("this budget should reach an expanded grandchild");
    let g_pos = session.forest.subs[gs].nodes[gl].pos;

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
    assert!(session2.forest.total_budget() <= TINY_CAP);
    assert!(session2.forest.used_bytes() <= TINY_CAP);
    let reserved: usize = session2
        .forest
        .subs
        .iter()
        .map(|s| s.nodes.capacity_bytes())
        .sum();
    // The segments allocated beyond what the tree holds are at most one per
    // sequence per sub-arena.
    let one_segment_each = session2.forest.subs.len()
        * ((NODE_BYTES << NODE_SEGMENT_SHIFT) + (EDGE_BYTES << EDGE_SEGMENT_SHIFT));
    assert!(
        reserved <= TINY_CAP + one_segment_each,
        "reserved memory ({reserved} bytes) must stay within the cap plus a segment per sequence"
    );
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
        let (gs, gl) = pick_expanded_grandchild(&session.forest)
            .expect("this budget should reach an expanded grandchild");
        let g_pos = session.forest.subs[gs].nodes[gl].pos;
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
    let (gs, gl) = pick_expanded_grandchild(&session.forest)
        .expect("this budget should reach an expanded grandchild");
    let g_pos = session.forest.subs[gs].nodes[gl].pos;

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
/// [`retain_forest`]: whether the tree is freshly built at root `R` with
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

    // `C` is the root child, with one child of its own so it is an expanded
    // node tree reuse can re-root at.
    let mut forest = hand_built_forest(&rs, r_pos, &[(c_pos, Move::new(0), 1.0)]);
    attach_child(&mut forest.subs[0].nodes, 0, g_pos, Move::new(1), 1.0, &rs);
    let g_key = g_pos.zobrist();
    let g_sum = crate::repetition::kazan_sum(&g_pos);

    let before = |key: u64| {
        RepetitionAncestors::new(&forest.subs[0].nodes, 0, Some(forest.outer()))
            .is_repetition(&history1, key, g_sum)
    };
    assert!(
        before(g_key),
        "before reuse: G's key must be found via C -> R -> history1"
    );
    assert!(
        !before(unrelated_key),
        "an unrelated key must never be a false positive"
    );

    // Tree reuse re-roots the forest at C, discarding R; `Game::history` for
    // the next move extends `history1` with R's own key (no capture
    // happened moving from R to C in this synthetic setup, so it is still
    // within the capture-free window).
    let forest = retain_forest(forest, 0, 0, &rs);
    let history2 = [h0, r_pos.zobrist()];
    // C is now the root, and expanding the root happens in a one-node arena
    // of its own, exactly as `search_gumbel_resumable` does for a fresh one.
    let new_root = Arena::new(forest.root);

    assert!(
        is_repetition(&new_root, 0, &history2, g_key, g_sum),
        "after reuse: the same candidate must still be found, now via \
         C (the new root) -> history2"
    );
    assert!(
        !is_repetition(&new_root, 0, &history2, unrelated_key, g_sum),
        "an unrelated key must never be a false positive after reuse either"
    );
}
