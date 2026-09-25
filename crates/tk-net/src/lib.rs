//! Inference of the policy/value/margin network for the Gumbel AlphaZero
//! agent (Fase 5, Paso 2, ADR 0016 D3/D4; native backend added by roadmap
//! item 2.1).
//!
//! Two interchangeable backends sit behind [`PolicyValueNet`], picked by
//! [`PolicyValueNet::load`] from the file extension: `.onnx` runs through
//! ONNX Runtime (`ort`), `.safetensors` runs an in-process `f32` forward
//! pass (`mlp`) with no external runtime at all. `tk-search` defines the
//! generic MCTS tree and its `LeafEvaluator` trait without knowing either
//! backend exists, and `tk-agents` is the one that wires a
//! [`PolicyValueNet`] into that trait (ADR 0016 D3). The input vector is
//! not re-specified here: it is exactly [`tk_nnue::encoding::encode`] (ADR
//! 0016 D4), reused rather than duplicated. `ort`/ONNX Runtime is on its
//! way out (roadmap item 2.1's later step); until then this is the only
//! place in the workspace that links it.
//!
//! No trained network shipped with this crate at Fase 5, Paso 2: the tests
//! there exercised loading, shape validation and batched inference against
//! a throwaway fixture network with random weights
//! (`tests/fixtures/dummy.onnx`). Roadmap item 2.1 added the equivalent
//! `.safetensors` fixtures (`tests/fixtures/dummy.safetensors`,
//! `equiv_net.safetensors`/`equiv_cases.safetensors`) to check the native
//! backend both structurally and, against a real-sized network, numerically
//! against the PyTorch reference implementation.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod mlp;

use std::fmt;
use std::path::Path;
use std::sync::Mutex;

use ort::session::Session;
use ort::value::{Tensor, TensorElementType, ValueType};

use tk_core::{Position, Ruleset, MAX_PITS_PER_SIDE};
use tk_nnue::encoding::{encode, INPUT_LEN};

use mlp::MlpWeights;

pub use mlp::NativeNetError;

/// Name of the graph's single input tensor (ADR 0016 D3).
const INPUT_NAME: &str = "input";
/// Name of the policy output tensor: `[batch, MAX_PITS_PER_SIDE]`.
const POLICY_NAME: &str = "policy";
/// Name of the value output tensor: `[batch, 1]`.
const VALUE_NAME: &str = "value";
/// Name of the margin output tensor: `[batch, 1]`.
const MARGIN_NAME: &str = "margin";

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

