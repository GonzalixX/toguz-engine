//! Cross-verification (ADR 0014 D7) of generated `tk-tablebase` layers
//! against `tk-tools solve`'s alpha-beta proof search, on real Bestemshi
//! layers written by `bins/tk-tbgen` under `experiments/tablebases/`
//! (`docs/plans/fase-3.md`, Paso 3, Tarea 4).
//!
//! `experiments/tablebases/` is not committed (`.gitignore`, ADR 0014 D5 --
//! the files are gigabytes) and regenerating it from scratch is exactly the
//! slow, offline job `bins/tk-tbgen` exists for, so this test is
//! `#[ignore]`d by default and only makes sense to run after `tk-tbgen` has
//! generated (at least) the small layers it samples from:
//!
//! ```text
//! cargo test -p tk-tools --release --test tablebase_cross_check -- --ignored --nocapture
//! ```

use std::path::PathBuf;
use std::process::Command;

use tk_core::{Position, Ruleset};
use tk_tablebase::decode;
use tk_tablebase::format::read_layer;

/// `cargo test` runs this binary with the package's own manifest directory
/// as the working directory (`bins/tk-tools`), not the workspace root where
/// `bins/tk-tbgen` actually writes `experiments/tablebases/` -- resolve
/// relative to `CARGO_MANIFEST_DIR` instead of trusting the process cwd.
fn tablebases_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../experiments/tablebases")
}

/// The inclusive range of `kazan_blanco` values for which the position `s`
/// stones in play is genuinely non-trivial: neither kazan has already
/// crossed [`Ruleset::win_threshold`] (a split outside this range is not a
/// real sub-graph the game can reach without already being decided).
///
/// `captured = total_stones - s` is split between the two kazans, so the
/// non-trivial band is `kazan_blanco` in
/// `[captured - (threshold - 1), threshold - 1]`, clamped to `0..=captured`.
/// For Bestemshi (`total_stones = 50`, `threshold = 26`) this band is a
/// single point at `s = 0` (`{25}`) and widens by one `kazan_blanco` on each
/// side as `s` grows -- 7 wide at `s = 6` (`{19..=25}`), which is exactly
/// the shape the 2026-09-15 addendum's per-`kazan_blanco` sub-graphs are
/// keyed by (`docs/tablebase-format.md`).
fn non_trivial_kazan_blanco_range(rs: &Ruleset, s: u32) -> (u16, u16) {
    let captured = rs.total_stones() - s as u16;
    let threshold = rs.win_threshold();
    let lo = captured.saturating_sub(threshold - 1);
    let hi = captured.min(threshold - 1);
    debug_assert!(
        lo <= hi,
        "layer s={s} has no non-trivial kazan_blanco split at all"
    );
    (lo, hi)
}

/// Which end of [`non_trivial_kazan_blanco_range`] a sample's `kazan_blanco`
/// comes from -- `Lo`/`Hi` sit right on the boundary (one kazan one stone
/// away from crossing [`Ruleset::win_threshold`], the mirror of each other),
/// `Mid` is the balanced split deep inside the non-trivial band that the
/// pre-addendum version of this cross-check always used. The bug this
/// addendum fixes (kazans mishandled near the win threshold, ADR 0014's
/// 2026-09-15 addendum) is exactly a `Lo`/`Hi`-shaped bug that `Mid`-only
/// sampling structurally cannot see.
#[derive(Clone, Copy)]
enum KazanPick {
    Lo,
    Mid,
    Hi,
}

impl KazanPick {
    fn resolve(self, rs: &Ruleset, s: u32) -> u16 {
        let (lo, hi) = non_trivial_kazan_blanco_range(rs, s);
        match self {
            Self::Lo => lo,
            Self::Hi => hi,
            Self::Mid => lo + (hi - lo) / 2,
        }
    }
}

/// Which entry within a `(s, kazan_blanco)` sub-graph to sample, resolved
/// against that sub-graph's own entry count once its file is loaded (layer
/// sizes are not hand-computed here -- they come straight from
/// [`read_layer`], so a request can never be out of bounds by construction).
#[derive(Clone, Copy)]
enum IdxPick {
    First,
    Mid,
    Last,
}

impl IdxPick {
    fn resolve(self, len: usize) -> usize {
        match self {
            Self::First => 0,
            Self::Mid => len / 2,
            Self::Last => len - 1,
        }
    }
}

/// Builds the exact [`Position`] a tablebase entry `(s, kazan_blanco, idx)`
/// was computed for, the same way `tk-tablebase::solve`'s own
/// `build_position` does.
fn build_position(rs: &Ruleset, idx: usize, s: u32, kazan_blanco: u16) -> Position {
    let (hoyos, side) = decode(idx, s, rs.pits_per_side);
    let total = rs.total_stones();
    let kazan_negro = total - s as u16 - kazan_blanco;
    let kazan = [kazan_blanco as u8, kazan_negro as u8];
    Position::from_parts(rs, &hoyos[..rs.total_pits()], kazan, [0, 0], side, 0)
}

