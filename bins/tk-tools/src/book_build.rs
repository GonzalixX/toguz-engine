//! The opening-book builder proper (ADR 0018 addendum 2026-10-09): an
//! anytime expansion of the game tree ordered by *reach probability*, run in
//! deterministic waves, journalled so it can be stopped and resumed.
//!
//! This module knows nothing about `az`: a position is searched through the
//! [`Scorer`] trait (the `az` implementation is `book::AzScorer`), which
//! makes the expansion, wave, journal and resume logic testable with a stub.
//!
//! # Algorithm
//!
//! Every frontier position has a reach `r in (0, 1]` (the root has 1). One
//! deep search of a position yields, for each legal move, a value (the
//! mover's completed Q on the result scale) and a probability `pi`. Each
//! non-terminal child not already known is pushed with `r * pi` if that is at
//! least `min_reach` (transpositions keep the largest reach). The highest
//! reach is always expanded first, ties broken by Zobrist key.
//!
//! With `uniform_plies = N > 0`, a position whose ply is below `N` hands every
//! non-terminal child `r / (number of legal moves)` instead of `r * pi`, so
//! the first plies are covered evenly whatever the engine rates poorly. Reach
//! is always computed from the stored per-move data at expansion time, so a
//! record searched under another reach rule can be reused (see below).
//!
//! Positions are processed in *waves*: pop the top `wave` positions, search
//! them in parallel (one [`Scorer`] per worker), merge the results in key
//! order, then push children. The book therefore does not depend on the
//! number of workers.
//!
//! # Journal
//!
//! UTF-8 text, appended and `sync_data`ed once per wave:
//!
//! ```text
//! tk-book journal 1
//! # <fingerprint line>...
//! ---
//! wave <index> <count>
//! pos <key hex> <ply> <reach f64 bits hex> <best raw move> <n moves>
//! mv <raw move> <weight> <prob f32 bits hex>      (n times)
//! ...                                             (count positions, key order)
//! endwave <index>
//! ```
//!
//! `reuse` journals (earlier builds with the same search inputs: agent spec,
//! network and tablebase fingerprints, nodes, seed, tau and ruleset) feed a
//! read-only cache keyed by Zobrist key: a popped position found there takes
//! the stored record (with the *current* reach) instead of a search. A search
//! is a pure function of those inputs and the position, so the book and the
//! journal of the expansion are exactly those of a build without `reuse`.
//!
//! Reuse is *additive*: every position stored in a reuse journal ends up in
//! the book with its stored entries, even if the new reach rule never gets to
//! it (they are appended, ordered by key, whenever the book is written; they
//! are not journalled, so resuming reproduces them). A new build extends an
//! earlier one and never drops what was already computed.
//!
//! A wave counts only when complete up to its `endwave`; a trailing
//! incomplete wave is ignored and truncated away on reopen. A malformed wave
//! followed by a complete one is corruption (an error). Resuming replays the
//! stored records through the same frontier logic the live run uses, so the
//! frontier after replay is exactly the one the interrupted run had.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tk_book::{Entry, RulesetTag, WEIGHT_SCALE};
use tk_core::{Color, Move, Position, Ruleset, Winner};

/// What a deep search says about one move of the searched position.
#[derive(Debug, Clone, Copy)]
pub struct MoveScore {
    /// The move.
    pub mv: Move,
    /// Its value for the side to move, on the result scale `[-1, 1]`.
    pub value: f32,
    /// Probability used to propagate reach to the child (sums to 1 over the
    /// position's moves).
    pub prob: f32,
}

/// The outcome of one deep search of a non-terminal position.
#[derive(Debug, Clone)]
pub struct Searched {
    /// The move the search chose.
    pub best: Move,
    /// One entry per legal move.
    pub moves: Vec<MoveScore>,
}

/// Searches one position. Must be a pure function of the position (and of
/// the scorer's construction parameters): that is what makes the book
/// independent of which worker searched what.
pub trait Scorer: Send {
    /// Searches `pos` (never terminal) from scratch.
    fn search(&mut self, pos: &Position) -> Searched;
}

/// One move of a stored position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecMove {
    /// The move.
    pub mv: Move,
    /// Book weight: `round(value * 10000)` clamped to `i16`.
    pub weight: i16,
    /// Probability used for reach propagation.
    pub prob: f32,
}

/// Everything stored about one searched position (a journal block).
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    /// Zobrist key.
    pub key: u64,
    /// Half-moves from the initial position.
    pub ply: u16,
    /// Reach probability at the time it was searched.
    pub reach: f64,
    /// The search's chosen move.
    pub best: Move,
    /// Every legal move, in the scorer's order.
    pub moves: Vec<RecMove>,
}

/// The value of the terminal position `child` for `mover`, from the exact
/// outcome: `+1` win, `-1` loss, `0` draw.
fn terminal_value(outcome: &tk_core::Outcome, mover: Color) -> f32 {
    match (outcome.winner, mover) {
        (Winner::Draw, _) => 0.0,
        (Winner::White, Color::White) | (Winner::Black, Color::Black) => 1.0,
        _ => -1.0,
    }
}

/// Converts a search result into a [`Record`]: terminal children get their
/// exact value, values become weights, and the search's best move is made the
/// strict maximum (`max(others) + 1` when it is not).
///
/// # Panics
///
/// Panics (debug) if `searched.best` is not among `searched.moves`.
#[must_use]
pub fn make_record(rs: &Ruleset, pos: &Position, reach: f64, searched: &Searched) -> Record {
    let mover = pos.side();
    let mut moves: Vec<RecMove> = searched
        .moves
        .iter()
        .map(|ms| {
            let mut child = *pos;
            child.make_move(rs, ms.mv);
            let value = match child.is_terminal(rs) {
                Some(outcome) => terminal_value(&outcome, mover),
                None => ms.value,
            };
            let weight = (f64::from(value) * WEIGHT_SCALE)
                .round()
                .clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16;
            RecMove {
                mv: ms.mv,
                weight,
                prob: ms.prob,
            }
        })
        .collect();
    let best_idx = moves.iter().position(|m| m.mv == searched.best);
    debug_assert!(
        best_idx.is_some(),
        "the best move is one of the legal moves"
    );
    if let Some(bi) = best_idx {
        let other_max = moves
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != bi)
            .map(|(_, m)| m.weight)
            .max();
        if let Some(other_max) = other_max {
            if moves[bi].weight <= other_max {
                moves[bi].weight = other_max.saturating_add(1);
            }
        }
    }
    Record {
        key: pos.zobrist(),
        ply: pos.ply(),
        reach,
        best: searched.best,
        moves,
    }
}

