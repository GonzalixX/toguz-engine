//! Abstract fixed-point solver for cyclic negamax value graphs.
//!
//! ADR 0014 went through five rounds on `solve_layer` (see the ADR's five
//! 2026-09-14 addenda, in order, for the full history) before landing on the
//! correct algorithm: first decompose the *non-capturing move graph* of a
//! layer into strongly connected components (SCC), process the resulting
//! condensation DAG in reverse topological order (a component is only
//! resolved once every component it points to is already resolved), resolve
//! trivial (single-node, no self-loop) components directly, and resolve
//! non-trivial components (size > 1, or a single node with a self-loop) by
//! synchronous (Jacobi) value iteration seeded at `0`, restricted to that
//! component's own nodes.
//!
//! This module implements exactly that algorithm as a small, fully generic
//! engine with **no reference to [`tk_core`], [`tk_core::Position`], or
//! [`tk_core::Ruleset`]** -- deliberately, per the task that produced it: the
//! four previous attempts were all diagnosed and fixed using a `Ruleset`
//! toy problem, which made it easy to mistake a bug in the fixed-point
//! *engine itself* for a bug in how a `Ruleset`'s moves were enumerated
//! into a graph. Isolating the engine here, and validating it first against
//! small graphs solved by hand (see `tests` below, and the ADR's own
//! 2026-09-14 "algoritmo correcto" addendum, which works the two-node case
//! below by hand), removes that confound before [`crate::solve`] wires it up
//! to real layers.

/// Opaque identifier for a node in a [`Graph`]: an index into
/// [`Graph::nodes`].
pub type NodeId = usize;

/// One node of an abstract value graph.
///
/// A node's value is the maximum over every option it has: each entry of
/// `fixed` contributes its value directly (already a known constant --
/// e.g. a capturing move into an already-solved lower tablebase layer, or a
/// terminal position's own outcome, modeled as a node with no `edges`), and
/// each entry of `edges` contributes `-value(target)` once `target` is
/// resolved (the negamax sign flip on a within-graph, "no immediate
/// resolution" transition -- e.g. a non-capturing move within the same
/// tablebase layer). A node with neither (no options at all) is `0` by
/// convention, the same "no forceable progress" convention [`solve`] uses
/// for an inescapable cycle.
#[derive(Debug, Clone, Default)]
pub struct Node {
    /// Already-known constant contributions.
    pub fixed: Vec<i64>,
    /// Edges to other nodes of the *same* [`Graph`]; a node's own id is a
    /// valid edge target (a self-loop).
    pub edges: Vec<NodeId>,
}

impl Node {
    /// A node with no options at all: resolves to `0` (module docs).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A node whose only option is a single fixed contribution `value` --
    /// the shape a terminal position takes when built as a graph node.
    #[must_use]
    pub fn terminal(value: i64) -> Self {
        Self {
            fixed: vec![value],
            edges: Vec::new(),
        }
    }
}

/// An abstract, possibly cyclic, value graph. [`solve`] resolves every
/// node's value.
#[derive(Debug, Clone, Default)]
pub struct Graph {
    /// `nodes[id]` is the node with id `id`; [`NodeId`] is just an index
    /// into this vector.
    pub nodes: Vec<Node>,
}

impl Graph {
    /// An empty graph.
    #[must_use]
    pub fn new() -> Self {
        Self { nodes: Vec::new() }
    }

    /// Appends `node` and returns its freshly assigned [`NodeId`].
    pub fn push(&mut self, node: Node) -> NodeId {
        self.nodes.push(node);
        self.nodes.len() - 1
    }
}

/// Computes a single node's value as the max over its fixed contributions
/// and the negamax contribution of each edge (module docs); `0` if it has
/// neither.
fn resolve_value(node: &Node, mut lookup: impl FnMut(NodeId) -> i64) -> i64 {
    let mut best: Option<i64> = None;
    for &f in &node.fixed {
        best = Some(best.map_or(f, |b: i64| b.max(f)));
    }
    for &e in &node.edges {
        let candidate = -lookup(e);
        best = Some(best.map_or(candidate, |b: i64| b.max(candidate)));
    }
    best.unwrap_or(0)
}

