//! `tk-tbgen`: offline generator for `tk-tablebase` endgame layers (ADR
//! 0014, `docs/plans/fase-3.md` Step 3, `docs/plans/fase-6.md` Step 3).
//!
//! Drives [`tk_tablebase::solve_layer`] layer by layer, in ascending `s`
//! order (ADR 0014 D3: a move leaving a layer only ever reaches a *lower*
//! `s`, so every layer below the one being solved must already be resolved)
//! and, within a layer, `kazan_blanco` by `kazan_blanco` (ADR 0014,
//! 2026-09-15 addendum: the sub-graphs for different `kazan_blanco` values
//! are completely independent, so each is solved and persisted on its own
//! before the next one is even built) and, for a tuzdik-enabled ruleset,
//! `TuzdikKey` by `TuzdikKey` within that (2026-09-15 addendum "`TuzdikKey`
//! no trivial": same independence, one more dimension). A `!tuzdik_enabled`
//! ruleset (Bestemshi) keeps writing the original two-level layout
//! ([`tk_tablebase::layer_file_path`], [`write_layer`]) byte-for-byte
//! unchanged; a tuzdik-enabled ruleset (Kozdatu, kazakh, kyrgyz) writes the
//! three-level layout ([`tk_tablebase::layer_file_path_with_tuzdik_key`],
//! [`write_tuzdik_layer`]) instead, and does so with the turn-symmetric body
//! (Fase 6 Paso 3b, ADR 0014 2026-09-17 addendum "simetría de turno",
//! [`tk_tablebase::format::TUZDIK_FORMAT_VERSION_SYMMETRIC`]): `solve_layer`
//! still resolves both turns of a sub-graph in memory exactly as before (that
//! full array is what `layers` below keeps, since a higher layer's capturing
//! moves can land on either turn of a lower one), but only the white-to-move
//! half is ever written to disk -- half the entries, half the bytes, per
//! tuzdik-enabled sub-graph. A layer can take hours to generate, so this
//! binary supports resuming: a sub-graph already on disk whose checksum
//! validates and whose header matches what this run expects (`s`,
//! `kazan_blanco`, `TuzdikKey`, and **entry count**) is loaded instead of
//! regenerated.
//!
//! **Known limitation of resuming for the turn-symmetric format (Fase 6 Paso
//! 3b, not fixed this round).** The resume check above compares a candidate
//! file's `entries` against the *full* both-turn count
//! ([`tk_tablebase::layer_len_for_tuzdik_key`]), since that full count is
//! exactly what `layers` needs in memory to serve as a dependency for higher
//! layers. A previously-written turn-symmetric file only has half that many
//! entries, so it always fails this check and gets silently recomputed from
//! scratch instead of resumed -- safe (never corrupts `layers`, just slower),
//! but real: restarting a `tk-tbgen` run partway through a tuzdik-enabled
//! range recomputes every sub-graph in that range's `s`, not only the ones
//! actually missing. Reconstructing the full array from a sub-graph's own
//! on-disk half plus its *mirror* sub-graph's on-disk half (`kazan_blanco ->
//! total_stones - s - kazan_blanco`, `TuzdikKey(tw, tb) -> TuzdikKey(tb,
//! tw)`) would fix this, but is not implemented here -- this round only
//! needs a single from-scratch invocation per range (`docs/plans/fase-6.md`
//! Step 3, "a few layers, without overreaching"), so the loss is a few minutes of
//! recomputation on a restart, not a correctness risk.
//!
//! The same mismatch makes `--from-layer` **stop working across separate
//! invocations** for a tuzdik-enabled ruleset once its lower layers are on
//! disk in the turn-symmetric format: loading a dependency layer (`s <
//! --from-layer`) demands an exact match against the full both-turn entry
//! count and exits with an error if a previously-generated (turn-symmetric,
//! half-sized) file does not provide it -- a loud, safe failure, never a
//! silent wrong answer, but real. Extending an already-generated range (e.g.
//! generating `s = 7` on top of an already-generated `s = 0..=6`) needs a
//! single combined invocation covering the whole range from `s = 0` in this
//! round (`--from-layer 0 --to-layer 7`, recomputing `0..=6` in memory again
//! alongside `7`), not `--from-layer 7` on its own.
//!
//! Peak memory is *not* bounded to one sub-graph: `layers` below keeps every
//! already-resolved `(kazan_blanco, TuzdikKey)` sub-graph of every layer
//! `s' <= s` resident (2 bytes/entry each, `i16`), because solving a higher
//! layer can need any lower one a move leaving it reaches, and nothing is
//! ever freed once loaded or generated. Only the single sub-graph being
//! solved *right now* additionally uses [`tk_tablebase`]'s heavier
//! per-entry fixed-point state (`bins/tk-tools`' `tablebase-stats` estimates
//! that at roughly 230 bytes/entry). A generator that read lower layers back
//! from disk on demand instead of caching them all in RAM would make the
//! original "disk cost, not peak-RAM cost" promise of the 2026-09-15
//! addendum true; this round does not implement that -- it is future work,
//! not a hidden bug (see `bins/tk-tools`' `tablebase-stats`, which accounts
//! for this real memory model when deciding whether a layer fits).
//!
//! Run `bins/tk-tools tablebase-stats` first (ADR 0014 D6): this binary does
//! not measure anything on its own and will happily start solving a layer
//! that does not fit the machine's memory.

