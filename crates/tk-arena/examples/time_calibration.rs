//! Data-collection harness for the clock-budget "plies remaining" estimator
//! (ADR 0017 D5, `docs/history/fase-6.md` §"Step 2").
//!
//! Plays games with `greedy-eval` (fast, deterministic, ignores its budget
//! entirely so this runs in milliseconds per game) across random openings,
//! and for every ply reached during the game records
//! `(stones_on_board, plies_remaining_from_here)`. The printed table,
//! bucketed by stones on board, is the evidence pasted into the doc comment
//! of `tk_clock::clock_budget` and into this task's final report.
//!
//! ```text
//! cargo run -p tk-arena --release --example time_calibration -- kazakh 400
//! ```
use std::collections::BTreeMap;

use tk_agents::{build, AgentSpec};
use tk_arena::openings::random_openings;
use tk_core::{Budget, Color, Position, Ruleset};

fn main() {
    let mut args = std::env::args().skip(1);
    let ruleset_name = args.next().unwrap_or_else(|| "kazakh".to_string());
    let games: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(400);

    let rs = Ruleset::by_name(&ruleset_name).expect("known ruleset name");
    let spec = AgentSpec::parse("greedy-eval").expect("valid agent spec");

    let openings = random_openings(&rs, 4, games, 12345);

    // Bucketed by `stones_on_board / 10 * 10` -> remaining plies observed.
    let mut buckets: BTreeMap<u16, Vec<u32>> = BTreeMap::new();

    for (i, opening) in openings.iter().enumerate() {
        let mut white = build(&spec, i as u64 * 2).expect("agent builds");
        let mut black = build(&spec, i as u64 * 2 + 1).expect("agent builds");
        white.new_game(&rs);
        black.new_game(&rs);

        let mut pos = Position::initial(&rs);
        for &m in opening {
            pos.make_move(&rs, m);
        }

        let mut history: Vec<u16> = Vec::new();
        loop {
            if pos.is_terminal(&rs).is_some() {
                break;
            }
            history.push(pos.stones_on_board(&rs));
            let mover = pos.side();
            let agent = if mover == Color::White {
                &mut white
            } else {
                &mut black
            };
            let report = agent.choose(&pos, &[], Budget::depth(1));
            pos.make_move(&rs, report.best_move);
        }

        // `clock_budget` needs moves remaining *for the side to move*, not
        // total plies for both sides: colors strictly alternate, so that is
        // `ceil((total_plies_left) / 2)`.
        let total = history.len();
        for (idx, stones) in history.into_iter().enumerate() {
            let plies_left = total - idx;
            let moves_left_for_mover = plies_left.div_ceil(2) as u32;
            let bucket = (stones / 10) * 10;
            buckets
                .entry(bucket)
                .or_default()
                .push(moves_left_for_mover);
        }
    }

    println!("stones_bucket\tsamples\tmean_remaining\tmedian_remaining\tp90_remaining");
    for (bucket, mut remainings) in buckets {
        remainings.sort_unstable();
        let n = remainings.len();
        let mean = remainings.iter().sum::<u32>() as f64 / n as f64;
        let median = remainings[n / 2];
        let p90 = remainings[(n * 9 / 10).min(n - 1)];
        println!("{bucket}\t{n}\t{mean:.1}\t{median}\t{p90}");
    }
}
