//! Tree arena: [`Node`], the compact [`Edge`] that stands for a child nobody
//! has visited yet, the [`Arena`] holding both, the [`Children`]
//! detached-snapshot helper and the sizing/cap helpers that keep the arena
//! from growing unbounded.

use std::ops::{Index, IndexMut};
use std::time::Duration;

use tk_core::{Color, Move, Outcome, Position, Ruleset, Winner, MAX_PITS_PER_SIDE};

use super::chunked::Chunked;
use crate::repetition::kazan_sum;

/// Values a real terminal position `pos` whose stone `margin` is White's
/// kazan minus Black's ([`tk_core::Outcome::margin`]'s convention) by the game
/// result for `pos.side()`: `+1` win, `-1` loss, `0` draw. The winner is
/// always the larger kazan and a draw exactly a zero margin, so the sign of the
/// margin is the result; repetition and max-plies draws are stored as margin 0
/// or reach here with their own margin. This is the scale the network's value
/// head and the tablebase leaves use, so a won game is never worth less than
/// continuing it.
pub(super) fn terminal_value(pos: &Position, margin: i16) -> f32 {
    let for_mover = if pos.side() == Color::White {
        margin
    } else {
        -margin
    };
    f32::from(for_mover.signum())
}

/// A node's game-theoretic result, proven by the search itself reaching real
/// terminal positions (MCTS-Solver, Winands, Björnsson & Saito 2008), never
/// inferred from a [`super::LeafEvaluator`] estimate. From the node's own
/// `pos.side()`'s point of view; `distance` counts plies to the proven
/// terminal (0 at the terminal itself). The stone margin plays no part:
/// among proven wins only the distance ranks them, the way a chess engine
/// ranks mates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Proof {
    /// The side to move forces a win.
    Win {
        /// Plies to the terminal along the fastest forced win.
        distance: u16,
    },
    /// Neither side can do better than a draw.
    Draw {
        /// Plies to the terminal along the fastest forced draw.
        distance: u16,
    },
    /// The side to move loses whatever it plays.
    Loss {
        /// Plies to the terminal along the longest defence.
        distance: u16,
    },
}

impl Proof {
    fn terminal(pos: &Position, outcome: &Outcome) -> Self {
        let mover_won = match outcome.winner {
            Winner::White => pos.side() == Color::White,
            Winner::Black => pos.side() == Color::Black,
            Winner::Draw => return Proof::Draw { distance: 0 },
        };
        if mover_won {
            Proof::Win { distance: 0 }
        } else {
            Proof::Loss { distance: 0 }
        }
    }
}

/// The [`Proof`] implied by the proofs of a node's children, or `None` while
/// that is still undecided: one child the opponent loses in makes the node a
/// win (the fastest such child sets the distance); otherwise it stays open
/// until every child is proven, and then it is a draw if any child draws,
/// else a loss at its longest defence. A node with no children at all is
/// undecided.
///
/// Shared by [`combine_children_proof`] (children inside one arena) and the
/// forest, whose root combines the proofs of its sub-arenas' roots.
pub(super) fn combine_proofs(children: impl Iterator<Item = Option<Proof>>) -> Option<Proof> {
    let mut fastest_win: Option<u16> = None;
    let mut fastest_draw: Option<u16> = None;
    let mut longest_loss: Option<u16> = None;
    let mut any_open = false;
    let mut any_child = false;
    for proof in children {
        any_child = true;
        match proof {
            Some(Proof::Loss { distance }) => {
                fastest_win = Some(fastest_win.map_or(distance, |d| d.min(distance)));
            }
            Some(Proof::Draw { distance }) => {
                fastest_draw = Some(fastest_draw.map_or(distance, |d| d.min(distance)));
            }
            Some(Proof::Win { distance }) => {
                longest_loss = Some(longest_loss.map_or(distance, |d| d.max(distance)));
            }
            None => any_open = true,
        }
    }
    if let Some(d) = fastest_win {
        return Some(Proof::Win {
            distance: d.saturating_add(1),
        });
    }
    if any_open || !any_child {
        return None;
    }
    if let Some(d) = fastest_draw {
        return Some(Proof::Draw {
            distance: d.saturating_add(1),
        });
    }
    longest_loss.map(|d| Proof::Loss {
        distance: d.saturating_add(1),
    })
}

/// `idx`'s [`Proof`] as implied by its children's ([`combine_proofs`]); a
/// child nobody has visited yet counts with the proof its edge was created
/// with ([`Arena::edge_proof`]).
pub(super) fn combine_children_proof(arena: &Arena, idx: usize) -> Option<Proof> {
    combine_proofs(arena.edge_range(idx).map(|e| arena.edge_proof(e)))
}

/// Position, in `children`'s order, of the child that gives the side to move
/// its fastest proven win (a child proven lost for *its* mover), ties going to
/// the earliest entry; `None` if no child is a proven win. Shared by
/// [`fastest_proven_win`] (children inside one arena) and the forest, whose
/// root children are the roots of its sub-arenas.
pub(super) fn fastest_win_index(children: impl Iterator<Item = Option<Proof>>) -> Option<usize> {
    let mut best: Option<(usize, u16)> = None;
    for (i, proof) in children.enumerate() {
        if let Some(Proof::Loss { distance }) = proof {
            if best.is_none_or(|(_, d)| distance < d) {
                best = Some((i, distance));
            }
        }
    }
    best.map(|(i, _)| i)
}

