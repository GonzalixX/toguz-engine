//! The arena's referee: plays one game between two [`Agent`]s, enforcing a
//! time control and adjudicating faults (ADR 0010 §Árbitro).

use std::fmt;
use std::panic::{self, AssertUnwindSafe};
use std::str::FromStr;
use std::time::{Duration, Instant};

use tk_core::{Agent, Budget, Color, Game, IllegalMoveError, Move, Ruleset, Winner};

use crate::stats::GamePoints;

/// Which per-move time manager a [`TimeControl::Clock`] uses (ADR 0017 D5).
///
/// [`ClockManager::Trivial`] is the default again for every new
/// [`TimeControl`] parsed or constructed without saying otherwise. It was
/// replaced by [`ClockManager::Adaptive`] when ADR 0017 D5 landed, but the
/// two were then measured directly against each other by SPRT with the same
/// agent on both sides and [`ClockManager::Adaptive`] did not distinguish
/// itself from the trivial manager it was meant to improve on: −2,2 Elo
/// [−23,0, +18,6], 400 pairs at `clock=8000+80`, no SPRT decision
/// (`experiments/ELO.md` §"Phase 6"). Per the brief §7.1 rule that no
/// improvement enters without a passing SPRT, the default reverted.
/// [`ClockManager::Adaptive`] stays implemented and selectable — its
/// calibration on ~600 real self-play games per rule set
/// (`crates/tk-arena/examples/time_calibration.rs`) is valid work that can
/// be revisited — it simply is not what runs unless asked for by name.
///
/// [`TimeControl::Clock`] carries one of these per colour
/// (`white_manager`/`black_manager`), not one shared by both sides: this is
/// what lets a [`crate::tournament::Tournament`] pit the two managers
/// against each other directly, agent against agent, rather than only by
/// comparing two separate matches against a common opponent (addendum to
/// ADR 0017 D5, "un gestor por lado"). A single game's `TimeControl` only
/// ever talks about colours, because by the time [`play_game`] sees it the
/// colours for that particular game are already fixed; it is
/// `crate::tournament::run_pair` that keeps a manager attached to the same
/// *agent* across the pair's colour swap, by swapping
/// `white_manager`/`black_manager` between the pair's two games
/// ([`TimeControl::with_swapped_managers`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClockManager {
    /// [`clock_budget`]: estimates moves left from stones still on the
    /// board (ADR 0017 D5). Calibrated on real self-play data, but measured
    /// to not distinguish itself from [`ClockManager::Trivial`] by direct
    /// SPRT (see this enum's doc comment); not the default.
    Adaptive,
    /// [`clock_budget_trivial`]: `remaining / 20 + inc / 2`, regardless of
    /// the position (ADR 0013). The default again (see this enum's doc
    /// comment).
    #[default]
    Trivial,
}

impl ClockManager {
    /// The token used for this manager in [`TimeControl`]'s CLI syntax.
    const fn token(self) -> &'static str {
        match self {
            ClockManager::Adaptive => "adaptive",
            ClockManager::Trivial => "trivial",
        }
    }

    /// Parses one manager token (`"adaptive"` or `"trivial"`).
    fn parse_token(s: &str) -> Result<Self, String> {
        match s {
            "adaptive" => Ok(ClockManager::Adaptive),
            "trivial" => Ok(ClockManager::Trivial),
            other => Err(format!("unknown clock manager {other:?}")),
        }
    }
}

/// How much time, node budget or depth an agent gets for each move
/// (ADR 0010 §Árbitro: the Phase 1 time controls, one fixed [`Budget`] per
/// move; a clock with base and increment arrives with TKP in Phase 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeControl {
    /// A fixed wall-clock budget per move, plus a grace period before a
    /// [`Forfeit::Timeout`] is declared.
    MoveTime {
        /// Time given to the agent for each move.
        per_move: Duration,
        /// Extra time tolerated before a move counts as a timeout.
        grace: Duration,
    },
    /// A fixed node budget per move.
    Nodes(u64),
    /// A fixed depth budget per move.
    Depth(u8),
    /// No limit at all; the agent must terminate on its own.
    Unlimited,
    /// A Fischer-style clock: each player starts with `base` for the whole
    /// game and gains `inc` after each of their own moves (ADR 0013). The
    /// grace period tolerated before a [`Forfeit::Timeout`] uses
    /// [`TimeControl::DEFAULT_GRACE`]; it is not part of the CLI syntax.
    Clock {
        /// Time each player starts the game with.
        base: Duration,
        /// Time added to a player's clock after each of their moves.
        inc: Duration,
        /// Extra time tolerated before a move counts as a timeout.
        grace: Duration,
        /// Which per-move time manager decides the white player's budget
        /// from `base`/`inc` and the position (ADR 0017 D5). Defaults to
        /// [`ClockManager::Trivial`] unless given explicitly
        /// (`clock=<base>[+<inc>][,manager=<white>[:<black>]]`); see
        /// [`ClockManager`]'s doc comment for why this is per colour here
        /// and per agent one level up, in
        /// `crate::tournament::run_pair`.
        white_manager: ClockManager,
        /// Which per-move time manager decides the black player's budget.
        /// Same default and CLI syntax as `white_manager`; a bare
        /// `manager=<m>` sets both sides to `<m>` (unchanged from before
        /// per-side managers existed).
        black_manager: ClockManager,
    },
}

