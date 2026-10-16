//! `tk-engine`: the classical searcher (`tk-search` + `tk-eval`) behind the
//! TKP protocol (ADR 0013), with a `NetFile` option (Fase 6 Paso 1, ADR 0017)
//! that switches to the Gumbel AlphaZero agent (`tk-agents`, `tk-net`)
//! instead, and a `BookFile` option (Fase 6 Paso 4, ADR 0018) that plays
//! straight from an opening book when it covers the position, regardless of
//! which of the two search paths is active.
//!
//! A bare engine plays the v1 configuration (the champion's network, book and
//! tablebases) whenever those files are found ([`DEFAULT_NET`] and friends,
//! resolved by [`resolve_default`]); otherwise it is the classical searcher.

use std::io::{stdin, stdout};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tk_agents::az::DEFAULT_LONG_MS;
use tk_agents::{build_az, AgentSpec, AzAgent};
use tk_core::{Agent, AgentReport, Budget, Position, Ruleset};
use tk_eval::{Weights, WeightsError};
use tk_protocol::message::{Info, OptionDesc, OptionKind, PolicyEntry};
use tk_protocol::{serve, Engine};
use tk_search::mcts::{GumbelProgress, TreeBytes, TreeBytesError};
use tk_search::{Iteration, Options, Searcher};

/// The champion's network, relative to the repository root. Crowning a new
/// champion updates these three constants (and nothing else in this crate).
const DEFAULT_NET: &str = "data/nets/kazakh/fb311c-gen20.safetensors";

/// The residual network for long time budgets (roadmap §10 item 5), relative
/// to the repository root; optional, unlike [`DEFAULT_NET`].
const DEFAULT_LONG_NET: &str = "data/nets/kazakh/fb36-res3.safetensors";

/// The champion's opening book, relative to the repository root (see
/// [`DEFAULT_NET`]).
const DEFAULT_BOOK: &str = "data/books/kazakh-fb311c-gen20.tkb";

/// The real-game tablebase directory, relative to the repository root (see
/// [`DEFAULT_NET`]).
const DEFAULT_TB: &str = "data/tablebases/kazakh";

/// Directory every repository root contains; walking up from the executable
/// stops at the first ancestor that has it.
const ROOT_MARKER: &str = "data/nets/kazakh";

/// Parent directories of the executable searched for the repository root.
const ROOT_SEARCH_LEVELS: usize = 4;

/// Finds `rel` (a path relative to the repository root): first relative to
/// `cwd`, then relative to the repository root inferred from `exe_dir` (the
/// executable's directory and at most [`ROOT_SEARCH_LEVELS`] ancestors, the
/// first one containing [`ROOT_MARKER`]). `exists` is the filesystem
/// predicate, injected so the lookup is testable without a filesystem.
fn resolve_default(
    rel: &str,
    cwd: Option<&Path>,
    exe_dir: Option<&Path>,
    exists: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if let Some(cwd) = cwd {
        let candidate = cwd.join(rel);
        if exists(&candidate) {
            return Some(candidate);
        }
    }
    let root = exe_dir?
        .ancestors()
        .take(ROOT_SEARCH_LEVELS + 1)
        .find(|dir| exists(&dir.join(ROOT_MARKER)))?;
    let candidate = root.join(rel);
    exists(&candidate).then_some(candidate)
}

/// The default paths found on this machine, each independently.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct DefaultPaths {
    net: Option<String>,
    long_net: Option<String>,
    book: Option<String>,
    tb: Option<String>,
}

impl DefaultPaths {
    /// Resolves the defaults ([`resolve_default`]).
    fn find(
        cwd: Option<&Path>,
        exe_dir: Option<&Path>,
        exists: &dyn Fn(&Path) -> bool,
    ) -> DefaultPaths {
        let one =
            |rel: &str| resolve_default(rel, cwd, exe_dir, exists).map(|p| p.display().to_string());
        DefaultPaths {
            net: one(DEFAULT_NET),
            long_net: one(DEFAULT_LONG_NET),
            book: one(DEFAULT_BOOK),
            tb: one(DEFAULT_TB),
        }
    }

    /// [`DefaultPaths::find`] against the real filesystem, the process's
    /// working directory and the running executable.
    fn from_environment() -> DefaultPaths {
        let cwd = std::env::current_dir().ok();
        let exe = std::env::current_exe().ok();
        DefaultPaths::find(
            cwd.as_deref(),
            exe.as_deref().and_then(Path::parent),
            &|p| p.exists(),
        )
    }
}

/// The first-`go` notice when no default network exists.
const NO_DEFAULT_NET: &str =
    "no default network found; playing the classical searcher (set NetFile)";

/// How often the watcher thread polls the server's stop flag.
const POLL_INTERVAL: Duration = Duration::from_millis(1);

