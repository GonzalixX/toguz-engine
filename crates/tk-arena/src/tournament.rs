//! Round-robin, gauntlet and single-match tournaments over pairs of games
//! with swapped colours (ADR 0010 §Aperturas y pares).

use std::error::Error;
use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tk_agents::rng::mix;
use tk_agents::{AgentSpec, BuildError};
use tk_core::{Color, Game, IllegalMoveError, Move, Ruleset, Winner};

use crate::agents::build_agent;
use crate::journal::Journal;
use crate::referee::{play_game, Forfeit, GameRecord, GameSetup, TimeControl};
use crate::stats::{Pentanomial, Sprt, SprtStatus};

/// Configuration shared by every match a [`Tournament`] runs.
#[derive(Debug, Clone)]
pub struct MatchConfig {
    /// The rule set every game is played under.
    pub rs: Ruleset,
    /// The time control every game is played under.
    pub tc: TimeControl,
    /// The openings played; each is a pair, played twice with swapped
    /// colours, so this also bounds the number of pairs.
    pub openings: Vec<Vec<Move>>,
    /// The base seed pairs derive their own seeds from.
    pub seed: u64,
    /// Number of worker threads used to play pairs concurrently. At least 1.
    pub threads: usize,
    /// SPRT parameters, if the match should stop early on a significant
    /// result.
    pub sprt: Option<Sprt>,
    /// The `Event` header written on every game.
    pub event: String,
    /// The exact journal file [`run_match`] resumes from and appends every
    /// finished pair to (see [`crate::journal`]); `None` keeps the match in
    /// memory only. [`run`] appends `.<k>` to the file name for pairing `k`.
    pub journal: Option<PathBuf>,
}

/// A set of pairings to play.
#[derive(Debug, Clone)]
pub enum Tournament {
    /// A single pairing between two agents.
    Match(AgentSpec, AgentSpec),
    /// Every unordered pairing among a group of agents.
    RoundRobin(Vec<AgentSpec>),
    /// One agent against every member of a panel.
    Gauntlet(AgentSpec, Vec<AgentSpec>),
}

impl Tournament {
    /// The ordered pairings this tournament plays.
    #[must_use]
    pub fn pairings(&self) -> Vec<(AgentSpec, AgentSpec)> {
        match self {
            Tournament::Match(a, b) => vec![(a.clone(), b.clone())],
            Tournament::RoundRobin(agents) => {
                let mut pairs = Vec::new();
                for i in 0..agents.len() {
                    for j in (i + 1)..agents.len() {
                        pairs.push((agents[i].clone(), agents[j].clone()));
                    }
                }
                pairs
            }
            Tournament::Gauntlet(a, panel) => {
                panel.iter().map(|p| (a.clone(), p.clone())).collect()
            }
        }
    }
}

/// The two games of one pair: `games[0]` has A playing white, `games[1]` has
/// B playing white.
#[derive(Debug)]
pub struct PairResult {
    /// This pair's index among the match's openings.
    pub index: usize,
    /// The seed this pair was derived from.
    pub seed: u64,
    /// The two games of the pair.
    pub games: [GameRecord; 2],
}

impl PairResult {
    /// A's points in each game of the pair: `(white game, black game)`.
    #[must_use]
    pub fn points_for_a(&self) -> (crate::stats::GamePoints, crate::stats::GamePoints) {
        (
            self.games[0].points(Color::White),
            self.games[1].points(Color::Black),
        )
    }
}

/// Wall-clock time spent inside `Agent::choose`, nodes reported and plies
/// actually chosen by one agent, summed over every game it played in a
/// [`MatchResult`] — by *agent*, not by colour, so it survives the colour
/// swap between the two games of a pair. Added to diagnose the "sign
/// anomaly" (`experiments/ELO.md`): whether a process-based agent's
/// measured strength is explained by an asymmetric split of wall-clock time
/// or nodes between the two sides.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AgentTotals {
    /// Wall-clock time spent inside `Agent::choose`, summed over every move
    /// this agent chose.
    pub elapsed: Duration,
    /// Sum of [`GameRecord::nodes`]'s per-move contributions for this
    /// agent, including a move that triggers a [`Forfeit::Timeout`].
    pub nodes: u64,
    /// Number of plies this agent actually chose.
    pub plies: u64,
}

/// The result of playing one pairing (A vs B) over every configured opening.
#[derive(Debug)]
pub struct MatchResult {
    /// Agent A (white in the first game of every pair).
    pub a: AgentSpec,
    /// Agent B (white in the second game of every pair).
    pub b: AgentSpec,
    /// Every pair played, in order. Truncated at the point an SPRT decision
    /// was reached, if any (ADR 0010).
    pub pairs: Vec<PairResult>,
    /// Pentanomial statistics from A's point of view, over `pairs`.
    pub pentanomial: Pentanomial,
    /// Forfeits committed by A, indexed by [`Forfeit::index`].
    pub forfeits_a: [u64; 3],
    /// Forfeits committed by B, indexed by [`Forfeit::index`].
    pub forfeits_b: [u64; 3],
    /// The SPRT status at the end of `pairs`, if a test was configured.
    pub sprt: Option<SprtStatus>,
    /// Number of pairs loaded from the journal and kept in `pairs`.
    pub resumed_pairs: usize,
    /// Wall-clock time spent playing this match in this process only.
    pub elapsed: Duration,
    /// Sum of [`GameRecord::nodes`] over every game in `pairs`.
    pub nodes: u64,
    /// A's per-agent totals over `pairs` (see [`AgentTotals`]).
    pub totals_a: AgentTotals,
    /// B's per-agent totals over `pairs` (see [`AgentTotals`]).
    pub totals_b: AgentTotals,
}

/// The result of running a whole [`Tournament`].
#[derive(Debug)]
pub struct TournamentResult {
    /// One [`MatchResult`] per pairing, in [`Tournament::pairings`] order.
    pub matches: Vec<MatchResult>,
    /// Wall-clock time spent on the whole tournament.
    pub elapsed: Duration,
}

/// A snapshot of a match's progress, passed to a [`ProgressFn`] after every
/// pair is incorporated into the running pentanomial.
pub struct Progress<'a> {
    /// Agent A.
    pub a: &'a AgentSpec,
    /// Agent B.
    pub b: &'a AgentSpec,
    /// Number of pairs incorporated so far.
    pub pairs_done: usize,
    /// Total number of pairs configured (before any early SPRT stop).
    pub pairs_total: usize,
    /// The running pentanomial.
    pub pentanomial: Pentanomial,
    /// The running SPRT status, if a test was configured.
    pub sprt: Option<SprtStatus>,
}

