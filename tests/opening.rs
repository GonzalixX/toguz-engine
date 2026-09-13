//! The opening position of the full Kazakh game, which the brief uses as the
//! arithmetic sanity check of the whole rule engine (brief §2.4 and §5,
//! acceptance criterion 3).

use tk_core::perft::perft;
use tk_core::{Color, Move, Position, Ruleset};

/// Every legal first move, in source-pit order.
const OPENING_NOTATION: [&str; 9] = ["19", "21", "32", "43", "54", "65", "76", "87", "98"];

#[test]
fn there_are_nine_legal_first_moves() {
    let rs = Ruleset::kazakh();
    let start = Position::initial(&rs);
    assert_eq!(start.legal_move_list(&rs).len(), 9);
}

#[test]
fn eight_first_moves_capture_ten_stones_and_one_captures_none() {
    let rs = Ruleset::kazakh();
    let start = Position::initial(&rs);
    for source in 0..9u8 {
        let mut pos = start;
        pos.make_move(&rs, Move::new(source));
        let captured = pos.kazan(Color::White);
        if source == 0 {
            assert_eq!(captured, 0, "1.19 is the one move that captures nothing");
        } else {
            assert_eq!(
                captured, 10,
                "1.{} must capture exactly ten stones",
                OPENING_NOTATION[source as usize]
            );
        }
        assert_eq!(pos.kazan(Color::Black), 0);
        assert!(pos.conserves_stones(&rs));
    }
}

#[test]
fn opening_moves_are_written_as_the_literature_writes_them() {
    let rs = Ruleset::kazakh();
    let start = Position::initial(&rs);
    for (source, expected) in OPENING_NOTATION.iter().enumerate() {
        let m = Move::new(source as u8);
        assert_eq!(&start.move_to_notation(&rs, m), expected);
        assert_eq!(start.parse_move(&rs, expected), Ok(m));
    }
}

#[test]
fn shallow_perft_matches_the_hand_count() {
    let rs = Ruleset::kazakh();
    let start = Position::initial(&rs);
    assert_eq!(perft(&start, &rs, 1), 9);
    // 9 + 8 * 8: each of the eight capturing moves empties the rival pit it
    // lands in, leaving Black with eight sources instead of nine.
    assert_eq!(perft(&start, &rs, 2), 73);
}
