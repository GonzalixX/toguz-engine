//! Turns HTTP form fields into [`session`] requests, and [`session`] values
//! into the hand-written JSON the embedded page reads.

use std::collections::HashMap;
use std::time::Duration;

use tk_core::Color;

use crate::discovery::Discovery;
use crate::json;
use crate::session::{
    color_str, EngineMoveInfo, LegalMoveInfo, NewGameRequest, RivalLevel, StateSnapshot,
};
use crate::tc::TimeControl;

/// `{"ok":false,"error":"..."}`.
#[must_use]
pub fn error_json(message: &str) -> String {
    format!("{{\"ok\":false,\"error\":{}}}", json::string(message))
}

/// The full opponent catalogue, for the setup screen.
#[must_use]
pub fn discovery_json(d: &Discovery) -> String {
    let rulesets: Vec<String> = d
        .rulesets
        .iter()
        .map(|(name, files)| {
            format!(
                "{{\"name\":{},\"nets\":{},\"nnue\":{},\"hasTablebase\":{}}}",
                json::string(name),
                json::string_array(&files.nets),
                json::string_array(&files.nnue),
                files.has_tablebase
            )
        })
        .collect();
    format!(
        "{{\"ok\":true,\"rulesets\":[{}],\"books\":{}}}",
        rulesets.join(","),
        json::string_array(&d.books)
    )
}

fn legal_move_json(m: &LegalMoveInfo) -> String {
    format!(
        "{{\"source\":{},\"declines\":{},\"notation\":{}}}",
        m.source,
        m.declines,
        json::string(&m.notation)
    )
}

/// An [`EngineMoveInfo`], as its own JSON object (used both embedded in a
/// state snapshot and standalone for `/api/hint`).
#[must_use]
pub fn engine_move_json(m: &EngineMoveInfo) -> String {
    format!(
        "{{\"notation\":{},\"scoreStones\":{:.2},\"nodes\":{},\"depth\":{},\"timeMs\":{}}}",
        json::string(&m.notation),
        m.score_stones,
        m.nodes,
        m.depth,
        m.time_ms
    )
}

/// A full [`StateSnapshot`] as `{"ok":true,...}`.
#[must_use]
pub fn state_json(s: &StateSnapshot) -> String {
    if !s.has_game {
        return "{\"ok\":true,\"hasGame\":false}".to_string();
    }

    let tuzdiks: Vec<String> = s
        .tuzdiks
        .iter()
        .map(|t| {
            format!(
                "{{\"owner\":{},\"pit\":{}}}",
                json::string(color_str(t.owner)),
                t.pit
            )
        })
        .collect();
    let legal_moves: Vec<String> = s.legal_moves.iter().map(legal_move_json).collect();
    let history = json::string_array(&s.history);
    let last_engine_move = s
        .last_engine_move
        .as_ref()
        .map_or_else(|| "null".to_string(), engine_move_json);
    let clock_ms = s.clock_ms.map_or_else(
        || "null".to_string(),
        |(w, b)| format!("{{\"white\":{w},\"black\":{b}}}"),
    );

    format!(
        "{{\"ok\":true,\"hasGame\":true,\"ruleset\":{},\"pitsPerSide\":{},\"whitePits\":{},\
         \"blackPits\":{},\"whiteKazan\":{},\"blackKazan\":{},\"tuzdiks\":[{}],\"side\":{},\
         \"ply\":{},\"humanColor\":{},\"engineName\":{},\"rivalLabel\":{},\"legalMoves\":[{}],\
         \"terminal\":{},\"termination\":{},\"winner\":{},\"score\":[{},{}],\"history\":{},\
         \"lastEngineMove\":{},\"clockMs\":{}}}",
        json::string(&s.ruleset),
        s.pits_per_side,
        json::u8_array(&s.white_pits),
        json::u8_array(&s.black_pits),
        s.white_kazan,
        s.black_kazan,
        tuzdiks.join(","),
        json::string(color_str(s.side)),
        s.ply,
        json::string(color_str(s.human_color)),
        json::string(&s.engine_name),
        json::string(&s.rival_label),
        legal_moves.join(","),
        s.terminal,
        json::opt_string(s.termination.as_deref()),
        json::opt_string(s.winner.as_deref()),
        s.score.0,
        s.score.1,
        history,
        last_engine_move,
        clock_ms,
    )
}

fn get<'a>(form: &'a HashMap<String, String>, key: &str) -> Result<&'a str, String> {
    form.get(key)
        .map(String::as_str)
        .ok_or_else(|| format!("falta el parámetro {key:?}"))
}

fn parse_color(s: &str) -> Result<Color, String> {
    match s {
        "white" => Ok(Color::White),
        "black" => Ok(Color::Black),
        other => Err(format!(
            "color desconocido {other:?}, se esperaba white/black"
        )),
    }
}

fn parse_ms(s: &str, what: &str) -> Result<u64, String> {
    s.parse().map_err(|_| format!("{what} inválido: {s:?}"))
}