/// [`fastest_win_index`] over `children`, `(move, edge index)` pairs of
/// `arena`.
pub(super) fn fastest_proven_win(arena: &Arena, children: &[(Move, usize)]) -> Option<usize> {
    fastest_win_index(children.iter().map(|&(_, edge)| arena.edge_proof(edge)))
}

/// Fixed-capacity list of `(move, edge index)` pairs, capacity
/// [`tk_core::MAX_PITS_PER_SIDE`] (one child per legal move; the same bound
/// [`tk_core::MoveList`] already assumes for the same reason), stack-allocated
/// instead of a heap-allocated `Vec`.
///
/// This is **not** how [`Node`] itself stores its children any more (see
/// [`Node`]'s own doc comment for why): it is a detached, `Copy` snapshot,
/// built on demand by [`node_children`] from a live node's edges,
/// for the few callers (the plain search's report, tests) that want a list --
/// one instance per call, not one per node, so its 152-byte size here does
/// not repeat the mistake [`Node`]'s doc comment describes.
#[derive(Clone, Copy)]
pub(super) struct Children {
    entries: [(Move, usize); MAX_PITS_PER_SIDE],
    len: u8,
}

impl Children {
    /// An empty child list.
    pub(super) fn new() -> Self {
        Children {
            entries: [(Move::NONE, 0); MAX_PITS_PER_SIDE],
            len: 0,
        }
    }

    /// Appends `entry`.
    ///
    /// # Panics
    ///
    /// Debug builds assert the list has not already reached
    /// [`tk_core::MAX_PITS_PER_SIDE`] entries: a node cannot have more
    /// legal moves than that in any ruleset this project supports.
    pub(super) fn push(&mut self, entry: (Move, usize)) {
        debug_assert!(
            (self.len as usize) < MAX_PITS_PER_SIDE,
            "Children::push overflowed MAX_PITS_PER_SIDE"
        );
        self.entries[self.len as usize] = entry;
        self.len += 1;
    }
}

impl std::ops::Deref for Children {
    type Target = [(Move, usize)];

    fn deref(&self) -> &[(Move, usize)] {
        &self.entries[..self.len as usize]
    }
}

impl<'a> IntoIterator for &'a Children {
    type Item = &'a (Move, usize);
    type IntoIter = std::slice::Iter<'a, (Move, usize)>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// Sentinel [`Node::parent`] value for a node with no parent (the root).
/// A plain `u32` instead of `Option<u32>` (which niche-optimises to the same
/// four bytes on this target anyway, but spells the "no parent" case out as
/// an explicit, documented constant rather than relying on that not being
/// guaranteed): the arena never holds anywhere near `u32::MAX` nodes (see
/// [`ARENA_BYTE_CAP`]), so this value can never collide with a real index.
pub(super) const NO_PARENT: u32 = u32::MAX;

/// Sentinel [`Edge::child`] value for a child that has no [`Node`] yet.
pub(super) const NO_CHILD: u32 = u32::MAX;

/// [`Edge::flags`] bit: the child is terminal.
const EDGE_TERMINAL: u8 = 1;
/// Shift of the creation-time proof kind inside [`Edge::flags`].
const EDGE_PROOF_SHIFT: u8 = 1;
/// Mask of the creation-time proof kind (after the shift).
const EDGE_PROOF_MASK: u8 = 0b11;

/// A parent's compact record of one child (roadmap 4.8): everything
/// expansion has to decide about it, in 12 bytes, so that the child's full
/// [`Node`] (a [`Position`] and the visit statistics, 72 bytes) is only built
/// the first time a simulation descends into it. Most children of an
/// expanded node never are.
///
/// Until then the child's statistics are the edge's: `visits == 0`,
/// `value_sum == 0`, the `prior` and the creation-time `terminal`/`proof`
/// that [`Node::new`] used to compute eagerly (applying the move is cheap;
/// keeping the resulting position is what costs).
#[derive(Clone, Copy, Debug)]
pub(super) struct Edge {
    /// Prior probability assigned by the parent's evaluation; `1.0` for a
    /// root.
    pub(super) prior: f32,
    /// Arena index of the child's [`Node`], [`NO_CHILD`] while nobody has
    /// descended into it. Meaningless for a forest sub-arena's own root edge
    /// ([`super::forest::SubArena::edge`]).
    pub(super) child: u32,
    /// The terminal margin ([`Edge::terminal`]), meaningful only when the
    /// terminal flag is set.
    margin: i16,
    /// The move that leads to the child.
    pub(super) mv: Move,
    /// Bit 0: the child is terminal; bits 1-2: its creation-time proof kind
    /// (0 none, 1 win, 2 draw, 3 loss, always at distance 0).
    flags: u8,
}

impl Edge {
    /// An edge for the child reached by `mv` with the given `prior`,
    /// `terminal` margin and creation-time `proof` (which, being created
    /// with the child, can only be a distance-0 proof of a real terminal).
    pub(super) fn new(mv: Move, prior: f32, terminal: Option<i16>, proof: Option<Proof>) -> Self {
        let kind = match proof {
            None => 0,
            Some(Proof::Win { distance }) => {
                debug_assert_eq!(distance, 0);
                1
            }
            Some(Proof::Draw { distance }) => {
                debug_assert_eq!(distance, 0);
                2
            }
            Some(Proof::Loss { distance }) => {
                debug_assert_eq!(distance, 0);
                3
            }
        };
        Edge {
            prior,
            child: NO_CHILD,
            margin: terminal.unwrap_or(0),
            mv,
            flags: (u8::from(terminal.is_some()) * EDGE_TERMINAL) | (kind << EDGE_PROOF_SHIFT),
        }
    }

