//! Roadmap 4.8: what the lazy children (edges instead of nodes), the byte
//! accounting and the release of eliminated candidates buy, and that they
//! change nothing else. The identity of the search below the cap is pinned by
//! `golden_tests` (every report field, hashed bit for bit, recorded on the
//! eager-children tree).

use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use super::forest::Room;
use super::node::time_budget_capacity_hint;
use super::reuse_tests::HashEval;
use super::*;
use tk_core::{Budget, Move, MoveList, Position, Ruleset};

/// A plain PUCT searcher over the stateless [`HashEval`].
fn plain_searcher() -> MctsSearcher<HashEval> {
    MctsSearcher::new(
        HashEval,
        MctsOptions {
            selection: Selection::Puct {
                c_puct: 1.5,
                c_base: None,
            },
        },
    )
}

/// Number of expanded nodes of `arena`.
fn expanded(arena: &Arena) -> usize {
    arena.iter().filter(|n| n.is_expanded()).count()
}

/// The memory per simulation: a simulation builds the node of the leaf it
/// reaches and one edge per legal move of it, where eager children cost one
/// node per legal move. Computes both from the same tree.
#[test]
fn a_simulation_costs_a_node_and_its_edges_not_a_node_per_move() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let mut searcher = plain_searcher();
    let mut nodes = Arena::new(Node::new(pos, NO_PARENT, &rs));
    const SIMS: usize = 20_000;
    for _ in 0..SIMS {
        searcher.simulate(&mut nodes, &rs);
    }
    let lazy = nodes.bytes();
    // The same tree with every child a 72-byte node: the root plus one node
    // per edge.
    let eager = nodes.virtual_len() * NODE_BYTES;
    eprintln!(
        "memory: {SIMS} simulations: {lazy} bytes lazy ({:.1} per simulation), \
         {eager} bytes eager ({:.1} per simulation), {:.2}x",
        lazy as f64 / SIMS as f64,
        eager as f64 / SIMS as f64,
        eager as f64 / lazy as f64,
    );
    assert!(
        eager >= 3 * lazy,
        "lazy children should cost at most a third of eager ones: {lazy} against {eager} bytes"
    );
}

/// The same byte cap holds at least three times the expansions before it
/// binds: with an artificial cap, the new tree expands several times as many
/// nodes as the node count the old accounting allowed (`cap / size_of::<Node>()`
/// nodes, `legal` of them per expansion).
#[test]
fn a_byte_cap_holds_at_least_three_times_the_expansions_of_a_node_cap() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    const CAP: usize = 4_000 * NODE_BYTES;
    let mut searcher = plain_searcher().with_byte_cap_for_test(CAP);
    let mut nodes = Arena::new(Node::new(pos, NO_PARENT, &rs));
    for _ in 0..50_000 {
        searcher.simulate(&mut nodes, &rs);
    }
    assert!(nodes.bytes() <= CAP, "the cap must hold: {}", nodes.bytes());
    let new_expansions = expanded(&nodes);
    // The old tree spent one node per legal move on each expansion.
    let children = nodes.edges.len() as f64 / new_expansions as f64;
    let old_expansions = ((CAP / NODE_BYTES - 1) as f64 / children) as usize;
    eprintln!(
        "capacity: cap {CAP} bytes: {new_expansions} expansions lazy, about \
         {old_expansions} eager ({:.2}x), {children:.2} children per expansion",
        new_expansions as f64 / old_expansions as f64
    );
    assert!(
        new_expansions >= 3 * old_expansions,
        "{new_expansions} expansions against {old_expansions} of the old accounting"
    );
}

/// The cap still binds: once it does, the simulations that reach an
/// unexpandable leaf back up its own mean (`CappedMean`) and the tree stops
/// growing, exactly the policy of roadmap 4.2.
#[test]
fn a_binding_byte_cap_still_backs_up_capped_means() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    const CAP: usize = 300 * NODE_BYTES;
    let mut searcher = plain_searcher().with_byte_cap_for_test(CAP);
    let mut nodes = Arena::new(Node::new(pos, NO_PARENT, &rs));
    for _ in 0..5_000 {
        searcher.simulate(&mut nodes, &rs);
    }
    let settled = nodes.bytes();

    let selection = Selection::Puct {
        c_puct: 1.5,
        c_base: None,
    };
    let ctx = TreeContext {
        history: &[],
        repetition_draw: false,
        outer: None,
        root_is_tree_root: true,
    };
    let mut capped = 0;
    let mut room = Room::plain(nodes.capacity_bytes(), CAP);
    for _ in 0..2_000 {
        let descent = descend_with(&mut nodes, &rs, selection, Vec::new(), &mut room, true);
        let leaf_eval = match &descent.leaf {
            DescentLeaf::Terminal(_) => None,
            DescentLeaf::CappedMean(_) => {
                capped += 1;
                None
            }
            DescentLeaf::Eval(p, l) => Some(searcher.evaluator.evaluate(&rs, p, l)),
        };
        finish_simulation(&mut nodes, &rs, descent, leaf_eval, &mut room, &ctx);
    }
    assert!(capped > 0, "no simulation ended on a capped leaf");
    // The tree's root is exempt from the cap (a search needs its children to
    // report a move), by at most one expansion and as many nodes.
    let exempt = tk_core::MAX_PITS_PER_SIDE * (NODE_BYTES + EDGE_BYTES);
    assert!(
        nodes.bytes() <= CAP + exempt && nodes.bytes() <= settled + exempt,
        "the tree kept growing past its cap: {settled} -> {} bytes",
        nodes.bytes()
    );
}

