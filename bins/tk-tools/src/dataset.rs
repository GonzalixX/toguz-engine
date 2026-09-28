//! `dataset` subcommand (Fase 2, Paso 9b, `docs/history/fase-2.md`): samples
//! non-terminal, post-opening positions from real games, runs a short
//! fixed-depth search on each and writes one CSV row per sample with the
//! search score, the static evaluation of the PV leaf, its feature vector,
//! and the game's final result.

use std::path::{Path, PathBuf};

use rayon::prelude::*;

use tk_core::{Budget, Color, Game, Position, Ruleset, Winner};
use tk_eval::{Weights, FEATURE_NAMES, N_FEATURES};
use tk_search::{Options as SearchOptions, Searcher};

/// One row of the Texel/SPSA training dataset `tk-tools dataset` writes
/// (Fase 2, Paso 9b).
struct DatasetRow {
    /// `"<file-stem>#<0-based game index in that file>"`.
    game: String,
    /// Ply of the PV leaf this row describes.
    ply: u16,
    /// Game result from the leaf's side-to-move point of view: `1.0` a win,
    /// `0.0` a loss, `0.5` a draw.
    result: f64,
    /// `search_score`, converted to the leaf's point of view.
    margin: i32,
    /// [`tk_eval::evaluate`] of the leaf, computed independently of `margin`.
    static_eval: i32,
    /// Root score of the short search, from the point of view of the side to
    /// move at the sampled (root) position, not the leaf.
    search_score: i32,
    /// [`tk_eval::features`] of the leaf, in [`FEATURE_NAMES`] order.
    features: [i32; N_FEATURES],
}

/// Reads every `--weights` YAML file, or [`Weights::default`] if none was
/// given.
fn load_weights(path: Option<&Path>) -> Result<Weights, String> {
    match path {
        Some(path) => {
            let text = std::fs::read_to_string(path)
                .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
            Weights::from_yaml(&text)
                .map_err(|err| format!("{}: invalid weights: {err}", path.display()))
        }
        None => Ok(Weights::default()),
    }
}

/// Loads every `.tkn` file in `paths`, checks every game was played under
/// `rs`, and returns `(id, game)` pairs in file order, each file's games in
/// the order they appear in it. `id` is `"<file-stem>#<0-based index>"`.
///
/// Exits the process on any read, parse or ruleset-mismatch error, since
/// there is no sensible partial result to return to the caller.
fn load_dataset_games(rs: &Ruleset, ruleset_name: &str, paths: &[PathBuf]) -> Vec<(String, Game)> {
    let mut games = Vec::new();
    for path in paths {
        let text = std::fs::read_to_string(path).unwrap_or_else(|err| {
            eprintln!("cannot read {}: {err}", path.display());
            std::process::exit(1);
        });
        let parsed = Game::from_tkn_all(&text).unwrap_or_else(|err| {
            eprintln!("{}: invalid TKN: {err}", path.display());
            std::process::exit(1);
        });
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("game")
            .to_string();
        for (i, game) in parsed.into_iter().enumerate() {
            if game.ruleset() != rs {
                eprintln!(
                    "{}: game {i} was played under a different ruleset than --ruleset {ruleset_name}",
                    path.display()
                );
                std::process::exit(1);
            }
            games.push((format!("{stem}#{i}"), game));
        }
    }
    games
}

