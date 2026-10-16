//! Gumbel AlphaZero agent (`az`), combining a loaded network
//! ([`NetworkEvaluator`], Fase 5 Paso 3, ADR 0016 D3) with Gumbel top-*k* +
//! *sequential halving* at the root of the search tree
//! ([`tk_search::mcts::MctsSearcher::search_gumbel`], Fase 5 Paso 4, ADR
//! 0016 D7-D8).

use std::sync::atomic::AtomicBool;
use std::time::Duration;

use tk_core::{Agent, AgentReport, Budget, Move, Position, Ruleset, Score};
use tk_net::PolicyValueNet;
use tk_search::mcts::{GumbelOptions, GumbelProgress, GumbelSession, MctsSearcher, TreeBytes};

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
    /// [`tk_search::mcts::GumbelReport::visits`], unchanged.
    pub visits: Vec<(Move, u32)>,
    /// [`tk_search::mcts::GumbelReport::policy_q`], unchanged.
    pub policy_q: Vec<(Move, f32)>,
    /// [`tk_search::mcts::GumbelReport::root_value`], unchanged: the
    /// network's own raw value at the root, copied once before the first
    /// simulation and never updated by the search itself -- it does not
    /// depend on the search budget at all. A caller that wants the search's
    /// own opinion of the position (the one that actually reflects
    /// `--nodes`/`--movetime`) wants [`GumbelInsight::best_value`] instead.
    pub root_value: f32,
    /// [`tk_search::mcts::GumbelReport::best_value`], unchanged:
    /// `completedQ(best_move)`, from `pos.side()`'s point of view, `1.0` for
    /// a proven win (MCTS-Solver). Unlike [`GumbelInsight::root_value`],
    /// this changes as the search budget grows, since it reflects the
    /// search's own refinement of the root's evaluation -- the same value
    /// [`AzAgent`]'s own [`AgentReport::score`] is derived from
    /// (`report_and_insight`'s own doc comment).
    pub best_value: f32,
    /// [`tk_search::mcts::GumbelReport::carried_visits`], unchanged
    /// (roadmap 4.1): `0` unless the search actually reused a subtree of the
    /// previous move's own tree (see [`AzAgent`]'s own doc comment: this is
    /// always attempted between moves for this agent).
    pub carried_visits: u64,
}

/// Default root simulation budget `N` (ADR 0016 addendum "Paso 4"), used
/// when the caller's [`Budget`] does not itself bound the search.
pub const DEFAULT_ROOT_SIMULATIONS: u32 = 32;

/// Default time budget, in milliseconds, from which the long-budget network
/// plays ([`AzAgent::with_long_net`], `long_ms=` in an agent spec).
pub const DEFAULT_LONG_MS: u64 = 1000;

/// Default ceiling `m` on the number of Gumbel top-*k* root candidates.
pub const DEFAULT_M: usize = 16;

/// Default `c_visit` term of Gumbel's monotonic transform.
pub const DEFAULT_C_VISIT: f32 = 50.0;

/// Default `c_scale` term of Gumbel's monotonic transform.
pub const DEFAULT_C_SCALE: f32 = 1.0;

/// Default PUCT exploration constant (`c_init`) used at non-root nodes.
pub const DEFAULT_C_PUCT: f32 = 1.5;

