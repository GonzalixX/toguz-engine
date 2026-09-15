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
//! **Generation scope today: Bestemshi only** (`tk_core::Ruleset::bestemshi()`,
//! no tuzdik); [`solve_layer`] and the on-disk layout are not extended to
//! tuzdik-enabled rulesets yet. *Measuring* a layer's size, however, does
//! cover Kozdatu and the full game: [`TuzdikKey`], [`valid_tuzdik_keys`],
//! [`tuzdik_key_count`], [`tuzdik_key_index`] and [`layer_len_for_ruleset`]
//! implement the non-trivial `TuzdikKey` design ADR 0014 D2 left open, per
//! its 2026-09-15 addendum "`TuzdikKey` no trivial" -- generation itself
//! (a three-level file layout, `solve_layer` taking the extra dimension)
//! is Paso 5 work conditional on what that measurement finds.
//!
//! **The single-arbitrary-kazan-split bug is fixed** (ADR 0014, 2026-09-15
//! addendum, "la solución real es más simple"): for `!tuzdik_enabled`
//! rulesets (Bestemshi, the only ones [`solve_layer`] generates today), a
//! non-capturing move never touches the kazans, so within a layer `s`, the
//! sub-graphs for different values of `kazan_blanco` (`kazan_negro` is
//! `total_stones(rs) - s - kazan_blanco`) are completely independent -- no
//! move ever connects two of them. **This does not hold once tuzdik is
//! enabled** (ADR 0014, 2026-09-15 addendum "`TuzdikKey` no trivial"): a
//! move can sow through a tuzdik pit mid-path and credit stones to a kazan
//! without being a "capturing" move by the classic rule, so a future
//! generalization of [`solve_layer`] to Kozdatu/the full game must
//! reclassify every edge from the child position it actually produces
//! (`s_child`, `kazan_blanco_child`), never from the mover's own capture
//! delta the way this crate does today. [`solve_layer`] now takes
//! `kazan_blanco` explicitly and resolves
//! exactly one such sub-graph per call, short-circuiting to an all-zero
//! layer without building any graph whenever `kazan_blanco` or
//! `kazan_negro` has already reached [`tk_core::Ruleset::win_threshold`]
//! (that sub-graph is trivially terminal for every board composition, ADR
//! 0005: `Threshold` is checked before the board is even looked at). Callers
//! (`bins/tk-tbgen`) drive the `0..=total_stones(rs) - s` loop over
//! `kazan_blanco` and persist one file per sub-graph
//! (`docs/tablebase-format.md`).
//!
//! `probe` (Fase 3, plan Paso 4) is this crate's point of connection with
//! `tk-search`: a lazy, per-`(s, kazan_blanco)`-cached reader of whatever
//! layers `tk-tbgen` has already written, used by the search in place of
//! recursing into a subtree it already has an exact answer for.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod canonical_index;
mod fixpoint;
pub mod format;
mod probe;
mod solve;

pub use canonical_index::{
    decode, decode_with_kazan_blanco, index, index_with_kazan_blanco, layer_len,
    layer_len_for_ruleset, max_tuzdik_key_layer_len, tuzdik_key_count, tuzdik_key_index,
    valid_tuzdik_keys, TuzdikKey,
};
pub use format::{layer_file_path, read_layer, write_layer, Header, RulesetTag, TablebaseError};
pub use probe::Probe;
pub use solve::solve_layer;