    /// The edge of the child `child_pos` that `mv` produces: its terminal
    /// margin and proof are computed here exactly as [`Node::new`] computes
    /// them.
    pub(super) fn for_child(child_pos: &Position, mv: Move, prior: f32, rs: &Ruleset) -> Self {
        let (terminal, proof) = terminal_info(child_pos, rs);
        Edge::new(mv, prior, terminal, proof)
    }

    /// The child's stone margin if it is terminal ([`Node::terminal`]).
    pub(super) fn terminal(&self) -> Option<i16> {
        (self.flags & EDGE_TERMINAL != 0).then_some(self.margin)
    }

    /// Marks the child terminal with a zero margin (a repetition draw, ADR
    /// 0023 D4). Its proof is left alone.
    pub(super) fn set_repetition_draw(&mut self) {
        self.flags |= EDGE_TERMINAL;
        self.margin = 0;
    }

    /// The child's creation-time proof (a terminal's, at distance 0).
    pub(super) fn proof(&self) -> Option<Proof> {
        match (self.flags >> EDGE_PROOF_SHIFT) & EDGE_PROOF_MASK {
            0 => None,
            1 => Some(Proof::Win { distance: 0 }),
            2 => Some(Proof::Draw { distance: 0 }),
            _ => Some(Proof::Loss { distance: 0 }),
        }
    }
}

/// The terminal margin and creation-time proof of `pos`, as [`Node::new`]
/// and [`Edge::for_child`] both set them.
fn terminal_info(pos: &Position, rs: &Ruleset) -> (Option<i16>, Option<Proof>) {
    let outcome = pos.is_terminal(rs);
    let proof = outcome.as_ref().map(|o| Proof::terminal(pos, o));
    let terminal = outcome.as_ref().map(Outcome::margin);
    (terminal, proof)
}

/// One materialised node of the search tree.
///
/// A child is **not** a node until a simulation first descends into it
/// (roadmap 4.8): expansion records it as an [`Edge`] (12 bytes) in the
/// arena's edge array, and [`Arena::materialise`] builds the full node on
/// first visit. Before that, expansion built one 72-byte node per legal
/// move, nine per expansion, though most children are never visited.
///
/// Children are not a list owned by their parent either (a 152-byte
/// [`Children`] once dominated a 232-byte node -- roadmap 4.2; ADR 0016
/// addendum 2026-09-26): `finish_expand` always pushes a node's edges to the
/// edge array contiguously, never interleaved with another node's, so a node
/// only needs to remember where its run starts (`first_edge`) and how long
/// it is (`num_children`). The move and prior that used to travel with the
/// child live in its parent's edge. [`node_children`] rebuilds a
/// `(move, edge index)` list on demand (a [`Children`], detached and `Copy`)
/// for the few callers that want one; every hot reader
/// (`best_edge`/`combine_children_proof`/`descend_with`/`finish_expand`)
/// walks `first_edge..first_edge + num_children` directly.
///
/// A node is "expanded" exactly when `num_children > 0`: a real terminal
/// node (`terminal.is_some()`) never gets children (`descend_with` stops at
/// a terminal leaf before expansion is even considered), and a non-terminal
/// node always has at least one legal move once expanded (an
/// [`tk_core::Ruleset`] with no legal move but stones still on the board is
/// the `Atsyrau` terminal condition, already caught by `terminal`), so
/// `num_children == 0` unambiguously means "not expanded" -- whether because
/// no simulation has reached this node yet, or because the byte cap
/// ([`ARENA_BYTE_CAP`]) stopped the search from expanding it.
///
/// Dropping `prior` and `mv_from_parent` (now in the edge) leaves 65 bytes
/// of fields, which the `Position`'s 8-byte alignment rounds back up to 72;
/// one more byte saved would make it 64.
#[derive(Clone, Copy)]
pub(super) struct Node {
    /// Position this node stands for.
    pub(super) pos: Position,
    /// Parent node index, [`NO_PARENT`] for the root. Read back to walk the
    /// ancestor chain of a repetition check ([`RepetitionAncestors`]) and to
    /// check tree consistency in debug builds.
    pub(super) parent: u32,
    /// Absolute index in the arena's edge array of this node's first edge,
    /// meaningful only when `num_children > 0`.
    pub(super) first_edge: u32,
    /// Number of children (edges), `0` until the node is expanded (see this
    /// struct's own doc comment for why that doubles as the "expanded"
    /// flag).
    pub(super) num_children: u8,
    /// Number of times this node has been part of a simulation's path.
    pub(super) visits: u32,
    /// Sum of backpropagated values, from this node's own point of view
    /// (`pos.side()`).
    pub(super) value_sum: f32,
    /// The stone margin (White's kazan minus Black's, [`Outcome::margin`]'s
    /// own convention) if this position is terminal, computed once at
    /// creation; `None` otherwise. A bare margin, not the full [`Outcome`]:
    /// every reader past creation only ever turns this back into a value via
    /// [`terminal_value`] (`descend_with`), never reads `winner`/`termination`
    /// again -- [`Proof::terminal`], the one thing that does need the full
    /// `Outcome`, runs once, at creation, before it is thrown away.
    pub(super) terminal: Option<i16>,
    /// Proven result, set at creation for a terminal node and recomputed by
    /// [`combine_children_proof`] on expansion and on every backpropagation.
    pub(super) proof: Option<Proof>,
}

impl Node {
    /// A fresh, unvisited node for `pos`, its terminal state and proof
    /// computed from the rules.
    pub(super) fn new(pos: Position, parent: u32, rs: &Ruleset) -> Self {
        let (terminal, proof) = terminal_info(&pos, rs);
        Node {
            pos,
            parent,
            first_edge: 0,
            num_children: 0,
            visits: 0,
            value_sum: 0.0,
            terminal,
            proof,
        }
    }

