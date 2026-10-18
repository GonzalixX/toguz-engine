//! `book patch`: rewrites the chosen move of selected book positions from a
//! corrections file (JSON lines), leaving every other position untouched.

use std::path::{Path, PathBuf};

use tk_book::{write_book, Book, Entry};
use tk_core::{Position, Ruleset};

/// One line of the corrections file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Correction {
    /// Line from the initial position, in the two-digit notation.
    pub moves: Vec<String>,
    /// Move to play at the end of that line.
    pub mv: String,
    /// Its new weight (clamped to the `i16` range when applied).
    pub weight: i64,
}

/// What a patch did (or would do).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Summary {
    /// Corrections applied.
    pub corrections: usize,
    /// Existing entries whose weight changed.
    pub changed: usize,
    /// Entries added.
    pub added: usize,
    /// One human-readable line per entry touched.
    pub log: Vec<String>,
}

/// Minimal parser for the corrections' JSON subset: one flat object with the
/// keys `moves` (array of strings), `move` (string) and `weight` (integer).
struct Cursor<'a> {
    s: &'a [u8],
    i: usize,
}

impl Cursor<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) -> Result<(), String> {
        self.ws();
        if self.s.get(self.i) == Some(&c) {
            self.i += 1;
            Ok(())
        } else {
            Err(format!("expected '{}' at column {}", c as char, self.i + 1))
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.ws();
        self.s.get(self.i).copied()
    }
    fn string(&mut self) -> Result<String, String> {
        self.eat(b'"')?;
        let start = self.i;
        while self.i < self.s.len() && self.s[self.i] != b'"' {
            if self.s[self.i] == b'\\' {
                return Err("escape sequences are not supported".to_string());
            }
            self.i += 1;
        }
        if self.i >= self.s.len() {
            return Err("unterminated string".to_string());
        }
        let text = String::from_utf8_lossy(&self.s[start..self.i]).into_owned();
        self.i += 1;
        Ok(text)
    }
    fn int(&mut self) -> Result<i64, String> {
        self.ws();
        let start = self.i;
        if self.s.get(self.i) == Some(&b'-') {
            self.i += 1;
        }
        while self.i < self.s.len() && self.s[self.i].is_ascii_digit() {
            self.i += 1;
        }
        std::str::from_utf8(&self.s[start..self.i])
            .ok()
            .and_then(|t| t.parse().ok())
            .ok_or_else(|| format!("expected an integer at column {}", start + 1))
    }
}

/// Parses one line of the corrections file.
///
/// # Errors
///
/// A description of what is malformed or missing.
pub fn parse_correction(line: &str) -> Result<Correction, String> {
    let mut c = Cursor {
        s: line.as_bytes(),
        i: 0,
    };
    let (mut moves, mut mv, mut weight) = (None, None, None);
    c.eat(b'{')?;
    loop {
        let key = c.string()?;
        c.eat(b':')?;
        match key.as_str() {
            "moves" => {
                c.eat(b'[')?;
                let mut v = Vec::new();
                if c.peek() == Some(b']') {
                    c.i += 1;
                } else {
                    loop {
                        v.push(c.string()?);
                        if c.peek() == Some(b',') {
                            c.i += 1;
                        } else {
                            c.eat(b']')?;
                            break;
                        }
                    }
                }
                moves = Some(v);
            }
            "move" => mv = Some(c.string()?),
            "weight" => weight = Some(c.int()?),
            other => return Err(format!("unknown key {other:?}")),
        }
        if c.peek() == Some(b',') {
            c.i += 1;
        } else {
            c.eat(b'}')?;
            break;
        }
    }
    Ok(Correction {
        moves: moves.ok_or("missing \"moves\"")?,
        mv: mv.ok_or("missing \"move\"")?,
        weight: weight.ok_or("missing \"weight\"")?,
    })
}