/// The `tk-search` / `tk-eval` engine, exposed over TKP.
///
/// `NetFile` (Fase 6 Paso 1, ADR 0017) switches the engine from the classic
/// `Searcher` to the Gumbel AlphaZero agent (`tk_agents::build_az`, Fase 7
/// Bloque 2 -- the concrete-type sibling of `tk_agents::build("az:net=…")`).
/// Left empty, `net_agent` stays `None` and every search goes through
/// `searcher` exactly as before this option existed: `NetFile` has no
/// observable effect on the classic path. When set, `NetFile` takes priority
/// over the classic evaluators `EvalFile`/`NnueFile`: those remain settable
/// (and are still applied to `searcher`), but do not affect what the engine
/// actually plays, since `az` and the classic searcher are alternative search
/// paths, not combined.
///
/// `TbPath` is different: it is a complement to `az`, not an alternative
/// (Fase 6 Paso 5, `crate::az::AzAgent::with_tablebase`). Once `NetFile` is
/// set, `net_agent` is rebuilt from whichever of `net_path`/`tb_path`/
/// `book_path` are currently loaded every time any one of the three changes
/// ([`build_net_agent`]), since TKP's `setoption` carries no guarantee about
/// the order `NetFile`/`TbPath`/`BookFile` arrive in — the tablebase and the
/// book must reach `net_agent` regardless of which option set them last.
///
/// `BookFile` (Fase 6 Paso 4, ADR 0018) sits in front of both search paths:
/// [`TkEngine::search`] checks it first, regardless of whether `net_agent` is
/// set, and returns a book move straight away when the position is covered
/// -- `net_agent`'s own book (wired in for the same reason as `TbPath`,
/// above) never actually gets consulted through this engine's `search` as a
/// result, but is kept in sync regardless so `az` behaves the same way built
/// directly from an [`tk_agents::AgentSpec`] as it does built through this
/// binary. Left empty, `book` stays `None` and every search behaves exactly
/// as before this option existed.
///
/// The tree behind both `go continue` (Fase 7 Bloque 3, ADR 0016 addendum
/// "Bloque 3") and ordinary tree reuse between moves (roadmap 4.1) lives
/// inside `net_agent` itself, not in a field of this struct: `net_agent`
/// always keeps its own tree and resumes onto it when the position it is
/// asked to search from is exactly one that tree already covers, whether or
/// not this was a `go continue` -- [`TkEngine::search`] only special-cases
/// `go continue` to prefer `AzAgent::continue_thinking` (an *intra*-move
/// continuation of the exact same position) over a fresh call to
/// `choose_with_insight` (which itself resumes onto a subtree of a
/// *different*, earlier position's tree, at depth 1 or 2). `net_agent`'s own
/// `new_game`/rebuild drop that tree at every point this struct itself would
/// otherwise need to.
struct TkEngine {
    searcher: Searcher,
    weights: Weights,
    hash_mb: usize,
    eval_file: String,
    tb_path: String,
    nnue_path: String,
    net_path: String,
    /// `LongNetFile` (roadmap §10 item 5): the network `net_agent` plays
    /// moves with when their time budget is at least `long_net_ms`; empty is
    /// none. Handled like `book_path`: stored whenever set, `net_agent` is
    /// rebuilt when one exists, no effect on the classical searcher.
    long_net_path: String,
    /// `LongNetMs` (default [`DEFAULT_LONG_MS`]): the time budget in
    /// milliseconds from which `long_net_path` plays.
    long_net_ms: u64,
    /// Concrete [`AzAgent`], not a boxed [`Agent`] (Fase 7 Bloque 2): this is
    /// what lets [`TkEngine::search`] reach
    /// [`tk_agents::az::AzAgent::choose_with_insight`] for live progress and
    /// the root policy, neither of which is part of the [`Agent`] trait.
    /// `NetFile` only ever builds `az`, never any other agent kind, so this
    /// was never really generic in spirit -- just in the type it happened to
    /// be stored as, before this addendum.
    net_agent: Option<AzAgent>,
    book_path: String,
    book: Option<tk_book::Book>,
    /// `Seed` (roadmap §5): the seed [`build_net_agent`] builds `az` with,
    /// mixed the same way an in-process `az` agent's own `seed=` spec
    /// parameter would be ([`tk_agents::build_az`]'s `seed` argument). Drives
    /// `az`'s own search only (Gumbel's root noise) -- never the book, which
    /// is deterministic (ADR 0018 addendum 2026-10-09). `net_seed` only
    /// changes when `Seed` is set or `net_agent` is rebuilt for another reason, never
    /// automatically at `new_game`. Defaults to `0`, matching
    /// [`build_net_agent`]'s previous hardcoded seed, so a session that never
    /// sends `Seed` behaves exactly as before this option existed.
    net_seed: u64,
    /// `Threads` (roadmap 4.3, default automatic since 4.8): total search threads `az` uses for
    /// one move, passed to [`build_net_agent`] as `threads=`. Handled like
    /// `net_seed`: stored whenever set, and `net_agent` is rebuilt in place
    /// when one exists. Ignored by the alpha-beta path. At fixed nodes it
    /// changes nothing about the result; under a clock it buys more search.
    ///
    /// `None` is `Threads 0` (automatic, roadmap 4.8): [`resolve_auto`]
    /// decides at every build of `net_agent`.
    net_threads: Option<usize>,
    /// `TreeMB` (roadmap 4.8): byte cap of one search tree in MiB, `None`
    /// being `TreeMB 0` (automatic, [`resolve_auto`]).
    net_tree_mb: Option<usize>,
    /// Logical cores of the machine, read once at start.
    cores: usize,
    /// Available physical RAM at engine start, `None` when it could not be
    /// read (the automatic `TreeMB` then falls back to
    /// [`FALLBACK_TREE_MIB`]).
    available_bytes: Option<u64>,
    /// Whether the resolved `az` configuration was already reported in an
    /// `info string` (once per engine process, at the first `go` with a net).
    config_reported: bool,
    /// The rule set of the last `new_game` (defaults to the server's own
    /// default, [`Ruleset::kazakh`]), replayed into a freshly rebuilt
    /// `net_agent` ([`build_net_agent`]) so a `TbPath`/`BookFile` that
    /// arrives mid-session does not reset it to `Ruleset::kazakh` regardless
    /// of what game is actually in progress.
    rs: Ruleset,
    /// `RepetitionDraw` (ADR 0023, default `true`): applied to `self.rs`
    /// both here and every time `new_game`/a `Ruleset` `setoption` rebuilds
    /// it from a fresh [`Ruleset::by_name`] (whose own default is always
    /// `true`), so this option survives a rule-set switch mid-session the
    /// same way `Seed` already does.
    repetition_draw: bool,
    /// The defaults applied at start (what the `option` lines advertise); all
    /// `None` when no network was found, since the book and the tablebase
    /// only belong to the v1 (network) configuration.
    defaults: DefaultPaths,
    /// Why the engine started classical (no default network, or the default
    /// set failed to load) while `NetFile` was never set: the first `go`
    /// says so, once.
    startup_warning: Option<String>,
}

