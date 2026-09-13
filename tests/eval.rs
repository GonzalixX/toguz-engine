//! Integration tests of `tk-eval` against the repository's configuration
//! files and against random positions (ADR 0012).

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use tk_core::{Color, MoveList, Position, Ruleset, Score};
use tk_eval::{evaluate, Weights};

/// `experiments/configs/eval-default.yaml` must spell out exactly
/// `Weights::default()`: the file is the versioned record of the defaults.
#[test]
fn default_weights_file_matches_default() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../experiments/configs/eval-default.yaml"
    );
    let from_file = Weights::load(path).expect("eval-default.yaml parses");
    assert_eq!(from_file, Weights::default());
}

/// Same board, other side to move → negated score, on random positions of
/// every rule set.
#[test]
fn evaluate_is_antisymmetric_on_random_positions() {
    let w = Weights::default();
    let mut rng = StdRng::seed_from_u64(0x_E7A1);
    let mut moves = MoveList::new();
    for rs in [
        Ruleset::kazakh(),
        Ruleset::kyrgyz(),
        Ruleset::kozdatu(),
        Ruleset::bestemshi(),
    ] {
        let mut checked = 0;
        for _ in 0..200 {
            let mut pos = Position::initial(&rs);
            while pos.is_terminal(&rs).is_none() {
                pos.legal_moves(&rs, &mut moves);
                if moves.is_empty() {
                    break;
                }
                let flipped = Position::from_parts(
                    &rs,
                    &pos.pits()[..rs.total_pits()],
                    [pos.kazan(Color::White), pos.kazan(Color::Black)],
                    [
                        pos.tuzdik(Color::White).unwrap_or(0),
                        pos.tuzdik(Color::Black).unwrap_or(0),
                    ],
                    pos.side().opponent(),
                    pos.ply(),
                );
                assert_eq!(evaluate(&pos, &rs, &w), -evaluate(&flipped, &rs, &w));
                checked += 1;
                let m = moves[rng.random_range(0..moves.len())];
                pos.make_move(&rs, m);
            }
        }
        assert!(checked > 1000);
    }
}

/// The score never leaves the margin range even with extreme weights.
#[test]
fn evaluate_saturates_at_max_margin() {
    let rs = Ruleset::kazakh();
    let w = Weights {
        kazan: i16::MAX,
        ..Weights::default()
    };
    let mut pits = [0u8; 18];
    pits[0] = 1;
    let pos = Position::from_parts(&rs, &pits, [161, 0], [0, 0], Color::White, 10);
    assert_eq!(evaluate(&pos, &rs, &w), Score::MAX_MARGIN);
}
