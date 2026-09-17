//! Gumbel AlphaZero agent (`az`), combining a loaded network
//! ([`NetworkEvaluator`], Fase 5 Paso 3, ADR 0016 D3) with Gumbel top-*k* +
//! *sequential halving* at the root of the search tree
//! ([`tk_search::mcts::MctsSearcher::search_gumbel`], Fase 5 Paso 4, ADR
//! 0016 D7-D8).

use tk_core::{Agent, AgentReport, Budget, Position, Ruleset, Score};
use tk_net::PolicyValueNet;
use tk_search::mcts::{GumbelOptions, MctsSearcher};

use crate::net_eval::NetworkEvaluator;
use crate::rng::Rng;

/// Default root simulation budget `N` (ADR 0016 addendum "Paso 4"), used
/// when the caller's [`Budget`] does not itself bound the search.
pub const DEFAULT_ROOT_SIMULATIONS: u32 = 32;

/// Default ceiling `m` on the number of Gumbel top-*k* root candidates.
pub const DEFAULT_M: usize = 16;

/// Default `c_visit` term of Gumbel's monotonic transform.
pub const DEFAULT_C_VISIT: f32 = 50.0;

/// Default `c_scale` term of Gumbel's monotonic transform.
pub const DEFAULT_C_SCALE: f32 = 1.0;

/// Default PUCT exploration constant used at non-root nodes.
pub const DEFAULT_C_PUCT: f32 = 1.5;

/// Gumbel AlphaZero agent: a loaded policy/value network plus Gumbel top-*k*
/// + *sequential halving* at the root (ADR 0016 D7-D8, Fase 5 Paso 4).
///
/// [`Agent::name`] always reports `"az"`, the canonical name; `"gumbel-az"`
/// is accepted only when parsing an [`crate::AgentSpec`]
/// (`crate::spec::build`), the same convention as `"mcts"`/`"uct"`.
///
/// Does not own an `MctsSearcher<NetworkEvaluator<'_>>` field:
/// [`NetworkEvaluator`] borrows the network, which would make that
/// self-referential alongside an owned `net` field. Instead
/// [`Agent::choose`] builds a fresh [`NetworkEvaluator`]/[`MctsSearcher`]
/// on every call — cheap, and the Gumbel tree is not reused between moves
/// anyway (each call to `search_gumbel` starts a fresh arena from the
/// current position).
pub struct AzAgent {
    net: PolicyValueNet,
    rs: Ruleset,
    opts: GumbelOptions,
    seed: u64,
    rng: Rng,
    book: Option<tk_book::Book>,
    /// Tablebase probe (Fase 6 Paso 3e, `tk_agents::net_eval` module doc
    /// comment), loaded via [`AzAgent::with_tablebase`]. `None` when no
    /// tablebase was loaded: every leaf then uses the network's own value,
    /// same as before this addendum.
    tablebase: Option<tk_tablebase::Probe>,
}

impl AzAgent {
    /// Creates an agent over `net`, with Gumbel/PUCT parameters `opts`,
    /// reproducible from `seed`: the same seed always plays the same game
    /// (crate-level contract, `tk-agents` lib doc comment), same criterion
    /// as [`crate::MctsAgent`].
    #[must_use]
    pub fn new(net: PolicyValueNet, opts: GumbelOptions, seed: u64) -> Self {
        AzAgent {
            net,
            rs: Ruleset::kazakh(),
            opts,
            seed,
            rng: Rng::new(seed),
            book: None,
            tablebase: None,
        }
    }

    /// Adds a tablebase probe loaded from `root` (Fase 6 Paso 3e, same
    /// criterion as [`crate::ab::AbAgent::with_tablebase`]: lazy, no I/O
    /// happens until [`Agent::choose`] actually searches a covered
    /// position). Wired in as an exact leaf value for
    /// [`crate::net_eval::NetworkEvaluator`] (see that module's doc comment
    /// for the stone-margin-to-`[-1, 1]` conversion this uses); the policy
    /// priors always come from the network regardless.
    #[must_use]
    pub fn with_tablebase(mut self, root: impl Into<std::path::PathBuf>) -> Self {
        self.tablebase = Some(tk_tablebase::Probe::new(root));
        self
    }

    /// Loads an opening book from `path` (ADR 0018 D3, Fase 6 Paso 4).
    /// Optional and explicit, same failure criterion as `net=` itself: fails
    /// eagerly if `<path>` does not load as a valid book, rather than
    /// degrading silently to always searching.
    ///
    /// The weighted random choice among several moves recorded for the same
    /// position ([`crate::book::pick`]) draws from this agent's own `rng`,
    /// the same generator [`Agent::new_game`] already resets from `seed` --
    /// no separate seed parameter needed here.
    ///
    /// # Errors
    /// See [`tk_book::BookError`].
    pub fn with_book(
        mut self,
        path: impl AsRef<std::path::Path>,
    ) -> Result<Self, tk_book::BookError> {
        self.book = Some(tk_book::Book::load(path)?);
        Ok(self)
    }
}