/// Applies the corrections in `text` (JSON lines; blank lines skipped) to the
/// entries of `book`, returning the new entries and a summary.
///
/// # Errors
///
/// A message naming the offending line of `text`.
pub fn apply(book: &Book, rs: &Ruleset, text: &str) -> Result<(Vec<Entry>, Summary), String> {
    let mut entries: Vec<Entry> = book.entries().to_vec();
    let mut summary = Summary::default();
    for (n, line) in text.lines().enumerate() {
        let n = n + 1;
        if line.trim().is_empty() {
            continue;
        }
        let err = |m: String| format!("line {n}: {m}");
        let corr = parse_correction(line).map_err(&err)?;
        let mut pos = Position::initial(rs);
        for (i, text) in corr.moves.iter().enumerate() {
            let m = pos
                .parse_move(rs, text)
                .map_err(|e| err(format!("move {} ({text:?}): {e:?}", i + 1)))?;
            if !pos.legal_move_list(rs).iter().any(|&l| l == m) {
                return Err(err(format!("move {} ({text:?}) is illegal", i + 1)));
            }
            pos.make_move(rs, m);
        }
        let key = pos.zobrist();
        if !entries.iter().any(|e| e.key == key) {
            return Err(err("the position is not in the book".to_string()));
        }
        let mv = pos
            .parse_move(rs, &corr.mv)
            .map_err(|e| err(format!("move {:?}: {e:?}", corr.mv)))?;
        if !pos.legal_move_list(rs).iter().any(|&l| l == mv) {
            return Err(err(format!("move {:?} is illegal there", corr.mv)));
        }
        let weight = i16::try_from(corr.weight.clamp(i64::from(i16::MIN), i64::from(i16::MAX)))
            .expect("clamped to i16");
        let describe = |e: &Entry| pos.move_to_notation(rs, e.mv);
        match entries.iter_mut().find(|e| e.key == key && e.mv == mv) {
            Some(e) => {
                if e.weight != weight {
                    summary.log.push(format!(
                        "line {n}: {} {} -> {weight}",
                        describe(e),
                        e.weight
                    ));
                    e.weight = weight;
                    summary.changed += 1;
                }
            }
            None => {
                let e = Entry { key, mv, weight };
                summary
                    .log
                    .push(format!("line {n}: add {} {weight}", describe(&e)));
                entries.push(e);
                summary.added += 1;
            }
        }
        // `pick` plays the highest weight, ties to the first in file order:
        // push every rival strictly below the corrected move.
        for e in entries.iter_mut().filter(|e| e.key == key && e.mv != mv) {
            if e.weight >= weight {
                let Some(lowered) = weight.checked_sub(1) else {
                    return Err(err("weight i16::MIN leaves no room to lower rivals".into()));
                };
                summary.log.push(format!(
                    "line {n}: lower {} {} -> {lowered}",
                    describe(e),
                    e.weight
                ));
                e.weight = lowered;
                summary.changed += 1;
            }
        }
        summary.corrections += 1;
    }
    Ok((entries, summary))
}

/// Runs `book patch`; exits the process with status 1 on any failure.
pub fn run_patch(book_path: &Path, corrections: &Path, out: &Path, dry_run: bool) {
    let fail = |msg: String| -> ! {
        eprintln!("{msg}");
        std::process::exit(1);
    };
    let book = Book::load(book_path)
        .unwrap_or_else(|e| fail(format!("cannot read {}: {e}", book_path.display())));
    let text = std::fs::read_to_string(corrections)
        .unwrap_or_else(|e| fail(format!("cannot read {}: {e}", corrections.display())));
    let rs = crate::book::ruleset_for_tag(book.ruleset());
    let (entries, summary) = apply(&book, &rs, &text)
        .unwrap_or_else(|e| fail(format!("{}: {e}", corrections.display())));
    for l in &summary.log {
        println!("{l}");
    }
    println!(
        "{} correction(s) applied: {} entr(ies) changed, {} added{}",
        summary.corrections,
        summary.changed,
        summary.added,
        if dry_run {
            " (dry run, nothing written)"
        } else {
            ""
        }
    );
    if dry_run {
        return;
    }
    let mut tmp = out.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    write_book(&tmp, book.ruleset(), book.max_ply(), &entries)
        .and_then(|()| {
            std::fs::rename(&tmp, out).map_err(|e| tk_book::BookError::Io(e.to_string()))
        })
        .unwrap_or_else(|e| fail(format!("cannot write {}: {e}", out.display())));
    println!("book in {}", out.display());
}

#[cfg(test)]
mod tests {
    use super::*;
    use tk_book::RulesetTag;

