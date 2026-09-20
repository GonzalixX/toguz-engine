//! Integration test for `tk-play analyse`: runs the real binary against a
//! real TKP subprocess (`fake_engine`, `tk-play`'s own minimal test-only
//! engine, see `tests/support/fake_engine.rs`) over a small game fabricated
//! with `tk-core` (Fase 6 Paso 6).

use std::process::Command;

use tk_core::{Game, Ruleset, TknWriteOptions};

mod support;

/// Builds a short, valid, fully-played `.tkn` game (always the first legal
/// move for each side) and writes it to `path`.
fn fabricate_short_game(path: &std::path::Path) {
    let rs = Ruleset::kazakh();
    let mut game = Game::new(rs);
    game.set_header("Event", "tk-play fixture");
    game.set_header("White", "fixture-white");
    game.set_header("Black", "fixture-black");
    for _ in 0..8 {
        if game.outcome().is_some() {
            break;
        }
        let m = game.position().legal_move_list(game.ruleset())[0];
        game.play(m)
            .expect("a legal move from legal_move_list must play");
    }
    let text = game
        .to_tkn(&TknWriteOptions::default())
        .expect("headers are set");
    std::fs::write(path, text).expect("write the fixture .tkn");
}

#[test]
fn analyse_produces_one_line_per_played_move() {
    let dir = std::env::temp_dir();
    let tkn_path = dir.join(format!(
        "tk-play-analyse-fixture-{}.tkn",
        std::process::id()
    ));
    fabricate_short_game(&tkn_path);

    let output = Command::new(env!("CARGO_BIN_EXE_tk-play"))
        .args([
            "analyse",
            "--tkn",
            tkn_path.to_str().unwrap(),
            "--engine",
            support::fake_engine_path().to_str().expect("utf-8 path"),
            "--tc",
            "depth=1",
        ])
        .output()
        .expect("run tk-play analyse");

    let _ = std::fs::remove_file(&tkn_path);

    assert!(
        output.status.success(),
        "tk-play analyse failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let ply_lines: Vec<&str> = stdout.lines().filter(|l| l.contains("juega")).collect();
    assert_eq!(
        ply_lines.len(),
        8,
        "expected 8 per-ply lines, got:\n{stdout}"
    );
    for line in &ply_lines {
        assert!(line.contains("juega"), "line missing 'juega': {line:?}");
        assert!(
            line.contains("motor prefiere"),
            "line missing preferred move: {line:?}"
        );
        assert!(line.contains("valor"), "line missing value: {line:?}");
    }
    // `fake_engine` always plays the first legal move, exactly like the
    // fixture: every ply should match, so nothing should be flagged.
    assert!(
        stdout.contains("0 de 8 jugada(s) señalada(s)"),
        "unexpected mismatch against a fixture built from the same first-legal-move policy:\n{stdout}"
    );
}

#[test]
fn analyse_rejects_an_out_of_range_game_index() {
    let dir = std::env::temp_dir();
    let tkn_path = dir.join(format!("tk-play-analyse-range-{}.tkn", std::process::id()));
    fabricate_short_game(&tkn_path);

    let output = Command::new(env!("CARGO_BIN_EXE_tk-play"))
        .args([
            "analyse",
            "--tkn",
            tkn_path.to_str().unwrap(),
            "--engine",
            support::fake_engine_path().to_str().expect("utf-8 path"),
            "--game",
            "2",
        ])
        .output()
        .expect("run tk-play analyse");

    let _ = std::fs::remove_file(&tkn_path);

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("fuera de rango"), "stderr: {stderr}");
}
