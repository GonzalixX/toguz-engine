//! `tk-selfplay`: parallel self-play dataset generator (`docs/history/project-brief.md`
//! §5 Fase 5, Paso 5-6, ADR 0016 D5).
//!
//! Loads a policy/value/margin network once per worker thread (`--net`), or
//! (`--rollout`) uses no network at all and evaluates leaves with a uniformly
//! random rollout instead; plays `--games` self-play games under `--ruleset`
//! with Gumbel top-*k* + *sequential halving* at every move, and writes
//! every sampled position as a [`selfplay_dataset::Record`] to `--out`.
//!
//! The on-disk format itself lives in `tk_formats::selfplay_dataset`
//! (ADR 0016 D5), shared with `python/tkformats`; this binary only drives
//! generation and calls that module's writer/header-check.

use std::path::PathBuf;
use std::time::Instant;

use clap::Parser;

use tk_core::{Ruleset, RULESET_NAMES};
use tk_net::PolicyValueNet;
use tk_search::mcts::{GumbelOptions, TerminalValue};

use tk_formats::selfplay_dataset;
use tk_nnue::az_encoding::AZ_INPUT_LEN;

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
/// Default for `--normalise-q`, matching `az`
/// (`crates/tk-agents/src/az.rs::DEFAULT_NORMALISE_Q`).
const DEFAULT_NORMALISE_Q: bool = false;
/// Default for `--opening-plies`: no random opening, bit-for-bit the
/// behaviour before this option existed (Fase 7, Bloque C, sub-paso C2).
const DEFAULT_OPENING_PLIES: u16 = 0;
/// Default for `--temperature`: `0.0` means argmax, bit-for-bit the
/// behaviour before this option existed.
const DEFAULT_TEMPERATURE: f32 = 0.0;
/// Default for `--temperature-plies`: `0` means temperature sampling never
/// applies, regardless of `--temperature`.
const DEFAULT_TEMPERATURE_PLIES: u16 = 0;
/// Ceiling on `--opening-plies`. Not a rules limit -- `kazakh` has no short
/// games -- but a sanity cap: a "random opening" of hundreds of half-moves
/// is not an opening, it is most of a game with no search signal in it, and
/// every opening length this project has actually measured or used is
/// 4-8 plies (Fase 7, Bloque A/C). Chosen generously above that so it never
/// gets in the way of a legitimate experiment, only a mistyped flag.
const MAX_OPENING_PLIES: u16 = 40;