/// The time manager of ADR 0017 D5: given the time left on a player's
/// clock, their increment, and how many stones are still on the board (out
/// of the rule set's total), returns how long they get to think about their
/// next move.
///
/// A thin `Duration` wrapper around [`tk_protocol::clock_budget`], which is
/// the single source of truth for the formula: `tk-arena` already depends on
/// `tk-protocol` (for [`tk_protocol::ProcessAgent`]), so wrapping it costs no
/// new dependency, and the two crates cannot disagree because there is only
/// one implementation. See `tk_protocol::message::clock_budget`'s doc
/// comment for the calibration data (weighted fit on `greedy-eval`
/// self-play) behind the moves-left estimate.
#[must_use]
pub fn clock_budget(
    remaining: Duration,
    inc: Duration,
    stones_on_board: u16,
    total_stones: u16,
) -> Duration {
    let ms = tk_protocol::clock_budget(
        remaining.as_millis() as u64,
        inc.as_millis() as u64,
        stones_on_board,
        total_stones,
    );
    Duration::from_millis(ms)
}

/// The trivial time manager of ADR 0013 (`remaining / 20 + inc / 2`,
/// regardless of the position), kept reachable only so it can be measured
/// against [`clock_budget`] by SPRT (ADR 0017 D5,
/// [`ClockManager::Trivial`]). Wraps [`tk_protocol::clock_budget_trivial`]
/// for the same single-source-of-truth reason [`clock_budget`] wraps
/// [`tk_protocol::clock_budget`].
#[must_use]
pub fn clock_budget_trivial(remaining: Duration, inc: Duration) -> Duration {
    let ms =
        tk_protocol::clock_budget_trivial(remaining.as_millis() as u64, inc.as_millis() as u64);
    Duration::from_millis(ms)
}

impl TimeControl {
    /// The default grace period added to `movetime` before declaring a
    /// timeout (ADR 0010 §Árbitro).
    pub const DEFAULT_GRACE: Duration = Duration::from_millis(50);

    /// The [`Budget`] this time control hands to [`Agent::choose`].
    ///
    /// For [`TimeControl::Clock`] this is only a reference value computed as
    /// if the player still had their full `base` on the clock on a full
    /// board (there is no actual position to consult here); [`play_game`]
    /// does not use it and instead tracks each player's actual remaining
    /// time and the real position, calling [`clock_budget`] or
    /// [`clock_budget_trivial`] (per that colour's manager) on every move.
    /// `white_manager` is used for this reference value; with two different
    /// managers configured the two colours' real budgets differ once the
    /// game actually starts, but there is no colour to prefer here, only a
    /// number to show before any game has been set up.
    #[must_use]
    pub fn budget(&self) -> Budget {
        match self {
            TimeControl::MoveTime { per_move, .. } => Budget::time(*per_move),
            TimeControl::Nodes(n) => Budget::nodes(*n),
            TimeControl::Depth(d) => Budget::depth(*d),
            TimeControl::Unlimited => Budget::UNLIMITED,
            TimeControl::Clock {
                base,
                inc,
                white_manager,
                ..
            } => Budget::time(match white_manager {
                // `stones_on_board == total_stones` (any equal pair works,
                // only their ratio matters) stands for a full board, the
                // same "as if the player still had their full base"
                // convention this method already used for the clock itself.
                ClockManager::Adaptive => clock_budget(*base, *inc, 1, 1),
                ClockManager::Trivial => clock_budget_trivial(*base, *inc),
            }),
        }
    }

