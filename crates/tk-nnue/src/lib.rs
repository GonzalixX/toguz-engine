//! NNUE input encoding and quantised inference for Toguz Korgool (Fase 4,
//! ADR 0015).
//!
//! This crate depends only on `tk-core` and `safetensors`, no cycles (ADR
//! 0015 §Contexto, same criterion as ADR 0014 D1 with `tk-tablebase`): it
//! does not know about `tk-search`, `tk-eval` or `tk-agents`. It contains
//! the input encoding shared by the dataset generator and the inference
//! code ([`encoding`], Fase 4 Paso 2), the self-contained input of the
//! AlphaZero network ([`az_encoding`], roadmap 3.8), and quantised integer
//! inference over
//! `safetensors` weights ([`quant`], Fase 4 Paso 4).
//!
//! The on-disk labelled dataset format that used to live here as `dataset`
//! moved to `tk_formats::nnue_dataset`, alongside `tk-selfplay`'s sibling
//! format: neither format needs anything from `tk-search`/`tk-eval`, and a
//! shared crate lets both `python/az` and `python/nnue` depend on one
//! Python reader instead of duplicating it (`python/tkformats`).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod az_encoding;
pub mod encoding;
pub mod quant;
