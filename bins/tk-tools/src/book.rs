//! `book` subcommand (ADR 0018): `build` makes an opening book with the
//! `az` agent's deep searches ([`crate::book_build`] holds the algorithm and
//! this file the `az` scorer and the command line glue); `stat` summarises a
//! book file.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use tk_agents::rng::mix;
use tk_agents::{build_az, AgentSpec, AzAgent};
use tk_core::checksum::{sha256, to_hex};
use tk_core::{Agent, Budget, Position, Ruleset};

use crate::book_build::{self, BuildConfig, MoveScore, Scorer, Searched};

/// Default temperature of the softmax that turns completed-Q values into
/// reach probabilities (`--tau`).
pub const DEFAULT_TAU: f32 = 0.05;

/// Minimum time between two rewrites of the book file during a build (it is
/// always rewritten once on exit; the journal is the durable record).
const BOOK_REWRITE_INTERVAL: Duration = Duration::from_secs(600);

/// [`Scorer`] backed by an `az` agent: one deep, fixed-node search per
/// position, from a fresh game with empty history, seeded from the position's
/// own Zobrist key.
struct AzScorer {
    agent: AzAgent,
    rs: Ruleset,
    budget: Budget,
    seed: u64,
    tau: f32,
    cancel: AtomicBool,
}

impl Scorer for AzScorer {
    fn search(&mut self, pos: &Position) -> Searched {
        self.agent.reseed(mix(self.seed ^ mix(pos.zobrist())));
        self.agent.new_game(&self.rs);
        let (report, insight) =
            self.agent
                .choose_with_insight(pos, &[], self.budget, &self.cancel, &mut |_| {});
        let insight = insight.expect("no book is configured, so every call is a real search");
        let q_max = insight
            .policy_q
            .iter()
            .map(|&(_, q)| q)
            .fold(f32::NEG_INFINITY, f32::max);
        let weights: Vec<f64> = insight
            .policy_q
            .iter()
            .map(|&(_, q)| (f64::from(q - q_max) / f64::from(self.tau)).exp())
            .collect();
        let total: f64 = weights.iter().sum();
        Searched {
            best: report.best_move,
            moves: insight
                .policy_q
                .iter()
                .zip(&weights)
                .map(|(&(mv, value), w)| MoveScore {
                    mv,
                    value,
                    prob: (w / total) as f32,
                })
                .collect(),
        }
    }
}

/// Sorted `relative/path:size` list of every file under `dir` (empty marker if
/// unreadable), so the journal fingerprint notices a changed tablebase.
fn describe_dir(dir: &Path) -> String {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(base, &path, out);
            } else if let Ok(meta) = entry.metadata() {
                let rel = path.strip_prefix(base).unwrap_or(&path);
                out.push(format!(
                    "{}:{}",
                    rel.to_string_lossy()
                        .replace(std::path::MAIN_SEPARATOR, "/"),
                    meta.len()
                ));
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, dir, &mut files);
    files.sort();
    format!("{} file(s) {}", files.len(), files.join(" "))
}

/// Everything `book build` takes from the command line.
pub struct BuildArgs {
    /// Agent specification (`az:net=...,tb=...`).
    pub agent: String,
    /// Ruleset name (for the header and the error messages).
    pub ruleset_name: String,
    /// Nodes of every position's search.
    pub nodes: u64,
    /// Smallest reach worth expanding.
    pub min_reach: f64,
    /// Positions per wave.
    pub wave: usize,
    /// Worker threads (`None`: available cores).
    pub workers: Option<usize>,
    /// Stop after this many positions.
    pub max_positions: Option<u64>,
    /// Stop after this many hours.
    pub hours: Option<f64>,
    /// Ply ceiling (`None`: no ceiling).
    pub max_ply: Option<u32>,
    /// Seed of the agents (mixed with every position key).
    pub seed: u64,
    /// Softmax temperature of the reach probabilities.
    pub tau: f32,
    /// Plies below this spread reach uniformly over the legal moves (0: off).
    pub uniform_plies: u32,
    /// Journals of earlier builds whose records may stand in for searches.
    pub reuse: Vec<PathBuf>,
    /// Book file.
    pub out: PathBuf,
}

