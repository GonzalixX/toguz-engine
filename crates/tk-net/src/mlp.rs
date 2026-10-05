//! In-process Rust forward pass for the policy/value/margin network
//! (roadmap item 2.1), loaded from a `.safetensors` file with the exact
//! `state_dict` tensor names `python/az/model.py`'s `PolicyValueMarginNet`
//! produces: `trunk.{2k}.weight`/`trunk.{2k}.bias` for `k = 0..K` (a stack
//! of `Linear + ReLU` pairs, `ReLU` sitting at the odd indices `torch`
//! numbers but never storing parameters of its own), an optional stack of
//! `N` residual blocks after the trunk (roadmap 3.6)
//! `res.{i}.fc1.{weight,bias}`/`res.{i}.fc2.{weight,bias}` for a contiguous
//! `i = 0..N`, each operating on the width of the trunk's last layer, and
//! `policy_head`/`value_head`/`margin_head` `.weight`/`.bias`.
//!
//! A residual block's forward step is `h = relu(h + fc2(relu(fc1(h))))`
//! (`python/az/model.py::ResidualBlock`, post-activation `ReLU`): `fc1`'s
//! output goes through `TrunkLayer::forward_relu` unchanged (it is exactly
//! another `Linear + ReLU` layer of width `W -> W`), `fc2`'s output is
//! computed densely with no `ReLU` (`accumulate_dense`, the tile loop's
//! linear variant of [`accumulate_tile`]) since it feeds a residual sum
//! rather than the next layer's sparse input, and the sum is `ReLU`'d and
//! re-gathered into an active list before the next block or the heads.
//! `N = 0` (the default, and every network trained before this feature
//! existed) skips this stage entirely: no `res.*` tensor is expected, no
//! extra scratch is touched, and the forward pass is exactly what it was.
//!
//! This replaces one ONNX Runtime session (`crate::PolicyValueNet`'s other
//! backend) with plain float arithmetic over `Vec<f32>`, no external
//! runtime, no GPU, tuned for the CPU that actually runs self-play and the
//! arena.

use std::fmt;
use std::path::Path;

use safetensors::tensor::{Dtype, SafeTensors, TensorView};

use tk_nnue::az_encoding::AZ_INPUT_LEN;
use tk_nnue::encoding::INPUT_LEN;

use crate::NetEval;

/// Number of columns the fused head matrix is padded to: 9 policy logits +
/// 1 value + 1 margin + 5 unused columns, so every head shares one
/// register-held 16-wide accumulator tile.
const HEAD_WIDTH: usize = 16;
/// Column of the fused head output holding the value head's raw output
/// (before `tanh`).
const VALUE_COLUMN: usize = 9;
/// Column of the fused head output holding the margin head's raw output.
const MARGIN_COLUMN: usize = 10;

/// Outputs of a trunk layer computed together in one pass over the layer's
/// active inputs: 64 `f32` are eight 256-bit registers, which stay in
/// registers for the whole pass (`benches/RESULTS.md`, 2026-09-26). Trunk
/// weights are stored with their output dimension padded to a multiple of
/// this.
const TRUNK_TILE: usize = 64;

// Ties the three constants above to `MAX_PITS_PER_SIDE` at compile time:
// `VALUE_COLUMN`/`MARGIN_COLUMN` must sit right after the policy columns
// and both fit strictly inside `HEAD_WIDTH`, so a future change to
// `MAX_PITS_PER_SIDE` fails the build here instead of silently corrupting
// the fused head layout.
const _: () = assert!(VALUE_COLUMN == tk_core::MAX_PITS_PER_SIDE);
const _: () = assert!(MARGIN_COLUMN == tk_core::MAX_PITS_PER_SIDE + 1);
const _: () = assert!(MARGIN_COLUMN < HEAD_WIDTH);

