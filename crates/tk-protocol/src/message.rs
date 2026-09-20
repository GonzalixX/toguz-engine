//! TKP messages: parsing and formatting, without any I/O (ADR 0013).
//!
//! Every [`Command`] the arbiter can send and every [`Response`] the engine
//! can answer with round-trips exactly through [`std::str::FromStr`] and
//! [`std::fmt::Display`]; `docs/tkp-protocol.md` is the human-readable
//! grammar this module implements.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

use tk_core::Ruleset;

/// Why a line of TKP text could not be understood, or why talking to an
/// engine failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    /// The line does not match the grammar of the command it names.
    Syntax(String),
    /// The first token is not a known command or response.
    UnknownCommand(String),
    /// Reading from or writing to the underlying stream failed.
    Io(String),
    /// The engine reported an internal error (`info string error: ...`).
    Engine(String),
    /// A response did not arrive in time.
    Timeout,
    /// The engine process exited unexpectedly.
    Exited(String),
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProtocolError::Syntax(text) => write!(f, "TKP syntax error: {text}"),
            ProtocolError::UnknownCommand(text) => write!(f, "unknown TKP command: {text}"),
            ProtocolError::Io(text) => write!(f, "TKP I/O error: {text}"),
            ProtocolError::Engine(text) => write!(f, "engine error: {text}"),
            ProtocolError::Timeout => f.write_str("timed out waiting for the engine"),
            ProtocolError::Exited(text) => write!(f, "engine process exited: {text}"),
        }
    }
}

impl Error for ProtocolError {}

/// The position a `position` command starts from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    /// The rule set's initial position.
    StartPos,
    /// A TK-FEN string (the seven space-separated fields, reunited).
    Tkfen(String),
}

/// Search limits carried by a `go` command. `None` / `false` means "no limit
/// on this dimension"; the engine honours whichever limits are present.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GoParams {
    /// Fixed time for this move, in milliseconds.
    pub movetime: Option<u64>,
    /// Node budget.
    pub nodes: Option<u64>,
    /// Depth budget, in plies.
    pub depth: Option<u8>,
    /// White's remaining clock time, in milliseconds.
    pub wtime: Option<u64>,
    /// Black's remaining clock time, in milliseconds.
    pub btime: Option<u64>,
    /// White's increment per move, in milliseconds.
    pub winc: Option<u64>,
    /// Black's increment per move, in milliseconds.
    pub binc: Option<u64>,
    /// Search until `stop`, ignoring every other limit.
    pub infinite: bool,
    /// Resume the previous search on this exact position instead of
    /// starting over, when the engine has something to resume onto (Fase 7
    /// Bloque 3, ADR 0013 addendum "Bloque 3"): spends this `go`'s own
    /// budget on top of whatever tree the last search already built,
    /// instead of discarding it and building a fresh one. An engine with
    /// nothing cached for the current position (a different position since
    /// the last `go`, a classical-search-path engine that never builds a
    /// resumable tree at all, or simply the very first `go` of a game)
    /// falls back to an ordinary fresh search — this is a request, not a
    /// guarantee, precisely so a caller never has to know in advance
    /// whether resuming is even possible. See [`Info::resumed`] for how the
    /// engine reports which one actually happened.
    pub continue_thinking: bool,
}

/// A command sent by the arbiter to the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Asks the engine to identify itself and list its options.
    Tkp,
    /// Asks the engine to confirm it is not busy initialising.
    IsReady,
    /// Resets any per-game state; the position returns to the initial one.
    NewGame,
    /// Sets one engine option.
    SetOption {
        /// Option name.
        name: String,
        /// Option value, as text.
        value: String,
    },
    /// Sets the current position, then applies `moves` in order.
    Position {
        /// Where to start from.
        start: Start,
        /// Moves to apply, in the two-digit notation.
        moves: Vec<String>,
    },
    /// Starts a search under the given limits.
    Go(GoParams),
    /// Aborts the search in progress.
    Stop,
    /// Ends the session.
    Quit,
}

fn parse_u64(text: &str) -> Result<u64, ProtocolError> {
    text.parse()
        .map_err(|_| ProtocolError::Syntax(format!("expected a number, found {text:?}")))
}