/// Tarjan's strongly connected components algorithm, iterative (an explicit
/// work stack instead of recursion) so a long chain of edges in a large
/// tablebase layer can never blow the call stack.
///
/// Returns `scc_id`, `scc_id[v]` the component index of node `v`. Crucially
/// for [`solve`]: Tarjan identifies (pops) components in an order that is
/// already the reverse topological order of the condensation DAG -- if there
/// is an edge from a node in component `a` to a node in a *different*
/// component `b`, then `scc_id[b] < scc_id[a]` always (`b` is identified
/// first). This is the standard property that lets [`solve`] below process
/// `scc_id` in plain ascending order with no separate topological sort step.
fn tarjan_scc(adjacency: &[Vec<NodeId>]) -> Vec<usize> {
    let n = adjacency.len();
    let mut index_of = vec![usize::MAX; n];
    let mut lowlink = vec![0usize; n];
    let mut on_stack = vec![false; n];
    let mut tarjan_stack: Vec<NodeId> = Vec::new();
    let mut scc_id = vec![usize::MAX; n];
    let mut next_index = 0usize;
    let mut next_scc = 0usize;

    for start in 0..n {
        if index_of[start] != usize::MAX {
            continue;
        }
        // Explicit DFS work stack: (node, index of the next child of `node`
        // still to visit in `adjacency[node]`).
        let mut work: Vec<(NodeId, usize)> = vec![(start, 0)];
        index_of[start] = next_index;
        lowlink[start] = next_index;
        next_index += 1;
        tarjan_stack.push(start);
        on_stack[start] = true;

        while let Some(&(v, child_ix)) = work.last() {
            if child_ix < adjacency[v].len() {
                let w = adjacency[v][child_ix];
                work.last_mut().expect("work is non-empty: just matched").1 = child_ix + 1;
                if index_of[w] == usize::MAX {
                    index_of[w] = next_index;
                    lowlink[w] = next_index;
                    next_index += 1;
                    tarjan_stack.push(w);
                    on_stack[w] = true;
                    work.push((w, 0));
                } else if on_stack[w] {
                    lowlink[v] = lowlink[v].min(index_of[w]);
                }
            } else {
                work.pop();
                if let Some(&(parent, _)) = work.last() {
                    lowlink[parent] = lowlink[parent].min(lowlink[v]);
                }
                if lowlink[v] == index_of[v] {
                    loop {
                        let w = tarjan_stack
                            .pop()
                            .expect("Tarjan stack must still hold v's own component");
                        on_stack[w] = false;
                        scc_id[w] = next_scc;
                        if w == v {
                            break;
                        }
                    }
                    next_scc += 1;
                }
            }
        }
    }

    debug_assert!(
        scc_id.iter().all(|&id| id != usize::MAX),
        "tarjan_scc: every node must end up assigned to exactly one component"
    );
    scc_id
}

/// Safety backstop against a non-terminating Jacobi iteration (module docs):
/// with well-formed input (finite, integer-valued fixed contributions) the
/// theory guarantees convergence in finitely many passes, so hitting this
/// bound means a bug in how the [`Graph`] was built, not genuine
/// non-convergence -- see the `assert!` message where it is used.
const MAX_JACOBI_PASSES: usize = 1_000_000;

