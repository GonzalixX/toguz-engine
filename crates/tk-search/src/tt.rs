//! Transposition table (ADR 0011): buckets of four 16-byte entries indexed
//! by the Zobrist key, replacement by depth and age.

use tk_core::Move;

/// How a stored score relates to the true value of the position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Bound {
    /// No entry / never written.
    None = 0,
    /// `score` is the exact value (searched with `alpha < score < beta`).
    Exact = 1,
    /// `score` is a lower bound (fail-high: `score >= beta`).
    Lower = 2,
    /// `score` is an upper bound (fail-low: `score <= alpha`).
    Upper = 3,
}

impl Bound {
    #[inline]
    fn from_u8(v: u8) -> Bound {
        match v {
            1 => Bound::Exact,
            2 => Bound::Lower,
            3 => Bound::Upper,
            _ => Bound::None,
        }
    }
}

/// One stored position. Exactly 16 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// Full Zobrist key; a probe matches only on the full 64 bits.
    pub key: u64,
    /// Search score, hundredths of a stone, from the side to move.
    pub score: i16,
    /// Static evaluation at store time (kept for move ordering / future use).
    pub eval: i16,
    /// Remaining depth the score was searched to.
    pub depth: u8,
    bound: u8,
    /// Best move found (raw byte), `Move::NONE` if none.
    pub mv: u8,
    /// Age (search generation) of the entry.
    pub age: u8,
}

impl Entry {
    const EMPTY: Entry = Entry {
        key: 0,
        score: 0,
        eval: 0,
        depth: 0,
        bound: Bound::None as u8,
        mv: 0xFF,
        age: 0,
    };

    /// Flag bit: every leaf under this entry was a terminal position, so
    /// the score is exact game-theoretic value (used by `tk-tools solve`).
    pub const PROVEN: u8 = 0x80;

    /// The bound type of the stored score.
    #[inline]
    #[must_use]
    pub fn bound(&self) -> Bound {
        Bound::from_u8(self.bound & 0x03)
    }

    /// Whether the whole subtree behind this score ended in terminal
    /// positions (no static evaluation was involved).
    #[inline]
    #[must_use]
    pub fn proven(&self) -> bool {
        self.bound & Self::PROVEN != 0
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.bound & 0x03 == Bound::None as u8
    }

    /// The stored best move.
    #[inline]
    #[must_use]
    pub fn best_move(&self) -> Move {
        Move::from_raw(self.mv)
    }
}

const BUCKET_WAYS: usize = 4;

#[derive(Clone, Copy)]
#[repr(align(64))]
struct Bucket([Entry; BUCKET_WAYS]);

/// The transposition table. Size is rounded down to a power of two buckets.
pub struct TransTable {
    buckets: Vec<Bucket>,
    mask: usize,
    age: u8,
    stores: u64,
}

impl TransTable {
    /// Creates a table of about `mb` megabytes (at least one bucket).
    #[must_use]
    pub fn new(mb: usize) -> Self {
        let bytes = mb.max(1) * 1024 * 1024;
        let want = (bytes / core::mem::size_of::<Bucket>()).max(1);
        let count = 1usize << (usize::BITS - 1 - want.leading_zeros());
        TransTable {
            buckets: vec![Bucket([Entry::EMPTY; BUCKET_WAYS]); count],
            mask: count - 1,
            age: 0,
            stores: 0,
        }
    }

