//! Integration tests: launches the real `tk-engine` binary and speaks TKP to
//! it, both through `ProcessAgent` and by hand (ADR 0013).

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use tk_agents::{build_az, AgentSpec};
use tk_core::{Agent, Budget, Color, Position, Ruleset};
use tk_protocol::{ProcessAgent, Response};

/// The real binary, inside the build directory: from here a bare engine finds
/// the repository's `data/` (the v1 defaults) when it exists.
fn real_engine_cmd() -> String {
    env!("CARGO_BIN_EXE_tk-engine").to_string()
}

/// A private copy of the binary in a temp directory with no `data/` anywhere
/// above it, so a bare engine is the classical searcher whatever the
/// repository holds. Every test that does not exercise the v1 defaults runs
/// this one.
fn engine_cmd() -> String {
    static COPY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    COPY.get_or_init(|| {
        // Best effort: copies left by earlier runs (a static cannot clean up
        // after itself when the process exits).
        if let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) {
            for entry in entries.flatten() {
                if entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("tk-engine-bare-")
                {
                    let _ = std::fs::remove_dir_all(entry.path());
                }
            }
        }
        let dir = std::env::temp_dir().join(format!("tk-engine-bare-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create temp dir for the engine copy");
        let dest = dir.join(if cfg!(windows) {
            "tk-engine.exe"
        } else {
            "tk-engine"
        });
        std::fs::copy(real_engine_cmd(), &dest).expect("copy tk-engine binary");
        dest.display().to_string()
    })
    .clone()
}

/// Path to the minimal untrained network fixture already used by `tk-net`'s
/// and `tk-agents`' own tests (Fase 5 Paso 2, reused here for Fase 6 Paso 1's
/// `NetFile`): random weights, enough to exercise the wiring, not the
/// strength of the agent.
fn dummy_net_path() -> String {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/tk-net/tests/fixtures/dummy.safetensors"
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
    let report = agent.choose(&pos, &[], Budget::depth(4));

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
    let report = agent.choose(&pos, &[], Budget::time(Duration::from_millis(200)));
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
        let report = agent.choose(&pos, &[], Budget::depth(1));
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
/// back both under a node budget and under a movetime budget (Fase 6 Paso
/// 1, ADR 0017). Not a depth budget: this agent ignores depth (roadmap §5).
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

    let report = agent.choose(&pos, &[], Budget::nodes(32));
    assert!(pos.legal_move_list(&rs).contains(report.best_move));

    let start = Instant::now();
    let report = agent.choose(&pos, &[], Budget::time(Duration::from_millis(200)));
    assert!(start.elapsed() < Duration::from_secs(2));
    assert!(pos.legal_move_list(&rs).contains(report.best_move));
}

