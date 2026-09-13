//! Serialisation round trips and error reporting for TK-FEN and TKN (brief
//! §5, acceptance criterion 6; ADR 0008).
//!
//! Two kinds of coverage:
//! - **Round trips** on machine-generated data (random positions and random
//!   games, fixed seeds): write -> read -> write must be byte-identical.
//! - **Hand-written examples**, both valid (the initial TK-FEN string, a TKN
//!   with comments and a `;` line comment) and invalid (one per error case
//!   the task lists), to pin down the exact error `docs/notation.md`
//!   documents.

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

use tk_core::{Game, Move, NotationError, Position, Ruleset, TknWriteOptions, Winner};

// -------------------------------------------------------------- generators

/// Every position visited by `count` random games under `rs`, seeded, in
/// play order (so the initial position and a good spread of midgame and
/// endgame shapes are all included).
fn random_positions(rs: &Ruleset, seed: u64, count: usize) -> Vec<Position> {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut positions = Vec::with_capacity(count);
    while positions.len() < count {
        let mut pos = Position::initial(rs);
        loop {
            positions.push(pos);
            if positions.len() >= count {
                break;
            }
            if pos.is_terminal(rs).is_some() {
                break;
            }
            let moves = pos.legal_move_list(rs);
            let m = moves[rng.random_range(0..moves.len())];
            pos.make_move(rs, m);
        }
    }
    positions
}

/// Plays one random game to completion (or until `max_plies`, which the
/// engine itself enforces) and returns it as a `Game` with the three
/// mandatory headers set.
fn random_game(rs: &Ruleset, start: Position, seed: u64, index: usize) -> Game {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut game = Game::from_position(*rs, start);
    game.set_header("Event", "tk-core notation test suite");
    game.set_header("White", format!("random-{index}-w"));
    game.set_header("Black", format!("random-{index}-b"));
    loop {
        if game.outcome().is_some() {
            break;
        }
        let moves = game.position().legal_move_list(rs);
        let m = moves[rng.random_range(0..moves.len())];
        game.play(m)
            .expect("legal_move_list only offers legal moves");
    }
    game
}

// ------------------------------------------------------------ TK-FEN: 1000

/// Criterion 6, TK-FEN half: 1,000 random positions per rule set round-trip
/// write -> read -> write identically.
#[test]
fn tkfen_round_trips_over_a_thousand_random_positions_per_ruleset() {
    for (label, rs, seed) in [
        ("kazakh", Ruleset::kazakh(), 0x7E57_0001),
        ("kyrgyz", Ruleset::kyrgyz(), 0x7E57_0002),
        ("kozdatu", Ruleset::kozdatu(), 0x7E57_0003),
        ("bestemshi", Ruleset::bestemshi(), 0x7E57_0004),
    ] {
        for pos in random_positions(&rs, seed, 1_000) {
            let text = pos.to_tkfen(&rs);
            let back = Position::from_tkfen(&rs, &text)
                .unwrap_or_else(|e| panic!("{label}: {text:?} failed to parse back: {e}"));
            assert_eq!(back, pos, "{label}: {text} did not round-trip");
            assert_eq!(
                back.to_tkfen(&rs),
                text,
                "{label}: write -> read -> write changed the TK-FEN"
            );
        }
    }
}

#[test]
fn initial_position_tkfen_matches_the_brief_exactly() {
    let rs = Ruleset::kazakh();
    assert_eq!(
        Position::initial(&rs).to_tkfen(&rs),
        "9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 - - w 1"
    );
}

// --------------------------------------------------------------- TKN: 200

