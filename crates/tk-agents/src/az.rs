//! Gumbel AlphaZero agent (`az`), combining a loaded network
//! ([`NetworkEvaluator`], Fase 5 Paso 3, ADR 0016 D3) with Gumbel top-*k* +
//! *sequential halving* at the root of the search tree
//! ([`tk_search::mcts::MctsSearcher::search_gumbel`], Fase 5 Paso 4, ADR
//! 0016 D7-D8).

use std::sync::atomic::AtomicBool;

use tk_core::{Agent, AgentReport, Budget, Move, Position, Ruleset, Score};
use tk_net::PolicyValueNet;
use tk_search::mcts::{GumbelOptions, GumbelProgress, GumbelSession, MctsSearcher};

use crate::net_eval::NetworkEvaluator;
use crate::rng::Rng;

/// The root's own policy distribution and prior logits, alongside the value
/// the search settled on (Fase 7 Bloque 2, ADR 0016 addendum "Bloque 2"):
/// what the network proposed (`policy_logits`) against what the search ended
/// up preferring after simulating (`policy_target`), hoyo por hoyo -- the
/// diagnostic `docs/history/fase-7.md`'s task singles out as its highest
/// value. `None` from [`AzAgent::choose_with_insight`] exactly when no
/// search actually ran (a book hit, `AgentReport::nodes == 0`): there is
/// nothing to build this from in that case, not an omission.
#[derive(Debug, Clone)]
pub struct GumbelInsight {
    /// [`tk_search::mcts::GumbelReport::policy_target`], unchanged.
    pub policy_target: Vec<(Move, f32)>,
    /// [`tk_search::mcts::GumbelReport::policy_logits`], unchanged.
    pub policy_logits: Vec<(Move, f32)>,
    /// [`tk_search::mcts::GumbelReport::root_value`], unchanged.
    pub root_value: f32,
}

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

/// Default for [`tk_search::mcts::GumbelOptions::normalise_q`]: `false`
/// everywhere in this codebase (see that field's own doc comment for why —
/// in short, an SPRT must clear before this moves).
pub const DEFAULT_NORMALISE_Q: bool = false;

/// Default `saturation` used when `early_stop_rounds=` is given without its
/// own `early_stop_saturation=` (`tk_agents::spec::parse_params`): `0.98` on
/// `completedQ`'s `[-1, 1]` scale, comfortably inside the `161/162 ≈ 0.994`
/// saturation the motivating game actually reached
/// ([`tk_search::mcts::EarlyStopHeuristic`]'s own doc comment) without
/// requiring a position to be *that* extreme before the heuristic can ever
/// trigger. Unused, like every other Gumbel default here, unless the
/// heuristic is explicitly turned on — [`tk_search::mcts::GumbelOptions::early_stop`]
/// is `None` by default.
pub const DEFAULT_EARLY_STOP_SATURATION: f32 = 0.98;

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