/// Why a `.onnx` file could not be loaded as a [`PolicyValueNet`], or why a
/// loaded network failed to run.
#[derive(Debug)]
pub enum NetError {
    /// The file could not be read from disk, or is not a well-formed ONNX
    /// model.
    Io(String),
    /// `ort`/ONNX Runtime reported an error building the session, running
    /// inference, or extracting an output tensor.
    Ort(String),
    /// A tensor this crate's contract requires is absent from the graph.
    MissingTensor {
        /// Whether this was an input or output tensor.
        role: &'static str,
        /// The tensor's expected name.
        name: &'static str,
    },
    /// The graph declares a number of input tensors other than the single
    /// `"input"` this crate's contract requires (ADR 0016 D3).
    UnexpectedInputCount {
        /// Number of inputs the loaded graph actually declares.
        found: usize,
    },
    /// A tensor's element type is not `f32`.
    UnexpectedDtype {
        /// The tensor's name.
        tensor: &'static str,
        /// Dtype found, formatted for display.
        found: String,
    },
    /// A tensor's shape does not match the fixed contract (ADR 0016 D3):
    /// `"input"` is `[batch, INPUT_LEN]`, `"policy"` is
    /// `[batch, MAX_PITS_PER_SIDE]`, `"value"`/`"margin"` are `[batch, 1]`,
    /// and the leading `batch` dimension must be dynamic (not fixed to a
    /// particular batch size) in every one of those four tensors.
    ShapeMismatch {
        /// The tensor's name.
        tensor: &'static str,
        /// Shape this build expects (`-1` for a dimension left free, i.e.
        /// the batch dimension).
        expected: Vec<i64>,
        /// Shape actually found in the file (or, for a run-time mismatch,
        /// actually produced by the graph).
        found: Vec<i64>,
    },
    /// The path's extension is neither `.onnx` nor `.safetensors`, so
    /// [`PolicyValueNet::load`] cannot pick a backend.
    UnknownExtension(String),
    /// The `.safetensors` (native) backend failed to load -- see
    /// [`NativeNetError`]'s variants for the underlying cause.
    Native(NativeNetError),
    /// [`PolicyValueNet::load_with_threads`] was called for a
    /// `.safetensors` (native) network: thread configuration only applies
    /// to the ONNX Runtime backend, which the native forward pass does not
    /// use at all.
    ThreadsNotApplicableToNativeBackend,
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NetError::Io(e) => write!(f, "cannot read ONNX model file: {e}"),
            NetError::Ort(e) => write!(f, "ONNX Runtime error: {e}"),
            NetError::MissingTensor { role, name } => {
                write!(f, "ONNX model is missing {role} tensor {name:?}")
            }
            NetError::UnexpectedInputCount { found } => write!(
                f,
                "ONNX model declares {found} input tensor(s), expected exactly 1 ({INPUT_NAME:?})"
            ),
            NetError::UnexpectedDtype { tensor, found } => write!(
                f,
                "tensor {tensor:?} in ONNX model has dtype {found}, expected Float32"
            ),
            NetError::ShapeMismatch {
                tensor,
                expected,
                found,
            } => write!(
                f,
                "tensor {tensor:?} in ONNX model has shape {found:?}, expected {expected:?}"
            ),
            NetError::UnknownExtension(path) => write!(
                f,
                "cannot pick a backend for {path:?}: expected a `.onnx` or `.safetensors` extension"
            ),
            NetError::Native(e) => write!(f, "{e}"),
            NetError::ThreadsNotApplicableToNativeBackend => write!(
                f,
                "load_with_threads was called for a `.safetensors` (native) network; thread \
                 configuration only applies to the ONNX Runtime backend"
            ),
        }
    }
}

impl std::error::Error for NetError {}

impl From<ort::Error> for NetError {
    fn from(e: ort::Error) -> Self {
        NetError::Ort(e.to_string())
    }
}

impl From<NativeNetError> for NetError {
    fn from(e: NativeNetError) -> Self {
        NetError::Native(e)
    }
}

/// Checks that `dtype` is a tensor of `f32` with a shape matching
/// `expected`. `-1` in `expected` marks the batch dimension: it requires
/// the graph to declare that dimension as *dynamic* (symbolic, accepting
/// any batch size at run time), rejecting a graph that instead fixed it to
/// a particular integer (e.g. `[1, INPUT_LEN]` from a static-batch export)
/// -- such a graph would pass a naive "any value here is fine" check yet
/// fail `run_batch` for every batch size other than the one it was fixed
/// to. Every other position in `expected` must match `found` exactly.
///
/// Used at load time, against the graph's declared shapes.
fn check_tensor_shape(
    name: &'static str,
    dtype: &ValueType,
    expected: &[i64],
) -> Result<(), NetError> {
    let ValueType::Tensor { ty, shape, .. } = dtype else {
        return Err(NetError::ShapeMismatch {
            tensor: name,
            expected: expected.to_vec(),
            found: Vec::new(),
        });
    };
    if *ty != TensorElementType::Float32 {
        return Err(NetError::UnexpectedDtype {
            tensor: name,
            found: format!("{ty:?}"),
        });
    }
    let found: Vec<i64> = shape.to_vec();
    let matches = found.len() == expected.len()
        && found
            .iter()
            .zip(expected.iter())
            .all(|(&f, &e)| if e == -1 { f == -1 } else { f == e });
    if !matches {
        return Err(NetError::ShapeMismatch {
            tensor: name,
            expected: expected.to_vec(),
            found,
        });
    }
    Ok(())
}

