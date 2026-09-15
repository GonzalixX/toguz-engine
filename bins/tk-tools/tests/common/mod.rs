//! Shared helpers between `tablebase_layer_consistency.rs` and
//! `tablebase_cross_check.rs`: position reconstruction from a canonical
//! tablebase index and the non-trivial `kazan_blanco` band both tests
//! sample from (ADR 0014, 2026-09-15 addendum).
//!
//! Not an integration test binary itself -- Cargo only treats files placed
//! directly under `tests/` as separate test targets, so a `tests/<name>/`
//! subdirectory is invisible to it and must be pulled in explicitly with
//! `mod common;` from each file that needs it. This is the standard Cargo
//! pattern for sharing code between integration test binaries (previously
//! this logic was copy-pasted into each file separately; a bug-hunter
//! review flagged that as a maintenance hazard once one of the two files
//! started depending on it more heavily than the other).

use std::path::PathBuf;

use tk_core::{Position, Ruleset};
use tk_tablebase::decode;

/// `cargo test` runs this binary with the package's own manifest directory
/// as the working directory (`bins/tk-tools`), not the workspace root where
/// `bins/tk-tbgen` actually writes `experiments/tablebases/` -- resolve
/// relative to `CARGO_MANIFEST_DIR` instead of trusting the process cwd.
pub fn tablebases_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../experiments/tablebases")
}

/// The inclusive range of `kazan_blanco` values for which the position `s`
/// stones in play is genuinely non-trivial: neither kazan has already
/// crossed [`Ruleset::win_threshold`] (a split outside this range is not a
/// real sub-graph the game can reach without already being decided).
///
/// `captured = total_stones - s` is split between the two kazans, so the
/// non-trivial band is `kazan_blanco` in
/// `[captured - (threshold - 1), threshold - 1]`, clamped to `0..=captured`.
/// For Bestemshi (`total_stones = 50`, `threshold = 26`) this band is a
/// single point at `s = 0` (`{25}`) and widens by one `kazan_blanco` on each
/// side as `s` grows -- 7 wide at `s = 6` (`{19..=25}`), which is exactly
/// the shape the 2026-09-15 addendum's per-`kazan_blanco` sub-graphs are
/// keyed by (`docs/tablebase-format.md`).
pub fn non_trivial_kazan_blanco_range(rs: &Ruleset, s: u32) -> (u16, u16) {
    let captured = rs.total_stones() - s as u16;
    let threshold = rs.win_threshold();
    let lo = captured.saturating_sub(threshold - 1);
    let hi = captured.min(threshold - 1);
    debug_assert!(
        lo <= hi,
        "layer s={s} has no non-trivial kazan_blanco split at all"
    );
    (lo, hi)
}

/// Builds the exact [`Position`] a tablebase entry `(s, kazan_blanco, idx)`
/// was computed for, the same way `tk-tablebase::solve`'s own
/// `build_position` does.
pub fn build_position(rs: &Ruleset, idx: usize, s: u32, kazan_blanco: u16) -> Position {
    let (hoyos, side) = decode(idx, s, rs.pits_per_side);
    let total = rs.total_stones();
    let kazan_negro = total - s as u16 - kazan_blanco;
    let kazan = [kazan_blanco as u8, kazan_negro as u8];
    Position::from_parts(rs, &hoyos[..rs.total_pits()], kazan, [0, 0], side, 0)
}
