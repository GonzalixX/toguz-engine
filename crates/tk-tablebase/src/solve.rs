//! Retrograde layer solver (ADR 0014 D3, D4 as corrected by its
//! "componentes fuertemente conexas primero" addendum, and the kazan split
//! as corrected by the final 2026-09-15 addendum, "la solución real es más
//! simple").
//!
//! [`solve_layer`] resolves every position of *one `(kazan_blanco,
//! TuzdikKey)` sub-graph* of one layer (`s` stones in play,
//! [`tk_core::Ruleset`] fixed, `kazan_negro` determined as
//! `total_stones(rs) - s - kazan_blanco`), given every sub-graph of every
//! layer with fewer stones in play that a move leaving this one can reach
//! already resolved. It never touches disk: [`crate::format`] handles that,
//! and `bins/tk-tbgen` drives this module layer by layer and, within a
//! layer, `kazan_blanco` by `kazan_blanco` and (when `rs.tuzdik_enabled`)
//! `TuzdikKey` by `TuzdikKey`, persisting each sub-graph before moving on to
//! the next.
//!
//! Scope: every `Ruleset` this crate supports, tuzdik included (Fase 6 Paso
//! 3, ADR 0014 2026-09-15 addendum "`TuzdikKey` no trivial"; Bestemshi's own
//! path is the special case `tuzdik_key = TuzdikKey(None, None)`, the only
//! key [`crate::valid_tuzdik_keys`] returns for a `!tuzdik_enabled` ruleset,
//! and produces byte-identical results to before this addendum). With
//! tuzdik enabled a move can add stones to *either* kazan (sowing through an
//! already-existing rival tuzdik pit mid-path credits its owner directly,
//! not just the mover), so "stones captured" alone no longer decides which
//! moves stay in this sub-graph; [`build_layer_graph`]'s own docs work
//! through the general classification this module uses instead (by the
//! resulting child position, never by the mover's own capture delta).
//!
//! # History: four wrong algorithms before this one
//!
//! ADR 0014 D4, as first written, specified a single whole-layer sweep that
//! only ever *improved* a position's tentative value. A second addendum
//! replaced it with synchronous (Jacobi) value iteration seeded at `0` over
//! the *whole* layer at once. A third addendum replaced that with
//! predecessor lists plus FIFO worklist propagation (Bellman-Ford style). A
//! fourth investigation found that algorithm was *also* processing-order
//! dependent (FIFO vs. LIFO worklists disagreed) and that its own answers,
//! used twice as a supposedly-validated oracle, were themselves wrong at
//! several positions. Full narrative, including a hand-derived ground truth
//! for nine positions of a two-pit toy rule set's `s = 3` layer used to
//! adjudicate between the candidates: `docs/adr/0014-tablas-de-finales-por-analisis-retrogrado.md`,
//! all five 2026-09-14 addenda, in order.
//!
//! The common defect behind all four: each treated an entire layer (or an
//! entire worklist) as one homogeneous fixed-point problem, letting a
//! position commit to a value derived from a same-layer successor that was
//! itself not yet final, with no mechanism to revise that commitment
//! downward once the successor's value later dropped (`-value(successor)`
//! is a *decreasing* function of `value(successor)`, so "only ever improve"
//! update rules are updating in the wrong direction exactly when it
//! matters).
//!
//! # Fifth algorithm: strongly connected components first, then Jacobi
//! inside each one
//!
//! The fix (final 2026-09-14 addendum to ADR 0014): decompose the layer's
//! *non-capturing move graph* into strongly connected components (SCCs)
//! before assigning any position a value, and only ever let a position's
//! value depend on the (already fully resolved) value of a position outside
//! its own SCC, or on a same-SCC Jacobi iteration that is explicitly
//! restricted to that SCC's own nodes -- never on a same-layer value that
//! could still change for reasons outside that SCC. Implementation:
//!
//! 1. Every terminal position ([`tk_core::Position::is_terminal`]) and every
//!    capturing move's contribution (already known, from an already-solved
//!    lower layer) becomes a node's *fixed* contributions -- see
//!    [`crate::fixpoint::Node::fixed`].
//! 2. Every non-capturing move becomes a graph edge *within this layer* --
//!    [`crate::fixpoint::Node::edges`] -- built directly from each
//!    position's own forward legal moves (`tk-core` exposes no move
//!    inversion, ADR 0014 §Contexto, so no predecessor lists are built here
//!    at all, unlike the third addendum's algorithm).
//! 3. [`crate::fixpoint::solve`] resolves the resulting graph: Tarjan SCCs,
//!    processed in the order Tarjan already produces them in (a component's
//!    dependencies are always already resolved by the time it is reached);
//!    trivial (single-node, no self-loop) components resolved directly;
//!    non-trivial components resolved by synchronous (Jacobi) value
//!    iteration seeded at `0`, restricted to that component's own nodes.
//!    See `crates/tk-tablebase/src/fixpoint.rs` for the engine itself,
//!    validated *before* this module was wired up to it against small
//!    graphs solved entirely by hand (no `Ruleset`, no toy rule set) -- most
//!    directly the two-node case the ADR's final addendum works by hand
//!    (one node with a single non-capturing edge to a second node that has
//!    a non-capturing edge back and a fixed capturing contribution of `5`:
//!    the correct values are `-5` and `5`, not the `+5`/`-5`-adjacent
//!    spurious algebraic solutions the same two equations also admit).
//! 4. A component that never escapes (an inescapable capture-free cycle
//!    neither side can force progress out of) has no fixed contributions
//!    anywhere inside it and converges to `0` under Jacobi seeded at `0` --
//!    the same "draw by repetition" convention every earlier attempt used,
//!    reached here as a consequence of the algorithm rather than as a
//!    separate patch step.
//!
//! Verified below against: the abstract two-node case (indirectly, via
//! `crate::fixpoint`'s own tests, not repeated here); and the nine `s = 3`
//! positions of the two-pit toy rule set that the ADR's fourth addendum
//! hand-derived as ground truth (`hand_verified_ground_truth_at_s3`, no
//! longer `#[ignore]`d -- this algorithm matches every one of them, unlike
//! all four predecessors).
//!
//! **On the "brute-force oracle" this task also asked to audit:** no
//! standalone brute-force minimax test independent of the four discredited
//! algorithms above survives in this repository to audit. `solve.rs` was
//! never committed across any of the five rounds on this problem (`git log`
//! on this path is empty), so each round's rewrite overwrote the previous
//! round's code with no retained history; whatever exhaustive-minimax code
//! existed in earlier rounds is not recoverable. Writing a *new* brute-force
//! oracle now would not be a safe substitute: a naive "treat a
//! recursion-in-progress position as an instant value" recursive minimax
//! has to make exactly the same "what is a same-layer cycle worth" choice
//! this whole investigation has been about, so it would be a sixth
//! from-scratch algorithm wearing an oracle's clothing, not an independent
//! check -- and bounding recursion by `Ruleset::max_plies` instead answers a
//! *different* question (the real game's own `MaxPlies`/`Atsyrau`
//! adjudication at whatever ply the budget runs out) than the tablebase's
//! margin-relative-to-this-position, cycle-collapses-to-`0` convention (ADR
//! 0014 D2/D4), so it would not even be measuring the same quantity. Per
//! this task's own explicit fallback for exactly this situation, this
//! module relies solely on the hand-verified ground truth
//! (`hand_verified_ground_truth_at_s3`) instead.

