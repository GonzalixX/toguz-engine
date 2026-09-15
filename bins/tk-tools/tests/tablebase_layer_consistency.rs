//! Inter-layer consistency check (ADR 0014, 2026-09-15 addendum) of generated
//! `tk-tablebase` layers against `tk-core`'s own rules, on real Bestemshi
//! layers written by `bins/tk-tbgen` under `experiments/tablebases/`
//! (`docs/plans/fase-3.md`, Paso 3).
//!
//! `bins/tk-tools/tests/tablebase_cross_check.rs` verifies the table against
//! `tk-tools solve`'s exhaustive alpha-beta proof search, but that search is
//! structurally unable to converge past `s` of about 6-7 even given minutes
//! of budget -- of its 35 samples, only 2 are actually resolved by search (29
//! land on trivially terminal positions, 4 time out unsolved). It cannot say
//! anything about the layers that matter most for Fase 3, `s` up to 20.
//!
//! This test instead checks a property that is cheap to verify directly with
//! `tk-core` and independent of `tk-tablebase`'s internal fixed-point solver:
//! for any non-terminal position, its exact value must be the negamax best
//! result over every one of its *real* legal moves (generated and applied by
//! `tk-core`, not reconstructed by hand), where each child's value comes from
//! the table for its own layer -- the same layer if the move did not
//! capture, or a strictly smaller `s` layer if it did (the stones in play
//! never increase). Since this only ever generates and applies a handful of
//! legal moves per sampled position (no search), it is exactly as cheap at
//! `s = 20` as at `s = 0`, and so is the one of the two checks that actually
//! scales to the large layers.
//!
//! **What this does and does not prove.** The Bellman-consistency property
//! checked here (`v(position) == max over moves of -v(child)`) is *necessary
//! but not sufficient* for correctness: any fixed point of the value system
//! satisfies it, including spurious ones. A strongly connected component of
//! non-capturing moves with no escape, for instance, admits `v(a) = -v(b) =
//! k` for *any* `k`, not only the `k = 0` the solver's convention picks --
//! this test cannot distinguish that convention from a different constant
//! the algorithm might have picked instead, since both would satisfy the
//! same successor equation uniformly. That specific class of spurious fixed
//! point is exactly what `crates/tk-tablebase/src/fixpoint.rs`'s own,
//! separate verification rules out: it has already been checked
//! independently against a Kosaraju SCC decomposition and an attractor
//! oracle across 1,600 random graphs (ADR 0014, "quinta ronda" addendum,
//! 2026-09-14). What *this* test adds on top is the piece that verification
//! cannot reach on its own: that real Bestemshi positions, with `tk-core`'s
//! actual indexing, `kazan_blanco` sub-graph routing and capture accounting,
//! satisfy the same equation once plugged into the generated data. Together
//! the two are complementary, not either one alone sufficient.
//!
//! `experiments/tablebases/` is not committed (`.gitignore`, ADR 0014 D5 --
//! the files are gigabytes) and regenerating it from scratch is exactly the
//! slow, offline job `bins/tk-tbgen` exists for, so this test is
//! `#[ignore]`d by default and only makes sense to run after `tk-tbgen` has
//! generated (at least) the layers it samples from:
//!
//! ```text
//! cargo test -p tk-tools --release --test tablebase_layer_consistency -- --ignored --nocapture
//! ```

use std::collections::{HashMap, HashSet};

use tk_core::{Color, MoveList, Position, Ruleset, Score};
use tk_tablebase::{index, read_layer, Header};

mod common;
use common::{build_position, non_trivial_kazan_blanco_range, tablebases_dir};

/// `kazan_blanco` values to sample within a layer's non-trivial band: both
/// ends (one kazan one stone from the win threshold -- the boundary case the
/// 2026-09-15 addendum's bug lived in) plus the balanced middle, deduplicated
/// when the band is too narrow to tell them apart (`s = 0` collapses to a
/// single point).
fn kazan_picks(rs: &Ruleset, s: u32) -> Vec<u16> {
    let (lo, hi) = non_trivial_kazan_blanco_range(rs, s);
    let mut picks = vec![lo, lo + (hi - lo) / 2, hi];
    picks.sort_unstable();
    picks.dedup();
    picks
}

