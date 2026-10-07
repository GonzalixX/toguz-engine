use super::reuse_tests::HashEval;
use super::*;
use tk_core::{Budget, Color, Move, MoveList, Outcome, Position, Ruleset, Termination};

/// Diagnostic (Fase 6 Paso 2), not a regression test: runs
/// [`MctsSearcher::simulate`] directly (bypassing [`MctsSearcher::search`]
/// entirely) for 2 continuous seconds from an arena with **no**
/// pre-reserved capacity, to show the tail latency `Vec<Node>`'s own
/// amortised (doubling) growth causes when the arena is left to grow
/// unbounded — the effect a real, `Budget::time`-driven `search` call
/// avoids by sizing its capacity up front (`NODE_CAPACITY_CAP`,
/// `time_budget_capacity_hint`), which is why this test constructs the
/// arena by hand instead of going through `search`. `#[ignore]`d: not
/// deterministic (depends on this machine's allocator and clock), kept
/// for anyone who needs to re-derive these numbers.
#[test]
#[ignore]
fn diag_single_simulation_latency() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let mut searcher = MctsSearcher::new(
        UniformRollout::new(1),
        MctsOptions {
            selection: Selection::Uct { c: 1.4 },
        },
    );
    let mut nodes = vec![Node::new(pos, NO_PARENT, Move::NONE, 1.0, &rs)];
    eprintln!(
        "diag: size_of::<Node> = {}, needs_drop::<Node> = {}",
        std::mem::size_of::<Node>(),
        std::mem::needs_drop::<Node>()
    );
    let start = std::time::Instant::now();
    let mut max_call = std::time::Duration::ZERO;
    let mut count = 0u64;
    let mut over_1ms = 0u64;
    while start.elapsed() < std::time::Duration::from_secs(2) {
        let t0 = std::time::Instant::now();
        searcher.simulate(&mut nodes, &rs);
        let d = t0.elapsed();
        if d > max_call {
            max_call = d;
        }
        if d > std::time::Duration::from_millis(1) {
            over_1ms += 1;
        }
        count += 1;
    }
    eprintln!(
            "diag: {count} simulations in 2s, max single call = {:?}, nodes arena len = {}, over_1ms = {over_1ms}",
            max_call,
            nodes.len()
        );
}

/// Diagnostic (Fase 6 Paso 2), not a regression test: builds an arena the
/// same size a real `movetime=1000` [`MctsSearcher::search`] call
/// reaches (with capacity pre-reserved, matching `search`'s own
/// behaviour), then times dropping it in isolation. This is what
/// actually found the dominant contributor to the `uct` agent's
/// timeouts — see [`Children`]'s doc comment. `#[ignore]`d: not
/// deterministic, kept for anyone who needs to re-derive these numbers.
#[test]
#[ignore]
fn diag_arena_drop_cost() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let mut searcher = MctsSearcher::new(
        UniformRollout::new(1),
        MctsOptions {
            selection: Selection::Uct { c: 1.4 },
        },
    );
    let mut nodes = Vec::with_capacity(1_800_000);
    nodes.push(Node::new(pos, NO_PARENT, Move::NONE, 1.0, &rs));
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_millis(1000) {
        searcher.simulate(&mut nodes, &rs);
    }
    eprintln!(
        "diag: built arena of {} nodes in ~1s, now dropping",
        nodes.len()
    );
    let t0 = std::time::Instant::now();
    drop(nodes);
    eprintln!("diag: drop(nodes) took {:?}", t0.elapsed());
}

fn root_with_two_children(visits: [(u32, f32); 2], parent_visits: u32) -> Vec<Node> {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let mut nodes = vec![Node::new(pos, NO_PARENT, Move::NONE, 1.0, &rs)];
    for (i, &(v, value_sum)) in visits.iter().enumerate() {
        let mut child = Node::new(pos, 0, Move::new(i as u8), 0.5, &rs);
        child.visits = v;
        child.value_sum = value_sum;
        attach_child(&mut nodes, 0, child);
    }
    nodes[0].visits = parent_visits;
    nodes
}

#[test]
fn uct_selects_the_child_with_higher_formula_value() {
    // Child 0: 3 visits, value_sum = 1.5 -> Q_from_parent = -0.5.
    // Child 1: 1 visit, value_sum = -0.2 -> Q_from_parent = 0.2.
    let nodes = root_with_two_children([(3, 1.5), (1, -0.2)], 10);
    let c = 1.0f32;
    let q0 = -(1.5 / 3.0);
    let explore0 = c * ((10.0f32 + 1.0).ln() / (3.0 + 1.0)).sqrt();
    let q1 = -(-0.2 / 1.0);
    let explore1 = c * ((10.0f32 + 1.0).ln() / (1.0 + 1.0)).sqrt();
    let expected = if q0 + explore0 >= q1 + explore1 { 1 } else { 2 };
    let chosen = best_child(&nodes, 0, &Selection::Uct { c });
    assert_eq!(chosen, expected);
    // Sanity: this hand-picked example favours the less-visited child.
    assert_eq!(chosen, 2);
}

#[test]
fn puct_selects_the_child_with_higher_formula_value() {
    // Both children unvisited: PUCT reduces to c_puct * prior *
    // sqrt(N_parent), so the higher-prior child wins.
    let mut nodes = root_with_two_children([(0, 0.0), (0, 0.0)], 4);
    nodes[1].prior = 0.2;
    nodes[2].prior = 0.8;
    let chosen = best_child(
        &nodes,
        0,
        &Selection::Puct {
            c_puct: 1.0,
            c_base: None,
        },
    );
    assert_eq!(chosen, 2);
}

#[test]
fn puct_needs_the_q_term_to_predict_the_winner_when_visited() {
    // Both children visited, so the exploration term alone (prior *
    // sqrt(N_parent) / (1 + n_child)) is not the whole story: this case
    // is built so that term alone favours child 2, but the `Q` term
    // (omitted from a buggy implementation) flips the winner to child 1.
    //
    // Child 1: 3 visits, always lost from its own point of view
    // (value_sum = -3.0) -> Q_from_parent = -(-3.0 / 3.0) = 1.0, low
    // prior (0.2).
    // Child 2: 3 visits, mildly good from its own point of view
    // (value_sum = 0.6) -> Q_from_parent = -(0.6 / 3.0) = -0.2, high
    // prior (0.6).
    let mut nodes = root_with_two_children([(3, -3.0), (3, 0.6)], 16);
    nodes[1].prior = 0.2;
    nodes[2].prior = 0.6;

    let c_puct = 1.0f32;
    let q1 = 1.0f32;
    let explore1 = c_puct * 0.2 * 16.0f32.sqrt() / (1.0 + 3.0);
    let q2 = -0.2f32;
    let explore2 = c_puct * 0.6 * 16.0f32.sqrt() / (1.0 + 3.0);
    // Exploration term alone favours child 2 (the higher prior); the Q
    // term must be what flips the overall pick to child 1.
    assert!(explore2 > explore1);
    let expected = if q1 + explore1 >= q2 + explore2 { 1 } else { 2 };

    let chosen = best_child(
        &nodes,
        0,
        &Selection::Puct {
            c_puct,
            c_base: None,
        },
    );
    assert_eq!(chosen, expected);
    assert_eq!(chosen, 1);
}

#[test]
fn puct_c_base_grows_the_coefficient_with_parent_visits() {
    // Roadmap 4.7: `c(N) = c_puct + ln((1 + N + c_base) / c_base)`. Same
    // shape as `puct_selects_the_child_with_higher_formula_value` (both
    // children unvisited, so `best_child`'s score reduces to the
    // exploration term alone), just with `c_base` set so the coefficient
    // is no longer the constant `c_puct`.
    let mut nodes = root_with_two_children([(0, 0.0), (0, 0.0)], 4);
    nodes[1].prior = 0.2;
    nodes[2].prior = 0.8;
    let c_puct = 1.0f32;
    let c_base = 2.0f32;
    let coefficient = c_puct + ((1.0 + 4.0 + c_base) / c_base).ln();
    let explore1 = coefficient * 0.2 * 4.0f32.sqrt();
    let explore2 = coefficient * 0.8 * 4.0f32.sqrt();
    assert!(explore2 > explore1, "the higher-prior child must still win");
    let chosen = best_child(
        &nodes,
        0,
        &Selection::Puct {
            c_puct,
            c_base: Some(c_base),
        },
    );
    assert_eq!(chosen, 2);
}

#[test]
fn puct_huge_c_base_matches_the_constant_coefficient() {
    // `c_base = 1e12` makes `ln((1 + N + c_base) / c_base)` vanish to
    // float precision for any `N` this test reaches, so the coefficient
    // equals `c_puct` and `best_child` must pick the exact same child as
    // `c_base = None` -- the scenario from
    // `puct_needs_the_q_term_to_predict_the_winner_when_visited`, which
    // needs the `Q` term (not just the exploration term) to decide.
    let mut nodes = root_with_two_children([(3, -3.0), (3, 0.6)], 16);
    nodes[1].prior = 0.2;
    nodes[2].prior = 0.6;
    let c_puct = 1.0f32;

    let constant = best_child(
        &nodes,
        0,
        &Selection::Puct {
            c_puct,
            c_base: None,
        },
    );
    let huge_base = best_child(
        &nodes,
        0,
        &Selection::Puct {
            c_puct,
            c_base: Some(1e12),
        },
    );
    assert_eq!(constant, huge_base);
    assert_eq!(constant, 1);
}

#[test]
fn uniform_rollout_conserves_stones_and_always_terminates() {
    for rs in [
        Ruleset::kazakh(),
        Ruleset::kyrgyz(),
        Ruleset::kozdatu(),
        Ruleset::bestemshi(),
    ] {
        for seed in 0..50u64 {
            let mut rng = Xorshift64::new(seed);
            let mut pos = Position::initial(&rs);
            let mut plies = 0u32;
            loop {
                if pos.is_terminal(&rs).is_some() {
                    break;
                }
                let moves = pos.legal_move_list(&rs);
                assert!(!moves.is_empty());
                let idx = rng.below(moves.len() as u32) as usize;
                let mv = moves.as_slice()[idx];
                let _ = pos.make_move(&rs, mv);
                let total: u32 = pos.pits().iter().map(|&p| u32::from(p)).sum::<u32>()
                    + u32::from(pos.kazan(Color::White))
                    + u32::from(pos.kazan(Color::Black));
                assert_eq!(total, u32::from(rs.total_stones()));
                plies += 1;
                assert!(plies < 10_000, "rollout should terminate quickly");
            }
        }
    }

    // Also exercise `UniformRollout::evaluate` itself (the actual
    // production path), not just the hand-rolled loop above.
    for rs in [
        Ruleset::kazakh(),
        Ruleset::kyrgyz(),
        Ruleset::kozdatu(),
        Ruleset::bestemshi(),
    ] {
        let pos = Position::initial(&rs);
        let legal = pos.legal_move_list(&rs);
        for seed in 0..50u64 {
            let mut eval = UniformRollout::new(seed);
            let leaf = eval.evaluate(&rs, &pos, &legal);
            assert!((-1.0..=1.0).contains(&leaf.value));
            assert_eq!(leaf.priors.len(), legal.len());
        }
    }
}

#[test]
fn searcher_always_plays_a_legal_move() {
    let positions = [
        (Ruleset::kazakh(), Position::initial(&Ruleset::kazakh())),
        (Ruleset::kyrgyz(), Position::initial(&Ruleset::kyrgyz())),
        (Ruleset::kozdatu(), Position::initial(&Ruleset::kozdatu())),
        (
            Ruleset::bestemshi(),
            Position::initial(&Ruleset::bestemshi()),
        ),
    ];
    for (rs, pos) in positions {
        let mut searcher = MctsSearcher::new(
            UniformRollout::new(7),
            MctsOptions {
                selection: Selection::Uct {
                    c: std::f32::consts::SQRT_2,
                },
            },
        );
        let report = searcher.search(&pos, &rs, &[], Budget::nodes(64));
        assert!(pos.legal_move_list(&rs).contains(report.best_move));
        for &mv in &report.pv {
            assert!(!mv.is_none());
        }
    }
}

#[test]
fn same_seed_same_position_is_deterministic() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = MctsOptions {
        selection: Selection::Uct {
            c: std::f32::consts::SQRT_2,
        },
    };
    let mut a = MctsSearcher::new(UniformRollout::new(123), opts);
    let mut b = MctsSearcher::new(UniformRollout::new(123), opts);
    let report_a = a.search(&pos, &rs, &[], Budget::nodes(200));
    let report_b = b.search(&pos, &rs, &[], Budget::nodes(200));
    assert_eq!(report_a.best_move, report_b.best_move);
    assert_eq!(report_a.visits, report_b.visits);
}