    /// The node of the child `edge` of a node standing for `parent_pos`: the
    /// position is rebuilt by applying the move, the terminal state and proof
    /// are the edge's own (so a repetition draw stays one).
    pub(super) fn from_edge(parent_pos: &Position, edge: &Edge, parent: u32, rs: &Ruleset) -> Self {
        let mut pos = *parent_pos;
        let _ = pos.make_move(rs, edge.mv);
        Node {
            pos,
            parent,
            first_edge: 0,
            num_children: 0,
            visits: 0,
            value_sum: 0.0,
            terminal: edge.terminal(),
            proof: edge.proof(),
        }
    }

    /// Whether this node has been expanded (see this struct's own doc
    /// comment for why `num_children > 0` is exactly that).
    pub(super) fn is_expanded(&self) -> bool {
        self.num_children > 0
    }
}

/// Bytes one [`Node`] costs against the arena's byte cap.
pub(super) const NODE_BYTES: usize = std::mem::size_of::<Node>();
/// Bytes one [`Edge`] costs against the arena's byte cap.
pub(super) const EDGE_BYTES: usize = std::mem::size_of::<Edge>();

/// One tree's storage: the materialised [`Node`]s and the [`Edge`]s of every
/// expanded node's children (roadmap 4.8). `arena[i]` is node `i` and index
/// `0` is the arena's local root.
///
/// Both sequences only grow, by appending: a child's node is always created
/// after its parent's (so a child's index is larger than its parent's), and
/// one node's edges are always appended in one contiguous run (in index
/// space: the run may straddle two segments). They are [`Chunked`], so
/// growing never copies what is already there and an element never moves.
#[derive(Default)]
pub(super) struct Arena {
    /// The materialised nodes; index `0` is the local root.
    pub(super) nodes: Chunked<Node, NODE_SEGMENT_SHIFT>,
    /// The edges, in runs of one expanded node's children each.
    pub(super) edges: Chunked<Edge, EDGE_SEGMENT_SHIFT>,
}

/// Nodes per segment of [`Arena::nodes`], as a power of two: 16,384 nodes,
/// 1.125 MiB. A segment must be larger than the Windows heap's threshold for
/// allocating a block straight from the OS (about 1 MiB on x64): smaller
/// ones live inside the process heap, whose single lock stalled every game
/// of a multi-game arena process together, for up to seconds, when trees of
/// tens of thousands of segments were freed and grown at once (ADR 0016
/// addendum 2026-10-15).
pub(super) const NODE_SEGMENT_SHIFT: u32 = 14;
/// Edges per segment of [`Arena::edges`], as a power of two: 131,072 edges,
/// 1.5 MiB (above the same threshold, see [`NODE_SEGMENT_SHIFT`]).
pub(super) const EDGE_SEGMENT_SHIFT: u32 = 17;

impl Index<usize> for Arena {
    type Output = Node;

    fn index(&self, i: usize) -> &Node {
        &self.nodes[i]
    }
}

impl IndexMut<usize> for Arena {
    fn index_mut(&mut self, i: usize) -> &mut Node {
        &mut self.nodes[i]
    }
}

impl Arena {
    /// An arena holding just `root`.
    pub(super) fn new(root: Node) -> Self {
        let mut arena = Arena::default();
        arena.nodes.push(root);
        arena
    }

    /// Number of materialised nodes (used by the debug/test consistency check).
    #[cfg(any(test, debug_assertions))]
    pub(super) fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether there are no nodes.
    #[cfg(any(test, debug_assertions))]
    pub(super) fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The materialised nodes, in index order (used by the debug/test consistency check).
    #[cfg(any(test, debug_assertions))]
    pub(super) fn iter(&self) -> impl Iterator<Item = &Node> {
        self.nodes.iter()
    }