/// Why a `.safetensors` file could not be loaded as a native
/// `MlpWeights` network.
#[derive(Debug)]
pub enum NativeNetError {
    /// The file could not be read from disk.
    Io(String),
    /// `safetensors` could not parse the file's header/body.
    Parse(String),
    /// The trunk has no `trunk.0.weight`/`trunk.0.bias` tensors, or its
    /// layer indices are not the contiguous even sequence `0, 2, 4, ...`
    /// this architecture requires.
    MalformedTrunk(String),
    /// The first trunk layer's input width is neither
    /// [`tk_nnue::encoding::INPUT_LEN`] (`encode`) nor
    /// [`tk_nnue::az_encoding::AZ_INPUT_LEN`] (`encode_az`), so no encoding
    /// of this build matches it.
    UnsupportedInputWidth {
        /// The first layer's `in_features` found in the file.
        found: usize,
    },
    /// The `res.*` residual block tensors present (roadmap 3.6) are not the
    /// contiguous run `res.0.*, res.1.*, ..` starting from `0` this
    /// architecture requires (a gap in the block indices). A missing
    /// tensor within an otherwise-present block index (e.g. `fc2` absent)
    /// is [`NativeNetError::MissingTensor`] instead, not this variant.
    MalformedResBlocks(String),
    /// A tensor this architecture requires is absent from the file.
    MissingTensor(String),
    /// A tensor present in the file is not one this fixed architecture
    /// expects (ADR 0021 D7: no silently ignored extra tensors).
    UnexpectedTensor(String),
    /// A tensor's dtype is not `F32`.
    UnexpectedDtype {
        /// The tensor's name.
        tensor: String,
        /// Dtype found, formatted for display.
        found: String,
    },
    /// A tensor's shape does not chain consistently with the rest of the
    /// architecture (trunk layer input matching the previous layer's
    /// output, head input matching the last hidden width, fixed head
    /// output widths).
    ShapeMismatch {
        /// The tensor's name.
        tensor: String,
        /// Shape this build expects.
        expected: Vec<usize>,
        /// Shape actually found in the file.
        found: Vec<usize>,
    },
}

impl fmt::Display for NativeNetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NativeNetError::Io(e) => write!(f, "cannot read native weights file: {e}"),
            NativeNetError::Parse(e) => write!(f, "cannot parse native weights file: {e}"),
            NativeNetError::MalformedTrunk(msg) => {
                write!(f, "native weights file has a malformed trunk: {msg}")
            }
            NativeNetError::UnsupportedInputWidth { found } => write!(
                f,
                "native weights file has a first layer {found} inputs wide, expected {INPUT_LEN} \
                 (`encode`) or {AZ_INPUT_LEN} (`encode_az`)"
            ),
            NativeNetError::MalformedResBlocks(msg) => {
                write!(f, "native weights file has malformed residual blocks: {msg}")
            }
            NativeNetError::MissingTensor(name) => {
                write!(f, "native weights file is missing tensor {name:?}")
            }
            NativeNetError::UnexpectedTensor(name) => write!(
                f,
                "native weights file has unexpected tensor {name:?}, not part of the fixed architecture"
            ),
            NativeNetError::UnexpectedDtype { tensor, found } => write!(
                f,
                "tensor {tensor:?} in native weights file has dtype {found}, expected F32"
            ),
            NativeNetError::ShapeMismatch {
                tensor,
                expected,
                found,
            } => write!(
                f,
                "tensor {tensor:?} in native weights file has shape {found:?}, expected {expected:?}"
            ),
        }
    }
}

impl std::error::Error for NativeNetError {}

/// One non-zero activation of a layer's input: `(index, value)`. Every
/// layer consumes only these, in ascending index order, so exact zeros
/// (most of the one-hot input, and every unit `ReLU` clamped) cost nothing.
type Active = (u32, f32);

/// Writes the non-zero entries of `dense` into `out` in ascending index
/// order and returns how many there are. Branch-free: every entry is
/// written and the count only advances past non-zeros, so a density near
/// one half costs no mispredictions. `out.len()` must be at least
/// `dense.len()`.
fn gather_active(dense: &[f32], out: &mut [Active]) -> usize {
    let mut n = 0;
    for (i, &x) in dense.iter().enumerate() {
        out[n] = (i as u32, x);
        n += usize::from(x != 0.0);
    }
    n
}

/// Width of one 256-bit register in `f32` lanes. Tiles are built from
/// `[f32; LANES]` blocks so each block's arithmetic is one straight-line
/// eight-lane group the compiler turns into a single vector instruction.
const LANES: usize = 8;

