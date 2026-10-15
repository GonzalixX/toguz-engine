//! Discovers which opponents are actually available on disk, so the web UI
//! (`tk-play serve`) never offers something that would fail to load.
//!
//! Scans a fixed layout, no configuration beyond the repository root:
//! `data/nets/<ruleset>/*.safetensors` (both Gumbel AlphaZero networks and
//! NNUE weights live here since roadmap item 2.1 retired ONNX Runtime; see
//! [`discover`]'s own doc comment for how the two are told apart),
//! `data/tablebases/<ruleset>/` (endgame tablebases: existence and
//! non-emptiness is all this binary checks, the layer file format itself is
//! `tk-tablebase`'s concern) and `data/books/*.tkb` (opening books, not
//! ruleset-specific: a book built for a different rule set simply never
//! matches any position it is asked about, same as `tk-engine`'s own
//! `BookFile`). Opening books get one extra check the other file kinds do
//! not need, see [`list_books`]: `data/books/` is exactly the kind of
//! directory where a diagnostic probe or a superseded rebuild ends up sitting
//! right next to the file that is actually meant to be offered, and nothing
//! about a `.tkb` extension tells the two apart.

use std::io::Read;
use std::path::Path;
use std::time::SystemTime;

/// The name `tk-play` writes into a `.tkn`'s `White`/`Black` header for the
/// human player (`serve` and `play` alike).
pub const HUMAN_NAME: &str = "Player";

/// One rule set's discovered opponent files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RulesetFiles {
    /// File stems (no directory, no extension) of Gumbel AlphaZero
    /// `.safetensors` networks under `data/nets/<ruleset>/`, sorted for a
    /// stable menu order.
    pub nets: Vec<String>,
    /// File stems of `.safetensors` NNUE weights under the same directory.
    pub nnue: Vec<String>,
    /// Whether `data/tablebases/<ruleset>/` exists and contains at
    /// least one entry.
    pub has_tablebase: bool,
}

/// One `.tkn` file under `data/games/tk-play/` (the folder `tk-play` saves into) that actually parses
/// as a game ([`tk_core::Game::from_tkn`]) and can be offered to
/// [`crate::session::Session::resume_game`]: its file stem plus the ruleset
/// its own `[Ruleset ...]` header declares, so the web page can offer the
/// right level/file/book menus for it without parsing the file itself (that
/// stays `tk-play`'s own job, done once here at startup).
///
/// Listed regardless of whether the saved game is still resumable in the
/// stronger sense of not being terminal by the rules of the game itself: a
/// game this interface adjudicated (a timeout, a resignation) is exactly the
/// case resuming exists for, so it is offered here and only rejected at
/// resume time if the position turns out to already be terminal by the rule
/// engine ([`crate::session::Session::resume_game`]'s own doc comment).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResumableGame {
    /// File stem (no directory, no extension).
    pub stem: String,
    /// Canonical ruleset name ([`tk_core::RULESET_NAMES`]).
    pub ruleset: String,
    /// What can be recovered about this saved game's own external-session
    /// metadata, for the resume form to propose before the human player submits
    /// anything (`docs/history/fase-7.md`'s task for this file). See
    /// [`ExternalHint`].
    pub external_hint: ExternalHint,
}

/// What [`list_resumable_games`] can recover about a saved game's own
/// external-session metadata ([`crate::session_meta::SessionMeta`]) without
/// resuming it: its companion `.session.json` file, if
/// [`crate::session::Session::save_external`] ever wrote one for this stem,
/// or a best-effort guess from the `.tkn`'s own ordinary `White`/`Black`
/// headers otherwise.
///
/// Deliberately its own type rather than a reuse of
/// [`crate::session_meta::SessionMeta`]: this module does not depend on
/// `session` (see [`ruleset_name_of`]'s own doc comment for why), and what
/// this needs -- three optional strings/a colour, plus whether they are the
/// real thing -- is trivial enough not to share.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ExternalHint {
    /// `true` when `rival`/`platform`/`human_color` were read from this
    /// game's own companion `.session.json` file: exactly what the session
    /// actually was, safe to preselect the resume form's own mode with.
    ///
    /// `false` means there was no companion file -- a `.tkn` archived before
    /// it existed, the human player's own real archived external session among them, or
    /// simply never an external session in the first place -- so `platform`
    /// and `human_color` are always `None` here (neither is guessable from
    /// anything an ordinary `.tkn` records) and `rival`, if set at all, is
    /// only a guess.
    pub recorded: bool,
    /// The external rival's name: the real one when `recorded`, otherwise a
    /// guess from `White`/`Black` (whichever header is not the human
    /// player's own name, [`HUMAN_NAME`] -- the name
    /// [`crate::session::Session::new_game`] writes for the human player in
    /// either mode). `None` when even that guess is not possible (e.g.
    /// neither header names the human player).
    pub rival: Option<String>,
    /// The platform description. Only ever `Some` when `recorded`.
    pub platform: Option<String>,
    /// The colour the human player plays in the real, external game. Only ever `Some`
    /// when `recorded`.
    pub human_color: Option<tk_core::Color>,
}

