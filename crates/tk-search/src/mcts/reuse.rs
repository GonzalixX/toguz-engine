//! Tree reuse between moves (roadmap 4.1): finding the subtree of a
//! previous Gumbel search that already covers the position the *next* move
//! is searched from, and rebuilding the forest around just that subtree.

use tk_core::{Position, Ruleset};

use super::chunked::Chunked;
use super::forest::{Forest, SubArena};
use super::node::{
    Arena, Edge, Node, EDGE_BYTES, EDGE_SEGMENT_SHIFT, NODE_BYTES, NODE_SEGMENT_SHIFT, NO_CHILD,
    NO_PARENT,
};

/// A [`super::node::Arena`]'s node sequence.
type Nodes = Chunked<Node, NODE_SEGMENT_SHIFT>;
/// A [`super::node::Arena`]'s edge sequence.
type Edges = Chunked<Edge, EDGE_SEGMENT_SHIFT>;

/// Marks a node outside every kept group in [`retain_forest`]'s bookkeeping.
const NOT_KEPT: u8 = u8::MAX;

/// Looks for a depth-1 or depth-2 descendant of `forest.root` (the previous
/// search's own root) whose own position is exactly `pos`: the node the next
/// search would reuse as its new root instead of expanding `pos` from
/// scratch. Returns `(sub, local)`: the sub-arena it lives in and its index in
/// there. Depth 1 is a root child, `local == 0`; depth 2 is a child of one.
/// Depth 0 (the root itself) is deliberately not considered here -- resuming
/// onto the *same* position is [`super::MctsSearcher::continue_gumbel_session`]'s
/// job, not this one's.
///
/// Only an expanded, non-terminal candidate qualifies: an unexpanded one has
/// no statistics worth carrying over, and a terminal one is never searched
/// again regardless (the caller never reaches a terminal position). Several
/// candidates matching `pos` (in principle possible if a mirrored sequence
/// of moves reaches the same position twice) prefer the one with the most
/// visits; ties go to the first in sub-arena, then move order, the same deterministic
/// convention every other tie-break in this engine follows.
pub(super) fn find_reuse_root(forest: &Forest, pos: &Position) -> Option<(usize, usize)> {
    let mut best: Option<(usize, usize)> = None;
    for (s, sub) in forest.subs.iter().enumerate() {
        let nodes = &sub.nodes;
        best = consider(forest, (s, 0), pos, best);
        // A child nobody has visited has no node, and so is neither expanded
        // nor eligible; the edges are walked in move order, which is the
        // order the tie-break below has always seen the candidates in.
        if nodes[0].is_expanded() {
            for e in nodes.edge_range(0) {
                let child = nodes.edges[e].child;
                if child != NO_CHILD {
                    best = consider(forest, (s, child as usize), pos, best);
                }
            }
        }
    }
    best
}

/// Whether `at` is an eligible candidate (`find_reuse_root`'s own doc
/// comment) and, if so, whether it beats `best` so far.
fn consider(
    forest: &Forest,
    at: (usize, usize),
    pos: &Position,
    best: Option<(usize, usize)>,
) -> Option<(usize, usize)> {
    let node = &forest.subs[at.0].nodes[at.1];
    if node.pos != *pos || !node.is_expanded() || node.terminal.is_some() {
        return best;
    }
    match best {
        None => Some(at),
        Some(b) => {
            let b_visits = forest.subs[b.0].nodes[b.1].visits;
            // Iteration order is sub-arena, then move order, so a tie keeps `b`.
            if node.visits > b_visits {
                Some(at)
            } else {
                best
            }
        }
    }
}