impl FromStr for Command {
    type Err = ProtocolError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();
        let tokens: Vec<&str> = trimmed.split_whitespace().collect();
        let Some(&head) = tokens.first() else {
            return Err(ProtocolError::Syntax("empty command".to_string()));
        };
        match head {
            "tkp" if tokens.len() == 1 => Ok(Command::Tkp),
            "isready" if tokens.len() == 1 => Ok(Command::IsReady),
            "newgame" if tokens.len() == 1 => Ok(Command::NewGame),
            "stop" if tokens.len() == 1 => Ok(Command::Stop),
            "quit" if tokens.len() == 1 => Ok(Command::Quit),
            "tkp" | "isready" | "newgame" | "stop" | "quit" => {
                Err(ProtocolError::Syntax(format!("{head} takes no arguments")))
            }
            "setoption" => {
                if tokens.get(1) != Some(&"name") {
                    return Err(ProtocolError::Syntax(
                        "expected 'setoption name <N> value <V>'".to_string(),
                    ));
                }
                let value_idx = tokens
                    .iter()
                    .position(|&t| t == "value")
                    .filter(|&i| i > 2)
                    .ok_or_else(|| {
                        ProtocolError::Syntax("missing 'value' in setoption".to_string())
                    })?;
                let name = tokens[2..value_idx].join(" ");
                let value = tokens[value_idx + 1..].join(" ");
                if name.is_empty() {
                    return Err(ProtocolError::Syntax("empty option name".to_string()));
                }
                Ok(Command::SetOption { name, value })
            }
            "position" => {
                let (start, idx) = match tokens.get(1) {
                    Some(&"startpos") => (Start::StartPos, 2),
                    Some(&"tkfen") => {
                        if tokens.len() < 9 {
                            return Err(ProtocolError::Syntax("tkfen needs 7 fields".to_string()));
                        }
                        (Start::Tkfen(tokens[2..9].join(" ")), 9)
                    }
                    _ => {
                        return Err(ProtocolError::Syntax(
                            "expected 'startpos' or 'tkfen'".to_string(),
                        ))
                    }
                };
                let moves = match tokens.get(idx) {
                    None => Vec::new(),
                    Some(&"moves") => tokens[idx + 1..].iter().map(|s| s.to_string()).collect(),
                    Some(other) => {
                        return Err(ProtocolError::Syntax(format!(
                            "expected 'moves', found {other:?}"
                        )))
                    }
                };
                Ok(Command::Position { start, moves })
            }
            "go" => {
                let mut params = GoParams::default();
                let mut i = 1;
                while i < tokens.len() {
                    match tokens[i] {
                        "movetime" => {
                            params.movetime =
                                Some(parse_u64(tokens.get(i + 1).ok_or_else(|| {
                                    ProtocolError::Syntax("movetime needs a value".to_string())
                                })?)?);
                            i += 2;
                        }
                        "nodes" => {
                            params.nodes =
                                Some(parse_u64(tokens.get(i + 1).ok_or_else(|| {
                                    ProtocolError::Syntax("nodes needs a value".to_string())
                                })?)?);
                            i += 2;
                        }
                        "depth" => {
                            let text = tokens.get(i + 1).ok_or_else(|| {
                                ProtocolError::Syntax("depth needs a value".to_string())
                            })?;
                            params.depth = Some(text.parse().map_err(|_| {
                                ProtocolError::Syntax(format!("bad depth {text:?}"))
                            })?);
                            i += 2;
                        }
                        "wtime" => {
                            params.wtime =
                                Some(parse_u64(tokens.get(i + 1).ok_or_else(|| {
                                    ProtocolError::Syntax("wtime needs a value".to_string())
                                })?)?);
                            i += 2;
                        }
                        "btime" => {
                            params.btime =
                                Some(parse_u64(tokens.get(i + 1).ok_or_else(|| {
                                    ProtocolError::Syntax("btime needs a value".to_string())
                                })?)?);
                            i += 2;
                        }
                        "winc" => {
                            params.winc = Some(parse_u64(tokens.get(i + 1).ok_or_else(|| {
                                ProtocolError::Syntax("winc needs a value".to_string())
                            })?)?);
                            i += 2;
                        }
                        "binc" => {
                            params.binc = Some(parse_u64(tokens.get(i + 1).ok_or_else(|| {
                                ProtocolError::Syntax("binc needs a value".to_string())
                            })?)?);
                            i += 2;
                        }
                        "infinite" => {
                            params.infinite = true;
                            i += 1;
                        }
                        "continue" => {
                            params.continue_thinking = true;
                            i += 1;
                        }
                        other => {
                            return Err(ProtocolError::Syntax(format!(
                                "unknown 'go' token {other:?}"
                            )))
                        }
                    }
                }
                Ok(Command::Go(params))
            }
            other => Err(ProtocolError::UnknownCommand(other.to_string())),
        }
    }
}

impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Command::Tkp => f.write_str("tkp"),
            Command::IsReady => f.write_str("isready"),
            Command::NewGame => f.write_str("newgame"),
            Command::SetOption { name, value } => {
                write!(f, "setoption name {name} value {value}")
            }
            Command::Position { start, moves } => {
                match start {
                    Start::StartPos => write!(f, "position startpos")?,
                    Start::Tkfen(text) => write!(f, "position tkfen {text}")?,
                }
                if !moves.is_empty() {
                    write!(f, " moves {}", moves.join(" "))?;
                }
                Ok(())
            }
            Command::Go(p) => {
                write!(f, "go")?;
                if let Some(v) = p.movetime {
                    write!(f, " movetime {v}")?;
                }
                if let Some(v) = p.nodes {
                    write!(f, " nodes {v}")?;
                }
                if let Some(v) = p.depth {
                    write!(f, " depth {v}")?;
                }
                if let Some(v) = p.wtime {
                    write!(f, " wtime {v}")?;
                }
                if let Some(v) = p.btime {
                    write!(f, " btime {v}")?;
                }
                if let Some(v) = p.winc {
                    write!(f, " winc {v}")?;
                }
                if let Some(v) = p.binc {
                    write!(f, " binc {v}")?;
                }
                if p.infinite {
                    write!(f, " infinite")?;
                }
                if p.continue_thinking {
                    write!(f, " continue")?;
                }
                Ok(())
            }
            Command::Stop => f.write_str("stop"),
            Command::Quit => f.write_str("quit"),
        }
    }
}

