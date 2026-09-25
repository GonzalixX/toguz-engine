//! In-process Rust forward pass for the policy/value/margin network
//! (roadmap item 2.1), loaded from a `.safetensors` file with the exact
//! `state_dict` tensor names `python/az/model.py`'s `PolicyValueMarginNet`
//! produces: `trunk.{2k}.weight`/`trunk.{2k}.bias` for `k = 0..K` (a stack
//! of `Linear + ReLU` pairs, `ReLU` sitting at the odd indices `torch`
//! numbers but never storing parameters of its own), and
//! `policy_head`/`value_head`/`margin_head` `.weight`/`.bias`.
//!
//! This replaces one ONNX Runtime session (`crate::PolicyValueNet`'s other
//! backend) with plain float arithmetic over `Vec<f32>`, no external
//! runtime, no GPU, tuned for the CPU that actually runs self-play and the
//! arena.

use std::fmt;
use std::path::Path;

use safetensors::tensor::{Dtype, SafeTensors, TensorView};

use tk_nnue::encoding::INPUT_LEN;

use crate::NetEval;

/// Number of columns the fused head matrix is padded to: 9 policy logits +
/// 1 value + 1 margin + 5 unused columns, so every head shares one axpy
/// pass over a 16-wide contiguous accumulator.
const HEAD_WIDTH: usize = 16;
/// Column of the fused head output holding the value head's raw output
/// (before `tanh`).
const VALUE_COLUMN: usize = 9;
/// Column of the fused head output holding the margin head's raw output.
const MARGIN_COLUMN: usize = 10;

/// Number of positions [`MlpWeights::evaluate_batch_inputs`] processes
/// together in one weight-row-outer-loop pass over the trunk.
///
/// Chosen for two independent reasons that happen to agree:
/// - It is exactly the batch size `search_gumbel` sends per round (ADR
///   0016), so the common caller never splits into more than one tile.
/// - For the champion architecture's widest layer (`hidden=256`, see
///   `python/az/model.py`), one tile needs two `TILE * 256 * 4` byte
///   ping-pong buffers (activations in, activations out): `16 * 256 * 4 *
///   2 = 32 KiB`, comfortably inside a typical 32-48 KiB L1 data cache, so
///   both the row being streamed from `weight_t` and the tile's worth of
///   activations stay cache-resident for the whole inner loop. A wider
///   future network (say `hidden=1024`) would still fit `16 * 1024 * 4 * 2
///   = 128 KiB` inside a typical 256 KiB-1 MiB L2, so the same constant
///   keeps working, just one cache level down.
const TILE: usize = 16;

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

/// One `Linear + ReLU` trunk layer, weight stored TRANSPOSED
/// (`[in_features][out_features]`, contiguous by input index) so the
/// forward pass can compute it in axpy form: iterate over the input's
/// non-zero entries and accumulate `x[i] * row_i` into a contiguous output
/// slice, which autovectorises without touching a bounds check.
struct TrunkLayer {
    in_features: usize,
    out_features: usize,
    /// `[in_features][out_features]`, flattened row-major.
    weight_t: Vec<f32>,
    bias: Vec<f32>,
}

impl TrunkLayer {
    /// `out := bias + sum_i input[i] * weight_t[i]` for `input[i] != 0.0`,
    /// followed by `ReLU` in place. `out.len()` must equal
    /// `self.out_features` and `input.len()` must equal `self.in_features`.
    fn forward_relu(&self, input: &[f32], out: &mut [f32]) {
        debug_assert_eq!(input.len(), self.in_features);
        debug_assert_eq!(out.len(), self.out_features);
        out.copy_from_slice(&self.bias);
        for (i, &xi) in input.iter().enumerate() {
            if xi == 0.0 {
                continue;
            }
            let row = &self.weight_t[i * self.out_features..(i + 1) * self.out_features];
            for (o, &w) in out.iter_mut().zip(row.iter()) {
                *o += xi * w;
            }
        }
        for o in out.iter_mut() {
            *o = o.max(0.0);
        }
    }

