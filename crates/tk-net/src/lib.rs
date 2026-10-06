//! Inference of the policy/value/margin network for the Gumbel AlphaZero
//! agent (Fase 5, Paso 2, ADR 0016 D3/D4; native backend adopted by roadmap
//! item 2.1, replacing ONNX Runtime).
//!
//! [`PolicyValueNet`] loads a `.safetensors` file and runs an in-process
//! `f32` forward pass (`mlp`), no external inference runtime, no GPU.
//! `tk-search` defines the generic MCTS tree and its `LeafEvaluator` trait
//! without knowing this crate exists, and `tk-agents` is the one that wires
//! a [`PolicyValueNet`] into that trait (ADR 0016 D3). The input vector is
//! not re-specified here: it is [`tk_nnue::encoding::encode`] (ADR 0016 D4) for
//! a network whose first layer is [`tk_nnue::encoding::INPUT_LEN`] wide, or
//! [`tk_nnue::az_encoding::encode_az`] (a self-contained encoding with
//! per-move features, roadmap 3.8) for one
//! [`tk_nnue::az_encoding::AZ_INPUT_LEN`] wide; the loaded file's own width
//! decides, reused rather than duplicated.
//!
//! No trained network shipped with this crate at Fase 5, Paso 2: the tests
//! there exercised loading, shape validation and batched inference against
//! a throwaway fixture network with random weights. Roadmap item 2.1 added
//! the `.safetensors` fixtures this crate now uses exclusively
//! (`tests/fixtures/dummy.safetensors`,
//! `equiv_net.safetensors`/`equiv_cases.safetensors`) to check the native
//! backend both structurally and, against a real-sized network, numerically
//! against the PyTorch reference implementation. Roadmap 3.6 added an
//! optional stack of residual blocks after the trunk (`mlp`'s doc comment
//! has the exact forward-pass details) and its own equivalence fixture,
//! `equiv_res_net.safetensors`/`equiv_res_cases.safetensors`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod mlp;

use std::fmt;
use std::path::Path;

use tk_core::{Position, Ruleset, MAX_PITS_PER_SIDE};
use tk_nnue::az_encoding::{encode_az, AZ_INPUT_LEN};
use tk_nnue::encoding::encode;

use mlp::MlpWeights;

pub use mlp::NativeNetError;

/// One position's worth of network output.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NetEval {
    /// Raw policy logits, one per possible source pit (`tk_core::Move`'s
    /// index convention: origin relative to whoever is to move,
    /// `0..pits_per_side`). For rule sets with fewer than
    /// [`MAX_PITS_PER_SIDE`] real pits, the surplus indices are whatever the
    /// (untrained, in this Paso) network produced there -- this crate does
    /// not mask them against the legal moves of a particular position; that
    /// is the job of whoever consumes [`NetEval`] with `tk-search`'s move
    /// list (ADR 0016 D3 consequences).
    pub policy_logits: [f32; MAX_PITS_PER_SIDE],
    /// Value of the position from the point of view of whoever is to move.
    /// The exported graph is assumed to already bound this to `[-1, 1]`
    /// (a `tanh` output head, ADR 0016 D2); this crate passes it through
    /// unchanged rather than clamping it itself.
    pub value: f32,
    /// Predicted final stone margin (own kazan minus rival kazan), an
    /// auxiliary training signal the search tree does not consume directly
    /// (ADR 0016 D6). Unbounded.
    pub margin: f32,
}

