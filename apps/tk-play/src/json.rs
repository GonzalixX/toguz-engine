//! A deliberately tiny, hand-written JSON writer.
//!
//! No `serde`: the task this module belongs to forbids new dependencies, and
//! every response `tk-play serve` produces has a small, fixed shape, so
//! string building is clearer here than a generic value type would be
//! (same reasoning `tk-tablebase`/`tk-nnue`/`tk-book` already apply to their
//! own binary formats, applied here to text instead).

/// Escapes `s` for use inside a JSON string literal (quotes not included).
#[must_use]
pub(crate) fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// A JSON string literal, quotes included.
#[must_use]
pub(crate) fn string(s: &str) -> String {
    format!("\"{}\"", escape(s))
}

/// `s` as a JSON string literal, or the JSON literal `null`.
#[must_use]
pub(crate) fn opt_string(s: Option<&str>) -> String {
    s.map_or_else(|| "null".to_string(), string)
}

/// A JSON array of string literals.
#[must_use]
pub(crate) fn string_array<S: AsRef<str>>(items: &[S]) -> String {
    let inner: Vec<String> = items.iter().map(|s| string(s.as_ref())).collect();
    format!("[{}]", inner.join(","))
}

/// A JSON array of `u8` numbers.
#[must_use]
pub(crate) fn u8_array(items: &[u8]) -> String {
    let inner: Vec<String> = items.iter().map(u8::to_string).collect();
    format!("[{}]", inner.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_the_characters_json_requires() {
        assert_eq!(escape("a\"b\\c\nd"), "a\\\"b\\\\c\\nd");
    }

    #[test]
    fn string_wraps_in_quotes() {
        assert_eq!(string("hi"), "\"hi\"");
        assert_eq!(opt_string(None), "null");
        assert_eq!(opt_string(Some("x")), "\"x\"");
    }

    #[test]
    fn arrays_join_with_commas() {
        assert_eq!(string_array(&["a", "b"]), "[\"a\",\"b\"]");
        assert_eq!(u8_array(&[1, 2, 3]), "[1,2,3]");
        assert_eq!(u8_array(&[]), "[]");
    }
}