    /// A short human-readable label, used as the `TimeControl` TKN header
    /// and for the CLI.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            TimeControl::MoveTime { per_move, grace } => {
                if *grace == Self::DEFAULT_GRACE {
                    format!("movetime={}", per_move.as_millis())
                } else {
                    format!("movetime={}+{}", per_move.as_millis(), grace.as_millis())
                }
            }
            TimeControl::Nodes(n) => format!("nodes={n}"),
            TimeControl::Depth(d) => format!("depth={d}"),
            TimeControl::Unlimited => "unlimited".to_string(),
            TimeControl::Clock {
                base,
                inc,
                white_manager,
                black_manager,
                ..
            } => {
                let mut label = if inc.is_zero() {
                    format!("clock={}", base.as_millis())
                } else {
                    format!("clock={}+{}", base.as_millis(), inc.as_millis())
                };
                match (white_manager, black_manager) {
                    (ClockManager::Trivial, ClockManager::Trivial) => {}
                    (w, b) if w == b => {
                        label.push_str(",manager=");
                        label.push_str(w.token());
                    }
                    (w, b) => {
                        label.push_str(",manager=");
                        label.push_str(w.token());
                        label.push(':');
                        label.push_str(b.token());
                    }
                }
                label
            }
        }
    }

    /// This time control with its two [`ClockManager`]s swapped: what was
    /// `white_manager` becomes `black_manager` and vice versa. Every other
    /// variant, and every other field of [`TimeControl::Clock`], is
    /// returned unchanged.
    ///
    /// `crate::tournament::run_pair` uses this to build the pair's second
    /// game's time control from its first: a manager stays with the same
    /// *agent* across the pair's colour swap, not with a colour, by
    /// swapping here exactly when the colours themselves swap (ADR 0017 D5
    /// addendum, "un gestor por lado").
    #[must_use]
    pub fn with_swapped_managers(self) -> TimeControl {
        match self {
            TimeControl::Clock {
                base,
                inc,
                grace,
                white_manager,
                black_manager,
            } => TimeControl::Clock {
                base,
                inc,
                grace,
                white_manager: black_manager,
                black_manager: white_manager,
            },
            other => other,
        }
    }
}

impl fmt::Display for TimeControl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label())
    }
}

impl FromStr for TimeControl {
    type Err = String;