/// Criterion 6, TKN half: 200 random games per rule set round-trip
/// write -> read -> write identically, both with and without kazan
/// annotations.
#[test]
fn tkn_round_trips_over_two_hundred_random_games_per_ruleset() {
    for (label, rs, seed) in [
        ("kazakh", Ruleset::kazakh(), 0xBAD5_EED1),
        ("kyrgyz", Ruleset::kyrgyz(), 0xBAD5_EED2),
        ("kozdatu", Ruleset::kozdatu(), 0xBAD5_EED3),
        ("bestemshi", Ruleset::bestemshi(), 0xBAD5_EED4),
    ] {
        for i in 0..200u64 {
            let game = random_game(&rs, Position::initial(&rs), seed + i, i as usize);
            for opts in [
                TknWriteOptions {
                    kazan_annotations: true,
                },
                TknWriteOptions {
                    kazan_annotations: false,
                },
            ] {
                let text = game
                    .to_tkn(&opts)
                    .unwrap_or_else(|e| panic!("{label} game {i}: to_tkn failed: {e}"));
                let parsed = Game::from_tkn(&text)
                    .unwrap_or_else(|e| panic!("{label} game {i}: from_tkn failed: {e}\n{text}"));
                assert_eq!(parsed.moves(), game.moves(), "{label} game {i}");
                assert_eq!(*parsed.position(), *game.position(), "{label} game {i}");
                let text2 = parsed.to_tkn(&opts).unwrap();
                assert_eq!(
                    text, text2,
                    "{label} game {i}: write -> read -> write changed the TKN"
                );
            }
        }
    }
}

/// Criterion 6: a game that does not start from the standard position still
/// round-trips, carrying its `[TKFEN "..."]` header.
#[test]
fn tkn_round_trips_a_game_starting_from_a_non_initial_tkfen() {
    let rs = Ruleset::kazakh();
    let midgame = random_positions(&rs, 0x1234_5678, 40)
        .into_iter()
        .last()
        .expect("at least one position");
    let game = random_game(&rs, midgame, 0x9999, 0);
    assert_eq!(*game.start(), midgame);

    let text = game.to_tkn(&TknWriteOptions::default()).unwrap();
    assert!(
        text.contains("[TKFEN \""),
        "a non-initial start must carry a TKFEN header:\n{text}"
    );
    let parsed = Game::from_tkn(&text).unwrap();
    assert_eq!(*parsed.start(), midgame);
    assert_eq!(parsed.moves(), game.moves());
    assert_eq!(text, parsed.to_tkn(&TknWriteOptions::default()).unwrap());
}

// --------------------------------------------------------- adjudication

/// A non-terminal game adjudicated by the arena (e.g. a timeout) writes its
/// adjudicated winner and termination token instead of `*`, carries no
/// `Score` header, and round-trips through `from_tkn` back to the same
/// adjudication.
#[test]
fn to_tkn_writes_an_adjudicated_result_for_a_non_terminal_game() {
    let rs = Ruleset::kazakh();
    let mut game = Game::new(rs);
    game.set_header("Event", "Adjudication test");
    game.set_header("White", "Alice");
    game.set_header("Black", "Bob");
    for _ in 0..3 {
        let m = game.position().legal_move_list(game.ruleset())[0];
        game.play(m).unwrap();
    }
    assert!(game.outcome().is_none(), "the game must not be terminal");
    game.set_adjudication(Winner::Black, "timeout");

    let text = game.to_tkn(&TknWriteOptions::default()).unwrap();
    assert!(text.contains("[Result \"0-1\"]"), "{text}");
    assert!(text.contains("[Termination \"timeout\"]"), "{text}");
    assert!(!text.contains("[Score "), "{text}");

    let parsed = Game::from_tkn(&text).unwrap();
    assert_eq!(parsed.adjudication(), Some((Winner::Black, "timeout")));
    assert_eq!(parsed.winner(), Some(Winner::Black));
    assert_eq!(parsed.outcome(), None);

    let text2 = parsed.to_tkn(&TknWriteOptions::default()).unwrap();
    assert_eq!(text, text2, "write -> read -> write must be identical");
}

/// Free headers set with `set_header` (e.g. what the arena records: `Seed`,
/// `Opening`, `Pair`) are written after the known optional headers, in
/// alphabetical order, and survive a round trip.
#[test]
fn to_tkn_writes_free_headers_after_the_known_ones_in_alphabetical_order() {
    let rs = Ruleset::kazakh();
    let mut game = Game::new(rs);
    game.set_header("Event", "Free headers test");
    game.set_header("White", "Alice");
    game.set_header("Black", "Bob");
    game.set_header("Seed", "42");
    game.set_header("Opening", "76 43");
    game.set_header("Pair", "3");

    let text = game.to_tkn(&TknWriteOptions::default()).unwrap();
    let opening_pos = text.find("[Opening ").unwrap();
    let pair_pos = text.find("[Pair ").unwrap();
    let seed_pos = text.find("[Seed ").unwrap();
    assert!(
        opening_pos < pair_pos && pair_pos < seed_pos,
        "expected Opening < Pair < Seed order:\n{text}"
    );

    let parsed = Game::from_tkn(&text).unwrap();
    assert_eq!(parsed.header("Opening"), Some("76 43"));
    let text2 = parsed.to_tkn(&TknWriteOptions::default()).unwrap();
    assert_eq!(text, text2, "write -> read -> write must be identical");
}

