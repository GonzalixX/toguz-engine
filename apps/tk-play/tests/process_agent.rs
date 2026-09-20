//! Integration tests for `tk_protocol::ProcessAgent`'s handling of a
//! rejected `setoption`: the fix these tests guard is that the client must
//! surface the engine's own `info string error: ...` as a build error (for
//! `spawn`) or a `panic!` (for `Agent::new_game`), rather than silently
//! proceeding as if the option had been applied (the failure mode ADR 0017
//! promises can't happen for `NetFile`/`TbPath`, but that promise only holds
//! if the client actually listens; for `new_game`, silently proceeding means
//! playing an entire game under the wrong rule set).
//!
//! Reuses `fake_engine` (`tests/support/fake_engine.rs`), `tk-play`'s own
//! minimal test-only TKP engine, rather than adding a second test double: it
//! accepts every option except one deliberately-rejecting name (used by
//! `spawn`'s test), and has a second, `--reject-ruleset` mode that rejects
//! every rule set unconditionally on the raw wire (used by `new_game`'s
//! test — see that test's doc comment for why it cannot reuse the ordinary
//! `Engine`-based path the other two tests use).

mod support;

use tk_core::{Agent, Ruleset};
use tk_protocol::ProcessAgent;

/// A `setoption` the engine rejects must fail `ProcessAgent::spawn` with an
/// error that names the engine's own text, not succeed silently.
#[test]
fn a_rejected_setoption_fails_the_handshake_with_the_engines_text() {
    let params = vec![
        (
            "cmd".to_string(),
            support::fake_engine_path()
                .to_str()
                .expect("utf-8 path")
                .to_string(),
        ),
        ("Reject".to_string(), "bogus-value".to_string()),
    ];

    let err = ProcessAgent::from_params(&params)
        .err()
        .expect("a rejected setoption must fail the handshake");
    let text = err.to_string();
    assert!(
        text.contains("Reject") && text.contains("bogus-value"),
        "error does not carry the engine's own text: {text:?}"
    );
}

/// The unaffected case: an engine that accepts every option still starts up
/// normally (no false positives from the new error-collecting logic).
#[test]
fn an_accepted_setoption_still_starts_the_engine() {
    let params = vec![
        (
            "cmd".to_string(),
            support::fake_engine_path()
                .to_str()
                .expect("utf-8 path")
                .to_string(),
        ),
        ("Hash".to_string(), "64".to_string()),
    ];

    ProcessAgent::from_params(&params).expect("an accepted setoption must not fail the handshake");
}

/// `Agent::new_game` has the exact same gap `spawn` used to: it sends
/// `setoption name Ruleset value <x>` and only waited for `readyok`,
/// discarding any `info string error: ...` the engine answered with in
/// between. A rejected ruleset must not be silently swallowed — the engine
/// would keep playing under its previous rule set — so `new_game` must
/// panic with the engine's own text, letting the arena record it as
/// `Forfeit::Crash` instead of a meaningless result.
///
/// `crates/tk-protocol/src/server.rs` resolves `setoption name Ruleset ...`
/// itself and never forwards it to `Engine::set_option`, so `FirstMoveEngine`
/// (used by every other test in this file) cannot be made to reject one of
/// the rule sets `tk_core::Ruleset::by_name` recognises. `fake_engine
/// --reject-ruleset` runs a separate, hand-rolled wire responder
/// (`tests/support/fake_engine.rs::reject_ruleset_loop`) that plays the part
/// of an external engine genuinely refusing a rule set, still `fake_engine`
/// itself rather than a second test binary.
#[test]
#[should_panic(expected = "fake_engine refuses to set Ruleset to \"kazakh\"")]
fn new_game_panics_when_the_engine_rejects_the_ruleset() {
    let params = vec![
        (
            "cmd".to_string(),
            support::fake_engine_path()
                .to_str()
                .expect("utf-8 path")
                .to_string(),
        ),
        ("args".to_string(), "--reject-ruleset".to_string()),
    ];

    let mut agent =
        ProcessAgent::from_params(&params).expect("startup with no options must not fail");
    agent.new_game(&Ruleset::kazakh());
}
