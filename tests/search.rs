//! Integration tests for `tk-search` (Fase 2 §Paso 2, ADR 0011).

use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

use tk_core::{Budget, Color, Move, Position, Ruleset, Score};
use tk_eval::{evaluate, terminal_score, Weights};
use tk_search::{Algo, Options, Searcher};

/// Weights that only value the kazan (everything else zeroed), used to make
/// the "biggest immediate capture" comparison unambiguous.
fn kazan_only_weights() -> Weights {
    Weights {
        kazan: 100,
        row_stones: 0,
        tuzdik_pit: [0; 9],
        parity: 0,
        mobility: 0,
        atsyrau: 0,
        atsyrau_threshold: 0,
        transit: 0,
        transit_pits: 0,
        big_pit: 0,
        big_pit_threshold: 0,
    }
}

/// Plays random legal moves from the initial position, `min_plies..=max_plies`
/// of them, and returns the resulting position if it is not terminal. Retries
/// with a fresh draw of the ply count on the rare case the game ended early.
fn random_position(rng: &mut StdRng, rs: &Ruleset, min_plies: u32, max_plies: u32) -> Position {
    loop {
        let target = rng.random_range(min_plies..=max_plies);
        let mut pos = Position::initial(rs);
        let mut ok = true;
        for _ in 0..target {
            if pos.is_terminal(rs).is_some() {
                ok = false;
                break;
            }
            let moves = pos.legal_move_list(rs);
            if moves.is_empty() {
                ok = false;
                break;
            }
            let m = moves[rng.random_range(0..moves.len())];
            pos.make_move(rs, m);
        }
        if ok && pos.is_terminal(rs).is_none() {
            return pos;
        }
    }
}

fn random_positions(
    seed: u64,
    count: usize,
    rs: &Ruleset,
    min_plies: u32,
    max_plies: u32,
) -> Vec<Position> {
    let mut rng = StdRng::seed_from_u64(seed);
    (0..count)
        .map(|_| random_position(&mut rng, rs, min_plies, max_plies))
        .collect()
}

/// Kazan gain for the side to move if it played `m` in `pos`, measured with a
/// make/unmake round trip (so it reflects captures, tuzdik creation on
/// creation, and an atsyrau sweep triggered by the move, exactly as the
/// engine would see it).
fn kazan_gain(pos: &Position, rs: &Ruleset, m: Move) -> i32 {
    let mover = pos.side();
    let before = i32::from(pos.kazan(mover));
    let mut after_pos = *pos;
    let undo = after_pos.make_move(rs, m);
    let after = i32::from(after_pos.kazan(mover));
    after_pos.unmake_move(undo);
    after - before
}

// ---------------------------------------------------------------------- 1

/// Depth-1 search with a kazan-only evaluation must pick a move whose
/// immediate kazan gain is maximal among the legal moves (ties allowed).
#[test]
fn depth_one_picks_the_biggest_immediate_capture() {
    let rs = Ruleset::kazakh();
    let weights = kazan_only_weights();
    let mut searcher = Searcher::new(weights, Options::default());
    for pos in random_positions(0x5EED_0001, 100, &rs, 2, 8) {
        let moves = pos.legal_move_list(&rs);
        let max_gain = moves
            .iter()
            .map(|&m| kazan_gain(&pos, &rs, m))
            .max()
            .expect("non-terminal position has at least one legal move");
        let report = searcher.search(&pos, &rs, &[], Budget::depth(1), &mut |_| {});
        assert!(
            moves.contains(report.best_move),
            "best move {:?} is not legal in {}",
            report.best_move,
            pos.to_tkfen(&rs)
        );
        let chosen_gain = kazan_gain(&pos, &rs, report.best_move);
        assert_eq!(
            chosen_gain,
            max_gain,
            "chosen move does not maximise the immediate kazan gain, tkfen={}",
            pos.to_tkfen(&rs)
        );
    }
}

// ---------------------------------------------------------------------- 2

