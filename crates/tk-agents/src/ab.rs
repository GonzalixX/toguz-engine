//! Alpha-beta search agent (`ab`), wrapping [`tk_search::Searcher`] behind
//! the [`tk_core::Agent`] contract (ADR 0011).

use tk_core::{Agent, AgentReport, Budget, Position, Ruleset, Score};
use tk_eval::Weights;
use tk_search::{Options, Searcher};

use crate::rng::Rng;

/// Classical alpha-beta agent: iterative deepening PVS/MTD(f) over
/// [`tk_eval::evaluate`].
pub struct AbAgent {
    searcher: Searcher,
    rs: Ruleset,
    depth_cap: Option<u8>,
    book: Option<tk_book::Book>,
    /// Seed [`AbAgent::new_game`] rebuilds `book_rng` from (ADR 0018 D3,
    /// mirrors how [`crate::az::AzAgent::new_game`] rebuilds its own `rng`):
    /// unused when `book` is `None`.
    book_seed: u64,
    book_rng: Rng,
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
            book: None,
            book_seed: 0,
            book_rng: Rng::new(0),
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

    /// Loads an opening book from `path` (ADR 0018 D3, Fase 6 Paso 4).
    /// Optional and explicit, same failure criterion as `with_nnue`: this
    /// fails eagerly at build time if `<path>` does not load as a valid
    /// book, rather than degrading silently to always searching.
    ///
    /// `seed` drives the weighted random choice among several moves recorded
    /// for the same position ([`crate::book::pick`]); [`Agent::new_game`]
    /// rebuilds the generator from it, so the same seed always makes the
    /// same book choices in a fresh game, same criterion as every other
    /// seeded agent in this crate.
    ///
    /// # Errors
    /// See [`tk_book::BookError`].
    pub fn with_book(
        mut self,
        path: impl AsRef<std::path::Path>,
        seed: u64,
    ) -> Result<Self, tk_book::BookError> {
        self.book = Some(tk_book::Book::load(path)?);
        self.book_seed = seed;
        self.book_rng = Rng::new(seed);
        Ok(self)
    }

    /// Combines `budget` with `self.depth_cap`, taking the smaller depth
    /// when both are set (an agent-level ceiling on top of whatever the
    /// caller asks for). `budget` itself is guaranteed usable by
    /// [`Agent::choose`]'s own assert before this ever runs (roadmap §5), so
    /// there is no further fallback here.
    fn effective_budget(&self, budget: Budget) -> Budget {
        let depth = match (budget.depth, self.depth_cap) {
            (Some(b), Some(c)) => Some(b.min(c)),
            (Some(b), None) => Some(b),
            (None, Some(c)) => Some(c),
            (None, None) => None,
        };
        Budget { depth, ..budget }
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
        self.book_rng = Rng::new(self.book_seed);
    }

    fn choose(&mut self, pos: &Position, history: &[u64], budget: Budget) -> AgentReport {
        if let Err(err) = budget.check(true) {
            panic!("ab: {err}");
        }
        if let Some(book) = &self.book {
            let hits = book.moves(pos.zobrist());
            if !hits.is_empty() {
                let owned: Vec<tk_book::Entry> = hits.to_vec();
                let mv = crate::book::pick(&owned, &mut self.book_rng);
                let weight = owned.iter().find(|e| e.mv == mv).map_or(0, |e| e.weight);
                return AgentReport {
                    best_move: mv,
                    score: Score(weight),
                    pv: vec![mv],
                    nodes: 0,
                    depth: 0,
                };
            }
        }
        let effective = self.effective_budget(budget);
        self.searcher
            .search(pos, &self.rs, history, effective, &mut |_| {})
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
        let report = agent.choose(&pos, &[], Budget::depth(3));
        assert_eq!(report.depth, 3);
        assert!(pos.legal_move_list(&rs).contains(report.best_move));
    }

    #[test]
    #[should_panic(expected = "budget sets no limit")]
    fn rejects_an_unbounded_budget() {
        let rs = Ruleset::kazakh();
        let mut agent = AbAgent::new(Weights::default(), Options::default(), None);
        agent.new_game(&rs);
        let pos = Position::initial(&rs);
        let unbounded = Budget {
            time: None,
            nodes: None,
            depth: None,
        };
        let _ = agent.choose(&pos, &[], unbounded);
    }

    #[test]
    fn depth_cap_overrides_a_larger_budget() {
        let rs = Ruleset::kazakh();
        let mut agent = AbAgent::new(Weights::default(), Options::default(), Some(2));
        agent.new_game(&rs);
        let pos = Position::initial(&rs);
        let report = agent.choose(&pos, &[], Budget::depth(5));
        assert_eq!(report.depth, 2);
    }

    /// Writes a tiny book covering only the initial position of `rs`, with
    /// `mv` as its single recorded move.
    fn write_single_move_book(rs: &Ruleset, mv: tk_core::Move, weight: i16) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "tk-agents-ab-book-{}-{}.tkb",
            std::process::id(),
            line!()
        ));
        let key = Position::initial(rs).zobrist();
        let tag = tk_book::RulesetTag::of(rs).expect("kazakh is a canonical ruleset");
        tk_book::write_book(&path, tag, 1, &[tk_book::Entry { key, mv, weight }])
            .expect("write book");
        path
    }

    #[test]
    fn a_covered_position_is_played_from_the_book_without_searching() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let legal = pos.legal_move_list(&rs);
        let book_move = legal[0];
        let path = write_single_move_book(&rs, book_move, 77);

        let mut agent = AbAgent::new(Weights::default(), Options::default(), None)
            .with_book(&path, 1)
            .expect("book should load");
        agent.new_game(&rs);
        let report = agent.choose(&pos, &[], Budget::depth(3));

        assert_eq!(report.best_move, book_move);
        assert_eq!(report.score, Score(77));
        assert_eq!(report.nodes, 0);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn an_uncovered_position_falls_back_to_search() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        // A book keyed to a different (unreachable) Zobrist key never
        // matches the initial position, so `choose` must fall back to a
        // real search instead of silently doing nothing.
        let path = std::env::temp_dir().join(format!(
            "tk-agents-ab-book-empty-{}-{}.tkb",
            std::process::id(),
            line!()
        ));
        let tag = tk_book::RulesetTag::of(&rs).expect("kazakh is a canonical ruleset");
        tk_book::write_book(
            &path,
            tag,
            1,
            &[tk_book::Entry {
                key: 0xDEAD_BEEF,
                mv: tk_core::Move::new(0),
                weight: 1,
            }],
        )
        .expect("write book");

        let mut agent = AbAgent::new(Weights::default(), Options::default(), None)
            .with_book(&path, 1)
            .expect("book should load");
        agent.new_game(&rs);
        let report = agent.choose(&pos, &[], Budget::depth(3));

        assert_eq!(report.depth, 3);
        assert!(pos.legal_move_list(&rs).contains(report.best_move));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn with_book_rejects_a_missing_file() {
        let agent = AbAgent::new(Weights::default(), Options::default(), None);
        let missing = std::env::temp_dir().join(format!(
            "tk-missing-{}-{}.tkb",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock before UNIX_EPOCH")
                .as_nanos()
        ));
        assert!(agent.with_book(&missing, 1).is_err());
    }
}