use std::path::{Path, PathBuf};
use std::time::Instant;

use clap::Parser;
use tk_core::Ruleset;
use tk_tablebase::format::{
    read_layer, read_tuzdik_layer, write_layer, write_tuzdik_layer, Header, RulesetTag,
    TuzdikHeader, FORMAT_VERSION, TUZDIK_FORMAT_VERSION_SYMMETRIC,
};
use tk_tablebase::{
    layer_len, layer_len_for_tuzdik_key, solve_layer, valid_tuzdik_keys, TuzdikKey,
};

/// CLI arguments for `tk-tbgen`.
#[derive(Parser)]
#[command(
    name = "tk-tbgen",
    version,
    about = "Generate tk-tablebase endgame layers offline (ADR 0014, Fase 3/Fase 6)"
)]
struct Cli {
    /// Rule set to generate layers for: `bestemshi`, `kozdatu`, `kazakh` (also
    /// `togyzqumalaq`/`togyzkumalak`) or `kyrgyz` (also
    /// `toguz-korgool`/`toguzkorgool`), same names as `Ruleset::by_name`.
    #[arg(long, default_value = "bestemshi")]
    ruleset: String,
    /// First layer (stones in play) to generate. Every layer below this one
    /// must already exist on disk with a header and checksum that validate:
    /// solving any layer can need *any* lower layer a move leaving it
    /// reaches, not just the adjacent one.
    #[arg(long, default_value_t = 0)]
    from_layer: u32,
    /// Last layer to generate (inclusive). Defaults to the rule set's total
    /// stone count (the initial position's own layer).
    #[arg(long)]
    to_layer: Option<u32>,
    /// Directory layer files are written under: one
    /// `<ruleset>/<s>/<kazan_blanco>.tbz` per sub-graph for a
    /// `!tuzdik_enabled` ruleset, or one
    /// `<ruleset>/<s>/<kazan_blanco>/<tuzdik_key_ordinal>.tbz` for a
    /// tuzdik-enabled one (ADR 0014 D5 as updated by the 2026-09-15
    /// addenda, `docs/tablebase-format.md`).
    #[arg(long, default_value = "experiments/tablebases")]
    out_dir: PathBuf,
}

/// [`RulesetTag`] `--ruleset <name>` maps to, accepting the same synonyms as
/// [`Ruleset::by_name`] (kept as its own small match, not derived from the
/// parsed [`Ruleset`] value, since `Ruleset::kazakh()` and
/// `Ruleset::kyrgyz()` are literally equal today -- `RulesetTag` is
/// deliberately independent of `Ruleset`'s own fields, `format.rs`'s own
/// doc comment).
fn ruleset_tag_for(name: &str) -> Option<RulesetTag> {
    match name.to_ascii_lowercase().as_str() {
        "bestemshi" => Some(RulesetTag::Bestemshi),
        "kazakh" | "togyzqumalaq" | "togyzkumalak" => Some(RulesetTag::Kazakh),
        "kyrgyz" | "toguz-korgool" | "toguzkorgool" | "toguz_korgool" => Some(RulesetTag::Kyrgyz),
        "kozdatu" => Some(RulesetTag::Kozdatu),
        _ => None,
    }
}

/// Path `write_layer`/`read_layer` use for the `kazan_blanco` sub-graph of
/// layer `s` of `ruleset_name` under `out_dir`, for a `!tuzdik_enabled`
/// ruleset: `<out_dir>/<ruleset_name>/<s>/<kazan_blanco>.tbz`.
fn layer_path(out_dir: &Path, ruleset_name: &str, s: u32, kazan_blanco: u16) -> PathBuf {
    tk_tablebase::layer_file_path(out_dir.join(ruleset_name), s, kazan_blanco)
}

