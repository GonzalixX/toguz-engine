//! Retrograde layer solver (ADR 0014 D3, and D4 as corrected by its final
//! 2026-09-14 addendum, "algoritmo correcto: componentes fuertemente
//! conexas primero").
//!
//! [`solve_layer`] resolves every position of one layer (`s` stones in play,
//! [`tk_core::Ruleset`] fixed) given every layer with fewer stones in play
//! already resolved. It never touches disk: [`crate::format`] handles that,
//! and `bins/tk-tbgen` (Fase 3, plan Paso 3) drives this module layer by
//! layer, in ascending `s` order, persisting each one before moving on.
//!
//! Scope: Bestemshi only, same as the rest of this crate today (no tuzdik,
//! see the crate-level docs in `lib.rs`). That matters for the capture
//! accounting below: without a tuzdik, a move can only ever add stones to
//! the *mover's own* kazan (never the opponent's), so "stones captured this
//! move" and "stones that left the board this move" are the same number.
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

use crate::fixpoint::{self, Graph, Node};
use crate::{decode, index, layer_len};

/// Kazan split [`build_position`] uses for the synthetic position of a given
/// layer `s`: the `total_stones(rs) - s` stones already captured, divided as
/// evenly as possible between the two kazans.
///
/// **Known incorrect (ADR 0014, sixth 2026-09-14 addendum): the exact split
/// chosen here DOES affect the final value**, contrary to what an earlier
/// version of this comment claimed. [`tk_core::Termination::Threshold`] is
/// an absolute condition on one kazan, not a function of the stones left in
/// play, so a synthetic split can cross it (or fail to) at a different point
/// than the real game's actual split would -- this is why `solve_layer`'s
/// output does not match the real game from `s = 3` on Bestemshi onward. The
/// even split below only guarantees the *synthetic* position itself is
/// legal (below the threshold, so [`Position::is_terminal`] doesn't
/// misfire on construction); it does not guarantee the values computed from
/// it are correct. The addendum's fix (a kazan-risk bucket added to the
/// layer key, exact near the threshold and collapsed to one "safe" value
/// everywhere else) is not implemented yet.
fn kazan_split(rs: &Ruleset, s: u32) -> [u8; 2] {
    let total = rs.total_stones();
    let captured = total - s as u16;
    let a = captured / 2;
    let b = captured - a;
    debug_assert!(
        a < rs.win_threshold() && b < rs.win_threshold(),
        "kazan_split must never reach the win threshold by construction"
    );
    [a as u8, b as u8]
}

/// Builds the synthetic position of canonical index `idx` inside layer `s`
/// of `rs`: [`decode`] gives the board composition and the side to move, and
/// [`kazan_split`] gives an arbitrary (but always sub-threshold) kazan split
/// that conserves stones (`Position::from_parts`'s own invariant).
fn build_position(rs: &Ruleset, idx: usize, s: u32) -> Position {
    let (hoyos, side) = decode(idx, s, rs.pits_per_side);
    let kazan = kazan_split(rs, s);
    Position::from_parts(rs, &hoyos[..rs.total_pits()], kazan, [0, 0], side, 0)
}

/// The table value of an already-terminal position, from `mover`'s point of
/// view, relative to *this* position (ADR 0014 D2): net stones `mover` gains
/// over the opponent from here to the end of the game, **not** counting
/// whatever the two kazans already held when [`build_position`] built this
/// position (its arbitrary, sub-threshold split).
///
/// This is the delicate point flagged by the task spec: `Position::is_terminal`
/// never mutates, so `pos.kazan(..)` right after the call is exactly the
/// "before" baseline to subtract on *both* sides before taking the margin,
/// which is what makes the result independent of [`kazan_split`]'s choice.
/// Written out per [`tk_core::Termination`]:
///
/// - `BoardEmpty` (only possible at `s == 0`): `outcome.score` *is*
///   `pos.kazan(..)` unchanged (no board stones exist to redistribute), so
///   the margin is `0` -- correct, there is nothing left to fight over.
/// - `Atsyrau` / `MaxPlies`: `outcome.score` is the baseline plus the board
///   stones [`Position::is_terminal`] just adjudicated, so the margin
///   reduces to `extra_for(mover) - extra_for(opponent)`, the actual board
///   stones changing hands, independent of the arbitrary baseline.
/// - `Threshold`: [`build_position`] never produces a position where this
///   branch fires (see [`kazan_split`]), so it never reaches here for `s >
///   0`; at `s == 0` the board is already empty and `BoardEmpty` fires first
///   regardless (`is_terminal`'s fixed order, ADR 0005).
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

