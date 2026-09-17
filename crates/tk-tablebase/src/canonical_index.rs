//! Canonical, bijective index over board compositions (ADR 0014 D2, D5).
//!
//! A tablebase layer holds every position with exactly `s` stones in play.
//! Ignoring the kazans (ADR 0014 D2 splits the score from the position), a
//! position inside a layer is a *composition* of `s` indistinguishable
//! stones into `2 * pits_per_side` distinguishable pits — each pit holding
//! `0..=s` stones — crossed with the side to move. This module assigns every
//! such composition a dense `usize` index with no gaps, using the standard
//! "stars and bars" bijection between compositions and combinations plus the
//! hockey-stick identity, so both directions cost `O(pits)` table lookups
//! instead of enumerating the whole layer.
//!
//! Scope: [`index`]/[`decode`]/[`layer_len`] stay Bestemshi-only
//! ([`tk_core::Ruleset::bestemshi`], no tuzdik) -- the binomial table below is
//! sized for that ruleset, see [`MAX_N`]/[`MAX_K`]. [`TuzdikKey`],
//! [`valid_tuzdik_keys`], [`tuzdik_key_count`], [`tuzdik_key_index`] and
//! [`layer_len_for_ruleset`] extend the *measurement* side of this module to
//! rulesets with a tuzdik (Kozdatu, the full game; ADR 0014, 2026-09-15
//! addendum "`TuzdikKey` no trivial"), so the binomial table is sized a
//! little further to cover Kozdatu's small layers too, and further still
//! (Fase 6 Paso 3a) to cover the full game's (kazakh/kyrgyz) small layers,
//! `s = 0..=47` -- see the same two constants for the exact reasoning.
//! Generation for tuzdik-enabled rulesets (a three-level file layout,
//! `solve_layer` taking the extra dimension) is not implemented yet; this
//! module only supports measuring how big those layers would be.
//!
//! # The maths
//!
//! Fix `s` stones and `k` pits still to be filled, and let `x` be the value
//! chosen for the next pit. The number of compositions of the *remaining*
//! `s - v` stones into the other `k - 1` pits, for a fixed `v`, is the
//! stars-and-bars count `C((s - v) + (k - 2), k - 2)`. Summing that over
//! every `v` strictly below `x` gives how many compositions come *before*
//! the ones starting with `x` in the enumeration this module fixes (first
//! pit varies slowest). Naively that sum has `x` terms; the hockey-stick
//! identity `sum_{i=m}^{n} C(i, m) = C(n + 1, m + 1)` turns it into a
//! difference of two binomial coefficients:
//!
//! ```text
//! sum_{v=0}^{x-1} C((s - v) + m, m) = C(s + m + 1, m + 1) - C(s - x + m + 1, m + 1)
//! ```
//!
//! with `m = k - 2` (the loop substitutes `u = s - v` and applies the
//! identity to the resulting increasing range). [`index`] accumulates this
//! term for every pit; [`decode`] inverts it pit by pit with a binary search
//! on the same closed form (the running count is monotonic in `x`).

use std::sync::OnceLock;

use tk_core::{Color, MAX_PITS};

/// Largest binomial table row this module precomputes.
///
/// Bestemshi (`s` up to 50, `2 * pits_per_side = 10`) only ever needs
/// `n = s + m + 1 <= 50 + 8 + 1 = 59`. Kozdatu's tuzdik-key layers ([`TuzdikKey`],
/// [`layer_len_for_ruleset`]) need at most `2 * 7 = 14` free pits (the "no
/// tuzdik created yet" key, which excludes nothing), i.e. `m = 14 - 2 = 12` in
/// this module's `m = pits - 2` notation, so measuring layers
/// up to `s = 50` there -- the same range Bestemshi's own tablebase already
/// covers, comfortably past the `s` of 20-25 the current measuring round
/// needs -- needs `n <= 50 + 12 + 1 = 63`.
///
/// The full game (kazakh/kyrgyz, `pits_per_side = 9`, `18` total pits) needs
/// at most `2 * 9 = 18` free pits (again the "no tuzdik created yet" key),
/// i.e. `m = 16`, so `n = s + 17`. Keeping `MAX_N = 64` unchanged (Fase 6
/// Paso 3a) caps that key's `s` at `64 - 17 = 47`: layers `s = 0..=47` of
/// kazakh/kyrgyz are representable with this table, layers beyond that
/// report `None` (see [`binomial`]), a real limit of the precomputed table
/// rather than the earlier bug where *every* layer, including `s = 0`,
/// wrongly reported `None` because [`MAX_K`] alone was too small (`15`
/// instead of the `17` the full game's widest key needs). `s <= 47` is
/// already past where a real generator's RAM/disk budget gives up for
/// kazakh/kyrgyz (`bins/tk-tools`' `tablebase-stats`), so raising `MAX_N`
/// further is not useful yet; doing so later needs its own overflow check,
/// same as [`MAX_K`]'s doc comment works out for the column dimension.
const MAX_N: usize = 64;

/// Largest binomial table column this module precomputes.
///
/// Bestemshi only ever needs `m + 1 <= (2 * pits_per_side) - 1 = 9`. Kozdatu
/// needs the "no tuzdik created yet" key's `2 * 7 = 14` free pits, i.e.
/// `m + 1 <= 14 - 1 = 13` (both in the per-pit recursion and in
/// `composition_count`'s own `pits - 1`, ADR 0014 2026-09-15 addendum).
///
/// The full game (kazakh/kyrgyz, `pits_per_side = 9`) needs the same "no
/// tuzdik created yet" key's `2 * 9 = 18` free pits, i.e. `m + 1 <= 18 - 1 =
/// 17` -- this is what Fase 6 Paso 3a raises `MAX_K` to, from the `15` that
/// left every kazakh/kyrgyz layer (including `s = 0`, a single position)
/// unrepresentable, since `composition_count`'s `pits - 1 = 17` always
/// overran the old column limit regardless of `s`. `17` leaves no headroom
/// past the full game's own widest key, but the largest coefficient the
/// table stores at that column count, with [`MAX_N`] left at `64`
/// (`C(64, 17) = 1_379_370_175_283_520 ≈ 1.379e15`), is still four orders of
/// magnitude below `u64::MAX` (`≈ 1.845e19`), so raising the column count
/// this far does not risk an overflow while building the table.
const MAX_K: usize = 17;

/// Precomputed Pascal's triangle, rows `0..=MAX_N`, columns `0..=MAX_K`.
fn binomial_table() -> &'static [[u64; MAX_K + 1]; MAX_N + 1] {
    static TABLE: OnceLock<[[u64; MAX_K + 1]; MAX_N + 1]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [[0u64; MAX_K + 1]; MAX_N + 1];
        for n in 0..=MAX_N {
            table[n][0] = 1;
            for k in 1..=MAX_K.min(n) {
                table[n][k] = if k == n {
                    1
                } else {
                    table[n - 1][k - 1] + table[n - 1][k]
                };
            }
        }
        table
    })
}

/// Binomial coefficient `C(n, k)`, `0` when `k > n`.
///
/// Returns `None` when `n > MAX_N` or `k > MAX_K`: the precomputed table
/// does not cover the coefficient, and (per ADR 0014 D2/D6, see the module
/// docs) some real rulesets need coefficients that would not even fit `u64`
/// once large enough (e.g. the full 9x9 game). Callers that stay within
/// Bestemshi-sized layers, as documented at the top of this module, can
/// treat a `None` here as an internal-consistency bug; callers computing a
/// combinatorial bound for an arbitrary ruleset (e.g. a future
/// `tablebase-stats` tool) should surface it as "out of representable
/// range" instead of panicking.
fn binomial(n: u64, k: u64) -> Option<u64> {
    if k > n {
        return Some(0);
    }
    if n as usize > MAX_N || k as usize > MAX_K {
        return None;
    }
    Some(binomial_table()[n as usize][k as usize])
}