#[test]
fn search_time_budget_does_not_overrun_the_grace_margin_with_a_large_tree() {
    // Regression test for Fase 6 Paso 2: the `uct` agent measured 19
    // timeouts out of 24 games at `movetime=1000` in the arena
    // (`experiments/log/2026-09-17-champion-network-duel-whole-panel.md`
    // §"Anomaly: `uct` runs out of clock at `movetime=1000`") because
    // `UniformRollout`'s cheap simulations grow
    // a large tree quickly, and the arena used to overrun its
    // `Budget::time` by lopping off a large chunk (checking the clock
    // every 32 simulations, and — the dominant contributor, found only
    // once that turned out not to be enough on its own — dropping the
    // whole node arena at the end of the call). `MOVETIME` and `MARGIN`
    // below are deliberately smaller than the arena's own 1000 ms/50 ms
    // control so this test stays fast; what matters is the tree still
    // gets large enough (tens of thousands of nodes) to exercise the
    // same code paths.
    const MOVETIME: Duration = Duration::from_millis(300);
    const MARGIN: Duration = Duration::from_millis(200);
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let mut searcher = MctsSearcher::new(
        UniformRollout::new(1),
        MctsOptions {
            selection: Selection::Uct {
                c: std::f32::consts::SQRT_2,
            },
        },
    );
    let start = Instant::now();
    let report = searcher.search(&pos, &rs, &[], Budget::time(MOVETIME));
    let elapsed = start.elapsed();
    assert!(pos.legal_move_list(&rs).contains(report.best_move));
    assert!(
        elapsed <= MOVETIME + MARGIN,
        "search took {elapsed:?}, more than the {MOVETIME:?} budget plus a {MARGIN:?} \
             margin (tree size: {} nodes)",
        report.nodes
    );
}

/// Exhaustive minimax over `legal_move_list`/`make_move`/`is_terminal`,
/// used only to cross-check `MctsSearcher` on tiny positions -- not a
/// dependency on `tk-tablebase` (ADR 0014 stays untouched by `tk-search`).
fn exhaustive_value(rs: &Ruleset, pos: &Position) -> f32 {
    if let Some(outcome) = pos.is_terminal(rs) {
        return outcome_value(rs, pos, &outcome);
    }
    let legal = pos.legal_move_list(rs);
    let mut best = f32::NEG_INFINITY;
    for &mv in legal.iter() {
        let mut child = *pos;
        let _ = child.make_move(rs, mv);
        let v = -exhaustive_value(rs, &child);
        if v > best {
            best = v;
        }
    }
    best
}

fn exhaustive_best(rs: &Ruleset, pos: &Position) -> (Move, f32) {
    let legal = pos.legal_move_list(rs);
    let mut best_mv = legal.as_slice()[0];
    let mut best_val = f32::NEG_INFINITY;
    for &mv in legal.iter() {
        let mut child = *pos;
        let _ = child.make_move(rs, mv);
        let v = -exhaustive_value(rs, &child);
        if v > best_val {
            best_val = v;
            best_mv = mv;
        }
    }
    (best_mv, best_val)
}

#[test]
fn matches_exhaustive_search_on_a_near_terminal_bestemshi_position() {
    let rs = Ruleset::bestemshi();
    // 3 stones left in play (2 in White's row, 1 in Black's), the rest
    // already banked: a couple of plies from a terminal position, small
    // enough for the exhaustive minimax below to be instant. The two
    // legal moves (White's pits 0 and 1) are *not* interchangeable here
    // (independently cross-checked: Move(0) = +0.04, Move(1) = -0.06),
    // unlike an earlier version of this fixture that put the third
    // stone in pit 7: that made both moves worth exactly the same,
    // which made the assertion below pass even with `backprop`'s sign
    // inverted.
    let mut pits = [0u8; 10];
    pits[0] = 1;
    pits[1] = 1;
    pits[9] = 1;
    let pos = Position::from_parts(&rs, &pits, [23, 24], [0, 0], Color::White, 10);

    let (exp_mv, exp_val) = exhaustive_best(&rs, &pos);

    let mut searcher = MctsSearcher::new(
        UniformRollout::new(1),
        MctsOptions {
            selection: Selection::Uct {
                c: std::f32::consts::SQRT_2,
            },
        },
    );
    let report = searcher.search(&pos, &rs, &[], Budget::nodes(3000));

    if report.best_move != exp_mv {
        let mut child = pos;
        let _ = child.make_move(&rs, report.best_move);
        let got_val = -exhaustive_value(&rs, &child);
        assert!(
            (got_val - exp_val).abs() < 1e-4,
            "MCTS move {report:?} disagrees in value with exhaustive optimum \
                 {exp_mv:?} ({exp_val}): got {got_val}"
        );
    }
}

#[test]
fn matches_exhaustive_search_on_a_near_terminal_bestemshi_position_black_to_move() {
    let rs = Ruleset::bestemshi();
    // Mirror image of the fixture above -- rows and kazans swapped, and
    // Black to move instead of White -- so this exercises the
    // `pos.side() == Black` branch of `outcome_value` inside a real
    // search tree (not just the hand-fabricated `Outcome` in
    // `outcome_value_*` below), and a negamax alternation that starts on
    // the black side.
    let mut pits = [0u8; 10];
    pits[4] = 1;
    pits[5] = 1;
    pits[6] = 1;
    let pos = Position::from_parts(&rs, &pits, [24, 23], [0, 0], Color::Black, 10);

    let (exp_mv, exp_val) = exhaustive_best(&rs, &pos);

    let mut searcher = MctsSearcher::new(
        UniformRollout::new(1),
        MctsOptions {
            selection: Selection::Uct {
                c: std::f32::consts::SQRT_2,
            },
        },
    );
    let report = searcher.search(&pos, &rs, &[], Budget::nodes(3000));

    if report.best_move != exp_mv {
        let mut child = pos;
        let _ = child.make_move(&rs, report.best_move);
        let got_val = -exhaustive_value(&rs, &child);
        assert!(
            (got_val - exp_val).abs() < 1e-4,
            "MCTS move {report:?} disagrees in value with exhaustive optimum \
                 {exp_mv:?} ({exp_val}): got {got_val}"
        );
    }
}

#[test]
fn outcome_value_is_positive_for_white_when_white_leads_and_white_is_to_move() {
    let rs = Ruleset::bestemshi();
    let pos = Position::from_parts(&rs, &[0u8; 10], [25, 25], [0, 0], Color::White, 0);
    // White leads by 10 stones; `outcome.margin()` is always from
    // White's point of view, and `pos.side() == White` here, so the
    // value should come out positive (good for the mover) and equal to
    // the margin normalised by the total stone count.
    let outcome = Outcome::from_score((30, 20), Termination::Threshold);
    let value = outcome_value(&rs, &pos, &outcome);
    assert!((value - 10.0 / f32::from(rs.total_stones())).abs() < 1e-6);
    assert!(value > 0.0);
}

#[test]
fn outcome_value_flips_sign_for_black_to_move() {
    let rs = Ruleset::bestemshi();
    let pos = Position::from_parts(&rs, &[0u8; 10], [25, 25], [0, 0], Color::Black, 0);
    // Same outcome as above (White still leads by 10), but now it is
    // Black's turn: from the mover's point of view this is bad, so the
    // sign must flip relative to the White-to-move case.
    let outcome = Outcome::from_score((30, 20), Termination::Threshold);
    let value = outcome_value(&rs, &pos, &outcome);
    assert!((value - (-10.0 / f32::from(rs.total_stones()))).abs() < 1e-6);
    assert!(value < 0.0);
}

#[test]
fn terminal_leaf_value_result_is_the_sign_of_the_margin_for_the_mover() {
    let rs = Ruleset::bestemshi();
    let white = Position::from_parts(&rs, &[0u8; 10], [25, 25], [0, 0], Color::White, 0);
    let black = Position::from_parts(&rs, &[0u8; 10], [25, 25], [0, 0], Color::Black, 0);
    let total = f32::from(rs.total_stones());
    // A win by 4 stones for White: the margin value is tiny, the result
    // value is a full +1 (and -1 for the loser to move).
    assert_eq!(
        terminal_leaf_value(&rs, &white, 4, TerminalValue::Result),
        1.0
    );
    assert_eq!(
        terminal_leaf_value(&rs, &black, 4, TerminalValue::Result),
        -1.0
    );
    assert_eq!(
        terminal_leaf_value(&rs, &white, -4, TerminalValue::Result),
        -1.0
    );
    assert_eq!(
        terminal_leaf_value(&rs, &black, -4, TerminalValue::Result),
        1.0
    );
    assert_eq!(
        terminal_leaf_value(&rs, &white, 0, TerminalValue::Result),
        0.0
    );
    assert_eq!(
        terminal_leaf_value(&rs, &black, 0, TerminalValue::Result),
        0.0
    );
    // `Margin` keeps the old scaled value.
    assert!(
        (terminal_leaf_value(&rs, &white, 4, TerminalValue::Margin) - 4.0 / total).abs() < 1e-6
    );
    assert!(
        (terminal_leaf_value(&rs, &black, 4, TerminalValue::Margin) + 4.0 / total).abs() < 1e-6
    );
    assert_eq!(
        terminal_leaf_value(&rs, &white, 0, TerminalValue::Margin),
        0.0
    );
}

#[test]
fn terminal_value_default_is_result() {
    assert_eq!(TerminalValue::default(), TerminalValue::Result);
}

/// Builds a bare root node plus one child per `entries[i] = (q, visits)`,
/// for tests that need to feed [`gumbel_policy_snapshot`] specific
/// `completedQ` values directly instead of growing a real tree. `visits
/// == 0` produces an unvisited child (`completed_q` then falls back to
/// whatever `v_root` the caller passes to `gumbel_policy_snapshot`,
/// ignoring `q`); `visits > 0` picks `value_sum` so that
/// `completed_q(child, _)` returns exactly `q`.
fn synthetic_root_children(rs: &Ruleset, pos: &Position, entries: &[(f32, u32)]) -> Forest {
    let legal = pos.legal_move_list(rs);
    assert!(
        entries.len() <= legal.len(),
        "synthetic_root_children needs at most as many entries as legal moves"
    );
    let mut nodes = vec![Node::new(*pos, NO_PARENT, Move::NONE, 1.0, rs)];
    let uniform_prior = 1.0 / entries.len() as f32;
    for (i, &mv) in legal.iter().enumerate().take(entries.len()) {
        let (q, visits) = entries[i];
        let mut child_pos = *pos;
        let _ = child_pos.make_move(rs, mv);
        let mut node = Node::new(child_pos, 0, mv, uniform_prior, rs);
        if visits > 0 {
            node.visits = visits;
            // completed_q(...) = -(value_sum / visits); solved for
            // value_sum so completed_q comes out to exactly `q`.
            node.value_sum = -q * visits as f32;
        }
        attach_child(&mut nodes, 0, node);
    }
    Forest::from_expanded_root(&nodes)
}

#[test]
fn q_scale_identity_is_bit_identical() {
    for q in [-1.0f32, -0.0, 0.0, 1e-9, 0.5, 1.0] {
        assert_eq!(
            QScale::IDENTITY.apply(q).to_bits(),
            q.to_bits(),
            "QScale::IDENTITY must reproduce {q} bit for bit"
        );
    }
}

#[test]
fn q_scale_maps_the_extremes_to_zero_and_one() {
    let scale = QScale::from_values([0.2, -0.4, 0.9], 0.9);
    assert!(
        (scale.apply(-0.4) - 0.0).abs() < 1e-6,
        "the minimum must map to 0.0"
    );
    assert!(
        (scale.apply(0.9) - 1.0).abs() < 1e-6,
        "the maximum must map to 1.0"
    );
}

#[test]
fn q_scale_includes_the_root_value_in_the_range() {
    // Every child's completedQ is 0.5, but v_root = -0.5 must still
    // widen the range to den = 0.5 - (-0.5) = 1.0: omitting v_root from
    // the range here would instead collapse it to a single point.
    let scale = QScale::from_values([0.5, 0.5], -0.5);
    assert!(
        (scale.inv_den - 1.0).abs() < 1e-6,
        "den must be 1.0 (root value widens the range), got den = {}",
        1.0 / scale.inv_den
    );
}

#[test]
fn q_scale_degenerate_range_never_divides_by_zero() {
    let scale = QScale::from_values([0.3, 0.3, 0.3], 0.3);
    let applied = scale.apply(0.3);
    assert!(
        applied.is_finite(),
        "a degenerate (zero-width) range must not produce NaN/Inf, got {applied}"
    );

    // With every candidate unvisited (completedQ falls back to v_root
    // for all of them, so the range is degenerate) and equal priors,
    // the resulting policy_target must still come out uniform.
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let legal = pos.legal_move_list(&rs);
    let entries = vec![(0.0, 0); legal.len()];
    let forest = synthetic_root_children(&rs, &pos, &entries);
    let logits = vec![0.0f32; legal.len()];
    let opts = GumbelOptions {
        normalise_q: true,
        ..gumbel_opts(1, legal.len())
    };
    let snapshot = gumbel_policy_snapshot(&forest, &logits, 0.3, &opts, 0);
    let uniform = 1.0 / legal.len() as f32;
    for &(mv, p) in &snapshot.policy_target {
        assert!(
            (p - uniform).abs() < 1e-4,
            "expected a uniform target ({uniform}), got {p} for {mv:?}"
        );
    }
}

