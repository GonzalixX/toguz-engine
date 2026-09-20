//! TKP: the text protocol spoken between an arbiter and a Toguz Korgool
//! engine (ADR 0013, `docs/tkp-protocol.md`).
//!
//! This crate has three parts: [`message`] (the wire format, no I/O),
//! [`server`] (the engine-side event loop) and [`client`] (`ProcessAgent`,
//! an `Agent` that drives an external TKP process). It depends on `tk-core`
//! and, for the clock-budget formulas re-exported below, `tk-clock`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod client;
pub mod message;
pub mod server;

pub use client::ProcessAgent;
pub use message::{
    clock_budget_trivial, ruleset_name, Command, GoParams, Info, OptionDesc, OptionKind,
    PolicyEntry, ProtocolError, Response, Start,
};
pub use server::{serve, Engine};
