//! In-memory, query-ready view of a book file (ADR 0018 D1/D3).

use std::path::Path;

use crate::format::{read_book, write_book, BookError, Entry, Header, RulesetTag};

/// A loaded opening book: entries sorted by Zobrist key, ready for cheap
/// lookup by position.
#[derive(Debug, Clone)]
pub struct Book {
    header: Header,
    entries: Vec<Entry>,
}

impl Book {
    /// Builds a [`Book`] from `entries` without touching disk, for callers
    /// that already have entries in memory (e.g. an in-process query right
    /// after construction). Entries are sorted the same way [`write_book`]
    /// sorts them on disk, so [`Book::moves`] behaves identically whether the
    /// book was just built or loaded from a file.
    #[must_use]
    pub fn from_entries(ruleset: RulesetTag, max_ply: u32, mut entries: Vec<Entry>) -> Self {
        entries.sort_by(|a, b| a.key.cmp(&b.key).then(b.weight.cmp(&a.weight)));
        let header = Header {
            version: crate::format::FORMAT_VERSION,
            ruleset,
            max_ply,
            entry_count: entries.len() as u64,
            checksum: 0,
        };
        Book { header, entries }
    }

    /// Loads a book file written by [`write_book`]/[`Book::save`].
    ///
    /// # Errors
    ///
    /// See [`read_book`].
    pub fn load(path: impl AsRef<Path>) -> Result<Self, BookError> {
        let (header, entries) = read_book(path)?;
        Ok(Book { header, entries })
    }

    /// Writes this book to `path` (same on-disk format [`Book::load`] reads).
    ///
    /// # Errors
    ///
    /// See [`write_book`].
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), BookError> {
        write_book(
            path,
            self.header.ruleset,
            self.header.max_ply,
            &self.entries,
        )
    }

    /// The rule set this book was built for.
    #[must_use]
    pub fn ruleset(&self) -> RulesetTag {
        self.header.ruleset
    }

    /// The book-depth ceiling (in plies) construction was bounded by.
    #[must_use]
    pub fn max_ply(&self) -> u32 {
        self.header.max_ply
    }

    /// Total number of entries in the book (across every position).
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the book has no entries at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Every recorded entry, in on-disk order (sorted by key, ties by
    /// descending weight). Used by `book stat` to summarise a whole file
    /// without re-deriving position boundaries by hand.
    #[must_use]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The moves recorded for the position with Zobrist key `key`, best
    /// weight first. Empty if `key` is not in the book.
    ///
    /// Binary search plus a linear scan of the (typically tiny, a handful of
    /// entries at most) run of entries sharing `key` -- not a linear scan of
    /// the whole book.
    #[must_use]
    pub fn moves(&self, key: u64) -> &[Entry] {
        let Ok(found) = self.entries.binary_search_by_key(&key, |e| e.key) else {
            return &[];
        };
        let mut start = found;
        while start > 0 && self.entries[start - 1].key == key {
            start -= 1;
        }
        let mut end = found + 1;
        while end < self.entries.len() && self.entries[end].key == key {
            end += 1;
        }
        &self.entries[start..end]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_core::Move;

    fn temp_path(tag: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "tk-book-book-{tag}-{}-{}.tkb",
            std::process::id(),
            line!()
        ))
    }

    fn sample() -> Vec<Entry> {
        vec![
            Entry {
                key: 100,
                mv: Move::new(2),
                weight: 50,
            },
            Entry {
                key: 5,
                mv: Move::new(0),
                weight: 10,
            },
            Entry {
                key: 100,
                mv: Move::new(4),
                weight: 90,
            },
        ]
    }

    #[test]
    fn moves_finds_a_present_position_best_weight_first() {
        let book = Book::from_entries(RulesetTag::Kazakh, 4, sample());
        let found = book.moves(100);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].mv, Move::new(4));
        assert_eq!(found[0].weight, 90);
        assert_eq!(found[1].mv, Move::new(2));
    }

    #[test]
    fn moves_returns_empty_for_an_absent_position() {
        let book = Book::from_entries(RulesetTag::Kazakh, 4, sample());
        assert!(book.moves(999).is_empty());
    }

    #[test]
    fn save_then_load_round_trips_and_queries_the_same() {
        let path = temp_path("roundtrip");
        let book = Book::from_entries(RulesetTag::Bestemshi, 8, sample());
        book.save(&path).expect("save");

        let loaded = Book::load(&path).expect("load");
        assert_eq!(loaded.ruleset(), RulesetTag::Bestemshi);
        assert_eq!(loaded.max_ply(), 8);
        assert_eq!(loaded.len(), 3);
        assert_eq!(loaded.moves(100).len(), 2);
        assert_eq!(loaded.moves(5).len(), 1);

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn entries_built_out_of_order_still_binary_search_correctly() {
        // `sample()` is deliberately not sorted by key; `from_entries` (like
        // `write_book`) must sort before `moves` relies on binary search.
        let book = Book::from_entries(RulesetTag::Kazakh, 2, sample());
        let keys: Vec<u64> = book.entries().iter().map(|e| e.key).collect();
        assert_eq!(keys, vec![5, 100, 100]);
    }
}
