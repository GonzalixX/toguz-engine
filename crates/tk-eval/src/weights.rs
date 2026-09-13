//! Evaluation weights and their on-disk representation (ADR 0012).
//!
//! Weights live in a flat `key: value` file — a subset of YAML — so every
//! experiment configuration in `experiments/configs/` is both human-editable
//! and readable by any YAML tool, without pulling `serde` into the tree.

use std::fmt;
use std::path::Path;

use tk_core::MAX_PITS_PER_SIDE;

/// Linear weights for [`crate::evaluate`], in hundredths of a stone per unit
/// unless stated otherwise. See `docs/evaluation-features.md` for the exact
/// definition of every feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weights {
    /// Per stone of kazan difference.
    pub kazan: i16,
    /// Per stone of own-row minus rival-row difference.
    pub row_stones: i16,
    /// Value of owning a tuzdik in the rival's pit `i + 1`, minus the same for
    /// the rival's tuzdik in our pit `i + 1`.
    pub tuzdik_pit: [i16; MAX_PITS_PER_SIDE],
    /// Per odd rival pit minus odd own pit (odd pits are capture targets).
    pub parity: i16,
    /// Per playable own pit minus playable rival pit (tempo).
    pub mobility: i16,
    /// Per stone the rival row lies below `atsyrau_threshold`, minus the
    /// symmetric term for our own row.
    pub atsyrau: i16,
    /// Row-stone count under which the atsyrau term starts (stones).
    pub atsyrau_threshold: i16,
    /// Per stone in the last `transit_pits` pits of our row, minus the same
    /// for the rival.
    pub transit: i16,
    /// How many trailing pits count as "in transit" (pits).
    pub transit_pits: i16,
    /// Per own pit holding at least `big_pit_threshold` stones, minus the
    /// same for the rival.
    pub big_pit: i16,
    /// Stone count from which a pit counts as big (stones).
    pub big_pit_threshold: i16,
}

impl Default for Weights {
    fn default() -> Self {
        Weights {
            kazan: 100,
            row_stones: 10,
            // Uniform tuzdik weight (Paso 9, experiments/ELO.md): SPRT showed
            // the uniform weight beats the masters' per-pit hierarchy
            // (5-6-7 > 3-4 > 2-8 > 1) by +46.9 Elo (H1, elo0=0, elo1=5).
            tuzdik_pit: [280; MAX_PITS_PER_SIDE],
            // Disabled (Paso 9): SPRT found no evidence of a >=5 Elo gain
            // from parity, and the sample with it enabled scored -18.8 Elo
            // (H0). Kept as a feature, weight zeroed by measurement.
            parity: 0,
            mobility: 20,
            atsyrau: 30,
            atsyrau_threshold: 12,
            transit: 5,
            transit_pits: 3,
            big_pit: 10,
            big_pit_threshold: 12,
        }
    }
}

/// Every key accepted by [`Weights::set`] and produced by [`Weights::to_yaml`],
/// in file order.
pub const KEYS: &[&str] = &[
    "kazan",
    "row_stones",
    "tuzdik_pit_1",
    "tuzdik_pit_2",
    "tuzdik_pit_3",
    "tuzdik_pit_4",
    "tuzdik_pit_5",
    "tuzdik_pit_6",
    "tuzdik_pit_7",
    "tuzdik_pit_8",
    "tuzdik_pit_9",
    "parity",
    "mobility",
    "atsyrau",
    "atsyrau_threshold",
    "transit",
    "transit_pits",
    "big_pit",
    "big_pit_threshold",
];

/// Why a weights file (or a single `key: value` pair) was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WeightsError {
    /// A line was not `key: value`.
    Syntax {
        /// 1-based line number.
        line: usize,
        /// The offending text.
        text: String,
    },
    /// The key is not one of [`KEYS`].
    UnknownKey(String),
    /// The value is not an `i16`, or is out of range for that key.
    BadValue {
        /// The key whose value was rejected.
        key: String,
        /// The offending value.
        value: String,
    },
    /// The file could not be read.
    Io(String),
}