/// Rebuilds `old` as the forest rooted at `old.subs[sub].nodes[local]` (an
/// entry found by [`find_reuse_root`]), discarding every other node: the new
/// root's `parent` is [`NO_PARENT`] (the same convention a fresh root
/// follows), exactly as if a fresh search had started from that position --
/// except every descendant keeps its `visits`/`value_sum`/`proof`/`terminal`
/// statistics and its edge's prior from the search that built them, and the
/// root keeps its own `visits`/`value_sum`/`proof`.
///
/// Every other sub-arena is dropped first. In the one that holds the new root,
/// each of the new root's children heads a group of kept nodes (itself and its
/// descendants) together with the edges those nodes own; a group becomes a
/// sub-arena of the new forest, in the new root's child order. A child nobody
/// had visited has no node: its sub-arena is a fresh single node built from
/// the edge (a forest needs one root node per root child).
///
/// 1. Walks the nodes once in ascending index order, assigning each kept node
///    to its group and its new local index (its rank in the group). A
///    node's parent always has a smaller index, so one pass is enough. The
///    kept nodes' edge runs, taken in ascending order of where they sit in
///    the edge array, get their new offsets in their group's edge array.
/// 2. Copies every group except the largest into fresh vectors, remapping
///    `parent`/`first_edge` and the edges' `child` indices.
/// 3. Compacts the largest group in place, swapping each kept node into its
///    final slot in ascending source order and sliding each kept edge run
///    down (every move goes to an index no larger than the one it sits at,
///    so a destination is never a node or run still to be read). It keeps the
///    old, larger capacity; [`Forest::reserve_for_call`] sets it to the new
///    budget.
///
/// Every sub-arena's `budget` becomes its size in bytes, so the forest's
/// logical size is exactly what it holds. Peak memory is the old sub-arena
/// plus the groups copied out in step 2.
///
/// # Panics
///
/// Debug builds assert that the result is a well-formed forest
/// ([`forest_is_consistent`]).
// The passes below index `group`/`remap` by node index in lock step with
// `nodes`: iterating one of them instead would not read better.
#[allow(clippy::needless_range_loop)]
pub(super) fn retain_forest(old: Forest, sub: usize, local: usize, rs: &Ruleset) -> Forest {
    let mut subs = old.subs;
    let kept = subs.swap_remove(sub);
    drop(subs);
    let Arena {
        mut nodes,
        mut edges,
    } = kept.nodes;

    let mut root = nodes[local];
    let first = root.first_edge as usize;
    let k = root.num_children as usize;
    debug_assert!(
        k > 0 && k < usize::from(NOT_KEPT),
        "a reused root must be expanded"
    );
    // The root's own edges, read before any compaction moves them.
    let root_edges: Vec<Edge> = (first..first + k).map(|e| edges[e]).collect();
    let old_len = nodes.len();

    // Pass 1: group and new local index of every kept node.
    let mut group = vec![NOT_KEPT; old_len];
    let mut remap = vec![0u32; old_len];
    let mut counts = vec![0u32; k];
    for (j, edge) in root_edges.iter().enumerate() {
        if edge.child != NO_CHILD {
            group[edge.child as usize] = j as u8;
        }
    }
    for i in local + 1..old_len {
        if group[i] == NOT_KEPT {
            group[i] = group[nodes[i].parent as usize];
        }
        let g = group[i];
        if g != NOT_KEPT {
            remap[i] = counts[g as usize];
            counts[g as usize] += 1;
        }
    }
    // Edge runs of the kept expanded nodes, in array order, with their new
    // offsets in their group's edge array.
    let mut runs: Vec<(usize, usize, usize)> = (local + 1..old_len)
        .filter(|&i| group[i] != NOT_KEPT && nodes[i].num_children > 0)
        .map(|i| {
            (
                nodes[i].first_edge as usize,
                i,
                usize::from(nodes[i].num_children),
            )
        })
        .collect();
    runs.sort_unstable();
    let mut edge_counts = vec![0u32; k];
    let mut edge_offset = vec![0u32; old_len];
    for &(_, i, n) in &runs {
        let g = group[i] as usize;
        edge_offset[i] = edge_counts[g];
        edge_counts[g] += n as u32;
    }
    let bytes_of =
        |j: usize| counts[j] as usize * NODE_BYTES + edge_counts[j] as usize * EDGE_BYTES;
    let largest =
        (0..k)
            .filter(|&j| counts[j] > 0)
            .fold(None, |best: Option<usize>, j| match best {
                Some(b) if bytes_of(b) >= bytes_of(j) => Some(b),
                _ => Some(j),
            });

    // The node `i` as it stands in its new sub-arena.
    let relocated = |nodes: &Nodes, i: usize| -> Node {
        let mut node = nodes[i];
        node.parent = if node.parent as usize == local {
            NO_PARENT
        } else {
            remap[node.parent as usize]
        };
        node.first_edge = if node.num_children > 0 {
            edge_offset[i]
        } else {
            0
        };
        node
    };
    let relocated_edge = |edge: &Edge| -> Edge {
        let mut edge = *edge;
        if edge.child != NO_CHILD {
            edge.child = remap[edge.child as usize];
        }
        edge
    };

    // Pass 2: copy out every group but the largest.
    let mut node_copies: Vec<Nodes> = (0..k).map(|_| Nodes::default()).collect();
    let mut edge_copies: Vec<Edges> = (0..k).map(|_| Edges::default()).collect();
    for i in local + 1..old_len {
        let g = group[i];
        if g != NOT_KEPT && Some(g as usize) != largest {
            node_copies[g as usize].push(relocated(&nodes, i));
        }
    }
    for &(src, i, n) in &runs {
        let g = group[i] as usize;
        if Some(g) != largest {
            for e in src..src + n {
                edge_copies[g].push(relocated_edge(&edges[e]));
            }
        }
    }

    // Pass 3: compact the largest group in place. The edge runs first
    // (they only need the offsets above), then the nodes.
    if let Some(largest) = largest {
        for &(src, i, n) in &runs {
            if group[i] as usize != largest {
                continue;
            }
            let dst = edge_offset[i] as usize;
            // Ascending, and `dst <= src`: a slot is never overwritten before
            // it is read.
            for e in 0..n {
                edges[dst + e] = relocated_edge(&edges[src + e]);
            }
        }
        edges.truncate(edge_counts[largest] as usize);
        for i in local + 1..old_len {
            if group[i] as usize != largest {
                continue;
            }
            let ni = remap[i] as usize;
            let node = relocated(&nodes, i);
            nodes.swap(ni, i);
            nodes[ni] = node;
        }
        nodes.truncate(counts[largest] as usize);
        node_copies[largest] = std::mem::take(&mut nodes);
        edge_copies[largest] = std::mem::take(&mut edges);
    }

    root.parent = NO_PARENT;
    root.first_edge = 0;
    let new_subs = node_copies
        .into_iter()
        .zip(edge_copies)
        .zip(root_edges)
        .map(|((nodes, edges), mut edge)| {
            edge.child = NO_CHILD;
            if nodes.is_empty() {
                // A child nobody had visited: no node to carry over.
                SubArena::new(Node::from_edge(&root.pos, &edge, NO_PARENT, rs), edge)
            } else {
                let arena = Arena { nodes, edges };
                SubArena {
                    budget: arena.bytes(),
                    nodes: arena,
                    edge,
                }
            }
        })
        .collect();
    let forest = Forest {
        root,
        subs: new_subs,
    };
    // `forest_is_consistent` only exists at all behind
    // `#[cfg(debug_assertions)]` (it is dead weight in a release build
    // otherwise), so the call itself has to be behind the same `cfg`.
    #[cfg(debug_assertions)]
    debug_assert!(
        forest_is_consistent(&forest),
        "retain_forest must leave a well-formed forest behind"
    );
    forest
}

