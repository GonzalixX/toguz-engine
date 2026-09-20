//! The arena's referee: plays one game between two [`Agent`]s, enforcing a
//! time control and adjudicating faults (ADR 0010 §Árbitro).

use std::panic::{self, AssertUnwindSafe};
use std::time::{Duration, Instant};

use tk_clock::{clock_budget, clock_budget_trivial};
pub use tk_clock::{ClockManager, TimeControl};
use tk_core::{Agent, Budget, Color, Game, IllegalMoveError, Move, Ruleset, Winner};

use crate::stats::GamePoints;

/// Why a game ended by forfeit rather than by the rules engine's own
/// [`tk_core::Position::is_terminal`] (ADR 0010 §Árbitro).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forfeit {
    /// The agent returned a move that is not legal in the position it was
    /// given.
    IllegalMove,
    /// The agent took longer than `per_move + grace` to answer under
    /// [`TimeControl::MoveTime`], or longer than its remaining clock time
    /// plus `grace` under [`TimeControl::Clock`].
    Timeout,
    /// The agent panicked while choosing a move.
    Crash,
}

impl Forfeit {
    /// The token written as the game's `Termination` header.
    #[must_use]
    pub fn token(self) -> &'static str {
        match self {
            Forfeit::IllegalMove => "illegal-move",
            Forfeit::Timeout => "timeout",
            Forfeit::Crash => "crash",
        }
    }

    /// A stable index in `0..3`, used to tally forfeits by kind.
    #[must_use]
    pub fn index(self) -> usize {
        match self {
            Forfeit::IllegalMove => 0,
            Forfeit::Timeout => 1,
            Forfeit::Crash => 2,
        }
    }
}

/// Everything [`play_game`] needs to set up one game.
#[derive(Debug, Clone)]
pub struct GameSetup<'a> {
    /// The rule set to play under.
    pub rs: Ruleset,
    /// A legal prefix of moves applied before either agent is asked to move.
    pub opening: &'a [Move],
    /// The time control both agents play under.
    pub tc: TimeControl,
    /// Extra headers to set on the resulting [`Game`], overriding the
    /// referee's own defaults (`Event`, `White`, `Black`, `TimeControl`,
    /// `Opening`).
    pub headers: Vec<(String, String)>,
}

/// The outcome of one refereed game.
#[derive(Debug)]
pub struct GameRecord {
    /// The full game record, including headers and move history.
    pub game: Game,
    /// Who won.
    pub winner: Winner,
    /// The forfeit that ended the game, if it did not end by the rules
    /// engine's own terminal condition.
    pub forfeit: Option<(Color, Forfeit)>,
    /// Number of moves the agents actually chose (excludes the opening).
    pub plies: u16,
    /// Total wall-clock time spent inside `Agent::choose` calls.
    pub elapsed: Duration,
    /// Sum of [`tk_core::AgentReport::nodes`] over every move chosen,
    /// including the move that triggers a [`Forfeit::Timeout`] (the agent
    /// did answer, just too slowly; its reported nodes still count).
    pub nodes: u64,
    /// [`GameRecord::elapsed`], split by which colour was on move: index 0
    /// is White, index 1 is Black (same convention as `mover_idx` in
    /// [`play_game`]). `elapsed_by[0] + elapsed_by[1] == elapsed`.
    pub elapsed_by: [Duration; 2],
    /// [`GameRecord::nodes`], split by which colour was on move, same
    /// indexing and same inclusion of a timed-out move's nodes as
    /// [`GameRecord::nodes`]. `nodes_by[0] + nodes_by[1] == nodes`.
    pub nodes_by: [u64; 2],
    /// [`GameRecord::plies`], split by which colour chose the move, same
    /// indexing. `plies_by[0] + plies_by[1] == plies`.
    pub plies_by: [u16; 2],
}

impl GameRecord {
    /// This game's outcome from `color`'s point of view.
    #[must_use]
    pub fn points(&self, color: Color) -> GamePoints {
        match self.winner {
            Winner::Draw => GamePoints::Draw,
            Winner::White if color == Color::White => GamePoints::Win,
            Winner::Black if color == Color::Black => GamePoints::Win,
            _ => GamePoints::Loss,
        }
    }
}

