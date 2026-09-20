//! Does ONNX Runtime's *default* threading configuration cost us throughput
//! when several searches share the machine? (`benches/RESULTS.md`,
//! 2026-09-20.)
//!
//! `tk_net::PolicyValueNet::load` builds its session without touching any
//! threading option, so ONNX Runtime applies its documented defaults:
//! `intra_op_num_threads = 0` (one worker thread per physical core, **per
//! session**) and `session.intra_op.allow_spinning = 1` (those workers
//! busy-wait between operators). This project, though, creates one session
//! per agent per game (`tk_arena::tournament`), so a tournament with
//! `--threads 12` has ~12 sessions, each believing it owns the machine, on
//! top of the 12 game threads. For the matrix sizes of the champion network
//! (237x256 and 256x256, microseconds of real work) waking and joining a
//! pool that size can plausibly cost more than the arithmetic.
//!
//! This harness measures that directly: aggregate simulations/second of `K`
//! concurrent `search_gumbel` calls, each with its own session, over a grid
//! of threading configurations. A single search (`K = 1`) is *not* enough to
//! answer the question, which is why `benches/mcts.rs`'s
//! `mcts_gumbel_time_budget` group cannot: contention between sessions only
//! exists when there is more than one.
//!
//! ```text
//! cargo run -p tk-arena --release --example ort_thread_scaling -- \
//!     --budget-ms 500 --reps 3 --concurrency 1,4,8,12 \
//!     --configs default,intra1,intra1-nospin,intra2,intra4
//! ```
//!
//! Measurement notes, both deliberate:
//!
//! - Configurations are measured **interleaved** (`rep` is the outermost
//!   loop, so every configuration is sampled once before any is sampled
//!   twice). This machine drifts by up to ~20% under sustained load, which
//!   would otherwise be indistinguishable from the effect being measured.
//! - The budget is wall-clock (`Budget::time`), so every thread of a trial
//!   runs for the same wall time and the aggregate rate is simply
//!   "simulations completed by everyone / elapsed". Reporting a *rate*
//!   rather than a total is what makes rows with different `K` comparable.
//!
//! It also runs a **determinism check** (`--verify`, on by default): a
//! fixed-node search from every position under every configuration must
//! return the same move and the same value as under ONNX Runtime's
//! defaults. Threading that changed the search result would not be an
//! optimisation, it would be a bug.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tk_agents::az;
use tk_agents::net_eval::NetworkEvaluator;
use tk_core::{Budget, MoveList, Position, Ruleset};
use tk_net::{PolicyValueNet, SessionThreads};
use tk_search::mcts::{GumbelOptions, MctsSearcher};

use rand::{rngs::StdRng, Rng, SeedableRng};

/// Seed handed to `search_gumbel`, offset by the index of the thread inside
/// a trial so concurrent searches are not carbon copies of one another.
/// Fixed, so the same (position, concurrency) pair does the same work under
/// every configuration.
const GUMBEL_SEED: u64 = 0x_7047_557A_0000_0007;

/// Base seed of the random games the non-opening positions come from --
/// the same constant `benches/mcts.rs` uses, so positions with the same
/// label are literally the same position in both files.
const MIDGAME_SEED: u64 = 0x_7047_557A_0000_0028;

/// Nodes the determinism check searches for. Small: it runs once per
/// (configuration, position) and only has to be enough for the tree to do
/// several rounds of network evaluation.
const VERIFY_NODES: u64 = 256;

/// One point of the grid: how a session is built.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Config {
    label: String,
    threads: SessionThreads,
}

/// Parses a configuration name into the session settings it stands for.
///
/// - `default`: change nothing (today's behaviour).
/// - `intraN`: `intra_op_num_threads = N`.
/// - `nospin`: disable intra-op spinning, leave the thread count alone.
/// - `intraN-nospin`: both.
fn parse_config(name: &str) -> Option<Config> {
    let (head, spinning) = match name.strip_suffix("-nospin") {
        Some(head) => (head, Some(false)),
        None => match name {
            "nospin" => ("default", Some(false)),
            other => (other, None),
        },
    };
    let intra_op = match head {
        "default" => None,
        other => Some(other.strip_prefix("intra")?.parse().ok()?),
    };
    Some(Config {
        label: name.to_string(),
        threads: SessionThreads { intra_op, spinning },
    })
}