/// The set of positions waiting to be searched, plus those already taken.
pub struct Frontier {
    rs: Ruleset,
    min_reach: f64,
    max_ply: Option<u32>,
    /// Plies below this spread reach uniformly over the legal moves.
    uniform_plies: u32,
    /// `(!reach.to_bits(), key)`: ascending order is descending reach, then
    /// ascending key. (Reach is positive and finite, so its bits are
    /// monotone.)
    queue: BTreeSet<(u64, u64)>,
    pending: HashMap<u64, (f64, Position)>,
    /// Keys popped for searching (searched or in flight).
    taken: HashSet<u64>,
}

impl Frontier {
    /// A frontier holding only the initial position of `rs`, reach 1.
    #[must_use]
    pub fn new(rs: Ruleset, min_reach: f64, max_ply: Option<u32>, uniform_plies: u32) -> Self {
        let mut f = Frontier {
            rs,
            min_reach,
            max_ply,
            uniform_plies,
            queue: BTreeSet::new(),
            pending: HashMap::new(),
            taken: HashSet::new(),
        };
        f.push(1.0, Position::initial(&rs));
        f
    }

    /// Adds `pos` with `reach`, unless already taken; a position already
    /// pending keeps the larger reach (transposition merge).
    fn push(&mut self, reach: f64, pos: Position) {
        let key = pos.zobrist();
        if self.taken.contains(&key) {
            return;
        }
        if let Some(&(old, _)) = self.pending.get(&key) {
            if old >= reach {
                return;
            }
            self.queue.remove(&(!old.to_bits(), key));
        }
        self.queue.insert((!reach.to_bits(), key));
        self.pending.insert(key, (reach, pos));
    }

    /// Positions waiting.
    #[must_use]
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    /// Whether nothing is waiting.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Highest reach waiting, if any.
    #[must_use]
    pub fn top_reach(&self) -> Option<f64> {
        self.queue
            .iter()
            .next()
            .map(|&(inv, _)| f64::from_bits(!inv))
    }

    /// Removes and returns up to `n` positions, highest reach first (ties by
    /// ascending key), marking them taken.
    pub fn pop(&mut self, n: usize) -> Vec<(f64, Position)> {
        let mut out = Vec::with_capacity(n.min(self.queue.len()));
        while out.len() < n {
            let Some(first) = self.queue.pop_first() else {
                break;
            };
            let (reach, pos) = self
                .pending
                .remove(&first.1)
                .expect("every queued key is pending");
            self.taken.insert(first.1);
            out.push((reach, pos));
        }
        out
    }

    /// Pushes the children of `pos` per `rec`: non-terminal, not taken,
    /// `reach * share >= min_reach` and inside `max_ply`, where `share` is
    /// the move's stored probability, or `1 / moves` while the record's ply
    /// is below `uniform_plies`.
    pub fn expand(&mut self, pos: &Position, rec: &Record) {
        let uniform = u32::from(rec.ply) < self.uniform_plies;
        for m in &rec.moves {
            let share = if uniform {
                1.0 / rec.moves.len() as f64
            } else {
                f64::from(m.prob)
            };
            let reach = rec.reach * share;
            if reach < self.min_reach {
                continue;
            }
            let mut child = *pos;
            child.make_move(&self.rs, m.mv);
            if child.is_terminal(&self.rs).is_some() {
                continue;
            }
            if self.max_ply.is_some_and(|cap| u32::from(child.ply()) > cap) {
                continue;
            }
            self.push(reach, child);
        }
    }
}