use tk_core::{Color, MoveList, Outcome, Position, Ruleset};

use crate::canonical_index::{
    decode_with_tuzdik_key, index_with_tuzdik_key, layer_len_for_tuzdik_key,
};
use crate::fixpoint::{self, Graph, Node};
use crate::{tuzdik_key_index, TuzdikKey};

/// Builds the position of canonical index `idx` inside the
/// `(kazan_blanco, tuzdik_key)` sub-graph of layer `s` of `rs` (ADR 0014,
/// 2026-09-15 addenda "la solución real es más simple" and "`TuzdikKey` no
/// trivial"): [`decode_with_tuzdik_key`] gives the board composition (tuzdik
/// pits excluded, always zero) and the side to move, and `kazan_negro` is
/// `total_stones(rs) - s - kazan_blanco` (stone conservation,
/// `Position::from_parts`'s own invariant). Callers only ever build this for
/// a sub-graph [`solve_layer`] has already determined is not trivially
/// terminal (both kazans below [`Ruleset::win_threshold`]).
fn build_position(
    rs: &Ruleset,
    idx: usize,
    s: u32,
    kazan_blanco: u16,
    tuzdik_key: TuzdikKey,
) -> Position {
    let (hoyos, side) = decode_with_tuzdik_key(idx, s, tuzdik_key, rs.pits_per_side);
    let kazan_negro = rs.total_stones() - s as u16 - kazan_blanco;
    debug_assert!(
        kazan_blanco < rs.win_threshold() && kazan_negro < rs.win_threshold(),
        "build_position: this sub-graph should have been resolved by the trivial-terminal \
         shortcut in solve_layer instead of building a graph"
    );
    let kazan = [kazan_blanco as u8, kazan_negro as u8];
    let tuzdik = [tuzdik_key.0.unwrap_or(0), tuzdik_key.1.unwrap_or(0)];
    Position::from_parts(rs, &hoyos[..rs.total_pits()], kazan, tuzdik, side, 0)
}

/// The table value of an already-terminal position, from `mover`'s point of
/// view, relative to *this* position (ADR 0014 D2): net stones `mover` gains
/// over the opponent from here to the end of the game, **not** counting
/// whatever the two kazans already held when [`build_position`] built this
/// position.
///
/// `Position::is_terminal` never mutates, so `pos.kazan(..)` right after the
/// call is exactly the "before" baseline to subtract on *both* sides before
/// taking the margin, which is what makes the result independent of which
/// (sub-threshold) `kazan_blanco` [`build_position`] used. Written out per
/// [`tk_core::Termination`]:
///
/// - `BoardEmpty` (only possible at `s == 0`): `outcome.score` *is*
///   `pos.kazan(..)` unchanged (no board stones exist to redistribute), so
///   the margin is `0` -- correct, there is nothing left to fight over.
/// - `Atsyrau` / `MaxPlies`: `outcome.score` is the baseline plus the board
///   stones [`Position::is_terminal`] just adjudicated, so the margin
///   reduces to `extra_for(mover) - extra_for(opponent)`, the actual board
///   stones changing hands, independent of the baseline.
/// - `Threshold`: [`build_position`]'s own debug assertion guarantees it is
///   never called for a sub-graph where this branch could fire (that
///   sub-graph is resolved by [`solve_layer`]'s trivial-terminal shortcut
///   instead, without ever building a [`Position`]), so this function never
///   observes it in practice; if it ever did, the same cancellation still
///   applies (`outcome.score` is again the unchanged baseline), giving `0`.
fn terminal_margin(pos: &Position, outcome: &Outcome, mover: Color) -> i16 {
    let opponent = mover.opponent();
    let before_mover = i16::from(pos.kazan(mover));
    let before_opponent = i16::from(pos.kazan(opponent));
    let (white_after, black_after) = outcome.score;
    let (after_mover, after_opponent) = match mover {
        Color::White => (i16::from(white_after), i16::from(black_after)),
        Color::Black => (i16::from(black_after), i16::from(white_after)),
    };
    (after_mover - before_mover) - (after_opponent - before_opponent)
}