#[test]
fn normalisation_is_an_adaptive_c_scale() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    // A mix of visited (real completedQ) and unvisited (falls back to
    // v_root) candidates, so the range calculation exercises both.
    let entries = vec![(0.6, 5), (0.1, 3), (-0.4, 1), (0.0, 0)];
    let forest = synthetic_root_children(&rs, &pos, &entries);
    let logits: Vec<f32> = (0..entries.len()).map(|i| i as f32 * 0.1).collect();
    let v_root = 0.2f32;

    // `den` computed by hand, the same definition `QScale::from_values`
    // uses, to keep this test independent of `QScale`'s own
    // implementation.
    let mut min = v_root;
    let mut max = v_root;
    for &(q, visits) in &entries {
        let completed = if visits > 0 { q } else { v_root };
        min = min.min(completed);
        max = max.max(completed);
    }
    let den = (max - min).max(Q_RANGE_EPSILON);

    let c = 1.3f32;
    let opts_norm = GumbelOptions {
        c_scale: c,
        normalise_q: true,
        ..gumbel_opts(1, entries.len())
    };
    let opts_raw = GumbelOptions {
        c_scale: c / den,
        normalise_q: false,
        ..gumbel_opts(1, entries.len())
    };

    let snap_norm = gumbel_policy_snapshot(&forest, &logits, v_root, &opts_norm, 0);
    let snap_raw = gumbel_policy_snapshot(&forest, &logits, v_root, &opts_raw, 0);

    for (&(mv_norm, p_norm), &(mv_raw, p_raw)) in snap_norm
        .policy_target
        .iter()
        .zip(snap_raw.policy_target.iter())
    {
        assert_eq!(mv_norm, mv_raw);
        assert!(
            (p_norm - p_raw).abs() < 1e-5,
            "normalise_q=true with c_scale={c} must match normalise_q=false with \
                 c_scale={}: got {p_norm} vs {p_raw} for {mv_norm:?}",
            c / den
        );
    }
}

#[test]
fn a_raw_target_underflows_to_exact_zeros_and_a_normalised_one_does_not() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    // Δq = 2 (the widest possible span, completedQ in [-1, 1]), max_n =
    // 17: with the default c_visit = 50, the raw sigma gap is
    // (50 + 17) * 1.0 * 2 = 134 nats, which subdesborda (underflows) to
    // an exact 0.0 in f32 (exp(-134) is far below the smallest
    // subnormal); normalising rescales the gap down to (50 + 17) * 1.0 *
    // 1.0 = 67 nats, and exp(-67) is still representable.
    let entries = vec![(1.0, 17), (-1.0, 1)];
    let forest = synthetic_root_children(&rs, &pos, &entries);
    let logits = vec![0.0f32, 0.0f32];
    let v_root = 0.0f32;

    let opts_raw = GumbelOptions {
        normalise_q: false,
        ..gumbel_opts(1, 2)
    };
    let opts_norm = GumbelOptions {
        normalise_q: true,
        ..gumbel_opts(1, 2)
    };

    let snap_raw = gumbel_policy_snapshot(&forest, &logits, v_root, &opts_raw, 0);
    let snap_norm = gumbel_policy_snapshot(&forest, &logits, v_root, &opts_norm, 0);

    let raw_min = snap_raw
        .policy_target
        .iter()
        .map(|&(_, p)| p)
        .fold(f32::INFINITY, f32::min);
    assert_eq!(
        raw_min, 0.0,
        "the raw (non-normalised) target must underflow to an exact zero"
    );

    let norm_min = snap_norm
        .policy_target
        .iter()
        .map(|&(_, p)| p)
        .fold(f32::INFINITY, f32::min);
    assert!(
        norm_min > 0.0,
        "the normalised target must not underflow to zero, got {norm_min}"
    );
}

#[test]
fn normalisation_raises_the_max_probability_when_the_range_is_small() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    // den = 0.6 - 0.5 = 0.1 < 1: normalising should sharpen (not
    // flatten) the target, since it is equivalent to a 10x larger
    // c_scale here.
    let entries = vec![(0.6, 4), (0.5, 4)];
    let forest = synthetic_root_children(&rs, &pos, &entries);
    let logits = vec![0.0f32, 0.0f32];
    let v_root = 0.55f32;

    let opts_raw = GumbelOptions {
        normalise_q: false,
        ..gumbel_opts(1, 2)
    };
    let opts_norm = GumbelOptions {
        normalise_q: true,
        ..gumbel_opts(1, 2)
    };

    let snap_raw = gumbel_policy_snapshot(&forest, &logits, v_root, &opts_raw, 0);
    let snap_norm = gumbel_policy_snapshot(&forest, &logits, v_root, &opts_norm, 0);

    let max_raw = snap_raw
        .policy_target
        .iter()
        .map(|&(_, p)| p)
        .fold(f32::NEG_INFINITY, f32::max);
    let max_norm = snap_norm
        .policy_target
        .iter()
        .map(|&(_, p)| p)
        .fold(f32::NEG_INFINITY, f32::max);

    assert!(
        max_norm > max_raw,
        "normalising a small range should raise the max probability: raw={max_raw}, \
             norm={max_norm}"
    );
}

#[test]
fn normalise_q_false_reproduces_the_pre_fase_7_target() {
    // Reference values captured from the implementation exactly as it
    // stood immediately before this module gained `QScale`/
    // `normalise_q` (Fase 7): same scenario as
    // `search_gumbel_policy_target_is_a_distribution_over_every_legal_move`
    // for `kazakh` -- `UniformRollout::new(3)`, `Position::initial`,
    // `Budget::nodes(64)`, `gumbel_opts(64, 4)`, move seed `5`. Captured
    // by temporarily restoring the pre-change file and printing
    // `to_bits()` for every field checked here (see this task's
    // hand-off report for how). This is the test that stands for the
    // hard requirement that `normalise_q = false` behaves byte for byte
    // like the code before it existed.
    //
    // **Re-pinned 2026-09-20 (roadmap 1.2, batched inference,
    // `docs/plans/search-speed.md` §4):** `best_value` and every
    // non-zero entry of `policy_target`/`visits` changed from the
    // values above this comment's original capture. This is not
    // `normalise_q` regressing: it is `run_gumbel_round`'s own loop
    // changing from candidate-major (exhaust one candidate's entire
    // `sims_per_candidate` allotment, then move to the next) to
    // repetition-major (one descent per live candidate, repeated
    // `sims_per_candidate` times -- the batch axis roadmap 1.2 needs so
    // several candidates' leaves can share one `evaluate_batch` call).
    // Both halving steps of this exact scenario have `sims_per_candidate
    // > 1` (8, then 16), so interleaving candidates differently changes
    // which slice of `UniformRollout`'s single shared, stateful
    // `Xorshift64` stream each candidate's *later* repetitions draw
    // their random rollout from -- even though every candidate's own
    // subtree stays disjoint from every other's, the actual numbers a
    // rollout returns depend on where in that one shared stream it
    // happened to start. `completed_q`, and so `best_value`, is an
    // average of those backpropagated values, so it moves; `visits`
    // moves too because *which* candidate looks best mid-halving (and so
    // survives to the next step, where it gets far more visits) is
    // decided by those same noisy estimates -- indices 2 and 6 swap
    // which one ends up with 24 visits instead of 8 here, a real
    // structural difference, not rounding. What does **not** change is
    // the move actually chosen (`best_move`, asserted first, right
    // below, unchanged), `root_value` (computed once at root expansion,
    // before any halving round runs) and `report.nodes` (still exactly
    // 64: the round completes its full schedule, unaffected).
    // `NetworkEvaluator` (the production evaluator) has no RNG of its
    // own, so none of this applies to it -- `evaluate`/`evaluate_batch`
    // are pure functions of their input there, and
    // `run_batch_matches_evaluating_one_descent_at_a_time` above proves
    // batching cannot perturb a stateless evaluator's result at all.
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let legal = pos.legal_move_list(&rs);
    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(3));
    let report = searcher.search_gumbel(&pos, &rs, &[], Budget::nodes(64), &gumbel_opts(64, 4), 5);

    assert_eq!(report.best_move, legal.as_slice()[8]);
    assert_eq!(report.best_value.to_bits(), 1_030_763_152u32);
    assert_eq!(report.root_value.to_bits(), 1_050_129_446u32);
    assert_eq!(report.nodes, 64);

    let expected_policy_bits: [u32; 9] = [
        1_045_220_557,
        1_045_220_557,
        745_756_554,
        1_045_220_557,
        1_045_220_557,
        750_089_380,
        773_334_574,
        1_045_220_557,
        832_455_853,
    ];
    let expected_visits: [u32; 9] = [0, 0, 8, 0, 0, 8, 24, 0, 24];

    assert_eq!(report.policy_target.len(), 9);
    assert_eq!(report.visits.len(), 9);
    for (i, (&(mv_p, p), &(mv_v, v))) in report
        .policy_target
        .iter()
        .zip(report.visits.iter())
        .enumerate()
    {
        assert_eq!(
            mv_p,
            legal.as_slice()[i],
            "policy_target move order mismatch at {i}"
        );
        assert_eq!(
            mv_v,
            legal.as_slice()[i],
            "visits move order mismatch at {i}"
        );
        assert_eq!(
            p.to_bits(),
            expected_policy_bits[i],
            "policy_target[{i}] diverges from the pre-Fase-7 reference"
        );
        assert_eq!(
            v, expected_visits[i],
            "visits[{i}] diverges from the pre-Fase-7 reference"
        );
    }
}

#[test]
fn search_gumbel_always_plays_a_legal_move() {
    let positions = [
        (Ruleset::kazakh(), Position::initial(&Ruleset::kazakh())),
        (Ruleset::kyrgyz(), Position::initial(&Ruleset::kyrgyz())),
        (Ruleset::kozdatu(), Position::initial(&Ruleset::kozdatu())),
        (
            Ruleset::bestemshi(),
            Position::initial(&Ruleset::bestemshi()),
        ),
    ];
    for (rs, pos) in positions {
        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(7));
        let report =
            searcher.search_gumbel(&pos, &rs, &[], Budget::nodes(64), &gumbel_opts(64, 16), 42);
        assert!(pos.legal_move_list(&rs).contains(report.best_move));
    }
}

#[test]
fn search_gumbel_is_deterministic_given_the_same_seed() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = gumbel_opts(64, 9);
    let mut a = MctsSearcher::for_gumbel(UniformRollout::new(1));
    let mut b = MctsSearcher::for_gumbel(UniformRollout::new(1));
    let report_a = a.search_gumbel(&pos, &rs, &[], Budget::nodes(64), &opts, 999);
    let report_b = b.search_gumbel(&pos, &rs, &[], Budget::nodes(64), &opts, 999);
    assert_eq!(report_a.best_move, report_b.best_move);
    assert_eq!(report_a.policy_target, report_b.policy_target);
}

#[test]
fn search_gumbel_policy_target_is_a_distribution_over_every_legal_move() {
    for rs in [Ruleset::kazakh(), Ruleset::bestemshi()] {
        let pos = Position::initial(&rs);
        let legal = pos.legal_move_list(&rs);
        let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(3));
        let report =
            searcher.search_gumbel(&pos, &rs, &[], Budget::nodes(64), &gumbel_opts(64, 4), 5);
        assert_eq!(report.policy_target.len(), legal.len());
        for &(mv, _) in &report.policy_target {
            assert!(legal.contains(mv));
        }
        let sum: f32 = report.policy_target.iter().map(|&(_, p)| p).sum();
        assert!(
            (sum - 1.0).abs() < 1e-4,
            "policy_target should sum to ~1.0, got {sum}"
        );
    }
}

