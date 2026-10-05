//! Tree reuse between moves (roadmap 4.1): finding the subtree of a
//! previous Gumbel search that already covers the position the *next* move
//! is searched from, and rebuilding the forest around just that subtree.

use tk_core::{Move, Position};

use super::forest::{Forest, SubArena};
use super::node::{Node, NO_PARENT};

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
/// visits; ties go to the lowest `(sub, local)`, the same deterministic
/// convention every other tie-break in this engine follows.
pub(super) fn find_reuse_root(forest: &Forest, pos: &Position) -> Option<(usize, usize)> {
    let mut best: Option<(usize, usize)> = None;
    for (s, sub) in forest.subs.iter().enumerate() {
        let nodes = &sub.nodes;
        best = consider(forest, (s, 0), pos, best);
        let child = &nodes[0];
        if child.is_expanded() {
            let start = child.first_child as usize;
            for d2 in start..start + child.num_children as usize {
                best = consider(forest, (s, d2), pos, best);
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
            // Iteration order is ascending `(sub, local)`, so a tie keeps `b`.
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
/// root's `parent` is [`NO_PARENT`], its `prior` is `1.0` and its
/// `mv_from_parent` is [`Move::NONE`] (the same convention a fresh root
/// follows), exactly as if a fresh search had started from that position --
/// except every descendant keeps its `visits`/`value_sum`/`prior`/`proof`/
/// `terminal` statistics from the search that built them, and the root keeps
/// its own `visits`/`value_sum`/`proof`.
///
/// Every other sub-arena is dropped first. In the one that holds the new root,
/// each of the new root's children heads a group of kept nodes (itself and its
/// descendants); a group becomes a sub-arena of the new forest, in the new
/// root's child order:
///
/// 1. Walks the nodes once in ascending index order, assigning each kept node
///    to its group and its new local index (its rank in the group). A
///    node's parent always has a smaller index, so one pass is enough.
/// 2. Copies every group except the largest into a fresh `Vec`, remapping
///    `parent`/`first_child`.
/// 3. Compacts the largest group in place, swapping each kept node into its
///    final slot in ascending source order (every swap moves a node to an
///    index no larger than the one it sits at, so a destination is never a
///    node still to be read). It keeps the old, larger capacity;
///    [`Forest::reserve_for_call`] sets it to the new budget.
///
/// Every sub-arena's `budget` becomes its length, so the forest's logical size
/// is exactly what it holds. Peak memory is the old sub-arena plus the groups
/// copied out in step 2.
///
/// # Panics
///
/// Debug builds assert that the result is a well-formed forest
/// ([`forest_is_consistent`]).
// The passes below index `group`/`remap` by node index in lock step with
// `nodes`: iterating one of them instead would not read better.
#[allow(clippy::needless_range_loop)]
pub(super) fn retain_forest(old: Forest, sub: usize, local: usize) -> Forest {
    let mut subs = old.subs;
    let kept = subs.swap_remove(sub);
    drop(subs);
    let mut nodes = kept.nodes;

    let mut root = nodes[local];
    let first = root.first_child as usize;
    let k = root.num_children as usize;
    debug_assert!(
        k > 0 && k < usize::from(NOT_KEPT),
        "a reused root must be expanded"
    );
    let old_len = nodes.len();

    // Pass 1: group and new local index of every kept node.
    let mut group = vec![NOT_KEPT; old_len];
    let mut remap = vec![0u32; old_len];
    let mut counts = vec![0u32; k];
    for j in 0..k {
        group[first + j] = j as u8;
    }
    for i in first..old_len {
        if group[i] == NOT_KEPT {
            group[i] = group[nodes[i].parent as usize];
        }
        let g = group[i];
        if g != NOT_KEPT {
            remap[i] = counts[g as usize];
            counts[g as usize] += 1;
        }
    }
    let largest = (0..k).fold(0, |best, j| if counts[j] > counts[best] { j } else { best });

    // The node `i` as it stands in its new sub-arena.
    let relocated = |nodes: &[Node], i: usize| -> Node {
        let mut node = nodes[i];
        node.parent = if (first..first + k).contains(&i) {
            NO_PARENT
        } else {
            remap[node.parent as usize]
        };
        node.first_child = if node.num_children > 0 {
            remap[node.first_child as usize]
        } else {
            0
        };
        node
    };

    // Pass 2: copy out every group but the largest.
    let mut copies: Vec<Vec<Node>> = (0..k)
        .map(|j| {
            if j == largest {
                Vec::new()
            } else {
                Vec::with_capacity(counts[j] as usize)
            }
        })
        .collect();
    for i in first..old_len {
        let g = group[i];
        if g != NOT_KEPT && g as usize != largest {
            copies[g as usize].push(relocated(&nodes, i));
        }
    }

    // Pass 3: compact the largest group in place.
    for i in first..old_len {
        if group[i] as usize != largest {
            continue;
        }
        let ni = remap[i] as usize;
        let node = relocated(&nodes, i);
        nodes.swap(ni, i);
        nodes[ni] = node;
    }
    nodes.truncate(counts[largest] as usize);
    copies[largest] = nodes;

    root.parent = NO_PARENT;
    root.first_child = 0;
    root.prior = 1.0;
    root.mv_from_parent = Move::NONE;
    let forest = Forest {
        root,
        subs: copies
            .into_iter()
            .map(|nodes| SubArena {
                budget: nodes.len(),
                nodes,
            })
            .collect(),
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

/// Checks that `nodes` is a well-formed tree: the root has no parent, every
/// other node's `parent` is a smaller index that actually lists it among its
/// own children, and every expanded node's children are exactly the
/// `first_child..first_child + num_children` range its own doc comment
/// promises.
#[cfg(any(test, debug_assertions))]
pub(super) fn tree_is_consistent(nodes: &[Node]) -> bool {
    if nodes.is_empty() || nodes[0].parent != NO_PARENT {
        return false;
    }
    for (i, node) in nodes.iter().enumerate().skip(1) {
        let parent = node.parent as usize;
        if parent >= i {
            return false;
        }
        let p = &nodes[parent];
        let start = p.first_child as usize;
        let end = start + p.num_children as usize;
        if !(start..end).contains(&i) {
            return false;
        }
    }
    for (i, node) in nodes.iter().enumerate() {
        if node.is_expanded() {
            let start = node.first_child as usize;
            let end = start + node.num_children as usize;
            if end > nodes.len() {
                return false;
            }
            for child in &nodes[start..end] {
                if child.parent as usize != i {
                    return false;
                }
            }
        }
    }
    true
}

/// Checks that `forest` is well-formed: one sub-arena per root child, each a
/// consistent tree ([`tree_is_consistent`]) whose root is the root child (so
/// carries the move that leads to it) and that fits its own budget.
#[cfg(any(test, debug_assertions))]
pub(super) fn forest_is_consistent(forest: &Forest) -> bool {
    forest.root.parent == NO_PARENT
        && forest.root.num_children as usize == forest.subs.len()
        && forest.subs.iter().all(|sub| {
            tree_is_consistent(&sub.nodes)
                && sub.nodes.len() <= sub.budget
                && !sub.nodes[0].mv_from_parent.is_none()
        })
}