/// Why a build could not run or continue.
#[derive(Debug)]
pub enum BuildError {
    /// File system trouble.
    Io(String),
    /// The journal is corrupt, belongs to another build, or contradicts the
    /// frontier it should reproduce.
    Journal(String),
    /// The book file could not be written.
    Book(tk_book::BookError),
    /// Invalid configuration.
    Config(String),
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BuildError::Io(e) => write!(f, "i/o error: {e}"),
            BuildError::Journal(e) => write!(f, "journal: {e}"),
            BuildError::Book(e) => write!(f, "cannot write the book: {e}"),
            BuildError::Config(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for BuildError {}

const MAGIC: &str = "tk-book journal 1";
const HEADER_END: &str = "---";

fn header_text(fingerprint: &[String]) -> String {
    let mut s = format!("{MAGIC}\n");
    for line in fingerprint {
        s.push_str("# ");
        s.push_str(line);
        s.push('\n');
    }
    s.push_str(HEADER_END);
    s.push('\n');
    s
}

fn encode_wave(index: u64, records: &[Record]) -> String {
    let mut s = format!("wave {index} {}\n", records.len());
    for r in records {
        s.push_str(&format!(
            "pos {:016x} {} {:016x} {} {}\n",
            r.key,
            r.ply,
            r.reach.to_bits(),
            r.best.raw(),
            r.moves.len()
        ));
        for m in &r.moves {
            s.push_str(&format!(
                "mv {} {} {:08x}\n",
                m.mv.raw(),
                m.weight,
                m.prob.to_bits()
            ));
        }
    }
    s.push_str(&format!("endwave {index}\n"));
    s
}

fn read_line(bytes: &[u8], pos: usize) -> Option<(&str, usize)> {
    let rest = bytes.get(pos..)?;
    let nl = rest.iter().position(|&b| b == b'\n')?;
    let line = std::str::from_utf8(&rest[..nl]).ok()?;
    Some((line, pos + nl + 1))
}

fn parse_record(bytes: &[u8], pos: usize) -> Option<(Record, usize)> {
    let (line, mut pos) = read_line(bytes, pos)?;
    let f: Vec<&str> = line.split(' ').collect();
    if f.len() != 6 || f[0] != "pos" {
        return None;
    }
    let key = u64::from_str_radix(f[1], 16).ok()?;
    let ply: u16 = f[2].parse().ok()?;
    let reach = f64::from_bits(u64::from_str_radix(f[3], 16).ok()?);
    let best = Move::from_raw(f[4].parse().ok()?);
    let n: usize = f[5].parse().ok()?;
    let mut moves = Vec::with_capacity(n);
    for _ in 0..n {
        let (line, next) = read_line(bytes, pos)?;
        pos = next;
        let g: Vec<&str> = line.split(' ').collect();
        if g.len() != 4 || g[0] != "mv" {
            return None;
        }
        moves.push(RecMove {
            mv: Move::from_raw(g[1].parse().ok()?),
            weight: g[2].parse().ok()?,
            prob: f32::from_bits(u32::from_str_radix(g[3], 16).ok()?),
        });
    }
    Some((
        Record {
            key,
            ply,
            reach,
            best,
            moves,
        },
        pos,
    ))
}

/// Parses one complete wave at `pos`: `(index, records, next position)`.
fn parse_wave(bytes: &[u8], pos: usize) -> Option<(u64, Vec<Record>, usize)> {
    let (line, mut pos) = read_line(bytes, pos)?;
    let f: Vec<&str> = line.split(' ').collect();
    if f.len() != 3 || f[0] != "wave" {
        return None;
    }
    let index: u64 = f[1].parse().ok()?;
    let count: usize = f[2].parse().ok()?;
    let mut records = Vec::with_capacity(count);
    for _ in 0..count {
        let (rec, next) = parse_record(bytes, pos)?;
        records.push(rec);
        pos = next;
    }
    let (line, pos) = read_line(bytes, pos)?;
    if line.strip_prefix("endwave ")?.parse::<u64>().ok()? != index {
        return None;
    }
    Some((index, records, pos))
}

fn has_later_wave(bytes: &[u8], pos: usize) -> bool {
    let mut from = pos + 1;
    while let Some(off) = bytes
        .get(from..)
        .and_then(|rest| rest.windows(6).position(|w| w == b"\nwave "))
    {
        let start = from + off + 1;
        if parse_wave(bytes, start).is_some() {
            return true;
        }
        from = start;
    }
    false
}

fn split_header(bytes: &[u8]) -> Option<(Vec<&str>, usize)> {
    let (first, mut pos) = read_line(bytes, 0)?;
    if first != MAGIC {
        return None;
    }
    let mut lines = Vec::new();
    loop {
        let (line, next) = read_line(bytes, pos)?;
        pos = next;
        if line == HEADER_END {
            return Some((lines, pos));
        }
        lines.push(line);
    }
}

/// An open journal positioned to append the next wave.
struct Journal {
    file: File,
    path: PathBuf,
}

fn jerr(path: &Path, msg: impl fmt::Display) -> BuildError {
    BuildError::Journal(format!("{}: {msg}", path.display()))
}

impl Journal {
    /// Opens (creating if missing) the journal at `path` for the build with
    /// `fingerprint`; returns it with the waves it already holds.
    fn open(
        path: &Path,
        fingerprint: &[String],
    ) -> Result<(Journal, Vec<Vec<Record>>), BuildError> {
        let header = header_text(fingerprint);
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(jerr(path, e)),
        };
        let fresh = bytes.is_empty() || header.as_bytes().starts_with(&bytes);
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(|e| jerr(path, e))?;
        let mut waves: Vec<Vec<Record>> = Vec::new();
        let end = if fresh {
            file.set_len(0).map_err(|e| jerr(path, e))?;
            file.seek(SeekFrom::Start(0)).map_err(|e| jerr(path, e))?;
            file.write_all(header.as_bytes())
                .and_then(|()| file.flush())
                .and_then(|()| file.sync_data())
                .map_err(|e| jerr(path, e))?;
            header.len()
        } else {
            let Some((lines, start)) = split_header(&bytes) else {
                return Err(jerr(path, "not a tk-book journal (bad or torn header)"));
            };
            let found: Vec<&str> = lines
                .iter()
                .map(|l| l.strip_prefix("# ").unwrap_or(l))
                .collect();
            let want: Vec<&str> = fingerprint.iter().map(String::as_str).collect();
            if found != want {
                return Err(jerr(
                    path,
                    format!(
                        "the journal belongs to a different build (flags, agent, network, \
                         nodes, min-reach, wave or ruleset differ):\n  journal: {found:?}\n  \
                         current: {want:?}"
                    ),
                ));
            }
            let mut pos = start;
            while pos < bytes.len() {
                match parse_wave(&bytes, pos) {
                    Some((index, records, next)) => {
                        if index != waves.len() as u64 {
                            return Err(jerr(path, format!("wave index {index} out of order")));
                        }
                        waves.push(records);
                        pos = next;
                    }
                    None => {
                        if has_later_wave(&bytes, pos) {
                            return Err(jerr(
                                path,
                                format!("malformed wave at byte {pos}, followed by a complete one"),
                            ));
                        }
                        break; // torn tail
                    }
                }
            }
            if pos < bytes.len() {
                file.set_len(pos as u64).map_err(|e| jerr(path, e))?;
            }
            pos
        };
        file.seek(SeekFrom::Start(end as u64))
            .map_err(|e| jerr(path, e))?;
        Ok((
            Journal {
                file,
                path: path.to_path_buf(),
            },
            waves,
        ))
    }

    /// Appends one wave; durable once it returns.
    fn append(&mut self, index: u64, records: &[Record]) -> Result<(), BuildError> {
        let text = encode_wave(index, records);
        self.file
            .write_all(text.as_bytes())
            .and_then(|()| self.file.flush())
            .and_then(|()| self.file.sync_data())
            .map_err(|e| jerr(&self.path, e))
    }
}

/// Fingerprint lines that do not change what one position's search returns
/// (they only steer which positions get searched and in which waves).
fn is_search_line(line: &str) -> bool {
    !["min-reach:", "wave:", "max-ply:", "uniform-plies:"]
        .iter()
        .any(|p| line.starts_with(p))
}

/// Reads the journals in `paths` into a cache by Zobrist key, refusing any
/// whose search fingerprint differs from `fingerprint`'s.
fn load_reuse(
    paths: &[PathBuf],
    fingerprint: &[String],
) -> Result<HashMap<u64, Record>, BuildError> {
    let want: Vec<&str> = fingerprint
        .iter()
        .map(String::as_str)
        .filter(|l| is_search_line(l))
        .collect();
    let mut cache = HashMap::new();
    for path in paths {
        let bytes = std::fs::read(path).map_err(|e| jerr(path, e))?;
        let Some((lines, start)) = split_header(&bytes) else {
            return Err(jerr(path, "not a tk-book journal (bad or torn header)"));
        };
        let found: Vec<&str> = lines
            .iter()
            .map(|l| l.strip_prefix("# ").unwrap_or(l))
            .filter(|l| is_search_line(l))
            .collect();
        if found != want {
            return Err(jerr(
                path,
                format!(
                    "cannot be reused: its search settings (agent, network, tablebases,                      nodes, seed, tau or ruleset) differ from this build's:
  journal:                      {found:?}
  current: {want:?}"
                ),
            ));
        }
        let mut pos = start;
        while let Some((_, records, next)) = parse_wave(&bytes, pos) {
            for rec in records {
                cache.entry(rec.key).or_insert(rec);
            }
            pos = next;
        }
    }
    Ok(cache)
}

/// `<out>` with `suffix` appended to its file name (`<out>.journal`, ...).
#[must_use]
pub fn sibling(out: &Path, suffix: &str) -> PathBuf {
    let mut name = out.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// Settings of one build.
pub struct BuildConfig<'a> {
    /// Rules of the book.
    pub rs: Ruleset,
    /// Tag written in the book header.
    pub tag: RulesetTag,
    /// Smallest reach worth expanding, in `(0, 1]`.
    pub min_reach: f64,
    /// Positions per wave.
    pub wave: usize,
    /// Stop after this many positions searched (counting resumed ones).
    pub max_positions: Option<u64>,
    /// Do not push positions deeper than this many plies.
    pub max_ply: Option<u32>,
    /// Stop (between waves) after this much wall-clock time of this run.
    pub time_limit: Option<Duration>,
    /// Book file; `<out>.journal`, `<out>.tmp` and `<out>.stop` live next to it.
    pub out: &'a Path,
    /// Lines identifying everything that changes the result.
    pub fingerprint: Vec<String>,
    /// Plies below this spread reach uniformly over the legal moves (0: off).
    pub uniform_plies: u32,
    /// Journals of earlier builds whose records may stand in for searches.
    pub reuse: Vec<PathBuf>,
    /// Minimum time between two rewrites of `out` during the run (it is
    /// always rewritten once on exit; the journal is the durable record).
    pub rewrite_interval: Duration,
    /// Print per-wave progress to stderr.
    pub progress: bool,
}

/// Why a build returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// Nothing left above `min_reach`.
    FrontierEmpty,
    /// `max_positions` reached.
    MaxPositions,
    /// The time limit elapsed.
    TimeLimit,
    /// The stop file appeared.
    StopFile,
}

