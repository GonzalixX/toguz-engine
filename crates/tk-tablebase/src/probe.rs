//! Search-time probe into on-disk tablebase layers (ADR 0014, Fase 3 Paso 4).
//!
//! Loads whichever `(s, kazan_blanco)` sub-graph files `tk-tbgen` has
//! written under a ruleset directory ([`crate::layer_file_path`],
//! `docs/tablebase-format.md`), lazily and on demand: a search only pays
//! for the sub-graphs a real game actually reaches. A missing, unreadable,
//! corrupt, or wrong-ruleset-shaped file (`root` pointed at data generated
//! for a different `pits_per_side`, e.g. `TbPath` left at Bestemshi data
//! while playing Kozdatu) is treated the same as "not covered" -- tables
//! are optional, loaded by path, like `tk-eval` weights (ADR 0014 D1).
//!
//! Two known limitations, not fixed here: the in-memory cache never evicts
//! (a long game or gauntlet that visits many distinct `(s, kazan_blanco)`
//! sub-graphs keeps every one of them loaded for the `Searcher`'s lifetime;
//! fine at today's scale -- Bestemshi `s <= 20` -- revisit if it ever
//! isn't); and a table's value assumes unbounded search depth, so it can
//! disagree with the real game's outcome on a position that would only
//! resolve by hitting `Ruleset::max_plies` (D4's "cycle with no forced
//! escape" convention scores it `0`, but `max_plies` termination instead
//! awards each row to its own side) -- astronomically unlikely to matter in
//! practice for a `max_plies` in the hundreds and a covered layer this
//! small, but not something this module checks for.

use std::collections::HashMap;
use std::path::PathBuf;

use tk_core::{Color, Position, Ruleset, Score};

use crate::canonical_index::index;
use crate::format::{layer_file_path, read_layer, RulesetTag};

/// Lazily loads and caches tablebase layers rooted at one ruleset
/// directory, e.g. `experiments/tablebases/bestemshi`.
pub struct Probe {
    root: PathBuf,
    cache: HashMap<(u32, u16), Option<Vec<i16>>>,
}

impl Probe {
    /// `root` is a ruleset directory (ADR 0014 D5); nothing is read from
    /// disk until the first [`Probe::probe`] that needs it.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Probe {
            root: root.into(),
            cache: HashMap::new(),
        }
    }

    /// Exact score for `pos` from the side-to-move's perspective (ADR 0014
    /// D2: `Score::from_stones(kazan_propio - kazan_rival + valor_tabla)`),
    /// or `None` if `pos`'s layer was never generated / isn't under `root`.
    pub fn probe(&mut self, rs: &Ruleset, pos: &Position) -> Option<Score> {
        let s = u32::from(pos.stones_on_board(rs));
        let kazan_blanco = u16::from(pos.kazan(Color::White));

        // A tablebase loaded for the wrong ruleset must report "not
        // covered", never panic or silently index with the wrong board
        // shape. `expected_len`/`values.len()` below catches most
        // mismatches, but not every one: `layer_len(p, 0) == 2` for every
        // `p` (an empty board has exactly one composition, times two turns,
        // no matter how many pits it has), so a Bestemshi `s = 0` file
        // loaded by mistake for a Kozdatu position would pass this length
        // check by coincidence. `Probe::layer` guards against that
        // specifically, by comparing the file's `RulesetTag` against
        // `rs.pits_per_side` directly (`expected_pits_per_side`).
        let expected_len = crate::layer_len(rs.pits_per_side, s)?;
        let values = self.layer(s, kazan_blanco, rs.pits_per_side)?;
        if values.len() as u64 != expected_len {
            return None;
        }

        let pits_per_side = rs.pits_per_side as usize;
        let hoyos = &pos.pits()[..2 * pits_per_side];
        let idx = index(hoyos, pos.side());
        let margin = i32::from(*values.get(idx)?);

        let own = i32::from(pos.kazan(pos.side()));
        let rival = i32::from(pos.kazan(pos.side().opponent()));
        let stones = i16::try_from(own - rival + margin).ok()?;
        Some(Score::from_stones(stones))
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
                    header.s == s && expected_pits_per_side(header.ruleset) == pits_per_side
                })
                .map(|(_, values)| values);
            self.cache.insert(key, loaded);
        }
        self.cache.get(&key).and_then(|v| v.as_deref())
    }
}

/// Number of pits per side [`RulesetTag`] `tag` was generated for.
///
/// `RulesetTag` only distinguishes Bestemshi today ([`format::RulesetTag`]);
/// this mapping intentionally lives here rather than in `format.rs` (out of
/// scope for this change) so [`Probe::layer`] can reject a file written for
/// a different board shape in the one case the entry-count check in
/// [`Probe::probe`] cannot: `s = 0`, where `layer_len(p, 0) == 2` for every
/// `p`.
fn expected_pits_per_side(tag: RulesetTag) -> u8 {
    match tag {
        RulesetTag::Bestemshi => tk_core::Ruleset::bestemshi().pits_per_side,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{write_layer, Header, RulesetTag, FORMAT_VERSION};
    use crate::{layer_len, solve_layer};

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

        // s = 0 is a dependency of s = 1's capturing moves.
        let mut layers: Vec<Vec<Vec<i16>>> = Vec::new();
        let max_kb0 = rs.total_stones();
        let mut per_kazan0 = Vec::new();
        for kb in 0..=max_kb0 {
            per_kazan0.push(solve_layer(&rs, 0, kb, &layers));
        }
        layers.push(per_kazan0);

        let values = solve_layer(&rs, s, kazan_blanco, &layers);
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

        let values = solve_layer(&written_for, s, kazan_blanco, &[]);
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
}