/// Freeing an eliminated candidate keeps every statistic anything reads and
/// gives its budget back; the survivors are untouched; and a later descent
/// into the freed root child expands it afresh.
#[test]
fn releasing_an_eliminated_candidate_keeps_its_root_statistics_and_frees_the_rest() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let mut searcher = MctsSearcher::for_gumbel(HashEval);
    let (_, session) = searcher.search_gumbel_resumable(
        &pos,
        &rs,
        &[],
        Budget::nodes(2_000),
        &gumbel_opts(64, 8),
        1,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let mut forest = session
        .expect("a non-terminal root returns a session")
        .forest;
    let victim = (0..forest.num_children())
        .find(|&i| {
            let root = forest.child(i);
            root.is_expanded() && root.proof.is_none() && forest.subs[i].nodes.len() > 1
        })
        .expect("a searched, unproven candidate with a subtree");
    let other = (0..forest.num_children())
        .find(|&i| i != victim && forest.subs[i].nodes.len() > 1)
        .expect("a second candidate with a subtree");
    let (kept, kept_mv, kept_prior) = {
        let root = *forest.child(victim);
        (root, forest.child_move(victim), forest.child_prior(victim))
    };
    let other_bytes = forest.subs[other].nodes.bytes();
    let budget_before = forest.total_budget();

    // Far from the cap nothing is released.
    forest.release_eliminated(&[victim], forest.used_bytes() * 10);
    assert_eq!(forest.total_budget(), budget_before);

    // With the cap closing in, the subtree goes.
    let used = forest.used_bytes();
    forest.release_eliminated(&[victim], used);
    let root = forest.child(victim);
    assert_eq!(forest.subs[victim].nodes.len(), 1);
    assert!(forest.subs[victim].nodes.edges.is_empty());
    assert_eq!(forest.subs[victim].budget, NODE_BYTES);
    assert!(!root.is_expanded());
    assert_eq!(root.pos, kept.pos);
    assert_eq!(root.visits, kept.visits);
    assert_eq!(root.value_sum.to_bits(), kept.value_sum.to_bits());
    assert_eq!(root.proof, kept.proof);
    assert_eq!(root.terminal, kept.terminal);
    assert_eq!(forest.child_move(victim), kept_mv);
    assert_eq!(forest.child_prior(victim).to_bits(), kept_prior.to_bits());
    assert_eq!(forest.subs[other].nodes.bytes(), other_bytes);
    assert!(forest.total_budget() < budget_before);
    assert!(forest_is_consistent(&forest));

    // The freed space is available to the others, and the freed root child
    // expands again when a simulation reaches it.
    let spare = budget_before.saturating_sub(forest.total_budget());
    let mut lanes = forest.lanes(&[victim], spare);
    let lane = &mut lanes[0];
    let descent = descend_with(
        &mut lane.sub.nodes,
        &rs,
        Selection::Puct {
            c_puct: 1.5,
            c_base: None,
        },
        Vec::new(),
        &mut lane.room,
        false,
    );
    assert!(matches!(descent.leaf, DescentLeaf::Eval(..)));
}

/// A proven root child is never freed: re-expanding it would recompute its
/// proof from scratch.
#[test]
fn a_proven_candidate_is_not_released() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let mut nodes = Arena::new(Node::new(pos, NO_PARENT, &rs));
    let mut searcher = MctsSearcher::for_gumbel(HashEval);
    searcher.expand(&mut nodes, 0, &rs);
    let mut forest = Forest::from_expanded_root(nodes, &rs);
    let mut child = *forest.child(0);
    child.proof = Some(Proof::Loss { distance: 4 });
    child.num_children = 1;
    child.first_edge = 0;
    forest.subs[0].nodes.nodes[0] = child;
    forest.subs[0]
        .nodes
        .edges
        .push(Edge::new(Move::new(0), 1.0, None, None));
    forest.subs[0].budget = forest.subs[0].nodes.bytes();
    let used = forest.used_bytes();
    forest.release_eliminated(&[0], used);
    assert!(forest.child(0).is_expanded());
    assert_eq!(forest.child(0).proof, Some(Proof::Loss { distance: 4 }));
}

