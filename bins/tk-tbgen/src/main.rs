//! `tk-tbgen`: offline generator for `tk-tablebase` endgame layers (ADR
//! 0014, `docs/plans/fase-3.md` Paso 3).
//!
//! Drives [`tk_tablebase::solve_layer`] layer by layer, in ascending `s`
//! order (ADR 0014 D3: a layer's captures only ever reach a *lower* `s`, so
//! every layer below the one being solved must already be resolved),
//! persisting each one with [`tk_tablebase::format::write_layer`] (D5)
//! before moving on to the next. A layer can take hours to generate (plan
//! Fase 3, Paso 3), so this binary supports resuming: a layer already on
//! disk whose checksum validates and whose header matches what this run
//! expects is loaded instead of regenerated.
//!
//! Run `bins/tk-tools tablebase-stats` first (ADR 0014 D6): this binary does
//! not measure anything on its own and will happily start solving a layer
//! that does not fit the machine's memory.

use std::path::{Path, PathBuf};
use std::time::Instant;

use clap::Parser;
use tk_core::Ruleset;
use tk_tablebase::format::{read_layer, write_layer, Header, RulesetTag, FORMAT_VERSION};
use tk_tablebase::{layer_len, solve_layer};

/// CLI arguments for `tk-tbgen`.
#[derive(Parser)]
#[command(
    name = "tk-tbgen",
    version,
    about = "Generate tk-tablebase endgame layers offline (Fase 3, ADR 0014)"
)]
struct Cli {
    /// Rule set to generate layers for. Only `bestemshi` is supported today:
    /// `tk-tablebase`'s canonical index and [`RulesetTag`] do not cover
    /// tuzdik-enabled rule sets yet (ADR 0014 D2).
    #[arg(long, default_value = "bestemshi")]
    ruleset: String,
    /// First layer (stones in play) to generate. Every layer below this one
    /// must already exist on disk with a header and checksum that validate:
    /// solving any layer can need *any* lower layer a capture reaches, not
    /// just the adjacent one.
    #[arg(long, default_value_t = 0)]
    from_layer: u32,
    /// Last layer to generate (inclusive). Defaults to the rule set's total
    /// stone count (the initial position's own layer).
    #[arg(long)]
    to_layer: Option<u32>,
    /// Directory layer files are written under, one `<ruleset>/<s>.tbz` per
    /// layer (ADR 0014 D5, `docs/tablebase-format.md`).
    #[arg(long, default_value = "experiments/tablebases")]
    out_dir: PathBuf,
}

/// Path `write_layer`/`read_layer` use for layer `s` of `ruleset_name` under
/// `out_dir` (ADR 0014 D5): `<out_dir>/<ruleset_name>/<s>.tbz`.
fn layer_path(out_dir: &Path, ruleset_name: &str, s: u32) -> PathBuf {
    out_dir.join(ruleset_name).join(format!("{s}.tbz"))
}

/// Loads `path` if it already holds a valid layer file for exactly
/// `(ruleset, s, expected_entries)`: right format version and rule-set tag
/// (checked by [`read_layer`] itself), right `s`, right entry count, and a
/// checksum that validates. Used both to decide whether `--from-layer`'s
/// dependency layers are available and whether a layer in the requested
/// range can be skipped (resuming).
///
/// A layer that fails to read, or reads but does not match what this run
/// expects (wrong `s`/entry count -- e.g. a stale file from a different
/// rule set placed under the same path by mistake), is treated the same as
/// "not present": `None`, never a hard error here, so the caller decides
/// what a missing dependency vs. a resumable layer each mean.
fn existing_layer_is_valid(
    path: &Path,
    ruleset: RulesetTag,
    s: u32,
    expected_entries: u64,
) -> Option<Vec<i16>> {
    let (header, values) = read_layer(path).ok()?;
    if header.ruleset == ruleset && header.s == s && header.entries == expected_entries {
        Some(values)
    } else {
        None
    }
}

