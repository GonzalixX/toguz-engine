//! How much of a move's clock does `search_gumbel` spend on a round it
//! then throws away? (`docs/roadmap.md` item 1.7, first half;
//! `benches/RESULTS.md`, 2026-09-20.)
//!
//! `tk_search::mcts`'s `run_anytime_rounds` schedules rounds whose own
//! simulation budget doubles — 32, 64, 128, 256… — and, when the clock cuts
//! a round short *and* an earlier round already completed, discards the
//! unfinished one wholesale (ADR 0016 addendum "Paso 4 (corrección)": a
//! lopsided partial halving schedule must not be allowed to flip the
//! winner). The tree that round built survives, but the answer returned is
//! the previous round's, and the tree is dropped when the move ends.
//!
//! Since each round costs as much as every round before it combined, a
//! clock landing at an arbitrary point on that staircase spends some
//! fraction of the move on work that never reaches the answer. Arithmetic
//! puts that fraction somewhere around a quarter to a third; this harness
//! measures it instead of assuming it.
//!
//! ```text
//! cargo run -p tk-arena --release --example gumbel_round_waste
//! cargo run -p tk-arena --release --example gumbel_round_waste -- \
//!     --budgets-ms 100,250,500,1000,2000,4000 --reps 5 --positions startpos,ply090
//! ```
//!
//! **No instrumentation was added to `tk-search` for this.** The public
//! `MctsSearcher::search_gumbel_watched` already invokes its `on_progress`
//! callback exactly once per *completed* round, carrying the cumulative
//! simulation count, and `GumbelReport::nodes` carries the total including
//! whatever the discarded round managed to run. So, for one search:
//!
//! - rounds completed  = number of callbacks,
//! - simulations that reached the answer = last callback's `nodes`,
//! - simulations discarded = `report.nodes` - that,
//!
//! with a discarded count of zero meaning the search happened to end on a
//! round boundary (or that its very first round was the one cut short, in
//! which case `run_anytime_rounds` keeps it: there is no earlier snapshot
//! to fall back to).
//!
//! Measurement notes:
//!
//! - Only **time** budgets are affected. With `Budget::nodes`,
//!   `run_anytime_rounds` sets `single_round` and runs exactly one round,
//!   so there is no staircase and nothing to discard.
//! - Each repetition uses a different Gumbel seed (`GUMBEL_SEED + rep`), so
//!   the spread reported per cell covers both clock jitter and a different
//!   root candidate draw, not clock jitter alone.
//! - `ply130` is the terminal regime: almost no simulation reaches the
//!   network, rates are three orders of magnitude higher, and the tree
//!   freezes. Its numbers belong in their own table, never averaged with
//!   the network-bound ones.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use tk_agents::az;
use tk_agents::net_eval::NetworkEvaluator;
use tk_core::{Budget, MoveList, Position, Ruleset};
use tk_net::PolicyValueNet;
use tk_search::mcts::{GumbelOptions, MctsSearcher, TerminalValue};

use rand::{rngs::StdRng, Rng, SeedableRng};

/// Base seed handed to `search_gumbel`; repetition `r` uses
/// `GUMBEL_SEED + r`. The same constant `benches/mcts.rs` uses, so
/// repetition 0 of a cell draws the same Gumbel noise the benchmark does.
const GUMBEL_SEED: u64 = 0x_7047_557A_0000_0007;

/// Base seed of the random games the non-opening positions come from --
/// the same constant `benches/mcts.rs` uses, so positions with the same
/// label are literally the same position in both files.
const MIDGAME_SEED: u64 = 0x_7047_557A_0000_0028;

