//! Crash-safe journal of the pairs a match has already finished, so a match
//! killed half-way (power cut, crash) resumes instead of restarting.
//!
//! # Format
//!
//! UTF-8 text. The header is the line `tk-arena journal 1`, then fingerprint
//! lines each starting with `# ` (see [`fingerprint`]), then a line `---`.
//! After it, one block per finished pair, appended in completion order (not
//! index order):
//!
//! ```text
//! pair <index>
//! rec 0 <winner> <forfeit> <plies> <elapsed_ns> <nodes> <elapsed_w_ns> <elapsed_b_ns> <nodes_w> <nodes_b> <plies_w> <plies_b>
//! rec 1 ...
//! tkn 0 <byte_len>
//! <byte_len bytes of the game's TKN text>
//! tkn 1 <byte_len>
//! <byte_len bytes of the game's TKN text>
//! end <index>
//! ```
//!
//! `winner` is `white|black|draw`; `forfeit` is `-` or
//! `<white|black>:<Forfeit::token()>`. A block is flushed and `sync_data`ed
//! as soon as it is appended, so it is durable once [`Journal::append`]
//! returns.
//!
//! # Reading
//!
//! A block counts only if it is complete up to its `end <index>` line with a
//! matching index and parses fully. A trailing incomplete block (a crash
//! mid-write) is ignored and the file is truncated back to the end of the
//! last complete block before anything is appended. Malformed content
//! followed by a later complete block is an error: the journal is corrupt, not
//! merely torn. The pair seed is not stored; it is recomputed from the
//! [`MatchConfig`] exactly as `run_pair` derives it.
//!
//! # Exactness
//!
//! Everything a report reads from a [`PairResult`] is stored (the TKN text
//! round-trips a [`Game`] byte for byte, headers and adjudication included),
//! and pairs are accounted in index order whether replayed or freshly
//! played. A fixed-node match resumed from a journal therefore equals the
//! uninterrupted one bit for bit, for any thread count. Under a clock the
//! replayed pairs are simply independent samples like any other. The thread
//! count is deliberately not part of the fingerprint (ADR 0010: results are
//! identical for any thread count).

use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use tk_agents::rng::mix;
use tk_agents::AgentSpec;
use tk_core::checksum::{sha256, to_hex};
use tk_core::{Color, Game, TknWriteOptions, Winner};

use crate::referee::{Forfeit, GameRecord};
use crate::tournament::{ArenaError, MatchConfig, PairResult};

const MAGIC: &str = "tk-arena journal 1";
const HEADER_END: &str = "---";

/// An open journal, positioned to append the next block.
#[derive(Debug)]
pub struct Journal {
    file: File,
    path: PathBuf,
}

fn jerr(path: &Path, msg: impl std::fmt::Display) -> ArenaError {
    ArenaError::Journal(format!("{}: {msg}", path.display()))
}

/// The fingerprint lines (without trailing newline) identifying the match
/// `cfg`/`a`/`b`: everything that changes what a pair's result would be,
/// except the thread count. Hashes the running executable and the files named
/// by `net=`, `nnue=`, `tb=`, `cmd=` and `book=` parameters (directories are
/// not hashed), so it reads those files.
#[must_use]
pub fn fingerprint(cfg: &MatchConfig, a: &AgentSpec, b: &AgentSpec) -> Vec<String> {
    let mut openings = String::new();
    for opening in &cfg.openings {
        for m in opening {
            openings.push_str(&format!("{:02x} ", m.raw()));
        }
        openings.push('\n');
    }
    let mut lines = vec![
        format!("# ruleset: {:?}", cfg.rs),
        format!("# tc: {:?}", cfg.tc),
        format!("# seed: {}", cfg.seed),
        format!("# sprt: {:?}", cfg.sprt),
        format!("# event: {:?}", cfg.event),
        format!("# a: {a}"),
        format!("# b: {b}"),
        format!("# pairs: {}", cfg.openings.len()),
        format!("# openings: {}", to_hex(&sha256(openings.as_bytes()))),
    ];
    // A rebuilt binary or a changed network/book/engine must refuse to
    // resume: hash the executable and every file an agent parameter names.
    if let Some(digest) = std::env::current_exe()
        .ok()
        .and_then(|p| std::fs::read(p).ok())
        .map(|bytes| to_hex(&sha256(&bytes)))
    {
        lines.push(format!("# exe: {digest}"));
    }
    for spec in [a, b] {
        for (key, value) in &spec.params {
            if !FILE_PARAMS.contains(&key.as_str()) || !Path::new(value).is_file() {
                continue;
            }
            if let Ok(bytes) = std::fs::read(value) {
                lines.push(format!("# file {key}: {}", to_hex(&sha256(&bytes))));
            }
        }
    }
    lines
}