/// Runs `book build`; exits the process with status 2 for a bad argument and
/// 1 if the build fails.
pub fn run_build(rs: &Ruleset, args: &BuildArgs) {
    let fail = |code: i32, msg: String| -> ! {
        eprintln!("{msg}");
        std::process::exit(code);
    };
    let tag = tk_book::RulesetTag::of(rs).unwrap_or_else(|| {
        fail(
            2,
            format!(
                "the book only supports the four canonical rulesets ({:?} is not one)",
                args.ruleset_name
            ),
        )
    });
    let spec = AgentSpec::parse(&args.agent).unwrap_or_else(|e| {
        fail(
            2,
            format!("invalid agent specification {:?}: {e}", args.agent),
        )
    });
    if spec.name != "az" && spec.name != "gumbel-az" {
        fail(
            2,
            format!("book build needs an `az` agent, got {:?}", spec.name),
        );
    }
    for (key, _) in &spec.params {
        if key == "book" || key == "movetime" {
            fail(
                2,
                format!(
                    "`{key}=` makes the search depend on a book or the clock: not allowed here"
                ),
            );
        }
    }
    if args.nodes == 0 || args.wave == 0 || args.workers == Some(0) {
        fail(
            2,
            "--nodes, --wave and --workers must be at least 1".to_string(),
        );
    }
    if !(args.min_reach > 0.0 && args.min_reach <= 1.0) {
        fail(2, "--min-reach must be in (0, 1]".to_string());
    }
    if args.tau <= 0.0 || !args.tau.is_finite() {
        fail(2, "--tau must be positive".to_string());
    }
    let workers = args.workers.unwrap_or_else(|| {
        std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
    });

    let mut scorers: Vec<Box<dyn Scorer>> = Vec::with_capacity(workers);
    for _ in 0..workers {
        let mut agent = build_az(&spec, args.seed)
            .unwrap_or_else(|e| fail(2, format!("cannot build the agent {:?}: {e}", args.agent)));
        agent.new_game(rs);
        scorers.push(Box::new(AzScorer {
            agent,
            rs: *rs,
            budget: Budget::nodes(args.nodes),
            seed: args.seed,
            tau: args.tau,
            cancel: AtomicBool::new(false),
        }));
    }

    let mut fingerprint = vec![
        format!("agent: {spec}"),
        format!("nodes: {}", args.nodes),
        format!("min-reach: {:e}", args.min_reach),
        format!("wave: {}", args.wave),
        format!("ruleset: {}", args.ruleset_name),
        format!("seed: {}", args.seed),
        format!("tau: {}", args.tau),
        format!("max-ply: {:?}", args.max_ply),
    ];
    if args.uniform_plies > 0 {
        fingerprint.push(format!("uniform-plies: {}", args.uniform_plies));
    }
    for (key, value) in &spec.params {
        if key == "net" || key == "nnue" {
            let bytes = std::fs::read(value)
                .unwrap_or_else(|e| fail(2, format!("cannot read {key}={value}: {e}")));
            fingerprint.push(format!("file {key}: {}", to_hex(&sha256(&bytes))));
        }
    }

    for (key, value) in &spec.params {
        if key == "tb" {
            fingerprint.push(format!("dir tb: {}", describe_dir(Path::new(value))));
        }
    }

    let cfg = BuildConfig {
        rs: *rs,
        tag,
        min_reach: args.min_reach,
        wave: args.wave,
        max_positions: args.max_positions,
        max_ply: args.max_ply,
        time_limit: args.hours.map(|h| Duration::from_secs_f64(h * 3600.0)),
        out: &args.out,
        fingerprint,
        uniform_plies: args.uniform_plies,
        reuse: args.reuse.clone(),
        rewrite_interval: BOOK_REWRITE_INTERVAL,
        progress: true,
    };
    match book_build::build(&cfg, scorers) {
        Ok(s) => println!(
            "{} position(s) in the book ({} reused, {} newly searched), {} entr(ies), {} wave(s), max ply {}, {} left in the frontier ({:?}); book in {}",
            s.positions,
            s.reused,
            s.searched,
            s.entries,
            s.waves,
            s.max_ply,
            s.frontier,
            s.stop,
            args.out.display()
        ),
        Err(e) => fail(1, format!("book build failed: {e}")),
    }
}

