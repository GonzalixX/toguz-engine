//! Compares the ONNX Runtime backend against the native (`.safetensors`)
//! forward pass on the same set of positions: numerical agreement of every
//! output, agreement of the masked-legal-policy argmax, and a smoke figure
//! of evaluations/s per backend.
//!
//! Temporary (roadmap item 2.1): deleted together with the ONNX Runtime
//! backend once this item's later step removes `ort` from the workspace.
//!
//! ```text
//! cargo run --release -p tk-net --example backend_agreement -- <net.onnx> <net.safetensors> [positions]
//! ```

use std::env;
use std::process::ExitCode;
use std::time::Instant;

use tk_core::rng::splitmix64;
use tk_core::{MoveList, Position, Ruleset};
use tk_net::PolicyValueNet;
use tk_nnue::encoding::{encode, INPUT_LEN};

/// Deterministic move-selection seed -- this example is a smoke figure, not
/// a measurement under ADR 0019, so it does not follow that ADR's
/// `1048576*K` seed convention.
const SEED: u64 = 0xC0FF_EE01;

fn generate_positions(n: usize) -> Vec<Position> {
    let rs = Ruleset::kazakh();
    let mut state = SEED;
    let mut positions = Vec::with_capacity(n);
    let mut current = Position::initial(&rs);
    let mut list = MoveList::new();
    while positions.len() < n {
        if current.is_terminal(&rs).is_some() {
            current = Position::initial(&rs);
            continue;
        }
        current.legal_moves(&rs, &mut list);
        if list.is_empty() {
            current = Position::initial(&rs);
            continue;
        }
        positions.push(current);
        let idx = (splitmix64(&mut state) as usize) % list.len();
        let mut next = current;
        let _ = next.make_move(&rs, list[idx]);
        current = next;
    }
    positions
}

/// Index of the largest logit among `logits[..legal.len()]`'s legal
/// sources only (`legal` holds the source pit of every legal move at this
/// position, already the same indexing convention `NetEval::policy_logits`
/// uses).
fn masked_argmax(logits: &[f32; tk_core::MAX_PITS_PER_SIDE], legal_sources: &[u8]) -> u8 {
    let mut best_source = legal_sources[0];
    let mut best_logit = f32::NEG_INFINITY;
    for &source in legal_sources {
        let logit = logits[source as usize];
        if logit > best_logit {
            best_logit = logit;
            best_source = source;
        }
    }
    best_source
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!(
            "usage: {} <net.onnx> <net.safetensors> [positions]",
            args.first()
                .map(String::as_str)
                .unwrap_or("backend_agreement")
        );
        return ExitCode::FAILURE;
    }
    let onnx_path = &args[1];
    let safetensors_path = &args[2];
    let n_positions: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1000);

    let ort_net = match PolicyValueNet::load(onnx_path) {
        Ok(net) => net,
        Err(e) => {
            eprintln!("failed to load {onnx_path}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let native_net = match PolicyValueNet::load(safetensors_path) {
        Ok(net) => net,
        Err(e) => {
            eprintln!("failed to load {safetensors_path}: {e}");
            return ExitCode::FAILURE;
        }
    };

    println!("generating {n_positions} positions from random legal games (seed {SEED:#x})...");
    let rs = Ruleset::kazakh();
    let positions = generate_positions(n_positions);
    let inputs: Vec<[f32; INPUT_LEN]> = positions.iter().map(|p| encode(&rs, p)).collect();

    let mut max_policy_diff = 0.0f32;
    let mut max_value_diff = 0.0f32;
    let mut max_margin_diff = 0.0f32;
    let mut argmax_mismatches = 0usize;
    let mut list = MoveList::new();

    for (pos, input) in positions.iter().zip(inputs.iter()) {
        let ort_eval = ort_net.evaluate_input(input);
        let native_eval = native_net.evaluate_input(input);

        for i in 0..tk_core::MAX_PITS_PER_SIDE {
            let diff = (ort_eval.policy_logits[i] - native_eval.policy_logits[i]).abs();
            if diff > max_policy_diff {
                max_policy_diff = diff;
            }
        }
        let value_diff = (ort_eval.value - native_eval.value).abs();
        if value_diff > max_value_diff {
            max_value_diff = value_diff;
        }
        let margin_diff = (ort_eval.margin - native_eval.margin).abs();
        if margin_diff > max_margin_diff {
            max_margin_diff = margin_diff;
        }

        pos.legal_moves(&rs, &mut list);
        let legal_sources: Vec<u8> = (&list).into_iter().map(|m| m.source()).collect();
        if !legal_sources.is_empty() {
            let ort_argmax = masked_argmax(&ort_eval.policy_logits, &legal_sources);
            let native_argmax = masked_argmax(&native_eval.policy_logits, &legal_sources);
            if ort_argmax != native_argmax {
                argmax_mismatches += 1;
            }
        }
    }

    println!("max|diff| policy = {max_policy_diff}");
    println!("max|diff| value  = {max_value_diff}");
    println!("max|diff| margin = {max_margin_diff}");
    println!(
        "masked-legal argmax differs on {argmax_mismatches}/{n_positions} positions ({:.2}%)",
        100.0 * argmax_mismatches as f64 / n_positions as f64
    );

    // Smoke throughput figure for single-position `evaluate`, not the
    // bench: warm up first, then time a fixed number of repeated calls
    // over the same position set.
    const WARMUP: usize = 200;
    const TIMED: usize = 5000;
    for backend_name in ["ort", "native"] {
        let net = if backend_name == "ort" {
            &ort_net
        } else {
            &native_net
        };
        for i in 0..WARMUP {
            let _ = net.evaluate_input(&inputs[i % inputs.len()]);
        }
        let start = Instant::now();
        for i in 0..TIMED {
            let _ = net.evaluate_input(&inputs[i % inputs.len()]);
        }
        let elapsed = start.elapsed();
        let evals_per_sec = TIMED as f64 / elapsed.as_secs_f64();
        println!(
            "{backend_name}: {evals_per_sec:.0} evaluations/s (single-position evaluate, smoke figure only)"
        );
    }

    ExitCode::SUCCESS
}