/// Checks that `arena` is well-formed: the root has no parent, every other
/// node's `parent` is a smaller index with an edge that points back at it,
/// and every expanded node's edges are exactly the run its own doc comment
/// promises, each pointing at nothing yet or at a node that names the
/// expanded node as its parent.
#[cfg(any(test, debug_assertions))]
pub(super) fn tree_is_consistent(arena: &Arena) -> bool {
    if arena.is_empty() || arena[0].parent != NO_PARENT {
        return false;
    }
    for (i, node) in arena.iter().enumerate().skip(1) {
        let parent = node.parent as usize;
        if parent >= i {
            return false;
        }
        let range = arena.edge_range(parent);
        if range.end > arena.edges.len()
            || !range
                .into_iter()
                .any(|e| arena.edges[e].child as usize == i)
        {
            return false;
        }
    }
    for (i, node) in arena.iter().enumerate() {
        if node.is_expanded() {
            let range = arena.edge_range(i);
            if range.end > arena.edges.len() {
                return false;
            }
            for e in range {
                let edge = &arena.edges[e];
                if edge.child != NO_CHILD
                    && (edge.child as usize >= arena.len()
                        || arena[edge.child as usize].parent as usize != i)
                {
                    return false;
                }
            }
        }
    }
    true
}

/// Checks that `forest` is well-formed: one sub-arena per root child, each a
/// consistent tree ([`tree_is_consistent`]) that fits its own budget, with
/// the move that leads to it in its edge.
#[cfg(any(test, debug_assertions))]
pub(super) fn forest_is_consistent(forest: &Forest) -> bool {
    forest.root.parent == NO_PARENT
        && forest.root.num_children as usize == forest.subs.len()
        && forest.subs.iter().all(|sub| {
            tree_is_consistent(&sub.nodes)
                && sub.nodes.bytes() <= sub.budget
                && !sub.edge.mv.is_none()
        })
}
