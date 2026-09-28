//! `opening-suite` subcommand (roadmap 1.10): generates a fixed suite of
//! candidate openings scored by the champion agent's own deep search (the
//! UHO idea from computer chess), and selects a band of it by how unbalanced
//! the champion itself judges each candidate. See `data/openings/README.md`
//! for the file format both halves of this module read and write.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

use tk_agents::{build_az, AgentSpec, AzAgent};
use tk_arena::{opening_notation, random_unique_candidates};
use tk_core::checksum::{sha256, to_hex};
use tk_core::{Agent, Budget, Color, Move, Position, Ruleset};

/// Runs `opening-suite generate`: draws `candidates` random legal opening
/// candidates (each of a length drawn uniformly from `min_plies..=max_plies`,
/// distinct by Zobrist key, never terminal — [`random_unique_candidates`]),
/// searches every one of them with the `az` agent built from `net_path`
/// (and `tb_path`, if given) at a fixed `Budget::nodes(nodes)` from a fresh
/// [`Agent::new_game`] (no tree carried between candidates), and writes one
/// line per candidate: its moves in the standard two-digit notation,
/// followed by `;` and the search's own value from White's perspective, to
/// 4 decimals.
///
/// Candidates are searched in parallel across `threads` workers, each
/// building its own fresh `az` agent; which worker handles which candidate
/// never affects the written value (every candidate's own search is fully
/// independent of every other), so the output is identical for any
/// `threads` count given the same `seed`. With `--tb`, every worker thread
/// loads its own tablebase probe (one copy per thread, `--tb` again): there
/// is no way to share one probe across `build_az` calls today.
///
/// Exits the process with status 2 for a bad argument or agent
/// specification, or with status 1 if `out` cannot be written.
#[allow(clippy::too_many_arguments)]
pub fn run_generate(
    rs: &Ruleset,
    ruleset_name: &str,
    net_path: &str,
    tb_path: Option<&str>,
    nodes: u64,
    candidates: usize,
    min_plies: usize,
    max_plies: usize,
    seed: u64,
    threads: Option<usize>,
    out: &Path,
    command_line: &str,
) {
    if candidates == 0 {
        eprintln!("--candidates must be at least 1");
        std::process::exit(2);
    }
    if min_plies > max_plies {
        eprintln!("--min-plies must not exceed --max-plies");
        std::process::exit(2);
    }
    if nodes == 0 {
        eprintln!("--nodes must be at least 1");
        std::process::exit(2);
    }

    let net_bytes = std::fs::read(net_path).unwrap_or_else(|e| {
        eprintln!("cannot read {net_path}: {e}");
        std::process::exit(2);
    });
    let net_hash = to_hex(&sha256(&net_bytes));
    let net_file_name = Path::new(net_path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| net_path.to_string());

    let mut spec_text = format!("az:net={net_path}");
    if let Some(tb) = tb_path {
        spec_text.push_str(&format!(",tb={tb}"));
    }
    let spec = AgentSpec::parse(&spec_text).unwrap_or_else(|e| {
        eprintln!("invalid agent specification {spec_text:?}: {e}");
        std::process::exit(2);
    });
    // Built once here purely to fail fast on a bad net/tb path before
    // spending any time drawing candidates; every worker thread below builds
    // its own fresh agent from the same `spec`.
    drop(build_az(&spec, seed).unwrap_or_else(|e| {
        eprintln!("cannot build agent {spec_text:?}: {e}");
        std::process::exit(2);
    }));

    eprintln!("opening-suite generate: drawing {candidates} candidate(s)...");
    let candidate_openings = random_unique_candidates(rs, min_plies, max_plies, candidates, seed)
        .unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(2);
        });

    eprintln!("opening-suite generate: searching {candidates} candidate(s) at nodes={nodes}...");
    let threads = threads
        .unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map(std::num::NonZeroUsize::get)
                .unwrap_or(1)
        })
        .max(1);

    let values = score_candidates(
        rs,
        &spec,
        seed,
        Budget::nodes(nodes),
        &candidate_openings,
        threads,
    );

    let date_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut text = String::new();
    text.push_str(&format!("# {command_line}\n"));
    text.push_str(&format!("# ruleset: {ruleset_name}\n"));
    text.push_str(&format!("# net: {net_file_name} sha256={net_hash}\n"));
    text.push_str(&format!("# nodes: {nodes}\n"));
    text.push_str(&format!("# seed: {seed}\n"));
    text.push_str(&format!("# date_unix: {date_unix}\n"));
    for (moves, value) in candidate_openings.iter().zip(values.iter()) {
        let notation = opening_notation(rs, moves);
        text.push_str(&format!("{notation} ; {value:.4}\n"));
    }

    std::fs::write(out, text).unwrap_or_else(|e| {
        eprintln!("cannot write {}: {e}", out.display());
        std::process::exit(1);
    });
    println!(
        "wrote {} candidate(s) to {}",
        candidate_openings.len(),
        out.display()
    );
}