/// Builds the `az` agent behind `NetFile`, combining `tb_path`/`book_path`
/// into its `tk_agents::AgentSpec` text (`tb=`/`book=`, both optional) so
/// that whichever of `TbPath`/`BookFile` is currently loaded reaches it
/// regardless of when it arrived relative to `NetFile` itself. Fails the
/// same way [`tk_agents::build`] does: eagerly, with an error naming the
/// offending path, never a silent fallback.
///
/// `seed` is `TkEngine::net_seed` (`Seed`, roadmap §5), threaded through
/// every call site so a rebuild triggered by `TbPath`/`BookFile`/`NetFile`
/// itself never silently resets it back to `0`. `threads` and `tree_mb` are
/// the already resolved `Threads`/`TreeMB` ([`TkEngine::build_agent`]).
fn build_net_agent(
    net_path: &str,
    tb_path: &str,
    book_path: &str,
    seed: u64,
    threads: usize,
    tree_mb: usize,
    long_net: (&str, u64),
) -> Result<AzAgent, String> {
    let mut text = format!("az:net={net_path},threads={threads},tree_mb={tree_mb}");
    let (long_net_path, long_ms) = long_net;
    if !long_net_path.is_empty() {
        text.push_str(&format!(",long_net={long_net_path},long_ms={long_ms}"));
    }
    if !tb_path.is_empty() {
        text.push_str(&format!(",tb={tb_path}"));
    }
    if !book_path.is_empty() {
        text.push_str(&format!(",book={book_path}"));
    }
    let spec = AgentSpec::parse(&text).map_err(|e| e.to_string())?;
    // `build_az`, not `tk_agents::build` (Fase 7 Bloque 2): the concrete
    // `AzAgent` this returns is what `net_agent` actually stores now, and
    // `build_az` is guaranteed to decide `az`'s defaults/seed the exact same
    // way `build` itself would for this spec -- the two share the same
    // parsing/construction code (`tk_agents::spec::parse_params`/
    // `construct_az`), on purpose, so this can never quietly diverge from
    // what `tk_agents::build("az:net=…")` would have built.
    build_az(&spec, seed).map_err(|e| e.to_string())
}

/// Most `Threads` the automatic setting ever picks (roadmap 4.3,
/// `experiments/log/2026-10-08-roadmap-4.3-threads.md`): root-parallel threads
/// over at most 9 Gumbel candidates scale about 2x up to 8 and are flat beyond.
const MAX_USEFUL_THREADS: usize = 8;

/// Smallest tree cap the automatic `TreeMB` picks, in MiB.
const MIN_AUTO_TREE_MIB: u64 = 256;

/// Tree cap in MiB when the machine's available memory cannot be read.
const FALLBACK_TREE_MIB: usize = 1024;

/// Available physical RAM now, `None` if the platform does not report it.
fn available_memory() -> Option<u64> {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    let bytes = sys.available_memory();
    (bytes > 0).then_some(bytes)
}

/// The largest `TreeMB` the search accepts ([`TreeBytes`]'s own limit).
fn max_tree_mib() -> usize {
    match TreeBytes::new(usize::MAX) {
        Err(TreeBytesError::TooLarge { max, .. }) => max >> 20,
        _ => usize::MAX >> 20,
    }
}

/// Resolves the automatic `Threads`/`TreeMB` (roadmap 4.8, ADR 0016 addendum
/// 2026-10-09). `threads`/`tree_mb` are the explicit settings (`None` = auto).
///
/// - Threads auto = `min(cores, MAX_USEFUL_THREADS)`, at least 1.
/// - TreeMB auto = `clamp(available / 2, 256 MiB, max_mib)`; the other half
///   is left to the tablebase probes (which load layer files lazily), the OS
///   and the network. With `available_bytes == None` it is
///   [`FALLBACK_TREE_MIB`] (itself clamped to `max_mib`).
///
/// Returns `(threads, tree_mib)`.
fn resolve_auto(
    threads: Option<usize>,
    tree_mb: Option<usize>,
    cores: usize,
    available_bytes: Option<u64>,
    max_mib: usize,
) -> (usize, usize) {
    let threads = threads.unwrap_or_else(|| cores.clamp(1, MAX_USEFUL_THREADS));
    let tree_mib = tree_mb.unwrap_or_else(|| match available_bytes {
        None => FALLBACK_TREE_MIB.min(max_mib),
        Some(avail) => {
            let mib = ((avail / 2) >> 20).clamp(MIN_AUTO_TREE_MIB, max_mib as u64);
            usize::try_from(mib).unwrap_or(max_mib)
        }
    });
    (threads, tree_mib)
}

impl TkEngine {
    /// Resolves `Threads`/`TreeMB` ([`resolve_auto`]) against this machine and
    /// builds the `az` agent for the given paths, already in `new_game` state.
    fn build_agent(
        &self,
        net_path: &str,
        tb_path: &str,
        book_path: &str,
    ) -> Result<AzAgent, String> {
        let (threads, tree_mib) = resolve_auto(
            self.net_threads,
            self.net_tree_mb,
            self.cores,
            self.available_bytes,
            max_tree_mib(),
        );
        let mut agent = build_net_agent(
            net_path,
            tb_path,
            book_path,
            self.net_seed,
            threads,
            tree_mib,
            (&self.long_net_path, self.long_net_ms),
        )?;
        agent.new_game(&self.rs);
        Ok(agent)
    }

    /// The resolved configuration, for the `info string` the first `go` with a
    /// network prints.
    fn config_line(&self) -> String {
        let (threads, tree_mib) = resolve_auto(
            self.net_threads,
            self.net_tree_mb,
            self.cores,
            self.available_bytes,
            max_tree_mib(),
        );
        let shown = |p: &str| if p.is_empty() { "none" } else { p }.to_string();
        format!(
            "config Threads {threads} ({}) TreeMB {tree_mib} ({}) NetFile {} LongNetFile {} (from {} ms) BookFile {} TbPath {}",
            if self.net_threads.is_none() {
                "auto"
            } else {
                "set"
            },
            if self.net_tree_mb.is_none() {
                "auto"
            } else {
                "set"
            },
            shown(&self.net_path),
            shown(&self.long_net_path),
            self.long_net_ms,
            shown(&self.book_path),
            shown(&self.tb_path),
        )
    }

