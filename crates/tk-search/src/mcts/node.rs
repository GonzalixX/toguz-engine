//! Tree arena: [`Node`], the [`Children`] detached-snapshot helper and the
//! sizing/cap helpers that keep the arena from growing unbounded.

use std::time::Duration;

use tk_core::{Color, Move, Outcome, Position, Ruleset, Winner, MAX_PITS_PER_SIDE};

use super::options::TerminalValue;
use crate::repetition::kazan_sum;

/// Converts a terminal [`Outcome`] reached at `pos` into a value in
/// `[-1, 1]` from the point of view of `pos.side()`.
pub(super) fn outcome_value(rs: &Ruleset, pos: &Position, outcome: &Outcome) -> f32 {
    margin_value(rs, pos, outcome.margin())
}

/// Converts a raw stone `margin` (White's kazan minus Black's, the same
/// convention as [`Outcome::margin`]) into a value in `[-1, 1]` from the
/// point of view of `pos.side()`. Split out of [`outcome_value`] so
/// [`Node`]'s own `terminal` field (a bare `Option<i16>` margin, not a full
/// [`Outcome`] -- [`Node`]'s own doc comment explains why) can be turned back
/// into a value without reconstructing an [`Outcome`] it never kept.
pub(super) fn margin_value(rs: &Ruleset, pos: &Position, margin: i16) -> f32 {
    let for_mover = if pos.side() == Color::White {
        margin
    } else {
        -margin
    };
    f32::from(for_mover) / f32::from(rs.total_stones())
}