/// Number of compositions of `s` stones into `pits` non-negative parts:
/// `C(s + pits - 1, pits - 1)`. `None` if that coefficient is out of
/// [`binomial`]'s representable range.
fn composition_count(pits: u64, s: u64) -> Option<u64> {
    debug_assert!(pits > 0, "a layer needs at least one pit");
    binomial(s + pits - 1, pits - 1)
}

/// Message for the `binomial` calls in [`composition_index`]/
/// [`composition_decode`]: both are only ever exercised through [`index`]/
/// [`decode`] within this module's documented scope (Bestemshi-sized
/// layers), so a `None` here means a caller stepped outside that scope, not
/// a coefficient this crate can meaningfully recover from.
const OUT_OF_RANGE_MSG: &str =
    "binomial coefficient out of range for a Bestemshi-sized layer (see module scope docs)";

/// Encodes a composition (no turn) into `0..composition_count(hoyos.len(), s)`.
fn composition_index(hoyos: &[u8]) -> u64 {
    let mut s: u64 = hoyos.iter().map(|&x| u64::from(x)).sum();
    let mut remaining_pits = hoyos.len() as u64;
    let mut idx = 0u64;
    for &pit in hoyos {
        let x = u64::from(pit);
        if remaining_pits > 1 {
            let m = remaining_pits - 2;
            let total = binomial(s + m + 1, m + 1).expect(OUT_OF_RANGE_MSG);
            let below = binomial(s - x + m + 1, m + 1).expect(OUT_OF_RANGE_MSG);
            idx += total - below;
            s -= x;
            remaining_pits -= 1;
        } else {
            debug_assert_eq!(x, s, "the last pit must absorb every remaining stone");
        }
    }
    idx
}

/// Inverse of [`composition_index`]: recovers the first `pits` entries of a
/// composition of `s` stones from a composition index. Trailing entries of
/// the returned array (beyond `pits`) stay zero, matching how
/// [`tk_core::Position`] pads unused pits.
fn composition_decode(mut idx: u64, mut s: u64, pits: usize) -> [u8; MAX_PITS] {
    let mut hoyos = [0u8; MAX_PITS];
    let mut remaining_pits = pits as u64;
    for slot in hoyos.iter_mut().take(pits) {
        if remaining_pits > 1 {
            let m = remaining_pits - 2;
            let total = binomial(s + m + 1, m + 1).expect(OUT_OF_RANGE_MSG);
            let below = |x: u64| total - binomial(s - x + m + 1, m + 1).expect(OUT_OF_RANGE_MSG);
            // Largest x with below(x) <= idx; below is non-decreasing in x.
            let mut lo = 0u64;
            let mut hi = s;
            while lo < hi {
                let mid = lo + (hi - lo).div_ceil(2);
                if below(mid) <= idx {
                    lo = mid;
                } else {
                    hi = mid - 1;
                }
            }
            idx -= below(lo);
            s -= lo;
            remaining_pits -= 1;
            *slot = lo as u8;
        } else {
            *slot = s as u8;
        }
    }
    hoyos
}

/// Total number of canonical indices in the layer of `s` stones over
/// `2 * pits_per_side` pits, both sides to move.
///
/// `None` if the underlying binomial coefficient is out of
/// [`binomial`]'s representable range (outside what the precomputed table
/// covers, or too large to fit `u64` once doubled for the turn) — e.g. for
/// rulesets and stone counts beyond Bestemshi. Callers that only need to
/// measure a layer (such as a future `tablebase-stats` tool) should report
/// that as "cannot be computed" rather than panicking; [`index`]/[`decode`]
/// stay infallible because they are documented as Bestemshi-scoped only.
#[must_use]
pub fn layer_len(pits_per_side: u8, s: u32) -> Option<u64> {
    let pits = 2 * u64::from(pits_per_side);
    composition_count(pits, u64::from(s))?.checked_mul(2)
}

/// A tuzdik configuration, one more (independent, ADR 0014 2026-09-15
/// addendum) factor a canonical index could carry alongside `kazan_blanco`.
///
/// `.0` is the pit white's tuzdik occupies in the *black* row
/// (`1..=pits_per_side`, matching [`tk_core::Position::tuzdik`]'s own
/// convention), or `None` if white has not created one yet; `.1` is the
/// analogous field for black's tuzdik in the white row. A tuzdik pit is
/// never a free pit in the composition: every stone landing there moves
/// straight to its owner's kazan the instant it lands
/// (`tk_core::Ruleset::tuzdik_captures_on_creation`, D2), so the pit is
/// excluded from the composition outright rather than pinned to zero within
/// it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TuzdikKey(pub Option<u8>, pub Option<u8>);

impl TuzdikKey {
    /// Number of pits this key excludes from the composition: `0`, `1`, or
    /// `2`, one per side that has already created its tuzdik.
    #[must_use]
    fn excluded_pits(self) -> u64 {
        u64::from(self.0.is_some()) + u64::from(self.1.is_some())
    }
}

/// Every [`TuzdikKey`] a `Ruleset` allows, in the order [`tuzdik_key_index`]
/// numbers them (ADR 0014, 2026-09-15 addendum "`TuzdikKey` no trivial").
///
/// When `!rs.tuzdik_enabled` (Bestemshi), there is exactly one key,
/// `TuzdikKey(None, None)`, standing in for "no tuzdik in this ruleset at
/// all". When `rs.tuzdik_enabled`, this enumerates `tw` over `None,
/// Some(1), ..., Some(pits_per_side)` and, for each one, `tb` over the same
/// range (`tw` varies slower), applying exactly the same restrictions
/// `Position::from_parts`/TK-FEN already validate
/// (`crates/tk-core/src/notation.rs`), not a new rule: `tw == Some(P)` or
/// `tb == Some(P)` is dropped when `rs.forbid_last_pit_tuzdik`, and `tw ==
/// tb` (both `Some`, same numeric pit) is dropped when
/// `rs.forbid_symmetric_tuzdik`.
#[must_use]
pub fn valid_tuzdik_keys(rs: &tk_core::Ruleset) -> Vec<TuzdikKey> {
    if !rs.tuzdik_enabled {
        return vec![TuzdikKey(None, None)];
    }
    let pits_per_side = rs.pits_per_side;
    let candidates: Vec<Option<u8>> = std::iter::once(None)
        .chain((1..=pits_per_side).map(Some))
        .collect();
    let mut keys = Vec::with_capacity(candidates.len() * candidates.len());
    for &tw in &candidates {
        for &tb in &candidates {
            if rs.forbid_last_pit_tuzdik && (tw == Some(pits_per_side) || tb == Some(pits_per_side))
            {
                continue;
            }
            if rs.forbid_symmetric_tuzdik {
                if let (Some(a), Some(b)) = (tw, tb) {
                    if a == b {
                        continue;
                    }
                }
            }
            keys.push(TuzdikKey(tw, tb));
        }
    }
    keys
}

/// Number of [`TuzdikKey`]s [`valid_tuzdik_keys`] returns for `rs`.
#[must_use]
pub fn tuzdik_key_count(rs: &tk_core::Ruleset) -> usize {
    valid_tuzdik_keys(rs).len()
}

/// Ordinal position of `key` within [`valid_tuzdik_keys`]`(rs)`, or `None`
/// if `key` is not valid for `rs`.
#[must_use]
pub fn tuzdik_key_index(rs: &tk_core::Ruleset, key: TuzdikKey) -> Option<usize> {
    valid_tuzdik_keys(rs).iter().position(|&k| k == key)
}