/// `go depth 1` with `NetFile` set must be rejected (roadmap §5: the Gumbel
/// MCTS path ignores depth), with an `info string error` line naming the
/// reason followed by `bestmove none` -- not a silent fallback to some
/// default simulation count.
#[test]
fn netfile_rejects_a_depth_only_go() {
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

    writeln!(stdin, "newgame").unwrap();
    writeln!(stdin, "position startpos").unwrap();
    writeln!(stdin, "go depth 1").unwrap();
    let mut saw_error = false;
    let mut saw_bestmove_none = false;
    for line in &mut lines {
        let line = line.unwrap();
        if line.starts_with("info string error") {
            assert!(
                line.contains("ignores depth"),
                "error line does not explain why: {line:?}"
            );
            saw_error = true;
        }
        if line == "bestmove none" {
            saw_bestmove_none = true;
            break;
        }
    }
    assert!(saw_error, "expected an info string error line");
    assert!(saw_bestmove_none, "expected bestmove none");

    writeln!(stdin, "quit").unwrap();
    let _ = child.wait();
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
    let report = agent.choose_watched(
        &pos,
        &[],
        Budget::nodes(64),
        false,
        &never_cancel,
        &mut |info| {
            progress_calls += 1;
            if !info.policy.is_empty() {
                saw_policy = true;
            }
        },
    );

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

/// The `NetFile` path really spends its budget over TKP when nothing
/// interrupts it: `go nodes N` reports close to `N` simulations (the Gumbel
/// round sizing may stop a few short of `N`, never above it) and `go
/// movetime` reports a non-zero count. A shell pipe such as `printf
/// '...go nodes 20000\nquit\n' | tk-engine` shows `nodes 0` instead because
/// `quit` raises `stop` (ADR 0013) before the first simulation. That is
/// protocol behaviour, not a missing search.
#[test]
fn netfile_agent_spends_its_node_and_time_budget_over_tkp() {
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

    let n = 2000;
    let report = agent.choose(&pos, &[], Budget::nodes(n));
    assert!(pos.legal_move_list(&rs).contains(report.best_move));
    assert!(
        report.nodes > n / 2 && report.nodes <= n,
        "`go nodes {n}` searched {} nodes",
        report.nodes
    );

    let report = agent.choose(&pos, &[], Budget::time(Duration::from_millis(200)));
    assert!(pos.legal_move_list(&rs).contains(report.best_move));
    assert!(report.nodes > 0, "`go movetime 200` searched 0 nodes");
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

    let first = agent.choose_watched(
        &pos,
        &[],
        Budget::nodes(64),
        false,
        &never_cancel,
        &mut |_| {},
    );
    // `Budget::nodes` is a cap, not an exact target: the *sequential
    // halving* schedule's own flooring can converge to a single surviving
    // candidate (and stop) before spending every simulation it was
    // allotted (`tk_search::mcts::tests::search_gumbel_nodes_budget_caps_reported_nodes`
    // is the same property, measured directly against the search itself).
    assert!(first.nodes > 0 && first.nodes <= 64, "got {}", first.nodes);

    let mut saw_resumed = false;
    let second = agent.choose_watched(
        &pos,
        &[],
        Budget::nodes(256),
        true,
        &never_cancel,
        &mut |info| {
            if info.resumed {
                saw_resumed = true;
            }
        },
    );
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
    let report = agent.choose_watched(
        &pos,
        &[],
        Budget::nodes(64),
        true,
        &never_cancel,
        &mut |info| {
            if info.resumed {
                saw_resumed = true;
            }
        },
    );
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

    let bad_path = missing_path("red-campeona.safetensors");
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
    let report = agent.choose(&pos, &[], Budget::nodes(32));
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

    let report_a = net_then_tb.choose(&pos, &[], Budget::nodes(32));
    let report_b = tb_then_net.choose(&pos, &[], Budget::nodes(32));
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
    // `nodes`, not `depth`: this agent ignores depth (roadmap §5).
    writeln!(stdin, "newgame").unwrap();
    writeln!(stdin, "position startpos").unwrap();
    writeln!(stdin, "go nodes 32").unwrap();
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
/// it depends on `data/tablebases/bestemshi/` being present on disk;
/// regenerate it with
/// `tk-tbgen --ruleset bestemshi --from-layer 0 --to-layer 50` (or however
/// many layers are missing) if it is not.
#[test]
#[ignore = "requires data/tablebases/bestemshi/ on disk, see doc comment"]
fn netfile_with_the_real_bestemshi_tablebase_plays_a_legal_move() {
    let tb_dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/tablebases/bestemshi"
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
    let report = agent.choose(&pos, &[], Budget::nodes(32));
    assert!(pos.legal_move_list(&rs).contains(report.best_move));
}

/// `setoption name Seed value 7` (roadmap §5) must be accepted without an
/// `info string error` line, and `Seed` must appear in the `tkp` handshake's
/// own option list.
#[test]
fn seed_is_accepted_and_listed_in_the_options() {
    let mut child = Command::new(engine_cmd())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn tk-engine");
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();

    writeln!(stdin, "tkp").unwrap();
    let mut saw_seed_option = false;
    for line in &mut lines {
        let line = line.unwrap();
        if line.starts_with("option name Seed") {
            saw_seed_option = true;
        }
        if line == "tkpok" {
            break;
        }
    }
    assert!(saw_seed_option, "Seed missing from the option list");

    writeln!(stdin, "setoption name Seed value 7").unwrap();
    writeln!(stdin, "isready").unwrap();
    for line in &mut lines {
        let line = line.unwrap();
        assert!(
            !line.starts_with("info string error"),
            "unexpected error setting Seed: {line:?}"
        );
        if line == "readyok" {
            break;
        }
    }

    writeln!(stdin, "quit").unwrap();
    let _ = child.wait();
}

/// `LongNetFile` and `LongNetMs` (roadmap §10 item 5) are listed, accepted in
/// either order relative to `NetFile`, and a missing long network is rejected
/// naming the path.
#[test]
fn long_net_options_are_listed_and_accepted_in_any_order() {
    let mut child = Command::new(engine_cmd())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn tk-engine");
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();

    writeln!(stdin, "tkp").unwrap();
    let (mut saw_file, mut saw_ms) = (false, false);
    for line in &mut lines {
        let line = line.unwrap();
        saw_file |= line.starts_with("option name LongNetFile type string");
        saw_ms |= line.starts_with("option name LongNetMs type spin default 1000 min 1");
        if line == "tkpok" {
            break;
        }
    }
    assert!(saw_file, "LongNetFile missing from the option list");
    assert!(saw_ms, "LongNetMs missing from the option list");

    let bad_path = missing_path("long.safetensors");
    writeln!(
        stdin,
        "setoption name LongNetFile value {}",
        dummy_net_path()
    )
    .unwrap();
    writeln!(stdin, "setoption name LongNetMs value 250").unwrap();
    writeln!(stdin, "setoption name NetFile value {}", dummy_net_path()).unwrap();
    writeln!(
        stdin,
        "setoption name LongNetFile value {}",
        dummy_net_path()
    )
    .unwrap();
    writeln!(stdin, "isready").unwrap();
    for line in &mut lines {
        let line = line.unwrap();
        assert!(
            !line.starts_with("info string error"),
            "unexpected error: {line:?}"
        );
        if line == "readyok" {
            break;
        }
    }

    writeln!(stdin, "setoption name LongNetFile value {bad_path}").unwrap();
    writeln!(stdin, "isready").unwrap();
    let mut saw_error = false;
    for line in &mut lines {
        let line = line.unwrap();
        saw_error |= line.starts_with("info string error");
        if line == "readyok" {
            break;
        }
    }
    assert!(saw_error, "a missing long network must be rejected");

    writeln!(stdin, "quit").unwrap();
    let _ = child.wait();
}

/// `Seed` (roadmap §5) must actually reach `az`'s own search, not merely be
/// accepted and ignored: `tk-engine` behind TKP with `NetFile`+`Seed=s` must
/// play the exact same moves as the in-process `az:net=<path>` agent built
/// with that same `s` ([`build_az`]), the two sharing the single seed
/// mixing/construction code `tk-agents`'s own
/// `build_az_matches_build_move_for_move` regression test already checks --
/// this is that same property, played over TKP instead.
///
/// A test that instead compared two `tkp` sessions to each other (as an
/// earlier version of this test did) would pass even if `Seed` were silently
/// ignored, since both sessions would then fall back to the same hardcoded
/// default seed; comparing against a fresh in-process `az` built with the
/// exact seed under test is what actually exercises the wiring.
///
/// Checked in both `setoption` arrival orders (`Seed` before `NetFile` and
/// the reverse -- `setoption` carries no guarantee about order, `TkEngine`'s
/// own struct doc comment), and across a `new_game` boundary within the same
/// session: `net_seed` is never reset there, so the
/// second game must still agree with a *freshly built* in-process `az` using
/// the same seed.
///
/// `s` is `u64::MAX`, above `i64::MAX` on purpose: the arena's own seed
/// mixing (`tk_agents::spec::mix`, reached through `build_agent`'s automatic
/// `Seed`) can produce seeds in that upper half of the `u64` range, and this
/// whole path (TKP wire text, `str::parse`, `OptionKind::Spin`'s own
/// `i64`-typed `default`/`min`/`max` metadata) must not silently truncate or
/// reject one.
#[test]
fn seed_reaches_azs_search_in_either_setoption_order() {
    let net = dummy_net_path();
    let s: u64 = u64::MAX;
    let rs = Ruleset::kazakh();
    let spec = AgentSpec::parse(&format!("az:net={net}")).unwrap();

    for seed_first in [true, false] {
        let options = if seed_first {
            vec![
                ("Seed".to_string(), s.to_string()),
                ("NetFile".to_string(), net.clone()),
            ]
        } else {
            vec![
                ("NetFile".to_string(), net.clone()),
                ("Seed".to_string(), s.to_string()),
            ]
        };
        let mut tkp =
            ProcessAgent::spawn(&engine_cmd(), &[], &options, Some(Duration::from_secs(30)))
                .unwrap_or_else(|e| panic!("spawn tk-engine (seed_first={seed_first}): {e}"));

        // Two games, `new_game` between them, each compared against a
        // *freshly built* in-process `az` agent using the same seed: `Seed`
        // must keep applying past `new_game`, not just to the first game of
        // the session.
        for game in 0..2 {
            let mut in_process = build_az(&spec, s).expect("build in-process az");
            tkp.new_game(&rs);
            in_process.new_game(&rs);
            let mut pos = Position::initial(&rs);

            for _ in 0..6 {
                if pos.is_terminal(&rs).is_some() {
                    break;
                }
                let report_tkp = tkp.choose(&pos, &[], Budget::nodes(32));
                let report_in_process = in_process.choose(&pos, &[], Budget::nodes(32));
                assert_eq!(
                    report_tkp.best_move, report_in_process.best_move,
                    "seed_first={seed_first}, game={game}"
                );
                assert_eq!(
                    report_tkp.score, report_in_process.score,
                    "seed_first={seed_first}, game={game}"
                );
                pos.make_move(&rs, report_tkp.best_move);
            }
        }
    }
}

/// `ProcessAgent::try_set_option` for an option `tk-engine` does not know at
/// all must return `Ok`, and the engine must keep playing legal moves
/// afterwards -- the rejection is tolerated, not treated as the process
/// being broken.
#[test]
fn try_set_option_tolerates_an_unknown_option_and_the_engine_keeps_working() {
    let mut agent = ProcessAgent::spawn(
        &engine_cmd(),
        &[],
        &[("Hash".to_string(), "16".to_string())],
        Some(Duration::from_secs(30)),
    )
    .expect("spawn tk-engine");

    agent
        .try_set_option("Bogus", "1")
        .expect("an unknown option must be tolerated, not fail the call");

    let rs = Ruleset::kazakh();
    agent.new_game(&rs);
    let pos = Position::initial(&rs);
    let report = agent.choose(&pos, &[], Budget::depth(1));
    assert!(pos.legal_move_list(&rs).contains(report.best_move));
}

/// An ordinary `go` (not `go continue`) also resumes onto `net_agent`'s own
/// kept tree between moves (roadmap 4.1, always on for `az`): two
/// consecutive `go nodes N` calls over `position startpos moves a b` then
/// `... moves a b c d` (`a`/`b` the engine's own first two replies) must both
/// play legally -- `Info::resumed`/`carried_visits` are not surfaced over
/// TKP (only `go continue`'s own intra-move resumption sets
/// `Info::resumed`), so legality across an evolving position is the
/// strongest observable check available here. `newgame` must reset the held
/// tree: a fresh session searching the initial position again must also
/// still play legally, exactly as before any tree was ever built.
#[test]
fn netfile_agent_resumes_between_ordinary_moves_and_newgame_resets_it() {
    let mut agent = ProcessAgent::spawn(
        &engine_cmd(),
        &[],
        &[("NetFile".to_string(), dummy_net_path())],
        Some(Duration::from_secs(30)),
    )
    .expect("spawn tk-engine");

    let rs = Ruleset::kazakh();
    agent.new_game(&rs);
    let mut pos = Position::initial(&rs);

    let report_a = agent.choose(&pos, &[], Budget::nodes(32));
    assert!(pos.legal_move_list(&rs).contains(report_a.best_move));
    pos.make_move(&rs, report_a.best_move);

    let report_b = agent.choose(&pos, &[], Budget::nodes(32));
    assert!(pos.legal_move_list(&rs).contains(report_b.best_move));
    pos.make_move(&rs, report_b.best_move);

    let report_c = agent.choose(&pos, &[], Budget::nodes(32));
    assert!(pos.legal_move_list(&rs).contains(report_c.best_move));
    pos.make_move(&rs, report_c.best_move);

    let report_d = agent.choose(&pos, &[], Budget::nodes(32));
    assert!(pos.legal_move_list(&rs).contains(report_d.best_move));

    // `newgame` clears `net_agent`'s held tree: a fresh session over the
    // initial position again must still play legally, unaffected by
    // whatever tree the game above left behind.
    agent.new_game(&rs);
    let fresh_pos = Position::initial(&rs);
    let fresh_report = agent.choose(&fresh_pos, &[], Budget::nodes(32));
    assert!(fresh_pos
        .legal_move_list(&rs)
        .contains(fresh_report.best_move));
}

// --------------------------------------------------------- ADR 0023

/// Breadth-first search from `start` for the shortest sequence of moves that
/// returns to its own Zobrist key without ever changing the kazan sum (a
/// capture-free cycle) -- the same technique
/// `tk_core::game::tests::find_capture_free_cycle` uses, reimplemented here
/// since this is a separate crate's integration test.
fn find_capture_free_cycle(rs: &Ruleset, start: Position) -> Option<Vec<tk_core::Move>> {
    use std::collections::{HashSet, VecDeque};

    let start_key = start.zobrist();
    let start_sum = u16::from(start.kazan(Color::White)) + u16::from(start.kazan(Color::Black));

    let mut queue: VecDeque<(Position, Vec<tk_core::Move>)> = VecDeque::new();
    let mut seen: HashSet<u64> = HashSet::new();
    queue.push_back((start, Vec::new()));
    seen.insert(start_key);

    const MAX_DEPTH: usize = 20;
    const MAX_VISITED: usize = 200_000;
    while let Some((pos, path)) = queue.pop_front() {
        if path.len() >= MAX_DEPTH || seen.len() >= MAX_VISITED {
            continue;
        }
        if pos.is_terminal(rs).is_some() {
            continue;
        }
        for &m in &pos.legal_move_list(rs) {
            let mut next = pos;
            next.make_move(rs, m);
            let sum = u16::from(next.kazan(Color::White)) + u16::from(next.kazan(Color::Black));
            if sum != start_sum {
                continue;
            }
            let mut next_path = path.clone();
            next_path.push(m);
            if next.zobrist() == start_key && !next_path.is_empty() {
                return Some(next_path);
            }
            if seen.insert(next.zobrist()) {
                queue.push_back((next, next_path));
            }
        }
    }
    None
}

/// Finds a `bestemshi` start position with exactly one stone per side (so it
/// has exactly one legal move -- no tuzdik exists to complicate that count)
/// that admits a real, capture-free walk back to its own Zobrist key: the
/// moves of that walk, in wire notation.
///
/// Tried over every `(i, j)` pair of pit indices (`i`: White's stone, `j`:
/// Black's), first hit wins; `bestemshi` is small enough that this always
/// finds one well within the search bounds.
fn bestemshi_forced_cycle() -> (Ruleset, Position, Vec<String>) {
    let rs = Ruleset::bestemshi();

    for i in 0..rs.pits_per_side as usize {
        for j in 0..rs.pits_per_side as usize {
            let mut pits = [0u8; 10];
            pits[i] = 1;
            pits[rs.pits_per_side as usize + j] = 1;
            // Asymmetric kazans (23 vs 25, still summing to the 48 stones
            // conservation requires alongside the two board stones, and
            // both safely under bestemshi's win threshold of 26 -- 28 vs 20
            // was tried first and made the start position itself terminal
            // by `Termination::Threshold`, which `find_capture_free_cycle`
            // then always rejected outright): a symmetric 24/24 split let
            // the classical evaluator's real score at some candidate
            // positions land on exactly `0` too, indistinguishable from the
            // repetition draw score this test needs to tell apart from a
            // real evaluation.
            let start = Position::from_parts(&rs, &pits, [23, 25], [0, 0], Color::White, 0);
            debug_assert_eq!(
                start.legal_move_list(&rs).len(),
                1,
                "a single stone per side has exactly one legal move"
            );
            if let Some(cycle) = find_capture_free_cycle(&rs, start) {
                let mut pos = start;
                let notations = cycle
                    .iter()
                    .map(|&mv| {
                        let text = pos.move_to_notation(&rs, mv);
                        pos.make_move(&rs, mv);
                        text
                    })
                    .collect();
                return (rs, start, notations);
            }
        }
    }
    panic!("no capture-free cycle found for bestemshi from any single-stone-per-side start");
}

/// Reads lines from `lines` until one parses as an `info` line reporting a
/// `score`, returning it. Panics if `bestmove` (or EOF) arrives first.
fn read_score(lines: &mut impl Iterator<Item = std::io::Result<String>>) -> i16 {
    for line in lines {
        let line = line.unwrap();
        if let Ok(Response::Info(info)) = line.parse::<Response>() {
            if let Some(score) = info.score {
                return score;
            }
        }
        assert!(
            !line.starts_with("bestmove"),
            "bestmove arrived before any info line reported a score: {line:?}"
        );
    }
    panic!("engine closed its output before reporting a score");
}

/// Runs one `tkp` session: `setoption`s (plus `Ruleset`), `newgame`,
/// `position tkfen <fen> moves <moves...>`, `go depth 1`, and returns the
/// reported score.
fn score_after(rs_name: &str, fen: &str, moves: &[String], options: &[(&str, &str)]) -> i16 {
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
    writeln!(stdin, "setoption name Ruleset value {rs_name}").unwrap();
    for (name, value) in options {
        writeln!(stdin, "setoption name {name} value {value}").unwrap();
    }
    writeln!(stdin, "newgame").unwrap();
    let move_list = moves.join(" ");
    if move_list.is_empty() {
        writeln!(stdin, "position tkfen {fen}").unwrap();
    } else {
        writeln!(stdin, "position tkfen {fen} moves {move_list}").unwrap();
    }
    writeln!(stdin, "go depth 1").unwrap();
    let score = read_score(&mut lines);

    writeln!(stdin, "quit").unwrap();
    let _ = child.wait();
    score
}

/// `RepetitionDraw` (ADR 0023) must actually reach the classical search's
/// repetition heuristic through `position ... moves ...`'s real key history,
/// not merely be accepted: a position reached by walking a real,
/// capture-free cycle once (so its own key already occurs earlier in the
/// session's history) must score `+0.00` at `RepetitionDraw=true` and a real,
/// non-zero evaluation at `RepetitionDraw=false` -- and that `false` score
/// must be byte-identical to the same position's score when it carries no
/// history at all (a bare `position tkfen <fen>`, no `moves`), since
/// `RepetitionDraw=false` makes the search ignore history entirely (ADR 0023
/// D4: bit-identical to before the ADR).
#[test]
fn repetition_draw_option_reaches_the_classical_searchs_history() {
    let (rs, start, notations) = bestemshi_forced_cycle();
    let fen = start.to_tkfen(&rs);

    let score_empty_true = score_after("bestemshi", &fen, &[], &[("RepetitionDraw", "true")]);
    let score_history_false = score_after(
        "bestemshi",
        &fen,
        &notations,
        &[("RepetitionDraw", "false")],
    );
    let score_history_true =
        score_after("bestemshi", &fen, &notations, &[("RepetitionDraw", "true")]);

    assert_eq!(
        score_history_false, score_empty_true,
        "RepetitionDraw=false must ignore history entirely: same score as no history at all"
    );
    assert_eq!(
        score_history_true, 0,
        "a forced move back into the session's own history must score a draw \
         under RepetitionDraw=true"
    );
    assert_ne!(
        score_history_true, score_history_false,
        "RepetitionDraw must actually change the reported score for the same \
         position and the same real history"
    );
}

/// Runs one raw TKP session on the dummy net with `Threads` set to
/// `threads` and returns `Threads`' announced option line, the final `info`
/// line of `go nodes 2000` with its wall-clock fields (`time`, `nps`)
/// removed, and the `bestmove` line.
fn threads_session(threads: usize) -> (String, String, String) {
    let mut child = Command::new(engine_cmd())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn tk-engine");
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();

    writeln!(stdin, "tkp").unwrap();
    let mut option_line = String::new();
    for line in &mut lines {
        let line = line.unwrap();
        if line == "tkpok" {
            break;
        }
        if line.starts_with("option name Threads") {
            option_line = line;
        }
    }
    writeln!(stdin, "setoption name NetFile value {}", dummy_net_path()).unwrap();
    writeln!(stdin, "setoption name Threads value {threads}").unwrap();
    writeln!(stdin, "isready").unwrap();
    for line in &mut lines {
        let line = line.unwrap();
        assert!(
            !line.starts_with("info string error"),
            "unexpected error setting options: {line:?}"
        );
        if line == "readyok" {
            break;
        }
    }
    writeln!(stdin, "newgame").unwrap();
    writeln!(stdin, "position startpos").unwrap();
    writeln!(stdin, "go nodes 2000").unwrap();
    let mut last_info = String::new();
    let mut bestmove = String::new();
    for line in &mut lines {
        let line = line.unwrap();
        if line.starts_with("bestmove") {
            bestmove = line;
            break;
        }
        if line.starts_with("info ") {
            last_info = line;
        }
    }
    writeln!(stdin, "quit").unwrap();
    let _ = child.wait();

    let mut tokens = last_info.split_whitespace().peekable();
    let mut stripped = Vec::new();
    while let Some(token) = tokens.next() {
        if token == "time" || token == "nps" {
            tokens.next();
        } else {
            stripped.push(token);
        }
    }
    (option_line, stripped.join(" "), bestmove)
}

/// `Threads` (roadmap 4.3) is announced as a spin 0..64 (0 = automatic since
/// roadmap 4.8) defaulting to 0, and
/// at fixed nodes `Threads 4` gives the same `bestmove` and the same final
/// `info` line (apart from its wall-clock fields) as `Threads 1`.
#[test]
fn threads_option_is_listed_and_does_not_change_a_fixed_node_search() {
    let (option_1, info_1, best_1) = threads_session(1);
    let (_, info_4, best_4) = threads_session(4);
    assert_eq!(
        option_1,
        "option name Threads type spin default 0 min 0 max 64"
    );
    assert!(
        best_1.starts_with("bestmove ") && info_1.contains("nodes"),
        "{best_1:?} {info_1:?}"
    );
    assert_eq!(best_1, best_4);
    assert_eq!(info_1, info_4);
}

/// `Threads` outside `0..=64` is rejected like any other bad spin value.
#[test]
fn threads_option_rejects_out_of_range_values() {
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
    writeln!(stdin, "setoption name Threads value 65").unwrap();
    writeln!(stdin, "isready").unwrap();
    let mut saw_error = false;
    for line in &mut lines {
        let line = line.unwrap();
        if line.starts_with("info string error") {
            saw_error = true;
        }
        if line == "readyok" {
            break;
        }
    }
    assert!(saw_error, "Threads 65 should be rejected");
    writeln!(stdin, "quit").unwrap();
    let _ = child.wait();
}

/// Roadmap 4.8: with `Threads`/`TreeMB` left alone the engine resolves them
/// automatically and says so in an `info string`; an explicit `Threads 1` is
/// reported as set; `TreeMB 64` is accepted and an out-of-range value is not.
#[test]
fn automatic_threads_and_tree_are_reported_and_tree_mb_is_validated() {
    let run = |setup: &[&str]| -> (Vec<String>, Vec<String>) {
        let mut child = Command::new(engine_cmd())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("spawn tk-engine");
        let mut stdin = child.stdin.take().unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        writeln!(stdin, "tkp").unwrap();
        let mut options = Vec::new();
        for line in &mut lines {
            let line = line.unwrap();
            if line == "tkpok" {
                break;
            }
            options.push(line);
        }
        writeln!(stdin, "setoption name NetFile value {}", dummy_net_path()).unwrap();
        for cmd in setup {
            writeln!(stdin, "{cmd}").unwrap();
        }
        writeln!(stdin, "isready").unwrap();
        writeln!(stdin, "newgame").unwrap();
        writeln!(stdin, "position startpos").unwrap();
        writeln!(stdin, "go nodes 2000").unwrap();
        let mut infos = Vec::new();
        for line in &mut lines {
            let line = line.unwrap();
            let done = line.starts_with("bestmove");
            if line.starts_with("info string") {
                infos.push(line);
            }
            if done {
                break;
            }
        }
        writeln!(stdin, "quit").unwrap();
        let _ = child.wait();
        (options, infos)
    };

    let (options, infos) = run(&[]);
    assert!(options
        .iter()
        .any(|l| l.starts_with("option name TreeMB type spin default 0 min 0 max ")));
    assert!(
        infos.iter().any(|l| l.contains("config Threads ")
            && l.contains("(auto) TreeMB ")
            && !l.contains("error")),
        "{infos:?}"
    );

    let (_, infos) = run(&[
        "setoption name Threads value 1",
        "setoption name TreeMB value 64",
    ]);
    assert!(
        infos
            .iter()
            .any(|l| l.contains("config Threads 1 (set) TreeMB 64 (set)")),
        "{infos:?}"
    );

    let (_, infos) = run(&["setoption name TreeMB value 999999999999"]);
    assert!(
        infos.iter().any(|l| l.starts_with("info string error")),
        "{infos:?}"
    );
}

/// Runs `script` (TKP lines) against `cmd` from `cwd` and returns every
/// output line up to `bestmove`.
fn run_script(cmd: &str, cwd: &std::path::Path, script: &str) -> Vec<String> {
    let mut child = Command::new(cmd)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn tk-engine");
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    write!(stdin, "{script}").unwrap();
    let mut out = Vec::new();
    for line in BufReader::new(stdout).lines() {
        let line = line.unwrap();
        let done = line.starts_with("bestmove");
        out.push(line);
        if done {
            break;
        }
    }
    writeln!(stdin, "quit").unwrap();
    let _ = child.wait();
    out
}

/// With no `data/` around, a bare engine advertises empty defaults, says so
/// at the first `go` and plays the classical searcher (a depth-only budget is
/// accepted).
#[test]
fn bare_engine_without_data_is_classical_and_says_so() {
    let dir = std::env::temp_dir().join(format!("tk-engine-cwd-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = run_script(
        &engine_cmd(),
        &dir,
        "tkp
newgame
position startpos
go depth 3
",
    );
    for name in ["NetFile", "LongNetFile", "BookFile", "TbPath"] {
        let want = format!("option name {name} type string default <empty>");
        assert!(out.contains(&want), "missing {want:?} in {out:?}");
    }
    assert!(
        out.iter()
            .any(|l| l.contains("no default network found; playing the classical searcher")),
        "{out:?}"
    );
    assert!(out.last().unwrap().starts_with("bestmove"), "{out:?}");
}

/// With the repository's data present, a bare engine plays the v1
/// configuration and an explicit empty `NetFile` brings the classical
/// searcher back.
#[test]
fn bare_engine_with_repo_data_is_v1_and_empty_netfile_is_classical() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    if !repo
        .join("data/nets/kazakh/fb311c-gen20.safetensors")
        .is_file()
    {
        eprintln!("skipped: the champion network is not in this checkout");
        return;
    }
    let tmp = std::env::temp_dir();
    let v1 = run_script(
        &real_engine_cmd(),
        &tmp,
        "tkp
setoption name BookFile value
setoption name Threads value 1
newgame
position startpos
go nodes 50
",
    );
    assert!(
        v1.iter().any(|l| l.starts_with("info string config ")
            && l.contains(" NetFile ")
            && !l.contains(" NetFile none")),
        "{v1:?}"
    );
    assert!(
        v1.iter().any(
            |l| l.starts_with("option name NetFile type string default ")
                && !l.ends_with("<empty>")
        ),
        "{v1:?}"
    );
    let classical = run_script(
        &real_engine_cmd(),
        &tmp,
        "tkp
setoption name NetFile value
setoption name BookFile value
setoption name TbPath value
newgame
position startpos
go depth 3
",
    );
    assert!(
        !classical.iter().any(|l| l.contains("info string error")),
        "{classical:?}"
    );
    assert!(
        classical.last().unwrap().starts_with("bestmove"),
        "{classical:?}"
    );
}

/// A default network that exists but does not load: classical play, and the
/// warning says it failed to load (not that nothing was found).
#[test]
fn garbage_default_network_falls_back_with_a_load_failure_warning() {
    let dir = std::env::temp_dir().join(format!("tk-engine-garbage-{}", std::process::id()));
    let nets = dir.join("data/nets/kazakh");
    std::fs::create_dir_all(&nets).unwrap();
    std::fs::write(nets.join("fb311c-gen20.safetensors"), b"not a network").unwrap();
    let out = run_script(
        &engine_cmd(),
        &dir,
        "tkp
newgame
position startpos
go depth 3
",
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.iter()
            .any(|l| l.contains("default configuration failed to load:")
                && l.contains("playing the classical searcher")),
        "{out:?}"
    );
    assert!(out.last().unwrap().starts_with("bestmove"), "{out:?}");
}
