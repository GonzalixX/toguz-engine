//! Per-move time budgeting from a player's remaining clock (ADR 0013, ADR
//! 0017 D5).
//!
//! The formula itself is expressed in whole milliseconds
//! ([`clock_budget_ms`]/[`clock_budget_trivial_ms`]) because that is how it
//! was calibrated and how `tk-protocol`'s wire format carries clock times;
//! [`clock_budget`]/[`clock_budget_trivial`] are the `Duration`-friendly
//! public wrappers every other caller in this workspace actually uses.

use std::time::Duration;

/// Safety margin (ADR 0013): a [`clock_budget`]/[`clock_budget_trivial`]
/// budget never leaves the clock with less than this much time.
const MARGIN_MS: u64 = 30;

/// No single move is ever allotted more than this fraction of the time
/// currently on the clock (ADR 0017 D5), regardless of what the
/// moves-remaining estimate below says.
///
/// The estimator is fit on `greedy-eval` self-play (see
/// `crates/tk-arena/examples/time_calibration.rs`), and self-play is not the
/// real game: a bestemshi calibration run produced a bucket of near-empty
/// boards that averaged 214.5 moves left (p90 411) despite the stones-based
/// estimate for that bucket being in the single digits — endgames that grind
/// on far longer than the position's stone count suggests are a real,
/// observed failure mode of the estimator, not a hypothetical one. Capping
/// the share at a third of what is left bounds the damage from that case to
/// a few moves instead of the whole clock, at the cost of never spending
/// more than three moves' worth of budget on any one move even when the
/// estimator is confident (which is the correct trade-off: a bad estimate
/// that costs a fraction of the clock is recoverable, one that loses on time
/// is not).
const MAX_SHARE_DEN: u64 = 3;

/// Coefficients of the moves-left-for-the-side-to-move estimator (ADR 0017
/// D5), fit by weighted least squares on ~600 `greedy-eval` self-play games
/// per rule set at `frac = stones_on_board / total_stones`
/// (`crates/tk-arena/examples/time_calibration.rs`; full tables in the task
/// report). Kazakh — the rule set the official controls this estimator
/// targets are actually played under (brief §2.1) — bucketed by stones on
/// board in steps of 10, counting moves left *for the side that was to move*
/// at each recorded ply (not total plies for both sides):
///
/// ```text
/// stones  frac    moves_left (mean, weighted fit)
///      0  0.000   4.8    5.0
///     10  0.062  11.4   12.1
///     20  0.123  19.9   19.2
///     30  0.185  26.3   26.3
///     40  0.247  32.8   33.4
/// ```
///
/// giving `moves_left ≈ 5 + 115 * frac` for `frac` below the plateau. Above
/// `frac ≈ 0.3` the observed curve stops climbing and flattens instead
/// (buckets 70..160 stones average 38.5..43.9 moves left, weighted mean
/// 39.6): captures are heaviest early, so even a nearly full board rarely
/// needs much more than ~40 more moves by one side, and extrapolating the
/// line to `frac = 1` (120 moves) would badly overshoot. The same fit on
/// kozdatu (98 stones) is close to linear over its whole range with a
/// similar slope and no plateau reached by `frac = 1`, and bestemshi (50
/// stones) is far noisier at low `frac` (see [`MAX_SHARE_DEN`]) — this is
/// evidence the relationship is monotonic and real, not that one fixed
/// curve is precise for every rule set. `kazakh`/`kyrgyz` is what this
/// estimator is calibrated and justified for.
const MOVES_LEFT_INTERCEPT: f64 = 5.0;
/// See [`MOVES_LEFT_INTERCEPT`].
const MOVES_LEFT_SLOPE: f64 = 115.0;
/// See [`MOVES_LEFT_INTERCEPT`]; the plateau the fitted line is capped at.
const MOVES_LEFT_CAP: f64 = 40.0;

/// Estimates how many more moves `stones_on_board` (out of `total_stones`
/// for this rule set) leaves for the side to move, from the fit documented
/// on [`MOVES_LEFT_INTERCEPT`]. Never less than 1, so it is always safe to
/// divide by.
#[must_use]
fn estimate_moves_left(stones_on_board: u16, total_stones: u16) -> u64 {
    let frac = f64::from(stones_on_board) / f64::from(total_stones.max(1));
    let moves = (MOVES_LEFT_INTERCEPT + MOVES_LEFT_SLOPE * frac).min(MOVES_LEFT_CAP);
    (moves.round() as u64).max(1)
}