/// How much of the machine one ONNX Runtime session may claim for itself.
///
/// ONNX Runtime's own defaults are "take everything": `intra_op_num_threads
/// = 0` means one worker thread per physical core *per session*, and
/// `session.intra_op.allow_spinning = 1` means those workers busy-wait
/// between operators ("faster inference but consumes more CPU cycles,
/// resources, and power", ONNX Runtime's threading docs). That is a sensible
/// default for a process running one session at a time, and the wrong one
/// for this project, which runs one session *per agent per game* and plays
/// many games in parallel (`tk_arena::tournament`).
///
/// A field left `None` leaves the corresponding ONNX Runtime default
/// untouched, so [`SessionThreads::ORT_DEFAULTS`] reproduces exactly what
/// [`PolicyValueNet::load`] has always done.
///
/// `crates/tk-arena/examples/ort_thread_scaling.rs` measures the grid of
/// (configuration x concurrent searches); its numbers are in
/// `benches/RESULTS.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SessionThreads {
    /// Threads ONNX Runtime may use *inside* one operator (`ort`'s
    /// `with_intra_threads`). `Some(1)` runs inference on the calling
    /// thread, with no pool to wake up or synchronise.
    pub intra_op: Option<usize>,
    /// Whether intra-op worker threads spin while waiting for work
    /// (`ort`'s `with_intra_op_spinning`). Irrelevant when `intra_op` is
    /// `Some(1)`, since there are no worker threads then.
    pub spinning: Option<bool>,
}

impl SessionThreads {
    /// Change nothing: ONNX Runtime picks, as it did before this type
    /// existed.
    pub const ORT_DEFAULTS: SessionThreads = SessionThreads {
        intra_op: None,
        spinning: None,
    };

    /// One thread, no spinning: inference runs on the caller's thread and
    /// the session owns no worker threads at all.
    pub const SINGLE_THREADED: SessionThreads = SessionThreads {
        intra_op: Some(1),
        spinning: Some(false),
    };
}

/// The two backends [`PolicyValueNet`] can run inference on. Inference
/// through `ort::Session::run` requires `&mut Session` (ONNX Runtime's
/// internals are not safe to call concurrently, see `ort`'s own
/// documentation on `Session::run`); [`PolicyValueNet::evaluate`] and
/// [`PolicyValueNet::evaluate_batch`] take `&self` regardless (same shape as
/// `tk_nnue::quant::QuantizedNetwork`'s API), so the ONNX Runtime session
/// sits behind a [`Mutex`] and concurrent callers serialise on it rather
/// than each owning their own session; the native forward pass needs no
/// such synchronisation (it holds no interior mutable state).
enum Backend {
    /// ONNX Runtime session, one intra-op thread by default (see
    /// [`SessionThreads`]).
    Ort(Mutex<Session>),
    /// In-process `f32` forward pass, no external runtime (roadmap item
    /// 2.1).
    Native(MlpWeights),
}

/// A policy/value/margin network, ready for batched inference (ADR 0016
/// D3), backed by either an `.onnx` file (ONNX Runtime) or a
/// `.safetensors` file (the in-process native forward pass, roadmap item
/// 2.1) -- see [`PolicyValueNet::load`].
pub struct PolicyValueNet {
    backend: Backend,
}

