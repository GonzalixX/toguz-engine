//! Time controls and per-move clock budgeting (ADR 0010 §Árbitro, ADR 0013,
//! ADR 0017 D5).
//!
//! This crate owns [`TimeControl`] (a fixed per-move budget, a Fischer
//! clock, or no limit at all), [`ClockManager`] (which formula turns a
//! player's remaining clock into a budget for their next move) and the two
//! formulas themselves ([`clock_budget`]/[`clock_budget_trivial`]), so that
//! `tk-arena` (the tournament referee), `tk-protocol` (the TKP wire format)
//! and engine binaries share exactly one implementation instead of each
//! carrying their own. It depends only on `tk-core`, for [`tk_core::Budget`].

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod budget;
mod time_control;

pub use budget::{clock_budget, clock_budget_trivial};
pub use time_control::{ClockManager, TimeControl};