/// White is one capture away from reaching the win threshold: pit 9 (abs
/// index 8, White's last pit) holds a single stone; sowing it lands on
/// Black's first pit (abs index 9), which also holds a single stone. That
/// pit becomes 2 (even, not a tuzdik target) and is captured entirely,
/// taking White's kazan from 80 to 82 = the kazakh win threshold. This is a
/// forced win in a single ply (within the "≤ 3 plies" the task allows).
#[test]
fn finds_a_forced_win_in_three_plies() {
    let rs = Ruleset::kazakh();
    let mut pits = [0u8; 18];
    pits[8] = 1; // White's pit 9 (rel index 8): the only stone in White's row.
    pits[9] = 1; // Black's pit 1 (rel index 0): the only stone in Black's row.
    let pos = Position::from_parts(&rs, &pits, [80, 80], [0, 0], Color::White, 40);
    assert!(
        pos.is_terminal(&rs).is_none(),
        "position must not be terminal yet"
    );

    // Verify by hand, with make_move, that the position does what we expect.
    let moves = pos.legal_move_list(&rs);
    assert_eq!(moves.len(), 1, "White has exactly one stone to sow");
    let winning_move = moves[0];
    let mut check = pos;
    check.make_move(&rs, winning_move);
    assert_eq!(
        check.kazan(Color::White),
        82,
        "the capture must reach the win threshold"
    );
    assert_eq!(check.kazan(Color::Black), 80, "Black's kazan is untouched");
    let outcome = check
        .is_terminal(&rs)
        .expect("reaching the threshold ends the game");
    assert_eq!(outcome.winner, tk_core::Winner::White);
    assert_eq!(outcome.margin(), 2);

    // The searcher must find the same move and report the correct margin.
    let weights = Weights::default();
    let mut searcher = Searcher::new(weights, Options::default());
    let report = searcher.search(&pos, &rs, &[], Budget::depth(3), &mut |_| {});
    assert_eq!(report.best_move, winning_move);
    assert!(
        report.score >= Score::from_stones(2),
        "expected a score of at least +2 stones, got {:?}",
        report.score
    );
    let mut played = pos;
    played.make_move(&rs, report.best_move);
    let played_outcome = played.is_terminal(&rs).expect("the reported move must win");
    assert_eq!(played_outcome.winner, tk_core::Winner::White);
}

// ---------------------------------------------------------------------- 3

/// Same position, same options, two independent searchers: the search is a
/// pure function of its inputs.
#[test]
fn search_is_deterministic() {
    let rs = Ruleset::kazakh();
    let pos = random_position(&mut StdRng::seed_from_u64(0x5EED_0003), &rs, 2, 12);
    let weights = Weights::default();
    let opts = Options::default();

    let mut s1 = Searcher::new(weights, opts);
    let r1 = s1.search(&pos, &rs, &[], Budget::depth(6), &mut |_| {});
    let mut s2 = Searcher::new(weights, opts);
    let r2 = s2.search(&pos, &rs, &[], Budget::depth(6), &mut |_| {});

    assert_eq!(r1, r2);
}

// ---------------------------------------------------------------------- 4

/// A node budget is a hard ceiling: the search never reports more nodes than
/// it was allowed to visit.
#[test]
fn node_budget_is_never_exceeded() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let weights = Weights::default();
    for &n in &[500u64, 5_000, 50_000] {
        let mut searcher = Searcher::new(weights, Options::default());
        let report = searcher.search(&pos, &rs, &[], Budget::nodes(n), &mut |_| {});
        assert!(
            report.nodes <= n,
            "nodes budget {n} exceeded: reported {}",
            report.nodes
        );
        let moves = pos.legal_move_list(&rs);
        assert!(moves.contains(report.best_move));
    }
}

// ---------------------------------------------------------------------- 5

/// A depth budget of `d` completes exactly `d` iterations from the initial
/// position (plenty of nodes and time available).
#[test]
fn depth_budget_is_honoured() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let weights = Weights::default();
    for d in 1..=5u8 {
        let mut searcher = Searcher::new(weights, Options::default());
        let report = searcher.search(&pos, &rs, &[], Budget::depth(d), &mut |_| {});
        assert_eq!(report.depth, d);
    }
}

// ---------------------------------------------------------------------- 6

