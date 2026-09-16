//! Quantised integer inference over `safetensors` weights (Fase 4, Paso 4,
//! ADR 0015 D3/D4).
//!
//! [`QuantizedNetwork`] loads the fixed four-layer architecture (`fc1(237
//! -> 512)` -> clipped ReLU -> `fc2(512 -> 32)` -> clipped ReLU -> `fc3(32 ->
//! 32)` -> clipped ReLU -> `fc4(32 -> 1)`, linear) from a `.safetensors`
//! file and evaluates an already-encoded input vector
//! ([`crate::encoding::encode`]) entirely in integer arithmetic, matching
//! PyTorch's floating-point inference within the tolerance fixed by ADR
//! 0015 D3 (`tests/correspondence.rs`).

use std::fmt;
use std::path::Path;

use safetensors::tensor::{Dtype, SafeTensors, TensorView};

use crate::encoding::INPUT_LEN;

/// Single scale factor (a power of two) applied uniformly to every weight,
/// activation and bias in the network (ADR 0015 D3).
///
/// `64` is the starting point the ADR names; raised to `128` then `256`
/// after the correspondence test (`tests/correspondence.rs`) showed `64`
/// exceeded the tolerance (MAE 1.05 stones, max error 6.46 stones over the
/// 300 fixture cases) and `128` still failed on max error alone (MAE 0.35,
/// max 3.33 stones, tolerance is 3.0). `256` passes comfortably (MAE 0.18,
/// max 1.18 stones) -- documented here rather than tuned away in silence
/// (ADR 0015 D3).
pub const QSCALE: i32 = 256;

const HIDDEN_1: usize = 512;
const HIDDEN_2: usize = 32;
const HIDDEN_3: usize = 32;
const OUTPUT: usize = 1;

const EXPECTED_INPUT_LEN: &str = "237";
const EXPECTED_HIDDEN: &str = "512,32,32";

/// Why a `.safetensors` weights file could not be loaded as a
/// [`QuantizedNetwork`].
#[derive(Debug)]
pub enum NnueError {
    /// The file could not be read from disk.
    Io(String),
    /// `safetensors` could not parse the file's header/body.
    Parse(String),
    /// A required metadata key is absent from the file's header.
    MissingMetadata(&'static str),
    /// A metadata value does not match what this fixed architecture
    /// expects.
    MetadataMismatch {
        /// The metadata key that mismatched.
        key: &'static str,
        /// Value this build of `tk-nnue` expects.
        expected: &'static str,
        /// Value actually stored in the file.
        found: String,
    },
    /// A tensor this architecture requires is absent from the file.
    MissingTensor(&'static str),
    /// A tensor's dtype is not `F32`.
    UnexpectedDtype {
        /// The tensor's name.
        tensor: &'static str,
        /// Dtype found, formatted for display.
        found: String,
    },
    /// A tensor's shape does not match this fixed architecture.
    ShapeMismatch {
        /// The tensor's name.
        tensor: &'static str,
        /// Shape this build expects (`[out_features, in_features]` for a
        /// weight, `[out_features]` for a bias).
        expected: Vec<usize>,
        /// Shape actually found in the file.
        found: Vec<usize>,
    },
}

impl fmt::Display for NnueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NnueError::Io(e) => write!(f, "cannot read NNUE weights file: {e}"),
            NnueError::Parse(e) => write!(f, "cannot parse NNUE weights file: {e}"),
            NnueError::MissingMetadata(key) => {
                write!(f, "NNUE weights file is missing metadata key {key:?}")
            }
            NnueError::MetadataMismatch {
                key,
                expected,
                found,
            } => write!(
                f,
                "NNUE weights file metadata {key:?} is {found:?}, this build expects {expected:?}"
            ),
            NnueError::MissingTensor(name) => {
                write!(f, "NNUE weights file is missing tensor {name:?}")
            }
            NnueError::UnexpectedDtype { tensor, found } => write!(
                f,
                "tensor {tensor:?} in NNUE weights file has dtype {found}, expected F32"
            ),
            NnueError::ShapeMismatch {
                tensor,
                expected,
                found,
            } => write!(
                f,
                "tensor {tensor:?} in NNUE weights file has shape {found:?}, expected {expected:?}"
            ),
        }
    }
}

impl std::error::Error for NnueError {}