/// A callback invoked after each pair is incorporated into a match's running
/// statistics.
pub type ProgressFn<'a> = &'a (dyn Fn(&Progress<'_>) + Sync);

/// Everything that can go wrong while running a match or tournament.
#[derive(Debug)]
pub enum ArenaError {
    /// Building an agent from its [`AgentSpec`] failed.
    Build(BuildError),
    /// Spawning or negotiating with an external agent (e.g. a `tkp:cmd=…`
    /// process, ADR 0013) failed. Carries the underlying error's `Display`
    /// text, since `tk-arena` does not depend on `tk-protocol`'s error type
    /// beyond formatting it.
    External(String),
    /// Applying a pair's opening failed (the opening itself was not a legal
    /// move sequence).
    Opening {
        /// The pair index the failing opening belongs to.
        pair: usize,
        /// The underlying error.
        source: IllegalMoveError,
    },
    /// `cfg.tc`'s [`tk_core::Budget`] is not usable by one of the two agents
    /// (roadmap §5), caught at the same pre-flight stage as
    /// [`ArenaError::Build`]/[`ArenaError::External`], before any game is
    /// played.
    Budget {
        /// The offending agent's spec text.
        agent: String,
        /// The underlying error.
        source: tk_core::BudgetError,
    },
    /// The match journal could not be read, written or matched to this
    /// match (see [`crate::journal`]). Carries the path and the reason.
    Journal(String),
}

impl fmt::Display for ArenaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArenaError::Build(e) => write!(f, "failed to build agent: {e}"),
            ArenaError::External(e) => write!(f, "failed to build external agent: {e}"),
            ArenaError::Opening { pair, source } => {
                write!(f, "pair {pair}: illegal opening move: {source}")
            }
            ArenaError::Budget { agent, source } => {
                write!(f, "agent {agent:?}: {source}")
            }
            ArenaError::Journal(e) => write!(f, "journal {e}"),
        }
    }
}

impl Error for ArenaError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            ArenaError::Build(e) => Some(e),
            ArenaError::External(_) | ArenaError::Journal(_) => None,
            ArenaError::Opening { source, .. } => Some(source),
            ArenaError::Budget { source, .. } => Some(source),
        }
    }
}

/// Plays one game between `white_spec`/`black_spec`, tolerating a failure to
/// build either side's agent.
///
/// By the time `run_pair` calls this, `run_match` has already proven both
/// specs build successfully at least once (its pre-flight check); a
/// `build_agent` failure here is therefore assumed to be a transient
/// mid-tournament fault (e.g. a `tkp` process whose `spawn` failed because
/// the OS was slow to schedule it, observed after a laptop woke from
/// suspend) rather than a broken agent, so it is recorded as a
/// [`Forfeit::Crash`] for that side's game instead of aborting the match —
/// the same outcome a `panic!` inside `choose` already produces.
///
/// # Errors
///
/// [`ArenaError::Opening`] if `setup.opening` is not a legal move sequence.
fn play_or_forfeit(
    setup: &GameSetup<'_>,
    white_spec: &AgentSpec,
    white_seed: u64,
    black_spec: &AgentSpec,
    black_seed: u64,
    pair: usize,
) -> Result<GameRecord, ArenaError> {
    let mut white = match build_agent(white_spec, white_seed) {
        Ok(agent) => agent,
        Err(_) => return Ok(spawn_forfeit(setup, Color::White)),
    };
    let mut black = match build_agent(black_spec, black_seed) {
        Ok(agent) => agent,
        Err(_) => return Ok(spawn_forfeit(setup, Color::Black)),
    };
    play_game(setup, white.as_mut(), black.as_mut())
        .map_err(|source| ArenaError::Opening { pair, source })
}

/// Builds a [`GameRecord`] for a game that never started because `color`'s
/// agent could not be built. The opening is not applied (the game never
/// began, so there is no position to apply it to); the headers and the
/// forfeit bookkeeping (`PairResult::points_for_a`, `accumulate_forfeits`)
/// are otherwise exactly as if the game had been played and immediately
/// forfeited.
fn spawn_forfeit(setup: &GameSetup<'_>, color: Color) -> GameRecord {
    let mut game = Game::new(setup.rs);
    for (key, value) in &setup.headers {
        game.set_header(key.clone(), value.clone());
    }
    game.set_header("TimeControl", setup.tc.label());
    let winner = match color {
        Color::White => Winner::Black,
        Color::Black => Winner::White,
    };
    game.set_adjudication(winner, Forfeit::Crash.token());
    GameRecord {
        game,
        winner,
        forfeit: Some((color, Forfeit::Crash)),
        plies: 0,
        elapsed: Duration::ZERO,
        nodes: 0,
        elapsed_by: [Duration::ZERO; 2],
        nodes_by: [0; 2],
        plies_by: [0; 2],
    }
}

/// Per-pair headers and seeds, then the two games played.
fn run_pair(
    cfg: &MatchConfig,
    a: &AgentSpec,
    b: &AgentSpec,
    index: usize,
) -> Result<PairResult, ArenaError> {
    let opening = &cfg.openings[index];
    let pair_seed = mix(cfg.seed ^ index as u64);
    // Per-seat seeds (ADR 0010 addendum: each seat of each game of the pair
    // gets its own derived seed, so two agents sharing a spec never share an
    // RNG stream). `game` is 0 for the first game of the pair (A white), 1
    // for the second (B white).
    let seed_w0 = mix(pair_seed); // game 0, white seat (A)
    let seed_b0 = mix(pair_seed ^ 1); // game 0, black seat (B)
    let seed_w1 = mix(pair_seed ^ 2); // game 1, white seat (B)
    let seed_b1 = mix(pair_seed ^ 3); // game 1, black seat (A)

    // `cfg.tc`'s `TimeControl::Clock` managers, if any, are in A-is-white
    // convention (this pair's first game): `white_manager` is A's manager,
    // `black_manager` is B's. The second game swaps which colour each agent
    // plays, so its time control swaps the two managers right back with it
    // (`with_swapped_managers`) -- a manager stays attached to the agent it
    // was configured for, never to a colour (ADR 0017 D5 addendum, "un
    // gestor por lado"). Every other `TimeControl` variant is unaffected.
    let setup0 = GameSetup {
        rs: cfg.rs,
        opening,
        tc: cfg.tc,
        headers: vec![
            ("Event".to_string(), cfg.event.clone()),
            ("Pair".to_string(), index.to_string()),
            ("Game".to_string(), "1".to_string()),
            ("Seed".to_string(), pair_seed.to_string()),
            ("SeedWhite".to_string(), seed_w0.to_string()),
            ("SeedBlack".to_string(), seed_b0.to_string()),
            ("White".to_string(), a.to_string()),
            ("Black".to_string(), b.to_string()),
        ],
    };
    let game0 = play_or_forfeit(&setup0, a, seed_w0, b, seed_b0, index)?;

    let setup1 = GameSetup {
        rs: cfg.rs,
        opening,
        tc: cfg.tc.with_swapped_managers(),
        headers: vec![
            ("Event".to_string(), cfg.event.clone()),
            ("Pair".to_string(), index.to_string()),
            ("Game".to_string(), "2".to_string()),
            ("Seed".to_string(), pair_seed.to_string()),
            ("SeedWhite".to_string(), seed_w1.to_string()),
            ("SeedBlack".to_string(), seed_b1.to_string()),
            ("White".to_string(), b.to_string()),
            ("Black".to_string(), a.to_string()),
        ],
    };
    let game1 = play_or_forfeit(&setup1, b, seed_w1, a, seed_b1, index)?;

    Ok(PairResult {
        index,
        seed: pair_seed,
        games: [game0, game1],
    })
}