/// Agent parameters whose value may name a file the result depends on.
const FILE_PARAMS: [&str; 5] = ["net", "nnue", "tb", "cmd", "book"];

fn header_text(fingerprint: &[String]) -> String {
    let mut s = format!("{MAGIC}\n");
    for line in fingerprint {
        s.push_str(line);
        s.push('\n');
    }
    s.push_str(HEADER_END);
    s.push('\n');
    s
}

fn winner_token(w: Winner) -> &'static str {
    match w {
        Winner::White => "white",
        Winner::Black => "black",
        Winner::Draw => "draw",
    }
}

fn color_token(c: Color) -> &'static str {
    match c {
        Color::White => "white",
        Color::Black => "black",
    }
}

fn encode_block(pair: &PairResult) -> Result<Vec<u8>, String> {
    let mut out = format!("pair {}\n", pair.index).into_bytes();
    for (g, rec) in pair.games.iter().enumerate() {
        let forfeit = match rec.forfeit {
            None => "-".to_string(),
            Some((c, f)) => format!("{}:{}", color_token(c), f.token()),
        };
        out.extend_from_slice(
            format!(
                "rec {g} {} {forfeit} {} {} {} {} {} {} {} {} {}\n",
                winner_token(rec.winner),
                rec.plies,
                rec.elapsed.as_nanos(),
                rec.nodes,
                rec.elapsed_by[0].as_nanos(),
                rec.elapsed_by[1].as_nanos(),
                rec.nodes_by[0],
                rec.nodes_by[1],
                rec.plies_by[0],
                rec.plies_by[1],
            )
            .as_bytes(),
        );
    }
    for (g, rec) in pair.games.iter().enumerate() {
        let tkn = rec
            .game
            .to_tkn(&TknWriteOptions::default())
            .map_err(|e| format!("cannot write game {g} of pair {}: {e}", pair.index))?;
        out.extend_from_slice(format!("tkn {g} {}\n", tkn.len()).as_bytes());
        out.extend_from_slice(tkn.as_bytes());
        out.push(b'\n');
    }
    out.extend_from_slice(format!("end {}\n", pair.index).as_bytes());
    Ok(out)
}

/// Reads one `\n`-terminated line at `pos`; returns it and the next position.
fn read_line(bytes: &[u8], pos: usize) -> Option<(&str, usize)> {
    let rest = bytes.get(pos..)?;
    let nl = rest.iter().position(|&b| b == b'\n')?;
    let line = std::str::from_utf8(&rest[..nl]).ok()?;
    Some((line, pos + nl + 1))
}

fn parse_duration(s: &str) -> Option<Duration> {
    let n: u128 = s.parse().ok()?;
    let secs = u64::try_from(n / 1_000_000_000).ok()?;
    Some(Duration::new(secs, (n % 1_000_000_000) as u32))
}

fn parse_winner(s: &str) -> Option<Winner> {
    match s {
        "white" => Some(Winner::White),
        "black" => Some(Winner::Black),
        "draw" => Some(Winner::Draw),
        _ => None,
    }
}

