//! The companion file archived next to an external anchor session's own
//! `.tkn` (and `.md`) under `experiments/results/manual/`
//! (`Session::save_external`, `<stem>.session.json`): who the human player was actually
//! relaying moves for, on which platform, and which colour he played there.
//!
//! Deliberately its own file, never headers inside the `.tkn`: a `.tkn` is
//! the game's own standard notation and nothing else, shared with every
//! other tool that reads or writes it (`tk-tools tkn check`, `tk-engine`,
//! the human player's own archive); the mode of one particular session, its rival and
//! its platform are a fact about *this application*, not about the game, so
//! they do not belong inside a format other tools have to keep parsing
//! (`docs/history/fase-7.md`'s addendum for this task, reversing an earlier
//! version of it that did put them there). The precedent for a companion
//! file next to a saved game is not new here either:
//! [`crate::session::Session::save_external`] already writes a `.md` report
//! beside every archived session's own `.tkn`.
//!
//! A tiny, fixed-shape JSON object of exactly three string fields -- not a
//! general JSON value type, matching `crate::json`'s own choice not to add a
//! JSON crate for this binary's HTTP responses, extended here to a reader
//! for the one shape this file ever needs.

use std::path::{Path, PathBuf};

use tk_core::Color;

/// One archived external session's own metadata: [`crate::session::
/// ExternalMeta`] in every way that matters, kept as its own small type
/// rather than a reuse so this module does not have to depend on
/// `crate::session` for a single struct (the same trivial-duplication call
/// `crate::discovery`'s own `ruleset_name_of` makes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SessionMeta {
    /// Free-text name of the external rival.
    pub rival: String,
    /// Free-text description of where the game was played.
    pub platform: String,
    /// The colour the human player played in the real, external game.
    pub human_color: Color,
}

/// The companion path for a saved game's own file stem `stem` under `dir`
/// (`experiments/results/manual/`, normally): `<stem>.session.json`.
#[must_use]
pub(crate) fn path_for(dir: &Path, stem: &str) -> PathBuf {
    dir.join(format!("{stem}.session.json"))
}

/// Writes `meta` as `stem`'s own companion file under `dir`, overwriting any
/// existing one for the same stem (there should never be one: every stem
/// under `experiments/results/manual/` is already unique,
/// `crate::session::unique_shared_base`).
///
/// # Errors
///
/// A string error if the file cannot be written.
pub(crate) fn write(dir: &Path, stem: &str, meta: &SessionMeta) -> Result<(), String> {
    let text = format!(
        "{{\"rival\":{},\"platform\":{},\"humanColor\":{}}}\n",
        crate::json::string(&meta.rival),
        crate::json::string(&meta.platform),
        crate::json::string(color_token(meta.human_color)),
    );
    let path = path_for(dir, stem);
    std::fs::write(&path, text).map_err(|e| format!("no se pudo escribir {}: {e}", path.display()))
}

/// Reads `stem`'s own companion file under `dir`, if it exists and parses.
///
/// `None` for a missing file -- the ordinary case: a saved game that was
/// never an external session, or one archived before this companion file
/// existed, the human player's own real archived session among them -- or for one that
/// exists but does not parse (treated the same as missing, never an error:
/// [`crate::discovery::ExternalHint`]'s own fallback covers both alike).
#[must_use]
pub(crate) fn read(dir: &Path, stem: &str) -> Option<SessionMeta> {
    let path = path_for(dir, stem);
    let text = std::fs::read_to_string(&path).ok()?;
    parse(&text)
}

fn color_token(c: Color) -> &'static str {
    match c {
        Color::White => "white",
        Color::Black => "black",
    }
}

fn parse(text: &str) -> Option<SessionMeta> {
    let rival = extract_string(text, "rival")?;
    let platform = extract_string(text, "platform")?;
    let human_color = match extract_string(text, "humanColor")?.as_str() {
        "white" => Color::White,
        "black" => Color::Black,
        _ => return None,
    };
    Some(SessionMeta {
        rival,
        platform,
        human_color,
    })
}

/// Finds `"key":"..."` in `text` and returns the unescaped string value, the
/// exact inverse of `crate::json::string`'s own escaping. Not a general JSON
/// parser (this module only ever reads what [`write`](fn@write) itself produced), just
/// enough to round-trip it: quotes, backslashes, the three whitespace
/// escapes and `\uXXXX` are all `crate::json::escape` ever writes, so that is
/// all this undoes.
fn extract_string(text: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\":\"");
    let start = text.find(&needle)? + needle.len();
    let mut out = String::new();
    let mut chars = text[start..].chars();
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    if hex.len() != 4 {
                        return None;
                    }
                    let code = u32::from_str_radix(&hex, 16).ok()?;
                    out.push(char::from_u32(code)?);
                }
                _ => return None,
            },
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tk-play-session-meta-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn round_trips_through_write_and_read() {
        let dir = temp_dir("roundtrip");
        let meta = SessionMeta {
            rival: "hard bot".to_string(),
            platform: "app Togyz Qumalaq".to_string(),
            human_color: Color::White,
        };
        write(&dir, "my-session", &meta).unwrap();
        assert_eq!(read(&dir, "my-session"), Some(meta));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn round_trips_quotes_and_backslashes_in_free_text() {
        let dir = temp_dir("escaping");
        let meta = SessionMeta {
            rival: "el \"motor\" de Shambayev \\ v2".to_string(),
            platform: "línea 1\nlínea 2".to_string(),
            human_color: Color::Black,
        };
        write(&dir, "tricky", &meta).unwrap();
        assert_eq!(read(&dir, "tricky"), Some(meta));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reading_a_missing_companion_is_none_not_an_error() {
        let dir = temp_dir("missing");
        assert_eq!(read(&dir, "does-not-exist"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reading_a_malformed_companion_is_none_not_an_error() {
        let dir = temp_dir("malformed");
        std::fs::write(path_for(&dir, "broken"), b"not json at all").unwrap();
        assert_eq!(read(&dir, "broken"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The real, versioned companion file for the external anchor session
    /// against TogyzQumalaq Pro (`experiments/results/manual/`) parses in
    /// full under the current, `"humanColor"`-only format: it was migrated
    /// from the old `"gonzaColor"` key with no reader-side fallback kept for
    /// the old one (a deliberate project decision, not an oversight).
    #[test]
    fn reads_the_real_archived_external_session_companion_file() {
        let manual_dir =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../experiments/results/manual");
        let meta = read(&manual_dir, "2026-09-18_vs-togyzqumalaq-pro")
            .expect("the versioned companion file should parse under the current format");
        assert_eq!(meta.rival, "hard bot");
        assert_eq!(meta.platform, "TogyzQumalaq Pro");
        assert_eq!(meta.human_color, Color::White);
    }
}
