//! Search-time probe into on-disk tablebase layers (ADR 0014, Fase 3 Paso 4;
//! tuzdik-aware layers added Fase 6 Paso 3e).
//!
//! Loads whichever sub-graph files `tk-tbgen` has written under a ruleset
//! directory, lazily and on demand: a search only pays for the sub-graphs a
//! real game actually reaches. For a `!tuzdik_enabled` ruleset (Bestemshi)
//! that is one `(s, kazan_blanco)` file per sub-graph
//! ([`crate::layer_file_path`], `docs/tablebase-format.md`), read exactly as
//! before this addendum -- Bestemshi's already-generated and verified layers
//! are not touched. For a tuzdik-enabled ruleset (Kozdatu, kazakh, kyrgyz)
//! it is one `(s, kazan_blanco, TuzdikKey)` file
//! ([`crate::layer_file_path_with_tuzdik_key`]), whose header
//! ([`crate::format::TuzdikHeader`]) carries `kazan_blanco`/`tuzdik_white`/
//! `tuzdik_black` explicitly, so a read cross-checks the header's own
//! fields against what the query expects instead of trusting the path a
//! sub-graph happens to sit at (same defence the plain header already
//! applies to `s`). A missing, unreadable, corrupt, or wrong-ruleset-shaped
//! file (`root` pointed at data generated for a different `pits_per_side`,
//! e.g. `TbPath` left at Bestemshi data while playing Kozdatu) is treated
//! the same as "not covered" -- tables are optional, loaded by path, like
//! `tk-eval` weights (ADR 0014 D1).
//!
//! **Turn symmetry (Fase 6 Paso 3b, ADR 0014 2026-09-17 addendum).** A
//! tuzdik-aware file's own `version`
//! ([`crate::format::TUZDIK_FORMAT_VERSION`] vs.
//! [`crate::format::TUZDIK_FORMAT_VERSION_SYMMETRIC`]) decides how
//! [`Probe::margin_with_tuzdik`] reads it: the former stores both turns
//! directly (indexed by `pos.side()` exactly as always); the latter stores
//! only the white-to-move half, so a black-to-move query is mirrored
//! (`crate::mirror_hoyos`, `crate::mirror_tuzdik_key`, `kazan_blanco ->
//! total_stones - s - kazan_blanco`) to its white-to-move equivalent and
//! looked up in the *mirror* sub-graph's own file instead -- same value, no
//! sign change (a table value is stones the side *to move* still wins, and
//! mirroring never changes who that is relative to the mirrored board).
//!
//! Two known limitations, not fixed here: the in-memory caches never evict
//! (a long game or gauntlet that visits many distinct sub-graphs keeps every
//! one of them loaded for the `Searcher`'s/agent's lifetime; fine at
//! today's scale -- Bestemshi `s <= 20`, kazakh `s = 0..6` -- revisit if it
//! ever isn't); and a table's value assumes unbounded search depth, so it
//! can disagree with the real game's outcome on a position that would only
//! resolve by hitting `Ruleset::max_plies` (D4's "cycle with no forced
//! escape" convention scores it `0`, but `max_plies` termination instead
//! awards each row to its own side) -- astronomically unlikely to matter in
//! practice for a `max_plies` in the hundreds and a covered layer this
//! small, but not something this module checks for.

use std::collections::HashMap;
use std::path::PathBuf;

use tk_core::{Color, Position, Ruleset, Score};

use crate::canonical_index::{
    index, index_with_tuzdik_key, layer_len_for_tuzdik_key, layer_len_for_tuzdik_key_symmetric,
    mirror_hoyos, mirror_tuzdik_key,
};
use crate::format::{
    layer_file_path, layer_file_path_with_tuzdik_key, read_layer, read_tuzdik_layer,
    TUZDIK_FORMAT_VERSION, TUZDIK_FORMAT_VERSION_SYMMETRIC,
};
use crate::{tuzdik_key_index, TuzdikKey};

/// Cache entry type for [`Probe::tuzdik_cache`]: the sub-graph's own file
/// `version` alongside its values (`None` if the sub-graph was looked up and
/// found unavailable), keyed by `(s, kazan_blanco, TuzdikKey)`.
type TuzdikCache = HashMap<(u32, u16, TuzdikKey), Option<(u32, Vec<i16>)>>;

/// Lazily loads and caches tablebase layers rooted at one ruleset
/// directory, e.g. `data/tablebases/bestemshi`.
pub struct Probe {
    root: PathBuf,
    /// `!tuzdik_enabled` sub-graphs, keyed `(s, kazan_blanco)`
    /// ([`crate::layer_file_path`]).
    cache: HashMap<(u32, u16), Option<Vec<i16>>>,
    /// `tuzdik_enabled` sub-graphs, keyed `(s, kazan_blanco, TuzdikKey)`
    /// ([`crate::layer_file_path_with_tuzdik_key`]). A separate map from
    /// `cache` rather than a shared one keyed on `TuzdikKey(None, None)` for
    /// the plain case: the two layouts live in independent on-disk formats
    /// ([`crate::format::FORMAT_VERSION`] vs.
    /// [`crate::format::TUZDIK_FORMAT_VERSION`]/
    /// [`crate::format::TUZDIK_FORMAT_VERSION_SYMMETRIC`]) and this keeps that
    /// separation obvious at the cache level too. The cached tuple also keeps
    /// the file's own `version` (Fase 6 Paso 3b): [`Probe::margin_with_tuzdik`]
    /// needs it to decide whether the sub-graph stores both turns directly or
    /// only the white-to-move half.
    tuzdik_cache: TuzdikCache,
    /// Largest `s` (stones on board) with a layer directory under `root`,
    /// read once on the first probe. Positions above it are answered
    /// `None` without touching the caches or the file system: without this
    /// cutoff every distinct `(s, kazan_blanco, TuzdikKey)` of a midgame
    /// position cost a failed file open before its `None` was cached, which
    /// made a probing search ~5× slower per leaf (roadmap 3.10 pilot,
    /// 2026-09-28). `Some(None)` means no layer directory exists at all.
    max_s: Option<Option<u32>>,
}