/// Runs a short fixed-depth search on `pos` (non-terminal), walks its PV to
/// the leaf, and turns that into one [`DatasetRow`], or `None` if `pos` has
/// no legal move (defensive: [`dataset_rows_for_game`] only hands out
/// positions reached by playing an actually-legal move, so this should not
/// happen) or if the PV leaf is itself terminal.
///
/// The leaf can be terminal: the PV may run into the end of the game before
/// exhausting `depth`. When that happens the sample is dropped rather than
/// kept: [`tk_eval::evaluate`] is not a meaningful static evaluation of a
/// terminal position (the search itself uses [`tk_eval::terminal_score`]
/// there instead, `crates/tk-search/src/search.rs`), so `static_eval` would
/// silently stop matching `margin` for exactly the highest-margin, most
/// decisive rows -- the ones Texel tuning weighs the most.
#[allow(clippy::too_many_arguments)]
fn sample_position(
    id: &str,
    pos: &Position,
    history: &[u64],
    rs: &Ruleset,
    weights: &Weights,
    searcher: &mut Searcher,
    depth: u8,
    winner: Winner,
) -> Option<DatasetRow> {
    if pos.legal_move_list(rs).is_empty() {
        return None;
    }
    let report = searcher.search(pos, rs, history, Budget::depth(depth), &mut |_| {});
    let search_score = i32::from(report.score.0);

    let mut leaf = *pos;
    let mut applied: usize = 0;
    for &mv in &report.pv {
        if leaf.is_terminal(rs).is_some() {
            break;
        }
        leaf.make_move(rs, mv);
        applied += 1;
    }
    if leaf.is_terminal(rs).is_some() {
        return None;
    }

    let margin = if applied.is_multiple_of(2) {
        search_score
    } else {
        -search_score
    };
    let static_eval = i32::from(tk_eval::evaluate(&leaf, rs, weights).0);
    let result = match winner {
        Winner::Draw => 0.5,
        Winner::White => bool_to_f64(leaf.side() == Color::White),
        Winner::Black => bool_to_f64(leaf.side() == Color::Black),
    };

    Some(DatasetRow {
        game: id.to_string(),
        ply: leaf.ply(),
        result,
        margin,
        static_eval,
        search_score,
        features: tk_eval::features(&leaf, rs, weights).0,
    })
}

/// `true` widens to `1.0`, `false` to `0.0`: `f64::from(bool)` does not exist
/// in the standard library, so this is a tiny local stand-in used only by
/// [`sample_position`].
fn bool_to_f64(b: bool) -> f64 {
    if b {
        1.0
    } else {
        0.0
    }
}

/// The result label to train from for `game`, or `None` if it has none
/// trustworthy enough for training.
///
/// Accepts [`Game::outcome`] outright: a terminal position (threshold,
/// atsyrau, an empty board or `max_plies`, ADR 0005) always carries a real
/// winner decided by the rules. Failing that, it falls back to
/// [`Game::adjudication`], but only when its termination token is not one of
/// the three the arena's referee (`crates/tk-arena/src/referee.rs`,
/// `Forfeit::token`) uses for a forfeit rather than a played-out result:
/// `"illegal-move"`, `"timeout"`, `"crash"`. A game that ended that way was
/// not decided by the position on the board, so its sampled positions would
/// carry a `result` label unrelated to how they were actually played. Any
/// other adjudication token (including the generic `"adjudication"`
/// fallback `Game::from_tkn` and this file's own tests use, `docs/notation.md`)
/// is accepted.
fn dataset_winner(game: &Game) -> Option<Winner> {
    if let Some(outcome) = game.outcome() {
        return Some(outcome.winner);
    }
    let (winner, token) = game.adjudication()?;
    if matches!(token, "illegal-move" | "timeout" | "crash") {
        None
    } else {
        Some(winner)
    }
}

/// Every sampled row of one game: replays `game`'s moves from its start,
/// skipping the first `skip_plies` plies, and samples one out of every
/// `every` eligible (non-terminal) positions -- including the final one,
/// which counts as a position of the game like any other.
///
/// Returns no rows at all if `game` has no known result trustworthy enough
/// to train a `result` label from -- see [`dataset_winner`] -- whether
/// because it is neither terminal nor adjudicated, or because it was only
/// decided by a forfeit.
#[allow(clippy::too_many_arguments)]
fn dataset_rows_for_game(
    id: &str,
    game: &Game,
    rs: &Ruleset,
    weights: &Weights,
    depth: u8,
    skip_plies: u32,
    every: u32,
    hash_mb: usize,
) -> Vec<DatasetRow> {
    let Some(winner) = dataset_winner(game) else {
        return Vec::new();
    };
    let moves = game.moves();
    let opts = SearchOptions {
        hash_mb,
        ..SearchOptions::default()
    };
    let mut searcher = Searcher::new(*weights, opts);

    let mut rows = Vec::new();
    // Replayed as a `Game`, not a bare `Position`, so a position the real
    // game ended on by threefold repetition (ADR 0023) is correctly skipped
    // below (`Position::is_terminal` alone would miss it, ADR 0003), and so
    // `sample_position`'s search sees the same key history the position
    // actually had.
    let mut replay = Game::from_position(*rs, *game.start());
    let mut sample_index: u32 = 0;
    for step in 0..=moves.len() {
        let pos = *replay.position();
        if u32::from(pos.ply()) >= skip_plies && replay.outcome().is_none() {
            if sample_index.is_multiple_of(every) {
                if let Some(row) = sample_position(
                    id,
                    &pos,
                    replay.history(),
                    rs,
                    weights,
                    &mut searcher,
                    depth,
                    winner,
                ) {
                    rows.push(row);
                }
            }
            sample_index += 1;
        }
        if step < moves.len() {
            let _ = replay.play(moves[step]);
        }
    }
    rows
}

