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

/// A path inside the OS temp directory guaranteed not to exist, unique per
/// call: a literal `/no/existe...` is not portable (there is no `/` root on
/// Windows).
fn missing_path(tag: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock before UNIX_EPOCH")
        .as_nanos();
    std::env::temp_dir()
        .join(format!("tk-missing-{tag}-{}-{nanos}", std::process::id()))
        .display()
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

/// Fase 7 Bloque 1+2 regression, end to end through the real `tk-engine`
/// process: `az`'s own `info` lines never set `depth` (no uniform tree
/// depth to report), which is exactly the case that silently dropped every
/// one of them before `ProcessAgent::choose_watched`'s own fix
/// (`crates/tk-protocol/src/client.rs`, "used to check `info.depth.is_some()`
/// instead"). Also checks that the final line carries the root's own
/// policy (`Info::policy`, ADR 0013 addendum "Bloque 2") -- the diagnostic
/// this whole task was written to surface.
#[test]
fn netfile_agent_streams_progress_and_policy_over_tkp() {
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

    let mut progress_calls = 0u32;
    let mut saw_policy = false;
    let never_cancel = std::sync::atomic::AtomicBool::new(false);
    let report = agent.choose_watched(&pos, Budget::nodes(64), false, &never_cancel, &mut |info| {
        progress_calls += 1;
        if !info.policy.is_empty() {
            saw_policy = true;
        }
    });

    assert!(pos.legal_move_list(&rs).contains(report.best_move));
    assert!(
        progress_calls > 0,
        "az's own progress/final info line(s) must reach `on_info`, not just the final bestmove"
    );
    assert!(
        saw_policy,
        "the final info line must carry the root's own policy target/logits"
    );
}

/// `go ... continue` (Fase 7 Bloque 3) actually resumes the previous
/// search's tree on the real `tk-engine` process: the second call's own
/// `Info::resumed` must be `true`, and its reported node count must include
/// the first call's own work, not just what the second call itself spent.
#[test]
fn netfile_agent_resumes_a_previous_search_when_asked_to_continue() {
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
    let never_cancel = std::sync::atomic::AtomicBool::new(false);

    let first = agent.choose_watched(&pos, Budget::nodes(64), false, &never_cancel, &mut |_| {});
    // `Budget::nodes` is a cap, not an exact target: the *sequential
    // halving* schedule's own flooring can converge to a single surviving
    // candidate (and stop) before spending every simulation it was
    // allotted (`tk_search::mcts::tests::search_gumbel_nodes_budget_caps_reported_nodes`
    // is the same property, measured directly against the search itself).
    assert!(first.nodes > 0 && first.nodes <= 64, "got {}", first.nodes);

    let mut saw_resumed = false;
    let second = agent.choose_watched(&pos, Budget::nodes(256), true, &never_cancel, &mut |info| {
        if info.resumed {
            saw_resumed = true;
        }
    });
    assert!(
        saw_resumed,
        "the engine must report Info::resumed when it actually resumed"
    );
    assert!(
        second.nodes > first.nodes,
        "a resumed search's own node count must include the first call's work: got {} after \
         {}",
        second.nodes,
        first.nodes
    );
    assert!(pos.legal_move_list(&rs).contains(second.best_move));
}

/// `go ... continue` for a position the engine has nothing cached for (the
/// very first `go` of a session) must not fail or hang: it just falls back
/// to an ordinary fresh search, and says so honestly (`Info::resumed ==
/// false`) rather than claiming a continuation that did not happen.
#[test]
fn netfile_agent_continue_with_nothing_cached_falls_back_to_a_fresh_search() {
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
    let never_cancel = std::sync::atomic::AtomicBool::new(false);

    let mut saw_resumed = false;
    let report = agent.choose_watched(&pos, Budget::nodes(64), true, &never_cancel, &mut |info| {
        if info.resumed {
            saw_resumed = true;
        }
    });
    assert!(
        !saw_resumed,
        "nothing was cached yet, so this must be reported as a fresh search"
    );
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

    let bad_path = missing_path("red-campeona.onnx");
    writeln!(stdin, "setoption name NetFile value {bad_path}").unwrap();

    // `{bad_path:?}`, not `bad_path` itself: `AgentSpec`'s own error message
    // names the path through `{value:?}` (`crates/tk-agents/src/spec.rs`),
    // which escapes the backslashes a Windows path is full of -- comparing
    // against the raw path would never match on this platform.
    let bad_path_debug = format!("{bad_path:?}");
    let mut saw_error_with_path = false;
    writeln!(stdin, "isready").unwrap();
    for line in &mut lines {
        let line = line.unwrap();
        if line.starts_with("info string error") {
            assert!(
                line.contains(&bad_path_debug),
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

/// A dedicated, uniquely named empty directory: a valid (if empty) tablebase
/// root, same convention `tk-agents`' own `az_accepts_an_existing_tablebase_directory`
/// test uses -- an empty directory loads no layer files, so the probe never
/// hits, but it is enough to exercise the wiring itself.
fn empty_tb_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("tk-engine-tb-test-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    dir
}

/// `NetFile` + `TbPath` together (Fase 6 Paso 5, ADR 0017 addendum) must
/// still build a working `az` agent that plays a legal move: the tablebase
/// wiring must not be silently dropped just because a neural network is also
/// loaded.
#[test]
fn netfile_and_tbpath_together_play_a_legal_move() {
    let dir = empty_tb_dir("together");
    let mut agent = ProcessAgent::spawn(
        &engine_cmd(),
        &[],
        &[
            ("NetFile".to_string(), dummy_net_path()),
            ("TbPath".to_string(), dir.display().to_string()),
        ],
        Some(Duration::from_secs(30)),
    )
    .expect("spawn tk-engine");

    let rs = Ruleset::kazakh();
    agent.new_game(&rs);
    let pos = Position::initial(&rs);
    let report = agent.choose(&pos, Budget::depth(1));
    assert!(pos.legal_move_list(&rs).contains(report.best_move));

    std::fs::remove_dir_all(&dir).ok();
}

/// `setoption` carries no guarantee about the order `NetFile`/`TbPath`
/// arrive in over TKP: whichever comes first, the resulting `az` agent must
/// play the exact same move from the exact same position, same seed (Fase 6
/// Paso 5).
#[test]
fn netfile_and_tbpath_setoption_order_does_not_change_the_move() {
    let dir = empty_tb_dir("order");
    let net = dummy_net_path();
    let tb = dir.display().to_string();

    let mut net_then_tb = ProcessAgent::spawn(
        &engine_cmd(),
        &[],
        &[
            ("NetFile".to_string(), net.clone()),
            ("TbPath".to_string(), tb.clone()),
        ],
        Some(Duration::from_secs(30)),
    )
    .expect("spawn tk-engine (NetFile, TbPath)");
    let mut tb_then_net = ProcessAgent::spawn(
        &engine_cmd(),
        &[],
        &[
            ("TbPath".to_string(), tb.clone()),
            ("NetFile".to_string(), net),
        ],
        Some(Duration::from_secs(30)),
    )
    .expect("spawn tk-engine (TbPath, NetFile)");

    let rs = Ruleset::kazakh();
    net_then_tb.new_game(&rs);
    tb_then_net.new_game(&rs);
    let pos = Position::initial(&rs);

    let report_a = net_then_tb.choose(&pos, Budget::depth(1));
    let report_b = tb_then_net.choose(&pos, Budget::depth(1));
    assert_eq!(report_a.best_move, report_b.best_move);
    assert_eq!(report_a.score, report_b.score);

    std::fs::remove_dir_all(&dir).ok();
}

/// A `TbPath` that does not exist, set after a working `NetFile`, must fail
/// loudly with an error naming the path (same fail-fast criterion as
/// `NetFile`'s own missing-network case) and must not disturb the `az` agent
/// that `NetFile` already built.
#[test]
fn netfile_then_a_missing_tbpath_reports_an_error_naming_the_path() {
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

    writeln!(stdin, "setoption name NetFile value {}", dummy_net_path()).unwrap();
    writeln!(stdin, "isready").unwrap();
    for line in &mut lines {
        let line = line.unwrap();
        assert!(
            !line.starts_with("info string error"),
            "unexpected error setting NetFile: {line:?}"
        );
        if line == "readyok" {
            break;
        }
    }

    let bad_path = missing_path("tablas-bestemshi");
    writeln!(stdin, "setoption name TbPath value {bad_path}").unwrap();
    // `{bad_path:?}`, not `bad_path` itself: see the comment above the first
    // use of this pattern in this file.
    let bad_path_debug = format!("{bad_path:?}");
    let mut saw_error_with_path = false;
    writeln!(stdin, "isready").unwrap();
    for line in &mut lines {
        let line = line.unwrap();
        if line.starts_with("info string error") {
            assert!(
                line.contains(&bad_path_debug),
                "error line does not name the path: {line:?}"
            );
            saw_error_with_path = true;
        }
        if line == "readyok" {
            break;
        }
    }
    assert!(saw_error_with_path, "expected an info string error line");

    // The failed `TbPath` must not have broken the `az` agent `NetFile`
    // already built: a `go` right after still returns a legal move.
    writeln!(stdin, "newgame").unwrap();
    writeln!(stdin, "position startpos").unwrap();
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

/// `NetFile` + a real generated Bestemshi tablebase (Fase 6 Paso 5): with the
/// starting position of that rule set covered by layer `s = 0`, the `az`
/// agent must still build and play a legal move. Marked `#[ignore]` because
/// it depends on `experiments/tablebases/bestemshi/` being present on disk;
/// regenerate it with
/// `tk-tbgen --ruleset bestemshi --from-layer 0 --to-layer 50` (or however
/// many layers are missing) if it is not.
#[test]
#[ignore = "requires experiments/tablebases/bestemshi/ on disk, see doc comment"]
fn netfile_with_the_real_bestemshi_tablebase_plays_a_legal_move() {
    let tb_dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../experiments/tablebases/bestemshi"
    )
    .to_string();
    let mut agent = ProcessAgent::spawn(
        &engine_cmd(),
        &[],
        &[
            ("NetFile".to_string(), dummy_net_path()),
            ("TbPath".to_string(), tb_dir),
        ],
        Some(Duration::from_secs(30)),
    )
    .expect("spawn tk-engine");

    let rs = Ruleset::bestemshi();
    agent.new_game(&rs);
    let pos = Position::initial(&rs);
    let report = agent.choose(&pos, Budget::depth(1));
    assert!(pos.legal_move_list(&rs).contains(report.best_move));
}
