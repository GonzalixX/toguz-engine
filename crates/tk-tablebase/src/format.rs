//! On-disk format for one tablebase layer (ADR 0014 D5).
//!
//! A layer file is a small header followed by a flat, little-endian `i16`
//! vector indexed by [`crate::index`] (D2: the value is a stone margin, not
//! a `Score`). No external serialisation crate: the layout is fixed and
//! small enough to read/write by hand, matching the weights file convention
//! (ADR 0012 D6). See `docs/tablebase-format.md` for the byte-level layout
//! and a worked example.

use std::fmt;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Format version written by [`write_layer`]. Bump on any incompatible
/// change to the header or body layout.
pub const FORMAT_VERSION: u32 = 1;

/// Size in bytes of the fixed-length header written before the body.
pub const HEADER_LEN: usize = 4 + 1 + 4 + 8 + 4;

/// Rule set a layer file was generated for, stored as a single byte in the
/// header (ADR 0014 D5: "tag del ruleset como string corto o enum").
///
/// Kept as an explicit enum, not [`tk_core::Ruleset`] itself, so old files
/// stay readable even if `Ruleset` grows new fields or constructors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulesetTag {
    /// `tk_core::Ruleset::bestemshi()`.
    Bestemshi,
}

impl RulesetTag {
    const fn to_byte(self) -> u8 {
        match self {
            RulesetTag::Bestemshi => 0,
        }
    }

    fn from_byte(b: u8) -> Option<Self> {
        match b {
            0 => Some(RulesetTag::Bestemshi),
            _ => None,
        }
    }
}

/// Header of a layer file: format version, rule set, stones in play, entry
/// count and a checksum of the body (ADR 0014 D5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// Format version this file was written with.
    pub version: u32,
    /// Rule set the layer belongs to.
    pub ruleset: RulesetTag,
    /// Stones in play in this layer (`s` of ADR 0014 D3).
    pub s: u32,
    /// Number of `i16` entries in the body.
    pub entries: u64,
    /// CRC-32 (IEEE 802.3) of the body, as written to disk.
    pub checksum: u32,
}

/// Why a layer file could not be written or read.
#[derive(Debug)]
pub enum TablebaseError {
    /// Could not read or write the file.
    Io(String),
    /// The file is shorter than its declared header or body.
    Truncated {
        /// Bytes the header/body declared.
        expected: usize,
        /// Bytes actually found.
        found: usize,
    },
    /// The header's format version is not one this crate can read.
    UnsupportedVersion(u32),
    /// The header's rule-set byte is not a known [`RulesetTag`].
    UnknownRuleset(u8),
    /// `header.entries` cannot possibly describe a real body: either
    /// `entries * 2` overflows `u64`, or the resulting byte count does not
    /// fit in a `usize` on this platform. A header this large is corrupt (no
    /// real layer has anywhere near `usize::MAX / 2` entries); rejecting it
    /// here stops a wraparound from turning into a false-positive truncation
    /// check followed by a checksum match on an empty body.
    HeaderOutOfRange {
        /// The `entries` value read from the header.
        entries: u64,
    },
    /// `values.len()` does not match `header.entries` on write.
    EntryCountMismatch {
        /// Count declared by the header (or, on write, requested).
        header: u64,
        /// Count actually found in `values`/the file body.
        actual: usize,
    },
    /// The body's CRC-32 does not match the one stored in the header: the
    /// file is corrupt.
    ChecksumMismatch {
        /// Checksum stored in the header.
        expected: u32,
        /// Checksum computed from the body just read.
        computed: u32,
    },
}

