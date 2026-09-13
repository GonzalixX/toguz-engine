//! Core rules engine for Toguz Korgooly: position representation, move
//! generation, sowing/capture/tuzdik logic, Zobrist hashing, and TK-FEN/TKN
//! notation. Currently a placeholder; the real implementation lands in the
//! following steps of Phase 0.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// Name of this crate, used by smoke tests to verify the build graph is wired
/// up correctly.
pub const CRATE_NAME: &str = "tk-core";