/// `bias + sum x * weight_t[i][col..col + K * LANES]` over `active`, in
/// the order given: output-stationary, so the `K` accumulator blocks stay
/// in registers for the whole pass and each step only loads one weight row
/// segment (no output is loaded or stored per input). Each step is one
/// fused multiply-add (`vfmadd` under `x86-64-v3`, a single rounding), and
/// every position goes through this same function whatever batch it is in,
/// so a batch is bit-identical to one call per position.
fn accumulate_tile<const K: usize>(
    active: &[Active],
    weight_t: &[f32],
    stride: usize,
    col: usize,
    bias: [[f32; LANES]; K],
) -> [[f32; LANES]; K] {
    let mut acc = bias;
    for &(i, x) in active {
        let start = i as usize * stride + col;
        let row = weight_t[start..start + K * LANES].as_chunks::<LANES>().0;
        for (a, w) in acc.iter_mut().zip(row) {
            for l in 0..LANES {
                a[l] = x.mul_add(w[l], a[l]);
            }
        }
    }
    acc
}

/// Dense linear variant of [`accumulate_tile`]'s tile loop: like
/// [`TrunkLayer::forward_relu`], but writes every output element (no
/// `ReLU`, no gathering of non-zero entries) into `out[..out_features]`.
/// Used by a residual block's `fc2` (roadmap 3.6), whose output feeds a
/// residual sum rather than the next layer's sparse input, so it needs a
/// dense result rather than an active list.
fn accumulate_dense(
    active: &[Active],
    weight_t: &[f32],
    bias: &[f32],
    out_features: usize,
    out_padded: usize,
    out: &mut [f32],
) {
    for col in (0..out_padded).step_by(TRUNK_TILE) {
        let bias_tile: [[f32; LANES]; TRUNK_TILE / LANES] = bias[col..col + TRUNK_TILE]
            .as_chunks::<LANES>()
            .0
            .try_into()
            .expect("a range of length TRUNK_TILE is TRUNK_TILE / LANES blocks");
        let acc = accumulate_tile(active, weight_t, out_padded, col, bias_tile);
        let live = TRUNK_TILE.min(out_features - col);
        out[col..col + live].copy_from_slice(&acc.as_flattened()[..live]);
    }
}

/// One `Linear + ReLU` trunk layer, weight stored TRANSPOSED
/// (`[in_features][out_padded]`, contiguous by input index) so each active
/// input contributes one contiguous row segment to a tile of outputs.
struct TrunkLayer {
    out_features: usize,
    /// `out_features` rounded up to a multiple of [`TRUNK_TILE`]; the
    /// padding columns have zero weight and zero bias.
    out_padded: usize,
    /// `[in_features][out_padded]`, flattened row-major.
    weight_t: Vec<f32>,
    /// `out_padded` entries, zero past `out_features`.
    bias: Vec<f32>,
}

impl TrunkLayer {
    /// `ReLU(bias + sum_i x_i * weight_t[i])` over the `active` inputs,
    /// written as this layer's own active outputs (ascending, non-zeros
    /// only) into `out`; returns how many. `out.len()` must be at least
    /// `self.out_features`.
    fn forward_relu(&self, active: &[Active], out: &mut [Active]) -> usize {
        let mut n = 0;
        for col in (0..self.out_padded).step_by(TRUNK_TILE) {
            let bias: [[f32; LANES]; TRUNK_TILE / LANES] = self.bias[col..col + TRUNK_TILE]
                .as_chunks::<LANES>()
                .0
                .try_into()
                .expect("a range of length TRUNK_TILE is TRUNK_TILE / LANES blocks");
            let acc = accumulate_tile(active, &self.weight_t, self.out_padded, col, bias);
            let live = TRUNK_TILE.min(self.out_features - col);
            for (lane, &v) in acc.as_flattened()[..live].iter().enumerate() {
                let r = v.max(0.0);
                out[n] = ((col + lane) as u32, r);
                n += usize::from(r != 0.0);
            }
        }
        n
    }
}