    /// Same computation as [`TrunkLayer::forward_relu`], for up to
    /// `tile_len` positions at once, with the loop nest inverted so each
    /// row of `weight_t` is read from memory once and applied to every
    /// position in the tile, instead of re-reading the whole weight matrix
    /// once per position.
    ///
    /// `act`/`out` are row-major buffers with a fixed row stride of
    /// `stride` positions apart (`stride` must be at least
    /// `max(self.in_features, self.out_features)`, i.e. the network's
    /// widest layer, so every layer's rows fit in one shared buffer);
    /// only rows `0..tile_len`, columns `0..in_features` of `act` and
    /// `0..out_features` of `out` are read/written. For a fixed row `b`
    /// this accumulates `bias` then `input[i] * weight_t[i]` for `i`
    /// ascending, skipping exact zeros -- the exact same order and the
    /// exact same floating-point operations as [`TrunkLayer::forward_relu`]
    /// on that row alone, so the two are bit-identical.
    fn forward_relu_tile(&self, act: &[f32], out: &mut [f32], stride: usize, tile_len: usize) {
        debug_assert!(tile_len <= stride.min(act.len() / stride.max(1)));
        debug_assert!(stride >= self.in_features);
        debug_assert!(stride >= self.out_features);
        for b in 0..tile_len {
            out[b * stride..b * stride + self.out_features].copy_from_slice(&self.bias);
        }
        for i in 0..self.in_features {
            let row = &self.weight_t[i * self.out_features..(i + 1) * self.out_features];
            for b in 0..tile_len {
                let xi = act[b * stride + i];
                if xi == 0.0 {
                    continue;
                }
                let out_row = &mut out[b * stride..b * stride + self.out_features];
                for (o, &w) in out_row.iter_mut().zip(row.iter()) {
                    *o += xi * w;
                }
            }
        }
        for b in 0..tile_len {
            for o in out[b * stride..b * stride + self.out_features].iter_mut() {
                *o = o.max(0.0);
            }
        }
    }
}

/// The three heads fused into one `[in_features][HEAD_WIDTH]` matrix:
/// columns `0..9` are the policy logits, column `9` the value head's raw
/// output (before `tanh`), column `10` the margin head, columns `11..16`
/// unused padding kept at zero so the axpy loop stays a fixed 16-wide
/// contiguous slice regardless of `MAX_PITS_PER_SIDE`.
struct HeadLayer {
    in_features: usize,
    /// `[in_features][HEAD_WIDTH]`, flattened row-major.
    weight_t: Vec<f32>,
    bias: [f32; HEAD_WIDTH],
}

impl HeadLayer {
    /// Same axpy shape as [`TrunkLayer::forward_relu`], but no activation
    /// applied here: `tanh` on the value column is the caller's job (the
    /// margin and policy columns stay raw).
    fn forward(&self, input: &[f32], out: &mut [f32; HEAD_WIDTH]) {
        debug_assert_eq!(input.len(), self.in_features);
        *out = self.bias;
        for (i, &xi) in input.iter().enumerate() {
            if xi == 0.0 {
                continue;
            }
            let row = &self.weight_t[i * HEAD_WIDTH..(i + 1) * HEAD_WIDTH];
            for (o, &w) in out.iter_mut().zip(row.iter()) {
                *o += xi * w;
            }
        }
    }
}

