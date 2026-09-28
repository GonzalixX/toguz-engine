//! Integration tests for the alpha-beta repetition heuristic (ADR 0023 D4):
//! a non-root position whose key already occurs in the caller's history is
//! scored as a draw, unless `Ruleset::repetition_draw` is `false`.

use tk_core::{Budget, Color, Position, Ruleset};
use tk_eval::Weights;
use tk_search::{Options, Searcher};

/// A position with exactly one legal move for White: only pit 0 of its row
/// has stones (5, landing entirely within White's own row -- no capture, no
/// tuzdik interaction, so the position after that forced move is completely
/// deterministic), every other White pit empty. Black's row and the two
/// kazans are filled asymmetrically (30 vs 46) so the classical evaluator's
/// verdict on the position after White's move is unambiguously non-zero,
/// whichever side of the ledger it favours.
fn forced_move_position(rs: &Ruleset) -> Position {
    let pits: [u8; 18] = [5, 0, 0, 0, 0, 0, 0, 0, 0, 9, 9, 9, 9, 9, 9, 9, 9, 9];
    let pos = Position::from_parts(rs, &pits, [30, 46], [0, 0], Color::White, 0);
    debug_assert_eq!(
        pos.legal_move_list(rs).len(),
        1,
        "the fixture must have exactly one legal move"
    );
    pos
}

/// The position reached after White's only legal move from
/// [`forced_move_position`]: pit 0's 5 stones land one each into pits 0..4,
/// entirely within White's own row (no capture).
fn child_key(rs: &Ruleset, root: &Position) -> u64 {
    let mut child = *root;
    let mv = root.legal_move_list(rs)[0];
    child.make_move(rs, mv);
    child.zobrist()
}

#[test]
fn a_repeated_key_in_history_scores_a_draw_where_the_same_search_without_it_does_not() {
    let rs = Ruleset::kazakh();
    let root = forced_move_position(&rs);
    let repeated_key = child_key(&rs, &root);

    let mut searcher = Searcher::new(Weights::default(), Options::default());
    let with_history = searcher.search(&root, &rs, &[repeated_key], Budget::depth(1), &mut |_| {});
    assert_eq!(
        with_history.score,
        tk_core::Score::ZERO,
        "a child whose key is in the caller's history must be scored as a draw"
    );

    let mut fresh = Searcher::new(Weights::default(), Options::default());
    let without_history = fresh.search(&root, &rs, &[], Budget::depth(1), &mut |_| {});
    assert_ne!(
        without_history.score,
        tk_core::Score::ZERO,
        "without that history the same position must be evaluated normally, not scored as a draw"
    );
    assert_ne!(
        with_history.score, without_history.score,
        "history must change the reported score for the exact same search"
    );

    // The move itself never changes: there is only one legal move at the
    // root either way.
    assert_eq!(with_history.best_move, without_history.best_move);
}

/// A repetition-draw return must count as an evaluation (`Stats::evals`),
/// not a proof: otherwise an ancestor whose whole subtree bottoms out on
/// repetition leaves would be mistaken for one that is game-theoretically
/// exact (`prove` mode / `tk-tools solve`, which reports a position solved
/// exactly when an iteration's `evals == 0`).
#[test]
fn a_repetition_draw_counts_as_an_eval_not_a_proof() {
    let rs = Ruleset::kazakh();
    let root = forced_move_position(&rs);
    let repeated_key = child_key(&rs, &root);

    let mut searcher = Searcher::new(Weights::default(), Options::default());
    let _ = searcher.search(&root, &rs, &[repeated_key], Budget::depth(1), &mut |_| {});
    assert!(
        searcher.stats().evals > 0,
        "a search whose only leaf is a repetition draw must still report evals > 0"
    );
}

#[test]
fn repetition_draw_false_ignores_history_entirely() {
    let mut rs = Ruleset::kazakh();
    rs.repetition_draw = false;
    let root = forced_move_position(&rs);
    let repeated_key = child_key(&rs, &root);

    let mut with_history = Searcher::new(Weights::default(), Options::default());
    let report_a = with_history.search(&root, &rs, &[repeated_key], Budget::depth(1), &mut |_| {});

    let mut without_history = Searcher::new(Weights::default(), Options::default());
    let report_b = without_history.search(&root, &rs, &[], Budget::depth(1), &mut |_| {});

    assert_eq!(
        report_a.score, report_b.score,
        "repetition_draw = false must make history a no-op, bit-identical to an empty one"
    );
}