/// Recovers `game`'s own [`ExternalHint`]: `stem`'s own companion file under
/// `manual_dir` (`data/games/tk-play/`) if there is one, otherwise a
/// guess from `game`'s ordinary `White`/`Black` headers.
#[must_use]
fn external_hint(manual_dir: &Path, stem: &str, game: &tk_core::Game) -> ExternalHint {
    if let Some(meta) = crate::session_meta::read(manual_dir, stem) {
        return ExternalHint {
            recorded: true,
            rival: Some(meta.rival),
            platform: Some(meta.platform),
            human_color: Some(meta.human_color),
        };
    }

    // No companion file: the only thing left to try is guessing the rival's
    // own name from the ordinary `White`/`Black` headers every `.tkn`
    // already has -- exactly the human player's own real archived external session,
    // saved before this companion file existed.
    let guessed_rival = match (game.header("White"), game.header("Black")) {
        (Some(human), Some(other)) if human == HUMAN_NAME => Some(other.to_string()),
        (Some(other), Some(human)) if human == HUMAN_NAME => Some(other.to_string()),
        _ => None,
    };
    ExternalHint {
        recorded: false,
        rival: guessed_rival,
        platform: None,
        human_color: None,
    }
}

/// Everything discovered on disk at startup.
#[derive(Debug, Clone, Default)]
pub(crate) struct Discovery {
    /// One entry per name in [`tk_core::RULESET_NAMES`], in that order.
    pub rulesets: Vec<(String, RulesetFiles)>,
    /// File stems of `.tkb` opening books under `data/books/`.
    pub books: Vec<String>,
    /// Saved games under `data/games/tk-play/` that can be resumed,
    /// sorted by stem for a stable menu order.
    pub resumable_games: Vec<ResumableGame>,
}

impl Discovery {
    /// The discovered files for `ruleset`, if it is a known name.
    #[must_use]
    pub fn for_ruleset(&self, ruleset: &str) -> Option<&RulesetFiles> {
        self.rulesets
            .iter()
            .find(|(name, _)| name == ruleset)
            .map(|(_, files)| files)
    }
}

/// Lists the file stems with extension `ext` directly inside `dir` (no
/// recursion). An unreadable or missing `dir` yields an empty list, not an
/// error: a directory that has not been created yet (e.g. no tablebase ever
/// generated for this rule set) is the common case, not a fault.
fn list_with_ext(dir: &Path, ext: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some(ext) {
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                out.push(stem.to_string());
            }
        }
    }
    out.sort();
    out
}

/// Whether `dir` exists and has at least one directory entry.
fn dir_has_entries(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|mut it| it.next().is_some())
}

/// Which architecture a `.safetensors` file's own header identifies it as
/// -- see [`classify_safetensors`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NetKind {
    /// Header names a `policy_head.weight` tensor: `tk_net`'s
    /// `PolicyValueMarginNet` state dict (a Gumbel AlphaZero network).
    AlphaZero,
    /// Header names an `fc1.weight` tensor: `tk_nnue`'s quantized MLP state
    /// dict (NNUE weights).
    Nnue,
}

/// Largest `.safetensors` header this reads before giving up on a file: real
/// headers here (tensor names, shapes, dtypes -- no data) are a few KiB, so
/// 1 MiB is generous headroom against a corrupt or unrelated file whose
/// first eight bytes happen to decode as a huge length, without ever trying
/// to load an unbounded amount of "header" into memory.
const MAX_SAFETENSORS_HEADER: u64 = 1024 * 1024;

