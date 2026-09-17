//! Inter-layer consistency check (Fase 6 Paso 3) of generated `kazakh`
//! (tuzdik-enabled) layers against `tk-core`'s own rules, on real layers
//! written by `bins/tk-tbgen` under `experiments/tablebases/kazakh`
//! (`docs/plans/fase-6.md` Paso 3). Same method the Fase 3 precedent used for
//! Bestemshi (`bins/tk-tools/tests/tablebase_layer_consistency.rs`), adapted
//! for the extra `TuzdikKey` dimension: for any non-terminal position, its
//! stored value must equal the negamax best over every one of its *real*
//! legal moves (generated and applied by `tk-core`, not reconstructed by
//! hand), where each child's value comes from the table for its own
//! `(s, kazan_blanco, TuzdikKey)` sub-graph -- the same sub-graph if the
//! move left `s` unchanged, or a strictly smaller `s` if it did not (ADR
//! 0014 D3: the stones in play never increase).
//!
//! Looks values up through [`tk_tablebase::Probe`] (Fase 6 Paso 3b, ADR 0014
//! 2026-09-17 addendum "simetría de turno"), not by indexing a raw loaded
//! array directly: `Probe` already handles both the plain both-turns layout
//! and the turn-symmetric one transparently (mirroring a black-to-move query
//! when the on-disk sub-graph only stores its white-to-move half), so this
//! test does not need to know or care which format version the data on disk
//! actually is.
//!
//! **What this does and does not prove**, same caveat as the Bestemshi
//! precedent: this Bellman-consistency property is *necessary but not
//! sufficient* -- any fixed point of the value system satisfies it,
//! including a spurious one that picked a different constant than `0` for
//! an inescapable capture-free cycle. That specific class of spurious fixed
//! point is what `crates/tk-tablebase/src/fixpoint.rs`'s own separate
//! verification rules out (ADR 0014, "quinta ronda" addendum); what this
//! test adds is that real `kazakh` positions, with `tk-core`'s actual
//! indexing, `kazan_blanco`/`TuzdikKey` sub-graph routing and capture
//! accounting (tuzdik included), satisfy the same equation once plugged
//! into the generated data -- complementary to, not a substitute for,
//! `solve::tests::solve_layer_matches_an_independent_whole_graph_oracle_on_a_toy_tuzdik_ruleset`'s
//! exhaustive brute-force oracle on a toy ruleset.
//!
//! `experiments/tablebases/` is not committed (`.gitignore`, ADR 0014 D5 --
//! the files are gigabytes) and generating it is `bins/tk-tbgen`'s job, so
//! this test is `#[ignore]`d by default and only makes sense after
//! `tk-tbgen --ruleset kazakh --to-layer 6` (or higher) has run:
//!
//! ```text
//! cargo test -p tk-tablebase --release --test kazakh_layer_consistency -- --ignored --nocapture
//! ```

use std::collections::HashSet;
use std::path::PathBuf;

use tk_core::{MoveList, Position, Ruleset};
use tk_tablebase::{decode_with_tuzdik_key, valid_tuzdik_keys, Probe, TuzdikKey};

/// Highest layer sampled: matches whatever Fase 6 Paso 3 actually generated
/// for `kazakh` (`s = 0..=6`, the RAM budget's own cutoff,
/// `docs/plans/fase-6.md` Paso 3), not an arbitrary smaller number.
const MAX_S: u32 = 6;