impl fmt::Display for WeightsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WeightsError::Syntax { line, text } => {
                write!(f, "line {line}: expected `key: value`, found `{text}`")
            }
            WeightsError::UnknownKey(k) => write!(f, "unknown weight `{k}`"),
            WeightsError::BadValue { key, value } => {
                write!(f, "bad value `{value}` for weight `{key}`")
            }
            WeightsError::Io(e) => write!(f, "cannot read weights file: {e}"),
        }
    }
}

impl std::error::Error for WeightsError {}

impl Weights {
    /// Sets one weight by key. `tuzdik` (without a pit suffix) sets all nine
    /// tuzdik weights at once; `row` is an alias of `row_stones`.
    ///
    /// # Errors
    ///
    /// [`WeightsError::UnknownKey`] or [`WeightsError::BadValue`] (thresholds
    /// and pit counts must be non-negative; `transit_pits` at most the row
    /// length).
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), WeightsError> {
        let bad = || WeightsError::BadValue {
            key: key.to_string(),
            value: value.to_string(),
        };
        let v: i16 = value.trim().parse().map_err(|_| bad())?;
        let non_negative = |v: i16| if v < 0 { Err(bad()) } else { Ok(v) };
        match key {
            "kazan" => self.kazan = v,
            "row_stones" | "row" => self.row_stones = v,
            "tuzdik" => self.tuzdik_pit = [v; MAX_PITS_PER_SIDE],
            "parity" => self.parity = v,
            "mobility" => self.mobility = v,
            "atsyrau" => self.atsyrau = v,
            "atsyrau_threshold" => self.atsyrau_threshold = non_negative(v)?,
            "transit" => self.transit = v,
            "transit_pits" => {
                if v < 0 || v as usize > MAX_PITS_PER_SIDE {
                    return Err(bad());
                }
                self.transit_pits = v;
            }
            "big_pit" => self.big_pit = v,
            "big_pit_threshold" => self.big_pit_threshold = non_negative(v)?,
            _ => match key.strip_prefix("tuzdik_pit_") {
                Some(n) => {
                    let i: usize = n
                        .parse()
                        .ok()
                        .filter(|i| (1..=MAX_PITS_PER_SIDE).contains(i))
                        .ok_or_else(|| WeightsError::UnknownKey(key.to_string()))?;
                    self.tuzdik_pit[i - 1] = v;
                }
                None => return Err(WeightsError::UnknownKey(key.to_string())),
            },
        }
        Ok(())
    }

    /// Parses a flat `key: value` document: one pair per line, `#` starts a
    /// comment, blank lines are ignored. Keys not present keep their
    /// [`Default`] value; a key given twice keeps the last value.
    ///
    /// # Errors
    ///
    /// See [`WeightsError`].
    pub fn from_yaml(text: &str) -> Result<Weights, WeightsError> {
        let mut w = Weights::default();
        for (idx, raw) in text.lines().enumerate() {
            let line = match raw.find('#') {
                Some(i) => &raw[..i],
                None => raw,
            }
            .trim();
            if line.is_empty() || line == "---" {
                continue;
            }
            let (key, value) = line.split_once(':').ok_or_else(|| WeightsError::Syntax {
                line: idx + 1,
                text: raw.to_string(),
            })?;
            let key = key.trim();
            if key.is_empty() || key.contains(char::is_whitespace) {
                return Err(WeightsError::Syntax {
                    line: idx + 1,
                    text: raw.to_string(),
                });
            }
            w.set(key, value)?;
        }
        Ok(w)
    }

    /// Reads and parses a weights file.
    ///
    /// # Errors
    ///
    /// [`WeightsError::Io`] when the file cannot be read, else as
    /// [`Weights::from_yaml`].
    pub fn load(path: impl AsRef<Path>) -> Result<Weights, WeightsError> {
        let text = std::fs::read_to_string(path).map_err(|e| WeightsError::Io(e.to_string()))?;
        Weights::from_yaml(&text)
    }

    /// Serialises to the flat YAML subset read by [`Weights::from_yaml`], one
    /// key per line in [`KEYS`] order.
    #[must_use]
    pub fn to_yaml(&self) -> String {
        let mut out = String::new();
        for key in KEYS {
            out.push_str(key);
            out.push_str(": ");
            out.push_str(&self.get(key).unwrap_or_default().to_string());
            out.push('\n');
        }
        out
    }

    /// Reads one weight by key (the canonical keys of [`KEYS`] only).
    #[must_use]
    pub fn get(&self, key: &str) -> Option<i16> {
        Some(match key {
            "kazan" => self.kazan,
            "row_stones" => self.row_stones,
            "parity" => self.parity,
            "mobility" => self.mobility,
            "atsyrau" => self.atsyrau,
            "atsyrau_threshold" => self.atsyrau_threshold,
            "transit" => self.transit,
            "transit_pits" => self.transit_pits,
            "big_pit" => self.big_pit,
            "big_pit_threshold" => self.big_pit_threshold,
            _ => {
                let n: usize = key.strip_prefix("tuzdik_pit_")?.parse().ok()?;
                if !(1..=MAX_PITS_PER_SIDE).contains(&n) {
                    return None;
                }
                self.tuzdik_pit[n - 1]
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaml_round_trip_is_identity() {
        let w = Weights::default();
        assert_eq!(Weights::from_yaml(&w.to_yaml()), Ok(w));
        let mut odd = w;
        odd.kazan = 77;
        odd.tuzdik_pit[4] = -3;
        odd.transit_pits = 0;
        assert_eq!(Weights::from_yaml(&odd.to_yaml()), Ok(odd));
    }

    #[test]
    fn comments_blank_lines_and_document_marker_are_ignored() {
        let text = "---\n# weights\n\nkazan: 120   # inline\n  mobility:0\n";
        let w = Weights::from_yaml(text).unwrap();
        assert_eq!(w.kazan, 120);
        assert_eq!(w.mobility, 0);
        assert_eq!(w.parity, Weights::default().parity);
    }

    #[test]
    fn unknown_keys_and_bad_values_are_errors() {
        assert_eq!(
            Weights::from_yaml("kazam: 1"),
            Err(WeightsError::UnknownKey("kazam".into()))
        );
        assert_eq!(
            Weights::from_yaml("tuzdik_pit_10: 1"),
            Err(WeightsError::UnknownKey("tuzdik_pit_10".into()))
        );
        assert_eq!(
            Weights::from_yaml("kazan: fast"),
            Err(WeightsError::BadValue {
                key: "kazan".into(),
                value: " fast".into()
            })
        );
        assert!(matches!(
            Weights::from_yaml("kazan 1"),
            Err(WeightsError::Syntax { line: 1, .. })
        ));
        assert!(matches!(
            Weights::from_yaml("transit_pits: 10"),
            Err(WeightsError::BadValue { .. })
        ));
        assert!(matches!(
            Weights::from_yaml("atsyrau_threshold: -1"),
            Err(WeightsError::BadValue { .. })
        ));
    }

    #[test]
    fn aliases_set_groups() {
        let mut w = Weights::default();
        w.set("tuzdik", "42").unwrap();
        assert_eq!(w.tuzdik_pit, [42; 9]);
        w.set("row", "3").unwrap();
        assert_eq!(w.row_stones, 3);
    }

    #[test]
    fn every_key_is_gettable_and_settable() {
        let mut w = Weights::default();
        for key in KEYS {
            assert!(w.get(key).is_some(), "{key}");
            w.set(key, "1").unwrap();
            assert_eq!(w.get(key), Some(1), "{key}");
        }
    }
}