    /// The classical searcher with every optional file unset.
    fn new() -> Self {
        let weights = Weights::default();
        let hash_mb = 256;
        let opts = Options {
            hash_mb,
            ..Options::default()
        };
        TkEngine {
            searcher: Searcher::new(weights, opts),
            weights,
            hash_mb,
            eval_file: String::new(),
            tb_path: String::new(),
            nnue_path: String::new(),
            net_path: String::new(),
            long_net_path: String::new(),
            long_net_ms: DEFAULT_LONG_MS,
            net_agent: None,
            book_path: String::new(),
            book: None,
            net_seed: 0,
            net_threads: None,
            net_tree_mb: None,
            cores: std::thread::available_parallelism().map_or(1, |n| n.get()),
            available_bytes: available_memory(),
            config_reported: false,
            rs: Ruleset::kazakh(),
            repetition_draw: true,
            defaults: DefaultPaths::default(),
            startup_warning: None,
        }
    }

    /// An engine playing the v1 configuration found in `found` (the network,
    /// with the book and tablebase beside it). Without a network, or if the
    /// set does not load, it is the classical searcher and the first `go`
    /// says so.
    fn with_defaults(found: &DefaultPaths) -> Self {
        let mut engine = TkEngine::new();
        let Some(net) = &found.net else {
            engine.startup_warning = Some(NO_DEFAULT_NET.to_string());
            return engine;
        };
        let apply = |engine: &mut TkEngine| -> Result<(), String> {
            if let Some(tb) = &found.tb {
                engine.set_option("TbPath", tb)?;
            }
            if let Some(book) = &found.book {
                engine.set_option("BookFile", book)?;
            }
            engine.set_option("NetFile", net)
        };
        match apply(&mut engine) {
            Ok(()) => {
                engine.defaults = found.clone();
                // Optional: a long network that fails to load leaves the v1
                // (net, book, tablebases) in place.
                if let Some(long_net) = &found.long_net {
                    if let Err(e) = engine.set_option("LongNetFile", long_net) {
                        eprintln!("tk-engine: default long network not loaded: {e}");
                        engine.startup_warning =
                            Some(format!("default long network failed to load: {e}"));
                        engine.defaults.long_net = None;
                    }
                }
            }
            Err(e) => {
                eprintln!("tk-engine: default configuration not loaded: {e}");
                engine = TkEngine::new();
                engine.startup_warning = Some(format!(
                    "default configuration failed to load: {e}; playing the classical searcher"
                ));
            }
        }
        engine
    }

