//! `tk-tbgen`: offline generator for `tk-tablebase` endgame layers (ADR
//! 0014, `docs/plans/fase-3.md` Paso 3).
//!
//! Drives [`tk_tablebase::solve_layer`] layer by layer, in ascending `s`
//! order (ADR 0014 D3: a layer's captures only ever reach a *lower* `s`, so
//! every layer below the one being solved must already be resolved) and,
//! within a layer, `kazan_blanco` by `kazan_blanco` (ADR 0014, 2026-09-15
//! addendum: the sub-graphs for different `kazan_blanco` values are
//! completely independent, so each is solved and persisted on its own
//! before the next one is even built), persisting each sub-graph with
//! [`tk_tablebase::format::write_layer`] (D5) before moving on to the next.
//! A layer can take hours to generate (plan Fase 3, Paso 3), so this binary
//! supports resuming: a sub-graph already on disk whose checksum validates
//! and whose header matches what this run expects is loaded instead of
//! regenerated.
//!
//! Peak memory is *not* bounded to one sub-graph: `layers` below keeps every
//! already-resolved `kazan_blanco` sub-graph of every layer `s' <= s`
//! resident (2 bytes/entry each, `i16`), because solving a higher layer can
//! need any lower one a capture reaches, and nothing is ever freed once
//! loaded or generated. Only the single sub-graph being solved *right now*
//! additionally uses [`tk_tablebase::fixpoint`]'s heavier per-entry state
//! (`bins/tk-tools`' `tablebase-stats` estimates that at roughly 230
//! bytes/entry). A generator that read lower layers back from disk on
//! demand instead of caching them all in RAM would make the original
//! "disk cost, not peak-RAM cost" promise of the 2026-09-15 addendum true;
//! this round does not implement that -- it is future work, not a hidden
//! bug (see `bins/tk-tools`' `tablebase-stats`, which accounts for this
//! real memory model when deciding whether a layer fits).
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
    /// Directory layer files are written under, one
    /// `<ruleset>/<s>/<kazan_blanco>.tbz` per sub-graph (ADR 0014 D5 as
    /// updated by the 2026-09-15 addendum, `docs/tablebase-format.md`).
    #[arg(long, default_value = "experiments/tablebases")]
    out_dir: PathBuf,
}

/// Path `write_layer`/`read_layer` use for the `kazan_blanco` sub-graph of
/// layer `s` of `ruleset_name` under `out_dir` (ADR 0014 D5, 2026-09-15
/// addendum): `<out_dir>/<ruleset_name>/<s>/<kazan_blanco>.tbz`.
fn layer_path(out_dir: &Path, ruleset_name: &str, s: u32, kazan_blanco: u16) -> PathBuf {
    out_dir
        .join(ruleset_name)
        .join(s.to_string())
        .join(format!("{kazan_blanco}.tbz"))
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

    let mut layers: Vec<Vec<Vec<i16>>> = Vec::with_capacity(to_layer as usize + 1);
    let run_started = Instant::now();

    for s in 0..=to_layer {
        let Some(expected_entries) = layer_len(rs.pits_per_side, s) else {
            eprintln!("s={s}: layer size not representable by tk-tablebase's index (too large)");
            std::process::exit(1);
        };
        let max_kazan_blanco = rs.total_stones() - s as u16;

        let s_dir = ruleset_dir.join(s.to_string());
        if let Err(e) = std::fs::create_dir_all(&s_dir) {
            eprintln!("cannot create output directory {s_dir:?}: {e}");
            std::process::exit(1);
        }

        let layer_started = Instant::now();
        let mut per_kazan: Vec<Vec<i16>> = Vec::with_capacity(max_kazan_blanco as usize + 1);
        let mut generated = 0usize;
        let mut trivial = 0usize;

        for kazan_blanco in 0..=max_kazan_blanco {
            let path = layer_path(&cli.out_dir, &cli.ruleset, s, kazan_blanco);

            if s < cli.from_layer {
                match existing_layer_is_valid(&path, ruleset_tag, s, expected_entries) {
                    Some(values) => per_kazan.push(values),
                    None => {
                        eprintln!(
                            "s={s} kazan_blanco={kazan_blanco}: --from-layer {} requires this \
                             sub-graph already on disk with a valid header and checksum at {}, \
                             but it is missing or invalid",
                            cli.from_layer,
                            path.display()
                        );
                        std::process::exit(1);
                    }
                }
                continue;
            }

            if let Some(values) = existing_layer_is_valid(&path, ruleset_tag, s, expected_entries) {
                per_kazan.push(values);
                continue;
            }

            // Trivial by threshold (solve_layer's own cheap shortcut, no
            // graph built) is a property of kazan_blanco/kazan_negro versus
            // rs.win_threshold(), checked *before* solving -- not "every
            // resolved value happens to be zero", which a genuine,
            // non-trivial sub-graph can also produce if the rules force a
            // draw everywhere in it (a coincidence, not the threshold
            // shortcut).
            let captured_total = rs.total_stones() - s as u16;
            let kazan_negro = captured_total - kazan_blanco;
            let is_trivial_by_threshold =
                kazan_blanco >= rs.win_threshold() || kazan_negro >= rs.win_threshold();

            let values = solve_layer(&rs, s, kazan_blanco, &layers);
            if is_trivial_by_threshold {
                trivial += 1;
            }
            generated += 1;

            let header = Header {
                version: FORMAT_VERSION,
                ruleset: ruleset_tag,
                s,
                entries: values.len() as u64,
                checksum: 0, // recomputed by write_layer
            };
            if let Err(e) = write_layer(&path, &header, &values) {
                eprintln!(
                    "s={s} kazan_blanco={kazan_blanco}: failed to write {}: {e}",
                    path.display()
                );
                std::process::exit(1);
            }

            per_kazan.push(values);
        }

        if s < cli.from_layer {
            println!(
                "s={s}: {} sub-graph(s) loaded from disk, required as a dependency below \
                 --from-layer {}",
                per_kazan.len(),
                cli.from_layer
            );
        } else {
            println!(
                "s={s}: {} sub-graph(s) total, {generated} generated ({trivial} trivial by \
                 threshold), {:.2}s",
                per_kazan.len(),
                layer_started.elapsed().as_secs_f64()
            );
        }

        layers.push(per_kazan);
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
        let path = layer_path(Path::new("experiments/tablebases"), "bestemshi", 7, 12);
        assert_eq!(
            path,
            PathBuf::from("experiments/tablebases/bestemshi/7/12.tbz")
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