/// Parses `/api/new`'s form: `ruleset`, `color` (`white`/`black`), `level`
/// (`classic`/`nnue`/`net`/`net_tb`), `file` (optional), `book` (optional),
/// `tc` (`movetime` or `clock`), and either `movetime_ms` or
/// (`base_ms`, `inc_ms`).
///
/// # Errors
///
/// A string error naming the first missing or malformed field.
pub fn parse_new_game_request(form: &HashMap<String, String>) -> Result<NewGameRequest, String> {
    let ruleset = get(form, "ruleset")?.to_string();
    let human_color = parse_color(get(form, "color")?)?;
    let level = RivalLevel::parse(get(form, "level")?)?;
    let file = form.get("file").filter(|s| !s.is_empty()).cloned();
    let book = form.get("book").filter(|s| !s.is_empty()).cloned();

    let tc = match get(form, "tc")? {
        "movetime" => TimeControl::MoveTime {
            per_move: Duration::from_millis(parse_ms(get(form, "movetime_ms")?, "movetime_ms")?),
            grace: crate::tc::DEFAULT_GRACE,
        },
        "clock" => TimeControl::Clock {
            base: Duration::from_millis(parse_ms(get(form, "base_ms")?, "base_ms")?),
            inc: Duration::from_millis(parse_ms(
                form.get("inc_ms").map_or("0", String::as_str),
                "inc_ms",
            )?),
        },
        other => return Err(format!("control de tiempo desconocido {other:?}")),
    };

    Ok(NewGameRequest {
        ruleset,
        human_color,
        level,
        file,
        book,
        tc,
    })
}

/// Parses `/api/move`'s form: `source` (1-based pit number) and an optional
/// `decline` (any non-empty value other than `"false"`/`"0"` means "decline
/// the tuzdik").
///
/// # Errors
///
/// A string error if `source` is missing or not a small positive integer.
pub fn parse_move_request(form: &HashMap<String, String>) -> Result<(u8, bool), String> {
    let source: u8 = get(form, "source")?
        .parse()
        .map_err(|_| "'source' debe ser un número de hoyo".to_string())?;
    let decline = matches!(form.get("decline").map(String::as_str), Some("true" | "1"));
    Ok((source, decline))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    #[test]
    fn parses_a_movetime_new_game_request() {
        let req = parse_new_game_request(&form(&[
            ("ruleset", "kazakh"),
            ("color", "white"),
            ("level", "classic"),
            ("tc", "movetime"),
            ("movetime_ms", "500"),
        ]))
        .unwrap();
        assert_eq!(req.ruleset, "kazakh");
        assert_eq!(req.human_color, Color::White);
        assert!(matches!(req.level, RivalLevel::Classic));
        assert_eq!(
            req.tc,
            TimeControl::MoveTime {
                per_move: Duration::from_millis(500),
                grace: crate::tc::DEFAULT_GRACE,
            }
        );
    }

    #[test]
    fn parses_a_clock_new_game_request_with_a_net_file() {
        let req = parse_new_game_request(&form(&[
            ("ruleset", "kazakh"),
            ("color", "black"),
            ("level", "net"),
            ("file", "az-gen7"),
            ("tc", "clock"),
            ("base_ms", "60000"),
            ("inc_ms", "1000"),
        ]))
        .unwrap();
        assert_eq!(req.file.as_deref(), Some("az-gen7"));
        assert_eq!(
            req.tc,
            TimeControl::Clock {
                base: Duration::from_millis(60_000),
                inc: Duration::from_millis(1_000),
            }
        );
    }

    #[test]
    fn rejects_a_missing_field() {
        let err = parse_new_game_request(&form(&[("ruleset", "kazakh")])).unwrap_err();
        assert!(err.contains("color"), "{err}");
    }

    #[test]
    fn parses_a_move_with_and_without_decline() {
        assert_eq!(
            parse_move_request(&form(&[("source", "3")])).unwrap(),
            (3, false)
        );
        assert_eq!(
            parse_move_request(&form(&[("source", "3"), ("decline", "true")])).unwrap(),
            (3, true)
        );
    }

    #[test]
    fn rejects_a_non_numeric_source() {
        assert!(parse_move_request(&form(&[("source", "abc")])).is_err());
    }

    #[test]
    fn error_json_escapes_and_wraps() {
        assert_eq!(
            error_json("bad \"thing\""),
            "{\"ok\":false,\"error\":\"bad \\\"thing\\\"\"}"
        );
    }

    #[test]
    fn state_json_reports_no_game() {
        let s = StateSnapshot {
            has_game: false,
            ruleset: String::new(),
            pits_per_side: 0,
            white_pits: Vec::new(),
            black_pits: Vec::new(),
            white_kazan: 0,
            black_kazan: 0,
            tuzdiks: Vec::new(),
            side: Color::White,
            ply: 0,
            human_color: Color::White,
            engine_name: String::new(),
            rival_label: String::new(),
            legal_moves: Vec::new(),
            terminal: false,
            termination: None,
            winner: None,
            score: (0, 0),
            history: Vec::new(),
            last_engine_move: None,
            clock_ms: None,
        };
        assert_eq!(state_json(&s), "{\"ok\":true,\"hasGame\":false}");
    }
}
