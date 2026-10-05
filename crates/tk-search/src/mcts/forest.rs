//! The persistent forest a Gumbel search grows its tree in (roadmap 4.3,
//! `docs/plans/single-game-threads.md` §2.2).
//!
//! Sequential halving forces every simulation of a phase down one root child
//! and never reads another root child's statistics, so the root children's
//! subtrees are disjoint by construction. The forest makes that disjointness
//! structural: each root child owns its own [`SubArena`] (a `Vec<Node>` whose
//! local index `0` is the root child, its [`Node::parent`] [`NO_PARENT`]),
//! and the root itself is a lone [`Node`] outside any arena. Nothing a
//! simulation does reaches outside its own sub-arena, which is what lets
//! a later change hand each sub-arena to its own thread by value.
//!
//! The machinery that descends, expands and backs up
//! ([`super::searcher::descend_with`] and friends) stays single: it works on
//! "an arena whose index 0 is its local root", which is a plain UCT search's
//! whole tree and a sub-arena alike.

use tk_core::Move;

use super::node::{combine_proofs, fastest_win_index, Node, NO_PARENT};
use crate::repetition::kazan_sum;

/// What one arena may still grow into during a phase: the logical `budget`
/// it already holds (never `Vec::capacity()`, which is merely what the
/// allocator handed back) and the `growth_left` it may still claim on top of
/// it. Whether a leaf may be expanded depends only on this and the arena's
/// own length, never on any other arena, which is what makes the node cap
/// deterministic whatever the number of threads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Room {
    /// Logical size of the arena's reservation, in nodes (`>= len`).
    pub(super) budget: usize,
    /// How many more nodes of budget this arena may claim.
    pub(super) growth_left: usize,
}

impl Room {
    /// Largest length the arena may reach.
    pub(super) fn limit(&self) -> usize {
        self.budget.saturating_add(self.growth_left)
    }

    /// The room of a plain, single-arena search: the whole `node_cap` is
    /// available to the one arena, of which `nodes.capacity()` is already
    /// reserved.
    pub(super) fn plain(reserved: usize, node_cap: usize) -> Self {
        let budget = reserved.min(node_cap);
        Room {
            budget,
            growth_left: node_cap - budget,
        }
    }

    /// Makes room for `need` nodes in total in `nodes` (a no-op when the
    /// budget already covers it): grows the budget to the larger of double
    /// itself and `need`, but never past `limit` (or `need` itself, when
    /// `exempt` lets an expansion the cap must not refuse go through), and
    /// reserves exactly that much in `nodes`.
    pub(super) fn reserve(&mut self, nodes: &mut Vec<Node>, need: usize, exempt: bool) {
        if need <= self.budget {
            return;
        }
        let ceiling = if exempt {
            self.limit().max(need)
        } else {
            self.limit()
        };
        let grown = self.budget.saturating_mul(2).max(need).min(ceiling);
        self.growth_left = self.growth_left.saturating_sub(grown - self.budget);
        self.budget = grown;
        nodes.reserve_exact(grown - nodes.len());
    }
}

/// One live candidate's share of a phase's work: the sub-arena it runs in
/// (owned for the phase, taken out of the forest, so a lane can move to
/// another thread by value), how far that sub-arena may grow during the phase,
/// and what its simulations add to the forest root, to be folded in once the
/// phase is over.
pub(super) struct Lane {
    /// Index of the candidate (root child) in the forest.
    pub(super) cand: usize,
    /// The candidate's sub-arena, on loan from the forest until
    /// [`Forest::fold_phase`] puts it back.
    pub(super) sub: SubArena,
    /// The sub-arena's room for this phase.
    pub(super) room: Room,
    /// Simulations planned for this lane this phase (the phase plan of
    /// `run_gumbel_round`); the lane's batches stop once it has run that many.
    pub(super) sims: u32,
    /// Simulations run in this lane so far this phase.
    pub(super) root_visits: u32,
    /// Sum of what those simulations back up to the forest root.
    pub(super) root_value: f32,
}