/// Searches every one of `candidate_openings` with a fresh `az` agent built
/// from `spec`/`seed`, at `budget`, in parallel across `threads` workers
/// (each building its own agent, work assigned by a shared atomic index so
/// no candidate is scored twice and none is skipped). Returns one value per
/// candidate, in the same order, from White's perspective.
///
/// Deterministic for any `threads >= 1`: every candidate's own search is
/// independent of every other, so which worker happens to score it never
/// changes the result — only the wall-clock cost of scoring the whole batch.
/// Contains no `process::exit`, so it is directly testable.
///
/// # Panics
///
/// If `spec` does not build (callers are expected to have validated it
/// already, e.g. `run_generate`'s own eager `build_az` check).
fn score_candidates(
    rs: &Ruleset,
    spec: &AgentSpec,
    seed: u64,
    budget: Budget,
    candidate_openings: &[Vec<Move>],
    threads: usize,
) -> Vec<f64> {
    let threads = threads.max(1);
    let n = candidate_openings.len();
    let next_index = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<f64>>> = Mutex::new(vec![None; n]);

    std::thread::scope(|scope| {
        for _ in 0..threads {
            let next_index = &next_index;
            let results = &results;
            scope.spawn(move || {
                let mut agent =
                    build_az(spec, seed).expect("spec already validated before spawning workers");
                loop {
                    let i = next_index.fetch_add(1, Ordering::Relaxed);
                    if i >= n {
                        break;
                    }
                    let value = evaluate_candidate(rs, &mut agent, &candidate_openings[i], budget);
                    let mut slots = results
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    slots[i] = Some(value);
                }
            });
        }
    });

    results
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .into_iter()
        .map(|v| v.expect("every index in 0..n was assigned by exactly one worker"))
        .collect()
}

/// Searches the position reached by replaying `moves` from the initial
/// position of `rs` with `agent` at `budget`, from a fresh
/// [`Agent::new_game`] (so no tree, book state or per-move RNG advance
/// carries over from a previous candidate), and returns the search's own
/// value ([`tk_agents::az::GumbelInsight::best_value`] — `completedQ`, the
/// one that actually reflects `budget`, not the frozen `root_value`),
/// converted from `pos.side()`'s perspective to White's.
fn evaluate_candidate(rs: &Ruleset, agent: &mut AzAgent, moves: &[Move], budget: Budget) -> f64 {
    agent.new_game(rs);
    let mut pos = Position::initial(rs);
    for &m in moves {
        pos.make_move(rs, m);
    }
    let (_, insight) =
        agent.choose_with_insight(&pos, &[], budget, &AtomicBool::new(false), &mut |_| {});
    let insight =
        insight.expect("no book is configured for this agent, so every candidate is a real search");
    let value = f64::from(insight.best_value);
    match pos.side() {
        Color::White => value,
        Color::Black => -value,
    }
}