/// Total number of canonical indices in the layer of `s` stones in play for
/// an arbitrary `Ruleset`, tuzdik included (ADR 0014, 2026-09-15 addendum
/// "`TuzdikKey` no trivial"): the sum, over every [`valid_tuzdik_keys`]`(rs)`
/// entry, of that key's own sub-layer size (`2 * pits_per_side -
/// excluded_pits` free pits, both turns).
///
/// For `!rs.tuzdik_enabled` this has exactly one term and reduces to the
/// same formula [`layer_len`] already computes; unlike [`layer_len`] this
/// also works when `rs.tuzdik_enabled`, where [`layer_len`]'s
/// `composition_count(2 * pits_per_side, s) * 2` formula would overcount (it
/// does not exclude any tuzdik pit from the composition).
///
/// `None` if any term's underlying binomial coefficient is out of
/// [`binomial`]'s representable range, or if the running sum overflows
/// `u64` -- same "cannot be measured, not a bug" contract as [`layer_len`].
#[must_use]
pub fn layer_len_for_ruleset(rs: &tk_core::Ruleset, s: u32) -> Option<u64> {
    debug_assert!(
        !rs.tuzdik_enabled || rs.tuzdik_captures_on_creation,
        "layer_len_for_ruleset assumes tuzdik_captures_on_creation: with it \
         false, stones stuck forever inside a non-capturing tuzdik are not \
         excluded from the board total the way this formula assumes \
         (rules.rs's atsyrau-credit convention), so both the excluded-pit \
         count and `s` itself stop matching a real reachable position"
    );
    let total_pits = 2 * u64::from(rs.pits_per_side);
    let mut total = 0u64;
    for key in valid_tuzdik_keys(rs) {
        let free_pits = total_pits.checked_sub(key.excluded_pits())?;
        let per_turn = composition_count(free_pits, u64::from(s))?;
        let per_key = per_turn.checked_mul(2)?;
        total = total.checked_add(per_key)?;
    }
    Some(total)
}

/// Absolute pit indices ([`tk_core::Position::pits`] order) that `key`
/// excludes from the composition, `(white's, black's)`: `TuzdikKey.0` sits
/// in the black row at `pits_per_side + tw - 1`, `TuzdikKey.1` sits in the
/// white row at `tb - 1` ([`tk_core::Position::tuzdik_index`]'s own
/// convention). The two can never collide (they live in different rows,
/// for any `pits_per_side >= 1`).
fn excluded_abs_pits(key: TuzdikKey, pits_per_side: u8) -> (Option<usize>, Option<usize>) {
    let white_excluded = key.0.map(|k| pits_per_side as usize + k as usize - 1);
    let black_excluded = key.1.map(|k| k as usize - 1);
    (white_excluded, black_excluded)
}

/// Absolute pit indices that stay free (not a tuzdik) for `key` on a
/// `pits_per_side`-sized board, ascending order, and how many of them there
/// are (`2 * pits_per_side - key.excluded_pits()`). No heap allocation: the
/// result is padded with trailing zeroes past its own length, same
/// convention as [`composition_decode`]'s `[u8; MAX_PITS]`.
fn free_pit_positions(key: TuzdikKey, pits_per_side: u8) -> ([usize; MAX_PITS], usize) {
    let (white_excluded, black_excluded) = excluded_abs_pits(key, pits_per_side);
    let total = 2 * pits_per_side as usize;
    let mut out = [0usize; MAX_PITS];
    let mut n = 0;
    for abs in 0..total {
        if Some(abs) == white_excluded || Some(abs) == black_excluded {
            continue;
        }
        out[n] = abs;
        n += 1;
    }
    (out, n)
}

/// Number of canonical indices in the `key` sub-layer of `s` stones, both
/// turns (ADR 0014, 2026-09-15 addendum "`TuzdikKey` no trivial"): the same
/// per-key term [`layer_len_for_ruleset`] sums over every key and
/// [`max_tuzdik_key_layer_len`] takes the max of, exposed on its own (Fase 6
/// Paso 3) for [`crate::solve_layer`] and `bins/tk-tbgen` to size and index
/// *one* sub-graph's file -- the tuzdik-aware counterpart of [`layer_len`],
/// which only ever sizes the single, `!tuzdik_enabled` sub-graph a ruleset
/// like Bestemshi has.
///
/// `None` under the same conditions as [`layer_len_for_ruleset`].
#[must_use]
pub fn layer_len_for_tuzdik_key(pits_per_side: u8, s: u32, key: TuzdikKey) -> Option<u64> {
    let (_, free_pits) = free_pit_positions(key, pits_per_side);
    composition_count(free_pits as u64, u64::from(s))?.checked_mul(2)
}

/// Canonical index of a position within one [`TuzdikKey`] sub-layer (ADR
/// 0014, 2026-09-15 addendum "`TuzdikKey` no trivial"): like [`index`], but
/// a tuzdik pit is never a free composition variable -- it always holds
/// zero stones (`tk_core::Ruleset::tuzdik_captures_on_creation`), so it is
/// projected out of `hoyos` before delegating to the same composition
/// arithmetic [`index`] itself uses, instead of being encoded as a pinned
/// zero within it.
///
/// `hoyos` is the full `2 * pits_per_side`-pit board, absolute sowing order
/// (same shape [`index`] takes); the pits `key` excludes must already be
/// zero, same as any real [`tk_core::Position`] with that tuzdik state
/// (debug-checked).
///
/// # Panics (debug only)
///
/// Debug-asserts `hoyos.len() == 2 * pits_per_side` and that both pits `key`
/// excludes (if any) are actually zero in `hoyos`.
#[must_use]
pub fn index_with_tuzdik_key(
    hoyos: &[u8],
    turno: Color,
    key: TuzdikKey,
    pits_per_side: u8,
) -> usize {
    debug_assert_eq!(hoyos.len(), 2 * pits_per_side as usize);
    let (white_excluded, black_excluded) = excluded_abs_pits(key, pits_per_side);
    if let Some(w) = white_excluded {
        debug_assert_eq!(hoyos[w], 0, "a tuzdik pit must never hold stones");
    }
    if let Some(b) = black_excluded {
        debug_assert_eq!(hoyos[b], 0, "a tuzdik pit must never hold stones");
    }
    let (positions, n) = free_pit_positions(key, pits_per_side);
    let mut free = [0u8; MAX_PITS];
    for i in 0..n {
        free[i] = hoyos[positions[i]];
    }
    let composition = composition_index(&free[..n]);
    (composition * 2 + turno.index() as u64) as usize
}

/// Inverse of [`index_with_tuzdik_key`]: the full `2 * pits_per_side`-pit
/// board (tuzdik pits included, always zero) and the side to move.
#[must_use]
pub fn decode_with_tuzdik_key(
    index: usize,
    s: u32,
    key: TuzdikKey,
    pits_per_side: u8,
) -> ([u8; MAX_PITS], Color) {
    let (positions, n) = free_pit_positions(key, pits_per_side);
    let idx = index as u64;
    let turn = if idx.is_multiple_of(2) {
        Color::White
    } else {
        Color::Black
    };
    let free = composition_decode(idx / 2, u64::from(s), n);
    let mut hoyos = [0u8; MAX_PITS];
    for i in 0..n {
        hoyos[positions[i]] = free[i];
    }
    (hoyos, turn)
}

