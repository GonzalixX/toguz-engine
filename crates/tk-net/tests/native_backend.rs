//! Tests for the in-process native (`.safetensors`) forward pass (roadmap
//! item 2.1): numerical equivalence against the PyTorch reference
//! implementation, `evaluate`/`evaluate_batch` self-consistency, and load
//! error handling.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use safetensors::tensor::{Dtype, SafeTensors, TensorView};

use tk_core::rng::splitmix64;
use tk_core::{MoveList, Position, Ruleset};
use tk_net::{NativeNetError, NetError, PolicyValueNet};
use tk_nnue::encoding::INPUT_LEN;

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Reads a `[rows, cols]` f32 tensor named `name` out of a `.safetensors`
/// file, as a flat row-major `Vec<f32>`.
fn read_f32_tensor(bytes: &[u8], name: &str) -> (Vec<usize>, Vec<f32>) {
    let tensors = SafeTensors::deserialize(bytes).expect("valid safetensors file");
    let view = tensors.tensor(name).expect("tensor present");
    assert_eq!(view.dtype(), Dtype::F32);
    let shape = view.shape().to_vec();
    let data = view
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect();
    (shape, data)
}

/// Absolute-error accumulator for one output column across every test
/// case, so a failure reports the true worst case instead of stopping at
/// the first mismatch.
#[derive(Default)]
struct MaxAbsError {
    value: f32,
}

impl MaxAbsError {
    fn update(&mut self, a: f32, b: f32) {
        let e = (a - b).abs();
        if e > self.value {
            self.value = e;
        }
    }
}

/// Equivalence tolerance requested by the spec: if the native forward pass
/// cannot meet this because of `f32` summation order, the test reports the
/// measured error and fails rather than silently loosening the bound.
const EQUIV_TOLERANCE: f32 = 1e-5;

#[test]
fn native_backend_matches_pytorch_on_the_real_architecture() {
    let net_path = fixtures_dir().join("equiv_net.safetensors");
    let cases_path = fixtures_dir().join("equiv_cases.safetensors");

    let net = PolicyValueNet::load(&net_path).expect("equiv_net.safetensors should load");

    let cases_bytes = std::fs::read(&cases_path).expect("read equiv_cases.safetensors");
    let (inputs_shape, inputs) = read_f32_tensor(&cases_bytes, "inputs");
    let (policy_shape, policy) = read_f32_tensor(&cases_bytes, "policy");
    let (value_shape, value) = read_f32_tensor(&cases_bytes, "value");
    let (margin_shape, margin) = read_f32_tensor(&cases_bytes, "margin");

    assert_eq!(inputs_shape[1], INPUT_LEN);
    let n = inputs_shape[0];
    assert_eq!(policy_shape, vec![n, tk_core::MAX_PITS_PER_SIDE]);
    assert_eq!(value_shape, vec![n, 1]);
    assert_eq!(margin_shape, vec![n, 1]);

    let mut policy_err = MaxAbsError::default();
    let mut value_err = MaxAbsError::default();
    let mut margin_err = MaxAbsError::default();

    for i in 0..n {
        let mut input = [0.0f32; INPUT_LEN];
        input.copy_from_slice(&inputs[i * INPUT_LEN..(i + 1) * INPUT_LEN]);
        let eval = net.evaluate_input(&input);

        for p in 0..tk_core::MAX_PITS_PER_SIDE {
            policy_err.update(
                eval.policy_logits[p],
                policy[i * tk_core::MAX_PITS_PER_SIDE + p],
            );
        }
        value_err.update(eval.value, value[i]);
        margin_err.update(eval.margin, margin[i]);
    }

    eprintln!(
        "native vs PyTorch max|diff|: policy={}, value={}, margin={}",
        policy_err.value, value_err.value, margin_err.value
    );
    assert!(
        policy_err.value <= EQUIV_TOLERANCE
            && value_err.value <= EQUIV_TOLERANCE
            && margin_err.value <= EQUIV_TOLERANCE,
        "native forward pass diverges from PyTorch beyond tolerance {EQUIV_TOLERANCE}: \
         max|diff| policy={}, value={}, margin={}",
        policy_err.value,
        value_err.value,
        margin_err.value
    );
}

/// Plays `n` random legal half-moves from the initial position of `rs`,
/// returning every position visited (including the initial one), using
/// `tk_core::rng::splitmix64` for move selection -- deterministic, no
/// external RNG dependency.
fn random_legal_positions(rs: &Ruleset, seed: u64, n: usize) -> Vec<Position> {
    let mut state = seed;
    let mut positions = vec![Position::initial(rs)];
    let mut list = MoveList::new();
    for _ in 0..n {
        let current = *positions.last().expect("at least the initial position");
        if current.is_terminal(rs).is_some() {
            break;
        }
        current.legal_moves(rs, &mut list);
        if list.is_empty() {
            break;
        }
        let idx = (splitmix64(&mut state) as usize) % list.len();
        let mut next = current;
        let _ = next.make_move(rs, list[idx]);
        positions.push(next);
    }
    positions
}