fn main() {
    let cli = Cli::parse();

    let Some(rs) = Ruleset::by_name(&cli.ruleset) else {
        eprintln!("unknown ruleset {:?}", cli.ruleset);
        std::process::exit(2);
    };
    let ruleset_tag = if cli.ruleset == "bestemshi" {
        RulesetTag::Bestemshi
    } else {
        eprintln!(
            "tk-tbgen only supports bestemshi today (tk-tablebase's canonical index and \
             RulesetTag do not cover tuzdik-enabled rule sets yet, ADR 0014 D2); got {:?}",
            cli.ruleset
        );
        std::process::exit(2);
    };

    let total = u32::from(rs.total_stones());
    let to_layer = cli.to_layer.unwrap_or(total);
    if to_layer > total {
        eprintln!(
            "--to-layer {to_layer} is beyond {}'s total stone count ({total})",
            cli.ruleset
        );
        std::process::exit(2);
    }
    if cli.from_layer > to_layer {
        eprintln!(
            "--from-layer {} is beyond --to-layer {to_layer}",
            cli.from_layer
        );
        std::process::exit(2);
    }

    let ruleset_dir = cli.out_dir.join(&cli.ruleset);
    if let Err(e) = std::fs::create_dir_all(&ruleset_dir) {
        eprintln!("cannot create output directory {ruleset_dir:?}: {e}");
        std::process::exit(1);
    }

    let mut layers: Vec<Vec<i16>> = Vec::with_capacity(to_layer as usize + 1);
    let run_started = Instant::now();

    for s in 0..=to_layer {
        let Some(expected_entries) = layer_len(rs.pits_per_side, s) else {
            eprintln!("s={s}: layer size not representable by tk-tablebase's index (too large)");
            std::process::exit(1);
        };
        let path = layer_path(&cli.out_dir, &cli.ruleset, s);

        if s < cli.from_layer {
            match existing_layer_is_valid(&path, ruleset_tag, s, expected_entries) {
                Some(values) => {
                    println!(
                        "s={s}: loaded from disk ({}), required as a dependency below --from-layer {}",
                        path.display(),
                        cli.from_layer
                    );
                    layers.push(values);
                }
                None => {
                    eprintln!(
                        "s={s}: --from-layer {} requires this layer already on disk with a \
                         valid header and checksum at {}, but it is missing or invalid",
                        cli.from_layer,
                        path.display()
                    );
                    std::process::exit(1);
                }
            }
            continue;
        }

        if let Some(values) = existing_layer_is_valid(&path, ruleset_tag, s, expected_entries) {
            println!(
                "s={s}: already on disk with a valid checksum, skipping ({})",
                path.display()
            );
            layers.push(values);
            continue;
        }

        let started = Instant::now();
        let values = solve_layer(&rs, s, &layers);
        let elapsed = started.elapsed();
        let nonzero = values.iter().filter(|&&v| v != 0).count();

        let header = Header {
            version: FORMAT_VERSION,
            ruleset: ruleset_tag,
            s,
            entries: values.len() as u64,
            checksum: 0, // recomputed by write_layer
        };
        if let Err(e) = write_layer(&path, &header, &values) {
            eprintln!("s={s}: failed to write {}: {e}", path.display());
            std::process::exit(1);
        }

        println!(
            "s={s}: {} entries, {nonzero} non-zero, {:.2}s -> {}",
            values.len(),
            elapsed.as_secs_f64(),
            path.display()
        );

        layers.push(values);
    }

    println!(
        "tk-tbgen: done, layers {}..={to_layer} in {:.2}s total",
        cli.from_layer,
        run_started.elapsed().as_secs_f64()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_path_matches_the_adr_0014_d5_layout() {
        let path = layer_path(Path::new("experiments/tablebases"), "bestemshi", 7);
        assert_eq!(
            path,
            PathBuf::from("experiments/tablebases/bestemshi/7.tbz")
        );
    }

    /// A file that does not exist at all is "not present", not an error.
    #[test]
    fn a_missing_file_is_not_a_valid_existing_layer() {
        let path = std::env::temp_dir().join(format!(
            "tk-tbgen-missing-{}-{}.tbz",
            std::process::id(),
            line!()
        ));
        assert!(existing_layer_is_valid(&path, RulesetTag::Bestemshi, 3, 40).is_none());
    }

    /// A valid file for a *different* `s` (e.g. a stale layer left over from
    /// a previous, differently-scoped run) must not be accepted as a match
    /// for the `s` this run is asking about -- it is silently regenerated
    /// instead of corrupting the requested layer.
    #[test]
    fn a_valid_layer_for_a_different_s_is_rejected() {
        let path = std::env::temp_dir().join(format!(
            "tk-tbgen-wrong-s-{}-{}.tbz",
            std::process::id(),
            line!()
        ));
        let values = vec![0i16; 6];
        let header = Header {
            version: FORMAT_VERSION,
            ruleset: RulesetTag::Bestemshi,
            s: 2,
            entries: values.len() as u64,
            checksum: 0,
        };
        write_layer(&path, &header, &values).expect("write");

        assert!(existing_layer_is_valid(&path, RulesetTag::Bestemshi, 3, 6).is_none());
        assert!(existing_layer_is_valid(&path, RulesetTag::Bestemshi, 2, 6).is_some());

        std::fs::remove_file(&path).ok();
    }

    /// A corrupted file (checksum no longer matches) is treated as "not
    /// present" too, so a resumed run regenerates it instead of silently
    /// trusting corrupt data.
    #[test]
    fn a_corrupted_layer_is_rejected() {
        let path = std::env::temp_dir().join(format!(
            "tk-tbgen-corrupt-{}-{}.tbz",
            std::process::id(),
            line!()
        ));
        let values = vec![1i16, -2, 3];
        let header = Header {
            version: FORMAT_VERSION,
            ruleset: RulesetTag::Bestemshi,
            s: 1,
            entries: values.len() as u64,
            checksum: 0,
        };
        write_layer(&path, &header, &values).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        let last = raw.len() - 1;
        raw[last] ^= 0xFF;
        std::fs::write(&path, &raw).expect("corrupt");

        assert!(existing_layer_is_valid(&path, RulesetTag::Bestemshi, 1, 3).is_none());

        std::fs::remove_file(&path).ok();
    }
}