/// One accepted value kind for an [`OptionDesc`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OptionKind {
    /// One of a fixed set of strings.
    Combo {
        /// Default value.
        default: String,
        /// Every accepted value, in declaration order.
        vars: Vec<String>,
    },
    /// An integer within `[min, max]`.
    Spin {
        /// Default value.
        default: i64,
        /// Minimum accepted value.
        min: i64,
        /// Maximum accepted value.
        max: i64,
    },
    /// Free text.
    Str {
        /// Default value (empty string allowed).
        default: String,
    },
}

impl fmt::Display for OptionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OptionKind::Combo { default, vars } => {
                write!(f, "type combo default {default}")?;
                for v in vars {
                    write!(f, " var {v}")?;
                }
                Ok(())
            }
            OptionKind::Spin { default, min, max } => {
                write!(f, "type spin default {default} min {min} max {max}")
            }
            OptionKind::Str { default } => {
                let shown = if default.is_empty() {
                    "<empty>"
                } else {
                    default
                };
                write!(f, "type string default {shown}")
            }
        }
    }
}

/// One option an engine exposes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionDesc {
    /// Option name.
    pub name: String,
    /// Accepted values.
    pub kind: OptionKind,
}

impl fmt::Display for OptionDesc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "option name {} {}", self.name, self.kind)
    }
}

/// One legal move's own policy target against its prior logit at the root
/// (Fase 7 Bloque 2, ADR 0013 addendum "Bloque 2"): what a search that
/// samples from a network's own priors (`az`) ended up preferring after
/// simulating (`target`) against what the network proposed before it
/// started (`logit`), matching
/// `tk_search::mcts::GumbelReport::policy_target`/`policy_logits` one for
/// one. `tk-protocol` does not depend on `tk_search`/`tk_net` and never
/// will (ADR 0016 D3); this struct only carries the two numbers across the
/// wire, the same way `Info::pv`'s own entries carry moves as plain
/// notation text rather than `tk_core::Move`.
#[derive(Debug, Clone, PartialEq)]
pub struct PolicyEntry {
    /// The move, in the project's own two-digit notation (same convention
    /// as [`Info::pv`]'s own entries).
    pub mv: String,
    /// `tk_search::mcts::GumbelReport::policy_target`'s own value for
    /// this move.
    pub target: f32,
    /// `tk_search::mcts::GumbelReport::policy_logits`'s own value for
    /// this move.
    pub logit: f32,
}

/// One `info` line reporting search progress.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Info {
    /// Depth reached, in plies.
    pub depth: Option<u8>,
    /// Nodes searched so far.
    pub nodes: Option<u64>,
    /// Elapsed time, in milliseconds.
    pub time_ms: Option<u64>,
    /// Nodes per second.
    pub nps: Option<u64>,
    /// Score for the side to move, in hundredths of a stone.
    pub score: Option<i16>,
    /// Transposition-table fill, permille.
    pub hashfull: Option<u32>,
    /// The root's own policy distribution against the network's prior, one
    /// entry per legal move (Fase 7 Bloque 2). Empty for the classical
    /// search path, which never has this to report -- absence, not a
    /// zeroed/degenerate entry per move, is how "not applicable here" is
    /// spelled, same convention `depth == 0` already uses for `az`'s own
    /// missing sense of "tree depth" (`tk_agents::az`'s own doc comment).
    pub policy: Vec<PolicyEntry>,
    /// Principal variation, in the two-digit notation.
    pub pv: Vec<String>,
    /// A free-text diagnostic (`info string ...`).
    pub string: Option<String>,
    /// Whether this `go` actually resumed a previous search's tree instead
    /// of starting a fresh one (Fase 7 Bloque 3, ADR 0013 addendum "Bloque
    /// 3"), in answer to [`GoParams::continue_thinking`] -- `false` both
    /// when `continue_thinking` was never asked for and when it was asked
    /// for but nothing was there to resume onto (that request's own doc
    /// comment: falling back to a fresh search is not an error). A caller
    /// that means to tell Gonza "sigo pensando" rather than "empiezo de
    /// cero" needs this to say so honestly; guessing from context (e.g.
    /// "the last thing I asked for was on the same position, so it must
    /// have resumed") is exactly the assumption this field exists to
    /// replace with a real answer from the engine that actually knows.
    pub resumed: bool,
}

