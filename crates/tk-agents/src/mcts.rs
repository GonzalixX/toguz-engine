//! Baseline MCTS/UCT agent (`uct`), wrapping [`tk_search::mcts::MctsSearcher`]
//! with a network-free [`UniformRollout`] evaluator behind the
//! [`tk_core::Agent`] contract (ADR 0016 D2).

use tk_core::{Agent, AgentReport, Budget, Position, Ruleset, Score};
use tk_search::mcts::{MctsOptions, MctsSearcher, Selection, UniformRollout};

/// Simulations run per move when the caller's [`Budget`] does not itself cap
/// the node count (e.g. [`Budget::UNLIMITED`] or a depth-only budget, which
/// MCTS ignores, ADR 0016 D2). Every agent must terminate on its own (ADR
/// 0009).
pub const DEFAULT_SIMULATIONS: u32 = 200;

/// Default UCT exploration constant.
pub const DEFAULT_C: f32 = std::f32::consts::SQRT_2;

/// Baseline Monte-Carlo tree search agent: [`Selection::Uct`] plus
/// [`UniformRollout`], no network (ADR 0016 D2, the Fase 5 reference agent).
///
/// [`Agent::name`] always reports `"uct"`, the canonical name; `"mcts"` is
/// accepted as an alias only when parsing an [`crate::AgentSpec`]
/// (`crate::spec::build`), not a distinct agent.
pub struct MctsAgent {
    seed: u64,
    opts: MctsOptions,
    searcher: MctsSearcher<UniformRollout>,
    rs: Ruleset,
}

impl MctsAgent {
    /// Creates an agent that runs `simulations` per move (unless a smaller
    /// [`Budget::nodes`] applies) with UCT exploration constant `c`, and a
    /// [`UniformRollout`] seeded with `seed`.
    #[must_use]
    pub fn new(simulations: u32, c: f32, seed: u64) -> Self {
        let opts = MctsOptions {
            selection: Selection::Uct { c },
            simulations,
        };
        MctsAgent {
            seed,
            opts,
            searcher: MctsSearcher::new(UniformRollout::new(seed), opts),
            rs: Ruleset::kazakh(),
        }
    }
}

impl Agent for MctsAgent {
    fn name(&self) -> &str {
        "uct"
    }

    fn new_game(&mut self, rs: &Ruleset) {
        self.rs = *rs;
        // Rebuilds the tree evaluator's rollout generator from the
        // agent's own seed, so the same seed always plays the same game
        // (crate-level contract, `tk-agents` lib doc comment) regardless of
        // how many moves a previous game asked this agent to choose.
        self.searcher = MctsSearcher::new(UniformRollout::new(self.seed), self.opts);
    }

    fn choose(&mut self, pos: &Position, budget: Budget) -> AgentReport {
        let report = self.searcher.search(pos, &self.rs, budget);
        let pv = if report.pv.is_empty() {
            vec![report.best_move]
        } else {
            report.pv
        };
        let score = Score(
            (report.root_value * f32::from(self.rs.total_stones()) * f32::from(Score::PER_STONE))
                .round() as i16,
        );
        AgentReport {
            best_move: report.best_move,
            score,
            pv,
            nodes: report.nodes,
            depth: report.depth,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_core::{Budget, Position, Ruleset};

    #[test]
    fn always_plays_a_legal_move() {
        let rs = Ruleset::kazakh();
        let mut agent = MctsAgent::new(DEFAULT_SIMULATIONS, DEFAULT_C, 1);
        agent.new_game(&rs);
        let pos = Position::initial(&rs);
        let report = agent.choose(&pos, Budget::depth(4));
        assert!(pos.legal_move_list(&rs).contains(report.best_move));
    }

    #[test]
    fn nodes_budget_caps_reported_nodes() {
        let rs = Ruleset::kazakh();
        let mut agent = MctsAgent::new(DEFAULT_SIMULATIONS, DEFAULT_C, 1);
        agent.new_game(&rs);
        let pos = Position::initial(&rs);
        let report = agent.choose(&pos, Budget::nodes(50));
        assert!(report.nodes <= 50);
    }

    #[test]
    fn unlimited_budget_terminates() {
        let rs = Ruleset::kazakh();
        let mut agent = MctsAgent::new(DEFAULT_SIMULATIONS, DEFAULT_C, 1);
        agent.new_game(&rs);
        let pos = Position::initial(&rs);
        let report = agent.choose(&pos, Budget::UNLIMITED);
        assert!(pos.legal_move_list(&rs).contains(report.best_move));
        assert_eq!(report.nodes, u64::from(DEFAULT_SIMULATIONS));
    }

    #[test]
    fn new_game_resets_the_rollout_generator() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let mut a = MctsAgent::new(64, DEFAULT_C, 5);
        a.new_game(&rs);
        let first = a.choose(&pos, Budget::nodes(64));
        a.new_game(&rs);
        let second = a.choose(&pos, Budget::nodes(64));
        assert_eq!(first.best_move, second.best_move);
    }
}