    /// Bytes the arena's contents count for against the cap: its nodes and
    /// its edges (never what the segments have allocated).
    pub(super) fn bytes(&self) -> usize {
        self.nodes.len() * NODE_BYTES + self.edges.len() * EDGE_BYTES
    }

    /// Bytes the allocated segments hold: at most one segment per sequence
    /// more than [`Arena::bytes`].
    #[cfg(test)]
    pub(super) fn capacity_bytes(&self) -> usize {
        self.nodes.capacity() * NODE_BYTES + self.edges.capacity() * EDGE_BYTES
    }

    /// The absolute edge indices of `idx`'s children: empty when unexpanded.
    pub(super) fn edge_range(&self, idx: usize) -> std::ops::Range<usize> {
        let node = &self.nodes[idx];
        let start = node.first_edge as usize;
        start..start + node.num_children as usize
    }

    /// Appends `edge` as one more child of `parent`, keeping
    /// [`Node::first_edge`]/[`Node::num_children`] correct. Returns the
    /// edge's index.
    ///
    /// # Panics
    ///
    /// Debug builds assert `parent`'s edges (if it already has any) sit
    /// immediately before the new one: `finish_expand` pushes one node's
    /// edges in one contiguous run.
    pub(super) fn push_edge(&mut self, parent: usize, edge: Edge) -> usize {
        let edge_idx = self.edges.len();
        let p = &mut self.nodes[parent];
        if p.num_children == 0 {
            p.first_edge = edge_idx as u32;
        } else {
            debug_assert_eq!(
                p.first_edge as usize + p.num_children as usize,
                edge_idx,
                "push_edge requires edges to be pushed contiguously, right after \
                 their parent's already-attached edges"
            );
        }
        p.num_children += 1;
        self.edges.push(edge);
        edge_idx
    }

    /// The node of edge `edge` (a child of `parent`), building it on first
    /// use. Returns its index.
    pub(super) fn materialise(&mut self, parent: usize, edge: usize, rs: &Ruleset) -> usize {
        let existing = self.edges[edge].child;
        if existing != NO_CHILD {
            return existing as usize;
        }
        let node = Node::from_edge(
            &self.nodes[parent].pos,
            &self.edges[edge],
            parent as u32,
            rs,
        );
        let idx = self.nodes.len();
        self.nodes.push(node);
        self.edges[edge].child = idx as u32;
        idx
    }

    /// The proof of the child behind `edge`: its node's if it has one, the
    /// edge's creation-time proof otherwise.
    pub(super) fn edge_proof(&self, edge: usize) -> Option<Proof> {
        match self.edges[edge].child {
            NO_CHILD => self.edges[edge].proof(),
            child => self.nodes[child as usize].proof,
        }
    }

    /// The visit count of the child behind `edge`: `0` for one nobody has
    /// descended into.
    pub(super) fn edge_visits(&self, edge: usize) -> u32 {
        match self.edges[edge].child {
            NO_CHILD => 0,
            child => self.nodes[child as usize].visits,
        }
    }