/// Builds every [`DatasetRow`] for `games`, one game per rayon task,
/// preserving `games`' order in the output (rows of one game stay
/// contiguous and in sampling order). `threads`, if given, runs the games on
/// a dedicated pool of that size instead of the global rayon pool.
#[allow(clippy::too_many_arguments)]
fn build_dataset_rows(
    games: &[(String, Game)],
    rs: &Ruleset,
    weights: &Weights,
    depth: u8,
    skip_plies: u32,
    every: u32,
    hash_mb: usize,
    threads: Option<usize>,
) -> Vec<DatasetRow> {
    let per_game = |item: &(String, Game)| {
        dataset_rows_for_game(
            &item.0, &item.1, rs, weights, depth, skip_plies, every, hash_mb,
        )
    };
    let nested: Vec<Vec<DatasetRow>> = match threads {
        Some(n) => {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(n.max(1))
                .build()
                .unwrap_or_else(|err| {
                    eprintln!("cannot build a {n}-thread pool: {err}");
                    std::process::exit(1);
                });
            pool.install(|| games.par_iter().map(per_game).collect())
        }
        None => games.par_iter().map(per_game).collect(),
    };
    nested.into_iter().flatten().collect()
}

/// Escapes `s` for embedding as one CSV field (RFC 4180: quote and double up
/// `"` whenever the field contains a comma, a quote or a newline).
fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Writes `rows` as CSV to `out`: header `game,ply,result,margin,static_eval,
/// search_score,<FEATURE_NAMES...>`, then one line per row.
fn write_dataset_csv(rows: &[DatasetRow], out: &Path) -> std::io::Result<()> {
    let mut text = String::new();
    text.push_str("game,ply,result,margin,static_eval,search_score");
    for name in FEATURE_NAMES {
        text.push(',');
        text.push_str(name);
    }
    text.push('\n');
    for row in rows {
        text.push_str(&csv_escape(&row.game));
        text.push(',');
        text.push_str(&row.ply.to_string());
        text.push(',');
        text.push_str(&format!("{:.1}", row.result));
        text.push(',');
        text.push_str(&row.margin.to_string());
        text.push(',');
        text.push_str(&row.static_eval.to_string());
        text.push(',');
        text.push_str(&row.search_score.to_string());
        for f in row.features {
            text.push(',');
            text.push_str(&f.to_string());
        }
        text.push('\n');
    }
    std::fs::write(out, text)
}