/// Turns a [`tk_search::mcts::GumbelReport`] into the `(AgentReport,
/// GumbelInsight)` pair every real `az` search reports, one way or another
/// (Fase 7 Bloque 3): shared by [`AzAgent::choose_resumable`] and
/// [`AzAgent::continue_thinking`] so the score-rescaling arithmetic and the
/// "what counts as `pv`/`depth` for this agent" decisions live in exactly
/// one place, the same reasoning `tk_agents::spec::parse_params`/
/// `construct_az` already apply to `az`'s own construction (Fase 7 Bloque 2
/// report).
fn report_and_insight(rs: &Ruleset, report: GumbelReportOwned) -> (AgentReport, GumbelInsight) {
    // `best_value`, not `root_value`: the latter is frozen the instant the
    // root is expanded and never updated by a single simulation
    // (`tk_search::mcts::GumbelReport::root_value`'s own doc comment), so it
    // does not depend on `budget` at all -- measured, not supposed: the
    // same position at very different node/time budgets reported an
    // identical score. `best_value` is the field that actually reflects
    // what the search found for the chosen move.
    let score = Score(
        (report.best_value * f32::from(rs.total_stones()) * f32::from(Score::PER_STONE)).round()
            as i16,
    );
    let agent_report = AgentReport {
        best_move: report.best_move,
        score,
        // Gumbel's sequential halving does not produce a multi-move
        // principal variation the way alpha-beta or visit-count-based MCTS
        // descent does (only the root's own halving is tracked); reporting
        // anything past `best_move` would be invented, not searched (same
        // criterion `MctsAgent` would follow if its own `pv` ever came back
        // empty).
        pv: vec![report.best_move],
        nodes: report.nodes,
        // There is no single "tree depth" to report either: sequential
        // halving does not descend to a uniform depth the way iterative
        // deepening does, and unlike `MctsAgent` there is no per-node
        // visit-count PV walk here to measure one from. `0` documents "not
        // applicable" rather than claiming a specific number.
        depth: 0,
    };
    let insight = GumbelInsight {
        policy_target: report.policy_target,
        policy_logits: report.policy_logits,
        root_value: report.root_value,
    };
    (agent_report, insight)
}

/// The subset of [`tk_search::mcts::GumbelReport`] [`report_and_insight`]
/// actually reads, spelled out as its own type only so that function does
/// not have to name the whole (larger, `tk-search`-internal-shaped) struct
/// -- both call sites already have a real `GumbelReport` in hand and build
/// this with `.into()`.
struct GumbelReportOwned {
    best_move: Move,
    best_value: f32,
    nodes: u64,
    policy_target: Vec<(Move, f32)>,
    policy_logits: Vec<(Move, f32)>,
    root_value: f32,
}

impl From<tk_search::mcts::GumbelReport> for GumbelReportOwned {
    fn from(r: tk_search::mcts::GumbelReport) -> Self {
        GumbelReportOwned {
            best_move: r.best_move,
            best_value: r.best_value,
            nodes: r.nodes,
            policy_target: r.policy_target,
            policy_logits: r.policy_logits,
            root_value: r.root_value,
        }
    }
}

impl AzAgent {
    /// Checks `self.book` for `pos`, returning a book-move `AgentReport`
    /// when it applies (Fase 7 Bloque 3: factored out of
    /// [`AzAgent::choose_resumable`] so [`AzAgent::choose_with_insight`]'s
    /// old doc comment about "the only place `AzAgent` actually searches"
    /// stays true of that method rather than of this one small piece of
    /// it).
    ///
    /// # Errors
    /// A string error if `book`'s own fields are somehow invalid is not
    /// possible here; this never fails, it just may have nothing to report
    /// (`None`).
    fn book_move(&mut self, pos: &Position) -> Option<AgentReport> {
        let book = self.book.as_ref()?;
        let hits = book.moves(pos.zobrist());
        if hits.is_empty() {
            return None;
        }
        let owned: Vec<tk_book::Entry> = hits.to_vec();
        let mv = crate::book::pick(&owned, &mut self.rng);
        // A book entry keyed by a Zobrist collision (or a stale book built
        // against a different ruleset instance) would otherwise be returned
        // as-is and played illegally: fall back to a real search instead of
        // trusting the book blindly, same criterion `with_book`'s own doc
        // comment sets for a book that fails to load at all.
        if !pos.legal_move_list(&self.rs).contains(mv) {
            return None;
        }
        let weight = owned.iter().find(|e| e.mv == mv).map_or(0, |e| e.weight);
        Some(AgentReport {
            best_move: mv,
            score: Score(weight),
            pv: vec![mv],
            nodes: 0,
            depth: 0,
        })
    }