impl fmt::Display for Info {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "info")?;
        if let Some(v) = self.depth {
            write!(f, " depth {v}")?;
        }
        if let Some(v) = self.nodes {
            write!(f, " nodes {v}")?;
        }
        if let Some(v) = self.time_ms {
            write!(f, " time {v}")?;
        }
        if let Some(v) = self.nps {
            write!(f, " nps {v}")?;
        }
        if let Some(v) = self.score {
            write!(f, " score {v}")?;
        }
        if let Some(v) = self.hashfull {
            write!(f, " hashfull {v}")?;
        }
        if self.resumed {
            write!(f, " resumed")?;
        }
        if !self.policy.is_empty() {
            // A leading count, not "consume to the end of the line" like
            // `pv`/`string` below: those two can get away with that only
            // because nothing this project ever emits comes after them, and
            // `policy` needs to not make that true forever (`pv` is exactly
            // what a caller wants right after `policy` on the very same
            // line -- both are properties of the same completed round).
            write!(f, " policy {}", self.policy.len())?;
            for e in &self.policy {
                write!(f, " {} {} {}", e.mv, e.target, e.logit)?;
            }
        }
        if !self.pv.is_empty() {
            write!(f, " pv {}", self.pv.join(" "))?;
        }
        if let Some(text) = &self.string {
            write!(f, " string {text}")?;
        }
        Ok(())
    }
}

/// A response sent by the engine to the arbiter.
///
/// `PartialEq` only, not `Eq`: [`Info::policy`] (Fase 7 Bloque 2) carries
/// `f32`, which has no total ordering. Nothing in this workspace relied on
/// `Response`/`Info` being `Eq` specifically (`assert_eq!` only needs
/// `PartialEq` + `Debug`) — grepped for `HashSet<Info>`/`BTreeSet<Info>`-style
/// uses before dropping it, found none.
#[derive(Debug, Clone, PartialEq)]
pub enum Response {
    /// `id name <value>` or `id author <value>`.
    Id {
        /// `"name"` or `"author"`.
        key: String,
        /// The identifying text.
        value: String,
    },
    /// Describes one option the engine accepts.
    Option(OptionDesc),
    /// Answers `tkp`: identification is complete.
    TkpOk,
    /// Answers `isready`: the engine is not busy initialising.
    ReadyOk,
    /// Reports search progress.
    Info(Info),
    /// The chosen move, or `"none"` when there is none to play.
    BestMove(String),
}