/// A hand-written TKN whose final `[Result "1-0"]` and trailing token agree,
/// but whose final position is not terminal and carries no `Termination`
/// header, is accepted as an adjudication with the default termination
/// token `"adjudication"`.
#[test]
fn from_tkn_treats_a_non_terminal_result_as_an_adjudication() {
    let rs = Ruleset::kazakh();
    let start = Position::initial(&rs);
    let n1 = start.move_to_notation(&rs, Move::new(6));

    let text = format!(
        "[Event \"e\"]\n[White \"w\"]\n[Black \"b\"]\n[Ruleset \"kazakh\"]\n\
         [Result \"1-0\"]\n\n1. {n1}\n1-0\n"
    );
    let game = Game::from_tkn(&text).unwrap();
    assert_eq!(game.outcome(), None);
    assert_eq!(game.adjudication(), Some((Winner::White, "adjudication")));
    assert_eq!(game.winner(), Some(Winner::White));
}

/// A terminal game with an adjudication also set writes the engine's own
/// outcome, ignoring the adjudication entirely.
#[test]
fn to_tkn_prefers_the_engine_outcome_over_an_adjudication() {
    let rs = Ruleset::kazakh();
    let tkfen = "0,0,0,0,0,0,0,0,2/1,0,0,0,0,0,0,0,0 80 79 - - w 1";
    let start = Position::from_tkfen(&rs, tkfen).unwrap();
    let mut game = Game::from_position(rs, start);
    game.set_header("Event", "e");
    game.set_header("White", "w");
    game.set_header("Black", "b");
    let m = game.position().legal_move_list(game.ruleset())[0];
    game.play(m).unwrap();
    assert!(game.outcome().is_some());
    game.set_adjudication(Winner::Black, "timeout");

    let text = game.to_tkn(&TknWriteOptions::default()).unwrap();
    assert!(text.contains("[Result \"1-0\"]"), "{text}");
    assert!(!text.contains("timeout"), "{text}");
    assert_eq!(game.winner(), Some(Winner::White));
}

// ------------------------------------------------------------- hand-written

/// A short, entirely hand-written TKN with a header comment style the
/// engine never emits (`;` to end of line) and a `{...}` move comment, to
/// check the parser's tolerance rather than the writer's own output. The
/// move texts themselves are computed from the engine (not typed by hand)
/// so the example stays correct; what is genuinely hand-written is the
/// surrounding punctuation: comments, the `;` line comment, and spacing.
#[test]
fn a_hand_written_tkn_with_comments_parses_and_replays_correctly() {
    let rs = Ruleset::kazakh();
    let mut pos = Position::initial(&rs);

    let m1 = Move::new(6); // pit 7, the brief's strongest opening
    let n1 = pos.move_to_notation(&rs, m1);
    let white = pos.side();
    pos.make_move(&rs, m1);
    let k1 = pos.kazan(white);

    let m2 = Move::new(6); // Black mirrors pit 7
    let n2 = pos.move_to_notation(&rs, m2);
    let black = pos.side();
    pos.make_move(&rs, m2);
    let k2 = pos.kazan(black);

    let m3 = pos.legal_move_list(&rs)[0];
    let n3 = pos.move_to_notation(&rs, m3);

    let text = format!(
        "[Event \"Hand-written example\"]\n\
         [White \"Gonza\"]\n\
         [Black \"Claude\"]\n\
         [Ruleset \"kazakh\"]\n\
         [Result \"*\"]\n\
         \n\
         1. {n1} ({k1}) {{the strongest opening, per the brief}} {n2} ({k2}) ; both sides captured a full pit\n\
         2. {n3} {{comments attach to the move right before them}}\n\
         *\n"
    );
    let game = Game::from_tkn(&text).expect("a well-formed hand-written TKN must parse");
    assert_eq!(game.moves().len(), 3);
    assert_eq!(
        game.comment(0),
        Some("the strongest opening, per the brief")
    );
    assert_eq!(
        game.comment(2),
        Some("comments attach to the move right before them")
    );
    assert_eq!(game.comment(1), None, "the ';' comment attaches to nothing");

    let mut replay = Position::initial(&rs);
    for &m in game.moves() {
        replay.make_move(&rs, m);
    }
    assert_eq!(*game.position(), replay);
}