/// Rounds `n / d` to the nearest integer, correctly for a negative `n`
/// (`d` is always positive: a scale factor).
fn round_div(n: i64, d: i64) -> i64 {
    debug_assert!(d > 0);
    if n >= 0 {
        (n + d / 2) / d
    } else {
        -((-n + d / 2) / d)
    }
}

/// Quantises a real value `x` known to lie in `[0, 1]` (every input feature
/// and every clipped-ReLU activation, by construction) into `[0, QSCALE]`.
fn quantize_unit(x: f32) -> i16 {
    (x * QSCALE as f32).round() as i16
}

/// Quantises a real weight, saturating to `i16` range first (ADR 0015 D3
/// Paso 4 spec: trained weights should never actually be this large, but
/// the cast must not panic if one somehow were).
fn quantize_weight(w: f32) -> i16 {
    (w * QSCALE as f32)
        .round()
        .clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16
}

/// Quantises a real bias at the doubled scale `QSCALE^2` (it is added
/// directly to a `x_q * w_q` accumulator, which already lives at that
/// scale), saturating to `i32` range defensively.
fn quantize_bias(b: f32) -> i32 {
    let scale = f64::from(QSCALE) * f64::from(QSCALE);
    (f64::from(b) * scale)
        .round()
        .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

/// One fully-connected layer, weights and biases already quantised
/// (row-major `[out_features][in_features]`).
struct Layer {
    in_features: usize,
    out_features: usize,
    weights: Vec<i16>,
    biases: Vec<i32>,
}

impl Layer {
    /// Loads and quantises `weight_name`/`bias_name` from `tensors`,
    /// checking their shapes are exactly `[out_features, in_features]` and
    /// `[out_features]` respectively.
    fn load(
        tensors: &SafeTensors,
        weight_name: &'static str,
        bias_name: &'static str,
        in_features: usize,
        out_features: usize,
    ) -> Result<Layer, NnueError> {
        let weight_view = tensor(tensors, weight_name)?;
        check_shape(&weight_view, weight_name, &[out_features, in_features])?;
        let weight_floats = f32_data(weight_view, weight_name)?;
        let weights: Vec<i16> = weight_floats.iter().map(|&w| quantize_weight(w)).collect();

        let bias_view = tensor(tensors, bias_name)?;
        check_shape(&bias_view, bias_name, &[out_features])?;
        let bias_floats = f32_data(bias_view, bias_name)?;
        let biases: Vec<i32> = bias_floats.iter().map(|&b| quantize_bias(b)).collect();

        Ok(Layer {
            in_features,
            out_features,
            weights,
            biases,
        })
    }

    /// Output neuron `j`'s raw `sum(x_q * w_q) + b_q` accumulator (scale
    /// `QSCALE^2`), before any rescaling.
    ///
    /// The accumulator is `i32`, not `i64`, and the arithmetic is plain
    /// `+`/`*`: an `i16 * i16 -> i32` multiply-accumulate is the shape LLVM
    /// can autovectorise (8 lanes per instruction with AVX2), a 64-bit one
    /// is not, and this loop is the whole cost of an evaluation.
    ///
    /// Overflow is impossible in practice and not guarded by hand. Inputs
    /// and activations live in `[0, QSCALE]` and the widest layer is `fc1`
    /// (`237` inputs), so the bound is `237 * QSCALE * max|w_q|`; with the
    /// real trained weights of `experiments/nets/kazakh/nnue-v1` that is
    /// `≈ 7.8e7`, 27 times below `i32::MAX`. A network whose weights broke
    /// that bound would be caught by the overflow checks that `dev`/`test`
    /// builds enable (this workspace does not turn them off), which panic
    /// rather than wrap: `cargo test` is the safety net, so the hot path
    /// stays free of `checked_`/`saturating_` calls.
    fn dot(&self, input: &[i16], j: usize) -> i32 {
        let row = &self.weights[j * self.in_features..(j + 1) * self.in_features];
        let mut acc = self.biases[j];
        for (&xi, &wi) in input.iter().zip(row.iter()) {
            acc += i32::from(xi) * i32::from(wi);
        }
        acc
    }

    /// Writes every output neuron's raw accumulator (see [`Layer::dot`])
    /// into `out`, which the caller owns: no allocation per call.
    fn accumulate(&self, input: &[i16], out: &mut [i32]) {
        debug_assert_eq!(input.len(), self.in_features);
        debug_assert_eq!(out.len(), self.out_features);
        for (j, slot) in out.iter_mut().enumerate() {
            *slot = self.dot(input, j);
        }
    }

    /// [`Layer::accumulate`] followed by the clipped-ReLU rescale back down
    /// to `[0, QSCALE]`, written into the caller's `out` and ready to feed
    /// the next layer.
    ///
    /// The rescaling division stays in `i64` (one division per output
    /// neuron, nothing like the inner loop's cost).
    fn forward_clipped_relu(&self, input: &[i16], out: &mut [i16]) {
        debug_assert_eq!(input.len(), self.in_features);
        debug_assert_eq!(out.len(), self.out_features);
        for (j, slot) in out.iter_mut().enumerate() {
            let acc = i64::from(self.dot(input, j));
            *slot = round_div(acc, i64::from(QSCALE)).clamp(0, i64::from(QSCALE)) as i16;
        }
    }
}

fn tensor<'data>(
    tensors: &SafeTensors<'data>,
    name: &'static str,
) -> Result<TensorView<'data>, NnueError> {
    tensors
        .tensor(name)
        .map_err(|_| NnueError::MissingTensor(name))
}