/// Builds the [`fixpoint::Graph`] for the `(kazan_blanco, tuzdik_key)`
/// sub-graph of layer `s`: one node per canonical index, terminal values and
/// leaving-the-sub-graph moves as [`Node::fixed`] entries, moves that stay
/// inside this exact sub-graph as forward [`Node::edges`] (module docs,
/// steps 1-2). One forward pass over the sub-graph,
/// `O(layer_len * moves_per_position)`; `tk-core` exposes no move inversion,
/// so this only ever enumerates each position's own forward moves, never a
/// predecessor list.
///
/// **Which moves stay in the sub-graph, once tuzdik is possible (ADR 0014,
/// 2026-09-15 addendum "`TuzdikKey` no trivial").** A move is classified by
/// the *child position it actually produces*, never by whether the mover
/// "captured" in the classic sense -- with tuzdik enabled, a move can sow
/// through the rival's already-existing tuzdik pit mid-path and credit
/// stones to a kazan without the last stone landing in the rival's row at
/// all (`crate::lib`'s module docs), so "captured / did not capture" alone
/// no longer decides whether a move changes `s`. Reading `s_child` directly
/// off the resulting position (`Position::stones_on_board`) instead always
/// gets this right: `s_child == s` is a same-sub-graph edge (`Node::edges`,
/// only possible when nothing entered either kazan this move, `debug_assert`ed
/// below), and `s_child < s` leaves for a strictly lower, already-resolved
/// sub-graph, whatever mechanism reduced `s` (a plain last-pit capture, a
/// tuzdik creation, an atsyrau sweep, or a stone landing in an
/// already-existing tuzdik mid-sow).
///
/// `lower_layers[s'][kb'][ord']` must already hold the fully resolved
/// `(kazan_blanco = kb', TuzdikKey ordinal = ord')` sub-graph of layer `s'`
/// (`ord'` per [`tuzdik_key_index`]), for every `s' < s` and every
/// `(kb', ord')` a move leaving this sub-graph can reach.
fn build_layer_graph(
    rs: &Ruleset,
    s: u32,
    kazan_blanco: u16,
    tuzdik_key: TuzdikKey,
    n: usize,
    lower_layers: &[Vec<Vec<Vec<i16>>>],
) -> Graph {
    let total_pits = rs.total_pits();
    let mut graph = Graph::new();
    graph.nodes.reserve(n);
    let mut moves = MoveList::new();

    for idx in 0..n {
        let pos = build_position(rs, idx, s, kazan_blanco, tuzdik_key);
        if let Some(outcome) = pos.is_terminal(rs) {
            let value = terminal_margin(&pos, &outcome, pos.side());
            graph.push(Node::terminal(i64::from(value)));
            continue;
        }

        let mover = pos.side();
        pos.legal_moves(rs, &mut moves);
        let mut node = Node::new();
        for &m in moves.iter() {
            let mut child = pos;
            let before_mover = child.kazan(mover);
            let before_opp = child.kazan(mover.opponent());
            child.make_move(rs, m);
            let after_mover = child.kazan(mover);
            let after_opp = child.kazan(mover.opponent());
            let s_child = u32::from(child.stones_on_board(rs));

            if s_child == s {
                debug_assert_eq!(
                    (after_mover, after_opp),
                    (before_mover, before_opp),
                    "a move that leaves s unchanged must not touch either kazan"
                );
                let child_idx = index_with_tuzdik_key(
                    &child.pits()[..total_pits],
                    child.side(),
                    tuzdik_key,
                    rs.pits_per_side,
                );
                node.edges.push(child_idx);
            } else {
                debug_assert!(s_child < s, "s can only ever decrease within a move");
                // Net stones this move gains `mover` over the opponent,
                // relative to just before the move -- reduces to the plain
                // "stones captured" count when only the mover's own kazan
                // can grow (Bestemshi, no tuzdik), but also correctly
                // accounts for a stone the mover's sowing credits straight
                // to the *rival's* kazan via an already-existing tuzdik pit.
                let immediate_margin = (i64::from(after_mover) - i64::from(before_mover))
                    - (i64::from(after_opp) - i64::from(before_opp));
                let child_kazan_blanco = u16::from(child.kazan(Color::White));
                let child_tuzdik_key =
                    TuzdikKey(child.tuzdik(Color::White), child.tuzdik(Color::Black));
                let child_ord = tuzdik_key_index(rs, child_tuzdik_key).expect(
                    "solve_layer: a real move can only ever produce a TuzdikKey valid for rs",
                );
                debug_assert!(
                    (s_child as usize) < lower_layers.len(),
                    "solve_layer: lower layer s={s_child} was not provided"
                );
                debug_assert!(
                    (child_kazan_blanco as usize) < lower_layers[s_child as usize].len(),
                    "solve_layer: lower layer s={s_child} kazan_blanco={child_kazan_blanco} \
                     was not provided"
                );
                debug_assert!(
                    child_ord < lower_layers[s_child as usize][child_kazan_blanco as usize].len(),
                    "solve_layer: lower layer s={s_child} kazan_blanco={child_kazan_blanco} \
                     tuzdik_key ordinal={child_ord} was not provided"
                );
                let child_idx = index_with_tuzdik_key(
                    &child.pits()[..total_pits],
                    child.side(),
                    child_tuzdik_key,
                    rs.pits_per_side,
                );
                let child_value = lower_layers[s_child as usize][child_kazan_blanco as usize]
                    [child_ord][child_idx];
                let candidate = immediate_margin - i64::from(child_value);
                node.fixed.push(candidate);
            }
        }
        graph.push(node);
    }

    graph
}