/// Adds `pair`'s forfeits to `forfeits_a`/`forfeits_b`, from A's and B's
/// point of view (`pair.games[0]` has A white, `pair.games[1]` has B white).
fn accumulate_forfeits(pair: &PairResult, forfeits_a: &mut [u64; 3], forfeits_b: &mut [u64; 3]) {
    if let Some((color, kind)) = pair.games[0].forfeit {
        match color {
            Color::White => forfeits_a[kind.index()] += 1,
            Color::Black => forfeits_b[kind.index()] += 1,
        }
    }
    if let Some((color, kind)) = pair.games[1].forfeit {
        match color {
            Color::White => forfeits_b[kind.index()] += 1,
            Color::Black => forfeits_a[kind.index()] += 1,
        }
    }
}

/// Adds `pair`'s per-colour totals to `totals_a`/`totals_b`, from A's and
/// B's point of view (`pair.games[0]` has A white, `pair.games[1]` has B
/// white — same convention as [`accumulate_forfeits`]).
fn accumulate_agent_totals(
    pair: &PairResult,
    totals_a: &mut AgentTotals,
    totals_b: &mut AgentTotals,
) {
    let g0 = &pair.games[0];
    totals_a.elapsed += g0.elapsed_by[0];
    totals_a.nodes += g0.nodes_by[0];
    totals_a.plies += u64::from(g0.plies_by[0]);
    totals_b.elapsed += g0.elapsed_by[1];
    totals_b.nodes += g0.nodes_by[1];
    totals_b.plies += u64::from(g0.plies_by[1]);

    let g1 = &pair.games[1];
    totals_b.elapsed += g1.elapsed_by[0];
    totals_b.nodes += g1.nodes_by[0];
    totals_b.plies += u64::from(g1.plies_by[0]);
    totals_a.elapsed += g1.elapsed_by[1];
    totals_a.nodes += g1.nodes_by[1];
    totals_a.plies += u64::from(g1.plies_by[1]);
}

/// Bookkeeping shared by every worker thread of [`run_match`], guarded by a
/// single mutex so that pairs are incorporated into the running statistics
/// strictly in index order (ADR 0010: same report for any thread count).
struct Shared {
    slots: Vec<Option<PairResult>>,
    accounted: usize,
    pentanomial: Pentanomial,
    forfeits_a: [u64; 3],
    forfeits_b: [u64; 3],
    nodes: u64,
    totals_a: AgentTotals,
    totals_b: AgentTotals,
    stop_index: Option<usize>,
}

/// Runs one pairing (`a` vs `b`) of `cfg`, with `cfg.threads` worker threads.
///
/// Before playing anything, builds `a` and `b` once each and drops the
/// result: a genuinely broken agent (missing binary, a checkpoint that does
/// not load, an unknown internal agent name) fails fast here, with a clear
/// error, instead of surfacing as a wall of per-game forfeits. Once past
/// this check, a `build_agent` failure for a specific game (e.g. a `tkp`
/// process whose `spawn` failed because the OS was slow to schedule it) is
/// no longer fatal: it is recorded as that game's [`Forfeit::Crash`]
/// (`run_pair`/`play_or_forfeit`) and the match continues.
///
/// # Errors
///
/// See [`ArenaError`]. [`ArenaError::Build`]/[`ArenaError::External`] from
/// the pre-flight check above are always fatal. Otherwise, the first
/// [`ArenaError::Opening`] encountered by any worker aborts the match;
/// already-running pairs finish but are not reported.
pub fn run_match(
    cfg: &MatchConfig,
    a: &AgentSpec,
    b: &AgentSpec,
    progress: Option<ProgressFn<'_>>,
) -> Result<MatchResult, ArenaError> {
    // Pre-flight: prove `cfg.tc`'s budget is usable by both agents (roadmap
    // §5) before proving they can be built at all. `tk_agents::check_budget`
    // works from `spec` alone (no agent needed), so this runs even for a
    // `tkp` spec, which `tk_agents::build` itself does not know how to
    // build.
    let budget = cfg.tc.budget();
    tk_agents::check_budget(a, budget).map_err(|source| ArenaError::Budget {
        agent: a.to_string(),
        source,
    })?;
    tk_agents::check_budget(b, budget).map_err(|source| ArenaError::Budget {
        agent: b.to_string(),
        source,
    })?;

    // Prove both agents can be built at all before starting the match.
    // `seed` is irrelevant here (the agent is dropped immediately); reusing
    // `cfg.seed` keeps this deterministic without needing a new seed source.
    drop(build_agent(a, cfg.seed)?);
    drop(build_agent(b, cfg.seed ^ 1)?);

    let n = cfg.openings.len();
    let threads = cfg.threads.max(1);
    let start = Instant::now();

    // Resume: replay the pairs a previous run journaled (and fail on a
    // journal that belongs to another match) before any worker starts.
    let (journal, loaded) = match &cfg.journal {
        Some(path) => {
            let (j, pairs) = Journal::open(path, cfg, a, b)?;
            (Some(j), pairs)
        }
        None => (None, Vec::new()),
    };
    let journal = Mutex::new(journal);
    let mut was_loaded = vec![false; n];

    let next_index = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let mut initial = Shared {
        slots: (0..n).map(|_| None).collect(),
        accounted: 0,
        pentanomial: Pentanomial::new(),
        forfeits_a: [0; 3],
        forfeits_b: [0; 3],
        nodes: 0,
        totals_a: AgentTotals::default(),
        totals_b: AgentTotals::default(),
        stop_index: None,
    };
    for pair in loaded {
        let i = pair.index;
        was_loaded[i] = true;
        initial.slots[i] = Some(pair);
    }
    let mut replay_snapshots = Vec::new();
    drain_ready(
        &mut initial,
        cfg,
        n,
        progress.is_some(),
        &mut replay_snapshots,
    );
    if initial.stop_index.is_some() {
        stop.store(true, Ordering::Relaxed);
    }
    emit_progress(progress, a, b, replay_snapshots);
    let shared = Mutex::new(initial);
    let error: Mutex<Option<ArenaError>> = Mutex::new(None);
    // Hands `progress` deliveries over in accounting order: taken while
    // `shared` is still held and kept while the callback runs, so a thread
    // that accounted later cannot overtake one that accounted earlier. The
    // lock order is always `shared` then this one, and user code never runs
    // with `shared` taken.
    let progress_order: Mutex<()> = Mutex::new(());

    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let i = next_index.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    break;
                }
                if was_loaded[i] {
                    continue;
                }

                match run_pair(cfg, a, b, i) {
                    Ok(pair) => {
                        let journaled =
                            match journal.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                                Some(j) => j.append(&pair),
                                None => Ok(()),
                            };
                        if let Err(e) = journaled {
                            let mut err = error.lock().unwrap_or_else(|e| e.into_inner());
                            if err.is_none() {
                                *err = Some(e);
                            }
                            stop.store(true, Ordering::Relaxed);
                            break;
                        }
                        // Snapshots for `progress` are collected while the
                        // lock is held and the callback is only invoked
                        // after it is released (review note: never call
                        // user code with `Shared`'s mutex taken).
                        let mut snapshots = Vec::new();
                        let _in_order = {
                            let mut sh = shared.lock().unwrap_or_else(|e| e.into_inner());
                            sh.slots[i] = Some(pair);
                            drain_ready(&mut sh, cfg, n, progress.is_some(), &mut snapshots);
                            if sh.stop_index.is_some() {
                                stop.store(true, Ordering::Relaxed);
                            }
                            (!snapshots.is_empty())
                                .then(|| progress_order.lock().unwrap_or_else(|e| e.into_inner()))
                        };
                        emit_progress(progress, a, b, snapshots);
                    }
                    Err(e) => {
                        let mut err = error.lock().unwrap_or_else(|e| e.into_inner());
                        if err.is_none() {
                            *err = Some(e);
                        }
                        stop.store(true, Ordering::Relaxed);
                        break;
                    }
                }
            });
        }
    });

    if let Some(e) = error.into_inner().unwrap_or_else(|e| e.into_inner()) {
        return Err(e);
    }

    let mut shared = shared.into_inner().unwrap_or_else(|e| e.into_inner());
    let take_up_to = shared.stop_index.map_or(shared.accounted, |idx| idx + 1);
    let pairs: Vec<PairResult> = shared.slots[..take_up_to]
        .iter_mut()
        .map(|slot| slot.take().expect("accounted slots are always filled"))
        .collect();
    let resumed_pairs = was_loaded[..take_up_to].iter().filter(|&&l| l).count();

    let sprt = cfg.sprt.map(|s| s.status(&shared.pentanomial));

    Ok(MatchResult {
        a: a.clone(),
        b: b.clone(),
        pairs,
        pentanomial: shared.pentanomial,
        forfeits_a: shared.forfeits_a,
        forfeits_b: shared.forfeits_b,
        sprt,
        resumed_pairs,
        elapsed: start.elapsed(),
        nodes: shared.nodes,
        totals_a: shared.totals_a,
        totals_b: shared.totals_b,
    })
}

