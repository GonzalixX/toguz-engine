//! Tree reuse between moves (roadmap 4.1): finding the subtree of a
//! previous Gumbel search that already covers the position the *next* move
//! is searched from, and compacting the arena down to just that subtree.

use tk_core::{Move, Position};

use super::node::{Node, NO_PARENT};

/// Looks for a depth-1 or depth-2 descendant of `nodes[0]` (the previous
/// search's own root) whose own position is exactly `pos`: the node the
/// next search would reuse as its new root instead of expanding `pos` from
/// scratch. Depth 0 (the root itself) is deliberately not considered here --
/// resuming onto the *same* position is [`super::MctsSearcher::continue_gumbel_session`]'s
/// job, not this one's.
///
/// Only an expanded, non-terminal candidate qualifies: an unexpanded one has
/// no statistics worth carrying over, and a terminal one is never searched
/// again regardless (the caller never reaches a terminal position). Several
/// candidates matching `pos` (in principle possible if a mirrored sequence
/// of moves reaches the same position twice) prefer the one with the most
/// visits; ties go to the lowest arena index, the same deterministic
/// convention every other tie-break in this engine follows.
pub(super) fn find_reuse_root(nodes: &[Node], pos: &Position) -> Option<usize> {
    let mut best: Option<usize> = None;
    let root = &nodes[0];
    let depth1_start = root.first_child as usize;
    let depth1_end = depth1_start + root.num_children as usize;
    for d1 in depth1_start..depth1_end {
        best = consider(nodes, d1, pos, best);
        let child = &nodes[d1];
        if child.is_expanded() {
            let depth2_start = child.first_child as usize;
            let depth2_end = depth2_start + child.num_children as usize;
            for d2 in depth2_start..depth2_end {
                best = consider(nodes, d2, pos, best);
            }
        }
    }
    best
}

/// Whether `idx` is an eligible candidate (`find_reuse_root`'s own doc
/// comment) and, if so, whether it beats `best` so far.
fn consider(nodes: &[Node], idx: usize, pos: &Position, best: Option<usize>) -> Option<usize> {
    let node = &nodes[idx];
    if node.pos != *pos || !node.is_expanded() || node.terminal.is_some() {
        return best;
    }
    match best {
        None => Some(idx),
        Some(b) => {
            if nodes[idx].visits > nodes[b].visits
                || (nodes[idx].visits == nodes[b].visits && idx < b)
            {
                Some(idx)
            } else {
                best
            }
        }
    }
}

/// Compacts `nodes` in place down to exactly the subtree rooted at `r` (an
/// index found by [`find_reuse_root`], so `r > 0`), discarding every other
/// node: the new root's parent becomes [`NO_PARENT`], its `prior` becomes
/// `1.0` and its `mv_from_parent` becomes [`Move::NONE`] (the same
/// convention the arena's very first root already follows), exactly as if a
/// fresh search had started from `r`'s own position -- except every
/// descendant keeps its `visits`/`value_sum`/`prior`/`proof`/`terminal`
/// statistics from the search that built them.
///
/// Two passes, no allocation beyond one temporary `Vec<u32>` remap the size
/// of the kept range: the first assigns every kept node's new arena index by
/// walking parent pointers (a node is kept exactly when its parent is also
/// kept, starting from `r` itself, which is always kept); the second swaps
/// each kept node into its final position and rewrites its `parent`/
/// `first_child` pointers through the same remap. Every swap moves a node to
/// an index no larger than the index it already sits at (`ni <= i`, checked
/// once per node below), the property that makes swapping in ascending
/// source order safe: a destination slot is never a node this same pass
/// still has to read as a source.
///
/// # Panics
///
/// Debug builds assert `r > 0` (reusing the arena's own root is
/// [`super::MctsSearcher::continue_gumbel_session`]'s job, not this
/// function's) and that the result is a well-formed tree
/// ([`tree_is_consistent`]).
pub(super) fn retain_subtree(nodes: &mut Vec<Node>, r: usize) {
    debug_assert!(
        r > 0,
        "retain_subtree's new root must be a real subtree, never the arena's own root"
    );
    let old_len = nodes.len();

    // Pass 1: assign every kept node's new (0-based) arena index, in
    // ascending old-index order. `r` itself is always kept (new index `0`);
    // any other old index `i` is kept exactly when its parent is kept too --
    // true by construction for every real descendant of `r` (a node's
    // children always have strictly larger indices than their own parent),
    // and false for anything outside `r`'s subtree.
    let mut remap = vec![u32::MAX; old_len - r];
    remap[0] = 0;
    let mut next: u32 = 1;
    for i in r + 1..old_len {
        let parent = nodes[i].parent as usize;
        if parent >= r && remap[parent - r] != u32::MAX {
            remap[i - r] = next;
            next += 1;
        }
    }

    // Pass 2: swap every kept node into its final position and rewrite its
    // `parent`/`first_child` pointers through the same remap.
    for i in r..old_len {
        let ni = remap[i - r];
        if ni == u32::MAX {
            continue;
        }
        let ni = ni as usize;
        nodes.swap(ni, i);
        nodes[ni].parent = if ni == 0 {
            NO_PARENT
        } else {
            remap[nodes[ni].parent as usize - r]
        };
        nodes[ni].first_child = if nodes[ni].num_children > 0 {
            remap[nodes[ni].first_child as usize - r]
        } else {
            0
        };
    }

    nodes.truncate(next as usize);
    nodes[0].prior = 1.0;
    nodes[0].mv_from_parent = Move::NONE;
    // `tree_is_consistent` only exists at all behind `#[cfg(debug_assertions)]`
    // (it is dead weight in a release build otherwise), so the call itself
    // has to be behind the same `cfg` -- unlike a plain runtime condition,
    // `debug_assert!`'s own internal `if cfg!(debug_assertions)` still
    // requires whatever it wraps to *exist* to typecheck, even in a build
    // where it is never executed.
    #[cfg(debug_assertions)]
    debug_assert!(
        tree_is_consistent(nodes),
        "retain_subtree must leave a well-formed tree behind"
    );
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