/// Default `c_base` of AlphaZero's growing-exploration schedule
/// (`tk_search::mcts::GumbelOptions::c_base`, roadmap 4.7) for the `az`
/// agent: 2000 won +41.9 [+7.0, +77.6] at `nodes=64000` and was neutral at
/// 1000 and 8000 (balanced suite, 2026-09-28). Self-play keeps the constant
/// coefficient: at 128 simulations the schedule adds at most ~0.06 to it.
pub const DEFAULT_C_BASE: Option<f32> = Some(2000.0);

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
/// on every call — cheap regardless of the Gumbel tree itself being reused
/// between moves (roadmap 4.1, always on): the tree lives in `self.tree`,
/// not in this evaluator/searcher pair, which is rebuilt fresh every call
/// either way.
///
/// Keeps its tree between moves and resumes onto a subtree of it whenever the
/// position it is asked to search from is exactly one that subtree already
/// covers, at depth 1 or 2 below its own root
/// ([`tk_search::mcts::MctsSearcher::search_gumbel_resumable`]'s own
/// `previous` parameter): measured +15.9 [+6.1, +25.8] Elo at fixed
/// `nodes=8600` over always starting fresh, so this is the only behaviour
/// (ADR 0021 D7, roadmap 4.1) — there is no parameter to turn it off.
/// [`Agent::new_game`] and a book hit both clear the held tree; see
/// [`AzAgent::forget_tree`] for a caller-driven drop outside this agent's own
/// control.
pub struct AzAgent {
    net: PolicyValueNet,
    rs: Ruleset,
    opts: GumbelOptions,
    seed: u64,
    rng: Rng,
    book: Option<tk_book::Book>,
    /// The tree the most recent search left behind, if any (roadmap 4.1):
    /// this agent owns it outright rather than handing it back to the
    /// caller. [`AzAgent::choose_with_insight`] always stores its own
    /// result here and always tries to resume onto it on the next call, so
    /// [`AzAgent::continue_thinking`] also keeps working right after any
    /// search; [`Agent::choose`] and [`AzAgent::new_game`] are the two
    /// places that drop it when it would otherwise outlive its usefulness
    /// (see their own doc comments).
    tree: Option<GumbelSession>,
    /// Tablebase probe (Fase 6 Paso 3e, `tk_agents::net_eval` module doc
    /// comment), loaded via [`AzAgent::with_tablebase`]. `None` when no
    /// tablebase was loaded: every leaf then uses the network's own value,
    /// same as before this addendum.
    tablebase: Option<tk_tablebase::Probe>,
    /// Root directory the tablebase was loaded from, kept so the helper
    /// probes can be (re)built whichever order [`AzAgent::with_tablebase`]
    /// and [`AzAgent::with_threads`] run in. `None` when no tablebase was
    /// loaded.
    tablebase_root: Option<std::path::PathBuf>,
    /// One extra [`tk_tablebase::Probe`] per helper search thread
    /// (`threads - 1` of them when a tablebase is loaded, none otherwise),
    /// built from `tablebase_root`. A probe caches loaded layers and needs
    /// `&mut`, so each thread owns one; the values are identical to the main
    /// probe's, but the loaded-layer memory is multiplied by the thread count
    /// `T`. Kept across moves and by [`Agent::new_game`], like the main
    /// probe: it is a cache, not game state.
    helper_tablebases: Vec<tk_tablebase::Probe>,
    /// Total search threads for one move, set by [`AzAgent::with_threads`]
    /// (default 1).
    threads: usize,
    /// Bytes of nodes and edges one search tree may hold, set by
    /// [`AzAgent::with_tree_bytes`] (default 1 GiB).
    tree_bytes: TreeBytes,
    /// Wall-clock cap set by [`AzAgent::with_movetime_cap`] (roadmap 1.1).
    /// `None` when no cap was set: every search then uses the caller's own
    /// [`Budget::time`], less only its safety reserve (`time_after_reserve`).
    movetime_cap: Option<Duration>,
    /// Node cap set by [`AzAgent::with_nodes_cap`] (roadmap 1.1, twin of
    /// `movetime_cap` for `--tc nodes=` runs). `None` when no cap was set:
    /// every search then uses the caller's own [`Budget::nodes`] unmodified,
    /// same as before this addendum.
    nodes_cap: Option<u64>,
    /// Second network for long time budgets and the budget from which it
    /// plays, set by [`AzAgent::with_long_net`] (roadmap §10 item 5). `None`
    /// when no long network was given: every search then uses `net`.
    long: Option<(PolicyValueNet, Duration)>,
    /// Whether the held `tree` was built by the long network: a search that
    /// picks the other network drops the tree first, so values of two
    /// networks are never mixed in one tree.
    tree_long: bool,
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
            tree: None,
            tablebase: None,
            tablebase_root: None,
            helper_tablebases: Vec::new(),
            threads: 1,
            tree_bytes: TreeBytes::default(),
            movetime_cap: None,
            nodes_cap: None,
            long: None,
            tree_long: false,
        }
    }

    /// Gives the agent a second network, used instead of the main one for
    /// every search whose time budget is at least `threshold` (see
    /// `AzAgent::uses_long_net` for the exact rule). A search with no time
    /// budget (nodes or depth only) always uses the main network. The helper
    /// threads of a search use the same network as its main thread.
    #[must_use]
    pub fn with_long_net(mut self, net: PolicyValueNet, threshold: Duration) -> Self {
        self.long = Some((net, threshold));
        self
    }

    /// Replaces the base seed and restarts the per-move generator from it, as
    /// [`Agent::new_game`] would, dropping any held tree. Lets a caller that
    /// searches many unrelated positions with one agent (`tk-tools book
    /// build`) make every search a pure function of `(position, seed)`
    /// without rebuilding the network each time.
    pub fn reseed(&mut self, seed: u64) {
        self.seed = seed;
        self.rng = Rng::new(seed);
        self.tree = None;
    }

    /// Caps the wall-clock time every search this agent runs may spend on one
    /// move (roadmap 1.1, `tk_agents::spec` `movetime=<ms>`): lets an arena
    /// run a single common `--tc movetime=` for both agents while this one
    /// plays at a smaller effective budget, without ever exceeding it and
    /// losing on time against the referee's clock (which is measured against
    /// the common, larger `--tc` value). See `AzAgent::effective_budget`
    /// for exactly how this combines with a caller-supplied
    /// [`Budget::time`]: it only ever shrinks that budget, or supplies one
    /// when the caller gave none, never grows it.
    #[must_use]
    pub fn with_movetime_cap(mut self, cap: Duration) -> Self {
        self.movetime_cap = Some(cap);
        self
    }

    /// Caps the number of nodes every search this agent runs may spend on
    /// one move (roadmap 1.1, `tk_agents::spec` `nodes=<n>`): the twin of
    /// [`AzAgent::with_movetime_cap`] for scaling curves measured at fixed
    /// nodes (`--tc nodes=2N` with one side capped to `N`) rather than under
    /// a clock. See `AzAgent::effective_budget` for exactly how this
    /// combines with a caller-supplied [`Budget::nodes`]: it only ever
    /// shrinks that budget, or supplies one when the caller gave none, never
    /// grows it. [`Budget::time`] and [`Budget::depth`] are untouched by
    /// this cap.
    #[must_use]
    pub fn with_nodes_cap(mut self, cap: u64) -> Self {
        self.nodes_cap = Some(cap);
        self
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
        let root = root.into();
        self.tablebase = Some(tk_tablebase::Probe::new(&root));
        self.tablebase_root = Some(root);
        self.rebuild_helper_probes();
        self
    }

    /// Sets the total number of search threads one move uses (default 1):
    /// the calling thread plus `threads - 1` helpers, each with its own
    /// [`NetworkEvaluator`] over the shared network (and its own tablebase
    /// probe when [`AzAgent::with_tablebase`] was used, so the tablebase's
    /// loaded-layer memory is multiplied by `threads`). At fixed nodes the
    /// result is identical to 1 thread; under a clock, more threads buy more
    /// search. The result does not depend on the order in which this and
    /// [`AzAgent::with_tablebase`] are called.
    ///
    /// # Panics
    /// If `threads` is outside `1..=64`.
    #[must_use]
    pub fn with_threads(mut self, threads: usize) -> Self {
        assert!(
            (1..=MAX_THREADS).contains(&threads),
            "az: threads must be in 1..={MAX_THREADS}, got {threads}"
        );
        self.threads = threads;
        self.rebuild_helper_probes();
        self
    }

    /// Sets how many bytes of nodes and edges one search tree may hold
    /// (default 1 GiB, [`TreeBytes`]): past it the search keeps running but
    /// stops growing its tree. Below it nothing changes, so it only matters
    /// for long searches, and a measurement that must reproduce sets it
    /// explicitly.
    #[must_use]
    pub fn with_tree_bytes(mut self, bytes: TreeBytes) -> Self {
        self.tree_bytes = bytes;
        self
    }

    /// Sets every tablebase probe's load mode for one search (roadmap 4.9,
    /// ADR 0014 addendum 2026-10-14): under a clock (`budget.time`) a cold
    /// layer file loads in the background and its leaves are valued by the
    /// network meanwhile, because a synchronous read can stall 27-38 ms and
    /// overshoot a `movetime=100` deadline; without a clock (nodes/depth) it
    /// reads blocking, which keeps fixed-node searches deterministic.
    fn set_probe_load_mode(&mut self, budget: &Budget) {
        let mode = if budget.time.is_some() {
            tk_tablebase::LoadMode::NonBlocking
        } else {
            tk_tablebase::LoadMode::Blocking
        };
        for probe in self
            .tablebase
            .iter_mut()
            .chain(self.helper_tablebases.iter_mut())
        {
            probe.set_load_mode(mode);
        }
    }

    /// Rebuilds `helper_tablebases` from `tablebase_root` and `threads`.
    fn rebuild_helper_probes(&mut self) {
        self.helper_tablebases = match &self.tablebase_root {
            Some(root) => (1..self.threads)
                .map(|_| tk_tablebase::Probe::new(root))
                .collect(),
            None => Vec::new(),
        };
    }

    /// Loads an opening book from `path` (ADR 0018 D3, Fase 6 Paso 4).
    /// Optional and explicit, same failure criterion as `net=` itself: fails
    /// eagerly if `<path>` does not load as a valid book, rather than
    /// degrading silently to always searching.
    ///
    /// Among several moves recorded for the same position the one with the
    /// highest weight is played ([`crate::book::pick`]), deterministically.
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
/// (Fase 7 Bloque 3): shared by [`AzAgent::choose_with_insight`] and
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
        visits: report.visits,
        policy_q: report.policy_q,
        root_value: report.root_value,
        best_value: report.best_value,
        carried_visits: report.carried_visits,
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
    visits: Vec<(Move, u32)>,
    policy_q: Vec<(Move, f32)>,
    root_value: f32,
    carried_visits: u64,
}