/// One residual block after the trunk (roadmap 3.6, `python/az/model.py`'s
/// `ResidualBlock`): `fc1` (`Linear + ReLU`, `W -> W`) reuses [`TrunkLayer`]
/// verbatim; `fc2` (`Linear`, `W -> W`, no `ReLU`) is stored the same way
/// (transposed, output padded to a multiple of [`TRUNK_TILE`]) but
/// evaluated through [`accumulate_dense`] instead, since its output feeds a
/// residual sum rather than the next layer's sparse input.
struct ResBlock {
    fc1: TrunkLayer,
    /// `[W][out_padded]`, flattened row-major, `fc2`'s weight transposed
    /// the same way [`TrunkLayer::weight_t`] is.
    fc2_weight_t: Vec<f32>,
    /// `out_padded` entries, zero past `width`.
    fc2_bias: Vec<f32>,
    /// `W`, this block's (unpadded) width -- the last trunk layer's
    /// `out_features`.
    width: usize,
    /// `width` rounded up to a multiple of [`TRUNK_TILE`].
    out_padded: usize,
}

impl ResBlock {
    /// One residual block's forward step: `a = relu(fc1(h))` (`fc1`, an
    /// ordinary [`TrunkLayer`]), `y = fc2(a)` with no `ReLU`
    /// ([`accumulate_dense`]), then `h_dense = relu(h_dense + y)` in place,
    /// and the active (non-zero) entries of the result are gathered into
    /// `out` in ascending index order. Returns how many.
    ///
    /// `a_scratch` holds `fc1`'s active output for the duration of this
    /// call only (fully overwritten every call, safe to reuse across
    /// blocks). `h_dense`/`y_dense` must have length at least `self.width`.
    fn forward(
        &self,
        active: &[Active],
        h_dense: &mut [f32],
        y_dense: &mut [f32],
        a_scratch: &mut [Active],
        out: &mut [Active],
    ) -> usize {
        let n_a = self.fc1.forward_relu(active, a_scratch);
        accumulate_dense(
            &a_scratch[..n_a],
            &self.fc2_weight_t,
            &self.fc2_bias,
            self.width,
            self.out_padded,
            y_dense,
        );
        let mut n = 0;
        for (i, (h, &y)) in h_dense[..self.width]
            .iter_mut()
            .zip(&y_dense[..self.width])
            .enumerate()
        {
            let v = (*h + y).max(0.0);
            *h = v;
            out[n] = (i as u32, v);
            n += usize::from(v != 0.0);
        }
        n
    }
}

/// The three heads fused into one `[in_features][HEAD_WIDTH]` matrix:
/// columns `0..9` are the policy logits, column `9` the value head's raw
/// output (before `tanh`), column `10` the margin head, columns `11..16`
/// unused padding kept at zero so the head is one fixed 16-wide tile
/// regardless of `MAX_PITS_PER_SIDE`.
struct HeadLayer {
    /// `[in_features][HEAD_WIDTH]`, flattened row-major.
    weight_t: Vec<f32>,
    bias: [f32; HEAD_WIDTH],
}

impl HeadLayer {
    /// Raw fused head outputs over the last trunk layer's `active`
    /// outputs. No activation here: `tanh` on the value column is the
    /// caller's job (the margin and policy columns stay raw).
    fn forward(&self, active: &[Active]) -> [f32; HEAD_WIDTH] {
        let bias: [[f32; LANES]; HEAD_WIDTH / LANES] = self
            .bias
            .as_chunks::<LANES>()
            .0
            .try_into()
            .expect("HEAD_WIDTH is HEAD_WIDTH / LANES blocks");
        let acc = accumulate_tile(active, &self.weight_t, HEAD_WIDTH, 0, bias);
        acc.as_flattened()
            .try_into()
            .expect("HEAD_WIDTH / LANES blocks are HEAD_WIDTH floats")
    }
}

/// Scratch buffers for [`MlpWeights::forward`], allocated once per call to
/// [`MlpWeights::evaluate_input`]/[`MlpWeights::evaluate_batch_inputs`] and
/// reused for the whole batch -- their contents on entry are irrelevant,
/// every position's forward pass overwrites exactly what it reads first.
///
/// Sized by [`MlpWeights::scratch`] to exactly what this particular network
/// needs, never more: with no residual blocks (`res_blocks = 0`, every
/// network trained before roadmap 3.6), `active` is two
/// [`Active`]-buffer-widths (the trunk's ping-ponged current/next active
/// lists, same as before residual blocks existed) and `dense` is empty --
/// no larger an allocation than before this feature existed. With residual
/// blocks, `active` grows to three buffer-widths (the third holds a
/// block's own `fc1` output) and `dense` to two `f32`-buffer-widths
/// (`h_dense`, the running residual sum, and `y_dense`, one block's `fc2`
/// output).
struct ForwardScratch {
    active: Vec<Active>,
    dense: Vec<f32>,
}

