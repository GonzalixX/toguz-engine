//! Endgame tablebases for Toguz Korgool by retrograde analysis (ADR 0014).
//!
//! This crate depends only on `tk-core` (ADR 0014 D1, no cycles): a
//! canonical index over board compositions ([`index`], [`decode`],
//! [`layer_len`]), the on-disk layer format with a checksum (module
//! [`format`](mod@format)), an abstract, `tk-core`-free strongly-connected-
//! components fixed-point engine (`fixpoint`, private -- ADR 0014's final
//! 2026-09-14 addendum), and the retrograde layer solver ([`solve_layer`],
//! ADR 0014 D3/D4) built on top of it. `solve_layer`'s module docs
//! (`crates/tk-tablebase/src/solve.rs`) carry the full history of the four
//! earlier algorithms this one replaced and why each was wrong.
//!
//! **Scope today: Bestemshi only** (`tk_core::Ruleset::bestemshi()`, no
//! tuzdik). Kozdatu and the full game need a non-trivial `TuzdikKey` (ADR
//! 0014 D2) that this crate does not implement yet.
//!
//! **[`solve_layer`]'s output is not yet trustworthy** (ADR 0014, sixth
//! 2026-09-14 addendum): the `fixpoint` engine itself is verified correct
//! (checked against two independent references -- Kosaraju for the
//! strongly-connected components, an attractor-game oracle for the values --
//! over 1,600 random graphs, zero mismatches), but the synthetic kazan split
//! `solve_layer` uses internally to build each layer's positions can cross
//! [`tk_core::Termination::Threshold`] differently than the real game would,
//! since the threshold is an absolute condition on one kazan, not a
//! function of the stones still in play. Measured against the real game:
//! wrong from `s = 3` on Bestemshi, in growing proportion. Do not treat
//! generated `.tbz` layers, or [`solve_layer`]'s values, as ground truth
//! until that addendum's kazan-risk-bucket fix lands.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod canonical_index;
mod fixpoint;
pub mod format;
mod solve;

pub use canonical_index::{decode, index, layer_len};
pub use format::{read_layer, write_layer, Header, RulesetTag, TablebaseError};
pub use solve::solve_layer;
