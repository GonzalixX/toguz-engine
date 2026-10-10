//! Integration tests for the arena's TKP support (ADR 0013): the real
//! `tk-engine` binary plugged in as a `tkp:cmd=…` agent.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tk_agents::AgentSpec;
use tk_arena::{
    build_agent, play_game, random_openings, ArenaError, Forfeit, GameSetup, MatchConfig, Progress,
    ProgressFn, TimeControl, Tournament,
};
use tk_core::{Agent, Ruleset};

fn engine_cmd() -> String {
    env!("CARGO_BIN_EXE_tk-engine").to_string()
}

/// Copies the real `tk-engine` binary next to itself under `dest_stem` (plus
/// the original's extension, e.g. `.exe` on Windows), so a test can make its
/// own private copy disappear without touching the one every other test
/// uses.
fn copy_engine_binary(dest_stem: &str) -> PathBuf {
    let src = PathBuf::from(engine_cmd());
    let mut dest = src.clone();
    dest.set_file_name(dest_stem);
    if let Some(ext) = src.extension() {
        dest.set_extension(ext);
    }
    std::fs::copy(&src, &dest).expect("copy tk-engine binary for the forfeit test");
    dest
}

/// The engine behind `tkp:cmd=<tk-engine>,Hash=16` is exactly `tk-search` +
/// `tk-eval` with default weights, the same as the internal `ab:hash=16`
/// agent; at a fixed depth and equal hash size the two must choose exactly
/// the same moves.
#[test]
fn tkp_engine_matches_the_internal_ab_agent_move_for_move() {
    let rs = Ruleset::kazakh();
    let tc = TimeControl::Depth(4);

    let tkp_spec = AgentSpec::parse(&format!("tkp:cmd={},Hash=16", engine_cmd())).unwrap();
    let ab_spec = AgentSpec::parse("ab:hash=16").unwrap();

    let mut tkp_white = build_agent(&tkp_spec, 0).expect("spawn tk-engine as tkp agent");
    let mut ab_black = tk_agents::build(&ab_spec, 0).unwrap();
    let setup_mixed = GameSetup {
        rs,
        opening: &[],
        tc,
        headers: Vec::new(),
    };
    let mixed = play_game(&setup_mixed, tkp_white.as_mut(), ab_black.as_mut()).unwrap();

    let mut ab_white = tk_agents::build(&ab_spec, 0).unwrap();
    let mut ab_black2 = tk_agents::build(&ab_spec, 0).unwrap();
    let setup_internal = GameSetup {
        rs,
        opening: &[],
        tc,
        headers: Vec::new(),
    };
    let internal = play_game(&setup_internal, ab_white.as_mut(), ab_black2.as_mut()).unwrap();

    assert_eq!(mixed.game.moves(), internal.game.moves());
}

