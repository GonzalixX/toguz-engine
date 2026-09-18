//! Shared helper for `tk-play`'s integration tests: builds and locates
//! `fake_engine` (Fase 6 Paso 6), `tk-play`'s own minimal test-only TKP
//! engine (`fake_engine.rs` in this same directory).
//!
//! `fake_engine`'s `[[bin]]` target (`bins/tk-play/Cargo.toml`) is gated
//! behind the `test-engine` feature precisely so that a normal
//! `cargo build --release -p tk-play` never produces it alongside the
//! product binary. That gate means `env!("CARGO_BIN_EXE_fake_engine")`
//! cannot be used here: Cargo only resolves that variable for a binary it
//! is actually building under the current feature set, and
//! `cargo test --workspace` (no `--features`) does not enable
//! `test-engine`. So instead, [`fake_engine_path`] asks Cargo directly to
//! build it on demand, once per test binary process, and computes its path
//! next to `tk-play`'s own binary: both are built from the same package by
//! the same underlying `cargo` invocation, so they always land in the same
//! target directory and profile.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// Builds `fake_engine` (idempotent within one test binary run) and returns
/// the path to its executable.
pub fn fake_engine_path() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(build_fake_engine)
}

/// Runs `cargo build --features test-engine --bin fake_engine` against this
/// package's own manifest, matching `tk-play`'s own build profile, and
/// returns the resulting executable's path.
fn build_fake_engine() -> PathBuf {
    let tk_play = PathBuf::from(env!("CARGO_BIN_EXE_tk-play"));
    let release = tk_play
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|name| name == "release");

    let manifest_path = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
    let mut cmd = Command::new(env!("CARGO"));
    cmd.args([
        "build",
        "--quiet",
        "--manifest-path",
        manifest_path,
        "--features",
        "test-engine",
        "--bin",
        "fake_engine",
    ]);
    if release {
        cmd.arg("--release");
    }
    let status = cmd.status().expect("run cargo build for fake_engine");
    assert!(status.success(), "cargo build --bin fake_engine failed");

    let mut path = tk_play;
    path.set_file_name(if cfg!(windows) {
        "fake_engine.exe"
    } else {
        "fake_engine"
    });
    assert!(
        path.exists(),
        "fake_engine not found at {path:?} after building it"
    );
    path
}
