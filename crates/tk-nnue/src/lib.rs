//! NNUE input encoding and dataset format for Toguz Korgool (Fase 4, ADR 0015).
//!
//! This crate depends only on `tk-core` and `safetensors`, no cycles (ADR
//! 0015 §Contexto, same criterion as ADR 0014 D1 with `tk-tablebase`): it
//! does not know about `tk-search`, `tk-eval` or `tk-agents`. It contains
//! the input encoding shared by the dataset generator and the inference
//! code ([`encoding`], Fase 4 Paso 2), the on-disk dataset format used to
//! store labelled positions ([`dataset`], Fase 4 Paso 1), and quantised
//! integer inference over `safetensors` weights ([`quant`], Fase 4 Paso 4).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod dataset;
pub mod encoding;
pub mod quant;
