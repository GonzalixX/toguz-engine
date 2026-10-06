//! Agents for the Toguz Korgool engine (`docs/history/project-brief.md` §5): the Phase 1
//! baselines `random`, `greedy-capture` and `greedy-eval`, the Phase 2
//! classical search agent `ab`, the Phase 5 network-free MCTS baseline `uct`
//! (ADR 0016 D2) and the Phase 5 main agent `az` (Gumbel AlphaZero: network
//! priors/value plus Gumbel top-*k* + *sequential halving* at the root, ADR
//! 0016 D7-D8).
//!
//! Every agent here implements [`tk_core::Agent`] and is reproducible: the
//! same seed always plays the same game against the same opponents, because
//! [`tk_core::Agent::new_game`] resets the internal generator (or, for `ab`,
//! the transposition table and heuristics).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod ab;
pub mod az;
pub mod book;
pub mod greedy;
pub mod mcts;
pub mod net_eval;
pub mod random;
pub mod rng;
pub mod spec;

pub use ab::AbAgent;
pub use az::AzAgent;
pub use greedy::{GreedyCapture, GreedyEval};
pub use mcts::MctsAgent;
pub use net_eval::NetworkEvaluator;
pub use random::RandomAgent;
pub use rng::{mix, Rng};
pub use spec::{build, build_az, check_budget, search_threads, AgentSpec, BuildError, AGENT_NAMES};
