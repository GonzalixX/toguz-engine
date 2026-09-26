//! [`TimeControl`] and its per-side [`ClockManager`] (ADR 0010 §Árbitro, ADR
//! 0013, ADR 0017 D5).

use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use tk_core::Budget;

use crate::budget::{clock_budget, clock_budget_trivial};

/// Which per-move time manager a [`TimeControl::Clock`] uses (ADR 0017 D5).
///
/// [`ClockManager::Trivial`] is the default again for every new
/// [`TimeControl`] parsed or constructed without saying otherwise. It was
/// replaced by [`ClockManager::Adaptive`] when ADR 0017 D5 landed, but the
/// two were then measured directly against each other by SPRT with the same
/// agent on both sides and [`ClockManager::Adaptive`] did not distinguish
/// itself from the trivial manager it was meant to improve on: −2,2 Elo
/// [−23,0, +18,6], 400 pairs at `clock=8000+80`, no SPRT decision
/// (`experiments/log/2026-09-17-phase6-step2-rerun-adaptive-vs-trivial.md`
/// §"Phase 6"). Per the brief §7.1 rule that no
/// improvement enters without a passing SPRT, the default reverted.
/// [`ClockManager::Adaptive`] stays implemented and selectable — its
/// calibration on ~600 real self-play games per rule set
/// (`crates/tk-arena/examples/time_calibration.rs`) is valid work that can
/// be revisited — it simply is not what runs unless asked for by name.
///
/// [`TimeControl::Clock`] carries one of these per colour
/// (`white_manager`/`black_manager`), not one shared by both sides: this is
/// what lets a `tk_arena::tournament::Tournament` pit the two managers
/// against each other directly, agent against agent, rather than only by
/// comparing two separate matches against a common opponent (addendum to
/// ADR 0017 D5, "un gestor por lado"). A single game's `TimeControl` only
/// ever talks about colours, because by the time `tk_arena::referee::play_game`
/// sees it the colours for that particular game are already fixed; it is
/// `tk_arena::tournament::run_pair` that keeps a manager attached to the
/// same *agent* across the pair's colour swap, by swapping
/// `white_manager`/`black_manager` between the pair's two games
/// ([`TimeControl::with_swapped_managers`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClockManager {
    /// [`crate::clock_budget`]: estimates moves left from stones still on
    /// the board (ADR 0017 D5). Calibrated on real self-play data, but
    /// measured to not distinguish itself from [`ClockManager::Trivial`] by
    /// direct SPRT (see this enum's doc comment); not the default.
    Adaptive,
    /// [`crate::clock_budget_trivial`]: `remaining / 20 + inc / 2`,
    /// regardless of the position (ADR 0013). The default again (see this
    /// enum's doc comment).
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
    /// timeout is declared.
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
    /// A Fischer-style clock: each player starts with `base` for the whole
    /// game and gains `inc` after each of their own moves (ADR 0013). The
    /// grace period tolerated before a timeout uses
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
        /// and per agent one level up, in `tk_arena::tournament::run_pair`.
        white_manager: ClockManager,
        /// Which per-move time manager decides the black player's budget.
        /// Same default and CLI syntax as `white_manager`; a bare
        /// `manager=<m>` sets both sides to `<m>` (unchanged from before
        /// per-side managers existed).
        black_manager: ClockManager,
    },
}

impl TimeControl {
    /// The default grace period added to `movetime` before declaring a
    /// timeout (ADR 0010 §Árbitro).
    pub const DEFAULT_GRACE: Duration = Duration::from_millis(50);

    /// The [`Budget`] this time control hands to `tk_core::Agent::choose`.
    ///
    /// For [`TimeControl::Clock`] this is only a reference value computed as
    /// if the player still had their full `base` on the clock on a full
    /// board (there is no actual position to consult here);
    /// `tk_arena::referee::play_game` does not use it and instead tracks
    /// each player's actual remaining time and the real position, calling
    /// [`crate::clock_budget`] or [`crate::clock_budget_trivial`] (per that
    /// colour's manager) on every move. `white_manager` is used for this
    /// reference value; with two different managers configured the two
    /// colours' real budgets differ once the game actually starts, but
    /// there is no colour to prefer here, only a number to show before any
    /// game has been set up.
    #[must_use]
    pub fn budget(&self) -> Budget {
        match self {
            TimeControl::MoveTime { per_move, .. } => Budget::time(*per_move),
            TimeControl::Nodes(n) => Budget::nodes(*n),
            TimeControl::Depth(d) => Budget::depth(*d),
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
    /// `tk_arena::tournament::run_pair` uses this to build the pair's second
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
    /// or `"clock=60000+1000"` (milliseconds of base time plus milliseconds
    /// of increment; `"clock=60000"` means no increment). `"unlimited"` is
    /// rejected (roadmap §5): a time control that sets no limit at all is an
    /// error, not a silent 32-simulation search.
    /// A clock optionally takes a `,manager=<m>` or `,manager=<w>:<b>`
    /// suffix (`m`/`w`/`b` each `"adaptive"` or `"trivial"`,
    /// [`ClockManager`]): the one-token form sets both sides to `<m>`
    /// (unchanged since ADR 0017 D5); the two-token form sets the white
    /// side to `<w>` and the black side to `<b>`, e.g.
    /// `"clock=60000+1000,manager=trivial:adaptive"`.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s == "unlimited" {
            return Err(
                "\"unlimited\" is no longer a time control: pass movetime=<ms>, \
                 clock=<base_ms>[+<inc_ms>], nodes=<n> or depth=<d>"
                    .to_string(),
            );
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
                                // B's; see `tk_arena::tournament::run_pair`).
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn unlimited_is_rejected_as_a_time_control() {
        let err = "unlimited".parse::<TimeControl>().unwrap_err();
        assert!(err.contains("movetime="));
        assert!(err.contains("nodes="));
        assert!(err.contains("depth="));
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
}
