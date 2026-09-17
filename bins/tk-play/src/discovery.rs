//! Discovers which opponents are actually available on disk, so the web UI
//! (`tk-play serve`) never offers something that would fail to load.
//!
//! Scans a fixed layout, no configuration beyond the repository root:
//! `experiments/nets/<ruleset>/*.onnx` (Gumbel AlphaZero networks),
//! `experiments/nets/<ruleset>/*.safetensors` (NNUE weights),
//! `experiments/tablebases/<ruleset>/` (endgame tablebases: existence and
//! non-emptiness is all this binary checks, the layer file format itself is
//! `tk-tablebase`'s concern) and `data/books/*.tkb` (opening books, not
//! ruleset-specific: a book built for a different rule set simply never
//! matches any position it is asked about, same as `tk-engine`'s own
//! `BookFile`). Opening books get one extra check the other file kinds do
//! not need, see [`list_books`]: `data/books/` is exactly the kind of
//! directory where a diagnostic probe or a superseded rebuild ends up sitting
//! right next to the file that is actually meant to be offered, and nothing
//! about a `.tkb` extension tells the two apart.

use std::path::Path;
use std::time::SystemTime;

/// One rule set's discovered opponent files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RulesetFiles {
    /// File stems (no directory, no extension) of `.onnx` networks under
    /// `experiments/nets/<ruleset>/`, sorted for a stable menu order.
    pub nets: Vec<String>,
    /// File stems of `.safetensors` NNUE weights under the same directory.
    pub nnue: Vec<String>,
    /// Whether `experiments/tablebases/<ruleset>/` exists and contains at
    /// least one entry.
    pub has_tablebase: bool,
}

/// Everything discovered on disk at startup.
#[derive(Debug, Clone, Default)]
pub struct Discovery {
    /// One entry per name in [`tk_core::RULESET_NAMES`], in that order.
    pub rulesets: Vec<(String, RulesetFiles)>,
    /// File stems of `.tkb` opening books under `data/books/`.
    pub books: Vec<String>,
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

/// Scans `root` (normally the current directory `tk-play serve` was
/// launched from, the repository root) for every opponent file the web UI
/// can offer.
#[must_use]
pub fn discover(root: &Path) -> Discovery {
    let mut rulesets = Vec::with_capacity(tk_core::RULESET_NAMES.len());
    for &name in tk_core::RULESET_NAMES {
        let net_dir = root.join("experiments").join("nets").join(name);
        let tb_dir = root.join("experiments").join("tablebases").join(name);
        let files = RulesetFiles {
            nets: list_with_ext(&net_dir, "onnx"),
            nnue: list_with_ext(&net_dir, "safetensors"),
            has_tablebase: dir_has_entries(&tb_dir),
        };
        rulesets.push((name.to_string(), files));
    }
    let books = list_books(&root.join("data").join("books"));
    Discovery { rulesets, books }
}

/// Path to a discovered `.onnx` network for `ruleset`.
#[must_use]
pub fn net_path(root: &Path, ruleset: &str, stem: &str) -> std::path::PathBuf {
    root.join("experiments")
        .join("nets")
        .join(ruleset)
        .join(format!("{stem}.onnx"))
}

/// Path to a discovered `.safetensors` NNUE file for `ruleset`.
#[must_use]
pub fn nnue_path(root: &Path, ruleset: &str, stem: &str) -> std::path::PathBuf {
    root.join("experiments")
        .join("nets")
        .join(ruleset)
        .join(format!("{stem}.safetensors"))
}

/// Path to `ruleset`'s tablebase directory.
#[must_use]
pub fn tablebase_dir(root: &Path, ruleset: &str) -> std::path::PathBuf {
    root.join("experiments").join("tablebases").join(ruleset)
}

/// Path to a discovered `.tkb` opening book.
#[must_use]
pub fn book_path(root: &Path, stem: &str) -> std::path::PathBuf {
    root.join("data").join("books").join(format!("{stem}.tkb"))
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
        touch(&dir.join("experiments/nets/kazakh/az-gen7.onnx"));
        touch(&dir.join("experiments/nets/kazakh/nnue-v3.safetensors"));
        touch(&dir.join("experiments/nets/kazakh/notes.txt"));
        write_test_book(
            &dir.join("data/books/kazakh-book.tkb"),
            5,
            3,
            Duration::ZERO,
        );
        std::fs::create_dir_all(dir.join("experiments/tablebases/bestemshi/0")).unwrap();
        touch(&dir.join("experiments/tablebases/bestemshi/0/0.tbz"));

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
}