/// The arena clears the file options only when the engine advertised a
/// non-empty default: a copy of the engine away from any `data/` advertises
/// none, is sent nothing, and plays the classical searcher all the same. (The
/// test above covers the other case whenever the repository's data exists:
/// the engine then advertises the v1 files and the arena must clear them to
/// get a depth-limited classical search.)
#[test]
fn tkp_engine_without_advertised_defaults_is_sent_no_file_options() {
    let dir = std::env::temp_dir().join(format!("tk-arena-bare-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut bare = dir.join("tk-engine");
    if let Some(ext) = PathBuf::from(engine_cmd()).extension() {
        bare.set_extension(ext);
    }
    std::fs::copy(engine_cmd(), &bare).unwrap();
    let spec = AgentSpec::parse(&format!("tkp:cmd={},Hash=16", bare.display())).unwrap();
    let mut agent = build_agent(&spec, 0).expect("spawn bare tk-engine as tkp agent");
    let rs = Ruleset::kazakh();
    agent.new_game(&rs);
    let pos = tk_core::Position::initial(&rs);
    let report = agent.choose(&pos, &[], tk_core::Budget::depth(3));
    assert_eq!(report.depth, 3);
    drop(agent);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Path to the champion network (`data/nets/kazakh/az-gen7.safetensors`),
/// not committed (models are versioned but kept out of the tests' own tree),
/// so callers must check [`std::path::Path::exists`] before using it and
/// fail with a clear message rather than a raw file-not-found error when it is
/// missing.
fn champion_net_path() -> String {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/nets/kazakh/az-gen7.safetensors"
    )
    .to_string()
}

/// Closes roadmap anomaly 2.1 (`docs/roadmap.md`) by construction: does the
/// `tkp` engine (`tkp:cmd=tk-engine,NetFile=…`) choose the exact same moves
/// as the in-process `az:net=…` agent, given the same network? Today only
/// statistics (a noisy `tk-arena-cli` match) answer that question; this is
/// the deterministic version, mirroring
/// [`tkp_engine_matches_the_internal_ab_agent_move_for_move`] above for the
/// neural path instead of the classical one -- same structure, same
/// mixed-then-internal comparison, same full-game `moves()` equality.
///
/// Determinism here rests on two things, both true today and both worth
/// naming so a future failure is diagnosed correctly:
///
/// 1. **A node budget, not a clock.** With `budget.nodes` set,
///    `search_gumbel_resumable` (`crates/tk-search/src/mcts/gumbel.rs`) takes
///    `single_round = true` and runs exactly `round_n = N` simulations, with
///    no clock-dependent round schedule. This test uses
///    `TimeControl::Nodes(1000)`; using `movetime` instead would make the
///    search itself non-deterministic and the test flaky.
/// 2. **The same effective seed on both sides.** `bins/tk-engine/src/main.rs`
///    (`build_net_agent`) always builds `NetFile`'s agent with
///    `build_az(&spec, 0)` -- the seed is hardcoded to `0`; TKP has no option
///    to change it. The in-process side below is therefore built with
///    `tk_agents::build(&az_spec, 0)`, that same literal `0`, so both sides
///    mix `0 ^ 0`. **This is fragile**: if `tk-engine` ever stops hardcoding
///    that seed, or the arena starts passing a nonzero one through, this
///    test will fail for that reason alone, not because the two search paths
///    actually diverged -- check `build_net_agent` in
///    `bins/tk-engine/src/main.rs` and this test's own `seed` arguments
///    before blaming the anomaly this test exists to close.
///
/// Ignored: needs `data/nets/kazakh/az-gen7.safetensors`, which is a trained
/// model and not committed (versioned models live under `data/nets/`
/// but are kept out of git, same reason `tk-tablebase`'s generated-data tests
/// are `#[ignore]`d, e.g.
/// `crates/tk-tablebase/tests/kazakh_layer_consistency.rs`). Run with:
///
/// ```text
/// cargo test -p tk-engine --test arena -- --ignored --nocapture
/// ```
#[test]
#[ignore = "requires data/nets/kazakh/az-gen7.safetensors (a trained model, not committed); run \
            with `cargo test -p tk-engine --test arena -- --ignored --nocapture`"]
fn tkp_engine_matches_the_internal_az_agent_move_for_move() {
    let net = champion_net_path();
    assert!(
        std::path::Path::new(&net).exists(),
        "missing {net}: this test needs the trained champion network \
         (data/nets/kazakh/az-gen7.safetensors), which is not committed -- generate or fetch it \
         before running this test with --ignored"
    );

    let rs = Ruleset::kazakh();
    let tc = TimeControl::Nodes(1000);

    let tkp_spec = AgentSpec::parse(&format!("tkp:cmd={},NetFile={net}", engine_cmd())).unwrap();
    let az_spec = AgentSpec::parse(&format!("az:net={net}")).unwrap();

    let mut tkp_white = build_agent(&tkp_spec, 0).expect("spawn tk-engine as tkp agent");
    let mut az_black = tk_agents::build(&az_spec, 0).unwrap();
    let setup_mixed = GameSetup {
        rs,
        opening: &[],
        tc,
        headers: Vec::new(),
    };
    let mixed = play_game(&setup_mixed, tkp_white.as_mut(), az_black.as_mut()).unwrap();

    let mut az_white = tk_agents::build(&az_spec, 0).unwrap();
    let mut az_black2 = tk_agents::build(&az_spec, 0).unwrap();
    let setup_internal = GameSetup {
        rs,
        opening: &[],
        tc,
        headers: Vec::new(),
    };
    let internal = play_game(&setup_internal, az_white.as_mut(), az_black2.as_mut()).unwrap();

    assert_eq!(
        mixed.game.moves(),
        internal.game.moves(),
        "tkp NetFile and the in-process az agent diverged under the same network and node \
         budget -- see the move lists above for the first semi-move where they disagree, and \
         check this test's own doc comment for the seed/budget assumptions this depends on \
         before concluding it is a search bug"
    );
}

/// `build_agent` reports a `tkp` process that cannot even be spawned as an
/// [`ArenaError::External`], not a panic or a [`ArenaError::Build`].
#[test]
fn build_agent_reports_a_missing_tkp_binary_as_external_error() {
    let spec = AgentSpec::parse("tkp:cmd=/no/existe/tk-engine-inexistente").unwrap();
    match build_agent(&spec, 0) {
        Err(ArenaError::External(_)) => {}
        other => panic!("expected ArenaError::External, got {}", other.is_ok()),
    }
}

/// A short match between a `tkp` engine and `random` finishes every game
/// without forfeits: the engine answers `go movetime …` within the grace
/// period every time.
#[test]
fn tkp_vs_random_match_completes_without_forfeits() {
    let rs = Ruleset::kazakh();
    let openings = random_openings(&rs, 4, 2, 1);
    let cfg = MatchConfig {
        rs,
        // A generous grace, not `DEFAULT_GRACE`: this test checks the TKP
        // wiring, not the referee's timing, and a 50 ms grace forfeited on a
        // loaded machine (process start-up and pipe round trips count).
        tc: TimeControl::MoveTime {
            per_move: Duration::from_millis(50),
            grace: Duration::from_millis(1000),
        },
        openings,
        seed: 1,
        threads: 1,
        sprt: None,
        event: "test".to_string(),
        journal: None,
    };
    let tkp_spec = AgentSpec::parse(&format!("tkp:cmd={},Hash=16", engine_cmd())).unwrap();
    let random_spec = AgentSpec::parse("random").unwrap();

    let result = tk_arena::run(&cfg, &Tournament::Match(tkp_spec, random_spec), None).unwrap();
    let m = &result.matches[0];
    for pair in &m.pairs {
        for game in &pair.games {
            assert!(
                game.forfeit.is_none(),
                "unexpected forfeit: {:?}",
                game.forfeit
            );
        }
    }
}

/// A `tkp` agent that stops being spawnable partway through a match (its
/// binary disappears, simulating the OS being too slow to schedule
/// `ProcessAgent::spawn` after a laptop wakes from suspend, ADR 0013
/// addendum 2026-09-14) forfeits every game it can no longer play, but the
/// match keeps going and reports every pair.
#[test]
fn a_tkp_agent_losing_its_binary_mid_match_forfeits_but_the_match_continues() {
    let rs = Ruleset::kazakh();
    let openings = random_openings(&rs, 4, 3, 7);

    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock before the epoch")
        .as_nanos();
    let copy_path = copy_engine_binary(&format!("tk-engine-forfeit-test-{unique}"));

    let cfg = MatchConfig {
        rs,
        tc: TimeControl::Depth(1),
        openings,
        seed: 1,
        threads: 1,
        sprt: None,
        event: "test".to_string(),
        journal: None,
    };
    let tkp_spec = AgentSpec::parse(&format!("tkp:cmd={}", copy_path.display())).unwrap();
    let random_spec = AgentSpec::parse("random").unwrap();

    // Removes the copied binary right after the first pair is incorporated
    // into the running statistics, so the pre-flight check in `run_match`
    // (which validates the spec before any pair is played) still sees a
    // working binary, and only pairs played *after* this point are affected
    // — exactly the "already mid-tournament" scenario this fixes.
    let deleted = AtomicBool::new(false);
    let cb = move |p: &Progress<'_>| {
        if p.pairs_done == 1 && !deleted.swap(true, Ordering::SeqCst) {
            std::fs::remove_file(&copy_path)
                .expect("remove the tkp binary to simulate a mid-match spawn failure");
        }
    };
    let progress_fn: ProgressFn<'_> = &cb;

    let result = tk_arena::run(
        &cfg,
        &Tournament::Match(tkp_spec, random_spec),
        Some(progress_fn),
    )
    .expect("a spawn failure mid-match must not abort it");

    let m = &result.matches[0];
    assert_eq!(
        m.pairs.len(),
        3,
        "the match must continue through all pairs"
    );

    // Pair 0 was played before the binary disappeared: no forfeits.
    for game in &m.pairs[0].games {
        assert_eq!(game.forfeit, None);
    }
    // Pairs 1 and 2 were played after: the tkp agent could not be spawned in
    // either seat, so every game in them is a `Forfeit::Crash` for it.
    for pair in &m.pairs[1..] {
        for game in &pair.games {
            assert!(
                matches!(game.forfeit, Some((_, Forfeit::Crash))),
                "expected a Forfeit::Crash, got {:?}",
                game.forfeit
            );
        }
    }
    assert_eq!(m.forfeits_a[Forfeit::Crash.index()], 4);
    assert_eq!(m.forfeits_b, [0, 0, 0]);
}

/// A `tkp` agent whose binary never existed fails the *match* outright,
/// before any pair is played, rather than surfacing as a forfeit: this is
/// the pre-flight check in `run_match`, deliberately kept fatal so a
/// genuinely broken agent is reported clearly instead of as a wall of
/// per-game forfeits (ADR 0013 addendum 2026-09-14).
#[test]
fn a_tkp_agent_that_never_spawns_fails_the_match_before_any_pair_is_played() {
    let rs = Ruleset::kazakh();
    let openings = random_openings(&rs, 4, 3, 8);
    let cfg = MatchConfig {
        rs,
        tc: TimeControl::Depth(1),
        openings,
        seed: 1,
        threads: 1,
        sprt: None,
        event: "test".to_string(),
        journal: None,
    };
    let tkp_spec = AgentSpec::parse("tkp:cmd=/no/existe/tk-engine-inexistente").unwrap();
    let random_spec = AgentSpec::parse("random").unwrap();

    match tk_arena::run(&cfg, &Tournament::Match(tkp_spec, random_spec), None) {
        Err(ArenaError::External(_)) => {}
        other => panic!(
            "expected a fatal ArenaError::External before any pair was played, got {}",
            other.is_ok()
        ),
    }
}
