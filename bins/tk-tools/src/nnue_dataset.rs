//! `nnue-dataset` subcommand (Fase 4, Paso 1, ADR 0015 D1): self-play with
//! `ab-classic`, positions sampled from the resulting games and labelled with
//! an independent fixed-depth search, the game's real final result, and an
//! optional tablebase exact value, encoded ([`tk_nnue::encoding::encode`])
//! and written as a [`tk_formats::nnue_dataset`] file.
//!
//! Mirrors the style of the Fase 2 `dataset` subcommand
//! (`bins/tk-tools/src/main.rs`, `run_dataset`/`build_dataset_rows`/
//! `dataset_rows_for_game`): one rayon task per game, one [`Searcher`] built
//! once per game (not per sampled position), and the same
//! validate-then-`std::process::exit(2)` pattern for CLI arguments -- done by
//! the caller in `main.rs`, not here.

use std::path::Path;

use rayon::prelude::*;

use tk_core::{Budget, Color, Game, Move, Position, Ruleset};
use tk_eval::Weights;
use tk_search::{Options as SearchOptions, Searcher};

/// Runs the `nnue-dataset` subcommand end to end: self-play `games` pairs
/// under `rs`, sample and label positions, and write the resulting records
/// to `out`. Prints a one-line summary to stdout on success; on a write
/// error, prints to stderr and exits the process with status 1.
#[allow(clippy::too_many_arguments)]
pub fn run(
    rs: &Ruleset,
    games: usize,
    opening_plies: usize,
    seed: u64,
    play_depth: u8,
    label_depth: u8,
    skip_plies: u32,
    every: u32,
    hash: usize,
    tablebase: Option<&Path>,
    threads: Option<usize>,
    out: &Path,
) {
    // The four rule sets `Ruleset::by_name` ever returns all have a tag; a
    // `None` here would be a programming error (a caller passing a ruleset
    // built some other way), not a user mistake to report gracefully.
    let tag = tk_formats::nnue_dataset::RulesetTag::of(rs)
        .expect("ruleset con nombre siempre tiene tag (Ruleset::by_name)");

    let openings = tk_arena::openings::random_openings(rs, opening_plies, games, seed);

    let per_opening = |(index, opening): (usize, &Vec<Move>)| {
        records_for_opening(
            rs,
            opening,
            index,
            seed,
            play_depth,
            label_depth,
            skip_plies,
            every,
            hash,
            tablebase,
        )
    };

    let nested: Vec<Vec<tk_formats::nnue_dataset::Record>> = match threads {
        Some(n) => {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(n.max(1))
                .build()
                .unwrap_or_else(|err| {
                    eprintln!("cannot build a {n}-thread pool: {err}");
                    std::process::exit(1);
                });
            pool.install(|| openings.par_iter().enumerate().map(per_opening).collect())
        }
        None => openings.par_iter().enumerate().map(per_opening).collect(),
    };
    let records: Vec<tk_formats::nnue_dataset::Record> = nested.into_iter().flatten().collect();
    let n_games = openings.len();
    let n_records = records.len();

    if let Err(err) = tk_formats::nnue_dataset::write_dataset(out, tag, &records) {
        eprintln!("cannot write {}: {err}", out.display());
        std::process::exit(1);
    }
    println!(
        "{n_games} partida(s), {n_records} posición(es) etiquetada(s) escritas en {}",
        out.display()
    );
}