/// The canonical [`Ruleset`] a [`tk_book::RulesetTag`] was tagged from
/// (inverse of [`tk_book::RulesetTag::of`]; kept here rather than in
/// `tk-book` since only tools that already depend on every ruleset
/// constructor need it).
pub(crate) fn ruleset_for_tag(tag: tk_book::RulesetTag) -> Ruleset {
    match tag {
        tk_book::RulesetTag::Kazakh => Ruleset::kazakh(),
        tk_book::RulesetTag::Kyrgyz => Ruleset::kyrgyz(),
        tk_book::RulesetTag::Kozdatu => Ruleset::kozdatu(),
        tk_book::RulesetTag::Bestemshi => Ruleset::bestemshi(),
    }
}

/// Runs `book stat`: prints the number of distinct positions, total entries,
/// maximum depth, and the recorded moves (weight = completed Q x 10000) for the initial
/// position of the book's own rule set. Exits the process with status 1 (to
/// stderr) if `path` does not load as a valid book.
pub fn run_stat(path: &Path) {
    let book = tk_book::Book::load(path).unwrap_or_else(|e| {
        eprintln!("cannot read {}: {e}", path.display());
        std::process::exit(1);
    });

    let mut positions = 0usize;
    let mut last_key: Option<u64> = None;
    for e in book.entries() {
        if last_key != Some(e.key) {
            positions += 1;
            last_key = Some(e.key);
        }
    }

    println!("fichero: {}", path.display());
    println!("reglamento: {:?}", book.ruleset());
    println!("posiciones: {positions}");
    println!("entradas: {}", book.len());
    println!("profundidad máxima: {}", book.max_ply());

    let rs = ruleset_for_tag(book.ruleset());
    let initial_pos = Position::initial(&rs);
    let initial_moves = book.moves(initial_pos.zobrist());
    if initial_moves.is_empty() {
        println!("posición inicial: sin entradas en el libro");
    } else {
        println!("posición inicial:");
        for e in initial_moves {
            println!(
                "  {} peso {} (valor {:+.4})",
                initial_pos.move_to_notation(&rs, e.mv),
                e.weight,
                f64::from(e.weight) / tk_book::WEIGHT_SCALE
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book_build::sibling;

    fn out_path(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tk-book-az-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir.join("book.tkb")
    }

    fn args(out: PathBuf, workers: usize) -> BuildArgs {
        BuildArgs {
            agent: format!(
                "az:net={}",
                concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../crates/tk-net/tests/fixtures/dummy.safetensors"
                )
            ),
            ruleset_name: "kazakh".to_string(),
            nodes: 24,
            min_reach: 0.01,
            wave: 3,
            workers: Some(workers),
            max_positions: Some(9),
            hours: None,
            max_ply: None,
            seed: 3,
            tau: DEFAULT_TAU,
            uniform_plies: 0,
            reuse: Vec::new(),
            out,
        }
    }

    /// The real `az` scorer, through the whole pipeline: one worker and four
    /// workers write byte-identical books and journals, and the book plays
    /// the search's move at the root.
    #[test]
    fn az_books_are_identical_for_any_number_of_workers() {
        let rs = Ruleset::kazakh();
        let (a, b) = (out_path("w1"), out_path("w4"));
        run_build(&rs, &args(a.clone(), 1));
        run_build(&rs, &args(b.clone(), 4));
        assert_eq!(std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap());
        assert_eq!(
            std::fs::read(sibling(&a, ".journal")).unwrap(),
            std::fs::read(sibling(&b, ".journal")).unwrap()
        );
        let book = tk_book::Book::load(&a).expect("book loads");
        let root = Position::initial(&rs);
        let moves = book.moves(root.zobrist());
        assert_eq!(moves.len(), root.legal_move_list(&rs).len());
        assert!(moves.iter().skip(1).all(|e| e.weight < moves[0].weight));
    }
}