/// The reported PV is a sequence of legal moves; if it runs the full nominal
/// depth without reaching a terminal position, the static evaluation of the
/// final position (signed for the root's mover) matches the reported score.
/// If it stops short, the final position must be terminal and its terminal
/// score (likewise signed) must match instead.
#[test]
fn pv_is_legal_and_ends_where_the_score_says() {
    let rs = Ruleset::kazakh();
    let weights = Weights::default();
    // extend_capture: 0 (the default) so the PV length never exceeds depth.
    let opts = Options::default();
    assert_eq!(opts.extend_capture, 0);

    let mut mismatches = Vec::new();
    for pos in random_positions(0x5EED_0006, 20, &rs, 2, 16) {
        let mut searcher = Searcher::new(weights, opts);
        let depth = 5u8;
        let report = searcher.search(&pos, &rs, &[], Budget::depth(depth), &mut |_| {});

        let mut cur = pos;
        let mut applied = 0usize;
        for &m in &report.pv {
            assert!(
                cur.is_terminal(&rs).is_none(),
                "pv continues past a terminal position, tkfen={}",
                pos.to_tkfen(&rs)
            );
            let legal = cur.legal_move_list(&rs);
            assert!(
                legal.contains(m),
                "illegal move {:?} in pv for tkfen={}",
                m,
                pos.to_tkfen(&rs)
            );
            cur.make_move(&rs, m);
            applied += 1;
        }

        let sign = if applied % 2 == 1 { -1 } else { 1 };
        let expected = match cur.is_terminal(&rs) {
            Some(outcome) => {
                Score(sign * i32::from(terminal_score(&outcome, cur.side()).raw()) as i16)
            }
            None => {
                assert_eq!(
                    applied,
                    usize::from(depth),
                    "pv shorter than depth but final position is not terminal, tkfen={}",
                    pos.to_tkfen(&rs)
                );
                Score(sign * i32::from(evaluate(&cur, &rs, &weights).raw()) as i16)
            }
        };
        if expected != report.score {
            mismatches.push((pos.to_tkfen(&rs), report.pv.clone(), report.score, expected));
        }
    }
    assert!(
        mismatches.is_empty(),
        "pv/score mismatches (tkfen, pv, reported score, expected score): {mismatches:#?}"
    );
}

// ---------------------------------------------------------------------- 7

/// At a shallow, non-aspirated search, a tiny transposition table must not
/// change the root value compared to a searcher with a much larger one.
#[test]
fn tt_does_not_change_the_root_value_at_low_depth() {
    let rs = Ruleset::kazakh();
    let weights = Weights::default();
    let small = Options {
        hash_mb: 1,
        aspiration: false,
        ..Options::default()
    };
    let big = Options {
        hash_mb: 64,
        aspiration: false,
        ..Options::default()
    };

    let mut mismatches = Vec::new();
    for pos in random_positions(0x5EED_0007, 50, &rs, 2, 16) {
        let mut s_small = Searcher::new(weights, small);
        let r_small = s_small.search(&pos, &rs, &[], Budget::depth(4), &mut |_| {});
        let mut s_big = Searcher::new(weights, big);
        let r_big = s_big.search(&pos, &rs, &[], Budget::depth(4), &mut |_| {});
        if r_small.score != r_big.score {
            mismatches.push((pos.to_tkfen(&rs), r_small.score, r_big.score));
        }
    }
    assert!(
        mismatches.is_empty(),
        "hash-size-dependent root score (tkfen, 1MB score, 64MB score): {mismatches:#?}"
    );
}

// ---------------------------------------------------------------------- 8

/// A one-megabyte table (a handful of buckets) is still enough to complete a
/// depth-6 search from the initial position.
#[test]
fn tiny_hash_still_works() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = Options {
        hash_mb: 1,
        ..Options::default()
    };
    let mut searcher = Searcher::new(Weights::default(), opts);
    let report = searcher.search(&pos, &rs, &[], Budget::depth(6), &mut |_| {});
    assert_eq!(report.depth, 6);
    let moves = pos.legal_move_list(&rs);
    assert!(moves.contains(report.best_move));
}

// ---------------------------------------------------------------------- 9