/// Runs `opening-suite select`: reads a file `run_generate` wrote (or an
/// already-selected one), keeps the lines whose recorded White value's
/// absolute value falls in `[min_abs, max_abs]`, optionally truncated to the
/// first `count` such lines in file order, and writes them to `out` behind
/// the original `#` header plus one line recording this selection.
///
/// Exits the process with status 2 for a bad argument, a malformed input
/// line, or when nothing in `input` falls in the requested band (an empty
/// suite would silently make an arena run play zero pairs, `--pairs`'s own
/// concern once such a file reached `tk-arena-cli`, but this is where it is
/// cheapest to catch).
pub fn run_select(input: &Path, out: &Path, min_abs: f64, max_abs: f64, count: Option<usize>) {
    if min_abs > max_abs {
        eprintln!("--min-abs must not exceed --max-abs");
        std::process::exit(2);
    }

    let text = std::fs::read_to_string(input).unwrap_or_else(|e| {
        eprintln!("cannot read {}: {e}", input.display());
        std::process::exit(2);
    });

    let mut header = String::new();
    let mut selected: Vec<&str> = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('#') {
            header.push_str(line);
            header.push('\n');
            continue;
        }
        let Some((_, value_part)) = trimmed.split_once(';') else {
            eprintln!("line {line_no}: missing ';' before the recorded value: {trimmed:?}");
            std::process::exit(2);
        };
        let value: f64 = value_part.trim().parse().unwrap_or_else(|e| {
            eprintln!(
                "line {line_no}: cannot parse {:?} as a number: {e}",
                value_part.trim()
            );
            std::process::exit(2);
        });
        if value.abs() < min_abs || value.abs() > max_abs {
            continue;
        }
        selected.push(line);
        if count.is_some_and(|n| selected.len() >= n) {
            break;
        }
    }

    if selected.is_empty() {
        eprintln!(
            "no opening in {} falls in the band [{min_abs}, {max_abs}]",
            input.display()
        );
        std::process::exit(2);
    }

    let mut out_text = header;
    out_text.push_str(&format!(
        "# selected: min_abs={min_abs:.4} max_abs={max_abs:.4}{} source={}\n",
        count.map_or(String::new(), |n| format!(" count={n}")),
        input.display()
    ));
    for line in &selected {
        out_text.push_str(line);
        out_text.push('\n');
    }

    std::fs::write(out, out_text).unwrap_or_else(|e| {
        eprintln!("cannot write {}: {e}", out.display());
        std::process::exit(1);
    });
    println!(
        "wrote {} selected opening(s) to {}",
        selected.len(),
        out.display()
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_agents::AgentSpec;
    use tk_core::Ruleset;

    fn fixture_net_path() -> String {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../crates/tk-net/tests/fixtures/dummy.safetensors"
        )
        .to_string()
    }

    fn fixture_spec() -> AgentSpec {
        AgentSpec::parse(&format!("az:net={}", fixture_net_path())).expect("valid spec")
    }

    #[test]
    fn score_candidates_is_identical_for_one_or_several_threads() {
        let rs = Ruleset::kazakh();
        let spec = fixture_spec();
        let candidates = random_unique_candidates(&rs, 1, 3, 6, 11).expect("small batch fits");
        let budget = Budget::nodes(16);

        let one = score_candidates(&rs, &spec, 3, budget, &candidates, 1);
        let three = score_candidates(&rs, &spec, 3, budget, &candidates, 3);

        assert_eq!(one, three);
    }

    #[test]
    fn evaluate_candidate_negates_for_black_to_move() {
        let rs = Ruleset::kazakh();
        let spec = fixture_spec();
        let mut agent = build_az(&spec, 5).expect("fixture agent should build");
        let budget = Budget::nodes(16);

        // One ply: Black to move at the resulting position.
        let candidates = random_unique_candidates(&rs, 1, 1, 1, 5).expect("one candidate");
        let moves = &candidates[0];
        let mut pos = Position::initial(&rs);
        for &m in moves {
            pos.make_move(&rs, m);
        }
        assert_eq!(pos.side(), Color::Black);

        agent.new_game(&rs);
        let (_, insight) =
            agent.choose_with_insight(&pos, &[], budget, &AtomicBool::new(false), &mut |_| {});
        let own_perspective = f64::from(insight.expect("real search").best_value);

        let stored = evaluate_candidate(&rs, &mut agent, moves, budget);
        assert_eq!(stored, -own_perspective);
    }
}