fn winner_of(color: Color) -> Winner {
    match color {
        Color::White => Winner::White,
        Color::Black => Winner::Black,
    }
}

/// Plays one game between `white` and `black` under `setup`.
///
/// With `panic = "abort"` (not the case in this workspace) `catch_unwind`
/// cannot catch anything and [`Forfeit::Crash`] would never be produced;
/// `CLAUDE.md`/ADR 0010 document that the workspace keeps the default
/// `panic = "unwind"` profile precisely so this works.
///
/// # Errors
///
/// Returns [`IllegalMoveError`] if `setup.opening` itself is not a legal
/// sequence of moves from the initial position (a malformed opening, not a
/// forfeit: neither agent is at fault).
pub fn play_game(
    setup: &GameSetup<'_>,
    white: &mut dyn Agent,
    black: &mut dyn Agent,
) -> Result<GameRecord, IllegalMoveError> {
    let rs = setup.rs;
    let mut game = Game::new(rs);

    let event = setup
        .headers
        .iter()
        .find(|(k, _)| k == "Event")
        .map(|(_, v)| v.clone())
        .unwrap_or_else(|| "tk-arena".to_string());
    game.set_header("Event", event);
    game.set_header("White", white.name().to_string());
    game.set_header("Black", black.name().to_string());
    game.set_header("TimeControl", setup.tc.label());

    let mut opening_tokens = Vec::with_capacity(setup.opening.len());
    for &m in setup.opening {
        opening_tokens.push(game.position().move_to_notation(&rs, m));
        game.play(m)?;
    }
    if !opening_tokens.is_empty() {
        game.set_header("Opening", opening_tokens.join(" "));
    }

    for (key, value) in &setup.headers {
        if key != "Event" {
            game.set_header(key.clone(), value.clone());
        }
    }

    white.new_game(&rs);
    black.new_game(&rs);

    let mut plies: u16 = 0;
    let mut elapsed = Duration::ZERO;
    let mut nodes: u64 = 0;
    let mut elapsed_by: [Duration; 2] = [Duration::ZERO; 2];
    let mut nodes_by: [u64; 2] = [0; 2];
    let mut plies_by: [u16; 2] = [0; 2];
    let mut forfeit: Option<(Color, Forfeit)> = None;
    let mut remaining: [Duration; 2] = match setup.tc {
        TimeControl::Clock { base, .. } => [base, base],
        _ => [Duration::ZERO; 2],
    };

    let winner = loop {
        if let Some(outcome) = game.outcome() {
            break outcome.winner;
        }
        let pos = *game.position();
        let mover = pos.side();
        let mover_idx = match mover {
            Color::White => 0,
            Color::Black => 1,
        };
        let budget = match setup.tc {
            TimeControl::Clock {
                inc,
                white_manager,
                black_manager,
                ..
            } => {
                let manager = match mover {
                    Color::White => white_manager,
                    Color::Black => black_manager,
                };
                let stones_on_board = pos.stones_on_board(&rs);
                let total_stones = rs.total_stones();
                let ms = match manager {
                    ClockManager::Adaptive => {
                        clock_budget(remaining[mover_idx], inc, stones_on_board, total_stones)
                    }
                    ClockManager::Trivial => clock_budget_trivial(remaining[mover_idx], inc),
                };
                Budget::time(ms)
            }
            _ => setup.tc.budget(),
        };
        let agent: &mut dyn Agent = match mover {
            Color::White => white,
            Color::Black => black,
        };

        let start = Instant::now();
        let outcome = panic::catch_unwind(AssertUnwindSafe(|| agent.choose(&pos, budget)));
        let move_elapsed = start.elapsed();
        elapsed += move_elapsed;
        elapsed_by[mover_idx] += move_elapsed;

        let report = match outcome {
            Ok(report) => report,
            Err(_) => {
                forfeit = Some((mover, Forfeit::Crash));
                break winner_of(mover.opponent());
            }
        };
        nodes += report.nodes;
        nodes_by[mover_idx] += report.nodes;

        if let TimeControl::MoveTime { per_move, grace } = setup.tc {
            if move_elapsed > per_move + grace {
                forfeit = Some((mover, Forfeit::Timeout));
                break winner_of(mover.opponent());
            }
        }

        if let TimeControl::Clock { inc, grace, .. } = setup.tc {
            let remaining_before = remaining[mover_idx];
            if move_elapsed > remaining_before + grace {
                forfeit = Some((mover, Forfeit::Timeout));
                break winner_of(mover.opponent());
            }
            remaining[mover_idx] = remaining_before.saturating_sub(move_elapsed) + inc;
        }

        match game.play(report.best_move) {
            Ok(()) => {
                plies += 1;
                plies_by[mover_idx] += 1;
            }
            Err(_) => {
                forfeit = Some((mover, Forfeit::IllegalMove));
                break winner_of(mover.opponent());
            }
        }
    };

    if let Some((_, kind)) = forfeit {
        game.set_adjudication(winner, kind.token());
    }

    debug_assert_eq!(elapsed_by[0] + elapsed_by[1], elapsed);
    debug_assert_eq!(nodes_by[0] + nodes_by[1], nodes);
    debug_assert_eq!(plies_by[0] + plies_by[1], plies);

    Ok(GameRecord {
        game,
        winner,
        forfeit,
        plies,
        elapsed,
        nodes,
        elapsed_by,
        nodes_by,
        plies_by,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_core::{AgentReport, Position, Ruleset, Score};

    struct IllegalAgent;
    impl Agent for IllegalAgent {
        fn name(&self) -> &str {
            "illegal"
        }
        fn new_game(&mut self, _rs: &Ruleset) {}
        fn choose(&mut self, _pos: &Position, _budget: Budget) -> AgentReport {
            AgentReport::trivial(Move::new(15), Score::ZERO)
        }
    }

    struct PanicAgent;
    impl Agent for PanicAgent {
        fn name(&self) -> &str {
            "panic"
        }
        fn new_game(&mut self, _rs: &Ruleset) {}
        fn choose(&mut self, _pos: &Position, _budget: Budget) -> AgentReport {
            panic!("boom");
        }
    }

    struct SleepyAgent;
    impl Agent for SleepyAgent {
        fn name(&self) -> &str {
            "sleepy"
        }
        fn new_game(&mut self, _rs: &Ruleset) {}
        fn choose(&mut self, pos: &Position, _budget: Budget) -> AgentReport {
            std::thread::sleep(Duration::from_millis(80));
            let moves = pos.legal_move_list(&Ruleset::kazakh());
            AgentReport::trivial(moves.as_slice()[0], Score::ZERO)
        }
    }

    struct SleepyPanicAgent;
    impl Agent for SleepyPanicAgent {
        fn name(&self) -> &str {
            "sleepy-panic"
        }
        fn new_game(&mut self, _rs: &Ruleset) {}
        fn choose(&mut self, _pos: &Position, _budget: Budget) -> AgentReport {
            std::thread::sleep(Duration::from_millis(80));
            panic!("boom after sleeping");
        }
    }

    struct Sleepy100Agent;
    impl Agent for Sleepy100Agent {
        fn name(&self) -> &str {
            "sleepy-100"
        }
        fn new_game(&mut self, _rs: &Ruleset) {}
        fn choose(&mut self, pos: &Position, _budget: Budget) -> AgentReport {
            std::thread::sleep(Duration::from_millis(100));
            let moves = pos.legal_move_list(&Ruleset::kazakh());
            AgentReport::trivial(moves.as_slice()[0], Score::ZERO)
        }
    }

    /// An agent that reports a fixed, caller-chosen node count for every
    /// move, without actually searching. Used to check that
    /// [`GameRecord::nodes_by`]/[`GameRecord::elapsed_by`] attribute a
    /// move's cost to the colour that actually spent it.
    struct NodeCostAgent {
        nodes_per_move: u64,
    }
    impl Agent for NodeCostAgent {
        fn name(&self) -> &str {
            "node-cost"
        }
        fn new_game(&mut self, _rs: &Ruleset) {}
        fn choose(&mut self, pos: &Position, _budget: Budget) -> AgentReport {
            let moves = pos.legal_move_list(&Ruleset::kazakh());
            let best_move = moves.as_slice()[0];
            AgentReport {
                best_move,
                score: Score::ZERO,
                pv: vec![best_move],
                nodes: self.nodes_per_move,
                depth: 1,
            }
        }
    }

    fn random_agent(seed: u64) -> Box<dyn Agent> {
        let spec = tk_agents::AgentSpec::parse("random").unwrap();
        tk_agents::build(&spec, seed).unwrap()
    }

    #[test]
    fn random_vs_random_terminates_and_conserves_stones() {
        let rs = Ruleset::kazakh();
        let mut white = random_agent(1);
        let mut black = random_agent(2);
        let setup = GameSetup {
            rs,
            opening: &[],
            tc: TimeControl::Depth(1),
            headers: Vec::new(),
        };
        let record = play_game(&setup, white.as_mut(), black.as_mut()).unwrap();
        assert_eq!(record.forfeit, None);
        assert!(record.game.outcome().is_some());
        assert!(record.game.position().conserves_stones(&rs));
        assert_eq!(record.plies as usize, record.game.moves().len());
    }

    #[test]
    fn illegal_move_forfeits_the_game() {
        let rs = Ruleset::kazakh();
        let mut white = random_agent(1);
        let mut black = IllegalAgent;
        let setup = GameSetup {
            rs,
            opening: &[],
            tc: TimeControl::Depth(1),
            headers: Vec::new(),
        };
        let record = play_game(&setup, white.as_mut(), &mut black).unwrap();
        assert_eq!(record.forfeit, Some((Color::Black, Forfeit::IllegalMove)));
        assert_eq!(record.winner, Winner::White);
        let tkn = record.game.to_tkn(&Default::default()).unwrap();
        assert!(tkn.contains("[Termination \"illegal-move\"]"));
        assert!(tkn.contains("[Result \"1-0\"]"));
    }

    #[test]
    fn panicking_agent_forfeits_the_game() {
        let previous_hook = panic::take_hook();
        panic::set_hook(Box::new(|_| {}));

        let rs = Ruleset::kazakh();
        let mut white = PanicAgent;
        let mut black = random_agent(2);
        let setup = GameSetup {
            rs,
            opening: &[],
            tc: TimeControl::Depth(1),
            headers: Vec::new(),
        };
        let record = play_game(&setup, &mut white, black.as_mut()).unwrap();

        panic::set_hook(previous_hook);

        assert_eq!(record.forfeit, Some((Color::White, Forfeit::Crash)));
        assert_eq!(record.winner, Winner::Black);
    }

    #[test]
    fn sleepy_agent_times_out_under_movetime_but_not_unlimited() {
        let rs = Ruleset::kazakh();
        let setup = GameSetup {
            rs,
            opening: &[],
            tc: TimeControl::MoveTime {
                per_move: Duration::from_millis(10),
                grace: Duration::from_millis(20),
            },
            headers: Vec::new(),
        };
        let mut white = SleepyAgent;
        let mut black = random_agent(2);
        let record = play_game(&setup, &mut white, black.as_mut()).unwrap();
        assert_eq!(record.forfeit, Some((Color::White, Forfeit::Timeout)));

        let setup_unlimited = GameSetup {
            rs,
            opening: &[],
            tc: TimeControl::Unlimited,
            headers: Vec::new(),
        };
        let mut white = SleepyAgent;
        let mut black = random_agent(3);
        let record = play_game(&setup_unlimited, &mut white, black.as_mut()).unwrap();
        assert_ne!(record.forfeit, Some((Color::White, Forfeit::Timeout)));
    }

    #[test]
    fn depth_time_control_never_times_out_a_slow_agent() {
        let rs = Ruleset::kazakh();
        let setup = GameSetup {
            rs,
            opening: &[],
            tc: TimeControl::Depth(1),
            headers: Vec::new(),
        };
        let mut white = SleepyAgent;
        let mut black = random_agent(4);
        let record = play_game(&setup, &mut white, black.as_mut()).unwrap();
        assert_ne!(record.forfeit, Some((Color::White, Forfeit::Timeout)));
    }

    #[test]
    fn a_crash_takes_precedence_over_a_timeout() {
        let previous_hook = panic::take_hook();
        panic::set_hook(Box::new(|_| {}));

        let rs = Ruleset::kazakh();
        let setup = GameSetup {
            rs,
            opening: &[],
            tc: TimeControl::MoveTime {
                per_move: Duration::from_millis(10),
                grace: Duration::from_millis(20),
            },
            headers: Vec::new(),
        };
        let mut white = SleepyPanicAgent;
        let mut black = random_agent(5);
        let record = play_game(&setup, &mut white, black.as_mut()).unwrap();

        panic::set_hook(previous_hook);

        // The agent both overran the clock and panicked; the referee checks
        // for a crash before checking for a timeout, so it must be reported
        // as a crash.
        assert_eq!(record.forfeit, Some((Color::White, Forfeit::Crash)));
        assert_eq!(record.winner, Winner::Black);
    }

    #[test]
    fn opening_is_recorded_and_replayed() {
        let rs = Ruleset::kazakh();
        let mut pos = Position::initial(&rs);
        let m1 = pos.legal_move_list(&rs).as_slice()[0];
        let text1 = pos.move_to_notation(&rs, m1);
        pos.make_move(&rs, m1);
        let m2 = pos.legal_move_list(&rs).as_slice()[0];
        let text2 = pos.move_to_notation(&rs, m2);
        let opening = vec![m1, m2];

        let mut white = random_agent(1);
        let mut black = random_agent(2);
        let setup = GameSetup {
            rs,
            opening: &opening,
            tc: TimeControl::Depth(1),
            headers: Vec::new(),
        };
        let record = play_game(&setup, white.as_mut(), black.as_mut()).unwrap();
        let tkn = record.game.to_tkn(&Default::default()).unwrap();
        assert!(tkn.contains(&format!("[Opening \"{text1} {text2}\"]")));
        assert_eq!(&record.game.moves()[..2], opening.as_slice());
    }

    #[test]
    fn random_vs_random_survives_a_tight_clock() {
        let rs = Ruleset::kazakh();
        let mut white = random_agent(1);
        let mut black = random_agent(2);
        let setup = GameSetup {
            rs,
            opening: &[],
            tc: TimeControl::Clock {
                base: Duration::from_millis(200),
                inc: Duration::ZERO,
                grace: TimeControl::DEFAULT_GRACE,
                white_manager: ClockManager::Adaptive,
                black_manager: ClockManager::Adaptive,
            },
            headers: Vec::new(),
        };
        let record = play_game(&setup, white.as_mut(), black.as_mut()).unwrap();
        assert_eq!(record.forfeit, None);
    }

    #[test]
    fn random_vs_random_survives_a_tight_clock_under_the_trivial_manager() {
        let rs = Ruleset::kazakh();
        let mut white = random_agent(1);
        let mut black = random_agent(2);
        let setup = GameSetup {
            rs,
            opening: &[],
            tc: TimeControl::Clock {
                base: Duration::from_millis(200),
                inc: Duration::ZERO,
                grace: TimeControl::DEFAULT_GRACE,
                white_manager: ClockManager::Trivial,
                black_manager: ClockManager::Trivial,
            },
            headers: Vec::new(),
        };
        let record = play_game(&setup, white.as_mut(), black.as_mut()).unwrap();
        assert_eq!(record.forfeit, None);
    }

    #[test]
    fn random_vs_random_survives_a_tight_clock_with_different_managers_per_side() {
        // The criterion this test exists for: a full clock game with two
        // different managers, one per side, finishes without either side
        // ever overrunning its own clock.
        let rs = Ruleset::kazakh();
        let mut white = random_agent(1);
        let mut black = random_agent(2);
        let setup = GameSetup {
            rs,
            opening: &[],
            tc: TimeControl::Clock {
                base: Duration::from_millis(200),
                inc: Duration::ZERO,
                grace: TimeControl::DEFAULT_GRACE,
                white_manager: ClockManager::Adaptive,
                black_manager: ClockManager::Trivial,
            },
            headers: Vec::new(),
        };
        let record = play_game(&setup, white.as_mut(), black.as_mut()).unwrap();
        assert_eq!(record.forfeit, None);
    }

    #[test]
    fn sleepy_agent_times_out_under_clock() {
        let rs = Ruleset::kazakh();
        let mut white = Sleepy100Agent;
        let mut black = random_agent(2);
        let setup = GameSetup {
            rs,
            opening: &[],
            tc: TimeControl::Clock {
                base: Duration::from_millis(150),
                inc: Duration::ZERO,
                grace: TimeControl::DEFAULT_GRACE,
                white_manager: ClockManager::Adaptive,
                black_manager: ClockManager::Adaptive,
            },
            headers: Vec::new(),
        };
        let record = play_game(&setup, &mut white, black.as_mut()).unwrap();
        assert_eq!(record.forfeit, Some((Color::White, Forfeit::Timeout)));
    }

    #[test]
    fn per_colour_totals_sum_to_the_game_totals() {
        let rs = Ruleset::kazakh();
        let mut white = random_agent(1);
        let mut black = random_agent(2);
        let setup = GameSetup {
            rs,
            opening: &[],
            tc: TimeControl::Depth(1),
            headers: Vec::new(),
        };
        let record = play_game(&setup, white.as_mut(), black.as_mut()).unwrap();
        assert_eq!(record.elapsed, record.elapsed_by[0] + record.elapsed_by[1]);
        assert_eq!(record.nodes, record.nodes_by[0] + record.nodes_by[1]);
        assert_eq!(record.plies, record.plies_by[0] + record.plies_by[1]);
    }

    #[test]
    fn nodes_and_elapsed_are_attributed_to_the_colour_that_spent_them() {
        let rs = Ruleset::kazakh();
        let setup = GameSetup {
            rs,
            opening: &[],
            tc: TimeControl::Depth(1),
            headers: Vec::new(),
        };
        let mut white = NodeCostAgent {
            nodes_per_move: 1_000,
        };
        let mut black = NodeCostAgent { nodes_per_move: 1 };
        let record = play_game(&setup, &mut white, &mut black).unwrap();

        assert_eq!(record.nodes_by[0], 1_000 * u64::from(record.plies_by[0]));
        assert_eq!(record.nodes_by[1], u64::from(record.plies_by[1]));
        assert!(record.nodes_by[0] > record.nodes_by[1]);
        assert_eq!(record.nodes, record.nodes_by[0] + record.nodes_by[1]);
        // Not an exact assertion, since this is wall-clock time: just check
        // that each colour's share was actually measured, not left at zero.
        assert!(record.elapsed_by[0] > Duration::ZERO);
        assert!(record.elapsed_by[1] > Duration::ZERO);
    }

    #[test]
    fn a_timed_out_moves_nodes_still_count_on_its_own_colours_side() {
        // Mirrors `sleepy_agent_times_out_under_movetime_but_not_unlimited`:
        // the agent did answer (with `AgentReport::trivial`, `nodes == 1`),
        // just too slowly. That node still has to be attributed to the
        // colour that spent it, White here.
        let rs = Ruleset::kazakh();
        let setup = GameSetup {
            rs,
            opening: &[],
            tc: TimeControl::MoveTime {
                per_move: Duration::from_millis(10),
                grace: Duration::from_millis(20),
            },
            headers: Vec::new(),
        };
        let mut white = SleepyAgent;
        let mut black = random_agent(2);
        let record = play_game(&setup, &mut white, black.as_mut()).unwrap();
        assert_eq!(record.forfeit, Some((Color::White, Forfeit::Timeout)));
        assert_eq!(record.nodes_by[0], 1);
        assert_eq!(record.nodes_by[1], 0);
        assert_eq!(record.nodes, record.nodes_by[0] + record.nodes_by[1]);
    }
}