impl From<tk_search::mcts::GumbelReport> for GumbelReportOwned {
    fn from(r: tk_search::mcts::GumbelReport) -> Self {
        GumbelReportOwned {
            best_move: r.best_move,
            best_value: r.best_value,
            nodes: r.nodes,
            policy_target: r.policy_target,
            policy_logits: r.policy_logits,
            visits: r.visits,
            policy_q: r.policy_q,
            root_value: r.root_value,
            carried_visits: r.carried_visits,
        }
    }
}

/// Share of a caller's time budget, in percent, that the search leaves
/// unused on top of [`TIME_RESERVE_FIXED`] ([`time_after_reserve`]).
const TIME_RESERVE_PERCENT: u32 = 1;

/// Fixed part of the safety reserve taken from a caller's time budget
/// ([`time_after_reserve`]).
const TIME_RESERVE_FIXED: Duration = Duration::from_millis(10);

/// The time a search aims at when its caller gave it `time` (ADR 0016
/// addendum 2026-10-15): `time - (TIME_RESERVE_FIXED + 1 % of time)`, the
/// reserve never more than half of `time`. With the tree's segments above
/// the heap's direct-allocation threshold, a search returned at most 1.8 ms
/// past its deadline at `movetime=10000` with eight concurrent games
/// (2026-10-15); the reserve keeps a margin for what that sample did not
/// show (scheduler hiccups, a slower machine) well inside the arena's 50 ms
/// grace, at a cost of about 1 % of the clock.
fn time_after_reserve(time: Duration) -> Duration {
    let reserve = (TIME_RESERVE_FIXED + time * TIME_RESERVE_PERCENT / 100).min(time / 2);
    time - reserve
}

impl AzAgent {
    /// Whether a search given `budget` plays with the long network: one was
    /// set ([`AzAgent::with_long_net`]) and the search's time budget, the
    /// caller's [`Budget::time`] capped by [`AzAgent::with_movetime_cap`],
    /// taken *before* [`time_after_reserve`], is at least the threshold. No
    /// caller time means the main network, even with a cap, so fixed-node
    /// results do not change.
    fn uses_long_net(&self, budget: &Budget) -> bool {
        let Some((_, threshold)) = &self.long else {
            return false;
        };
        let time = budget
            .time
            .map(|t| self.movetime_cap.map_or(t, |cap| t.min(cap)));
        time.is_some_and(|t| t >= *threshold)
    }

    /// Applies [`AzAgent::with_movetime_cap`]'s and [`AzAgent::with_nodes_cap`]'s
    /// caps, if any, to `budget`, independently of each other: with no cap
    /// set for a given dimension, that field of `budget` passes through
    /// unchanged. With a wall-clock cap `c` set, [`Budget::time`] becomes
    /// `Some(min(t, c))` when the caller gave a time budget `t`, or
    /// `Some(c)` when it gave none at all (a `None` time budget is not
    /// "unlimited time" for this agent once a cap is set, the same reasoning
    /// [`Budget::UNLIMITED`]'s own doc comment gives for why it is only
    /// meaningful to agents that terminate on their own). A node cap `n`
    /// applies the identical rule to [`Budget::nodes`]. [`Budget::depth`] is
    /// never touched — neither cap has anything to say about depth.
    ///
    /// The single place every search entry point ([`AzAgent::choose_with_insight`],
    /// [`AzAgent::continue_thinking`], and transitively [`AzAgent::choose`]/
    /// [`AzAgent::choose_with_insight`]) applies both caps, so there is
    /// exactly one copy of this rule.
    ///
    /// Before the cap, a caller's [`Budget::time`] loses its safety reserve
    /// ([`time_after_reserve`], ADR 0016 addendum 2026-10-15): the caller's
    /// time is a deadline the referee enforces, while the cap is this
    /// agent's own choice of a smaller budget, so only the former is
    /// shortened. A budget with no time (nodes, depth) is untouched, so
    /// fixed-node results do not change.
    fn effective_budget(&self, budget: Budget) -> Budget {
        let caller_time = budget.time.map(time_after_reserve);
        let time = match self.movetime_cap {
            None => caller_time,
            Some(cap) => Some(caller_time.map_or(cap, |t| t.min(cap))),
        };
        let nodes = match self.nodes_cap {
            None => budget.nodes,
            Some(cap) => Some(budget.nodes.map_or(cap, |n| n.min(cap))),
        };
        Budget {
            time,
            nodes,
            ..budget
        }
    }

    /// Checks `self.book` for `pos`, returning a book-move `AgentReport`
    /// when it applies (Fase 7 Bloque 3: factored out of
    /// [`AzAgent::choose_with_insight`] so its own doc comment's claim of
    /// being "the only place `AzAgent` actually searches" stays true of
    /// that method rather than of this one small piece of it).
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
        let mv = crate::book::pick(&owned);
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
            score: tk_book::weight_to_score(weight, &self.rs),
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
    /// method that discards the insight.
    ///
    /// The *only* place `AzAgent` actually searches. Always stores whatever
    /// tree the search left behind in `self.tree` (roadmap 4.1): that is
    /// what lets [`AzAgent::continue_thinking`] work right after any call to
    /// this method, and what lets the *next* call to this method itself try
    /// to resume onto it (`self.tree.take()`, passed as
    /// `search_gumbel_resumable`'s own `previous`). A book hit clears
    /// `self.tree` and returns without searching at all -- nothing to resume
    /// onto, and a stale tree for the position that was just decided from
    /// the book would only cost memory.
    ///
    /// `history` is the game's key history (`tk_core::Game::history`), the
    /// same argument [`Agent::choose`] takes: the keys of the positions
    /// before `pos` that can still recur, oldest first (ADR 0023 D4).
    pub fn choose_with_insight(
        &mut self,
        pos: &Position,
        history: &[u64],
        budget: Budget,
        cancel: &AtomicBool,
        on_progress: &mut dyn FnMut(&GumbelProgress),
    ) -> (AgentReport, Option<GumbelInsight>) {
        if let Err(err) = budget.check(false) {
            panic!("az: {err}");
        }
        if let Some(report) = self.book_move(pos) {
            self.tree = None;
            return (report, None);
        }

        let use_long = self.uses_long_net(&budget);
        if use_long != self.tree_long {
            self.tree = None;
        }
        self.tree_long = use_long;
        let budget = self.effective_budget(budget);
        self.set_probe_load_mode(&budget);
        let net = select_net(&self.net, self.long.as_ref(), use_long);
        let evaluator = match self.tablebase.as_mut() {
            Some(tb) => NetworkEvaluator::with_tablebase(net, tb),
            None => NetworkEvaluator::new(net),
        };
        let helpers = helper_evaluators(net, &mut self.helper_tablebases, self.threads);
        let mut searcher = MctsSearcher::for_gumbel(evaluator)
            .with_helpers(helpers)
            .with_tree_bytes(self.tree_bytes);
        let previous = self.tree.take();
        let move_seed = self.rng.next_u64();
        let (report, session) = searcher.search_gumbel_resumable(
            pos,
            &self.rs,
            history,
            budget,
            &self.opts,
            move_seed,
            previous,
            cancel,
            on_progress,
        );
        let (agent_report, insight) = report_and_insight(&self.rs, report.into());
        self.tree = session;
        (agent_report, Some(insight))
    }

