//! Classical search for Toguz Korgool (`docs/history/project-brief.md` §5 Fase 2, ADR
//! 0011): iterative deepening, fail-soft PVS with aspiration windows (or
//! MTD(f)), a transposition table, move ordering and a domain extension.
//!
//! No null-move pruning: passing the turn can be advantageous in this game,
//! so the pruning would be unsound (brief §5). No quiescence search either:
//! every move sows stones, there are no quiet moves to skip over.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod mcts;
pub mod repetition;
mod search;
mod tt;

pub use search::{Algo, Iteration, Options, Searcher, Stats, MAX_PLY};
pub use tt::{Bound, Entry, TransTable};