/// Where the champion network lives, relative to this package. Overridable
/// with `TK_BENCH_NET`, the same variable `benches/mcts.rs` honours.
fn champion_net_path() -> PathBuf {
    match std::env::var_os("TK_BENCH_NET") {
        Some(p) => PathBuf::from(p),
        None => {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/nets/kazakh/az-p7-gen6.onnx")
        }
    }
}

/// The Gumbel parameters the `az` agent plays with, read from its own
/// defaults rather than copied.
fn az_default_gumbel_options() -> GumbelOptions {
    GumbelOptions {
        root_simulations: az::DEFAULT_ROOT_SIMULATIONS,
        m: az::DEFAULT_M,
        c_visit: az::DEFAULT_C_VISIT,
        c_scale: az::DEFAULT_C_SCALE,
        c_puct: az::DEFAULT_C_PUCT,
        normalise_q: az::DEFAULT_NORMALISE_Q,
        early_stop: None,
    }
}

/// Plays one seeded random game and returns the position at `target_ply`
/// (retrying with the next game when the game ends earlier) -- the sampler
/// `benches/mcts.rs` and `benches/search.rs` share.
fn sample_position(rs: &Ruleset, target_ply: u16, seed: u64) -> Position {
    let mut moves = MoveList::new();
    let mut game_seed = seed;
    loop {
        let mut rng = StdRng::seed_from_u64(game_seed);
        let mut pos = Position::initial(rs);
        loop {
            if pos.is_terminal(rs).is_some() {
                break;
            }
            pos.legal_moves(rs, &mut moves);
            if moves.is_empty() {
                break;
            }
            if pos.ply() == target_ply {
                return pos;
            }
            let m = moves[rng.random_range(0..moves.len())];
            pos.make_move(rs, m);
        }
        game_seed = game_seed.wrapping_add(1);
    }
}

/// Builds the named position: `startpos`, or `plyNNN` for a sampled one.
fn build_position(rs: &Ruleset, name: &str) -> Option<Position> {
    if name == "startpos" {
        return Some(Position::initial(rs));
    }
    let ply: u16 = name.strip_prefix("ply")?.parse().ok()?;
    Some(sample_position(rs, ply, MIDGAME_SEED ^ u64::from(ply)))
}

/// One measured trial: `concurrency` searches, each on its own thread with
/// its own session, all bounded by the same wall-clock budget.
///
/// Returns aggregate simulations/second. Sessions are loaded *before* the
/// clock starts and each is warmed up with one inference, so neither model
/// loading nor first-call lazy initialisation lands inside the measurement.
fn run_trial(
    net_path: &Path,
    threads: SessionThreads,
    concurrency: usize,
    rs: &Ruleset,
    pos: &Position,
    opts: &GumbelOptions,
    budget: Duration,
) -> f64 {
    let nets: Vec<PolicyValueNet> = (0..concurrency)
        .map(|_| PolicyValueNet::load_with_threads(net_path, threads).expect("network loads"))
        .collect();
    for net in &nets {
        // Warm-up only: ONNX Runtime does part of its setup on the first
        // call, which must not land inside the measured region.
        let _ = net.evaluate(rs, pos);
    }

    let sims = AtomicU64::new(0);
    let start = Instant::now();
    std::thread::scope(|scope| {
        for (i, net) in nets.iter().enumerate() {
            let sims = &sims;
            scope.spawn(move || {
                let mut searcher = MctsSearcher::for_gumbel(NetworkEvaluator::new(net));
                let report = searcher.search_gumbel(
                    pos,
                    rs,
                    Budget::time(budget),
                    opts,
                    GUMBEL_SEED.wrapping_add(i as u64),
                );
                sims.fetch_add(report.nodes, Ordering::Relaxed);
            });
        }
    });
    let elapsed = start.elapsed();

    sims.load(Ordering::Relaxed) as f64 / elapsed.as_secs_f64()
}

