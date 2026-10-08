//! JSON and TKN reports for a [`TournamentResult`] (ADR 0010 §Resultados).
//!
//! The JSON writer is a small tree of `Json` values rendered by hand (no
//! `serde`, ADR 0010/D3 in `docs/history/fase-1.md`).

use std::fmt::Write as _;

use tk_core::{NotationError, TknWriteOptions};

use crate::referee::Forfeit;
use crate::stats::{Sprt, SprtStatus};
use crate::tournament::{AgentTotals, MatchConfig, MatchResult, Tournament, TournamentResult};

// --------------------------------------------------------------- JSON tree

/// A minimal JSON value, rendered by [`Json::write`] with 2-space
/// indentation. Just enough to describe the fixed shape of a tournament
/// report; not a general-purpose JSON library.
enum Json {
    /// `null`.
    Null,
    /// `true` / `false`.
    Bool(bool),
    /// An integer, rendered without a fractional part.
    Int(i64),
    /// A floating-point number, rendered with Rust's default `{}`
    /// formatting. Never constructed from a non-finite value (ADR 0010:
    /// infinite results are represented as `Null` plus a sibling boolean
    /// flag instead).
    Float(f64),
    /// A string, escaped by [`json_string`].
    Str(String),
    /// An ordered array.
    Array(Vec<Json>),
    /// An ordered object (insertion order is preserved on write).
    Object(Vec<(&'static str, Json)>),
}

impl Json {
    fn uint(v: u64) -> Json {
        // Every count in this report fits comfortably in an `i64`.
        Json::Int(v as i64)
    }

    fn str(s: impl Into<String>) -> Json {
        Json::Str(s.into())
    }

    fn write(&self, out: &mut String, indent: usize) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Int(n) => {
                let _ = write!(out, "{n}");
            }
            Json::Float(f) => {
                debug_assert!(f.is_finite(), "non-finite float written to JSON: {f}");
                let _ = write!(out, "{f}");
            }
            Json::Str(s) => {
                out.push('"');
                out.push_str(&json_string(s));
                out.push('"');
            }
            Json::Array(items) => {
                if items.is_empty() {
                    out.push_str("[]");
                    return;
                }
                out.push('[');
                out.push('\n');
                let inner = indent + 1;
                for (i, item) in items.iter().enumerate() {
                    push_indent(out, inner);
                    item.write(out, inner);
                    if i + 1 != items.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                push_indent(out, indent);
                out.push(']');
            }
            Json::Object(fields) => {
                if fields.is_empty() {
                    out.push_str("{}");
                    return;
                }
                out.push('{');
                out.push('\n');
                let inner = indent + 1;
                for (i, (key, value)) in fields.iter().enumerate() {
                    push_indent(out, inner);
                    out.push('"');
                    out.push_str(key);
                    out.push_str("\": ");
                    value.write(out, inner);
                    if i + 1 != fields.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                push_indent(out, indent);
                out.push('}');
            }
        }
    }
}

fn push_indent(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str("  ");
    }
}

/// Escapes `s` for embedding in a JSON string literal (quotes, backslashes
/// and ASCII control characters).
fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

// ------------------------------------------------------------------ report

/// Everything [`to_json`] needs beyond a [`TournamentResult`] itself:
/// context that is not carried by [`MatchConfig`] or [`Tournament`].
pub struct ReportConfig<'a> {
    /// The configuration every match in `tournament` was played with.
    pub cfg: &'a MatchConfig,
    /// The tournament that produced `result`.
    pub tournament: &'a Tournament,
    /// The rule set's canonical name, as given on the command line.
    pub ruleset_name: &'a str,
    /// Number of half-moves in each random opening (`--opening-plies`),
    /// `None` when the openings instead came from a fixed suite file
    /// (`--openings`, roadmap 1.10, see [`ReportConfig::openings_file`]).
    pub opening_plies: Option<usize>,
    /// The fixed opening-suite file the openings were read from
    /// (`--openings`), and its SHA-256, if that is how they were chosen
    /// instead of [`ReportConfig::opening_plies`]'s random draw.
    pub openings_file: Option<OpeningsFileInfo<'a>>,
    /// The `.tkn` file this report's games were written to, if any.
    pub games_file: Option<&'a str>,
}