/// A policy/value/margin network loaded from a `.safetensors` file,
/// evaluated by a plain-`f32` forward pass on the calling thread -- no
/// external inference runtime.
pub(crate) struct MlpWeights {
    /// Width of the input vector the first trunk layer reads:
    /// [`INPUT_LEN`] or [`AZ_INPUT_LEN`].
    input_len: usize,
    trunk: Vec<TrunkLayer>,
    /// Residual blocks after the trunk (roadmap 3.6), empty for every
    /// network trained before this feature existed (`res_blocks = 0`).
    res: Vec<ResBlock>,
    head: HeadLayer,
    /// Most active entries any layer input can have: `max(input_len, every
    /// trunk layer's out_features)` -- a residual block's width is always
    /// the last trunk layer's `out_features`, already covered by this same
    /// maximum, so it does not need its own accounting.
    max_width: usize,
}

fn tensor<'data>(
    tensors: &SafeTensors<'data>,
    name: &str,
) -> Result<TensorView<'data>, NativeNetError> {
    tensors
        .tensor(name)
        .map_err(|_| NativeNetError::MissingTensor(name.to_string()))
}

fn f32_data(view: &TensorView<'_>, name: &str) -> Result<Vec<f32>, NativeNetError> {
    if view.dtype() != Dtype::F32 {
        return Err(NativeNetError::UnexpectedDtype {
            tensor: name.to_string(),
            found: view.dtype().to_string(),
        });
    }
    Ok(view
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect())
}

fn check_shape(view_shape: &[usize], name: &str, expected: &[usize]) -> Result<(), NativeNetError> {
    if view_shape != expected {
        return Err(NativeNetError::ShapeMismatch {
            tensor: name.to_string(),
            expected: expected.to_vec(),
            found: view_shape.to_vec(),
        });
    }
    Ok(())
}

/// Transposes a row-major `[out][in]` matrix into `[in][out_padded]`, the
/// layout [`TrunkLayer`] stores weights in; columns `out_features..
/// out_padded` stay zero.
fn transpose(flat: &[f32], out_features: usize, in_features: usize, out_padded: usize) -> Vec<f32> {
    let mut t = vec![0.0f32; in_features * out_padded];
    for o in 0..out_features {
        for i in 0..in_features {
            t[i * out_padded + o] = flat[o * in_features + i];
        }
    }
    t
}

/// Number of trailing digits `k` such that `trunk.{2k}.weight` names appear
/// in `names`, i.e. the trunk depth `K`. Errors if the even indices found
/// are not exactly the contiguous run `0, 2, .., 2*(K-1)`, or if there are
/// none at all.
fn trunk_depth(names: &[&str]) -> Result<usize, NativeNetError> {
    let mut evens: Vec<usize> = names
        .iter()
        .filter_map(|n| n.strip_prefix("trunk.")?.strip_suffix(".weight"))
        .filter_map(|idx| idx.parse::<usize>().ok())
        .filter(|idx| idx % 2 == 0)
        .collect();
    evens.sort_unstable();
    evens.dedup();
    if evens.is_empty() {
        return Err(NativeNetError::MalformedTrunk(
            "no trunk.{k}.weight tensor found (need at least one trunk layer)".to_string(),
        ));
    }
    let k = evens.len();
    let expected: Vec<usize> = (0..k).map(|i| 2 * i).collect();
    if evens != expected {
        return Err(NativeNetError::MalformedTrunk(format!(
            "trunk layer indices are {evens:?}, expected the contiguous even run {expected:?}"
        )));
    }
    Ok(k)
}