/// A progress snapshot taken under `Shared`'s lock: pairs done, total,
/// running pentanomial and SPRT status.
type Snapshot = (usize, usize, Pentanomial, Option<SprtStatus>);

/// Accounts every consecutive filled slot from `sh.accounted` on, in index
/// order, stopping at an SPRT decision (which sets `sh.stop_index`).
fn drain_ready(
    sh: &mut Shared,
    cfg: &MatchConfig,
    n: usize,
    want_snapshots: bool,
    snapshots: &mut Vec<Snapshot>,
) {
    while sh.stop_index.is_none() && sh.accounted < n {
        let next = sh.accounted;
        if sh.slots[next].is_none() {
            break;
        }
        let Shared {
            slots,
            forfeits_a,
            forfeits_b,
            nodes,
            totals_a,
            totals_b,
            pentanomial,
            ..
        } = &mut *sh;
        let pair_ref = slots[next].as_ref().unwrap();
        accumulate_forfeits(pair_ref, forfeits_a, forfeits_b);
        accumulate_agent_totals(pair_ref, totals_a, totals_b);
        let (first, second) = pair_ref.points_for_a();
        *nodes += pair_ref.games[0].nodes + pair_ref.games[1].nodes;
        pentanomial.add_pair(first, second);
        sh.accounted += 1;

        let sprt_status = cfg.sprt.map(|s| s.status(&sh.pentanomial));
        if let Some(status) = sprt_status {
            if status.decision != crate::stats::SprtDecision::Continue {
                sh.stop_index = Some(sh.accounted - 1);
            }
        }
        if want_snapshots {
            snapshots.push((sh.accounted, n, sh.pentanomial, sprt_status));
        }
    }
}

/// Invokes `progress`, if any, once per snapshot.
fn emit_progress(
    progress: Option<ProgressFn<'_>>,
    a: &AgentSpec,
    b: &AgentSpec,
    snapshots: Vec<Snapshot>,
) {
    if let Some(cb) = progress {
        for (pairs_done, pairs_total, pentanomial, sprt) in snapshots {
            cb(&Progress {
                a,
                b,
                pairs_done,
                pairs_total,
                pentanomial,
                sprt,
            });
        }
    }
}