/// A fixed opening-suite file's own provenance, recorded in the report so a
/// decision measured on it can be told apart from one measured on a
/// different suite, or on random openings (roadmap 1.10).
#[derive(Debug, Clone, Copy)]
pub struct OpeningsFileInfo<'a> {
    /// The path given to `--openings`, exactly as written on the command
    /// line.
    pub path: &'a str,
    /// Lowercase hex SHA-256 of the file's own bytes
    /// (`tk_core::checksum::sha256`).
    pub sha256: &'a str,
}

fn sprt_config_json(sprt: &Sprt) -> Json {
    Json::Object(vec![
        ("elo0", Json::Float(sprt.elo0)),
        ("elo1", Json::Float(sprt.elo1)),
        ("alpha", Json::Float(sprt.alpha)),
        ("beta", Json::Float(sprt.beta)),
        ("min_pairs", Json::uint(sprt.min_pairs)),
    ])
}

fn sprt_status_json(status: &SprtStatus) -> Json {
    Json::Object(vec![
        ("llr", Json::Float(status.llr)),
        ("lower", Json::Float(status.lower)),
        ("upper", Json::Float(status.upper)),
        ("decision", Json::str(status.decision.as_str())),
    ])
}

fn forfeits_json(counts: &[u64; 3]) -> Json {
    Json::Object(vec![
        (
            "illegal-move",
            Json::uint(counts[Forfeit::IllegalMove.index()]),
        ),
        ("timeout", Json::uint(counts[Forfeit::Timeout.index()])),
        ("crash", Json::uint(counts[Forfeit::Crash.index()])),
    ])
}

/// One agent's [`AgentTotals`] as `{time_s, nodes, plies}`, used to tell
/// apart CPU/time actually consumed by each *agent* rather than by colour
/// (`experiments/log/2026-09-17-phase6-step1-tkp-engine-vs-inprocess.md`
/// §"The sign anomaly").
fn agent_totals_json(totals: &AgentTotals) -> Json {
    Json::Object(vec![
        ("time_s", Json::Float(totals.elapsed.as_secs_f64())),
        ("nodes", Json::uint(totals.nodes)),
        ("plies", Json::uint(totals.plies)),
    ])
}

fn config_json(rc: &ReportConfig<'_>) -> Json {
    let tournament_kind = match rc.tournament {
        Tournament::Match(..) => "match",
        Tournament::RoundRobin(..) => "round-robin",
        Tournament::Gauntlet(..) => "gauntlet",
    };
    let agents = match rc.tournament {
        Tournament::Match(a, b) => vec![Json::str(a.to_string()), Json::str(b.to_string())],
        Tournament::RoundRobin(agents) => agents.iter().map(|a| Json::str(a.to_string())).collect(),
        Tournament::Gauntlet(a, panel) => std::iter::once(Json::str(a.to_string()))
            .chain(panel.iter().map(|p| Json::str(p.to_string())))
            .collect(),
    };
    Json::Object(vec![
        ("tournament", Json::str(tournament_kind)),
        ("agents", Json::Array(agents)),
        ("ruleset", Json::str(rc.ruleset_name.to_string())),
        ("time_control", Json::str(rc.cfg.tc.label())),
        ("pairs", Json::uint(rc.cfg.openings.len() as u64)),
        (
            "opening_plies",
            rc.opening_plies
                .map_or(Json::Null, |p| Json::uint(p as u64)),
        ),
        (
            "openings_file",
            rc.openings_file.map_or(Json::Null, |info| {
                Json::Object(vec![
                    ("path", Json::str(info.path.to_string())),
                    ("sha256", Json::str(info.sha256.to_string())),
                ])
            }),
        ),
        ("seed", Json::uint(rc.cfg.seed)),
        ("threads", Json::uint(rc.cfg.threads as u64)),
        (
            "sprt",
            rc.cfg.sprt.as_ref().map_or(Json::Null, sprt_config_json),
        ),
        ("event", Json::str(rc.cfg.event.clone())),
    ])
}

