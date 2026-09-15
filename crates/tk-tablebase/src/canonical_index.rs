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
//! Scope: this crate indexes Bestemshi only for now
//! ([`tk_core::Ruleset::bestemshi`], no tuzdik). The binomial table below is
//! sized for that ruleset (`s` up to 50, 10 pits); see [`MAX_N`]/[`MAX_K`].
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
/// `n = s + m + 1 <= 50 + 8 + 1 = 59`; `64` leaves a little headroom.
/// Extending this crate to Kozdatu or the full game needs a bigger table
/// *and* a check that the values still fit `u64` (ADR 0014 D2/D6 leave that
/// for later work; the full 9x9 game already does not, per the ADR's own
/// combinatorial estimate).
const MAX_N: usize = 64;

/// Largest binomial table column this module precomputes.
///
/// Bestemshi only ever needs `m + 1 <= (2 * pits_per_side) - 1 = 9`; `12`
/// leaves a little headroom.
const MAX_K: usize = 12;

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
}