    /// Whether [`AzAgent::continue_thinking`] would actually resume a search
    /// right now: `self.tree` holds a tree, and it was built for exactly
    /// `pos`.
    #[must_use]
    pub fn can_continue(&self, pos: &Position) -> bool {
        self.tree
            .as_ref()
            .is_some_and(|session| session.position() == pos)
    }

    /// Spends `extra_budget` more searching `self.tree` (left behind by the
    /// most recent [`AzAgent::choose_with_insight`] or `continue_thinking`
    /// call), continuing the same *anytime-round* schedule instead of
    /// starting over -- see
    /// [`tk_search::mcts::MctsSearcher::continue_gumbel_session`]'s own doc
    /// comment for exactly what this preserves and what it does not (Fase 7
    /// Bloque 3). `None`, without searching at all, when
    /// [`AzAgent::can_continue`] says `pos` does not match whatever tree is
    /// currently held (no tree at all, or one built for a different
    /// position) -- a caller asking to continue is a request, never a
    /// promise this method is obliged to honour by searching from scratch
    /// instead.
    ///
    /// [`AzAgent::with_movetime_cap`]'s cap, if any, also applies to
    /// `extra_budget` (via `AzAgent::effective_budget`) exactly as it does
    /// to [`AzAgent::choose_with_insight`]'s own `budget`: `extra_budget` is
    /// itself a fresh per-call wall-clock allowance (`continue_gumbel_session`
    /// spends it in one more anytime round on top of the tree's existing
    /// nodes), not a share of a single whole-move budget the cap already
    /// bounded once, so bounding it again here is the same rule applied to
    /// the same kind of quantity, not a second, smaller cap stacked on it.
    pub fn continue_thinking(
        &mut self,
        pos: &Position,
        extra_budget: Budget,
        cancel: &AtomicBool,
        on_progress: &mut dyn FnMut(&GumbelProgress),
    ) -> Option<(AgentReport, GumbelInsight)> {
        if let Err(err) = extra_budget.check(false) {
            panic!("az: {err}");
        }
        if !self.can_continue(pos) {
            return None;
        }
        let session = self
            .tree
            .take()
            .expect("can_continue just checked this is Some");
        let extra_budget = self.effective_budget(extra_budget);
        self.set_probe_load_mode(&extra_budget);
        let net = select_net(&self.net, self.long.as_ref(), self.tree_long);
        let evaluator = match self.tablebase.as_mut() {
            Some(tb) => NetworkEvaluator::with_tablebase(net, tb),
            None => NetworkEvaluator::new(net),
        };
        let helpers = helper_evaluators(net, &mut self.helper_tablebases, self.threads);
        let mut searcher = MctsSearcher::for_gumbel(evaluator)
            .with_helpers(helpers)
            .with_tree_bytes(self.tree_bytes);
        let (report, session) =
            searcher.continue_gumbel_session(session, extra_budget, cancel, on_progress);
        let (agent_report, insight) = report_and_insight(&self.rs, report.into());
        self.tree = Some(session);
        Some((agent_report, insight))
    }

    /// Drops whatever tree [`AzAgent::choose_with_insight`]/`continue_thinking`
    /// left behind, without touching anything else (roadmap 4.1): a caller
    /// that is about to search or play a position outside this agent's own
    /// control (e.g. `bins/tk-engine`'s own book hit, which this agent never
    /// sees through [`Agent::choose`]) uses this to keep `self.tree` from
    /// being reused onto a position it no longer applies to.
    pub fn forget_tree(&mut self) {
        self.tree = None;
    }
}

/// Largest thread count [`AzAgent::with_threads`] accepts.
pub const MAX_THREADS: usize = 64;

/// The network one search runs on: the long one when `use_long` (which
/// implies one was set), the main one otherwise.
fn select_net<'a>(
    main: &'a PolicyValueNet,
    long: Option<&'a (PolicyValueNet, Duration)>,
    use_long: bool,
) -> &'a PolicyValueNet {
    match long {
        Some((net, _)) if use_long => net,
        _ => main,
    }
}

