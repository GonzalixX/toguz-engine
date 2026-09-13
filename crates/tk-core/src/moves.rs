//! Move encoding and the fixed-capacity move list (ADR 0006).

use crate::ruleset::MAX_PITS;
use core::ops::Index;

/// A move, packed into one byte.
///
/// * bits `0..=3`: source pit **relative to the side to move** (`0..P-1`).
/// * bit `4`: [`Move::DECLINE_TUZDIK`], set when the sowing would create a
///   tuzdik and the player renounces it. Only ever generated when
///   [`Ruleset::tuzdik_mandatory`](crate::Ruleset::tuzdik_mandatory) is
///   `false`.
/// * bits `5..=7`: reserved, always zero.
///
/// [`Move::NONE`] (`0xFF`) is the sentinel for "no move".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Move(u8);

impl Move {
    /// Mask of the source-pit bits.
    pub const SOURCE_MASK: u8 = 0x0F;
    /// Bit set when the player declines an available tuzdik creation.
    pub const DECLINE_TUZDIK: u8 = 0x10;
    /// Sentinel meaning "no move".
    pub const NONE: Move = Move(0xFF);

    /// Builds a move from a source pit relative to the side to move.
    ///
    /// # Panics
    ///
    /// Panics if `source` does not fit in four bits.
    #[must_use]
    pub const fn new(source: u8) -> Self {
        assert!(source <= Self::SOURCE_MASK, "source pit out of range");
        Move(source)
    }

    /// Builds the "sow but do not create the tuzdik" variant of a move.
    ///
    /// # Panics
    ///
    /// Panics if `source` does not fit in four bits.
    #[must_use]
    pub const fn declining(source: u8) -> Self {
        assert!(source <= Self::SOURCE_MASK, "source pit out of range");
        Move(source | Self::DECLINE_TUZDIK)
    }

    /// Source pit, relative to the side to move (`0`-based).
    #[must_use]
    pub const fn source(self) -> u8 {
        self.0 & Self::SOURCE_MASK
    }

    /// Whether this move explicitly declines an available tuzdik creation.
    #[must_use]
    pub const fn declines_tuzdik(self) -> bool {
        self.0 & Self::DECLINE_TUZDIK != 0
    }

    /// Whether this is the [`Move::NONE`] sentinel.
    #[must_use]
    pub const fn is_none(self) -> bool {
        self.0 == Move::NONE.0
    }

    /// The packed byte.
    #[must_use]
    pub const fn raw(self) -> u8 {
        self.0
    }

    /// Rebuilds a move from its packed byte.
    #[must_use]
    pub const fn from_raw(raw: u8) -> Self {
        Move(raw)
    }
}

impl Default for Move {
    fn default() -> Self {
        Move::NONE
    }
}

/// A stack-allocated list of moves.
///
/// Capacity is `2 * MAX_PITS_PER_SIDE`: at most one move per own pit, doubled
/// because an optional tuzdik creation produces two moves from one source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveList {
    moves: [Move; MAX_PITS],
    len: u8,
}

impl MoveList {
    /// Maximum number of moves the list can hold.
    pub const CAPACITY: usize = MAX_PITS;

    /// Creates an empty list.
    #[must_use]
    pub const fn new() -> Self {
        MoveList {
            moves: [Move::NONE; MAX_PITS],
            len: 0,
        }
    }

    /// Appends a move.
    ///
    /// # Panics
    ///
    /// Panics if the list is already full.
    #[inline]
    pub fn push(&mut self, m: Move) {
        assert!((self.len as usize) < Self::CAPACITY, "move list overflow");
        self.moves[self.len as usize] = m;
        self.len += 1;
    }

    /// Empties the list without touching its capacity.
    #[inline]
    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// Number of moves currently stored.
    #[inline]
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len as usize
    }

    /// Whether the list holds no moves.
    #[inline]
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The stored moves as a slice.
    #[inline]
    #[must_use]
    pub fn as_slice(&self) -> &[Move] {
        &self.moves[..self.len as usize]
    }

    /// Iterates over the stored moves.
    pub fn iter(&self) -> core::slice::Iter<'_, Move> {
        self.as_slice().iter()
    }

    /// Whether the list contains `m`.
    #[must_use]
    pub fn contains(&self, m: Move) -> bool {
        self.as_slice().contains(&m)
    }
}

impl Default for MoveList {
    fn default() -> Self {
        Self::new()
    }
}

impl Index<usize> for MoveList {
    type Output = Move;

    fn index(&self, i: usize) -> &Move {
        &self.as_slice()[i]
    }
}

impl<'a> IntoIterator for &'a MoveList {
    type Item = &'a Move;
    type IntoIter = core::slice::Iter<'a, Move>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packing_roundtrips() {
        for src in 0..9u8 {
            let m = Move::new(src);
            assert_eq!(m.source(), src);
            assert!(!m.declines_tuzdik());
            assert!(!m.is_none());

            let d = Move::declining(src);
            assert_eq!(d.source(), src);
            assert!(d.declines_tuzdik());
            assert_ne!(d, m);
            assert_eq!(Move::from_raw(d.raw()), d);
        }
    }

    #[test]
    fn none_is_distinguishable() {
        assert!(Move::NONE.is_none());
        assert_eq!(Move::default(), Move::NONE);
    }

    #[test]
    fn list_push_and_read() {
        let mut list = MoveList::new();
        assert!(list.is_empty());
        list.push(Move::new(3));
        list.push(Move::declining(3));
        assert_eq!(list.len(), 2);
        assert_eq!(list[0], Move::new(3));
        assert!(list.contains(Move::declining(3)));
        assert_eq!(list.iter().count(), 2);
        list.clear();
        assert!(list.is_empty());
    }

    #[test]
    fn move_is_one_byte() {
        assert_eq!(core::mem::size_of::<Move>(), 1);
    }
}
