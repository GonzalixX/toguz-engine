//! Parsing of `--tc` time controls, in the same syntax `tk-arena-cli` uses
//! (`movetime=<ms>[+<grace_ms>]`, `clock=<base_ms>[+<inc_ms>]`, `nodes=<n>`,
//! `depth=<d>`).
//!
//! `tk-play` does not depend on `tk-arena` for this: `tk_arena::TimeControl`
//! would be the obvious reuse, but `tk-arena` depends on `tk-agents` (and
//! transitively `tk-net`), which would drag the Gumbel AlphaZero network
//! stack into this binary just to parse a CLI flag. The parser is small
//! enough to reimplement; the per-move share of a [`TimeControl::Clock`] reuses
//! [`tk_clock::clock_budget_trivial`], the same trivial estimator
//! `crates/tk-protocol/src/server.rs` and `tk-arena`'s default
//! `ClockManager` use (ADR 0013).

use std::str::FromStr;
use std::time::Duration;

use tk_core::{Budget, Color};

/// Extra time tolerated before a move counts as an overrun, when not given
/// explicitly (`movetime=<ms>+<grace>`) or for a [`TimeControl::Clock`].
pub(crate) const DEFAULT_GRACE: Duration = Duration::from_millis(50);

/// A time control parsed from `--tc`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeControl {
    /// Fixed time for every move.
    MoveTime {
        /// Time given for one move.
        per_move: Duration,
        /// Extra time tolerated before it counts as an overrun.
        grace: Duration,
    },
    /// A Fischer clock: each side starts with `base` and gains `inc` after
    /// every move they make.
    Clock {
        /// Starting time for each side.
        base: Duration,
        /// Increment gained after each move.
        inc: Duration,
    },
    /// A fixed node budget.
    Nodes(u64),
    /// A fixed depth budget, in plies.
    Depth(u8),
}

impl TimeControl {
    /// A one-shot [`Budget`], ignoring any clock bookkeeping.
    ///
    /// Used by `analyse`: every position it looks at is an independent
    /// analysis, not a running game, so a [`TimeControl::Clock`] degrades to
    /// a flat per-position budget of `base` (the increment has nothing to
    /// apply to). `play` uses [`ClockState`] instead, to actually track a
    /// running clock.
    #[must_use]
    pub(crate) fn flat_budget(&self) -> Budget {
        match self {
            TimeControl::MoveTime { per_move, .. } => Budget::time(*per_move),
            TimeControl::Clock { base, .. } => Budget::time(*base),
            TimeControl::Nodes(n) => Budget::nodes(*n),
            TimeControl::Depth(d) => Budget::depth(*d),
        }
    }
}

fn parse_u64(text: &str, what: &str) -> Result<u64, String> {
    text.parse()
        .map_err(|_| format!("invalid {what} value {text:?}"))
}

impl FromStr for TimeControl {
    type Err = String;

    /// Parses `"movetime=100"` (default grace), `"movetime=100+20"` (grace in
    /// milliseconds), `"clock=60000+1000"` (base plus increment, both in
    /// milliseconds; `"clock=60000"` means no increment), `"nodes=N"` or
    /// `"depth=D"`.
    fn from_str(s: &str) -> Result<Self, String> {
        let (key, value) = s.split_once('=').ok_or_else(|| {
            format!(
                "malformed time control {s:?}, expected movetime=<ms>[+<grace>], \
                 clock=<base_ms>[+<inc_ms>], nodes=<n> or depth=<d>"
            )
        })?;
        match key {
            "movetime" => {
                let (ms_text, grace) = match value.split_once('+') {
                    Some((ms, grace_ms)) => (
                        ms,
                        Duration::from_millis(parse_u64(grace_ms, "movetime grace")?),
                    ),
                    None => (value, DEFAULT_GRACE),
                };
                Ok(TimeControl::MoveTime {
                    per_move: Duration::from_millis(parse_u64(ms_text, "movetime")?),
                    grace,
                })
            }
            "clock" => {
                let (base_text, inc_ms) = match value.split_once('+') {
                    Some((b, i)) => (b, parse_u64(i, "clock increment")?),
                    None => (value, 0),
                };
                Ok(TimeControl::Clock {
                    base: Duration::from_millis(parse_u64(base_text, "clock base")?),
                    inc: Duration::from_millis(inc_ms),
                })
            }
            "nodes" => Ok(TimeControl::Nodes(parse_u64(value, "nodes")?)),
            "depth" => Ok(TimeControl::Depth(
                value
                    .parse()
                    .map_err(|_| format!("invalid depth value {value:?}"))?,
            )),
            other => Err(format!(
                "unknown time control {other:?}, expected 'movetime', 'clock', 'nodes' or 'depth'"
            )),
        }
    }
}