/// Relative share of a call's simulations each of the `m_initial`
/// candidates (by position in `order`) receives under sequential halving: the
/// candidate at position `k` is live in every phase `j` with `k < m_j`
/// (`m_0 = m_initial`, `m_{j+1} = ceil(m_j / 2)`, until one is left) and each
/// phase spends the same on its `m_j` candidates, so its weight is
/// `Σ 1/m_j` over those phases (the common `1 / num_fases` factor omitted).
/// Which candidates actually survive is not known in advance; position in
/// `order` (the Gumbel + prior ranking) is the best guess.
pub(super) fn halving_weights(m_initial: usize) -> Vec<f64> {
    let mut weights = vec![0.0; if m_initial >= 2 { m_initial } else { 0 }];
    let mut m = m_initial;
    while m > 1 {
        for w in &mut weights[..m] {
            *w += 1.0 / m as f64;
        }
        m = m.div_ceil(2);
    }
    weights
}

/// One root child's own tree.
#[derive(Default)]
pub(super) struct SubArena {
    /// The nodes: local index `0` is the root child itself (its `parent` is
    /// [`NO_PARENT`]), and every other node descends from it.
    pub(super) nodes: Vec<Node>,
    /// Logical reservation, in nodes (`>= nodes.len()`): what counts against
    /// the search's node cap, never `Vec::capacity()`.
    pub(super) budget: usize,
}

/// A Gumbel search's tree: the root and one [`SubArena`] per legal move, in
/// legal-move order.
///
/// The root's own `first_child` is meaningless (its children live in
/// `subs`); its `num_children` is the number of legal moves, so it still
/// reads as expanded. Its `visits`, `value_sum` and `proof` are a faithful
/// summary of the simulations that went through it, updated once per phase in
/// candidate order ([`Forest::fold_phase`]); nothing in the search reads them
/// (only the tests do, and reuse carries them to the new root).
pub(super) struct Forest {
    /// The root.
    pub(super) root: Node,
    /// One sub-arena per root move, in legal-move order.
    pub(super) subs: Vec<SubArena>,
}

impl Forest {
    /// Splits `nodes`, a tree holding just an expanded root and its children
    /// (the root expansion, done in a temporary arena by the same
    /// `finish_expand` every search uses so priors, terminal values and
    /// repetition flags are exactly those of a single arena), into the
    /// forest: each child becomes the root of its own one-node sub-arena.
    pub(super) fn from_expanded_root(nodes: &[Node]) -> Forest {
        let mut root = nodes[0];
        let num_children = root.num_children as usize;
        debug_assert_eq!(
            nodes.len(),
            1 + num_children,
            "from_expanded_root takes a root and its children and nothing else"
        );
        root.first_child = 0;
        let subs = nodes[1..]
            .iter()
            .map(|child| {
                let mut node = *child;
                node.parent = NO_PARENT;
                SubArena {
                    nodes: vec![node],
                    budget: 1,
                }
            })
            .collect();
        Forest { root, subs }
    }

    /// Root child `i`'s own node (its sub-arena's local root).
    pub(super) fn child(&self, i: usize) -> &Node {
        &self.subs[i].nodes[0]
    }

    /// The move leading to root child `i`.
    pub(super) fn child_move(&self, i: usize) -> Move {
        self.child(i).mv_from_parent
    }

    /// Number of root children (legal moves).
    pub(super) fn num_children(&self) -> usize {
        self.subs.len()
    }

    /// Nodes in the whole forest, root included: what a single arena holding
    /// the same tree would have as its length.
    #[cfg(test)]
    pub(super) fn total_nodes(&self) -> usize {
        1 + self.subs.iter().map(|s| s.nodes.len()).sum::<usize>()
    }

    /// The forest's logical size against the node cap: the root plus every
    /// sub-arena's budget.
    pub(super) fn total_budget(&self) -> usize {
        1 + self.subs.iter().map(|s| s.budget).sum::<usize>()
    }

    /// The root's `(zobrist key, kazan sum)`, the step beyond a sub-arena's
    /// local root that repetition detection needs
    /// ([`super::node::RepetitionAncestors::new`]'s `outer`).
    pub(super) fn outer(&self) -> (u64, u16) {
        (self.root.pos.zobrist(), kazan_sum(&self.root.pos))
    }

    /// Sum of the root children's visits.
    pub(super) fn children_visits(&self) -> u64 {
        self.subs.iter().map(|s| u64::from(s.nodes[0].visits)).sum()
    }

    /// Recomputes the root's proof from its children's. Nothing on the Gumbel path reads it; it keeps the root's
    /// own state a faithful summary of the tree (and what reuse hands on).
    fn refresh_root_proof(&mut self) {
        self.root.proof = combine_proofs(self.subs.iter().map(|s| s.nodes[0].proof));
    }

