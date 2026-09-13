//! Pentanomial statistics, Elo and SPRT (ADR 0010).

use std::fmt;

/// Outcome of one game from the point of view of one player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamePoints {
    /// The player lost the game (0 points).
    Loss,
    /// The game was drawn (½ point).
    Draw,
    /// The player won the game (1 point).
    Win,
}

impl GamePoints {
    /// Numeric value of the outcome: 0, 0.5 or 1.
    pub fn value(self) -> f64 {
        match self {
            GamePoints::Loss => 0.0,
            GamePoints::Draw => 0.5,
            GamePoints::Win => 1.0,
        }
    }

    /// The outcome from the opponent's point of view.
    pub fn flipped(self) -> GamePoints {
        match self {
            GamePoints::Loss => GamePoints::Win,
            GamePoints::Draw => GamePoints::Draw,
            GamePoints::Win => GamePoints::Loss,
        }
    }
}

/// Frequencies of the five possible pair outcomes for player A, indexed by
/// pair score 0, ½, 1, 1½, 2 (i.e. per-game score 0, ¼, ½, ¾, 1), plus
/// per-game win/draw/loss tallies (ADR 0010 §Estadística).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pentanomial {
    /// Number of pairs landing in each of the five score bins.
    pub counts: [u64; 5],
    /// Number of games won by A (counted per game, not per pair).
    pub wins: u64,
    /// Number of games drawn (counted per game, not per pair).
    pub draws: u64,
    /// Number of games lost by A (counted per game, not per pair).
    pub losses: u64,
}

impl Pentanomial {
    /// Creates an empty pentanomial.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records one pair: `first` is A's result in the first game of the
    /// pair (A plays white), `second` is A's result in the second game
    /// (A plays black), both from A's point of view.
    pub fn add_pair(&mut self, first: GamePoints, second: GamePoints) {
        for outcome in [first, second] {
            match outcome {
                GamePoints::Win => self.wins += 1,
                GamePoints::Draw => self.draws += 1,
                GamePoints::Loss => self.losses += 1,
            }
        }
        let pair_score = first.value() + second.value();
        let idx = (pair_score * 2.0) as usize;
        self.counts[idx] += 1;
    }

    /// Total number of pairs recorded.
    pub fn pairs(&self) -> u64 {
        self.counts.iter().sum()
    }

    /// Total number of games recorded (twice the number of pairs).
    pub fn games(&self) -> u64 {
        2 * self.pairs()
    }

    /// Mean per-game score `s` and per-pair variance `var`, after the
    /// regularisation of ADR 0010 (if any bin is zero, `1e-3` is added to
    /// every bin before computing). Returns `None` if [`Self::pairs`] is
    /// zero.
    pub fn score_and_variance(&self) -> Option<(f64, f64)> {
        if self.pairs() == 0 {
            return None;
        }
        let mut counts = [
            self.counts[0] as f64,
            self.counts[1] as f64,
            self.counts[2] as f64,
            self.counts[3] as f64,
            self.counts[4] as f64,
        ];
        if self.counts.contains(&0) {
            for c in counts.iter_mut() {
                *c += 1e-3;
            }
        }
        let n: f64 = counts.iter().sum();
        let mut s = 0.0;
        let mut s2 = 0.0;
        for (i, c) in counts.iter().enumerate() {
            let x = i as f64 / 4.0;
            s += c * x;
            s2 += c * x * x;
        }
        s /= n;
        s2 /= n;
        let var = s2 - s * s;
        Some((s, var))
    }

    /// Elo estimate with a 95 % confidence interval, derived from
    /// [`Self::score_and_variance`]. Returns `None` if [`Self::pairs`] is
    /// zero.
    pub fn elo(&self) -> Option<EloEstimate> {
        let (s, var) = self.score_and_variance()?;
        Some(elo_estimate(s, var, self.pairs()))
    }
}