/// Per-side remaining time for a [`TimeControl::Clock`] game (`tk-play play`
/// only; `analyse` uses [`TimeControl::flat_budget`] instead, see there).
#[derive(Debug, Clone, Copy)]
pub(crate) struct ClockState {
    remaining: [Duration; 2],
    inc: Duration,
}

impl ClockState {
    /// Both sides start the game with `base`.
    #[must_use]
    pub(crate) fn new(base: Duration, inc: Duration) -> Self {
        ClockState {
            remaining: [base, base],
            inc,
        }
    }

    /// Time left on `color`'s clock.
    #[must_use]
    pub(crate) fn remaining(&self, color: Color) -> Duration {
        self.remaining[color.index()]
    }

    /// The budget `color` gets for their next move, from
    /// [`tk_clock::clock_budget_trivial`] (ADR 0013): `remaining / 20 +
    /// increment / 2`, the same estimator `crates/tk-protocol/src/server.rs`
    /// and `tk_clock::ClockManager::default` use.
    ///
    /// Not the position-aware `tk_clock::clock_budget` of ADR 0017 D5: the
    /// two were measured directly against each other by SPRT, same agent on
    /// both sides, and the estimator did not distinguish itself from this
    /// one (−2,2 Elo [−23,0, +18,6], 400 pairs at `clock=8000+80`, no SPRT
    /// decision;
    /// `experiments/log/2026-09-17-phase6-step2-rerun-adaptive-vs-trivial.md`
    /// §"Phase 6"), so the trivial manager
    /// stayed the default everywhere and `tk-play` follows it here too.
    #[must_use]
    pub(crate) fn budget(&self, color: Color) -> Budget {
        let budget = tk_clock::clock_budget_trivial(self.remaining(color), self.inc);
        Budget::time(budget)
    }

    /// Records that `color` spent `elapsed` on their move, crediting the
    /// increment afterwards. Returns `false` (leaving the clock untouched) if
    /// `elapsed` exceeded what was left plus `grace`: a timeout.
    #[must_use]
    pub(crate) fn apply(&mut self, color: Color, elapsed: Duration, grace: Duration) -> bool {
        let idx = color.index();
        if elapsed > self.remaining[idx] + grace {
            return false;
        }
        self.remaining[idx] = self.remaining[idx].saturating_sub(elapsed) + self.inc;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_movetime_with_and_without_grace() {
        assert_eq!(
            "movetime=500".parse::<TimeControl>().unwrap(),
            TimeControl::MoveTime {
                per_move: Duration::from_millis(500),
                grace: DEFAULT_GRACE,
            }
        );
        assert_eq!(
            "movetime=500+20".parse::<TimeControl>().unwrap(),
            TimeControl::MoveTime {
                per_move: Duration::from_millis(500),
                grace: Duration::from_millis(20),
            }
        );
    }

    #[test]
    fn parses_clock_with_and_without_increment() {
        assert_eq!(
            "clock=60000+1000".parse::<TimeControl>().unwrap(),
            TimeControl::Clock {
                base: Duration::from_millis(60_000),
                inc: Duration::from_millis(1_000),
            }
        );
        assert_eq!(
            "clock=60000".parse::<TimeControl>().unwrap(),
            TimeControl::Clock {
                base: Duration::from_millis(60_000),
                inc: Duration::ZERO,
            }
        );
    }

    #[test]
    fn parses_nodes_and_depth() {
        assert_eq!(
            "nodes=1000".parse::<TimeControl>().unwrap(),
            TimeControl::Nodes(1000)
        );
        assert_eq!(
            "depth=6".parse::<TimeControl>().unwrap(),
            TimeControl::Depth(6)
        );
    }

    #[test]
    fn rejects_garbage() {
        assert!("nonsense".parse::<TimeControl>().is_err());
        assert!("movetime=abc".parse::<TimeControl>().is_err());
        assert!("clock=1+abc".parse::<TimeControl>().is_err());
        assert!("banana=1".parse::<TimeControl>().is_err());
    }

    #[test]
    fn clock_state_counts_down_and_credits_increment() {
        let mut c = ClockState::new(Duration::from_secs(10), Duration::from_secs(1));
        assert!(c.apply(Color::White, Duration::from_secs(3), DEFAULT_GRACE));
        assert_eq!(c.remaining(Color::White), Duration::from_secs(8));
    }

    #[test]
    fn clock_state_reports_a_timeout_without_mutating() {
        let mut c = ClockState::new(Duration::from_millis(100), Duration::ZERO);
        assert!(!c.apply(Color::White, Duration::from_millis(200), DEFAULT_GRACE));
        assert_eq!(c.remaining(Color::White), Duration::from_millis(100));
    }
}
