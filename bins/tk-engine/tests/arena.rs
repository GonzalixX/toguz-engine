//! Integration tests for the arena's TKP support (ADR 0013): the real
//! `tk-engine` binary plugged in as a `tkp:cmd=…` agent.

use std::time::Duration;

use tk_agents::AgentSpec;
use tk_arena::{
    build_agent, play_game, random_openings, ArenaError, GameSetup, MatchConfig, TimeControl,
    Tournament,
};
use tk_core::Ruleset;

fn engine_cmd() -> String {
    env!("CARGO_BIN_EXE_tk-engine").to_string()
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
        tc: TimeControl::MoveTime {
            per_move: Duration::from_millis(50),
            grace: TimeControl::DEFAULT_GRACE,
        },
        openings,
        seed: 1,
        threads: 1,
        sprt: None,
        event: "test".to_string(),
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
