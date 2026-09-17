//! Integration tests: launches the real `tk-engine` binary and speaks TKP to
//! it, both through `ProcessAgent` and by hand (ADR 0013).

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use tk_core::{Agent, Budget, Position, Ruleset};
use tk_protocol::ProcessAgent;

fn engine_cmd() -> String {
    env!("CARGO_BIN_EXE_tk-engine").to_string()
}

/// Path to the minimal untrained network fixture already used by `tk-net`'s
/// and `tk-agents`' own tests (Fase 5 Paso 2, reused here for Fase 6 Paso 1's
/// `NetFile`): random weights, enough to exercise the wiring, not the
/// strength of the agent.
fn dummy_net_path() -> String {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/tk-net/tests/fixtures/dummy.onnx"
    )
    .to_string()
}

#[test]
fn process_agent_plays_a_legal_move_at_fixed_depth() {
    let mut agent = ProcessAgent::spawn(
        &engine_cmd(),
        &[],
        &[("Hash".to_string(), "16".to_string())],
        Some(Duration::from_secs(30)),
    )
    .expect("spawn tk-engine");

    let rs = Ruleset::kazakh();
    agent.new_game(&rs);
    let pos = Position::initial(&rs);
    let report = agent.choose(&pos, Budget::depth(4));

    assert!(pos.legal_move_list(&rs).contains(report.best_move));
    assert_eq!(report.depth, 4);
    assert!(report.nodes > 0);
}

#[test]
fn process_agent_respects_a_time_budget() {
    let mut agent = ProcessAgent::spawn(
        &engine_cmd(),
        &[],
        &[("Hash".to_string(), "16".to_string())],
        Some(Duration::from_secs(30)),
    )
    .expect("spawn tk-engine");

    let rs = Ruleset::kazakh();
    agent.new_game(&rs);
    let pos = Position::initial(&rs);

    let start = Instant::now();
    let report = agent.choose(&pos, Budget::time(Duration::from_millis(200)));
    assert!(start.elapsed() < Duration::from_secs(1));
    assert!(pos.legal_move_list(&rs).contains(report.best_move));
}

#[test]
fn manual_protocol_session_produces_a_bestmove() {
    let mut child = Command::new(engine_cmd())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn tk-engine");
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();

    writeln!(stdin, "tkp").unwrap();
    let mut saw_tkpok = false;
    for line in &mut lines {
        let line = line.unwrap();
        if line == "tkpok" {
            saw_tkpok = true;
            break;
        }
    }
    assert!(saw_tkpok);

    writeln!(stdin, "isready").unwrap();
    let readyok = lines.next().unwrap().unwrap();
    assert_eq!(readyok, "readyok");

    writeln!(stdin, "go depth 3").unwrap();
    let mut saw_bestmove = false;
    for line in &mut lines {
        let line = line.unwrap();
        if line.starts_with("bestmove") {
            saw_bestmove = true;
            break;
        }
    }
    assert!(saw_bestmove);

    writeln!(stdin, "quit").unwrap();
    let _ = child.wait();
}

#[test]
fn three_hundred_consecutive_choices_never_panic() {
    let mut agent = ProcessAgent::spawn(
        &engine_cmd(),
        &[],
        &[("Hash".to_string(), "16".to_string())],
        Some(Duration::from_secs(30)),
    )
    .expect("spawn tk-engine");

    let rs = Ruleset::kazakh();
    agent.new_game(&rs);
    let mut pos = Position::initial(&rs);

    for _ in 0..300 {
        if pos.is_terminal(&rs).is_some() {
            agent.new_game(&rs);
            pos = Position::initial(&rs);
            continue;
        }
        let report = agent.choose(&pos, Budget::depth(1));
        assert!(pos.legal_move_list(&rs).contains(report.best_move));
        pos.make_move(&rs, report.best_move);
    }
}

#[test]
fn stop_aborts_an_infinite_search_quickly() {
    let mut child = Command::new(engine_cmd())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn tk-engine");
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();

    writeln!(stdin, "tkp").unwrap();
    for line in &mut lines {
        if line.unwrap() == "tkpok" {
            break;
        }
    }

    writeln!(stdin, "go infinite").unwrap();
    std::thread::sleep(Duration::from_millis(100));
    writeln!(stdin, "stop").unwrap();

    let start = Instant::now();
    let mut saw_bestmove = false;
    for line in &mut lines {
        let line = line.unwrap();
        if line.starts_with("bestmove") {
            saw_bestmove = true;
            break;
        }
    }
    assert!(saw_bestmove);
    assert!(start.elapsed() < Duration::from_millis(500));

    writeln!(stdin, "quit").unwrap();
    let _ = child.wait();
}

/// `NetFile` pointed at a real (if untrained) network makes the engine play
/// with the Gumbel AlphaZero agent instead of `Searcher`: a legal move comes
/// back both under a depth budget and under a movetime budget (Fase 6 Paso
/// 1, ADR 0017).
#[test]
fn netfile_agent_plays_a_legal_move() {
    let mut agent = ProcessAgent::spawn(
        &engine_cmd(),
        &[],
        &[("NetFile".to_string(), dummy_net_path())],
        Some(Duration::from_secs(30)),
    )
    .expect("spawn tk-engine");

    let rs = Ruleset::kazakh();
    agent.new_game(&rs);
    let pos = Position::initial(&rs);

    let report = agent.choose(&pos, Budget::depth(1));
    assert!(pos.legal_move_list(&rs).contains(report.best_move));

    let start = Instant::now();
    let report = agent.choose(&pos, Budget::time(Duration::from_millis(200)));
    assert!(start.elapsed() < Duration::from_secs(2));
    assert!(pos.legal_move_list(&rs).contains(report.best_move));
}

/// `setoption name NetFile value <ruta inexistente>` must fail loudly, with
/// an error that names the offending path, rather than leaving the engine
/// quietly playing alpha-beta (Fase 6 Paso 1, same fail-fast criterion as
/// `net=`/`nnue=`/`tb=` in `tk-agents`).
#[test]
fn netfile_with_a_missing_network_reports_an_error_naming_the_path() {
    let mut child = Command::new(engine_cmd())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn tk-engine");
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();

    writeln!(stdin, "tkp").unwrap();
    for line in &mut lines {
        if line.unwrap() == "tkpok" {
            break;
        }
    }

    let bad_path = "/no/existe/red-campeona.onnx";
    writeln!(stdin, "setoption name NetFile value {bad_path}").unwrap();

    let mut saw_error_with_path = false;
    writeln!(stdin, "isready").unwrap();
    for line in &mut lines {
        let line = line.unwrap();
        if line.starts_with("info string error") {
            assert!(
                line.contains(bad_path),
                "error line does not name the path: {line:?}"
            );
            saw_error_with_path = true;
        }
        if line == "readyok" {
            break;
        }
    }
    assert!(saw_error_with_path, "expected an info string error line");

    // The failed `NetFile` must not have left the engine on the neural
    // agent: a `go` right after still returns a legal move via `Searcher`,
    // proving there was no silent degradation the other way either (the
    // engine keeps working, it just never adopted the missing network).
    writeln!(stdin, "go depth 1").unwrap();
    let mut saw_bestmove = false;
    for line in &mut lines {
        if line.unwrap().starts_with("bestmove") {
            saw_bestmove = true;
            break;
        }
    }
    assert!(saw_bestmove);

    writeln!(stdin, "quit").unwrap();
    let _ = child.wait();
}
