//! An agent that plays a uniformly random legal move.

use tk_core::{Agent, AgentReport, Budget, Position, Ruleset, Score};

use crate::rng::Rng;

/// Plays a uniformly random legal move.
///
/// Reproducible: the same seed always produces the same game against the
/// same opponents, because [`Agent::new_game`] resets the generator.
#[derive(Debug, Clone)]
pub struct RandomAgent {
    seed: u64,
    rng: Rng,
    /// The rule set given by the last [`Agent::new_game`] call.
    ///
    /// The arena always calls `new_game` before `choose`; if `choose` is
    /// called without it, this falls back to [`Ruleset::kazakh`].
    rs: Ruleset,
}

impl RandomAgent {
    /// Creates an agent seeded with `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        RandomAgent {
            seed,
            rng: Rng::new(seed),
            rs: Ruleset::kazakh(),
        }
    }
}

impl Agent for RandomAgent {
    fn name(&self) -> &str {
        "random"
    }

    fn new_game(&mut self, rs: &Ruleset) {
        self.rng = Rng::new(self.seed);
        self.rs = *rs;
    }

    fn choose(&mut self, pos: &Position, _history: &[u64], _budget: Budget) -> AgentReport {
        let moves = pos.legal_move_list(&self.rs);
        debug_assert!(
            !moves.is_empty(),
            "choose called on a position with no moves"
        );
        let idx = self.rng.below(moves.len() as u32) as usize;
        AgentReport::trivial(moves[idx], Score::ZERO)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_core::Ruleset;

    fn play_n_moves(seed: u64, n: usize) -> Vec<tk_core::Move> {
        let rs = Ruleset::kazakh();
        let mut agent = RandomAgent::new(seed);
        agent.new_game(&rs);
        let mut pos = Position::initial(&rs);
        let mut chosen = Vec::with_capacity(n);
        for _ in 0..n {
            if pos.is_terminal(&rs).is_some() {
                break;
            }
            let report = agent.choose(&pos, &[], Budget::depth(1));
            assert!(pos.legal_move_list(&rs).contains(report.best_move));
            pos.make_move(&rs, report.best_move);
            chosen.push(report.best_move);
        }
        chosen
    }

    #[test]
    fn same_seed_is_reproducible() {
        assert_eq!(play_n_moves(7, 20), play_n_moves(7, 20));
    }

    #[test]
    fn different_seeds_eventually_differ() {
        assert_ne!(play_n_moves(1, 20), play_n_moves(2, 20));
    }
}
