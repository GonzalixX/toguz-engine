//! Fuzzing and invariants (brief §5, acceptance criteria 4 and 5; ADR 0003,
//! ADR 0004, ADR 0005).
//!
//! Random games are played with a fixed-seed RNG that picks uniformly among
//! `legal_moves`. Two properties are checked:
//!
//! - **Conservation** (criterion 4): after every move, stones are conserved,
//!   no tuzdik pit holds stones, the incrementally maintained Zobrist key
//!   matches a full recomputation, the game ends within `max_plies`, and the
//!   final `Outcome` is consistent with the kazans.
//! - **Make/unmake round-trip** (criterion 5): for every sampled position and
//!   every legal move in it, `make_move` followed by `unmake_move` restores
//!   the position bit for bit, including the key.
//!
//! A third block repeats the conservation check against rule-set options the
//! perft suite never exercises, and a fourth confirms that random Kazakh
//! games actually produce the rare events they are meant to fuzz (tuzdik
//! creation by both sides, an 18+ stone sowing, atsyrau, and a balanced or
//! empty-board ending).

use std::collections::HashMap;

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

use tk_core::{Color, Outcome, Position, Ruleset, Termination, Winner};

// --------------------------------------------------------------- helpers

/// Picks a legal move uniformly at random and plays it, first asserting the
/// per-move invariants that must hold in every rule set (criterion 4, minus
/// the end-of-game check which the caller performs once the loop ends).
fn assert_per_move_invariants(pos: &Position, rs: &Ruleset) {
    assert!(
        pos.conserves_stones(rs),
        "stone conservation violated: {pos:?}"
    );
    // A tuzdik pit is only guaranteed to stay empty when
    // `tuzdik_captures_on_creation` is set: with it cleared (Q2 answered the
    // other way, exercised by the rare-rule variants below), the pit keeps
    // whatever count it had at creation time forever, by design (see
    // `rules.rs`'s `a_tuzdik_can_keep_its_stones_when_q2_is_answered_the_other_way`).
    if rs.tuzdik_captures_on_creation {
        for color in [Color::White, Color::Black] {
            if let Some(idx) = pos.tuzdik_index(rs, color) {
                assert_eq!(
                    pos.pit(idx),
                    0,
                    "{color:?}'s tuzdik at pit {idx} holds stones: {pos:?}"
                );
            }
        }
    }
    assert_eq!(
        pos.zobrist(),
        pos.compute_key(),
        "incremental key desynced from a full recomputation: {pos:?}"
    );
}

/// Cross-checks a finished game's `Outcome` against the position it was
/// derived from (ADR 0005): the score matches the kazans for a
/// threshold/empty-board ending, or the virtual row adjudication for a
/// `max_plies` ending; the winner is whoever has more, a draw on a tie.
fn assert_outcome_is_consistent(pos: &Position, rs: &Ruleset, outcome: &Outcome) {
    match outcome.termination {
        Termination::Threshold | Termination::BoardEmpty => {
            assert_eq!(
                outcome.score,
                (pos.kazan(Color::White), pos.kazan(Color::Black)),
                "score does not match the kazans for a {:?} ending: {pos:?}",
                outcome.termination
            );
        }
        Termination::MaxPlies => {
            let white = u16::from(pos.kazan(Color::White)) + pos.row_stones(rs, Color::White);
            let black = u16::from(pos.kazan(Color::Black)) + pos.row_stones(rs, Color::Black);
            assert_eq!(
                outcome.score,
                (white as u8, black as u8),
                "score does not match the row adjudication for a max_plies ending: {pos:?}"
            );
        }
        Termination::Atsyrau => {
            // Not reachable by `play_random_game` below: it only ever calls
            // `is_terminal` right after `make_move`, whose own atsyrau sweep
            // (ADR 0005 step 2) already empties the board, so that path
            // reports `BoardEmpty` instead (see the ADR 0005 addendum). Kept
            // here, computed independently from public accessors, so the
            // match stays exhaustive and correct if a caller ever runs
            // `is_terminal` on a position built some other way.
            let stuck = pos.side();
            let rival = stuck.opponent();
            let mut white = u16::from(pos.kazan(Color::White));
            let mut black = u16::from(pos.kazan(Color::Black));
            for idx in 0..rs.total_pits() {
                let stones = u16::from(pos.pit(idx));
                if stones == 0 {
                    continue;
                }
                match pos.tuzdik_owner_at(rs, idx).unwrap_or(rival) {
                    Color::White => white += stones,
                    Color::Black => black += stones,
                }
            }
            assert_eq!(
                outcome.score,
                (white as u8, black as u8),
                "score does not match the atsyrau virtual adjudication: {pos:?}"
            );
        }
        Termination::Repetition => {
            unreachable!(
                "Position::is_terminal never reports Repetition (ADR 0023): only \
                 Game::outcome, which knows the key history, can"
            );
        }
    }
    let (white, black) = outcome.score;
    let expected_winner = match white.cmp(&black) {
        std::cmp::Ordering::Greater => Winner::White,
        std::cmp::Ordering::Less => Winner::Black,
        std::cmp::Ordering::Equal => Winner::Draw,
    };
    assert_eq!(
        outcome.winner, expected_winner,
        "winner does not follow from the score {:?}: {pos:?}",
        outcome.score
    );
}