/// A time budget on several threads reserves for all of them: the estimate
/// scales with the thread count (until the cap), so the search does not
/// outgrow its reservation, a reallocation of a large block inside a batch
/// the clock cannot interrupt.
#[test]
fn the_time_based_reservation_scales_with_the_thread_count() {
    let limit = Duration::from_millis(1000);
    let one = time_budget_capacity_hint(limit, 9, 1, usize::MAX);
    let eight = time_budget_capacity_hint(limit, 9, 8, usize::MAX);
    assert_eq!(eight, 8 * one);
    assert_eq!(
        time_budget_capacity_hint(limit, 9, 8, one),
        one,
        "clamped to the cap"
    );
    assert_eq!(
        time_budget_capacity_hint(limit, 9, 0, usize::MAX),
        one,
        "no helpers is one thread"
    );
}

/// A sleeping first evaluation: the root expansion, which happens before any
/// simulation, takes `delay`.
struct SlowRoot {
    inner: HashEval,
    delay: Duration,
    calls: u32,
}

impl LeafEvaluator for SlowRoot {
    fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval {
        if self.calls == 0 {
            std::thread::sleep(self.delay);
        }
        self.calls += 1;
        self.inner.evaluate(rs, pos, legal)
    }
}

/// The root expansion of a call that reuses nothing happens before the search
/// clock starts; the time budget must be charged for it all the same.
#[test]
fn a_fresh_call_charges_its_pre_search_work_to_the_time_budget() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let mut searcher = MctsSearcher::for_gumbel(SlowRoot {
        inner: HashEval,
        delay: Duration::from_millis(400),
        calls: 0,
    });
    let start = Instant::now();
    let (report, _) = searcher.search_gumbel_resumable(
        &pos,
        &rs,
        &[],
        Budget::time(Duration::from_millis(500)),
        &gumbel_opts(64, 8),
        1,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let elapsed = start.elapsed();
    assert!(pos.legal_move_list(&rs).contains(report.best_move));
    assert!(
        elapsed < Duration::from_millis(850),
        "a 500 ms call whose root expansion took 400 ms ran {elapsed:?}: the expansion was not charged"
    );
}

/// End to end: with the cap closing in, sequential halving frees what the
/// eliminated candidates built (a visited root child left without a
/// subtree), the survivors keep simulating, and the usual invariants hold.
#[test]
fn halving_under_a_closing_cap_frees_eliminated_candidates() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    const CAP: usize = 1_500 * NODE_BYTES;
    let mut searcher = MctsSearcher::for_gumbel(HashEval).with_byte_cap_for_test(CAP);
    let (report, session) = searcher.search_gumbel_resumable(
        &pos,
        &rs,
        &[],
        Budget::nodes(20_000),
        &gumbel_opts(64, 8),
        1,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let forest = session
        .expect("a non-terminal root returns a session")
        .forest;
    assert!(forest.total_budget() <= CAP);
    assert!(forest.used_bytes() <= forest.total_budget());
    assert!(forest_is_consistent(&forest));
    assert_eq!(u64::from(forest.root.visits), report.nodes);
    assert_eq!(forest.children_visits(), report.nodes);
    let freed = (0..forest.num_children())
        .filter(|&i| forest.subs[i].nodes.len() == 1 && forest.child(i).visits > 1)
        .count();
    assert!(freed > 0, "no eliminated candidate was freed");
}