    /// One [`Lane`] per entry of `candidates`, in that order, for a phase in
    /// which each may claim up to `allowance` more nodes of budget. Each lane
    /// takes its candidate's sub-arena out of the forest (leaving an empty
    /// placeholder, [`SubArena::default`]) until [`Forest::fold_phase`]; the
    /// forest must not be read through those candidates in between. `sims`
    /// starts at zero, for the caller's phase plan to fill in.
    ///
    /// `candidates` must not repeat an index: a sub-arena can be lent once.
    pub(super) fn lanes(&mut self, candidates: &[usize], allowance: usize) -> Vec<Lane> {
        candidates
            .iter()
            .map(|&cand| {
                let sub = std::mem::take(&mut self.subs[cand]);
                debug_assert!(
                    sub.budget > 0,
                    "candidate {cand} is already on loan to another lane"
                );
                Lane {
                    cand,
                    room: Room {
                        budget: sub.budget,
                        growth_left: allowance,
                    },
                    sub,
                    sims: 0,
                    root_visits: 0,
                    root_value: 0.0,
                }
            })
            .collect()
    }

    /// Folds a finished phase back into the forest, in candidate order: each
    /// lane returns its sub-arena with the budget the lane claimed, the root
    /// takes in what the lane's simulations backed up to it, and the root's
    /// proof is refreshed. `lanes` are in the order [`Forest::lanes`] made
    /// them, whichever thread each ran on, so the root's float sums do not
    /// depend on the number of threads.
    pub(super) fn fold_phase(&mut self, lanes: Vec<Lane>) {
        for lane in lanes {
            let mut sub = lane.sub;
            sub.budget = lane.room.budget;
            self.subs[lane.cand] = sub;
            self.root.visits += lane.root_visits;
            self.root.value_sum += lane.root_value;
        }
        self.refresh_root_proof();
    }

    /// Index of the root child giving the side to move its fastest proven
    /// win, ties to the lowest; `None` if there is none.
    pub(super) fn fastest_proven_win(&self) -> Option<usize> {
        fastest_win_index(self.subs.iter().map(|s| s.nodes[0].proof))
    }

    /// Reserves memory up front for a call about to spend `hint` nodes
    /// (`time_budget_capacity_hint`, `CHECK_EVERY`'s doc comment: a
    /// reallocation mid-search is a latency spike): at most half of what the
    /// cap still leaves free, so the other half stays available to be
    /// claimed where the search actually grows. It is split in proportion to
    /// each candidate's share of the simulations under the halving schedule
    /// ([`halving_weights`]): the finalists, which grow the most, get the
    /// most; a root child outside the `m_initial` candidates gets none.
    ///
    /// Each sub-arena's physical capacity is set once to its new budget
    /// (shrunk if reuse left it larger, reserved if smaller), so memory
    /// never exceeds what the cap accounts for.
    pub(super) fn reserve_for_call(
        &mut self,
        hint: usize,
        node_cap: usize,
        order: &[usize],
        m_initial: usize,
    ) {
        let spare = node_cap.saturating_sub(self.total_budget());
        let total = hint.min(spare / 2);
        let weights = halving_weights(m_initial);
        let weight_sum: f64 = weights.iter().sum();
        let mut share = vec![0usize; self.subs.len()];
        if weight_sum > 0.0 {
            for (&cand, &w) in order.iter().zip(&weights) {
                share[cand] = (total as f64 * (w / weight_sum)) as usize;
            }
        }
        for (sub, share) in self.subs.iter_mut().zip(share) {
            sub.budget += share;
            let capacity = sub.nodes.capacity();
            if capacity > sub.budget {
                sub.nodes.shrink_to(sub.budget);
            } else if capacity < sub.budget {
                sub.nodes.reserve_exact(sub.budget - sub.nodes.len());
            }
        }
    }

    /// Debug check of the cap invariant `1 + Σ budget <= node_cap` (and of
    /// `len <= budget` per sub-arena). The root expansion is unconditional,
    /// so a cap too small to hold the root and its children is allowed to be
    /// exceeded by exactly that.
    pub(super) fn debug_assert_within_cap(&self, node_cap: usize) {
        debug_assert!(
            self.total_budget() <= node_cap.max(1 + self.subs.len()),
            "forest budget {} exceeds its node cap {node_cap}",
            self.total_budget()
        );
        debug_assert!(
            self.subs.iter().all(|s| s.nodes.len() <= s.budget),
            "a sub-arena outgrew its budget"
        );
    }
}