impl PolicyValueNet {
    /// Loads `path` and picks a backend from its extension: `.onnx` runs
    /// through ONNX Runtime (validating it exposes exactly the tensors ADR
    /// 0016 D3 fixes: input `"input"` of shape `[batch, INPUT_LEN]`,
    /// outputs `"policy"` of shape `[batch, MAX_PITS_PER_SIDE]`, `"value"`
    /// and `"margin"` of shape `[batch, 1]`, all `f32`); `.safetensors`
    /// runs the native forward pass (validating the `PolicyValueMarginNet`
    /// state-dict tensors -- see `mlp::MlpWeights::load`).
    ///
    /// # Errors
    ///
    /// [`NetError::UnknownExtension`] if `path`'s extension is neither
    /// `.onnx` nor `.safetensors`. For `.onnx`: [`NetError::Io`] if `path`
    /// cannot be read or is not a valid ONNX model,
    /// [`NetError::UnexpectedInputCount`] if the graph does not declare
    /// exactly one input tensor, [`NetError::MissingTensor`] if an expected
    /// input/output is absent, [`NetError::UnexpectedDtype`] /
    /// [`NetError::ShapeMismatch`] if one is present but not shaped as this
    /// contract requires (including a batch dimension fixed to a
    /// particular size instead of left dynamic). For `.safetensors`:
    /// [`NetError::Native`] wrapping the underlying [`NativeNetError`].
    ///
    /// # Threads
    ///
    /// Loads with [`SessionThreads::SINGLE_THREADED`], **not** with ONNX
    /// Runtime's defaults. ORT defaults to one intra-op thread per physical
    /// core *per session*, and this project runs one session per concurrent
    /// game, so the defaults have every session split a 237x256 GEMM across
    /// every core and rejoin it. Measured 2026-09-20
    /// (`benches/RESULTS.md`, harness at
    /// `crates/tk-arena/examples/ort_thread_scaling.rs`): one intra-op
    /// thread is **2.1x faster** in aggregate with 8-12 concurrent searches,
    /// and still 1.45x faster with a single one — the pool costs more than
    /// the GEMM at this size even uncontended. It wins in every cell of the
    /// measured grid, so it is a constant here rather than a parameter.
    /// Disabling spin-waiting alone gains nothing; the cost is the split, not
    /// the spinning. The search result is unaffected: MLAS partitions by
    /// output rows, not by the reduction dimension, so the float reduction
    /// order does not depend on the thread count, and a fixed-node search
    /// returns the identical move, value and simulation count either way.
    ///
    /// Use [`PolicyValueNet::load_with_threads`] to measure this again when
    /// the network's size changes — the optimum is a property of this
    /// network on this machine, not a law.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, NetError> {
        match path.as_ref().extension().and_then(|e| e.to_str()) {
            Some("onnx") => Self::load_ort_with_threads(path, SessionThreads::SINGLE_THREADED),
            Some("safetensors") => Ok(PolicyValueNet {
                backend: Backend::Native(MlpWeights::load(path)?),
            }),
            _ => Err(NetError::UnknownExtension(
                path.as_ref().display().to_string(),
            )),
        }
    }

    /// Same as [`PolicyValueNet::load`], but with explicit control over the
    /// ONNX Runtime session's intra-op thread pool -- see [`SessionThreads`]
    /// for why that matters when several sessions share a machine. Only
    /// applies to the `.onnx` backend: the native (`.safetensors`) forward
    /// pass runs on the calling thread regardless, so this returns
    /// [`NetError::ThreadsNotApplicableToNativeBackend`] for a
    /// `.safetensors` path rather than silently ignoring `threads`.
    ///
    /// # Errors
    ///
    /// The same as [`PolicyValueNet::load`], plus [`NetError::Ort`] if ONNX
    /// Runtime rejects the requested threading configuration, and
    /// [`NetError::ThreadsNotApplicableToNativeBackend`] for a
    /// `.safetensors` path.
    pub fn load_with_threads(
        path: impl AsRef<Path>,
        threads: SessionThreads,
    ) -> Result<Self, NetError> {
        match path.as_ref().extension().and_then(|e| e.to_str()) {
            Some("onnx") => Self::load_ort_with_threads(path, threads),
            Some("safetensors") => Err(NetError::ThreadsNotApplicableToNativeBackend),
            _ => Err(NetError::UnknownExtension(
                path.as_ref().display().to_string(),
            )),
        }
    }

    /// The ONNX Runtime backend of [`PolicyValueNet::load`] /
    /// [`PolicyValueNet::load_with_threads`].
    fn load_ort_with_threads(
        path: impl AsRef<Path>,
        threads: SessionThreads,
    ) -> Result<Self, NetError> {
        let mut builder = Session::builder().map_err(NetError::from)?;
        if let Some(n) = threads.intra_op {
            builder = builder
                .with_intra_threads(n)
                .map_err(|e| NetError::Ort(e.to_string()))?;
        }
        if let Some(spin) = threads.spinning {
            builder = builder
                .with_intra_op_spinning(spin)
                .map_err(|e| NetError::Ort(e.to_string()))?;
        }
        let session = builder
            .commit_from_file(path.as_ref())
            .map_err(|e| NetError::Io(e.to_string()))?;

        if session.inputs().len() != 1 {
            return Err(NetError::UnexpectedInputCount {
                found: session.inputs().len(),
            });
        }

        let input = session
            .inputs()
            .iter()
            .find(|o| o.name() == INPUT_NAME)
            .ok_or(NetError::MissingTensor {
                role: "input",
                name: INPUT_NAME,
            })?;
        check_tensor_shape(INPUT_NAME, input.dtype(), &[-1, INPUT_LEN as i64])?;

        let policy = session
            .outputs()
            .iter()
            .find(|o| o.name() == POLICY_NAME)
            .ok_or(NetError::MissingTensor {
                role: "output",
                name: POLICY_NAME,
            })?;
        check_tensor_shape(POLICY_NAME, policy.dtype(), &[-1, MAX_PITS_PER_SIDE as i64])?;

        let value = session
            .outputs()
            .iter()
            .find(|o| o.name() == VALUE_NAME)
            .ok_or(NetError::MissingTensor {
                role: "output",
                name: VALUE_NAME,
            })?;
        check_tensor_shape(VALUE_NAME, value.dtype(), &[-1, 1])?;

        let margin = session
            .outputs()
            .iter()
            .find(|o| o.name() == MARGIN_NAME)
            .ok_or(NetError::MissingTensor {
                role: "output",
                name: MARGIN_NAME,
            })?;
        check_tensor_shape(MARGIN_NAME, margin.dtype(), &[-1, 1])?;

        Ok(PolicyValueNet {
            backend: Backend::Ort(Mutex::new(session)),
        })
    }

    /// Evaluates a single position. Implemented as a one-row
    /// [`PolicyValueNet::evaluate_batch`] rather than duplicating the
    /// inference call.
    ///
    /// # Panics
    ///
    /// Panics if inference fails or ONNX Runtime returns tensors that do
    /// not match this crate's shape contract -- see
    /// [`PolicyValueNet::evaluate_batch`]'s `# Panics` section, which this
    /// delegates to.
    #[must_use]
    pub fn evaluate(&self, rs: &Ruleset, pos: &Position) -> NetEval {
        // Encodes into a fixed-size stack array and forwards straight to
        // `evaluate_input`, rather than routing through `evaluate_batch`'s
        // one-element `Vec<Position>`/`Vec<NetEval>` -- for the native
        // backend this drops two of the three heap allocations a batch of
        // one would otherwise cost (the third, the forward pass's
        // `2 * max_width` active-entry scratch buffer, stays: the network's
        // width is a run-time property of the loaded file, not a
        // compile-time constant, so avoiding it would need either an
        // upper-bound stack array sized for the largest network this build
        // will ever load, or thread-local scratch -- neither of which is
        // worth the complexity here).
        let input = encode(rs, pos);
        self.evaluate_input(&input)
    }

    /// Evaluates every position in `positions` with a single inference call
    /// (one stacked `[N, INPUT_LEN]` input tensor), not a loop calling
    /// [`PolicyValueNet::evaluate`] `N` times -- batched inference against
    /// the GPU is the entire point of this API (brief, ADR 0016 D3).
    ///
    /// Returns an empty `Vec` without touching ONNX Runtime if `positions`
    /// is empty.
    ///
    /// # Panics
    ///
    /// Panics if `ort`/ONNX Runtime fails to run inference, or returns
    /// tensors that do not match this crate's shape contract. This should
    /// not happen for any network [`PolicyValueNet::load`] accepted --
    /// `load` validates the graph's declared shapes up front (including
    /// that the batch dimension is dynamic, not fixed), so a panic here
    /// means the graph lied about its own shapes and would indicate a bug
    /// in `load`'s validation, not a condition callers of this method are
    /// expected to handle. The tree that calls this during search (Fase 5,
    /// Paso 3) is built on that assumption -- a real run-time failure here
    /// would otherwise degrade silently to a uniform policy and zero value,
    /// exactly the failure mode `docs/history/fase-5.md` warns is hard to
    /// notice. Use [`PolicyValueNet::try_evaluate_batch`] instead if a
    /// caller genuinely needs to recover from this.
    #[must_use]
    pub fn evaluate_batch(&self, rs: &Ruleset, positions: &[Position]) -> Vec<NetEval> {
        self.try_evaluate_batch(rs, positions).unwrap_or_else(|e| {
            panic!(
                "PolicyValueNet::evaluate_batch: {e} (a network loaded by \
                 `PolicyValueNet::load` should never fail to run; this \
                 indicates a bug in `load`'s shape validation)"
            )
        })
    }

    /// Fallible variant of [`PolicyValueNet::evaluate_batch`], for callers
    /// that need to recover from an inference failure instead of treating
    /// it as a bug. Returns `Ok(Vec::new())` without touching ONNX Runtime
    /// if `positions` is empty.
    ///
    /// # Errors
    ///
    /// See [`PolicyValueNet::load`]'s `# Errors` section; the same
    /// [`NetError`] variants can in principle surface here (the shape ones
    /// against the shapes ONNX Runtime actually produced at run time,
    /// rather than the ones the graph declared at load time), plus
    /// [`NetError::Ort`] if `ort`/ONNX Runtime itself reports a failure
    /// running the graph.
    pub fn try_evaluate_batch(
        &self,
        rs: &Ruleset,
        positions: &[Position],
    ) -> Result<Vec<NetEval>, NetError> {
        if positions.is_empty() {
            return Ok(Vec::new());
        }
        match &self.backend {
            Backend::Ort(session) => self.run_batch_ort(session, rs, positions),
            Backend::Native(weights) => {
                let inputs: Vec<[f32; INPUT_LEN]> =
                    positions.iter().map(|pos| encode(rs, pos)).collect();
                Ok(weights.evaluate_batch_inputs(&inputs))
            }
        }
    }

    /// Evaluates one already-encoded input vector directly, bypassing
    /// [`tk_nnue::encoding::encode`] -- needed by callers (and this crate's
    /// own equivalence tests) that already hold the encoded features rather
    /// than a [`Position`]. For the ONNX Runtime backend this runs a batch
    /// of one; for the native backend it runs `mlp::MlpWeights`'s forward
    /// pass directly.
    ///
    /// # Panics
    ///
    /// Same conditions as [`PolicyValueNet::evaluate_batch`], for the ONNX
    /// Runtime backend.
    #[must_use]
    pub fn evaluate_input(&self, input: &[f32; INPUT_LEN]) -> NetEval {
        match &self.backend {
            Backend::Ort(session) => {
                let mut out = self
                    .run_batch_ort_raw(session, std::slice::from_ref(input))
                    .unwrap_or_else(|e| {
                        panic!(
                            "PolicyValueNet::evaluate_input: {e} (a network loaded by \
                             `PolicyValueNet::load` should never fail to run)"
                        )
                    });
                out.pop()
                    .expect("run_batch_ort_raw returns exactly one row for one input")
            }
            Backend::Native(weights) => weights.evaluate_input(input),
        }
    }

    /// Fallible core of [`PolicyValueNet::evaluate_batch`] /
    /// [`PolicyValueNet::try_evaluate_batch`] for the ONNX Runtime backend.
    fn run_batch_ort(
        &self,
        session: &Mutex<Session>,
        rs: &Ruleset,
        positions: &[Position],
    ) -> Result<Vec<NetEval>, NetError> {
        let mut flat = Vec::with_capacity(positions.len() * INPUT_LEN);
        for pos in positions {
            flat.extend_from_slice(&encode(rs, pos));
        }
        self.run_batch_ort_flat(session, positions.len(), flat)
    }

    /// Same as [`PolicyValueNet::run_batch_ort`], but from already-encoded
    /// raw inputs rather than [`Position`]s -- the ONNX Runtime side of
    /// [`PolicyValueNet::evaluate_input`].
    fn run_batch_ort_raw(
        &self,
        session: &Mutex<Session>,
        inputs: &[[f32; INPUT_LEN]],
    ) -> Result<Vec<NetEval>, NetError> {
        let mut flat = Vec::with_capacity(inputs.len() * INPUT_LEN);
        for input in inputs {
            flat.extend_from_slice(input);
        }
        self.run_batch_ort_flat(session, inputs.len(), flat)
    }

    /// Shared tail of [`PolicyValueNet::run_batch_ort`] /
    /// [`PolicyValueNet::run_batch_ort_raw`]: runs the session on an
    /// already-flattened `[batch * INPUT_LEN]` input and extracts the three
    /// output tensors.
    fn run_batch_ort_flat(
        &self,
        session: &Mutex<Session>,
        batch: usize,
        flat: Vec<f32>,
    ) -> Result<Vec<NetEval>, NetError> {
        let input_tensor = Tensor::from_array((vec![batch as i64, INPUT_LEN as i64], flat))?;

        let mut guard = match session.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        let outputs = guard.run(ort::inputs![INPUT_NAME => input_tensor])?;

        let (policy_shape, policy_data) = outputs
            .get(POLICY_NAME)
            .ok_or(NetError::MissingTensor {
                role: "output",
                name: POLICY_NAME,
            })?
            .try_extract_tensor::<f32>()?;
        let (value_shape, value_data) = outputs
            .get(VALUE_NAME)
            .ok_or(NetError::MissingTensor {
                role: "output",
                name: VALUE_NAME,
            })?
            .try_extract_tensor::<f32>()?;
        let (margin_shape, margin_data) = outputs
            .get(MARGIN_NAME)
            .ok_or(NetError::MissingTensor {
                role: "output",
                name: MARGIN_NAME,
            })?
            .try_extract_tensor::<f32>()?;

        // `load` validated the graph's *declared* shapes (including that
        // the batch dimension is dynamic, ADR 0016 D3), but that is a
        // static check against the graph's metadata, not a guarantee about
        // what a given run actually produces -- a graph can still declare
        // a dynamic batch dimension and then misbehave at run time (a
        // custom op with a bug, a batch-size-dependent branch that reshapes
        // incorrectly, etc). These are real checks, not `debug_assert!`,
        // so that a shape mismatch is a `NetError` in `--release` builds
        // too (where the arena and self-play actually run), not a silently
        // skipped check.
        let expected_policy_shape = [batch as i64, MAX_PITS_PER_SIDE as i64];
        if policy_shape[..] != expected_policy_shape {
            return Err(NetError::ShapeMismatch {
                tensor: POLICY_NAME,
                expected: expected_policy_shape.to_vec(),
                found: policy_shape.to_vec(),
            });
        }
        let expected_value_shape = [batch as i64, 1];
        if value_shape[..] != expected_value_shape {
            return Err(NetError::ShapeMismatch {
                tensor: VALUE_NAME,
                expected: expected_value_shape.to_vec(),
                found: value_shape.to_vec(),
            });
        }
        let expected_margin_shape = [batch as i64, 1];
        if margin_shape[..] != expected_margin_shape {
            return Err(NetError::ShapeMismatch {
                tensor: MARGIN_NAME,
                expected: expected_margin_shape.to_vec(),
                found: margin_shape.to_vec(),
            });
        }
        // Data length follows deterministically from the shape just
        // checked above (`ort` guarantees `try_extract_tensor`'s slice
        // length equals the shape's element count); this is an internal
        // invariant of `ort` itself, not a condition the graph's own
        // (mis)behaviour could violate independently of the shape checks
        // above, so `debug_assert!` remains appropriate here.
        debug_assert_eq!(policy_data.len(), batch * MAX_PITS_PER_SIDE);
        debug_assert_eq!(value_data.len(), batch);
        debug_assert_eq!(margin_data.len(), batch);

        let mut evals = Vec::with_capacity(batch);
        for i in 0..batch {
            let mut policy_logits = [0.0f32; MAX_PITS_PER_SIDE];
            let row = &policy_data[i * MAX_PITS_PER_SIDE..(i + 1) * MAX_PITS_PER_SIDE];
            policy_logits.copy_from_slice(row);
            evals.push(NetEval {
                policy_logits,
                value: value_data[i],
                margin: margin_data[i],
            });
        }
        Ok(evals)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ort::value::{Shape, SymbolicDimensions};

    fn fixture_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dummy.onnx")
    }

    /// Builds a `ValueType::Tensor` with `dims`, no symbolic dimension
    /// names (irrelevant to `check_tensor_shape`, which only looks at
    /// `shape`), for exercising `check_tensor_shape` directly without a
    /// real ONNX session.
    fn tensor_type(ty: TensorElementType, dims: &[i64]) -> ValueType {
        ValueType::Tensor {
            ty,
            shape: Shape::from(dims.to_vec()),
            dimension_symbols: SymbolicDimensions::empty(dims.len()),
        }
    }

    #[test]
    fn check_tensor_shape_accepts_a_matching_dynamic_batch_tensor() {
        let dtype = tensor_type(TensorElementType::Float32, &[-1, INPUT_LEN as i64]);
        assert!(check_tensor_shape("input", &dtype, &[-1, INPUT_LEN as i64]).is_ok());
    }

    #[test]
    fn check_tensor_shape_rejects_wrong_dtype() {
        let dtype = tensor_type(TensorElementType::Int64, &[-1, INPUT_LEN as i64]);
        let err = check_tensor_shape("input", &dtype, &[-1, INPUT_LEN as i64]).unwrap_err();
        assert!(matches!(
            err,
            NetError::UnexpectedDtype {
                tensor: "input",
                ..
            }
        ));
    }

    #[test]
    fn check_tensor_shape_rejects_wrong_rank() {
        // Three dimensions instead of the expected two.
        let dtype = tensor_type(TensorElementType::Float32, &[-1, INPUT_LEN as i64, 1]);
        let err = check_tensor_shape("input", &dtype, &[-1, INPUT_LEN as i64]).unwrap_err();
        assert!(matches!(
            err,
            NetError::ShapeMismatch {
                tensor: "input",
                ..
            }
        ));
    }

    #[test]
    fn check_tensor_shape_rejects_a_mismatched_fixed_dimension() {
        // `policy` with 8 logits instead of `MAX_PITS_PER_SIDE` (9).
        let dtype = tensor_type(TensorElementType::Float32, &[-1, 8]);
        let err =
            check_tensor_shape("policy", &dtype, &[-1, MAX_PITS_PER_SIDE as i64]).unwrap_err();
        assert!(matches!(
            err,
            NetError::ShapeMismatch {
                tensor: "policy",
                ..
            }
        ));
    }

    #[test]
    fn check_tensor_shape_rejects_a_static_batch_dimension() {
        // A graph exported with a fixed batch size (e.g. `[1, INPUT_LEN]`)
        // instead of a dynamic one passes a naive "-1 accepts anything"
        // check but would fail `run_batch` for any batch size other than
        // 1; `check_tensor_shape` must reject it at `load` time instead.
        let dtype = tensor_type(TensorElementType::Float32, &[1, INPUT_LEN as i64]);
        let err = check_tensor_shape("input", &dtype, &[-1, INPUT_LEN as i64]).unwrap_err();
        assert!(matches!(
            err,
            NetError::ShapeMismatch {
                tensor: "input",
                ..
            }
        ));
    }

    #[test]
    fn check_tensor_shape_rejects_a_non_tensor_value_type() {
        let dtype = ValueType::Sequence(Box::new(tensor_type(
            TensorElementType::Float32,
            &[-1, INPUT_LEN as i64],
        )));
        let err = check_tensor_shape("input", &dtype, &[-1, INPUT_LEN as i64]).unwrap_err();
        assert!(matches!(
            err,
            NetError::ShapeMismatch {
                tensor: "input",
                ..
            }
        ));
    }

    #[test]
    fn load_validates_shapes_against_the_fixture() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture should load");
        let Backend::Ort(session) = &net.backend else {
            panic!("dummy.onnx should load through the ONNX Runtime backend");
        };
        let session = session.lock().expect("mutex should not be poisoned");
        let input = session
            .inputs()
            .iter()
            .find(|o| o.name() == INPUT_NAME)
            .expect("input present");
        assert!(matches!(
            input.dtype(),
            ValueType::Tensor { shape, .. } if shape.last() == Some(&(INPUT_LEN as i64))
        ));
    }

    #[test]
    fn load_rejects_a_missing_file() {
        let err = PolicyValueNet::load("this/path/does/not/exist.onnx");
        assert!(err.is_err());
    }

    #[test]
    fn load_rejects_garbage_bytes() {
        let path = std::env::temp_dir().join(format!(
            "tk-net-garbage-fixture-{}-{}.onnx",
            std::process::id(),
            line!()
        ));
        std::fs::write(&path, b"not an onnx model").expect("write garbage fixture");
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
    /// different code paths (single-row vs. batched inference): ONNX
    /// Runtime may pick a different GEMM kernel depending on batch size,
    /// so bit-for-bit equality is not guaranteed even for a deterministic
    /// model.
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