// ----------------------------------------------------------------- errors

/// Each of the error cases the task lists, checked against the exact
/// `NotationError` variant `docs/notation.md` documents.
mod errors {
    use super::*;

    #[test]
    fn tkfen_wrong_stone_count() {
        let rs = Ruleset::kazakh();
        // One stone short of the 162 the rule set needs.
        let text = "9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,8 0 0 - - w 1";
        assert_eq!(
            Position::from_tkfen(&rs, text),
            Err(NotationError::StoneCountMismatch {
                expected: 162,
                found: 161
            })
        );
    }

    #[test]
    fn tkfen_tuzdik_on_the_forbidden_last_pit() {
        let rs = Ruleset::kazakh();
        let text = "9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 9 - w 1";
        assert_eq!(
            Position::from_tkfen(&rs, text),
            Err(NotationError::TuzdikOnLastPit)
        );
    }

    #[test]
    fn tkn_illegal_move() {
        let text = concat!(
            "[Event \"e\"]\n[White \"w\"]\n[Black \"b\"]\n",
            "[Ruleset \"kazakh\"]\n[Result \"*\"]\n\n",
            "1. 99\n*\n"
        );
        match Game::from_tkn(text) {
            Err(NotationError::IllegalMove { text, .. }) => assert_eq!(text, "99"),
            other => panic!("expected IllegalMove, got {other:?}"),
        }
    }

    /// The two-digit destination does not match where the sowing actually
    /// lands (pit 7 from the initial position ends on 6, not 5).
    #[test]
    fn tkn_destination_does_not_match_the_sowing() {
        let text = concat!(
            "[Event \"e\"]\n[White \"w\"]\n[Black \"b\"]\n",
            "[Ruleset \"kazakh\"]\n[Result \"*\"]\n\n",
            "1. 75\n*\n"
        );
        match Game::from_tkn(text) {
            Err(NotationError::IllegalMove {
                source: tk_core::ParseMoveError::DestinationMismatch { expected, found },
                ..
            }) => {
                assert_eq!(expected, 6);
                assert_eq!(found, 5);
            }
            other => panic!("expected a DestinationMismatch, got {other:?}"),
        }
    }

    #[test]
    fn tkn_missing_mandatory_header() {
        let text = "[White \"w\"]\n[Black \"b\"]\n[Ruleset \"kazakh\"]\n[Result \"*\"]\n\n*\n";
        assert_eq!(
            Game::from_tkn(text),
            Err(NotationError::MissingHeader("Event"))
        );
    }

    /// A game the engine considers won on the threshold, but the file
    /// claims the wrong result: the parser must reject it rather than
    /// import a self-contradictory game. This is the interpretation the
    /// task asked to propose and document (see `docs/notation.md`).
    #[test]
    fn tkn_result_inconsistent_with_the_computed_outcome() {
        let rs = Ruleset::kazakh();
        // Same shape as rules.rs's `the_win_threshold_is_checked_before_atsyrau`:
        // White's move reaches the 82 threshold outright.
        let tkfen = "0,0,0,0,0,0,0,0,2/1,0,0,0,0,0,0,0,0 80 79 - - w 1";
        let start = Position::from_tkfen(&rs, tkfen).unwrap();
        let notation = start.move_to_notation(&rs, Move::new(8));

        let text = format!(
            "[Event \"e\"]\n[White \"w\"]\n[Black \"b\"]\n[Ruleset \"kazakh\"]\n\
             [Result \"0-1\"]\n[TKFEN \"{tkfen}\"]\n\n1. {notation}\n0-1\n"
        );
        match Game::from_tkn(&text) {
            Err(NotationError::ResultMismatch { written, computed }) => {
                assert_eq!(written, "0-1");
                assert_eq!(computed, "1-0");
            }
            other => panic!("expected a ResultMismatch, got {other:?}"),
        }
    }
}