    /// Same as [`Agent::choose`], plus the root's own policy insight
    /// ([`GumbelInsight`], `None` exactly when [`Agent::choose`] would also
    /// have skipped searching -- a book hit), a cancellation flag and a
    /// live-progress callback invoked once per completed anytime round
    /// ([`tk_search::mcts::MctsSearcher::search_gumbel_watched`], Fase 7
    /// Bloque 1+2 -- see that method's own doc comment for exactly what
    /// `cancel` guarantees). [`Agent::choose`] is a thin wrapper over this
    /// method that discards all three (a fresh, never-set flag and a no-op
    /// callback).
    ///
    /// A thin wrapper in its own right, since Fase 7 Bloque 3, over
    /// [`AzAgent::choose_resumable`] (discarding the resumable session
    /// alongside them) -- that is the *only* place `AzAgent` actually
    /// searches now.
    pub fn choose_with_insight(
        &mut self,
        pos: &Position,
        budget: Budget,
        cancel: &AtomicBool,
        on_progress: &mut dyn FnMut(&GumbelProgress),
    ) -> (AgentReport, Option<GumbelInsight>) {
        let (report, insight, _session) = self.choose_resumable(pos, budget, cancel, on_progress);
        (report, insight)
    }

    /// Same as [`AzAgent::choose_with_insight`], plus the resumable search
    /// state ([`GumbelSession`], Fase 7 Bloque 3, ADR 0016 addendum "Bloque
    /// 3") -- `None` alongside `insight` exactly when `insight` itself is
    /// `None` (a book hit: nothing was searched, so there is nothing to
    /// resume onto either). Pass the session to
    /// [`AzAgent::continue_thinking`] to spend more budget on the exact
    /// same tree instead of starting over.
    pub fn choose_resumable(
        &mut self,
        pos: &Position,
        budget: Budget,
        cancel: &AtomicBool,
        on_progress: &mut dyn FnMut(&GumbelProgress),
    ) -> (AgentReport, Option<GumbelInsight>, Option<GumbelSession>) {
        if let Err(err) = budget.check(false) {
            panic!("az: {err}");
        }
        if let Some(report) = self.book_move(pos) {
            return (report, None, None);
        }

        let evaluator = match self.tablebase.as_mut() {
            Some(tb) => NetworkEvaluator::with_tablebase(&self.net, tb),
            None => NetworkEvaluator::new(&self.net),
        };
        let mut searcher = MctsSearcher::for_gumbel(evaluator);
        let move_seed = self.rng.next_u64();
        let (report, session) = searcher.search_gumbel_resumable(
            pos,
            &self.rs,
            budget,
            &self.opts,
            move_seed,
            cancel,
            on_progress,
        );
        let (agent_report, insight) = report_and_insight(&self.rs, report.into());
        (agent_report, Some(insight), session)
    }

    /// Spends `extra_budget` more searching `session` (previously returned
    /// by [`AzAgent::choose_resumable`] or an earlier call to this same
    /// method), continuing the same *anytime-round* schedule instead of
    /// starting over -- see
    /// [`tk_search::mcts::MctsSearcher::continue_gumbel_session`]'s own doc
    /// comment for exactly what this preserves and what it does not (Fase 7
    /// Bloque 3). A book move never produces a [`GumbelSession`] in the
    /// first place (`AzAgent::choose_resumable`'s own doc comment), so
    /// unlike that method this one always has a real insight to report --
    /// no `Option` needed on it here.
    pub fn continue_thinking(
        &mut self,
        session: GumbelSession,
        extra_budget: Budget,
        cancel: &AtomicBool,
        on_progress: &mut dyn FnMut(&GumbelProgress),
    ) -> (AgentReport, GumbelInsight, GumbelSession) {
        if let Err(err) = extra_budget.check(false) {
            panic!("az: {err}");
        }
        let evaluator = match self.tablebase.as_mut() {
            Some(tb) => NetworkEvaluator::with_tablebase(&self.net, tb),
            None => NetworkEvaluator::new(&self.net),
        };
        let mut searcher = MctsSearcher::for_gumbel(evaluator);
        let (report, session) =
            searcher.continue_gumbel_session(session, extra_budget, cancel, on_progress);
        let (agent_report, insight) = report_and_insight(&self.rs, report.into());
        (agent_report, insight, session)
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
        self.choose_with_insight(pos, budget, &AtomicBool::new(false), &mut |_| {})
            .0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_core::Position;

    fn fixture_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tk-net/tests/fixtures/dummy.safetensors")
    }