/// Result of a build.
#[derive(Debug, Clone)]
pub struct Summary {
    /// Positions in the book: those the expansion recorded (including resumed
    /// and reused ones) plus the cached ones it never reached.
    pub positions: u64,
    /// Positions this run took from `reuse` journals instead of searching.
    pub reused: u64,
    /// Positions this run searched (not resumed, not reused).
    pub searched: u64,
    /// Entries in the book.
    pub entries: usize,
    /// Waves in the journal.
    pub waves: u64,
    /// Largest ply searched.
    pub max_ply: u32,
    /// Positions left in the frontier.
    pub frontier: usize,
    /// Why the build stopped.
    pub stop: StopReason,
}

/// Searches `popped` in parallel, one scorer per thread, results in order.
fn search_wave(scorers: &mut [Box<dyn Scorer>], popped: &[(f64, Position)]) -> Vec<Searched> {
    let next = AtomicUsize::new(0);
    let slots: Mutex<Vec<Option<Searched>>> = Mutex::new(vec![None; popped.len()]);
    std::thread::scope(|scope| {
        for scorer in scorers.iter_mut() {
            let (next, slots) = (&next, &slots);
            scope.spawn(move || loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= popped.len() {
                    break;
                }
                let result = scorer.search(&popped[i].1);
                slots
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)[i] = Some(result);
            });
        }
    });
    slots
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .into_iter()
        .map(|s| s.expect("every index was searched by exactly one worker"))
        .collect()
}

fn write_book_atomic(
    out: &Path,
    tag: RulesetTag,
    max_ply: u32,
    entries: &[Entry],
) -> Result<(), BuildError> {
    let tmp = sibling(out, ".tmp");
    tk_book::write_book(&tmp, tag, max_ply, entries).map_err(BuildError::Book)?;
    // Durable before it replaces the previous book: after a power loss `out`
    // is either the old book or the complete new one.
    OpenOptions::new()
        .write(true)
        .open(&tmp)
        .and_then(|f| f.sync_all())
        .map_err(|e| BuildError::Io(format!("{}: {e}", tmp.display())))?;
    std::fs::rename(&tmp, out).map_err(|e| BuildError::Io(format!("{}: {e}", out.display())))
}

/// Running totals of a build.
#[derive(Default)]
struct Totals {
    entries: Vec<Entry>,
    keys: HashSet<u64>,
    positions: u64,
    max_ply: u32,
}

/// Folds one searched wave into the frontier and the totals.
fn absorb(frontier: &mut Frontier, popped: &[(f64, Position)], records: &[Record], t: &mut Totals) {
    for ((_, pos), rec) in popped.iter().zip(records) {
        frontier.expand(pos, rec);
        t.keys.insert(rec.key);
        for m in &rec.moves {
            t.entries.push(Entry {
                key: rec.key,
                mv: m.mv,
                weight: m.weight,
            });
        }
        t.positions += 1;
        t.max_ply = t.max_ply.max(u32::from(rec.ply));
    }
}

