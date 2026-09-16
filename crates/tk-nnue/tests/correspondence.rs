//! Correspondence test between quantised integer inference and PyTorch's
//! floating-point inference over the same real checkpoint (Fase 4, Paso 4,
//! ADR 0015 D3, acceptance criterion for this step).
//!
//! Loads `tests/fixtures/reference.safetensors` (see
//! `tests/fixtures/README.md`) and the 300 real cases in
//! `tests/fixtures/reference_cases.bin`, each a `237`-value `f32`
//! little-endian input vector followed by a `f32` little-endian expected
//! output (PyTorch's prediction in stones), and checks that
//! `QuantizedNetwork::evaluate` reproduces that output within ADR 0015 D3's
//! tolerance: mean absolute error <= 1 stone, and no single case with error
//! > 3 stones.

use tk_nnue::encoding::INPUT_LEN;
use tk_nnue::quant::QuantizedNetwork;

const CASE_LEN: usize = INPUT_LEN * 4 + 4;

#[test]
fn quantized_inference_matches_pytorch_within_tolerance() {
    let weights_path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/reference.safetensors"
    );
    let cases_path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/reference_cases.bin"
    );

    let net = QuantizedNetwork::load(weights_path).expect("load reference.safetensors");
    let raw = std::fs::read(cases_path).expect("read reference_cases.bin");
    assert_eq!(
        raw.len() % CASE_LEN,
        0,
        "reference_cases.bin length is not a multiple of one case ({CASE_LEN} bytes)"
    );
    let n = raw.len() / CASE_LEN;
    assert!(n > 0, "reference_cases.bin has no cases");

    let mut sum_abs_error = 0f64;
    let mut max_abs_error = 0f64;
    let mut worst_case = 0usize;

    for (i, chunk) in raw.as_chunks::<CASE_LEN>().0.iter().enumerate() {
        let mut input = [0f32; INPUT_LEN];
        for (j, b) in chunk[..INPUT_LEN * 4].as_chunks::<4>().0.iter().enumerate() {
            input[j] = f32::from_le_bytes(*b);
        }
        let expected =
            f32::from_le_bytes(chunk[INPUT_LEN * 4..CASE_LEN].try_into().expect("4 bytes"));

        let got = net.evaluate(&input).stones();
        let error = f64::from(got - expected).abs();

        sum_abs_error += error;
        if error > max_abs_error {
            max_abs_error = error;
            worst_case = i;
        }
    }

    let mae = sum_abs_error / n as f64;
    println!(
        "correspondence over {n} cases: MAE = {mae:.4} stones, max error = {max_abs_error:.4} stones (case {worst_case})"
    );

    assert!(
        mae <= 1.0,
        "mean absolute error {mae:.4} stones exceeds ADR 0015 D3's tolerance of 1 stone over {n} cases (max error {max_abs_error:.4} at case {worst_case})"
    );
    assert!(
        max_abs_error <= 3.0,
        "max absolute error {max_abs_error:.4} stones (case {worst_case}) exceeds ADR 0015 D3's tolerance of 3 stones over {n} cases (MAE {mae:.4})"
    );
}