/// Plays one random game to completion, checking the per-move and
/// end-of-game invariants along the way. Returns the final outcome and the
/// number of plies played.
fn play_random_game(rs: &Ruleset, rng: &mut StdRng) -> (Outcome, u16) {
    let mut pos = Position::initial(rs);
    loop {
        if let Some(outcome) = pos.is_terminal(rs) {
            assert!(
                pos.ply() <= rs.max_plies,
                "game ran past max_plies without being adjudicated: {pos:?}"
            );
            assert_outcome_is_consistent(&pos, rs, &outcome);
            return (outcome, pos.ply());
        }
        let moves = pos.legal_move_list(rs);
        assert!(
            !moves.is_empty(),
            "non-terminal position has no legal moves: {pos:?}"
        );
        let m = moves[rng.random_range(0..moves.len())];
        pos.make_move(rs, m);
        assert_per_move_invariants(&pos, rs);
    }
}

/// Plays `games` random games under `rs` and prints a termination histogram
/// and the average game length, for diagnosis.
fn conservation_fuzz(label: &str, rs: &Ruleset, seed: u64, games: u32) {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut histogram: HashMap<Termination, u32> = HashMap::new();
    let mut total_plies: u64 = 0;
    for _ in 0..games {
        let (outcome, plies) = play_random_game(rs, &mut rng);
        *histogram.entry(outcome.termination).or_insert(0) += 1;
        total_plies += u64::from(plies);
    }
    println!(
        "{label}: {games} games, avg length {:.1} plies, terminations: {histogram:?}",
        total_plies as f64 / f64::from(games)
    );
}

// ---------------------------------------------------------- 1. conservation

/// Criterion 4: 10,000 random games per rule set conserve stones, keep
/// tuzdik pits empty, keep the incremental key in sync, end within
/// `max_plies`, and produce a self-consistent `Outcome`.
#[test]
fn conservation_holds_over_ten_thousand_random_games_per_ruleset() {
    for (label, rs, seed) in [
        ("kazakh", Ruleset::kazakh(), 0xC0FF_EE00_0000_0001),
        ("kyrgyz", Ruleset::kyrgyz(), 0xC0FF_EE00_0000_0002),
        ("kozdatu", Ruleset::kozdatu(), 0xC0FF_EE00_0000_0003),
        ("bestemshi", Ruleset::bestemshi(), 0xC0FF_EE00_0000_0004),
    ] {
        conservation_fuzz(label, &rs, seed, 10_000);
    }
}

// ------------------------------------------------------- 2. make/unmake