fn parse_color(s: &str) -> Option<Color> {
    match s {
        "white" => Some(Color::White),
        "black" => Some(Color::Black),
        _ => None,
    }
}

fn parse_forfeit(s: &str) -> Option<Option<(Color, Forfeit)>> {
    if s == "-" {
        return Some(None);
    }
    let (c, f) = s.split_once(':')?;
    let kind = [Forfeit::IllegalMove, Forfeit::Timeout, Forfeit::Crash]
        .into_iter()
        .find(|k| k.token() == f)?;
    Some(Some((parse_color(c)?, kind)))
}

/// The numeric and symbolic fields of one `rec` line, without its game.
struct Rec {
    winner: Winner,
    forfeit: Option<(Color, Forfeit)>,
    plies: u16,
    elapsed: Duration,
    nodes: u64,
    elapsed_by: [Duration; 2],
    nodes_by: [u64; 2],
    plies_by: [u16; 2],
}

fn parse_rec(line: &str, g: usize) -> Option<Rec> {
    let f: Vec<&str> = line.split(' ').collect();
    if f.len() != 13 || f[0] != "rec" || f[1] != g.to_string() {
        return None;
    }
    Some(Rec {
        winner: parse_winner(f[2])?,
        forfeit: parse_forfeit(f[3])?,
        plies: f[4].parse().ok()?,
        elapsed: parse_duration(f[5])?,
        nodes: f[6].parse().ok()?,
        elapsed_by: [parse_duration(f[7])?, parse_duration(f[8])?],
        nodes_by: [f[9].parse().ok()?, f[10].parse().ok()?],
        plies_by: [f[11].parse().ok()?, f[12].parse().ok()?],
    })
}

/// Parses one block at `pos`. `None` if it is incomplete or malformed.
fn parse_block(bytes: &[u8], pos: usize) -> Option<(usize, [GameRecord; 2], usize)> {
    let (line, pos) = read_line(bytes, pos)?;
    let index: usize = line.strip_prefix("pair ")?.parse().ok()?;
    let (l0, pos) = read_line(bytes, pos)?;
    let (l1, pos) = read_line(bytes, pos)?;
    let recs = [parse_rec(l0, 0)?, parse_rec(l1, 1)?];
    let mut pos = pos;
    let mut games = Vec::with_capacity(2);
    for g in 0..2 {
        let (line, next) = read_line(bytes, pos)?;
        let len: usize = line.strip_prefix(&format!("tkn {g} "))?.parse().ok()?;
        let body = bytes.get(next..next.checked_add(len)?)?;
        if bytes.get(next + len) != Some(&b'\n') {
            return None;
        }
        let text = std::str::from_utf8(body).ok()?;
        games.push(Game::from_tkn(text).ok()?);
        pos = next + len + 1;
    }
    let (line, pos) = read_line(bytes, pos)?;
    if line.strip_prefix("end ")?.parse::<usize>().ok()? != index {
        return None;
    }
    let mut games = games.into_iter();
    let make = |rec: Rec, game: Game| GameRecord {
        game,
        winner: rec.winner,
        forfeit: rec.forfeit,
        plies: rec.plies,
        elapsed: rec.elapsed,
        nodes: rec.nodes,
        elapsed_by: rec.elapsed_by,
        nodes_by: rec.nodes_by,
        plies_by: rec.plies_by,
    };
    let [r0, r1] = recs;
    let g0 = make(r0, games.next()?);
    let g1 = make(r1, games.next()?);
    Some((index, [g0, g1], pos))
}

/// Whether a complete, parseable block starts after `pos` (at some later
/// `pair ` line). If one does, a failing block at `pos` is corruption rather
/// than a torn tail.
fn has_later_block(bytes: &[u8], pos: usize) -> bool {
    let mut from = pos + 1;
    while let Some(off) = bytes
        .get(from..)
        .and_then(|rest| rest.windows(6).position(|w| w == b"\npair "))
    {
        let start = from + off + 1;
        if parse_block(bytes, start).is_some() {
            return true;
        }
        from = start;
    }
    false
}