/// The three Elo-related fields for one match: `elo`, `elo_ci95` and
/// `elo_infinite` (ADR 0010: any non-finite bound turns all three into
/// `null`/`null`/`true`).
fn elo_fields(m: &MatchResult) -> (Json, Json, bool) {
    match m.pentanomial.elo() {
        Some(estimate)
            if estimate.elo.is_finite()
                && estimate.low.is_finite()
                && estimate.high.is_finite() =>
        {
            (
                Json::Float(estimate.elo),
                Json::Array(vec![Json::Float(estimate.low), Json::Float(estimate.high)]),
                false,
            )
        }
        Some(_) => (Json::Null, Json::Null, true),
        None => (Json::Null, Json::Null, false),
    }
}

fn match_json(m: &MatchResult) -> Json {
    let pairs = m.pairs.len() as u64;
    let elapsed_s = m.elapsed.as_secs_f64();
    // Only games played by this process count towards the rate.
    let fresh = pairs.saturating_sub(m.resumed_pairs as u64);
    let games_per_s = if elapsed_s > 0.0 {
        (2 * fresh) as f64 / elapsed_s
    } else {
        0.0
    };
    let score = m.pentanomial.score_and_variance().map_or(0.0, |(s, _)| s);
    let (elo, elo_ci95, elo_infinite) = elo_fields(m);

    Json::Object(vec![
        ("a", Json::str(m.a.to_string())),
        ("b", Json::str(m.b.to_string())),
        ("pairs", Json::uint(pairs)),
        ("games", Json::uint(2 * pairs)),
        (
            "pentanomial",
            Json::Array(
                m.pentanomial
                    .counts
                    .iter()
                    .map(|&c| Json::uint(c))
                    .collect(),
            ),
        ),
        ("wins", Json::uint(m.pentanomial.wins)),
        ("draws", Json::uint(m.pentanomial.draws)),
        ("losses", Json::uint(m.pentanomial.losses)),
        ("score", Json::Float(score)),
        ("elo", elo),
        ("elo_ci95", elo_ci95),
        ("elo_infinite", Json::Bool(elo_infinite)),
        (
            "forfeits",
            Json::Object(vec![
                ("a", forfeits_json(&m.forfeits_a)),
                ("b", forfeits_json(&m.forfeits_b)),
            ]),
        ),
        ("sprt", m.sprt.as_ref().map_or(Json::Null, sprt_status_json)),
        ("nodes", Json::uint(m.nodes)),
        (
            "totals",
            Json::Object(vec![
                ("a", agent_totals_json(&m.totals_a)),
                ("b", agent_totals_json(&m.totals_b)),
            ]),
        ),
        ("resumed_pairs", Json::uint(m.resumed_pairs as u64)),
        ("elapsed_s", Json::Float(elapsed_s)),
        ("games_per_s", Json::Float(games_per_s)),
    ])
}

/// Renders `result` as the JSON report described in ADR 0010 §Resultados.
///
/// Non-finite Elo values are written as `null` with `"elo_infinite": true`
/// (never `NaN`/`Infinity`, which are not valid JSON).
#[must_use]
pub fn to_json(result: &TournamentResult, rc: &ReportConfig<'_>) -> String {
    let total_games: u64 = result
        .matches
        .iter()
        .map(|m| 2 * m.pairs.len().saturating_sub(m.resumed_pairs) as u64)
        .sum();
    let elapsed_s = result.elapsed.as_secs_f64();
    let games_per_s = if elapsed_s > 0.0 {
        total_games as f64 / elapsed_s
    } else {
        0.0
    };

    let doc = Json::Object(vec![
        ("version", Json::Int(1)),
        ("config", config_json(rc)),
        (
            "matches",
            Json::Array(result.matches.iter().map(match_json).collect()),
        ),
        (
            "games_file",
            rc.games_file
                .map_or(Json::Null, |f| Json::str(f.to_string())),
        ),
        ("elapsed_s", Json::Float(elapsed_s)),
        ("games_per_s", Json::Float(games_per_s)),
    ]);

    let mut out = String::new();
    doc.write(&mut out, 0);
    out.push('\n');
    out
}

