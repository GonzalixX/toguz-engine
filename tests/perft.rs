//! Perft regression suite (brief §5, acceptance criteria 1 and 2; ADR 0007).
//!
//! The Kazakh numbers are Yernar Shambayev's, the only external verification
//! available for this game. Depths 1-8 run in CI; 9-11 and the deep numbers of
//! the reduced variants are `#[ignore]`d and run on demand with
//! `cargo test --workspace -- --ignored`.
//!
//! The whole workspace builds its test profile at `opt-level = 3`, so these
//! run in seconds rather than minutes.

use tk_core::perft::{perft, perft_stats};
use tk_core::{Position, Ruleset};

/// Leaves of `perft(n)` from the initial Kazakh position, `n = 1..=11`.
/// Source: Yernar Shambayev (brief §5, Phase 0).
const KAZAKH: [u64; 11] = [
    9,
    73,
    613,
    5_199,
    43_184,
    360_035,
    3_003_052,
    25_166_174,
    210_521_787,
    1_766_804_407,
    14_811_651_049,
];

/// Self-generated, no external verification: kozdatu (7x7) depths 1..=12.
const KOZDATU: [u64; 12] = [
    7,
    43,
    274,
    1_775,
    11_158,
    70_797,
    447_649,
    2_857_234,
    18_157_320,
    116_107_644,
    740_155_204,
    4_737_283_466,
];

/// Self-generated, no external verification: bestemshi (5x5) depths 1..=14.
const BESTEMSHI: [u64; 14] = [
    5,
    21,
    91,
    407,
    1_761,
    7_782,
    34_285,
    153_588,
    685_630,
    3_084_201,
    13_861_250,
    62_304_736,
    279_934_773,
    1_252_958_921,
];

fn check(rs: &Ruleset, expected: &[u64], depths: std::ops::RangeInclusive<usize>) {
    let start = Position::initial(rs);
    for depth in depths {
        assert_eq!(
            perft(&start, rs, depth as u32),
            expected[depth - 1],
            "perft({depth}) with {} pits per side",
            rs.pits_per_side
        );
    }
}

#[test]
fn kazakh_depths_1_to_8() {
    check(&Ruleset::kazakh(), &KAZAKH, 1..=8);
}

#[test]
#[ignore = "slow: ~200 million leaves"]
fn kazakh_depth_9() {
    check(&Ruleset::kazakh(), &KAZAKH, 9..=9);
}

#[test]
#[ignore = "slow: ~1.8 billion leaves"]
fn kazakh_depth_10() {
    check(&Ruleset::kazakh(), &KAZAKH, 10..=10);
}

#[test]
#[ignore = "very slow single-threaded: 14.8 billion leaves, use tk-tools perft"]
fn kazakh_depth_11() {
    check(&Ruleset::kazakh(), &KAZAKH, 11..=11);
}

/// Brief §5, acceptance criterion 2. Verified independently with
/// `tk-tools perft --ruleset kazakh --depth 11 --stats` in release mode.
#[test]
#[ignore = "very slow single-threaded: 16.8 billion positions, use tk-tools perft --stats"]
fn exactly_1391_games_end_at_ply_11_and_four_of_them_88_10() {
    let rs = Ruleset::kazakh();
    let stats = perft_stats(&Position::initial(&rs), &rs, 11);
    assert_eq!(stats.leaves, KAZAKH[10]);
    assert_eq!(stats.games_ended(), 1391, "no game can end before ply 11");
    assert_eq!(stats.ended_at(11), 1391);
    assert_eq!(stats.with_score((88, 10)), 4);
}

/// The short games all end on the win threshold, so their scores never add up
/// to 162 (open question Q3). Cheap enough for CI because nothing finishes
/// before ply 11.
#[test]
fn no_game_ends_before_ply_11() {
    let rs = Ruleset::kazakh();
    let stats = perft_stats(&Position::initial(&rs), &rs, 8);
    assert_eq!(stats.games_ended(), 0);
}

#[test]
fn kozdatu_depths_1_to_8() {
    check(&Ruleset::kozdatu(), &KOZDATU, 1..=8);
}

#[test]
#[ignore = "slow: up to 4.7 billion leaves"]
fn kozdatu_depths_9_to_12() {
    check(&Ruleset::kozdatu(), &KOZDATU, 9..=12);
}

#[test]
fn bestemshi_depths_1_to_10() {
    check(&Ruleset::bestemshi(), &BESTEMSHI, 1..=10);
}

#[test]
#[ignore = "slow: up to 1.25 billion leaves"]
fn bestemshi_depths_11_to_14() {
    check(&Ruleset::bestemshi(), &BESTEMSHI, 11..=14);
}

/// The Kyrgyz rule set is a copy of the Kazakh one until open question Q6 is
/// closed, so it must reproduce the same tree.
#[test]
fn kyrgyz_matches_kazakh_while_q6_is_open() {
    check(&Ruleset::kyrgyz(), &KAZAKH, 1..=6);
}
