//! A minimal TKP engine used only by `tk-play`'s own integration tests
//! (Fase 6 Paso 6): always plays the first legal move, reporting
//! `Score::ZERO`.
//!
//! `tk-play`'s tests exercise the real `ProcessAgent` wire protocol against a
//! real subprocess, but must not depend on the real `tk-engine` binary: that
//! pulls in `tk-search`/`tk-tablebase`/`tk-net` (crates this task must not
//! touch, and which may not even build at any given time while other work is
//! in flight there — see the implementer's report). This binary depends on
//! nothing beyond `tk-core`/`tk-protocol`, exactly like the rest of
//! `tk-play`.
//!
//! It lives under `tests/support/`, not `src/bin/`, and its `[[bin]]` target
//! (`apps/tk-play/Cargo.toml`) is gated behind the `test-engine` feature: a
//! plain `cargo build --release -p tk-play` must produce only the product
//! binary, never this double alongside it. `tests/support/mod.rs` builds it
//! on demand (`cargo build --features test-engine --bin fake_engine`) and
//! locates the result; see that module's doc comment for why
//! `env!("CARGO_BIN_EXE_fake_engine")` cannot be used here.

use std::io::{stdin, stdout, BufRead, Write};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use tk_core::{AgentReport, Budget, Position, Ruleset, Score};
use tk_protocol::{serve, Command, Engine, Info, OptionDesc, Response};

struct FirstMoveEngine;

impl Engine for FirstMoveEngine {
    fn id(&self) -> (String, String) {
        ("fake-engine".to_string(), "tk-play tests".to_string())
    }

    fn options(&self) -> Vec<OptionDesc> {
        Vec::new()
    }

    fn set_option(&mut self, name: &str, value: &str) -> Result<(), String> {
        // Every option is accepted except this one deliberately-rejecting
        // name, kept so `tests/process_agent.rs` can exercise a real
        // `info string error: ...` handshake failure without a second test
        // double (Fase 6 Paso 6's engines otherwise all accept everything).
        //
        // Note this cannot be used to reject a *ruleset*:
        // `crates/tk-protocol/src/server.rs` resolves `setoption name
        // Ruleset ...` itself and never forwards it to `Engine::set_option`
        // at all, so no `Engine` impl running under `serve` can be made to
        // reject one of the rule sets `tk_core::Ruleset::by_name` actually
        // recognises. `reject_ruleset_loop` below plays that part instead.
        if name.eq_ignore_ascii_case("Reject") {
            Err(format!("fake_engine refuses to set {name} to {value:?}"))
        } else {
            Ok(())
        }
    }

    fn new_game(&mut self, _rs: &Ruleset) {}

    fn search(
        &mut self,
        pos: &Position,
        rs: &Ruleset,
        _history: &[u64],
        _budget: Budget,
        _continue_thinking: bool,
        _stop: Arc<AtomicBool>,
        info: &mut dyn FnMut(Info),
    ) -> AgentReport {
        let moves = pos.legal_move_list(rs);
        let best_move = moves[0];
        info(Info {
            depth: Some(1),
            nodes: Some(1),
            ..Default::default()
        });
        AgentReport::trivial(best_move, Score::ZERO)
    }
}

/// A minimal, hand-rolled TKP responder used only by
/// `tests/process_agent.rs`'s `new_game_panics_when_the_engine_rejects_the_ruleset`.
///
/// `crates/tk-protocol/src/server.rs`'s shared event loop resolves
/// `setoption name Ruleset ...` itself, before any [`Engine`] gets a look at
/// it, and only ever answers `info string error: ...` for a name
/// `tk_core::Ruleset::by_name` does not recognise — which a real
/// [`tk_core::Ruleset`] built through `ProcessAgent::new_game`'s own
/// `tk_protocol::ruleset_name` can never produce, since the two are the same
/// fixed mapping. A real external engine that does not support a rule set
/// `tk-play` considers canonical (an outside motor without `kyrgyz`, say) has
/// no such guarantee. This loop plays that part directly on the wire,
/// answering just enough of the handshake for `ProcessAgent::spawn` and
/// `Agent::new_game` to run, and rejecting every `Ruleset` option
/// unconditionally.
fn reject_ruleset_loop() {
    let stdin = stdin();
    let mut out = stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(cmd) = line.parse::<Command>() else {
            continue;
        };
        match cmd {
            Command::Tkp => {
                let _ = writeln!(
                    out,
                    "{}",
                    Response::Id {
                        key: "name".to_string(),
                        value: "fake-engine-reject".to_string(),
                    }
                );
                let _ = writeln!(out, "{}", Response::TkpOk);
            }
            Command::IsReady => {
                let _ = writeln!(out, "{}", Response::ReadyOk);
            }
            Command::SetOption { name, value } if name.eq_ignore_ascii_case("Ruleset") => {
                let _ = writeln!(
                    out,
                    "info string error: fake_engine refuses to set {name} to {value:?}"
                );
            }
            Command::Quit => break,
            // Every other command (a non-`Ruleset` `setoption`, `newgame`,
            // `position`, `go`, `stop`) is silently accepted/ignored: this
            // double never reaches a search.
            _ => {}
        }
        let _ = out.flush();
    }
}

fn main() {
    if std::env::args().any(|a| a == "--reject-ruleset") {
        reject_ruleset_loop();
        return;
    }
    if let Err(e) = serve(stdin().lock(), stdout(), Box::new(FirstMoveEngine)) {
        eprintln!("fake-engine: {e}");
        std::process::exit(1);
    }
}