impl FromStr for Response {
    type Err = ProtocolError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();
        let tokens: Vec<&str> = trimmed.split_whitespace().collect();
        let Some(&head) = tokens.first() else {
            return Err(ProtocolError::Syntax("empty response".to_string()));
        };
        match head {
            "tkpok" if tokens.len() == 1 => Ok(Response::TkpOk),
            "readyok" if tokens.len() == 1 => Ok(Response::ReadyOk),
            "id" => {
                let key = tokens
                    .get(1)
                    .ok_or_else(|| ProtocolError::Syntax("id needs a key".to_string()))?;
                if tokens.len() < 3 {
                    return Err(ProtocolError::Syntax("id needs a value".to_string()));
                }
                Ok(Response::Id {
                    key: key.to_string(),
                    value: tokens[2..].join(" "),
                })
            }
            "option" => {
                if tokens.get(1) != Some(&"name") {
                    return Err(ProtocolError::Syntax(
                        "expected 'option name <N> type ...'".to_string(),
                    ));
                }
                let name = tokens
                    .get(2)
                    .ok_or_else(|| ProtocolError::Syntax("option needs a name".to_string()))?
                    .to_string();
                if tokens.get(3) != Some(&"type") {
                    return Err(ProtocolError::Syntax("expected 'type'".to_string()));
                }
                let kind = match tokens.get(4) {
                    Some(&"combo") => {
                        if tokens.get(5) != Some(&"default") {
                            return Err(ProtocolError::Syntax("combo needs a default".to_string()));
                        }
                        let default = tokens
                            .get(6)
                            .ok_or_else(|| {
                                ProtocolError::Syntax("combo needs a default".to_string())
                            })?
                            .to_string();
                        let mut vars = Vec::new();
                        let mut i = 7;
                        while i < tokens.len() {
                            if tokens[i] != "var" {
                                return Err(ProtocolError::Syntax(
                                    "expected 'var' in combo option".to_string(),
                                ));
                            }
                            let v = tokens.get(i + 1).ok_or_else(|| {
                                ProtocolError::Syntax("'var' needs a value".to_string())
                            })?;
                            vars.push(v.to_string());
                            i += 2;
                        }
                        OptionKind::Combo { default, vars }
                    }
                    Some(&"spin") => {
                        if tokens.get(5) != Some(&"default")
                            || tokens.get(7) != Some(&"min")
                            || tokens.get(9) != Some(&"max")
                        {
                            return Err(ProtocolError::Syntax(
                                "expected 'default <D> min <MIN> max <MAX>'".to_string(),
                            ));
                        }
                        let parse_i64 = |t: Option<&&str>| -> Result<i64, ProtocolError> {
                            t.ok_or_else(|| ProtocolError::Syntax("missing number".to_string()))?
                                .parse()
                                .map_err(|_| ProtocolError::Syntax("bad number".to_string()))
                        };
                        OptionKind::Spin {
                            default: parse_i64(tokens.get(6))?,
                            min: parse_i64(tokens.get(8))?,
                            max: parse_i64(tokens.get(10))?,
                        }
                    }
                    Some(&"string") => {
                        if tokens.get(5) != Some(&"default") {
                            return Err(ProtocolError::Syntax(
                                "string needs a default".to_string(),
                            ));
                        }
                        let raw = tokens[6..].join(" ");
                        let default = if raw == "<empty>" { String::new() } else { raw };
                        OptionKind::Str { default }
                    }
                    _ => return Err(ProtocolError::Syntax("unknown option type".to_string())),
                };
                Ok(Response::Option(OptionDesc { name, kind }))
            }
            "info" => {
                let mut info = Info::default();
                let mut i = 1;
                while i < tokens.len() {
                    match tokens[i] {
                        "depth" => {
                            info.depth = Some(parse_field(&tokens, i)?);
                            i += 2;
                        }
                        "nodes" => {
                            info.nodes = Some(parse_field(&tokens, i)?);
                            i += 2;
                        }
                        "time" => {
                            info.time_ms = Some(parse_field(&tokens, i)?);
                            i += 2;
                        }
                        "nps" => {
                            info.nps = Some(parse_field(&tokens, i)?);
                            i += 2;
                        }
                        "score" => {
                            info.score = Some(parse_field(&tokens, i)?);
                            i += 2;
                        }
                        "hashfull" => {
                            info.hashfull = Some(parse_field(&tokens, i)?);
                            i += 2;
                        }
                        "resumed" => {
                            info.resumed = true;
                            i += 1;
                        }
                        "policy" => {
                            let n: usize = parse_field(&tokens, i)?;
                            let mut entries = Vec::with_capacity(n);
                            let mut j = i + 2;
                            for _ in 0..n {
                                let mv = *tokens.get(j).ok_or_else(|| {
                                    ProtocolError::Syntax("policy entry missing a move".to_string())
                                })?;
                                let target: f32 = tokens
                                    .get(j + 1)
                                    .ok_or_else(|| {
                                        ProtocolError::Syntax(
                                            "policy entry missing a target".to_string(),
                                        )
                                    })?
                                    .parse()
                                    .map_err(|_| {
                                        ProtocolError::Syntax("bad policy target value".to_string())
                                    })?;
                                let logit: f32 = tokens
                                    .get(j + 2)
                                    .ok_or_else(|| {
                                        ProtocolError::Syntax(
                                            "policy entry missing a logit".to_string(),
                                        )
                                    })?
                                    .parse()
                                    .map_err(|_| {
                                        ProtocolError::Syntax("bad policy logit value".to_string())
                                    })?;
                                entries.push(PolicyEntry {
                                    mv: mv.to_string(),
                                    target,
                                    logit,
                                });
                                j += 3;
                            }
                            info.policy = entries;
                            i = j;
                        }
                        "pv" => {
                            info.pv = tokens[i + 1..].iter().map(|s| s.to_string()).collect();
                            i = tokens.len();
                        }
                        "string" => {
                            info.string = Some(tokens[i + 1..].join(" "));
                            i = tokens.len();
                        }
                        other => {
                            return Err(ProtocolError::Syntax(format!(
                                "unknown 'info' token {other:?}"
                            )))
                        }
                    }
                }
                Ok(Response::Info(info))
            }
            "bestmove" => {
                let mv = tokens
                    .get(1)
                    .ok_or_else(|| ProtocolError::Syntax("bestmove needs a move".to_string()))?;
                Ok(Response::BestMove(mv.to_string()))
            }
            other => Err(ProtocolError::UnknownCommand(other.to_string())),
        }
    }
}

/// Parses the token following `tokens[i]` as `T`, mapping a missing or
/// unparsable value to [`ProtocolError::Syntax`].
fn parse_field<T: FromStr>(tokens: &[&str], i: usize) -> Result<T, ProtocolError> {
    tokens
        .get(i + 1)
        .ok_or_else(|| ProtocolError::Syntax(format!("{} needs a value", tokens[i])))?
        .parse()
        .map_err(|_| ProtocolError::Syntax(format!("bad value for {}", tokens[i])))
}

impl fmt::Display for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Response::Id { key, value } => write!(f, "id {key} {value}"),
            Response::Option(desc) => write!(f, "{desc}"),
            Response::TkpOk => f.write_str("tkpok"),
            Response::ReadyOk => f.write_str("readyok"),
            Response::Info(info) => write!(f, "{info}"),
            Response::BestMove(mv) => write!(f, "bestmove {mv}"),
        }
    }
}

/// The canonical name of `rs` under [`tk_core::RULESET_NAMES`], or `None`
/// when it matches none of the four built-in rule sets exactly (ADR 0013:
/// an external engine cannot be told to play a nameless rule set).
#[must_use]
pub fn ruleset_name(rs: &Ruleset) -> Option<&'static str> {
    if *rs == Ruleset::kazakh() {
        Some("kazakh")
    } else if *rs == Ruleset::kyrgyz() {
        Some("kyrgyz")
    } else if *rs == Ruleset::kozdatu() {
        Some("kozdatu")
    } else if *rs == Ruleset::bestemshi() {
        Some("bestemshi")
    } else {
        None
    }
}

