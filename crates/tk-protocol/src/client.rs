//! `ProcessAgent`: an [`Agent`] backed by an external TKP-speaking process
//! (ADR 0013).
//!
//! Every failure of the underlying process (I/O error, EOF, timeout, an
//! illegal or missing `bestmove`) is a `panic!`: the arena's `catch_unwind`
//! turns it into `Forfeit::Crash` (ADR 0010), exactly like any other agent
//! bug.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use tk_core::{Agent, AgentReport, Budget, Move, Position, Ruleset, Score};

use crate::message::{Info, OptionDesc, OptionKind, Response};
use crate::{ruleset_name, ProtocolError};

/// A "forever" wait used when no timeout applies; short enough that adding
/// it to [`Instant::now`] never overflows.
const NO_TIMEOUT: Duration = Duration::from_secs(365 * 24 * 3600);

/// Extra time granted on top of a time-limited `go`, to allow for process
/// and protocol overhead.
const TIME_BUDGET_GRACE: Duration = Duration::from_secs(5);

/// Default wait for the handshake (`tkp` → `tkpok`, `isready` → `readyok`)
/// when no `timeout` was configured. A silent engine at startup or between
/// games is almost certainly stuck, and `go` is unaffected: it keeps its own
/// (potentially unlimited) wait.
const DEFAULT_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// How long [`ProcessAgent::choose`] waits for a `bestmove` after sending a
/// `go`.
///
/// This is `max(budget_time + TIME_BUDGET_GRACE, timeout)` (`0` when
/// `timeout` is `None`): an explicit `timeout` from the agent's spec acts as
/// a *floor* under the time-based budget's own grace period, not a
/// replacement for it. Without this, a short `movetime` (e.g. 1000 ms)
/// always waited only `movetime + 5s` no matter how large `timeout` was
/// configured, which left a long `timeout` unable to protect a `go` against
/// the external process itself being slow to get CPU time (observed: a
/// laptop entering modern standby mid-tournament).
///
/// When there is no time-based budget (`nodes`/`depth`/`infinite`, i.e.
/// `budget_time` is `None`), the wait is unbounded (`NO_TIMEOUT`) regardless
/// of `timeout`: `timeout` can only raise this wait, never lower it, so it
/// no longer bounds a stuck `nodes`/`depth` search on its own the way it did
/// before this change (previously `timeout` alone was the wait in that
/// case). This asymmetry is a known, accepted consequence of the fix; see
/// the implementer's report for the day this was introduced.
fn go_wait(budget_time: Option<Duration>, timeout: Option<Duration>) -> Duration {
    let by_budget = budget_time.map_or(NO_TIMEOUT, |t| t + TIME_BUDGET_GRACE);
    by_budget.max(timeout.unwrap_or(Duration::ZERO))
}

/// Prefix of the diagnostic text an engine's catch-all `set_option` arm is
/// expected to send for an option name it does not recognise at all, e.g.
/// `bins/tk-engine/src/main.rs`'s `other => Err(format!("unknown option
/// {other:?}"))`. [`ProcessAgent::try_set_option`] treats only a rejection
/// with this exact shape as "the engine has never heard of this option" and
/// tolerates it; any other engine error text still propagates.
const UNKNOWN_OPTION_PREFIX: &str = "unknown option ";

/// How often [`ProcessAgent::choose_watched`]'s wait loop wakes up to check
/// `cancel` and report progress, instead of sleeping for the whole remaining
/// wait in one [`Receiver::recv_timeout`] call the way [`ProcessAgent::wait_for`]
/// does. Short enough that a cancellation or a fresh `info` line is picked up
/// promptly; long enough not to spin.
const WATCH_POLL_INTERVAL: Duration = Duration::from_millis(50);

/// An [`Agent`] that drives an external process speaking TKP.
pub struct ProcessAgent {
    name: String,
    rs: Option<Ruleset>,
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
    timeout: Option<Duration>,
    /// Names of the `string` options the engine advertised in its handshake
    /// with a non-empty `default`.
    nonempty_defaults: Box<[String]>,
}