#[test]
fn search_gumbel_matches_exhaustive_optimum_on_a_near_terminal_bestemshi_position_white_to_move() {
    // Same fixture as `matches_exhaustive_search_on_a_near_terminal_bestemshi_position`
    // above: 3 stones left in play, small enough for exhaustive minimax
    // to be instant and for the two legal moves to have genuinely
    // different values (independently cross-checked there).
    let rs = Ruleset::bestemshi();
    let mut pits = [0u8; 10];
    pits[0] = 1;
    pits[1] = 1;
    pits[9] = 1;
    let pos = Position::from_parts(&rs, &pits, [23, 24], [0, 0], Color::White, 10);
    let (exp_mv, exp_val) = exhaustive_best(&rs, &pos);

    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(1));
    let report = searcher.search_gumbel(
        &pos,
        &rs,
        &[],
        Budget::nodes(3000),
        &gumbel_opts(3000, 16),
        1,
    );

    if report.best_move != exp_mv {
        let mut child = pos;
        let _ = child.make_move(&rs, report.best_move);
        let got_val = -exhaustive_value(&rs, &child);
        assert!(
            (got_val - exp_val).abs() < 1e-4,
            "Gumbel move {report:?} disagrees in value with exhaustive optimum \
                 {exp_mv:?} ({exp_val}): got {got_val}"
        );
    }
}

#[test]
fn search_gumbel_matches_exhaustive_optimum_on_a_near_terminal_bestemshi_position_black_to_move() {
    // Mirror image of the fixture above, Black to move (same fixture as
    // `matches_exhaustive_search_on_a_near_terminal_bestemshi_position_black_to_move`).
    let rs = Ruleset::bestemshi();
    let mut pits = [0u8; 10];
    pits[4] = 1;
    pits[5] = 1;
    pits[6] = 1;
    let pos = Position::from_parts(&rs, &pits, [24, 23], [0, 0], Color::Black, 10);
    let (exp_mv, exp_val) = exhaustive_best(&rs, &pos);

    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(1));
    let report = searcher.search_gumbel(
        &pos,
        &rs,
        &[],
        Budget::nodes(3000),
        &gumbel_opts(3000, 16),
        1,
    );

    if report.best_move != exp_mv {
        let mut child = pos;
        let _ = child.make_move(&rs, report.best_move);
        let got_val = -exhaustive_value(&rs, &child);
        assert!(
            (got_val - exp_val).abs() < 1e-4,
            "Gumbel move {report:?} disagrees in value with exhaustive optimum \
                 {exp_mv:?} ({exp_val}): got {got_val}"
        );
    }
}

#[test]
fn search_gumbel_nodes_budget_caps_reported_nodes() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(1));
    let report = searcher.search_gumbel(&pos, &rs, &[], Budget::nodes(50), &gumbel_opts(200, 9), 1);
    assert!(report.nodes <= 50);
}

#[test]
#[should_panic(expected = "budget sets no limit")]
fn search_gumbel_rejects_an_unbounded_budget() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(1));
    let unbounded = Budget {
        time: None,
        nodes: None,
        depth: None,
    };
    let _ = searcher.search_gumbel(&pos, &rs, &[], unbounded, &gumbel_opts(64, 9), 1);
}

#[test]
fn search_gumbel_with_a_single_legal_move_does_not_panic() {
    // White has a single stone (pit 0), everywhere else on its own row
    // is empty, so `legal_move_list` has exactly one entry: `m` collapses
    // to 1, one phase, no halving needed (ADR 0016 addendum "Paso 4"
    // says this needs no special case, only a test).
    let rs = Ruleset::bestemshi();
    let mut pits = [0u8; 10];
    pits[0] = 1;
    pits[6] = 1;
    let pos = Position::from_parts(&rs, &pits, [24, 24], [0, 0], Color::White, 10);
    let legal = pos.legal_move_list(&rs);
    assert_eq!(legal.len(), 1);

    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(1));
    let report = searcher.search_gumbel(&pos, &rs, &[], Budget::nodes(64), &gumbel_opts(64, 16), 1);
    assert_eq!(report.best_move, legal.as_slice()[0]);
    assert_eq!(report.policy_target.len(), 1);
    assert!((report.policy_target[0].1 - 1.0).abs() < 1e-4);
}

#[test]
fn search_gumbel_with_a_single_legal_move_and_time_budget_returns_promptly() {
    // Regression test for Fase 6 Paso 2: with `m_initial < 2` (here,
    // `num_legal == 1`, a forced move — common in endgames, exactly
    // where the clock is tightest) and a time-only budget,
    // `run_gumbel_round` used to return instantly without simulating
    // anything, and the caller's own round loop would then just double
    // `round_n` and call it again forever, burning the whole `movetime`
    // spinning on zero work. A fixed move should instead win without
    // spending anywhere near the full budget below.
    let rs = Ruleset::bestemshi();
    let mut pits = [0u8; 10];
    pits[0] = 1;
    pits[6] = 1;
    let pos = Position::from_parts(&rs, &pits, [24, 24], [0, 0], Color::White, 10);
    let legal = pos.legal_move_list(&rs);
    assert_eq!(legal.len(), 1);

    const MOVETIME: Duration = Duration::from_secs(2);
    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(1));
    let start = Instant::now();
    let report = searcher.search_gumbel(
        &pos,
        &rs,
        &[],
        Budget::time(MOVETIME),
        &gumbel_opts(64, 16),
        1,
    );
    let elapsed = start.elapsed();
    assert_eq!(report.best_move, legal.as_slice()[0]);
    assert_eq!(report.nodes, 0, "a single candidate needs no simulation");
    assert!(
        elapsed < Duration::from_millis(200),
        "a forced move should return promptly instead of spinning for the whole \
             {MOVETIME:?} budget: took {elapsed:?}"
    );
}

#[test]
fn search_gumbel_policy_target_argmax_matches_exhaustive_optimum_with_four_root_candidates() {
    // Kazakh fixture with 4 legal root moves that each resolve the game
    // by themselves, in a single ply (matching
    // `docs/history/fase-5.md:59`'s requirement to check the *policy
    // target*, not just `best_move`, against the true optimum when
    // every legal move is a Gumbel candidate, while keeping the toy
    // exhaustive minimax below tractable: a fixture where some branches
    // stay non-terminal invites an unbounded, un-memoised search, which
    // was measured to explode past 10^8 nodes without finishing).
    //
    // White has 5 stones in each of pits 5, 6, 7 and 8; Black has 1, 3,
    // 5 and 7 stones (all odd) in pits 9, 10, 11 and 12 respectively.
    // Playing White's pit `5 + k` (k = 0..3) sows exactly far enough to
    // land its last stone on Black's pit `9 + k`, adding exactly one
    // stone there (independently cross-checked below) and capturing it
    // (odd + 1 = even). With `kazan_white = 80` and `win_threshold =
    // 82`, every one of the four captures (2, 4, 6, 8 stones) alone
    // pushes White over the threshold, so [`tk_core::Position::is_terminal`]
    // fires on White's own move regardless of anything else on the
    // board -- no continuation, no atsyrau sweep, no dependency on what
    // Black would have done. The four resulting margins (White's kazan
    // rises by a different amount each time, Black's stays fixed at 46)
    // are therefore strictly ordered, with pit 8's capture (+8) uniquely
    // best.
    let rs = Ruleset::kazakh();
    let mut pits = [0u8; 18];
    pits[5] = 5;
    pits[6] = 5;
    pits[7] = 5;
    pits[8] = 5;
    pits[9] = 1;
    pits[10] = 3;
    pits[11] = 5;
    pits[12] = 7;
    let pos = Position::from_parts(&rs, &pits, [80, 46], [0, 0], Color::White, 0);
    let legal = pos.legal_move_list(&rs);
    assert_eq!(legal.len(), 4, "fixture must offer exactly 4 legal moves");
    for &mv in legal.iter() {
        let mut child = pos;
        let _ = child.make_move(&rs, mv);
        assert!(
            child.is_terminal(&rs).is_some(),
            "every branch of this fixture must resolve in a single ply: {mv:?}"
        );
    }

    let (exp_mv, exp_val) = exhaustive_best(&rs, &pos);
    for &mv in legal.iter() {
        if mv == exp_mv {
            continue;
        }
        let mut child = pos;
        let _ = child.make_move(&rs, mv);
        let other_val = -exhaustive_value(&rs, &child);
        assert!(
            other_val < exp_val - 1e-4,
            "fixture must have a strictly unique optimum: {mv:?} ({other_val}) is not \
                 worse than {exp_mv:?} ({exp_val})"
        );
    }

    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(11));
    let report = searcher.search_gumbel(
        &pos,
        &rs,
        &[],
        Budget::nodes(20_000),
        &gumbel_opts(20_000, legal.len()),
        7,
    );

    let argmax = report
        .policy_target
        .iter()
        .copied()
        .fold((Move::NONE, f32::NEG_INFINITY), |best, (mv, p)| {
            if p > best.1 {
                (mv, p)
            } else {
                best
            }
        })
        .0;
    assert_eq!(
        argmax, exp_mv,
        "policy_target argmax {argmax:?} should match the exhaustive optimum {exp_mv:?}: \
             {:?}",
        report.policy_target
    );
}

#[test]
fn search_gumbel_with_m_below_the_legal_move_count_only_visits_the_sampled_candidates() {
    // Kazakh initial position, 9 legal root moves, m = 2: the Gumbel
    // top-k trick samples exactly 2 of the 9 as real candidates; the
    // other 7 are never forced through a simulation, so they must show
    // zero visits and, since `UniformRollout` gives every move the exact
    // same prior (hence the same logit), the exact same policy_target
    // value as each other (their completedQ falls back to v_root
    // uniformly, ADR 0016 addendum "Paso 4").
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let legal = pos.legal_move_list(&rs);
    assert_eq!(legal.len(), 9);

    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(4));
    let report =
        searcher.search_gumbel(&pos, &rs, &[], Budget::nodes(200), &gumbel_opts(200, 2), 3);
    assert_eq!(report.visits.len(), 9);

    let visited_count = report.visits.iter().filter(|&&(_, v)| v > 0).count();
    assert_eq!(
        visited_count, 2,
        "exactly m=2 root children should have been sampled: {:?}",
        report.visits
    );

    let unvisited_moves: Vec<Move> = report
        .visits
        .iter()
        .filter(|&&(_, v)| v == 0)
        .map(|&(mv, _)| mv)
        .collect();
    assert_eq!(unvisited_moves.len(), 7);
    let unvisited_probs: Vec<f32> = report
        .policy_target
        .iter()
        .filter(|&(mv, _)| unvisited_moves.contains(mv))
        .map(|&(_, p)| p)
        .collect();
    let first = unvisited_probs[0];
    for &p in &unvisited_probs {
        assert!(
            (p - first).abs() < 1e-6,
            "unvisited moves should share the same policy_target value: {unvisited_probs:?}"
        );
    }
}

#[test]
fn search_gumbel_nodes_budget_matches_the_exact_schedule_for_a_known_n_m_pair() {
    // N = 64, m = 4 on the kazakh opening position (9 legal moves, so
    // m_initial = 4): num_fases = ceil(log2(4)) = 2. Phase 0 spends
    // floor(64 / (2*4)) = 8 sims per candidate * 4 candidates = 32;
    // phase 1 (2 survivors) spends floor(64 / (2*2)) = 16 * 2 = 32.
    // Total = 64 exactly, with no early cutoff (a single round,
    // `Budget::nodes`).
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(2));
    let report = searcher.search_gumbel(&pos, &rs, &[], Budget::nodes(64), &gumbel_opts(64, 4), 9);
    assert_eq!(report.nodes, 64);
}

#[test]
fn search_gumbel_root_value_is_the_evaluators_own_value_not_a_visit_average() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let legal = pos.legal_move_list(&rs);
    let expected = UniformRollout::new(6).evaluate(&rs, &pos, &legal).value;

    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(6));
    let report =
        searcher.search_gumbel(&pos, &rs, &[], Budget::nodes(200), &gumbel_opts(200, 9), 1);
    assert!(
        (report.root_value - expected).abs() < 1e-6,
        "root_value {} should equal the root's own evaluated value {expected}, not a \
             visit-weighted average",
        report.root_value
    );
}

#[test]
fn search_gumbel_best_value_moves_with_the_search_budget_unlike_root_value() {
    // The fix this test guards: before it, `AzAgent`'s reported `Score`
    // came straight from `root_value`, which is fixed the moment the
    // root is expanded and never touched by any simulation -- the same
    // position at `movetime=20` and `movetime=2000` (115x the nodes)
    // reported the identical score. `root_value` must keep doing that
    // (it has its own test and its own real consumer, the tablebase
    // probe); `best_value` is the new field that must not.
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = gumbel_opts(4096, 9);

    let mut small = MctsSearcher::for_gumbel(UniformRollout::new(1));
    let small_report = small.search_gumbel(&pos, &rs, &[], Budget::nodes(8), &opts, 1);

    let mut large = MctsSearcher::for_gumbel(UniformRollout::new(1));
    let large_report = large.search_gumbel(&pos, &rs, &[], Budget::nodes(4096), &opts, 1);

    assert!(
        (small_report.root_value - large_report.root_value).abs() < 1e-6,
        "root_value must stay the evaluator's own root value regardless of the node \
             budget: {} at 8 nodes vs {} at 4096 nodes",
        small_report.root_value,
        large_report.root_value
    );
    assert!(
        (small_report.best_value - large_report.best_value).abs() > 1e-3,
        "best_value should be refined by real simulations and so differ between a search \
             given 8 nodes and one given 4096, got {} vs {}",
        small_report.best_value,
        large_report.best_value
    );
}