#[test]
fn dummy_safetensors_loads_and_evaluate_matches_evaluate_batch() {
    let dummy_path = fixtures_dir().join("dummy.safetensors");
    let net = PolicyValueNet::load(&dummy_path).expect("dummy.safetensors should load");

    let rs = Ruleset::kazakh();
    let positions = random_legal_positions(&rs, 1048576, 20);
    assert!(positions.len() > 1, "expected several distinct positions");

    let batch_evals = net.evaluate_batch(&rs, &positions);
    assert_eq!(batch_evals.len(), positions.len());

    for (pos, batch_eval) in positions.iter().zip(batch_evals.iter()) {
        let single_eval = net.evaluate(&rs, pos);
        assert_eq!(
            *batch_eval, single_eval,
            "evaluate and evaluate_batch must agree bit-exactly for the native backend"
        );
        for &logit in &single_eval.policy_logits {
            assert!(logit.is_finite());
        }
        assert!(single_eval.value.is_finite());
        assert!(single_eval.margin.is_finite());
    }
}

/// `evaluate_batch`'s tiled kernel (`mlp::TrunkLayer::forward_relu_tile`,
/// roadmap item 2.1) must produce results bit-identical to calling
/// `evaluate` position by position, on the champion architecture
/// (`equiv_net.safetensors`, `hidden=(256, 256)`), across batch sizes that
/// straddle the tile boundary (`TILE = 16`): smaller than one tile, exactly
/// one tile, one more than a tile, and several tiles with a partial last
/// tile.
#[test]
fn evaluate_batch_is_bit_identical_to_evaluate_on_the_real_architecture() {
    let net_path = fixtures_dir().join("equiv_net.safetensors");
    let net = PolicyValueNet::load(&net_path).expect("equiv_net.safetensors should load");

    let rs = Ruleset::kazakh();
    let positions = random_legal_positions(&rs, 1048576, 64);
    assert!(
        positions.len() >= 40,
        "expected at least 40 distinct positions from the random game"
    );

    for &n in &[1usize, 3, 16, 17, 40] {
        let batch = &positions[..n];
        let batch_evals = net.evaluate_batch(&rs, batch);
        assert_eq!(batch_evals.len(), n);
        for (pos, batch_eval) in batch.iter().zip(batch_evals.iter()) {
            let single_eval = net.evaluate(&rs, pos);
            assert_eq!(
                *batch_eval, single_eval,
                "batch size {n}: evaluate_batch and evaluate must agree bit-exactly"
            );
        }
    }
}

/// One entry of a hand-built `.safetensors` state dict: dtype, shape, and
/// raw little-endian bytes.
type RawTensor = (Dtype, Vec<usize>, Vec<u8>);

/// Builds a minimal valid `PolicyValueMarginNet(hidden=(H,))` state dict
/// (`trunk.0.{weight,bias}`, three heads), all-zero `F32` weights, `H`
/// hidden units, for constructing deliberately-broken variants in the
/// load-error tests below.
fn minimal_state_dict(hidden: usize) -> HashMap<String, RawTensor> {
    let mut dict = HashMap::new();
    let f32_zeros = |n: usize| vec![0u8; n * 4];
    dict.insert(
        "trunk.0.weight".to_string(),
        (
            Dtype::F32,
            vec![hidden, INPUT_LEN],
            f32_zeros(hidden * INPUT_LEN),
        ),
    );
    dict.insert(
        "trunk.0.bias".to_string(),
        (Dtype::F32, vec![hidden], f32_zeros(hidden)),
    );
    dict.insert(
        "policy_head.weight".to_string(),
        (
            Dtype::F32,
            vec![tk_core::MAX_PITS_PER_SIDE, hidden],
            f32_zeros(tk_core::MAX_PITS_PER_SIDE * hidden),
        ),
    );
    dict.insert(
        "policy_head.bias".to_string(),
        (
            Dtype::F32,
            vec![tk_core::MAX_PITS_PER_SIDE],
            f32_zeros(tk_core::MAX_PITS_PER_SIDE),
        ),
    );
    dict.insert(
        "value_head.weight".to_string(),
        (Dtype::F32, vec![1, hidden], f32_zeros(hidden)),
    );
    dict.insert(
        "value_head.bias".to_string(),
        (Dtype::F32, vec![1], f32_zeros(1)),
    );
    dict.insert(
        "margin_head.weight".to_string(),
        (Dtype::F32, vec![1, hidden], f32_zeros(hidden)),
    );
    dict.insert(
        "margin_head.bias".to_string(),
        (Dtype::F32, vec![1], f32_zeros(1)),
    );
    dict
}

/// Serializes `dict` (name -> (dtype, shape, raw bytes)) to a temporary
/// `.safetensors` file and returns its path.
fn write_safetensors(dict: &HashMap<String, RawTensor>, tag: &str) -> PathBuf {
    let views: HashMap<String, TensorView<'_>> = dict
        .iter()
        .map(|(name, (dtype, shape, data))| {
            (
                name.clone(),
                TensorView::new(*dtype, shape.clone(), data).expect("valid tensor view"),
            )
        })
        .collect();
    let bytes = safetensors::serialize(&views, None).expect("serialize safetensors");
    let path = std::env::temp_dir().join(format!(
        "tk-net-native-fixture-{}-{}-{}.safetensors",
        std::process::id(),
        tag,
        line!()
    ));
    std::fs::write(&path, bytes).expect("write temp safetensors fixture");
    path
}

