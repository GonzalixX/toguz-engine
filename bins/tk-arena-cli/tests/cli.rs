//! End-to-end tests against the compiled `tk-arena-cli` binary.
//!
//! These are process-level tests (not unit tests of `main.rs`): they check
//! the project invariant from `CLAUDE.md` that "la ejecución con `T` hilos y
//! con 1 hilo produce exactamente las mismas partidas" from the outside, the
//! same way a user of the binary would observe it.

use std::path::Path;
use std::process::Command;

/// Runs `tk-arena-cli` with `args`, asserts it exits successfully and
/// returns its `stdout`.
fn run_ok(args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_tk-arena-cli"))
        .args(args)
        .output()
        .expect("failed to spawn tk-arena-cli");
    assert!(
        output.status.success(),
        "tk-arena-cli {args:?} failed with {}\nstdout: {}\nstderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    String::from_utf8(output.stdout).expect("stdout is not valid UTF-8")
}

/// Reads back the `.json` report `--out NAME --results-dir DIR` wrote and
/// returns its raw text.
fn read_report(dir: &Path, name: &str) -> String {
    let path = dir.join(format!("{name}.json"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// Pulls out the substring of `json` starting at the first `"pentanomial"`
/// field, up to (but not including) the closing bracket of its array plus a
/// few bytes of slack — good enough to compare two reports byte-for-byte on
/// this one field without a JSON parser dependency.
fn pentanomial_field(json: &str) -> &str {
    let start = json
        .find("\"pentanomial\"")
        .expect("report is missing a \"pentanomial\" field");
    let end = json[start..]
        .find(']')
        .map(|i| start + i + 1)
        .expect("pentanomial field has no closing bracket");
    &json[start..end]
}

/// Same tournament (same agents, ruleset, seed, openings and time control)
/// run with 1 worker thread and with 2 must produce byte-identical
/// pentanomial results: `CLAUDE.md` invariant "la ejecución con `T` hilos y
/// con 1 hilo produce exactamente las mismas partidas".
#[test]
fn same_seed_produces_the_same_result_with_one_or_two_threads() {
    let dir = std::env::temp_dir().join(format!(
        "tk-arena-cli-determinism-test-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("cannot create temp results dir");

    let base_args = [
        "match",
        "--agent",
        "random",
        "--agent",
        "greedy-capture",
        "--pairs",
        "4",
        "--seed",
        "7",
        "--ruleset",
        "bestemshi",
        "--tc",
        "nodes=50",
        "--quiet",
        "--results-dir",
    ];
    let dir_str = dir.to_str().expect("temp dir path is not valid UTF-8");

    run_ok(
        &[
            &base_args[..],
            &[dir_str, "--out", "one-thread", "--threads", "1"],
        ]
        .concat(),
    );
    run_ok(
        &[
            &base_args[..],
            &[dir_str, "--out", "two-threads", "--threads", "2"],
        ]
        .concat(),
    );

    let one = read_report(&dir, "one-thread");
    let two = read_report(&dir, "two-threads");
    assert_eq!(
        pentanomial_field(&one),
        pentanomial_field(&two),
        "1 and 2 worker threads produced different results for the same seed"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// `--pairs` asking for more pairs than an `--openings` file has is an
/// error (roadmap 1.10), not silently clamped.
#[test]
fn pairs_exceeding_the_openings_file_is_an_error() {
    let dir = std::env::temp_dir().join(format!(
        "tk-arena-cli-too-many-pairs-test-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("cannot create temp results dir");
    let suite_path = dir.join("suite.txt");
    std::fs::write(&suite_path, "76 ; 0.10\n").expect("cannot write fixture suite file");

    let output = Command::new(env!("CARGO_BIN_EXE_tk-arena-cli"))
        .args([
            "match",
            "--agent",
            "random",
            "--agent",
            "greedy-capture",
            "--openings",
            suite_path.to_str().unwrap(),
            "--pairs",
            "5",
            "--quiet",
        ])
        .output()
        .expect("failed to spawn tk-arena-cli");
    assert!(
        !output.status.success(),
        "expected failure, got stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("exceeds"),
        "expected an 'exceeds' error message, got: {stderr}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// An opening-suite file with no non-comment, non-blank line is rejected
/// with a clear error rather than silently playing zero pairs.
#[test]
fn empty_openings_file_is_an_error() {
    let dir = std::env::temp_dir().join(format!(
        "tk-arena-cli-empty-openings-test-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("cannot create temp results dir");
    let suite_path = dir.join("suite.txt");
    std::fs::write(&suite_path, "# only comments here\n").expect("cannot write fixture suite file");

    let output = Command::new(env!("CARGO_BIN_EXE_tk-arena-cli"))
        .args([
            "match",
            "--agent",
            "random",
            "--agent",
            "greedy-capture",
            "--openings",
            suite_path.to_str().unwrap(),
            "--quiet",
        ])
        .output()
        .expect("failed to spawn tk-arena-cli");
    assert!(
        !output.status.success(),
        "expected failure, got stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// Same invariant as `same_seed_produces_the_same_result_with_one_or_two_threads`,
/// but with `--openings <file>` (roadmap 1.10) instead of
/// `--opening-plies`'s random draws: a fixed suite must reproduce
/// `--threads 1` exactly too, the same as every other opening source.
#[test]
fn same_seed_produces_the_same_result_with_one_or_two_threads_using_openings_file() {
    let dir = std::env::temp_dir().join(format!(
        "tk-arena-cli-openings-determinism-test-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("cannot create temp results dir");

    // Two real openings in the standard two-digit notation, both legal from
    // the initial position of `kazakh` (brief §2.4: pit 7 gives `76`, pit 1
    // gives `19`). The text after `;` is provenance only, never read back.
    let suite_path = dir.join("suite.txt");
    std::fs::write(
        &suite_path,
        "# fixture suite for the --openings reproducibility test\n\
         76 ; 0.1000\n\
         19 ; -0.0500\n",
    )
    .expect("cannot write fixture suite file");
    let suite_str = suite_path.to_str().expect("suite path is not valid UTF-8");

    let base_args = [
        "match",
        "--agent",
        "random",
        "--agent",
        "greedy-capture",
        "--seed",
        "7",
        "--ruleset",
        "kazakh",
        "--tc",
        "nodes=50",
        "--quiet",
        "--openings",
        suite_str,
        "--results-dir",
    ];
    let dir_str = dir.to_str().expect("temp dir path is not valid UTF-8");

    run_ok(
        &[
            &base_args[..],
            &[dir_str, "--out", "one-thread", "--threads", "1"],
        ]
        .concat(),
    );
    run_ok(
        &[
            &base_args[..],
            &[dir_str, "--out", "two-threads", "--threads", "2"],
        ]
        .concat(),
    );

    let one = read_report(&dir, "one-thread");
    let two = read_report(&dir, "two-threads");
    assert_eq!(
        pentanomial_field(&one),
        pentanomial_field(&two),
        "1 and 2 worker threads produced different results for the same openings file"
    );
    assert!(
        one.contains("\"pairs\": 2"),
        "expected 2 pairs (one per opening in the file), got:\n{one}"
    );

    // `config.opening_plies` is `null` (a suite file, not a random draw) and
    // `config.openings_file` records the suite's own path and SHA-256
    // (roadmap 1.10).
    assert!(
        one.contains("\"opening_plies\": null"),
        "expected opening_plies to be null when --openings is used, got:\n{one}"
    );
    let suite_bytes = std::fs::read(&suite_path).expect("cannot re-read fixture suite file");
    let expected_hash = tk_core::checksum::to_hex(&tk_core::checksum::sha256(&suite_bytes));
    assert!(
        one.contains(&format!("\"sha256\": \"{expected_hash}\"")),
        "expected openings_file.sha256 == {expected_hash}, got:\n{one}"
    );
    assert!(
        one.contains(&suite_str.replace('\\', "\\\\")),
        "expected openings_file.path to record the suite's own path, got:\n{one}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