/// Why a `.safetensors` file could not be loaded as a [`PolicyValueNet`].
#[derive(Debug)]
pub enum NetError {
    /// The path's extension is not `.safetensors`, so [`PolicyValueNet::load`]
    /// cannot load it.
    UnknownExtension(String),
    /// The `.safetensors` (native) backend failed to load -- see
    /// [`NativeNetError`]'s variants for the underlying cause.
    Native(NativeNetError),
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NetError::UnknownExtension(path) => {
                write!(
                    f,
                    "cannot load {path:?}: expected a `.safetensors` extension"
                )
            }
            NetError::Native(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for NetError {}

impl From<NativeNetError> for NetError {
    fn from(e: NativeNetError) -> Self {
        NetError::Native(e)
    }
}

/// A policy/value/margin network, ready for batched inference (ADR 0016
/// D3), loaded from a `.safetensors` file and evaluated by an in-process
/// `f32` forward pass -- see [`PolicyValueNet::load`].
pub struct PolicyValueNet {
    weights: MlpWeights,
}

impl PolicyValueNet {
    /// Loads `path` as a `.safetensors` `PolicyValueMarginNet` state dict --
    /// see `mlp::MlpWeights::load` for the exact validation performed.
    ///
    /// # Errors
    ///
    /// [`NetError::UnknownExtension`] if `path`'s extension is not
    /// `.safetensors`; [`NetError::Native`] wrapping the underlying
    /// [`NativeNetError`] if the file's extension is right but its contents
    /// are not a valid `PolicyValueMarginNet` state dict.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, NetError> {
        match path.as_ref().extension().and_then(|e| e.to_str()) {
            Some("safetensors") => Ok(PolicyValueNet {
                weights: MlpWeights::load(path)?,
            }),
            _ => Err(NetError::UnknownExtension(
                path.as_ref().display().to_string(),
            )),
        }
    }

    /// Width of the input vector this network reads:
    /// [`tk_nnue::encoding::INPUT_LEN`] (`encode`) or
    /// [`tk_nnue::az_encoding::AZ_INPUT_LEN`] (`encode_az`), decided by the
    /// loaded file's first layer.
    #[must_use]
    pub fn input_len(&self) -> usize {
        self.weights.input_len()
    }

    /// Evaluates a single position, encoded with the encoding matching this
    /// network's input width.
    #[must_use]
    pub fn evaluate(&self, rs: &Ruleset, pos: &Position) -> NetEval {
        // Encodes into a fixed-size stack array and forwards straight to
        // `evaluate_input`, rather than routing through `evaluate_batch`'s
        // heap-allocated input buffer and result `Vec` -- this drops two of
        // the three heap allocations a batch of one would otherwise cost
        // (the third, the forward pass's `2 * max_width` active-entry
        // scratch buffer, stays: the network's width is a run-time property
        // of the loaded file, not a compile-time constant, so avoiding it
        // would need either an upper-bound stack array sized for the
        // largest network this build will ever load, or thread-local
        // scratch -- neither of which is worth the complexity here).
        if self.input_len() == AZ_INPUT_LEN {
            self.evaluate_input(&encode_az(rs, pos))
        } else {
            self.evaluate_input(&encode(rs, pos))
        }
    }

    /// Evaluates every position in `positions` through the native forward
    /// pass, one scratch buffer shared by the whole batch (`mlp::MlpWeights`
    /// requires no external runtime, so unlike an ONNX Runtime session there
    /// is no separate "batched" inference call to route this to -- see
    /// `mlp::MlpWeights::evaluate_batch_inputs`).
    ///
    /// Returns an empty `Vec` without allocating an input buffer if
    /// `positions` is empty.
    #[must_use]
    pub fn evaluate_batch(&self, rs: &Ruleset, positions: &[Position]) -> Vec<NetEval> {
        if positions.is_empty() {
            return Vec::new();
        }
        let width = self.input_len();
        let mut inputs = vec![0f32; positions.len() * width];
        let rows = positions.iter().zip(inputs.chunks_exact_mut(width));
        if width == AZ_INPUT_LEN {
            for (pos, out) in rows {
                out.copy_from_slice(&encode_az(rs, pos));
            }
        } else {
            for (pos, out) in rows {
                out.copy_from_slice(&encode(rs, pos));
            }
        }
        self.weights.evaluate_batch_inputs(&inputs)
    }

    /// Evaluates one already-encoded input vector directly, bypassing the
    /// encoders -- needed by callers (and this crate's own equivalence
    /// tests) that already hold the encoded features rather than a
    /// [`Position`].
    ///
    /// # Panics
    ///
    /// Panics if `input.len()` is not [`PolicyValueNet::input_len`].
    #[must_use]
    pub fn evaluate_input(&self, input: &[f32]) -> NetEval {
        self.weights.evaluate_input(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dummy.safetensors")
    }

    /// One network is shared by every search thread of a move (roadmap 4.3),
    /// so it must be `Send + Sync`; this fails to compile otherwise.
    #[test]
    fn policy_value_net_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<PolicyValueNet>();
    }

    #[test]
    fn load_rejects_a_missing_file() {
        let err = PolicyValueNet::load("this/path/does/not/exist.safetensors");
        assert!(err.is_err());
    }

    #[test]
    fn load_rejects_garbage_bytes() {
        let path = std::env::temp_dir().join(format!(
            "tk-net-garbage-fixture-{}-{}.safetensors",
            std::process::id(),
            line!()
        ));
        std::fs::write(&path, b"not a safetensors file").expect("write garbage fixture");
        let err = PolicyValueNet::load(&path);
        let _ = std::fs::remove_file(&path);
        assert!(err.is_err());
    }

    #[test]
    fn evaluate_is_finite_on_every_ruleset_initial_position() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture should load");
        for rs in [
            Ruleset::kazakh(),
            Ruleset::kyrgyz(),
            Ruleset::kozdatu(),
            Ruleset::bestemshi(),
        ] {
            let pos = Position::initial(&rs);
            let eval = net.evaluate(&rs, &pos);
            assert_eq!(eval.policy_logits.len(), MAX_PITS_PER_SIDE);
            for &logit in &eval.policy_logits {
                assert!(logit.is_finite());
            }
            assert!(eval.value.is_finite());
            assert!(eval.margin.is_finite());
        }
    }

