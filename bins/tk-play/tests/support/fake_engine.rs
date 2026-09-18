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

use std::io::{stdin, stdout};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use tk_core::{AgentReport, Budget, Position, Ruleset, Score};
use tk_protocol::{serve, Engine, Info, OptionDesc};

struct FirstMoveEngine;

impl Engine for FirstMoveEngine {
    fn id(&self) -> (String, String) {
        ("fake-engine".to_string(), "tk-play tests".to_string())
    }

    fn options(&self) -> Vec<OptionDesc> {
        Vec::new()
    }

    fn set_option(&mut self, _name: &str, _value: &str) -> Result<(), String> {
        Ok(())
    }

    fn new_game(&mut self, _rs: &Ruleset) {}

    fn search(
        &mut self,
        pos: &Position,
        rs: &Ruleset,
        _budget: Budget,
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

fn main() {
    if let Err(e) = serve(stdin().lock(), stdout(), Box::new(FirstMoveEngine)) {
        eprintln!("fake-engine: {e}");
        std::process::exit(1);
    }
}