/// Raising the stop flag from another thread aborts the search promptly and
/// still yields a usable, legal move.
#[test]
fn stop_flag_aborts_the_search() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let weights = Weights::default();
    let mut searcher = Searcher::new(weights, Options::default());
    let stop = searcher.stop_flag();

    let start = Instant::now();
    let handle =
        thread::spawn(move || searcher.search(&pos, &rs, &[], Budget::depth(40), &mut |_| {}));
    thread::sleep(Duration::from_millis(100));
    stop.store(true, Ordering::Relaxed);
    let report = handle.join().expect("search thread must not panic");
    let elapsed = start.elapsed();

    assert!(
        elapsed < Duration::from_secs(2),
        "search did not abort promptly: {elapsed:?}"
    );
    let moves = pos.legal_move_list(&rs);
    assert!(moves.contains(report.best_move));
}

// --------------------------------------------------------------------- 10

/// MTD(f) and PVS must agree on the root score of the same position at the
/// same depth, without aspiration windows muddying the comparison.
#[test]
fn mtdf_agrees_with_pvs_on_the_root_score() {
    let rs = Ruleset::kazakh();
    let weights = Weights::default();
    let pvs_opts = Options {
        algo: Algo::Pvs,
        aspiration: false,
        hash_mb: 64,
        ..Options::default()
    };
    let mtdf_opts = Options {
        algo: Algo::Mtdf,
        aspiration: false,
        hash_mb: 64,
        ..Options::default()
    };

    let mut mismatches = Vec::new();
    for pos in random_positions(0x5EED_000A, 20, &rs, 2, 16) {
        let mut s_pvs = Searcher::new(weights, pvs_opts);
        let r_pvs = s_pvs.search(&pos, &rs, &[], Budget::depth(4), &mut |_| {});
        let mut s_mtdf = Searcher::new(weights, mtdf_opts);
        let r_mtdf = s_mtdf.search(&pos, &rs, &[], Budget::depth(4), &mut |_| {});
        if r_pvs.score != r_mtdf.score {
            mismatches.push((pos.to_tkfen(&rs), r_pvs.score, r_mtdf.score));
        }
    }
    assert!(
        mismatches.is_empty(),
        "pvs/mtdf root score mismatch (tkfen, pvs score, mtdf score): {mismatches:#?}"
    );
}

// --------------------------------------------------------------------- 12