impl fmt::Display for TablebaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TablebaseError::Io(e) => write!(f, "cannot access tablebase file: {e}"),
            TablebaseError::Truncated { expected, found } => {
                write!(f, "truncated tablebase file: expected {expected} bytes, found {found}")
            }
            TablebaseError::UnsupportedVersion(v) => {
                write!(f, "unsupported tablebase format version {v} (expected {FORMAT_VERSION})")
            }
            TablebaseError::UnknownRuleset(b) => {
                write!(f, "unknown ruleset tag {b} in tablebase header")
            }
            TablebaseError::HeaderOutOfRange { entries } => write!(
                f,
                "tablebase header declares {entries} entries, too large to be a real body"
            ),
            TablebaseError::EntryCountMismatch { header, actual } => write!(
                f,
                "tablebase entry count mismatch: header says {header}, found {actual}"
            ),
            TablebaseError::ChecksumMismatch { expected, computed } => write!(
                f,
                "tablebase checksum mismatch: header says {expected:#010x}, body computes {computed:#010x}"
            ),
        }
    }
}

impl std::error::Error for TablebaseError {}

/// Writes a layer file: header followed by `values` as little-endian `i16`.
///
/// `header.entries` must equal `values.len()`; `header.checksum` is
/// recomputed from `values` and does not need to be filled in by the
/// caller.
///
/// # Errors
///
/// [`TablebaseError::EntryCountMismatch`] if `header.entries as usize !=
/// values.len()`, [`TablebaseError::Io`] if the file cannot be written.
pub fn write_layer(
    path: impl AsRef<Path>,
    header: &Header,
    values: &[i16],
) -> Result<(), TablebaseError> {
    if header.entries as usize != values.len() {
        return Err(TablebaseError::EntryCountMismatch {
            header: header.entries,
            actual: values.len(),
        });
    }

    let mut body = Vec::with_capacity(values.len() * 2);
    for &v in values {
        body.extend_from_slice(&v.to_le_bytes());
    }
    let checksum = crc32(&body);

    let mut out = Vec::with_capacity(HEADER_LEN + body.len());
    out.extend_from_slice(&header.version.to_le_bytes());
    out.push(header.ruleset.to_byte());
    out.extend_from_slice(&header.s.to_le_bytes());
    out.extend_from_slice(&header.entries.to_le_bytes());
    out.extend_from_slice(&checksum.to_le_bytes());
    out.extend_from_slice(&body);

    let mut file = std::fs::File::create(path).map_err(|e| TablebaseError::Io(e.to_string()))?;
    file.write_all(&out)
        .map_err(|e| TablebaseError::Io(e.to_string()))
}

/// Reads and validates a layer file written by [`write_layer`].
///
/// # Errors
///
/// [`TablebaseError::Io`] if the file cannot be read,
/// [`TablebaseError::Truncated`] if it is shorter than its declared header
/// or body, [`TablebaseError::UnsupportedVersion`] /
/// [`TablebaseError::UnknownRuleset`] if the header is not one this crate
/// recognises, [`TablebaseError::HeaderOutOfRange`] if `header.entries` is so
/// large that `entries * 2` cannot be a real byte length (a corrupt or
/// adversarial header), and [`TablebaseError::ChecksumMismatch`] if the body
/// does not match the stored CRC-32 (corruption).
pub fn read_layer(path: impl AsRef<Path>) -> Result<(Header, Vec<i16>), TablebaseError> {
    let mut raw = Vec::new();
    std::fs::File::open(path)
        .and_then(|mut f| f.read_to_end(&mut raw))
        .map_err(|e| TablebaseError::Io(e.to_string()))?;

    if raw.len() < HEADER_LEN {
        return Err(TablebaseError::Truncated {
            expected: HEADER_LEN,
            found: raw.len(),
        });
    }

    let version = u32::from_le_bytes(raw[0..4].try_into().expect("4 bytes"));
    if version != FORMAT_VERSION {
        return Err(TablebaseError::UnsupportedVersion(version));
    }
    let ruleset = RulesetTag::from_byte(raw[4]).ok_or(TablebaseError::UnknownRuleset(raw[4]))?;
    let s = u32::from_le_bytes(raw[5..9].try_into().expect("4 bytes"));
    let entries = u64::from_le_bytes(raw[9..17].try_into().expect("8 bytes"));
    let checksum = u32::from_le_bytes(raw[17..21].try_into().expect("4 bytes"));

    let expected_body_len = entries
        .checked_mul(2)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or(TablebaseError::HeaderOutOfRange { entries })?;
    let body = &raw[HEADER_LEN..];
    if body.len() != expected_body_len {
        return Err(TablebaseError::Truncated {
            expected: HEADER_LEN + expected_body_len,
            found: raw.len(),
        });
    }

    let computed = crc32(body);
    if computed != checksum {
        return Err(TablebaseError::ChecksumMismatch {
            expected: checksum,
            computed,
        });
    }

    let values = body
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| i16::from_le_bytes(*c))
        .collect();

    Ok((
        Header {
            version,
            ruleset,
            s,
            entries,
            checksum,
        },
        values,
    ))
}

