//! Turns HTTP form fields into [`crate::session`] requests, and [`crate::session`] values
//! into the hand-written JSON the embedded page reads.

use std::collections::HashMap;
use std::time::Duration;

use tk_clock::{ClockManager, TimeControl};
use tk_core::Color;
use tk_protocol::PolicyEntry;

use crate::book_view::BookViewSnapshot;
use crate::discovery::{Discovery, ExternalHint};
use crate::error::ApiError;
use crate::json;
use crate::session::{
    color_str, BoardSnapshot, EngineMoveInfo, ExternalMeta, ExternalResult, LegalMoveInfo,
    NewGameRequest, ResumeGameRequest, RivalLevel, SavedExternalSession, StateSnapshot,
    ThinkingDone, ThinkingProgress, ThinkingStatus,
};

/// `{"ok":false,"code":"...","error":"..."}`: the code is the machine-readable
/// part (see [`crate::error`]), the message is for the player.
#[must_use]
pub(crate) fn error_json(e: &ApiError) -> String {
    format!(
        "{{\"ok\":false,\"code\":{},\"error\":{}}}",
        json::string(e.code),
        json::string(&e.message)
    )
}

/// The full opponent catalogue, for the setup screen.
#[must_use]
pub(crate) fn discovery_json(d: &Discovery) -> String {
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
    let resumable_games: Vec<String> = d
        .resumable_games
        .iter()
        .map(|g| {
            format!(
                "{{\"stem\":{},\"ruleset\":{},\"externalHint\":{}}}",
                json::string(&g.stem),
                json::string(&g.ruleset),
                external_hint_json(&g.external_hint),
            )
        })
        .collect();
    format!(
        "{{\"ok\":true,\"rulesets\":[{}],\"books\":{},\"resumableGames\":[{}]}}",
        rulesets.join(","),
        json::string_array(&d.books),
        resumable_games.join(","),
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

/// An [`ExternalMeta`], as its own JSON object.
fn external_json(e: &ExternalMeta) -> String {
    format!(
        "{{\"rival\":{},\"platform\":{},\"humanColor\":{}}}",
        json::string(&e.rival),
        json::string(&e.platform),
        json::string(color_str(e.human_color))
    )
}

/// A [`crate::discovery::ExternalHint`], as its own JSON object: what the resume
/// form can propose about one saved game's own external-session metadata
/// before the human player submits anything. `rival`/`platform`/`humanColor` are `null`
/// whenever the corresponding [`ExternalHint`] field is `None` -- never
/// invented, matching the same "say what could not be recovered instead of
/// guessing silently" rule [`ExternalHint::recorded`]'s own doc comment
/// spells out.
fn external_hint_json(h: &ExternalHint) -> String {
    format!(
        "{{\"recorded\":{},\"rival\":{},\"platform\":{},\"humanColor\":{}}}",
        h.recorded,
        json::opt_string(h.rival.as_deref()),
        json::opt_string(h.platform.as_deref()),
        h.human_color
            .map_or_else(|| "null".to_string(), |c| json::string(color_str(c))),
    )
}

/// The pits a move took stones from, as a JSON array (see
/// [`crate::gains`]). Empty for a move that took nothing, and also empty
/// when the server could not account for every stone -- silence rather than
/// a mark that might be on the wrong pit.
#[must_use]
pub(crate) fn gains_json(gains: &[crate::gains::Gain]) -> String {
    let items: Vec<String> = gains
        .iter()
        .map(|g| {
            format!(
                "{{\"pit\":{},\"stones\":{},\"into\":{},\"kind\":{}}}",
                g.pit,
                g.stones,
                json::string(color_str(g.into)),
                json::string(g.kind.as_str()),
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

/// An [`EngineMoveInfo`], as its own JSON object (used both embedded in a
/// state snapshot and standalone for `/api/hint`).
#[must_use]
pub(crate) fn engine_move_json(m: &EngineMoveInfo) -> String {
    format!(
        "{{\"notation\":{},\"scoreStones\":{:.2},\"nodes\":{},\"depth\":{},\"timeMs\":{},\
         \"gains\":{},\"policy\":{},\"resumed\":{}}}",
        json::string(&m.notation),
        m.score_stones,
        m.nodes,
        m.depth,
        m.time_ms,
        gains_json(&m.gains),
        policy_json(&m.policy),
        m.resumed,
    )
}

/// [`PolicyEntry`]s (move, policy target, prior logit, visits, Q; Fase 7
/// Bloque 2 and its 2026-10-05 addendum), shared by [`engine_move_json`] and
/// [`thinking_progress_json`] so the two read the same field names, as a JSON
/// array of `{"mv":...,"target":...,"logit":...,"visits":...,"q":...}`
/// objects.
fn policy_json(policy: &[PolicyEntry]) -> String {
    let entries: Vec<String> = policy
        .iter()
        .map(|e| {
            format!(
                "{{\"mv\":{},\"target\":{:.6},\"logit\":{:.6},\"visits\":{},\"q\":{:.6}}}",
                json::string(&e.mv),
                e.target,
                e.logit,
                e.visits,
                e.q,
            )
        })
        .collect();
    format!("[{}]", entries.join(","))
}

/// A [`ThinkingProgress`], as its own JSON object: whatever live progress a
/// background search has reported so far (Fase 7 Bloque 1+2). Every field
/// is nullable/emptyable -- unlike [`EngineMoveInfo`]'s own fields, which a
/// finished search always fills in one way or another, a search still in
/// flight may not have reported anything at all yet (before its first
/// completed depth/round), and `policy` specifically is only ever set once
/// `az`'s search is done (`ThinkingProgress::policy`'s own doc comment).
#[must_use]
pub(crate) fn thinking_progress_json(p: &ThinkingProgress) -> String {
    format!(
        "{{\"depth\":{},\"nodes\":{},\"scoreStones\":{},\"pv\":{},\"policy\":{},\"resumed\":{}}}",
        p.depth.map_or("null".to_string(), |d| d.to_string()),
        p.nodes.map_or("null".to_string(), |n| n.to_string()),
        p.score_stones
            .map_or("null".to_string(), |s| format!("{s:.2}")),
        json::string_array(&p.pv),
        policy_json(&p.policy),
        p.resumed,
    )
}

/// A [`ThinkingStatus`] (the answer to `POST /api/thinking/poll`), as
/// `{"ok":true,"status":"idle"|"busy"|"done",...}`. The `"done"` case also
/// carries `"kind"` (`"hint"`/`"engineMove"`) so the page knows which of
/// `"hint"` (an [`EngineMoveInfo`], game untouched) or `"state"` (a full
/// [`StateSnapshot`], the move already applied) to read.
#[must_use]
pub(crate) fn thinking_status_json(s: &ThinkingStatus) -> String {
    match s {
        ThinkingStatus::Idle => "{\"ok\":true,\"status\":\"idle\"}".to_string(),
        ThinkingStatus::Busy(progress) => format!(
            "{{\"ok\":true,\"status\":\"busy\",\"progress\":{}}}",
            thinking_progress_json(progress)
        ),
        ThinkingStatus::Done(ThinkingDone::Hint(info)) => format!(
            "{{\"ok\":true,\"status\":\"done\",\"kind\":\"hint\",\"hint\":{}}}",
            engine_move_json(info)
        ),
        ThinkingStatus::Done(ThinkingDone::EngineMove(state)) => format!(
            "{{\"ok\":true,\"status\":\"done\",\"kind\":\"engineMove\",\"state\":{}}}",
            state_json(state)
        ),
    }
}

/// A full [`StateSnapshot`] as `{"ok":true,...}`.
#[must_use]
pub(crate) fn state_json(s: &StateSnapshot) -> String {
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
    let external = s
        .external
        .as_ref()
        .map_or_else(|| "null".to_string(), external_json);

    format!(
        "{{\"ok\":true,\"hasGame\":true,\"ruleset\":{},\"pitsPerSide\":{},\"whitePits\":{},\
         \"blackPits\":{},\"whiteKazan\":{},\"blackKazan\":{},\"tuzdiks\":[{}],\"side\":{},\
         \"ply\":{},\"humanColor\":{},\"engineName\":{},\"rivalLabel\":{},\"rivalLevel\":{},\
         \"rivalFile\":{},\"rivalBook\":{},\"rivalHasTablebase\":{},\"tcLabel\":{},\
         \"totalStones\":{},\"legalMoves\":[{}],\
         \"terminal\":{},\"termination\":{},\"winner\":{},\"score\":[{},{}],\"history\":{},\
         \"lastEngineMove\":{},\"clockMs\":{},\"external\":{},\"thinking\":{},\"thinkingKind\":{}}}",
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
        json::string(&s.rival_level),
        json::opt_string(s.rival_file.as_deref()),
        json::opt_string(s.rival_book.as_deref()),
        s.rival_has_tablebase,
        json::string(&s.tc_label),
        s.total_stones,
        legal_moves.join(","),
        s.terminal,
        json::opt_string(s.termination.as_deref()),
        json::opt_string(s.winner.as_deref()),
        s.score.0,
        s.score.1,
        history,
        last_engine_move,
        clock_ms,
        external,
        s.thinking,
        json::opt_string(s.thinking_kind),
    )
}

/// A [`BoardSnapshot`] as its own JSON object: the midpoint the embedded
/// page's move animation settles into before animating the engine's reply,
/// if any (see [`move_result_json`]).
pub(crate) fn board_snapshot_json(b: &BoardSnapshot) -> String {
    let tuzdiks: Vec<String> = b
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
    format!(
        "{{\"whitePits\":{},\"blackPits\":{},\"whiteKazan\":{},\"blackKazan\":{},\"tuzdiks\":[{}]}}",
        json::u8_array(&b.white_pits),
        json::u8_array(&b.black_pits),
        b.white_kazan,
        b.black_kazan,
        tuzdiks.join(","),
    )
}

/// The response to `/api/move`: every field [`state_json`] already produces,
/// unchanged and at the same top level (so any existing consumer of a plain
/// state object keeps working), plus `afterHumanMove` -- the board right
/// after the human player's own move and before the engine's reply, `null` if no move
/// was actually applied (a clock timeout), and `humanGains` -- which pits
/// that move took stones from. The embedded page uses the midpoint to
/// animate the human player's own sowing, then the engine's, instead of jumping
/// straight from the pre-move board to the fully-resolved final one, and the
/// gains to mark the pits the stones left from.
#[must_use]
pub(crate) fn move_result_json(
    mid: Option<&BoardSnapshot>,
    human_gains: &[crate::gains::Gain],
    state: &StateSnapshot,
) -> String {
    let mid_json = mid.map_or_else(|| "null".to_string(), board_snapshot_json);
    let state_body = state_json(state);
    debug_assert!(
        state_body.starts_with('{'),
        "state_json always opens with '{{'"
    );
    format!(
        "{{\"afterHumanMove\":{mid_json},\"humanGains\":{},{}",
        gains_json(human_gains),
        &state_body[1..]
    )
}

/// A saved ordinary (non-external) game's path plus the (now game-less)
/// state that followed it, as `{"ok":true,"savedTkn":"...","state":{...}}`.
#[must_use]
pub(crate) fn save_game_json(path: &std::path::Path, state: &StateSnapshot) -> String {
    format!(
        "{{\"ok\":true,\"savedTkn\":{},\"state\":{}}}",
        json::string(&path.to_string_lossy()),
        state_json(state)
    )
}

/// A [`SavedExternalSession`] plus the (now game-less) state that followed
/// it, as
/// `{"ok":true,"savedMd":"...","savedTkn":"...","savedSession":"...","state":{...}}`.
#[must_use]
pub(crate) fn save_external_json(saved: &SavedExternalSession, state: &StateSnapshot) -> String {
    format!(
        "{{\"ok\":true,\"savedMd\":{},\"savedTkn\":{},\"savedSession\":{},\"state\":{}}}",
        json::string(&saved.md_path.to_string_lossy()),
        json::string(&saved.tkn_path.to_string_lossy()),
        json::string(&saved.session_path.to_string_lossy()),
        state_json(state)
    )
}

fn get<'a>(form: &'a HashMap<String, String>, key: &str) -> Result<&'a str, String> {
    form.get(key)
        .map(String::as_str)
        .ok_or_else(|| format!("missing parameter {key:?}"))
}

fn parse_color(s: &str) -> Result<Color, String> {
    match s {
        "white" => Ok(Color::White),
        "black" => Ok(Color::Black),
        other => Err(format!("unknown colour {other:?}, expected white/black")),
    }
}

fn parse_ms(s: &str, what: &str) -> Result<u64, String> {
    s.parse().map_err(|_| format!("invalid {what}: {s:?}"))
}

/// Parses the `tc`/`movetime_ms`/`base_ms`/`inc_ms` fields both `/api/new`
/// and `/api/resume` accept: `tc` is `movetime`, `clock`, or `none` (the web
/// form's "no limit" choice -- still needs `movetime_ms`, since the engine
/// always needs a per-move budget, see
/// [`crate::session::NewGameRequest::no_human_clock`]'s own doc comment).
/// Returns the resulting [`TimeControl`] plus whether `none` was chosen.
///
/// # Errors
///
/// A string error naming the first missing or malformed field.
fn parse_tc(form: &HashMap<String, String>) -> Result<(TimeControl, bool), String> {
    let tc_mode = get(form, "tc")?;
    let no_human_clock = tc_mode == "none";
    let tc = match tc_mode {
        "movetime" | "none" => TimeControl::MoveTime {
            per_move: Duration::from_millis(parse_ms(get(form, "movetime_ms")?, "movetime_ms")?),
            grace: TimeControl::DEFAULT_GRACE,
        },
        "clock" => TimeControl::Clock {
            base: Duration::from_millis(parse_ms(get(form, "base_ms")?, "base_ms")?),
            inc: Duration::from_millis(parse_ms(
                form.get("inc_ms").map_or("0", String::as_str),
                "inc_ms",
            )?),
            grace: TimeControl::DEFAULT_GRACE,
            white_manager: ClockManager::Trivial,
            black_manager: ClockManager::Trivial,
        },
        other => return Err(format!("unknown time control {other:?}")),
    };
    Ok((tc, no_human_clock))
}

/// Parses the `mode`/`color`/`rival`/`platform` fields shared by `/api/new`
/// and `/api/resume`: `mode` is `normal` (the default if absent) or
/// `external`, which also requires `rival` and `platform` (see
/// [`crate::session::ExternalMeta`]). Returns the resulting `human_color`
/// (the colour whose moves arrive over `/api/move`) and the
/// [`ExternalMeta`] to record, if any.
///
/// In `mode=external`, `color` means something different from `mode=normal`:
/// the colour the human player plays in the real, external game, not the colour whose
/// moves arrive over `/api/move` (that is the external rival's colour, the
/// opposite one, computed here so nobody has to invert it by hand at every
/// move -- exactly the trick this mode exists to remove).
///
/// Shared by [`parse_new_game_request`] and [`parse_resume_game_request`]
/// rather than duplicated between them, so a resumed external session is
/// validated exactly like a fresh one (`docs/history/fase-7.md`'s task for
/// this file).
///
/// # Errors
///
/// A string error naming the first missing or malformed field, or if `mode`
/// is neither `normal` nor `external`.
fn parse_mode_and_color(
    form: &HashMap<String, String>,
) -> Result<(Color, Option<ExternalMeta>), String> {
    let declared_color = parse_color(get(form, "color")?)?;
    let mode = form.get("mode").map_or("normal", String::as_str);
    match mode {
        "normal" => Ok((declared_color, None)),
        "external" => {
            let rival = get(form, "rival")?.to_string();
            let platform = get(form, "platform")?.to_string();
            Ok((
                declared_color.opponent(),
                Some(ExternalMeta {
                    rival,
                    platform,
                    human_color: declared_color,
                }),
            ))
        }
        other => Err(format!("unknown mode {other:?}, expected normal/external")),
    }
}

/// Parses `/api/new`'s form: `ruleset`, `color` (`white`/`black`), `level`
/// (`classic`/`nnue`/`net`/`net_tb`), `file` (optional), `long_file` (optional, `net`/`net_tb` only), `book` (optional),
/// `tc` (`movetime`, `clock` or `none`, see [`parse_tc`]), either
/// `movetime_ms` or (`base_ms`, `inc_ms`), and `mode`/`rival`/`platform` (see
/// [`parse_mode_and_color`]).
///
/// # Errors
///
/// A string error naming the first missing or malformed field.
pub(crate) fn parse_new_game_request(
    form: &HashMap<String, String>,
) -> Result<NewGameRequest, String> {
    let ruleset = get(form, "ruleset")?.to_string();
    let (human_color, external) = parse_mode_and_color(form)?;
    let level = RivalLevel::parse(get(form, "level")?)?;
    let file = form.get("file").filter(|s| !s.is_empty()).cloned();
    let book = form.get("book").filter(|s| !s.is_empty()).cloned();
    let long_file = form.get("long_file").filter(|s| !s.is_empty()).cloned();
    let (tc, no_human_clock) = parse_tc(form)?;

    Ok(NewGameRequest {
        ruleset,
        human_color,
        level,
        file,
        book,
        long_file,
        tc,
        no_human_clock,
        external,
    })
}

/// Parses `/api/resume`'s form: `tkn` (the saved game's own file stem,
/// required), plus everything a fresh game also needs -- `color`, `level`,
/// `file`, `long_file`, `book`, `tc`/`movetime_ms`/`base_ms`/`inc_ms` (see
/// [`parse_tc`]) and `mode`/`rival`/`platform` (see [`parse_mode_and_color`])
/// -- except `ruleset` (the saved file's own header decides that,
/// [`ResumeGameRequest`]'s own doc comment).
///
/// # Errors
///
/// A string error naming the first missing or malformed field.
pub(crate) fn parse_resume_game_request(
    form: &HashMap<String, String>,
) -> Result<ResumeGameRequest, String> {
    let tkn_stem = get(form, "tkn")?.to_string();
    let (human_color, external) = parse_mode_and_color(form)?;
    let level = RivalLevel::parse(get(form, "level")?)?;
    let file = form.get("file").filter(|s| !s.is_empty()).cloned();
    let book = form.get("book").filter(|s| !s.is_empty()).cloned();
    let long_file = form.get("long_file").filter(|s| !s.is_empty()).cloned();
    let (tc, no_human_clock) = parse_tc(form)?;

    Ok(ResumeGameRequest {
        tkn_stem,
        human_color,
        level,
        file,
        book,
        long_file,
        tc,
        no_human_clock,
        external,
    })
}

/// A [`BookViewSnapshot`] as `{"ok":true,...}`: what the opening book has to
/// say about one position.
///
/// `moves` lists **every legal move**, not only the recorded ones, because
/// "this move is legal and the book does not have it" is exactly the fact
/// the explorer exists to make visible. A move the book does not record has
/// `weight` and `value` both `null` -- not a zero
/// weight, which would read as a measured opinion, and not an invented one.
#[must_use]
pub(crate) fn book_view_json(v: &BookViewSnapshot) -> String {
    let moves: Vec<String> = v
        .moves
        .iter()
        .map(|m| {
            format!(
                "{{\"notation\":{},\"source\":{},\"declines\":{},\"weight\":{},\
                 \"value\":{}}}",
                json::string(&m.notation),
                m.source,
                m.declines,
                m.weight.map_or("null".to_string(), |w| w.to_string()),
                m.weight.map_or("null".to_string(), |w| format!(
                    "{:.4}",
                    f64::from(w) / tk_book::WEIGHT_SCALE
                )),
            )
        })
        .collect();
    let line: Vec<String> = v.line.iter().map(|m| json::string(m)).collect();
    format!(
        "{{\"ok\":true,\"book\":{},\"ruleset\":{},\"maxPly\":{},\"positions\":{},\
         \"entries\":{},\"line\":[{}],\"ply\":{},\"side\":{},\"inBook\":{},\
         \"recorded\":{},\"pitsPerSide\":{},\"board\":{},\"moves\":[{}]}}",
        json::string(&v.book),
        json::string(&v.ruleset),
        v.max_ply,
        v.positions,
        v.entries,
        line.join(","),
        v.ply,
        json::string(color_str(v.side)),
        v.in_book,
        v.recorded,
        v.pits_per_side,
        board_snapshot_json(&v.board),
        moves.join(","),
    )
}

/// Parses `/api/book`'s form: `book` (file stem, required) and `line` (the
/// moves played from the start, comma-separated notation, optional).
///
/// # Errors
///
/// A string error if `book` is missing.
pub(crate) fn parse_book_request(
    form: &HashMap<String, String>,
) -> Result<(String, Vec<String>), String> {
    let book = get(form, "book")?.to_string();
    let line = form
        .get("line")
        .map(|s| {
            s.split(',')
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    Ok((book, line))
}

/// Parses `/api/move`'s form: `source` (1-based pit number) and an optional
/// `decline` (any non-empty value other than `"false"`/`"0"` means "decline
/// the tuzdik").
///
/// # Errors
///
/// A string error if `source` is missing or not a small positive integer.
pub(crate) fn parse_move_request(form: &HashMap<String, String>) -> Result<(u8, bool), String> {
    let source: u8 = get(form, "source")?
        .parse()
        .map_err(|_| "'source' must be a pit number".to_string())?;
    let decline = matches!(form.get("decline").map(String::as_str), Some("true" | "1"));
    Ok((source, decline))
}

/// Parses `/api/move`'s optional `from_ply`: the ply the caller believed the
/// game was at when it chose this move. Also used, with the same meaning, by
/// `/api/engine-move`'s own `from_ply` (the ply `/api/move` just reported
/// after the human player's own move), since that request is guarded against a
/// duplicate the exact same way.
///
/// Optimistic concurrency control, and optional on purpose. The page now
/// animates the human player's sowing the instant he clicks, in parallel with the
/// request, which means a request and a board state are in flight at the
/// same time; and a `POST` that the browser retries under us at the socket
/// level would otherwise be played twice, leaving the screen one move behind
/// the truth with no way to notice. With `from_ply`, a move can only be
/// played against the position it was chosen for. A caller that does not
/// send it (an older page, `curl`) behaves exactly as before.
///
/// # Errors
///
/// A string error if `from_ply` is present but not a number.
pub(crate) fn parse_from_ply(form: &HashMap<String, String>) -> Result<Option<u16>, String> {
    match form.get("from_ply") {
        None => Ok(None),
        Some(raw) => raw
            .parse()
            .map(Some)
            .map_err(|_| "'from_ply' must be a number of plies".to_string()),
    }
}

/// Parses `/api/board`'s form: the `ply` (number of moves already played)
/// whose board the page wants to look back at.
///
/// # Errors
///
/// A string error if `ply` is missing or not a number.
pub(crate) fn parse_ply(form: &HashMap<String, String>) -> Result<usize, String> {
    get(form, "ply")?
        .parse()
        .map_err(|_| "'ply' must be a number of plies".to_string())
}

/// Parses `/api/external/save`'s form: `result`
/// (`win`/`loss`/`draw`/`unfinished`, see [`ExternalResult::parse`]) and an
/// optional free-text `name` for the archived files (defaults to `""`: a
/// blank name is valid here, see [`crate::session::Session::save_external`]).
///
/// # Errors
///
/// A string error if `result` is missing or not one of those four values.
pub(crate) fn parse_save_external_request(
    form: &HashMap<String, String>,
) -> Result<(ExternalResult, String), String> {
    let result = ExternalResult::parse(get(form, "result")?)?;
    let name = form.get("name").cloned().unwrap_or_default();
    Ok((result, name))
}

/// Parses `/api/save`'s form: a mandatory, non-blank free-text `name` for
/// the saved game (unlike `/api/external/save`'s own `name`, this one is
/// required: an ordinary game's file has nothing else identifying enough to
/// fall back to, see [`crate::session::Session::save_game`]).
///
/// # Errors
///
/// A string error if `name` is missing or blank.
pub(crate) fn parse_save_game_request(form: &HashMap<String, String>) -> Result<String, String> {
    let name = get(form, "name")?;
    if name.trim().is_empty() {
        return Err("a name is needed to save the game".to_string());
    }
    Ok(name.to_string())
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
                grace: TimeControl::DEFAULT_GRACE,
            }
        );
        assert!(!req.no_human_clock);
    }

    /// The "no limit" time control (`tc=none`) still needs `movetime_ms`
    /// (the engine's own per-move budget), but flags `no_human_clock` so the
    /// session never checks the human player's own clock -- see
    /// [`crate::session::NewGameRequest::no_human_clock`]'s own doc comment.
    #[test]
    fn parses_an_unlimited_new_game_request() {
        let req = parse_new_game_request(&form(&[
            ("ruleset", "kazakh"),
            ("color", "white"),
            ("level", "classic"),
            ("tc", "none"),
            ("movetime_ms", "1000"),
        ]))
        .unwrap();
        assert_eq!(
            req.tc,
            TimeControl::MoveTime {
                per_move: Duration::from_millis(1000),
                grace: TimeControl::DEFAULT_GRACE,
            }
        );
        assert!(req.no_human_clock);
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
                grace: TimeControl::DEFAULT_GRACE,
                white_manager: ClockManager::Trivial,
                black_manager: ClockManager::Trivial,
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
            error_json(&ApiError::new("bad-request", "bad \"thing\"")),
            "{\"ok\":false,\"code\":\"bad-request\",\"error\":\"bad \\\"thing\\\"\"}"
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
            rival_level: String::new(),
            rival_file: None,
            rival_book: None,
            rival_has_tablebase: false,
            tc_label: String::new(),
            total_stones: 0,
            legal_moves: Vec::new(),
            terminal: false,
            termination: None,
            winner: None,
            score: (0, 0),
            history: Vec::new(),
            last_engine_move: None,
            clock_ms: None,
            external: None,
            thinking: false,
            thinking_kind: None,
        };
        assert_eq!(state_json(&s), "{\"ok\":true,\"hasGame\":false}");
    }

    #[test]
    fn parses_an_external_session_request_and_inverts_the_manual_colour() {
        let req = parse_new_game_request(&form(&[
            ("ruleset", "kazakh"),
            ("color", "white"),
            ("level", "classic"),
            ("tc", "movetime"),
            ("movetime_ms", "200"),
            ("mode", "external"),
            ("rival", "Rival engine"),
            ("platform", "Android"),
        ]))
        .unwrap();
        // The human player declared White as his own online colour, so the manual-entry
        // colour (the rival's) must be the opposite one.
        assert_eq!(req.human_color, Color::Black);
        let external = req.external.expect("external metadata");
        assert_eq!(external.human_color, Color::White);
        assert_eq!(external.rival, "Rival engine");
        assert_eq!(external.platform, "Android");
    }

    #[test]
    fn external_session_requires_rival_and_platform() {
        let err = parse_new_game_request(&form(&[
            ("ruleset", "kazakh"),
            ("color", "white"),
            ("level", "classic"),
            ("tc", "movetime"),
            ("movetime_ms", "200"),
            ("mode", "external"),
        ]))
        .unwrap_err();
        assert!(err.contains("rival"), "{err}");
    }

    #[test]
    fn long_file_is_parsed_when_present_and_empty_means_none() {
        let base = [
            ("ruleset", "kazakh"),
            ("color", "white"),
            ("level", "net"),
            ("file", "a"),
            ("tc", "none"),
            ("movetime_ms", "500"),
        ];
        let without = parse_new_game_request(&form(&base)).unwrap();
        assert_eq!(without.long_file, None);
        let mut with = base.to_vec();
        with.push(("long_file", "b"));
        assert_eq!(
            parse_new_game_request(&form(&with))
                .unwrap()
                .long_file
                .as_deref(),
            Some("b")
        );
        with.pop();
        with.push(("long_file", ""));
        assert_eq!(
            parse_new_game_request(&form(&with)).unwrap().long_file,
            None
        );

        let resume = parse_resume_game_request(&form(&[
            ("tkn", "g"),
            ("color", "white"),
            ("level", "net"),
            ("long_file", "b"),
            ("tc", "none"),
            ("movetime_ms", "500"),
        ]))
        .unwrap();
        assert_eq!(resume.long_file.as_deref(), Some("b"));
    }

    #[test]
    fn parses_a_resume_game_request() {
        let req = parse_resume_game_request(&form(&[
            ("tkn", "2026-09-18_vs-hard-bot"),
            ("color", "white"),
            ("level", "classic"),
            ("tc", "none"),
            ("movetime_ms", "500"),
        ]))
        .unwrap();
        assert_eq!(req.tkn_stem, "2026-09-18_vs-hard-bot");
        assert_eq!(req.human_color, Color::White);
        assert!(matches!(req.level, RivalLevel::Classic));
        assert!(req.no_human_clock);
        assert!(req.external.is_none(), "mode defaults to normal");
    }

    /// The whole point of this task: resuming also accepts `mode=external`,
    /// validated and inverted exactly like `/api/new` does
    /// ([`parse_mode_and_color`]).
    #[test]
    fn parses_a_resume_game_request_in_external_mode() {
        let req = parse_resume_game_request(&form(&[
            ("tkn", "2026-09-18_vs-hard-bot"),
            ("color", "black"),
            ("level", "classic"),
            ("tc", "none"),
            ("movetime_ms", "500"),
            ("mode", "external"),
            ("rival", "hard bot"),
            ("platform", "app Togyz Qumalaq"),
        ]))
        .unwrap();
        // The human player declared Black as his own online colour, so the manual-entry
        // colour (the rival's) must be the opposite one, exactly like
        // starting a fresh external session.
        assert_eq!(req.human_color, Color::White);
        let external = req.external.expect("external metadata");
        assert_eq!(external.human_color, Color::Black);
        assert_eq!(external.rival, "hard bot");
        assert_eq!(external.platform, "app Togyz Qumalaq");
    }

    #[test]
    fn resume_game_request_requires_the_tkn_stem() {
        let err = parse_resume_game_request(&form(&[
            ("color", "white"),
            ("level", "classic"),
            ("tc", "none"),
            ("movetime_ms", "500"),
        ]))
        .unwrap_err();
        assert!(err.contains("tkn"), "{err}");
    }

    #[test]
    fn parses_a_save_external_result_and_defaults_the_name_to_blank() {
        let (result, name) = parse_save_external_request(&form(&[("result", "win")])).unwrap();
        assert!(matches!(result, ExternalResult::HumanWin));
        assert_eq!(name, "");
        assert!(parse_save_external_request(&form(&[("result", "bogus")])).is_err());
    }

    #[test]
    fn parses_a_save_external_request_with_a_name() {
        let (result, name) =
            parse_save_external_request(&form(&[("result", "draw"), ("name", "my session")]))
                .unwrap();
        assert!(matches!(result, ExternalResult::Draw));
        assert_eq!(name, "my session");
    }

    #[test]
    fn parses_a_save_game_request() {
        assert_eq!(
            parse_save_game_request(&form(&[("name", "my good game")])).unwrap(),
            "my good game"
        );
    }

    #[test]
    fn rejects_a_blank_or_missing_save_game_name() {
        assert!(parse_save_game_request(&form(&[])).is_err());
        assert!(parse_save_game_request(&form(&[("name", "   ")])).is_err());
    }
}