fn f32_data(view: TensorView<'_>, name: &'static str) -> Result<Vec<f32>, NnueError> {
    if view.dtype() != Dtype::F32 {
        return Err(NnueError::UnexpectedDtype {
            tensor: name,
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

fn check_shape(
    view: &TensorView<'_>,
    name: &'static str,
    expected: &[usize],
) -> Result<(), NnueError> {
    if view.shape() != expected {
        return Err(NnueError::ShapeMismatch {
            tensor: name,
            expected: expected.to_vec(),
            found: view.shape().to_vec(),
        });
    }
    Ok(())
}

/// The fixed four-layer NNUE architecture (brief §5 Fase 4,
/// `python/nnue/model.py`), loaded from a `.safetensors` file and ready for
/// quantised integer inference (ADR 0015 D3/D4).
pub struct QuantizedNetwork {
    fc1: Layer,
    fc2: Layer,
    fc3: Layer,
    fc4: Layer,
}

impl QuantizedNetwork {
    /// Loads `path` (a `.safetensors` file with `fc1..fc4.{weight,bias}`
    /// tensors and `input_len`/`hidden` metadata matching this
    /// architecture) and quantises every weight and bias to the `QSCALE`
    /// scheme (ADR 0015 D3).
    ///
    /// # Errors
    ///
    /// [`NnueError::Io`] if `path` cannot be read, [`NnueError::Parse`] if
    /// `safetensors` cannot parse its header, [`NnueError::MissingMetadata`]
    /// / [`NnueError::MetadataMismatch`] if `input_len`/`hidden` are absent
    /// or do not match this build's architecture, and
    /// [`NnueError::MissingTensor`] / [`NnueError::UnexpectedDtype`] /
    /// [`NnueError::ShapeMismatch`] if any of the four layers' weight/bias
    /// tensors are absent or shaped differently than expected.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, NnueError> {
        let raw = std::fs::read(path.as_ref()).map_err(|e| NnueError::Io(e.to_string()))?;

        let (_, header) =
            SafeTensors::read_metadata(&raw).map_err(|e| NnueError::Parse(e.to_string()))?;
        let metadata = header
            .metadata()
            .as_ref()
            .ok_or(NnueError::MissingMetadata("input_len"))?;
        check_metadata(metadata, "input_len", EXPECTED_INPUT_LEN)?;
        check_metadata(metadata, "hidden", EXPECTED_HIDDEN)?;

        let tensors =
            SafeTensors::deserialize(&raw).map_err(|e| NnueError::Parse(e.to_string()))?;

        let fc1 = Layer::load(&tensors, "fc1.weight", "fc1.bias", INPUT_LEN, HIDDEN_1)?;
        let fc2 = Layer::load(&tensors, "fc2.weight", "fc2.bias", HIDDEN_1, HIDDEN_2)?;
        let fc3 = Layer::load(&tensors, "fc3.weight", "fc3.bias", HIDDEN_2, HIDDEN_3)?;
        let fc4 = Layer::load(&tensors, "fc4.weight", "fc4.bias", HIDDEN_3, OUTPUT)?;

        Ok(QuantizedNetwork { fc1, fc2, fc3, fc4 })
    }

    /// Evaluates an already-encoded input vector
    /// (`crate::encoding::encode`) with quantised integer inference,
    /// returning the margin as a [`tk_core::Score`] relative to whoever is
    /// to move (the same frame of reference `encode` uses).
    #[must_use]
    pub fn evaluate(&self, input: &[f32; INPUT_LEN]) -> tk_core::Score {
        // Every buffer is a fixed-size array on the stack: the architecture
        // is a compile-time constant, so a leaf evaluation allocates nothing.
        let mut x0 = [0i16; INPUT_LEN];
        for (slot, &v) in x0.iter_mut().zip(input.iter()) {
            *slot = quantize_unit(v);
        }
        let mut x1 = [0i16; HIDDEN_1];
        let mut x2 = [0i16; HIDDEN_2];
        let mut x3 = [0i16; HIDDEN_3];
        let mut out = [0i32; OUTPUT];
        self.fc1.forward_clipped_relu(&x0, &mut x1);
        self.fc2.forward_clipped_relu(&x1, &mut x2);
        self.fc3.forward_clipped_relu(&x2, &mut x3);
        self.fc4.accumulate(&x3, &mut out);

        let scale = f64::from(QSCALE) * f64::from(QSCALE);
        let stones = f64::from(out[0]) / scale;

        let raw = (stones * f64::from(tk_core::Score::PER_STONE)).round();
        tk_core::Score(i16::try_from(raw as i64).unwrap_or(if stones > 0.0 {
            i16::MAX
        } else {
            i16::MIN
        }))
    }

    /// Convenience: [`crate::encoding::encode`] followed by
    /// [`QuantizedNetwork::evaluate`].
    #[must_use]
    pub fn evaluate_position(
        &self,
        rs: &tk_core::Ruleset,
        pos: &tk_core::Position,
    ) -> tk_core::Score {
        self.evaluate(&crate::encoding::encode(rs, pos))
    }
}

fn check_metadata(
    metadata: &std::collections::HashMap<String, String>,
    key: &'static str,
    expected: &'static str,
) -> Result<(), NnueError> {
    let found = metadata.get(key).ok_or(NnueError::MissingMetadata(key))?;
    if found != expected {
        return Err(NnueError::MetadataMismatch {
            key,
            expected,
            found: found.clone(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_div_rounds_half_away_from_zero_on_both_sides() {
        assert_eq!(round_div(5, 2), 3);
        assert_eq!(round_div(4, 2), 2);
        assert_eq!(round_div(-5, 2), -3);
        assert_eq!(round_div(-4, 2), -2);
        assert_eq!(round_div(0, 4), 0);
    }

    #[test]
    fn quantize_unit_covers_the_full_range() {
        assert_eq!(quantize_unit(0.0), 0);
        assert_eq!(quantize_unit(1.0), QSCALE as i16);
        assert_eq!(quantize_unit(0.5), (QSCALE / 2) as i16);
    }

    /// `forward_clipped_relu` rescales by `QSCALE` and clamps to
    /// `[0, QSCALE]`, writing into the caller's buffer. Two output neurons
    /// over two inputs, hand-computed: neuron 0 is `QSCALE * QSCALE +
    /// 0 - QSCALE^2 = 0` before the rescale (clipped at the bottom), neuron
    /// 1 is `QSCALE * 2 * QSCALE` = twice full scale (clipped at the top).
    #[test]
    fn forward_clipped_relu_rescales_and_clamps_into_the_caller_buffer() {
        let layer = Layer {
            in_features: 2,
            out_features: 2,
            weights: vec![QSCALE as i16, 0, 2 * QSCALE as i16, 0],
            biases: vec![-QSCALE * QSCALE, 0],
        };
        let input = [QSCALE as i16, 0];

        let mut out = [-1i16; 2];
        layer.forward_clipped_relu(&input, &mut out);
        assert_eq!(out, [0, QSCALE as i16]);

        let mut raw = [0i32; 2];
        layer.accumulate(&input, &mut raw);
        assert_eq!(raw, [0, 2 * QSCALE * QSCALE]);
    }

    #[test]
    fn quantize_weight_saturates_instead_of_panicking() {
        assert_eq!(quantize_weight(1_000_000.0), i16::MAX);
        assert_eq!(quantize_weight(-1_000_000.0), i16::MIN);
    }
}
