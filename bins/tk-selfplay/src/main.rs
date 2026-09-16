//! `tk-selfplay`: parallel self-play dataset generator (`PROJECT_BRIEF.md`
//! §5 Fase 5, Paso 5, ADR 0016 D5).
//!
//! Loads a policy/value/margin network once, plays `--games` self-play
//! games under `--ruleset` with Gumbel top-*k* + *sequential halving* at
//! every move, and writes every sampled position as a
//! [`dataset::Record`] to `--out`.

use std::path::PathBuf;
use std::time::Instant;

use clap::Parser;

use tk_core::{Ruleset, RULESET_NAMES};
use tk_net::PolicyValueNet;
use tk_search::mcts::GumbelOptions;

mod dataset;
mod selfplay;

/// Default root simulation budget `N`, matching `tk-agents`'s `az` agent
/// (`crates/tk-agents/src/az.rs::DEFAULT_ROOT_SIMULATIONS`).
const DEFAULT_SIMULATIONS: u32 = 32;
/// Default ceiling `m` on Gumbel top-*k* root candidates, matching `az`.
const DEFAULT_M: usize = 16;
/// Default `c_visit` term of Gumbel's monotonic transform, matching `az`.
const DEFAULT_C_VISIT: f32 = 50.0;
/// Default `c_scale` term of Gumbel's monotonic transform, matching `az`.
const DEFAULT_C_SCALE: f32 = 1.0;
/// Default PUCT exploration constant at non-root nodes, matching `az`.
const DEFAULT_C_PUCT: f32 = 1.5;

/// CLI arguments for `tk-selfplay`.
#[derive(Parser)]
#[command(
    name = "tk-selfplay",
    version,
    about = "Parallel self-play dataset generator (Fase 5, Paso 5)"
)]
struct Cli {
    /// Path to the ONNX policy/value/margin network to self-play with.
    #[arg(long)]
    net: PathBuf,
    /// Where to write the resulting self-play dataset (`.tkds`).
    #[arg(long)]
    out: PathBuf,
    /// Rule set to play under.
    #[arg(long, default_value = "kazakh")]
    ruleset: String,
    /// Number of games to play.
    #[arg(long, default_value_t = 100)]
    games: usize,
    /// Worker threads.
    #[arg(long, default_value_t = 1)]
    threads: usize,
    /// Base seed. The resulting dataset is identical for a given seed
    /// regardless of `--threads`.
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Root simulation budget `N` for Gumbel top-*k* + *sequential halving*.
    #[arg(long, default_value_t = DEFAULT_SIMULATIONS)]
    simulations: u32,
    /// Ceiling `m` on the number of Gumbel top-*k* root candidates.
    #[arg(long, default_value_t = DEFAULT_M)]
    m: usize,
    /// `c_visit` term of Gumbel's monotonic transform.
    #[arg(long, default_value_t = DEFAULT_C_VISIT)]
    c_visit: f32,
    /// `c_scale` term of Gumbel's monotonic transform.
    #[arg(long, default_value_t = DEFAULT_C_SCALE)]
    c_scale: f32,
    /// PUCT exploration constant used at non-root nodes.
    #[arg(long, default_value_t = DEFAULT_C_PUCT)]
    c_puct: f32,
    /// Print extra timing/inference statistics (positions/second, share of
    /// time spent inside the network, mean inference time per evaluation):
    /// the measurement `docs/plans/fase-5.md` Paso 5 requires before
    /// deciding whether batched inference is worth implementing.
    #[arg(long)]
    stats: bool,
}

