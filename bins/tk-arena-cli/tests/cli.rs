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
