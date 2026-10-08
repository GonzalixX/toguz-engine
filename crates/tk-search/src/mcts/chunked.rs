//! [`Chunked`]: an append-only vector made of fixed-size segments (roadmap
//! 4.8, part 2), so that growing the search tree never reallocates and copies
//! what it already holds.
//!
//! A plain `Vec` that outgrows its capacity allocates a larger block and moves
//! every element into it; at hundreds of megabytes that is a pause of tens of
//! milliseconds inside a batch the clock cannot interrupt. Here a full
//! segment is simply left where it is and a new one is allocated beside it:
//! the only thing that is ever copied is the list of segment headers (24
//! bytes each), and an element's address never changes once pushed.

use std::ops::{Index, IndexMut};

/// An append-only sequence of `T` stored in segments of `1 << SHIFT`
/// elements. Indexing, `push`, `truncate` and iteration are those of a vector;
/// there is no contiguous slice.
pub(super) struct Chunked<T, const SHIFT: u32> {
    /// The segments; every one but the last holds exactly `1 << SHIFT`
    /// elements, and a segment is never grown past its initial capacity.
    segments: Vec<Vec<T>>,
    /// Elements in all.
    len: usize,
}

impl<T, const SHIFT: u32> Default for Chunked<T, SHIFT> {
    fn default() -> Self {
        Chunked {
            segments: Vec::new(),
            len: 0,
        }
    }
}

impl<T, const SHIFT: u32> Chunked<T, SHIFT> {
    /// Elements per segment.
    pub(super) const SEGMENT: usize = 1 << SHIFT;
    const MASK: usize = Self::SEGMENT - 1;

    /// Number of elements.
    pub(super) fn len(&self) -> usize {
        self.len
    }

    /// Whether there are no elements.
    pub(super) fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Elements the allocated segments can hold without allocating another.
    #[cfg(test)]
    pub(super) fn capacity(&self) -> usize {
        self.segments.len() * Self::SEGMENT
    }

    /// Appends `value`, allocating a new segment (and moving nothing) when the
    /// last one is full.
    pub(super) fn push(&mut self, value: T) {
        if self.len & Self::MASK == 0 && self.len >> SHIFT == self.segments.len() {
            self.segments.push(Vec::with_capacity(Self::SEGMENT));
        }
        self.segments[self.len >> SHIFT].push(value);
        self.len += 1;
    }

    /// Drops every element from index `len` on, and every segment that holds
    /// nothing else. A no-op if `len` is not smaller than the current length.
    pub(super) fn truncate(&mut self, len: usize) {
        if len >= self.len {
            return;
        }
        self.segments.truncate(len.div_ceil(Self::SEGMENT));
        let kept_before_last = self.segments.len().saturating_sub(1) << SHIFT;
        if let Some(last) = self.segments.last_mut() {
            last.truncate(len - kept_before_last);
        }
        self.len = len;
        self.segments.shrink_to_fit();
    }

    /// The elements in order.
    pub(super) fn iter(&self) -> impl Iterator<Item = &T> {
        self.segments.iter().flatten()
    }
}

impl<T: Copy, const SHIFT: u32> Chunked<T, SHIFT> {
    /// Exchanges the elements at `a` and `b`.
    pub(super) fn swap(&mut self, a: usize, b: usize) {
        let t = self[a];
        self[a] = self[b];
        self[b] = t;
    }
}

impl<T, const SHIFT: u32> Index<usize> for Chunked<T, SHIFT> {
    type Output = T;

    fn index(&self, i: usize) -> &T {
        &self.segments[i >> SHIFT][i & Self::MASK]
    }
}

impl<T, const SHIFT: u32> IndexMut<usize> for Chunked<T, SHIFT> {
    fn index_mut(&mut self, i: usize) -> &mut T {
        &mut self.segments[i >> SHIFT][i & Self::MASK]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn behaves_like_a_vector_and_never_moves_what_it_holds() {
        let mut c: Chunked<u64, 4> = Chunked::default();
        assert!(c.is_empty());
        c.push(0);
        let first = &c[0] as *const u64;
        for i in 1..100u64 {
            c.push(i * 3);
        }
        assert_eq!(c.len(), 100);
        assert_eq!(c.capacity(), 112);
        assert_eq!(first, &c[0] as *const u64, "growth moved an element");
        assert!(c.iter().copied().eq((0..100u64).map(|i| i * 3)));
        c[17] = 7;
        c.swap(17, 18);
        assert_eq!((c[17], c[18]), (54, 7));
        c.truncate(20);
        assert_eq!(c.len(), 20);
        assert_eq!(c.capacity(), 32);
        assert_eq!(c.iter().count(), 20);
        c.truncate(0);
        assert!(c.is_empty() && c.capacity() == 0);
        c.push(5);
        assert_eq!(c[0], 5);
    }
}
