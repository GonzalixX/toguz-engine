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
//! `BookFile`).

use std::path::Path;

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
    let books = list_with_ext(&root.join("data").join("books"), "tkb");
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

    fn touch(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"").unwrap();
    }

    #[test]
    fn discovers_only_files_that_exist() {
        let dir =
            std::env::temp_dir().join(format!("tk-play-discovery-{}-{}", std::process::id(), "a"));
        let _ = std::fs::remove_dir_all(&dir);
        touch(&dir.join("experiments/nets/kazakh/az-gen7.onnx"));
        touch(&dir.join("experiments/nets/kazakh/nnue-v3.safetensors"));
        touch(&dir.join("experiments/nets/kazakh/notes.txt"));
        touch(&dir.join("data/books/kazakh-book.tkb"));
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
}