    /// Nodes a single eager arena holding the same tree would have: every
    /// materialised node plus every child still only an edge. (For a forest
    /// sub-arena, whose root has no edge in it, that is `1 + edges.len()`.)
    #[cfg(test)]
    pub(super) fn virtual_len(&self) -> usize {
        1 + self.edges.len()
    }
}

/// Bytes one simulation adds to the tree in the common case: the node of the
/// leaf it reaches, and an edge per legal move once that leaf is expanded.
pub(super) fn bytes_per_simulation(pits_per_side: u8) -> usize {
    NODE_BYTES + usize::from(pits_per_side) * EDGE_BYTES
}

/// The same-side (ADR 0023 D4) ancestor chain of the prospective children of
/// some node, precomputed once so [`finish_expand`](super::searcher) can check
/// every one of that node's about-to-be-created children against it without
/// re-walking the tree once per legal move.
///
/// Every real move flips side to move and `Position::zobrist` hashes it in
/// (ADR 0004), so only a position an *even* number of plies before the
/// queried child can share its key. The chain is built from the node `idx`
/// being expanded, and the queried keys belong to `idx`'s children, one ply
/// after `idx`: an ancestor at distance `d` from `idx` is `d + 1` plies
/// before the child, which is even exactly when `d` is **odd**. `idx` itself
/// (distance 0, one ply before the child, the other side) and every
/// even-distance ancestor can never match and are not recorded.
pub(super) struct RepetitionAncestors {
    /// Ancestors at odd distance from the node the chain was built from (the
    /// same side to move as its children), nearest (one ply above it) first.
    chain: Vec<(u64, u16)>,
    /// The tree root's own kazan sum, needed to validate the hand-off into
    /// `history` even when the chain is empty or the root itself sits at even
    /// distance from the node (and so never enters `chain`).
    root_sum: u16,
}

impl RepetitionAncestors {
    /// Walks from `idx` (a node about to be expanded) up to the tree root,
    /// once -- the tree equivalent of `tk_search::repetition::KeyStack`'s
    /// call-stack walk for alpha-beta, since an MCTS node's chain up to the
    /// root is exactly one well-defined sequence of positions, tree-reuse-
    /// compacted or not (a re-rooted arena's index `0` is still a real
    /// position from the ongoing game, [`super::reuse`]'s own doc comment).
    ///
    /// Records the ancestors at odd distance from `idx` (the ones with the
    /// same side to move as `idx`'s children, which are what
    /// [`RepetitionAncestors::is_repetition`] is queried with).
    ///
    /// `nodes` is an arena whose index `0` is its own local root. When that
    /// local root is the whole tree's root (`outer == None`: the plain UCT
    /// search's arena), the walk ends there. When it is a sub-arena of a
    /// [`super::forest::Forest`] (the root child of a Gumbel search), `outer`
    /// is the forest root's `(zobrist key, kazan sum)`: the walk takes one
    /// more step back to it, so the chain is exactly the one the same node
    /// would have had in a single arena holding the forest root too.
    pub(super) fn new(nodes: &Arena, idx: usize, outer: Option<(u64, u16)>) -> Self {
        /// One step of the walk: a node of `nodes`, or the forest root.
        #[derive(Clone, Copy)]
        enum At {
            Local(usize),
            Outer,
        }
        let entry = |at: At| match at {
            At::Local(i) => (nodes[i].pos.zobrist(), kazan_sum(&nodes[i].pos)),
            At::Outer => outer.expect("an Outer step only follows `outer.is_some()`"),
        };
        let mut chain = Vec::new();
        let mut at = At::Local(idx);
        let mut distance = 0usize;
        loop {
            let next = match at {
                At::Local(i) => match nodes[i].parent {
                    NO_PARENT => outer.map(|_| At::Outer),
                    p => Some(At::Local(p as usize)),
                },
                At::Outer => None,
            };
            let Some(next) = next else { break };
            distance += 1;
            // Same side as `idx`'s children: one ply above `idx`, three, ...
            if distance % 2 == 1 {
                chain.push(entry(next));
            }
            at = next;
        }
        // `at` is the tree root.
        RepetitionAncestors {
            chain,
            root_sum: entry(at).1,
        }
    }