/// Result of one fixed-node search, used to compare configurations against
/// each other. `best_move` is rendered rather than kept as a `Move` so this
/// prints without dragging notation code in.
#[derive(Debug, PartialEq)]
struct Fingerprint {
    best_move: String,
    best_value: f32,
    root_value: f32,
    sims: u64,
}

/// Runs a deterministic, fixed-node search: the same call under two
/// threading configurations must produce the same fingerprint.
fn fingerprint(
    net_path: &Path,
    threads: SessionThreads,
    rs: &Ruleset,
    pos: &Position,
    opts: &GumbelOptions,
) -> Fingerprint {
    let net = PolicyValueNet::load_with_threads(net_path, threads).expect("network loads");
    let mut searcher = MctsSearcher::for_gumbel(NetworkEvaluator::new(&net));
    let report = searcher.search_gumbel(pos, rs, Budget::nodes(VERIFY_NODES), opts, GUMBEL_SEED);
    Fingerprint {
        best_move: format!("{:?}", report.best_move),
        best_value: report.best_value,
        root_value: report.root_value,
        sims: report.nodes,
    }
}

/// `--key value` and `--key=value` both work; `--no-verify` is the only
/// flag without an argument.
struct Args {
    budget_ms: u64,
    reps: usize,
    concurrency: Vec<usize>,
    configs: Vec<Config>,
    positions: Vec<String>,
    verify: bool,
}

impl Args {
    fn parse() -> Args {
        let mut args = Args {
            budget_ms: 500,
            reps: 3,
            concurrency: vec![1, 4, 8, 12],
            configs: ["default", "intra1", "intra1-nospin", "intra2", "intra4"]
                .iter()
                .map(|name| parse_config(name).expect("built-in config name parses"))
                .collect(),
            positions: ["startpos", "ply040", "ply090"]
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            verify: true,
        };
        let mut raw = std::env::args().skip(1).collect::<Vec<_>>();
        // Normalise `--key=value` into two tokens so one loop handles both.
        raw = raw
            .into_iter()
            .flat_map(|a| match a.split_once('=') {
                Some((k, v)) if k.starts_with("--") => {
                    vec![k.to_string(), v.to_string()]
                }
                _ => vec![a],
            })
            .collect();
        let mut it = raw.into_iter();
        while let Some(key) = it.next() {
            match key.as_str() {
                "--no-verify" => args.verify = false,
                "--budget-ms" => args.budget_ms = next_parsed(&mut it, &key),
                "--reps" => args.reps = next_parsed(&mut it, &key),
                "--concurrency" => {
                    args.concurrency = next_list(&mut it, &key)
                        .iter()
                        .map(|s| s.parse().expect("concurrency is a number"))
                        .collect();
                }
                "--configs" => {
                    args.configs = next_list(&mut it, &key)
                        .iter()
                        .map(|s| parse_config(s).unwrap_or_else(|| panic!("unknown config {s}")))
                        .collect();
                }
                "--positions" => args.positions = next_list(&mut it, &key),
                other => panic!("unknown argument {other}"),
            }
        }
        args
    }
}

fn next_value(it: &mut impl Iterator<Item = String>, key: &str) -> String {
    it.next().unwrap_or_else(|| panic!("{key} needs a value"))
}

fn next_parsed<T: std::str::FromStr>(it: &mut impl Iterator<Item = String>, key: &str) -> T {
    next_value(it, key)
        .parse()
        .unwrap_or_else(|_| panic!("{key} needs a valid value"))
}

fn next_list(it: &mut impl Iterator<Item = String>, key: &str) -> Vec<String> {
    next_value(it, key)
        .split(',')
        .map(|s| s.trim().to_string())
        .collect()
}