/// Plays one self-play game from `opening` and returns every sampled,
/// labelled [`tk_formats::nnue_dataset::Record`] from it, in ply order.
///
/// Returns no records at all if the opening turns out to be illegal (should
/// not happen coming from [`tk_arena::openings::random_openings`]), if
/// either agent specification fails to build, or if the game ended in a
/// forfeit or has no game-theoretic outcome -- none of these carry a
/// `game_result` label meaningfully tied to how the position was actually
/// played.
#[allow(clippy::too_many_arguments)]
fn records_for_opening(
    rs: &Ruleset,
    opening: &[Move],
    index: usize,
    seed: u64,
    play_depth: u8,
    label_depth: u8,
    skip_plies: u32,
    every: u32,
    hash: usize,
    tablebase: Option<&Path>,
) -> Vec<tk_formats::nnue_dataset::Record> {
    let Ok(agent_spec) = tk_agents::AgentSpec::parse(&format!("ab:depth={play_depth},hash={hash}"))
    else {
        return Vec::new();
    };
    let white_seed = seed.wrapping_add(index as u64 * 2);
    let black_seed = seed.wrapping_add(index as u64 * 2 + 1);
    let Ok(mut white) = tk_agents::build(&agent_spec, white_seed) else {
        return Vec::new();
    };
    let Ok(mut black) = tk_agents::build(&agent_spec, black_seed) else {
        return Vec::new();
    };

    let setup = tk_arena::referee::GameSetup {
        rs: *rs,
        opening,
        // The `ab` agent above already stops at `play_depth`, so the time
        // control given here never actually bounds anything (roadmap §5:
        // `TimeControl::Unlimited` no longer exists, and this is not really
        // an unlimited search anyway).
        tc: tk_arena::referee::TimeControl::Depth(play_depth),
        headers: Vec::new(),
    };
    let Ok(record) = tk_arena::referee::play_game(&setup, white.as_mut(), black.as_mut()) else {
        return Vec::new();
    };
    if record.forfeit.is_some() {
        return Vec::new();
    }
    let Some(outcome) = record.game.outcome() else {
        return Vec::new();
    };
    let margin_from_white = outcome.margin();

    let opts = SearchOptions {
        hash_mb: hash,
        ..SearchOptions::default()
    };
    let mut label_searcher = Searcher::new(Weights::default(), opts);
    let mut probe = tablebase.map(tk_tablebase::Probe::new);

    let moves = record.game.moves();
    // Replayed as a `Game`, not a bare `Position`, so a position the real
    // game ended on by threefold repetition (ADR 0023) is correctly skipped
    // below and `label_position`'s search sees the same key history the
    // position actually had.
    let mut replay = Game::from_position(*rs, Position::initial(rs));
    let mut rows = Vec::new();
    let mut sample_index: u32 = 0;
    for step in 0..=moves.len() {
        let pos = *replay.position();
        if u32::from(pos.ply()) >= skip_plies && replay.outcome().is_none() {
            if sample_index.is_multiple_of(every) {
                if let Some(rec) = label_position(
                    &pos,
                    replay.history(),
                    rs,
                    &mut label_searcher,
                    label_depth,
                    margin_from_white,
                    probe.as_mut(),
                ) {
                    rows.push(rec);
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

/// Labels one sampled, non-terminal position: a fixed-depth search score, the
/// game's real result (both relative to `pos.side()`, `docs/nnue-encoding.md`
/// §Canonicalización), and an exact tablebase margin when `probe` covers
/// `pos`. Returns `None` only if `pos` has no legal move (defensive:
/// [`records_for_opening`] only samples positions that are not terminal, so
/// this should not happen -- same defensive check as `main.rs`'s
/// `sample_position`).
#[allow(clippy::too_many_arguments)]
fn label_position(
    pos: &Position,
    history: &[u64],
    rs: &Ruleset,
    searcher: &mut Searcher,
    depth: u8,
    margin_from_white: i16,
    probe: Option<&mut tk_tablebase::Probe>,
) -> Option<tk_formats::nnue_dataset::Record> {
    if pos.legal_move_list(rs).is_empty() {
        return None;
    }
    let report = searcher.search(pos, rs, history, Budget::depth(depth), &mut |_| {});
    let eval_score = report.score.stones().round() as i16;

    let game_result = if pos.side() == Color::White {
        margin_from_white
    } else {
        -margin_from_white
    };

    let tablebase_value = probe
        .and_then(|p| p.probe(rs, pos))
        .map(|score| score.stones().round() as i16);

    let input = tk_nnue::encoding::encode(rs, pos);

    Some(tk_formats::nnue_dataset::Record {
        input,
        eval_score,
        game_result,
        tablebase_value,
    })
}