/// The trivial time manager of ADR 0013: allots `remaining / 20 +
/// increment / 2` milliseconds, capped so at least a 30 ms safety margin is
/// left on the clock, and never less than one millisecond. It assumes
/// exactly 20 moves are always left, regardless of the position — the flaw
/// [`clock_budget`] (ADR 0017 D5) was meant to fix.
///
/// It is the default again (`crates/tk-protocol/src/server.rs`,
/// `tk_arena::referee::ClockManager::default`) after the two were measured
/// directly against each other by SPRT, same agent on both sides, and
/// [`clock_budget`] did not distinguish itself from this one: −2,2 Elo
/// [−23,0, +18,6], 400 pairs at `clock=8000+80`, no SPRT decision
/// (`experiments/ELO.md` §"Phase 6"). [`clock_budget`] stays implemented and
/// reachable by name (`ClockManager::Adaptive`) because its calibration on
/// real self-play data is still valid work, not because it is expected to
/// win a rematch.
#[must_use]
pub fn clock_budget_trivial(remaining_ms: u64, inc_ms: u64) -> u64 {
    let share = remaining_ms / 20 + inc_ms / 2;
    let cap = remaining_ms.saturating_sub(MARGIN_MS);
    share.min(cap).max(1)
}

/// Safety margin (ADR 0013): a [`clock_budget`]/[`clock_budget_trivial`]
/// budget never leaves the clock with less than this much time.
const MARGIN_MS: u64 = 30;

/// No single move is ever allotted more than this fraction of the time
/// currently on the clock (ADR 0017 D5), regardless of what the
/// moves-remaining estimate below says.
///
/// The estimator is fit on `greedy-eval` self-play (see
/// `crates/tk-arena/examples/time_calibration.rs`), and self-play is not the
/// real game: a bestemshi calibration run produced a bucket of near-empty
/// boards that averaged 214.5 moves left (p90 411) despite the stones-based
/// estimate for that bucket being in the single digits — endgames that grind
/// on far longer than the position's stone count suggests are a real,
/// observed failure mode of the estimator, not a hypothetical one. Capping
/// the share at a third of what is left bounds the damage from that case to
/// a few moves instead of the whole clock, at the cost of never spending
/// more than three moves' worth of budget on any one move even when the
/// estimator is confident (which is the correct trade-off: a bad estimate
/// that costs a fraction of the clock is recoverable, one that loses on time
/// is not).
const MAX_SHARE_DEN: u64 = 3;

/// Coefficients of the moves-left-for-the-side-to-move estimator (ADR 0017
/// D5), fit by weighted least squares on ~600 `greedy-eval` self-play games
/// per rule set at `frac = stones_on_board / total_stones`
/// (`crates/tk-arena/examples/time_calibration.rs`; full tables in the task
/// report). Kazakh — the rule set the official controls this estimator
/// targets are actually played under (brief §2.1) — bucketed by stones on
/// board in steps of 10, counting moves left *for the side that was to move*
/// at each recorded ply (not total plies for both sides):
///
/// ```text
/// stones  frac    moves_left (mean, weighted fit)
///      0  0.000   4.8    5.0
///     10  0.062  11.4   12.1
///     20  0.123  19.9   19.2
///     30  0.185  26.3   26.3
///     40  0.247  32.8   33.4
/// ```
///
/// giving `moves_left ≈ 5 + 115 * frac` for `frac` below the plateau. Above
/// `frac ≈ 0.3` the observed curve stops climbing and flattens instead
/// (buckets 70..160 stones average 38.5..43.9 moves left, weighted mean
/// 39.6): captures are heaviest early, so even a nearly full board rarely
/// needs much more than ~40 more moves by one side, and extrapolating the
/// line to `frac = 1` (120 moves) would badly overshoot. The same fit on
/// kozdatu (98 stones) is close to linear over its whole range with a
/// similar slope and no plateau reached by `frac = 1`, and bestemshi (50
/// stones) is far noisier at low `frac` (see [`MAX_SHARE_DEN`]) — this is
/// evidence the relationship is monotonic and real, not that one fixed
/// curve is precise for every rule set. `kazakh`/`kyrgyz` is what this
/// estimator is calibrated and justified for.
const MOVES_LEFT_INTERCEPT: f64 = 5.0;
/// See [`MOVES_LEFT_INTERCEPT`].
const MOVES_LEFT_SLOPE: f64 = 115.0;
/// See [`MOVES_LEFT_INTERCEPT`]; the plateau the fitted line is capped at.
const MOVES_LEFT_CAP: f64 = 40.0;

/// Estimates how many more moves `stones_on_board` (out of `total_stones`
/// for this rule set) leaves for the side to move, from the fit documented
/// on [`MOVES_LEFT_INTERCEPT`]. Never less than 1, so it is always safe to
/// divide by.
#[must_use]
fn estimate_moves_left(stones_on_board: u16, total_stones: u16) -> u64 {
    let frac = f64::from(stones_on_board) / f64::from(total_stones.max(1));
    let moves = (MOVES_LEFT_INTERCEPT + MOVES_LEFT_SLOPE * frac).min(MOVES_LEFT_CAP);
    (moves.round() as u64).max(1)
}