    /// Absolute tolerance for comparing `f32` network outputs computed via
    /// different code paths (single-position vs. batched inference).
    const EVAL_TOLERANCE: f32 = 1e-5;

    fn assert_net_eval_close(a: &NetEval, b: &NetEval) {
        for (i, (&la, &lb)) in a
            .policy_logits
            .iter()
            .zip(b.policy_logits.iter())
            .enumerate()
        {
            assert!(
                (la - lb).abs() <= EVAL_TOLERANCE,
                "policy_logits[{i}] differs: {la} vs {lb}"
            );
        }
        assert!(
            (a.value - b.value).abs() <= EVAL_TOLERANCE,
            "value differs: {} vs {}",
            a.value,
            b.value
        );
        assert!(
            (a.margin - b.margin).abs() <= EVAL_TOLERANCE,
            "margin differs: {} vs {}",
            a.margin,
            b.margin
        );
    }

    #[test]
    fn evaluate_batch_matches_evaluate_position_by_position() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture should load");

        let kazakh = Ruleset::kazakh();
        let mut pos_after_moves = Position::initial(&kazakh);
        let mut list = tk_core::MoveList::new();
        pos_after_moves.legal_moves(&kazakh, &mut list);
        let _ = pos_after_moves.make_move(&kazakh, list[0]);

        let bestemshi = Ruleset::bestemshi();
        let pos_bestemshi = Position::initial(&bestemshi);

        // Mixed rule sets: `evaluate_batch` is generic over one `Ruleset`
        // per call (same as `evaluate`), so batch same-ruleset positions
        // together, exercising both rule sets in separate calls.
        let kazakh_positions = [Position::initial(&kazakh), pos_after_moves];
        let batch_evals = net.evaluate_batch(&kazakh, &kazakh_positions);
        for (pos, batch_eval) in kazakh_positions.iter().zip(batch_evals.iter()) {
            let single_eval = net.evaluate(&kazakh, pos);
            assert_net_eval_close(batch_eval, &single_eval);
        }
        // Also confirms this isn't a bug where the batch path just repeats
        // row 0 for every position: the initial position and the position
        // after a move are different inputs and must not evaluate to the
        // same output.
        assert!(
            (batch_evals[0].value - batch_evals[1].value).abs() > EVAL_TOLERANCE
                || batch_evals[0].policy_logits != batch_evals[1].policy_logits,
            "distinct positions produced the same batched evaluation"
        );

        let bestemshi_positions = [pos_bestemshi];
        let batch_evals = net.evaluate_batch(&bestemshi, &bestemshi_positions);
        let single_eval = net.evaluate(&bestemshi, &bestemshi_positions[0]);
        assert_net_eval_close(&batch_evals[0], &single_eval);
    }
}