    /// Book with the root (moves 65 and 43) and the position after "65"
    /// (moves 98 and 87).
    fn small() -> (Ruleset, Book, [Position; 2]) {
        let rs = Ruleset::kazakh();
        let root = Position::initial(&rs);
        let mut after = root;
        let m65 = root.parse_move(&rs, "65").unwrap();
        after.make_move(&rs, m65);
        let e = |p: &Position, t: &str, w: i16| Entry {
            key: p.zobrist(),
            mv: p.parse_move(&rs, t).unwrap(),
            weight: w,
        };
        let entries = vec![
            e(&root, "65", 1000),
            e(&root, "43", 900),
            e(&after, "98", -100),
            e(&after, "87", -200),
        ];
        (
            rs,
            Book::from_entries(RulesetTag::Kazakh, 2, entries),
            [root, after],
        )
    }

    fn best(entries: &[Entry], pos: &Position, rs: &Ruleset) -> String {
        let slice: Vec<Entry> = entries
            .iter()
            .filter(|e| e.key == pos.zobrist())
            .copied()
            .collect();
        pos.move_to_notation(rs, tk_agents::book::pick(&slice))
    }

    #[test]
    fn changes_the_best_move_and_lowers_the_others() {
        let (rs, book, [root, after]) = small();
        let line = r#"{"moves": [], "move": "43", "weight": 1500}"#;
        let (entries, s) = apply(&book, &rs, line).unwrap();
        assert_eq!(best(&entries, &root, &rs), "43");
        assert_eq!((s.corrections, s.changed, s.added), (1, 1, 0));
        assert_eq!(best(&entries, &after, &rs), "98");
        assert_eq!(entries.len(), 4);
    }

    #[test]
    fn lowers_rivals_with_an_equal_or_higher_weight() {
        let (rs, book, [root, _]) = small();
        let line = r#"{"moves":[],"move":"43","weight":500}"#;
        let (entries, _) = apply(&book, &rs, line).unwrap();
        let m65 = root.parse_move(&rs, "65").unwrap();
        let w65 = entries
            .iter()
            .find(|e| e.mv == m65 && e.key == root.zobrist())
            .unwrap();
        assert_eq!(w65.weight, 499);
        assert_eq!(best(&entries, &root, &rs), "43");
    }

    #[test]
    fn adds_a_new_move() {
        let (rs, book, [_, after]) = small();
        let line = r#"{"moves":["65"],"move":"76","weight":50000}"#;
        let (entries, s) = apply(&book, &rs, line).unwrap();
        assert_eq!(s.added, 1);
        assert_eq!(s.changed, 0);
        assert_eq!(entries.len(), 5);
        assert_eq!(best(&entries, &after, &rs), "76");
        assert!(entries.iter().any(|e| e.weight == i16::MAX));
    }

    #[test]
    fn illegal_line_and_missing_position_are_errors() {
        let (rs, book, _) = small();
        let e = apply(
            &book,
            &rs,
            "\n{\"moves\":[\"99\"],\"move\":\"43\",\"weight\":1}",
        )
        .unwrap_err();
        assert!(e.starts_with("line 2:"), "{e}");
        let e = apply(&book, &rs, r#"{"moves":["43"],"move":"98","weight":1}"#).unwrap_err();
        assert!(e.contains("not in the book"), "{e}");
        let e = apply(&book, &rs, r#"{"moves":[],"move":"zz","weight":1}"#).unwrap_err();
        assert!(e.starts_with("line 1:"), "{e}");
        assert!(apply(&book, &rs, r#"{"moves":[],"move":"43"}"#).is_err());
    }

    #[test]
    fn round_trips_through_disk_and_book_stat_reads_it() {
        let (rs, book, [root, _]) = small();
        let dir = std::env::temp_dir().join(format!("tk-book-patch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (inp, corr, out) = (dir.join("in.tkb"), dir.join("c.jsonl"), dir.join("out.tkb"));
        book.save(&inp).unwrap();
        std::fs::write(&corr, "{\"moves\":[],\"move\":\"43\",\"weight\":2000}\n").unwrap();
        run_patch(&inp, &corr, &out, true);
        assert!(!out.exists());
        run_patch(&inp, &corr, &out, false);
        let patched = Book::load(&out).unwrap();
        assert_eq!(patched.len(), 4);
        assert_eq!(patched.ruleset(), RulesetTag::Kazakh);
        assert_eq!(patched.max_ply(), 2);
        assert_eq!(
            root.move_to_notation(&rs, tk_agents::book::pick(patched.moves(root.zobrist()))),
            "43"
        );
        crate::book::run_stat(&out);
        std::fs::remove_dir_all(&dir).ok();
    }
}