    /// Parses `"movetime=100"` (milliseconds, default grace), `"movetime=100+20"`
    /// (milliseconds plus grace in milliseconds), `"nodes=N"`, `"depth=D"`,
    /// `"unlimited"`, or `"clock=60000+1000"` (milliseconds of base time plus
    /// milliseconds of increment; `"clock=60000"` means no increment).
    /// A clock optionally takes a `,manager=<m>` or `,manager=<w>:<b>`
    /// suffix (`m`/`w`/`b` each `"adaptive"` or `"trivial"`,
    /// [`ClockManager`]): the one-token form sets both sides to `<m>`
    /// (unchanged since ADR 0017 D5); the two-token form sets the white
    /// side to `<w>` and the black side to `<b>`, e.g.
    /// `"clock=60000+1000,manager=trivial:adaptive"`.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s == "unlimited" {
            return Ok(TimeControl::Unlimited);
        }
        let (key, value) = s
            .split_once('=')
            .ok_or_else(|| format!("malformed time control {s:?}"))?;
        match key {
            "movetime" => {
                let (ms, grace) = match value.split_once('+') {
                    Some((ms, grace_ms)) => {
                        let ms: u64 = ms
                            .parse()
                            .map_err(|_| format!("invalid movetime {value:?}"))?;
                        let grace_ms: u64 = grace_ms
                            .parse()
                            .map_err(|_| format!("invalid movetime grace {value:?}"))?;
                        (ms, Duration::from_millis(grace_ms))
                    }
                    None => {
                        let ms: u64 = value
                            .parse()
                            .map_err(|_| format!("invalid movetime {value:?}"))?;
                        (ms, Self::DEFAULT_GRACE)
                    }
                };
                Ok(TimeControl::MoveTime {
                    per_move: Duration::from_millis(ms),
                    grace,
                })
            }
            "nodes" => {
                let n: u64 = value
                    .parse()
                    .map_err(|_| format!("invalid node budget {value:?}"))?;
                Ok(TimeControl::Nodes(n))
            }
            "depth" => {
                let d: u8 = value
                    .parse()
                    .map_err(|_| format!("invalid depth {value:?}"))?;
                Ok(TimeControl::Depth(d))
            }
            "clock" => {
                // `<base>[+<inc>]` first, then zero or more `,key=value`
                // extra parameters (today only `manager`).
                let mut parts = value.split(',');
                let base_and_inc = parts
                    .next()
                    .ok_or_else(|| format!("malformed clock time control {value:?}"))?;
                let (base_ms, inc_ms) = match base_and_inc.split_once('+') {
                    Some((base_ms, inc_ms)) => {
                        let base_ms: u64 = base_ms
                            .parse()
                            .map_err(|_| format!("invalid clock base {value:?}"))?;
                        let inc_ms: u64 = inc_ms
                            .parse()
                            .map_err(|_| format!("invalid clock increment {value:?}"))?;
                        (base_ms, inc_ms)
                    }
                    None => {
                        let base_ms: u64 = base_and_inc
                            .parse()
                            .map_err(|_| format!("invalid clock base {value:?}"))?;
                        (base_ms, 0)
                    }
                };
                let mut white_manager = ClockManager::default();
                let mut black_manager = ClockManager::default();
                for param in parts {
                    let (key, val) = param
                        .split_once('=')
                        .ok_or_else(|| format!("malformed clock parameter {param:?}"))?;
                    match key {
                        "manager" => {
                            match val.split_once(':') {
                                // `manager=<white>:<black>`: one manager per
                                // side (this is `MatchConfig::tc`'s
                                // "unswapped" convention, agent A = white:
                                // `<white>` is A's manager, `<black>` is
                                // B's; see `crate::tournament::run_pair`).
                                Some((w, b)) => {
                                    white_manager = ClockManager::parse_token(w)?;
                                    black_manager = ClockManager::parse_token(b)?;
                                }
                                // `manager=<m>` (no `:`): both sides get
                                // `<m>`, unchanged from before per-side
                                // managers existed.
                                None => {
                                    let m = ClockManager::parse_token(val)?;
                                    white_manager = m;
                                    black_manager = m;
                                }
                            }
                        }
                        other => return Err(format!("unknown clock parameter {other:?}")),
                    }
                }
                Ok(TimeControl::Clock {
                    base: Duration::from_millis(base_ms),
                    inc: Duration::from_millis(inc_ms),
                    grace: Self::DEFAULT_GRACE,
                    white_manager,
                    black_manager,
                })
            }
            other => Err(format!("unknown time control kind {other:?}")),
        }
    }
}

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
    fn time_control_parse_and_label_roundtrip() {
        // `clock=<base>[+<inc>]` alone now canonicalises to
        // `ClockManager::Trivial` on both sides (the default per the doc
        // comment on `ClockManager`), the same value `manager=trivial`
        // spells out explicitly; a literal `,manager=trivial` string cannot
        // round-trip to itself once it collides with the bare form's
        // canonical label, so it is not in this list (unlike
        // `,manager=adaptive`, which stays distinct from the bare form and
        // does round-trip).
        let cases = [
            "movetime=100",
            "movetime=100+20",
            "nodes=1000",
            "depth=1",
            "unlimited",
            "clock=60000+1000",
            "clock=5000",
            "clock=60000+1000,manager=adaptive",
            "clock=5000,manager=adaptive",
            "clock=60000+1000,manager=trivial:adaptive",
            "clock=60000+1000,manager=adaptive:trivial",
        ];
        for text in cases {
            let tc: TimeControl = text.parse().unwrap();
            assert_eq!(tc.label(), text);
            assert_eq!(tc.to_string(), text);
        }
        assert!("foo".parse::<TimeControl>().is_err());
    }

    #[test]
    fn a_bare_manager_still_sets_both_sides_the_same_way_as_before() {
        // `manager=<m>` (no `:`) predates per-side managers; it must still
        // mean exactly what it always meant, or every match already
        // recorded in `experiments/ELO.md` using it would silently stop
        // being reproducible.
        let tc: TimeControl = "clock=60000+1000,manager=trivial".parse().unwrap();
        assert_eq!(
            tc,
            TimeControl::Clock {
                base: Duration::from_millis(60_000),
                inc: Duration::from_millis(1_000),
                grace: TimeControl::DEFAULT_GRACE,
                white_manager: ClockManager::Trivial,
                black_manager: ClockManager::Trivial,
            }
        );
    }

    #[test]
    fn swapping_managers_twice_is_the_identity() {
        let tc: TimeControl = "clock=60000+1000,manager=trivial:adaptive".parse().unwrap();
        let once = tc.with_swapped_managers();
        assert_eq!(once.label(), "clock=60000+1000,manager=adaptive:trivial");
        assert_eq!(once.with_swapped_managers(), tc);

        // Non-`Clock` variants are untouched.
        assert_eq!(
            TimeControl::Depth(3).with_swapped_managers(),
            TimeControl::Depth(3)
        );
    }

    #[test]
    fn clock_budget_agrees_with_tk_protocol() {
        // `(remaining_ms, inc_ms, stones_on_board, total_stones)`. Both
        // `clock_budget` and `clock_budget_trivial` here are thin `Duration`
        // wrappers around the `tk_protocol` functions of the same name (the
        // single source of truth for the formula), so this is a regression
        // test against the wrapping itself, not against two independent
        // implementations that could drift apart.
        let cases: [(u64, u64, u16, u16); 12] = [
            (60_000, 1_000, 162, 162),
            (20, 0, 0, 162),
            (1, 0, 81, 162),
            (100_000, 0, 40, 162),
            (100_000, 5_000, 10, 162),
            (500, 50, 20, 162),
            (10_000, 10_000, 100, 162),
            (30_000, 200, 130, 162),
            (2_000, 1_000, 5, 162),
            (45_000, 500, 60, 162),
            (1_200, 40, 30, 162),
            (1_000_000, 60_000, 162, 162),
        ];
        for (remaining_ms, inc_ms, stones, total) in cases {
            let ours = clock_budget(
                Duration::from_millis(remaining_ms),
                Duration::from_millis(inc_ms),
                stones,
                total,
            );
            let theirs = tk_protocol::clock_budget(remaining_ms, inc_ms, stones, total);
            assert_eq!(
                ours.as_millis() as u64,
                theirs,
                "mismatch for remaining={remaining_ms}ms inc={inc_ms}ms stones={stones}/{total}"
            );

            let ours_trivial = clock_budget_trivial(
                Duration::from_millis(remaining_ms),
                Duration::from_millis(inc_ms),
            );
            let theirs_trivial = tk_protocol::clock_budget_trivial(remaining_ms, inc_ms);
            assert_eq!(ours_trivial.as_millis() as u64, theirs_trivial);
        }
    }

    #[test]
    fn clock_budget_matches_the_spec() {
        // Full board: `frac = 1.0`, the moves-left estimate plateaus at 40,
        // so `share = 60_000 / 40 + 1_000 = 2_500`.
        assert_eq!(
            clock_budget(Duration::from_secs(60), Duration::from_secs(1), 162, 162),
            Duration::from_millis(2_500)
        );
        assert_eq!(
            clock_budget(Duration::from_millis(20), Duration::ZERO, 0, 162),
            Duration::from_millis(1)
        );
    }

    #[test]
    fn clock_budget_never_dips_below_the_margin() {
        for remaining_ms in [0u64, 1, 29, 30, 31, 100, 60_000] {
            for inc_ms in [0u64, 1, 1_000, 1_000_000] {
                for stones in [0u16, 40, 81, 162] {
                    let remaining = Duration::from_millis(remaining_ms);
                    let inc = Duration::from_millis(inc_ms);
                    for budget in [
                        clock_budget(remaining, inc, stones, 162),
                        clock_budget_trivial(remaining, inc),
                    ] {
                        let margin_cap = remaining.saturating_sub(Duration::from_millis(30));
                        assert!(budget >= Duration::from_millis(1));
                        assert!(
                            budget <= margin_cap.max(Duration::from_millis(1)),
                            "budget {budget:?} leaves less than the margin out of \
                             {remaining_ms}ms (inc={inc_ms}ms, stones={stones})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn advanced_game_gets_a_bigger_share_than_the_opening_of_the_same_clock() {
        let remaining = Duration::from_millis(6_000);
        let opening = clock_budget(remaining, Duration::ZERO, 162, 162);
        let midgame = clock_budget(remaining, Duration::ZERO, 40, 162);
        let endgame = clock_budget(remaining, Duration::ZERO, 10, 162);
        assert!(opening < midgame, "{opening:?} !< {midgame:?}");
        assert!(midgame < endgame, "{midgame:?} !< {endgame:?}");

        // The trivial manager cannot do this at all: it ignores the
        // position entirely, so the same clock state always gets the same
        // budget regardless of how far along the game is.
        let trivial_opening = clock_budget_trivial(remaining, Duration::ZERO);
        let trivial_endgame = clock_budget_trivial(remaining, Duration::ZERO);
        assert_eq!(trivial_opening, trivial_endgame);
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
