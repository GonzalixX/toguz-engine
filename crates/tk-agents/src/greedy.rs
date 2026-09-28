//! One-ply greedy agents: capture count and static evaluation.

use tk_core::{Agent, AgentReport, Budget, Move, MoveList, Position, Ruleset, Score};
use tk_eval::{evaluate, terminal_score, Weights};

use crate::rng::Rng;

/// Picks the move with the largest `score_fn` value, breaking ties uniformly
/// at random with single-pass reservoir sampling.
///
/// `score_fn(m)` must be pure and depend only on `m`; it is called exactly
/// once per move in `moves`.
fn argmax_with_random_tiebreak<T: PartialOrd + Copy>(
    rng: &mut Rng,
    moves: &MoveList,
    mut score_fn: impl FnMut(Move) -> T,
) -> (Move, T) {
    debug_assert!(!moves.is_empty(), "argmax over an empty move list");
    let mut best_move = moves[0];
    let mut best_value = score_fn(best_move);
    let mut ties: u32 = 1;
    for &m in moves.iter().skip(1) {
        let value = score_fn(m);
        if value > best_value {
            best_value = value;
            best_move = m;
            ties = 1;
        } else if value == best_value {
            ties += 1;
            if rng.below(ties) == 0 {
                best_move = m;
            }
        }
    }
    (best_move, best_value)
}

/// Plays the move that captures the most stones this ply, one ply deep.
///
/// "Capture" is measured as the net swing of `kazan(mover) - kazan(rival)`
/// caused by the move, so a stone landing in the rival's tuzdik during our
/// own sowing (which credits the rival's kazan) is counted against us.
#[derive(Debug, Clone)]
pub struct GreedyCapture {
    seed: u64,
    rng: Rng,
    rs: Ruleset,
}

impl GreedyCapture {
    /// Creates an agent seeded with `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        GreedyCapture {
            seed,
            rng: Rng::new(seed),
            rs: Ruleset::kazakh(),
        }
    }
}

impl Agent for GreedyCapture {
    fn name(&self) -> &str {
        "greedy-capture"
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
        let mover = pos.side();
        let rival = mover.opponent();
        let before = i32::from(pos.kazan(mover)) - i32::from(pos.kazan(rival));

        let (best_move, best_gain) = argmax_with_random_tiebreak(&mut self.rng, &moves, |m| {
            let mut child = *pos;
            child.make_move(&self.rs, m);
            let after = i32::from(child.kazan(mover)) - i32::from(child.kazan(rival));
            after - before
        });

        AgentReport {
            best_move,
            score: Score::from_stones(best_gain as i16),
            pv: vec![best_move],
            nodes: moves.len() as u64,
            depth: 1,
        }
    }
}

/// Plays the move that maximises a static evaluation one ply deep, using the
/// exact score for moves that end the game.
#[derive(Debug, Clone)]
pub struct GreedyEval {
    seed: u64,
    rng: Rng,
    rs: Ruleset,
    weights: Weights,
}

impl GreedyEval {
    /// Creates an agent seeded with `seed`, using `weights` for its
    /// evaluation.
    #[must_use]
    pub fn new(seed: u64, weights: Weights) -> Self {
        GreedyEval {
            seed,
            rng: Rng::new(seed),
            rs: Ruleset::kazakh(),
            weights,
        }
    }
}

impl Agent for GreedyEval {
    fn name(&self) -> &str {
        "greedy-eval"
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
        let mover = pos.side();

        let (best_move, best_score) = argmax_with_random_tiebreak(&mut self.rng, &moves, |m| {
            let mut child = *pos;
            child.make_move(&self.rs, m);
            match child.is_terminal(&self.rs) {
                Some(outcome) => terminal_score(&outcome, mover),
                None => -evaluate(&child, &self.rs, &self.weights),
            }
        });

        AgentReport {
            best_move,
            score: best_score,
            pv: vec![best_move],
            nodes: moves.len() as u64,
            depth: 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_core::{Color, Termination};

    #[test]
    fn greedy_capture_avoids_the_non_capturing_opening_pit() {
        let rs = Ruleset::kazakh();
        let mut agent = GreedyCapture::new(0);
        agent.new_game(&rs);
        let pos = Position::initial(&rs);
        let report = agent.choose(&pos, &[], Budget::depth(1));
        assert_ne!(pos.move_to_notation(&rs, report.best_move), "19");
        assert_eq!(report.score, Score::from_stones(10));
    }

    #[test]
    fn greedy_capture_plays_a_full_legal_game_against_random() {
        use crate::random::RandomAgent;

        let rs = Ruleset::kazakh();
        let mut white = RandomAgent::new(1);
        let mut black = GreedyCapture::new(2);
        white.new_game(&rs);
        black.new_game(&rs);
        let mut pos = Position::initial(&rs);

        for _ in 0..500 {
            if pos.is_terminal(&rs).is_some() {
                break;
            }
            let report = match pos.side() {
                Color::White => white.choose(&pos, &[], Budget::depth(1)),
                Color::Black => black.choose(&pos, &[], Budget::depth(1)),
            };
            assert!(pos.legal_move_list(&rs).contains(report.best_move));
            pos.make_move(&rs, report.best_move);
            assert!(pos.conserves_stones(&rs));
        }
    }

    #[test]
    fn greedy_eval_prefers_the_winning_move() {
        let rs = Ruleset::kazakh();
        // White to move with 80 stones in the kazan; pit 9 holds 2 stones and
        // sows onto Black's pit 1, which holds 1: the last stone lands there,
        // making 2 (even) and capturing, reaching 82 -- a threshold win.
        // Pit 1 just moves a single stone forward without capturing.
        let mut pits = [0u8; 18];
        pits[0] = 1;
        pits[8] = 2;
        pits[9] = 1;
        pits[17] = 4; // keep Black with a legal move regardless
        let pos = Position::from_parts(&rs, &pits, [80, 74], [0, 0], Color::White, 10);

        let mut agent = GreedyEval::new(0, Weights::default());
        agent.new_game(&rs);
        let report = agent.choose(&pos, &[], Budget::depth(1));

        assert_eq!(pos.move_to_notation(&rs, report.best_move), "91");
        assert!(report.score > Score::ZERO);
        assert!(report.score >= Score::from_stones(2));
    }

    #[test]
    fn greedy_eval_same_seed_is_reproducible() {
        let rs = Ruleset::kazakh();
        let mut agent_a = GreedyEval::new(5, Weights::default());
        let mut agent_b = GreedyEval::new(5, Weights::default());
        agent_a.new_game(&rs);
        agent_b.new_game(&rs);
        let mut pos_a = Position::initial(&rs);
        let mut pos_b = Position::initial(&rs);

        for _ in 0..20 {
            if pos_a.is_terminal(&rs).is_some() {
                break;
            }
            let ra = agent_a.choose(&pos_a, &[], Budget::depth(1));
            let rb = agent_b.choose(&pos_b, &[], Budget::depth(1));
            assert_eq!(ra.best_move, rb.best_move);
            pos_a.make_move(&rs, ra.best_move);
            pos_b.make_move(&rs, rb.best_move);
        }
    }

    #[test]
    fn termination_score_matches_outcome() {
        // Sanity: `Termination` import is exercised through `is_terminal`
        // above; this keeps the import from being flagged unused in case the
        // other tests change.
        let outcome = tk_core::Outcome::from_score((82, 70), Termination::Threshold);
        assert_eq!(
            terminal_score(&outcome, Color::White),
            Score::from_stones(12)
        );
    }
}