/// Verifies, for one position, that every legal move round-trips through
/// `make_move`/`unmake_move` bit for bit (including the Zobrist key), then
/// advances `pos` by a uniformly random one of those moves. Returns the
/// number of legal moves checked.
///
/// Works on a stack copy of `pos` for every probe so the caller's position is
/// untouched until the final, real move -- no heap allocation anywhere in the
/// hot loop.
fn check_and_advance(pos: &mut Position, rs: &Ruleset, rng: &mut StdRng) -> usize {
    let before = *pos;
    let moves = before.legal_move_list(rs);
    for &m in moves.iter() {
        let mut probe = before;
        let undo = probe.make_move(rs, m);
        probe.unmake_move(undo);
        assert_eq!(
            probe, before,
            "make/unmake did not restore the position bit for bit for move {m:?} at {before:?}"
        );
        assert_eq!(
            probe.zobrist(),
            before.zobrist(),
            "make/unmake did not restore the key for move {m:?} at {before:?}"
        );
    }
    let picked = moves[rng.random_range(0..moves.len())];
    pos.make_move(rs, picked);
    moves.len()
}

/// Samples `target_positions` positions from random games under `rs`,
/// checking the make/unmake round-trip at each. Returns the total number of
/// legal-move checks performed.
fn sample_roundtrip(rs: &Ruleset, seed: u64, target_positions: u64) -> u64 {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut positions_checked = 0u64;
    let mut moves_checked = 0u64;
    let mut pos = Position::initial(rs);
    while positions_checked < target_positions {
        if pos.is_terminal(rs).is_some() {
            pos = Position::initial(rs);
            continue;
        }
        moves_checked += check_and_advance(&mut pos, rs, &mut rng) as u64;
        positions_checked += 1;
    }
    moves_checked
}

/// Samples 1,000,000 positions (criterion 5's literal target), majority
/// Kazakh with the three other rule sets covering the rest, per the task.
///
/// Measured at ~0.3s in `cargo test` (opt-level 3, see `[profile.test]` in
/// the workspace `Cargo.toml`), far under the ~30s budget that would call
/// for shrinking this to run in CI and moving the full count behind
/// `#[ignore]`, so it runs at full scale on every run.
#[test]
fn make_unmake_roundtrips_bit_for_bit_over_a_million_positions() {
    let plan = [
        (Ruleset::kazakh(), 700_000u64, 0xAAAA_0000_0000_0001u64),
        (Ruleset::kyrgyz(), 100_000u64, 0xAAAA_0000_0000_0002u64),
        (Ruleset::kozdatu(), 100_000u64, 0xAAAA_0000_0000_0003u64),
        (Ruleset::bestemshi(), 100_000u64, 0xAAAA_0000_0000_0004u64),
    ];
    let mut positions = 0u64;
    let mut moves_checked = 0u64;
    for (rs, target, seed) in plan {
        positions += target;
        moves_checked += sample_roundtrip(&rs, seed, target);
    }
    println!(
        "make/unmake round-trip verified over {positions} sampled positions ({moves_checked} legal-move checks)"
    );
}

// -------------------------------------------------------- 3. rare rules

/// Conservation must also hold for rule-set options the perft suite never
/// exercises, because it always runs with the defaults (brief §5, ADR 0005 /
/// `docs/rules-open-questions.md` Q1, Q2).
#[test]
fn conservation_holds_for_rule_variants_perft_never_exercises() {
    let variants: [(&str, Ruleset); 3] = [
        (
            "tuzdik_mandatory=false",
            Ruleset {
                tuzdik_mandatory: false,
                ..Ruleset::kazakh()
            },
        ),
        (
            "capture_leaves_one=true",
            Ruleset {
                capture_leaves_one: true,
                ..Ruleset::kazakh()
            },
        ),
        (
            "tuzdik_captures_on_creation=false",
            Ruleset {
                tuzdik_captures_on_creation: false,
                ..Ruleset::kazakh()
            },
        ),
    ];
    for (i, (label, rs)) in variants.iter().enumerate() {
        conservation_fuzz(label, rs, 0xBEEF_0000_0000_0000 + i as u64, 1_000);
    }
}