/// A time-budget call (several anytime rounds) under a tiny cap: the forest
/// stays consistent and summarises its children, and a root child freed in
/// one call is expanded again when a later one has room for it.
#[test]
fn a_released_root_child_expands_again_in_a_later_round() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    const CAP: usize = 1_500 * NODE_BYTES;
    let mut searcher = MctsSearcher::for_gumbel(HashEval).with_byte_cap_for_test(CAP);
    let (report, session) = searcher.search_gumbel_resumable(
        &pos,
        &rs,
        &[],
        Budget::time(Duration::from_millis(300)),
        &gumbel_opts(64, 8),
        1,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let session = session.expect("a non-terminal root returns a session");
    assert!(
        report.nodes > 64 + 128,
        "the call must have run several rounds"
    );
    let forest = &session.forest;
    assert!(forest_is_consistent(forest));
    assert_eq!(u64::from(forest.root.visits), forest.children_visits());
    let freed: Vec<usize> = (0..forest.num_children())
        .filter(|&i| forest.subs[i].nodes.len() == 1 && forest.child(i).visits > 1)
        .collect();
    assert!(!freed.is_empty(), "no root child was released");

    // Under the same cap the finalists keep every byte and the released
    // children stay capped for good; with room again (here, a larger cap) a
    // later call expands them afresh (and, far from the new cap, keeps them).
    searcher.byte_cap = CAP * 20;
    let (_, next) = searcher.continue_gumbel_session(
        session,
        Budget::nodes(3_000),
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let forest = &next.forest;
    assert!(forest_is_consistent(forest));
    assert_eq!(u64::from(forest.root.visits), forest.children_visits());
    assert!(
        freed.iter().any(|&i| forest.child(i).is_expanded()),
        "none of the released root children was expanded again"
    );
}

/// Growth never copies what the tree already holds (roadmap 4.8, part 2): a
/// node or an edge pushed early is at the same address after the tree has
/// grown through many segments, so no growth ever moves a large block inside a
/// batch the clock cannot interrupt.
#[test]
fn growing_the_tree_through_many_segments_moves_nothing() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let mut searcher = plain_searcher();
    let mut nodes = Arena::new(Node::new(pos, NO_PARENT, &rs));
    for _ in 0..50 {
        searcher.simulate(&mut nodes, &rs);
    }
    let node_addr = |a: &Arena, i: usize| &a[i] as *const Node as usize;
    let edge_addr = |a: &Arena, i: usize| &a.edges[i] as *const Edge as usize;
    let (n0, n10, e0, e10) = (
        node_addr(&nodes, 0),
        node_addr(&nodes, 10),
        edge_addr(&nodes, 0),
        edge_addr(&nodes, 10),
    );
    let (nodes_then, edges_then) = (nodes.len(), nodes.edges.len());
    // Every simulation adds at most one node, so this is enough to fill
    // more than three node segments (and the edges, about nine per node, more
    // than three edge segments).
    for _ in 0..4 << NODE_SEGMENT_SHIFT {
        searcher.simulate(&mut nodes, &rs);
    }
    assert!(
        nodes.len() > nodes_then + 3 * (1 << NODE_SEGMENT_SHIFT)
            && nodes.edges.len() > edges_then + 3 * (1 << EDGE_SEGMENT_SHIFT),
        "the tree must have grown through several new segments of each kind"
    );
    assert_eq!(n0, node_addr(&nodes, 0));
    assert_eq!(n10, node_addr(&nodes, 10));
    assert_eq!(e0, edge_addr(&nodes, 0));
    assert_eq!(e10, edge_addr(&nodes, 10));
    // What is allocated is the tree plus at most the partly filled last
    // segment of each kind.
    assert!(
        nodes.capacity_bytes()
            < nodes.bytes()
                + (NODE_BYTES << NODE_SEGMENT_SHIFT)
                + (EDGE_BYTES << EDGE_SEGMENT_SHIFT)
    );
}

/// The tree's byte cap is a runtime setting, checked against the `u32` indices
/// it must address.
#[test]
fn the_tree_size_is_checked_against_the_index_width() {
    use super::node::MAX_TREE_BYTES;

    assert_eq!(TreeBytes::new(0), Err(TreeBytesError::Zero));
    assert!(matches!(
        TreeBytes::new(usize::MAX),
        Err(TreeBytesError::TooLarge { .. })
    ));
    assert!(matches!(
        TreeBytes::from_mib(usize::MAX),
        Err(TreeBytesError::TooLarge { .. })
    ));
    assert!(matches!(
        TreeBytes::new(MAX_TREE_BYTES),
        Err(TreeBytesError::TooLarge { .. })
    ));
    let largest = match TreeBytes::new(MAX_TREE_BYTES) {
        Err(TreeBytesError::TooLarge { max, .. }) => max,
        _ => unreachable!(),
    };
    assert!(TreeBytes::new(largest).is_ok());
    // A cap that large still leaves every index below its sentinel.
    assert!(largest / EDGE_BYTES < NO_CHILD as usize);
    assert!(largest / NODE_BYTES < NO_PARENT as usize);
    assert_eq!(TreeBytes::from_mib(1024), Ok(TreeBytes::default()));
    assert_eq!(TreeBytes::default().get(), ARENA_BYTE_CAP);
    let message = TreeBytesError::TooLarge {
        requested: 1,
        max: 2 << 20,
    }
    .to_string();
    assert!(message.contains("overflow"), "{message}");

    let searcher = MctsSearcher::for_gumbel(HashEval)
        .with_tree_bytes(TreeBytes::from_mib(1).expect("1 MiB is addressable"));
    assert_eq!(searcher.byte_cap, 1 << 20);
}