/// Classifies `path` as [`NetKind::AlphaZero`] or [`NetKind::Nnue`] by
/// reading its own `.safetensors` header (the little-endian `u64` header
/// length at offset 0, then that many bytes of JSON tensor metadata), not by
/// its filename -- see [`discover`]'s doc comment for why. Returns `None`
/// for a file that cannot be read, whose declared header length is `0` or
/// exceeds [`MAX_SAFETENSORS_HEADER`], is not valid UTF-8, or whose header
/// names neither a `policy_head.weight` nor an `fc1.weight` tensor.
fn classify_safetensors(path: &Path) -> Option<NetKind> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut len_bytes = [0u8; 8];
    file.read_exact(&mut len_bytes).ok()?;
    let header_len = u64::from_le_bytes(len_bytes);
    if header_len == 0 || header_len > MAX_SAFETENSORS_HEADER {
        return None;
    }
    let mut header_bytes = vec![0u8; header_len as usize];
    file.read_exact(&mut header_bytes).ok()?;
    let header = std::str::from_utf8(&header_bytes).ok()?;
    if header.contains("\"policy_head.weight\"") {
        Some(NetKind::AlphaZero)
    } else if header.contains("\"fc1.weight\"") {
        Some(NetKind::Nnue)
    } else {
        None
    }
}

/// One `.tkb` file in `dir` that actually parsed as a book, with what its own
/// header declares plus its last-modified time. Only ever built by
/// [`list_books`], to decide which candidates supersede which.
struct BookCandidate {
    stem: String,
    ruleset: tk_book::RulesetTag,
    max_ply: u32,
    entry_count: u64,
    modified: SystemTime,
}

/// Lists the file stems of opening books under `dir` that are actually fit
/// to offer -- not just anything with a `.tkb` extension, unlike
/// [`list_with_ext`]: an opening book directory is where a one-off diagnostic
/// probe or an already-superseded rebuild is most likely to be left lying
/// around next to the file that should actually be played with, and by
/// design this function never learns any specific file's name to tell those
/// apart (a name-based exclusion list goes stale the moment someone builds
/// another book). Instead, it trusts only what a book's own header declares
/// about itself, plus the filesystem's own last-modified time:
///
/// - the file must actually parse as a book ([`tk_book::read_book`], which
///   also checks its own CRC-32): an unreadable or corrupt file is excluded,
///   the same treatment [`list_with_ext`] gives an unreadable directory;
/// - `header.max_ply` must be at least `1`: a book whose deepest recorded
///   ply is the root position itself never had more than one position to
///   answer for, i.e. it is a diagnostic probe (this repository's own
///   `sanity-fast.tkb`/`sanity-slow.tkb` are exactly this), not something
///   built to actually guide play;
/// - among the survivors, files that declare the very same shape --
///   identical ruleset, `max_ply` and `entry_count` -- are treated as
///   repeated writes of the very same build recipe (this is exactly what
///   happened when a scoring bug in the agent used to build a book was
///   fixed and the book was rebuilt with the same parameters otherwise): of
///   each such group, only the most recently modified file is kept, the
///   rest are superseded. Ties (down to the same second, on some
///   filesystems) fall back to the alphabetically later stem, only so the
///   choice is deterministic, not because that ordering means anything.
///
/// This is not a complete classifier: a rebuild that used different
/// parameters has no self-declared trace of being broken or stale, so a book
/// built once, never touched again and never superseded by same-shape file
/// stays offered forever regardless of whether it still reflects the
/// agent/config it was built with. See this repository's own experiment log
/// for a case that criterion could not catch on its own.
#[must_use]
fn list_books(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut candidates: Vec<BookCandidate> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("tkb") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok((header, _entries)) = tk_book::read_book(&path) else {
            continue;
        };
        if header.max_ply < 1 {
            continue;
        }
        let Ok(modified) = entry.metadata().and_then(|m| m.modified()) else {
            continue;
        };
        candidates.push(BookCandidate {
            stem: stem.to_string(),
            ruleset: header.ruleset,
            max_ply: header.max_ply,
            entry_count: header.entry_count,
            modified,
        });
    }

    let mut kept: Vec<String> = Vec::new();
    for (i, candidate) in candidates.iter().enumerate() {
        let same_shape = |other: &BookCandidate| {
            other.ruleset == candidate.ruleset
                && other.max_ply == candidate.max_ply
                && other.entry_count == candidate.entry_count
        };
        let superseded = candidates.iter().enumerate().any(|(j, other)| {
            i != j
                && same_shape(other)
                && (other.modified, &other.stem) > (candidate.modified, &candidate.stem)
        });
        if !superseded {
            kept.push(candidate.stem.clone());
        }
    }
    kept.sort();
    kept
}

