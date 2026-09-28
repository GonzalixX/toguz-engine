//! `solve` subcommand (Fase 2, D9): a single iterative-deepening run in proof
//! mode, reporting as soon as a completed iteration evaluated no static leaf
//! (every line ended in a terminal position, so the root score is
//! game-theoretically exact).

use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

use tk_core::{Budget, Position, Ruleset, Score};
use tk_eval::Weights;
use tk_search::{Iteration, Options as SearchOptions, Searcher};

/// Solves `tkfen` (or the initial position of `rs` when absent) with a
/// single iterative-deepening run in proof mode, printing one line per
/// completed iteration and, when the search proves a value or exhausts its
/// budget, a final `solved:` / `unsolved:` line. Writes a JSON report to
/// `json` when given.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run(
    rs: &Ruleset,
    ruleset_name: &str,
    tkfen: Option<&str>,
    hash: usize,
    max_depth: u8,
    time_limit_secs: Option<u64>,
    json: Option<&Path>,
) {
    let root = match tkfen {
        Some(text) => match Position::from_tkfen(rs, text) {
            Ok(pos) => pos,
            Err(err) => {
                eprintln!("invalid TK-FEN: {err}");
                std::process::exit(1);
            }
        },
        None => Position::initial(rs),
    };
    if root.is_terminal(rs).is_some() {
        eprintln!("position is already terminal, nothing to solve");
        std::process::exit(1);
    }
    let tkfen_string = root.to_tkfen(rs);

    let opts = SearchOptions {
        hash_mb: hash,
        prove: true,
        extend_capture: 0,
        // Proof mode wants an exact score, not a fast approximate one: a
        // full window never re-searches because of a failed aspiration
        // guess (plan D9).
        aspiration: false,
        ..SearchOptions::default()
    };
    let mut searcher = Searcher::new(Weights::default(), opts);
    let stop = searcher.stop_flag();

    let mut solved_iter: Option<Iteration> = None;
    let mut last_iter: Option<Iteration> = None;
    let budget = Budget {
        depth: Some(max_depth),
        time: time_limit_secs.map(Duration::from_secs),
        nodes: None,
    };

    // No game history: `solve` analyses one standalone position, not a move
    // in an ongoing game (ADR 0023 D4's repetition heuristic needs none).
    let report = searcher.search(&root, rs, &[], budget, &mut |it: &Iteration| {
        print_solve_iteration(rs, &root, it);
        last_iter = Some(it.clone());
        if solved_iter.is_none() && it.depth >= 1 && it.evals == 0 {
            solved_iter = Some(it.clone());
            stop.store(true, Ordering::Relaxed);
        }
    });

    let pv_notation = pv_to_notation(rs, &root, &report.pv);

    let solved = solved_iter.is_some();
    let (value, depth, nodes, evals, time_ms) = match &solved_iter {
        Some(it) => (
            it.score,
            it.depth,
            it.nodes,
            it.evals,
            it.elapsed.as_millis(),
        ),
        None => {
            let (depth, evals, time_ms) = match &last_iter {
                Some(it) => (it.depth, it.evals, it.elapsed.as_millis()),
                None => (report.depth, searcher.stats().evals, 0),
            };
            (report.score, depth, report.nodes, evals, time_ms)
        }
    };

    if let Some(it) = &solved_iter {
        println!(
            "solved: value {} ({}) depth {} nodes {} time {:.3}s",
            it.score,
            root.side(),
            it.depth,
            it.nodes,
            it.elapsed.as_secs_f64()
        );
    } else {
        println!(
            "unsolved: best guess {} at depth {} (evals {})",
            report.score, depth, evals
        );
    }

    if let Some(path) = json {
        if let Err(err) = write_json_report(
            path,
            ruleset_name,
            &tkfen_string,
            solved,
            value,
            depth,
            nodes,
            evals,
            time_ms,
            hash,
            &pv_notation,
        ) {
            eprintln!("cannot write {}: {err}", path.display());
            std::process::exit(1);
        }
    }
}

/// Prints one `depth ...` line for a completed iteration.
fn print_solve_iteration(rs: &Ruleset, root: &Position, it: &Iteration) {
    let elapsed = it.elapsed.as_secs_f64();
    let nps = if elapsed > 0.0 {
        (it.nodes as f64 / elapsed) as u64
    } else {
        0
    };
    let pv = pv_to_notation(rs, root, &it.pv);
    println!(
        "depth {} score {} nodes {} evals {} time {:.3}s nps {} pv {}",
        it.depth,
        it.score,
        it.nodes,
        it.evals,
        elapsed,
        nps,
        pv.join(" ")
    );
}

/// Renders `moves`, played one after another from `root`, in move notation.
fn pv_to_notation(rs: &Ruleset, root: &Position, moves: &[tk_core::Move]) -> Vec<String> {
    let mut pos = *root;
    let mut out = Vec::with_capacity(moves.len());
    for &m in moves {
        if pos.is_terminal(rs).is_some() {
            break;
        }
        out.push(pos.move_to_notation(rs, m));
        pos.make_move(rs, m);
    }
    out
}

/// Escapes `s` for embedding in a JSON string literal.
fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Writes the flat, hand-rolled JSON report `tk-tools solve --json` produces.
#[allow(clippy::too_many_arguments)]
fn write_json_report(
    path: &Path,
    ruleset: &str,
    tkfen: &str,
    solved: bool,
    value: Score,
    depth: u8,
    nodes: u64,
    evals: u64,
    time_ms: u128,
    hash_mb: usize,
    pv: &[String],
) -> std::io::Result<()> {
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str(&format!("  \"ruleset\": \"{}\",\n", json_escape(ruleset)));
    out.push_str(&format!("  \"tkfen\": \"{}\",\n", json_escape(tkfen)));
    out.push_str(&format!("  \"solved\": {solved},\n"));
    out.push_str(&format!("  \"value\": {},\n", value.raw()));
    out.push_str(&format!("  \"value_stones\": {},\n", value.stones()));
    out.push_str(&format!("  \"depth\": {depth},\n"));
    out.push_str(&format!("  \"nodes\": {nodes},\n"));
    out.push_str(&format!("  \"evals\": {evals},\n"));
    out.push_str(&format!("  \"time_ms\": {time_ms},\n"));
    out.push_str(&format!("  \"hash_mb\": {hash_mb},\n"));
    out.push_str("  \"pv\": [");
    if pv.is_empty() {
        out.push(']');
    } else {
        out.push('\n');
        for (i, mv) in pv.iter().enumerate() {
            out.push_str(&format!("    \"{}\"", json_escape(mv)));
            if i + 1 != pv.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  ]");
    }
    out.push_str(",\n");
    out.push_str(&format!(
        "  \"commit\": \"{}\"\n",
        json_escape(&git_commit())
    ));
    out.push_str("}\n");
    std::fs::write(path, out)
}

/// The short hash of the current commit (`git rev-parse --short HEAD`), or
/// an empty string if `git` is not available or the working directory is
/// not a repository.
fn git_commit() -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}
