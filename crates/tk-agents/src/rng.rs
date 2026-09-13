//! A small, dependency-free pseudo-random generator (SplitMix64).
//!
//! Agents need reproducible randomness (same seed, same game -> same moves)
//! without pulling in the `rand` crate as a runtime dependency.

/// A SplitMix64 generator.
///
/// Not cryptographically secure, and not meant to be: it only has to be fast,
/// deterministic and reasonably well distributed for tie-breaking and random
/// move choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rng(u64);

/// The SplitMix64 golden-ratio increment.
const GOLDEN_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;

/// One SplitMix64 mixing step, exposed so callers can derive fresh seeds from
/// an existing one (e.g. `mix(spec_seed ^ game_seed)`).
#[must_use]
pub fn mix(x: u64) -> u64 {
    finalize(x.wrapping_add(GOLDEN_GAMMA))
}

/// The SplitMix64 output function applied to a raw state word.
fn finalize(state: u64) -> u64 {
    let mut z = state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Rng {
    /// Creates a generator seeded with `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Rng(seed)
    }

    /// The next pseudo-random `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(GOLDEN_GAMMA);
        finalize(self.0)
    }

    /// A uniform value in `0..n`.
    ///
    /// # Panics
    ///
    /// Panics if `n` is zero.
    pub fn below(&mut self, n: u32) -> u32 {
        assert!(n > 0, "below() requires a positive bound");
        (((self.next_u64() >> 32) * u64::from(n)) >> 32) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitmix64_matches_the_known_sequence_for_seed_zero() {
        let mut rng = Rng::new(0);
        assert_eq!(rng.next_u64(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(rng.next_u64(), 0x6E78_9E6A_A1B9_65F4);
        assert_eq!(rng.next_u64(), 0x06C4_5D18_8009_454F);
    }

    #[test]
    fn below_one_is_always_zero() {
        let mut rng = Rng::new(42);
        for _ in 0..100 {
            assert_eq!(rng.below(1), 0);
        }
    }
}