/// The canonical [`tk_core::RULESET_NAMES`] entry matching `rs`, if any
/// (mirrors `crate::session`'s own private `ruleset_name`, but this module
/// does not depend on `session` and the two names are trivial enough not to
/// share).
#[must_use]
fn ruleset_name_of(rs: &tk_core::Ruleset) -> Option<String> {
    tk_core::RULESET_NAMES
        .iter()
        .find(|&&name| tk_core::Ruleset::by_name(name).as_ref() == Some(rs))
        .map(|s| (*s).to_string())
}

/// Lists the [`ResumableGame`]s under `dir`: every `.tkn` file that actually
/// parses as a game. An unreadable file, one that fails to parse, or one
/// whose ruleset is somehow not among [`tk_core::RULESET_NAMES`] (should not
/// happen: [`tk_core::Game::from_tkn`] itself rejects an unknown `Ruleset`
/// header) is silently skipped, the same treatment [`list_with_ext`] gives an
/// unreadable directory.
#[must_use]
pub(crate) fn list_resumable_games(dir: &Path) -> Vec<ResumableGame> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("tkn") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(game) = tk_core::Game::from_tkn(&text) else {
            continue;
        };
        let Some(ruleset) = ruleset_name_of(game.ruleset()) else {
            continue;
        };
        out.push(ResumableGame {
            stem: stem.to_string(),
            ruleset,
            external_hint: external_hint(dir, stem, &game),
        });
    }
    out.sort_by(|a, b| a.stem.cmp(&b.stem));
    out
}

/// Scans `root` (normally the current directory `tk-play serve` was
/// launched from, the repository root) for every opponent file the web UI
/// can offer.
///
/// Since roadmap item 2.1 retired ONNX Runtime, Gumbel AlphaZero networks
/// and NNUE weights both live under `data/nets/<ruleset>/*.safetensors`, so
/// this cannot tell the two apart by extension any more: it reads each
/// file's own header (`classify_safetensors`) and sorts it into `nets` or
/// `nnue` by which tensor name that header declares (`policy_head.weight`
/// vs. `fc1.weight`) -- what the file actually is, not what it happens to be
/// named. A `.safetensors` file whose header names neither is silently
/// omitted from both lists rather than guessed at.
#[must_use]
pub(crate) fn discover(root: &Path) -> Discovery {
    let mut rulesets = Vec::with_capacity(tk_core::RULESET_NAMES.len());
    for &name in tk_core::RULESET_NAMES {
        let net_dir = root.join("data").join("nets").join(name);
        let tb_dir = root.join("data").join("tablebases").join(name);
        let mut nets = Vec::new();
        let mut nnue = Vec::new();
        for stem in list_with_ext(&net_dir, "safetensors") {
            let path = net_dir.join(format!("{stem}.safetensors"));
            match classify_safetensors(&path) {
                Some(NetKind::AlphaZero) => nets.push(stem),
                Some(NetKind::Nnue) => nnue.push(stem),
                None => {}
            }
        }
        let files = RulesetFiles {
            nets,
            nnue,
            has_tablebase: dir_has_entries(&tb_dir),
        };
        rulesets.push((name.to_string(), files));
    }
    let books = list_books(&root.join("data").join("books"));
    let resumable_games = list_resumable_games(&saved_games_dir(root));
    Discovery {
        rulesets,
        books,
        resumable_games,
    }
}

/// Path to a discovered `.safetensors` AlphaZero network for `ruleset`.
#[must_use]
pub(crate) fn net_path(root: &Path, ruleset: &str, stem: &str) -> std::path::PathBuf {
    root.join("data")
        .join("nets")
        .join(ruleset)
        .join(format!("{stem}.safetensors"))
}