fn main() {
    let args = Args::parse();
    let net_path = champion_net_path();
    if PolicyValueNet::load(&net_path).is_err() {
        println!(
            "ort_thread_scaling: SKIPPED, no usable network at {} (set TK_BENCH_NET to override)",
            net_path.display()
        );
        return;
    }

    let rs = Ruleset::kazakh();
    let opts = az_default_gumbel_options();
    let positions: Vec<(String, Position)> = args
        .positions
        .iter()
        .map(|name| {
            let pos =
                build_position(&rs, name).unwrap_or_else(|| panic!("unknown position name {name}"));
            (name.clone(), pos)
        })
        .collect();

    println!("network: {}", net_path.display());
    println!(
        "budget: {} ms   reps: {}   concurrency: {:?}",
        args.budget_ms, args.reps, args.concurrency
    );
    for (label, pos) in &positions {
        println!(
            "position {label}: {} legal moves  [{}]",
            pos.legal_move_list(&rs).len(),
            pos.to_tkfen(&rs)
        );
    }

    if args.verify {
        println!("\ndeterminism check ({VERIFY_NODES} nodes, vs the first configuration):");
        let baseline = args.configs[0].threads;
        let mut mismatches = 0usize;
        for (label, pos) in &positions {
            let reference = fingerprint(&net_path, baseline, &rs, pos, &opts);
            for cfg in &args.configs[1..] {
                let got = fingerprint(&net_path, cfg.threads, &rs, pos, &opts);
                if got == reference {
                    println!("  {label:<10} {:<14} same", cfg.label);
                } else {
                    mismatches += 1;
                    println!(
                        "  {label:<10} {:<14} DIFFERS: {got:?} vs {reference:?}",
                        cfg.label
                    );
                }
            }
        }
        println!(
            "  -> {}",
            if mismatches == 0 {
                "identical under every configuration".to_string()
            } else {
                format!("{mismatches} mismatches, threading is NOT result-neutral")
            }
        );
    }

    let budget = Duration::from_millis(args.budget_ms);
    // (position, concurrency, config) -> one aggregate rate per rep.
    let mut samples: Vec<(String, usize, String, Vec<f64>)> = Vec::new();
    for (label, _) in &positions {
        for &k in &args.concurrency {
            for cfg in &args.configs {
                samples.push((label.clone(), k, cfg.label.clone(), Vec::new()));
            }
        }
    }

    println!("\nmeasuring (configurations interleaved, rep is the outer loop):");
    for rep in 0..args.reps {
        for slot in &mut samples {
            let (label, k, cfg_label, rates) = slot;
            let pos = &positions
                .iter()
                .find(|(l, _)| l == label)
                .expect("position was registered above")
                .1;
            let threads = args
                .configs
                .iter()
                .find(|c| c.label == *cfg_label)
                .expect("config was registered above")
                .threads;
            let rate = run_trial(&net_path, threads, *k, &rs, pos, &opts, budget);
            rates.push(rate);
            println!("  rep {rep}  {label:<10} k={k:<3} {cfg_label:<14} {rate:>10.0} sims/s");
        }
    }

    println!("\nort_thread_scaling summary: aggregate simulations/second (median of reps)");
    println!("  position   k   config           sims/s   vs default");
    for (label, _) in &positions {
        for &k in &args.concurrency {
            let rate_of = |cfg_label: &str| -> Option<f64> {
                samples
                    .iter()
                    .find(|(l, kk, c, _)| l == label && *kk == k && c == cfg_label)
                    .map(|(_, _, _, rates)| median(rates))
            };
            let base = rate_of(&args.configs[0].label);
            for cfg in &args.configs {
                let Some(rate) = rate_of(&cfg.label) else {
                    continue;
                };
                let ratio = base.map_or(f64::NAN, |b| rate / b);
                println!(
                    "  {label:<10} {k:<3} {:<14} {rate:>10.0}   {ratio:>6.2}x",
                    cfg.label
                );
            }
        }
    }
}

/// Median of a non-empty slice; `0.0` for an empty one. Median rather than
/// mean because a single rep that collided with background load should not
/// move the number.
fn median(xs: &[f64]) -> f64 {
    if xs.is_empty() {
        return 0.0;
    }
    let mut v = xs.to_vec();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}
