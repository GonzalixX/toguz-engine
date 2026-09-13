//! Baseline agents for the Toguz Korgool engine (`PROJECT_BRIEF.md` §5,
//! Phase 1): `random`, `greedy-capture` and `greedy-eval`.
//!
//! Every agent here implements [`tk_core::Agent`] and is reproducible: the
//! same seed always plays the same game against the same opponents, because
//! [`tk_core::Agent::new_game`] resets the internal generator.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod greedy;
pub mod random;
pub mod rng;
pub mod spec;

pub use greedy::{GreedyCapture, GreedyEval};
pub use random::RandomAgent;
pub use rng::{mix, Rng};
pub use spec::{build, AgentSpec, BuildError, AGENT_NAMES};