/// Size of the single largest [`TuzdikKey`] sub-layer of layer `s` (both
/// turns), i.e. `max` over [`valid_tuzdik_keys`]`(rs)` of that key's own
/// `composition_count(2 * pits_per_side - excluded_pits, s) * 2` term --
/// the same per-key term [`layer_len_for_ruleset`] sums over every key,
/// without summing.
///
/// This is what a generator that treats each `(kazan_blanco, TuzdikKey)`
/// pair as its own independent fixed-point sub-problem (ADR 0014, 2026-09-15
/// addendum "`TuzdikKey` no trivial") actually holds in memory for *one*
/// active sub-graph at a time -- [`layer_len_for_ruleset`]'s total is the sum
/// across every key, which overstates the size of any single in-progress
/// sub-graph once more than one key exists (any `rs.tuzdik_enabled`
/// ruleset). Callers estimating peak RAM for such a generator (e.g.
/// `bins/tk-tools`' `tablebase-stats`) should multiply *this* value, not
/// [`layer_len_for_ruleset`]'s, by the per-entry cost of the in-memory
/// fixed-point graph.
///
/// `None` under the same conditions as [`layer_len_for_ruleset`]: an
/// out-of-range binomial coefficient for some key, or `rs.pits_per_side ==
/// 0`. Vacuously well-defined for `!rs.tuzdik_enabled`, where there is
/// exactly one key and this equals [`layer_len_for_ruleset`].
#[must_use]
pub fn max_tuzdik_key_layer_len(rs: &tk_core::Ruleset, s: u32) -> Option<u64> {
    let total_pits = 2 * u64::from(rs.pits_per_side);
    let mut max_len = 0u64;
    for key in valid_tuzdik_keys(rs) {
        let free_pits = total_pits.checked_sub(key.excluded_pits())?;
        let per_turn = composition_count(free_pits, u64::from(s))?;
        let per_key = per_turn.checked_mul(2)?;
        max_len = max_len.max(per_key);
    }
    Some(max_len)
}

/// Mirrors a board across the row boundary: white's row (absolute pits
/// `0..pits_per_side`) swaps with black's row (`pits_per_side..2 *
/// pits_per_side`), each side keeping its own internal pit order (ADR 0014,
/// 2026-09-17 addendum "simetría de turno"). This is *not* a symmetry within
/// a single row (module docs at the top of this file: sowing always advances
/// in a fixed direction, so reversing a row's own pit order would change the
/// rule, not give an equivalent position) -- only the two rows trade places.
///
/// `hoyos` must have exactly `2 * pits_per_side` entries (debug-checked); the
/// result is padded with trailing zeroes past that length, same convention as
/// [`decode`]'s `[u8; MAX_PITS]`. An involution: applying this twice returns
/// the original board (`mirror_hoyos_is_its_own_inverse` below).
#[must_use]
pub fn mirror_hoyos(hoyos: &[u8], pits_per_side: u8) -> [u8; MAX_PITS] {
    let p = pits_per_side as usize;
    debug_assert_eq!(
        hoyos.len(),
        2 * p,
        "hoyos must be 2 * pits_per_side entries"
    );
    let mut out = [0u8; MAX_PITS];
    out[..p].copy_from_slice(&hoyos[p..2 * p]);
    out[p..2 * p].copy_from_slice(&hoyos[..p]);
    out
}

/// Mirrors a [`TuzdikKey`] across the same row swap [`mirror_hoyos`] applies
/// to the board: white's tuzdik pit (which lives in black's row) becomes
/// black's tuzdik pit (now living in what was black's row and is, after the
/// swap, the new white's row), and vice versa -- `TuzdikKey(tw, tb) ->
/// TuzdikKey(tb, tw)` (ADR 0014, 2026-09-17 addendum). An involution, same as
/// [`mirror_hoyos`].
#[must_use]
pub fn mirror_tuzdik_key(key: TuzdikKey) -> TuzdikKey {
    TuzdikKey(key.1, key.0)
}

/// Number of entries the turn-symmetric on-disk layout stores for one
/// `(kazan_blanco, tuzdik_key)` sub-graph: exactly half of
/// [`layer_len_for_tuzdik_key`] -- the "white to move" half (ADR 0014,
/// 2026-09-17 addendum "simetría de turno"). A position with black to move is
/// answered by mirroring the query to its white-to-move equivalent in the
/// *mirror* sub-graph (`crate::probe`'s own doc comments work through this),
/// never stored twice.
///
/// `None` under the same conditions as [`layer_len_for_tuzdik_key`].
#[must_use]
pub fn layer_len_for_tuzdik_key_symmetric(
    pits_per_side: u8,
    s: u32,
    key: TuzdikKey,
) -> Option<u64> {
    layer_len_for_tuzdik_key(pits_per_side, s, key).map(|n| n / 2)
}

/// Canonical index of a position inside its layer (ADR 0014 D2, D5).
///
/// `hoyos` is the board in absolute sowing order, `2 * pits_per_side`
/// entries, own kazans excluded (D2: the clave never includes captured
/// stones). The result is bijective with `decode`, dense over
/// `0..layer_len(hoyos.len() as u8 / 2, sum(hoyos))`.
///
/// # Panics (debug only)
///
/// Debug-asserts that `hoyos` has a positive, even length within what the
/// module's binomial table supports (Bestemshi-sized layers).
#[must_use]
pub fn index(hoyos: &[u8], turno: Color) -> usize {
    debug_assert!(
        !hoyos.is_empty() && hoyos.len().is_multiple_of(2),
        "hoyos must be 2 * pits_per_side entries"
    );
    let composition = composition_index(hoyos);
    (composition * 2 + turno.index() as u64) as usize
}

/// Inverse of [`index`]: the pit contents (padded to [`MAX_PITS`] with
/// trailing zeroes) and the side to move for a canonical index.
///
/// # Panics (debug only)
///
/// Debug-asserts that `2 * pits_per_side` fits in [`MAX_PITS`]; a larger
/// value would silently truncate the board instead of failing loudly.
#[must_use]
pub fn decode(index: usize, s: u32, pits_per_side: u8) -> ([u8; MAX_PITS], Color) {
    debug_assert!(
        2 * pits_per_side as usize <= MAX_PITS,
        "pits_per_side {pits_per_side} does not fit MAX_PITS {MAX_PITS}"
    );
    let idx = index as u64;
    let turn = if idx.is_multiple_of(2) {
        Color::White
    } else {
        Color::Black
    };
    let hoyos = composition_decode(idx / 2, u64::from(s), 2 * pits_per_side as usize);
    (hoyos, turn)
}

/// Canonical index of a position across *every* `kazan_blanco` sub-graph of
/// a layer (ADR 0014, 2026-09-15 addendum): `kazan_blanco * layer_len(pits,
/// s) + index(hoyos, turno)`. The composition/turn formula itself
/// ([`index`]/[`decode`]) is untouched -- `kazan_blanco` is simply
/// prepended as one more, more significant factor.
///
/// `tk-tablebase` does not lay any single on-disk file out this way: each
/// `kazan_blanco` sub-graph of a layer gets its own file (one independent
/// fixed-point problem per [`crate::solve_layer`] call, ADR 0014 2026-09-15
/// addendum, "la solución real es más simple"). This gives every position of
/// a whole layer `s` -- across every `kazan_blanco` it could have -- a
/// single dense address anyway, which is useful for cross-checking and
/// tooling that reasons about a layer as a whole without re-deriving the
/// split by hand.
///
/// # Panics
///
/// Panics unconditionally (including in release builds, unlike [`index`]'s
/// debug-only assertions) if `layer_len(pits_per_side, s)` is `None`, i.e.
/// if this composition's `s` falls outside what this module's binomial
/// table covers (Bestemshi-sized layers only, see module docs). Also
/// debug-asserts the same preconditions on `hoyos` as [`index`].
#[must_use]
pub fn index_with_kazan_blanco(kazan_blanco: u16, hoyos: &[u8], turno: Color) -> u64 {
    let s: u32 = hoyos.iter().map(|&x| u32::from(x)).sum();
    let pits_per_side = (hoyos.len() / 2) as u8;
    let base = layer_len(pits_per_side, s).expect(OUT_OF_RANGE_MSG);
    u64::from(kazan_blanco) * base + index(hoyos, turno) as u64
}