/// Renders every game of every match of `result`, in match/pair/game order,
/// separated by a blank line, as one multi-game TKN text
/// ([`tk_core::Game::from_tkn_all`] reads it back).
///
/// # Errors
///
/// See [`NotationError`]; the first game that fails to write aborts the
/// whole report.
pub fn to_tkn(result: &TournamentResult) -> Result<String, NotationError> {
    let mut out = String::new();
    let opts = TknWriteOptions::default();
    let mut first = true;
    for m in &result.matches {
        for pair in &m.pairs {
            for game in &pair.games {
                if !first {
                    out.push('\n');
                }
                first = false;
                out.push_str(&game.game.to_tkn(&opts)?);
            }
        }
    }
    Ok(out)
}

/// Renders a short, human-readable summary table for stdout: one aligned
/// line per match.
#[must_use]
pub fn summary_table(result: &TournamentResult) -> String {
    let labels: Vec<String> = result
        .matches
        .iter()
        .map(|m| format!("{} vs {}", m.a, m.b))
        .collect();
    let width = labels.iter().map(String::len).max().unwrap_or(0);

    let mut out = String::new();
    for (m, label) in result.matches.iter().zip(labels.iter()) {
        let score = m.pentanomial.score_and_variance().map_or(0.0, |(s, _)| s);
        let elo = m
            .pentanomial
            .elo()
            .map_or_else(|| "n/a".to_string(), |e| e.to_string());
        let sprt = m.sprt.as_ref().map_or_else(
            || "n/a".to_string(),
            |s| format!("{} (llr {:.2})", s.decision, s.llr),
        );
        let _ = writeln!(
            out,
            "{label:width$}: +{} ={} -{}  score {score:.3}  elo {elo}  pentanomial {}  sprt {sprt}",
            m.pentanomial.wins, m.pentanomial.draws, m.pentanomial.losses, m.pentanomial,
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::openings::random_openings;
    use crate::referee::TimeControl;
    use crate::stats::{GamePoints, Pentanomial};
    use crate::tournament::run;
    use tk_agents::AgentSpec;
    use tk_core::{Game, Ruleset};

    // ---------------------------------------------------------- mini parser

    /// A tiny recursive-descent JSON parser, just enough to validate that
    /// [`to_json`]'s output is structurally well-formed (objects, arrays,
    /// strings, numbers, `null`, `true`/`false`). Not a general-purpose
    /// parser: it does not need to be, it only checks `to_json`'s own
    /// output.
    #[derive(Debug)]
    enum Value {
        Null,
        Bool(bool),
        Number(f64),
        Str(String),
        Array(Vec<Value>),
        Object(Vec<(String, Value)>),
    }

    struct Parser<'a> {
        bytes: &'a [u8],
        pos: usize,
    }

    impl<'a> Parser<'a> {
        fn new(s: &'a str) -> Self {
            Parser {
                bytes: s.as_bytes(),
                pos: 0,
            }
        }

        fn skip_ws(&mut self) {
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
                self.pos += 1;
            }
        }

        fn peek(&self) -> u8 {
            self.bytes[self.pos]
        }

        fn expect(&mut self, b: u8) {
            assert_eq!(self.bytes[self.pos], b, "expected {}", b as char);
            self.pos += 1;
        }

        fn parse_value(&mut self) -> Value {
            self.skip_ws();
            match self.peek() {
                b'{' => self.parse_object(),
                b'[' => self.parse_array(),
                b'"' => Value::Str(self.parse_string()),
                b't' => {
                    self.expect_literal("true");
                    Value::Bool(true)
                }
                b'f' => {
                    self.expect_literal("false");
                    Value::Bool(false)
                }
                b'n' => {
                    self.expect_literal("null");
                    Value::Null
                }
                _ => self.parse_number(),
            }
        }

        fn expect_literal(&mut self, lit: &str) {
            assert_eq!(&self.bytes[self.pos..self.pos + lit.len()], lit.as_bytes());
            self.pos += lit.len();
        }

        fn parse_string(&mut self) -> String {
            self.expect(b'"');
            let mut s = String::new();
            loop {
                let c = self.bytes[self.pos];
                if c == b'"' {
                    self.pos += 1;
                    break;
                }
                if c == b'\\' {
                    self.pos += 1;
                    let esc = self.bytes[self.pos];
                    s.push(match esc {
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'"' => '"',
                        b'\\' => '\\',
                        other => other as char,
                    });
                    self.pos += 1;
                } else {
                    s.push(c as char);
                    self.pos += 1;
                }
            }
            s
        }

        fn parse_number(&mut self) -> Value {
            let start = self.pos;
            while self.pos < self.bytes.len()
                && matches!(
                    self.bytes[self.pos],
                    b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E'
                )
            {
                self.pos += 1;
            }
            let text = std::str::from_utf8(&self.bytes[start..self.pos]).unwrap();
            Value::Number(text.parse().unwrap())
        }

        fn parse_array(&mut self) -> Value {
            self.expect(b'[');
            let mut items = Vec::new();
            self.skip_ws();
            if self.peek() == b']' {
                self.pos += 1;
                return Value::Array(items);
            }
            loop {
                items.push(self.parse_value());
                self.skip_ws();
                match self.peek() {
                    b',' => {
                        self.pos += 1;
                    }
                    b']' => {
                        self.pos += 1;
                        break;
                    }
                    other => panic!("unexpected byte {other} in array"),
                }
            }
            Value::Array(items)
        }

        fn parse_object(&mut self) -> Value {
            self.expect(b'{');
            let mut fields = Vec::new();
            self.skip_ws();
            if self.peek() == b'}' {
                self.pos += 1;
                return Value::Object(fields);
            }
            loop {
                self.skip_ws();
                let key = self.parse_string();
                self.skip_ws();
                self.expect(b':');
                let value = self.parse_value();
                fields.push((key, value));
                self.skip_ws();
                match self.peek() {
                    b',' => {
                        self.pos += 1;
                    }
                    b'}' => {
                        self.pos += 1;
                        break;
                    }
                    other => panic!("unexpected byte {other} in object"),
                }
            }
            Value::Object(fields)
        }
    }

    fn parse_json(s: &str) -> Value {
        let mut p = Parser::new(s.trim());
        let v = p.parse_value();
        p.skip_ws();
        assert_eq!(p.pos, p.bytes.len(), "trailing content after JSON value");
        v
    }

    fn obj_get<'a>(v: &'a Value, key: &str) -> &'a Value {
        match v {
            Value::Object(fields) => &fields.iter().find(|(k, _)| k == key).unwrap().1,
            _ => panic!("not an object"),
        }
    }

    // ------------------------------------------------------------- fixtures

    fn small_tournament() -> (MatchConfig, Tournament, TournamentResult) {
        let rs = Ruleset::kazakh();
        let openings = random_openings(&rs, 4, 3, 1);
        let cfg = MatchConfig {
            rs,
            tc: TimeControl::Depth(1),
            openings,
            seed: 1,
            threads: 1,
            sprt: None,
            event: "test-event".to_string(),
            journal: None,
        };
        let t = Tournament::Match(
            AgentSpec::parse("random").unwrap(),
            AgentSpec::parse("greedy-capture").unwrap(),
        );
        let result = run(&cfg, &t, None).unwrap();
        (cfg, t, result)
    }

    #[test]
    fn to_json_is_valid_and_has_the_required_fields() {
        let (cfg, t, result) = small_tournament();
        let rc = ReportConfig {
            cfg: &cfg,
            tournament: &t,
            ruleset_name: "kazakh",
            opening_plies: Some(4),
            openings_file: None,
            games_file: Some("smoke-test.tkn"),
        };
        let text = to_json(&result, &rc);
        let value = parse_json(&text);

        assert!(matches!(obj_get(&value, "version"), Value::Number(n) if *n == 1.0));
        let config = obj_get(&value, "config");
        assert!(matches!(obj_get(config, "tournament"), Value::Str(s) if s == "match"));
        assert!(matches!(obj_get(config, "ruleset"), Value::Str(s) if s == "kazakh"));
        assert!(matches!(obj_get(config, "pairs"), Value::Number(n) if *n == 3.0));
        assert!(matches!(obj_get(config, "sprt"), Value::Null));
        let agents = match obj_get(config, "agents") {
            Value::Array(a) => a,
            _ => panic!("agents must be an array"),
        };
        assert_eq!(agents.len(), 2);

        let matches = match obj_get(&value, "matches") {
            Value::Array(m) => m,
            _ => panic!("matches must be an array"),
        };
        assert_eq!(matches.len(), 1);
        let m = &matches[0];
        assert!(matches!(obj_get(m, "a"), Value::Str(_)));
        assert!(matches!(obj_get(m, "b"), Value::Str(_)));
        let pentanomial = match obj_get(m, "pentanomial") {
            Value::Array(p) => p,
            _ => panic!("pentanomial must be an array"),
        };
        assert_eq!(pentanomial.len(), 5);
        assert!(matches!(obj_get(m, "score"), Value::Number(_)));
        assert!(matches!(obj_get(m, "forfeits"), Value::Object(_)));
        assert!(matches!(obj_get(m, "nodes"), Value::Number(_)));
        assert!(matches!(obj_get(&value, "games_file"), Value::Str(s) if s == "smoke-test.tkn"));
    }

    #[test]
    fn to_tkn_round_trips_through_from_tkn_all() {
        let (_cfg, _t, result) = small_tournament();
        let text = to_tkn(&result).unwrap();
        let games = Game::from_tkn_all(&text).unwrap();
        assert_eq!(games.len(), 6); // 1 match * 3 pairs * 2 games
    }

    #[test]
    fn all_wins_pentanomial_is_reported_as_infinite_elo() {
        let mut pentanomial = Pentanomial::new();
        for _ in 0..10 {
            pentanomial.add_pair(GamePoints::Win, GamePoints::Win);
        }
        let m = MatchResult {
            a: AgentSpec::parse("random").unwrap(),
            b: AgentSpec::parse("greedy-capture").unwrap(),
            pairs: Vec::new(),
            pentanomial,
            forfeits_a: [0; 3],
            forfeits_b: [0; 3],
            sprt: None,
            resumed_pairs: 0,
            elapsed: std::time::Duration::from_secs(1),
            nodes: 0,
            totals_a: AgentTotals::default(),
            totals_b: AgentTotals::default(),
        };
        let result = TournamentResult {
            matches: vec![m],
            elapsed: std::time::Duration::from_secs(1),
        };
        let rs = Ruleset::kazakh();
        let cfg = MatchConfig {
            rs,
            tc: TimeControl::Depth(1),
            openings: Vec::new(),
            seed: 1,
            threads: 1,
            sprt: None,
            event: "test".to_string(),
            journal: None,
        };
        let t = Tournament::Match(
            AgentSpec::parse("random").unwrap(),
            AgentSpec::parse("greedy-capture").unwrap(),
        );
        let rc = ReportConfig {
            cfg: &cfg,
            tournament: &t,
            ruleset_name: "kazakh",
            opening_plies: Some(0),
            openings_file: None,
            games_file: None,
        };
        let text = to_json(&result, &rc);
        let value = parse_json(&text);
        let matches = match obj_get(&value, "matches") {
            Value::Array(m) => m,
            _ => panic!("matches must be an array"),
        };
        let m = &matches[0];
        assert!(matches!(obj_get(m, "elo"), Value::Null));
        assert!(matches!(obj_get(m, "elo_ci95"), Value::Null));
        assert!(matches!(obj_get(m, "elo_infinite"), Value::Bool(true)));
    }

    #[test]
    fn json_string_escapes_quotes_and_control_characters() {
        assert_eq!(json_string("a\"b\\c"), "a\\\"b\\\\c");
        assert_eq!(json_string("line1\nline2"), "line1\\nline2");
    }
}