    /// Rebuilds the classical searcher with the current `Hash`, weights,
    /// tablebase and NNUE.
    fn rebuild_searcher(&mut self) -> Result<(), String> {
        let opts = Options {
            hash_mb: self.hash_mb,
            ..*self.searcher.options()
        };
        self.searcher = Searcher::new(self.weights, opts);
        if !self.tb_path.is_empty() {
            self.searcher.load_tablebase(self.tb_path.clone());
        }
        if !self.nnue_path.is_empty() {
            self.searcher
                .load_nnue(self.nnue_path.clone())
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

impl Engine for TkEngine {
    fn id(&self) -> (String, String) {
        (
            format!("tk-engine {}", env!("CARGO_PKG_VERSION")),
            "toguz project".to_string(),
        )
    }

    /// `NetFile` set (`net_agent` is `Some`) means every search goes through
    /// Gumbel MCTS, which ignores depth (roadmap §5); the classic path
    /// (`net_agent` is `None`) accepts a depth-only budget the same way it
    /// always has.
    fn check_budget(&self, budget: &Budget) -> Result<(), String> {
        budget
            .check(self.net_agent.is_none())
            .map_err(|e| e.to_string())
    }

    fn options(&self) -> Vec<OptionDesc> {
        vec![
            OptionDesc {
                name: "Hash".to_string(),
                kind: OptionKind::Spin {
                    default: 256,
                    min: 1,
                    max: 65536,
                },
            },
            OptionDesc {
                name: "EvalFile".to_string(),
                kind: OptionKind::Str {
                    default: String::new(),
                },
            },
            OptionDesc {
                name: "TbPath".to_string(),
                kind: OptionKind::Str {
                    default: self.defaults.tb.clone().unwrap_or_default(),
                },
            },
            OptionDesc {
                name: "NnueFile".to_string(),
                kind: OptionKind::Str {
                    default: String::new(),
                },
            },
            OptionDesc {
                name: "NetFile".to_string(),
                kind: OptionKind::Str {
                    default: self.defaults.net.clone().unwrap_or_default(),
                },
            },
            OptionDesc {
                name: "LongNetFile".to_string(),
                kind: OptionKind::Str {
                    default: self.defaults.long_net.clone().unwrap_or_default(),
                },
            },
            OptionDesc {
                name: "LongNetMs".to_string(),
                kind: OptionKind::Spin {
                    default: DEFAULT_LONG_MS as i64,
                    min: 1,
                    max: i64::MAX,
                },
            },
            OptionDesc {
                name: "BookFile".to_string(),
                kind: OptionKind::Str {
                    default: self.defaults.book.clone().unwrap_or_default(),
                },
            },
            OptionDesc {
                name: "Seed".to_string(),
                kind: OptionKind::Spin {
                    default: 0,
                    min: 0,
                    max: i64::MAX,
                },
            },
            OptionDesc {
                name: "Threads".to_string(),
                kind: OptionKind::Spin {
                    default: 0,
                    min: 0,
                    max: tk_agents::az::MAX_THREADS as i64,
                },
            },
            OptionDesc {
                name: "TreeMB".to_string(),
                kind: OptionKind::Spin {
                    default: 0,
                    min: 0,
                    max: max_tree_mib() as i64,
                },
            },
            OptionDesc {
                name: "RepetitionDraw".to_string(),
                kind: OptionKind::Check { default: true },
            },
        ]
    }

    fn set_option(&mut self, name: &str, value: &str) -> Result<(), String> {
        match name {
            "Hash" => {
                let mb: usize = value
                    .parse()
                    .map_err(|_| format!("bad Hash value {value:?}"))?;
                if !(1..=65536).contains(&mb) {
                    return Err(format!("Hash out of range: {mb}"));
                }
                self.hash_mb = mb;
                self.rebuild_searcher()
            }
            "EvalFile" => {
                let weights = Weights::load(value).map_err(|e: WeightsError| e.to_string())?;
                self.weights = weights;
                self.searcher.set_weights(weights);
                self.eval_file = value.to_string();
                Ok(())
            }
            "TbPath" if value.is_empty() => {
                self.tb_path.clear();
                if !self.net_path.is_empty() {
                    self.net_agent = Some(self.build_agent(&self.net_path, "", &self.book_path)?);
                }
                self.rebuild_searcher()
            }
            "TbPath" => {
                if !std::path::Path::new(value).is_dir() {
                    return Err(format!("no such tablebase directory: {value:?}"));
                }
                if !self.net_path.is_empty() {
                    // `net_agent` already exists: rebuild it so the new
                    // tablebase reaches it too, whether `NetFile` or
                    // `TbPath` was set first (struct doc comment above).
                    self.net_agent =
                        Some(self.build_agent(&self.net_path, value, &self.book_path)?);
                }
                self.searcher.load_tablebase(value);
                self.tb_path = value.to_string();
                Ok(())
            }
            "NnueFile" => {
                self.searcher.load_nnue(value).map_err(|e| e.to_string())?;
                self.nnue_path = value.to_string();
                Ok(())
            }
            "NetFile" => {
                self.startup_warning = None;
                if value.is_empty() {
                    self.net_path.clear();
                    self.net_agent = None;
                    return Ok(());
                }
                // Reuses `tk_agents::build`'s own fail-fast validation of
                // `net=<path>` (shape/metadata included, not just a missing
                // file, same criterion as `nnue=`/`tb=`): a network that does
                // not load must fail the option instead of leaving the
                // engine silently playing alpha-beta. Combines whichever of
                // `TbPath`/`BookFile` were already set (struct doc comment
                // above), since `NetFile` may arrive after either of them.
                self.net_agent = Some(self.build_agent(value, &self.tb_path, &self.book_path)?);
                self.net_path = value.to_string();
                Ok(())
            }
            "BookFile" => {
                if value.is_empty() {
                    self.book_path.clear();
                    self.book = None;
                    if !self.net_path.is_empty() {
                        self.net_agent =
                            Some(self.build_agent(&self.net_path, &self.tb_path, "")?);
                    }
                    return Ok(());
                }
                let book = tk_book::Book::load(value).map_err(|e| e.to_string())?;
                self.book = Some(book);
                if !self.net_path.is_empty() {
                    self.net_agent =
                        Some(self.build_agent(&self.net_path, &self.tb_path, value)?);
                }
                self.book_path = value.to_string();
                Ok(())
            }
            "LongNetFile" => {
                // Same fail-fast criterion as `NetFile` while an agent
                // exists (its rebuild loads the network); with none, only
                // the file's existence is checked, as for `BookFile`. A
                // failure leaves the old value.
                if !value.is_empty()
                    && self.net_path.is_empty()
                    && !std::path::Path::new(value).is_file()
                {
                    return Err(format!("no such long network file: {value:?}"));
                }
                let old = std::mem::replace(&mut self.long_net_path, value.to_string());
                if self.net_path.is_empty() {
                    return Ok(());
                }
                match self.build_agent(&self.net_path, &self.tb_path, &self.book_path) {
                    Ok(agent) => {
                        self.net_agent = Some(agent);
                        Ok(())
                    }
                    Err(e) => {
                        self.long_net_path = old;
                        Err(e)
                    }
                }
            }
            "LongNetMs" => {
                let ms: u64 = value
                    .parse()
                    .map_err(|_| format!("bad LongNetMs value {value:?}"))?;
                if ms == 0 {
                    return Err(format!("LongNetMs out of range: {ms}"));
                }
                let old = std::mem::replace(&mut self.long_net_ms, ms);
                if !self.net_path.is_empty() {
                    match self.build_agent(&self.net_path, &self.tb_path, &self.book_path) {
                        Ok(agent) => self.net_agent = Some(agent),
                        Err(e) => {
                            self.long_net_ms = old;
                            return Err(e);
                        }
                    }
                }
                Ok(())
            }
            "Seed" => {
                self.net_seed = value
                    .parse()
                    .map_err(|_| format!("bad Seed value {value:?}"))?;
                // Follows `NetFile`/`TbPath`/`BookFile`'s own pattern
                // (struct doc comment above): rebuild `net_agent` in place
                // when one already exists, so a `Seed` arriving mid-session
                // reaches the very next search rather than only the next
                // `NetFile`. Left `None` when no network is loaded yet --
                // `net_seed` is stored regardless and reaches `net_agent`
                // whenever it is eventually built.
                if !self.net_path.is_empty() {
                    self.net_agent =
                        Some(self.build_agent(&self.net_path, &self.tb_path, &self.book_path)?);
                }
                Ok(())
            }
            "Threads" => {
                let threads: usize = value
                    .parse()
                    .map_err(|_| format!("bad Threads value {value:?}"))?;
                if threads > tk_agents::az::MAX_THREADS {
                    return Err(format!("Threads out of range: {threads}"));
                }
                self.net_threads = (threads != 0).then_some(threads);
                // Same pattern as `Seed`: rebuild `net_agent` in place when
                // one exists; with none (or on the alpha-beta path) the
                // value is stored and otherwise ignored.
                if !self.net_path.is_empty() {
                    self.net_agent =
                        Some(self.build_agent(&self.net_path, &self.tb_path, &self.book_path)?);
                }
                Ok(())
            }
            "TreeMB" => {
                let mb: usize = value
                    .parse()
                    .map_err(|_| format!("bad TreeMB value {value:?}"))?;
                if mb > max_tree_mib() {
                    return Err(format!("TreeMB out of range: {mb}"));
                }
                self.net_tree_mb = (mb != 0).then_some(mb);
                if !self.net_path.is_empty() {
                    self.net_agent =
                        Some(self.build_agent(&self.net_path, &self.tb_path, &self.book_path)?);
                }
                Ok(())
            }
            "RepetitionDraw" => {
                self.repetition_draw = match value {
                    "true" => true,
                    "false" => false,
                    other => return Err(format!("bad RepetitionDraw value {other:?}")),
                };
                self.rs.repetition_draw = self.repetition_draw;
                // Reaches `net_agent` immediately, the same way `Seed`
                // reaches a rebuilt one: `AzAgent::new_game` copies `self.rs`
                // (here, the just-updated one) into its own field, which is
                // what `AzAgent::choose_with_insight` actually searches with.
                if let Some(agent) = &mut self.net_agent {
                    agent.new_game(&self.rs);
                }
                Ok(())
            }
            other => Err(format!("unknown option {other:?}")),
        }
    }

    fn new_game(&mut self, rs: &Ruleset) {
        self.rs = *rs;
        self.rs.repetition_draw = self.repetition_draw;
        self.searcher.new_game();
        if let Some(agent) = &mut self.net_agent {
            // `&self.rs`, not `rs`: the server's own copy always defaults
            // `repetition_draw` to `true` (`Ruleset::by_name`'s own
            // default); `self.rs` is the one `RepetitionDraw` actually
            // overrides, just applied two lines above.
            agent.new_game(&self.rs);
        }
    }

    fn search(
        &mut self,
        pos: &Position,
        rs: &Ruleset,
        history: &[u64],
        budget: Budget,
        continue_thinking: bool,
        stop: Arc<AtomicBool>,
        info: &mut dyn FnMut(Info),
    ) -> AgentReport {
        // `BookFile` sits in front of both search paths (ADR 0018 D3): a
        // covered position is played straight from the book, whether or not
        // `NetFile` is also set. Also drops whatever tree `net_agent` was
        // holding (roadmap 4.1, `AzAgent::forget_tree`): the position is
        // about to move on, so a tree built for it would be stale for every
        // future `go continue` regardless -- `net_agent`'s own
        // `can_continue` check below would already refuse to resume onto
        // it, this just stops holding onto the memory for nothing in the
        // meantime.
        if let Some(book) = &self.book {
            let hits = book.moves(pos.zobrist());
            if !hits.is_empty() {
                if let Some(agent) = &mut self.net_agent {
                    agent.forget_tree();
                }
                let owned: Vec<tk_book::Entry> = hits.to_vec();
                let mv = tk_agents::book::pick(&owned);
                let weight = owned.iter().find(|e| e.mv == mv).map_or(0, |e| e.weight);
                let report = AgentReport {
                    best_move: mv,
                    score: tk_book::weight_to_score(weight, &self.rs),
                    pv: vec![mv],
                    nodes: 0,
                    depth: 0,
                };
                info(report_to_info(
                    pos,
                    rs,
                    &report,
                    Duration::from_millis(0),
                    None,
                    false,
                ));
                return report;
            }
        }

        if let Some(warning) = self.startup_warning.take() {
            info(Info {
                string: Some(warning),
                ..Info::default()
            });
        }
        if self.net_agent.is_some() && !self.config_reported {
            self.config_reported = true;
            info(Info {
                string: Some(self.config_line()),
                ..Info::default()
            });
        }
        if let Some(agent) = &mut self.net_agent {
            // Fase 7 Bloque 1+2: `choose_with_insight` gives this path what
            // `Agent::choose` alone cannot -- `stop` now has somewhere to
            // feed (`search_gumbel_watched`'s own `cancel`, checked inside
            // the simulation loop itself, not just between anytime rounds
            // the way `budget.time` alone was already self-bounding this
            // before), and every completed round gets its own `info` line
            // instead of just one at the very end. `go infinite` is a real
            // time-bounded `Budget` now (`tk_protocol::server::INFINITE_GO_TIME`,
            // roadmap §5: an unbounded `Budget` is rejected outright, not a
            // search mode), so this path spins normally until `stop`
            // arrives, the same as any other `movetime`-bounded search.
            //
            // Fase 7 Bloque 3, roadmap 4.1: `continue_thinking` only
            // actually resumes when `agent` itself has a tree for this
            // *exact* position (`AzAgent::can_continue`) -- checked here,
            // not assumed, because `go continue` is a request, not a
            // promise the caller can be sure holds (a different position
            // since the last `go`, or simply the first `go` of the
            // session, both fall back to a fresh search below, silently
            // and correctly).
            let start = Instant::now();
            let resumed = continue_thinking && agent.can_continue(pos);
            let (report, insight) = if resumed {
                let (report, insight) = agent
                    .continue_thinking(pos, budget, stop.as_ref(), &mut |progress| {
                        info(gumbel_progress_to_info(pos, rs, progress, true));
                    })
                    .expect("checked by `resumed` above");
                (report, Some(insight))
            } else {
                agent.choose_with_insight(pos, history, budget, stop.as_ref(), &mut |progress| {
                    info(gumbel_progress_to_info(pos, rs, progress, false));
                })
            };
            info(report_to_info(
                pos,
                rs,
                &report,
                start.elapsed(),
                insight.as_ref(),
                resumed,
            ));
            return report;
        }

        let searcher_stop = self.searcher.stop_flag();
        let done = Arc::new(AtomicBool::new(false));
        let watcher = {
            let done = Arc::clone(&done);
            std::thread::spawn(move || {
                while !done.load(Ordering::Relaxed) {
                    if stop.load(Ordering::Relaxed) {
                        searcher_stop.store(true, Ordering::Relaxed);
                        return;
                    }
                    std::thread::sleep(POLL_INTERVAL);
                }
            })
        };

        // `&self.rs`, not `rs`: the server's own copy always defaults
        // `repetition_draw` to `true` (`Ruleset::by_name`'s own default);
        // `self.rs` is the one `RepetitionDraw` actually overrides.
        let search_rs = self.rs;
        let report =
            self.searcher
                .search(pos, &search_rs, history, budget, &mut |it: &Iteration| {
                    info(iteration_to_info(pos, rs, it));
                });

        done.store(true, Ordering::Relaxed);
        let _ = watcher.join();
        // The watcher checks the server's `stop` flag and, if raised, sets
        // the searcher's own flag before this search notices `done`. In
        // that narrow window a `stop` meant for the search that just ended
        // can otherwise still be pending when the next `go` starts, and
        // `Searcher::search` would abort it instantly. `Searcher::search`
        // already clears its own flag once it honours a stop, but the
        // watcher can still race past that point and store `true` again
        // after the search returned; clear it once more here so a late
        // `stop` never leaks into the following search.
        self.searcher.stop_flag().store(false, Ordering::Relaxed);
        report
    }
}

/// Converts one completed search [`Iteration`] into a TKP [`Info`] line, the
/// PV written in the two-digit notation relative to the position each move
/// is played from.
fn iteration_to_info(pos: &Position, rs: &Ruleset, it: &Iteration) -> Info {
    let mut replay = *pos;
    let mut pv = Vec::with_capacity(it.pv.len());
    for &m in &it.pv {
        pv.push(replay.move_to_notation(rs, m));
        replay.make_move(rs, m);
    }
    let time_ms = it.elapsed.as_millis() as u64;
    let nps = it.nodes.saturating_mul(1000).checked_div(time_ms);
    Info {
        depth: Some(it.depth),
        nodes: Some(it.nodes),
        time_ms: Some(time_ms),
        nps,
        score: Some(it.score.raw()),
        hashfull: Some(it.hashfull),
        policy: Vec::new(),
        pv,
        string: None,
        // The classical search path never resumes anything (Fase 7 Bloque
        // 3 is `az`-only): always `false`, never omitted, so a caller never
        // has to guess whether "not present" and "present and false" mean
        // the same thing here.
        resumed: false,
    }
}

/// Converts a finished neural-agent [`AgentReport`] into a TKP [`Info`] line
/// (Fase 6 Paso 1), the same shape as [`iteration_to_info`] but built once,
/// after the search returned, since [`tk_core::Agent::choose`] has no
/// per-iteration callback to hook into.
///
/// `insight` (Fase 7 Bloque 2) becomes the line's own `policy` field when
/// given -- `None` for a book move (nothing was searched, `report.nodes ==
/// 0`, [`tk_agents::az::AzAgent::choose_with_insight`]'s own doc comment on
/// why that case reports no insight at all rather than an empty one).
/// `resumed` (Fase 7 Bloque 3) becomes [`Info::resumed`] unchanged -- see
/// that field's own doc comment for what it promises.
fn report_to_info(
    pos: &Position,
    rs: &Ruleset,
    report: &AgentReport,
    elapsed: Duration,
    insight: Option<&tk_agents::az::GumbelInsight>,
    resumed: bool,
) -> Info {
    let mut replay = *pos;
    let mut pv = Vec::with_capacity(report.pv.len());
    for &m in &report.pv {
        pv.push(replay.move_to_notation(rs, m));
        replay.make_move(rs, m);
    }
    let time_ms = elapsed.as_millis() as u64;
    let nps = report.nodes.saturating_mul(1000).checked_div(time_ms);
    let policy = insight.map_or_else(Vec::new, |insight| {
        policy_entries(
            pos,
            rs,
            &insight.policy_target,
            &insight.policy_logits,
            &insight.visits,
            &insight.policy_q,
        )
    });
    Info {
        depth: Some(report.depth),
        nodes: Some(report.nodes),
        time_ms: Some(time_ms),
        nps,
        score: Some(report.score.raw()),
        hashfull: None,
        policy,
        pv,
        string: None,
        resumed,
    }
}

/// Converts one completed *anytime round* of `az`'s own search
/// ([`tk_search::mcts::GumbelProgress`], Fase 7 Bloque 1+2) into a TKP
/// [`Info`] line: nodes/simulations so far and the candidate currently
/// preferred, in notation. No `score` on purpose -- rescaling
/// `GumbelProgress::root_value` into stones is
/// [`tk_agents::az::AzAgent::choose_with_insight`]'s own arithmetic
/// (`root_value * total_stones * Score::PER_STONE`, rounded), and
/// duplicating it here risks exactly the kind of silent drift Fase 7
/// Bloque 2's `build`/`build_az` refactor exists to avoid elsewhere — an
/// honestly absent `score` beats a second, maybe-not-quite-the-same copy of
/// that formula. `resumed` (Fase 7 Bloque 3) is the same value the call's
/// own final line will report, threaded through per-round too so a caller
/// watching progress live does not have to wait for the end to know which
/// kind of search it is looking at.
fn gumbel_progress_to_info(
    pos: &Position,
    rs: &Ruleset,
    progress: &GumbelProgress,
    resumed: bool,
) -> Info {
    let notation = pos.move_to_notation(rs, progress.best_move);
    Info {
        nodes: Some(progress.nodes),
        pv: vec![notation],
        resumed,
        ..Info::default()
    }
}

/// Builds [`PolicyEntry`]s from `target`/`logits`/`visits`/`q` (same order,
/// all four from `tk_search::mcts::GumbelReport`, one entry per legal move):
/// the wire format's own `mv`/`target`/`logit`/`visits`/`q` shape, with moves
/// converted to notation the same way `pv` already is.
///
/// # Panics
/// Debug builds assert the four slices name the exact same moves in the
/// same order -- true by construction (all come from the same
/// `GumbelReport`, built over the same root-children order), never
/// something a caller chooses independently.
fn policy_entries(
    pos: &Position,
    rs: &Ruleset,
    target: &[(tk_core::Move, f32)],
    logits: &[(tk_core::Move, f32)],
    visits: &[(tk_core::Move, u32)],
    q: &[(tk_core::Move, f32)],
) -> Vec<PolicyEntry> {
    debug_assert_eq!(target.len(), logits.len());
    debug_assert_eq!(target.len(), visits.len());
    debug_assert_eq!(target.len(), q.len());
    target
        .iter()
        .zip(logits)
        .zip(visits)
        .zip(q)
        .map(
            |(((&(mv, t), &(logit_mv, logit)), &(visits_mv, n)), &(q_mv, q))| {
                debug_assert_eq!(mv, logit_mv, "policy_target/policy_logits order must match");
                debug_assert_eq!(mv, visits_mv, "policy_target/visits order must match");
                debug_assert_eq!(mv, q_mv, "policy_target/policy_q order must match");
                PolicyEntry {
                    mv: pos.move_to_notation(rs, mv),
                    target: t,
                    logit,
                    visits: n,
                    q,
                }
            },
        )
        .collect()
}

fn main() {
    let engine = TkEngine::with_defaults(&DefaultPaths::from_environment());
    if let Err(e) = serve(stdin().lock(), stdout(), Box::new(engine)) {
        eprintln!("tk-engine: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::HashSet;

    fn fs(paths: &[&str]) -> HashSet<PathBuf> {
        paths.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn default_is_found_relative_to_the_working_directory_first() {
        let files = fs(&[
            "/cwd/data/nets/kazakh/fb311c-gen20.safetensors",
            "/repo/data/nets/kazakh",
            "/repo/data/nets/kazakh/fb311c-gen20.safetensors",
        ]);
        let found = resolve_default(
            DEFAULT_NET,
            Some(Path::new("/cwd")),
            Some(Path::new("/repo/target/release")),
            &|p| files.contains(p),
        );
        assert_eq!(found, Some(PathBuf::from("/cwd").join(DEFAULT_NET)));
    }

    #[test]
    fn default_falls_back_to_the_root_above_the_executable() {
        let files = fs(&[
            "/repo/data/nets/kazakh",
            "/repo/data/nets/kazakh/fb311c-gen20.safetensors",
            "/repo/data/books/kazakh-fb311c-gen20.tkb",
        ]);
        let exists = |p: &Path| files.contains(p);
        let exe = Some(Path::new("/repo/target/release"));
        let found = DefaultPaths::find(Some(Path::new("/elsewhere")), exe, &exists);
        assert!(found.net.is_some());
        assert!(found.book.is_some());
        // Independent per option: the tablebase directory is absent.
        assert_eq!(found.tb, None);
    }

    #[test]
    fn default_long_net_is_found_beside_the_net_and_is_optional() {
        let files = fs(&[
            "/repo/data/nets/kazakh",
            "/repo/data/nets/kazakh/fb311c-gen20.safetensors",
            "/repo/data/nets/kazakh/fb36-res3.safetensors",
        ]);
        let exe = Some(Path::new("/repo/target/release"));
        let found = DefaultPaths::find(None, exe, &|p| files.contains(p));
        assert!(found.net.is_some());
        assert_eq!(
            found.long_net,
            Some(
                PathBuf::from("/repo")
                    .join(DEFAULT_LONG_NET)
                    .display()
                    .to_string()
            )
        );
        let files = fs(&[
            "/repo/data/nets/kazakh",
            "/repo/data/nets/kazakh/fb311c-gen20.safetensors",
        ]);
        let found = DefaultPaths::find(None, exe, &|p| files.contains(p));
        assert!(found.net.is_some());
        assert_eq!(found.long_net, None);
    }

    #[test]
    fn default_search_is_bounded_and_none_when_absent() {
        let files = fs(&[
            "/repo/data/nets/kazakh",
            "/repo/data/nets/kazakh/fb311c-gen20.safetensors",
        ]);
        let exists = |p: &Path| files.contains(p);
        // Five levels below the root: out of reach.
        let deep = Some(Path::new("/repo/a/b/c/d/e"));
        assert_eq!(resolve_default(DEFAULT_NET, None, deep, &exists), None);
        let ok = Some(Path::new("/repo/a/b/c/d"));
        assert!(resolve_default(DEFAULT_NET, None, ok, &exists).is_some());
        assert_eq!(resolve_default(DEFAULT_NET, None, None, &exists), None);
    }

    const GIB: u64 = 1 << 30;
    const MAX: usize = 1_000_000;

    #[test]
    fn auto_threads_is_cores_capped_at_eight() {
        assert_eq!(resolve_auto(None, Some(1), 4, None, MAX).0, 4);
        assert_eq!(resolve_auto(None, Some(1), 8, None, MAX).0, 8);
        assert_eq!(resolve_auto(None, Some(1), 32, None, MAX).0, 8);
        assert_eq!(resolve_auto(None, Some(1), 0, None, MAX).0, 1);
    }

    #[test]
    fn explicit_values_are_kept() {
        assert_eq!(
            resolve_auto(Some(1), Some(64), 32, Some(64 * GIB), MAX),
            (1, 64)
        );
    }

    #[test]
    fn auto_tree_is_half_the_available_memory() {
        // 16 GiB available: 8 GiB, the other half stays for probes, OS, net.
        assert_eq!(resolve_auto(Some(4), None, 8, Some(16 * GIB), MAX).1, 8192);
    }

    #[test]
    fn auto_tree_is_clamped_both_ways() {
        // Tiny machine: the floor.
        assert_eq!(resolve_auto(Some(1), None, 1, Some(GIB / 2), MAX).1, 256);
        // Huge machine: the search's own limit.
        assert_eq!(resolve_auto(Some(1), None, 1, Some(64 * GIB), 5000).1, 5000);
    }

    #[test]
    fn auto_tree_falls_back_when_memory_is_unknown() {
        assert_eq!(resolve_auto(Some(1), None, 1, None, MAX).1, 1024);
        assert_eq!(resolve_auto(Some(1), None, 1, None, 512).1, 512);
    }
}