/// One round of the splitmix64 mixing function, used below as a small,
/// dependency-free deterministic pseudo-random generator (CLAUDE.md: no new
/// dependency for this -- the same reasoning `tablebase_cross_check.rs`
/// already applies to its own `rand_suffix`; `rand` itself is already a dev
/// dependency of `tk-tablebase`'s unit tests, but pulling it into this
/// binary crate just for a handful of index draws is not worth it).
fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Entry indices to sample within a `(s, kazan_blanco)` sub-graph: `count`
/// indices spread pseudo-randomly across `0..len`, deterministically seeded
/// by `(s, kazan_blanco)` so a run is reproducible.
///
/// A bug-hunter review of an earlier revision found that fixed quartile
/// picks (`0, len/4, len/2, 3*len/4, len-1`) are a badly biased sample here:
/// `canonical_index`'s lexicographic enumeration varies its first pit
/// slowest, so every one of those five fixed points -- not just `0` and
/// `len - 1`, which are always trivially terminal -- lands in the same
/// corner of the simplex (first pits near-empty). The 2026-09-15 addendum's
/// bug (1.2% of `s = 6` positions, found only by exhaustively diffing the
/// whole layer) would have been missed with ~96% probability per sub-graph
/// under that old sampling. A pseudo-random spread does not have that bias.
fn random_idx_picks(len: usize, s: u32, kazan_blanco: u16, count: usize) -> Vec<usize> {
    if len == 0 {
        return Vec::new();
    }
    let mut state = (u64::from(s) << 32) ^ (u64::from(kazan_blanco) << 16) ^ 0xD1B5_4A32_D192_ED03;
    let mut picks: HashSet<usize> = HashSet::with_capacity(count.min(len));
    // A generous number of extra draws absorbs hash collisions (including
    // the inherent birthday-paradox collisions once `count` approaches
    // `len`) without looping unboundedly; once every index of a small
    // sub-graph has been drawn, further attempts cannot add anything new.
    let max_attempts = count.saturating_mul(4).max(count + 64);
    for _ in 0..max_attempts {
        if picks.len() >= count || picks.len() >= len {
            break;
        }
        let r = splitmix64(&mut state);
        picks.insert((r % len as u64) as usize);
    }
    let mut picks: Vec<usize> = picks.into_iter().collect();
    picks.sort_unstable();
    picks
}

/// How many pseudo-randomly chosen indices [`random_idx_picks`] draws per
/// `(s, kazan_blanco)` sub-graph, on top of the two dedicated terminal-
/// boundary controls (`idx = 0` and `idx = len - 1`, see
/// [`terminal_control_picks`]). Cheap enough (a handful of real `tk-core`
/// legal moves per sample, no search) to afford several hundred per
/// sub-graph and still run in seconds even at `s = 20`.
const SAMPLES_PER_SUBGRAPH: usize = 500;

/// The two indices that [`common::build_position`] is guaranteed to decode
/// as a trivially terminal position for any `s`: `idx = 0` is
/// `[0, ..., 0, s]` with the mover's own row empty (atsyrau), and
/// `idx = len - 1` is `[s, 0, ..., 0]` with the same on the other side
/// (confirmed independently by
/// `tk-tablebase::canonical_index::single_pit_compositions_round_trip_at_every_position`).
/// Kept as an explicit, dedicated control on the terminal branch rather than
/// folded into the "representative" random sample, since including them
/// there would just be two more guaranteed-terminal picks diluting it.
fn terminal_control_picks(len: usize) -> Vec<usize> {
    if len == 0 {
        Vec::new()
    } else if len == 1 {
        vec![0]
    } else {
        vec![0, len - 1]
    }
}

/// Lazily loads and caches whole `<kazan_blanco>.tbz` sub-graphs (ADR 0014,
/// 2026-09-15 addendum) by `(s, kazan_blanco)`, since the same sub-graph is
/// read repeatedly both as a sampled parent and as many different children.
struct LayerCache {
    rs_pits_per_side: u8,
    by_layer: HashMap<(u32, u16), Vec<i16>>,
}

impl LayerCache {
    fn new(rs: &Ruleset) -> Self {
        Self {
            rs_pits_per_side: rs.pits_per_side,
            by_layer: HashMap::new(),
        }
    }