    /// Whether `(child_key, child_kazan_sum)` -- a prospective child of the
    /// node [`RepetitionAncestors::new`] was built from -- already occurred
    /// on the path it precomputed, or in `history` beyond it (ADR 0023 D4).
    ///
    /// Walks the chain nearest first and stops (returns `false`) at the
    /// first ancestor whose kazan sum differs from `child_kazan_sum`: a
    /// capture happened between that ancestor and the candidate child, so
    /// nothing further back can still recur. Once the chain is exhausted
    /// without a match or a differing sum, checks `root_sum` (the same rule,
    /// for the tree root, which may not be in `chain`) before trusting
    /// `history` (oldest first, so scanned newest-first): every entry there
    /// shares the tree root's own kazan sum by construction of
    /// [`tk_core::Game::history`]. History entries of the opposite side to
    /// the child cannot match (the side is hashed in), so scanning all of
    /// them is only redundant work, never a false positive.
    pub(super) fn is_repetition(
        &self,
        history: &[u64],
        child_key: u64,
        child_kazan_sum: u16,
    ) -> bool {
        for &(k, s) in &self.chain {
            if s != child_kazan_sum {
                return false;
            }
            if k == child_key {
                return true;
            }
        }
        if self.root_sum != child_kazan_sum {
            return false;
        }
        history.iter().rev().any(|&k| k == child_key)
    }
}

#[cfg(test)]
pub(super) fn is_repetition(
    nodes: &Arena,
    parent: usize,
    history: &[u64],
    child_key: u64,
    child_kazan_sum: u16,
) -> bool {
    RepetitionAncestors::new(nodes, parent, None).is_repetition(history, child_key, child_kazan_sum)
}

/// Rebuilds `idx`'s children as a detached [`Children`] snapshot, pairing each
/// edge's move with its absolute edge index, for the few callers that want a
/// list rather than walking the range themselves (`MctsSearcher::search`'s
/// report; [`super::gumbel`]'s root candidates are the forest's sub-arenas).
pub(super) fn node_children(arena: &Arena, idx: usize) -> Children {
    let mut out = Children::new();
    for edge in arena.edge_range(idx) {
        out.push((arena.edges[edge].mv, edge));
    }
    out
}

/// Number of simulations between two wall-clock checks against
/// [`tk_core::Budget::time`].
///
/// `1` (check on every simulation), not a batch: measured (`benches/mcts.rs`,
/// Fase 6 Paso 2) at `movetime=1000 ms` on `UniformRollout` (the cheapest,
/// worst-relative-case evaluator), a single `Instant::now()` call costs
/// ~40 ns against a per-simulation cost in the tens of microseconds by the
/// time the tree is large — three orders of magnitude apart, so checking
/// every simulation instead of every 32 does not cost a measurable dent in
/// nodes/sec (before: ~80k-116k nodes/movetime; after: same range, well
/// within noise).
///
/// Checking more often alone turned out **not** to be the dominant fix for
/// the `uct` agent's 19 timeouts out of 24 games at `movetime=1000`
/// (`experiments/log/2026-09-17-champion-network-duel-whole-panel.md`
/// §"Anomaly: `uct` runs out of clock at `movetime=1000`"): measured with
/// the old `CHECK_EVERY = 32`, overshoot
/// past the requested budget was ~11-28 ms (mean ~16.6 ms); with
/// `CHECK_EVERY = 1` alone, still ~11-18 ms (mean ~13.8 ms, not a
/// statistically significant drop per `benches/mcts.rs`'s own criterion
/// comparison). A dedicated diagnostic
/// (`mcts::tests::diag_single_simulation_latency`, `#[ignore]`d, not a
/// regression test — a one-off measurement kept for anyone who needs to
/// re-derive this) found the real cause: individual calls to
/// [`MctsSearcher::simulate`] occasionally take multiple milliseconds (up
/// to ~13-19 ms observed) regardless of `CHECK_EVERY`, because the node
/// arena (`Vec<Node>`) occasionally has to grow past its
/// current capacity mid-search, and a single `Vec` reallocation's cost is
/// proportional to the arena's *entire* current size (every existing
/// element has to move) — several hundred thousand nodes into a
/// `movetime`-bounded search, that is tens of megabytes copied in one call.
/// A *smaller* fixed growth increment (tried first, `reserve_exact` in
/// fixed 50,000-node chunks) does not fix this: each reallocation still
/// moves the *entire* current length regardless of how much new capacity is
/// requested, so smaller chunks only mean paying that same O(length) cost
/// more often (measured: worse, both a higher max latency and more
/// occurrences over 1 ms). What actually removes the spike, measured in the
/// same diagnostic, was avoiding the reallocation altogether by sizing the
/// arena's initial capacity from the requested [`tk_core::Budget::time`]
/// itself: max single-call latency dropped from ~13-19 ms to ~0.6 µs once the
/// arena never needed to grow during the search at all. Since roadmap 4.8 the
/// arena is [`Chunked`], which grows without ever copying what it holds, so
/// there is no capacity to size; the estimate ([`ASSUMED_SIMS_PER_SEC`]) now
/// only sizes the budgets a call hands its candidates. `CHECK_EVERY = 1` is kept
/// anyway: it is free (see the throughput numbers above) and removes one
/// real, if now minor, remaining contributor for searches whose actual
/// duration exceeds the capacity estimate's assumption.
pub(super) const CHECK_EVERY: u32 = 1;

/// One search's tree is never allowed to exceed this many bytes of nodes and
/// edges (roadmap 4.2, in bytes since roadmap 4.8): 1 GiB per concurrent
/// search (so `--threads T` reserves up to `T` times this in the worst case),
/// a round number comfortably above what any control this project plays has
/// been measured to need, while still bounding a pathologically long or
/// unbounded search (e.g. an analysis session with no time or node limit) to
/// a fixed, known amount of memory instead of growing forever.
///
/// Past this point, the cap-checked expansion (used everywhere except the
/// mandatory, unconditional root expansion) leaves a newly reached leaf
/// unexpanded and simply returns its evaluator's own value to backpropagate,
/// and selection stops descending into children that still have no node (the
/// last would not fit): the search keeps running and keeps improving the
/// root's visit statistics, it just stops growing the tree. This is a
/// **hard** cap: the check happens *before* anything is pushed,
/// all-or-nothing.
///
/// What counts is `nodes * size_of::<Node>() + edges * size_of::<Edge>()`
/// ([`NODE_BYTES`], [`EDGE_BYTES`]): a simulation that reaches an unvisited
/// child builds its 72-byte node and, expanding it, `legal.len()` 12-byte
/// edges -- about 180 bytes in `kazakh` where eager children cost 648 (nine
/// 72-byte nodes), so the same gibibyte holds roughly 3.6 times as many
/// simulations (~6 M instead of ~1.7 M). Memory is the one thing that can
/// differ from a node-counting cap when *every* child of a node is visited:
/// then it costs 84 bytes per child instead of 72.
pub(super) const ARENA_BYTE_CAP: usize = 1 << 30;

/// Why a requested tree size ([`TreeBytes::new`]) was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeBytesError {
    /// Zero bytes cannot hold even the root.
    Zero,
    /// More bytes than node and edge indices (`u32`) can address.
    TooLarge {
        /// The size asked for.
        requested: usize,
        /// The largest size that is accepted.
        max: usize,
    },
}

impl std::fmt::Display for TreeBytesError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TreeBytesError::Zero => write!(f, "the search tree needs at least one byte"),
            TreeBytesError::TooLarge { requested, max } => write!(
                f,
                "a search tree of {requested} bytes would overflow its 32-bit node and edge \
                 indices; the most that can be addressed is {max} bytes ({} MiB)",
                max >> 20
            ),
        }
    }
}

impl std::error::Error for TreeBytesError {}

