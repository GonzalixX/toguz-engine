//! Core rules engine for Toguz Korgooly (Kazakh *togyzqumalaq*, Kyrgyz *toguz
//! korgool*) and its reduced variants.
//!
//! The crate knows about boards, moves and rules and nothing else: no search,
//! no evaluation, no I/O. Everything is parameterised by a [`Ruleset`] value
//! (ADR 0002) rather than by types or constants, so the same code path serves
//! the 9x9 game, kozdatu (7x7) and bestemshi (5x5).
//!
//! ```
//! use tk_core::{MoveList, Position, Ruleset};
//!
//! let rs = Ruleset::kazakh();
//! let pos = Position::initial(&rs);
//! assert_eq!(pos.stones_on_board(&rs), 162);
//! let mut moves = MoveList::new();
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod agent;
pub mod checksum;
pub mod game;
pub mod moves;
pub mod notation;
pub mod perft;
pub mod position;
pub mod rng;
pub mod rules;
pub mod ruleset;
pub mod zobrist;

pub use agent::{Agent, AgentReport, Budget, BudgetError, Score};
pub use game::{Game, IllegalMoveError, TknWriteOptions};
pub use moves::{Move, MoveList};
pub use notation::{NotationError, ParseMoveError};
pub use position::{BoardDisplay, Color, Outcome, Position, Termination, Undo, Winner};
pub use rules::PositionOps;
pub use ruleset::{Ruleset, MAX_PITS, MAX_PITS_PER_SIDE, RULESET_NAMES};
pub use zobrist::ZOBRIST;