/// Inverse of [`index_with_kazan_blanco`]: recovers `kazan_blanco` and the
/// same `(hoyos, turno)` pair [`decode`] would return for the composition
/// part.
///
/// # Panics
///
/// Panics unconditionally (including in release builds, unlike [`decode`]'s
/// debug-only assertions) if `layer_len(pits_per_side, s)` is `None`, same
/// as [`index_with_kazan_blanco`]. Also debug-asserts the same
/// preconditions on `pits_per_side` as [`decode`].
#[must_use]
pub fn decode_with_kazan_blanco(
    idx: u64,
    s: u32,
    pits_per_side: u8,
) -> (u16, [u8; MAX_PITS], Color) {
    let base = layer_len(pits_per_side, s).expect(OUT_OF_RANGE_MSG);
    let kazan_blanco = (idx / base) as u16;
    let (hoyos, turno) = decode((idx % base) as usize, s, pits_per_side);
    (kazan_blanco, hoyos, turno)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::rngs::StdRng;
    use rand::{Rng, SeedableRng};
    use std::collections::HashSet;

    /// All compositions of `s` stones into `n` non-negative parts, generated
    /// independently of [`composition_index`]/[`composition_decode`] by
    /// nested enumeration, first pit varies slowest.
    fn compositions(n: usize, s: u32) -> Vec<Vec<u8>> {
        if n == 1 {
            return vec![vec![s as u8]];
        }
        let mut out = Vec::new();
        for x in 0..=s {
            for mut rest in compositions(n - 1, s - x) {
                let mut v = vec![x as u8];
                v.append(&mut rest);
                out.push(v);
            }
        }
        out
    }

    fn padded(c: &[u8]) -> [u8; MAX_PITS] {
        let mut out = [0u8; MAX_PITS];
        out[..c.len()].copy_from_slice(c);
        out
    }

    #[test]
    fn exhaustive_bijection_on_small_layers() {
        // Bestemshi shape: 10 pits (2 * 5). s = 0..=6 keeps the enumeration
        // (a few thousand compositions per s) fast while still exercising
        // every pit position, both turns, and the boundary s = 0.
        let pits_per_side = 5u8;
        let n = 2 * pits_per_side as usize;
        for s in 0..=6u32 {
            let total = layer_len(pits_per_side, s).expect("Bestemshi layers fit u64");
            let mut seen = HashSet::with_capacity(total as usize);
            for c in compositions(n, s) {
                for turno in [Color::White, Color::Black] {
                    let idx = index(&c, turno);
                    assert!(
                        (idx as u64) < total,
                        "index {idx} out of range for layer s={s} (len {total})"
                    );
                    assert!(seen.insert(idx), "duplicate index {idx} at s={s}");
                    let (decoded, decoded_turn) = decode(idx, s, pits_per_side);
                    assert_eq!(decoded, padded(&c), "round trip failed at s={s}");
                    assert_eq!(decoded_turn, turno);
                }
            }
            assert_eq!(
                seen.len(),
                total as usize,
                "indices must cover 0..{total} without gaps at s={s}"
            );
        }
    }

    #[test]
    fn random_bijection_on_large_layers() {
        // Bestemshi's largest layer (s = 50, the initial position) has
        // ~1.26e10 compositions (C(59, 9) = 12,565,671,261) per ADR 0014 -
        // far too many to enumerate, so this samples random compositions
        // with a fixed seed instead.
        let pits_per_side = 5u8;
        let n = 2 * pits_per_side as usize;
        let mut rng = StdRng::seed_from_u64(0xC0FF_EE42);
        for _ in 0..2000 {
            let s: u32 = rng.random_range(0..=50);
            // Random composition via random "bar" positions (stars and bars).
            let mut cuts: Vec<u32> = (0..n as u32 - 1).map(|_| rng.random_range(0..=s)).collect();
            cuts.sort_unstable();
            let mut c = Vec::with_capacity(n);
            let mut prev = 0u32;
            for &cut in &cuts {
                c.push((cut - prev) as u8);
                prev = cut;
            }
            c.push((s - prev) as u8);
            debug_assert_eq!(c.iter().map(|&x| u32::from(x)).sum::<u32>(), s);

            let turno = if rng.random_bool(0.5) {
                Color::White
            } else {
                Color::Black
            };
            let idx = index(&c, turno);
            let total = layer_len(pits_per_side, s).expect("Bestemshi layers fit u64");
            assert!((idx as u64) < total);
            let (decoded, decoded_turn) = decode(idx, s, pits_per_side);
            assert_eq!(decoded, padded(&c));
            assert_eq!(decoded_turn, turno);

            // And the other direction: decode a random valid index, re-encode.
            let random_idx = rng.random_range(0..total) as usize;
            let (decoded, decoded_turn) = decode(random_idx, s, pits_per_side);
            assert_eq!(index(&decoded[..n], decoded_turn), random_idx);
        }
    }

    #[test]
    fn layer_len_matches_the_worked_example() {
        // s = 2 stones in 2 pits (pits_per_side = 1): compositions (0,2),
        // (1,1), (2,0) -> 3, times 2 turns = 6. Matches docs/tablebase-format.md.
        assert_eq!(layer_len(1, 2), Some(6));
    }

    #[test]
    fn layer_len_reports_none_out_of_the_binomial_tables_range() {
        // n = s + m + 1 with m = 2 * pits_per_side - 2; pushing pits_per_side
        // and s high enough overruns MAX_N/MAX_K, which must surface as
        // `None` (an out-of-range bound) instead of panicking.
        assert_eq!(layer_len(9, 162), None);
    }

    #[test]
    fn valid_tuzdik_keys_is_a_single_placeholder_key_without_tuzdik() {
        let rs = tk_core::Ruleset::bestemshi();
        assert_eq!(valid_tuzdik_keys(&rs), vec![TuzdikKey(None, None)]);
        assert_eq!(tuzdik_key_count(&rs), 1);
        assert_eq!(tuzdik_key_index(&rs, TuzdikKey(None, None)), Some(0));
        assert_eq!(tuzdik_key_index(&rs, TuzdikKey(Some(1), None)), None);
    }

    #[test]
    fn kozdatu_has_exactly_43_valid_tuzdik_keys() {
        // Hand count, cross-checked independently of the ADR's own number:
        // pits_per_side = 7, both forbid_last_pit_tuzdik and
        // forbid_symmetric_tuzdik on. Candidates for each side are `{None,
        // 1..=7}` (8 values), 64 pairs total. `forbid_last_pit_tuzdik` drops
        // every pair with `tw == Some(7)` (8 pairs) or `tb == Some(7)` (8
        // pairs), counted once for the overlap (`tw == tb == Some(7)`): `64
        // - 8 - 8 + 1 = 49` remain, i.e. both candidates now effectively
        // range over `{None, 1..=6}` (7 values, 49 pairs). Of those,
        // `forbid_symmetric_tuzdik` drops the 6 pairs with `tw == tb ==
        // Some(1..=6)`, leaving `49 - 6 = 43`.
        let rs = tk_core::Ruleset::kozdatu();
        assert!(rs.tuzdik_enabled);
        assert!(rs.forbid_last_pit_tuzdik);
        assert!(rs.forbid_symmetric_tuzdik);
        assert_eq!(rs.pits_per_side, 7);

        let keys = valid_tuzdik_keys(&rs);
        assert_eq!(keys.len(), 43);
        assert_eq!(tuzdik_key_count(&rs), 43);

        // No duplicates, and every key round-trips through its own ordinal.
        let mut seen = HashSet::new();
        for (i, &key) in keys.iter().enumerate() {
            assert!(seen.insert(key), "duplicate key {key:?}");
            assert_eq!(tuzdik_key_index(&rs, key), Some(i));
            assert_ne!(
                key.0,
                Some(7),
                "last pit must be forbidden for white's tuzdik"
            );
            assert_ne!(
                key.1,
                Some(7),
                "last pit must be forbidden for black's tuzdik"
            );
            if let (Some(a), Some(b)) = (key.0, key.1) {
                assert_ne!(a, b, "symmetric tuzdik must be forbidden");
            }
        }

        // A key this ruleset actually forbids is not in the list at all.
        assert_eq!(tuzdik_key_index(&rs, TuzdikKey(Some(7), None)), None);
        assert_eq!(tuzdik_key_index(&rs, TuzdikKey(Some(3), Some(3))), None);
    }

    #[test]
    fn layer_len_for_ruleset_matches_layer_len_without_tuzdik() {
        let rs = tk_core::Ruleset::bestemshi();
        for s in [0u32, 1, 2, 6, 25, 50] {
            assert_eq!(
                layer_len_for_ruleset(&rs, s),
                layer_len(rs.pits_per_side, s),
                "mismatch at s={s}"
            );
        }
    }

    #[test]
    fn layer_len_for_ruleset_sums_over_every_kozdatu_key() {
        let rs = tk_core::Ruleset::kozdatu();
        let s = 4u32;
        let total = layer_len_for_ruleset(&rs, s).expect("small Kozdatu layer fits u64");

        let mut expected = 0u64;
        for key in valid_tuzdik_keys(&rs) {
            let excluded = u64::from(key.0.is_some()) + u64::from(key.1.is_some());
            let free_pits = 2 * u64::from(rs.pits_per_side) - excluded;
            expected += composition_count(free_pits, u64::from(s)).unwrap() * 2;
        }
        assert_eq!(total, expected);
    }

    #[test]
    fn extended_index_with_kazan_blanco_is_bijective_on_small_layers() {
        // Small enough to enumerate exhaustively: pits_per_side = 2 (4 pits),
        // s = 0..=3, kazan_blanco = 0..=5 -- crosses every composition/turn
        // pair already covered by `exhaustive_bijection_on_small_layers`
        // with a range of `kazan_blanco` values, checking both that the
        // extended index has no collisions across that whole cross product
        // and that `decode_with_kazan_blanco` recovers all three factors.
        let pits_per_side = 2u8;
        let n = 2 * pits_per_side as usize;
        let max_kazan_blanco = 5u16;
        for s in 0..=3u32 {
            let mut seen = HashSet::new();
            for kazan_blanco in 0..=max_kazan_blanco {
                for c in compositions(n, s) {
                    for turno in [Color::White, Color::Black] {
                        let idx = index_with_kazan_blanco(kazan_blanco, &c, turno);
                        assert!(
                            seen.insert(idx),
                            "duplicate extended index {idx} at s={s}, kazan_blanco={kazan_blanco}"
                        );
                        let (decoded_kazan, decoded_hoyos, decoded_turn) =
                            decode_with_kazan_blanco(idx, s, pits_per_side);
                        assert_eq!(decoded_kazan, kazan_blanco);
                        assert_eq!(decoded_hoyos, padded(&c));
                        assert_eq!(decoded_turn, turno);
                    }
                }
            }
        }
    }

    #[test]
    fn extended_index_matches_the_kazan_blanco_times_layer_len_formula() {
        // Direct check of the closed form the ADR addendum specifies,
        // independent of the exhaustive bijection test above: for a fixed
        // `kazan_blanco`, every extended index is exactly `kazan_blanco *
        // layer_len(pits_per_side, s)` above the corresponding plain
        // `index`.
        let pits_per_side = 3u8;
        let s = 4u32;
        let base = layer_len(pits_per_side, s).expect("small layer fits u64");
        let hoyos = [1u8, 0, 2, 0, 1, 0];
        for turno in [Color::White, Color::Black] {
            let plain = index(&hoyos, turno) as u64;
            for kazan_blanco in 0..10u16 {
                let extended = index_with_kazan_blanco(kazan_blanco, &hoyos, turno);
                assert_eq!(extended, u64::from(kazan_blanco) * base + plain);
            }
        }
    }

    #[test]
    fn single_pit_compositions_round_trip_at_every_position() {
        // Compositions with every stone in exactly one pit ([s,0,...,0],
        // [0,s,0,...,0], ...) are the extreme corners of the simplex; a
        // random sampler essentially never lands on them, so check them
        // explicitly instead of relying on `random_bijection_on_large_layers`.
        let pits_per_side = 5u8;
        let n = 2 * pits_per_side as usize;
        let s = 50u32;
        let total = layer_len(pits_per_side, s).expect("Bestemshi layers fit u64");

        let mut max_idx = 0usize;
        for pit_with_all_stones in 0..n {
            let mut c = vec![0u8; n];
            c[pit_with_all_stones] = s as u8;

            for turno in [Color::White, Color::Black] {
                let idx = index(&c, turno);
                assert!(
                    (idx as u64) < total,
                    "index {idx} out of range (len {total})"
                );
                let (decoded, decoded_turn) = decode(idx, s, pits_per_side);
                assert_eq!(decoded, padded(&c));
                assert_eq!(decoded_turn, turno);
                max_idx = max_idx.max(idx);
            }
        }

        // The first pit is the most significant digit (module docs: "first
        // pit varies slowest") and compositions are enumerated by ascending
        // pit value, so giving the *first* pit every stone — [s,0,...,0],
        // black to move — is the very last composition in the whole layer,
        // not just among these degenerate ones.
        assert_eq!(max_idx, total as usize - 1);
    }

    /// A small tuzdik-enabled `Ruleset`, distinct from [`tk_core::Ruleset::kozdatu`],
    /// for tests that need to vary `pits_per_side`/the forbid flags cheaply
    /// (Kozdatu itself fixes both at 7/true/true). Every other field is
    /// irrelevant to [`valid_tuzdik_keys`]/[`layer_len_for_ruleset`], so it
    /// borrows them from [`tk_core::Ruleset::kazakh`].
    fn toy_tuzdik_ruleset(
        pits_per_side: u8,
        forbid_last_pit_tuzdik: bool,
        forbid_symmetric_tuzdik: bool,
    ) -> tk_core::Ruleset {
        tk_core::Ruleset {
            pits_per_side,
            forbid_last_pit_tuzdik,
            forbid_symmetric_tuzdik,
            ..tk_core::Ruleset::kazakh()
        }
    }

    /// Independent, literal reimplementation of the key-validity rules
    /// [`valid_tuzdik_keys`] encodes: two nested loops over `0..=pits_per_side`
    /// (`0` standing in for "no tuzdik on that side"), applying the same two
    /// exclusions by hand. Deliberately does not call any production
    /// function from this module — the point is a cross-check against
    /// something written from scratch, not two copies of the same code
    /// agreeing with each other (ADR 0014's addenda record more than one
    /// round of exactly that mistake in this crate).
    fn brute_force_valid_keys(
        pits_per_side: u8,
        forbid_last_pit_tuzdik: bool,
        forbid_symmetric_tuzdik: bool,
    ) -> HashSet<TuzdikKey> {
        let mut keys = HashSet::new();
        for white_raw in 0..=pits_per_side {
            for black_raw in 0..=pits_per_side {
                let white = if white_raw == 0 {
                    None
                } else {
                    Some(white_raw)
                };
                let black = if black_raw == 0 {
                    None
                } else {
                    Some(black_raw)
                };

                if forbid_last_pit_tuzdik
                    && (white == Some(pits_per_side) || black == Some(pits_per_side))
                {
                    continue;
                }
                if forbid_symmetric_tuzdik && white.is_some() && white == black {
                    continue;
                }
                keys.insert(TuzdikKey(white, black));
            }
        }
        keys
    }

    #[test]
    fn valid_tuzdik_keys_matches_an_independent_brute_force_enumeration() {
        for pits_per_side in [2u8, 3, 7] {
            for forbid_last_pit_tuzdik in [false, true] {
                for forbid_symmetric_tuzdik in [false, true] {
                    let rs = toy_tuzdik_ruleset(
                        pits_per_side,
                        forbid_last_pit_tuzdik,
                        forbid_symmetric_tuzdik,
                    );
                    let expected = brute_force_valid_keys(
                        pits_per_side,
                        forbid_last_pit_tuzdik,
                        forbid_symmetric_tuzdik,
                    );
                    let produced = valid_tuzdik_keys(&rs);
                    let actual: HashSet<TuzdikKey> = produced.iter().copied().collect();
                    assert_eq!(
                        actual, expected,
                        "pits_per_side={pits_per_side}, forbid_last_pit_tuzdik={forbid_last_pit_tuzdik}, forbid_symmetric_tuzdik={forbid_symmetric_tuzdik}"
                    );
                    // No duplicates either: the set and the raw Vec must agree in size.
                    assert_eq!(
                        produced.len(),
                        expected.len(),
                        "duplicate keys for pits_per_side={pits_per_side}, forbid_last_pit_tuzdik={forbid_last_pit_tuzdik}, forbid_symmetric_tuzdik={forbid_symmetric_tuzdik}"
                    );
                }
            }
        }
    }

    #[test]
    fn layer_len_for_ruleset_matches_brute_force_composition_enumeration_with_tuzdik() {
        // Toy tuzdik-enabled rulesets small enough to enumerate every
        // composition by hand (via `compositions`, itself independent of
        // `composition_index`/`composition_decode`) instead of trusting the
        // closed-form binomial arithmetic `layer_len_for_ruleset` uses.
        for pits_per_side in [2u8, 3] {
            let max_s = if pits_per_side == 2 { 5u32 } else { 4u32 };
            for forbid_last_pit_tuzdik in [false, true] {
                for forbid_symmetric_tuzdik in [false, true] {
                    let rs = toy_tuzdik_ruleset(
                        pits_per_side,
                        forbid_last_pit_tuzdik,
                        forbid_symmetric_tuzdik,
                    );
                    for s in 0..=max_s {
                        let mut expected = 0u64;
                        for key in valid_tuzdik_keys(&rs) {
                            let excluded = u64::from(key.0.is_some()) + u64::from(key.1.is_some());
                            let free_pits = (2 * u64::from(pits_per_side) - excluded) as usize;
                            expected += compositions(free_pits, s).len() as u64 * 2;
                        }
                        assert_eq!(
                            layer_len_for_ruleset(&rs, s),
                            Some(expected),
                            "pits_per_side={pits_per_side}, forbid_last_pit_tuzdik={forbid_last_pit_tuzdik}, forbid_symmetric_tuzdik={forbid_symmetric_tuzdik}, s={s}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn tuzdik_key_changes_do_not_degrade_bestemshi_or_the_pre_existing_index() {
        // Bestemshi has no tuzdik at all: valid_tuzdik_keys must still stand
        // in with exactly the single placeholder key TuzdikKey(None, None)
        // (see `valid_tuzdik_keys_is_a_single_placeholder_key_without_tuzdik`
        // above for the same assertion in isolation).
        let rs = tk_core::Ruleset::bestemshi();
        assert_eq!(valid_tuzdik_keys(&rs), vec![TuzdikKey(None, None)]);
        assert_eq!(tuzdik_key_count(&rs), 1);

        // Direct smoke check that this round's changes did not touch the
        // pre-existing index/decode/layer_len contract (Bestemshi-only,
        // predates TuzdikKey): same assertions as
        // `layer_len_matches_the_worked_example`,
        // `layer_len_reports_none_out_of_the_binomial_tables_range`, and
        // `layer_len_for_ruleset_matches_layer_len_without_tuzdik`.
        assert_eq!(layer_len(1, 2), Some(6));
        assert_eq!(layer_len(9, 162), None);
        for s in [0u32, 1, 2, 6, 25, 50] {
            assert_eq!(
                layer_len_for_ruleset(&rs, s),
                layer_len(rs.pits_per_side, s),
                "mismatch at s={s}"
            );
        }
    }

    #[test]
    fn layer_len_for_ruleset_covers_small_layers_of_every_ruleset() {
        // Regression test for the Fase 6 Paso 3a bug: with `MAX_K = 15`,
        // `composition_count`'s `pits - 1 = 17` for kazakh/kyrgyz (18 total
        // pits) always overran the binomial table regardless of `s`, so
        // *every* layer of those two rulesets -- including `s = 0`, a single
        // position -- wrongly reported `None`. `layer_len_for_ruleset` must
        // return `Some` for the smallest layers of all four rulesets
        // `tk-tools tablebase-stats` supports.
        for rs in [
            tk_core::Ruleset::bestemshi(),
            tk_core::Ruleset::kozdatu(),
            tk_core::Ruleset::kazakh(),
            tk_core::Ruleset::kyrgyz(),
        ] {
            for s in [0u32, 1, 2] {
                assert!(
                    layer_len_for_ruleset(&rs, s).is_some(),
                    "layer_len_for_ruleset({rs:?}, {s}) must be representable"
                );
            }
        }
    }

    /// Independent reimplementation of [`free_pit_positions`]: for a small
    /// `pits_per_side`, enumerate every absolute pit and decide by hand
    /// whether `key` excludes it, instead of trusting the arithmetic under
    /// test.
    fn brute_force_free_pits(key: TuzdikKey, pits_per_side: u8) -> Vec<usize> {
        let mut out = Vec::new();
        for abs in 0..2 * pits_per_side as usize {
            let is_white_tuzdik = key
                .0
                .is_some_and(|tw| abs == pits_per_side as usize + tw as usize - 1);
            let is_black_tuzdik = key.1.is_some_and(|tb| abs == tb as usize - 1);
            if !is_white_tuzdik && !is_black_tuzdik {
                out.push(abs);
            }
        }
        out
    }

    #[test]
    fn free_pit_positions_matches_a_brute_force_enumeration() {
        let pits_per_side = 4u8;
        for tw in [None, Some(1), Some(3), Some(4)] {
            for tb in [None, Some(1), Some(2), Some(4)] {
                let key = TuzdikKey(tw, tb);
                let expected = brute_force_free_pits(key, pits_per_side);
                let (positions, n) = free_pit_positions(key, pits_per_side);
                assert_eq!(
                    &positions[..n],
                    expected.as_slice(),
                    "key={key:?} pits_per_side={pits_per_side}"
                );
            }
        }
    }

    #[test]
    fn index_with_tuzdik_key_is_a_bijection_and_matches_layer_len_for_tuzdik_key() {
        // pits_per_side = 3 (6 pits), exhaustive over every composition, both
        // turns, and every key a small tuzdik-enabled toy ruleset admits.
        let pits_per_side = 3u8;
        let rs = toy_tuzdik_ruleset(pits_per_side, true, true);
        for s in 0..=3u32 {
            for key in valid_tuzdik_keys(&rs) {
                let (_, n) = free_pit_positions(key, pits_per_side);
                let total = layer_len_for_tuzdik_key(pits_per_side, s, key)
                    .expect("small toy layer fits u64");
                assert_eq!(
                    total,
                    composition_count(n as u64, u64::from(s)).unwrap() * 2,
                    "key={key:?}, s={s}"
                );

                let mut seen = HashSet::with_capacity(total as usize);
                for c in compositions(n, s) {
                    for turno in [Color::White, Color::Black] {
                        // Scatter the free-pit composition into a full board
                        // (tuzdik pits stay zero) before indexing, matching
                        // what a real `Position` would look like.
                        let (positions, _) = free_pit_positions(key, pits_per_side);
                        let mut hoyos = [0u8; MAX_PITS];
                        for (i, &abs) in positions[..n].iter().enumerate() {
                            hoyos[abs] = c[i];
                        }
                        let full = &hoyos[..2 * pits_per_side as usize];

                        let idx = index_with_tuzdik_key(full, turno, key, pits_per_side);
                        assert!(
                            (idx as u64) < total,
                            "index {idx} out of range (len {total})"
                        );
                        assert!(
                            seen.insert(idx),
                            "duplicate index {idx} at key={key:?}, s={s}"
                        );

                        let (decoded, decoded_turn) =
                            decode_with_tuzdik_key(idx, s, key, pits_per_side);
                        assert_eq!(&decoded[..2 * pits_per_side as usize], full);
                        assert_eq!(decoded_turn, turno);
                    }
                }
                assert_eq!(seen.len(), total as usize, "gaps at key={key:?}, s={s}");
            }
        }
    }

    #[test]
    fn tuzdik_key_index_functions_reduce_to_the_plain_ones_without_tuzdik() {
        // TuzdikKey(None, None) on a `!tuzdik_enabled` ruleset must behave
        // exactly like the plain `index`/`decode`/`layer_len` (no pit
        // excluded, no regression on Bestemshi's already-generated layers).
        let rs = tk_core::Ruleset::bestemshi();
        let key = TuzdikKey(None, None);
        for s in [0u32, 1, 2, 6] {
            assert_eq!(
                layer_len_for_tuzdik_key(rs.pits_per_side, s, key),
                layer_len(rs.pits_per_side, s)
            );
        }
        let hoyos = [1u8, 0, 2, 0, 1, 0, 0, 0, 0, 0];
        for turno in [Color::White, Color::Black] {
            assert_eq!(
                index_with_tuzdik_key(&hoyos, turno, key, rs.pits_per_side),
                index(&hoyos, turno)
            );
        }
        let (decoded_plain, turn_plain) = decode(3, 4, rs.pits_per_side);
        let (decoded_key, turn_key) = decode_with_tuzdik_key(3, 4, key, rs.pits_per_side);
        assert_eq!(decoded_plain, decoded_key);
        assert_eq!(turn_plain, turn_key);
    }

    /// Independent, from-scratch reimplementation of [`mirror_hoyos`]: builds
    /// the mirrored board pit by pit instead of trusting the two
    /// `copy_from_slice` calls under test (the pit-by-pit loop is
    /// deliberate, not an oversight -- collapsing it into slice copies would
    /// make this the same implementation as the code under test, not an
    /// independent one).
    #[allow(
        clippy::manual_memcpy,
        reason = "deliberately pit-by-pit, see the doc comment above"
    )]
    fn brute_force_mirror_hoyos(hoyos: &[u8], pits_per_side: u8) -> Vec<u8> {
        let p = pits_per_side as usize;
        let mut out = vec![0u8; 2 * p];
        for i in 0..p {
            out[i] = hoyos[p + i];
            out[p + i] = hoyos[i];
        }
        out
    }

    #[test]
    fn mirror_hoyos_matches_an_independent_brute_force_reimplementation() {
        let pits_per_side = 5u8;
        let n = 2 * pits_per_side as usize;
        let mut rng = StdRng::seed_from_u64(0x5EED_1234);
        for _ in 0..200 {
            let hoyos: Vec<u8> = (0..n).map(|_| rng.random_range(0..=9)).collect();
            let expected = brute_force_mirror_hoyos(&hoyos, pits_per_side);
            let mirrored = mirror_hoyos(&hoyos, pits_per_side);
            assert_eq!(&mirrored[..n], expected.as_slice());
        }
    }

    #[test]
    fn mirror_hoyos_is_its_own_inverse() {
        // The involution property this whole optimisation leans on: applying
        // the mirror twice must always return the original board, for any
        // board, not just symmetric ones.
        let pits_per_side = 5u8;
        let n = 2 * pits_per_side as usize;
        let mut rng = StdRng::seed_from_u64(0xC0DE_9999);
        for _ in 0..200 {
            let hoyos: Vec<u8> = (0..n).map(|_| rng.random_range(0..=9)).collect();
            let once = mirror_hoyos(&hoyos, pits_per_side);
            let twice = mirror_hoyos(&once[..n], pits_per_side);
            assert_eq!(&twice[..n], hoyos.as_slice());
        }
    }

    #[test]
    fn mirror_tuzdik_key_is_its_own_inverse() {
        for tw in [None, Some(1), Some(3), Some(7)] {
            for tb in [None, Some(1), Some(4), Some(7)] {
                let key = TuzdikKey(tw, tb);
                let mirrored = mirror_tuzdik_key(key);
                assert_eq!(mirrored, TuzdikKey(tb, tw));
                assert_eq!(mirror_tuzdik_key(mirrored), key);
            }
        }
    }

    /// **No fixed points, ever (the "Burnside" question this addendum's task
    /// raised, and answers no to).** The full involution this optimisation
    /// relies on is `(hoyos, turno, tuzdik_key, kazan_blanco) -> (mirror_hoyos,
    /// turno.opponent(), mirror_tuzdik_key, total_stones - s - kazan_blanco)`
    /// -- and `turno.opponent()` never equals `turno`, so this involution can
    /// never map any full entry to itself, regardless of whether `hoyos`
    /// happens to be its own mirror or `tuzdik_key`/`kazan_blanco` happen to
    /// be self-mirrored. This test exercises exactly that: even when the
    /// *board* is its own mirror (the one place a naive Burnside-style
    /// argument would look for a fixed point), the full entry still is not
    /// one, because the turn component still flips.
    #[test]
    fn a_self_mirroring_board_is_still_not_a_fixed_point_because_turn_always_flips() {
        use tk_core::Color;

        // A palindromic-under-mirroring board: pits_per_side = 3, white's row
        // and black's row identical, so mirror_hoyos returns the same board.
        let pits_per_side = 3u8;
        let hoyos = [1u8, 2, 3, 1, 2, 3, 0, 0, 0, 0];
        let n = 2 * pits_per_side as usize;
        let mirrored = mirror_hoyos(&hoyos[..n], pits_per_side);
        assert_eq!(
            &mirrored[..n],
            &hoyos[..n],
            "this board must be self-mirroring"
        );

        // Even so, White-to-move here and Black-to-move here decode to
        // different canonical indices (the turn bit differs), so the two are
        // distinct entries -- never the same one, i.e. never a fixed point of
        // the involution.
        let idx_white = index(&hoyos[..n], Color::White);
        let idx_black = index(&hoyos[..n], Color::Black);
        assert_ne!(idx_white, idx_black);

        // And a self-mirroring TuzdikKey (tw == tb) behaves the same way: the
        // key maps to itself, but turn still flips, so the full entry still
        // is not a fixed point.
        let self_mirroring_key = TuzdikKey(Some(2), Some(2));
        assert_eq!(mirror_tuzdik_key(self_mirroring_key), self_mirroring_key);
    }

    #[test]
    fn layer_len_for_tuzdik_key_symmetric_is_exactly_half() {
        let rs = toy_tuzdik_ruleset(3, true, true);
        for s in 0..=3u32 {
            for key in valid_tuzdik_keys(&rs) {
                let full = layer_len_for_tuzdik_key(rs.pits_per_side, s, key).expect("fits");
                let half =
                    layer_len_for_tuzdik_key_symmetric(rs.pits_per_side, s, key).expect("fits");
                assert_eq!(full, half * 2, "key={key:?}, s={s}");
            }
        }
    }
}
