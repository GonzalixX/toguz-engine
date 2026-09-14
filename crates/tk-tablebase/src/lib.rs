//! Endgame tablebases for Toguz Korgool by retrograde analysis (ADR 0014).
//!
//! This crate depends only on `tk-core` (ADR 0014 D1, no cycles): a
//! canonical index over board compositions ([`index`], [`decode`],
//! [`layer_len`]) and the on-disk layer format with a checksum (module
//! [`format`](mod@format)).
//! The point-fixed retrograde generator (ADR 0014 D4) and the `tk-search`
//! probe are later steps of `docs/plans/fase-3.md`, not implemented here.
//!
//! **Scope today: Bestemshi only** (`tk_core::Ruleset::bestemshi()`, no
//! tuzdik). Kozdatu and the full game need a non-trivial `TuzdikKey` (ADR
//! 0014 D2) that this crate does not implement yet.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod canonical_index;
pub mod format;

pub use canonical_index::{decode, index, layer_len};
pub use format::{read_layer, write_layer, Header, RulesetTag, TablebaseError};