/// Path to one `(s, kazan_blanco)` sub-graph file inside a ruleset
/// directory (ADR 0014, 2026-09-15 addendum:
/// `<ruleset_dir>/<s>/<kazan_blanco>.tbz`). Shared by `tk-tbgen` (which
/// writes here) and `tk-tablebase::Probe` (which reads here).
#[must_use]
pub fn layer_file_path(ruleset_dir: impl AsRef<Path>, s: u32, kazan_blanco: u16) -> PathBuf {
    ruleset_dir
        .as_ref()
        .join(s.to_string())
        .join(format!("{kazan_blanco}.tbz"))
}

/// Standard CRC-32 (IEEE 802.3, polynomial `0xEDB88320`, reflected), the
/// same checksum used by `zip`/`gzip`. Implemented directly with a
/// precomputed 256-entry table: nothing already in the workspace's
/// dependency tree exposes a CRC-32 (checked `Cargo.lock` before writing
/// this), and the algorithm is short enough to own (CLAUDE.md: no new
/// dependency without checking first).
fn crc32(data: &[u8]) -> u32 {
    fn table() -> &'static [u32; 256] {
        use std::sync::OnceLock;
        static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
        TABLE.get_or_init(|| {
            let mut table = [0u32; 256];
            let mut i = 0usize;
            while i < 256 {
                let mut crc = i as u32;
                let mut bit = 0;
                while bit < 8 {
                    crc = if crc & 1 != 0 {
                        0xEDB8_8320 ^ (crc >> 1)
                    } else {
                        crc >> 1
                    };
                    bit += 1;
                }
                table[i] = crc;
                i += 1;
            }
            table
        })
    }

    let table = table();
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        let idx = ((crc ^ u32::from(byte)) & 0xFF) as usize;
        crc = table[idx] ^ (crc >> 8);
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(tag: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "tk-tablebase-{tag}-{}-{}.tbz",
            std::process::id(),
            line!()
        ))
    }

    #[test]
    fn crc32_matches_known_vectors() {
        // Standard CRC-32 (IEEE 802.3) test vectors.
        assert_eq!(crc32(b""), 0x0000_0000);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn round_trip_preserves_header_and_values() {
        let path = temp_path("roundtrip");
        let values: Vec<i16> = (0..64).map(|i| i * 3 - 17).collect();
        let header = Header {
            version: FORMAT_VERSION,
            ruleset: RulesetTag::Bestemshi,
            s: 4,
            entries: values.len() as u64,
            checksum: 0, // recomputed by write_layer
        };

        write_layer(&path, &header, &values).expect("write");
        let (read_header, read_values) = read_layer(&path).expect("read");

        assert_eq!(read_header.version, FORMAT_VERSION);
        assert_eq!(read_header.ruleset, RulesetTag::Bestemshi);
        assert_eq!(read_header.s, 4);
        assert_eq!(read_header.entries, values.len() as u64);
        assert_eq!(read_values, values);

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn entry_count_mismatch_is_rejected_on_write() {
        let path = temp_path("mismatch");
        let header = Header {
            version: FORMAT_VERSION,
            ruleset: RulesetTag::Bestemshi,
            s: 0,
            entries: 5,
            checksum: 0,
        };
        let err = write_layer(&path, &header, &[1, 2, 3]).unwrap_err();
        assert!(matches!(
            err,
            TablebaseError::EntryCountMismatch {
                header: 5,
                actual: 3
            }
        ));
    }

    #[test]
    fn an_unknown_ruleset_tag_is_rejected() {
        let path = temp_path("unknown-ruleset");
        let values: Vec<i16> = vec![1, 2, 3];
        let header = Header {
            version: FORMAT_VERSION,
            ruleset: RulesetTag::Bestemshi,
            s: 0,
            entries: values.len() as u64,
            checksum: 0,
        };
        write_layer(&path, &header, &values).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        raw[4] = 0xFF; // the ruleset byte, right after the version field
        std::fs::write(&path, &raw).expect("rewrite with bad ruleset tag");

        let err = read_layer(&path).unwrap_err();
        assert!(
            matches!(err, TablebaseError::UnknownRuleset(0xFF)),
            "expected UnknownRuleset(255), got {err:?}"
        );

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn an_unsupported_version_is_rejected() {
        let path = temp_path("bad-version");
        let values: Vec<i16> = vec![1, 2, 3];
        let header = Header {
            version: FORMAT_VERSION,
            ruleset: RulesetTag::Bestemshi,
            s: 0,
            entries: values.len() as u64,
            checksum: 0,
        };
        write_layer(&path, &header, &values).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        raw[0..4].copy_from_slice(&2u32.to_le_bytes()); // an unsupported format version
        std::fs::write(&path, &raw).expect("rewrite with bad version");

        let err = read_layer(&path).unwrap_err();
        assert!(
            matches!(err, TablebaseError::UnsupportedVersion(2)),
            "expected UnsupportedVersion(2), got {err:?}"
        );

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_header_declaring_an_overflowing_entry_count_is_rejected() {
        let path = temp_path("header-out-of-range");
        let values: Vec<i16> = vec![1, 2, 3];
        let header = Header {
            version: FORMAT_VERSION,
            ruleset: RulesetTag::Bestemshi,
            s: 0,
            entries: values.len() as u64,
            checksum: 0,
        };
        write_layer(&path, &header, &values).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        // entries = 2^63: `entries * 2` wraps to 0 in a naive `as usize`
        // multiplication, which would make the truncation check pass against
        // an empty body and the CRC of that empty body match by construction.
        raw[9..17].copy_from_slice(&(1u64 << 63).to_le_bytes());
        std::fs::write(&path, &raw).expect("rewrite with huge entries");

        let err = read_layer(&path).unwrap_err();
        assert!(
            matches!(
                err,
                TablebaseError::HeaderOutOfRange {
                    entries
                } if entries == 1u64 << 63
            ),
            "expected HeaderOutOfRange, got {err:?}"
        );

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_flipped_byte_in_the_body_is_detected() {
        let path = temp_path("corrupt");
        let values: Vec<i16> = vec![10, -20, 30, -40, 50];
        let header = Header {
            version: FORMAT_VERSION,
            ruleset: RulesetTag::Bestemshi,
            s: 0,
            entries: values.len() as u64,
            checksum: 0,
        };
        write_layer(&path, &header, &values).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        let last = raw.len() - 1;
        raw[last] ^= 0xFF; // flip a byte inside the body
        std::fs::write(&path, &raw).expect("rewrite corrupted");

        let err = read_layer(&path).unwrap_err();
        assert!(
            matches!(err, TablebaseError::ChecksumMismatch { .. }),
            "expected a checksum mismatch, got {err:?}"
        );

        std::fs::remove_file(&path).ok();
    }
}