impl fmt::Display for Pentanomial {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}, {}, {}, {}, {}]",
            self.counts[0], self.counts[1], self.counts[2], self.counts[3], self.counts[4]
        )
    }
}

/// Elo estimate with a 95 % confidence interval.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EloEstimate {
    /// Point estimate of the Elo difference.
    pub elo: f64,
    /// Lower bound of the 95 % confidence interval.
    pub low: f64,
    /// Upper bound of the 95 % confidence interval.
    pub high: f64,
}

fn fmt_signed(v: f64) -> String {
    if v.is_infinite() {
        if v > 0.0 {
            "+inf".to_string()
        } else {
            "-inf".to_string()
        }
    } else {
        format!("{}{:.1}", if v >= 0.0 { "+" } else { "-" }, v.abs())
    }
}

impl fmt::Display for EloEstimate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} [{}, {}]",
            fmt_signed(self.elo),
            fmt_signed(self.low),
            fmt_signed(self.high)
        )
    }
}

/// Converts a score `s` in `[0, 1]` to an Elo difference:
/// `-400 * log10(1/s - 1)`. Returns `-inf` for `s = 0` and `+inf` for
/// `s = 1`.
pub fn elo_from_score(s: f64) -> f64 {
    -400.0 * (1.0 / s - 1.0).log10()
}

/// Converts an Elo difference to a score in `[0, 1]`:
/// `1 / (1 + 10^(-elo/400))`.
pub fn score_from_elo(elo: f64) -> f64 {
    1.0 / (1.0 + 10f64.powf(-elo / 400.0))
}

/// Builds an [`EloEstimate`] from a mean score `s`, a per-pair variance
/// `var` and a number of pairs `n`: `s ± 1.96 * sqrt(var / n)`, the bounds
/// clamped to `[0, 1]` before being transformed by [`elo_from_score`].
pub fn elo_estimate(s: f64, var: f64, pairs: u64) -> EloEstimate {
    let n = pairs as f64;
    let margin = 1.96 * (var / n).sqrt();
    let low_s = (s - margin).clamp(0.0, 1.0);
    let high_s = (s + margin).clamp(0.0, 1.0);
    EloEstimate {
        elo: elo_from_score(s),
        low: elo_from_score(low_s),
        high: elo_from_score(high_s),
    }
}

/// SPRT parameters (defaults: `elo0 = 0`, `elo1 = 5`, `alpha = beta = 0.05`,
/// `min_pairs = 200`, ADR 0010 §Estadística).
///
/// `min_pairs` guards against the GSPRT approximation's LLR exploding on
/// tiny samples: [`Pentanomial::score_and_variance`]'s regularisation (a
/// small additive term on every bin when any bin is empty) can leave the
/// variance close to zero after just a couple of pairs, producing an LLR
/// far outside the decision bounds well before there is enough evidence.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sprt {
    /// Elo of the null hypothesis.
    pub elo0: f64,
    /// Elo of the alternative hypothesis.
    pub elo1: f64,
    /// Type I error rate.
    pub alpha: f64,
    /// Type II error rate.
    pub beta: f64,
    /// Minimum number of pairs before a decision (other than `Continue`)
    /// can be reached, regardless of the computed LLR.
    pub min_pairs: u64,
}

impl Default for Sprt {
    fn default() -> Self {
        Sprt {
            elo0: 0.0,
            elo1: 5.0,
            alpha: 0.05,
            beta: 0.05,
            min_pairs: 200,
        }
    }
}

/// Outcome of an SPRT test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SprtDecision {
    /// The lower bound was crossed: accept the null hypothesis (`elo0`).
    AcceptH0,
    /// The upper bound was crossed: accept the alternative hypothesis (`elo1`).
    AcceptH1,
    /// Neither bound was crossed yet: keep playing.
    Continue,
}

impl SprtDecision {
    /// Short string representation: `"H0"`, `"H1"` or `"continue"`.
    pub fn as_str(self) -> &'static str {
        match self {
            SprtDecision::AcceptH0 => "H0",
            SprtDecision::AcceptH1 => "H1",
            SprtDecision::Continue => "continue",
        }
    }
}