/// Number of residual blocks (roadmap 3.6) whose `res.{i}.fc1.weight` names
/// appear in `names`, i.e. `N` such that indices `0..N` are all present.
/// Returns `0` if none are present at all (residual blocks are optional,
/// `res_blocks = 0` the default and every network trained before this
/// feature existed). Errors if the indices found are not exactly the
/// contiguous run `0, 1, .., N-1` -- a gap.
fn res_block_count(names: &[&str]) -> Result<usize, NativeNetError> {
    let mut indices: Vec<usize> = names
        .iter()
        .filter_map(|n| n.strip_prefix("res.")?.strip_suffix(".fc1.weight"))
        .filter_map(|idx| idx.parse::<usize>().ok())
        .collect();
    indices.sort_unstable();
    indices.dedup();
    if indices.is_empty() {
        return Ok(0);
    }
    let n = indices.len();
    let expected: Vec<usize> = (0..n).collect();
    if indices != expected {
        return Err(NativeNetError::MalformedResBlocks(format!(
            "residual block indices are {indices:?}, expected the contiguous run {expected:?} \
             starting from 0"
        )));
    }
    Ok(n)
}

impl MlpWeights {
    /// Loads and validates `path` as a `.safetensors` `PolicyValueMarginNet`
    /// state dict: every trunk layer's input width chains from the
    /// previous layer's output width (the first from the input width, which
    /// must be [`tk_nnue::encoding::INPUT_LEN`] or
    /// [`tk_nnue::az_encoding::AZ_INPUT_LEN`] and decides which encoding
    /// the network is evaluated on), every tensor is `F32`, and no
    /// tensor outside the fixed name set (`trunk.{2k}.{weight,bias}` for
    /// `k = 0..K`, `{policy,value,margin}_head.{weight,bias}`) is present.
    ///
    /// # Errors
    ///
    /// See [`NativeNetError`]'s variants.
    pub(crate) fn load(path: impl AsRef<Path>) -> Result<Self, NativeNetError> {
        let raw = std::fs::read(path.as_ref()).map_err(|e| NativeNetError::Io(e.to_string()))?;
        let tensors =
            SafeTensors::deserialize(&raw).map_err(|e| NativeNetError::Parse(e.to_string()))?;
        let names = tensors.names();

        let depth = trunk_depth(&names)?;

        let mut trunk = Vec::with_capacity(depth);
        let first_name = "trunk.0.weight";
        let first_view = tensor(&tensors, first_name)?;
        let input_len = match *first_view.shape() {
            [_, found] if found == INPUT_LEN || found == AZ_INPUT_LEN => found,
            [_, found] => return Err(NativeNetError::UnsupportedInputWidth { found }),
            ref shape => {
                return Err(NativeNetError::ShapeMismatch {
                    tensor: first_name.to_string(),
                    expected: vec![0, INPUT_LEN],
                    found: shape.to_vec(),
                })
            }
        };
        let mut in_features = input_len;
        let mut max_width = input_len;
        for k in 0..depth {
            let weight_name = format!("trunk.{}.weight", 2 * k);
            let bias_name = format!("trunk.{}.bias", 2 * k);
            let weight_view = tensor(&tensors, &weight_name)?;
            let shape = weight_view.shape().to_vec();
            if shape.len() != 2 {
                return Err(NativeNetError::ShapeMismatch {
                    tensor: weight_name,
                    expected: vec![0, in_features],
                    found: shape,
                });
            }
            let out_features = shape[0];
            check_shape(&shape, &weight_name, &[out_features, in_features])?;
            let weight_flat = f32_data(&weight_view, &weight_name)?;

            let bias_view = tensor(&tensors, &bias_name)?;
            check_shape(bias_view.shape(), &bias_name, &[out_features])?;
            let bias = f32_data(&bias_view, &bias_name)?;

            max_width = max_width.max(out_features);
            let out_padded = out_features.div_ceil(TRUNK_TILE) * TRUNK_TILE;
            let mut bias = bias;
            bias.resize(out_padded, 0.0);
            trunk.push(TrunkLayer {
                out_features,
                out_padded,
                weight_t: transpose(&weight_flat, out_features, in_features, out_padded),
                bias,
            });
            in_features = out_features;
        }
        let hidden = in_features;
        let policy_len = tk_core::MAX_PITS_PER_SIDE;

        let res_blocks = res_block_count(&names)?;
        let res_out_padded = hidden.div_ceil(TRUNK_TILE) * TRUNK_TILE;
        let mut res = Vec::with_capacity(res_blocks);
        for i in 0..res_blocks {
            let fc1_weight_name = format!("res.{i}.fc1.weight");
            let fc1_bias_name = format!("res.{i}.fc1.bias");
            let fc2_weight_name = format!("res.{i}.fc2.weight");
            let fc2_bias_name = format!("res.{i}.fc2.bias");

            let fc1_weight_view = tensor(&tensors, &fc1_weight_name)?;
            check_shape(fc1_weight_view.shape(), &fc1_weight_name, &[hidden, hidden])?;
            let fc1_weight_flat = f32_data(&fc1_weight_view, &fc1_weight_name)?;

            let fc1_bias_view = tensor(&tensors, &fc1_bias_name)?;
            check_shape(fc1_bias_view.shape(), &fc1_bias_name, &[hidden])?;
            let mut fc1_bias = f32_data(&fc1_bias_view, &fc1_bias_name)?;
            fc1_bias.resize(res_out_padded, 0.0);

            let fc2_weight_view = tensor(&tensors, &fc2_weight_name)?;
            check_shape(fc2_weight_view.shape(), &fc2_weight_name, &[hidden, hidden])?;
            let fc2_weight_flat = f32_data(&fc2_weight_view, &fc2_weight_name)?;

            let fc2_bias_view = tensor(&tensors, &fc2_bias_name)?;
            check_shape(fc2_bias_view.shape(), &fc2_bias_name, &[hidden])?;
            let mut fc2_bias = f32_data(&fc2_bias_view, &fc2_bias_name)?;
            fc2_bias.resize(res_out_padded, 0.0);

            res.push(ResBlock {
                fc1: TrunkLayer {
                    out_features: hidden,
                    out_padded: res_out_padded,
                    weight_t: transpose(&fc1_weight_flat, hidden, hidden, res_out_padded),
                    bias: fc1_bias,
                },
                fc2_weight_t: transpose(&fc2_weight_flat, hidden, hidden, res_out_padded),
                fc2_bias,
                width: hidden,
                out_padded: res_out_padded,
            });
        }

        let load_head_weight =
            |name: &str, expected: &[usize]| -> Result<Vec<f32>, NativeNetError> {
                let view = tensor(&tensors, name)?;
                check_shape(view.shape(), name, expected)?;
                f32_data(&view, name)
            };
        let policy_w = load_head_weight("policy_head.weight", &[policy_len, hidden])?;
        let policy_b = load_head_weight("policy_head.bias", &[policy_len])?;
        let value_w = load_head_weight("value_head.weight", &[1, hidden])?;
        let value_b = load_head_weight("value_head.bias", &[1])?;
        let margin_w = load_head_weight("margin_head.weight", &[1, hidden])?;
        let margin_b = load_head_weight("margin_head.bias", &[1])?;

        // Every tensor name this architecture expects, so an extra one left
        // over (e.g. a stale head from a previous architecture) is caught
        // rather than silently ignored (ADR 0021 D7).
        let mut expected_names: Vec<String> = Vec::with_capacity(2 * depth + 4 * res_blocks + 6);
        for k in 0..depth {
            expected_names.push(format!("trunk.{}.weight", 2 * k));
            expected_names.push(format!("trunk.{}.bias", 2 * k));
        }
        for i in 0..res_blocks {
            expected_names.push(format!("res.{i}.fc1.weight"));
            expected_names.push(format!("res.{i}.fc1.bias"));
            expected_names.push(format!("res.{i}.fc2.weight"));
            expected_names.push(format!("res.{i}.fc2.bias"));
        }
        for head in ["policy_head", "value_head", "margin_head"] {
            expected_names.push(format!("{head}.weight"));
            expected_names.push(format!("{head}.bias"));
        }
        for name in &names {
            if !expected_names.iter().any(|e| e == name) {
                return Err(NativeNetError::UnexpectedTensor((*name).to_string()));
            }
        }

        // Fuse the three heads into one [hidden][HEAD_WIDTH] matrix: pack
        // policy into columns 0..9, value into column 9, margin into
        // column 10, leave 11..16 at zero.
        let mut fused_out = vec![0.0f32; hidden * HEAD_WIDTH];
        for h in 0..hidden {
            for p in 0..policy_len {
                fused_out[h * HEAD_WIDTH + p] = policy_w[p * hidden + h];
            }
            fused_out[h * HEAD_WIDTH + VALUE_COLUMN] = value_w[h];
            fused_out[h * HEAD_WIDTH + MARGIN_COLUMN] = margin_w[h];
        }
        let mut bias = [0.0f32; HEAD_WIDTH];
        bias[..policy_len].copy_from_slice(&policy_b);
        bias[VALUE_COLUMN] = value_b[0];
        bias[MARGIN_COLUMN] = margin_b[0];

        Ok(MlpWeights {
            input_len,
            trunk,
            res,
            head: HeadLayer {
                weight_t: fused_out,
                bias,
            },
            max_width,
        })
    }