/// Resolves every node of `graph` (module docs): strongly connected
/// components first (via [`tarjan_scc`]), processed in the order Tarjan
/// already produces them in (reverse topological order of the condensation
/// DAG, so a component's dependencies are always already resolved),
/// trivial components computed directly, non-trivial components resolved by
/// synchronous (Jacobi) value iteration seeded at `0` and restricted to
/// that component's own nodes.
///
/// Returns one value per node, indexed by [`NodeId`] the same way
/// [`Graph::nodes`] is.
#[must_use]
pub fn solve(graph: &Graph) -> Vec<i64> {
    let n = graph.nodes.len();
    let adjacency: Vec<Vec<NodeId>> = graph.nodes.iter().map(|node| node.edges.clone()).collect();
    let scc_id = tarjan_scc(&adjacency);
    let scc_count = scc_id.iter().copied().max().map_or(0, |m| m + 1);

    let mut members: Vec<Vec<NodeId>> = vec![Vec::new(); scc_count];
    for (v, &id) in scc_id.iter().enumerate() {
        members[id].push(v);
    }

    let mut values: Vec<Option<i64>> = vec![None; n];
    // Reused across components: `local_pos[v]` is only meaningful for `v`
    // in the component currently being resolved (guarded below by checking
    // `scc_id[v] == scc_index`, never trusted on its own).
    let mut local_pos: Vec<usize> = vec![usize::MAX; n];

    for (scc_index, group) in members.iter().enumerate() {
        let is_self_loop = group.len() == 1 && graph.nodes[group[0]].edges.contains(&group[0]);

        if group.len() == 1 && !is_self_loop {
            // Trivial component: every edge target is, by tarjan_scc's own
            // ordering guarantee, in an already-resolved earlier component.
            let v = group[0];
            let value = resolve_value(&graph.nodes[v], |w| {
                values[w].expect(
                    "trivial component: every edge target must already be resolved \
                     (tarjan_scc reverse-topological-order invariant)",
                )
            });
            values[v] = Some(value);
            continue;
        }

        // Non-trivial component (more than one node, or a single
        // self-looping node): synchronous (Jacobi) value iteration seeded
        // at 0, restricted to this component (ADR 0014, 2026-09-14
        // addendum "algoritmo correcto").
        for (i, &v) in group.iter().enumerate() {
            local_pos[v] = i;
        }
        let mut local: Vec<i64> = vec![0; group.len()];
        let mut passes = 0usize;
        loop {
            let mut next_local = vec![0i64; group.len()];
            let mut changed = false;
            for (i, &v) in group.iter().enumerate() {
                let value = resolve_value(&graph.nodes[v], |w| {
                    if scc_id[w] == scc_index {
                        local[local_pos[w]]
                    } else {
                        values[w].expect(
                            "non-trivial component: every edge leaving it must already be \
                             resolved (tarjan_scc reverse-topological-order invariant)",
                        )
                    }
                });
                if value != local[i] {
                    changed = true;
                }
                next_local[i] = value;
            }
            local = next_local;
            passes += 1;
            if !changed {
                break;
            }
            assert!(
                passes < MAX_JACOBI_PASSES,
                "fixpoint::solve: Jacobi iteration over a {}-node strongly connected \
                 component did not converge within {MAX_JACOBI_PASSES} passes -- values are \
                 theoretically bounded, so this means a bug in how the Graph was built (e.g. \
                 an edge that should leave the component but does not), not genuine \
                 non-convergence",
                group.len(),
            );
        }

        for (i, &v) in group.iter().enumerate() {
            values[v] = Some(local[i]);
        }
    }

    values
        .into_iter()
        .enumerate()
        .map(|(v, value)| value.unwrap_or_else(|| panic!("node {v} must be resolved by solve")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ADR 0014 2026-09-14 "algoritmo correcto" addendum's own minimal
    /// hand-verified case, reproduced here as the *first* test of this
    /// engine (per that addendum's own instruction): node `A` has a single
    /// non-capturing edge to `B`; `B` has a non-capturing edge back to `A`
    /// and a fixed capturing contribution of `5`. `{A, B}` is a single
    /// strongly connected component. Worked by hand in the ADR (and
    /// reproduced in this module's own doc comment derivation): the
    /// equations `value(A) = -value(B)` and `value(B) = max(-value(A), 5)`
    /// admit any `value(B) >= 5` by pure algebra, but Jacobi iteration
    /// seeded at `0` converges to the unique value reachable by real play,
    /// `value(A) = -5, value(B) = 5`:
    ///
    /// ```text
    /// pass 0: A=0,  B=0
    /// pass 1: A=-B0=0        B=max(-A0,5)=5
    /// pass 2: A=-B1=-5       B=max(-A1,5)=5
    /// pass 3: A=-B2=-5       B=max(-A2,5)=5   (stable)
    /// ```
    #[test]
    fn two_node_cycle_with_one_capture_exit_matches_the_adr_hand_derivation() {
        let mut g = Graph::new();
        let a = g.push(Node::new());
        let b = g.push(Node::new());
        g.nodes[a].edges.push(b);
        g.nodes[b].edges.push(a);
        g.nodes[b].fixed.push(5);

        let values = solve(&g);
        assert_eq!(values[a], -5);
        assert_eq!(values[b], 5);
    }

    /// A single node whose only option is a self-loop and nothing else: no
    /// side can ever force progress out of it, so by the "no forceable
    /// progress: 0" convention (ADR 0014 D4) its value must be exactly `0`.
    /// Hand-derivation: the only equation is `value(v) = -value(v)`, i.e.
    /// `2 * value(v) = 0`, i.e. `value(v) = 0` -- the unique solution, and
    /// exactly what seeding at `0` with a single Jacobi pass produces
    /// (`next = -0 = 0`, unchanged, so it also converges immediately).
    #[test]
    fn lone_self_loop_with_no_other_option_resolves_to_zero() {
        let mut g = Graph::new();
        let v = g.push(Node::new());
        g.nodes[v].edges.push(v);

        let values = solve(&g);
        assert_eq!(values[v], 0);
    }

    /// A three-node chain with no cycle at all, `A -> B -> C`, `C` terminal
    /// with a fixed value of `7`: this exercises the trivial-component path
    /// (every component here has exactly one node and no self-loop) and
    /// must match plain negamax computed by hand: `value(C) = 7`,
    /// `value(B) = -value(C) = -7`, `value(A) = -value(B) = 7`.
    #[test]
    fn acyclic_three_node_chain_matches_hand_negamax() {
        let mut g = Graph::new();
        let c = g.push(Node::terminal(7));
        let b = g.push(Node::new());
        let a = g.push(Node::new());
        g.nodes[b].edges.push(c);
        g.nodes[a].edges.push(b);

        let values = solve(&g);
        assert_eq!(values[c], 7);
        assert_eq!(values[b], -7);
        assert_eq!(values[a], 7);
    }

    /// A three-node strongly connected component, `X -> Y -> Z -> X`, with
    /// `Z` additionally holding a fixed capturing contribution of `5` (the
    /// only decision point in the whole graph: `X` and `Y` each have a
    /// single forced option).
    ///
    /// Hand-derivation: `value(X) = -value(Y)`, `value(Y) = -value(Z)`, so
    /// `value(X) = value(Z)`; `value(Z) = max(5, -value(X)) = max(5,
    /// -value(Z))`. If `value(Z) = 5`: `max(5, -5) = 5`, self-consistent.
    /// Game-theoretically this is also the *correct* fixed point, not just
    /// an algebraically consistent one: `X` and `Y` are forced moves with no
    /// alternative, so from `X` the only line of play reaches `Z` two plies
    /// later, where `Z`'s mover strictly prefers capturing `5` over handing
    /// the (worse, `-5`) position back to `X`; `value(X) = value(Z) = 5`
    /// follows from the double sign flip over those two forced plies.
    /// Jacobi seeded at `0` (worked by hand the same way as the two-node
    /// case): `pass0 X=Y=Z=0`; `pass1 X=0,Y=0,Z=5`; `pass2 X=0,Y=-5,Z=5`;
    /// `pass3 X=5,Y=-5,Z=5`; `pass4 X=5,Y=-5,Z=5` (stable).
    #[test]
    fn three_node_cycle_with_one_capture_exit_matches_hand_derivation() {
        let mut g = Graph::new();
        let x = g.push(Node::new());
        let y = g.push(Node::new());
        let z = g.push(Node::new());
        g.nodes[x].edges.push(y);
        g.nodes[y].edges.push(z);
        g.nodes[z].edges.push(x);
        g.nodes[z].fixed.push(5);

        let values = solve(&g);
        assert_eq!(values[x], 5);
        assert_eq!(values[y], -5);
        assert_eq!(values[z], 5);
    }

    /// The two-node case again, but with the nodes pushed onto the
    /// [`Graph`] (and hence assigned [`NodeId`]s, and hence iterated over
    /// inside [`solve`]) in the opposite order. Jacobi iteration inside an
    /// SCC recomputes every member from a single fixed snapshot of the
    /// *previous* pass (module docs) so it cannot depend on what order the
    /// current pass visits members in; this pins that down as a regression
    /// check the same way `two_node_cycle_with_one_capture_exit_matches_the_adr_hand_derivation`
    /// does, just with `B` pushed first instead of `A`.
    #[test]
    fn two_node_cycle_result_does_not_depend_on_node_push_order() {
        let mut g = Graph::new();
        let b = g.push(Node::new());
        let a = g.push(Node::new());
        g.nodes[a].edges.push(b);
        g.nodes[b].edges.push(a);
        g.nodes[b].fixed.push(5);

        let values = solve(&g);
        assert_eq!(values[a], -5);
        assert_eq!(values[b], 5);
    }
}
