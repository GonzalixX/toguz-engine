//! Per-side remaining time for a running [`tk_clock::TimeControl::Clock`] game.
//!
//! `--tc` parsing and the [`tk_clock::TimeControl`] type itself live in
//! `tk-clock`; this module only keeps the bookkeeping `tk-play` needs on top
//! of it. `tk-play` implements only [`tk_clock::ClockManager::Trivial`], the
//! per-move share of `ClockState::budget` comes from
//! [`tk_clock::clock_budget_trivial`] (ADR 0013).

use std::time::Duration;

use tk_core::{Budget, Color};

/// Per-side remaining time for a [`tk_clock::TimeControl::Clock`] game
/// (`tk-play play` and `serve`; `analyse` uses a flat per-position budget
/// instead, see `analyse::flat_budget`).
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

    const GRACE: Duration = tk_clock::TimeControl::DEFAULT_GRACE;

    #[test]
    fn clock_state_counts_down_and_credits_increment() {
        let mut c = ClockState::new(Duration::from_secs(10), Duration::from_secs(1));
        assert!(c.apply(Color::White, Duration::from_secs(3), GRACE));
        assert_eq!(c.remaining(Color::White), Duration::from_secs(8));
    }

    #[test]
    fn clock_state_reports_a_timeout_without_mutating() {
        let mut c = ClockState::new(Duration::from_millis(100), Duration::ZERO);
        assert!(!c.apply(Color::White, Duration::from_millis(200), GRACE));
        assert_eq!(c.remaining(Color::White), Duration::from_millis(100));
    }
}
