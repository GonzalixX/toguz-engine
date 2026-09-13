//! Integration tests for `tk-tools solve` (Fase 2, plan §Paso 8, D9).

use std::process::Command;

use tk_core::{Color, Position, Ruleset};

/// The TK-FEN used by [`solves_a_position_won_in_one_half_move`]: white owns
/// 80 stones in its kazan and has a single legal move (its only non-empty
/// pit is the last one), which sows a single stone into black's first pit,
/// turning it from 1 to 2 stones and capturing it -- reaching the win
/// threshold (82) in one ply.
const TRIVIAL_TKFEN: &str = "0,0,0,0,0,0,0,0,1/1,0,0,0,0,0,0,0,0 80 80 - - w 1";

/// Confirms, independently of the search, that [`TRIVIAL_TKFEN`] really is
/// won by White in exactly one ply: a single legal move exists, and playing
/// it reaches the win threshold.
#[test]
fn trivial_tkfen_is_won_in_one_ply() {
    let rs = Ruleset::kazakh();
    let pos = Position::from_tkfen(&rs, TRIVIAL_TKFEN).expect("valid TK-FEN");
    assert!(pos.is_terminal(&rs).is_none());
    let moves = pos.legal_move_list(&rs);
    assert_eq!(moves.len(), 1, "the position must have a single legal move");

    let mut after = pos;
    after.make_move(&rs, moves[0]);
    let outcome = after
        .is_terminal(&rs)
        .expect("the single move must end the game");
    assert_eq!(outcome.winner, tk_core::Winner::White);
    assert!(after.kazan(Color::White) >= rs.win_threshold() as u8);
}

#[test]
fn solves_a_position_won_in_one_half_move() {
    let json_path = std::env::temp_dir().join(format!(
        "tk-tools-solve-trivial-{}-{}.json",
        std::process::id(),
        line!()
    ));
    let output = Command::new(env!("CARGO_BIN_EXE_tk-tools"))
        .args([
            "solve",
            "--ruleset",
            "kazakh",
            "--tkfen",
            TRIVIAL_TKFEN,
            "--max-depth",
            "10",
            "--time-limit-secs",
            "30",
            "--json",
        ])
        .arg(&json_path)
        .output()
        .expect("failed to run tk-tools");

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "tk-tools solve failed: {stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout.contains("solved:"),
        "expected a `solved:` line, got:\n{stdout}"
    );

    let json = std::fs::read_to_string(&json_path).expect("solve must write the JSON report");
    let _ = std::fs::remove_file(&json_path);
    assert!(
        json.contains("\"solved\": true"),
        "expected \"solved\": true in the JSON report:\n{json}"
    );
}

#[test]
fn unsolved_at_a_shallow_depth_reports_every_iteration() {
    let started = std::time::Instant::now();
    let output = Command::new(env!("CARGO_BIN_EXE_tk-tools"))
        .args(["solve", "--ruleset", "bestemshi", "--max-depth", "3"])
        .output()
        .expect("failed to run tk-tools");
    let elapsed = started.elapsed();

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "tk-tools solve failed: {stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        elapsed.as_secs() < 5,
        "solving bestemshi to depth 3 took too long: {elapsed:?}"
    );

    let depth_lines = stdout.lines().filter(|l| l.starts_with("depth ")).count();
    if stdout.contains("unsolved:") {
        assert_eq!(
            depth_lines, 3,
            "expected one `depth` line per completed iteration:\n{stdout}"
        );
    } else {
        assert!(
            stdout.contains("solved:"),
            "expected either `solved:` or `unsolved:`:\n{stdout}"
        );
        assert!(
            depth_lines >= 1,
            "expected at least one `depth` line:\n{stdout}"
        );
    }
}