/// CLI arguments for `tk-selfplay`.
#[derive(Parser)]
#[command(
    name = "tk-selfplay",
    version,
    about = "Parallel self-play dataset generator (Fase 5, Paso 5)"
)]
struct Cli {
    /// Path to the `.safetensors` policy/value/margin network to self-play
    /// with. Mutually exclusive with `--rollout`, and exactly one of the two
    /// is required.
    #[arg(long)]
    net: Option<PathBuf>,
    /// Evaluate leaves with a uniformly random rollout
    /// (`tk_search::mcts::UniformRollout`) instead of a network: no `.safetensors`
    /// is loaded at all. A network-free cold start for bootstrapping the
    /// very first dataset before any network has been trained
    /// (`docs/history/fase-5.md` Step 6). With this mode the root's Gumbel
    /// top-*k* sampling draws from uniform priors (rollout has nothing else
    /// to offer), so the resulting policy target carries only the signal
    /// `completedQ` (the simulated outcomes) provides, not a learned
    /// policy's -- a legitimate bootstrap, not a substitute for a trained
    /// network. Mutually exclusive with `--net`, and exactly one of the two
    /// is required.
    #[arg(long)]
    rollout: bool,
    /// Where to write the resulting self-play dataset (`.tksp`).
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
    /// Rescale `completedQ` into `[0, 1]` before Gumbel's `sigma` transform
    /// (`tk_search::mcts::GumbelOptions::normalise_q`; see that field's doc
    /// comment). Off by default, same criterion: a change of playing
    /// strength moves only behind an SPRT.
    #[arg(long, default_value_t = DEFAULT_NORMALISE_Q)]
    normalise_q: bool,
    /// Number of half-moves to play uniformly at random from the legal
    /// moves, with no search, at the start of every game; none of them are
    /// recorded in the dataset. `0` (the default) reproduces today's
    /// behaviour bit for bit: every game in a run starting from the exact
    /// same position was the diagnosed lack of opening diversity this option
    /// exists to fix (Fase 7, Bloque C, sub-paso C2, `docs/history/fase-7.md`).
    /// Rejected above `MAX_OPENING_PLIES` (see that constant's doc comment
    /// for why).
    #[arg(long, default_value_t = DEFAULT_OPENING_PLIES)]
    opening_plies: u16,
    /// Softmax temperature for move choice after the opening
    /// (`selfplay::SelfplayConfig::temperature`). `0.0` (the default) means
    /// argmax, i.e. `report.best_move`, exactly like before this option
    /// existed. `> 0.0` samples from `softmax(policy_logits / temperature)`
    /// instead; the recorded policy target is unaffected either way.
    /// Rejected if negative or non-finite (`NaN`/`±inf`): both would
    /// silently be treated as "no temperature" by the `> 0.0` check in
    /// `selfplay::play_game` otherwise, and a misspelled flag deserves a
    /// clear error, not a run that quietly ignores it.
    #[arg(long, default_value_t = DEFAULT_TEMPERATURE)]
    temperature: f32,
    /// Ply ceiling (absolute ply of the game, counting any random opening
    /// plies) under which `--temperature` sampling applies; argmax always
    /// applies from this ply onward. `0` (the default) means temperature
    /// sampling never applies, regardless of `--temperature`.
    #[arg(long, default_value_t = DEFAULT_TEMPERATURE_PLIES)]
    temperature_plies: u16,
    /// Print extra timing statistics (positions/second, share of time spent
    /// inside the leaf evaluator -- the network, or `UniformRollout` with
    /// `--rollout` --, mean time per evaluation): the measurement
    /// `docs/history/fase-5.md` Step 5 requires before deciding whether
    /// batched inference is worth implementing.
    #[arg(long)]
    stats: bool,
}

/// Turns the CLI's two evaluator flags (`--net`, `--rollout`) into the
/// single [`selfplay::EvalSource`] the self-play engine actually needs,
/// rejecting the two ways of misusing them: neither given (no evaluator to
/// play with) or both given (ambiguous which one wins).
///
/// # Errors
///
/// A human-readable message (in Spanish, matching every other user-facing
/// error in this binary) if `net`/`rollout` do not select exactly one
/// source.
fn eval_source_from_cli(
    net: Option<PathBuf>,
    rollout: bool,
) -> Result<selfplay::EvalSource, String> {
    match (net, rollout) {
        (Some(path), false) => Ok(selfplay::EvalSource::Net(path)),
        (None, true) => Ok(selfplay::EvalSource::Rollout),
        (Some(_), true) => {
            Err("--net y --rollout son mutuamente excluyentes: usa solo uno".to_string())
        }
        (None, false) => Err(
            "hace falta --net <ruta> o --rollout: no se indicó ninguna fuente de evaluación"
                .to_string(),
        ),
    }
}

/// Validates `--opening-plies` against [`MAX_OPENING_PLIES`] (see that
/// constant's doc comment for why the cap exists).
///
/// # Errors
///
/// A human-readable message naming both the value received and the limit,
/// if `plies` exceeds [`MAX_OPENING_PLIES`].
fn validate_opening_plies(plies: u16) -> Result<(), String> {
    if plies > MAX_OPENING_PLIES {
        Err(format!(
            "--opening-plies debe ser <= {MAX_OPENING_PLIES}, se recibió {plies}: una apertura \
             aleatoria más larga que eso no es una apertura"
        ))
    } else {
        Ok(())
    }
}