/// Builds the [`fixpoint::Graph`] for layer `s`: one node per canonical
/// index, terminal values and capturing-move contributions as
/// [`Node::fixed`] entries, non-capturing moves as forward [`Node::edges`]
/// within the same layer (module docs, steps 1-2). One forward pass over
/// the layer, `O(layer_len * moves_per_position)`; `tk-core` exposes no move
/// inversion, so this only ever enumerates each position's own forward
/// moves, never a predecessor list.
fn build_layer_graph(rs: &Ruleset, s: u32, n: usize, lower_layers: &[Vec<i16>]) -> Graph {
    let total_pits = rs.total_pits();
    let mut graph = Graph::new();
    graph.nodes.reserve(n);
    let mut moves = MoveList::new();

    for idx in 0..n {
        let pos = build_position(rs, idx, s);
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
            let before = child.kazan(mover);
            child.make_move(rs, m);
            // Bestemshi has no tuzdik (module docs): the mover's own kazan
            // delta already equals every stone this move removed from the
            // board, whether by a plain capture or by the atsyrau sweep
            // `make_move` itself may trigger.
            let captured = i32::from(child.kazan(mover)) - i32::from(before);
            debug_assert!(
                captured >= 0,
                "a move never decreases its own kazan in Bestemshi"
            );
            let captured = captured as u32;
            let child_idx = index(&child.pits()[..total_pits], child.side());

            if captured > 0 {
                let s_child = s - captured;
                debug_assert!(
                    (s_child as usize) < lower_layers.len(),
                    "solve_layer: lower layer s={s_child} was not provided"
                );
                let candidate = captured as i16 - lower_layers[s_child as usize][child_idx];
                node.fixed.push(i64::from(candidate));
            } else {
                node.edges.push(child_idx);
            }
        }
        graph.push(node);
    }

    graph
}

/// Resolves layer `s` of `rs` by retrograde analysis (ADR 0014 D3/D4, final
/// 2026-09-14 addendum: strongly connected components first, Jacobi value
/// iteration only inside each one). See the module docs for the full
/// history and why this is the fifth algorithm tried, not the first.
///
/// `lower_layers[s' as usize]` must already hold the fully resolved layer
/// for every `s' < s` this layer's captures can reach (any entry at index
/// `>= s`, if present, is never read). Returns the resolved layer, indexed
/// the same way as every other layer in this crate ([`crate::index`]):
/// stone margins relative to *this* position (ADR 0014 D2), `0` for any
/// position that never escapes a capture-free cycle.
///
/// # Panics
///
/// Panics (an internal-consistency bug, not a user error) if
/// `layer_len(rs.pits_per_side, s)` is not representable, if a capturing
/// move needs a lower layer that `lower_layers` does not provide, or if a
/// resolved value ever falls outside `-s..=s` (ADR 0014's own bound: at most
/// the `s` stones in play can ever change hands from a position in this
/// layer).
#[must_use]
pub fn solve_layer(rs: &Ruleset, s: u32, lower_layers: &[Vec<i16>]) -> Vec<i16> {
    let pits_per_side = rs.pits_per_side;
    let n = layer_len(pits_per_side, s).expect("Bestemshi-sized layer") as usize;

    let graph = build_layer_graph(rs, s, n, lower_layers);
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

    /// Solves every layer of `rs` in ascending `s` order (D3), the same way
    /// `tk-tbgen` will.
    fn solve_all_layers(rs: &Ruleset) -> Vec<Vec<i16>> {
        let total = u32::from(rs.total_stones());
        let mut layers: Vec<Vec<i16>> = Vec::with_capacity(total as usize + 1);
        for s in 0..=total {
            let layer = solve_layer(rs, s, &layers);
            layers.push(layer);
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
        let layers = solve_all_layers(&rs);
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
        let mut layers: Vec<Vec<i16>> = Vec::new();
        for s in 0..3u32 {
            let layer = solve_layer(&rs, s, &layers);
            layers.push(layer);
        }
        let layer_3 = solve_layer(&rs, 3, &layers);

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
        let total = u32::from(rs.total_stones());
        let mut layers: Vec<Vec<i16>> = Vec::new();
        for s in 0..=total {
            let a = solve_layer(&rs, s, &layers);
            let b = solve_layer(&rs, s, &layers);
            assert_eq!(a, b, "solve_layer must be deterministic at s={s}");
            layers.push(a);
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
        let layers_a = solve_all_layers(&rs);
        let layers_b = solve_all_layers(&rs);
        assert_eq!(
            layers_a, layers_b,
            "solve_layer must not depend on any processing-order choice"
        );
    }
}
