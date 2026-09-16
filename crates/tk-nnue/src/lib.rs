//! NNUE input encoding and dataset format for Toguz Korgool (Fase 4, ADR 0015).
//!
//! This crate depends only on `tk-core`, no cycles (ADR 0015 §Contexto, same
//! criterion as ADR 0014 D1 with `tk-tablebase`): it does not know about
//! `tk-search`, `tk-eval` or `tk-agents`. Today it only contains the input
//! encoding shared by the dataset generator and the future inference code
//! ([`encoding`], Fase 4 Paso 2) and the on-disk dataset format used to store
//! labelled positions ([`dataset`], Fase 4 Paso 1). Quantised inference over
//! `safetensors` weights (Paso 4) is future work, not part of this round.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod dataset;
pub mod encoding;