/// The book's contents: the expansion's entries plus, ordered by key, those
/// of cached positions the expansion never reached. Returns `(max ply,
/// entries, unreached positions)`.
fn book_contents(t: &Totals, reuse: &HashMap<u64, Record>) -> (u32, Vec<Entry>, u64) {
    let mut unreached: Vec<&Record> = reuse
        .values()
        .filter(|r| !t.keys.contains(&r.key))
        .collect();
    unreached.sort_by_key(|r| r.key);
    let mut entries = t.entries.clone();
    let mut max_ply = t.max_ply;
    for rec in &unreached {
        max_ply = max_ply.max(u32::from(rec.ply));
        entries.extend(rec.moves.iter().map(|m| Entry {
            key: rec.key,
            mv: m.mv,
            weight: m.weight,
        }));
    }
    (max_ply, entries, unreached.len() as u64)
}

/// Runs (or resumes) a build with `scorers` (one per worker).
///
/// # Errors
///
/// [`BuildError`] for invalid settings, an unusable or foreign journal, or
/// I/O failures.
pub fn build(
    cfg: &BuildConfig<'_>,
    mut scorers: Vec<Box<dyn Scorer>>,
) -> Result<Summary, BuildError> {
    if scorers.is_empty() {
        return Err(BuildError::Config("at least one worker is required".into()));
    }
    if cfg.wave == 0 {
        return Err(BuildError::Config("--wave must be at least 1".into()));
    }
    if !(cfg.min_reach > 0.0 && cfg.min_reach <= 1.0) {
        return Err(BuildError::Config("--min-reach must be in (0, 1]".into()));
    }
    let started = Instant::now();
    let mut last_rewrite = started;
    let stop_file = sibling(cfg.out, ".stop");
    let (mut journal, stored) = Journal::open(&sibling(cfg.out, ".journal"), &cfg.fingerprint)?;

    let reuse = load_reuse(&cfg.reuse, &cfg.fingerprint)?;
    let mut reused: u64 = 0;
    let mut frontier = Frontier::new(cfg.rs, cfg.min_reach, cfg.max_ply, cfg.uniform_plies);
    let mut state = Totals::default();
    let mut waves: u64 = 0;

    // Replay: the stored records stand in for the searches.
    for (w, records) in stored.iter().enumerate() {
        let mut popped = frontier.pop(records.len());
        popped.sort_by_key(|(_, pos)| pos.zobrist());
        let consistent = popped.len() == records.len()
            && popped.iter().zip(records).all(|((reach, pos), rec)| {
                pos.zobrist() == rec.key && reach.to_bits() == rec.reach.to_bits()
            });
        if !consistent {
            return Err(BuildError::Journal(format!(
                "wave {w} does not match the frontier it should have been popped from \
                 (journal written by a different version?)"
            )));
        }
        absorb(&mut frontier, &popped, records, &mut state);
        waves += 1;
    }
    let resumed = state.positions;
    if cfg.progress && waves > 0 {
        eprintln!(
            "book build: resumed {waves} wave(s), {resumed} position(s), frontier {}",
            frontier.len()
        );
    }

    let stop = loop {
        if frontier.is_empty() {
            break StopReason::FrontierEmpty;
        }
        if cfg.max_positions.is_some_and(|m| state.positions >= m) {
            break StopReason::MaxPositions;
        }
        if cfg.time_limit.is_some_and(|t| started.elapsed() >= t) {
            break StopReason::TimeLimit;
        }
        if stop_file.exists() {
            let _ = std::fs::remove_file(&stop_file);
            break StopReason::StopFile;
        }
        let room = cfg
            .max_positions
            .map_or(u64::MAX, |m| m - state.positions)
            .min(cfg.wave as u64) as usize;
        let mut popped = frontier.pop(room);
        popped.sort_by_key(|(_, pos)| pos.zobrist());
        let to_search: Vec<(f64, Position)> = popped
            .iter()
            .filter(|(_, pos)| !reuse.contains_key(&pos.zobrist()))
            .copied()
            .collect();
        let mut searched = search_wave(&mut scorers, &to_search).into_iter();
        let records: Vec<Record> = popped
            .iter()
            .map(|(reach, pos)| match reuse.get(&pos.zobrist()) {
                Some(stored) => {
                    reused += 1;
                    Record {
                        reach: *reach,
                        ..stored.clone()
                    }
                }
                None => {
                    let s = searched.next().expect("one result per searched position");
                    make_record(&cfg.rs, pos, *reach, &s)
                }
            })
            .collect();
        journal.append(waves, &records)?;
        absorb(&mut frontier, &popped, &records, &mut state);
        waves += 1;
        if last_rewrite.elapsed() >= cfg.rewrite_interval {
            let (max_ply, entries, _) = book_contents(&state, &reuse);
            write_book_atomic(cfg.out, cfg.tag, max_ply, &entries)?;
            last_rewrite = Instant::now();
        }
        if cfg.progress {
            let secs = started.elapsed().as_secs_f64();
            let session = state.positions - resumed;
            let per_hour = if secs > 0.0 {
                session as f64 * 3600.0 / secs
            } else {
                0.0
            };
            eprintln!(
                "book build: wave {waves}: {} position(s) (reused {reused}), frontier {}, top reach {:.3e}, max ply {}, {secs:.0}s, {per_hour:.0} positions/hour",
                state.positions,
                frontier.len(),
                frontier.top_reach().unwrap_or(0.0),
                state.max_ply,
            );
        }
    };
    let (max_ply, entries, unreached) = book_contents(&state, &reuse);
    write_book_atomic(cfg.out, cfg.tag, max_ply, &entries)?;
    Ok(Summary {
        positions: state.positions + unreached,
        reused,
        searched: state.positions - resumed - reused,
        entries: entries.len(),
        waves,
        max_ply,
        frontier: frontier.len(),
        stop,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_agents::rng::mix;

    /// A deterministic stand-in for a search: values and best move are pure
    /// functions of (key, move).
    struct Stub;

    fn stub_value(key: u64, mv: Move) -> f32 {
        let h = mix(key ^ (u64::from(mv.raw()) + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        (h % 2001) as f32 / 1000.0 - 1.0
    }

    fn stub_best(key: u64, legal: &[Move]) -> Move {
        legal[(mix(key) % legal.len() as u64) as usize]
    }

    impl Scorer for Stub {
        fn search(&mut self, pos: &Position) -> Searched {
            let rs = Ruleset::kazakh();
            let key = pos.zobrist();
            let legal: Vec<Move> = pos.legal_move_list(&rs).iter().copied().collect();
            let values: Vec<f32> = legal.iter().map(|&m| stub_value(key, m)).collect();
            let exps: Vec<f64> = values.iter().map(|&v| (f64::from(v) / 0.3).exp()).collect();
            let sum: f64 = exps.iter().sum();
            Searched {
                best: stub_best(key, &legal),
                moves: legal
                    .iter()
                    .zip(&values)
                    .zip(&exps)
                    .map(|((&mv, &value), &e)| MoveScore {
                        mv,
                        value,
                        prob: (e / sum) as f32,
                    })
                    .collect(),
            }
        }
    }

    fn tmp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tk-book-build-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir.join("book.tkb")
    }

    fn cfg<'a>(out: &'a Path, max_positions: Option<u64>) -> BuildConfig<'a> {
        BuildConfig {
            rs: Ruleset::kazakh(),
            tag: RulesetTag::Kazakh,
            min_reach: 0.02,
            wave: 5,
            max_positions,
            max_ply: None,
            time_limit: None,
            out,
            fingerprint: vec!["stub".to_string()],
            uniform_plies: 0,
            reuse: Vec::new(),
            rewrite_interval: Duration::ZERO,
            progress: false,
        }
    }

    fn stubs(n: usize) -> Vec<Box<dyn Scorer>> {
        (0..n).map(|_| Box::new(Stub) as Box<dyn Scorer>).collect()
    }

    fn files(out: &Path) -> (Vec<u8>, Vec<u8>) {
        (
            std::fs::read(out).expect("book"),
            std::fs::read(sibling(out, ".journal")).expect("journal"),
        )
    }

    #[test]
    fn the_book_does_not_depend_on_the_number_of_workers() {
        let a = tmp("workers-a");
        let b = tmp("workers-b");
        let sa = build(&cfg(&a, Some(30)), stubs(1)).expect("1 worker");
        let sb = build(&cfg(&b, Some(30)), stubs(4)).expect("4 workers");
        assert_eq!(sa.positions, 30);
        assert_eq!(sb.positions, 30);
        assert_eq!(files(&a), files(&b));
    }

    #[test]
    fn a_full_build_ends_with_an_empty_frontier_and_the_best_move_on_top() {
        let out = tmp("full");
        let s = build(&cfg(&out, None), stubs(2)).expect("build");
        assert_eq!(s.stop, StopReason::FrontierEmpty);
        assert_eq!(s.frontier, 0);
        assert!(s.positions > 1, "the tree should branch: {}", s.positions);
        let rs = Ruleset::kazakh();
        let book = tk_book::Book::load(&out).expect("book loads");
        assert_eq!(book.len(), s.entries);
        // Every position of the book: the first (max-weight) entry is the
        // strict maximum.
        let mut keys: Vec<u64> = book.entries().iter().map(|e| e.key).collect();
        keys.dedup();
        assert_eq!(keys.len() as u64, s.positions);
        assert!(!book.moves(Position::initial(&rs).zobrist()).is_empty());
        for key in keys {
            let moves = book.moves(key);
            assert!(
                moves.iter().skip(1).all(|e| e.weight < moves[0].weight),
                "the best move is the strict maximum"
            );
        }
    }

    #[test]
    fn argmax_matches_the_search_best() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let mut stub = Stub;
        let searched = stub.search(&pos);
        let rec = make_record(&rs, &pos, 1.0, &searched);
        let top = rec.moves.iter().max_by_key(|m| m.weight).expect("moves").mv;
        assert_eq!(top, searched.best);
        assert!(rec
            .moves
            .iter()
            .filter(|m| m.mv != searched.best)
            .all(|m| m.weight
                < rec
                    .moves
                    .iter()
                    .find(|b| b.mv == searched.best)
                    .unwrap()
                    .weight));
    }

    #[test]
    fn a_best_move_that_ties_or_trails_is_lifted_one_above_the_rest() {
        let rs = Ruleset::kazakh();
        let pos = Position::initial(&rs);
        let legal: Vec<Move> = pos.legal_move_list(&rs).iter().copied().collect();
        let moves: Vec<MoveScore> = legal
            .iter()
            .enumerate()
            .map(|(i, &mv)| MoveScore {
                mv,
                value: if i == 0 { 0.2 } else { 0.5 },
                prob: 1.0 / legal.len() as f32,
            })
            .collect();
        let rec = make_record(
            &rs,
            &pos,
            1.0,
            &Searched {
                best: legal[0],
                moves,
            },
        );
        assert_eq!(rec.moves[0].weight, 5001);
        assert!(rec.moves[1..].iter().all(|m| m.weight == 5000));
    }

    #[test]
    fn a_stopped_and_resumed_build_equals_an_uninterrupted_one() {
        let whole = tmp("resume-whole");
        build(&cfg(&whole, Some(30)), stubs(2)).expect("whole");

        let part = tmp("resume-part");
        let first = build(&cfg(&part, Some(11)), stubs(3)).expect("first part");
        assert_eq!(first.stop, StopReason::MaxPositions);
        assert_eq!(first.waves, 3); // 1 + 5 + 5
        let second = build(&cfg(&part, Some(30)), stubs(1)).expect("resumed");
        assert_eq!(second.positions, 30);
        assert_eq!(files(&whole), files(&part));
    }

    #[test]
    fn a_torn_journal_tail_is_tolerated_and_redone() {
        let whole = tmp("torn-whole");
        build(&cfg(&whole, Some(30)), stubs(2)).expect("whole");

        let part = tmp("torn-part");
        build(&cfg(&part, Some(20)), stubs(2)).expect("first part");
        let journal = sibling(&part, ".journal");
        let bytes = std::fs::read(&journal).expect("journal");
        // Cut the last wave in the middle of a line.
        std::fs::write(&journal, &bytes[..bytes.len() - 25]).expect("truncate");
        let resumed = build(&cfg(&part, Some(30)), stubs(2)).expect("resumed");
        assert_eq!(resumed.positions, 30);
        assert_eq!(files(&whole), files(&part));
    }

    #[test]
    fn a_foreign_journal_is_refused() {
        let out = tmp("foreign");
        build(&cfg(&out, Some(10)), stubs(1)).expect("first");
        let mut other = cfg(&out, Some(20));
        other.fingerprint = vec!["something else".to_string()];
        let err = build(&other, stubs(1)).expect_err("fingerprint mismatch");
        assert!(matches!(err, BuildError::Journal(_)), "{err}");
    }

    #[test]
    fn a_stop_file_ends_the_run_between_waves_and_is_consumed() {
        let out = tmp("stopfile");
        std::fs::write(sibling(&out, ".stop"), b"").expect("stop file");
        let s = build(&cfg(&out, None), stubs(1)).expect("build");
        assert_eq!(s.stop, StopReason::StopFile);
        assert_eq!(s.positions, 0);
        assert!(!sibling(&out, ".stop").exists());
        assert!(out.exists(), "a valid (empty) book is always left behind");
    }

    /// A position with a legal move that ends the game, found by playing a
    /// deterministic pseudo-random game.
    fn position_with_a_terminal_move(rs: &Ruleset) -> (Position, Move, tk_core::Outcome) {
        for seed in 0..200u64 {
            let mut pos = Position::initial(rs);
            let mut n = seed;
            while pos.is_terminal(rs).is_none() {
                let legal: Vec<Move> = pos.legal_move_list(rs).iter().copied().collect();
                for &mv in &legal {
                    let mut child = pos;
                    child.make_move(rs, mv);
                    if let Some(outcome) = child.is_terminal(rs) {
                        return (pos, mv, outcome);
                    }
                }
                n = mix(n);
                let mv = legal[(n % legal.len() as u64) as usize];
                pos.make_move(rs, mv);
            }
        }
        panic!("no terminal move found in 200 pseudo-random games");
    }

    #[test]
    fn a_terminal_child_gets_its_exact_value_whatever_the_search_said() {
        let rs = Ruleset::kazakh();
        let (pos, terminal_mv, outcome) = position_with_a_terminal_move(&rs);
        let expected: i16 = match (outcome.winner, pos.side()) {
            (Winner::Draw, _) => 0,
            (Winner::White, Color::White) | (Winner::Black, Color::Black) => 10_000,
            _ => -10_000,
        };
        let legal: Vec<Move> = pos.legal_move_list(&rs).iter().copied().collect();
        // The scorer is wrong about the terminal move (the opposite of the
        // truth, or 0.4 for a draw) and picks another move as best.
        let wrong = if expected == 0 {
            0.4
        } else {
            -expected as f32 / 10_000.0
        };
        let best = legal.iter().copied().find(|&m| m != terminal_mv);
        let moves: Vec<MoveScore> = legal
            .iter()
            .map(|&mv| MoveScore {
                mv,
                value: if mv == terminal_mv { wrong } else { 0.1 },
                prob: 1.0 / legal.len() as f32,
            })
            .collect();
        let searched = Searched {
            best: best.expect("a second legal move"),
            moves,
        };
        let rec = make_record(&rs, &pos, 1.0, &searched);
        let w = rec
            .moves
            .iter()
            .find(|m| m.mv == terminal_mv)
            .unwrap()
            .weight;
        let top = rec.moves.iter().max_by_key(|m| m.weight).unwrap();
        if searched.best == terminal_mv {
            unreachable!();
        }
        if expected > 0 {
            // The exact win outranks the best move's 0.1, so the best move is
            // lifted above it: one past the exact value.
            assert_eq!(w, expected);
            assert_eq!(top.weight, expected + 1);
        } else {
            assert_eq!(w, expected);
            assert_eq!(top.weight, 1000);
        }
        assert_eq!(top.mv, searched.best);
    }

    #[test]
    fn frontier_pops_by_reach_then_key_and_merges_transpositions() {
        let rs = Ruleset::kazakh();
        let root = Position::initial(&rs);
        let legal: Vec<Move> = root.legal_move_list(&rs).iter().copied().collect();
        let mut f = Frontier::new(rs, 0.01, None, 0);
        assert_eq!(f.top_reach(), Some(1.0));
        let popped = f.pop(1);
        assert_eq!(popped.len(), 1);
        assert!(f.is_empty());

        let moves: Vec<RecMove> = legal
            .iter()
            .enumerate()
            .map(|(i, &mv)| RecMove {
                mv,
                weight: 0,
                // 0.5, 0.25, 0.125, ... and the tail below the cutoff.
                prob: 0.5_f32.powi(i as i32 + 1),
            })
            .collect();
        let rec = Record {
            key: root.zobrist(),
            ply: 0,
            reach: 1.0,
            best: legal[0],
            moves,
        };
        f.expand(&root, &rec);
        // 2^-1 .. 2^-6 = 0.0156 pass 0.01; 2^-7 = 0.0078 does not.
        assert_eq!(f.len(), 6);
        let order: Vec<f64> = f.pop(6).iter().map(|(r, _)| *r).collect();
        let mut sorted = order.clone();
        sorted.sort_by(|a, b| b.partial_cmp(a).unwrap());
        assert_eq!(order, sorted);
        assert_eq!(order[0], 0.5);

        // Expanding the same record again pushes nothing: all taken.
        f.expand(&root, &rec);
        assert!(f.is_empty());
    }

    #[test]
    fn a_pending_position_keeps_the_larger_reach() {
        let rs = Ruleset::kazakh();
        let root = Position::initial(&rs);
        let mv = root.legal_move_list(&rs)[0];
        let mut child = root;
        child.make_move(&rs, mv);
        let mut f = Frontier::new(rs, 0.001, None, 0);
        let _ = f.pop(1);
        f.push(0.1, child);
        f.push(0.3, child);
        f.push(0.2, child);
        assert_eq!(f.len(), 1);
        assert_eq!(f.top_reach(), Some(0.3));
    }

    #[test]
    fn max_ply_keeps_deeper_children_out() {
        let rs = Ruleset::kazakh();
        let root = Position::initial(&rs);
        let mv = root.legal_move_list(&rs)[0];
        let mut f = Frontier::new(rs, 0.001, Some(0), 0);
        let _ = f.pop(1);
        let rec = Record {
            key: root.zobrist(),
            ply: 0,
            reach: 1.0,
            best: mv,
            moves: vec![RecMove {
                mv,
                weight: 0,
                prob: 1.0,
            }],
        };
        f.expand(&root, &rec);
        assert!(f.is_empty());
    }

    #[test]
    fn uniform_plies_spread_reach_evenly_then_fall_back_to_the_softmax() {
        let rs = Ruleset::kazakh();
        let root = Position::initial(&rs);
        let mut f = Frontier::new(rs, 1e-9, None, 2);
        let _ = f.pop(1);
        let n = root.legal_move_list(&rs).len();
        let rec = make_record(&rs, &root, 1.0, &Stub.search(&root));
        f.expand(&root, &rec);
        let level1 = f.pop(usize::MAX);
        assert_eq!(level1.len(), n);
        assert!(level1.iter().all(|(r, _)| *r == 1.0 / n as f64));
        let mut level2 = Vec::new();
        for (reach, pos) in &level1 {
            let m = pos.legal_move_list(&rs).len();
            let rec = make_record(&rs, pos, *reach, &Stub.search(pos));
            f.expand(pos, &rec);
            level2.push((m, pos.zobrist()));
        }
        let children = f.pop(usize::MAX);
        assert!(!children.is_empty());
        let (n, ms): (f64, Vec<usize>) = (n as f64, level2.iter().map(|&(m, _)| m).collect());
        // Every ply-2 reach is 1/(n*m) for some ply-1 position's m (transposed
        // children keep the largest, which is still of that form).
        for (r, _) in &children {
            assert!(
                ms.iter().any(|&m| *r == (1.0 / n) * (1.0 / m as f64)),
                "reach {r} is not uniform"
            );
        }
        // At ply 2 the stored probabilities rule again.
        let (reach, pos) = children[0];
        let rec = make_record(&rs, &pos, reach, &Stub.search(&pos));
        let mut g = Frontier::new(rs, 1e-9, None, 2);
        let _ = g.pop(1);
        g.expand(&pos, &rec);
        let want = rec
            .moves
            .iter()
            .map(|m| reach * f64::from(m.prob))
            .fold(0.0, f64::max);
        assert_eq!(g.top_reach(), Some(want));
    }

    fn uniform_cfg<'a>(out: &'a Path, max_positions: Option<u64>) -> BuildConfig<'a> {
        let mut c = cfg(out, max_positions);
        c.uniform_plies = 2;
        c.min_reach = 0.001;
        c.fingerprint.push("uniform-plies: 2".to_string());
        c
    }

    fn entry_set(out: &Path) -> std::collections::BTreeSet<(u64, u8, i16)> {
        tk_book::Book::load(out)
            .expect("book loads")
            .entries()
            .iter()
            .map(|e| (e.key, e.mv.raw(), e.weight))
            .collect()
    }

    #[test]
    fn reuse_is_additive_and_the_expansion_is_unchanged() {
        // An earlier build under the softmax rule only.
        let old = tmp("reuse-old");
        build(&cfg(&old, Some(40)), stubs(2)).expect("old");
        let journal = sibling(&old, ".journal");

        let plain = tmp("reuse-plain");
        build(&uniform_cfg(&plain, Some(30)), stubs(2)).expect("plain");

        let reusing = tmp("reuse-new");
        let mut c = uniform_cfg(&reusing, Some(30));
        c.reuse = vec![journal.clone()];
        let s = build(&c, stubs(2)).expect("reusing");
        assert!(s.reused > 0, "some positions come from the journal");
        assert_eq!(s.reused + s.searched, 30);

        // The expansion (journal) is exactly that of the build without reuse.
        assert_eq!(files(&plain).1, files(&reusing).1);
        // The book is the plain one plus the cached positions it never reached.
        let cache = load_reuse(&[journal], &c.fingerprint).expect("cache");
        let plain_set = entry_set(&plain);
        let plain_keys: HashSet<u64> = plain_set.iter().map(|e| e.0).collect();
        let mut want = plain_set.clone();
        let mut extra = 0;
        for rec in cache.values().filter(|r| !plain_keys.contains(&r.key)) {
            extra += 1;
            want.extend(rec.moves.iter().map(|m| (rec.key, m.mv.raw(), m.weight)));
        }
        assert!(
            extra > 0,
            "the old build reaches positions the new one does not"
        );
        assert_eq!(entry_set(&reusing), want);
        assert!(entry_set(&reusing).is_superset(&plain_set));
        assert_eq!(s.positions, 30 + extra);
        // Every position of the earlier journal is in the book.
        let reusing_keys: HashSet<u64> = entry_set(&reusing).iter().map(|e| e.0).collect();
        assert!(cache.keys().all(|k| reusing_keys.contains(k)));

        // Stop and resume with the reuse journal given each time; any
        // number of workers.
        let part = tmp("reuse-part");
        let mut c = uniform_cfg(&part, Some(11));
        c.reuse = c_reuse(&reusing_journal_of(&old));
        build(&c, stubs(1)).expect("first part");
        let mut c = uniform_cfg(&part, Some(30));
        c.reuse = c_reuse(&reusing_journal_of(&old));
        build(&c, stubs(3)).expect("resumed");
        assert_eq!(files(&reusing), files(&part));
    }

    fn reusing_journal_of(old: &Path) -> PathBuf {
        sibling(old, ".journal")
    }

    fn c_reuse(p: &Path) -> Vec<PathBuf> {
        vec![p.to_path_buf()]
    }

    #[test]
    fn a_reuse_journal_with_other_search_settings_is_refused() {
        let old = tmp("reuse-bad-old");
        build(&cfg(&old, Some(10)), stubs(1)).expect("old");
        let out = tmp("reuse-bad-new");
        let mut c = cfg(&out, Some(10));
        c.fingerprint = vec!["another net".to_string()];
        c.reuse = vec![sibling(&old, ".journal")];
        let err = build(&c, stubs(1)).expect_err("fingerprint mismatch");
        assert!(matches!(err, BuildError::Journal(_)), "{err}");
        assert!(err.to_string().contains("cannot be reused"), "{err}");
        // Non-search lines (wave, min-reach, ...) may differ.
        let mut ok = cfg(&out, Some(10));
        ok.fingerprint = vec!["stub".to_string(), "wave: 99".to_string()];
        ok.reuse = vec![sibling(&old, ".journal")];
        assert!(load_reuse(&ok.reuse, &ok.fingerprint).is_ok());
    }
}