/// Runs every pairing of `t` sequentially, using `cfg` for each. With
/// `cfg.journal` set, pairing `k` journals to that path with `.k` appended.
///
/// # Errors
///
/// See [`ArenaError`]; the first failing pairing aborts the whole run.
pub fn run(
    cfg: &MatchConfig,
    t: &Tournament,
    progress: Option<ProgressFn<'_>>,
) -> Result<TournamentResult, ArenaError> {
    let start = Instant::now();
    let mut matches = Vec::new();
    for (k, (a, b)) in t.pairings().into_iter().enumerate() {
        let pairing_cfg;
        let cfg = match &cfg.journal {
            Some(path) => {
                let mut name = path.clone().into_os_string();
                name.push(format!(".{k}"));
                pairing_cfg = MatchConfig {
                    journal: Some(PathBuf::from(name)),
                    ..cfg.clone()
                };
                &pairing_cfg
            }
            None => cfg,
        };
        matches.push(run_match(cfg, &a, &b, progress)?);
    }
    Ok(TournamentResult {
        matches,
        elapsed: start.elapsed(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::openings::random_openings;
    use crate::referee::Forfeit;
    use crate::stats::{GamePoints, SprtDecision};
    use std::sync::Arc;
    use tk_agents::{build, RandomAgent};
    use tk_clock::{clock_budget, clock_budget_trivial, ClockManager};
    use tk_core::{Agent, AgentReport, Position, Score};

    fn spec(name: &str) -> AgentSpec {
        AgentSpec::parse(name).unwrap()
    }

    /// Wraps a [`RandomAgent`], recording every [`tk_core::Budget::time`]
    /// it is given, alongside the position's stones on board at the time
    /// (in call order), without changing what it plays. Used to check
    /// which [`ClockManager`] a specific *agent* actually got budgeted
    /// under, independently of which colour it happened to play that game
    /// (`clock_manager_follows_the_agent_across_the_pairs_colour_swap`
    /// below).
    struct RecordingAgent {
        inner: RandomAgent,
        calls: Arc<Mutex<Vec<(Duration, u16)>>>,
    }

    impl RecordingAgent {
        fn new(seed: u64, calls: Arc<Mutex<Vec<(Duration, u16)>>>) -> Self {
            RecordingAgent {
                inner: RandomAgent::new(seed),
                calls,
            }
        }
    }

    impl Agent for RecordingAgent {
        fn name(&self) -> &str {
            "recording"
        }
        fn new_game(&mut self, rs: &Ruleset) {
            self.inner.new_game(rs);
        }
        fn choose(
            &mut self,
            pos: &Position,
            history: &[u64],
            budget: tk_core::Budget,
        ) -> AgentReport {
            let stones = pos.stones_on_board(&Ruleset::kazakh());
            let time = budget
                .time
                .expect("a TimeControl::Clock game always sets Budget::time");
            self.calls
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((time, stones));
            self.inner.choose(pos, history, budget)
        }
    }

    /// The test that matters for ADR 0017 D5's "un gestor por lado": a
    /// [`ClockManager`] stays attached to the same *agent* across the
    /// pair's colour swap, not to whichever colour it happens to play in a
    /// given game. Constructed so that it fails if a future change ties the
    /// manager to the colour instead: agent A (`ClockManager::Adaptive`)
    /// plays white in the pair's first game and black in its second; agent
    /// B (`ClockManager::Trivial`) plays black then white. If managers were
    /// colour-bound, B would get A's manager the moment it plays white, and
    /// vice versa.
    #[test]
    fn clock_manager_follows_the_agent_across_the_pairs_colour_swap() {
        let rs = Ruleset::kazakh();
        let base = Duration::from_secs(60);
        let total = rs.total_stones();

        // `MatchConfig::tc`'s "A is white in the pair's first game"
        // convention (see `run_pair`): `white_manager` is A's manager,
        // `black_manager` is B's.
        let tc0 = TimeControl::Clock {
            base,
            inc: Duration::ZERO,
            grace: TimeControl::DEFAULT_GRACE,
            white_manager: ClockManager::Adaptive,
            black_manager: ClockManager::Trivial,
        };
        let tc1 = tc0.with_swapped_managers();

        // Separate buffers per game (rather than one per agent) so the
        // check below only ever looks at each agent's *first* move of that
        // specific game, regardless of how many plies the whole game runs
        // for.
        let a_calls_g0 = Arc::new(Mutex::new(Vec::new()));
        let b_calls_g0 = Arc::new(Mutex::new(Vec::new()));

        // Pair's first game: A plays white, B plays black -- exactly
        // `run_pair`'s `setup0`.
        let mut a0 = RecordingAgent::new(1, a_calls_g0.clone());
        let mut b0 = RecordingAgent::new(2, b_calls_g0.clone());
        let setup0 = GameSetup {
            rs,
            opening: &[],
            tc: tc0,
            headers: Vec::new(),
        };
        play_game(&setup0, &mut a0, &mut b0).unwrap();

        let b_calls_g1 = Arc::new(Mutex::new(Vec::new()));
        let a_calls_g1 = Arc::new(Mutex::new(Vec::new()));

        // Pair's second game: colours swap, B plays white, A plays black --
        // exactly `run_pair`'s `setup1`.
        let mut b1 = RecordingAgent::new(3, b_calls_g1.clone());
        let mut a1 = RecordingAgent::new(4, a_calls_g1.clone());
        let setup1 = GameSetup {
            rs,
            opening: &[],
            tc: tc1,
            headers: Vec::new(),
        };
        play_game(&setup1, &mut b1, &mut a1).unwrap();

        let (a0_time, a0_stones) = a_calls_g0.lock().unwrap()[0];
        let (b0_time, _) = b_calls_g0.lock().unwrap()[0];
        let (b1_time, _) = b_calls_g1.lock().unwrap()[0];
        let (a1_time, a1_stones) = a_calls_g1.lock().unwrap()[0];

        // A's manager is Adaptive in both games, whether playing white
        // (game 1) or black (game 2): reconstruct the exact value from the
        // stones actually on board at that call.
        assert_eq!(
            a0_time,
            clock_budget(base, Duration::ZERO, a0_stones, total)
        );
        assert_eq!(
            a1_time,
            clock_budget(base, Duration::ZERO, a1_stones, total)
        );
        // B's manager is Trivial in both games, whether playing black
        // (game 1) or white (game 2, where a colour-bound bug would give it
        // A's Adaptive manager instead): Trivial ignores the position, so
        // the value is exactly the same both times.
        let trivial_value = clock_budget_trivial(base, Duration::ZERO);
        assert_eq!(b0_time, trivial_value);
        assert_eq!(b1_time, trivial_value);
    }

    /// The same claim as
    /// `clock_manager_follows_the_agent_across_the_pairs_colour_swap`, but
    /// through the real production entry point (`run_pair`, private but
    /// reachable from this same-file test module) instead of a hand-built
    /// pair of [`GameSetup`]s: fails if a future change stops calling
    /// [`TimeControl::with_swapped_managers`] for the pair's second game
    /// (or calls it for the first), because then the two games' recorded
    /// `TimeControl` headers would no longer be each other's manager-swap.
    #[test]
    fn run_pair_swaps_managers_with_colours_not_instead_of_them() {
        let rs = Ruleset::kazakh();
        let openings = random_openings(&rs, 2, 1, 1);
        let a = spec("random");
        let b = spec("greedy-capture");
        let mut cfg = base_config(openings, 1, None);
        cfg.tc = TimeControl::Clock {
            base: Duration::from_millis(500),
            inc: Duration::from_millis(10),
            grace: TimeControl::DEFAULT_GRACE,
            white_manager: ClockManager::Adaptive,
            black_manager: ClockManager::Trivial,
        };

        let pair = run_pair(&cfg, &a, &b, 0).unwrap();

        // Game 1: A plays white with `cfg.tc` exactly as configured (A's
        // own manager, Adaptive, as white).
        assert_eq!(
            pair.games[0].game.header("TimeControl"),
            Some(cfg.tc.label().as_str())
        );
        // Game 2: colours swap, but the manager stays with the agent, so
        // the label is `cfg.tc`'s managers swapped, not `cfg.tc` itself.
        let swapped_label = cfg.tc.with_swapped_managers().label();
        assert_eq!(
            pair.games[1].game.header("TimeControl"),
            Some(swapped_label.as_str())
        );
        assert_ne!(
            pair.games[0].game.header("TimeControl"),
            pair.games[1].game.header("TimeControl"),
            "a symmetric (colour-tied) TimeControl would make both games' \
             headers identical instead of each other's manager swap"
        );
    }

    /// An agent that always returns an out-of-range move, so every game it
    /// plays ends in an [`Forfeit::IllegalMove`] against it.
    struct AlwaysIllegalAgent;
    impl Agent for AlwaysIllegalAgent {
        fn name(&self) -> &str {
            "always-illegal"
        }
        fn new_game(&mut self, _rs: &Ruleset) {}
        fn choose(
            &mut self,
            _pos: &Position,
            _history: &[u64],
            _budget: tk_core::Budget,
        ) -> AgentReport {
            AgentReport::trivial(Move::new(15), Score::ZERO)
        }
    }

    #[test]
    fn round_robin_generates_all_unordered_pairs() {
        let agents = vec![spec("random"), spec("greedy-capture"), spec("greedy-eval")];
        let t = Tournament::RoundRobin(agents.clone());
        assert_eq!(
            t.pairings(),
            vec![
                (agents[0].clone(), agents[1].clone()),
                (agents[0].clone(), agents[2].clone()),
                (agents[1].clone(), agents[2].clone()),
            ]
        );
    }

    #[test]
    fn gauntlet_generates_one_pair_per_panel_member() {
        let a = spec("random");
        let panel = vec![spec("greedy-capture"), spec("greedy-eval")];
        let t = Tournament::Gauntlet(a.clone(), panel.clone());
        assert_eq!(
            t.pairings(),
            vec![(a.clone(), panel[0].clone()), (a, panel[1].clone())]
        );
    }

    fn base_config(openings: Vec<Vec<Move>>, threads: usize, sprt: Option<Sprt>) -> MatchConfig {
        MatchConfig {
            rs: Ruleset::kazakh(),
            tc: TimeControl::Depth(1),
            openings,
            seed: 123,
            threads,
            sprt,
            event: "test".to_string(),
            journal: None,
        }
    }

    #[test]
    fn thread_count_does_not_change_the_report() {
        let rs = Ruleset::kazakh();
        let openings = random_openings(&rs, 2, 6, 99);
        let a = AgentSpec::parse("random:seed=5").unwrap();
        let b = spec("greedy-capture");

        let cfg1 = base_config(openings.clone(), 1, None);
        let cfg4 = base_config(openings, 4, None);

        let m1 = run_match(&cfg1, &a, &b, None).unwrap();
        let m4 = run_match(&cfg4, &a, &b, None).unwrap();

        assert_eq!(m1.pentanomial.pairs(), 6);
        assert_eq!(m4.pentanomial.pairs(), 6);
        assert_eq!(m1.pairs.len(), m4.pairs.len());

        for (p1, p2) in m1.pairs.iter().zip(m4.pairs.iter()) {
            for (g1, g2) in p1.games.iter().zip(p2.games.iter()) {
                let tkn1 = g1.game.to_tkn(&Default::default()).unwrap();
                let tkn2 = g2.game.to_tkn(&Default::default()).unwrap();
                assert_eq!(tkn1, tkn2);
            }
            assert_eq!(
                p1.games[0].game.header("White"),
                Some(a.to_string().as_str())
            );
            assert_eq!(
                p1.games[0].game.header("Black"),
                Some(b.to_string().as_str())
            );
            assert_eq!(
                p1.games[1].game.header("White"),
                Some(b.to_string().as_str())
            );
            assert_eq!(
                p1.games[1].game.header("Black"),
                Some(a.to_string().as_str())
            );
        }

        // The per-agent totals go through a mutex when `threads > 1`
        // (`run_match`'s shared accumulator); check they land on the exact
        // same numbers as the single-threaded run. `elapsed` is wall-clock
        // time and is deliberately excluded: it is not deterministic across
        // thread counts.
        assert_eq!(m1.totals_a.nodes, m4.totals_a.nodes);
        assert_eq!(m1.totals_a.plies, m4.totals_a.plies);
        assert_eq!(m1.totals_b.nodes, m4.totals_b.nodes);
        assert_eq!(m1.totals_b.plies, m4.totals_b.plies);
        assert_eq!(m1.nodes, m1.totals_a.nodes + m1.totals_b.nodes);
        assert_eq!(m4.nodes, m4.totals_a.nodes + m4.totals_b.nodes);
    }

    /// Path to the minimal untrained network fixture `tk-net`'s own tests
    /// use, shared here (roadmap 4.1): a `--threads T` reproducibility test
    /// for `az`'s always-on tree reuse needs a real `az` agent, but nothing
    /// about the network itself.
    fn dummy_net_path() -> String {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../tk-net/tests/fixtures/dummy.safetensors"
        )
        .to_string()
    }

    /// `az` must reproduce `--threads 1` byte-for-byte exactly like every
    /// other agent (`thread_count_does_not_change_the_report`'s own
    /// invariant, `CLAUDE.md`'s "today `--threads T` reproduces `--threads 1`
    /// exactly" gotcha), including its always-on tree reuse between moves
    /// (roadmap 4.1): tree reuse only changes what one searcher carries over
    /// between its own moves, never how threads share (or rather, do not
    /// share) any state.
    #[test]
    fn thread_count_does_not_change_the_report_with_tree_reuse() {
        let rs = Ruleset::kazakh();
        let openings = random_openings(&rs, 2, 2, 99);
        let net = dummy_net_path();
        let a = AgentSpec::parse(&format!("az:net={net}")).unwrap();
        let b = AgentSpec::parse(&format!("az:net={net}")).unwrap();

        let cfg1 = MatchConfig {
            tc: TimeControl::Nodes(256),
            ..base_config(openings.clone(), 1, None)
        };
        let cfg2 = MatchConfig {
            tc: TimeControl::Nodes(256),
            ..base_config(openings, 2, None)
        };

        let m1 = run_match(&cfg1, &a, &b, None).unwrap();
        let m2 = run_match(&cfg2, &a, &b, None).unwrap();

        assert_eq!(m1.pairs.len(), m2.pairs.len());
        for (p1, p2) in m1.pairs.iter().zip(m2.pairs.iter()) {
            for (g1, g2) in p1.games.iter().zip(p2.games.iter()) {
                let tkn1 = g1.game.to_tkn(&Default::default()).unwrap();
                let tkn2 = g2.game.to_tkn(&Default::default()).unwrap();
                assert_eq!(tkn1, tkn2);
            }
        }
        assert_eq!(m1.totals_a.nodes, m2.totals_a.nodes);
        assert_eq!(m1.totals_b.nodes, m2.totals_b.nodes);
        assert_eq!(m1.nodes, m2.nodes);
    }

    /// Search threads inside one game (roadmap 4.3, `az:...,threads=T`) must
    /// not change a fixed-node match either: `threads=4` against `threads=1`
    /// plays the same games and spends the same nodes as `threads=1` on both
    /// sides, because the result at fixed nodes is independent of the number
    /// of search threads.
    #[test]
    fn search_threads_do_not_change_a_fixed_node_match() {
        let rs = Ruleset::kazakh();
        let openings = random_openings(&rs, 2, 2, 99);
        let net = dummy_net_path();
        let spec_with = |threads: usize| {
            AgentSpec::parse(&format!("az:net={net},seed=3,threads={threads}")).unwrap()
        };
        let cfg = MatchConfig {
            tc: TimeControl::Nodes(1000),
            ..base_config(openings, 1, None)
        };

        let single = run_match(&cfg, &spec_with(1), &spec_with(1), None).unwrap();
        let mixed = run_match(&cfg, &spec_with(4), &spec_with(1), None).unwrap();

        assert_eq!(single.pairs.len(), mixed.pairs.len());
        for (p1, p2) in single.pairs.iter().zip(mixed.pairs.iter()) {
            assert_eq!(p1.games.len(), p2.games.len());
            for (g1, g2) in p1.games.iter().zip(p2.games.iter()) {
                // The `White`/`Black` tags carry the spec text, which
                // differs by design (`threads=4` vs `threads=1`).
                let strip = |tkn: String| {
                    tkn.lines()
                        .filter(|l| !l.starts_with("[White") && !l.starts_with("[Black"))
                        .collect::<Vec<_>>()
                        .join("\n")
                };
                let tkn1 = strip(g1.game.to_tkn(&Default::default()).unwrap());
                let tkn2 = strip(g2.game.to_tkn(&Default::default()).unwrap());
                assert_eq!(tkn1, tkn2);
            }
        }
        assert_eq!(single.totals_a.nodes, mixed.totals_a.nodes);
        assert_eq!(single.totals_b.nodes, mixed.totals_b.nodes);
        assert_eq!(single.nodes, mixed.nodes);
    }

    #[test]
    fn thread_count_does_not_change_the_report_with_a_clock_and_different_managers_per_side() {
        let rs = Ruleset::kazakh();
        let openings = random_openings(&rs, 2, 6, 99);
        let a = AgentSpec::parse("random:seed=5").unwrap();
        let b = spec("greedy-capture");
        let tc = TimeControl::Clock {
            base: Duration::from_millis(500),
            inc: Duration::from_millis(10),
            grace: TimeControl::DEFAULT_GRACE,
            white_manager: ClockManager::Adaptive,
            black_manager: ClockManager::Trivial,
        };

        let mut cfg1 = base_config(openings.clone(), 1, None);
        cfg1.tc = tc;
        let mut cfg4 = base_config(openings, 4, None);
        cfg4.tc = tc;

        let m1 = run_match(&cfg1, &a, &b, None).unwrap();
        let m4 = run_match(&cfg4, &a, &b, None).unwrap();

        assert_eq!(m1.pairs.len(), m4.pairs.len());
        for (p1, p2) in m1.pairs.iter().zip(m4.pairs.iter()) {
            for (g1, g2) in p1.games.iter().zip(p2.games.iter()) {
                assert!(g1.forfeit.is_none(), "unexpected forfeit: {:?}", g1.forfeit);
                let tkn1 = g1.game.to_tkn(&Default::default()).unwrap();
                let tkn2 = g2.game.to_tkn(&Default::default()).unwrap();
                assert_eq!(tkn1, tkn2);
            }
        }
    }

    #[test]
    fn sprt_stops_early_and_is_thread_count_independent() {
        let rs = Ruleset::kazakh();
        let mut n = 400;
        let openings = random_openings(&rs, 2, n, 7);
        let a = spec("greedy-capture");
        let b = spec("random");

        let mut cfg = base_config(openings, 4, Some(Sprt::default()));
        let mut result = run_match(&cfg, &a, &b, None).unwrap();
        if result.sprt.map(|s| s.decision) != Some(SprtDecision::AcceptH1) {
            n = 1000;
            let openings = random_openings(&rs, 2, n, 7);
            cfg = base_config(openings, 4, Some(Sprt::default()));
            result = run_match(&cfg, &a, &b, None).unwrap();
        }
        assert_eq!(result.sprt.unwrap().decision, SprtDecision::AcceptH1);
        assert!(result.pairs.len() < n);

        let openings_seq = random_openings(&rs, 2, n, 7);
        let cfg_seq = base_config(openings_seq, 1, Some(Sprt::default()));
        let result_seq = run_match(&cfg_seq, &a, &b, None).unwrap();

        assert_eq!(result.pairs.len(), result_seq.pairs.len());
        assert_eq!(result.pentanomial, result_seq.pentanomial);
    }

    #[test]
    fn an_unknown_agent_aborts_the_match_with_build_error() {
        let rs = Ruleset::kazakh();
        let openings = random_openings(&rs, 2, 2, 1);
        let cfg = base_config(openings, 1, None);
        let a = spec("random");
        let b = AgentSpec::parse("nope").unwrap();
        let err = run_match(&cfg, &a, &b, None).unwrap_err();
        assert!(matches!(err, ArenaError::Build(_)));
    }

    /// `uct` ignores depth (roadmap §5): a depth-only `TimeControl` must be
    /// rejected at the pre-flight stage, before any game is played, naming
    /// the `uct` spec and covering `tk_agents::check_budget` from the arena
    /// side.
    #[test]
    fn a_depth_only_tc_aborts_the_match_with_budget_error_for_uct() {
        let rs = Ruleset::kazakh();
        let openings = random_openings(&rs, 2, 2, 1);
        let mut cfg = base_config(openings, 1, None);
        cfg.tc = TimeControl::Depth(1);
        let a = spec("uct");
        let b = spec("random");
        let err = run_match(&cfg, &a, &b, None).unwrap_err();
        match err {
            ArenaError::Budget { agent, source } => {
                assert_eq!(agent, a.to_string());
                assert_eq!(source, tk_core::BudgetError::DepthIgnored);
            }
            other => panic!("expected ArenaError::Budget, got {other:?}"),
        }
    }

    #[test]
    fn points_for_a_yields_the_expected_pentanomial_cube() {
        let rs = Ruleset::kazakh();

        // Game 1: A plays white against an agent that always forfeits, so A
        // wins.
        let mut white0 = build(&spec("random"), 1).unwrap();
        let mut black0 = AlwaysIllegalAgent;
        let setup0 = GameSetup {
            rs,
            opening: &[],
            tc: TimeControl::Depth(1),
            headers: Vec::new(),
        };
        let game0 = play_game(&setup0, white0.as_mut(), &mut black0).unwrap();

        // Game 2: A plays black against an agent that always forfeits when
        // playing black, i.e. A itself is the one forfeiting here, so A
        // loses.
        let mut white1 = build(&spec("random"), 2).unwrap();
        let mut black1 = AlwaysIllegalAgent;
        let setup1 = GameSetup {
            rs,
            opening: &[],
            tc: TimeControl::Depth(1),
            headers: Vec::new(),
        };
        let game1 = play_game(&setup1, white1.as_mut(), &mut black1).unwrap();

        let pair = PairResult {
            index: 0,
            seed: 0,
            games: [game0, game1],
        };
        let (first, second) = pair.points_for_a();
        assert_eq!(first, GamePoints::Win);
        assert_eq!(second, GamePoints::Loss);

        let mut p = Pentanomial::new();
        p.add_pair(first, second);
        assert_eq!(p.counts, [0, 0, 1, 0, 0]);
    }

    #[test]
    fn forfeit_by_b_playing_white_in_the_second_game_counts_for_b() {
        let rs = Ruleset::kazakh();

        let mut white0 = build(&spec("random"), 10).unwrap();
        let mut black0 = build(&spec("random"), 11).unwrap();
        let setup0 = GameSetup {
            rs,
            opening: &[],
            tc: TimeControl::Depth(1),
            headers: Vec::new(),
        };
        let game0 = play_game(&setup0, white0.as_mut(), black0.as_mut()).unwrap();
        assert_eq!(game0.forfeit, None);

        // B plays white in the second game of the pair and always forfeits.
        let mut white1 = AlwaysIllegalAgent;
        let mut black1 = build(&spec("random"), 12).unwrap();
        let setup1 = GameSetup {
            rs,
            opening: &[],
            tc: TimeControl::Depth(1),
            headers: Vec::new(),
        };
        let game1 = play_game(&setup1, &mut white1, black1.as_mut()).unwrap();
        assert_eq!(game1.forfeit, Some((Color::White, Forfeit::IllegalMove)));

        let pair = PairResult {
            index: 0,
            seed: 0,
            games: [game0, game1],
        };
        let mut forfeits_a = [0u64; 3];
        let mut forfeits_b = [0u64; 3];
        accumulate_forfeits(&pair, &mut forfeits_a, &mut forfeits_b);
        assert_eq!(forfeits_b[Forfeit::IllegalMove.index()], 1);
        assert_eq!(forfeits_a, [0, 0, 0]);
    }

    #[test]
    fn progress_callback_reports_monotonically_increasing_pairs_done() {
        let rs = Ruleset::kazakh();
        let openings = random_openings(&rs, 2, 12, 55);
        let cfg = base_config(openings, 4, None);
        let a = spec("random");
        let b = spec("greedy-capture");

        let calls: Mutex<Vec<usize>> = Mutex::new(Vec::new());
        let cb = |p: &Progress<'_>| {
            calls.lock().unwrap().push(p.pairs_done);
        };
        let progress_fn: ProgressFn<'_> = &cb;
        let result = run_match(&cfg, &a, &b, Some(progress_fn)).unwrap();

        let calls = calls.into_inner().unwrap();
        assert_eq!(calls.len(), result.pairs.len());
        for (i, &done) in calls.iter().enumerate() {
            assert_eq!(done, i + 1);
        }
    }

    /// An agent that reports a fixed, caller-chosen node count for every
    /// move, without actually searching. Used to check that
    /// [`accumulate_agent_totals`] attributes a move's cost to the *agent*
    /// that spent it, not to whichever colour it happened to play that
    /// game.
    struct NodeCostAgent {
        nodes_per_move: u64,
    }
    impl Agent for NodeCostAgent {
        fn name(&self) -> &str {
            "node-cost"
        }
        fn new_game(&mut self, _rs: &Ruleset) {}
        fn choose(
            &mut self,
            pos: &Position,
            _history: &[u64],
            _budget: tk_core::Budget,
        ) -> AgentReport {
            let moves = pos.legal_move_list(&Ruleset::kazakh());
            let best_move = moves.as_slice()[0];
            AgentReport {
                best_move,
                score: Score::ZERO,
                pv: vec![best_move],
                nodes: self.nodes_per_move,
                depth: 1,
            }
        }
    }

    #[test]
    fn agent_totals_follow_the_agent_across_the_pairs_colour_swap() {
        let rs = Ruleset::kazakh();
        let setup = GameSetup {
            rs,
            opening: &[],
            tc: TimeControl::Depth(1),
            headers: Vec::new(),
        };

        // Pair's first game: A (expensive) plays white, B (cheap) plays
        // black -- exactly `run_pair`'s `setup0`.
        let mut a0 = NodeCostAgent {
            nodes_per_move: 1_000,
        };
        let mut b0 = NodeCostAgent { nodes_per_move: 1 };
        let game0 = play_game(&setup, &mut a0, &mut b0).unwrap();
        let game0_nodes_by = game0.nodes_by;
        let game0_total = game0.nodes;

        // Pair's second game: colours swap, B (still cheap) plays white, A
        // (still expensive) plays black -- exactly `run_pair`'s `setup1`. A
        // colour-bound bug would instead make A's total come out cheap here.
        let mut b1 = NodeCostAgent { nodes_per_move: 1 };
        let mut a1 = NodeCostAgent {
            nodes_per_move: 1_000,
        };
        let game1 = play_game(&setup, &mut b1, &mut a1).unwrap();
        let game1_nodes_by = game1.nodes_by;
        let game1_total = game1.nodes;

        let pair = PairResult {
            index: 0,
            seed: 0,
            games: [game0, game1],
        };

        let mut totals_a = AgentTotals::default();
        let mut totals_b = AgentTotals::default();
        accumulate_agent_totals(&pair, &mut totals_a, &mut totals_b);

        // The sum invariant: no node is lost or double-counted going from
        // per-game, per-colour totals to per-match, per-agent totals.
        assert_eq!(totals_a.nodes + totals_b.nodes, game0_total + game1_total);
        // Attribution: A stays the expensive agent in both games of the
        // pair, whether it played white (game 0) or black (game 1).
        assert_eq!(totals_a.nodes, game0_nodes_by[0] + game1_nodes_by[1]);
        assert_eq!(totals_b.nodes, game0_nodes_by[1] + game1_nodes_by[0]);
        assert!(
            totals_a.nodes > totals_b.nodes,
            "A is the expensive agent in both games of the pair"
        );
    }
}
