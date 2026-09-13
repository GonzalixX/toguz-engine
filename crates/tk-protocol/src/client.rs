//! `ProcessAgent`: an [`Agent`] backed by an external TKP-speaking process
//! (ADR 0013).
//!
//! Every failure of the underlying process (I/O error, EOF, timeout, an
//! illegal or missing `bestmove`) is a `panic!`: the arena's `catch_unwind`
//! turns it into `Forfeit::Crash` (ADR 0010), exactly like any other agent
//! bug.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use tk_core::{Agent, AgentReport, Budget, Move, Position, Ruleset, Score};

use crate::message::{Info, Response};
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

/// An [`Agent`] that drives an external process speaking TKP.
pub struct ProcessAgent {
    name: String,
    rs: Option<Ruleset>,
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
    timeout: Option<Duration>,
}

impl ProcessAgent {
    /// Launches `cmd args...`, negotiates `tkp`/`tkpok`, applies `options`
    /// and waits for `isready`/`readyok`.
    ///
    /// `timeout` bounds how long any single response may take when the
    /// current budget is not time-based; `None` means no limit.
    ///
    /// # Errors
    ///
    /// [`ProtocolError::Io`] if the process cannot be spawned or its stdio
    /// cannot be piped, [`ProtocolError::Timeout`] if the handshake does not
    /// complete in time, [`ProtocolError::Exited`] if the process ends
    /// during the handshake.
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
        };

        agent.send("tkp")?;
        let wait = agent.timeout.unwrap_or(DEFAULT_HANDSHAKE_TIMEOUT);
        let mut found_name: Option<String> = None;
        agent.wait_for(wait, |resp| match resp {
            Response::Id { key, value } if key == "name" => {
                if !value.is_empty() {
                    found_name = Some(value);
                }
                false
            }
            Response::TkpOk => true,
            _ => false,
        })?;
        if let Some(n) = found_name {
            agent.name = n;
        }

        for (name, value) in options {
            agent.send(&format!("setoption name {name} value {value}"))?;
        }

        agent.send("isready")?;
        agent.wait_for(wait, |resp| matches!(resp, Response::ReadyOk))?;

        Ok(agent)
    }

    /// Builds a [`ProcessAgent`] from `AgentSpec`-style key/value parameters:
    /// `cmd` (mandatory), `args` (`;`-separated), `timeout` (milliseconds),
    /// and any other key becomes a `setoption`.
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

    /// Writes one line to the engine's stdin.
    fn send(&mut self, text: &str) -> Result<(), ProtocolError> {
        writeln!(self.stdin, "{text}").map_err(|e| ProtocolError::Io(e.to_string()))?;
        self.stdin
            .flush()
            .map_err(|e| ProtocolError::Io(e.to_string()))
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
        self.wait_for(wait, |resp| matches!(resp, Response::ReadyOk))
            .unwrap_or_else(|e| panic!("tkp engine {name}: {e}"));
        self.rs = Some(*rs);
    }

    fn choose(&mut self, pos: &Position, budget: Budget) -> AgentReport {
        let name = self.name.clone();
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
        if go == "go" {
            go.push_str(" infinite");
        }
        self.send(&go)
            .unwrap_or_else(|e| panic!("tkp engine {name}: {e}"));

        let wait = match budget.time {
            Some(t) => t + TIME_BUDGET_GRACE,
            None => self.timeout.unwrap_or(NO_TIMEOUT),
        };

        let mut last_info: Option<Info> = None;
        let mut best_text: Option<String> = None;
        self.wait_for(wait, |resp| match resp {
            Response::Info(info) => {
                // `info string ...` diagnostics carry no `depth`; they must
                // not overwrite the last real progress report.
                if info.depth.is_some() {
                    last_info = Some(info);
                }
                false
            }
            Response::BestMove(text) => {
                best_text = Some(text);
                true
            }
            _ => false,
        })
        .unwrap_or_else(|e| panic!("tkp engine {name}: {e}"));

        let text = best_text.unwrap_or_else(|| panic!("tkp engine {name}: no bestmove received"));
        if text == "none" {
            panic!("tkp engine {name}: reported no move for a position that has one");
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