/// One sample: `(s, kazan_blanco, idx)` and the table's own margin at that
/// entry, read from `experiments/tablebases/bestemshi/<s>/<kazan_blanco>.tbz`
/// (ADR 0014 D5, 2026-09-15 addendum) -- panics (test setup failure, not a
/// cross-check failure) if that sub-graph has not been generated yet.
struct Sample {
    s: u32,
    kazan_blanco: u16,
    idx: usize,
    margin: i16,
}

fn load_samples(rs: &Ruleset, requests: &[(u32, KazanPick, IdxPick)]) -> Vec<Sample> {
    let mut by_layer: std::collections::HashMap<(u32, u16), Vec<i16>> =
        std::collections::HashMap::new();
    let mut samples = Vec::new();
    for &(s, kazan_pick, idx_pick) in requests {
        let kazan_blanco = kazan_pick.resolve(rs, s);
        let values = by_layer.entry((s, kazan_blanco)).or_insert_with(|| {
            let path = tablebases_dir()
                .join("bestemshi")
                .join(s.to_string())
                .join(format!("{kazan_blanco}.tbz"));
            let (_, values) = read_layer(&path).unwrap_or_else(|e| {
                panic!(
                    "layer s={s} kazan_blanco={kazan_blanco} must already be generated by \
                     tk-tbgen at {path:?} for this cross-check to run: {e}"
                )
            });
            values
        });
        let idx = idx_pick.resolve(values.len());
        samples.push(Sample {
            s,
            kazan_blanco,
            idx,
            margin: values[idx],
        });
    }
    samples
}

/// Runs `tk-tools solve` on `pos` and returns its proven value, in
/// [`tk_core::Score::raw`] units (hundredths of a stone, mover's point of
/// view) -- `None` if it did not prove an exact value within the (generous,
/// but these are all small-`s` positions) budget given to it.
fn solve_value(rs_name: &str, pos: &Position, rs: &Ruleset) -> Option<i32> {
    let tkfen = pos.to_tkfen(rs);
    let json_path = std::env::temp_dir().join(format!(
        "tk-tools-tablebase-cross-check-{}-{}.json",
        std::process::id(),
        rand_suffix(&tkfen)
    ));

    let output = Command::new(env!("CARGO_BIN_EXE_tk-tools"))
        .args([
            "solve",
            "--ruleset",
            rs_name,
            "--tkfen",
            &tkfen,
            "--max-depth",
            "60",
            "--time-limit-secs",
            "20",
            "--json",
        ])
        .arg(&json_path)
        .output()
        .expect("failed to run tk-tools");
    assert!(
        output.status.success(),
        "tk-tools solve failed on {tkfen:?}: {}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let json = std::fs::read_to_string(&json_path).expect("solve must write the JSON report");
    let _ = std::fs::remove_file(&json_path);
    if !json.contains("\"solved\": true") {
        return None;
    }
    // Minimal ad-hoc extraction (no serde dependency in this binary): pull
    // the last `"value": N` in the file, which is the final iteration's.
    let key = "\"value\": ";
    let start = json.rfind(key)? + key.len();
    let rest = &json[start..];
    let end = rest.find([',', '\n'])?;
    rest[..end].trim().parse::<i32>().ok()
}

/// Cheap, deterministic-enough suffix for temp file names (position count in
/// this test is tiny; this just avoids collisions across samples run in the
/// same process).
fn rand_suffix(s: &str) -> u64 {
    let mut h: u64 = 1469598103934665603;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(1099511628211);
    }
    h
}

/// ADR 0014 D7: the table's margin, converted to a [`tk_core::Score`]
/// (`Score::from_stones(margin).raw()`, the conversion the ADR specifies at
/// the tk-search probe boundary), must match `tk-tools solve`'s own proven
/// value for the identical position whenever the search can prove it within
/// budget.
///
/// Samples across `s = 0..=6`, including `s = 6` -- the layer where the
/// pre-fix reparto-de-kazanes bug the 2026-09-15 addendum fixes actually
/// showed up (124 of 10,010 positions, 1.2%, found only by exhaustively
/// diffing the whole layer against the real game, not by this cross-check's
/// small sample). Earlier revisions of this test always used the single
/// balanced `kazan_blanco` (`captured / 2`) per layer; that is exactly the
/// kind of biased sample that would have missed that bug, since it sits
/// deep inside the non-trivial band, far from where a kazan is close to
/// crossing [`Ruleset::win_threshold`]. Each layer here is instead sampled
/// at both ends of [`non_trivial_kazan_blanco_range`] (`KazanPick::Lo` /
/// `Hi`, one kazan one stone away from the threshold, mirrors of each
/// other) as well as the balanced middle (`KazanPick::Mid`, the old
/// behaviour, kept as the "clearly safe" control) -- `s = 6` gets the
/// densest sampling of the three since it is the layer known to have
/// exposed the bug. Requires `bins/tk-tbgen` to have already generated
/// every `<kazan_blanco>.tbz` sub-graph for `s = 0..=6`.
#[test]
#[ignore = "requires experiments/tablebases/bestemshi/{0..6}/<kazan_blanco>.tbz already \
            generated by tk-tbgen (not committed, ADR 0014 D5); run with `cargo test -p \
            tk-tools --release --test tablebase_cross_check -- --ignored --nocapture`"]