impl Probe {
    /// `root` is a ruleset directory (ADR 0014 D5); nothing is read from
    /// disk until the first [`Probe::probe`] that needs it.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Probe {
            root: root.into(),
            cache: HashMap::new(),
            tuzdik_cache: HashMap::new(),
            max_s: None,
        }
    }

    /// Largest generated `s` under `root` (see [`Probe`]'s `max_s` field),
    /// scanned from the numeric sub-directory names on first use.
    fn max_generated_s(&mut self) -> Option<u32> {
        if self.max_s.is_none() {
            let found = std::fs::read_dir(&self.root).ok().and_then(|entries| {
                entries
                    .filter_map(|e| e.ok())
                    .filter(|e| e.path().is_dir())
                    .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
                    .max()
            });
            self.max_s = Some(found);
        }
        self.max_s.flatten()
    }

    /// Exact score for `pos` from the side-to-move's perspective (ADR 0014
    /// D2: `Score::from_stones(kazan_propio - kazan_rival + valor_tabla)`),
    /// or `None` if `pos`'s layer was never generated / isn't under `root`.
    ///
    /// Bifurcates on `rs.tuzdik_enabled` (Fase 6 Paso 3e): Bestemshi
    /// (`!tuzdik_enabled`) reads the original two-level layout exactly as
    /// before (`Probe::margin_plain`); a tuzdik-enabled ruleset reads the
    /// three-level layout instead (`Probe::margin_with_tuzdik`).
    pub fn probe(&mut self, rs: &Ruleset, pos: &Position) -> Option<Score> {
        let s = u32::from(pos.stones_on_board(rs));
        if s > self.max_generated_s()? {
            return None;
        }
        let kazan_blanco = u16::from(pos.kazan(Color::White));

        let margin = if rs.tuzdik_enabled {
            self.margin_with_tuzdik(rs, pos, s, kazan_blanco)?
        } else {
            self.margin_plain(rs, pos, s, kazan_blanco)?
        };

        let own = i32::from(pos.kazan(pos.side()));
        let rival = i32::from(pos.kazan(pos.side().opponent()));
        let stones = i16::try_from(own - rival + i32::from(margin)).ok()?;
        Some(Score::from_stones(stones))
    }

    /// Stone margin for a `!tuzdik_enabled` ruleset (Bestemshi): the
    /// original `Probe::probe` body, unchanged behaviour, factored out so
    /// [`Probe::probe`] can bifurcate on `rs.tuzdik_enabled`.
    ///
    /// A tablebase loaded for the wrong ruleset must report "not covered",
    /// never panic or silently index with the wrong board shape.
    /// `expected_len`/`values.len()` below catches most mismatches, but not
    /// every one: `layer_len(p, 0) == 2` for every `p` (an empty board has
    /// exactly one composition, times two turns, no matter how many pits it
    /// has), so a Bestemshi `s = 0` file loaded by mistake for a Kozdatu
    /// position would pass this length check by coincidence. [`Probe::layer`]
    /// guards against that specifically, by comparing the file's
    /// `RulesetTag` against `rs.pits_per_side` directly.
    fn margin_plain(
        &mut self,
        rs: &Ruleset,
        pos: &Position,
        s: u32,
        kazan_blanco: u16,
    ) -> Option<i16> {
        let expected_len = crate::layer_len(rs.pits_per_side, s)?;
        let values = self.layer(s, kazan_blanco, rs.pits_per_side)?;
        if values.len() as u64 != expected_len {
            return None;
        }

        let pits_per_side = rs.pits_per_side as usize;
        let hoyos = &pos.pits()[..2 * pits_per_side];
        let idx = index(hoyos, pos.side());
        values.get(idx).copied()
    }

    /// Stone margin for a tuzdik-enabled ruleset (Kozdatu, kazakh, kyrgyz):
    /// derives `pos`'s [`TuzdikKey`] from its own tuzdik pits and loads the
    /// matching `(s, kazan_blanco, TuzdikKey)` sub-graph
    /// ([`Probe::tuzdik_layer`]).
    ///
    /// Bifurcates on the file's own `version` (Fase 6 Paso 3b, ADR 0014
    /// 2026-09-17 addendum "simetría de turno"), not on any assumption baked
    /// into the query: [`crate::format::TUZDIK_FORMAT_VERSION`] stores both
    /// turns directly, so `pos.side()` indexes into it exactly as before
    /// ([`index_with_tuzdik_key`]); [`crate::format::TUZDIK_FORMAT_VERSION_SYMMETRIC`]
    /// stores only the white-to-move half, so a black-to-move `pos` is
    /// answered by mirroring it (`mirror_hoyos`, `mirror_tuzdik_key`, and
    /// `kazan_blanco -> total_stones - s - kazan_blanco`) to its
    /// white-to-move equivalent and looking *that* up in the *mirror*
    /// sub-graph's own file instead -- the value is identical, not negated
    /// (ADR 0014 D2: a table value is stones the side *to move* still wins,
    /// and mirroring never changes who that is relative to the mirrored
    /// board). A missing, wrong-version, or invalid mirror file is "not
    /// covered", same conservative default as everywhere else in this module.
    fn margin_with_tuzdik(
        &mut self,
        rs: &Ruleset,
        pos: &Position,
        s: u32,
        kazan_blanco: u16,
    ) -> Option<i16> {
        let key = TuzdikKey(pos.tuzdik(Color::White), pos.tuzdik(Color::Black));
        let ordinal = tuzdik_key_index(rs, key)?;
        let pits_per_side = rs.pits_per_side;
        let (version, values) = self.tuzdik_layer(s, kazan_blanco, key, ordinal, pits_per_side)?;

        match version {
            v if v == TUZDIK_FORMAT_VERSION => {
                let expected_len = layer_len_for_tuzdik_key(pits_per_side, s, key)?;
                if values.len() as u64 != expected_len {
                    return None;
                }
                let hoyos = &pos.pits()[..2 * pits_per_side as usize];
                let idx = index_with_tuzdik_key(hoyos, pos.side(), key, pits_per_side);
                values.get(idx).copied()
            }
            v if v == TUZDIK_FORMAT_VERSION_SYMMETRIC => {
                let expected_len = layer_len_for_tuzdik_key_symmetric(pits_per_side, s, key)?;
                if values.len() as u64 != expected_len {
                    return None;
                }
                match pos.side() {
                    Color::White => {
                        let hoyos = &pos.pits()[..2 * pits_per_side as usize];
                        let idx =
                            index_with_tuzdik_key(hoyos, Color::White, key, pits_per_side) / 2;
                        values.get(idx).copied()
                    }
                    Color::Black => {
                        let total_stones = rs.total_stones();
                        let mirror_kazan_blanco = total_stones - s as u16 - kazan_blanco;
                        let mirror_key = mirror_tuzdik_key(key);
                        let mirror_ordinal = tuzdik_key_index(rs, mirror_key)?;
                        let (mirror_version, mirror_values) = self.tuzdik_layer(
                            s,
                            mirror_kazan_blanco,
                            mirror_key,
                            mirror_ordinal,
                            pits_per_side,
                        )?;
                        if mirror_version != TUZDIK_FORMAT_VERSION_SYMMETRIC {
                            // An inconsistent directory (own file symmetric,
                            // mirror file missing/different version): treated
                            // as "not covered" rather than guessed at.
                            return None;
                        }
                        let mirror_expected_len =
                            layer_len_for_tuzdik_key_symmetric(pits_per_side, s, mirror_key)?;
                        if mirror_values.len() as u64 != mirror_expected_len {
                            return None;
                        }
                        let hoyos = &pos.pits()[..2 * pits_per_side as usize];
                        let mirrored_hoyos = mirror_hoyos(hoyos, pits_per_side);
                        let idx = index_with_tuzdik_key(
                            &mirrored_hoyos[..2 * pits_per_side as usize],
                            Color::White,
                            mirror_key,
                            pits_per_side,
                        ) / 2;
                        mirror_values.get(idx).copied()
                    }
                }
            }
            _ => None,
        }
    }

    /// Returns the cached (or freshly loaded) layer values for
    /// `(s, kazan_blanco)`, `None` if that sub-graph is not available or was
    /// written for a different `pits_per_side` than `pits_per_side`.
    fn layer(&mut self, s: u32, kazan_blanco: u16, pits_per_side: u8) -> Option<&[i16]> {
        let key = (s, kazan_blanco);
        if !self.cache.contains_key(&key) {
            let path = layer_file_path(&self.root, s, kazan_blanco);
            let loaded = read_layer(&path)
                .ok()
                .filter(|(header, _)| {
                    header.s == s && header.ruleset.pits_per_side() == pits_per_side
                })
                .map(|(_, values)| values);
            self.cache.insert(key, loaded);
        }
        self.cache.get(&key).and_then(|v| v.as_deref())
    }

    /// Returns the cached (or freshly loaded) `(version, values)` for
    /// `(s, kazan_blanco, tuzdik_key)`, `None` if that sub-graph is not
    /// available or its header disagrees with what was asked for.
    ///
    /// Validates against [`crate::format::TuzdikHeader`]'s own fields (`s`,
    /// `pits_per_side` via `ruleset`, `kazan_blanco`,
    /// `tuzdik_white`/`tuzdik_black`), not the path a sub-graph happens to
    /// sit at (task instruction: "usa esos campos para validar lo que lees,
    /// no la ruta") -- a misplaced or stale file is rejected instead of
    /// silently trusted, the same defence [`Probe::layer`] already gives the
    /// plain format against a mismatched `pits_per_side`. The returned
    /// `version` is [`read_tuzdik_layer`]'s own (either
    /// [`crate::format::TUZDIK_FORMAT_VERSION`] or
    /// [`crate::format::TUZDIK_FORMAT_VERSION_SYMMETRIC`], Fase 6 Paso 3b) --
    /// [`Probe::margin_with_tuzdik`] is the only caller that interprets it.
    fn tuzdik_layer(
        &mut self,
        s: u32,
        kazan_blanco: u16,
        tuzdik_key: TuzdikKey,
        tuzdik_key_ordinal: usize,
        pits_per_side: u8,
    ) -> Option<(u32, &[i16])> {
        let cache_key = (s, kazan_blanco, tuzdik_key);
        if !self.tuzdik_cache.contains_key(&cache_key) {
            let path =
                layer_file_path_with_tuzdik_key(&self.root, s, kazan_blanco, tuzdik_key_ordinal);
            let tuzdik_white = tuzdik_key.0.unwrap_or(0);
            let tuzdik_black = tuzdik_key.1.unwrap_or(0);
            let loaded = read_tuzdik_layer(&path)
                .ok()
                .filter(|(header, _)| {
                    header.s == s
                        && header.ruleset.pits_per_side() == pits_per_side
                        && header.kazan_blanco == kazan_blanco
                        && header.tuzdik_white == tuzdik_white
                        && header.tuzdik_black == tuzdik_black
                })
                .map(|(header, values)| (header.version, values));
            self.tuzdik_cache.insert(cache_key, loaded);
        }
        self.tuzdik_cache
            .get(&cache_key)
            .and_then(|v| v.as_ref())
            .map(|(version, values)| (*version, values.as_slice()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{
        write_layer, write_tuzdik_layer, Header, RulesetTag, TuzdikHeader, FORMAT_VERSION,
        TUZDIK_FORMAT_VERSION, TUZDIK_FORMAT_VERSION_SYMMETRIC,
    };
    use crate::{
        decode_with_tuzdik_key, layer_file_path_with_tuzdik_key, layer_len,
        layer_len_for_tuzdik_key, solve_layer, valid_tuzdik_keys,
    };

    /// A rule set small enough to solve a whole layer in a test: one pit
    /// per side, two stones each (matches `solve.rs::tests::toy_ruleset`'s
    /// pattern, defined locally here since that one is private to its own
    /// module's tests).
    fn toy_ruleset() -> Ruleset {
        Ruleset {
            pits_per_side: 1,
            initial_stones: 2,
            tuzdik_enabled: false,
            tuzdik_mandatory: true,
            tuzdik_target_count: 3,
            forbid_last_pit_tuzdik: true,
            forbid_symmetric_tuzdik: true,
            tuzdik_captures_on_creation: true,
            capture_leaves_one: false,
            max_plies: 500,
            repetition_draw: true,
        }
    }

    /// A tuzdik-enabled toy rule set, `pits_per_side = 7` so it is
    /// [`RulesetTag::Kozdatu`]-shaped for [`Probe::tuzdik_layer`]'s
    /// `pits_per_side` cross-check, but with a much smaller `initial_stones`
    /// than the real [`tk_core::Ruleset::kozdatu`] so a whole `s = 0` layer
    /// (every `kazan_blanco`, every valid [`TuzdikKey`]) solves fast enough
    /// for a unit test.
    fn toy_tuzdik_ruleset() -> Ruleset {
        Ruleset {
            pits_per_side: 7,
            initial_stones: 2,
            tuzdik_enabled: true,
            tuzdik_mandatory: true,
            tuzdik_target_count: 3,
            forbid_last_pit_tuzdik: true,
            forbid_symmetric_tuzdik: true,
            tuzdik_captures_on_creation: true,
            capture_leaves_one: false,
            max_plies: 500,
            repetition_draw: true,
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "tk-tablebase-probe-{tag}-{}-{}",
            std::process::id(),
            line!()
        ))
    }

    fn remove_dir(path: &PathBuf) {
        std::fs::remove_dir_all(path).ok();
    }

    #[test]
    fn probes_a_position_covered_by_a_written_layer() {
        // `pits_per_side` must match the real Bestemshi's (`5`, not
        // `toy_ruleset`'s `1`): `Probe::layer` now checks the query's
        // `pits_per_side` against `RulesetTag::Bestemshi`'s own, so a hit
        // here must actually look Bestemshi-shaped, unlike the
        // deliberately-mismatched rulesets in the tests below.
        let rs = Ruleset {
            pits_per_side: 5,
            ..toy_ruleset()
        };
        let root = temp_dir("hit");
        let s = 1u32;
        let kazan_blanco = 1u16;

        let no_tuzdik = crate::TuzdikKey(None, None);
        // s = 0 is a dependency of s = 1's capturing moves.
        let mut layers: Vec<Vec<Vec<Vec<i16>>>> = Vec::new();
        let max_kb0 = rs.total_stones();
        let mut per_kazan0 = Vec::new();
        for kb in 0..=max_kb0 {
            per_kazan0.push(vec![solve_layer(&rs, 0, kb, no_tuzdik, &layers)]);
        }
        layers.push(per_kazan0);

        let values = solve_layer(&rs, s, kazan_blanco, no_tuzdik, &layers);
        let header = Header {
            version: FORMAT_VERSION,
            ruleset: RulesetTag::Bestemshi,
            s,
            entries: values.len() as u64,
            checksum: 0,
        };
        let path = layer_file_path(&root, s, kazan_blanco);
        std::fs::create_dir_all(path.parent().expect("has a parent")).expect("mkdir");
        write_layer(&path, &header, &values).expect("write");

        // Build a Position that decodes to a valid index of this sub-graph:
        // s = 1, kazan_blanco = 1, kazan_negro = total_stones - s -
        // kazan_blanco = 20 - 1 - 1 = 18.
        let kazan_negro = rs.total_stones() - s as u16 - kazan_blanco;
        let n = layer_len(rs.pits_per_side, s).expect("small layer") as usize;
        assert!(n > 0);
        let idx = 0usize;
        let (hoyos, side) = crate::decode(idx, s, rs.pits_per_side);
        let pos = Position::from_parts(
            &rs,
            &hoyos[..rs.total_pits()],
            [kazan_blanco as u8, kazan_negro as u8],
            [0, 0],
            side,
            0,
        );

        let mut probe = Probe::new(&root);
        let score = probe.probe(&rs, &pos);

        let margin = i32::from(values[idx]);
        let own = i32::from(pos.kazan(pos.side()));
        let rival = i32::from(pos.kazan(pos.side().opponent()));
        let expected = Score::from_stones(i16::try_from(own - rival + margin).expect("fits"));
        assert_eq!(score, Some(expected));

        remove_dir(&root);
    }

    #[test]
    fn a_layer_written_for_a_different_pits_per_side_is_rejected_even_when_lengths_coincide() {
        // Reproduces the bug class a `TbPath`/`tb=` pointed at the wrong
        // ruleset's data can hit, in the one case the entry-count check in
        // `probe` cannot catch on its own: `s = 0`. `layer_len(p, 0) == 2`
        // for every `p` (an empty board has exactly one composition, times
        // two turns, no matter how many pits it has), so a file written for
        // a small Bestemshi-shaped toy ruleset (`pits_per_side = 1`) and
        // loaded by mistake for a much wider board (`pits_per_side = 7`,
        // Kozdatu-shaped) would pass the length check by coincidence.
        // Without the explicit `pits_per_side` guard in `Probe::layer`, this
        // would silently return whatever value sits at index 0/1 of the
        // wrong file instead of reporting "not covered".
        let written_for = toy_ruleset(); // pits_per_side = 1
        let root = temp_dir("wrong-pits-per-side-s0");
        let s = 0u32;
        let kazan_blanco = 0u16;

        let values = solve_layer(
            &written_for,
            s,
            kazan_blanco,
            crate::TuzdikKey(None, None),
            &[],
        );
        assert_eq!(values.len(), 2, "s = 0 always has exactly 2 entries");
        let header = Header {
            version: FORMAT_VERSION,
            ruleset: RulesetTag::Bestemshi,
            s,
            entries: values.len() as u64,
            checksum: 0,
        };
        let path = layer_file_path(&root, s, kazan_blanco);
        std::fs::create_dir_all(path.parent().expect("has a parent")).expect("mkdir");
        write_layer(&path, &header, &values).expect("write");

        let wide_rs = Ruleset {
            pits_per_side: 7,
            ..toy_ruleset()
        };
        // Sanity check: the length check alone would NOT catch this -- both
        // rulesets' s = 0 layer has exactly 2 entries.
        assert_eq!(layer_len(wide_rs.pits_per_side, s), Some(2));

        let pits = vec![0u8; wide_rs.total_pits()];
        let kazan_negro = wide_rs.total_stones() - s as u16 - kazan_blanco;
        let pos = Position::from_parts(
            &wide_rs,
            &pits,
            [kazan_blanco as u8, kazan_negro as u8],
            [0, 0],
            Color::White,
            0,
        );

        let mut probe = Probe::new(&root);
        assert_eq!(probe.probe(&wide_rs, &pos), None);

        remove_dir(&root);
    }

    #[test]
    fn a_layer_that_was_never_written_is_not_covered() {
        let rs = toy_ruleset();
        let root = temp_dir("miss");
        let pos = Position::initial(&rs);

        let mut probe = Probe::new(&root);
        assert_eq!(probe.probe(&rs, &pos), None);

        remove_dir(&root);
    }

    #[test]
    fn a_file_at_the_wrong_s_is_rejected_instead_of_trusted() {
        let rs = toy_ruleset();
        let root = temp_dir("wrong-s");
        let s = 1u32;
        let kazan_blanco = 1u16;

        // Write a file at the path for (s=1, kazan_blanco=1) whose header
        // actually declares a different `s` -- the misplaced-file risk ADR
        // 0014 documents as not detectable by checksum alone (same entry
        // count as what this path's own layer would have, just mislabelled).
        let n1 = layer_len(rs.pits_per_side, s).expect("small layer") as usize;
        let values = vec![7i16; n1];
        let header = Header {
            version: FORMAT_VERSION,
            ruleset: RulesetTag::Bestemshi,
            s: 0, // wrong: should be 1 to match the path
            entries: values.len() as u64,
            checksum: 0,
        };
        let path = layer_file_path(&root, s, kazan_blanco);
        std::fs::create_dir_all(path.parent().expect("has a parent")).expect("mkdir");
        write_layer(&path, &header, &values).expect("write");

        let kazan_negro = rs.total_stones() - s as u16 - kazan_blanco;
        let (hoyos, side) = crate::decode(0, s, rs.pits_per_side);
        let pos = Position::from_parts(
            &rs,
            &hoyos[..rs.total_pits()],
            [kazan_blanco as u8, kazan_negro as u8],
            [0, 0],
            side,
            0,
        );

        let mut probe = Probe::new(&root);
        assert_eq!(probe.probe(&rs, &pos), None);

        remove_dir(&root);
    }

    #[test]
    fn probes_a_position_covered_by_a_tuzdik_written_layer() {
        // Fase 6 Paso 3e: the three-level layout / `TuzdikHeader` read path,
        // exercised end to end the same way
        // `probes_a_position_covered_by_a_written_layer` does for the plain
        // (Bestemshi) layout above.
        let rs = toy_tuzdik_ruleset();
        let root = temp_dir("tuzdik-hit");
        let s = 1u32;
        let kazan_blanco = 13u16;
        // A tuzdik already created on white's side (in black's row, pit 3):
        // exercises the pit-exclusion arithmetic
        // (`index_with_tuzdik_key`/`free_pit_positions`), not just the
        // trivial `TuzdikKey(None, None)` case.
        let key = TuzdikKey(Some(3), None);
        let ordinal = tuzdik_key_index(&rs, key).expect("Some(3), None is a valid Kozdatu key");

        // s = 0 is a dependency of s = 1's capturing/tuzdik-crediting moves,
        // across every (kazan_blanco, TuzdikKey) sub-graph a move leaving
        // s = 1 could reach -- same shape `bins/tk-tbgen` builds up layer by
        // layer.
        let keys = valid_tuzdik_keys(&rs);
        let max_kb0 = rs.total_stones();
        let mut per_kazan0: Vec<Vec<Vec<i16>>> = Vec::with_capacity(max_kb0 as usize + 1);
        for kb in 0..=max_kb0 {
            let per_key0: Vec<Vec<i16>> = keys
                .iter()
                .map(|&k| solve_layer(&rs, 0, kb, k, &[]))
                .collect();
            per_kazan0.push(per_key0);
        }
        let layers: Vec<Vec<Vec<Vec<i16>>>> = vec![per_kazan0];

        let values = solve_layer(&rs, s, kazan_blanco, key, &layers);
        let header = TuzdikHeader {
            version: TUZDIK_FORMAT_VERSION,
            ruleset: RulesetTag::Kozdatu,
            s,
            kazan_blanco,
            tuzdik_white: key.0.unwrap_or(0),
            tuzdik_black: key.1.unwrap_or(0),
            entries: values.len() as u64,
            checksum: 0,
        };
        let path = layer_file_path_with_tuzdik_key(&root, s, kazan_blanco, ordinal);
        std::fs::create_dir_all(path.parent().expect("has a parent")).expect("mkdir");
        write_tuzdik_layer(&path, &header, &values).expect("write");

        // Build a Position that decodes to a valid index of this sub-graph:
        // s = 1, kazan_blanco = 13, kazan_negro = total_stones - s -
        // kazan_blanco = 28 - 1 - 13 = 14 -- both well under win_threshold
        // (15), so this is a real (non-trivial-by-threshold) sub-graph.
        let kazan_negro = rs.total_stones() - s as u16 - kazan_blanco;
        let n = layer_len_for_tuzdik_key(rs.pits_per_side, s, key).expect("small layer") as usize;
        assert!(n > 0);
        let idx = 0usize;
        let (hoyos, side) = decode_with_tuzdik_key(idx, s, key, rs.pits_per_side);
        let pos = Position::from_parts(
            &rs,
            &hoyos[..rs.total_pits()],
            [kazan_blanco as u8, kazan_negro as u8],
            [3, 0], // white's tuzdik at pit 3, matching `key`
            side,
            0,
        );

        let mut probe = Probe::new(&root);
        let score = probe.probe(&rs, &pos);

        let margin = i32::from(values[idx]);
        let own = i32::from(pos.kazan(pos.side()));
        let rival = i32::from(pos.kazan(pos.side().opponent()));
        let expected = Score::from_stones(i16::try_from(own - rival + margin).expect("fits"));
        assert_eq!(score, Some(expected));

        remove_dir(&root);
    }

    /// Solves every `(kazan_blanco, TuzdikKey)` sub-graph of layers `0..s`
    /// (exclusive) of `rs`, the same shape `solve.rs::tests::
    /// solve_all_kazan_layers` builds -- needed here as dependencies for
    /// `solve_layer` at a higher `s` inside the symmetric-format tests below,
    /// duplicated locally rather than exposed from `solve.rs`'s own
    /// (private, `#[cfg(test)]`-only) test helpers.
    fn solve_lower_layers(rs: &Ruleset, up_to_s_exclusive: u32) -> Vec<Vec<Vec<Vec<i16>>>> {
        let keys = valid_tuzdik_keys(rs);
        let mut layers: Vec<Vec<Vec<Vec<i16>>>> = Vec::with_capacity(up_to_s_exclusive as usize);
        for sc in 0..up_to_s_exclusive {
            let max_kb = rs.total_stones() - sc as u16;
            let mut per_kazan = Vec::with_capacity(max_kb as usize + 1);
            for kb in 0..=max_kb {
                let per_key: Vec<Vec<i16>> = keys
                    .iter()
                    .map(|&k| solve_layer(rs, sc, kb, k, &layers))
                    .collect();
                per_kazan.push(per_key);
            }
            layers.push(per_kazan);
        }
        layers
    }

    /// Fase 6 Paso 3b: a self-mirroring sub-graph (`kazan_blanco ==
    /// kazan_negro`, `TuzdikKey(None, None)` trivially its own mirror) stores
    /// only its white-to-move half, and both a white-to-move *and* a
    /// black-to-move query resolve correctly from that *same* file -- the
    /// mirror sub-graph and the sub-graph itself coincide here, so no second
    /// file is ever consulted.
    #[test]
    fn probes_a_self_mirroring_symmetric_subgraph_both_turns_from_the_same_file() {
        let rs = toy_tuzdik_ruleset();
        let root = temp_dir("tuzdik-symmetric-self-mirror");
        let s = 2u32;
        let kazan_blanco = 13u16; // kazan_negro = 28 - 2 - 13 = 13: self-mirrored.
        let key = TuzdikKey(None, None); // trivially its own mirror.
        let ordinal = tuzdik_key_index(&rs, key).expect("None, None is always valid");

        let layers = solve_lower_layers(&rs, s);
        let full_values = solve_layer(&rs, s, kazan_blanco, key, &layers);
        let white_half: Vec<i16> = full_values.iter().step_by(2).copied().collect();

        let header = TuzdikHeader {
            version: TUZDIK_FORMAT_VERSION_SYMMETRIC,
            ruleset: RulesetTag::Kozdatu,
            s,
            kazan_blanco,
            tuzdik_white: 0,
            tuzdik_black: 0,
            entries: white_half.len() as u64,
            checksum: 0,
        };
        let path = layer_file_path_with_tuzdik_key(&root, s, kazan_blanco, ordinal);
        std::fs::create_dir_all(path.parent().expect("has a parent")).expect("mkdir");
        write_tuzdik_layer(&path, &header, &white_half).expect("write");

        let kazan_negro = rs.total_stones() - s as u16 - kazan_blanco;
        let mut probe = Probe::new(&root);

        // Composition index 0, White to move (full index 0).
        let (hoyos_w, side_w) = decode_with_tuzdik_key(0, s, key, rs.pits_per_side);
        assert_eq!(side_w, Color::White);
        let pos_w = Position::from_parts(
            &rs,
            &hoyos_w[..rs.total_pits()],
            [kazan_blanco as u8, kazan_negro as u8],
            [0, 0],
            side_w,
            0,
        );
        let expected_margin_w = i32::from(full_values[0]);
        let expected_w = Score::from_stones(
            i16::try_from(
                i32::from(pos_w.kazan(pos_w.side()))
                    - i32::from(pos_w.kazan(pos_w.side().opponent()))
                    + expected_margin_w,
            )
            .expect("fits"),
        );
        assert_eq!(probe.probe(&rs, &pos_w), Some(expected_w));

        // Same composition index 0, Black to move (full index 1): must come
        // from the same on-disk file, mirrored internally.
        let (hoyos_b, side_b) = decode_with_tuzdik_key(1, s, key, rs.pits_per_side);
        assert_eq!(side_b, Color::Black);
        let pos_b = Position::from_parts(
            &rs,
            &hoyos_b[..rs.total_pits()],
            [kazan_blanco as u8, kazan_negro as u8],
            [0, 0],
            side_b,
            0,
        );
        let expected_margin_b = i32::from(full_values[1]);
        let expected_b = Score::from_stones(
            i16::try_from(
                i32::from(pos_b.kazan(pos_b.side()))
                    - i32::from(pos_b.kazan(pos_b.side().opponent()))
                    + expected_margin_b,
            )
            .expect("fits"),
        );
        assert_eq!(probe.probe(&rs, &pos_b), Some(expected_b));

        remove_dir(&root);
    }

    /// A non-self-mirroring pair (`kazan_blanco != kazan_negro`): a
    /// black-to-move query must be answered from the *mirror* sub-graph's own
    /// file (`kazan_blanco' = total_stones - s - kazan_blanco`), not from the
    /// queried sub-graph's own file (which only ever holds its own
    /// white-to-move half).
    #[test]
    fn probes_a_black_to_move_symmetric_query_via_its_mirror_subgraph_file() {
        let rs = toy_tuzdik_ruleset();
        let root = temp_dir("tuzdik-symmetric-cross-mirror");
        let s = 2u32;
        let kazan_blanco = 12u16;
        let mirror_kazan_blanco = rs.total_stones() - s as u16 - kazan_blanco; // 14
        assert_ne!(kazan_blanco, mirror_kazan_blanco);
        let key = TuzdikKey(None, None); // trivially its own mirror.
        let ordinal = tuzdik_key_index(&rs, key).expect("None, None is always valid");

        let layers = solve_lower_layers(&rs, s);
        let own_full = solve_layer(&rs, s, kazan_blanco, key, &layers);
        let mirror_full = solve_layer(&rs, s, mirror_kazan_blanco, key, &layers);
        let own_white_half: Vec<i16> = own_full.iter().step_by(2).copied().collect();
        let mirror_white_half: Vec<i16> = mirror_full.iter().step_by(2).copied().collect();

        for (kb, half) in [
            (kazan_blanco, &own_white_half),
            (mirror_kazan_blanco, &mirror_white_half),
        ] {
            let header = TuzdikHeader {
                version: TUZDIK_FORMAT_VERSION_SYMMETRIC,
                ruleset: RulesetTag::Kozdatu,
                s,
                kazan_blanco: kb,
                tuzdik_white: 0,
                tuzdik_black: 0,
                entries: half.len() as u64,
                checksum: 0,
            };
            let path = layer_file_path_with_tuzdik_key(&root, s, kb, ordinal);
            std::fs::create_dir_all(path.parent().expect("has a parent")).expect("mkdir");
            write_tuzdik_layer(&path, &header, half).expect("write");
        }

        // Black to move at composition index 0 of the own (kazan_blanco = 12)
        // sub-graph: full index 1.
        let (hoyos_b, side_b) = decode_with_tuzdik_key(1, s, key, rs.pits_per_side);
        assert_eq!(side_b, Color::Black);
        let kazan_negro = rs.total_stones() - s as u16 - kazan_blanco;
        let pos_b = Position::from_parts(
            &rs,
            &hoyos_b[..rs.total_pits()],
            [kazan_blanco as u8, kazan_negro as u8],
            [0, 0],
            side_b,
            0,
        );

        let mut probe = Probe::new(&root);
        let expected_margin = i32::from(own_full[1]);
        let expected = Score::from_stones(
            i16::try_from(
                i32::from(pos_b.kazan(pos_b.side()))
                    - i32::from(pos_b.kazan(pos_b.side().opponent()))
                    + expected_margin,
            )
            .expect("fits"),
        );
        assert_eq!(probe.probe(&rs, &pos_b), Some(expected));

        remove_dir(&root);
    }

    /// Fase 6 Paso 3b's required verification round (task spec): the three
    /// places an index-mirroring bug hides, exercised *together* in one
    /// query -- black to move, an **asymmetric** `TuzdikKey`
    /// (`TuzdikKey(Some(i), None)`, mirroring to `TuzdikKey(None, Some(i))`,
    /// a different key entirely, not just a different `kazan_blanco`), and
    /// `kazan_blanco != kazan_negro` (own sub-graph and mirror sub-graph are
    /// two distinct files on two distinct axes at once). Cross-checked
    /// against the independent, non-symmetric ground truth: the *other*
    /// sub-graph's own `solve_layer` output (`mirror_full`), read directly at
    /// its own composition index, no mirroring logic involved at all.
    #[test]
    fn probes_a_black_to_move_query_with_an_asymmetric_key_and_a_non_self_mirrored_kazan_blanco() {
        let rs = toy_tuzdik_ruleset();
        let root = temp_dir("tuzdik-symmetric-asymmetric-key-and-kazan");
        let s = 1u32;
        let kazan_blanco = 13u16;
        let key = TuzdikKey(Some(3), None); // asymmetric: mirrors to (None, Some(3)).
        let mirror_kazan_blanco = rs.total_stones() - s as u16 - kazan_blanco; // 14
        assert_ne!(kazan_blanco, mirror_kazan_blanco);
        let mirror_key = TuzdikKey(None, Some(3));
        assert_ne!(key, mirror_key);

        let ordinal = tuzdik_key_index(&rs, key).expect("Some(3), None is a valid Kozdatu key");
        let mirror_ordinal =
            tuzdik_key_index(&rs, mirror_key).expect("None, Some(3) is a valid Kozdatu key");

        let layers = solve_lower_layers(&rs, s);
        let own_full = solve_layer(&rs, s, kazan_blanco, key, &layers);
        let mirror_full = solve_layer(&rs, s, mirror_kazan_blanco, mirror_key, &layers);
        let own_white_half: Vec<i16> = own_full.iter().step_by(2).copied().collect();
        let mirror_white_half: Vec<i16> = mirror_full.iter().step_by(2).copied().collect();

        for (kb, k, ord, half) in [
            (kazan_blanco, key, ordinal, &own_white_half),
            (
                mirror_kazan_blanco,
                mirror_key,
                mirror_ordinal,
                &mirror_white_half,
            ),
        ] {
            let header = TuzdikHeader {
                version: TUZDIK_FORMAT_VERSION_SYMMETRIC,
                ruleset: RulesetTag::Kozdatu,
                s,
                kazan_blanco: kb,
                tuzdik_white: k.0.unwrap_or(0),
                tuzdik_black: k.1.unwrap_or(0),
                entries: half.len() as u64,
                checksum: 0,
            };
            let path = layer_file_path_with_tuzdik_key(&root, s, kb, ord);
            std::fs::create_dir_all(path.parent().expect("has a parent")).expect("mkdir");
            write_tuzdik_layer(&path, &header, half).expect("write");
        }

        // Black to move at composition index 0 of the own (kazan_blanco = 13,
        // key = (Some(3), None)) sub-graph: full index 1.
        let (hoyos_b, side_b) = decode_with_tuzdik_key(1, s, key, rs.pits_per_side);
        assert_eq!(side_b, Color::Black);
        let kazan_negro = rs.total_stones() - s as u16 - kazan_blanco;
        let pos_b = Position::from_parts(
            &rs,
            &hoyos_b[..rs.total_pits()],
            [kazan_blanco as u8, kazan_negro as u8],
            [3, 0], // white's tuzdik at pit 3, matching `key`
            side_b,
            0,
        );

        let mut probe = Probe::new(&root);
        let expected_margin = i32::from(own_full[1]);
        let expected = Score::from_stones(
            i16::try_from(
                i32::from(pos_b.kazan(pos_b.side()))
                    - i32::from(pos_b.kazan(pos_b.side().opponent()))
                    + expected_margin,
            )
            .expect("fits"),
        );
        assert_eq!(probe.probe(&rs, &pos_b), Some(expected));

        remove_dir(&root);
    }

    /// If the mirror sub-graph's file is missing entirely, a black-to-move
    /// symmetric query must report "not covered", never guess or panic.
    #[test]
    fn a_black_to_move_symmetric_query_with_a_missing_mirror_file_is_not_covered() {
        let rs = toy_tuzdik_ruleset();
        let root = temp_dir("tuzdik-symmetric-missing-mirror");
        let s = 2u32;
        let kazan_blanco = 12u16;
        let key = TuzdikKey(None, None);
        let ordinal = tuzdik_key_index(&rs, key).expect("None, None is always valid");

        let layers = solve_lower_layers(&rs, s);
        let own_full = solve_layer(&rs, s, kazan_blanco, key, &layers);
        let own_white_half: Vec<i16> = own_full.iter().step_by(2).copied().collect();

        // Only the own file is written; the mirror sub-graph's file
        // (kazan_blanco = 14) never gets created.
        let header = TuzdikHeader {
            version: TUZDIK_FORMAT_VERSION_SYMMETRIC,
            ruleset: RulesetTag::Kozdatu,
            s,
            kazan_blanco,
            tuzdik_white: 0,
            tuzdik_black: 0,
            entries: own_white_half.len() as u64,
            checksum: 0,
        };
        let path = layer_file_path_with_tuzdik_key(&root, s, kazan_blanco, ordinal);
        std::fs::create_dir_all(path.parent().expect("has a parent")).expect("mkdir");
        write_tuzdik_layer(&path, &header, &own_white_half).expect("write");

        let (hoyos_b, side_b) = decode_with_tuzdik_key(1, s, key, rs.pits_per_side);
        assert_eq!(side_b, Color::Black);
        let kazan_negro = rs.total_stones() - s as u16 - kazan_blanco;
        let pos_b = Position::from_parts(
            &rs,
            &hoyos_b[..rs.total_pits()],
            [kazan_blanco as u8, kazan_negro as u8],
            [0, 0],
            side_b,
            0,
        );

        let mut probe = Probe::new(&root);
        assert_eq!(probe.probe(&rs, &pos_b), None);

        // A White-to-move query at the very same sub-graph is unaffected --
        // its own file is present and complete.
        let (hoyos_w, side_w) = decode_with_tuzdik_key(0, s, key, rs.pits_per_side);
        let pos_w = Position::from_parts(
            &rs,
            &hoyos_w[..rs.total_pits()],
            [kazan_blanco as u8, kazan_negro as u8],
            [0, 0],
            side_w,
            0,
        );
        assert!(probe.probe(&rs, &pos_w).is_some());

        remove_dir(&root);
    }

    /// If the mirror sub-graph's file exists but was written with a
    /// *different* version (e.g. the plain both-turns layout instead of the
    /// symmetric one -- an inconsistent directory), a black-to-move symmetric
    /// query must report "not covered" rather than misinterpreting the
    /// mirror's body.
    #[test]
    fn a_black_to_move_symmetric_query_with_a_version_mismatched_mirror_file_is_not_covered() {
        let rs = toy_tuzdik_ruleset();
        let root = temp_dir("tuzdik-symmetric-version-mismatched-mirror");
        let s = 2u32;
        let kazan_blanco = 12u16;
        let mirror_kazan_blanco = rs.total_stones() - s as u16 - kazan_blanco;
        let key = TuzdikKey(None, None);
        let ordinal = tuzdik_key_index(&rs, key).expect("None, None is always valid");

        let layers = solve_lower_layers(&rs, s);
        let own_full = solve_layer(&rs, s, kazan_blanco, key, &layers);
        let mirror_full = solve_layer(&rs, s, mirror_kazan_blanco, key, &layers);
        let own_white_half: Vec<i16> = own_full.iter().step_by(2).copied().collect();

        let own_header = TuzdikHeader {
            version: TUZDIK_FORMAT_VERSION_SYMMETRIC,
            ruleset: RulesetTag::Kozdatu,
            s,
            kazan_blanco,
            tuzdik_white: 0,
            tuzdik_black: 0,
            entries: own_white_half.len() as u64,
            checksum: 0,
        };
        let own_path = layer_file_path_with_tuzdik_key(&root, s, kazan_blanco, ordinal);
        std::fs::create_dir_all(own_path.parent().expect("has a parent")).expect("mkdir");
        write_tuzdik_layer(&own_path, &own_header, &own_white_half).expect("write");

        // The mirror file is written with the *old*, full both-turns layout
        // instead of the symmetric one.
        let mirror_header = TuzdikHeader {
            version: TUZDIK_FORMAT_VERSION,
            ruleset: RulesetTag::Kozdatu,
            s,
            kazan_blanco: mirror_kazan_blanco,
            tuzdik_white: 0,
            tuzdik_black: 0,
            entries: mirror_full.len() as u64,
            checksum: 0,
        };
        let mirror_path = layer_file_path_with_tuzdik_key(&root, s, mirror_kazan_blanco, ordinal);
        std::fs::create_dir_all(mirror_path.parent().expect("has a parent")).expect("mkdir");
        write_tuzdik_layer(&mirror_path, &mirror_header, &mirror_full).expect("write");

        let (hoyos_b, side_b) = decode_with_tuzdik_key(1, s, key, rs.pits_per_side);
        assert_eq!(side_b, Color::Black);
        let kazan_negro = rs.total_stones() - s as u16 - kazan_blanco;
        let pos_b = Position::from_parts(
            &rs,
            &hoyos_b[..rs.total_pits()],
            [kazan_blanco as u8, kazan_negro as u8],
            [0, 0],
            side_b,
            0,
        );

        let mut probe = Probe::new(&root);
        assert_eq!(probe.probe(&rs, &pos_b), None);

        remove_dir(&root);
    }

    #[test]
    fn a_tuzdik_layer_with_a_mismatched_header_field_is_rejected_instead_of_trusted() {
        // Task instruction: "usa esos campos para validar lo que lees, no la
        // ruta" -- a file sitting at the *correct* path but whose
        // `TuzdikHeader` disagrees on `kazan_blanco` (or, symmetrically,
        // `tuzdik_white`/`tuzdik_black`) must be rejected, not trusted just
        // because it was found where the path implied it should be.
        let rs = toy_tuzdik_ruleset();
        let root = temp_dir("tuzdik-mismatched-header");
        let s = 0u32;
        let kazan_blanco = 5u16;
        let key = TuzdikKey(None, None);
        let ordinal = tuzdik_key_index(&rs, key).expect("None, None is always valid");

        let values = solve_layer(&rs, s, kazan_blanco, key, &[]);
        let header = TuzdikHeader {
            version: TUZDIK_FORMAT_VERSION,
            ruleset: RulesetTag::Kozdatu,
            s,
            kazan_blanco: kazan_blanco + 1, // wrong: does not match the path
            tuzdik_white: 0,
            tuzdik_black: 0,
            entries: values.len() as u64,
            checksum: 0,
        };
        let path = layer_file_path_with_tuzdik_key(&root, s, kazan_blanco, ordinal);
        std::fs::create_dir_all(path.parent().expect("has a parent")).expect("mkdir");
        write_tuzdik_layer(&path, &header, &values).expect("write");

        let kazan_negro = rs.total_stones() - s as u16 - kazan_blanco;
        let (hoyos, side) = decode_with_tuzdik_key(0, s, key, rs.pits_per_side);
        let pos = Position::from_parts(
            &rs,
            &hoyos[..rs.total_pits()],
            [kazan_blanco as u8, kazan_negro as u8],
            [0, 0],
            side,
            0,
        );

        let mut probe = Probe::new(&root);
        assert_eq!(probe.probe(&rs, &pos), None);

        remove_dir(&root);
    }
}