/// Loads `dict` as a temporary `.safetensors` file through
/// [`PolicyValueNet::load`], returning the resulting error (the file is
/// deliberately broken in every caller of this helper, so `Ok` is always a
/// test failure) and cleaning up the temporary file regardless of outcome.
fn load_err(dict: &HashMap<String, RawTensor>, tag: &str) -> NetError {
    let path = write_safetensors(dict, tag);
    let result = PolicyValueNet::load(&path);
    let _ = std::fs::remove_file(&path);
    match result {
        Ok(_) => panic!("deliberately broken fixture must fail to load"),
        Err(e) => e,
    }
}

#[test]
fn load_rejects_a_missing_tensor() {
    let mut dict = minimal_state_dict(4);
    dict.remove("margin_head.bias");
    let err = load_err(&dict, "missing");
    assert!(
        matches!(
            err,
            NetError::Native(NativeNetError::MissingTensor(ref name)) if name == "margin_head.bias"
        ),
        "{err:?}"
    );
}

#[test]
fn load_rejects_a_wrong_shape() {
    let mut dict = minimal_state_dict(4);
    // `policy_head.weight` should be [9, 4], make it [8, 4] instead.
    dict.insert(
        "policy_head.weight".to_string(),
        (Dtype::F32, vec![8, 4], vec![0u8; 8 * 4 * 4]),
    );
    let err = load_err(&dict, "shape");
    assert!(
        matches!(
            err,
            NetError::Native(NativeNetError::ShapeMismatch { ref tensor, .. })
                if tensor == "policy_head.weight"
        ),
        "{err:?}"
    );
}

#[test]
fn load_rejects_an_unexpected_extra_tensor() {
    let mut dict = minimal_state_dict(4);
    // A tensor name outside the fixed set entirely (not a plausible trunk
    // layer, which would instead be caught as an incomplete/malformed
    // trunk before the "no extra tensors" check runs).
    dict.insert(
        "extra.weight".to_string(),
        (Dtype::F32, vec![1], vec![0u8; 4]),
    );
    let err = load_err(&dict, "extra");
    assert!(
        matches!(
            err,
            NetError::Native(NativeNetError::UnexpectedTensor(ref name)) if name == "extra.weight"
        ),
        "{err:?}"
    );
}

#[test]
fn load_rejects_a_malformed_trunk_with_an_index_gap() {
    let mut dict = minimal_state_dict(4);
    // Duplicate `trunk.0.{weight,bias}` as `trunk.4.{weight,bias}`,
    // producing even indices {0, 4} instead of the required contiguous
    // run {0, 2}: a gap at index 2.
    let weight = dict
        .get("trunk.0.weight")
        .expect("trunk.0.weight present")
        .clone();
    let bias = dict
        .get("trunk.0.bias")
        .expect("trunk.0.bias present")
        .clone();
    dict.insert("trunk.4.weight".to_string(), weight);
    dict.insert("trunk.4.bias".to_string(), bias);
    let err = load_err(&dict, "gap");
    assert!(
        matches!(err, NetError::Native(NativeNetError::MalformedTrunk(_))),
        "{err:?}"
    );
}

#[test]
fn load_rejects_a_wrong_dtype() {
    let mut dict = minimal_state_dict(4);
    // Same shape ([4] elements) but `I64` instead of `F32`: passes the
    // shape check, fails the dtype check.
    dict.insert(
        "trunk.0.bias".to_string(),
        (Dtype::I64, vec![4], vec![0u8; 4 * 8]),
    );
    let err = load_err(&dict, "dtype");
    assert!(
        matches!(
            err,
            NetError::Native(NativeNetError::UnexpectedDtype { ref tensor, .. })
                if tensor == "trunk.0.bias"
        ),
        "{err:?}"
    );
}

#[test]
fn load_rejects_an_unknown_extension() {
    let path = std::env::temp_dir().join(format!(
        "tk-net-native-fixture-{}-badext.txt",
        std::process::id()
    ));
    std::fs::write(&path, b"irrelevant").expect("write temp fixture");
    let err = PolicyValueNet::load(&path).err();
    let _ = std::fs::remove_file(&path);
    assert!(
        matches!(err, Some(NetError::UnknownExtension(_))),
        "{err:?}"
    );
}

#[test]
fn load_with_threads_rejects_a_safetensors_path() {
    let path = fixtures_dir().join("dummy.safetensors");
    let err = PolicyValueNet::load_with_threads(&path, tk_net::SessionThreads::ORT_DEFAULTS).err();
    assert!(
        matches!(err, Some(NetError::ThreadsNotApplicableToNativeBackend)),
        "{err:?}"
    );
}
