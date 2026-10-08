//! Opening book: on-disk format, loading and cheap position lookup (ADR 0018).
//!
//! Depends only on `tk-core` (no `tk-search`, no `tk-agents`, ADR 0018 D1):
//! construction (the reach-ordered anytime expansion with deep `az` searches)
//! lives in `bins/tk-tools` (`book build`), which can depend on everything. This
//! crate only knows how to store and query what construction produced.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod book;
mod format;

pub use book::Book;
pub use format::{
    read_book, weight_to_score, write_book, BookError, Entry, Header, RulesetTag, ENTRY_LEN,
    FORMAT_VERSION, HEADER_LEN, WEIGHT_SCALE,
};