/// What one search reveals about the round schedule it ran.
#[derive(Debug, Clone, Copy)]
struct WasteSample {
    /// `GumbelReport::nodes`: every simulation the search ran, including
    /// those of a round that was then discarded.
    total_sims: u64,
    /// Simulations that ended up behind the answer this call returned:
    /// the cumulative count at the last *completed* round.
    kept_sims: u64,
    /// Rounds that ran to completion (callbacks seen).
    rounds: u32,
    /// Wall clock the call actually took, budget plus overshoot.
    elapsed: Duration,
}

impl WasteSample {
    /// Simulations run by the round the clock cut short and
    /// `run_anytime_rounds` then dropped; zero when the search ended on a
    /// completed round.
    fn discarded_sims(self) -> u64 {
        self.total_sims.saturating_sub(self.kept_sims)
    }

    /// The headline number: the share of this move's simulations that never
    /// reached the answer, in percent.
    fn waste_pct(self) -> f64 {
        if self.total_sims == 0 {
            return 0.0;
        }
        100.0 * self.discarded_sims() as f64 / self.total_sims as f64
    }

    fn sims_per_sec(self) -> f64 {
        if self.elapsed.is_zero() {
            0.0
        } else {
            self.total_sims as f64 / self.elapsed.as_secs_f64()
        }
    }
}

/// Runs one `Budget::time` search from scratch -- a fresh arena and a fresh
/// tree, exactly what `AzAgent::choose` does for every move -- counting
/// completed rounds through the progress callback.
fn measure(
    net: &PolicyValueNet,
    pos: &Position,
    rs: &Ruleset,
    opts: &GumbelOptions,
    limit: Duration,
    seed: u64,
) -> WasteSample {
    let mut searcher = MctsSearcher::for_gumbel(NetworkEvaluator::new(net));
    let mut rounds = 0u32;
    let mut kept_sims = 0u64;
    let cancel = AtomicBool::new(false);
    let start = Instant::now();
    let report = searcher.search_gumbel_watched(
        pos,
        rs,
        &[],
        Budget::time(limit),
        opts,
        seed,
        &cancel,
        &mut |progress| {
            // One call per *completed* round, cumulative (`GumbelProgress::nodes`
            // is the same accounting as `GumbelReport::nodes`).
            rounds += 1;
            kept_sims = progress.nodes;
        },
    );
    WasteSample {
        total_sims: report.nodes,
        kept_sims,
        rounds,
        elapsed: start.elapsed(),
    }
}