/// Values a real terminal `margin` (White minus Black, [`Outcome::margin`]'s
/// convention) at `pos` for `pos.side()` under `mode`: the scaled margin, or
/// the bare result (`+1`/`-1`/`0`, the sign of the margin: the winner is
/// always the larger kazan, a draw exactly a zero margin).
pub(super) fn terminal_leaf_value(
    rs: &Ruleset,
    pos: &Position,
    margin: i16,
    mode: TerminalValue,
) -> f32 {
    match mode {
        TerminalValue::Margin => margin_value(rs, pos, margin),
        TerminalValue::Result => {
            let for_mover = if pos.side() == Color::White {
                margin
            } else {
                -margin
            };
            f32::from(for_mover.signum())
        }
    }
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

/// `idx`'s [`Proof`] as implied by its children's ([`combine_proofs`]).
pub(super) fn combine_children_proof(nodes: &[Node], idx: usize) -> Option<Proof> {
    let (start, end) = children_range(nodes, idx);
    combine_proofs(nodes[start..end].iter().map(|child| child.proof))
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

/// [`fastest_win_index`] over `children`, `(move, node index)` pairs of
/// `nodes`.
pub(super) fn fastest_proven_win(nodes: &[Node], children: &[(Move, usize)]) -> Option<usize> {
    fastest_win_index(children.iter().map(|&(_, child)| nodes[child].proof))
}

/// Fixed-capacity list of `(move, child node index)` pairs, capacity
/// [`tk_core::MAX_PITS_PER_SIDE`] (one child per legal move; the same bound
/// [`tk_core::MoveList`] already assumes for the same reason), stack-allocated
/// instead of a heap-allocated `Vec`.
///
/// This is **not** how [`Node`] itself stores its children any more (see
/// [`Node`]'s own doc comment for why): it is a detached, `Copy` snapshot,
/// built on demand by [`node_children`] from a live node's compact storage,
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
/// [`NODE_CAPACITY_CAP`]), so this value can never collide with a real index.
pub(super) const NO_PARENT: u32 = u32::MAX;

/// One node of the search tree.
///
/// Children are **not** stored as a list owned by this node (that was
/// [`Children`], 152 bytes on its own, dominating the 232-byte [`Node`] this
/// replaces -- see roadmap 4.2; ADR 0016 addendum 2026-09-26):
/// [`MctsSearcher::expand`]/`finish_expand` always
/// push a node's children to the arena contiguously, immediately after one
/// another (never interleaved with some other node's own children), so a
/// node only needs to remember where its own run of children starts
/// (`first_child`) and how many there are (`num_children`); the move that
/// produced *this* node from its parent moves with it, into `mv_from_parent`,
/// instead of living in the parent's own list. [`node_children`] rebuilds a
/// `(move, child index)` list on demand (a [`Children`], detached and
/// `Copy`) for the few callers that still want one (`fastest_proven_win`'s
/// two in-tree callers); every hot, per-simulation reader
/// (`best_child`/`combine_children_proof`/`descend_with`/`finish_expand`)
/// walks `first_child..first_child + num_children` directly instead,
/// touching no more memory than before.
///
/// A node is "expanded" exactly when `num_children > 0`: a real terminal
/// node (`terminal.is_some()`) never gets children (`descend_with` stops at
/// a terminal leaf before expansion is even considered), and a non-terminal
/// node always has at least one legal move once expanded (an
/// [`tk_core::Ruleset`] with no legal move but stones still on the board is
/// the `Atsyrau` terminal condition, already caught by `terminal`), so
/// `num_children == 0` unambiguously means "not expanded" -- whether because
/// no simulation has reached this node yet, or because it was reached after
/// [`NODE_CAPACITY_CAP`] and the search chose to evaluate it as a leaf
/// instead of growing the arena further (that doc comment covers the
/// policy). This removed the separate `expanded: bool` field this struct
/// used to carry.
#[derive(Clone, Copy)]
pub(super) struct Node {
    /// Position this node stands for.
    pub(super) pos: Position,
    /// Parent node index, [`NO_PARENT`] for the root. Read back only to
    /// check tree consistency in debug builds (see
    /// [`MctsSearcher::simulate`]).
    pub(super) parent: u32,
    /// Absolute arena index of this node's first child, meaningful only when
    /// `num_children > 0`.
    pub(super) first_child: u32,
    /// Number of children, `0` until the node is expanded (see this struct's
    /// own doc comment for why that doubles as the "expanded" flag).
    pub(super) num_children: u8,
    /// The move that produced this node from its parent; [`Move::NONE`] for
    /// the root.
    pub(super) mv_from_parent: Move,
    /// Number of times this node has been part of a simulation's path.
    pub(super) visits: u32,
    /// Sum of backpropagated values, from this node's own point of view
    /// (`pos.side()`).
    pub(super) value_sum: f32,
    /// Prior probability assigned by the parent's evaluation; `1.0` for the
    /// root.
    pub(super) prior: f32,
    /// The stone margin (White's kazan minus Black's, [`Outcome::margin`]'s
    /// own convention) if this position is terminal, computed once at
    /// creation; `None` otherwise. A bare margin, not the full [`Outcome`]
    /// this used to store: every reader past [`Node::new`] only ever turns
    /// this back into a value via [`margin_value`] (`descend_with`), never
    /// reads `winner`/`termination` again -- [`Proof::terminal`], the one
    /// thing that does need the full `Outcome`, runs once, right here in
    /// [`Node::new`], before it is thrown away.
    pub(super) terminal: Option<i16>,
    /// Proven result, set at creation for a terminal node and recomputed by
    /// [`combine_children_proof`] on expansion and on every backpropagation.
    pub(super) proof: Option<Proof>,
}

impl Node {
    pub(super) fn new(
        pos: Position,
        parent: u32,
        mv_from_parent: Move,
        prior: f32,
        rs: &Ruleset,
    ) -> Self {
        let terminal_outcome = pos.is_terminal(rs);
        let proof = terminal_outcome
            .as_ref()
            .map(|outcome| Proof::terminal(&pos, outcome));
        let terminal = terminal_outcome.as_ref().map(Outcome::margin);
        Node {
            pos,
            parent,
            first_child: 0,
            num_children: 0,
            mv_from_parent,
            visits: 0,
            value_sum: 0.0,
            prior,
            terminal,
            proof,
        }
    }

    /// Whether this node has been expanded (see this struct's own doc
    /// comment for why `num_children > 0` is exactly that).
    pub(super) fn is_expanded(&self) -> bool {
        self.num_children > 0
    }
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
    pub(super) fn new(nodes: &[Node], idx: usize, outer: Option<(u64, u16)>) -> Self {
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
    nodes: &[Node],
    parent: usize,
    history: &[u64],
    child_key: u64,
    child_kazan_sum: u16,
) -> bool {
    RepetitionAncestors::new(nodes, parent, None).is_repetition(history, child_key, child_kazan_sum)
}

/// `(start, end)` absolute arena indices of `nodes[idx]`'s children: an empty
/// range (`start == end`) when unexpanded.
fn children_range(nodes: &[Node], idx: usize) -> (usize, usize) {
    let node = &nodes[idx];
    let start = node.first_child as usize;
    (start, start + node.num_children as usize)
}

/// Rebuilds `nodes[idx]`'s children as a detached [`Children`] snapshot,
/// pairing each child's own [`Node::mv_from_parent`] with its arena index --
/// the same `(move, child index)` shape [`Node`] used to store directly, for
/// the few callers that still want a list rather than walking the range
/// themselves (`fastest_proven_win`'s two in-tree callers in
/// `MctsSearcher::search`; [`super::gumbel`]'s own root-candidate list is
/// built the same way, once, right after root expansion).
#[allow(clippy::needless_range_loop)]
pub(super) fn node_children(nodes: &[Node], idx: usize) -> Children {
    let (start, end) = children_range(nodes, idx);
    let mut out = Children::new();
    for child in start..end {
        out.push((nodes[child].mv_from_parent, child));
    }
    out
}

/// Appends `child` to the arena and attaches it as one more child of
/// `parent`, keeping [`Node::first_child`]/[`Node::num_children`] correct.
///
/// # Panics
///
/// Debug builds assert `parent`'s children (if it already has any) sit
/// immediately before the new one: every production caller
/// (`finish_expand`) already pushes one node's children in one contiguous
/// run, and every other node in the arena is unaffected by this node's
/// insertion (unlike the old `Children::push`, this now depends on `nodes`'
/// own append order, which is exactly what makes the compact
/// `first_child`/`num_children` representation possible at all).
pub(super) fn attach_child(nodes: &mut Vec<Node>, parent: usize, child: Node) -> usize {
    let child_idx = nodes.len();
    let p = &mut nodes[parent];
    if p.num_children == 0 {
        p.first_child = child_idx as u32;
    } else {
        debug_assert_eq!(
            p.first_child as usize + p.num_children as usize,
            child_idx,
            "attach_child requires children to be pushed contiguously, right after \
             their parent's already-attached children"
        );
    }
    p.num_children += 1;
    nodes.push(child);
    child_idx
}

/// `Q` of `child`, as seen from its parent: the negation of `child`'s own
/// average value (negamax), or `0.0` for an unvisited child.
pub(super) fn q_from_parent(nodes: &[Node], child: usize) -> f32 {
    let node = &nodes[child];
    if node.visits > 0 {
        -(node.value_sum / node.visits as f32)
    } else {
        0.0
    }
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
/// same diagnostic, is avoiding the reallocation altogether by sizing the
/// arena's initial capacity from the requested [`tk_core::Budget::time`]
/// itself (see [`NODE_CAPACITY_CAP`] and [`ASSUMED_SIMS_PER_SEC`]): max
/// single-call latency dropped from ~13-19 ms to ~0.6 µs once the arena
/// never needed to grow during the search at all. `CHECK_EVERY = 1` is kept
/// anyway: it is free (see the throughput numbers above) and removes one
/// real, if now minor, remaining contributor for searches whose actual
/// duration exceeds the capacity estimate's assumption.
pub(super) const CHECK_EVERY: u32 = 1;

/// One search's node arena is never allowed to exceed this many [`Node`]s
/// (roadmap 4.2): past this point, [`MctsSearcher::expand`]'s cap-checked
/// sibling (used everywhere except the mandatory, unconditional root
/// expansion) leaves a newly reached leaf unexpanded and simply returns its
/// evaluator's own value to backpropagate, exactly the way it already
/// treats a leaf whose evaluation is still pending -- so a search that hits
/// this ceiling keeps running and keeps improving the root's own visit
/// statistics (later simulations still descend into whatever *was* expanded
/// and still update `visits`/`value_sum` all the way up), it just stops
/// growing the tree any further. This is a **hard** cap, not the reservation
/// hint it used to be: the arena's `Vec<Node>` never needs to reallocate
/// past it, because nothing ever pushes past it (`finish_simulation`'s own
/// cap check happens *before* a leaf's children are pushed, all-or-nothing,
/// so the arena's length never overshoots this value either).
///
/// Derived from a fixed byte budget ([`NODE_ARENA_BYTE_BUDGET`]) rather than
/// picked directly, so that `Node` shrinking (this same roadmap item, 232 ->
/// 72 bytes) raises this cap automatically instead of leaving an unrelated
/// node-count constant stale. At `Node`'s current 72-byte size this comes out
/// to roughly 14.9 million nodes -- comfortably above the ~2,000,000-node
/// ceiling `benches/RESULTS.md` (2026-09-20) measured no real control this
/// project plays ever reaching at the *old*, 232-byte `Node` size, but not
/// something to assume stays "comfortably above" forever: at the ~85k-116k
/// simulations/s (roughly 7 nodes/simulation) that same benchmark measured,
/// 14.9 million nodes is reached after roughly **14 seconds** of search --
/// well within `go infinite` or a long analysis session's reach, which is
/// exactly the case this cap exists to bound, not a case it is assumed to
/// never see.
pub(super) const NODE_CAPACITY_CAP: usize = NODE_ARENA_BYTE_BUDGET / std::mem::size_of::<Node>();

// `NO_PARENT` (`u32::MAX`) must never collide with a real arena index: this
// holds as long as the arena never holds that many nodes, which the hard cap
// above guarantees on its own, but pinning it as a compile-time assertion
// means a future change to either constant that breaks the invariant fails
// the build immediately instead of silently corrupting `parent` pointers.
const _: () = assert!(NODE_CAPACITY_CAP < NO_PARENT as usize);

/// Byte budget behind [`NODE_CAPACITY_CAP`]: 1 GiB per concurrent search (so
/// `--threads T` reserves up to `T` times this in the worst case) -- a round
/// number comfortably above what any control this project plays has ever
/// been measured to need (see [`NODE_CAPACITY_CAP`]'s own doc comment),
/// while still bounding a pathologically long or unbounded search (e.g. an
/// analysis session with no time or node limit) to a fixed, known amount of
/// memory instead of growing forever.
///
/// This is also the *upfront* reservation a long enough [`tk_core::Budget::time`]
/// asks for (`time_budget_capacity_hint`, clamped to [`NODE_CAPACITY_CAP`]):
/// at [`ASSUMED_SIMS_PER_SEC`] and `kazakh`'s 9 pits per side, any budget of
/// roughly **8.3 seconds or more** (so `go infinite`'s real one-year budget
/// included) saturates the hint straight to this cap and so reserves the
/// full 1 GiB immediately, not just whatever the search goes on to actually
/// use -- up from ~464 MB at the old, 232-byte `Node` and 2,000,000-node cap
/// this replaced (`NODE_CAPACITY_CAP`'s own doc comment covers why the count
/// grew along with `Node` shrinking). A real concern only under `--threads T`
/// with `T` long-budget searches concurrent; still not raised past 1 GiB
/// per search here (roadmap 4.2 sets the ceiling, not the reservation
/// strategy below it).
const NODE_ARENA_BYTE_BUDGET: usize = 1 << 30;

/// Conservative estimate of [`MctsSearcher::simulate`] calls per second,
/// used only to size the node arena's initial capacity for a
/// [`tk_core::Budget::time`]-only search ([`CHECK_EVERY`]'s doc comment
/// explains why this matters): deliberately above the ~85k-116k/s measured
/// for `UniformRollout` on `kazakh` (`benches/mcts.rs`), the cheapest
/// evaluator and so the one that reaches the largest tree for a given
/// amount of wall-clock time — a network-backed evaluator is slower per
/// call and so needs less capacity for the same duration, not more.
/// Over-estimating costs a larger upfront allocation (bounded by the search's
/// own node cap regardless); under-estimating brings back the
/// reallocation spike this constant exists to avoid.
const ASSUMED_SIMS_PER_SEC: u64 = 200_000;

/// Estimates how many [`Node`] slots to reserve up front for a
/// [`tk_core::Budget::time`]-only search of `limit`, so the arena does not
/// need to grow mid-search (see [`CHECK_EVERY`]'s doc comment): converts
/// [`ASSUMED_SIMS_PER_SEC`] and `limit` into an expected simulation count,
/// then applies the same `simulations * pits_per_side` proxy for total node
/// count that [`tk_core::Budget::nodes`] already uses, clamped to `cap`
/// (the search's own node cap, [`NODE_CAPACITY_CAP`] by default, smaller
/// only in a test that overrides it).
pub(super) fn time_budget_capacity_hint(limit: Duration, pits_per_side: u8, cap: usize) -> usize {
    let estimated_sims = (ASSUMED_SIMS_PER_SEC as f64 * limit.as_secs_f64()).max(1.0) as u64;
    (estimated_sims as usize)
        .saturating_mul(pits_per_side as usize)
        .clamp(1, cap)
}