fn tablebase_layer_matches_tk_tools_solve_across_boundary_and_safe_splits() {
    let rs = Ruleset::bestemshi();
    use IdxPick::{First, Last, Mid as MidIdx};
    use KazanPick::{Hi, Lo, Mid};
    let requests: Vec<(u32, KazanPick, IdxPick)> = vec![
        // s = 0: the non-trivial band collapses to the single balanced
        // split (25/25) -- both of its two entries.
        (0, Mid, First),
        (0, Mid, Last),
        // s = 1: the band is only 2 wide ({24, 25}), so `Lo` and `Hi` are
        // already the whole non-trivial story; no separate `Mid`.
        (1, Lo, First),
        (1, Lo, Last),
        (1, Hi, First),
        (1, Hi, Last),
        // s = 2..=5: boundary (`Lo`/`Hi`) and safe-middle (`Mid`) splits,
        // each at a couple of indices spread across the sub-graph.
        (2, Lo, First),
        (2, Lo, Last),
        (2, Mid, MidIdx),
        (2, Hi, First),
        (2, Hi, Last),
        (3, Lo, First),
        (3, Lo, Last),
        (3, Mid, MidIdx),
        (3, Hi, First),
        (3, Hi, Last),
        (4, Lo, First),
        (4, Lo, Last),
        (4, Mid, MidIdx),
        (4, Hi, First),
        (4, Hi, Last),
        (5, Lo, First),
        (5, Lo, Last),
        (5, Mid, MidIdx),
        (5, Hi, First),
        (5, Hi, Last),
        // s = 6: the layer that exposed the bug (1.2% of positions,
        // pre-fix) -- denser sampling, boundary and middle splits each at
        // three indices spread across the 10,010-entry sub-graph.
        (6, Lo, First),
        (6, Lo, MidIdx),
        (6, Lo, Last),
        (6, Mid, First),
        (6, Mid, MidIdx),
        (6, Mid, Last),
        (6, Hi, First),
        (6, Hi, MidIdx),
        (6, Hi, Last),
    ];
    let samples = load_samples(&rs, &requests);

    let mut matched = 0usize;
    let mut unsolved = 0usize;
    let mut mismatched: Vec<(u32, u16, usize, i16, i32)> = Vec::new();

    for sample in &samples {
        let pos = build_position(&rs, sample.idx, sample.s, sample.kazan_blanco);
        // ADR 0014 D2's own conversion at the tk-search probe boundary:
        // `Score::from_stones(kazan_propio - kazan_rival + valor_tabla)`.
        // `tk-tools solve`'s Score is an *absolute* final margin (kazans as
        // they will stand at game's end, mover's point of view), while the
        // table's margin is *relative to this position* (kazans excluded,
        // D2) -- this position's own current kazan split is exactly the
        // baseline that bridges the two.
        let mover = pos.side();
        let opponent = mover.opponent();
        let baseline = i32::from(pos.kazan(mover)) - i32::from(pos.kazan(opponent));
        let expected = (baseline + i32::from(sample.margin)) * i32::from(tk_core::Score::PER_STONE);

        // `tk-tools solve` refuses to run on an already-terminal position
        // (nothing to search); check that case directly against
        // `tk_eval::terminal_score` instead of shelling out, which is at
        // least as strong a cross-check (an independent implementation
        // computing the same terminal outcome) and keeps every sampled
        // position covered rather than silently skipped.
        let actual = if let Some(outcome) = pos.is_terminal(&rs) {
            Some(i32::from(
                tk_eval::terminal_score(&outcome, pos.side()).raw(),
            ))
        } else {
            solve_value("bestemshi", &pos, &rs)
        };

        match actual {
            None => unsolved += 1,
            Some(actual) => {
                if actual == expected {
                    matched += 1;
                } else {
                    mismatched.push((
                        sample.s,
                        sample.kazan_blanco,
                        sample.idx,
                        sample.margin,
                        actual,
                    ));
                }
            }
        }
    }

    println!(
        "tablebase cross-check: {matched}/{} matched, {unsolved} unsolved within budget, {} mismatched",
        samples.len(),
        mismatched.len()
    );
    for (s, kazan_blanco, idx, margin, actual) in &mismatched {
        println!(
            "  MISMATCH s={s} kazan_blanco={kazan_blanco} idx={idx}: table margin={margin} ({} raw) vs solve={actual}",
            i32::from(*margin) * i32::from(tk_core::Score::PER_STONE)
        );
    }

    assert!(
        mismatched.is_empty(),
        "{} of {} sample positions disagree between the tablebase and tk-tools solve: {mismatched:?}",
        mismatched.len(),
        samples.len()
    );
}