/// Validates `--temperature`: it feeds a `> 0.0` check
/// (`selfplay::play_game`) that silently treats a negative or non-finite
/// value as "no temperature", so both are rejected here instead, loudly.
///
/// # Errors
///
/// A human-readable message naming the value received, if `temperature` is
/// negative or not finite (`NaN`/`±inf`).
fn validate_temperature(temperature: f32) -> Result<(), String> {
    if !temperature.is_finite() || temperature < 0.0 {
        Err(format!(
            "--temperature debe ser un número finito >= 0.0, se recibió {temperature}"
        ))
    } else {
        Ok(())
    }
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
    let tag = match selfplay_dataset::RulesetTag::of(&rs) {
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

    // Both checks below exist so a mistyped flag fails fast and loudly
    // instead of quietly doing something other than what was asked --
    // Fase 7, Bloque C revisión: `--temperature` accepted negative and
    // `NaN` values and treated them as "no temperature" in silence (the
    // `> 0.0` check in `selfplay::play_game`), and `--opening-plies` had no
    // ceiling at all.
    if let Err(msg) = validate_opening_plies(cli.opening_plies) {
        eprintln!("{msg}");
        std::process::exit(2);
    }
    if let Err(msg) = validate_temperature(cli.temperature) {
        eprintln!("{msg}");
        std::process::exit(2);
    }

    // Same validation `crates/tk-agents/src/spec.rs` applies to the `az`
    // agent's `m`/`simulations` (`BuildError::BadValue`): with `--m 1`,
    // `MctsSearcher::search_gumbel`'s `while candidates.len() > 1` loop
    // (`crates/tk-search/src/mcts/gumbel.rs`) never runs, so no simulation happens
    // at all and every game silently self-distills the network's raw policy
    // instead of an improved one -- an expensive way to produce a useless
    // dataset. `--simulations 0` is the same failure by a different door.
    if cli.m < 2 {
        eprintln!("--m debe ser mayor o igual que 2: con --m 1 no se ejecuta ninguna simulación");
        std::process::exit(2);
    }
    if cli.simulations == 0 {
        eprintln!("--simulations debe ser mayor que 0: con --simulations 0 no se ejecuta ninguna simulación");
        std::process::exit(2);
    }

    let source = match eval_source_from_cli(cli.net, cli.rollout) {
        Ok(source) => source,
        Err(msg) => {
            eprintln!("{msg}");
            std::process::exit(2);
        }
    };

    // Fail fast on a broken `.safetensors` before spawning any worker thread, even
    // though each thread loads its own copy later (`selfplay::run`'s doc
    // comment): a bad path/file should not surface only after some threads
    // have already started playing games.
    if let selfplay::EvalSource::Net(path) = &source {
        if let Err(err) = PolicyValueNet::load(path) {
            eprintln!("no se puede cargar la red {}: {err}", path.display());
            std::process::exit(1);
        }
    }

    let cfg = selfplay::SelfplayConfig {
        ruleset: rs,
        games: cli.games,
        threads: cli.threads,
        seed: cli.seed,
        source,
        gumbel: GumbelOptions {
            root_simulations: cli.simulations,
            m: cli.m,
            c_visit: cli.c_visit,
            c_scale: cli.c_scale,
            c_puct: cli.c_puct,
            c_base: None,
            terminal_value: TerminalValue::default(),
            normalise_q: cli.normalise_q,
            early_stop: None,
        },
        opening_plies: cli.opening_plies,
        temperature: cli.temperature,
        temperature_plies: cli.temperature_plies,
    };

    let wall_start = Instant::now();
    let (records, stats) = selfplay::run(&cfg);
    let wall_nanos = wall_start.elapsed().as_nanos().max(1);

    if let Err(err) = selfplay_dataset::write_dataset(&cli.out, tag, AZ_INPUT_LEN, &records) {
        eprintln!("no se puede escribir {}: {err}", cli.out.display());
        std::process::exit(1);
    }
    let bytes = std::fs::metadata(&cli.out).map(|m| m.len()).unwrap_or(0);

    // Read the just-written file's header back and check it against its body
    // (length and CRC-32, `selfplay_dataset::read_header`): the dataset is training
    // input for a separate process (Python), so catching a corrupt write
    // here, immediately, is far cheaper than discovering it mid-training.
    // This does not parse the body into records (that would defeat the
    // point of `write_dataset` streaming instead of holding everything in
    // memory at once) -- the byte-for-byte round trip is covered by
    // `selfplay_dataset`'s own tests instead.
    if let Err(err) = selfplay_dataset::read_header(&cli.out) {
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
        let pct_search = 100.0 - pct_inference;
        println!(
            "{pos_per_sec:.1} posiciones/s, {} evaluaciones de hoja, reparto {pct_inference:.1}% inferencia / {pct_search:.1}% búsqueda, {mean_inference_ns:.0} ns/evaluación media",
            stats.evaluations
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Field-by-field comparison of a `write_dataset`/`read_dataset` round
    /// trip, tolerant of [`selfplay_dataset::Record::root_value`]'s quantization
    /// ([`selfplay_dataset::ROOT_VALUE_SCALE`]): every other field must match exactly.
    /// A blanket `assert_eq!(read_records, records)` would be wrong now that
    /// `root_value` round-trips through a lossy fixed-point encoding by
    /// design, not by bug -- `selfplay_dataset`'s own tests already check that
    /// `<= 1e-4` tolerance directly.
    fn assert_round_trip_matches(
        records: &[selfplay_dataset::Record],
        read_records: &[selfplay_dataset::Record],
    ) {
        assert_eq!(records.len(), read_records.len());
        for (orig, back) in records.iter().zip(read_records.iter()) {
            assert_eq!(orig.input, back.input);
            assert_eq!(orig.policy, back.policy);
            assert_eq!(orig.result, back.result);
            assert_eq!(orig.margin, back.margin);
            assert_eq!(orig.ply, back.ply);
            assert_eq!(orig.game_id, back.game_id);
            assert_eq!(orig.flags, back.flags);
            assert!(
                (orig.root_value - back.root_value).abs() <= 1e-4,
                "root_value round trip error too big: {} vs {}",
                orig.root_value,
                back.root_value
            );
        }
    }

    fn fixture_path() -> PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/tk-net/tests/fixtures/dummy.safetensors")
    }

    /// End-to-end test of `main`'s real path: `selfplay::run` produces
    /// records, `selfplay_dataset::write_dataset` writes them, and reading them back
    /// with `selfplay_dataset::read_dataset` gives exactly the same records --
    /// `main` itself only checks the header (`selfplay_dataset::read_header`, faster
    /// and streaming), but this test is what makes sure that shortcut is
    /// safe: the full body really does round-trip.
    #[test]
    fn run_write_read_round_trip_matches_the_real_main_path() {
        let rs = Ruleset::bestemshi();
        let tag = selfplay_dataset::RulesetTag::of(&rs).expect("bestemshi has a dataset tag");
        let cfg = selfplay::SelfplayConfig {
            ruleset: rs,
            games: 2,
            threads: 1,
            seed: 5,
            source: selfplay::EvalSource::Net(fixture_path()),
            gumbel: GumbelOptions {
                root_simulations: 8,
                m: 16,
                c_visit: 50.0,
                c_scale: 1.0,
                c_puct: 1.5,
                c_base: None,
                terminal_value: TerminalValue::default(),
                normalise_q: false,
                early_stop: None,
            },
            opening_plies: 0,
            temperature: 0.0,
            temperature_plies: 0,
        };

        let (records, stats) = selfplay::run(&cfg);
        assert!(!records.is_empty());
        assert_eq!(stats.games, 2);

        let out = std::env::temp_dir().join(format!(
            "tk-selfplay-main-e2e-{}-{}.tksp",
            std::process::id(),
            line!()
        ));
        selfplay_dataset::write_dataset(&out, tag, AZ_INPUT_LEN, &records).expect("write");
        let (header, read_records) = selfplay_dataset::read_dataset(&out).expect("read");

        assert_eq!(header.record_count as usize, records.len());
        assert_eq!(header.input_len, AZ_INPUT_LEN as u32);
        assert_round_trip_matches(&records, &read_records);
        // The first record is the initial position, encoded with `encode_az`
        // whichever network plays.
        let first = &read_records[0];
        assert_eq!(first.ply, 0);
        assert_eq!(
            first.input,
            tk_nnue::az_encoding::encode_az(&rs, &tk_core::Position::initial(&rs)).to_vec()
        );

        std::fs::remove_file(&out).ok();
    }

    /// Same end-to-end round trip as
    /// `run_write_read_round_trip_matches_the_real_main_path`, but with
    /// `--rollout` (`EvalSource::Rollout`): no network is loaded at all.
    #[test]
    fn run_write_read_round_trip_works_with_rollout_too() {
        let rs = Ruleset::bestemshi();
        let tag = selfplay_dataset::RulesetTag::of(&rs).expect("bestemshi has a dataset tag");
        let cfg = selfplay::SelfplayConfig {
            ruleset: rs,
            games: 2,
            threads: 1,
            seed: 5,
            source: selfplay::EvalSource::Rollout,
            gumbel: GumbelOptions {
                root_simulations: 8,
                m: 16,
                c_visit: 50.0,
                c_scale: 1.0,
                c_puct: 1.5,
                c_base: None,
                terminal_value: TerminalValue::default(),
                normalise_q: false,
                early_stop: None,
            },
            opening_plies: 0,
            temperature: 0.0,
            temperature_plies: 0,
        };

        let (records, stats) = selfplay::run(&cfg);
        assert!(!records.is_empty());
        assert_eq!(stats.games, 2);

        let out = std::env::temp_dir().join(format!(
            "tk-selfplay-main-e2e-rollout-{}-{}.tksp",
            std::process::id(),
            line!()
        ));
        selfplay_dataset::write_dataset(&out, tag, AZ_INPUT_LEN, &records).expect("write");
        let (header, read_records) = selfplay_dataset::read_dataset(&out).expect("read");

        assert_eq!(header.record_count as usize, records.len());
        assert_round_trip_matches(&records, &read_records);

        std::fs::remove_file(&out).ok();
    }

    #[test]
    fn eval_source_from_cli_accepts_net_only() {
        let path = fixture_path();
        match eval_source_from_cli(Some(path.clone()), false) {
            Ok(selfplay::EvalSource::Net(got)) => assert_eq!(got, path),
            other => panic!("expected Ok(EvalSource::Net(..)), got {other:?}"),
        }
    }

    #[test]
    fn eval_source_from_cli_accepts_rollout_only() {
        match eval_source_from_cli(None, true) {
            Ok(selfplay::EvalSource::Rollout) => {}
            other => panic!("expected Ok(EvalSource::Rollout), got {other:?}"),
        }
    }

    #[test]
    fn eval_source_from_cli_rejects_neither() {
        assert!(eval_source_from_cli(None, false).is_err());
    }

    #[test]
    fn eval_source_from_cli_rejects_both() {
        assert!(eval_source_from_cli(Some(fixture_path()), true).is_err());
    }

    #[test]
    fn validate_opening_plies_accepts_the_default_and_the_cap() {
        assert!(validate_opening_plies(DEFAULT_OPENING_PLIES).is_ok());
        assert!(validate_opening_plies(MAX_OPENING_PLIES).is_ok());
    }

    #[test]
    fn validate_opening_plies_rejects_above_the_cap() {
        assert!(validate_opening_plies(MAX_OPENING_PLIES + 1).is_err());
    }

    #[test]
    fn validate_temperature_accepts_zero_and_positive_finite_values() {
        assert!(validate_temperature(DEFAULT_TEMPERATURE).is_ok());
        assert!(validate_temperature(1.0).is_ok());
    }

    #[test]
    fn validate_temperature_rejects_negative_nan_and_infinite() {
        assert!(validate_temperature(-1.0).is_err());
        assert!(validate_temperature(f32::NAN).is_err());
        assert!(validate_temperature(f32::INFINITY).is_err());
        assert!(validate_temperature(f32::NEG_INFINITY).is_err());
    }
}