    /// Panics (test setup failure, not a consistency failure) if this
    /// sub-graph has not been generated yet by `tk-tbgen` -- every layer
    /// `s = 0..=20` is expected to already be on disk (`docs/plans/fase-3.md`
    /// Paso 3), or if the file's own header disagrees with the `s` it was
    /// requested under (a stale or mis-named file, caught here as a clear
    /// setup error rather than surfacing later as a confusing value
    /// mismatch).
    fn load(&mut self, s: u32, kazan_blanco: u16) -> &Vec<i16> {
        let pits_per_side = self.rs_pits_per_side;
        self.by_layer.entry((s, kazan_blanco)).or_insert_with(|| {
            let path = tablebases_dir()
                .join("bestemshi")
                .join(s.to_string())
                .join(format!("{kazan_blanco}.tbz"));
            let (header, values): (Header, Vec<i16>) = read_layer(&path).unwrap_or_else(|e| {
                panic!(
                    "layer s={s} kazan_blanco={kazan_blanco} must already be generated by \
                     tk-tbgen at {path:?} for this consistency check to run: {e}"
                )
            });
            assert_eq!(
                header.s, s,
                "layer file at {path:?} was requested as s={s} but its own header says s={} -- \
                 stale or mis-named file",
                header.s
            );
            let expected_len = tk_tablebase::layer_len(pits_per_side, s).unwrap_or_else(|| {
                panic!("layer_len({pits_per_side}, {s}) is out of the binomial table's range")
            });
            assert_eq!(
                header.entries, expected_len,
                "layer file at {path:?} declares {} entries but layer_len({pits_per_side}, {s}) \
                 expects {expected_len} -- stale or mis-named file",
                header.entries
            );
            assert_eq!(
                values.len() as u64,
                expected_len,
                "layer file at {path:?} body has {} entries after {expected_len} were expected",
                values.len()
            );
            values
        })
    }
}

/// The table's margin at a position, converted to an absolute
/// [`tk_core::Score`] (mover's point of view) -- ADR 0014 D2's conversion at
/// the tk-search probe boundary: `kazan_propio - kazan_rival + margen`, in
/// whole stones, scaled by [`Score::PER_STONE`].
fn absolute_score(pos: &Position, margin: i16) -> i32 {
    let mover = pos.side();
    let opponent = mover.opponent();
    let baseline = i32::from(pos.kazan(mover)) - i32::from(pos.kazan(opponent));
    (baseline + i32::from(margin)) * i32::from(Score::PER_STONE)
}

/// One mismatch, with enough context to debug it if it ever fires. `kind`
/// distinguishes a terminal-branch mismatch (table value vs
/// `tk_eval::terminal_score`) from a non-terminal one (table value vs best
/// real successor) since the two are checked against a different oracle.
struct Mismatch {
    s: u32,
    kazan_blanco: u16,
    idx: usize,
    tkfen: String,
    expected: i32,
    actual: i32,
    kind: &'static str,
    per_move: Vec<(u8, i32)>,
}

impl std::fmt::Debug for Mismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "[{}] s={} kazan_blanco={} idx={} tkfen={:?}: table says {} but expected {} \
             (per-move values from the mover's point of view: {:?})",
            self.kind,
            self.s,
            self.kazan_blanco,
            self.idx,
            self.tkfen,
            self.expected,
            self.actual,
            self.per_move
        )
    }
}

/// Result of checking one sampled `(s, kazan_blanco, idx)` position.
enum Checked {
    Terminal { matched: bool },
    NonTerminal { matched: bool },
}

/// Checks a single position against the appropriate oracle: real `tk-core`
/// legal-move negamax if non-terminal (this module's own contribution, see
/// module docs), `tk_eval::terminal_score` if terminal (the same oracle
/// `tablebase_cross_check.rs` uses, so a terminal position is genuinely
/// checked here rather than silently skipped).
fn check_one(
    rs: &Ruleset,
    cache: &mut LayerCache,
    s: u32,
    kazan_blanco: u16,
    idx: usize,
    mismatches: &mut Vec<Mismatch>,
) -> Checked {
    let pos = build_position(rs, idx, s, kazan_blanco);
    let margin_parent = cache.load(s, kazan_blanco)[idx];
    let expected = absolute_score(&pos, margin_parent);

    if let Some(outcome) = pos.is_terminal(rs) {
        let actual = i32::from(tk_eval::terminal_score(&outcome, pos.side()).raw());
        let matched = actual == expected;
        if !matched {
            mismatches.push(Mismatch {
                s,
                kazan_blanco,
                idx,
                tkfen: pos.to_tkfen(rs),
                expected,
                actual,
                kind: "terminal",
                per_move: Vec::new(),
            });
        }
        return Checked::Terminal { matched };
    }

    let mover = pos.side();
    let mut moves = MoveList::new();
    pos.legal_moves(rs, &mut moves);
    assert!(
        !moves.is_empty(),
        "position s={s} kazan_blanco={kazan_blanco} idx={idx} is not terminal per `is_terminal` \
         but has no legal moves -- contradiction: {}",
        pos.to_tkfen(rs)
    );

    let mut best: Option<i32> = None;
    let mut per_move = Vec::with_capacity(moves.len());
    for &mv in moves.iter() {
        let mut child = pos;
        child.make_move(rs, mv);

        let child_pits = &child.pits()[..rs.total_pits()];
        let s_child: u32 = child_pits.iter().map(|&x| u32::from(x)).sum();
        let kazan_blanco_child = u16::from(child.kazan(Color::White));
        let idx_child = index(child_pits, child.side());

        let margin_child = cache.load(s_child, kazan_blanco_child)[idx_child];
        let absolute_child = absolute_score(&child, margin_child);

        // The table's value is always from the point of view of whoever is
        // to move *in that exact position* -- flip sign only if the child's
        // mover differs from the parent's (checked, not assumed:
        // Bestemshi's atsyrau sweep can leave `child.side()` stuck without
        // stones but it is still the rival of `mover` here, since
        // `make_move` always flips the side to move).
        let value_for_parent = if child.side() == mover {
            absolute_child
        } else {
            -absolute_child
        };
        per_move.push((mv.source(), value_for_parent));
        best = Some(best.map_or(value_for_parent, |b: i32| b.max(value_for_parent)));
    }
    let actual = best.expect("moves is non-empty, checked above");

    let matched = actual == expected;
    if !matched {
        mismatches.push(Mismatch {
            s,
            kazan_blanco,
            idx,
            tkfen: pos.to_tkfen(rs),
            expected,
            actual,
            kind: "non-terminal",
            per_move,
        });
    }
    Checked::NonTerminal { matched }
}