type RawBlocks = Vec<(usize, [GameRecord; 2])>;

/// Parses every complete block from `pos`; returns them and the end offset
/// of the last complete one.
fn parse_blocks(
    path: &Path,
    bytes: &[u8],
    mut pos: usize,
    pairs: usize,
) -> Result<(RawBlocks, usize), ArenaError> {
    let mut blocks: RawBlocks = Vec::new();
    while pos < bytes.len() {
        match parse_block(bytes, pos) {
            Some((index, games, next)) => {
                if index >= pairs {
                    return Err(jerr(path, format!("pair index {index} out of range")));
                }
                if blocks.iter().any(|(i, _)| *i == index) {
                    return Err(jerr(path, format!("pair {index} appears twice")));
                }
                blocks.push((index, games));
                pos = next;
            }
            None => {
                if has_later_block(bytes, pos) {
                    return Err(jerr(
                        path,
                        format!("malformed block at byte {pos}, followed by a complete block"),
                    ));
                }
                break; // torn tail
            }
        }
    }
    Ok((blocks, pos))
}

/// Splits a journal into its header lines and the offset where blocks start.
/// `None` if the header is not complete.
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

impl Journal {
    /// Opens (creating if missing) the journal at `path` for the match
    /// `cfg`/`a`/`b`; returns it with the pairs it already holds, in file
    /// order. A torn trailing block is truncated away.
    ///
    /// # Errors
    ///
    /// [`ArenaError::Journal`] on I/O errors, corruption, or a fingerprint
    /// that differs from the current match (the file is left untouched).
    pub fn open(
        path: &Path,
        cfg: &MatchConfig,
        a: &AgentSpec,
        b: &AgentSpec,
    ) -> Result<(Journal, Vec<PairResult>), ArenaError> {
        let expected = fingerprint(cfg, a, b);
        let header = header_text(&expected);
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(jerr(path, e)),
        };
        // A missing file, or one whose header was itself torn at creation,
        // starts afresh.
        let fresh = bytes.is_empty() || header.as_bytes().starts_with(&bytes);
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(|e| jerr(path, e))?;
        let mut pairs = Vec::new();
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
                return Err(jerr(path, "not a tk-arena journal (bad or torn header)"));
            };
            let found: Vec<&str> = lines;
            let want: Vec<&str> = expected.iter().map(String::as_str).collect();
            if found != want {
                let diff = (0..found.len().max(want.len()))
                    .find(|&i| found.get(i) != want.get(i))
                    .unwrap_or(0);
                return Err(jerr(
                    path,
                    format!(
                        "fingerprint mismatch: journal has {:?}, this run has {:?}; \
                         use another --out name or delete the journal",
                        found.get(diff).unwrap_or(&"<missing>"),
                        want.get(diff).unwrap_or(&"<missing>"),
                    ),
                ));
            }
            let (blocks, end) = parse_blocks(path, &bytes, start, cfg.openings.len())?;
            for (index, games) in blocks {
                pairs.push(PairResult {
                    index,
                    seed: mix(cfg.seed ^ index as u64),
                    games,
                });
            }
            if end < bytes.len() {
                file.set_len(end as u64).map_err(|e| jerr(path, e))?;
            }
            end
        };
        file.seek(SeekFrom::Start(end as u64))
            .map_err(|e| jerr(path, e))?;
        Ok((
            Journal {
                file,
                path: path.to_path_buf(),
            },
            pairs,
        ))
    }

    /// Appends `pair` as one block and makes it durable before returning.
    ///
    /// # Errors
    ///
    /// [`ArenaError::Journal`] on I/O or TKN-writing errors.
    pub fn append(&mut self, pair: &PairResult) -> Result<(), ArenaError> {
        let block = encode_block(pair).map_err(|e| jerr(&self.path, e))?;
        self.file
            .write_all(&block)
            .and_then(|()| self.file.flush())
            .and_then(|()| self.file.sync_data())
            .map_err(|e| jerr(&self.path, e))
    }

    /// Reads the whole file back (used by tests to inspect it).
    #[cfg(test)]
    fn read_all(path: &Path) -> Vec<u8> {
        std::fs::read(path).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::openings::random_openings;
    use crate::referee::TimeControl;
    use crate::stats::{Sprt, SprtDecision};
    use crate::tournament::{run_match, MatchResult};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tk_core::Ruleset;

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn temp_path(tag: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "tk-arena-journal-{}-{tag}-{n}.journal",
            std::process::id()
        ))
    }

    fn cfg(threads: usize, sprt: Option<Sprt>, journal: Option<PathBuf>) -> MatchConfig {
        MatchConfig {
            rs: Ruleset::kazakh(),
            tc: TimeControl::Depth(1),
            openings: random_openings(&Ruleset::kazakh(), 2, 6, 99),
            seed: 123,
            threads,
            sprt,
            event: "test".to_string(),
            journal,
        }
    }

    fn specs() -> (AgentSpec, AgentSpec) {
        (
            AgentSpec::parse("random:seed=5").unwrap(),
            AgentSpec::parse("greedy-capture").unwrap(),
        )
    }

    fn assert_same_game(x: &GameRecord, y: &GameRecord, timing: bool) {
        let o = TknWriteOptions::default();
        assert_eq!(x.game.to_tkn(&o).unwrap(), y.game.to_tkn(&o).unwrap());
        assert_eq!(x.winner, y.winner);
        assert_eq!(x.forfeit, y.forfeit);
        assert_eq!(x.plies, y.plies);
        if timing {
            assert_eq!(x.elapsed, y.elapsed);
            assert_eq!(x.elapsed_by, y.elapsed_by);
        }
        assert_eq!(x.nodes, y.nodes);
        assert_eq!(x.nodes_by, y.nodes_by);
        assert_eq!(x.plies_by, y.plies_by);
    }

    fn assert_same_pair(x: &PairResult, y: &PairResult, timing: bool) {
        assert_eq!(x.index, y.index);
        assert_eq!(x.seed, y.seed);
        assert_same_game(&x.games[0], &y.games[0], timing);
        assert_same_game(&x.games[1], &y.games[1], timing);
    }

    fn assert_same_match(x: &MatchResult, y: &MatchResult) {
        assert_eq!(x.pairs.len(), y.pairs.len());
        for (p, q) in x.pairs.iter().zip(&y.pairs) {
            assert_same_pair(p, q, false);
        }
        assert_eq!(x.pentanomial, y.pentanomial);
        assert_eq!(x.forfeits_a, y.forfeits_a);
        assert_eq!(x.forfeits_b, y.forfeits_b);
        assert_eq!(x.nodes, y.nodes);
        // Wall-clock time of freshly played pairs differs by nature.
        assert_eq!(x.totals_a.nodes, y.totals_a.nodes);
        assert_eq!(x.totals_b.nodes, y.totals_b.nodes);
        assert_eq!(x.totals_a.plies, y.totals_a.plies);
        assert_eq!(x.totals_b.plies, y.totals_b.plies);
        assert_eq!(x.sprt.map(|s| s.decision), y.sprt.map(|s| s.decision));
    }

    /// Byte offsets where each complete block of a journal ends.
    fn block_ends(bytes: &[u8]) -> Vec<usize> {
        let (_, mut pos) = split_header(bytes).unwrap();
        let mut ends = Vec::new();
        while let Some((_, _, next)) = parse_block(bytes, pos) {
            ends.push(next);
            pos = next;
        }
        ends
    }

    #[test]
    fn round_trip() {
        let (a, b) = specs();
        let path = temp_path("rt");
        let c = cfg(1, None, Some(path.clone()));
        let m = run_match(&c, &a, &b, None).unwrap();
        let (_, loaded) = Journal::open(&path, &c, &a, &b).unwrap();
        assert_eq!(loaded.len(), m.pairs.len());
        let mut loaded = loaded;
        loaded.sort_by_key(|p| p.index);
        for (p, q) in m.pairs.iter().zip(&loaded) {
            assert_same_pair(p, q, true);
        }
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn resume_equals_uninterrupted_run() {
        let (a, b) = specs();
        let path = temp_path("resume");
        let full = run_match(&cfg(1, None, Some(path.clone())), &a, &b, None).unwrap();
        let bytes = Journal::read_all(&path);
        let ends = block_ends(&bytes);
        assert_eq!(ends.len(), 6);
        let k = 2;
        let torn = ends[k - 1] + (ends[k] - ends[k - 1]) / 2;
        std::fs::write(&path, &bytes[..torn]).unwrap();

        let resumed = run_match(&cfg(3, None, Some(path.clone())), &a, &b, None).unwrap();
        assert_eq!(resumed.resumed_pairs, k);
        assert_same_match(&full, &resumed);
        assert_eq!(
            crate::report::to_tkn(&wrap(full)).unwrap(),
            crate::report::to_tkn(&wrap(resumed)).unwrap()
        );
        // The torn block was truncated and the journal is whole again.
        assert_eq!(block_ends(&Journal::read_all(&path)).len(), 6);
        std::fs::remove_file(&path).unwrap();
    }

    /// Truncates a complete journal at `cut(ends, bytes)` and checks that a
    /// rerun resumes exactly `k` pairs and equals the uninterrupted match.
    fn resume_after_cut(tag: &str, k: usize, cut: impl Fn(&[usize], &[u8]) -> usize) {
        let (a, b) = specs();
        let path = temp_path(tag);
        let full = run_match(&cfg(1, None, Some(path.clone())), &a, &b, None).unwrap();
        let bytes = Journal::read_all(&path);
        let ends = block_ends(&bytes);
        std::fs::write(&path, &bytes[..cut(&ends, &bytes)]).unwrap();
        let resumed = run_match(&cfg(2, None, Some(path.clone())), &a, &b, None).unwrap();
        assert_eq!(resumed.resumed_pairs, k, "{tag}");
        assert_same_match(&full, &resumed);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn torn_end_line_and_torn_bodies_resume() {
        resume_after_cut("cut1", 3, |e, _| e[3] - 1); // missing final newline
        resume_after_cut("cut3", 3, |e, _| e[3] - 3); // `end` line cut mid-way
        resume_after_cut("cutbody", 2, |e, b| {
            // Inside the first game's TKN body of the third block.
            let off = b[e[1]..].windows(6).position(|w| w == b"tkn 0 ").unwrap();
            e[1] + off + 40
        });
    }

    fn forfeited(color: Color, kind: Forfeit) -> GameRecord {
        let mut game = Game::new(Ruleset::kazakh());
        game.set_header("Event", "t");
        game.set_header("White", "x");
        game.set_header("Black", "y");
        game.set_adjudication(Winner::White, kind.token());
        GameRecord {
            game,
            winner: Winner::White,
            forfeit: Some((color, kind)),
            plies: 7,
            elapsed: Duration::from_nanos(1_234_567_891),
            nodes: 99,
            elapsed_by: [Duration::from_nanos(5), Duration::from_nanos(1_234_567_886)],
            nodes_by: [40, 59],
            plies_by: [4, 3],
        }
    }

    #[test]
    fn forfeit_records_round_trip() {
        let pair = PairResult {
            index: 4,
            seed: 0,
            games: [
                forfeited(Color::Black, Forfeit::Timeout),
                forfeited(Color::White, Forfeit::Crash),
            ],
        };
        let block = encode_block(&pair).unwrap();
        let (index, games, end) = parse_block(&block, 0).unwrap();
        assert_eq!(index, 4);
        assert_eq!(end, block.len());
        let back = PairResult {
            index,
            seed: 0,
            games,
        };
        assert_same_pair(&pair, &back, true);
    }

    #[test]
    fn tournament_resumes_per_pairing() {
        use crate::tournament::{run, Tournament};
        let t = Tournament::RoundRobin(vec![
            AgentSpec::parse("random:seed=1").unwrap(),
            AgentSpec::parse("random:seed=2").unwrap(),
            AgentSpec::parse("greedy-capture").unwrap(),
        ]);
        let base = temp_path("rr");
        let sibling = |k: usize| {
            let mut n = base.clone().into_os_string();
            n.push(format!(".{k}"));
            PathBuf::from(n)
        };
        let full = run(&cfg(1, None, Some(base.clone())), &t, None).unwrap();
        // Pairing 0 stays complete, pairing 1 is cut to 3 pairs, 2 is lost.
        let bytes = Journal::read_all(&sibling(1));
        let ends = block_ends(&bytes);
        std::fs::write(sibling(1), &bytes[..ends[2]]).unwrap();
        std::fs::remove_file(sibling(2)).unwrap();

        let resumed = run(&cfg(2, None, Some(base.clone())), &t, None).unwrap();
        let counts: Vec<usize> = resumed.matches.iter().map(|m| m.resumed_pairs).collect();
        assert_eq!(counts, vec![6, 3, 0]);
        for (x, y) in full.matches.iter().zip(&resumed.matches) {
            assert_same_match(x, y);
        }
        for k in 0..3 {
            std::fs::remove_file(sibling(k)).unwrap();
        }
    }

    fn wrap(m: MatchResult) -> crate::tournament::TournamentResult {
        crate::tournament::TournamentResult {
            matches: vec![m],
            elapsed: Duration::ZERO,
        }
    }

    #[test]
    fn fingerprint_mismatch_is_an_error_and_leaves_the_file_alone() {
        let (a, b) = specs();
        let path = temp_path("fp");
        run_match(&cfg(1, None, Some(path.clone())), &a, &b, None).unwrap();
        let before = Journal::read_all(&path);
        let other = MatchConfig {
            seed: 124,
            ..cfg(1, None, Some(path.clone()))
        };
        let err = run_match(&other, &a, &b, None).unwrap_err();
        assert!(
            matches!(err, ArenaError::Journal(ref m) if m.contains("seed")),
            "{err}"
        );
        assert_eq!(Journal::read_all(&path), before);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn corruption_before_the_last_block_is_an_error() {
        let (a, b) = specs();
        let path = temp_path("corrupt");
        let c = cfg(1, None, Some(path.clone()));
        run_match(&c, &a, &b, None).unwrap();
        let mut bytes = Journal::read_all(&path);
        let (_, start) = split_header(&bytes).unwrap();
        bytes[start] = b'X';
        std::fs::write(&path, &bytes).unwrap();
        assert!(matches!(
            Journal::open(&path, &c, &a, &b),
            Err(ArenaError::Journal(_))
        ));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn sprt_decision_in_loaded_pairs_stops_identically() {
        let (a, b) = specs();
        // A very loose test so that a decision falls within a few pairs.
        let sprt = Sprt {
            elo0: -1000.0,
            elo1: 1000.0,
            alpha: 0.4,
            beta: 0.4,
            min_pairs: 1,
        };
        let path = temp_path("sprt");
        let full = run_match(&cfg(1, Some(sprt), Some(path.clone())), &a, &b, None).unwrap();
        assert!(full
            .sprt
            .is_some_and(|s| s.decision != SprtDecision::Continue));
        assert!(full.pairs.len() < 6, "test needs an early stop");
        // Journal everything that was played, then resume: replay alone decides.
        let resumed = run_match(&cfg(2, Some(sprt), Some(path.clone())), &a, &b, None).unwrap();
        assert_eq!(resumed.resumed_pairs, resumed.pairs.len());
        assert_same_match(&full, &resumed);
        std::fs::remove_file(&path).unwrap();
    }
}
