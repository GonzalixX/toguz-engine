//! Integration tests for `tk-tools solve` (Fase 2, plan §Paso 8, D9).

use std::process::Command;

use tk_core::{Color, Position, Ruleset};

/// Exhaustive negamax to exactly `depth` plies, mover's point of view,
/// `Score::raw()` units. `None` means some branch is still undecided at
/// `depth` (not every leaf is terminal); used only by
/// [`solves_a_position_that_needs_three_plies`] to compute an independent
/// reference value, so it never needs to be fast.
fn exhaustive_minimax(pos: &Position, rs: &Ruleset, depth: u32) -> Option<i32> {
    if let Some(outcome) = pos.is_terminal(rs) {
        return Some(i32::from(
            tk_eval::terminal_score(&outcome, pos.side()).raw(),
        ));
    }
    if depth == 0 {
        return None;
    }
    let moves = pos.legal_move_list(rs);
    if moves.is_empty() {
        return None;
    }
    let mut best: Option<i32> = None;
    for m in moves.iter() {
        let mut child = *pos;
        child.make_move(rs, *m);
        let v = -exhaustive_minimax(&child, rs, depth - 1)?;
        best = Some(best.map_or(v, |b: i32| b.max(v)));
    }
    best
}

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

/// White holds 1 stone in each of pit1 and pit2 (kazan 80), Black holds 1
/// stone in pit9 (kazan 79); found by exhaustive brute-force search. The
/// root has two legal moves (so the searcher's single-legal-move shortcut
/// never kicks in), Black's lone reply wraps all the way around into
/// White's row without capturing, and every one of White's replies to it
/// reaches the win threshold: the position needs exactly three plies to
/// prove, and every branch of the tree is decided by then.
const THREE_PLY_TKFEN: &str = "1,1,0,0,0,0,0,0,0/0,0,0,0,0,0,0,0,1 80 79 - - w 1";

#[test]
fn solves_a_position_that_needs_three_plies() {
    let rs = Ruleset::kazakh();
    let pos = Position::from_tkfen(&rs, THREE_PLY_TKFEN).expect("valid TK-FEN");
    assert!(pos.is_terminal(&rs).is_none());

    // Independent confirmation the position is not decided within one or two
    // plies but is a proven White win within three.
    assert_eq!(exhaustive_minimax(&pos, &rs, 1), None);
    assert_eq!(exhaustive_minimax(&pos, &rs, 2), None);
    let reference = exhaustive_minimax(&pos, &rs, 3).expect("decided within three plies");
    assert!(reference > 0, "expected a White win, got {reference}");

    let json_path = std::env::temp_dir().join(format!(
        "tk-tools-solve-three-ply-{}-{}.json",
        std::process::id(),
        line!()
    ));
    let output = Command::new(env!("CARGO_BIN_EXE_tk-tools"))
        .args([
            "solve",
            "--ruleset",
            "kazakh",
            "--tkfen",
            THREE_PLY_TKFEN,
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
    let solved_line = stdout
        .lines()
        .find(|l| l.starts_with("solved:"))
        .unwrap_or_else(|| panic!("expected a `solved:` line, got:\n{stdout}"));
    assert!(
        solved_line.contains("depth 3"),
        "expected the proof to complete at depth 3 (confirmed unsolvable at 1 or 2 above), got: {solved_line}"
    );

    let json = std::fs::read_to_string(&json_path).expect("solve must write the JSON report");
    let _ = std::fs::remove_file(&json_path);
    assert!(
        json.contains("\"solved\": true"),
        "expected \"solved\": true in the JSON report:\n{json}"
    );
    assert!(
        json.contains("\"evals\": 0,"),
        "expected a zero-eval (fully proven) iteration in the JSON report:\n{json}"
    );
    assert!(
        json.contains(&format!("\"value\": {reference},")),
        "expected \"value\": {reference} to match the reference minimax, got:\n{json}"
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
    // A hang guard, not a speed measurement: ~0.5 s alone, but this is a
    // debug binary under whatever else the machine runs (8.8 s observed with
    // three workspaces compiling at once), so only an unbounded search fails.
    assert!(
        elapsed.as_secs() < 120,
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
