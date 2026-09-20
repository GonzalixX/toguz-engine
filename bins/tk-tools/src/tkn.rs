//! `tkn` subcommand: TKN (whole-game notation) utilities.

use std::path::PathBuf;

use tk_core::{Game, TknWriteOptions};

/// Parses `file` as TKN (possibly containing several games back to back,
/// `Game::from_tkn_all`), validating every move against the rule engine,
/// and reprints each game canonically. Exits with status 1 on any parse
/// error, reporting which game (1-based) failed.
pub(crate) fn run_check(file: &PathBuf, quiet: bool) {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("cannot read {}: {err}", file.display());
            std::process::exit(1);
        }
    };
    let games = match Game::from_tkn_all(&text) {
        Ok(games) => games,
        Err(err) => {
            eprintln!("game {}: invalid TKN: {err}", failing_game_index(&text));
            std::process::exit(1);
        }
    };
    for (i, game) in games.iter().enumerate() {
        if quiet {
            continue;
        }
        match game.to_tkn(&TknWriteOptions::default()) {
            Ok(reprinted) => print!("{reprinted}"),
            Err(err) => {
                eprintln!(
                    "game {}: parsed correctly but could not reprint it: {err}",
                    i + 1
                );
                std::process::exit(1);
            }
        }
    }
    eprintln!("{} games OK", games.len());
}

/// Splits `text` into per-game chunks using the same rule as
/// `Game::from_tkn_all` (a new game starts on a `[` line once movetext has
/// been seen), then returns the 1-based index of the first chunk that does
/// not parse on its own. Used only to enrich the error message, since
/// `Game::from_tkn_all` itself does not report which game failed.
fn failing_game_index(text: &str) -> usize {
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut seen_movetext = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && seen_movetext {
            chunks.push(std::mem::take(&mut current));
            seen_movetext = false;
        }
        if !trimmed.is_empty() && !trimmed.starts_with('[') {
            seen_movetext = true;
        }
        current.push_str(line);
        current.push('\n');
    }
    if !current.trim().is_empty() {
        chunks.push(current);
    }
    chunks
        .iter()
        .position(|chunk| Game::from_tkn(chunk).is_err())
        .map_or(chunks.len(), |i| i + 1)
}
