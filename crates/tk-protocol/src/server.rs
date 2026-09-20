//! The engine-side TKP event loop (ADR 0013).

use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tk_core::{AgentReport, Budget, Color, Position, Ruleset, RULESET_NAMES};

use crate::message::{
    clock_budget_trivial, Command, GoParams, Info, OptionDesc, OptionKind, Response, Start,
};
use crate::ProtocolError;

/// The behaviour a concrete engine plugs into [`serve`].
///
/// Implementations must be `Send`: [`serve`] moves the engine into a worker
/// thread for the duration of every search so that the main loop can keep
/// answering `isready`/`stop`/`quit`.
pub trait Engine: Send {
    /// The engine's `(name, author)`, used to answer `tkp`.
    fn id(&self) -> (String, String);

    /// Options this engine accepts, beyond the `Ruleset` option the server
    /// always advertises first.
    fn options(&self) -> Vec<OptionDesc>;

    /// Sets one option. `Err` is reported as `info string error: <text>`.
    fn set_option(&mut self, name: &str, value: &str) -> Result<(), String>;

    /// Resets per-game state for a new game under `rs`.
    fn new_game(&mut self, rs: &Ruleset);

    /// Searches `pos` under `budget`, honouring `stop`, and reports every
    /// completed iteration through `info`.
    ///
    /// `continue_thinking` is `go`'s own `continue` flag
    /// ([`GoParams::continue_thinking`], Fase 7 Bloque 3): a request, not a
    /// guarantee, to resume whatever search this engine ran last instead of
    /// starting a fresh one, when it has something to resume onto for this
    /// exact `pos`. An engine with nothing to resume (or that never builds
    /// anything resumable at all, like the classical search path) simply
    /// searches fresh, same as if this were `false` — the engine itself, not
    /// this trait, decides whether resuming is even possible and reports
    /// which one happened via [`Info::resumed`] on the lines it emits.
    fn search(
        &mut self,
        pos: &Position,
        rs: &Ruleset,
        budget: Budget,
        continue_thinking: bool,
        stop: Arc<AtomicBool>,
        info: &mut dyn FnMut(Info),
    ) -> AgentReport;
}

/// A `Write` sink shared between the main loop and the search thread.
struct SharedWriter<W: Write>(Arc<Mutex<W>>);

impl<W: Write> SharedWriter<W> {
    fn line(&self, text: &str) -> Result<(), ProtocolError> {
        let mut guard = self
            .0
            .lock()
            .map_err(|_| ProtocolError::Io("writer poisoned".to_string()))?;
        writeln!(guard, "{text}").map_err(|e| ProtocolError::Io(e.to_string()))?;
        guard.flush().map_err(|e| ProtocolError::Io(e.to_string()))
    }
}

impl<W: Write> Clone for SharedWriter<W> {
    fn clone(&self) -> Self {
        SharedWriter(Arc::clone(&self.0))
    }
}

/// Builds the [`Budget`] a `go` command asks for, from the point of view of
/// the side to move in `pos` (only that side's clock fields are consulted).
///
/// Uses [`clock_budget_trivial`] (ADR 0013), not the position-aware
/// `tk_clock::clock_budget` estimator of ADR 0017 D5: the two were measured directly
/// against each other by SPRT, same agent on both sides, and the estimator
/// did not distinguish itself from the trivial manager (−2,2 Elo
/// [−23,0, +18,6], 400 pairs at `clock=8000+80`, no SPRT decision;
/// `experiments/log/2026-09-17-phase6-step2-rerun-adaptive-vs-trivial.md`
/// §"Phase 6"). `tk-clock`'s `ClockManager` keeps both
/// reachable by name for exactly this reason (`tk_clock`); this
/// server has no such selection knob, so it falls back to the one with the
/// positive (or at least not negative) result, same as before ADR 0017 D5
/// existed.
fn budget_from(params: &GoParams, pos: &Position) -> Budget {
    if params.infinite {
        return Budget::UNLIMITED;
    }
    let mut budget = Budget {
        time: None,
        nodes: params.nodes,
        depth: params.depth,
    };
    if let Some(mt) = params.movetime {
        budget.time = Some(Duration::from_millis(mt));
    } else {
        let (remaining, inc) = match pos.side() {
            Color::White => (params.wtime, params.winc.unwrap_or(0)),
            Color::Black => (params.btime, params.binc.unwrap_or(0)),
        };
        if let Some(remaining) = remaining {
            budget.time = Some(Duration::from_millis(clock_budget_trivial(remaining, inc)));
        }
    }
    if budget.time.is_none() && budget.nodes.is_none() && budget.depth.is_none() {
        return Budget::UNLIMITED;
    }
    budget
}

