//! Opening book: on-disk format, loading and cheap position lookup (ADR 0018).
//!
//! Depends only on `tk-core` (no `tk-search`, no `tk-agents`, ADR 0018 D1):
//! construction (the *best-first* expansion with a real search agent) lives
//! in `bins/tk-tools` (`book build`), which can depend on everything. This
//! crate only knows how to store and query what construction produced.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod book;
mod choice;
mod format;

pub use book::Book;
pub use choice::{probabilities, shares, DEFAULT_TEMPERATURE_STONES, VARIED_TEMPERATURE_STONES};
pub use format::{
    read_book, write_book, BookError, Entry, Header, RulesetTag, ENTRY_LEN, FORMAT_VERSION,
    HEADER_LEN,
};