/// ADR 0014 D2/D7: a non-terminal position's table value must equal the
/// negamax best of its real `tk-core` legal moves' children's table values,
/// and a terminal position's table value must equal `tk_eval::terminal_score`
/// -- see the module docs for exactly what this property does and does not
/// prove. Samples `s` in `0, 1, 2, 4, 6, 10, 14, 18, 20` (the full range Paso
/// 3 has generated, `docs/plans/fase-3.md`), each at the boundary and
/// balanced-middle `kazan_blanco` splits ([`kazan_picks`]), with
/// [`SAMPLES_PER_SUBGRAPH`] pseudo-random indices per sub-graph
/// ([`random_idx_picks`]) plus the two dedicated terminal-boundary controls
/// ([`terminal_control_picks`]).
#[test]
#[ignore = "requires experiments/tablebases/bestemshi/{0..=20}/<kazan_blanco>.tbz (every layer, \
            not only the s values this test samples as parents -- children of a sampled move can \
            land in any intermediate s) already generated by tk-tbgen (not committed, ADR 0014 \
            D5); run with `cargo test -p tk-tools --release --test tablebase_layer_consistency \
            -- --ignored --nocapture`"]
fn tablebase_layer_is_consistent_with_tk_core_successors() {
    let rs = Ruleset::bestemshi();
    let mut cache = LayerCache::new(&rs);

    let s_values: [u32; 9] = [0, 1, 2, 4, 6, 10, 14, 18, 20];

    let mut checked_non_terminal = 0usize;
    let mut matched_non_terminal = 0usize;
    let mut checked_terminal = 0usize;
    let mut matched_terminal = 0usize;
    let mut mismatches: Vec<Mismatch> = Vec::new();

    for &s in &s_values {
        for kazan_blanco in kazan_picks(&rs, s) {
            let len = cache.load(s, kazan_blanco).len();

            let mut idxs: Vec<usize> = terminal_control_picks(len);
            idxs.extend(random_idx_picks(len, s, kazan_blanco, SAMPLES_PER_SUBGRAPH));
            idxs.sort_unstable();
            idxs.dedup();

            for idx in idxs {
                match check_one(&rs, &mut cache, s, kazan_blanco, idx, &mut mismatches) {
                    Checked::Terminal { matched } => {
                        checked_terminal += 1;
                        if matched {
                            matched_terminal += 1;
                        }
                    }
                    Checked::NonTerminal { matched } => {
                        checked_non_terminal += 1;
                        if matched {
                            matched_non_terminal += 1;
                        }
                    }
                }
            }
        }
    }

    let total_checked = checked_non_terminal + checked_terminal;
    let total_matched = matched_non_terminal + matched_terminal;
    println!(
        "tablebase layer consistency: {total_matched}/{total_checked} samples matched \
         ({matched_non_terminal}/{checked_non_terminal} non-terminal, \
         {matched_terminal}/{checked_terminal} terminal), {} mismatched",
        mismatches.len()
    );
    for m in &mismatches {
        println!("  MISMATCH {m:?}");
    }

    assert!(
        mismatches.is_empty(),
        "{} of {total_checked} sampled positions disagree with the oracle for their kind \
         (real tk-core successors for non-terminal, tk_eval::terminal_score for terminal): \
         {mismatches:?}",
        mismatches.len()
    );
}