/// Where the champion network lives, relative to this package. Overridable
/// with `TK_BENCH_NET`, the same variable `benches/mcts.rs` honours.
fn champion_net_path() -> PathBuf {
    match std::env::var_os("TK_BENCH_NET") {
        Some(p) => PathBuf::from(p),
        None => Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/nets/kazakh/az-p7-gen6.safetensors"),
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
        c_base: az::DEFAULT_C_BASE,
        terminal_value: TerminalValue::default(),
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

/// Median of a slice, by the usual "lower of the two middles for an even
/// count" convention -- good enough here and free of interpolation.
fn median(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.partial_cmp(b).expect("no NaNs in measured values"));
    values[values.len() / 2]
}

/// `--key value` and `--key=value` both work.
struct Args {
    budgets_ms: Vec<u64>,
    reps: usize,
    positions: Vec<String>,
}

impl Args {
    fn parse() -> Args {
        let mut args = Args {
            // The six budgets item 1.7 asks for, plus the sqrt(2) steps
            // between them: the discarded fraction is expected to be
            // roughly periodic in log2 of the budget, and six points an
            // octave apart cannot show a period of one octave.
            budgets_ms: vec![
                100, 141, 200, 250, 283, 400, 500, 566, 707, 800, 1000, 1131, 1414, 1600, 2000,
                2263, 2828, 3200, 4000,
            ],
            reps: 5,
            positions: ["startpos", "ply040", "ply090", "ply130"]
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
        };
        let mut raw = std::env::args().skip(1).collect::<Vec<_>>();
        raw = raw
            .into_iter()
            .flat_map(|a| match a.split_once('=') {
                Some((k, v)) if k.starts_with("--") => vec![k.to_string(), v.to_string()],
                _ => vec![a],
            })
            .collect();
        let mut it = raw.into_iter();
        while let Some(key) = it.next() {
            match key.as_str() {
                "--budgets-ms" => {
                    args.budgets_ms = next_list(&mut it, &key)
                        .iter()
                        .map(|s| s.parse().expect("budget is a number of milliseconds"))
                        .collect();
                }
                "--reps" => args.reps = next_parsed(&mut it, &key),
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
    let Ok(net) = PolicyValueNet::load(&net_path) else {
        println!(
            "gumbel_round_waste: SKIPPED, no usable network at {} (set TK_BENCH_NET to override)",
            net_path.display()
        );
        return;
    };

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
        "root_simulations: {}  m: {}   round schedule: {}, {}, {}, ...",
        opts.root_simulations,
        opts.m,
        opts.root_simulations,
        opts.root_simulations * 2,
        opts.root_simulations * 4
    );
    println!("budgets (ms): {:?}", args.budgets_ms);
    println!("reps: {}", args.reps);
    for (label, pos) in &positions {
        println!(
            "position {label}: {} legal moves  [{}]",
            pos.legal_move_list(&rs).len(),
            pos.to_tkfen(&rs)
        );
    }

    // Warm-up only: brings the network's weights into cache before any
    // measured search runs, so the first sample does not pay a cold-cache
    // cost the rest do not.
    let _ = net.evaluate(&rs, &positions[0].1);

    // (position, budget) -> one sample per rep.
    let mut cells: Vec<(String, u64, Vec<WasteSample>)> = Vec::new();
    for (label, _) in &positions {
        for &ms in &args.budgets_ms {
            cells.push((label.clone(), ms, Vec::new()));
        }
    }

    println!("\nmeasuring (rep is the outer loop, so drift spreads over the whole grid):");
    for rep in 0..args.reps {
        for (label, ms, samples) in &mut cells {
            let pos = &positions
                .iter()
                .find(|(l, _)| l == label)
                .expect("position was registered above")
                .1;
            let sample = measure(
                &net,
                pos,
                &rs,
                &opts,
                Duration::from_millis(*ms),
                GUMBEL_SEED.wrapping_add(rep as u64),
            );
            samples.push(sample);
            println!(
                "  rep {rep}  {label:<10} {ms:>5}ms  {:>10} sims  {:>2} rounds  \
                 {:>10} discarded  {:>5.1}% wasted",
                sample.total_sims,
                sample.rounds,
                sample.discarded_sims(),
                sample.waste_pct(),
            );
        }
    }

    println!(
        "\nsummary (median of {} reps, range in brackets):",
        args.reps
    );
    println!(
        "  position   budget   rounds       sims   discarded   wasted %        range      sims/s"
    );
    for (label, ms, samples) in &cells {
        let mut waste: Vec<f64> = samples.iter().map(|s| s.waste_pct()).collect();
        let lo = waste.iter().cloned().fold(f64::INFINITY, f64::min);
        let hi = waste.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let med_waste = median(&mut waste);
        let mut totals: Vec<f64> = samples.iter().map(|s| s.total_sims as f64).collect();
        let mut discarded: Vec<f64> = samples.iter().map(|s| s.discarded_sims() as f64).collect();
        let mut rounds: Vec<f64> = samples.iter().map(|s| f64::from(s.rounds)).collect();
        let mut rates: Vec<f64> = samples.iter().map(|s| s.sims_per_sec()).collect();
        println!(
            "  {label:<10} {ms:>5}ms   {:>6.0}   {:>8.0}   {:>9.0}   {med_waste:>8.1}   \
             [{lo:>5.1}-{hi:>5.1}]   {:>9.0}",
            median(&mut rounds),
            median(&mut totals),
            median(&mut discarded),
            median(&mut rates),
        );
    }
}