/// A policy/value/margin network loaded from a `.safetensors` file,
/// evaluated by a plain-`f32` forward pass on the calling thread -- no
/// external inference runtime.
pub(crate) struct MlpWeights {
    trunk: Vec<TrunkLayer>,
    head: HeadLayer,
    /// Widest buffer the forward pass ever needs: `max(INPUT_LEN, every
    /// trunk layer's out_features)`. `HEAD_WIDTH` is always smaller than
    /// any real trunk width, so it is not part of this maximum.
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

/// Transposes a row-major `[out][in]` matrix into `[in][out]`, the layout
/// [`TrunkLayer`]/[`HeadLayer`] store weights in.
fn transpose(flat: &[f32], out_features: usize, in_features: usize) -> Vec<f32> {
    let mut t = vec![0.0f32; flat.len()];
    for o in 0..out_features {
        for i in 0..in_features {
            t[i * out_features + o] = flat[o * in_features + i];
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

impl MlpWeights {
    /// Loads and validates `path` as a `.safetensors` `PolicyValueMarginNet`
    /// state dict: every trunk layer's input width chains from the
    /// previous layer's output width (the first from
    /// [`tk_nnue::encoding::INPUT_LEN`]), every tensor is `F32`, and no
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
        let mut in_features = INPUT_LEN;
        let mut max_width = INPUT_LEN;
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
            trunk.push(TrunkLayer {
                in_features,
                out_features,
                weight_t: transpose(&weight_flat, out_features, in_features),
                bias,
            });
            in_features = out_features;
        }
        let hidden = in_features;
        let policy_len = tk_core::MAX_PITS_PER_SIDE;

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
        let mut expected_names: Vec<String> = Vec::with_capacity(2 * depth + 6);
        for k in 0..depth {
            expected_names.push(format!("trunk.{}.weight", 2 * k));
            expected_names.push(format!("trunk.{}.bias", 2 * k));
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
            trunk,
            head: HeadLayer {
                in_features: hidden,
                weight_t: fused_out,
                bias,
            },
            max_width,
        })
    }

    /// Runs the forward pass on a single already-encoded input, writing
    /// into caller-owned scratch buffers so a batch can reuse them across
    /// positions without allocating per position.
    ///
    /// `scratch_a`/`scratch_b` must each have length at least
    /// `self.max_width`; their contents on entry are irrelevant.
    fn forward_into(
        &self,
        input: &[f32; INPUT_LEN],
        scratch_a: &mut [f32],
        scratch_b: &mut [f32],
    ) -> NetEval {
        // Ping-pong via `mem::swap` on the two `&mut [f32]` bindings after
        // each round, always reading `buf_a` and writing `buf_b` (except
        // round 0, which reads `input` instead): no reference is ever
        // carried *across* a round, so each round's borrows of `buf_a`/
        // `buf_b` start and end entirely within that round, and `swap`
        // afterwards sees no outstanding borrow to conflict with -- the
        // standard safe double-buffering idiom, no `unsafe` needed.
        let mut buf_a = scratch_a;
        let mut buf_b = scratch_b;
        let mut prev_out_features = 0usize;
        for (i, layer) in self.trunk.iter().enumerate() {
            let round_input: &[f32] = if i == 0 {
                input
            } else {
                &buf_a[..prev_out_features]
            };
            let out = &mut buf_b[..layer.out_features];
            layer.forward_relu(round_input, out);
            prev_out_features = layer.out_features;
            std::mem::swap(&mut buf_a, &mut buf_b);
        }
        let current: &[f32] = &buf_a[..prev_out_features];

        let mut head_out = [0.0f32; HEAD_WIDTH];
        self.head.forward(current, &mut head_out);

        let mut policy_logits = [0.0f32; tk_core::MAX_PITS_PER_SIDE];
        policy_logits.copy_from_slice(&head_out[..tk_core::MAX_PITS_PER_SIDE]);
        NetEval {
            policy_logits,
            value: head_out[VALUE_COLUMN].tanh(),
            margin: head_out[MARGIN_COLUMN],
        }
    }

    /// Evaluates `input` with two freshly allocated scratch buffers -- for
    /// single, non-batched calls ([`crate::PolicyValueNet::evaluate_input`])
    /// where reuse across positions does not apply.
    pub(crate) fn evaluate_input(&self, input: &[f32; INPUT_LEN]) -> NetEval {
        let mut a = vec![0.0f32; self.max_width];
        let mut b = vec![0.0f32; self.max_width];
        self.forward_into(input, &mut a, &mut b)
    }

    /// Evaluates every input in `inputs`, processing it [`TILE`] positions
    /// at a time with the trunk's weight-row-outer-loop kernel
    /// ([`TrunkLayer::forward_relu_tile`]): each weight row is streamed
    /// from memory once per tile instead of once per position, which is
    /// the whole point at the batch sizes `search_gumbel` actually sends
    /// (`benches/RESULTS.md`, 2026-09-25).
    ///
    /// Allocates exactly one pair of `TILE * self.max_width` scratch
    /// buffers (the activation ping-pong), reused across every tile of the
    /// batch -- no per-position allocation, no per-tile allocation beyond
    /// the first.
    pub(crate) fn evaluate_batch_inputs(&self, inputs: &[[f32; INPUT_LEN]]) -> Vec<NetEval> {
        if inputs.is_empty() {
            return Vec::new();
        }
        let stride = self.max_width;
        let mut buf_a = vec![0.0f32; TILE * stride];
        let mut buf_b = vec![0.0f32; TILE * stride];
        let mut results = Vec::with_capacity(inputs.len());

        for chunk in inputs.chunks(TILE) {
            let tile_len = chunk.len();
            for (b, input) in chunk.iter().enumerate() {
                buf_a[b * stride..b * stride + INPUT_LEN].copy_from_slice(input);
            }

            // Same ping-pong idiom as `forward_into`: each round reads
            // `cur` and writes `nxt`, then the two bindings swap, so no
            // reference is ever carried across a round and the borrow
            // checker sees no conflict -- no `unsafe` needed.
            let mut cur: &mut [f32] = &mut buf_a;
            let mut nxt: &mut [f32] = &mut buf_b;
            let mut out_features = INPUT_LEN;
            for layer in &self.trunk {
                layer.forward_relu_tile(cur, nxt, stride, tile_len);
                out_features = layer.out_features;
                std::mem::swap(&mut cur, &mut nxt);
            }

            // The head is only 16 columns wide (one row is 64 bytes), so
            // re-streaming it once per position rather than tiling it too
            // costs far less than the trunk did; reusing `HeadLayer::
            // forward` here keeps this bit-identical with the
            // single-position path by construction instead of by a second,
            // separately-maintained tiled head kernel.
            for b in 0..tile_len {
                let row = &cur[b * stride..b * stride + out_features];
                let mut head_out = [0.0f32; HEAD_WIDTH];
                self.head.forward(row, &mut head_out);
                let mut policy_logits = [0.0f32; tk_core::MAX_PITS_PER_SIDE];
                policy_logits.copy_from_slice(&head_out[..tk_core::MAX_PITS_PER_SIDE]);
                results.push(NetEval {
                    policy_logits,
                    value: head_out[VALUE_COLUMN].tanh(),
                    margin: head_out[MARGIN_COLUMN],
                });
            }
        }
        results
    }
}
