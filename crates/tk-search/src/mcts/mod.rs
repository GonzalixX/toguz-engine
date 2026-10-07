//! Generic Monte-Carlo tree search engine (`docs/history/project-brief.md` §5 Fase 5,
//! ADR 0016 D1-D2).
//!
//! The tree is a [`Vec`] arena of nodes addressed by index: no
//! `Rc`/`RefCell`, no `unsafe`. A plain UCT search keeps its whole tree in
//! one arena; a Gumbel search keeps one arena per root child (`forest`), so
//! the root children's subtrees are disjoint by construction. Each node owns
//! a full [`tk_core::Position`] (33 bytes, `Copy`, ADR 0003) instead of
//! sharing one mutated in place with `make_move`/`unmake_move`, because MCTS
//! explores a tree, not a single line.
//!
//! What a leaf evaluates to (policy priors and a value) is abstracted behind
//! [`LeafEvaluator`], so the same engine drives both the network-free
//! baseline ([`UniformRollout`] + [`Selection::Uct`]) and, from a later
//! phase step, a network-backed evaluator with [`Selection::Puct`].
//!
//! This module is split across files purely for readability; none of the
//! split is part of the public API. [`MctsSearcher`]'s methods are spread
//! across `searcher` (the plain UCT/PUCT path), `gumbel` (Gumbel top-*k*
//! plus sequential halving) and `session` ("think more" continuations) as
//! separate `impl` blocks on the same type, which is why several methods
//! documented here as `MctsSearcher::foo` are not defined in this file.

mod evaluator;
mod forest;
#[cfg(test)]
mod golden_tests;
mod gumbel;
#[cfg(test)]
mod gumbel_tests;
mod node;
mod options;
mod parallel;
#[cfg(test)]
mod parallel_tests;
mod reuse;
#[cfg(test)]
mod reuse_tests;
mod searcher;
mod session;
#[cfg(test)]
mod tests;

pub use evaluator::{LeafEval, LeafEvaluator, UniformRollout};
pub use gumbel::{GumbelProgress, GumbelReport};
pub use options::{EarlyStopHeuristic, GumbelOptions, MctsOptions, Selection, TerminalValue};
pub use searcher::{MctsReport, MctsSearcher};
pub use session::GumbelSession;

// `mcts::tests`/`mcts::gumbel_tests` (below) are white-box test modules and
// *siblings* of every file in this list, not descendants of any single one
// of them, so they cannot reach their private items via
// `super::the_file::Item` the way the production code in this directory
// does. Their `use super::*` instead relies on every name they touch being
// bound here, in the parent module, once. `#[cfg(test)]`: none of this is
// otherwise referenced outside the test modules, so a non-test build must
// not see it (it would be a real, reportable unused import).
#[cfg(test)]
use evaluator::Xorshift64;
#[cfg(test)]
use forest::{halving_weights, Forest};
#[cfg(test)]
use gumbel::{gumbel_policy_snapshot, halve_candidates};
#[cfg(test)]
use node::{
    attach_child, combine_children_proof, fastest_proven_win, is_repetition, node_children,
    outcome_value, terminal_leaf_value, Node, Proof, RepetitionAncestors, NODE_CAPACITY_CAP,
    NO_PARENT,
};
#[cfg(test)]
use options::{QScale, Q_RANGE_EPSILON};
#[cfg(test)]
use reuse::{find_reuse_root, forest_is_consistent, retain_forest};
#[cfg(test)]
use searcher::{best_child, descend_with, finish_simulation, run_batch, DescentLeaf, TreeContext};
#[cfg(test)]
use std::sync::atomic::AtomicBool;
#[cfg(test)]
use std::time::{Duration, Instant};

/// A [`GumbelOptions`] with the ADR 0016 addendum "Paso 4" defaults except
/// for `root_simulations`/`m`, which every test picks explicitly. Shared by
/// `mcts::tests` and `mcts::gumbel_tests` (hence living here, in the parent
/// module they both `use super::*` from), not duplicated in each.
#[cfg(test)]
fn gumbel_opts(root_simulations: u32, m: usize) -> GumbelOptions {
    GumbelOptions {
        root_simulations,
        m,
        c_visit: 50.0,
        c_scale: 1.0,
        c_puct: 1.5,
        c_base: None,
        // The pre-switch semantics the reference/golden tests were written
        // against; `TerminalValue::Result` is covered by its own tests.
        terminal_value: TerminalValue::Margin,
        normalise_q: false,
        early_stop: None,
    }
}
