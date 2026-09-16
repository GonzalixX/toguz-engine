//! Alpha-beta search agent (`ab`), wrapping [`tk_search::Searcher`] behind
//! the [`tk_core::Agent`] contract (ADR 0011).

use tk_core::{Agent, AgentReport, Budget, Position, Ruleset};
use tk_eval::Weights;
use tk_search::{Options, Searcher};

/// Depth used when [`AbAgent::choose`] is given a budget with no limit at
/// all (neither time, nodes nor depth) and no `depth_cap` was configured
/// either. Every agent must terminate on its own (ADR 0009).
pub const DEFAULT_DEPTH: u8 = 6;

/// Classical alpha-beta agent: iterative deepening PVS/MTD(f) over
/// [`tk_eval::evaluate`].
pub struct AbAgent {
    searcher: Searcher,
    rs: Ruleset,
    depth_cap: Option<u8>,
}

impl AbAgent {
    /// Creates an agent with `weights` and search `opts`.
    ///
    /// `depth_cap`, when set, is combined with the depth given to
    /// [`Agent::choose`] by taking the smaller of the two (an agent-level
    /// ceiling on top of whatever the caller asks for).
    #[must_use]
    pub fn new(weights: Weights, opts: Options, depth_cap: Option<u8>) -> Self {
        AbAgent {
            searcher: Searcher::new(weights, opts),
            rs: Ruleset::kazakh(),
            depth_cap,
        }
    }

    /// Adds a tablebase probe loaded from `root` (ADR 0014 Paso 4). Lazy: no
    /// I/O happens until [`Agent::choose`] actually searches a covered
    /// position.
    #[must_use]
    pub fn with_tablebase(mut self, root: impl Into<std::path::PathBuf>) -> Self {
        self.searcher.load_tablebase(root);
        self
    }

    /// Loads an NNUE network from `path` for leaf evaluation (Fase 4 Paso 5).
    /// Unlike `with_tablebase`, this can fail: the network's shape/metadata is
    /// validated as soon as the file is read.
    ///
    /// # Errors
    /// See `tk_nnue::quant::QuantizedNetwork::load`.
    pub fn with_nnue(
        mut self,
        path: impl AsRef<std::path::Path>,
    ) -> Result<Self, tk_nnue::quant::NnueError> {
        self.searcher.load_nnue(path)?;
        Ok(self)
    }

    /// Combines `budget` with `self.depth_cap`, then falls back to
    /// [`DEFAULT_DEPTH`] if the result still has no limit at all.
    fn effective_budget(&self, budget: Budget) -> Budget {
        let depth = match (budget.depth, self.depth_cap) {
            (Some(b), Some(c)) => Some(b.min(c)),
            (Some(b), None) => Some(b),
            (None, Some(c)) => Some(c),
            (None, None) => None,
        };
        let mut effective = Budget { depth, ..budget };
        if effective.time.is_none() && effective.nodes.is_none() && effective.depth.is_none() {
            effective.depth = Some(DEFAULT_DEPTH);
        }
        effective
    }
}

impl Agent for AbAgent {
    fn name(&self) -> &str {
        if self.searcher.nnue_loaded() {
            "ab-nnue"
        } else {
            "ab"
        }
    }

    fn new_game(&mut self, rs: &Ruleset) {
        self.rs = *rs;
        self.searcher.new_game();
    }

    fn choose(&mut self, pos: &Position, budget: Budget) -> AgentReport {
        let effective = self.effective_budget(budget);
        self.searcher.search(pos, &self.rs, effective, &mut |_| {})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_core::Budget;

    #[test]
    fn depth_budget_is_honoured_and_move_is_legal() {
        let rs = Ruleset::kazakh();
        let mut agent = AbAgent::new(Weights::default(), Options::default(), None);
        agent.new_game(&rs);
        let pos = Position::initial(&rs);
        let report = agent.choose(&pos, Budget::depth(3));
        assert_eq!(report.depth, 3);
        assert!(pos.legal_move_list(&rs).contains(report.best_move));
    }

    #[test]
    fn unlimited_budget_terminates_at_default_depth() {
        let rs = Ruleset::kazakh();
        let mut agent = AbAgent::new(Weights::default(), Options::default(), None);
        agent.new_game(&rs);
        let pos = Position::initial(&rs);
        let report = agent.choose(&pos, Budget::UNLIMITED);
        assert_eq!(report.depth, DEFAULT_DEPTH);
    }

    #[test]
    fn depth_cap_overrides_a_larger_budget() {
        let rs = Ruleset::kazakh();
        let mut agent = AbAgent::new(Weights::default(), Options::default(), Some(2));
        agent.new_game(&rs);
        let pos = Position::initial(&rs);
        let report = agent.choose(&pos, Budget::depth(5));
        assert_eq!(report.depth, 2);
    }
}
