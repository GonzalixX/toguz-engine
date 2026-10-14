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
//! **Generation scope (Fase 6 Paso 3): every `Ruleset` this crate can index,
//! tuzdik included** (`tk_core::Ruleset::{bestemshi, kozdatu, kazakh,
//! kyrgyz}`). [`solve_layer`] resolves one `(kazan_blanco, TuzdikKey)`
//! sub-graph per call; [`TuzdikKey`], [`valid_tuzdik_keys`],
//! [`tuzdik_key_count`], [`tuzdik_key_index`] and [`layer_len_for_ruleset`]
//! (ADR 0014 D2's non-trivial `TuzdikKey` design, 2026-09-15 addendum
//! "`TuzdikKey` no trivial") are no longer measurement-only: [`solve_layer`]
//! and [`format::write_tuzdik_layer`]/[`format::read_tuzdik_layer`] use them
//! to build and persist the sub-graphs of a tuzdik-enabled ruleset, one file
//! per `(s, kazan_blanco, TuzdikKey)` (`docs/tablebase-format.md`). A
//! `!tuzdik_enabled` ruleset (Bestemshi) is the special case `tuzdik_key =
//! TuzdikKey(None, None)`, [`valid_tuzdik_keys`]'s only entry there, and
//! keeps using the original two-level file layout
//! ([`format::layer_file_path`], [`format::write_layer`]/
//! [`format::read_layer`]) byte-for-byte unchanged: the 21 already-generated
//! and verified Bestemshi layers are not touched by this addendum.
//!
//! **The single-arbitrary-kazan-split bug is fixed** (ADR 0014, 2026-09-15
//! addendum, "la solución real es más simple"): for `!tuzdik_enabled`
//! rulesets, a non-capturing move never touches the kazans, so within a
//! layer `s`, the sub-graphs for different values of `kazan_blanco`
//! (`kazan_negro` is `total_stones(rs) - s - kazan_blanco`) are completely
//! independent -- no move ever connects two of them. **This does not hold
//! once tuzdik is enabled** (ADR 0014, 2026-09-15 addendum "`TuzdikKey` no
//! trivial"): a move can sow through a tuzdik pit mid-path and credit
//! stones to a kazan without being a "capturing" move by the classic rule,
//! so [`solve_layer`] classifies every edge from the child position it
//! actually produces (`s_child`, `kazan_blanco_child`, `TuzdikKey_child`),
//! never from the mover's own capture delta (`crates/tk-tablebase/src/solve.rs`'s
//! own module docs work through this in full). [`solve_layer`] takes
//! `kazan_blanco` and `tuzdik_key` explicitly and resolves exactly one such
//! sub-graph per call, short-circuiting to an all-zero layer without
//! building any graph whenever `kazan_blanco` or `kazan_negro` has already
//! reached [`tk_core::Ruleset::win_threshold`] (that sub-graph is trivially
//! terminal for every board composition, ADR 0005: `Threshold` is checked
//! before the board is even looked at). Callers (`bins/tk-tbgen`) drive the
//! `0..=total_stones(rs) - s` loop over `kazan_blanco`, and (when
//! `rs.tuzdik_enabled`) the [`valid_tuzdik_keys`] loop over `TuzdikKey`
//! inside it, persisting one file per sub-graph
//! (`docs/tablebase-format.md`).
//!
//! `probe` (Fase 3, plan Paso 4) is this crate's point of connection with
//! `tk-search`: a lazy, per-`(s, kazan_blanco)`-cached reader of whatever
//! layers `tk-tbgen` has already written, used by the search in place of
//! recursing into a subtree it already has an exact answer for.
//!
//! **Turn symmetry (Fase 6 Paso 3b, ADR 0014, 2026-09-17 addendum).** A
//! position with black to move is the same position as its mirror with white
//! to move (rows swapped, [`mirror_hoyos`]; `TuzdikKey(tw, tb) ->
//! TuzdikKey(tb, tw)`, [`mirror_tuzdik_key`]; `kazan_blanco -> total_stones -
//! s - kazan_negro`) -- since a table value is "stones the side *to move*
//! still wins" (D2), the mirror's value is identical, never the opposite. The
//! tuzdik-aware on-disk layout ([`format::TuzdikHeader`]) gained a second,
//! independent format version for this
//! ([`format::TUZDIK_FORMAT_VERSION_SYMMETRIC`]) that only ever stores the
//! white-to-move half of a `(kazan_blanco, TuzdikKey)` sub-graph
//! ([`layer_len_for_tuzdik_key_symmetric`]); [`probe::Probe`] mirrors a
//! black-to-move query to its white-to-move equivalent in the *mirror*
//! sub-graph's own file. [`format::TUZDIK_FORMAT_VERSION`] (version 1, both
//! turns stored directly) keeps reading exactly as before -- nothing already
//! on disk is invalidated, and [`solve_layer`]/`fixpoint` are untouched:
//! generation still resolves both turns of a sub-graph in memory, only the
//! *file* changes. The plain, `!tuzdik_enabled` layout ([`format::Header`],
//! Bestemshi's own) is out of scope for this addendum -- Bestemshi's 21
//! already-generated layers are not being regenerated, so there is no
//! symmetric variant of that format in this crate yet.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod canonical_index;
mod fixpoint;
pub mod format;
mod probe;
mod solve;

pub use canonical_index::{
    decode, decode_with_kazan_blanco, decode_with_tuzdik_key, index, index_with_kazan_blanco,
    index_with_tuzdik_key, layer_len, layer_len_for_ruleset, layer_len_for_tuzdik_key,
    layer_len_for_tuzdik_key_symmetric, max_tuzdik_key_layer_len, mirror_hoyos, mirror_tuzdik_key,
    tuzdik_key_count, tuzdik_key_index, valid_tuzdik_keys, TuzdikKey,
};
pub use format::{
    layer_file_path, layer_file_path_with_tuzdik_key, read_layer, read_tuzdik_layer, write_layer,
    write_tuzdik_layer, Header, RulesetTag, TablebaseError, TuzdikHeader, FORMAT_VERSION,
    TUZDIK_FORMAT_VERSION, TUZDIK_FORMAT_VERSION_SYMMETRIC,
};
pub use probe::{LoadMode, Probe};
pub use solve::solve_layer;