fn main() {
    let cli = Cli::parse();

    let rs = match Ruleset::by_name(&cli.ruleset) {
        Some(rs) => rs,
        None => {
            eprintln!(
                "ruleset desconocido '{}': nombres válidos son {:?}",
                cli.ruleset, RULESET_NAMES
            );
            std::process::exit(2);
        }
    };
    let tag = match dataset::RulesetTag::of(&rs) {
        Some(tag) => tag,
        None => {
            eprintln!("el ruleset '{}' no tiene tag de dataset", cli.ruleset);
            std::process::exit(2);
        }
    };

    if cli.games == 0 {
        eprintln!("--games debe ser mayor que 0: un dataset vacío nunca es lo que se pidió");
        std::process::exit(2);
    }

    let net = match PolicyValueNet::load(&cli.net) {
        Ok(net) => net,
        Err(err) => {
            eprintln!("no se puede cargar la red {}: {err}", cli.net.display());
            std::process::exit(1);
        }
    };

    let cfg = selfplay::SelfplayConfig {
        ruleset: rs,
        games: cli.games,
        threads: cli.threads,
        seed: cli.seed,
        gumbel: GumbelOptions {
            root_simulations: cli.simulations,
            m: cli.m,
            c_visit: cli.c_visit,
            c_scale: cli.c_scale,
            c_puct: cli.c_puct,
        },
    };

    let wall_start = Instant::now();
    let (records, stats) = selfplay::run(&cfg, &net);
    let wall_nanos = wall_start.elapsed().as_nanos().max(1);

    if let Err(err) = dataset::write_dataset(&cli.out, tag, &records) {
        eprintln!("no se puede escribir {}: {err}", cli.out.display());
        std::process::exit(1);
    }
    let bytes = std::fs::metadata(&cli.out).map(|m| m.len()).unwrap_or(0);

    // Read the just-written file's header back and check it against its body
    // (length and CRC-32, `dataset::read_header`): the dataset is training
    // input for a separate process (Python), so catching a corrupt write
    // here, immediately, is far cheaper than discovering it mid-training.
    // This does not parse the body into records (that would defeat the
    // point of `write_dataset` streaming instead of holding everything in
    // memory at once) -- the byte-for-byte round trip is covered by
    // `dataset`'s own tests instead.
    if let Err(err) = dataset::read_header(&cli.out) {
        eprintln!("el dataset se escribió pero no se pudo releer/verificar: {err}");
        std::process::exit(1);
    }

    println!(
        "{} partida(s), {} posición(es), escritas en {} ({bytes} bytes)",
        stats.games,
        stats.positions,
        cli.out.display()
    );

    if cli.stats {
        let pos_per_sec = stats.positions as f64 / (wall_nanos as f64 / 1e9);
        let pct_inference = if stats.total_nanos > 0 {
            100.0 * stats.inference_nanos as f64 / stats.total_nanos as f64
        } else {
            0.0
        };
        let mean_inference_ns = if stats.evaluations > 0 {
            stats.inference_nanos as f64 / stats.evaluations as f64
        } else {
            0.0
        };
        println!(
            "{pos_per_sec:.1} posiciones/s, {} evaluaciones de red, {pct_inference:.1}% del tiempo en inferencia, {mean_inference_ns:.0} ns/evaluación media",
            stats.evaluations
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_path() -> PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/tk-net/tests/fixtures/dummy.onnx")
    }

    /// End-to-end test of `main`'s real path: `selfplay::run` produces
    /// records, `dataset::write_dataset` writes them, and reading them back
    /// with `dataset::read_dataset` gives exactly the same records --
    /// `main` itself only checks the header (`dataset::read_header`, faster
    /// and streaming), but this test is what makes sure that shortcut is
    /// safe: the full body really does round-trip.
    #[test]
    fn run_write_read_round_trip_matches_the_real_main_path() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let rs = Ruleset::bestemshi();
        let tag = dataset::RulesetTag::of(&rs).expect("bestemshi has a dataset tag");
        let cfg = selfplay::SelfplayConfig {
            ruleset: rs,
            games: 2,
            threads: 1,
            seed: 5,
            gumbel: GumbelOptions {
                root_simulations: 8,
                m: 16,
                c_visit: 50.0,
                c_scale: 1.0,
                c_puct: 1.5,
            },
        };

        let (records, stats) = selfplay::run(&cfg, &net);
        assert!(!records.is_empty());
        assert_eq!(stats.games, 2);

        let out = std::env::temp_dir().join(format!(
            "tk-selfplay-main-e2e-{}-{}.tkds",
            std::process::id(),
            line!()
        ));
        dataset::write_dataset(&out, tag, &records).expect("write");
        let (header, read_records) = dataset::read_dataset(&out).expect("read");

        assert_eq!(header.record_count as usize, records.len());
        assert_eq!(read_records, records);

        std::fs::remove_file(&out).ok();
    }
}
