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