    /// Runs the forward pass on one already-encoded input. See
    /// [`ForwardScratch`] for what `scratch` must hold on entry (its
    /// contents are otherwise irrelevant, no state leaks between calls).
    fn forward(&self, input: &[f32], scratch: &mut ForwardScratch) -> NetEval {
        debug_assert_eq!(input.len(), self.input_len);
        let (part0, rest) = scratch.active.split_at_mut(self.max_width);
        let (part1, part2) = rest.split_at_mut(self.max_width);
        let mut cur = part0;
        let mut nxt = part1;

        let mut n = gather_active(input, cur);
        for layer in &self.trunk {
            n = layer.forward_relu(&cur[..n], nxt);
            std::mem::swap(&mut cur, &mut nxt);
        }

        if !self.res.is_empty() {
            // `width` is the same for every residual block (the last
            // trunk layer's `out_features`), so any block's `width` does.
            let width = self.res[0].width;
            let (h_dense, y_dense) = scratch.dense.split_at_mut(self.max_width);
            h_dense[..width].fill(0.0);
            for &(i, x) in &cur[..n] {
                h_dense[i as usize] = x;
            }
            for block in &self.res {
                n = block.forward(&cur[..n], h_dense, &mut y_dense[..width], part2, nxt);
                std::mem::swap(&mut cur, &mut nxt);
            }
        }

        let head_out = self.head.forward(&cur[..n]);

        let mut policy_logits = [0.0f32; tk_core::MAX_PITS_PER_SIDE];
        policy_logits.copy_from_slice(&head_out[..tk_core::MAX_PITS_PER_SIDE]);
        NetEval {
            policy_logits,
            value: head_out[VALUE_COLUMN].tanh(),
            margin: head_out[MARGIN_COLUMN],
        }
    }