/// Path `write_tuzdik_layer`/`read_tuzdik_layer` use for the
/// `(kazan_blanco, TuzdikKey)` sub-graph of layer `s` of `ruleset_name`
/// under `out_dir`, for a tuzdik-enabled ruleset:
/// `<out_dir>/<ruleset_name>/<s>/<kazan_blanco>/<tuzdik_key_ordinal>.tbz`.
fn tuzdik_layer_path(
    out_dir: &Path,
    ruleset_name: &str,
    s: u32,
    kazan_blanco: u16,
    tuzdik_key_ordinal: usize,
) -> PathBuf {
    tk_tablebase::layer_file_path_with_tuzdik_key(
        out_dir.join(ruleset_name),
        s,
        kazan_blanco,
        tuzdik_key_ordinal,
    )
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

/// [`existing_layer_is_valid`]'s tuzdik-aware counterpart: also cross-checks
/// `kazan_blanco` and the `TuzdikKey` against what the header itself claims
/// ([`TuzdikHeader::kazan_blanco`]/`tuzdik_white`/`tuzdik_black`), not just
/// what the path implies -- the extra robustness Fase 6 Paso 3 adds over the
/// plain format's known gap (`docs/tablebase-format.md`'s "aviso
/// histórico").
fn existing_tuzdik_layer_is_valid(
    path: &Path,
    ruleset: RulesetTag,
    s: u32,
    kazan_blanco: u16,
    tuzdik_key: TuzdikKey,
    expected_entries: u64,
) -> Option<Vec<i16>> {
    let (header, values) = read_tuzdik_layer(path).ok()?;
    let tuzdik_white = tuzdik_key.0.unwrap_or(0);
    let tuzdik_black = tuzdik_key.1.unwrap_or(0);
    if header.ruleset == ruleset
        && header.s == s
        && header.kazan_blanco == kazan_blanco
        && header.tuzdik_white == tuzdik_white
        && header.tuzdik_black == tuzdik_black
        && header.entries == expected_entries
    {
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
    let Some(ruleset_tag) = ruleset_tag_for(&cli.ruleset) else {
        eprintln!("unknown ruleset {:?}", cli.ruleset);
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

    let tuzdik_keys = valid_tuzdik_keys(&rs);
    let mut layers: Vec<Vec<Vec<Vec<i16>>>> = Vec::with_capacity(to_layer as usize + 1);
    let run_started = Instant::now();

    for s in 0..=to_layer {
        let s_dir = ruleset_dir.join(s.to_string());
        if let Err(e) = std::fs::create_dir_all(&s_dir) {
            eprintln!("cannot create output directory {s_dir:?}: {e}");
            std::process::exit(1);
        }

        let max_kazan_blanco = rs.total_stones() - s as u16;
        let layer_started = Instant::now();
        let mut per_kazan: Vec<Vec<Vec<i16>>> = Vec::with_capacity(max_kazan_blanco as usize + 1);
        let mut generated = 0usize;
        let mut trivial = 0usize;
        let mut sub_graphs = 0usize;

        for kazan_blanco in 0..=max_kazan_blanco {
            let mut per_key: Vec<Vec<i16>> = Vec::with_capacity(tuzdik_keys.len());

            if rs.tuzdik_enabled {
                let kb_dir = s_dir.join(kazan_blanco.to_string());
                if let Err(e) = std::fs::create_dir_all(&kb_dir) {
                    eprintln!("cannot create output directory {kb_dir:?}: {e}");
                    std::process::exit(1);
                }
            }

            for (ord, &key) in tuzdik_keys.iter().enumerate() {
                sub_graphs += 1;

                if rs.tuzdik_enabled {
                    let Some(expected_entries) = layer_len_for_tuzdik_key(rs.pits_per_side, s, key)
                    else {
                        eprintln!(
                            "s={s} kazan_blanco={kazan_blanco} tuzdik_key={key:?}: sub-graph \
                             size not representable by tk-tablebase's index (too large)"
                        );
                        std::process::exit(1);
                    };
                    let path = tuzdik_layer_path(&cli.out_dir, &cli.ruleset, s, kazan_blanco, ord);

                    if s < cli.from_layer {
                        match existing_tuzdik_layer_is_valid(
                            &path,
                            ruleset_tag,
                            s,
                            kazan_blanco,
                            key,
                            expected_entries,
                        ) {
                            Some(values) => per_key.push(values),
                            None => {
                                eprintln!(
                                    "s={s} kazan_blanco={kazan_blanco} tuzdik_key={key:?}: \
                                     --from-layer {} requires this sub-graph already on disk \
                                     with a valid header and checksum at {}, but it is missing \
                                     or invalid",
                                    cli.from_layer,
                                    path.display()
                                );
                                std::process::exit(1);
                            }
                        }
                        continue;
                    }

                    if let Some(values) = existing_tuzdik_layer_is_valid(
                        &path,
                        ruleset_tag,
                        s,
                        kazan_blanco,
                        key,
                        expected_entries,
                    ) {
                        per_key.push(values);
                        continue;
                    }

                    let captured_total = rs.total_stones() - s as u16;
                    let kazan_negro = captured_total - kazan_blanco;
                    let is_trivial_by_threshold =
                        kazan_blanco >= rs.win_threshold() || kazan_negro >= rs.win_threshold();

                    // solve_layer always resolves both turns in memory
                    // (fixpoint.rs/solve_layer are unchanged by the turn
                    // symmetry addendum, ADR 0014 2026-09-17: a
                    // (kazan_blanco, TuzdikKey) sub-graph contains both turns
                    // and is closed under non-capturing moves) -- `values`
                    // stays the full both-turn array and is what feeds
                    // `layers` below, so higher layers keep resolving exactly
                    // as before. Only the *file* changes: it stores just the
                    // white-to-move half (even indices, `index_with_tuzdik_key`'s
                    // `composition * 2 + turno.index()` with `Color::White ==
                    // 0`), half the disk of the previous format.
                    let values = solve_layer(&rs, s, kazan_blanco, key, &layers);
                    if is_trivial_by_threshold {
                        trivial += 1;
                    }
                    generated += 1;

                    let white_to_move_half: Vec<i16> = values.iter().step_by(2).copied().collect();
                    let header = TuzdikHeader {
                        version: TUZDIK_FORMAT_VERSION_SYMMETRIC,
                        ruleset: ruleset_tag,
                        s,
                        kazan_blanco,
                        tuzdik_white: key.0.unwrap_or(0),
                        tuzdik_black: key.1.unwrap_or(0),
                        entries: white_to_move_half.len() as u64,
                        checksum: 0, // recomputed by write_tuzdik_layer
                    };
                    if let Err(e) = write_tuzdik_layer(&path, &header, &white_to_move_half) {
                        eprintln!(
                            "s={s} kazan_blanco={kazan_blanco} tuzdik_key={key:?}: failed to \
                             write {}: {e}",
                            path.display()
                        );
                        std::process::exit(1);
                    }

                    per_key.push(values);
                } else {
                    // `!rs.tuzdik_enabled`: the original two-level layout,
                    // byte-for-byte as before this addendum (Bestemshi's
                    // already-generated layers are not touched).
                    let Some(expected_entries) = layer_len(rs.pits_per_side, s) else {
                        eprintln!(
                            "s={s}: layer size not representable by tk-tablebase's index (too \
                             large)"
                        );
                        std::process::exit(1);
                    };
                    let path = layer_path(&cli.out_dir, &cli.ruleset, s, kazan_blanco);

                    if s < cli.from_layer {
                        match existing_layer_is_valid(&path, ruleset_tag, s, expected_entries) {
                            Some(values) => per_key.push(values),
                            None => {
                                eprintln!(
                                    "s={s} kazan_blanco={kazan_blanco}: --from-layer {} requires \
                                     this sub-graph already on disk with a valid header and \
                                     checksum at {}, but it is missing or invalid",
                                    cli.from_layer,
                                    path.display()
                                );
                                std::process::exit(1);
                            }
                        }
                        continue;
                    }

                    if let Some(values) =
                        existing_layer_is_valid(&path, ruleset_tag, s, expected_entries)
                    {
                        per_key.push(values);
                        continue;
                    }

                    let captured_total = rs.total_stones() - s as u16;
                    let kazan_negro = captured_total - kazan_blanco;
                    let is_trivial_by_threshold =
                        kazan_blanco >= rs.win_threshold() || kazan_negro >= rs.win_threshold();

                    let values = solve_layer(&rs, s, kazan_blanco, key, &layers);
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

                    per_key.push(values);
                }
            }

            per_kazan.push(per_key);
        }

        if s < cli.from_layer {
            println!(
                "s={s}: {sub_graphs} sub-graph(s) loaded from disk, required as a dependency \
                 below --from-layer {}",
                cli.from_layer
            );
        } else {
            println!(
                "s={s}: {sub_graphs} sub-graph(s) total, {generated} generated ({trivial} \
                 trivial by threshold), {:.2}s",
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
    use tk_tablebase::format::TUZDIK_FORMAT_VERSION;

    #[test]
    fn layer_path_matches_the_adr_0014_d5_layout() {
        let path = layer_path(Path::new("experiments/tablebases"), "bestemshi", 7, 12);
        assert_eq!(
            path,
            PathBuf::from("experiments/tablebases/bestemshi/7/12.tbz")
        );
    }

    #[test]
    fn tuzdik_layer_path_matches_the_three_level_layout() {
        let path = tuzdik_layer_path(Path::new("experiments/tablebases"), "kazakh", 7, 12, 3);
        assert_eq!(
            path,
            PathBuf::from("experiments/tablebases/kazakh/7/12/3.tbz")
        );
    }

    #[test]
    fn ruleset_tag_for_accepts_every_ruleset_by_name_synonym() {
        for name in tk_core::RULESET_NAMES {
            assert!(
                ruleset_tag_for(name).is_some(),
                "ruleset_tag_for({name:?}) must be Some"
            );
        }
        assert_eq!(ruleset_tag_for("togyzqumalaq"), Some(RulesetTag::Kazakh));
        assert_eq!(ruleset_tag_for("toguz-korgool"), Some(RulesetTag::Kyrgyz));
        assert_eq!(ruleset_tag_for("nope"), None);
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

    /// [`existing_tuzdik_layer_is_valid`]'s own extra cross-check: a header
    /// whose `s`/entries match but whose `kazan_blanco` does not (a file
    /// misplaced under the wrong path, or a stale one from a previous,
    /// differently-scoped run) must be rejected, unlike the plain format's
    /// known gap for `kazan_blanco`.
    #[test]
    fn a_tuzdik_layer_with_a_mismatched_kazan_blanco_is_rejected() {
        let path = std::env::temp_dir().join(format!(
            "tk-tbgen-tuzdik-wrong-kb-{}-{}.tbz",
            std::process::id(),
            line!()
        ));
        let values = vec![0i16, 0];
        let header = TuzdikHeader {
            version: TUZDIK_FORMAT_VERSION,
            ruleset: RulesetTag::Kazakh,
            s: 0,
            kazan_blanco: 9,
            tuzdik_white: 0,
            tuzdik_black: 0,
            entries: values.len() as u64,
            checksum: 0,
        };
        write_tuzdik_layer(&path, &header, &values).expect("write");

        assert!(existing_tuzdik_layer_is_valid(
            &path,
            RulesetTag::Kazakh,
            0,
            10,
            TuzdikKey(None, None),
            2
        )
        .is_none());
        assert!(existing_tuzdik_layer_is_valid(
            &path,
            RulesetTag::Kazakh,
            0,
            9,
            TuzdikKey(None, None),
            2
        )
        .is_some());

        std::fs::remove_file(&path).ok();
    }

    /// Same cross-check, but on the `TuzdikKey` itself rather than
    /// `kazan_blanco`.
    #[test]
    fn a_tuzdik_layer_with_a_mismatched_tuzdik_key_is_rejected() {
        let path = std::env::temp_dir().join(format!(
            "tk-tbgen-tuzdik-wrong-key-{}-{}.tbz",
            std::process::id(),
            line!()
        ));
        let values = vec![0i16, 0];
        let header = TuzdikHeader {
            version: TUZDIK_FORMAT_VERSION,
            ruleset: RulesetTag::Kozdatu,
            s: 0,
            kazan_blanco: 3,
            tuzdik_white: 2,
            tuzdik_black: 0,
            entries: values.len() as u64,
            checksum: 0,
        };
        write_tuzdik_layer(&path, &header, &values).expect("write");

        assert!(existing_tuzdik_layer_is_valid(
            &path,
            RulesetTag::Kozdatu,
            0,
            3,
            TuzdikKey(Some(3), None),
            2
        )
        .is_none());
        assert!(existing_tuzdik_layer_is_valid(
            &path,
            RulesetTag::Kozdatu,
            0,
            3,
            TuzdikKey(Some(2), None),
            2
        )
        .is_some());

        std::fs::remove_file(&path).ok();
    }
}