/// The time manager of ADR 0017 D5: estimates how many moves are left for
/// the side to move from `stones_on_board` (see `estimate_moves_left`),
/// out of `total_stones` for the rule set in play (e.g.
/// [`tk_core::Ruleset::total_stones`]), and divides `remaining_ms` by that
/// estimate. Stones only ever leave the board (to a kazan or a tuzdik),
/// never return, so `stones_on_board` is a monotonic, `O(1)` proxy for how
/// much of the game is left — unlike [`clock_budget_trivial`], which
/// assumes a constant regardless of the position.
///
/// Uses the increment in full, not halved as [`clock_budget_trivial`] did
/// for no documented reason: the caller (`tk-arena`'s `play_game`) credits
/// `inc_ms` back to the clock after the move regardless of how much of the
/// budget was spent, so spending it as part of this move's thinking time
/// costs nothing beyond what `MARGIN_MS` (30 ms) and `MAX_SHARE_DEN` (3) already
/// guard against.
///
/// Capped so at least `MARGIN_MS` worth of margin is left on the clock,
/// never more than `remaining_ms / MAX_SHARE_DEN` regardless of the
/// estimate, and never less than one millisecond.
///
/// No longer the default anywhere (see [`clock_budget_trivial`]'s doc
/// comment for the SPRT result that reverted it): `tk-protocol`'s own
/// [`crate::server`] went back to [`clock_budget_trivial`], and
/// `tk_arena::referee::ClockManager::Adaptive` — the only way to still
/// select this estimator — is opt-in.
#[must_use]
pub fn clock_budget(
    remaining_ms: u64,
    inc_ms: u64,
    stones_on_board: u16,
    total_stones: u16,
) -> u64 {
    let moves_left = estimate_moves_left(stones_on_board, total_stones);
    let share = remaining_ms / moves_left + inc_ms;
    let margin_cap = remaining_ms.saturating_sub(MARGIN_MS);
    let share_cap = remaining_ms / MAX_SHARE_DEN;
    share.min(margin_cap).min(share_cap).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip_command(text: &str) {
        let cmd: Command = text.parse().expect("parses");
        assert_eq!(cmd.to_string(), text);
    }

    fn round_trip_response(text: &str) {
        let resp: Response = text.parse().expect("parses");
        assert_eq!(resp.to_string(), text);
    }

    #[test]
    fn commands_round_trip() {
        round_trip_command("tkp");
        round_trip_command("isready");
        round_trip_command("newgame");
        round_trip_command("stop");
        round_trip_command("quit");
        round_trip_command("setoption name Hash value 128");
        round_trip_command("position startpos");
        round_trip_command("position startpos moves 76 43");
        round_trip_command(
            "position tkfen 9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 - - w 1 moves 76 43",
        );
        round_trip_command("go depth 4");
        round_trip_command("go movetime 5000");
        round_trip_command("go nodes 100000");
        round_trip_command("go wtime 60000 btime 58000 winc 1000 binc 1000");
        round_trip_command("go infinite");
    }

    #[test]
    fn responses_round_trip() {
        round_trip_response("id name tk-engine 0.0.1");
        round_trip_response("id author toguz project");
        round_trip_response("tkpok");
        round_trip_response("readyok");
        round_trip_response(
            "option name Ruleset type combo default kazakh var kazakh var kyrgyz var kozdatu var bestemshi",
        );
        round_trip_response("option name Hash type spin default 256 min 1 max 65536");
        round_trip_response("option name EvalFile type string default <empty>");
        round_trip_response(
            "info depth 6 nodes 4210 time 12 nps 350833 score 14 hashfull 3 pv 76 43 21",
        );
        round_trip_response("info string error: busy");
        round_trip_response("bestmove 36x");
        round_trip_response("bestmove none");
    }

    /// `Info::policy` (Fase 7 Bloque 2): the wire format's own leading count
    /// plus `<mv> <target> <logit>` triples, positioned before `pv` so it
    /// never gets swallowed by `pv`'s own "consume to the end of the line"
    /// parsing. Values are chosen to round-trip exactly through `f32`'s own
    /// `Display` (`0.5`/`-1.5`/... have exact binary representations, so
    /// there is no risk of e.g. `1.0` coming back as `1` and failing the
    /// literal string comparison `round_trip_response` does).
    #[test]
    fn info_policy_round_trips() {
        round_trip_response("info nodes 128 policy 2 19 0.5 -1.5 28 0.25 -0.75 pv 19");
        round_trip_response("info policy 1 55 1 0");
    }

    #[test]
    fn info_policy_parses_into_structured_entries() {
        let resp: Response = "info policy 2 19 0.5 -1.5 28 0.25 -0.75"
            .parse()
            .expect("parses");
        let Response::Info(info) = resp else {
            panic!("expected Response::Info");
        };
        assert_eq!(
            info.policy,
            vec![
                PolicyEntry {
                    mv: "19".to_string(),
                    target: 0.5,
                    logit: -1.5,
                },
                PolicyEntry {
                    mv: "28".to_string(),
                    target: 0.25,
                    logit: -0.75,
                },
            ]
        );
    }

    #[test]
    fn info_policy_rejects_a_truncated_entry() {
        assert!(matches!(
            "info policy 1 19 0.5".parse::<Response>(),
            Err(ProtocolError::Syntax(_))
        ));
    }

    #[test]
    fn info_with_no_policy_omits_the_field_entirely() {
        // The empty (default) case must stay silent on the wire, the same
        // way an unset `Option` field already does -- not `policy 0`.
        let info = Info {
            nodes: Some(1),
            ..Info::default()
        };
        assert_eq!(info.to_string(), "info nodes 1");
    }

    #[test]
    fn syntax_errors_are_reported() {
        assert!(matches!(
            "".parse::<Command>(),
            Err(ProtocolError::Syntax(_))
        ));
        assert!(matches!(
            "go depth".parse::<Command>(),
            Err(ProtocolError::Syntax(_))
        ));
        assert!(matches!(
            "go foo".parse::<Command>(),
            Err(ProtocolError::Syntax(_))
        ));
        assert!(matches!(
            "position tkfen 1 2 3".parse::<Command>(),
            Err(ProtocolError::Syntax(_))
        ));
        assert!(matches!(
            "bogus".parse::<Command>(),
            Err(ProtocolError::UnknownCommand(_))
        ));
        assert!(matches!(
            "info foo".parse::<Response>(),
            Err(ProtocolError::Syntax(_))
        ));
    }

    #[test]
    fn clock_budget_trivial_examples() {
        assert_eq!(clock_budget_trivial(60_000, 1_000), 3_500);
        assert_eq!(clock_budget_trivial(20, 0), 1);
    }

    #[test]
    fn clock_budget_examples() {
        // Full board (kazakh): `frac = 1.0`, plateaus at `MOVES_LEFT_CAP`
        // moves, so `share = 60_000 / 40 + 1_000`.
        assert_eq!(clock_budget(60_000, 1_000, 162, 162), 2_500);
        // Empty board: `frac = 0.0`, `moves_left = MOVES_LEFT_INTERCEPT`
        // rounded, so `share = 20 / 5 = 4`, but the clock has less than the
        // margin to spare so it degrades to the floor.
        assert_eq!(clock_budget(20, 0, 0, 162), 1);
    }

    #[test]
    fn clock_budget_never_dips_below_the_margin() {
        // Almost no time left at all: there is no valid budget that leaves
        // 30ms of a 1ms clock, so the 1ms floor wins instead.
        assert_eq!(clock_budget(1, 0, 81, 162), 1);
        // Same, with a huge increment: the margin cap still wins, the
        // increment cannot buy back time the clock does not have.
        assert_eq!(clock_budget(1, 1_000_000, 81, 162), 1);
        for remaining_ms in [0, 1, 29, 30, 31, 100, 60_000] {
            for inc_ms in [0, 1, 1_000, 1_000_000] {
                for stones in [0u16, 40, 81, 162] {
                    let budget = clock_budget(remaining_ms, inc_ms, stones, 162);
                    let margin_cap = remaining_ms.saturating_sub(MARGIN_MS);
                    assert!(budget >= 1);
                    assert!(
                        budget <= margin_cap.max(1),
                        "budget {budget} leaves less than the margin out of \
                         {remaining_ms}ms (inc={inc_ms}ms, stones={stones})"
                    );
                }
            }
        }
    }

    #[test]
    fn clock_budget_never_spends_more_than_a_fair_share_of_one_move() {
        for remaining_ms in [100u64, 1_000, 60_000, 1_000_000] {
            for inc_ms in [0u64, remaining_ms, remaining_ms * 100] {
                for stones in [0u16, 20, 81, 162] {
                    let budget = clock_budget(remaining_ms, inc_ms, stones, 162);
                    assert!(
                        budget <= remaining_ms / MAX_SHARE_DEN || remaining_ms < MAX_SHARE_DEN,
                        "budget {budget} exceeds a {MAX_SHARE_DEN}th of {remaining_ms}ms \
                         (inc={inc_ms}ms, stones={stones})"
                    );
                }
            }
        }
    }

    #[test]
    fn fewer_stones_on_board_means_a_bigger_share_of_the_same_clock() {
        // Same remaining time and increment, only the position differs: an
        // advanced game (fewer stones on board) must get a bigger budget
        // than the opening, which is exactly what the trivial `remaining /
        // 20` estimator cannot do.
        let opening = clock_budget(6_000, 0, 162, 162);
        let midgame = clock_budget(6_000, 0, 40, 162);
        let endgame = clock_budget(6_000, 0, 10, 162);
        assert!(opening < midgame, "{opening} !< {midgame}");
        assert!(midgame < endgame, "{midgame} !< {endgame}");
    }

    #[test]
    fn ruleset_names_are_recognised() {
        assert_eq!(ruleset_name(&Ruleset::kazakh()), Some("kazakh"));
        // `Ruleset::kyrgyz()` is byte-for-byte equal to `Ruleset::kazakh()`
        // until open question Q6 is closed (see `ruleset.rs`), so the two are
        // indistinguishable by equality and this resolves to "kazakh".
        assert_eq!(ruleset_name(&Ruleset::kyrgyz()), Some("kazakh"));
        assert_eq!(ruleset_name(&Ruleset::kozdatu()), Some("kozdatu"));
        assert_eq!(ruleset_name(&Ruleset::bestemshi()), Some("bestemshi"));
    }
}