/// The `threads - 1` helper evaluators of one search: all over the same
/// `net`, each with its own probe from `probes` when the agent has a
/// tablebase (`probes` is empty otherwise).
fn helper_evaluators<'a>(
    net: &'a PolicyValueNet,
    probes: &'a mut [tk_tablebase::Probe],
    threads: usize,
) -> Vec<NetworkEvaluator<'a>> {
    if probes.is_empty() {
        (1..threads).map(|_| NetworkEvaluator::new(net)).collect()
    } else {
        probes
            .iter_mut()
            .map(|tb| NetworkEvaluator::with_tablebase(net, tb))
            .collect()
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
        // A fresh game means a fresh position: whatever tree the previous
        // game's last search left behind (roadmap 4.1) cannot apply to it.
        self.tree = None;
    }

    fn choose(&mut self, pos: &Position, history: &[u64], budget: Budget) -> AgentReport {
        let (report, _insight) =
            self.choose_with_insight(pos, history, budget, &AtomicBool::new(false), &mut |_| {});
        // `choose_with_insight` always stores the tree it just built, so a
        // plain `Agent::choose` caller (an arena game, `bins/tk-selfplay`
        // excepted -- it never builds `AzAgent`) keeps benefiting from tree
        // reuse across moves the same way `choose_with_insight`'s own
        // callers do.
        report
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
            c_base: DEFAULT_C_BASE,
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
            let report = agent.choose(&pos, &[], Budget::nodes(32));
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
            let report_a = a.choose(&pos, &[], Budget::nodes(32));
            let report_b = b.choose(&pos, &[], Budget::nodes(32));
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
        let first = agent.choose(&pos, &[], Budget::nodes(32));
        agent.new_game(&rs);
        let second = agent.choose(&pos, &[], Budget::nodes(32));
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
        let report = agent.choose(&pos, &[], Budget::nodes(32));

        assert_eq!(report.best_move, book_move);
        assert_eq!(
            report.score,
            tk_book::weight_to_score(55, &Ruleset::kazakh())
        );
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
        let report = agent.choose(&pos, &[], Budget::nodes(32));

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

        let report_small = small.choose(&pos, &[], Budget::nodes(8));
        let report_large = large.choose(&pos, &[], Budget::nodes(4096));

        assert_ne!(
            report_small.score, report_large.score,
            "score must depend on the search budget: got {:?} at 8 nodes and {:?} at 4096 nodes",
            report_small.score, report_large.score
        );
    }

    // ---- `with_long_net` (roadmap §10 item 5) ------------------------

    fn agent_with_long_net(threshold_ms: u64) -> AzAgent {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let long = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        AzAgent::new(net, default_opts(), 1)
            .with_long_net(long, Duration::from_millis(threshold_ms))
    }

    #[test]
    fn a_nodes_only_budget_uses_the_main_net_and_matches_an_agent_without_one() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let mut with_long = agent_with_long_net(1);
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let mut plain = AzAgent::new(net, default_opts(), 1);
        let a = with_long.choose(&pos, &[], Budget::nodes(32));
        let b = plain.choose(&pos, &[], Budget::nodes(32));
        assert!(!with_long.tree_long);
        assert_eq!((a.best_move, a.nodes, a.pv), (b.best_move, b.nodes, b.pv));
    }

    #[test]
    fn a_time_budget_at_or_above_the_threshold_selects_the_long_net() {
        let ms = Duration::from_millis;
        let agent = agent_with_long_net(1000);
        assert!(agent.uses_long_net(&Budget::time(ms(1000))));
        assert!(agent.uses_long_net(&Budget::time(ms(5000))));
        assert!(!agent.uses_long_net(&Budget::time(ms(999))));
        assert!(!agent.uses_long_net(&Budget::nodes(1 << 30)));
        // The cap bounds the budget the rule looks at; without caller time
        // the main net plays, cap or not.
        let capped = agent_with_long_net(1000).with_movetime_cap(ms(500));
        assert!(!capped.uses_long_net(&Budget::time(ms(5000))));
        assert!(!capped.uses_long_net(&Budget::nodes(8)));
        let capped = agent_with_long_net(1000).with_movetime_cap(ms(2000));
        assert!(capped.uses_long_net(&Budget::time(ms(5000))));
        assert!(!capped.uses_long_net(&Budget::nodes(8)));
        assert!(!capped.uses_long_net(&Budget::time(ms(500))));
        // No long net: never.
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let plain = AzAgent::new(net, default_opts(), 1);
        assert!(!plain.uses_long_net(&Budget::time(ms(5000))));
    }

    #[test]
    fn select_net_returns_the_long_net_only_when_asked() {
        let load = || PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let (main, long) = (load(), (load(), Duration::from_millis(1)));
        assert!(std::ptr::eq(select_net(&main, Some(&long), true), &long.0));
        assert!(std::ptr::eq(select_net(&main, Some(&long), false), &main));
        assert!(std::ptr::eq(select_net(&main, None, true), &main));
    }

    #[test]
    fn switching_net_between_moves_drops_the_retained_tree() {
        let rs = Ruleset::kazakh();
        let mut pos = Position::initial(&rs);
        let mut agent = agent_with_long_net(30);
        let first = agent.choose(&pos, &[], Budget::time(Duration::from_millis(60)));
        assert!(agent.tree_long);
        // Same net again: the long net still plays.
        pos.make_move(&rs, first.best_move);
        let reply = agent.choose(&pos, &[], Budget::time(Duration::from_millis(60)));
        assert!(agent.tree_long);
        pos.make_move(&rs, reply.best_move);
        // Short budget: the main net takes over and the long tree is gone.
        let (_, insight) = agent.choose_with_insight(
            &pos,
            &[],
            Budget::time(Duration::from_millis(10)),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert!(!agent.tree_long);
        assert_eq!(insight.expect("real search").carried_visits, 0);
    }

    // ---- `with_movetime_cap` / `effective_budget` (roadmap 1.1) ------

    #[test]
    fn effective_budget_only_takes_the_time_reserve_with_no_cap_set() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let agent = AzAgent::new(net, default_opts(), 1);
        let budget = Budget {
            time: Some(Duration::from_millis(50)),
            nodes: Some(10),
            depth: None,
        };
        assert_eq!(
            agent.effective_budget(budget),
            Budget {
                time: Some(Duration::from_micros(39_500)),
                ..budget
            }
        );
        assert_eq!(agent.effective_budget(Budget::nodes(10)), Budget::nodes(10));
    }

    #[test]
    fn effective_budget_fills_in_the_cap_when_no_time_budget_was_given() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let cap = Duration::from_millis(100);
        let agent = AzAgent::new(net, default_opts(), 1).with_movetime_cap(cap);
        let effective = agent.effective_budget(Budget::nodes(64));
        assert_eq!(effective.time, Some(cap));
        assert_eq!(effective.nodes, Some(64));
    }

    #[test]
    fn effective_budget_shrinks_a_larger_time_budget_to_the_cap() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let cap = Duration::from_millis(100);
        let agent = AzAgent::new(net, default_opts(), 1).with_movetime_cap(cap);
        let effective = agent.effective_budget(Budget::time(Duration::from_millis(500)));
        assert_eq!(effective.time, Some(cap));
    }

    #[test]
    fn effective_budget_leaves_a_smaller_time_budget_less_only_its_reserve() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let cap = Duration::from_millis(100);
        let agent = AzAgent::new(net, default_opts(), 1).with_movetime_cap(cap);
        let small = Duration::from_millis(20);
        let effective = agent.effective_budget(Budget::time(small));
        assert_eq!(effective.time, Some(Duration::from_millis(10)));
    }

    #[test]
    fn time_after_reserve_keeps_ten_ms_plus_one_percent_at_most_half() {
        let ms = Duration::from_millis;
        assert_eq!(time_after_reserve(ms(10_000)), ms(9_890));
        assert_eq!(time_after_reserve(ms(1_000)), ms(980));
        assert_eq!(time_after_reserve(ms(100)), ms(89));
        assert_eq!(time_after_reserve(ms(50)), Duration::from_micros(39_500));
        // From about 20 ms down the reserve is half the budget, never all
        // of it.
        assert_eq!(time_after_reserve(ms(20)), ms(10));
        assert_eq!(time_after_reserve(ms(8)), ms(4));
        assert_eq!(time_after_reserve(Duration::ZERO), Duration::ZERO);
        // A year-long `go infinite` budget does not overflow.
        let year = Duration::from_secs(365 * 24 * 3600);
        assert_eq!(time_after_reserve(year), year - ms(10) - year / 100);
    }

    #[test]
    fn a_movetime_cap_still_respects_a_node_budget() {
        let rs = Ruleset::kazakh();
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let mut agent =
            AzAgent::new(net, default_opts(), 1).with_movetime_cap(Duration::from_secs(10));
        agent.new_game(&rs);
        let pos = Position::initial(&rs);
        let report = agent.choose(&pos, &[], Budget::nodes(32));
        assert!(pos.legal_move_list(&rs).contains(report.best_move));
        assert!(report.nodes <= 32);
    }

    /// End-to-end regression for the cap actually reaching the search loop
    /// (as opposed to only `effective_budget` computing the right value in
    /// isolation, which every test above this one already checks): a
    /// `movetime=` far below the caller's own [`Budget::time`] must make
    /// [`Agent::choose`] return in far less than that caller budget. Built
    /// through [`crate::spec::build_az`], the real construction path
    /// `tk-arena-cli`'s `--tc movetime=2T` / `az:...,movetime=T` recipe
    /// actually goes through, not just `AzAgent::new` +
    /// `with_movetime_cap` directly.
    #[test]
    fn a_movetime_cap_bounds_choose_far_below_a_much_larger_caller_budget() {
        use crate::spec::{build_az, AgentSpec};
        use std::time::Instant;

        let rs = Ruleset::kazakh();
        let spec = AgentSpec::parse(&format!("az:net={},movetime=20", fixture_path().display()))
            .expect("valid spec");
        let mut agent = build_az(&spec, 0).expect("agent should build");
        agent.new_game(&rs);
        let pos = Position::initial(&rs);

        let start = Instant::now();
        let report = agent.choose(&pos, &[], Budget::time(Duration::from_secs(30)));
        let elapsed = start.elapsed();

        assert!(pos.legal_move_list(&rs).contains(report.best_move));
        assert!(
            elapsed < Duration::from_secs(5),
            "choose took {elapsed:?}, the 20ms movetime cap should have bounded it far below \
             the caller's 30s budget"
        );
    }

    /// Same as [`a_movetime_cap_bounds_choose_far_below_a_much_larger_caller_budget`]
    /// but for [`AzAgent::continue_thinking`]'s own `extra_budget`, the other
    /// entry point `AzAgent::effective_budget` applies the cap to.
    #[test]
    fn a_movetime_cap_bounds_continue_thinking_far_below_a_much_larger_extra_budget() {
        use crate::spec::{build_az, AgentSpec};
        use std::time::Instant;

        let rs = Ruleset::kazakh();
        let spec = AgentSpec::parse(&format!("az:net={},movetime=20", fixture_path().display()))
            .expect("valid spec");
        let mut agent = build_az(&spec, 0).expect("agent should build");
        agent.new_game(&rs);
        let pos = Position::initial(&rs);

        let _ = agent.choose_with_insight(
            &pos,
            &[],
            Budget::nodes(8),
            &AtomicBool::new(false),
            &mut |_| {},
        );

        let start = Instant::now();
        let (report, _insight) = agent
            .continue_thinking(
                &pos,
                Budget::time(Duration::from_secs(30)),
                &AtomicBool::new(false),
                &mut |_| {},
            )
            .expect("a tree for pos was just built");
        let elapsed = start.elapsed();

        assert!(pos.legal_move_list(&rs).contains(report.best_move));
        assert!(
            elapsed < Duration::from_secs(5),
            "continue_thinking took {elapsed:?}, the 20ms movetime cap should have bounded it \
             far below the caller's 30s extra_budget"
        );
    }

    // ---- `with_nodes_cap` / `effective_budget` (roadmap 1.1) ----------

    #[test]
    fn effective_budget_fills_in_the_node_cap_when_no_node_budget_was_given() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let agent = AzAgent::new(net, default_opts(), 1).with_nodes_cap(16);
        let effective = agent.effective_budget(Budget::time(Duration::from_millis(50)));
        assert_eq!(effective.nodes, Some(16));
        assert_eq!(effective.time, Some(Duration::from_micros(39_500)));
    }

    #[test]
    fn effective_budget_shrinks_a_larger_node_budget_to_the_cap() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let agent = AzAgent::new(net, default_opts(), 1).with_nodes_cap(16);
        let effective = agent.effective_budget(Budget::nodes(4096));
        assert_eq!(effective.nodes, Some(16));
    }

    #[test]
    fn effective_budget_leaves_a_smaller_node_budget_unchanged() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let agent = AzAgent::new(net, default_opts(), 1).with_nodes_cap(4096);
        let effective = agent.effective_budget(Budget::nodes(16));
        assert_eq!(effective.nodes, Some(16));
    }

    #[test]
    fn effective_budget_applies_both_caps_together_independently() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let time_cap = Duration::from_millis(100);
        let agent = AzAgent::new(net, default_opts(), 1)
            .with_movetime_cap(time_cap)
            .with_nodes_cap(16);
        let effective = agent.effective_budget(Budget {
            time: Some(Duration::from_secs(1)),
            nodes: Some(4096),
            depth: None,
        });
        assert_eq!(effective.time, Some(time_cap));
        assert_eq!(effective.nodes, Some(16));
    }

    /// End-to-end regression for the node cap actually reaching the search
    /// loop, mirroring
    /// [`a_movetime_cap_bounds_choose_far_below_a_much_larger_caller_budget`]:
    /// built through [`crate::spec::build_az`], `nodes=16` against a caller
    /// budget of `4096` must report far fewer nodes than the caller allowed.
    #[test]
    fn a_nodes_cap_bounds_choose_far_below_a_much_larger_caller_budget() {
        use crate::spec::{build_az, AgentSpec};

        let rs = Ruleset::kazakh();
        let spec = AgentSpec::parse(&format!("az:net={},nodes=16", fixture_path().display()))
            .expect("valid spec");
        let mut agent = build_az(&spec, 0).expect("agent should build");
        agent.new_game(&rs);
        let pos = Position::initial(&rs);

        let report = agent.choose(&pos, &[], Budget::nodes(4096));

        assert!(pos.legal_move_list(&rs).contains(report.best_move));
        assert!(
            report.nodes < 256,
            "choose reported {} nodes, the 16-node cap should have bounded it far below the \
             caller's 4096-node budget",
            report.nodes
        );
    }

    /// Same as [`a_nodes_cap_bounds_choose_far_below_a_much_larger_caller_budget`]
    /// but for [`AzAgent::continue_thinking`]'s own `extra_budget`.
    #[test]
    fn a_nodes_cap_bounds_continue_thinking_far_below_a_much_larger_extra_budget() {
        use crate::spec::{build_az, AgentSpec};

        let rs = Ruleset::kazakh();
        let spec = AgentSpec::parse(&format!("az:net={},nodes=16", fixture_path().display()))
            .expect("valid spec");
        let mut agent = build_az(&spec, 0).expect("agent should build");
        agent.new_game(&rs);
        let pos = Position::initial(&rs);

        let _ = agent.choose_with_insight(
            &pos,
            &[],
            Budget::nodes(8),
            &AtomicBool::new(false),
            &mut |_| {},
        );

        let (report, _insight) = agent
            .continue_thinking(
                &pos,
                Budget::nodes(4096),
                &AtomicBool::new(false),
                &mut |_| {},
            )
            .expect("a tree for pos was just built");

        assert!(pos.legal_move_list(&rs).contains(report.best_move));
        assert!(
            report.nodes < 256,
            "continue_thinking reported {} nodes, the 16-node cap should have bounded it far \
             below the caller's 4096-node extra_budget",
            report.nodes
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
            &[],
            Budget::nodes(32),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        let insight = insight.expect("a real search always reports an insight");
        let legal = pos.legal_move_list(&rs);
        assert_eq!(insight.policy_target.len(), legal.len());
        assert_eq!(insight.policy_logits.len(), legal.len());
        assert_eq!(insight.visits.len(), legal.len());
        assert_eq!(insight.policy_q.len(), legal.len());
        assert!(insight
            .policy_q
            .iter()
            .all(|&(_, q)| (-1.0..=1.0).contains(&q)));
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
            &[],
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
            &[],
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

    // ---- `continue_thinking`/`can_continue` (Fase 7 Bloque 3) -----------

    #[test]
    fn continue_thinking_spends_real_additional_work_and_keeps_the_position() {
        let rs = Ruleset::kazakh();
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let mut agent = AzAgent::new(net, default_opts(), 1);
        agent.new_game(&rs);
        let pos = Position::initial(&rs);

        let (first_report, _insight) = agent.choose_with_insight(
            &pos,
            &[],
            Budget::nodes(32),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert!(agent.can_continue(&pos));

        let (second_report, insight) = agent
            .continue_thinking(
                &pos,
                Budget::nodes(256),
                &AtomicBool::new(false),
                &mut |_| {},
            )
            .expect("a tree for pos was just built");
        assert!(second_report.nodes > first_report.nodes);
        assert!(pos.legal_move_list(&rs).contains(second_report.best_move));
        assert_eq!(insight.policy_target.len(), pos.legal_move_list(&rs).len());
        assert!(agent.can_continue(&pos));
    }

    #[test]
    fn continue_thinking_is_none_for_another_position() {
        let rs = Ruleset::kazakh();
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let mut agent = AzAgent::new(net, default_opts(), 1);
        agent.new_game(&rs);
        let pos = Position::initial(&rs);
        agent.choose_with_insight(
            &pos,
            &[],
            Budget::nodes(32),
            &AtomicBool::new(false),
            &mut |_| {},
        );

        let legal = pos.legal_move_list(&rs);
        let mut other = pos;
        let _ = other.make_move(&rs, legal[0]);

        assert!(!agent.can_continue(&other));
        assert!(agent
            .continue_thinking(
                &other,
                Budget::nodes(64),
                &AtomicBool::new(false),
                &mut |_| {}
            )
            .is_none());
    }

    // ---- Tree reuse between moves (roadmap 4.1) --------------------------

    #[test]
    fn reuse_carries_visits_after_the_opponents_reply() {
        let rs = Ruleset::kazakh();
        let net_w = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let net_b = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let mut white = AzAgent::new(net_w, default_opts(), 1);
        let mut black = AzAgent::new(net_b, default_opts(), 2);
        white.new_game(&rs);
        black.new_game(&rs);
        let mut pos = Position::initial(&rs);

        let mut saw_carry = false;
        for ply in 0..12 {
            if pos.is_terminal(&rs).is_some() {
                break;
            }
            let mover = if ply % 2 == 0 { &mut white } else { &mut black };
            let (report, insight) = mover.choose_with_insight(
                &pos,
                &[],
                Budget::nodes(512),
                &AtomicBool::new(false),
                &mut |_| {},
            );
            if insight.expect("real search").carried_visits > 0 {
                saw_carry = true;
            }
            let _ = pos.make_move(&rs, report.best_move);
        }
        assert!(
            saw_carry,
            "at least one move should have reused a subtree carried from an earlier search"
        );
    }

    #[test]
    fn new_game_drops_the_retained_tree() {
        let rs = Ruleset::kazakh();
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let mut agent = AzAgent::new(net, default_opts(), 1);
        agent.new_game(&rs);
        let pos = Position::initial(&rs);
        agent.choose_with_insight(
            &pos,
            &[],
            Budget::nodes(32),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert!(agent.tree.is_some());

        agent.new_game(&rs);
        assert!(agent.tree.is_none());
    }

    #[test]
    fn choose_also_retains_the_tree_for_reuse() {
        // `Agent::choose` is a thin wrapper over `choose_with_insight` that
        // discards the insight, not the tree: a caller that only ever calls
        // `choose` (e.g. an arena game) still benefits from reuse across
        // moves.
        let rs = Ruleset::kazakh();
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let mut agent = AzAgent::new(net, default_opts(), 1);
        agent.new_game(&rs);
        let pos = Position::initial(&rs);

        agent.choose(&pos, &[], Budget::nodes(32));
        assert!(agent.tree.is_some());
    }

    #[test]
    fn same_seed_same_game_with_reuse() {
        let rs = Ruleset::kazakh();
        let play = |seed_w: u64, seed_b: u64| {
            let net_w = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
            let net_b = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
            let mut white = AzAgent::new(net_w, default_opts(), seed_w);
            let mut black = AzAgent::new(net_b, default_opts(), seed_b);
            white.new_game(&rs);
            black.new_game(&rs);
            let mut pos = Position::initial(&rs);
            let mut moves = Vec::new();
            let mut carried = Vec::new();
            for ply in 0..8 {
                if pos.is_terminal(&rs).is_some() {
                    break;
                }
                let mover = if ply % 2 == 0 { &mut white } else { &mut black };
                let (report, insight) = mover.choose_with_insight(
                    &pos,
                    &[],
                    Budget::nodes(64),
                    &AtomicBool::new(false),
                    &mut |_| {},
                );
                moves.push(report.best_move);
                carried.push(insight.expect("real search").carried_visits);
                let _ = pos.make_move(&rs, report.best_move);
            }
            (moves, carried)
        };

        let (moves_a, carried_a) = play(1, 2);
        let (moves_b, carried_b) = play(1, 2);
        assert_eq!(moves_a, moves_b);
        assert_eq!(carried_a, carried_b);
    }

    #[test]
    fn book_hit_drops_the_tree() {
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

        // A position the book does not cover: builds a real tree first.
        let mut other = pos;
        let _ = other.make_move(&rs, book_move);
        agent.choose_with_insight(
            &other,
            &[],
            Budget::nodes(32),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert!(agent.tree.is_some());

        // `pos` itself is covered by the book: must drop whatever tree was
        // held.
        let (report, insight) = agent.choose_with_insight(
            &pos,
            &[],
            Budget::nodes(32),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert_eq!(report.best_move, book_move);
        assert!(insight.is_none());
        assert!(agent.tree.is_none());
        std::fs::remove_file(&path).ok();
    }

    /// Plays `plies` moves with tree reuse at `Budget::nodes(2000)` and
    /// returns everything each search reported, as text (the insight has no
    /// `PartialEq`, and `Debug` prints floats exactly).
    fn play_with_threads(threads: usize, plies: usize) -> Vec<String> {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        play(
            AzAgent::new(net, default_opts(), 5).with_threads(threads),
            plies,
        )
    }

    /// [`play_with_threads`] for any agent.
    fn play(mut agent: AzAgent, plies: usize) -> Vec<String> {
        let rs = Ruleset::kazakh();
        agent.new_game(&rs);
        let mut pos = Position::initial(&rs);
        let mut out = Vec::new();
        for _ in 0..plies {
            if pos.is_terminal(&rs).is_some() {
                break;
            }
            let (report, insight) = agent.choose_with_insight(
                &pos,
                &[],
                Budget::nodes(2000),
                &AtomicBool::new(false),
                &mut |_| {},
            );
            out.push(format!("{report:?} {insight:?}"));
            let _ = pos.make_move(&rs, report.best_move);
        }
        out
    }

    /// A smaller tree cap changes nothing a search does not reach: 2,000
    /// simulations need well under 1 MiB.
    #[test]
    fn a_tree_cap_the_search_does_not_reach_changes_nothing() {
        let net = || PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let default = play(AzAgent::new(net(), default_opts(), 5), 6);
        let small = play(
            AzAgent::new(net(), default_opts(), 5)
                .with_tree_bytes(TreeBytes::from_mib(1).expect("1 MiB is addressable")),
            6,
        );
        assert_eq!(default, small);
    }

    #[test]
    fn four_threads_play_exactly_what_one_thread_plays_with_tree_reuse() {
        let one = play_with_threads(1, 10);
        let four = play_with_threads(4, 10);
        assert_eq!(one.len(), 10);
        assert_eq!(one, four);
    }

    #[test]
    #[should_panic(expected = "threads must be in 1..=64")]
    fn with_threads_rejects_zero() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let _ = AzAgent::new(net, default_opts(), 1).with_threads(0);
    }

    #[test]
    #[should_panic(expected = "threads must be in 1..=64")]
    fn with_threads_rejects_more_than_the_maximum() {
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let _ = AzAgent::new(net, default_opts(), 1).with_threads(65);
    }

    /// Helper probes exist exactly when there is both a tablebase and more
    /// than one thread, whichever order the two builders run in, and
    /// `new_game` keeps them.
    #[test]
    fn helper_probes_do_not_depend_on_the_builder_order() {
        let root = std::env::temp_dir().join("tk-agents-az-helper-probes-never-read");
        let make = || PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let tb_then_threads = AzAgent::new(make(), default_opts(), 1)
            .with_tablebase(&root)
            .with_threads(4);
        let threads_then_tb = AzAgent::new(make(), default_opts(), 1)
            .with_threads(4)
            .with_tablebase(&root);
        for agent in [&tb_then_threads, &threads_then_tb] {
            assert_eq!(agent.helper_tablebases.len(), 3);
            assert_eq!(agent.tablebase_root.as_deref(), Some(root.as_path()));
            assert!(agent.tablebase.is_some());
        }
        let mut agent = tb_then_threads.with_threads(2);
        assert_eq!(agent.helper_tablebases.len(), 1);
        agent.new_game(&Ruleset::kazakh());
        assert_eq!(agent.helper_tablebases.len(), 1);
        let no_tb = AzAgent::new(make(), default_opts(), 1).with_threads(4);
        assert!(no_tb.helper_tablebases.is_empty());
        let single = AzAgent::new(make(), default_opts(), 1).with_tablebase(&root);
        assert!(single.helper_tablebases.is_empty());
    }

    /// Writes a tiny complete bestemshi tablebase (every `(s, kazan_blanco)`
    /// layer for `s <= max_s`, the same construction as `net_eval`'s own
    /// tablebase test) under a fresh temp directory and returns its root.
    fn write_tiny_bestemshi_tablebase(max_s: u32, tag: &str) -> std::path::PathBuf {
        use tk_tablebase::format::{write_layer, Header, RulesetTag, FORMAT_VERSION};
        use tk_tablebase::{layer_file_path, solve_layer, TuzdikKey};

        let rs = Ruleset::bestemshi();
        let no_tuzdik = TuzdikKey(None, None);
        let root = std::env::temp_dir().join(format!(
            "tk-agents-az-threaded-tb-{tag}-{}",
            std::process::id()
        ));
        let mut layers: Vec<Vec<Vec<Vec<i16>>>> = Vec::new();
        for s in 0..=max_s {
            let mut per_kazan = Vec::new();
            for kazan_blanco in 0..=(rs.total_stones() - s as u16) {
                let values = solve_layer(&rs, s, kazan_blanco, no_tuzdik, &layers);
                let header = Header {
                    version: FORMAT_VERSION,
                    ruleset: RulesetTag::Bestemshi,
                    s,
                    entries: values.len() as u64,
                    checksum: 0,
                };
                let path = layer_file_path(&root, s, kazan_blanco);
                std::fs::create_dir_all(path.parent().expect("has a parent")).expect("mkdir");
                write_layer(&path, &header, &values).expect("write");
                per_kazan.push(vec![values]);
            }
            layers.push(per_kazan);
        }
        root
    }

    /// With a tablebase that fully covers the root's subtree, `threads=3`
    /// must still equal `threads=1`: every helper's own probe has to return
    /// the same exact values as the main one. A helper built without its
    /// probe would evaluate with the bare network and diverge.
    #[test]
    fn three_threads_with_a_tablebase_play_exactly_what_one_thread_plays() {
        use tk_core::Color;

        let rs = Ruleset::bestemshi();
        let root = write_tiny_bestemshi_tablebase(6, "threads");
        // Three single stones for each side, so the side to move has three
        // legal moves and the game goes on for several plies. Every position
        // below has at most six stones in play, so the tablebase covers the
        // whole subtree.
        let kazan_blanco = 22u16;
        let kazan_negro = rs.total_stones() - 6 - kazan_blanco;
        let pits = [1u8, 1, 1, 0, 0, 1, 1, 1, 0, 0];
        let pos = Position::from_parts(
            &rs,
            &pits,
            [kazan_blanco as u8, kazan_negro as u8],
            [0, 0],
            Color::White,
            0,
        );
        assert!(pos.is_terminal(&rs).is_none());
        assert!(pos.legal_move_list(&rs).len() >= 3);

        let run = |threads: usize| {
            let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
            let mut agent = AzAgent::new(net, default_opts(), 9)
                .with_tablebase(&root)
                .with_threads(threads);
            agent.new_game(&rs);
            let (report, insight) = agent.choose_with_insight(
                &pos,
                &[],
                Budget::nodes(400),
                &AtomicBool::new(false),
                &mut |_| {},
            );
            format!("{report:?} {insight:?}")
        };
        let one = run(1);
        let three = run(3);
        std::fs::remove_dir_all(&root).ok();
        assert_eq!(one, three);
    }

    /// Roadmap 4.9: a time budget makes every probe (main and helpers)
    /// non-blocking for that search, a nodes budget makes them blocking
    /// again.
    #[test]
    fn a_clock_budget_switches_every_probe_to_non_blocking_loads() {
        use tk_tablebase::LoadMode;

        let rs = Ruleset::bestemshi();
        let root = write_tiny_bestemshi_tablebase(2, "load-mode");
        let net = PolicyValueNet::load(fixture_path()).expect("fixture network should load");
        let mut agent = AzAgent::new(net, default_opts(), 9)
            .with_tablebase(&root)
            .with_threads(2);
        agent.new_game(&rs);
        let pos = Position::initial(&rs);
        let modes = |agent: &AzAgent| {
            let mut all = vec![agent.tablebase.as_ref().expect("probe").load_mode()];
            all.extend(agent.helper_tablebases.iter().map(|p| p.load_mode()));
            all
        };
        let _ = agent.choose_with_insight(
            &pos,
            &[],
            Budget::time(std::time::Duration::from_millis(20)),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert_eq!(modes(&agent), vec![LoadMode::NonBlocking; 2]);
        let _ = agent.choose_with_insight(
            &pos,
            &[],
            Budget::nodes(20),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert_eq!(modes(&agent), vec![LoadMode::Blocking; 2]);
        std::fs::remove_dir_all(&root).ok();
    }
}
