//! On-disk dataset formats shared by two Rust writers and their Python
//! readers.
//!
//! Both formats were previously scattered across the crate/binary that
//! happened to write them first ([`nnue_dataset`] lived in `tk-nnue`,
//! [`selfplay_dataset`] lived in `bins/tk-selfplay`), each duplicating the
//! other's header/CRC-32/truncation plumbing. This crate is now the single
//! source of truth for both, read by `tk-selfplay`, `tk-tools`, and (via
//! `python/tkformats`) by `python/az` and `python/nnue` -- same rationale as
//! `tk-tablebase::format` being its own module rather than living inside
//! whichever crate first needed it.
//!
//! This crate depends only on `tk-core` (for the shared CRC-32 and
//! `MAX_PITS_PER_SIDE`) and `tk-nnue` (for the shared `INPUT_LEN` encoding
//! width both record layouts embed), never the reverse: neither format
//! needs `tk-search`, `tk-eval` or `tk-agents`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod nnue_dataset;
pub mod selfplay_dataset;