// ------------------------------------------------------ 4. rare events

/// Confirms that random Kazakh games actually produce the events they are
/// meant to fuzz: tuzdik creation by both sides, a sowing lifting 18 or more
/// stones (a full lap or more), atsyrau, and a game ending with an empty
/// board (81-81 or otherwise). Every flag is asserted, per the task; if one
/// of them turns out not to fire in 10,000 games that is reported rather
/// than papered over.
#[test]
fn kazakh_random_games_exercise_the_rare_rules() {
    let rs = Ruleset::kazakh();
    let mut rng = StdRng::seed_from_u64(0xFEED_FACE_0BAD_CAFE);

    let mut white_tuzdik_created = false;
    let mut black_tuzdik_created = false;
    let mut full_lap_or_more_seen = false;
    let mut atsyrau_seen = false;
    let mut board_empty_ending_seen = false;
    let mut draw_81_81_seen = false;

    for _ in 0..10_000 {
        let mut pos = Position::initial(&rs);
        loop {
            if let Some(outcome) = pos.is_terminal(&rs) {
                if outcome.termination == Termination::BoardEmpty {
                    board_empty_ending_seen = true;
                }
                if outcome.score == (81, 81) {
                    draw_81_81_seen = true;
                }
                break;
            }
            let moves = pos.legal_move_list(&rs);
            let m = moves[rng.random_range(0..moves.len())];

            let src_abs = Position::row_base(&rs, pos.side()) + m.source() as usize;
            if pos.pit(src_abs) >= 18 {
                full_lap_or_more_seen = true;
            }
            let white_had_tuzdik = pos.tuzdik(Color::White).is_some();
            let black_had_tuzdik = pos.tuzdik(Color::Black).is_some();

            pos.make_move(&rs, m);

            if !white_had_tuzdik && pos.tuzdik(Color::White).is_some() {
                white_tuzdik_created = true;
            }
            if !black_had_tuzdik && pos.tuzdik(Color::Black).is_some() {
                black_tuzdik_created = true;
            }
            // Mirrors `make_move`'s own atsyrau precondition (ADR 0005 step
            // 2): the side about to move has no legal move and the game was
            // not already won on the threshold. If this holds right after
            // `make_move`, the sweep already ran inside it.
            let threshold = rs.win_threshold();
            let already_won = u16::from(pos.kazan(Color::White)) >= threshold
                || u16::from(pos.kazan(Color::Black)) >= threshold;
            if !already_won && !pos.has_legal_move(&rs) {
                atsyrau_seen = true;
            }
        }
    }

    for (label, seen) in [
        ("white tuzdik creation", white_tuzdik_created),
        ("black tuzdik creation", black_tuzdik_created),
        ("a sowing of 18+ stones", full_lap_or_more_seen),
        ("atsyrau", atsyrau_seen),
        ("a board-empty ending", board_empty_ending_seen),
        ("an 81-81 draw", draw_81_81_seen),
    ] {
        println!(
            "{label}: {}",
            if seen {
                "observed"
            } else {
                "NOT observed in 10,000 games"
            }
        );
    }

    assert!(
        white_tuzdik_created,
        "white never created a tuzdik in 10,000 random games"
    );
    assert!(
        black_tuzdik_created,
        "black never created a tuzdik in 10,000 random games"
    );
    assert!(
        full_lap_or_more_seen,
        "no sowing of 18+ stones in 10,000 random games"
    );
    assert!(atsyrau_seen, "atsyrau never fired in 10,000 random games");
    assert!(
        board_empty_ending_seen,
        "no game ended with an empty board in 10,000 random games"
    );
    // An exact 81-81 draw is much rarer than a mere empty board; it is
    // reported above but not asserted, per the task.
}
