//! Tree arena: [`Node`], [`Children`] and the sizing helpers that keep the
//! arena from reallocating mid-search.

use std::time::Duration;

use tk_core::{Color, Move, Outcome, Position, Ruleset, Winner, MAX_PITS_PER_SIDE};

/// Converts a terminal [`Outcome`] reached at `pos` into a value in
/// `[-1, 1]` from the point of view of `pos.side()`.
pub(super) fn outcome_value(rs: &Ruleset, pos: &Position, outcome: &Outcome) -> f32 {
    let raw = outcome.margin();
    let for_mover = if pos.side() == Color::White {
        raw
    } else {
        -raw
    };
    f32::from(for_mover) / f32::from(rs.total_stones())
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

/// `idx`'s [`Proof`] as implied by its children's, or `None` while that is
/// still undecided: one child the opponent loses in makes `idx` a win (the
/// fastest such child sets the distance); otherwise `idx` stays open until
/// every child is proven, and then it is a draw if any child draws, else a
/// loss at its longest defence.
pub(super) fn combine_children_proof(nodes: &[Node], idx: usize) -> Option<Proof> {
    let children = &nodes[idx].children;
    let mut fastest_win: Option<u16> = None;
    let mut fastest_draw: Option<u16> = None;
    let mut longest_loss: Option<u16> = None;
    let mut any_open = false;
    for &(_, child) in children {
        match nodes[child].proof {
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
    if any_open || children.is_empty() {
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

/// Position in `children` of the child that gives the side to move its
/// fastest proven win (a child proven lost for *its* mover), ties going to
/// the earliest entry; `None` if no child is a proven win.
pub(super) fn fastest_proven_win(nodes: &[Node], children: &[(Move, usize)]) -> Option<usize> {
    let mut best: Option<(usize, u16)> = None;
    for (i, &(_, child)) in children.iter().enumerate() {
        if let Some(Proof::Loss { distance }) = nodes[child].proof {
            if best.is_none_or(|(_, d)| distance < d) {
                best = Some((i, distance));
            }
        }
    }
    best.map(|(i, _)| i)
}

/// Fixed-capacity list of `(move, child node index)` pairs for one
/// [`Node`]'s children: capacity [`tk_core::MAX_PITS_PER_SIDE`] (one child
/// per legal move; the same bound [`tk_core::MoveList`] already assumes for
/// the same reason), stack-allocated instead of a heap-allocated `Vec`.
///
/// This is not tidiness: profiling the arena's timeouts (Fase 6 Paso 2,
/// `mcts::tests::diag_arena_drop_cost`, an `#[ignore]`d one-off diagnostic
/// kept for anyone who needs to re-derive this) found that the *dominant*
/// cost of a `movetime`-bounded search overrunning its
/// [`tk_core::Budget::time`] grace margin was neither the wall-clock check
/// cadence nor the arena `Vec<Node>` reallocating while growing (both
/// investigated and ruled out first, see [`CHECK_EVERY`]'s doc comment) but
/// *dropping* that same arena at the end of the call: with one
/// heap-allocated `Vec` per expanded node (what this field used to be),
/// dropping a real ~850k-node arena (measured: a 1-second `UniformRollout`
/// search on `kazakh`) cost ~16 ms on its own, entirely inside the timed
/// `MctsSearcher::search` call. A node's own children own no heap memory of
/// their own, so `Node` as a whole no longer does either, which makes
/// `Vec<Node>` itself trivial to drop (the standard library skips the
/// per-element destructor pass entirely for a type that does not need
/// dropping) instead of paying for one small `free()` per node.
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

/// One node of the search tree.
pub(super) struct Node {
    /// Position this node stands for.
    pub(super) pos: Position,
    /// Parent node index, `None` for the root. Read back only to check tree
    /// consistency in debug builds (see [`MctsSearcher::simulate`]).
    pub(super) parent: Option<usize>,
    /// `(move, child index)` pairs, in the order [`Position::legal_move_list`]
    /// produced them. Empty until the node is expanded.
    pub(super) children: Children,
    /// Number of times this node has been part of a simulation's path.
    pub(super) visits: u32,
    /// Sum of backpropagated values, from this node's own point of view
    /// (`pos.side()`).
    pub(super) value_sum: f32,
    /// Prior probability assigned by the parent's evaluation; `1.0` for the
    /// root.
    pub(super) prior: f32,
    /// Whether [`Node::children`] has been populated.
    pub(super) expanded: bool,
    /// The outcome if this position is terminal, computed once at creation.
    pub(super) terminal: Option<Outcome>,
    /// Proven result, set at creation for a terminal node and recomputed by
    /// [`combine_children_proof`] on expansion and on every backpropagation.
    pub(super) proof: Option<Proof>,
}

impl Node {
    pub(super) fn new(pos: Position, parent: Option<usize>, prior: f32, rs: &Ruleset) -> Self {
        let terminal = pos.is_terminal(rs);
        let proof = terminal
            .as_ref()
            .map(|outcome| Proof::terminal(&pos, outcome));
        Node {
            pos,
            parent,
            children: Children::new(),
            visits: 0,
            value_sum: 0.0,
            prior,
            expanded: false,
            terminal,
            proof,
        }
    }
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
/// arena (`Vec<Node>`, 232 bytes/node) occasionally has to grow past its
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

/// Upper bound on the node-arena capacity preallocated by
/// [`MctsSearcher::search`] and [`MctsSearcher::search_gumbel`], however
/// large a [`tk_core::Budget::time`]-derived estimate
/// ([`ASSUMED_SIMS_PER_SEC`]) or a [`tk_core::Budget::nodes`] value would
/// otherwise ask for: caps worst-case memory (`NODE_CAPACITY_CAP * 232`
/// bytes, ~442 MiB at the value below -- per concurrent search, so ~5.3
/// GiB reserved at `--threads 12`) instead of eagerly reserving
/// gigabytes for a pathologically long control; beyond this the arena still
/// grows correctly, just back to paying [`Vec`]'s normal amortised-doubling
/// cost for it (see [`CHECK_EVERY`]'s doc comment for why that is a real,
/// if bounded-in-practice, cost). Sized at 2,000,000: comfortably above the
/// ~80k-116k nodes a 1-second `UniformRollout` search on `kazakh` was
/// measured to reach (`benches/mcts.rs`), the exact control that produced
/// the arena's timeouts.
///
/// Re-measured 2026-09-20 against the champion network under a real time
/// budget (`benches/RESULTS.md`): this cap never binds at the controls the
/// project plays. Peak arena occupancy was 78.6% and **zero** reallocations
/// happened across 231 searches; at the measured 7.13 nodes per simulation
/// and ~42k simulations/s, 2,000,000 nodes was reached at a budget of about
/// 6.7 s, well past the 3.3 s longest single budget of a `60000+600` game.
/// **Batched inference (same day) doubled the rate to ~85k simulations/s,
/// which halves that threshold to about 3.4 s** — no longer comfortably
/// past the budgets this project plays. The cap still did not bind in any
/// measured search, but it is now close enough that the next speedup is
/// the point to re-check it, not something to assume.
/// The value stays as it is. What that measurement did expose is that
/// [`ASSUMED_SIMS_PER_SEC`] overestimates the real rate by ~4x, so every
/// short-budget search reserves about four times the arena it uses; that is
/// a memory question, not a speed one, and it is filed in
/// `docs/roadmap.md` rather than changed here.
pub(super) const NODE_CAPACITY_CAP: usize = 2_000_000;

/// Conservative estimate of [`MctsSearcher::simulate`] calls per second,
/// used only to size the node arena's initial capacity for a
/// [`tk_core::Budget::time`]-only search ([`CHECK_EVERY`]'s doc comment
/// explains why this matters): deliberately above the ~85k-116k/s measured
/// for `UniformRollout` on `kazakh` (`benches/mcts.rs`), the cheapest
/// evaluator and so the one that reaches the largest tree for a given
/// amount of wall-clock time — a network-backed evaluator is slower per
/// call and so needs less capacity for the same duration, not more.
/// Over-estimating costs a larger upfront allocation (bounded by
/// [`NODE_CAPACITY_CAP`] regardless); under-estimating brings back the
/// reallocation spike this constant exists to avoid.
const ASSUMED_SIMS_PER_SEC: u64 = 200_000;

/// Estimates how many [`Node`] slots to reserve up front for a
/// [`tk_core::Budget::time`]-only search of `limit`, so the arena does not
/// need to grow mid-search (see [`CHECK_EVERY`]'s doc comment): converts
/// [`ASSUMED_SIMS_PER_SEC`] and `limit` into an expected simulation count,
/// then applies the same `simulations * pits_per_side` proxy for total node
/// count that [`tk_core::Budget::nodes`] already uses, clamped to
/// [`NODE_CAPACITY_CAP`].
pub(super) fn time_budget_capacity_hint(limit: Duration, pits_per_side: u8) -> usize {
    let estimated_sims = (ASSUMED_SIMS_PER_SEC as f64 * limit.as_secs_f64()).max(1.0) as u64;
    (estimated_sims as usize)
        .saturating_mul(pits_per_side as usize)
        .clamp(1, NODE_CAPACITY_CAP)
}
