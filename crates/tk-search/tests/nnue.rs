//! Integration tests for the NNUE leaf-evaluation path (Fase 4 Paso 5, ADR
//! 0015 addendum "Paso 5").

use tk_core::{Budget, Position, Ruleset};
use tk_eval::{evaluate, Weights};
use tk_search::{Options, Searcher};

/// Path to the real Bestemshi network fixture already used by `tk-nnue`'s
/// own correspondence tests (Fase 4 Paso 4).
fn reference_nnue_path() -> &'static str {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../tk-nnue/tests/fixtures/reference.safetensors"
    )
}

#[test]
fn load_nnue_reports_a_loaded_network() {
    let mut searcher = Searcher::new(Weights::default(), Options::default());
    assert!(!searcher.nnue_loaded());
    searcher
        .load_nnue(reference_nnue_path())
        .expect("reference fixture must load");
    assert!(searcher.nnue_loaded());
}

#[test]
fn load_nnue_rejects_a_network_that_fails_to_load() {
    let mut searcher = Searcher::new(Weights::default(), Options::default());
    assert!(searcher.load_nnue("/no/existe.safetensors").is_err());
    assert!(!searcher.nnue_loaded());
}

/// A depth-3 search over Bestemshi's initial position, with the real network
/// loaded, must return a legal move and must not panic -- same regression
/// criterion as the tablebase root-cutoff bug (ADR 0014 addendum "Paso 4",
/// "Bug encontrado y corregido (2)"), even though here there is no analogous
/// root-cutoff hazard: leaf evaluation never runs at `ply == 0` unless
/// `depth <= 0` from the very start, which a depth-3 budget never is.
#[test]
fn search_with_nnue_loaded_returns_a_legal_move() {
    let rs = Ruleset::bestemshi();
    let pos = Position::initial(&rs);
    let mut searcher = Searcher::new(Weights::default(), Options::default());
    searcher
        .load_nnue(reference_nnue_path())
        .expect("reference fixture must load");

    let report = searcher.search(&pos, &rs, &[], Budget::depth(3), &mut |_| {});

    assert_ne!(report.best_move, tk_core::Move::NONE);
    let legal = pos.legal_move_list(&rs);
    assert!(
        legal.contains(report.best_move),
        "best move {:?} is not legal in {}",
        report.best_move,
        pos.to_tkfen(&rs)
    );
}

/// A `Searcher` with no NNUE network loaded (the default) must evaluate
/// leaves exactly as before this change: the depth-1 root score is the
/// classical evaluation of the position reached by the reported best move,
/// signed for the side to move at the root (same convention as
/// `tests/search.rs::pv_is_legal_and_ends_where_the_score_says` in the
/// workspace-level `tk-tests` integration suite).
#[test]
fn without_nnue_the_classic_evaluator_is_unchanged() {
    let rs = Ruleset::kazakh();
    let weights = Weights::default();
    let pos = Position::initial(&rs);
    let mut searcher = Searcher::new(weights, Options::default());
    assert!(!searcher.nnue_loaded());

    let report = searcher.search(&pos, &rs, &[], Budget::depth(1), &mut |_| {});

    let mut after = pos;
    after.make_move(&rs, report.best_move);
    let expected = -i32::from(evaluate(&after, &rs, &weights).raw());
    assert_eq!(i32::from(report.score.raw()), expected);
}