impl fmt::Display for SprtDecision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Current state of an SPRT test at a given pentanomial sample.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SprtStatus {
    /// Log-likelihood ratio.
    pub llr: f64,
    /// Lower bound (accept H0 if `llr <= lower`).
    pub lower: f64,
    /// Upper bound (accept H1 if `llr >= upper`).
    pub upper: f64,
    /// Decision at this sample.
    pub decision: SprtDecision,
}

impl Sprt {
    /// Lower bound of the LLR: `ln(beta / (1 - alpha))`.
    pub fn lower_bound(&self) -> f64 {
        (self.beta / (1.0 - self.alpha)).ln()
    }

    /// Upper bound of the LLR: `ln((1 - beta) / alpha)`.
    pub fn upper_bound(&self) -> f64 {
        ((1.0 - self.beta) / self.alpha).ln()
    }

    /// Computes the GSPRT status (Fishtest's logistic approximation) for a
    /// pentanomial sample: `LLR = N * (s1 - s0) * (2s - s0 - s1) / (2 *
    /// var)`, with `s0 = score_from_elo(elo0)`, `s1 = score_from_elo(elo1)`
    /// and `(s, var)` from [`Pentanomial::score_and_variance`]. With zero
    /// pairs the LLR is `0` and the decision is [`SprtDecision::Continue`].
    ///
    /// The `llr` field always reflects the formula above, but the decision
    /// stays [`SprtDecision::Continue`] while `p.pairs() < self.min_pairs`,
    /// however extreme the LLR: [`Pentanomial`]'s regularisation of empty
    /// bins can produce a near-zero variance (and hence a runaway LLR) on
    /// samples of just a few pairs.
    pub fn status(&self, p: &Pentanomial) -> SprtStatus {
        let lower = self.lower_bound();
        let upper = self.upper_bound();
        let pairs = p.pairs();
        let llr = match p.score_and_variance() {
            None => 0.0,
            Some((s, var)) => {
                if var == 0.0 {
                    0.0
                } else {
                    let s0 = score_from_elo(self.elo0);
                    let s1 = score_from_elo(self.elo1);
                    let n = pairs as f64;
                    n * (s1 - s0) * (2.0 * s - s0 - s1) / (2.0 * var)
                }
            }
        };
        let decision = if pairs < self.min_pairs {
            SprtDecision::Continue
        } else if llr <= lower {
            SprtDecision::AcceptH0
        } else if llr >= upper {
            SprtDecision::AcceptH1
        } else {
            SprtDecision::Continue
        };
        SprtStatus {
            llr,
            lower,
            upper,
            decision,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elo_from_score_roundtrip_and_extremes() {
        assert_eq!(elo_from_score(0.5), 0.0);
        let e = elo_from_score(0.7);
        let back = score_from_elo(e);
        assert!((back - 0.7).abs() < 1e-12);
        let neg_inf = elo_from_score(0.0);
        let pos_inf = elo_from_score(1.0);
        assert!(neg_inf.is_infinite() && neg_inf < 0.0);
        assert!(pos_inf.is_infinite() && pos_inf > 0.0);
    }

    #[test]
    fn central_cube_gives_zero_elo_with_symmetric_ci() {
        let mut p = Pentanomial::new();
        for _ in 0..100 {
            p.add_pair(GamePoints::Draw, GamePoints::Draw);
        }
        let (s, var) = p.score_and_variance().unwrap();
        assert!((s - 0.5).abs() < 1e-9);
        assert!(var < 1e-4);
        let estimate = p.elo().unwrap();
        assert!((estimate.elo - 0.0).abs() < 1e-9);
        assert!((estimate.low + estimate.high).abs() < 1e-6);
    }

    #[test]
    fn confidence_interval_narrows_with_more_pairs() {
        let small = Pentanomial {
            counts: [10, 20, 40, 20, 10],
            wins: 0,
            draws: 0,
            losses: 0,
        };
        let large = Pentanomial {
            counts: [100, 200, 400, 200, 100],
            wins: 0,
            draws: 0,
            losses: 0,
        };
        let e_small = small.elo().unwrap();
        let e_large = large.elo().unwrap();
        assert!((e_small.elo - e_large.elo).abs() < 1e-9);
        let width_small = e_small.high - e_small.low;
        let width_large = e_large.high - e_large.low;
        let ratio = width_small / width_large;
        assert!(
            (3.1..=3.3).contains(&ratio),
            "ratio {} out of expected range",
            ratio
        );
    }

    #[test]
    fn sprt_llr_matches_hand_computed_formula() {
        // No zero bin here, so no regularisation applies.
        let p = Pentanomial {
            counts: [5, 20, 50, 20, 5],
            wins: 0,
            draws: 0,
            losses: 0,
        };
        let (s, var) = p.score_and_variance().unwrap();
        assert!((s - 0.5).abs() < 1e-12);
        assert!((var - 0.05).abs() < 1e-12);

        let sprt = Sprt::default();
        let s0 = score_from_elo(sprt.elo0);
        let s1 = score_from_elo(sprt.elo1);
        let n = p.pairs() as f64;
        let expected_llr = n * (s1 - s0) * (2.0 * s - s0 - s1) / (2.0 * var);
        let status = sprt.status(&p);
        assert!((status.llr - expected_llr).abs() < 1e-12);

        // Clearly favourable sample (100 pairs): must cross the upper
        // bound. NOTE: the counts given in the task spec, [0, 5, 50, 30,
        // 15], yield an LLR (~2.38) below the default upper bound
        // (ln(0.95/0.05) ~= 2.944), so the sample stays in "continue"
        // rather than reaching AcceptH1. [0, 0, 20, 40, 40] is used
        // instead: same size (100 pairs), more decisively favourable, and
        // it does cross the upper bound (LLR ~= 6.09).
        let favourable = Pentanomial {
            counts: [0, 0, 20, 40, 40],
            wins: 0,
            draws: 0,
            losses: 0,
        };
        // Only 100 pairs, below the default `min_pairs` (200): disable the
        // gate here since this test is about the LLR formula and bound
        // crossing, not about `min_pairs` itself (see the dedicated
        // `min_pairs_*` tests below).
        let sprt_no_min = Sprt {
            min_pairs: 0,
            ..sprt
        };
        assert_eq!(
            sprt_no_min.status(&favourable).decision,
            SprtDecision::AcceptH1
        );

        // Neutral sample repeated to a large number of pairs: must cross
        // the lower bound. NOTE: the task spec's [100, 200, 400, 200, 100]
        // (1000 pairs) only reaches an LLR of about -0.35, far short of the
        // lower bound (~-2.944) — since s == s0 exactly here, the LLR grows
        // linearly but slowly (per-pair drift ~ -0.000345), requiring
        // roughly 8500+ pairs to cross. [900, 1800, 3600, 1800, 900] (9000
        // pairs, same [10, 20, 40, 20, 10] proportions scaled by 90) is
        // used instead, which does cross the lower bound.
        let neutral_large = Pentanomial {
            counts: [900, 1800, 3600, 1800, 900],
            wins: 0,
            draws: 0,
            losses: 0,
        };
        assert_eq!(sprt.status(&neutral_large).decision, SprtDecision::AcceptH0);
    }

    #[test]
    fn min_pairs_blocks_decision_on_tiny_sample_with_exploding_llr() {
        // Regression test for the bug observed in a real run: 2 pairs with
        // pentanomial [2, 0, 0, 0, 0] made `score_and_variance`'s
        // regularisation collapse the variance almost to zero, sending the
        // LLR to about -7.7 (well past the lower bound) after essentially
        // no evidence. With the default `min_pairs` (200) the decision must
        // stay `Continue`, even though the raw LLR already crosses the
        // bound.
        let tiny = Pentanomial {
            counts: [2, 0, 0, 0, 0],
            wins: 0,
            draws: 0,
            losses: 2,
        };
        let sprt = Sprt::default();
        assert_eq!(sprt.min_pairs, 200);
        let status = sprt.status(&tiny);
        assert_eq!(status.decision, SprtDecision::Continue);
        // The reported LLR is still the one from the formula (not clamped),
        // and it is indeed far past the lower bound, which is exactly why
        // the gate is needed.
        assert!(status.llr < status.lower);
    }

    #[test]
    fn min_pairs_does_not_change_decisions_on_large_samples() {
        // Large samples that already crossed a bound before `min_pairs` was
        // introduced must keep deciding the same way once past the
        // threshold.
        let sprt = Sprt::default();
        assert_eq!(sprt.min_pairs, 200);

        let neutral_large = Pentanomial {
            counts: [900, 1800, 3600, 1800, 900],
            wins: 0,
            draws: 0,
            losses: 0,
        };
        assert_eq!(neutral_large.pairs(), 9000);
        assert_eq!(sprt.status(&neutral_large).decision, SprtDecision::AcceptH0);

        let favourable_large = Pentanomial {
            counts: [0, 0, 60, 120, 120],
            wins: 0,
            draws: 0,
            losses: 0,
        };
        assert_eq!(favourable_large.pairs(), 300);
        assert_eq!(
            sprt.status(&favourable_large).decision,
            SprtDecision::AcceptH1
        );
    }

    #[test]
    fn min_pairs_zero_restores_previous_behaviour() {
        // With `min_pairs = 0` the gate is off and the tiny sample from
        // `min_pairs_blocks_decision_on_tiny_sample_with_exploding_llr`
        // decides immediately, exactly as it did before this field existed.
        let tiny = Pentanomial {
            counts: [2, 0, 0, 0, 0],
            wins: 0,
            draws: 0,
            losses: 2,
        };
        let sprt = Sprt {
            min_pairs: 0,
            ..Sprt::default()
        };
        let status = sprt.status(&tiny);
        assert_eq!(status.decision, SprtDecision::AcceptH0);
        assert!(status.llr <= status.lower);
    }

    #[test]
    fn sprt_bounds_match_default_alpha_beta() {
        let sprt = Sprt::default();
        let expected_lower = (0.05f64 / 0.95).ln();
        let expected_upper = (0.95f64 / 0.05).ln();
        assert!((sprt.lower_bound() - expected_lower).abs() < 1e-12);
        assert!((sprt.upper_bound() - expected_upper).abs() < 1e-12);
    }

    #[test]
    fn add_pair_fills_correct_bins_and_tallies() {
        let mut p = Pentanomial::new();
        p.add_pair(GamePoints::Win, GamePoints::Loss);
        p.add_pair(GamePoints::Loss, GamePoints::Win);
        p.add_pair(GamePoints::Win, GamePoints::Win);
        p.add_pair(GamePoints::Loss, GamePoints::Draw);

        assert_eq!(p.counts[2], 2); // (Win, Loss) and (Loss, Win)
        assert_eq!(p.counts[4], 1); // (Win, Win)
        assert_eq!(p.counts[1], 1); // (Loss, Draw)

        assert_eq!(p.wins, 4);
        assert_eq!(p.draws, 1);
        assert_eq!(p.losses, 3);

        assert_eq!(p.pairs(), 4);
        assert_eq!(p.games(), 8);
    }

    #[test]
    fn display_formats() {
        let estimate = EloEstimate {
            elo: 12.34,
            low: -1.0,
            high: 25.6,
        };
        assert_eq!(format!("{}", estimate), "+12.3 [-1.0, +25.6]");

        let p = Pentanomial {
            counts: [1, 2, 3, 4, 5],
            wins: 0,
            draws: 0,
            losses: 0,
        };
        assert_eq!(format!("{}", p), "[1, 2, 3, 4, 5]");
    }
}