impl ProcessAgent {
    /// Launches `cmd args...`, negotiates `tkp`/`tkpok`, applies `options`
    /// and waits for `isready`/`readyok`.
    ///
    /// `timeout` bounds the handshake (`tkpok`/`readyok`) outright; for a
    /// `go` it is a floor under the time-based budget's own grace period
    /// rather than the whole wait, and the sole bound when the budget is
    /// not time-based (see `go_wait`). `None` means no limit anywhere
    /// except the handshake, which then falls back to
    /// `DEFAULT_HANDSHAKE_TIMEOUT` (10 s).
    ///
    /// # Errors
    ///
    /// [`ProtocolError::Io`] if the process cannot be spawned or its stdio
    /// cannot be piped, [`ProtocolError::Timeout`] if the handshake does not
    /// complete in time, [`ProtocolError::Exited`] if the process ends
    /// during the handshake, [`ProtocolError::Engine`] if the engine rejects
    /// one or more `setoption`s (its text is the engine's own, verbatim).
    pub fn spawn(
        cmd: &str,
        args: &[String],
        options: &[(String, String)],
        timeout: Option<Duration>,
    ) -> Result<ProcessAgent, ProtocolError> {
        let mut child = Command::new(cmd)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| ProtocolError::Io(e.to_string()))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| ProtocolError::Io("failed to open the engine's stdin".to_string()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| ProtocolError::Io("failed to open the engine's stdout".to_string()))?;

        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                match line {
                    Ok(text) => {
                        if tx.send(text).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        let mut agent = ProcessAgent {
            name: "engine".to_string(),
            rs: None,
            child,
            stdin,
            lines: rx,
            timeout,
            nonempty_defaults: Box::new([]),
        };

        agent.send("tkp")?;
        let wait = agent.timeout.unwrap_or(DEFAULT_HANDSHAKE_TIMEOUT);
        let mut found_name: Option<String> = None;
        let mut nonempty_defaults: Vec<String> = Vec::new();
        agent.wait_for(wait, |resp| match resp {
            Response::Id { key, value } if key == "name" => {
                if !value.is_empty() {
                    found_name = Some(value);
                }
                false
            }
            Response::Option(OptionDesc {
                name,
                kind: OptionKind::Str { default },
            }) => {
                if !default.is_empty() {
                    nonempty_defaults.push(name);
                }
                false
            }
            Response::TkpOk => true,
            _ => false,
        })?;
        agent.nonempty_defaults = nonempty_defaults.into_boxed_slice();
        if let Some(n) = found_name {
            agent.name = n;
        }

        for (name, value) in options {
            agent.send(&format!("setoption name {name} value {value}"))?;
        }

        agent.send("isready")?;
        agent.wait_for_ready(wait)?;

        Ok(agent)
    }

    /// Builds a [`ProcessAgent`] from `AgentSpec`-style key/value parameters:
    /// `cmd` (mandatory), `args` (`;`-separated), `timeout` (milliseconds),
    /// and any other key becomes a `setoption`.
    ///
    /// `timeout` bounds the handshake outright, but for a `go` it is a
    /// *floor* under the time-based budget's own grace period rather than
    /// the whole wait: see `go_wait`.
    ///
    /// # Errors
    ///
    /// [`ProtocolError::Syntax`] if `cmd` is missing or `timeout` is not a
    /// number; otherwise the errors of [`ProcessAgent::spawn`].
    pub fn from_params(params: &[(String, String)]) -> Result<ProcessAgent, ProtocolError> {
        let mut cmd = None;
        let mut args: Vec<String> = Vec::new();
        let mut timeout = None;
        let mut options: Vec<(String, String)> = Vec::new();
        for (key, value) in params {
            match key.as_str() {
                "cmd" => cmd = Some(value.clone()),
                "args" => {
                    args = value
                        .split(';')
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect();
                }
                "timeout" => {
                    let ms: u64 = value
                        .parse()
                        .map_err(|_| ProtocolError::Syntax(format!("bad timeout {value:?}")))?;
                    timeout = Some(Duration::from_millis(ms));
                }
                _ => options.push((key.clone(), value.clone())),
            }
        }
        let cmd =
            cmd.ok_or_else(|| ProtocolError::Syntax("missing 'cmd' parameter".to_string()))?;
        ProcessAgent::spawn(&cmd, &args, &options, timeout)
    }

    /// Sends `setoption name <name> value <value>` and waits for `readyok`,
    /// treating specifically an *unknown-option* rejection
    /// ([`ProtocolError::Engine`] whose text starts with this module's own
    /// `UNKNOWN_OPTION_PREFIX`) as success rather than failure.
    ///
    /// This is for options the caller sends automatically rather than at the
    /// user's own request (`tk-arena`'s `build_agent` sending `Seed` to a
    /// `tkp` agent): an engine that predates the option, or simply does not
    /// implement it, must not fail the whole match over it. A `setoption`
    /// the user asked for explicitly should keep failing loudly through
    /// [`ProcessAgent::from_params`]/[`ProcessAgent::spawn`] instead, which
    /// this method is not used for.
    ///
    /// Any other engine rejection (the name is known but the value is bad,
    /// say) still propagates: only "this engine has never heard of this
    /// option" is tolerated, not "this engine rejected it for a real
    /// reason". I/O errors, a timeout and the process exiting also still
    /// propagate, same as always.
    ///
    /// # Errors
    ///
    /// Whatever this agent's own ready-wait returns, except an unknown-option
    /// [`ProtocolError::Engine`].
    pub fn try_set_option(&mut self, name: &str, value: &str) -> Result<(), ProtocolError> {
        self.send(&format!("setoption name {name} value {value}"))?;
        self.send("isready")?;
        let wait = self.timeout.unwrap_or(DEFAULT_HANDSHAKE_TIMEOUT);
        match self.wait_for_ready(wait) {
            Err(ProtocolError::Engine(msg)) if msg.starts_with(UNKNOWN_OPTION_PREFIX) => Ok(()),
            other => other,
        }
    }

    /// Sets each of `names` to the empty string, but only those the engine
    /// advertised as a `string` option with a non-empty default in its
    /// handshake: the engine's own defaults are switched off, and an engine
    /// that never advertised them (third-party, older) is sent nothing.
    ///
    /// # Errors
    ///
    /// As [`ProcessAgent::try_set_option`].
    pub fn clear_advertised_defaults(&mut self, names: &[&str]) -> Result<(), ProtocolError> {
        for name in names {
            if self.nonempty_defaults.iter().any(|n| n == name) {
                self.try_set_option(name, "")?;
            }
        }
        Ok(())
    }

    /// Writes one line to the engine's stdin.
    fn send(&mut self, text: &str) -> Result<(), ProtocolError> {
        writeln!(self.stdin, "{text}").map_err(|e| ProtocolError::Io(e.to_string()))?;
        self.stdin
            .flush()
            .map_err(|e| ProtocolError::Io(e.to_string()))
    }

    /// Waits for `readyok`, collecting every `info string error: ...`
    /// diagnostic seen along the way.
    ///
    /// A rejected `setoption` surfaces this way
    /// (`crates/tk-protocol/src/server.rs`), never as a distinct TKP
    /// response; the engine still answers `readyok` regardless. Collecting
    /// every such diagnostic seen before `readyok` and failing with all of
    /// them avoids silently proceeding with an option the engine did not
    /// actually apply. Non-error `info string` diagnostics, if any, are left
    /// alone.
    ///
    /// # Errors
    ///
    /// Whatever [`ProcessAgent::wait_for`] returns, plus
    /// [`ProtocolError::Engine`] (joining every collected diagnostic) if at
    /// least one `error:` diagnostic was seen before `readyok`.
    fn wait_for_ready(&mut self, total: Duration) -> Result<(), ProtocolError> {
        let mut errors: Vec<String> = Vec::new();
        self.wait_for(total, |resp| match resp {
            Response::Info(info) => {
                if let Some(text) = info.string.as_deref() {
                    if let Some(msg) = text.strip_prefix("error:") {
                        errors.push(msg.trim().to_string());
                    }
                }
                false
            }
            Response::ReadyOk => true,
            _ => false,
        })?;
        if !errors.is_empty() {
            return Err(ProtocolError::Engine(errors.join("; ")));
        }
        Ok(())
    }

    /// Reads lines up to `total` in the aggregate, calling `on_line` with
    /// every parsed [`Response`] (unparsable lines are skipped) until it
    /// returns `true`.
    fn wait_for(
        &mut self,
        total: Duration,
        mut on_line: impl FnMut(Response) -> bool,
    ) -> Result<(), ProtocolError> {
        let start = Instant::now();
        loop {
            let elapsed = start.elapsed();
            if elapsed >= total {
                return Err(ProtocolError::Timeout);
            }
            match self.lines.recv_timeout(total - elapsed) {
                Ok(line) => {
                    if let Ok(resp) = line.parse::<Response>() {
                        if on_line(resp) {
                            return Ok(());
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => return Err(ProtocolError::Timeout),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(ProtocolError::Exited(
                        "the engine's stdout closed".to_string(),
                    ))
                }
            }
        }
    }
}

impl Agent for ProcessAgent {
    fn name(&self) -> &str {
        &self.name
    }

    fn new_game(&mut self, rs: &Ruleset) {
        let ruleset = ruleset_name(rs).unwrap_or_else(|| {
            panic!(
                "tkp engine {}: cannot play a rule set with no canonical name",
                self.name
            )
        });
        let name = self.name.clone();
        self.send(&format!("setoption name Ruleset value {ruleset}"))
            .unwrap_or_else(|e| panic!("tkp engine {name}: {e}"));
        self.send("newgame")
            .unwrap_or_else(|e| panic!("tkp engine {name}: {e}"));
        self.send("isready")
            .unwrap_or_else(|e| panic!("tkp engine {name}: {e}"));
        let wait = self.timeout.unwrap_or(DEFAULT_HANDSHAKE_TIMEOUT);
        self.wait_for_ready(wait)
            .unwrap_or_else(|e| panic!("tkp engine {name}: {e}"));
        self.rs = Some(*rs);
    }

    fn choose(&mut self, pos: &Position, history: &[u64], budget: Budget) -> AgentReport {
        // The trait's own synchronous contract, unwatched and uncancellable:
        // a fresh flag that is never set reproduces exactly the previous
        // behaviour (wait out the full `go_wait`, report nothing along the
        // way) -- see [`ProcessAgent::choose_watched`]'s own doc comment for
        // what this delegates to and why it is safe to.
        self.choose_watched(
            pos,
            history,
            budget,
            false,
            &AtomicBool::new(false),
            &mut |_| {},
        )
    }
}

impl ProcessAgent {
    /// Like [`Agent::choose`], but polls `cancel` every
    /// `WATCH_POLL_INTERVAL` (50 ms) instead of sleeping for the whole wait in one
    /// call, and reports every `info` line seen (not just the last one) to
    /// `on_info` as it arrives.
    ///
    /// `cancel` is a **request to give up waiting for this specific `go`**,
    /// not a guarantee the engine actually stops computing early: the first
    /// time it is observed set, this sends TKP's own `stop` command once
    /// (`crates/tk-protocol/src/server.rs` already honours it for the
    /// classical search path) and then keeps waiting, unchanged, for
    /// whatever `bestmove` eventually arrives within the *original*
    /// `go_wait` deadline -- never a shorter one. Shrinking the deadline
    /// after sending `stop` was tried and rejected: an engine that does not
    /// actually act on `stop` for a given search path (as of Fase 7 Bloque 1,
    /// `bins/tk-engine`'s `NetFile`/`az` path does not -- see the Bloque 1
    /// report) would then panic on a false timeout instead of returning the
    /// legal move it was always going to return anyway. So today, cancelling
    /// a `go` against that path does not make it finish any sooner; it only
    /// lets the *caller* stop waiting on the semantics `cancel` promises
    /// beyond "best-effort `stop` sent" being up to the caller (`tk-play`'s
    /// session treats the whole call as abandoned and does not wait on it
    /// further, reclaiming this `ProcessAgent` once it does return).
    ///
    /// `on_info` is called for every `info` line that is not a bare
    /// `info string ...` diagnostic (Fase 7 Bloque 2 fix: this used to
    /// require `depth` specifically, which silently dropped every progress
    /// report from the `az`/`NetFile` path, none of which ever set one --
    /// there is no uniform tree depth for that agent to report). Such a
    /// diagnostic must not overwrite the caller's last real progress report
    /// either.
    ///
    /// `continue_thinking` becomes `go`'s own `continue` flag
    /// ([`crate::message::GoParams::continue_thinking`], Fase 7 Bloque 3): a request, not a
    /// promise, that the engine resume whatever it was searching last on
    /// this exact position instead of starting fresh -- see that field's
    /// own doc comment, and [`Info::resumed`] for how a caller learns which
    /// one actually happened from the lines `on_info` receives.
    ///
    /// # Panics
    ///
    /// Same as [`Agent::choose`]: any I/O failure, a wait that exhausts
    /// `go_wait` (`cancel` does not shorten it, see above), or an illegal or
    /// missing `bestmove` panics with the engine's own diagnosis. Also
    /// asserts `budget.check(true)` up front (roadmap §5): a `Budget` that
    /// sets none of time/nodes/depth is a caller bug, not something worth
    /// sending over the wire only to have the server reject it.
    ///
    /// `history` (ADR 0023 D4) is accepted for parity with [`Agent::choose`]
    /// but not sent over the wire: TKP's `position` command carries a TK-FEN
    /// snapshot plus real moves, not opaque Zobrist keys, and this always
    /// sends a bare TK-FEN (no `moves`) for `pos` itself, so there is no
    /// TKP message this could ride on without extending the protocol (a
    /// wire-format change consulted, not made here). A remote engine driven
    /// through `tk_protocol::server::serve` with its own real
    /// `position ... moves ...` still gets a correct history from that path,
    /// independent of this client.
    pub fn choose_watched(
        &mut self,
        pos: &Position,
        _history: &[u64],
        budget: Budget,
        continue_thinking: bool,
        cancel: &AtomicBool,
        on_info: &mut dyn FnMut(&Info),
    ) -> AgentReport {
        let name = self.name.clone();
        if let Err(err) = budget.check(true) {
            panic!("tkp engine {name}: {err}");
        }
        let rs = self
            .rs
            .unwrap_or_else(|| panic!("tkp engine {name}: choose called before new_game"));

        self.send(&format!("position tkfen {}", pos.to_tkfen(&rs)))
            .unwrap_or_else(|e| panic!("tkp engine {name}: {e}"));

        let mut go = String::from("go");
        if let Some(t) = budget.time {
            go.push_str(&format!(" movetime {}", t.as_millis()));
        }
        if let Some(n) = budget.nodes {
            go.push_str(&format!(" nodes {n}"));
        }
        if let Some(d) = budget.depth {
            go.push_str(&format!(" depth {d}"));
        }
        if continue_thinking {
            go.push_str(" continue");
        }
        self.send(&go)
            .unwrap_or_else(|e| panic!("tkp engine {name}: {e}"));

        let deadline = Instant::now() + go_wait(budget.time, self.timeout);
        let mut stop_sent = false;
        let mut last_info: Option<Info> = None;
        let mut best_text: Option<String> = None;
        // The text of the last `info string error: ...` diagnostic seen, if
        // any: `bestmove none` is legitimate (a malformed `go`, or a budget
        // the engine rejects, roadmap §5) rather than "no move for a
        // position that has one", and the panic below should say why instead
        // of leaving the caller to go dig through the engine's own log.
        let mut last_error: Option<String> = None;

        loop {
            let now = Instant::now();
            if now >= deadline {
                panic!("tkp engine {name}: {}", ProtocolError::Timeout);
            }
            if !stop_sent && cancel.load(Ordering::Relaxed) {
                // Best-effort: see this method's own doc comment for why a
                // failure to send it here is not fatal (the deadline above
                // still applies exactly as if `cancel` had never been set),
                // and why observing `stop_sent` does not shrink `deadline`.
                stop_sent = self.send("stop").is_ok();
            }
            let slice = (deadline - now).min(WATCH_POLL_INTERVAL);
            match self.lines.recv_timeout(slice) {
                Ok(line) => {
                    if let Ok(resp) = line.parse::<Response>() {
                        match resp {
                            Response::Info(info) => {
                                // A bare `info string ...` diagnostic (no
                                // other field set, `info.depth` included)
                                // must not overwrite the last real progress
                                // report or be forwarded as one. This used
                                // to check `info.depth.is_some()` instead,
                                // which happened to be an equivalent test
                                // only because every real progress line the
                                // classical search path emits always sets
                                // `depth` -- `az`'s own progress lines
                                // (Fase 7 Bloque 2) never do (there is no
                                // uniform tree depth to report, same reason
                                // `AgentReport::depth` is always `0` for
                                // this agent), so that old test silently
                                // dropped every one of them.
                                if let Some(text) = &info.string {
                                    if let Some(err) = text.strip_prefix("error: ") {
                                        last_error = Some(err.to_string());
                                    }
                                } else {
                                    on_info(&info);
                                    last_info = Some(info);
                                }
                            }
                            Response::BestMove(text) => {
                                best_text = Some(text);
                            }
                            _ => {}
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    panic!(
                        "tkp engine {name}: {}",
                        ProtocolError::Exited("the engine's stdout closed".to_string())
                    );
                }
            }
            if best_text.is_some() {
                break;
            }
        }

        let text = best_text.unwrap_or_else(|| panic!("tkp engine {name}: no bestmove received"));
        if text == "none" {
            match last_error {
                Some(err) => panic!("tkp engine {name}: {err}"),
                None => panic!("tkp engine {name}: reported no move for a position that has one"),
            }
        }
        let best_move: Move = pos
            .parse_move(&rs, &text)
            .unwrap_or_else(|e| panic!("tkp engine {name}: illegal bestmove {text:?}: {e}"));

        let score = last_info
            .as_ref()
            .and_then(|i| i.score)
            .map(Score)
            .unwrap_or(Score::ZERO);
        let depth = last_info.as_ref().and_then(|i| i.depth).unwrap_or(0);
        let nodes = last_info.as_ref().and_then(|i| i.nodes).unwrap_or(0);

        let mut pv = Vec::new();
        if let Some(info) = &last_info {
            let mut replay = *pos;
            for mv_text in &info.pv {
                match replay.parse_move(&rs, mv_text) {
                    Ok(m) => {
                        pv.push(m);
                        replay.make_move(&rs, m);
                    }
                    Err(_) => break,
                }
            }
        }
        if pv.is_empty() {
            pv.push(best_move);
        }

        AgentReport {
            best_move,
            score,
            pv,
            nodes,
            depth,
        }
    }
}

impl Drop for ProcessAgent {
    fn drop(&mut self) {
        let _ = self.send("quit");
        let deadline = Instant::now() + Duration::from_millis(500);
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break,
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // These test the arithmetic of `go_wait` directly rather than through a
    // live subprocess: there is no existing fixture in this workspace for a
    // deliberately slow *external process* (the real `tk-engine` used by
    // `bins/tk-engine/tests/*` honours `movetime` tightly and cannot be made
    // to overrun it on demand), and `go_wait` is exactly the code that
    // decides how long `choose` waits — the same style already used for
    // `clock_budget` in `crates/tk-clock/src/budget.rs`.

    #[test]
    fn explicit_timeout_is_a_floor_over_a_short_time_budget() {
        // `budget_time + TIME_BUDGET_GRACE` is only 6s; a 30s explicit
        // `timeout` must still win, i.e. `choose` waits at least 30s.
        let budget_time = Some(Duration::from_secs(1));
        let timeout = Some(Duration::from_secs(30));
        assert_eq!(go_wait(budget_time, timeout), Duration::from_secs(30));
    }

    #[test]
    fn budget_plus_grace_wins_when_it_exceeds_the_explicit_timeout() {
        let budget_time = Some(Duration::from_secs(60));
        let timeout = Some(Duration::from_secs(5));
        assert_eq!(
            go_wait(budget_time, timeout),
            Duration::from_secs(60) + TIME_BUDGET_GRACE
        );
    }

    #[test]
    fn no_explicit_timeout_keeps_the_previous_budget_plus_grace_behaviour() {
        let budget_time = Some(Duration::from_millis(1000));
        assert_eq!(
            go_wait(budget_time, None),
            Duration::from_millis(1000) + TIME_BUDGET_GRACE
        );
    }

    #[test]
    fn without_a_time_budget_the_wait_is_unbounded() {
        assert_eq!(go_wait(None, Some(Duration::from_secs(1))), NO_TIMEOUT);
        assert_eq!(go_wait(None, None), NO_TIMEOUT);
    }
}