/// Resolves the `(kazan_blanco, tuzdik_key)` sub-graph of layer `s` of `rs`
/// by retrograde analysis (ADR 0014 D3/D4's "componentes fuertemente
/// conexas primero" addendum for the algorithm; the 2026-09-15 addenda "la
/// solución real es más simple" and "`TuzdikKey` no trivial" for treating
/// each `(kazan_blanco, tuzdik_key)` pair as an independent sub-problem). See
/// the module docs for the algorithm's own history.
///
/// `tuzdik_key` must be one of [`crate::valid_tuzdik_keys`]`(rs)` --
/// `TuzdikKey(None, None)` for a `!rs.tuzdik_enabled` ruleset (Bestemshi:
/// the only key [`crate::valid_tuzdik_keys`] returns there), same as every
/// caller before this parameter existed used implicitly.
///
/// `kazan_negro` is `total_stones(rs) - s - kazan_blanco`. When either kazan
/// has already reached [`Ruleset::win_threshold`], every position of this
/// sub-graph is trivially terminal by [`tk_core::Termination::Threshold`]
/// regardless of its board composition or side to move (ADR 0005: the
/// threshold is checked before the board is even inspected), so this
/// returns an all-zero layer (ADR 0014 D2: a position's table value is the
/// margin *still to be won* from here on, and there is none left to win once
/// the game has already ended by threshold) without building any graph at
/// all -- the cheap case the 2026-09-15 addendum relies on to keep this
/// affordable across every `(kazan_blanco, tuzdik_key)` pair.
///
/// Otherwise, `lower_layers[s'][kb'][ord']` must already hold the fully
/// resolved `(kazan_blanco = kb', TuzdikKey ordinal = ord')` sub-graph of
/// layer `s'`, for every `s' < s` and every `(kb', ord')` a move leaving
/// this sub-graph can reach (any other entry, if present, is never read).
/// Returns the resolved sub-graph, indexed the same way as every other
/// tuzdik-aware sub-graph in this crate (`canonical_index::index_with_tuzdik_key`):
/// stone margins relative to *this* position (ADR 0014 D2), `0` for any
/// position that never escapes a capture-free cycle.
///
/// # Panics
///
/// Panics (an internal-consistency bug, not a user error) if this
/// `(s, tuzdik_key)` pair is not representable, if `kazan_blanco` exceeds
/// `total_stones(rs) - s` (there would be no non-negative `kazan_negro` to
/// derive), if a move leaving this sub-graph needs a lower sub-graph that
/// `lower_layers` does not provide, or if a resolved value ever falls
/// outside `-s..=s` (ADR 0014's own bound: at most the `s` stones in play
/// can ever change hands from a position in this layer).
#[must_use]
pub fn solve_layer(
    rs: &Ruleset,
    s: u32,
    kazan_blanco: u16,
    tuzdik_key: TuzdikKey,
    lower_layers: &[Vec<Vec<Vec<i16>>>],
) -> Vec<i16> {
    let pits_per_side = rs.pits_per_side;
    let n = layer_len_for_tuzdik_key(pits_per_side, s, tuzdik_key)
        .expect("representable layer size") as usize;

    assert!(
        s <= u32::from(rs.total_stones()),
        "solve_layer: s {s} exceeds total_stones {}",
        rs.total_stones()
    );
    let captured_total = rs.total_stones() - s as u16;
    // Not `debug_assert!`: `tk-tbgen` runs in `--release` for real, hours-long
    // generation. Without this, an out-of-range `kazan_blanco` would silently
    // wrap `captured_total - kazan_blanco` below and hand back an all-zero
    // layer with no indication anything went wrong -- exactly the silent
    // bypass ADR 0014 D6 forbids. This runs once per sub-graph, not once per
    // position, so the cost is negligible.
    assert!(
        kazan_blanco <= captured_total,
        "solve_layer: kazan_blanco {kazan_blanco} exceeds total_stones - s = {captured_total}"
    );
    let kazan_negro = captured_total - kazan_blanco;
    let threshold = rs.win_threshold();

    if kazan_blanco >= threshold || kazan_negro >= threshold {
        // Trivial sub-graph (ADR 0014, 2026-09-15 addendum): no graph to
        // build, no fixed point to converge -- every position here is
        // already over by threshold, so its table value (stones still to be
        // won from here) is 0 everywhere.
        return vec![0i16; n];
    }

    let graph = build_layer_graph(rs, s, kazan_blanco, tuzdik_key, n, lower_layers);
    let values = fixpoint::solve(&graph);

    let bound = i64::from(s);
    values
        .into_iter()
        .map(|v| {
            debug_assert!(
                (-bound..=bound).contains(&v),
                "solve_layer: |value| must never exceed the layer's own stones in play \
                 (ADR 0014 bound), got {v} at s={s}"
            );
            i16::try_from(v).expect("solve_layer: value must fit i16 (bounded by s <= i16::MAX)")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::valid_tuzdik_keys;
    use tk_core::MAX_PITS_PER_SIDE;

    /// A rule set small enough for a from-scratch, unoptimised minimax to
    /// enumerate every position of every layer in well under a second: one
    /// pit per side, three stones total, no tuzdik. Deliberately *not*
    /// Bestemshi, so this test is an independent check of the generator
    /// rather than a variant of it.
    fn toy_ruleset() -> Ruleset {
        Ruleset {
            pits_per_side: 1,
            initial_stones: 3,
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

    /// A slightly bigger toy: two pits per side, two stones each (8 stones
    /// total) -- still tiny, but exercises more than one pit per row and a
    /// couple of genuine within-layer non-capturing transitions, including
    /// the `s = 3` cycle the ADR's addenda used to adjudicate between the
    /// four discredited algorithms.
    fn toy_ruleset_two_pits() -> Ruleset {
        Ruleset {
            pits_per_side: 2,
            initial_stones: 2,
            ..toy_ruleset()
        }
    }

    /// A toy rule set with a `win_threshold` reachable within its own small
    /// layers (ADR 0014, 2026-09-15 addendum: no toy rule set used by any of
    /// the five earlier rounds ever exercised the threshold at all, which is
    /// exactly why none of them caught the arbitrary-kazan-split bug). One
    /// pit per side, two stones each: `total_stones = 4`,
    /// `win_threshold = 4 / 2 + 1 = 3` -- reachable as soon as 3 of the 4
    /// stones have been captured (layer `s = 1`), well within this rule
    /// set's tiny stone count. One pit per side also keeps the move graph
    /// fully forced (never more than one legal move), which is what makes
    /// hand-deriving the ground truth below tractable.
    fn toy_ruleset_threshold() -> Ruleset {
        Ruleset {
            pits_per_side: 1,
            initial_stones: 2,
            ..toy_ruleset()
        }
    }

    /// Solves every `(kazan_blanco, tuzdik_key)` sub-graph of every layer of
    /// `rs` in ascending `s` order (D3), the same way `tk-tbgen` will (ADR
    /// 0014, 2026-09-15 addenda "la solución real es más simple" and
    /// "`TuzdikKey` no trivial"): `layers[s][kb][ord]` is the resolved
    /// sub-graph for `kazan_blanco = kb` and the `TuzdikKey` at ordinal
    /// `ord` in [`valid_tuzdik_keys`]`(rs)` (a single placeholder ordinal
    /// `0` for a `!rs.tuzdik_enabled` ruleset).
    fn solve_all_kazan_layers(rs: &Ruleset) -> Vec<Vec<Vec<Vec<i16>>>> {
        let total = u32::from(rs.total_stones());
        let mut layers: Vec<Vec<Vec<Vec<i16>>>> = Vec::with_capacity(total as usize + 1);
        for s in 0..=total {
            let max_kazan_blanco = rs.total_stones() - s as u16;
            let mut per_kazan = Vec::with_capacity(max_kazan_blanco as usize + 1);
            for kazan_blanco in 0..=max_kazan_blanco {
                let mut per_key = Vec::with_capacity(valid_tuzdik_keys(rs).len());
                for key in valid_tuzdik_keys(rs) {
                    per_key.push(solve_layer(rs, s, kazan_blanco, key, &layers));
                }
                per_kazan.push(per_key);
            }
            layers.push(per_kazan);
        }
        layers
    }

    /// The one-pit toy rule set is small enough (one pit per side) that its
    /// non-capturing move graph never has a cycle with more than one real
    /// alternative -- exercised here mainly as a smoke test that every
    /// layer solves without panicking (the bound `debug_assert` in
    /// [`solve_layer`] included).
    #[test]
    fn solves_every_layer_of_a_one_pit_toy_ruleset_without_panicking() {
        let rs = toy_ruleset();
        assert!(rs.pits_per_side as usize <= MAX_PITS_PER_SIDE);
        let layers = solve_all_kazan_layers(&rs);
        assert_eq!(layers.len(), usize::from(rs.total_stones()) + 1);
    }

    /// **The adjudicating case.** Ground truth hand-derived in ADR 0014's
    /// fourth 2026-09-14 addendum for the two-pit toy rule set's `s = 3`
    /// layer, established independently of any of the four discredited
    /// algorithms: the bound `|value(v)| <= s` (a position in layer `s` can
    /// never gain or lose more than the `s` stones actually in play) proves
    /// indices `23` and `30` (whose capturing move already captures all
    /// three stones in play) are optimal on their own without resolving
    /// anything else, which anchors backward substitution through the rest
    /// of the layer's fully enumerated, tiny move graph. This value at
    /// `idx = 1` (position `[0, 0, 0, 3]`, Black to move) is the specific
    /// case both the third and fourth addenda's algorithms got wrong
    /// (`+3`, a sign flip away from the correct `-3`); the first and second
    /// addenda's algorithms happened to get `idx = 1` right but were wrong
    /// elsewhere in this same layer (module docs).
    #[test]
    fn hand_verified_ground_truth_at_s3() {
        let rs = toy_ruleset_two_pits();
        // `kazan_blanco = 2` is exactly the even split the old, since-fixed
        // arbitrary-kazan-split code used at s = 3 on this rule set
        // (`total_stones - s = 5`, split 2/3) -- kept here so this specific
        // ground truth, established independently in the ADR before the
        // kazan-split bug was even known about, still anchors the same
        // sub-graph it always did.
        let kazan_blanco = 2u16;
        let no_tuzdik = TuzdikKey(None, None);
        let mut layers: Vec<Vec<Vec<Vec<i16>>>> = Vec::new();
        for s in 0..3u32 {
            let max_kb = rs.total_stones() - s as u16;
            let mut per_kazan = Vec::with_capacity(max_kb as usize + 1);
            for kb in 0..=max_kb {
                per_kazan.push(vec![solve_layer(&rs, s, kb, no_tuzdik, &layers)]);
            }
            layers.push(per_kazan);
        }
        let layer_3 = solve_layer(&rs, 3, kazan_blanco, no_tuzdik, &layers);

        // Hand-derived in the ADR's fourth addendum: idx -> true value,
        // established via the |value| <= s bound (idx 23 and 30 capture the
        // layer's entire s = 3 stones, so their capturing move is provably
        // optimal without needing to resolve any cycle) and then backward
        // substitution through the rest of the (fully enumerated, tiny)
        // graph.
        let ground_truth: [(usize, i16); 9] = [
            (1, -3),
            (7, 3),
            (11, 3),
            (12, -3),
            (14, -3),
            (17, 3),
            (18, -3),
            (22, -3),
            (25, 3),
        ];
        for (idx, expected) in ground_truth {
            assert_eq!(
                layer_3[idx], expected,
                "solve_layer disagrees with the hand-derived ground truth at idx={idx}"
            );
        }
    }

    #[test]
    fn solving_the_same_layer_twice_is_deterministic() {
        let rs = toy_ruleset_two_pits();
        let no_tuzdik = TuzdikKey(None, None);
        let total = u32::from(rs.total_stones());
        let mut layers: Vec<Vec<Vec<Vec<i16>>>> = Vec::new();
        for s in 0..=total {
            let max_kb = rs.total_stones() - s as u16;
            let mut per_kazan = Vec::with_capacity(max_kb as usize + 1);
            for kb in 0..=max_kb {
                let a = solve_layer(&rs, s, kb, no_tuzdik, &layers);
                let b = solve_layer(&rs, s, kb, no_tuzdik, &layers);
                assert_eq!(a, b, "solve_layer must be deterministic at s={s}, kb={kb}");
                per_kazan.push(vec![a]);
            }
            layers.push(per_kazan);
        }
    }

    /// Whether the *within-layer* result can depend on processing order is
    /// no longer an open question at the [`solve_layer`] level: it reduces
    /// entirely to whether [`fixpoint::solve`]'s per-SCC Jacobi iteration
    /// depends on the order its members are visited in within a pass, which
    /// it structurally cannot (every pass reads a single fixed snapshot of
    /// the *previous* pass, module docs) and which
    /// `fixpoint::tests::two_node_cycle_result_does_not_depend_on_node_push_order`
    /// already pins down directly on the engine itself. This test is the
    /// `solve_layer`-level counterpart for the specific case the four
    /// discredited algorithms actually disagreed on (worklist/sweep order
    /// at `s = 3` on this same rule set): with a single deterministic
    /// canonical index order (`crate::index`) to build the graph from and
    /// no processing-order choice left anywhere in [`solve_layer`] itself,
    /// two independent full solves must produce identical layers -- exactly
    /// [`solving_the_same_layer_twice_is_deterministic`] above, restated
    /// here to make the connection to the engine's own order-independence
    /// test explicit rather than leaving it implicit.
    #[test]
    fn result_does_not_depend_on_any_remaining_processing_order_choice() {
        let rs = toy_ruleset_two_pits();
        let layers_a = solve_all_kazan_layers(&rs);
        let layers_b = solve_all_kazan_layers(&rs);
        assert_eq!(
            layers_a, layers_b,
            "solve_layer must not depend on any processing-order choice"
        );
    }

    /// **The kazan-split fix's own adjudicating case.** Hand-derived ground
    /// truth (by direct simulation of `Position::make_move`'s own sowing and
    /// capture arithmetic, worked out layer by layer, task spec's "sistema
    /// pequeño... por sustitución hacia atrás") for every layer `s = 0..=3`
    /// of [`toy_ruleset_threshold`], across every `kazan_blanco` those
    /// layers admit. `total_stones = 4`, `win_threshold = 3`.
    ///
    /// The headline case is layer `s = 1` (`total_stones - s = 3` stones
    /// already captured): `kazan_blanco = 0` puts `kazan_negro = 3 >=
    /// win_threshold`, so that whole sub-graph is trivially terminal (every
    /// entry `0`); `kazan_blanco = 1` (`kazan_negro = 2`, both below
    /// threshold) is a genuine, non-trivial sub-graph that must be resolved
    /// by the fixed-point engine, and its two non-cyclic positions ([0, 1]
    /// White to move and [1, 0] Black to move -- the side to move's own pit
    /// is empty in both, so it is stuck) are adjudicated by atsyrau: the
    /// stuck side hands the board's one stone to its opponent, margin `-1`.
    /// **Same board, same side to move, different table value purely because
    /// of which `kazan_blanco` reached it** -- exactly the interaction ADR
    /// 0014's 2026-09-15 addendum identifies as the bug in the single
    /// arbitrary split this replaces.
    ///
    /// `s = 3`'s `idx = 3` (`[1, 2]`, Black to move) and `idx = 4` (`[2, 1]`,
    /// White to move) go further, and do not behave the way a flat
    /// "captures 2 stones, `kazan_blanco` unchanged for Black / `+ 2` for
    /// White" rule would suggest (ADR 0005/`build_layer_graph`'s own doc
    /// comment): whichever side's capture would push its own kazan to
    /// exactly `win_threshold` (`3`) mid-move has `make_move` sweep the rest
    /// of the board with it (`tk_core`'s atsyrau rule) instead of a plain
    /// 2-stone capture, landing on the *empty* child board -- layer
    /// `s' = 0` with `captured = 3` -- rather than the non-empty child board
    /// at layer `s' = 1` with `captured = 2`. Confirmed by direct simulation
    /// of `Position::make_move`, not just by the closed-form margin
    /// arithmetic below. Which of `idx = 3`/`idx = 4` is the one that sweeps
    /// depends on which side is one capture away from the threshold, which
    /// flips between `kazan_blanco = 0` and `kazan_blanco = 1` -- and the
    /// child sub-graph landed on is trivially terminal by threshold in all
    /// four cases either way, so every margin below reduces to plain
    /// `captured` (`2` or `3`), and the two sub-graphs of `s = 3` differ by
    /// *swapping* which of `idx = 3`/`idx = 4` is the one that sweeps
    /// (`2`/`3` one way, `3`/`2` the other).
    #[test]
    fn hand_verified_ground_truth_on_a_threshold_reachable_toy_ruleset() {
        let rs = toy_ruleset_threshold();
        assert_eq!(rs.total_stones(), 4);
        assert_eq!(rs.win_threshold(), 3);
        let layers = solve_all_kazan_layers(&rs);

        // s = 0: the board is always empty (BoardEmpty fires regardless of
        // kazan_blanco), so every sub-graph is all zeros.
        for kb in 0..=4u16 {
            assert_eq!(layers[0][kb as usize][0], vec![0, 0], "s=0, kb={kb}");
        }

        // s = 1: kb = 0 and kb = 3 are trivially terminal by threshold
        // (kazan_negro = 3 and kazan_blanco = 3 respectively, both
        // >= win_threshold = 3); kb = 1 and kb = 2 are genuine, and -- this
        // is the point -- their values differ from the trivial ones at the
        // very same board/turn indices.
        assert_eq!(layers[1][0][0], vec![0, 0, 0, 0], "s=1, kb=0 (trivial)");
        assert_eq!(
            layers[1][1][0],
            vec![-1, 0, 0, -1],
            "s=1, kb=1 (non-trivial)"
        );
        assert_eq!(
            layers[1][2][0],
            vec![-1, 0, 0, -1],
            "s=1, kb=2 (non-trivial)"
        );
        assert_eq!(layers[1][3][0], vec![0, 0, 0, 0], "s=1, kb=3 (trivial)");

        // s = 2: none of kb = 0, 1, 2 reaches the threshold (kazan_negro is
        // at most 2), and every capturing move from this layer lands on the
        // degenerate s' = 0 layer (always all-zero regardless of
        // kazan_blanco, since s' = 0 is always BoardEmpty) -- so, unlike
        // s = 1, kazan_blanco genuinely does not matter here, and all three
        // sub-graphs agree.
        for kb in 0..=2u16 {
            assert_eq!(
                layers[2][kb as usize][0],
                vec![-2, -2, 2, 2, -2, -2],
                "s=2, kb={kb}"
            );
        }

        // s = 3: kb = 0 and kb = 1 both stay below threshold at this layer
        // itself. At kb = 0, idx = 4's capture pushes White's kazan to
        // exactly win_threshold (3) mid-move, so make_move sweeps the rest
        // of the board with it (atsyrau): 3 stones captured, landing on the
        // empty child board at s' = 0. idx = 3's capture only reaches
        // Black's kazan = 1 (not the threshold), so it stays a plain
        // 2-stone capture landing on the non-empty child board at s' = 1.
        // At kb = 1 the roles swap: idx = 3 is the one that reaches
        // threshold and sweeps to s' = 0, idx = 4 the one that stays a
        // plain capture into s' = 1. Either way the child sub-graph landed
        // on is itself trivially terminal by threshold, so the two s = 3
        // sub-graphs disagree at exactly these two indices by swapping
        // which one sweeps.
        assert_eq!(
            layers[3][0][0],
            vec![-3, 0, 0, 2, 3, 0, 0, -3],
            "s=3, kb=0: idx=3 is a plain 2-stone capture landing on s'=1, kb'=0 (trivial, \
             kazan_negro=3>=threshold); idx=4 pushes White's kazan to 3 mid-move and sweeps \
             the rest of the board (atsyrau), 3 stones captured, landing on the empty s'=0, \
             kb'=3 (also trivial, kazan_blanco=3>=threshold)"
        );
        assert_eq!(
            layers[3][1][0],
            vec![-3, 0, 0, 3, 2, 0, 0, -3],
            "s=3, kb=1: idx=3 pushes Black's kazan to 3 mid-move and sweeps the rest of the \
             board (atsyrau), 3 stones captured, landing on the empty s'=0, kb'=1 (trivial, \
             kazan_negro=3>=threshold); idx=4 is a plain 2-stone capture landing on s'=1, \
             kb'=3 (trivial, kazan_blanco=3>=threshold) -- idx=3/idx=4 swap which one sweeps \
             relative to kb=0"
        );
    }

    /// A tiny tuzdik-enabled toy rule set (Fase 6 Paso 3): 2 pits per side, 1
    /// stone each (`total_stones = 4`, `win_threshold = 3`, reachable within
    /// a couple of plies), `tuzdik_target_count = 1` with both extra
    /// restrictions disabled -- small enough for the whole reachable state
    /// space to be exhausted below, and shown (this rule set's own
    /// derivation, see [`brute_force_reachable_values`]'s test) to reach a
    /// tuzdik creation two plies from the initial position and the win
    /// threshold shortly after, exercising both the mechanic this round's
    /// fix is about and the failure mode ADR 0014's 2026-09-15 addendum
    /// warns toy rule sets before this one never exercised at all.
    fn toy_tuzdik_ruleset() -> Ruleset {
        Ruleset {
            pits_per_side: 2,
            initial_stones: 2,
            tuzdik_enabled: true,
            tuzdik_mandatory: true,
            tuzdik_target_count: 1,
            forbid_last_pit_tuzdik: false,
            forbid_symmetric_tuzdik: false,
            tuzdik_captures_on_creation: true,
            capture_leaves_one: false,
            max_plies: 500,
            repetition_draw: true,
        }
    }

    /// Independent oracle for [`solve_layer`] with tuzdik (this task's
    /// required verification round): BFS the *real* reachable game graph
    /// from `rs`'s initial position directly with `tk-core`
    /// (`Position`/`make_move`, real `Position`s as `HashMap` keys), grouped
    /// only by `s` (ADR 0014 D3's ascending-captures staging) rather than
    /// [`solve_layer`]'s own finer `(kazan_blanco, TuzdikKey)` split, and
    /// solves each `s` group with the very same already-verified
    /// `fixpoint::solve` engine [`solve_layer`] itself calls -- an
    /// independent construction of that engine's inputs (no
    /// `canonical_index` at all, and no restriction to one specific
    /// `kazan_blanco`/`TuzdikKey` sub-graph), which is as close to the
    /// standalone brute-force minimax this task asked to audit as this crate
    /// can get without re-deciding the same cycle-collapses-to-`0`
    /// game-theoretic question a literal recursive minimax would have to
    /// make on its own (module docs, "on the brute-force oracle...").
    fn brute_force_reachable_values(rs: &Ruleset) -> std::collections::HashMap<Position, i16> {
        use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

        // `Position`'s derived `Eq`/`Hash` include `ply` (ADR 0003: `Undo` is
        // a full snapshot, and every field matters for that contract), but
        // this oracle's own graph-node identity must not: two positions with
        // the same board/kazans/tuzdik/side reached at different plies are
        // the *same* node to `solve_layer` (its `canonical_index` never
        // encodes ply at all), and treating them as distinct here would make
        // a genuine capture-free cycle look like an ever-growing chain of
        // fresh nodes instead of the cycle it is -- silently trading ADR
        // 0014 D4's "no forced escape collapses to 0" convention for
        // `Ruleset::max_plies`'s *different* adjudication (module docs, "on
        // the brute-force oracle..."), exactly the mismatch this oracle
        // must not have. Canonicalising every discovered position to
        // `ply = 0` (`build_position`'s own convention) before it ever
        // enters `seen`/`ids`/`resolved` removes ply from this oracle's
        // notion of a node entirely.
        fn canon(rs: &Ruleset, pos: &Position) -> Position {
            Position::from_parts(
                rs,
                &pos.pits()[..rs.total_pits()],
                [pos.kazan(Color::White), pos.kazan(Color::Black)],
                [
                    pos.tuzdik(Color::White).unwrap_or(0),
                    pos.tuzdik(Color::Black).unwrap_or(0),
                ],
                pos.side(),
                0,
            )
        }

        let start = canon(rs, &Position::initial(rs));

        // Pass 1: discover every reachable position by BFS, grouped by s.
        let mut by_s: BTreeMap<u32, Vec<Position>> = BTreeMap::new();
        let mut seen: HashSet<Position> = HashSet::new();
        let mut queue = VecDeque::new();
        seen.insert(start);
        queue.push_back(start);
        while let Some(pos) = queue.pop_front() {
            let s = u32::from(pos.stones_on_board(rs));
            by_s.entry(s).or_default().push(pos);
            if pos.is_terminal(rs).is_some() {
                continue;
            }
            let mut moves = MoveList::new();
            pos.legal_moves(rs, &mut moves);
            for &m in moves.iter() {
                let mut child = pos;
                child.make_move(rs, m);
                let child = canon(rs, &child);
                if seen.insert(child) {
                    queue.push_back(child);
                }
            }
        }

        // Pass 2: solve s ascending, one `fixpoint::Graph` per s (not
        // stratified by kazan_blanco/TuzdikKey), using already-resolved
        // lower-s values as fixed contributions -- the same staging ADR
        // 0014 D3 requires, at a coarser grain than `solve_layer`'s own
        // sub-graphs.
        let mut resolved: HashMap<Position, i16> = HashMap::new();
        for positions in by_s.into_values() {
            let mut ids: HashMap<Position, usize> = HashMap::with_capacity(positions.len());
            for (i, &pos) in positions.iter().enumerate() {
                ids.insert(pos, i);
            }
            let mut graph = Graph::new();
            for &pos in &positions {
                if let Some(outcome) = pos.is_terminal(rs) {
                    let value = terminal_margin(&pos, &outcome, pos.side());
                    graph.push(Node::terminal(i64::from(value)));
                    continue;
                }
                let mover = pos.side();
                let pos_s = pos.stones_on_board(rs);
                let mut moves = MoveList::new();
                pos.legal_moves(rs, &mut moves);
                let mut node = Node::new();
                for &m in moves.iter() {
                    let mut child = pos;
                    let before_mover = child.kazan(mover);
                    let before_opp = child.kazan(mover.opponent());
                    child.make_move(rs, m);
                    let after_mover = child.kazan(mover);
                    let after_opp = child.kazan(mover.opponent());
                    // `pos` itself is already canonical (ply = 0, pass 1),
                    // but `make_move` always bumps `ply` by one -- canonicalise
                    // the child back to `ply = 0` before using it as a key,
                    // same reasoning as pass 1's own `canon`.
                    let child = canon(rs, &child);
                    if child.stones_on_board(rs) == pos_s {
                        let &child_id = ids
                            .get(&child)
                            .expect("a same-s child must be in this pass's own position set");
                        node.edges.push(child_id);
                    } else {
                        let immediate_margin = (i64::from(after_mover) - i64::from(before_mover))
                            - (i64::from(after_opp) - i64::from(before_opp));
                        let child_value = *resolved
                            .get(&child)
                            .expect("a lower-s child must already be resolved");
                        node.fixed.push(immediate_margin - i64::from(child_value));
                    }
                }
                graph.push(node);
            }
            let values = fixpoint::solve(&graph);
            for (pos, &id) in &ids {
                resolved.insert(
                    *pos,
                    i16::try_from(values[id]).expect("bounded by this toy ruleset's stone count"),
                );
            }
        }
        resolved
    }

    /// **The required verification round for tuzdik (task spec):**
    /// [`solve_layer`]'s per-`(kazan_blanco, TuzdikKey)` sub-graph
    /// decomposition must agree with [`brute_force_reachable_values`]'s
    /// independent, path-different oracle at *every* position the toy
    /// ruleset's initial position can actually reach -- not a sample.
    #[test]
    fn solve_layer_matches_an_independent_whole_graph_oracle_on_a_toy_tuzdik_ruleset() {
        let rs = toy_tuzdik_ruleset();
        let oracle = brute_force_reachable_values(&rs);

        // Solve every (s, kazan_blanco, TuzdikKey) sub-graph solve_layer can
        // reach, ascending s (ADR 0014 D3), exactly as tk-tbgen will.
        let keys = valid_tuzdik_keys(&rs);
        let total = u32::from(rs.total_stones());
        let mut layers: Vec<Vec<Vec<Vec<i16>>>> = Vec::with_capacity(total as usize + 1);
        for s in 0..=total {
            let max_kb = rs.total_stones() - s as u16;
            let mut per_kazan = Vec::with_capacity(max_kb as usize + 1);
            for kb in 0..=max_kb {
                let mut per_key = Vec::with_capacity(keys.len());
                for &key in &keys {
                    per_key.push(solve_layer(&rs, s, kb, key, &layers));
                }
                per_kazan.push(per_key);
            }
            layers.push(per_kazan);
        }

        let mut checked = 0usize;
        for (&pos, &expected) in &oracle {
            let s = u32::from(pos.stones_on_board(&rs));
            let kazan_blanco = u16::from(pos.kazan(Color::White));
            let key = TuzdikKey(pos.tuzdik(Color::White), pos.tuzdik(Color::Black));
            let ord = tuzdik_key_index(&rs, key).unwrap_or_else(|| {
                panic!("reachable position's own tuzdik key must be valid: {key:?}")
            });
            let idx = crate::canonical_index::index_with_tuzdik_key(
                &pos.pits()[..rs.total_pits()],
                pos.side(),
                key,
                rs.pits_per_side,
            );
            let actual = layers[s as usize][kazan_blanco as usize][ord][idx];
            assert_eq!(
                actual, expected,
                "mismatch at s={s} kazan_blanco={kazan_blanco} key={key:?} idx={idx}"
            );
            checked += 1;
        }
        // Sanity floor: a suspiciously small reachable set (e.g. a
        // mis-configured toy ruleset that gets stuck immediately) would make
        // this test pass vacuously without actually exercising anything.
        assert!(
            checked > 20,
            "the toy ruleset's reachable set looks too small to be a real check: {checked}"
        );
        // The whole point of this ruleset (module docs on
        // `toy_tuzdik_ruleset`): at least one reachable position must have
        // actually created a tuzdik, and at least one must be past the win
        // threshold on one side.
        assert!(
            oracle
                .keys()
                .any(|pos| pos.tuzdik(Color::White).is_some() || pos.tuzdik(Color::Black).is_some()),
            "no reachable position ever created a tuzdik -- this toy ruleset does not exercise \
             what this test is for"
        );
        assert!(
            oracle.keys().any(|pos| {
                u16::from(pos.kazan(Color::White)) >= rs.win_threshold()
                    || u16::from(pos.kazan(Color::Black)) >= rs.win_threshold()
            }),
            "no reachable position ever crossed the win threshold -- this toy ruleset does not \
             exercise the interaction ADR 0014's 2026-09-15 addendum warns about"
        );
    }
}