    /// Number of entries the table can hold.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.buckets.len() * BUCKET_WAYS
    }

    /// Wipes every entry and resets the age.
    pub fn clear(&mut self) {
        self.buckets.fill(Bucket([Entry::EMPTY; BUCKET_WAYS]));
        self.age = 0;
        self.stores = 0;
    }

    /// Advances the generation: entries written from now on are "young", the
    /// ones from earlier searches become preferred replacement victims.
    pub fn new_search(&mut self) {
        self.age = self.age.wrapping_add(1);
    }

    /// Entries written since creation or the last [`TransTable::clear`].
    #[must_use]
    pub fn stores(&self) -> u64 {
        self.stores
    }

    /// Permille of entries written in the current generation, sampled over
    /// the first 1000 entries (the classic `hashfull`).
    #[must_use]
    pub fn hashfull(&self) -> u32 {
        let sample = self.capacity().min(1000);
        let mut used = 0;
        for i in 0..sample {
            let e = &self.buckets[i / BUCKET_WAYS].0[i % BUCKET_WAYS];
            if !e.is_empty() && e.age == self.age {
                used += 1;
            }
        }
        (used * 1000 / sample as u32).min(1000)
    }

    #[inline]
    fn index(&self, key: u64) -> usize {
        // The low bits of a Zobrist key are as random as any others.
        (key as usize) & self.mask
    }

    /// Looks `key` up.
    #[inline]
    #[must_use]
    pub fn probe(&self, key: u64) -> Option<Entry> {
        let bucket = &self.buckets[self.index(key)];
        bucket
            .0
            .iter()
            .find(|e| e.key == key && !e.is_empty())
            .copied()
    }

    /// Stores a result. Same key is overwritten in place; otherwise the
    /// shallowest entry is replaced, entries from older generations counting
    /// as shallower (ADR 0011).
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub fn store(
        &mut self,
        key: u64,
        score: i16,
        eval: i16,
        depth: u8,
        bound: Bound,
        proven: bool,
        mv: Move,
    ) {
        let age = self.age;
        let idx = self.index(key);
        let bucket = &mut self.buckets[idx].0;
        let mut victim = 0;
        let mut victim_rank = i32::MAX;
        for (i, e) in bucket.iter().enumerate() {
            if e.key == key && !e.is_empty() {
                // A proven entry is a game-theoretically exact value at any
                // depth; an unproven store for the same key must never
                // discard it (`tk-tools solve` relies on proven entries
                // surviving later, shallower re-stores of the same
                // position).
                if e.proven() && !proven {
                    return;
                }
                victim = i;
                break;
            }
            let rank = if e.is_empty() {
                i32::MIN
            } else {
                i32::from(e.depth) - if e.age == age { 0 } else { 64 }
            };
            if rank < victim_rank {
                victim_rank = rank;
                victim = i;
            }
        }
        bucket[victim] = Entry {
            key,
            score,
            eval,
            depth,
            bound: bound as u8 | if proven { Entry::PROVEN } else { 0 },
            mv: mv.raw(),
            age,
        };
        self.stores += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_is_sixteen_bytes_and_bucket_is_a_cache_line() {
        assert_eq!(core::mem::size_of::<Entry>(), 16);
        assert_eq!(core::mem::size_of::<Bucket>(), 64);
    }

    #[test]
    fn size_rounds_down_to_a_power_of_two() {
        let tt = TransTable::new(1);
        assert_eq!(tt.capacity(), 1024 * 1024 / 16);
        let tt = TransTable::new(3);
        assert_eq!(tt.capacity(), 2 * 1024 * 1024 / 16);
    }

    #[test]
    fn store_then_probe_round_trips() {
        let mut tt = TransTable::new(1);
        assert!(tt.probe(42).is_none());
        tt.store(42, -300, 12, 5, Bound::Lower, false, Move::new(3));
        let e = tt.probe(42).unwrap();
        assert_eq!(e.score, -300);
        assert_eq!(e.eval, 12);
        assert_eq!(e.depth, 5);
        assert_eq!(e.bound(), Bound::Lower);
        assert_eq!(e.best_move(), Move::new(3));
        assert!(tt.probe(43).is_none());
    }

    #[test]
    fn same_key_overwrites_in_place_and_deeper_entries_survive() {
        let mut tt = TransTable::new(1);
        let base = 0x1234u64;
        // Five keys colliding in the same bucket (same low bits).
        let keys: Vec<u64> = (0..5).map(|i| base | (i << 40)).collect();
        for (i, &k) in keys.iter().take(4).enumerate() {
            tt.store(k, 0, 0, 10 + i as u8, Bound::Exact, false, Move::NONE);
        }
        tt.store(keys[0], 7, 0, 1, Bound::Exact, false, Move::NONE);
        assert_eq!(tt.probe(keys[0]).unwrap().score, 7);
        // Fifth key evicts the shallowest (keys[0], now depth 1).
        tt.store(keys[4], 0, 0, 2, Bound::Exact, false, Move::NONE);
        assert!(tt.probe(keys[0]).is_none());
        for &k in &keys[1..] {
            assert!(tt.probe(k).is_some());
        }
    }

    #[test]
    fn old_generation_is_evicted_before_shallow_young_entries() {
        let mut tt = TransTable::new(1);
        let base = 0x77u64;
        let keys: Vec<u64> = (0..5).map(|i| base | (i << 40)).collect();
        for &k in &keys[..3] {
            tt.store(k, 0, 0, 20, Bound::Exact, false, Move::NONE);
        }
        tt.new_search();
        tt.store(keys[3], 0, 0, 1, Bound::Exact, false, Move::NONE);
        tt.store(keys[4], 0, 0, 1, Bound::Exact, false, Move::NONE);
        // keys[4] must have replaced one of the old deep entries, not keys[3].
        assert!(tt.probe(keys[3]).is_some());
        assert!(tt.probe(keys[4]).is_some());
        assert_eq!(
            keys[..3].iter().filter(|k| tt.probe(**k).is_some()).count(),
            2
        );
    }

    #[test]
    fn proven_flag_round_trips_with_the_bound() {
        let mut tt = TransTable::new(1);
        tt.store(9, 5, 0, 3, Bound::Upper, false, Move::new(1));
        let e = tt.probe(9).unwrap();
        assert_eq!(e.bound(), Bound::Upper);
        assert!(!e.proven());
        tt.store(9, 5, 0, 3, Bound::Upper, true, Move::new(1));
        assert!(tt.probe(9).unwrap().proven());
    }

    #[test]
    fn a_proven_entry_survives_a_later_unproven_store_of_the_same_key() {
        let mut tt = TransTable::new(1);
        tt.store(9, 42, 0, 3, Bound::Exact, true, Move::new(1));
        // A shallower, unproven re-store of the same position (e.g. a later
        // search that did not manage to prove it) must not overwrite the
        // proven value.
        tt.store(9, -7, 0, 1, Bound::Upper, false, Move::new(2));
        let e = tt.probe(9).unwrap();
        assert!(e.proven());
        assert_eq!(e.score, 42);
        assert_eq!(e.best_move(), Move::new(1));
        // A proven re-store of the same key is still allowed to update it.
        tt.store(9, 99, 0, 5, Bound::Exact, true, Move::new(3));
        let e = tt.probe(9).unwrap();
        assert!(e.proven());
        assert_eq!(e.score, 99);
    }

    #[test]
    fn clear_forgets_everything() {
        let mut tt = TransTable::new(1);
        tt.store(1, 1, 1, 1, Bound::Exact, false, Move::NONE);
        tt.clear();
        assert!(tt.probe(1).is_none());
        assert_eq!(tt.stores(), 0);
    }
}