/// Pseudo-random indices, same splitmix64 generator and reasoning as the
/// Bestemshi precedent (`tablebase_layer_consistency.rs`'s own
/// `random_idx_picks` doc comment): fixed quartile picks are badly biased by
/// `canonical_index`'s lexicographic enumeration, so this draws a
/// deterministic pseudo-random spread instead.
fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn random_idx_picks(len: usize, seed: u64, count: usize) -> Vec<usize> {
    if len == 0 {
        return Vec::new();
    }
    let mut state = seed;
    let mut picks: HashSet<usize> = HashSet::with_capacity(count.min(len));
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

/// How many pseudo-random indices to sample per `(s, kazan_blanco,
/// TuzdikKey)` sub-graph on top of the terminal-boundary controls: kept much
/// smaller than the Bestemshi precedent's 500 since this test crosses the
/// extra `TuzdikKey` dimension (many more sub-graphs per `s`), not because
/// the check itself is any more expensive per sample (a handful of real
/// `tk-core` legal moves, no search either way).
const SAMPLES_PER_SUBGRAPH: usize = 12;

/// A representative handful of [`TuzdikKey`]s to sample per layer, instead
/// of all ~70+ `kazakh` admits: the placeholder "no tuzdik yet" key (present
/// in every layer), plus the first admitted key with only white's tuzdik
/// set, only black's, and both set -- one sample of each of the four
/// structurally different cases [`TuzdikKey`] can be in, not an exhaustive
/// sweep.
fn tuzdik_key_picks(rs: &Ruleset) -> Vec<TuzdikKey> {
    let keys = valid_tuzdik_keys(rs);
    let mut picks = vec![TuzdikKey(None, None)];
    picks.extend(
        keys.iter()
            .find(|k| k.0.is_some() && k.1.is_none())
            .copied(),
    );
    picks.extend(
        keys.iter()
            .find(|k| k.0.is_none() && k.1.is_some())
            .copied(),
    );
    picks.extend(
        keys.iter()
            .find(|k| k.0.is_some() && k.1.is_some())
            .copied(),
    );
    picks.sort_by_key(|k| (k.0, k.1));
    picks.dedup();
    picks
}

/// `kazan_blanco` values to sample within a layer's non-trivial band (below
/// `win_threshold` on both sides): the two boundary values one stone inside
/// the threshold on either side, plus the balanced middle.
fn kazan_picks(rs: &Ruleset, s: u32) -> Vec<u16> {
    let total = rs.total_stones() - s as u16;
    let threshold = rs.win_threshold();
    // kazan_negro = total - kazan_blanco < threshold  <=>  kazan_blanco > total - threshold
    let lo = (total.saturating_sub(threshold) + 1).min(total);
    // kazan_blanco < threshold
    let hi = if threshold == 0 {
        0
    } else {
        (threshold - 1).min(total)
    };
    if lo > hi {
        return Vec::new(); // no non-trivial kazan_blanco at this s
    }
    let mut picks = vec![lo, lo + (hi - lo) / 2, hi];
    picks.sort_unstable();
    picks.dedup();
    picks
}

fn tablebases_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../experiments/tablebases")
}

fn build_position(rs: &Ruleset, idx: usize, s: u32, kazan_blanco: u16, key: TuzdikKey) -> Position {
    let (hoyos, side) = decode_with_tuzdik_key(idx, s, key, rs.pits_per_side);
    let kazan_negro = rs.total_stones() - s as u16 - kazan_blanco;
    let tuzdik = [key.0.unwrap_or(0), key.1.unwrap_or(0)];
    Position::from_parts(
        rs,
        &hoyos[..rs.total_pits()],
        [kazan_blanco as u8, kazan_negro as u8],
        tuzdik,
        side,
        0,
    )
}

struct Mismatch {
    s: u32,
    kazan_blanco: u16,
    key: TuzdikKey,
    idx: usize,
    tkfen: String,
    expected: i32,
    actual: i32,
    kind: &'static str,
}

impl std::fmt::Debug for Mismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "[{}] s={} kazan_blanco={} tuzdik_key={:?} idx={} tkfen={:?}: table says {} but \
             expected {}",
            self.kind,
            self.s,
            self.kazan_blanco,
            self.key,
            self.idx,
            self.tkfen,
            self.actual,
            self.expected
        )
    }
}

enum Checked {
    Terminal { matched: bool },
    NonTerminal { matched: bool },
}

/// Looks a position's own table value up through `probe`, panicking (test
/// setup failure, not a consistency failure) if it is not covered -- every
/// position this test builds should fall inside `s = 0..=MAX_S`, which is
/// exactly what `tk-tbgen` is expected to have already generated.
fn probed_value(probe: &mut Probe, rs: &Ruleset, pos: &Position) -> i32 {
    i32::from(
        probe
            .probe(rs, pos)
            .unwrap_or_else(|| {
                panic!(
                    "position {} must already be covered by tk-tbgen's generated data for this \
                     consistency check to run",
                    pos.to_tkfen(rs)
                )
            })
            .raw(),
    )
}