/// Runs the TKP engine loop: reads commands from `reader`, drives `engine`,
/// and writes responses to `writer`.
///
/// # Errors
///
/// Only I/O failures on `reader`/`writer` are reported as
/// [`ProtocolError::Io`]; malformed input from the arbiter is reported back
/// over `writer` as `info string error: ...` and does not stop the loop.
pub fn serve<R: BufRead, W: Write + Send + 'static>(
    reader: R,
    writer: W,
    engine: Box<dyn Engine>,
) -> Result<(), ProtocolError> {
    let writer = SharedWriter(Arc::new(Mutex::new(writer)));
    let mut rs = Ruleset::kazakh();
    let mut pos = Position::initial(&rs);
    let mut engine: Option<Box<dyn Engine>> = Some(engine);
    let mut pending: Option<Receiver<Box<dyn Engine>>> = None;
    let mut stop: Option<Arc<AtomicBool>> = None;
    // Handle on the search thread, kept beyond `pending`: the worker outlives
    // the engine handoff by one `bestmove` write, so the channel alone is not
    // a completion signal (see `drain_worker`).
    let mut worker: Option<std::thread::JoinHandle<()>> = None;

    for line in reader.lines() {
        let line = line.map_err(|e| ProtocolError::Io(e.to_string()))?;
        if line.trim().is_empty() {
            continue;
        }

        // Reclaim the engine from a finished search without blocking.
        if let Some(rx) = &pending {
            if let Ok(back) = rx.try_recv() {
                engine = Some(back);
                pending = None;
                stop = None;
            }
        }

        let busy = pending.is_some();
        let command: Command = match line.parse() {
            Ok(c) => c,
            Err(e) => {
                writer.line(&format!("info string error: {e}"))?;
                continue;
            }
        };

        match command {
            Command::IsReady => {
                writer.line(&Response::ReadyOk.to_string())?;
            }
            Command::Stop => {
                if let Some(flag) = &stop {
                    flag.store(true, Ordering::SeqCst);
                }
            }
            Command::Quit => {
                // Joining (not just `rx.recv()`) is what makes `bestmove`
                // reach the arbiter: the worker hands the engine back
                // *before* it writes that line, so the channel fires one
                // write too early. See `drain_worker`.
                if let Some(flag) = &stop {
                    flag.store(true, Ordering::SeqCst);
                }
                drain_worker(&mut worker);
                return Ok(());
            }
            _ if busy => {
                writer.line("info string error: busy")?;
            }
            Command::Tkp => {
                let eng = engine.as_ref().expect("engine present when not busy");
                let (name, author) = eng.id();
                writer.line(
                    &Response::Id {
                        key: "name".to_string(),
                        value: name,
                    }
                    .to_string(),
                )?;
                writer.line(
                    &Response::Id {
                        key: "author".to_string(),
                        value: author,
                    }
                    .to_string(),
                )?;
                let ruleset_option = OptionDesc {
                    name: "Ruleset".to_string(),
                    kind: OptionKind::Combo {
                        default: RULESET_NAMES[0].to_string(),
                        vars: RULESET_NAMES.iter().map(|s| s.to_string()).collect(),
                    },
                };
                writer.line(&Response::Option(ruleset_option).to_string())?;
                for opt in eng.options() {
                    writer.line(&Response::Option(opt).to_string())?;
                }
                writer.line(&Response::TkpOk.to_string())?;
            }
            Command::NewGame => {
                let eng = engine.as_mut().expect("engine present when not busy");
                eng.new_game(&rs);
                pos = Position::initial(&rs);
            }
            Command::SetOption { name, value } => {
                if name.eq_ignore_ascii_case("ruleset") {
                    match Ruleset::by_name(&value) {
                        Some(new_rs) => {
                            rs = new_rs;
                            pos = Position::initial(&rs);
                            // The engine's transposition table and any other
                            // per-game state were built under the previous
                            // rule set: `new_game` clears them so a search
                            // never reuses scores computed for a different
                            // board shape or win threshold.
                            let eng = engine.as_mut().expect("engine present when not busy");
                            eng.new_game(&rs);
                        }
                        None => {
                            writer
                                .line(&format!("info string error: unknown ruleset {value:?}"))?;
                        }
                    }
                } else {
                    let eng = engine.as_mut().expect("engine present when not busy");
                    if let Err(e) = eng.set_option(&name, &value) {
                        writer.line(&format!("info string error: {e}"))?;
                    }
                }
            }
            Command::Position { start, moves } => {
                let base = match &start {
                    Start::StartPos => Some(Position::initial(&rs)),
                    Start::Tkfen(text) => Position::from_tkfen(&rs, text).ok(),
                };
                let Some(mut candidate) = base else {
                    writer.line("info string error: invalid position")?;
                    continue;
                };
                let mut ok = true;
                for text in &moves {
                    match candidate.parse_move(&rs, text) {
                        Ok(m) => {
                            candidate.make_move(&rs, m);
                        }
                        Err(e) => {
                            writer
                                .line(&format!("info string error: illegal move {text:?}: {e}"))?;
                            ok = false;
                            break;
                        }
                    }
                }
                if ok {
                    pos = candidate;
                }
            }
            Command::Go(params) => {
                if pos.is_terminal(&rs).is_some() || pos.legal_move_list(&rs).is_empty() {
                    writer.line(&Response::BestMove("none".to_string()).to_string())?;
                    continue;
                }
                let budget = budget_from(&params, &pos);
                let continue_thinking = params.continue_thinking;
                let mut eng = engine.take().expect("engine present when not busy");
                let flag = Arc::new(AtomicBool::new(false));
                stop = Some(Arc::clone(&flag));
                let (tx, rx) = mpsc::channel();
                pending = Some(rx);
                let search_pos = pos;
                let search_rs = rs;
                let search_writer = writer.clone();
                // The previous search, if any, already handed its engine
                // back, but may still be writing its `bestmove`. Let it
                // finish before this one starts emitting `info`: otherwise
                // the stale `bestmove` lands *after* the new search's lines.
                drain_worker(&mut worker);
                worker = Some(std::thread::spawn(move || {
                    let report: AgentReport = eng.search(
                        &search_pos,
                        &search_rs,
                        budget,
                        continue_thinking,
                        Arc::clone(&flag),
                        &mut |info: Info| {
                            let _ = search_writer.line(&Response::Info(info).to_string());
                        },
                    );
                    let text = search_pos.move_to_notation(&search_rs, report.best_move);
                    // The engine must be back in the main loop's hands before
                    // `bestmove` is written: otherwise a `position`/`go` that
                    // the arbiter sends the instant it sees `bestmove` can
                    // race the main loop's `try_recv` and be rejected as
                    // `busy`.
                    let _ = tx.send(eng);
                    let _ = search_writer.line(&Response::BestMove(text).to_string());
                }));
            }
        }
    }
    // EOF on the reader with a search in flight is treated like `quit`: ask
    // the search to stop, then wait for the whole worker, so the thread never
    // outlives `serve` and its `bestmove` is on the wire before we return.
    if let Some(flag) = &stop {
        flag.store(true, Ordering::SeqCst);
    }
    drain_worker(&mut worker);
    Ok(())
}