/// Path to a discovered `.safetensors` NNUE file for `ruleset`.
#[must_use]
pub(crate) fn nnue_path(root: &Path, ruleset: &str, stem: &str) -> std::path::PathBuf {
    root.join("data")
        .join("nets")
        .join(ruleset)
        .join(format!("{stem}.safetensors"))
}

/// Path to `ruleset`'s tablebase directory.
#[must_use]
pub(crate) fn tablebase_dir(root: &Path, ruleset: &str) -> std::path::PathBuf {
    root.join("data").join("tablebases").join(ruleset)
}

/// Path to a discovered `.tkb` opening book.
#[must_use]
pub(crate) fn book_path(root: &Path, stem: &str) -> std::path::PathBuf {
    root.join("data").join("books").join(format!("{stem}.tkb"))
}

/// The folder every game `tk-play serve` saves goes into, and the one
/// "Resume" lists: `data/games/tk-play/` (under `data/`, which holds whatever
/// a binary reads or writes, and which git ignores).
#[must_use]
pub(crate) fn saved_games_dir(root: &Path) -> std::path::PathBuf {
    root.join("data").join("games").join("tk-play")
}

/// Path to a resumable saved game under [`saved_games_dir`].
#[must_use]
pub(crate) fn saved_game_path(root: &Path, stem: &str) -> std::path::PathBuf {
    saved_games_dir(root).join(format!("{stem}.tkn"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tk_core::Move;

    fn touch(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"").unwrap();
    }

    /// Writes a `.safetensors` file at `path` whose header names
    /// `tensor_name` -- `discover` classifies a `.safetensors` file by this
    /// header, not by its name or its mere existence (an empty `touch`ed
    /// file has no header at all and is silently omitted).
    fn write_safetensors_header(path: &Path, tensor_name: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let header = format!(
            "{{\"{tensor_name}\":{{\"dtype\":\"F32\",\"shape\":[1],\"data_offsets\":[0,4]}}}}"
        );
        let mut bytes = (header.len() as u64).to_le_bytes().to_vec();
        bytes.extend_from_slice(header.as_bytes());
        std::fs::write(path, bytes).unwrap();
    }

    /// Writes a real, parseable book file at `path` with `entry_count`
    /// distinct-key entries and `max_ply` in its header, then backdates its
    /// last-modified time by `age` (relative to "now") so tests can control
    /// which of several candidates is the most recent without depending on
    /// real wall-clock gaps between writes.
    fn write_test_book(path: &Path, max_ply: u32, entry_count: u64, age: Duration) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let entries: Vec<tk_book::Entry> = (0..entry_count)
            .map(|i| tk_book::Entry {
                key: i,
                mv: Move::new(0),
                weight: 0,
            })
            .collect();
        tk_book::write_book(path, tk_book::RulesetTag::Kazakh, max_ply, &entries).unwrap();
        let modified = SystemTime::now() - age;
        std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(modified)
            .unwrap();
    }

    #[test]
    fn discovers_only_files_that_exist() {
        let dir =
            std::env::temp_dir().join(format!("tk-play-discovery-{}-{}", std::process::id(), "a"));
        let _ = std::fs::remove_dir_all(&dir);
        write_safetensors_header(
            &dir.join("data/nets/kazakh/az-gen7.safetensors"),
            "policy_head.weight",
        );
        write_safetensors_header(
            &dir.join("data/nets/kazakh/nnue-v3.safetensors"),
            "fc1.weight",
        );
        touch(&dir.join("data/nets/kazakh/notes.txt"));
        write_test_book(
            &dir.join("data/books/kazakh-book.tkb"),
            5,
            3,
            Duration::ZERO,
        );
        std::fs::create_dir_all(dir.join("data/tablebases/bestemshi/0")).unwrap();
        touch(&dir.join("data/tablebases/bestemshi/0/0.tbz"));

        let d = discover(&dir);
        let kazakh = d.for_ruleset("kazakh").expect("kazakh is a known ruleset");
        assert_eq!(kazakh.nets, vec!["az-gen7".to_string()]);
        assert_eq!(kazakh.nnue, vec!["nnue-v3".to_string()]);
        assert!(
            !kazakh.has_tablebase,
            "no tablebase dir was created for kazakh"
        );

        let bestemshi = d.for_ruleset("bestemshi").unwrap();
        assert!(bestemshi.nets.is_empty());
        assert!(bestemshi.has_tablebase);

        let kyrgyz = d.for_ruleset("kyrgyz").unwrap();
        assert!(
            kyrgyz.nets.is_empty() && kyrgyz.nnue.is_empty() && !kyrgyz.has_tablebase,
            "nothing was created for kyrgyz"
        );

        assert_eq!(d.books, vec!["kazakh-book".to_string()]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn classifies_by_header_not_by_filename() {
        let dir = std::env::temp_dir().join(format!(
            "tk-play-discovery-{}-{}",
            std::process::id(),
            "header-not-name"
        ));
        let _ = std::fs::remove_dir_all(&dir);
        // Named like an NNUE file, but its header declares a
        // `policy_head.weight` tensor: it must land in `nets`, not `nnue`.
        write_safetensors_header(
            &dir.join("data/nets/kazakh/nnue-x.safetensors"),
            "policy_head.weight",
        );

        let d = discover(&dir);
        let kazakh = d.for_ruleset("kazakh").unwrap();
        assert_eq!(kazakh.nets, vec!["nnue-x".to_string()]);
        assert!(kazakh.nnue.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn omits_a_safetensors_file_with_an_unrecognised_header() {
        let dir = std::env::temp_dir().join(format!(
            "tk-play-discovery-{}-{}",
            std::process::id(),
            "unrecognised-header"
        ));
        let _ = std::fs::remove_dir_all(&dir);
        write_safetensors_header(
            &dir.join("data/nets/kazakh/mystery.safetensors"),
            "some_other_tensor.weight",
        );

        let d = discover(&dir);
        let kazakh = d.for_ruleset("kazakh").unwrap();
        assert!(kazakh.nets.is_empty());
        assert!(kazakh.nnue.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_ruleset_is_not_discovered() {
        let d = discover(&std::env::temp_dir());
        assert!(d.for_ruleset("not-a-ruleset").is_none());
    }

    #[test]
    fn a_root_only_probe_book_is_not_offered() {
        let dir = std::env::temp_dir().join(format!(
            "tk-play-discovery-probe-{}-{}",
            std::process::id(),
            line!()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        // `max_ply == 0`: every entry is for the root position itself, same
        // shape as this repository's own `sanity-fast.tkb`/`sanity-slow.tkb`.
        write_test_book(
            &dir.join("data/books/sanity-fast.tkb"),
            0,
            9,
            Duration::ZERO,
        );
        write_test_book(&dir.join("data/books/real-book.tkb"), 3, 40, Duration::ZERO);

        let books = list_books(&dir.join("data/books"));
        assert_eq!(books, vec!["real-book".to_string()]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unparseable_tkb_file_is_not_offered() {
        let dir = std::env::temp_dir().join(format!(
            "tk-play-discovery-corrupt-{}-{}",
            std::process::id(),
            line!()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        touch(&dir.join("data/books/empty.tkb"));

        let books = list_books(&dir.join("data/books"));
        assert!(books.is_empty(), "{books:?}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_same_shape_rebuild_supersedes_the_older_one() {
        let dir = std::env::temp_dir().join(format!(
            "tk-play-discovery-rebuild-{}-{}",
            std::process::id(),
            line!()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        // Same ruleset/max_ply/entry_count as `az-gen7-book`, just built
        // later: exactly what happened when a scoring bug in the agent used
        // to build a book was fixed and the book rebuilt unchanged
        // otherwise.
        write_test_book(
            &dir.join("data/books/az-gen7-book.tkb"),
            5,
            30,
            Duration::from_secs(3600),
        );
        write_test_book(
            &dir.join("data/books/az-gen7-book-fixed.tkb"),
            5,
            30,
            Duration::ZERO,
        );

        let books = list_books(&dir.join("data/books"));
        assert_eq!(books, vec!["az-gen7-book-fixed".to_string()]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn books_with_a_different_shape_are_offered_independently() {
        let dir = std::env::temp_dir().join(format!(
            "tk-play-discovery-independent-{}-{}",
            std::process::id(),
            line!()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        write_test_book(&dir.join("data/books/shallow.tkb"), 3, 30, Duration::ZERO);
        write_test_book(
            &dir.join("data/books/deep.tkb"),
            7,
            9840,
            Duration::from_secs(3600),
        );

        let mut books = list_books(&dir.join("data/books"));
        books.sort();
        assert_eq!(books, vec!["deep".to_string(), "shallow".to_string()]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A minimal, valid `.tkn` text for `Ruleset::kazakh()` with one move
    /// played, headers filled the same way `crate::session` always does.
    fn sample_tkn() -> String {
        let mut game = tk_core::Game::new(tk_core::Ruleset::kazakh());
        game.set_header("Event", "test");
        game.set_header("White", HUMAN_NAME);
        game.set_header("Black", "rival");
        let m = game.position().legal_move_list(game.ruleset())[0];
        game.play(m).unwrap();
        game.to_tkn(&tk_core::TknWriteOptions::default()).unwrap()
    }

    #[test]
    fn discovers_a_resumable_game_with_its_ruleset() {
        let dir = std::env::temp_dir().join(format!(
            "tk-play-discovery-resumable-{}-{}",
            std::process::id(),
            line!()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let manual = dir.join("data/games/tk-play");
        std::fs::create_dir_all(&manual).unwrap();
        std::fs::write(manual.join("my-game.tkn"), sample_tkn()).unwrap();

        let d = discover(&dir);
        assert_eq!(
            d.resumable_games,
            vec![ResumableGame {
                stem: "my-game".to_string(),
                ruleset: "kazakh".to_string(),
                // No dedicated headers here, so only the `Black` name is
                // recoverable as a guessed rival (`White` is the literal
                // `HUMAN_NAME` `sample_tkn` always writes).
                external_hint: ExternalHint {
                    recorded: false,
                    rival: Some("rival".to_string()),
                    platform: None,
                    human_color: None,
                },
            }]
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A session with a companion `.session.json` file ([`Session::
    /// save_external`]-style, see `crate::session_meta`) is recovered in
    /// full: `recorded` is `true` and every field of the hint matches
    /// exactly what was written, without needing anything special in the
    /// `.tkn` itself.
    #[test]
    fn discovers_a_resumable_game_with_a_recorded_external_hint() {
        let dir = std::env::temp_dir().join(format!(
            "tk-play-discovery-resumable-external-{}-{}",
            std::process::id(),
            line!()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let manual = dir.join("data/games/tk-play");
        std::fs::create_dir_all(&manual).unwrap();

        let mut game = tk_core::Game::new(tk_core::Ruleset::kazakh());
        game.set_header("Event", "test");
        game.set_header("White", "hard bot");
        game.set_header("Black", HUMAN_NAME);
        let tkn = game.to_tkn(&tk_core::TknWriteOptions::default()).unwrap();
        std::fs::write(manual.join("ext-game.tkn"), tkn).unwrap();
        crate::session_meta::write(
            &manual,
            "ext-game",
            &crate::session_meta::SessionMeta {
                rival: "hard bot".to_string(),
                platform: "app Togyz Qumalaq".to_string(),
                human_color: tk_core::Color::Black,
            },
        )
        .unwrap();

        let d = discover(&dir);
        assert_eq!(
            d.resumable_games,
            vec![ResumableGame {
                stem: "ext-game".to_string(),
                ruleset: "kazakh".to_string(),
                external_hint: ExternalHint {
                    recorded: true,
                    rival: Some("hard bot".to_string()),
                    platform: Some("app Togyz Qumalaq".to_string()),
                    human_color: Some(tk_core::Color::Black),
                },
            }]
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unparseable_tkn_file_is_not_offered_as_resumable() {
        let dir = std::env::temp_dir().join(format!(
            "tk-play-discovery-resumable-corrupt-{}-{}",
            std::process::id(),
            line!()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let manual = dir.join("data/games/tk-play");
        std::fs::create_dir_all(&manual).unwrap();
        std::fs::write(manual.join("broken.tkn"), b"not a game").unwrap();

        let games = list_resumable_games(&manual);
        assert!(games.is_empty(), "{games:?}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saved_game_path_builds_the_expected_location() {
        assert_eq!(
            saved_game_path(Path::new("/root"), "my-game"),
            Path::new("/root/data/games/tk-play/my-game.tkn")
        );
    }
}