/// The trivial time manager of ADR 0013: allots `remaining / 20 +
/// increment / 2` milliseconds, capped so at least a 30 ms safety margin is
/// left on the clock, and never less than one millisecond. It assumes
/// exactly 20 moves are always left, regardless of the position — the flaw
/// [`clock_budget_ms`] (ADR 0017 D5) was meant to fix.
///
/// It is the default again (`crates/tk-protocol/src/server.rs`,
/// `tk_clock::ClockManager::default`) after the two were measured directly
/// against each other by SPRT, same agent on both sides, and
/// [`clock_budget_ms`] did not distinguish itself from this one: −2,2 Elo
/// [−23,0, +18,6], 400 pairs at `clock=8000+80`, no SPRT decision
/// (`experiments/log/2026-09-17-phase6-step2-rerun-adaptive-vs-trivial.md`
/// §"Phase 6"). [`clock_budget_ms`] stays implemented
/// and reachable by name (`ClockManager::Adaptive`) because its calibration
/// on real self-play data is still valid work, not because it is expected to
/// win a rematch.
#[must_use]
fn clock_budget_trivial_ms(remaining_ms: u64, inc_ms: u64) -> u64 {
    let share = remaining_ms / 20 + inc_ms / 2;
    let cap = remaining_ms.saturating_sub(MARGIN_MS);
    share.min(cap).max(1)
}

/// The time manager of ADR 0017 D5: estimates how many moves are left for
/// the side to move from `stones_on_board` (see `estimate_moves_left`), out
/// of `total_stones` for the rule set in play (e.g.
/// [`tk_core::Ruleset::total_stones`]), and divides `remaining_ms` by that
/// estimate. Stones only ever leave the board (to a kazan or a tuzdik),
/// never return, so `stones_on_board` is a monotonic, `O(1)` proxy for how
/// much of the game is left — unlike [`clock_budget_trivial_ms`], which
/// assumes a constant regardless of the position.
///
/// Uses the increment in full, not halved as [`clock_budget_trivial_ms`] did
/// for no documented reason: the caller (`tk-arena`'s `play_game`) credits
/// `inc_ms` back to the clock after the move regardless of how much of the
/// budget was spent, so spending it as part of this move's thinking time
/// costs nothing beyond what `MARGIN_MS` (30 ms) and `MAX_SHARE_DEN` (3)
/// already guard against.
///
/// Capped so at least `MARGIN_MS` worth of margin is left on the clock,
/// never more than `remaining_ms / MAX_SHARE_DEN` regardless of the
/// estimate, and never less than one millisecond.
///
/// No longer the default anywhere (see [`clock_budget_trivial_ms`]'s doc
/// comment for the SPRT result that reverted it): `tk-protocol`'s own
/// `crate::server` went back to [`clock_budget_trivial_ms`], and
/// `tk_clock::ClockManager::Adaptive` — the only way to still
/// select this estimator — is opt-in.
#[must_use]
fn clock_budget_ms(remaining_ms: u64, inc_ms: u64, stones_on_board: u16, total_stones: u16) -> u64 {
    let moves_left = estimate_moves_left(stones_on_board, total_stones);
    let share = remaining_ms / moves_left + inc_ms;
    let margin_cap = remaining_ms.saturating_sub(MARGIN_MS);
    let share_cap = remaining_ms / MAX_SHARE_DEN;
    share.min(margin_cap).min(share_cap).max(1)
}

/// `Duration`-friendly `clock_budget_ms`: the single source of truth for
/// the position-aware time manager of ADR 0017 D5 (`tk_clock::ClockManager::Adaptive`).
/// `remaining` and `inc` are rounded down to whole milliseconds, same as the
/// underlying formula.
#[must_use]
pub fn clock_budget(
    remaining: Duration,
    inc: Duration,
    stones_on_board: u16,
    total_stones: u16,
) -> Duration {
    let ms = clock_budget_ms(
        remaining.as_millis() as u64,
        inc.as_millis() as u64,
        stones_on_board,
        total_stones,
    );
    Duration::from_millis(ms)
}

/// `Duration`-friendly `clock_budget_trivial_ms`: the single source of
/// truth for the trivial time manager of ADR 0013
/// (`tk_clock::ClockManager::Trivial`, the default).
#[must_use]
pub fn clock_budget_trivial(remaining: Duration, inc: Duration) -> Duration {
    let ms = clock_budget_trivial_ms(remaining.as_millis() as u64, inc.as_millis() as u64);
    Duration::from_millis(ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_budget_trivial_examples() {
        assert_eq!(
            clock_budget_trivial(Duration::from_millis(60_000), Duration::from_millis(1_000)),
            Duration::from_millis(3_500)
        );
        assert_eq!(
            clock_budget_trivial(Duration::from_millis(20), Duration::ZERO),
            Duration::from_millis(1)
        );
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
    fn clock_budget_never_spends_more_than_a_fair_share_of_one_move() {
        for remaining_ms in [100u64, 1_000, 60_000, 1_000_000] {
            for inc_ms in [0u64, remaining_ms, remaining_ms * 100] {
                for stones in [0u16, 20, 81, 162] {
                    let budget = clock_budget_ms(remaining_ms, inc_ms, stones, 162);
                    assert!(
                        budget <= remaining_ms / MAX_SHARE_DEN || remaining_ms < MAX_SHARE_DEN,
                        "budget {budget} exceeds a {MAX_SHARE_DEN}th of {remaining_ms}ms \
                         (inc={inc_ms}ms, stones={stones})"
                    );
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
}