/// Waits for the search thread, if there is one, to run to completion.
///
/// Not the same as taking the engine back off `pending`'s channel. The worker
/// sends the engine *first* and writes `bestmove` *second* (so that a command
/// the arbiter fires the instant it sees `bestmove` is never answered
/// `busy`), which leaves a window where the engine is home but the line is
/// not out yet. Anything that ends or restarts a search has to close that
/// window by joining, or the last `bestmove` of the session can be lost:
/// `serve` would return, its caller would drop the writer or exit the
/// process, and the detached thread would write into the void.
///
/// A worker that panicked is reaped the same way; the panic is not
/// propagated, exactly as the dropped `Result` of the old `rx.recv()` was
/// not.
fn drain_worker(worker: &mut Option<std::thread::JoinHandle<()>>) {
    if let Some(handle) = worker.take() {
        let _ = handle.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use tk_core::{Move, Score};

    #[derive(Clone)]
    struct SinkWriter(Arc<Mutex<Vec<u8>>>);

    impl Write for SinkWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().write(buf)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.0.lock().unwrap().flush()
        }
    }

    /// Picks the first legal move; used only to exercise the protocol loop.
    struct FirstMoveEngine;

    impl Engine for FirstMoveEngine {
        fn id(&self) -> (String, String) {
            ("test-engine".to_string(), "tests".to_string())
        }
        fn options(&self) -> Vec<OptionDesc> {
            vec![]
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

    fn run(input: &str) -> String {
        let out = Arc::new(Mutex::new(Vec::new()));
        let writer = SinkWriter(Arc::clone(&out));
        let reader = Cursor::new(input.as_bytes().to_vec());
        serve(reader, writer, Box::new(FirstMoveEngine)).unwrap();
        let bytes = out.lock().unwrap().clone();
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn basic_session_produces_a_legal_move() {
        let out = run("tkp\nisready\nnewgame\nposition startpos moves 76\ngo depth 1\nquit\n");
        assert!(out.lines().any(|l| l.starts_with("id name")));
        assert!(out.lines().any(|l| l.starts_with("option name Ruleset")));
        assert!(out.lines().any(|l| l == "tkpok"));
        assert!(out.lines().any(|l| l == "readyok"));
        assert!(out.lines().any(|l| l.starts_with("info depth")));
        let rs = Ruleset::kazakh();
        let mut pos = Position::initial(&rs);
        pos.make_move(&rs, Move::new(6));
        let best = out
            .lines()
            .find(|l| l.starts_with("bestmove"))
            .expect("a bestmove line");
        let mv_text = best.split_whitespace().nth(1).unwrap();
        assert!(pos.parse_move(&rs, mv_text).is_ok());
    }

    #[test]
    fn terminal_position_reports_no_move() {
        let rs = Ruleset::kazakh();
        // A position with an empty board on both sides is terminal.
        let mut pits = [0u8; 18];
        pits[0] = 1;
        let pos =
            tk_core::Position::from_parts(&rs, &pits, [161, 0], [0, 0], tk_core::Color::White, 0);
        let text = pos.to_tkfen(&rs);
        let out = run(&format!("tkp\nposition tkfen {text}\ngo depth 1\nquit\n"));
        assert!(out.lines().any(|l| l == "bestmove none"));
    }

    /// How long [`StallingWriter`] holds the `bestmove` line hostage.
    const BESTMOVE_STALL: Duration = Duration::from_millis(50);

    /// Like [`SinkWriter`], but slow for exactly one line: `bestmove`.
    ///
    /// The search thread hands the engine back over the channel *before* it
    /// writes `bestmove` (so that a command the arbiter fires the instant it
    /// sees that line is never answered `busy`). A `serve` that mistook the
    /// handoff for "the search is over" — as it did until the `drain_worker`
    /// join existed — returned with the write still in flight, the caller
    /// dropped the writer, and the session lost its last line. That was a
    /// genuine race, not a test artefact, but a rare one: 21 losses in
    /// 20 000 `go`+`quit` sessions here, which is why it only ever showed up
    /// on CI, and only sometimes.
    ///
    /// The stall turns those nanoseconds into 50 ms so the assertions below
    /// fail every single time when the join is missing. It is *not* a wait
    /// for the engine to catch up: with the join in place the stall elapses
    /// inside `serve`, so the test never observes a half-written session, and
    /// removing the join makes it red again.
    #[derive(Clone)]
    struct StallingWriter(Arc<Mutex<Vec<u8>>>);

    impl Write for StallingWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            if buf.windows(8).any(|w| w == b"bestmove") {
                std::thread::sleep(BESTMOVE_STALL);
            }
            self.0.lock().unwrap().write(buf)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.0.lock().unwrap().flush()
        }
    }

    fn run_stalling(input: &str) -> String {
        let out = Arc::new(Mutex::new(Vec::new()));
        let writer = StallingWriter(Arc::clone(&out));
        let reader = Cursor::new(input.as_bytes().to_vec());
        serve(reader, writer, Box::new(FirstMoveEngine)).unwrap();
        let bytes = out.lock().unwrap().clone();
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn quit_right_after_go_waits_for_bestmove() {
        let out = run_stalling("tkp\ngo depth 1\nquit\n");
        assert!(
            out.lines().any(|l| l.starts_with("bestmove")),
            "`quit` returned before the search thread wrote `bestmove`: {out:?}"
        );
    }

    #[test]
    fn eof_right_after_go_waits_for_bestmove() {
        // Same window, reached without `quit`: the reader just ends.
        let out = run_stalling("tkp\ngo depth 1\n");
        assert!(
            out.lines().any(|l| l.starts_with("bestmove")),
            "EOF returned before the search thread wrote `bestmove`: {out:?}"
        );
    }

    #[test]
    fn setoption_ruleset_switches_the_position() {
        let out = run("tkp\nsetoption name Ruleset value bestemshi\ngo depth 1\nquit\n");
        let best = out
            .lines()
            .find(|l| l.starts_with("bestmove"))
            .expect("a bestmove line");
        let mv_text = best.split_whitespace().nth(1).unwrap();
        let rs = Ruleset::bestemshi();
        let pos = Position::initial(&rs);
        assert!(pos.parse_move(&rs, mv_text).is_ok());
    }
}
