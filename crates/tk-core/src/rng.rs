//! SplitMix64, the small deterministic mixing step shared by every
//! pseudo-random generator in the workspace.
//!
//! This used to be copied into [`zobrist`](crate::zobrist) (as a private
//! `const fn`, needed to build [`crate::zobrist::ZOBRIST`] at compile time),
//! `tk-agents`, `tk-eval`'s tests, and two `tk-tablebase`/`tk-tools` test
//! binaries. It now lives here once; [`zobrist`](crate::zobrist) still needs
//! it as a `const fn` to keep building its tables at compile time, which is
//! why this stays `const` rather than becoming a plain `fn`.

/// One step of SplitMix64: advances `*state` by the golden-ratio increment
/// and returns the mixed output word.
///
/// Not cryptographically secure, and not meant to be: it only has to be
/// fast, deterministic and reasonably well distributed. Changing this
/// function changes every sequence derived from it (Zobrist tables, agent
/// randomness, test fixtures), so it is effectively part of several on-disk
/// formats and must not change.
#[must_use]
pub const fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_known_sequence_for_seed_zero() {
        let mut state = 0u64;
        assert_eq!(splitmix64(&mut state), 0xE220_A839_7B1D_CDAF);
        assert_eq!(splitmix64(&mut state), 0x6E78_9E6A_A1B9_65F4);
        assert_eq!(splitmix64(&mut state), 0x06C4_5D18_8009_454F);
    }
}