#[test]
fn search_gumbel_best_value_freezes_at_the_last_completed_round_not_a_later_one() {
    // Regression test for `GumbelReport::best_value`'s round-freezing
    // rule (ADR 0016 addendum "Paso 4 (corrección)", now covering this
    // field too via the same `GumbelSnapshot` tuple as `policy_target`
    // and `visits`): the value reported must come from the snapshot
    // taken at the end of the last *completed* round, not from the tree
    // after a later round that the clock cut short.
    //
    // Exercised directly against the private round machinery
    // `search_gumbel` itself composes (`MctsSearcher::run_gumbel_round`,
    // `gumbel_policy_snapshot`) with a deliberately backdated `Instant`
    // in place of a real `Budget::time` race: an `Instant` an hour in
    // the past against a 1 ms limit is never, on any machine or under
    // any load, going to fail to register as "cut", so which round gets
    // cut is fully deterministic here -- unlike racing the real wall
    // clock the way `search_gumbel_discards_a_clock_cut_rounds_simulations_from_policy_target_and_visits`
    // does for the same rule on `policy_target`/`visits`.
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let opts = gumbel_opts(8, 4);

    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(3));
    let mut nodes = vec![Node::new(pos, NO_PARENT, Move::NONE, 1.0, &rs)];
    let v_root = searcher.expand(&mut nodes, 0, &rs);
    let mut forest = Forest::from_expanded_root(&nodes);
    let num_legal = forest.num_children();

    let mut grng = Xorshift64::new(11);
    let gumbel_noise: Vec<f32> = (0..num_legal).map(|_| grng.gumbel()).collect();
    let logits: Vec<f32> = forest
        .subs
        .iter()
        .map(|sub| sub.nodes[0].prior.max(1e-9).ln())
        .collect();
    let m_initial = opts.m.min(num_legal).max(1);
    let mut order: Vec<usize> = (0..num_legal).collect();
    order.sort_by(|&a, &b| {
        (gumbel_noise[b] + logits[b])
            .partial_cmp(&(gumbel_noise[a] + logits[a]))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let num_fases: u32 = if m_initial <= 1 {
        1
    } else {
        (m_initial as f64).log2().ceil() as u32
    };
    let start = Instant::now();
    let mut total_simulated: u64 = 0;

    // Round 1: no time limit at all, so it always runs to completion.
    let outcome1 = searcher.run_gumbel_round(
        &mut forest,
        &rs,
        &gumbel_noise,
        &logits,
        &order,
        m_initial,
        num_fases,
        8,
        &opts,
        v_root,
        None,
        &AtomicBool::new(false),
        start,
        &mut total_simulated,
        None,
    );
    assert!(
        !outcome1.time_cut,
        "round 1 must complete for this test to mean anything"
    );
    let best_value_1 =
        gumbel_policy_snapshot(&forest, &logits, v_root, &opts, outcome1.best_idx).best_value;

    // Round 2: shares the same tree (rounds always do) but is forced to
    // be cut on its very first simulation by a backdated clock --
    // deterministic, not a race.
    let backdated = Instant::now() - Duration::from_secs(3600);
    let outcome2 = searcher.run_gumbel_round(
        &mut forest,
        &rs,
        &gumbel_noise,
        &logits,
        &order,
        m_initial,
        num_fases,
        16,
        &opts,
        v_root,
        Some(Duration::from_millis(1)),
        &AtomicBool::new(false),
        backdated,
        &mut total_simulated,
        None,
    );
    assert!(
        outcome2.time_cut,
        "round 2 must be cut for this test to exercise the discard path"
    );
    let best_value_2 =
        gumbel_policy_snapshot(&forest, &logits, v_root, &opts, outcome2.best_idx).best_value;

    // The two must actually differ: round 2 forced a few more
    // simulations through the tree before being cut. If it did not move
    // `best_value` at all, this test would pass even against the bug it
    // exists to catch (reading `best_value` from whatever the tree looks
    // like when the call returns, rather than from the frozen snapshot
    // of the last completed round).
    assert!(
        (best_value_1 - best_value_2).abs() > 1e-6,
        "round 2 must move best_value for this fixture, or this test does not exercise the \
             freeze rule at all: {best_value_1} vs {best_value_2}"
    );

    // What `search_gumbel`'s own loop does when a round's outcome has
    // `time_cut == true` and a previous round already completed is
    // `if outcome.time_cut && result.is_some() { break; }`: `best_value_2`
    // and the rest of its snapshot are simply never looked at again, and
    // the call reports `best_value_1` -- exactly the value captured
    // above, before round 2 ran at all.
}

/// Leaf values from a fixed verdict, "White is `white_value` ahead" whoever
/// is to move, so every unproven line looks alike to the search.
struct VerdictEval {
    white_value: f32,
}

impl LeafEvaluator for VerdictEval {
    fn evaluate(&mut self, _rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval {
        let uniform = 1.0 / legal.len().max(1) as f32;
        LeafEval {
            priors: legal.iter().map(|&mv| (mv, uniform)).collect(),
            value: if pos.side() == Color::White {
                self.white_value
            } else {
                -self.white_value
            },
        }
    }
}

fn puct_searcher(white_value: f32) -> MctsSearcher<VerdictEval> {
    MctsSearcher::new(
        VerdictEval { white_value },
        MctsOptions {
            selection: Selection::Puct {
                c_puct: 1.5,
                c_base: None,
            },
        },
    )
}

#[test]
fn a_proven_win_beats_any_estimate_in_both_searches() {
    // The reported bug: a win reached inside the tree was worth only its
    // stone margin, so lines rated higher by value or visits beat a move
    // that ends the game. `kazakh`, White to move, kazans 81-72: `Move(8)`
    // sows its one stone onto Black's first pit, makes it two and captures
    // them, 83 and the game by 11 stones (0.07); every other line is rated
    // +0.99 for White. Only the proof can pick `Move(8)`.
    let rs = Ruleset::kazakh();
    let pits = [1, 0, 0, 0, 1, 1, 2, 0, 1, 1, 0, 1, 0, 0, 0, 0, 0, 1];
    let pos = Position::from_parts(&rs, &pits, [81, 72], [0, 0], Color::White, 0);
    let win = Move::new(8);
    let mut after = pos;
    let _ = after.make_move(&rs, win);
    assert_eq!(
        after.is_terminal(&rs).map(|o| o.winner),
        Some(tk_core::Winner::White)
    );

    let report = puct_searcher(0.99).search(&pos, &rs, &[], Budget::nodes(2_000));
    let most_visited = report
        .visits
        .iter()
        .max_by_key(|&&(_, v)| v)
        .map(|&(mv, _)| mv);
    assert_ne!(
        most_visited,
        Some(win),
        "the fixture no longer needs the proof to pick the win: {report:?}"
    );
    assert_eq!(report.best_move, win, "{report:?}");
    assert_eq!(report.pv.first(), Some(&win), "{report:?}");

    // `m = 1` skips halving altogether and `m = 2` may never sample the
    // win: the root's own expansion proves it either way.
    let legal = pos.legal_move_list(&rs).len();
    for m in [legal, 2, 1] {
        let report = MctsSearcher::for_gumbel(VerdictEval { white_value: 0.99 }).search_gumbel(
            &pos,
            &rs,
            &[],
            Budget::nodes(2_000),
            &gumbel_opts(2_000, m),
            1,
        );
        assert_eq!(report.best_move, win, "m = {m}: {report:?}");
        assert_eq!(report.best_value, 1.0, "m = {m}: {report:?}");
    }
}

/// Depth-limited negamax straight over the rules and `Outcome::winner`,
/// with the distance conventions of [`Proof`]; `None` when a line it needs
/// runs past `depth`. When it answers, the answer is exact.
pub(super) fn reference_proof(rs: &Ruleset, pos: &Position, depth: u32) -> Option<Proof> {
    if let Some(outcome) = pos.is_terminal(rs) {
        let mover_is_white = pos.side() == Color::White;
        return Some(match outcome.winner {
            tk_core::Winner::Draw => Proof::Draw { distance: 0 },
            tk_core::Winner::White if mover_is_white => Proof::Win { distance: 0 },
            tk_core::Winner::Black if !mover_is_white => Proof::Win { distance: 0 },
            _ => Proof::Loss { distance: 0 },
        });
    }
    if depth == 0 {
        return None;
    }
    let (mut win, mut draw, mut loss, mut open) = (None::<u16>, None::<u16>, None::<u16>, false);
    for &mv in pos.legal_move_list(rs).iter() {
        let mut child = *pos;
        let _ = child.make_move(rs, mv);
        match reference_proof(rs, &child, depth - 1) {
            Some(Proof::Loss { distance: d }) => win = Some(win.map_or(d, |w| w.min(d))),
            Some(Proof::Draw { distance: d }) => draw = Some(draw.map_or(d, |w| w.min(d))),
            Some(Proof::Win { distance: d }) => loss = Some(loss.map_or(d, |w| w.max(d))),
            None => open = true,
        }
    }
    if let Some(d) = win {
        return Some(Proof::Win { distance: d + 1 });
    }
    if open {
        return None;
    }
    draw.map(|d| Proof::Draw { distance: d + 1 })
        .or(loss.map(|d| Proof::Loss { distance: d + 1 }))
}

/// Random `kazakh` endgames with a few stones left and both kazans near the
/// 81-81 draw, so that wins, losses and draws all turn up, each with the
/// exact proof [`reference_proof`] finds for it (positions it cannot solve
/// within depth 8 are skipped): the first `count` of one fixed sequence.
pub(super) fn small_endgames(rs: &Ruleset, count: usize) -> Vec<(Position, Proof)> {
    let mut rng = Xorshift64::new(0x5eed);
    let mut out = Vec::new();
    while out.len() < count {
        let rest = 1 + (rng.next_u64() % 6) as u8;
        let white = 81 - (rng.next_u64() % 5) as u8;
        let Some(black) = (162 - u16::from(white) - u16::from(rest))
            .try_into()
            .ok()
            .filter(|&b: &u8| b < 82)
        else {
            continue;
        };
        let mut pits = [0u8; 18];
        for _ in 0..rest {
            pits[(rng.next_u64() % 18) as usize] += 1;
        }
        let side = if rng.next_u64().is_multiple_of(2) {
            Color::White
        } else {
            Color::Black
        };
        let pos = Position::from_parts(rs, &pits, [white, black], [0, 0], side, 0);
        if pos.is_terminal(rs).is_some() {
            continue;
        }
        let Some(expected) = reference_proof(rs, &pos, 8) else {
            continue;
        };
        out.push((pos, expected));
    }
    out
}

#[test]
fn tree_proofs_match_a_reference_solver_on_small_endgames() {
    // Every position the reference solves must come out of the tree
    // identical, outcome and distance, once the tree has seen all of it.
    let rs = Ruleset::kazakh();
    let (mut wins, mut draws, mut losses) = (0, 0, 0);
    for (pos, expected) in small_endgames(&rs, 24) {
        let mut searcher = MctsSearcher::new(
            UniformRollout::new(1),
            MctsOptions {
                selection: Selection::Uct { c: 1.4 },
            },
        );
        let mut nodes = vec![Node::new(pos, NO_PARENT, Move::NONE, 1.0, &rs)];
        for _ in 0..20_000 {
            searcher.simulate(&mut nodes, &rs);
        }
        assert_eq!(nodes[0].proof, Some(expected), "{}", pos.to_tkfen(&rs));
        match expected {
            Proof::Win { .. } => wins += 1,
            Proof::Draw { .. } => draws += 1,
            Proof::Loss { .. } => losses += 1,
        }
    }
    assert!(
        wins > 0 && draws > 0 && losses > 0,
        "the sample must exercise every kind of proof: {wins} wins, {draws} draws, {losses} losses"
    );
}

/// Same endgames as
/// `tree_proofs_match_a_reference_solver_on_small_endgames`, but with a node
/// cap tight enough to bind well before 20,000 simulations would otherwise
/// build a full tree (roadmap 4.2, reviewer follow-up): a search that hits
/// the cap must never fabricate a wrong proof, and a node the cap left
/// unexpanded must never carry one at all -- `combine_children_proof` only
/// ever runs on a node that was just expanded or one of its ancestors, so an
/// unexpanded node's `proof` must stay exactly what `Node::new` set it to
/// (`None`, for every non-terminal position, capped or not).
#[test]
fn tree_proofs_stay_correct_with_a_tiny_node_cap() {
    let rs = Ruleset::kazakh();
    const TINY_CAP: usize = 300;
    for (pos, expected) in small_endgames(&rs, 24) {
        let mut searcher = MctsSearcher::new(
            UniformRollout::new(1),
            MctsOptions {
                selection: Selection::Uct { c: 1.4 },
            },
        )
        .with_node_cap_for_test(TINY_CAP);
        let mut nodes = vec![Node::new(pos, NO_PARENT, Move::NONE, 1.0, &rs)];
        for _ in 0..20_000 {
            searcher.simulate(&mut nodes, &rs);
        }
        assert!(
            nodes.len() <= TINY_CAP + tk_core::MAX_PITS_PER_SIDE,
            "arena grew to {} past its {TINY_CAP}-node cap",
            nodes.len()
        );
        if let Some(proof) = nodes[0].proof {
            assert_eq!(proof, expected, "{}", pos.to_tkfen(&rs));
        }
        for node in &nodes {
            if node.terminal.is_none() && !node.is_expanded() {
                assert!(
                    node.proof.is_none(),
                    "an unexpanded, non-terminal node (capped or not) must never carry a proof"
                );
            }
        }
    }
}

/// Roadmap 4.2, reviewer follow-up: the arena must stay within its node cap
/// not just across a single `search_gumbel` call but across a
/// `continue_gumbel_session` continuation too -- the case the review found
/// `Vec`'s own default growth (rather than the explicit, cap-clamped
/// `reserve_exact` `expand_within_cap` now does) could double past the cap
/// for, since a resumed session's arena keeps growing call after call
/// instead of starting from a freshly sized reservation.
#[test]
fn gumbel_session_stays_within_a_tiny_node_cap_across_a_continuation() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    const TINY_CAP: usize = 150;
    let mut searcher =
        MctsSearcher::for_gumbel(UniformRollout::new(1)).with_node_cap_for_test(TINY_CAP);
    let opts = gumbel_opts(64, 8);
    let (report, session) = searcher.search_gumbel_resumable(
        &pos,
        &rs,
        &[],
        Budget::nodes(500),
        &opts,
        1,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    assert!(pos.legal_move_list(&rs).contains(report.best_move));
    let session = session.expect("a non-terminal root always returns a session");
    assert!(
        session.forest.total_budget() <= TINY_CAP,
        "forest budget {} past its {TINY_CAP}-node cap after the first call",
        session.forest.total_budget()
    );
    assert!(session.node_count() <= session.forest.total_budget());

    let (report2, session2) = searcher.continue_gumbel_session(
        session,
        Budget::nodes(5_000),
        &AtomicBool::new(false),
        &mut |_| {},
    );
    assert!(pos.legal_move_list(&rs).contains(report2.best_move));
    assert!(
        session2.forest.total_budget() <= TINY_CAP,
        "forest budget {} past its {TINY_CAP}-node cap after continue_gumbel_session",
        session2.forest.total_budget()
    );
    assert!(session2.node_count() <= session2.forest.total_budget());
}

/// The forest's cap invariant (`docs/plans/single-game-threads.md` §2.2): a
/// tiny cap, well below what the search would otherwise grow to, never lets
/// `1 + Σ budget` (let alone the node count) pass it, in any phase of any
/// round, while simulations past the cap keep running and backing up to the
/// root.
#[test]
fn gumbel_forest_never_grows_past_its_node_cap_and_keeps_simulating() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    const TINY_CAP: usize = 40;
    let mut searcher =
        MctsSearcher::for_gumbel(UniformRollout::new(1)).with_node_cap_for_test(TINY_CAP);
    let (report, session) = searcher.search_gumbel_resumable(
        &pos,
        &rs,
        &[],
        Budget::nodes(4_000),
        &gumbel_opts(64, 8),
        1,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let session = session.expect("a non-terminal root always returns a session");
    let forest = &session.forest;
    assert!(
        forest.total_budget() <= TINY_CAP,
        "forest budget {} past its {TINY_CAP}-node cap",
        forest.total_budget()
    );
    assert!(forest.total_nodes() <= forest.total_budget());
    assert!(forest_is_consistent(forest));
    assert_eq!(
        u64::from(forest.root.visits),
        report.nodes,
        "every simulation, capped or not, backs up to the root"
    );
    assert_eq!(forest.children_visits(), report.nodes);
}

/// How much of the cap the forest uses once the cap binds, and whether the
/// candidate that wins gets its share of it: below roughly 90 % of the cap
/// the per-phase allowance must not bind, so a search several times larger
/// than the cap should end close to it, with the best move's sub-arena
/// holding about what its place in the halving schedule entitles it to.
fn assert_cap_is_well_used(
    forest: &Forest,
    best_move: Move,
    cap: usize,
    order_share: impl Fn(usize) -> f64,
) {
    assert!(
        forest.total_budget() <= cap,
        "budget {} past the cap {cap}",
        forest.total_budget()
    );
    assert!(
        forest.total_nodes() as f64 >= 0.85 * cap as f64,
        "the cap {cap} should be at least 85 % used: {} nodes",
        forest.total_nodes()
    );
    let best = (0..forest.num_children())
        .find(|&i| forest.child_move(i) == best_move)
        .expect("best_move is a root move");
    let share = order_share(best) * cap as f64;
    assert!(
        forest.subs[best].nodes.len() as f64 >= 0.75 * share,
        "best move's sub-arena holds {} nodes, its schedule share is {share:.0}",
        forest.subs[best].nodes.len()
    );
}

#[test]
fn gumbel_forest_uses_most_of_a_moderate_cap_and_after_reuse_too() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    const CAP: usize = 20_000;
    let opts = gumbel_opts(64, 8);
    let mut searcher = MctsSearcher::for_gumbel(HashEval).with_node_cap_for_test(CAP);

    // Each candidate's share of the cap by its place in the halving schedule;
    // looked up by root child, so the test recomputes the order the search used.
    let share_of = |forest: &Forest, seed: u64| {
        let n = forest.num_children();
        let mut grng = Xorshift64::new(seed);
        let noise: Vec<f32> = (0..n).map(|_| grng.gumbel()).collect();
        let logit = |i: usize| forest.child(i).prior.max(1e-9).ln();
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&a, &b| {
            (noise[b] + logit(b))
                .partial_cmp(&(noise[a] + logit(a)))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let weights = halving_weights(opts.m.min(n));
        let sum: f64 = weights.iter().sum();
        let mut share = vec![0.0; n];
        for (&cand, &w) in order.iter().zip(&weights) {
            share[cand] = w / sum;
        }
        move |i: usize| share[i]
    };

    let (report, session) = searcher.search_gumbel_resumable(
        &pos,
        &rs,
        &[],
        Budget::nodes(8_000),
        &opts,
        1,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let session = session.expect("session");
    assert_cap_is_well_used(
        &session.forest,
        report.best_move,
        CAP,
        share_of(&session.forest, 1),
    );

    // Depth-1 reuse: play the best move, search the position it reaches with
    // the old session as `previous`.
    let mut next = pos;
    let _ = next.make_move(&rs, report.best_move);
    let (report2, session2) = searcher.search_gumbel_resumable(
        &next,
        &rs,
        &[],
        Budget::nodes(8_000),
        &opts,
        2,
        Some(session),
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let session2 = session2.expect("session");
    assert!(report2.carried_visits > 0, "the tree must have been reused");
    assert_cap_is_well_used(
        &session2.forest,
        report2.best_move,
        CAP,
        share_of(&session2.forest, 2),
    );
}

/// ADR 0023 D4 across the forest: a node of a sub-arena sees the forest root
/// as a same-side ancestor of its children only through `outer`; without it
/// the same repeated key goes unnoticed.
#[test]
fn a_sub_arena_node_repeats_the_forest_roots_position_only_through_outer() {
    let rs = Ruleset::kazakh();
    // Four synthetic positions sharing one kazan sum (`is_repetition` only
    // compares keys and kazan sums): R the forest root (White to move), C its
    // child (Black), G a grandchild (White), H a great-grandchild (Black).
    // A child of H (White to move again) is the same side as R, three plies
    // above H: that is the shortest query R's key can answer from the
    // sub-arena below C.
    let pos_with = |pit: usize, side, ply| {
        let mut pits = [0u8; 18];
        pits[pit] = 9;
        Position::from_parts(&rs, &pits, [153, 0], [0, 0], side, ply)
    };
    let r_pos = pos_with(8, Color::White, 0);
    let c_pos = pos_with(0, Color::Black, 1);
    let g_pos = pos_with(1, Color::White, 2);
    let h_pos = pos_with(2, Color::Black, 3);

    let mut nodes = vec![Node::new(r_pos, NO_PARENT, Move::NONE, 1.0, &rs)];
    attach_child(&mut nodes, 0, Node::new(c_pos, 0, Move::new(0), 1.0, &rs));
    let mut forest = Forest::from_expanded_root(&nodes);
    let g = attach_child(
        &mut forest.subs[0].nodes,
        0,
        Node::new(g_pos, 0, Move::new(1), 1.0, &rs),
    );
    let h = attach_child(
        &mut forest.subs[0].nodes,
        g,
        Node::new(h_pos, g as u32, Move::new(2), 1.0, &rs),
    );
    let r_key = r_pos.zobrist();
    let r_sum = crate::repetition::kazan_sum(&r_pos);

    // A child of H that came back to R's position: found through `outer`.
    let with_outer = RepetitionAncestors::new(&forest.subs[0].nodes, h, Some(forest.outer()));
    assert!(with_outer.is_repetition(&[], r_key, r_sum));
    // Without `outer` the chain ends at the sub-arena's root (C, two plies
    // above G, never a same-side match for H's children).
    let without = RepetitionAncestors::new(&forest.subs[0].nodes, h, None);
    assert!(!without.is_repetition(&[], r_key, r_sum));
    // A child of G is the opposite side to R: R's key can never be its
    // repetition, `outer` or not.
    let from_g = RepetitionAncestors::new(&forest.subs[0].nodes, g, Some(forest.outer()));
    assert!(!from_g.is_repetition(&[], r_key, r_sum));
}

/// What the simulations back up to the forest root agrees with what the root
/// children hold: one visit each, and the negation of their values (the root
/// is the children's parent).
#[test]
fn gumbel_forest_root_statistics_match_its_children() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let mut searcher = MctsSearcher::for_gumbel(UniformRollout::new(5));
    let (report, session) = searcher.search_gumbel_resumable(
        &pos,
        &rs,
        &[],
        Budget::nodes(1_000),
        &gumbel_opts(64, 8),
        3,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let forest = &session.expect("session").forest;
    assert_eq!(u64::from(forest.root.visits), report.nodes);
    assert_eq!(forest.children_visits(), report.nodes);
    let from_children: f32 = forest.subs.iter().map(|s| -s.nodes[0].value_sum).sum();
    assert!(
        (forest.root.value_sum - from_children).abs() < 1e-2,
        "root value_sum {} vs the children's {from_children}",
        forest.root.value_sum
    );
    assert!(forest_is_consistent(forest));
}

#[test]
fn a_forced_win_three_plies_deep_is_proven_through_backpropagation() {
    // `kazakh`, White to move, kazans 80-75, no winning move on the spot:
    // after `Move(0)`, 3, 4 or 5 every Black reply leaves White a capture
    // to 82. The evaluator calls every unproven line lost for White, so the
    // root can only become a win through proofs climbing from those
    // terminals.
    let rs = Ruleset::kazakh();
    let pits = [1, 0, 0, 1, 1, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    let pos = Position::from_parts(&rs, &pits, [80, 75], [0, 0], Color::White, 0);
    let mut searcher = puct_searcher(-0.99);
    let mut nodes = vec![Node::new(pos, NO_PARENT, Move::NONE, 1.0, &rs)];
    for _ in 0..5_000 {
        searcher.simulate(&mut nodes, &rs);
    }
    assert_eq!(nodes[0].proof, Some(Proof::Win { distance: 3 }));
    let root_children = node_children(&nodes, 0);
    let i = fastest_proven_win(&nodes, &root_children).expect("the root is proven won");
    assert!([0, 3, 4, 5].map(Move::new).contains(&root_children[i].0));
}

#[test]
fn combine_children_proof_follows_the_mcts_solver_rules() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    let arena = |kids: &[Option<Proof>]| {
        let mut nodes = vec![Node::new(pos, NO_PARENT, Move::NONE, 1.0, &rs)];
        for (i, &proof) in kids.iter().enumerate() {
            let mut child = Node::new(pos, 0, Move::new(i as u8), 1.0, &rs);
            child.proof = proof;
            attach_child(&mut nodes, 0, child);
        }
        nodes
    };
    let win = |distance| Some(Proof::Win { distance });
    let draw = |distance| Some(Proof::Draw { distance });
    let loss = |distance| Some(Proof::Loss { distance });

    // One child lost for the opponent is enough, open siblings or not, and
    // the fastest such child sets the distance.
    let nodes = arena(&[None, loss(3), win(0), loss(1)]);
    assert_eq!(combine_children_proof(&nodes, 0), win(2));
    assert_eq!(
        fastest_proven_win(&nodes, &node_children(&nodes, 0)),
        Some(3)
    );
    // Without one, a single open child keeps the node open.
    assert_eq!(
        combine_children_proof(&arena(&[win(1), draw(0), None]), 0),
        None
    );
    // All children proven: a draw beats losing, the fastest draw counts.
    assert_eq!(
        combine_children_proof(&arena(&[win(1), draw(4), draw(2)]), 0),
        draw(3)
    );
    // All children won by the opponent: lost, at the longest defence.
    assert_eq!(
        combine_children_proof(&arena(&[win(1), win(5)]), 0),
        loss(6)
    );
    // Equal distances go to the earliest move.
    let nodes = arena(&[loss(2), loss(2)]);
    assert_eq!(
        fastest_proven_win(&nodes, &node_children(&nodes, 0)),
        Some(0)
    );
    // A node without children proves nothing.
    assert_eq!(combine_children_proof(&arena(&[]), 0), None);
}

/// Regression guard for roadmap 4.2 (`docs/roadmap.md`): [`Node`] shrank from
/// 232 bytes (a per-node, heap-free `Children` of `[(Move, usize); 9]` plus a
/// length byte) to a compact `first_child`/`num_children`/`mv_from_parent`
/// representation. Pinned to an exact constant, not just an upper bound, so
/// any regression back towards the old size is caught immediately rather
/// than silently eaten by "still under some loose limit".
#[test]
fn node_size_is_pinned() {
    assert_eq!(
        std::mem::size_of::<Node>(),
        72,
        "Node's size changed -- update this constant deliberately (and re-check \
         NODE_CAPACITY_CAP's derived value) if the change is intentional"
    );
}

/// Roadmap 4.2's memory policy: once the arena has reached its node cap, a
/// search stops *expanding* new leaves (no new [`Node`]s ever get pushed past
/// the cap) but keeps *simulating* -- a leaf beyond the cap is evaluated and
/// backpropagated exactly like one whose evaluation is still pending, so the
/// root's own visit statistics keep improving instead of the search
/// stalling. A tiny cap (`with_node_cap_for_test`), well below what even a
/// short search would otherwise reach, exercises this deterministically
/// without needing an actual 1 GiB arena.
#[test]
fn search_never_grows_the_arena_past_its_node_cap() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    // Small enough that plain UCT, given thousands of simulations, would
    // build a far larger tree without the cap; large enough to hold the
    // root plus a handful of expansions (kazakh has up to 9 legal moves).
    const TINY_CAP: usize = 40;
    let mut searcher = MctsSearcher::new(
        UniformRollout::new(1),
        MctsOptions {
            selection: Selection::Uct {
                c: std::f32::consts::SQRT_2,
            },
        },
    )
    .with_node_cap_for_test(TINY_CAP);

    let mut nodes = vec![Node::new(pos, NO_PARENT, Move::NONE, 1.0, &rs)];
    let mut max_len_seen = 0usize;
    for _ in 0..5_000 {
        searcher.simulate(&mut nodes, &rs);
        max_len_seen = max_len_seen.max(nodes.len());
        assert!(
            nodes.len() <= TINY_CAP,
            "arena grew to {} nodes, past its {TINY_CAP}-node cap",
            nodes.len()
        );
    }

    assert!(
        max_len_seen + tk_core::MAX_PITS_PER_SIDE > TINY_CAP,
        "the arena should fill up close to its cap of {TINY_CAP} (within one \
         more expansion's worth of children), not stop far short: reached \
         {max_len_seen}"
    );
    assert!(
        nodes[0].visits as usize > TINY_CAP,
        "root visits ({}) should keep growing well past the node cap ({TINY_CAP}), \
         proving simulations past the cap still backpropagate instead of the \
         search stalling once it can no longer expand",
        nodes[0].visits
    );
    let root_children = node_children(&nodes, 0);
    let best = root_children
        .iter()
        .max_by_key(|&&(_, child)| nodes[child].visits)
        .expect("root must have at least one child");
    assert!(pos.legal_move_list(&rs).contains(best.0));
}

// --------------------------------------------------------- ADR 0023

/// A root with exactly two legal moves: pit 0 (6 stones) and pit 2 (1
/// stone), both of which sow entirely within White's own row (no capture on
/// either). Black owns a tuzdik at pit 6 (1-based, absolute index 5) of
/// White's row, and starts one stone short of the win threshold (81 of 82):
/// pit 0's sow passes through that tuzdik pit on its way, so playing it
/// hands Black the one stone it needs and ends the game there and then
/// (`Termination::Threshold`) -- a real, rules-engine proof that the
/// resulting position is `Proof::Win` for Black, independent of any
/// repetition heuristic. Playing pit 2 instead reaches an ordinary,
/// non-terminal position.
pub(super) fn repetition_solver_fixture(rs: &Ruleset) -> Position {
    let mut pits = [0u8; 18];
    pits[0] = 6;
    pits[2] = 1;
    for p in &mut pits[9..18] {
        *p = 8;
    }
    pits[9] = 10; // 8 * 8 + 10 = 74, conserving the total with the kazans below.
                  // `tuzdik = [0, 6]`: White has none, Black's sits at pit 6 (1-based) of
                  // White's row -- absolute index 5, which pit 0's sow passes through.
    let pos = Position::from_parts(rs, &pits, [0, 81], [0, 6], Color::White, 0);
    debug_assert_eq!(
        pos.legal_move_list(rs).len(),
        2,
        "the fixture must have exactly two legal moves"
    );
    pos
}

/// The key of the position reached by playing pit 2 from
/// [`repetition_solver_fixture`]: an ordinary, non-terminal position that
/// this test's `history` claims already occurred.
pub(super) fn repetition_solver_child_key(rs: &Ruleset, root: &Position) -> u64 {
    let mut child = *root;
    child.make_move(rs, Move::new(2));
    child.zobrist()
}

#[test]
fn a_repetition_child_is_never_proven_and_blocks_a_proven_loss_of_its_parent() {
    let rs = Ruleset::kazakh();
    let root_pos = repetition_solver_fixture(&rs);
    let repeated_key = repetition_solver_child_key(&rs, &root_pos);

    let mut searcher = MctsSearcher::new(
        UniformRollout::new(1),
        MctsOptions {
            selection: Selection::Uct {
                c: std::f32::consts::SQRT_2,
            },
        },
    );
    searcher.set_history(&[repeated_key], true);

    let mut nodes = vec![Node::new(root_pos, NO_PARENT, Move::NONE, 1.0, &rs)];
    searcher.expand(&mut nodes, 0, &rs);
    assert_eq!(nodes.len(), 3, "the root has exactly two legal moves");

    let (win_child, rep_child) = if nodes[1].pos.zobrist() == repeated_key {
        (2, 1)
    } else {
        (1, 2)
    };
    assert_eq!(
        nodes[win_child].proof,
        Some(Proof::Win { distance: 0 }),
        "pit 0 hands Black the win outright: a real, rules-engine proof"
    );
    assert_eq!(
        nodes[rep_child].terminal,
        Some(0),
        "the repeated key must be treated as a draw leaf"
    );
    assert_eq!(
        nodes[rep_child].proof, None,
        "a repetition leaf must never be proven"
    );
    assert_eq!(
        nodes[0].proof, None,
        "one real proven win for the opponent must not alone prove the root \
         lost while its other child (the repetition leaf) stays open"
    );

    // Many more simulations must never expand the repetition leaf (it stays
    // a leaf forever, `Node`'s own doc comment on `terminal`/`is_expanded`)
    // and must never let the root resolve to a false proven loss through it.
    for _ in 0..500 {
        searcher.simulate(&mut nodes, &rs);
    }
    assert!(
        !nodes[rep_child].is_expanded(),
        "a repetition leaf must never expand, however many times it is visited"
    );
    assert_eq!(nodes[rep_child].proof, None);
    assert_ne!(
        nodes[0].proof,
        Some(Proof::Loss { distance: 1 }),
        "the root must never be proven lost through an unproven repetition child"
    );
}

#[test]
fn repetition_draw_false_leaves_the_child_an_ordinary_unproven_leaf() {
    let mut rs = Ruleset::kazakh();
    rs.repetition_draw = false;
    let root_pos = repetition_solver_fixture(&rs);
    let repeated_key = repetition_solver_child_key(&rs, &root_pos);

    let mut searcher = MctsSearcher::new(
        UniformRollout::new(1),
        MctsOptions {
            selection: Selection::Uct {
                c: std::f32::consts::SQRT_2,
            },
        },
    );
    searcher.set_history(&[repeated_key], false);

    let mut nodes = vec![Node::new(root_pos, NO_PARENT, Move::NONE, 1.0, &rs)];
    searcher.expand(&mut nodes, 0, &rs);

    let (_, rep_child) = if nodes[1].pos.zobrist() == repeated_key {
        (2, 1)
    } else {
        (1, 2)
    };
    assert_eq!(
        nodes[rep_child].terminal, None,
        "with repetition_draw = false the same position is an ordinary, \
         non-terminal leaf, exactly as before ADR 0023"
    );
}

// ------------------------------------------- ADR 0023: in-tree repetitions

/// Length in plies of the shortest real cycle found: no capture-free cycle
/// of 4 or 6 plies exists with up to nine stones on the board, nor of 8
/// plies with up to seven ([`no_short_capture_free_cycles_exist_with_few_stones`],
/// an `#[ignore]`d exhaustive enumeration, 2026-10-06). Two stones, one per
/// row, walking one pit per ply, come back to the same board with the same
/// side to move after 9 moves each.
const FORCED_CYCLE_PLIES: usize = 18;

/// Black to move with a single stone at the 2nd pit of its row and another at
/// the last one, kazans 81-79 (no capture is ever possible, no kazan ever
/// changes). Black's two moves are: the 2nd-pit stone one pit forward, which
/// leaves White without stones and ends the game on the spot (a real
/// terminal), or the last-pit stone into White's row, which enters a
/// [`FORCED_CYCLE_PLIES`]-ply forced cycle: from there on every position has
/// exactly one non-terminal move. The cycle's entry `A` is therefore a
/// non-root position: `A -> ... -> A` closes after [`FORCED_CYCLE_PLIES`]
/// plies, `A`'s repetition sits that many plies below it and the root is
/// never part of it.
fn forced_cycle_root(rs: &Ruleset) -> Position {
    let mut pits = [0u8; 18];
    pits[10] = 1;
    pits[17] = 1;
    Position::from_parts(rs, &pits, [81, 79], [0, 0], Color::Black, 0)
}

/// The only non-terminal reply from a position of the forced cycle (or from
/// [`forced_cycle_root`]).
fn forced_cycle_step(rs: &Ruleset, pos: &Position) -> (Move, Position) {
    let legal = pos.legal_move_list(rs);
    let mut steps = legal.iter().filter_map(|&mv| {
        let mut next = *pos;
        let _ = next.make_move(rs, mv);
        next.is_terminal(rs).is_none().then_some((mv, next))
    });
    let step = steps.next().expect("a non-terminal reply");
    assert!(steps.next().is_none(), "the cycle's replies are forced");
    step
}

/// Hand-built chain `root -> a1 -> ... -> a18` of the forced cycle, one real
/// move per link, plus the repeated position: the one a child of `a18` would
/// have, which is `a1` again. Returns `(arena, a1_index, a18_index)`.
fn forced_cycle_chain(rs: &Ruleset) -> (Vec<Node>, usize, usize) {
    let mut pos = forced_cycle_root(rs);
    let mut nodes = vec![Node::new(pos, NO_PARENT, Move::NONE, 1.0, rs)];
    for ply in 0..=FORCED_CYCLE_PLIES {
        let (mv, next) = forced_cycle_step(rs, &pos);
        if ply < FORCED_CYCLE_PLIES {
            let parent = nodes.len() - 1;
            attach_child(
                &mut nodes,
                parent,
                Node::new(next, parent as u32, mv, 1.0, rs),
            );
        } else {
            assert_eq!(
                next.zobrist(),
                nodes[1].pos.zobrist(),
                "the cycle must close on its entry position after {FORCED_CYCLE_PLIES} plies"
            );
        }
        pos = next;
    }
    let last = nodes.len() - 1;
    (nodes, 1, last)
}

/// ADR 0023 D4 on a hand-built arena of real positions: a child of `a18`
/// recreating `a1` (17 plies above `a18`, odd distance, the child's own side)
/// is a repetition; an ancestor of the other side never is; and a capture in
/// between (a different kazan sum) stops the walk.
#[test]
fn a_repetition_deep_in_a_hand_built_chain_is_found_at_odd_distance() {
    let rs = Ruleset::kazakh();
    let (nodes, a1, a18) = forced_cycle_chain(&rs);
    let sum = crate::repetition::kazan_sum(&nodes[0].pos);
    let key = |i: usize| nodes[i].pos.zobrist();

    let ancestors = RepetitionAncestors::new(&nodes, a18, None);
    assert!(
        ancestors.is_repetition(&[], key(a1), sum),
        "a1's position is 17 plies above a18, so the same side as a18's children"
    );
    // The same query one level up (a17's children sit 16 plies below a1: the
    // other side to move) must not find a1...
    assert!(!RepetitionAncestors::new(&nodes, a18 - 1, None).is_repetition(&[], key(a1), sum));
    // ...and a18's even-distance ancestors, the child's opposite side (a18
    // itself is one ply above the child), never match, while its odd-distance
    // ones (two, four ... plies above the child) are the same side.
    for opposite in [a18, a18 - 2, a18 - 4, a1 + 1] {
        assert!(
            !ancestors.is_repetition(&[], key(opposite), sum),
            "node {opposite} is the other side to move than a18's children"
        );
    }
    for same_side in [a18 - 1, a18 - 3, a1 + 2] {
        assert!(
            ancestors.is_repetition(&[], key(same_side), sum),
            "node {same_side} is the same side to move as a18's children"
        );
    }
    // The root is the other side as well (18 plies above a18, an even
    // distance: its own children are the odd ones).
    assert!(!ancestors.is_repetition(&[], key(0), sum));
    // A capture between the repeated position and the child: a different
    // kazan sum stops the walk before it reaches a1.
    assert!(!ancestors.is_repetition(&[], key(a1), sum + 2));
}

/// The kazan-sum stop of [`RepetitionAncestors::is_repetition`]: the nearest
/// same-side ancestor already sits after a capture, so a farther one with the
/// queried key is unreachable.
#[test]
fn a_capture_between_ancestors_stops_the_repetition_walk() {
    let rs = Ruleset::kazakh();
    // Five synthetic positions n0..n4 (`is_repetition` only compares keys
    // and kazan sums); n0..n2 at kazan sum 153, n3..n4 after a capture at
    // 155. Expanding n4: its odd-distance ancestors are n3 (sum 155) and n1
    // (sum 153).
    let pos_with = |pit: usize, sum: u8, side: Color| {
        let mut pits = [0u8; 18];
        pits[pit] = 162 - sum;
        Position::from_parts(&rs, &pits, [sum, 0], [0, 0], side, 0)
    };
    let line = [
        pos_with(8, 153, Color::White),
        pos_with(0, 153, Color::Black),
        pos_with(1, 153, Color::White),
        pos_with(2, 155, Color::Black),
        pos_with(3, 155, Color::White),
    ];
    let mut nodes = vec![Node::new(line[0], NO_PARENT, Move::NONE, 1.0, &rs)];
    for (i, p) in line.iter().enumerate().skip(1) {
        attach_child(
            &mut nodes,
            i - 1,
            Node::new(*p, (i - 1) as u32, Move::new(0), 1.0, &rs),
        );
    }
    let ancestors = RepetitionAncestors::new(&nodes, 4, None);
    let n1_key = line[1].zobrist();
    let n3_key = line[3].zobrist();
    // n3 (distance 1) is the nearest same-side-as-the-child entry, at the
    // child's own kazan sum: a plain match.
    assert!(ancestors.is_repetition(&[], n3_key, 155));
    // n1 holds the queried key but sits behind the capture: stopped.
    assert!(!ancestors.is_repetition(&[], n1_key, 155));
    assert!(!ancestors.is_repetition(&[], n1_key, 153));
}

/// The `root_sum` guard on the hand-off into `history`: every same-side
/// ancestor of the expanded node shares the child's kazan sum, but the root
/// itself sits behind a capture (at even distance, so it is not in the chain
/// and only `root_sum` can tell), so `history` (all at the root's sum) must
/// not be consulted.
#[test]
fn the_roots_kazan_sum_guards_the_hand_off_into_history() {
    let rs = Ruleset::kazakh();
    let pos_with = |pit: usize, sum: u8, side: Color| {
        let mut pits = [0u8; 18];
        pits[pit] = 162 - sum;
        Position::from_parts(&rs, &pits, [sum, 0], [0, 0], side, 0)
    };
    let arena = |sums: [u8; 5]| {
        let line: Vec<Position> = sums
            .iter()
            .enumerate()
            .map(|(i, &sum)| {
                let side = if i % 2 == 0 {
                    Color::White
                } else {
                    Color::Black
                };
                pos_with(i, sum, side)
            })
            .collect();
        let mut nodes = vec![Node::new(line[0], NO_PARENT, Move::NONE, 1.0, &rs)];
        for (i, p) in line.iter().enumerate().skip(1) {
            attach_child(
                &mut nodes,
                i - 1,
                Node::new(*p, (i - 1) as u32, Move::new(0), 1.0, &rs),
            );
        }
        nodes
    };
    // Expanding n4: the chain is [n3, n1], both at 155; only the root n0
    // (distance 4) is at 153. `history` belongs to the root's sum, so a key
    // there cannot recur at the child's 155.
    let behind_a_capture = RepetitionAncestors::new(&arena([153, 155, 155, 155, 155]), 4, None);
    assert!(!behind_a_capture.is_repetition(&[777], 777, 155));
    // Control: the same arena at one sum throughout does hand off to `history`.
    let one_sum = RepetitionAncestors::new(&arena([155; 5]), 4, None);
    assert!(one_sum.is_repetition(&[777], 777, 155));
    assert!(!one_sum.is_repetition(&[778], 777, 155));
}

/// Deepest level (root = 0) of a plain arena.
fn arena_depth(nodes: &[Node]) -> usize {
    (0..nodes.len())
        .map(|mut i| {
            let mut d = 0;
            while nodes[i].parent != NO_PARENT {
                i = nodes[i].parent as usize;
                d += 1;
            }
            d
        })
        .max()
        .unwrap_or(0)
}

/// ADR 0023 addendum (2026-10-06), in-tree repetitions: through the plain search, the
/// repeated position at the end of the forced cycle (a non-root ancestor 17
/// plies above, so only the odd-distance chain finds it) becomes a draw leaf
/// that is never expanded, however many simulations are left to spend.
#[test]
fn plain_search_stops_the_tree_at_a_repetition_deep_inside_it() {
    let rs = Ruleset::kazakh();
    let root = forced_cycle_root(&rs);
    // Arena level of the repeated child: root 0, a1 = 1, ..., a18 = 18, the
    // repetition of a1 = 19.
    let repeated_level = FORCED_CYCLE_PLIES + 1;
    let a1_key = forced_cycle_step(&rs, &root).1.zobrist();
    let mut searcher = puct_searcher(0.0);
    searcher.set_history(&[], true);
    let mut nodes = vec![Node::new(root, NO_PARENT, Move::NONE, 1.0, &rs)];
    for _ in 0..400 {
        searcher.simulate(&mut nodes, &rs);
    }
    assert_eq!(
        arena_depth(&nodes),
        repeated_level,
        "the tree must stop at the repetition"
    );
    let leaf = nodes
        .iter()
        .find(|n| n.pos.zobrist() == a1_key && n.parent != 0)
        .expect("a1's position must reappear as the repetition leaf");
    assert_eq!(leaf.terminal, Some(0), "a repetition is a draw leaf");
    assert_eq!(leaf.proof, None, "a repetition leaf is never proven");
    assert!(!leaf.is_expanded());

    // The same search through the public entry point agrees on the depth.
    let mut searcher = puct_searcher(0.0);
    let report = searcher.search(&root, &rs, &[], Budget::nodes(400));
    assert_eq!(usize::from(report.depth), repeated_level);

    // Control: with the rule off the cycle is just a long line, the tree
    // keeps growing past that level.
    let mut off = rs;
    off.repetition_draw = false;
    let mut searcher = puct_searcher(0.0);
    let report = searcher.search(&root, &off, &[], Budget::nodes(400));
    assert!(
        usize::from(report.depth) > repeated_level + 20,
        "without the rule the line must run on (depth {})",
        report.depth
    );
}

/// The same property through `search_gumbel`: the repeated position is deep
/// inside the root child's sub-arena, never expanded and never proven.
#[test]
fn gumbel_search_stops_the_tree_at_a_repetition_deep_inside_it() {
    let rs = Ruleset::kazakh();
    let root = forced_cycle_root(&rs);
    let run = |rs: &Ruleset| {
        let mut searcher = MctsSearcher::for_gumbel(VerdictEval { white_value: 0.0 });
        let (_, session) = searcher.search_gumbel_resumable(
            &root,
            rs,
            &[],
            Budget::nodes(400),
            &gumbel_opts(400, 2),
            7,
            None,
            &AtomicBool::new(false),
            &mut |_| {},
        );
        session.expect("a session").forest
    };

    let forest = run(&rs);
    // The sub-arena of the cycle's entry holds the chain (its local root is
    // a1, level 0; the repetition of a1 is its level 18).
    let sub = forest
        .subs
        .iter()
        .map(|s| &s.nodes)
        .max_by_key(|nodes| nodes.len())
        .expect("a sub-arena");
    assert_eq!(arena_depth(sub), FORCED_CYCLE_PLIES);
    let leaf = sub
        .iter()
        .find(|n| n.parent != NO_PARENT && n.pos.zobrist() == sub[0].pos.zobrist())
        .expect("the cycle entry's position must reappear as the repetition leaf");
    assert_eq!(leaf.terminal, Some(0), "a repetition is a draw leaf");
    assert_eq!(leaf.proof, None, "a repetition leaf is never proven");
    assert!(!leaf.is_expanded());

    let mut off = rs;
    off.repetition_draw = false;
    let forest = run(&off);
    let depth = forest
        .subs
        .iter()
        .map(|s| arena_depth(&s.nodes))
        .max()
        .unwrap_or(0);
    assert!(
        depth > FORCED_CYCLE_PLIES + 20,
        "without the rule the line must run on (depth {depth})"
    );
}

/// Whether some capture-free cycle of exactly `len` plies passes through
/// `root`, found by depth-first search over every legal move.
fn has_capture_free_cycle(rs: &Ruleset, root: &Position, len: u32) -> bool {
    fn sum(p: &Position) -> u16 {
        crate::repetition::kazan_sum(p)
    }
    fn dfs(rs: &Ruleset, root: &Position, p: &Position, depth: u32, len: u32) -> bool {
        if depth == len {
            return p.zobrist() == root.zobrist();
        }
        if depth > 0 && p.zobrist() == root.zobrist() {
            return false;
        }
        let legal = p.legal_move_list(rs);
        legal.iter().any(|&mv| {
            let mut next = *p;
            let _ = next.make_move(rs, mv);
            sum(&next) == sum(root) && dfs(rs, root, &next, depth + 1, len)
        })
    }
    dfs(rs, root, root, 0, len)
}

/// Every way to put exactly `left` stones on `pits[i..]`.
fn spread_stones(i: usize, left: u32, pits: &mut [u8; 18], visit: &mut dyn FnMut(&[u8; 18])) {
    if i == 18 {
        if left == 0 {
            visit(pits);
        }
        return;
    }
    for count in 0..=left {
        pits[i] = count as u8;
        spread_stones(i + 1, left - count, pits, visit);
    }
    pits[i] = 0;
}

/// The enumeration behind [`FORCED_CYCLE_PLIES`] (2026-10-06): for every
/// position of the kazakh rule set with `S` stones on the board (the rest
/// split evenly between the kazans, no tuzdik) and either side to move, no
/// capture-free cycle of 4 or 6 plies exists for `S <= 9`, nor of 8 plies for
/// `S <= 7`. Slow (about 8 minutes in release): run it with
/// `cargo test --release -p tk-search -- --ignored no_short_capture_free_cycles`.
#[test]
#[ignore = "exhaustive enumeration, about 8 minutes in release"]
fn no_short_capture_free_cycles_exist_with_few_stones() {
    let rs = Ruleset::kazakh();
    for (len, max_stones) in [(4u32, 9u32), (6, 9), (8, 7)] {
        for stones in 2..=max_stones {
            let rest = 162 - stones;
            let kazans = [(rest / 2) as u8, (rest - rest / 2) as u8];
            spread_stones(0, stones, &mut [0u8; 18], &mut |pits| {
                for side in [Color::White, Color::Black] {
                    let pos = Position::from_parts(&rs, pits, kazans, [0, 0], side, 0);
                    if pos.is_terminal(&rs).is_none() {
                        assert!(
                            !has_capture_free_cycle(&rs, &pos, len),
                            "a {len}-ply cycle with {stones} stones: {pits:?} {side:?}"
                        );
                    }
                }
            });
        }
    }
}