impl Agent for AzAgent {
    fn name(&self) -> &str {
        "az"
    }

    fn new_game(&mut self, rs: &Ruleset) {
        self.rs = *rs;
        // Rebuilds the per-move seed generator from the agent's own base
        // seed, so the same seed always plays the same game regardless of
        // how many moves a previous game asked this agent to choose (same
        // criterion as `MctsAgent::new_game`).
        self.rng = Rng::new(self.seed);
    }

    fn choose(&mut self, pos: &Position, budget: Budget) -> AgentReport {
        if let Some(book) = &self.book {
            let hits = book.moves(pos.zobrist());
            if !hits.is_empty() {
                let owned: Vec<tk_book::Entry> = hits.to_vec();
                let mv = crate::book::pick(&owned, &mut self.rng);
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

        let evaluator = match self.tablebase.as_mut() {
            Some(tb) => NetworkEvaluator::with_tablebase(&self.net, tb),
            None => NetworkEvaluator::new(&self.net),
        };
        let mut searcher = MctsSearcher::for_gumbel(evaluator);
        let move_seed = self.rng.next_u64();
        let report = searcher.search_gumbel(pos, &self.rs, budget, &self.opts, move_seed);

        let score = Score(
            (report.root_value * f32::from(self.rs.total_stones()) * f32::from(Score::PER_STONE))
                .round() as i16,
        );
        AgentReport {
            best_move: report.best_move,
            score,
            // Gumbel's sequential halving does not produce a multi-move
            // principal variation the way alpha-beta or visit-count-based
            // MCTS descent does (only the root's own halving is tracked);
            // reporting anything past `best_move` would be invented, not
            // searched (same criterion `MctsAgent` would follow if its own
            // `pv` ever came back empty).
            pv: vec![report.best_move],
            nodes: report.nodes,
            // There is no single "tree depth" to report either: sequential
            // halving does not descend to a uniform depth the way iterative
            // deepening does, and unlike `MctsAgent` there is no per-node
            // visit-count PV walk here to measure one from. `0` documents
            // "not applicable" rather than claiming a specific number.
            depth: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_core::Position;

    fn fixture_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tk-net/tests/fixtures/dummy.onnx")
    }

    fn default_opts() -> GumbelOptions {
        GumbelOptions {
            root_simulations: DEFAULT_ROOT_SIMULATIONS,
            m: DEFAULT_M,
            c_visit: DEFAULT_C_VISIT,
            c_scale: DEFAULT_C_SCALE,
            c_puct: DEFAULT_C_PUCT,
        }
    }

    #[test]
    fn choose_on_the_initial_position_plays_legally() {
        for rs in [Ruleset::kazakh(), Ruleset::bestemshi()] {
            let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
            let mut agent = AzAgent::new(net, default_opts(), 1);
            agent.new_game(&rs);
            let pos = Position::initial(&rs);
            let report = agent.choose(&pos, Budget::nodes(32));
            assert!(pos.legal_move_list(&rs).contains(report.best_move));
        }
    }

    #[test]
    fn same_seed_plays_the_same_game() {
        let rs = Ruleset::kazakh();
        let net_a = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let net_b = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let mut a = AzAgent::new(net_a, default_opts(), 7);
        let mut b = AzAgent::new(net_b, default_opts(), 7);
        a.new_game(&rs);
        b.new_game(&rs);

        let mut pos = Position::initial(&rs);
        for _ in 0..4 {
            if pos.is_terminal(&rs).is_some() {
                break;
            }
            let report_a = a.choose(&pos, Budget::nodes(32));
            let report_b = b.choose(&pos, Budget::nodes(32));
            assert_eq!(report_a.best_move, report_b.best_move);
            let _ = pos.make_move(&rs, report_a.best_move);
        }
    }

    #[test]
    fn new_game_resets_the_seed_generator() {
        let rs = Ruleset::kazakh();
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let mut agent = AzAgent::new(net, default_opts(), 5);
        agent.new_game(&rs);
        let pos = Position::initial(&rs);
        let first = agent.choose(&pos, Budget::nodes(32));
        agent.new_game(&rs);
        let second = agent.choose(&pos, Budget::nodes(32));
        assert_eq!(first.best_move, second.best_move);
    }

    fn write_single_move_book(rs: &Ruleset, mv: tk_core::Move, weight: i16) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "tk-agents-az-book-{}-{}.tkb",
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
        let path = write_single_move_book(&rs, book_move, 55);

        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let mut agent = AzAgent::new(net, default_opts(), 1)
            .with_book(&path)
            .expect("book should load");
        agent.new_game(&rs);
        let report = agent.choose(&pos, Budget::nodes(32));

        assert_eq!(report.best_move, book_move);
        assert_eq!(report.score, Score(55));
        assert_eq!(report.nodes, 0);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn with_book_rejects_a_missing_file() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let agent = AzAgent::new(net, default_opts(), 1);
        assert!(agent.with_book("/no/existe.tkb").is_err());
    }
}