/// Runs the `dataset` subcommand end to end: load, sample and search, write
/// the CSV, print a one-line summary.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run(
    rs: &Ruleset,
    ruleset_name: &str,
    tkn_paths: &[PathBuf],
    out: &Path,
    weights_path: Option<&Path>,
    depth: u8,
    skip_plies: u32,
    every: u32,
    hash: usize,
    threads: Option<usize>,
) {
    if every == 0 {
        eprintln!("--every must be at least 1");
        std::process::exit(2);
    }
    if depth == 0 {
        eprintln!("--depth must be at least 1");
        std::process::exit(2);
    }
    let weights = load_weights(weights_path).unwrap_or_else(|err| {
        eprintln!("{err}");
        std::process::exit(1);
    });

    let games = load_dataset_games(rs, ruleset_name, tkn_paths);
    let n_games = games.len();
    let rows = build_dataset_rows(
        &games, rs, &weights, depth, skip_plies, every, hash, threads,
    );
    let n_rows = rows.len();

    if let Err(err) = write_dataset_csv(&rows, out) {
        eprintln!("cannot write {}: {err}", out.display());
        std::process::exit(1);
    }
    println!(
        "{n_games} game(s), {n_rows} row(s) written to {}",
        out.display()
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_core::{MoveList, TknWriteOptions};

    /// Plays up to `plies` legal moves from the initial position of `rs`,
    /// picking each with a tiny deterministic LCG seeded by `seed` (no `rand`
    /// dependency needed just for a test fixture), stopping early if the game
    /// ends on its own. Adjudicates to `winner` if it does not end on its
    /// own, so [`Game::winner`] is always defined -- exactly what
    /// `tk-tools dataset` needs to produce a `result` label.
    fn play_short_game(rs: &Ruleset, seed: u64, plies: usize, winner: Winner) -> Game {
        let mut game = Game::new(*rs);
        game.set_header("Event", "tk-tools dataset test");
        game.set_header("White", "a");
        game.set_header("Black", "b");

        let mut state = seed;
        let mut moves = MoveList::new();
        for _ in 0..plies {
            if game.position().is_terminal(rs).is_some() {
                break;
            }
            game.position().legal_moves(rs, &mut moves);
            if moves.is_empty() {
                break;
            }
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let idx = ((state >> 33) as usize) % moves.len();
            game.play(moves[idx])
                .expect("legal_moves only returns legal moves");
        }
        if game.outcome().is_none() {
            game.set_adjudication(winner, "adjudication");
        }
        game
    }

    /// End-to-end check of the `dataset` subcommand's core logic (Fase 2,
    /// Paso 9b), without spawning the compiled binary: builds two short
    /// games entirely through `Game`/`MoveList` and round-trips them through
    /// TKN (write with [`Game::to_tkn`], read back with
    /// [`Game::from_tkn_all`]) exactly as `tk-tools dataset` would read a
    /// real corpus file, then runs [`build_dataset_rows`] and
    /// [`write_dataset_csv`] and inspects the CSV they produce.
    #[test]
    fn dataset_csv_has_matching_margin_and_static_eval() {
        let rs = Ruleset::kazakh();
        let a = play_short_game(&rs, 1, 14, Winner::White);
        let b = play_short_game(&rs, 2, 16, Winner::Black);

        let mut text = a
            .to_tkn(&TknWriteOptions::default())
            .expect("game a must write as TKN");
        text.push('\n');
        text.push_str(
            &b.to_tkn(&TknWriteOptions::default())
                .expect("game b must write as TKN"),
        );

        let parsed = Game::from_tkn_all(&text).expect("the TKN just written must parse back");
        assert_eq!(parsed.len(), 2, "expected both games back");
        let games: Vec<(String, Game)> = parsed
            .into_iter()
            .enumerate()
            .map(|(i, g)| (format!("test#{i}"), g))
            .collect();

        let weights = Weights::default();
        // Depth 2 (even) never exercises `sample_position`'s PV-length
        // negation branch: with a two-ply PV, `applied` is always even, so
        // `margin` is `search_score` unnegated. Depth 3 (odd) forces
        // `applied` to be odd whenever the PV runs its full length, which it
        // does here (these games are far from over), exercising the other
        // branch too.
        for depth in [2u8, 3u8] {
            let rows = build_dataset_rows(&games, &rs, &weights, depth, 4, 1, 4, None);
            assert!(
                !rows.is_empty(),
                "expected at least one sampled row at depth {depth}"
            );

            let out = std::env::temp_dir().join(format!(
                "tk-tools-dataset-test-{}-{}-{depth}.csv",
                std::process::id(),
                line!()
            ));
            write_dataset_csv(&rows, &out).expect("must write the CSV");
            let csv = std::fs::read_to_string(&out).expect("must read the CSV back");
            let _ = std::fs::remove_file(&out);

            let mut lines = csv.lines();
            let header = lines.next().expect("the CSV must have a header line");
            let mut expected_header =
                String::from("game,ply,result,margin,static_eval,search_score");
            for name in FEATURE_NAMES {
                expected_header.push(',');
                expected_header.push_str(name);
            }
            assert_eq!(header, expected_header);

            let mut data_rows = 0;
            for line in lines {
                if line.is_empty() {
                    continue;
                }
                data_rows += 1;
                let fields: Vec<&str> = line.split(',').collect();
                assert_eq!(fields.len(), 6 + N_FEATURES, "wrong column count: {line}");
                let result: f64 = fields[2].parse().expect("result must be numeric");
                assert!(
                    result == 0.0 || result == 0.5 || result == 1.0,
                    "unexpected result {result} (line: {line})"
                );
                let margin: i32 = fields[3].parse().expect("margin must be numeric");
                let static_eval: i32 = fields[4].parse().expect("static_eval must be numeric");
                assert_eq!(
                    margin, static_eval,
                    "margin must equal static_eval by construction (line: {line})"
                );
            }
            assert!(
                data_rows > 0,
                "expected at least one data row in the CSV at depth {depth}"
            );
        }
    }

    /// Directly checks `sample_position`'s PV-length negation branch
    /// (Fase 2, Paso 9b hallazgo ALTO): with `depth = 1` from the initial
    /// position, the PV is exactly one ply, so `applied` is odd and `margin`
    /// must be the negation of `search_score`, not `search_score` itself.
    #[test]
    fn sample_position_negates_margin_for_an_odd_length_pv() {
        let rs = Ruleset::kazakh();
        let weights = Weights::default();
        let mut searcher = Searcher::new(weights, SearchOptions::default());
        let pos = Position::initial(&rs);

        let row = sample_position(
            "t#0",
            &pos,
            &[],
            &rs,
            &weights,
            &mut searcher,
            1,
            Winner::Draw,
        )
        .expect("the initial position has legal moves and is not terminal after one ply");

        assert_eq!(
            row.margin, -row.search_score,
            "a one-ply PV must negate the root's search score"
        );
    }

    /// A `Position` one move away from White reaching Bestemshi's win
    /// threshold (26 of 50 stones): playing White's fifth pit sows its one
    /// stone into Black's first pit (also holding one stone), making it even
    /// and capturing it, taking White's kazan from 24 to 26.
    fn one_move_from_a_bestemshi_win() -> Position {
        let rs = Ruleset::bestemshi();
        let white = [3, 3, 3, 3, 1];
        let black = [1, 3, 3, 3, 3];
        let mut pits = Vec::with_capacity(rs.total_pits());
        pits.extend_from_slice(&white);
        pits.extend_from_slice(&black);
        Position::from_parts(&rs, &pits, [24, 0], [0, 0], Color::White, 0)
    }

    /// Reproduces the critical finding of Fase 2, Paso 9b's review: a PV that
    /// reaches a terminal leaf must not turn into a `DatasetRow` at all,
    /// since `static_eval` (from [`tk_eval::evaluate`]) would not be a
    /// meaningful value for a terminal position. Uses
    /// [`one_move_from_a_bestemshi_win`] so any search of depth 1 or more
    /// finds the winning move as its whole PV and its leaf is terminal.
    #[test]
    fn dataset_rows_for_game_discards_a_pv_that_reaches_a_terminal_leaf() {
        let rs = Ruleset::bestemshi();
        let pos = one_move_from_a_bestemshi_win();
        assert!(
            pos.is_terminal(&rs).is_none(),
            "the root itself must not be terminal yet"
        );

        let mut game = Game::from_position(rs, pos);
        game.set_adjudication(Winner::White, "adjudication");

        let weights = Weights::default();
        let rows = dataset_rows_for_game("t#0", &game, &rs, &weights, 1, 0, 1, 4);
        assert!(
            rows.is_empty(),
            "a PV reaching a terminal leaf must be discarded, not turned into a row"
        );
    }
}