/// The largest tree size, in bytes, whose node and edge indices fit the
/// `u32`s that store them without touching the [`NO_PARENT`] and [`NO_CHILD`]
/// sentinels.
pub(super) const MAX_TREE_BYTES: usize = {
    let by_nodes = (NO_PARENT as usize - 1) * NODE_BYTES;
    let by_edges = (NO_CHILD as usize - 1) * EDGE_BYTES;
    if by_nodes < by_edges {
        by_nodes
    } else {
        by_edges
    }
};

/// How many bytes of nodes and edges one search tree may hold, checked to be
/// addressable by the `u32` node and edge indices (the root's mandatory
/// expansion may exceed the cap by a handful of nodes, which the margin
/// `MAX_TREE_BYTES` leaves below the sentinels covers). The default is
/// `ARENA_BYTE_CAP`, 1 GiB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TreeBytes(usize);

impl TreeBytes {
    /// The largest accepted size.
    fn max() -> usize {
        MAX_TREE_BYTES - tk_core::MAX_PITS_PER_SIDE * (NODE_BYTES + EDGE_BYTES)
    }

    /// A tree size of `bytes`.
    ///
    /// # Errors
    ///
    /// [`TreeBytesError`] if `bytes` is zero or larger than the `u32` node
    /// and edge indices can address.
    pub fn new(bytes: usize) -> Result<Self, TreeBytesError> {
        if bytes == 0 {
            Err(TreeBytesError::Zero)
        } else if bytes > Self::max() {
            Err(TreeBytesError::TooLarge {
                requested: bytes,
                max: Self::max(),
            })
        } else {
            Ok(TreeBytes(bytes))
        }
    }

    /// A tree size of `mib` mebibytes.
    ///
    /// # Errors
    ///
    /// As [`TreeBytes::new`]; a size too large to even be expressed in bytes
    /// is reported as too large.
    pub fn from_mib(mib: usize) -> Result<Self, TreeBytesError> {
        match mib.checked_mul(1 << 20) {
            Some(bytes) => Self::new(bytes),
            None => Err(TreeBytesError::TooLarge {
                requested: usize::MAX,
                max: Self::max(),
            }),
        }
    }

    /// The size in bytes.
    #[must_use]
    pub fn get(self) -> usize {
        self.0
    }
}

impl Default for TreeBytes {
    fn default() -> Self {
        TreeBytes(ARENA_BYTE_CAP)
    }
}

/// Conservative estimate of [`MctsSearcher::simulate`] calls per second *per
/// thread*, used only to size the budget a [`tk_core::Budget::time`]-only
/// search reserves for its candidates up front ([`time_budget_capacity_hint`]): deliberately above the ~85k-116k/s measured
/// for `UniformRollout` on `kazakh` (`benches/mcts.rs`), the cheapest
/// evaluator and so the one that reaches the largest tree for a given
/// amount of wall-clock time -- a network-backed evaluator is slower per
/// call and so needs less capacity for the same duration, not more.
/// Over-estimating claims a larger share of the cap up front (bounded by the
/// search's own cap regardless); under-estimating leaves the candidates to
/// claim their growth as they go.
const ASSUMED_SIMS_PER_SEC: u64 = 200_000;

/// Estimates how many bytes of budget to reserve up front for a
/// [`tk_core::Budget::time`]-only search of `limit` on `threads` threads
/// ([`super::forest::Forest::reserve_for_call`]): converts [`ASSUMED_SIMS_PER_SEC`] per thread and `limit` into an
/// expected simulation count, then [`bytes_per_simulation`] for the total,
/// clamped to `cap` (the search's own byte cap, [`ARENA_BYTE_CAP`] by
/// default, smaller only in a test that overrides it). The thread count
/// matters: the searches of all the threads share the one tree.
pub(super) fn time_budget_capacity_hint(
    limit: Duration,
    pits_per_side: u8,
    threads: usize,
    cap: usize,
) -> usize {
    let estimated_sims =
        (ASSUMED_SIMS_PER_SEC as f64 * limit.as_secs_f64() * threads.max(1) as f64).max(1.0) as u64;
    (estimated_sims as usize)
        .saturating_mul(bytes_per_simulation(pits_per_side))
        .clamp(1, cap)
}

/// Test helper: attaches a child of `parent` for `child_pos`, reached by `mv`
/// with `prior`, materialised at once (the shape trees had before children
/// became lazy, roadmap 4.8). Returns the child's node index.
#[cfg(test)]
pub(super) fn attach_child(
    arena: &mut Arena,
    parent: usize,
    child_pos: Position,
    mv: Move,
    prior: f32,
    rs: &Ruleset,
) -> usize {
    attach_node(
        arena,
        parent,
        Node::new(child_pos, parent as u32, rs),
        mv,
        prior,
    )
}

/// Test helper: like [`attach_child`] for a node the test has already built
/// (and perhaps adjusted).
#[cfg(test)]
pub(super) fn attach_node(
    arena: &mut Arena,
    parent: usize,
    mut child: Node,
    mv: Move,
    prior: f32,
) -> usize {
    let idx = arena.nodes.len();
    child.parent = parent as u32;
    let mut edge = Edge::new(mv, prior, child.terminal, None);
    edge.child = idx as u32;
    arena.push_edge(parent, edge);
    arena.nodes.push(child);
    idx
}