    /// A zeroed scratch buffer for [`MlpWeights::forward`], sized to
    /// exactly what this network needs (see [`ForwardScratch`]'s doc
    /// comment): no larger than the pre-roadmap-3.6 `2 * max_width` when
    /// there are no residual blocks.
    fn scratch(&self) -> ForwardScratch {
        if self.res.is_empty() {
            ForwardScratch {
                active: vec![(0, 0.0); 2 * self.max_width],
                dense: Vec::new(),
            }
        } else {
            ForwardScratch {
                active: vec![(0, 0.0); 3 * self.max_width],
                dense: vec![0.0; 2 * self.max_width],
            }
        }
    }

    /// Width of the input vector this network reads.
    pub(crate) fn input_len(&self) -> usize {
        self.input_len
    }

    /// Evaluates one already-encoded input of exactly
    /// [`MlpWeights::input_len`] values.
    pub(crate) fn evaluate_input(&self, input: &[f32]) -> NetEval {
        assert_eq!(
            input.len(),
            self.input_len,
            "input width does not match the network's first layer"
        );
        self.forward(input, &mut self.scratch())
    }

    /// Evaluates every input in `inputs` (consecutive vectors of
    /// [`MlpWeights::input_len`] values each), one after another through the
    /// same kernel as [`MlpWeights::evaluate_input`] (so each result is
    /// bit-identical to evaluating that input alone), with one scratch
    /// buffer shared by the whole batch.
    pub(crate) fn evaluate_batch_inputs(&self, inputs: &[f32]) -> Vec<NetEval> {
        assert_eq!(
            inputs.len() % self.input_len,
            0,
            "batch length is not a multiple of the network's input width"
        );
        let mut scratch = self.scratch();
        inputs
            .chunks_exact(self.input_len)
            .map(|input| self.forward(input, &mut scratch))
            .collect()
    }
}