/// A rule set small enough to solve a whole tablebase layer in a test: five
/// pits per side (matching the real `pits_per_side` of
/// [`tk_tablebase::format::RulesetTag::Bestemshi`], which
/// `Probe::layer`/`expected_pits_per_side` now checks a loaded file's tag
/// against, ADR 0014 addendum "sonda en `tk-search`"), one stone each, no
/// tuzdik. Not the same shape as `tk-tablebase`'s own toy rule sets (e.g.
/// `crates/tk-tablebase/src/solve.rs::tests::toy_ruleset`, one pit per side):
/// this one must actually look Bestemshi-shaped since the test below tags
/// its written layer as `RulesetTag::Bestemshi`.
fn tablebase_toy_ruleset() -> Ruleset {
    Ruleset {
        pits_per_side: 5,
        initial_stones: 1,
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

/// End-to-end wiring test (ADR 0014 Paso 4): a `Searcher` with a loaded
/// tablebase reports the *exact* table value at the root, not a search-depth-
/// dependent static evaluation, for a covered, non-terminal position.
#[test]
fn search_uses_a_loaded_tablebase_instead_of_evaluating() {
    use tk_tablebase::format::{write_layer, Header, RulesetTag, FORMAT_VERSION};
    use tk_tablebase::{decode, layer_file_path, solve_layer, TuzdikKey};

    let rs = tablebase_toy_ruleset();
    assert_eq!(rs.total_stones(), 10);
    let no_tuzdik = TuzdikKey(None, None);

    // s = 0 is the only dependency s = 1's capturing moves can reach.
    let mut layers: Vec<Vec<Vec<Vec<i16>>>> = Vec::new();
    let max_kb0 = rs.total_stones();
    let mut per_kazan0 = Vec::with_capacity(max_kb0 as usize + 1);
    for kb in 0..=max_kb0 {
        per_kazan0.push(vec![solve_layer(&rs, 0, kb, no_tuzdik, &layers)]);
    }
    layers.push(per_kazan0);

    let s = 1u32;
    // kazan_blanco = 4 keeps both kazans (4 and total_stones - s -
    // kazan_blanco = 10 - 1 - 4 = 5) below `win_threshold()` (6 for this
    // ruleset's total_stones = 10), unlike kazan_blanco = 1 (kazan_negro = 8
    // >= 6, terminal for every position of that sub-graph since black has
    // already won outright): only away from the threshold on both sides can
    // this layer have a genuinely non-terminal position at all.
    let kazan_blanco = 4u16;
    let kazan_negro = rs.total_stones() - s as u16 - kazan_blanco;
    let values = solve_layer(&rs, s, kazan_blanco, no_tuzdik, &layers);

    // Find a genuinely non-terminal position in this sub-graph: with a
    // single stone in play across ten pits, most compositions put it on the
    // side *not* to move, leaving the mover's own row empty (atsyrau,
    // terminal); this searches every composition/turn pair for the one
    // (or few) where the single stone sits on the mover's own side instead.
    let (idx, pos) = (0..values.len())
        .find_map(|idx| {
            let (hoyos, side) = decode(idx, s, rs.pits_per_side);
            let candidate = Position::from_parts(
                &rs,
                &hoyos[..rs.total_pits()],
                [kazan_blanco as u8, kazan_negro as u8],
                [0, 0],
                side,
                0,
            );
            (candidate.is_terminal(&rs).is_none()).then_some((idx, candidate))
        })
        .expect("this toy ruleset's s=1, kb=4 layer has a non-terminal position");

    let root = std::env::temp_dir().join(format!(
        "tk-tests-search-tablebase-{}-{}",
        std::process::id(),
        line!()
    ));
    let path = layer_file_path(&root, s, kazan_blanco);
    std::fs::create_dir_all(path.parent().expect("has a parent")).expect("mkdir");
    let header = Header {
        version: FORMAT_VERSION,
        ruleset: RulesetTag::Bestemshi,
        s,
        entries: values.len() as u64,
        checksum: 0,
    };
    write_layer(&path, &header, &values).expect("write layer");

    let margin = i32::from(values[idx]);
    let own = i32::from(pos.kazan(pos.side()));
    let rival = i32::from(pos.kazan(pos.side().opponent()));
    let expected = Score::from_stones(i16::try_from(own - rival + margin).expect("fits i16"));

    let mut searcher = Searcher::new(Weights::default(), Options::default());
    searcher.load_tablebase(&root);
    let report = searcher.search(&pos, &rs, &[], Budget::depth(1), &mut |_| {});
    assert_eq!(
        report.score, expected,
        "search did not return the tablebase's exact value"
    );
    // Regression for the root-cutoff bug the `ply > 0` guard in
    // `Searcher::negamax` fixes: without it, a root covered by the
    // tablebase short-circuits before the move loop ever runs, and
    // `best_move` falls back to `Move::NONE` (illegal) instead of a real
    // move. `report.score` alone doesn't catch that (a bare score cutoff at
    // the root gives the same exact value either way).
    assert!(
        pos.legal_move_list(&rs).contains(report.best_move),
        "a tablebase-covered root must still return a legal move, got {:?}",
        report.best_move
    );
    assert_eq!(report.pv.first(), Some(&report.best_move));

    std::fs::remove_dir_all(&root).ok();
}

// --------------------------------------------------------------------- 11

/// `new_game` forgets the transposition table (and history): a second,
/// identical search from a clean table visits exactly as many nodes as the
/// first one did.
#[test]
fn new_game_clears_learnt_state() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let weights = Weights::default();
    let mut searcher = Searcher::new(weights, Options::default());

    let first = searcher.search(&pos, &rs, &[], Budget::depth(6), &mut |_| {});
    searcher.new_game();
    let second = searcher.search(&pos, &rs, &[], Budget::depth(6), &mut |_| {});

    assert_eq!(first.nodes, second.nodes);
}