    fn default_opts() -> GumbelOptions {
        GumbelOptions {
            root_simulations: DEFAULT_ROOT_SIMULATIONS,
            m: DEFAULT_M,
            c_visit: DEFAULT_C_VISIT,
            c_scale: DEFAULT_C_SCALE,
            c_puct: DEFAULT_C_PUCT,
            normalise_q: DEFAULT_NORMALISE_Q,
            early_stop: None,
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
        // `line!()` alone is the *call site inside this helper*, the same
        // for every test that calls it, not the caller's own line: with two
        // tests now sharing this helper, that collided into the same
        // filename and raced under parallel test execution (each test
        // writing over, then reading, the other's book file). A per-call
        // counter on top of the process id makes every call's path unique
        // regardless of which test or how many call it.
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let unique = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "tk-agents-az-book-{}-{unique}.tkb",
            std::process::id(),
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
        let missing = std::env::temp_dir().join(format!(
            "tk-missing-{}-{}.tkb",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock before UNIX_EPOCH")
                .as_nanos()
        ));
        assert!(agent.with_book(&missing).is_err());
    }

    #[test]
    fn an_illegal_book_move_falls_back_to_search_instead_of_being_played() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        // `15` is the largest source pit `Move::new` accepts (it fits in
        // four bits) but is never a legal pit for `kazakh`, which only has
        // 9: a stale or corrupted book entry, simulated directly instead of
        // trying to engineer a real Zobrist collision.
        let bogus_move = tk_core::Move::new(15);
        let path = write_single_move_book(&rs, bogus_move, 999);

        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let mut agent = AzAgent::new(net, default_opts(), 1)
            .with_book(&path)
            .expect("book should load");
        agent.new_game(&rs);
        let report = agent.choose(&pos, Budget::nodes(32));

        assert_ne!(
            report.best_move, bogus_move,
            "an illegal book move must never be played"
        );
        assert!(pos.legal_move_list(&rs).contains(report.best_move));
        assert!(
            report.nodes > 0,
            "falling back from an illegal book entry must actually search, not just pick \
             another arbitrary move"
        );
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn score_reflects_the_search_budget_not_a_frozen_root_value() {
        // Regression test for the bug this fix exists to close: before it,
        // `AzAgent`'s `Score` came from `GumbelReport::root_value`, which is
        // fixed the instant the root is expanded and never updated by a
        // single simulation -- `choose` at a tiny budget and at a much
        // larger one returned the exact same `Score`, byte for byte,
        // regardless of how much searching actually happened.
        let rs = Ruleset::kazakh();
        let net_small = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let net_large = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let mut small = AzAgent::new(net_small, default_opts(), 1);
        let mut large = AzAgent::new(net_large, default_opts(), 1);
        small.new_game(&rs);
        large.new_game(&rs);
        let pos = Position::initial(&rs);

        let report_small = small.choose(&pos, Budget::nodes(8));
        let report_large = large.choose(&pos, Budget::nodes(4096));

        assert_ne!(
            report_small.score, report_large.score,
            "score must depend on the search budget: got {:?} at 8 nodes and {:?} at 4096 nodes",
            report_small.score, report_large.score
        );
    }

    // ---- `choose_with_insight` (Fase 7 Bloque 2) ---------------------

    #[test]
    fn choose_with_insight_reports_an_insight_covering_every_legal_move_when_it_searches() {
        let rs = Ruleset::kazakh();
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let mut agent = AzAgent::new(net, default_opts(), 1);
        agent.new_game(&rs);
        let pos = Position::initial(&rs);

        let (report, insight) = agent.choose_with_insight(
            &pos,
            Budget::nodes(32),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        let insight = insight.expect("a real search always reports an insight");
        let legal = pos.legal_move_list(&rs);
        assert_eq!(insight.policy_target.len(), legal.len());
        assert_eq!(insight.policy_logits.len(), legal.len());
        assert!(legal.contains(report.best_move));
    }

    #[test]
    fn choose_with_insight_reports_no_insight_for_a_book_hit() {
        // A book hit plays nothing searched at all (`AgentReport::nodes ==
        // 0`), so there is nothing `GumbelInsight` could honestly report --
        // `None`, not an empty/zeroed one.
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

        let (report, insight) = agent.choose_with_insight(
            &pos,
            Budget::nodes(32),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert_eq!(report.best_move, book_move);
        assert_eq!(report.nodes, 0);
        assert!(insight.is_none());
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn choose_with_insight_reports_progress_for_a_real_search() {
        let rs = Ruleset::kazakh();
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let mut agent = AzAgent::new(net, default_opts(), 1);
        agent.new_game(&rs);
        let pos = Position::initial(&rs);

        let mut calls = 0u32;
        let (_, insight) = agent.choose_with_insight(
            &pos,
            Budget::nodes(32),
            &AtomicBool::new(false),
            &mut |_progress| calls += 1,
        );
        assert!(insight.is_some());
        assert!(
            calls > 0,
            "a real search must report progress at least once (a single-round call reports \
             exactly once, at the end)"
        );
    }

    // ---- `choose_resumable` / `continue_thinking` (Fase 7 Bloque 3) -----

    #[test]
    fn choose_resumable_matches_choose_with_insight() {
        let rs = Ruleset::kazakh();
        let net_a = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let net_b = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let mut plain = AzAgent::new(net_a, default_opts(), 1);
        let mut resumable = AzAgent::new(net_b, default_opts(), 1);
        plain.new_game(&rs);
        resumable.new_game(&rs);
        let pos = Position::initial(&rs);

        let (report_plain, insight_plain) = plain.choose_with_insight(
            &pos,
            Budget::nodes(32),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        let (report_resumable, insight_resumable, session) = resumable.choose_resumable(
            &pos,
            Budget::nodes(32),
            &AtomicBool::new(false),
            &mut |_| {},
        );

        assert_eq!(report_plain, report_resumable);
        assert!(insight_plain.is_some());
        let insight_plain = insight_plain.unwrap();
        let insight_resumable = insight_resumable.expect("a real search always reports one");
        assert_eq!(insight_plain.policy_target, insight_resumable.policy_target);
        assert_eq!(insight_plain.policy_logits, insight_resumable.policy_logits);
        assert_eq!(insight_plain.root_value, insight_resumable.root_value);
        let session = session.expect("a real search always returns a session");
        assert_eq!(session.position(), &pos);
    }

    #[test]
    fn choose_resumable_returns_no_session_for_a_book_hit() {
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

        let (report, insight, session) = agent.choose_resumable(
            &pos,
            Budget::nodes(32),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert_eq!(report.best_move, book_move);
        assert!(insight.is_none());
        assert!(session.is_none());
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn continue_thinking_spends_real_additional_work_and_keeps_the_position() {
        let rs = Ruleset::kazakh();
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let mut agent = AzAgent::new(net, default_opts(), 1);
        agent.new_game(&rs);
        let pos = Position::initial(&rs);

        let (first_report, _insight, session) = agent.choose_resumable(
            &pos,
            Budget::nodes(32),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        let session = session.expect("a real search always returns a session");
        assert_eq!(session.position(), &pos);

        let (second_report, insight, session) = agent.continue_thinking(
            session,
            Budget::nodes(256),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert!(session.nodes() > first_report.nodes);
        assert_eq!(second_report.nodes, session.nodes());
        assert!(pos.legal_move_list(&rs).contains(second_report.best_move));
        assert_eq!(insight.policy_target.len(), pos.legal_move_list(&rs).len());
        assert_eq!(session.position(), &pos);
    }
}
