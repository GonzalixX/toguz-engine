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
use tk_nnue::az_encoding::{encode_az, AZ_INPUT_LEN};
use tk_nnue::encoding::{encode, INPUT_LEN};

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

/// Same as `native_backend_matches_pytorch_on_the_real_architecture`, but
/// on `equiv_res_net.safetensors`/`equiv_res_cases.safetensors` (roadmap
/// 3.6): a network with residual blocks after the trunk, whose `fc2`
/// weights are non-zero (not the fresh-block identity map), so this
/// exercises the residual sum for real.
#[test]
fn native_backend_matches_pytorch_on_the_residual_architecture() {
    let net_path = fixtures_dir().join("equiv_res_net.safetensors");
    let cases_path = fixtures_dir().join("equiv_res_cases.safetensors");

    let net = PolicyValueNet::load(&net_path).expect("equiv_res_net.safetensors should load");

    let cases_bytes = std::fs::read(&cases_path).expect("read equiv_res_cases.safetensors");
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
        "native (residual) vs PyTorch max|diff|: policy={}, value={}, margin={}",
        policy_err.value, value_err.value, margin_err.value
    );
    assert!(
        policy_err.value <= EQUIV_TOLERANCE
            && value_err.value <= EQUIV_TOLERANCE
            && margin_err.value <= EQUIV_TOLERANCE,
        "native forward pass diverges from PyTorch beyond tolerance {EQUIV_TOLERANCE} on the \
         residual architecture: max|diff| policy={}, value={}, margin={}",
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

/// `evaluate_batch` (roadmap item 2.1) must produce results bit-identical
/// to calling `evaluate` position by position, on the champion
/// architecture (`equiv_net.safetensors`, `hidden=(256, 256)`), across
/// batch sizes from one to several dozen: the native backend reuses one
/// scratch buffer across the whole batch, so no position may leak state
/// into the next.
#[test]
fn evaluate_batch_is_bit_identical_to_evaluate_on_the_real_architecture() {
    // Both the trunk-only champion architecture and one with residual
    // blocks (roadmap 3.6): the ping-ponged scratch a batch reuses across
    // positions must not leak state either way.
    for fixture in ["equiv_net.safetensors", "equiv_res_net.safetensors"] {
        let net_path = fixtures_dir().join(fixture);
        let net =
            PolicyValueNet::load(&net_path).unwrap_or_else(|_| panic!("{fixture} should load"));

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
                    "{fixture}, batch size {n}: evaluate_batch and evaluate must agree bit-exactly"
                );
            }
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

/// Adds `res.{i}.fc1.weight/bias` and `res.{i}.fc2.weight/bias` (all-zero
/// `F32`, `[hidden, hidden]`/`[hidden]`) to `dict` for `i` in `0..n`.
fn add_res_blocks(dict: &mut HashMap<String, RawTensor>, hidden: usize, n: usize) {
    let f32_zeros = |count: usize| vec![0u8; count * 4];
    for i in 0..n {
        dict.insert(
            format!("res.{i}.fc1.weight"),
            (Dtype::F32, vec![hidden, hidden], f32_zeros(hidden * hidden)),
        );
        dict.insert(
            format!("res.{i}.fc1.bias"),
            (Dtype::F32, vec![hidden], f32_zeros(hidden)),
        );
        dict.insert(
            format!("res.{i}.fc2.weight"),
            (Dtype::F32, vec![hidden, hidden], f32_zeros(hidden * hidden)),
        );
        dict.insert(
            format!("res.{i}.fc2.bias"),
            (Dtype::F32, vec![hidden], f32_zeros(hidden)),
        );
    }
}

/// `n` deterministic pseudo-random `f32` values in `[-1, 1]`, little-endian,
/// via `splitmix64` -- no external RNG dependency, same generator
/// `random_legal_positions` already uses.
fn deterministic_f32_bytes(seed: u64, n: usize) -> Vec<u8> {
    let mut state = seed;
    let mut bytes = Vec::with_capacity(n * 4);
    for _ in 0..n {
        let bits = splitmix64(&mut state);
        let v = ((bits >> 11) as f64 / (1u64 << 53) as f64) as f32 * 2.0 - 1.0;
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    bytes
}

#[test]
fn load_accepts_a_well_formed_residual_block_set() {
    let hidden = 4; // well under TRUNK_TILE (64): exercises the padding path.

    // A non-trivial trunk (deterministic non-zero weights/bias), shared
    // bit-for-bit between the plain and the residual variant below.
    let mut dict_plain = minimal_state_dict(hidden);
    dict_plain.insert(
        "trunk.0.weight".to_string(),
        (
            Dtype::F32,
            vec![hidden, INPUT_LEN],
            deterministic_f32_bytes(1, hidden * INPUT_LEN),
        ),
    );
    dict_plain.insert(
        "trunk.0.bias".to_string(),
        (Dtype::F32, vec![hidden], deterministic_f32_bytes(2, hidden)),
    );

    let mut dict_with_res = dict_plain.clone();
    add_res_blocks(&mut dict_with_res, hidden, 3);
    // `fc1` non-zero (exercises `TrunkLayer::forward_relu` and
    // `accumulate_dense`'s `live < TRUNK_TILE` padding path for real, not
    // on an all-zero input), `fc2` left all-zero (`add_res_blocks`'
    // default): `fc2(a) == 0` whatever `a` is, so `h_dense = relu(h_dense +
    // 0) == h_dense` for the non-negative `h_dense` the trunk's own `ReLU`
    // guarantees -- every residual block must be the exact identity map on
    // the trunk's output, regardless of how many blocks there are or what
    // `fc1` computes.
    for i in 0..3 {
        dict_with_res.insert(
            format!("res.{i}.fc1.weight"),
            (
                Dtype::F32,
                vec![hidden, hidden],
                deterministic_f32_bytes(100 + i as u64, hidden * hidden),
            ),
        );
        dict_with_res.insert(
            format!("res.{i}.fc1.bias"),
            (
                Dtype::F32,
                vec![hidden],
                deterministic_f32_bytes(200 + i as u64, hidden),
            ),
        );
    }

    let path_plain = write_safetensors(&dict_plain, "res-identity-plain");
    let path_with_res = write_safetensors(&dict_with_res, "res-identity-blocks");
    let net_plain = PolicyValueNet::load(&path_plain).expect("plain net should load");
    let net_with_res = PolicyValueNet::load(&path_with_res).expect("residual net should load");
    let _ = std::fs::remove_file(&path_plain);
    let _ = std::fs::remove_file(&path_with_res);

    for seed in [1u64, 2, 3, 4] {
        let mut input = [0.0f32; INPUT_LEN];
        let mut state = seed;
        for x in input.iter_mut() {
            let bits = splitmix64(&mut state);
            *x = ((bits >> 11) as f64 / (1u64 << 53) as f64) as f32 * 2.0 - 1.0;
        }
        let eval_plain = net_plain.evaluate_input(&input);
        let eval_with_res = net_with_res.evaluate_input(&input);
        assert_eq!(
            eval_plain, eval_with_res,
            "an all-zero-fc2 residual stack must be the exact identity map on the trunk output"
        );
    }
}

#[test]
fn load_rejects_a_gap_in_residual_block_indices() {
    let mut dict = minimal_state_dict(4);
    add_res_blocks(&mut dict, 4, 2);
    // Rename block 1 to block 2, leaving indices {0, 2}: a gap at 1.
    for suffix in ["fc1.weight", "fc1.bias", "fc2.weight", "fc2.bias"] {
        let value = dict
            .remove(&format!("res.1.{suffix}"))
            .expect("res.1 tensor present");
        dict.insert(format!("res.2.{suffix}"), value);
    }
    let err = load_err(&dict, "res-gap");
    assert!(
        matches!(err, NetError::Native(NativeNetError::MalformedResBlocks(_))),
        "{err:?}"
    );
}

#[test]
fn load_rejects_a_wrong_fc1_shape() {
    let mut dict = minimal_state_dict(4);
    add_res_blocks(&mut dict, 4, 1);
    // `res.0.fc1.weight` should be [4, 4], make it [3, 4] instead.
    dict.insert(
        "res.0.fc1.weight".to_string(),
        (Dtype::F32, vec![3, 4], vec![0u8; 3 * 4 * 4]),
    );
    let err = load_err(&dict, "res-fc1-shape");
    assert!(
        matches!(
            err,
            NetError::Native(NativeNetError::ShapeMismatch { ref tensor, .. })
                if tensor == "res.0.fc1.weight"
        ),
        "{err:?}"
    );
}

#[test]
fn load_rejects_a_partial_residual_block() {
    let mut dict = minimal_state_dict(4);
    add_res_blocks(&mut dict, 4, 1);
    dict.remove("res.0.fc2.bias");
    let err = load_err(&dict, "res-partial");
    assert!(
        matches!(
            err,
            NetError::Native(NativeNetError::MissingTensor(ref name)) if name == "res.0.fc2.bias"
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

/// A non-trivial `PolicyValueMarginNet(hidden=(H,))` state dict (every
/// tensor deterministic, non-zero) whose first layer is `width` inputs wide.
fn wide_state_dict(hidden: usize, width: usize) -> HashMap<String, RawTensor> {
    let mut dict = minimal_state_dict(hidden);
    dict.insert(
        "trunk.0.weight".to_string(),
        (
            Dtype::F32,
            vec![hidden, width],
            deterministic_f32_bytes(7, hidden * width),
        ),
    );
    dict.insert(
        "trunk.0.bias".to_string(),
        (Dtype::F32, vec![hidden], deterministic_f32_bytes(8, hidden)),
    );
    for (i, head) in [
        "policy_head.weight",
        "value_head.weight",
        "margin_head.weight",
    ]
    .into_iter()
    .enumerate()
    {
        let (dtype, shape, bytes) = dict[head].clone();
        let n = bytes.len() / 4;
        dict.insert(
            head.to_string(),
            (dtype, shape, deterministic_f32_bytes(20 + i as u64, n)),
        );
    }
    dict
}

fn load_dict(dict: &HashMap<String, RawTensor>, tag: &str) -> PolicyValueNet {
    let path = write_safetensors(dict, tag);
    let net = PolicyValueNet::load(&path);
    let _ = std::fs::remove_file(&path);
    net.expect("well-formed net should load")
}

#[test]
fn a_237_wide_net_evaluates_on_the_base_encoding() {
    let net = PolicyValueNet::load(fixtures_dir().join("dummy.safetensors"))
        .expect("dummy.safetensors should load");
    assert_eq!(net.input_len(), INPUT_LEN);
    for rs in [Ruleset::kazakh(), Ruleset::bestemshi()] {
        for pos in random_legal_positions(&rs, 1048576, 40) {
            assert_eq!(
                net.evaluate(&rs, &pos),
                net.evaluate_input(&encode(&rs, &pos)),
                "a 237-wide net reads `encode`"
            );
        }
    }
}

#[test]
fn a_407_wide_net_loads_and_evaluates_on_encode_az() {
    let net = load_dict(&wide_state_dict(70, AZ_INPUT_LEN), "wide-407");
    assert_eq!(net.input_len(), AZ_INPUT_LEN);

    for rs in [Ruleset::kazakh(), Ruleset::kozdatu(), Ruleset::bestemshi()] {
        let positions = random_legal_positions(&rs, 1048576, 40);
        let batch = net.evaluate_batch(&rs, &positions);
        assert_eq!(batch.len(), positions.len());
        for (pos, batch_eval) in positions.iter().zip(&batch) {
            let single = net.evaluate(&rs, pos);
            assert_eq!(single, *batch_eval, "evaluate and evaluate_batch agree");
            assert_eq!(
                single,
                net.evaluate_input(&encode_az(&rs, pos)),
                "a 407-wide net reads `encode_az`"
            );
            assert!(single.value.is_finite() && single.margin.is_finite());
        }
    }
}

#[test]
fn load_rejects_an_input_width_that_is_neither_encoding() {
    let hidden = 4;
    let mut dict = minimal_state_dict(hidden);
    dict.insert(
        "trunk.0.weight".to_string(),
        (Dtype::F32, vec![hidden, 300], vec![0u8; hidden * 300 * 4]),
    );
    let err = load_err(&dict, "bad-width");
    assert!(
        matches!(
            err,
            NetError::Native(NativeNetError::UnsupportedInputWidth { found: 300 })
        ),
        "{err:?}"
    );
    let message = err.to_string();
    assert!(
        message.contains("237") && message.contains("407") && message.contains("300"),
        "{message}"
    );
}

#[test]
#[should_panic(expected = "input width does not match")]
fn evaluate_input_rejects_a_vector_of_the_wrong_width() {
    let net = load_dict(&wide_state_dict(4, AZ_INPUT_LEN), "wrong-input");
    let _ = net.evaluate_input(&[0.0; INPUT_LEN]);
}