#[allow(clippy::too_many_arguments)]
fn check_one(
    rs: &Ruleset,
    probe: &mut Probe,
    s: u32,
    kazan_blanco: u16,
    key: TuzdikKey,
    idx: usize,
    mismatches: &mut Vec<Mismatch>,
) -> Checked {
    let pos = build_position(rs, idx, s, kazan_blanco, key);
    let expected = probed_value(probe, rs, &pos);

    if let Some(outcome) = pos.is_terminal(rs) {
        let actual = i32::from(tk_eval::terminal_score(&outcome, pos.side()).raw());
        let matched = actual == expected;
        if !matched {
            mismatches.push(Mismatch {
                s,
                kazan_blanco,
                key,
                idx,
                tkfen: pos.to_tkfen(rs),
                expected,
                actual,
                kind: "terminal",
            });
        }
        return Checked::Terminal { matched };
    }

    let mover = pos.side();
    let mut moves = MoveList::new();
    pos.legal_moves(rs, &mut moves);
    assert!(
        !moves.is_empty(),
        "position s={s} kazan_blanco={kazan_blanco} tuzdik_key={key:?} idx={idx} is not \
         terminal per `is_terminal` but has no legal moves -- contradiction: {}",
        pos.to_tkfen(rs)
    );

    let mut best: Option<i32> = None;
    for &mv in moves.iter() {
        let mut child = pos;
        child.make_move(rs, mv);

        let absolute_child = probed_value(probe, rs, &child);

        let value_for_parent = if child.side() == mover {
            absolute_child
        } else {
            -absolute_child
        };
        best = Some(best.map_or(value_for_parent, |b: i32| b.max(value_for_parent)));
    }
    let actual = best.expect("moves is non-empty, checked above");

    let matched = actual == expected;
    if !matched {
        mismatches.push(Mismatch {
            s,
            kazan_blanco,
            key,
            idx,
            tkfen: pos.to_tkfen(rs),
            expected,
            actual,
            kind: "non-terminal",
        });
    }
    Checked::NonTerminal { matched }
}

#[test]
#[ignore = "requires experiments/tablebases/kazakh/{0..=6} (every sub-graph, not only the s \
            values this test samples as parents -- children of a sampled move can land in any \
            intermediate s) already generated by tk-tbgen (not committed, ADR 0014 D5); run with \
            `cargo test -p tk-tablebase --release --test kazakh_layer_consistency -- --ignored \
            --nocapture`"]
fn kazakh_layers_are_consistent_with_tk_core_successors() {
    let rs = Ruleset::kazakh();
    let mut probe = Probe::new(tablebases_dir().join("kazakh"));

    let mut checked_non_terminal = 0usize;
    let mut matched_non_terminal = 0usize;
    let mut checked_terminal = 0usize;
    let mut matched_terminal = 0usize;
    let mut mismatches: Vec<Mismatch> = Vec::new();

    for s in 0..=MAX_S {
        for kazan_blanco in kazan_picks(&rs, s) {
            for key in tuzdik_key_picks(&rs) {
                let Some(len) = tk_tablebase::layer_len_for_tuzdik_key(rs.pits_per_side, s, key)
                    .map(|n| n as usize)
                else {
                    continue;
                };
                if len == 0 {
                    continue;
                }
                let seed = (u64::from(s) << 40)
                    ^ (u64::from(kazan_blanco) << 24)
                    ^ (u64::from(key.0.unwrap_or(0)) << 12)
                    ^ u64::from(key.1.unwrap_or(0))
                    ^ 0xD1B5_4A32_D192_ED03;
                let mut idxs = random_idx_picks(len, seed, SAMPLES_PER_SUBGRAPH);
                if len > 0 {
                    idxs.push(0);
                    idxs.push(len - 1);
                }
                idxs.sort_unstable();
                idxs.dedup();

                for idx in idxs {
                    match check_one(&rs, &mut probe, s, kazan_blanco, key, idx, &mut mismatches) {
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
    }

    let total_checked = checked_non_terminal + checked_terminal;
    let total_matched = matched_non_terminal + matched_terminal;
    println!(
        "kazakh layer consistency: {total_matched}/{total_checked} samples matched \
         ({matched_non_terminal}/{checked_non_terminal} non-terminal, \
         {matched_terminal}/{checked_terminal} terminal), {} mismatched",
        mismatches.len()
    );
    for m in &mismatches {
        println!("  MISMATCH {m:?}");
    }

    assert!(total_checked > 100, "sample too small: {total_checked}");
    assert!(
        mismatches.is_empty(),
        "{} of {total_checked} sampled positions disagree with the oracle for their kind (real \
         tk-core successors for non-terminal, tk_eval::terminal_score for terminal): \
         {mismatches:?}",
        mismatches.len()
    );
}
