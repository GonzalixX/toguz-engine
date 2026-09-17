//! On-disk format for an opening book (ADR 0018 D1).
//!
//! A book file is a small header followed by a flat sequence of fixed-size
//! entries, sorted by Zobrist key (`tk_core::zobrist`, ADR 0004) so that
//! [`crate::Book::moves`] can binary-search it instead of scanning linearly.
//! No external serialisation crate: the layout is fixed and small enough to
//! read/write by hand, matching the tablebase layer file convention
//! (`tk-tablebase::format`, ADR 0014 D5) and the NNUE dataset convention
//! (`tk-nnue::dataset`, ADR 0015 D1) -- same CRC-32 justification as both.

use std::fmt;
use std::io::{Read, Write};
use std::path::Path;

use tk_core::Move;

/// Format version written by [`write_book`]. Bump on any incompatible change
/// to the header or entry layout.
pub const FORMAT_VERSION: u32 = 1;

/// Size in bytes of the fixed-length header written before the body:
/// version (4) + ruleset tag (1) + max book ply (4) + entry count (8) +
/// checksum (4).
pub const HEADER_LEN: usize = 4 + 1 + 4 + 8 + 4;

/// Size in bytes of one on-disk entry: Zobrist key (8), packed move (1),
/// weight (2).
pub const ENTRY_LEN: usize = 8 + 1 + 2;

/// Rule set a book was generated for, stored as a single byte in the header.
///
/// Kept as an explicit enum, not [`tk_core::Ruleset`] itself, so old files
/// stay readable even if `Ruleset` grows new fields or constructors (same
/// rationale as `tk-tablebase::format::RulesetTag` and
/// `tk-nnue::dataset::RulesetTag`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulesetTag {
    /// `tk_core::Ruleset::kazakh()`.
    Kazakh,
    /// `tk_core::Ruleset::kyrgyz()`.
    Kyrgyz,
    /// `tk_core::Ruleset::kozdatu()`.
    Kozdatu,
    /// `tk_core::Ruleset::bestemshi()`.
    Bestemshi,
}

impl RulesetTag {
    /// Matches `rs` against the four canonical constructors by equality, in
    /// this fixed order; `None` for anything else (e.g. a toy ruleset built
    /// only for tests) -- same convention and the same `kazakh`/`kyrgyz`
    /// aliasing caveat as `tk-nnue::dataset::RulesetTag::of` (the two rule
    /// sets are equal as structs today, pending `docs/rules-open-questions.md`
    /// Q6).
    #[must_use]
    pub fn of(rs: &tk_core::Ruleset) -> Option<Self> {
        if *rs == tk_core::Ruleset::kazakh() {
            Some(RulesetTag::Kazakh)
        } else if *rs == tk_core::Ruleset::kyrgyz() {
            Some(RulesetTag::Kyrgyz)
        } else if *rs == tk_core::Ruleset::kozdatu() {
            Some(RulesetTag::Kozdatu)
        } else if *rs == tk_core::Ruleset::bestemshi() {
            Some(RulesetTag::Bestemshi)
        } else {
            None
        }
    }

    const fn to_byte(self) -> u8 {
        match self {
            RulesetTag::Kazakh => 0,
            RulesetTag::Kyrgyz => 1,
            RulesetTag::Kozdatu => 2,
            RulesetTag::Bestemshi => 3,
        }
    }

    fn from_byte(b: u8) -> Option<Self> {
        match b {
            0 => Some(RulesetTag::Kazakh),
            1 => Some(RulesetTag::Kyrgyz),
            2 => Some(RulesetTag::Kozdatu),
            3 => Some(RulesetTag::Bestemshi),
            _ => None,
        }
    }
}

/// Header of a book file: format version, rule set, the book-depth ceiling
/// (in plies) it was built with, entry count and a checksum of the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// Format version this file was written with.
    pub version: u32,
    /// Rule set every stored position was played under.
    pub ruleset: RulesetTag,
    /// Deepest ply (half-move count from the root) any entry in this book
    /// was stored for. Metadata only -- an entry's own depth is not stored
    /// per-record (a Zobrist key does not carry its ply), so this is the
    /// ceiling construction actually reached, not a per-entry field.
    pub max_ply: u32,
    /// Number of entries in the body.
    pub entry_count: u64,
    /// CRC-32 (IEEE 802.3) of the body, as written to disk.
    pub checksum: u32,
}

/// One book entry: a position (identified by its Zobrist key), one of the
/// moves recorded for it, and the weight used to choose among the several
/// moves a position may have (ADR 0018 D1). Several entries may share the
/// same `key`.
///
/// `weight` is a signed margin, the same scale as `tk_core::Score` (higher is
/// better for the side to move), not a probability: [`crate::Book::moves`]
/// returns every entry for a position as found. Turning a group of weights
/// into the odds of each move is [`crate::probabilities`] -- here rather than
/// in the agent because the unit is this crate's own, and because the engine
/// that plays the move and the explorer that tells a human how likely it was
/// have to agree to the last decimal. Drawing one move from those odds still
/// belongs to the querying agent, which is the half that needs an RNG.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// Zobrist key of the position this entry was recorded for.
    pub key: u64,
    /// The recorded move.
    pub mv: Move,
    /// Weight/score used to choose among several moves recorded for `key`.
    pub weight: i16,
}

/// Why a book file could not be written or read.
#[derive(Debug)]
pub enum BookError {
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
    /// `header.entry_count` cannot possibly describe a real body: either
    /// `entry_count * ENTRY_LEN` overflows `u64`, or the resulting byte count
    /// does not fit in a `usize` on this platform (same rationale as
    /// `tk-tablebase::format::TablebaseError::HeaderOutOfRange`).
    HeaderOutOfRange {
        /// The `entry_count` value read from the header.
        entry_count: u64,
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

impl fmt::Display for BookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BookError::Io(e) => write!(f, "cannot access book file: {e}"),
            BookError::Truncated { expected, found } => {
                write!(f, "truncated book file: expected {expected} bytes, found {found}")
            }
            BookError::UnsupportedVersion(v) => {
                write!(f, "unsupported book format version {v} (expected {FORMAT_VERSION})")
            }
            BookError::UnknownRuleset(b) => {
                write!(f, "unknown ruleset tag {b} in book header")
            }
            BookError::HeaderOutOfRange { entry_count } => write!(
                f,
                "book header declares {entry_count} entries, too large to be a real body"
            ),
            BookError::ChecksumMismatch { expected, computed } => write!(
                f,
                "book checksum mismatch: header says {expected:#010x}, body computes {computed:#010x}"
            ),
        }
    }
}

impl std::error::Error for BookError {}

/// Serialises one entry into `out` (little-endian, [`ENTRY_LEN`] bytes).
fn write_entry(out: &mut Vec<u8>, entry: &Entry) {
    out.extend_from_slice(&entry.key.to_le_bytes());
    out.push(entry.mv.raw());
    out.extend_from_slice(&entry.weight.to_le_bytes());
}

/// Deserialises one entry from an [`ENTRY_LEN`]-byte slice.
fn read_entry(bytes: &[u8]) -> Entry {
    debug_assert_eq!(bytes.len(), ENTRY_LEN);
    let key = u64::from_le_bytes(bytes[0..8].try_into().expect("8 bytes"));
    let mv = Move::from_raw(bytes[8]);
    let weight = i16::from_le_bytes(bytes[9..11].try_into().expect("2 bytes"));
    Entry { key, mv, weight }
}

/// Writes `entries` to `path` as a book file with a fresh header.
///
/// `entries` need not be sorted: this function sorts a local copy by `key`
/// (ties broken by descending `weight`, so that entries sharing a position
/// come back out best-first) before writing, so [`read_book`]/[`crate::Book`]
/// can always binary-search the result regardless of construction order.
///
/// # Errors
///
/// [`BookError::Io`] if the file cannot be written.
pub fn write_book(
    path: impl AsRef<Path>,
    ruleset: RulesetTag,
    max_ply: u32,
    entries: &[Entry],
) -> Result<(), BookError> {
    let mut sorted: Vec<Entry> = entries.to_vec();
    sorted.sort_by(|a, b| a.key.cmp(&b.key).then(b.weight.cmp(&a.weight)));

    let mut body = Vec::with_capacity(sorted.len() * ENTRY_LEN);
    for entry in &sorted {
        write_entry(&mut body, entry);
    }
    let checksum = crc32(&body);

    let mut out = Vec::with_capacity(HEADER_LEN + body.len());
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    out.push(ruleset.to_byte());
    out.extend_from_slice(&max_ply.to_le_bytes());
    out.extend_from_slice(&(sorted.len() as u64).to_le_bytes());
    out.extend_from_slice(&checksum.to_le_bytes());
    out.extend_from_slice(&body);

    let mut file = std::fs::File::create(path).map_err(|e| BookError::Io(e.to_string()))?;
    file.write_all(&out)
        .map_err(|e| BookError::Io(e.to_string()))
}

/// Reads and validates a book file written by [`write_book`].
///
/// # Errors
///
/// [`BookError::Io`] if the file cannot be read, [`BookError::Truncated`] if
/// it is shorter than its declared header or body,
/// [`BookError::UnsupportedVersion`] / [`BookError::UnknownRuleset`] if the
/// header is not one this crate recognises, [`BookError::HeaderOutOfRange`]
/// if `header.entry_count` is so large that `entry_count * ENTRY_LEN` cannot
/// be a real byte length (a corrupt or adversarial header), and
/// [`BookError::ChecksumMismatch`] if the body does not match the stored
/// CRC-32 (corruption).
pub fn read_book(path: impl AsRef<Path>) -> Result<(Header, Vec<Entry>), BookError> {
    let mut raw = Vec::new();
    std::fs::File::open(path)
        .and_then(|mut f| f.read_to_end(&mut raw))
        .map_err(|e| BookError::Io(e.to_string()))?;

    if raw.len() < HEADER_LEN {
        return Err(BookError::Truncated {
            expected: HEADER_LEN,
            found: raw.len(),
        });
    }

    let version = u32::from_le_bytes(raw[0..4].try_into().expect("4 bytes"));
    if version != FORMAT_VERSION {
        return Err(BookError::UnsupportedVersion(version));
    }
    let ruleset = RulesetTag::from_byte(raw[4]).ok_or(BookError::UnknownRuleset(raw[4]))?;
    let max_ply = u32::from_le_bytes(raw[5..9].try_into().expect("4 bytes"));
    let entry_count = u64::from_le_bytes(raw[9..17].try_into().expect("8 bytes"));
    let checksum = u32::from_le_bytes(raw[17..21].try_into().expect("4 bytes"));

    let expected_body_len = entry_count
        .checked_mul(ENTRY_LEN as u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or(BookError::HeaderOutOfRange { entry_count })?;
    let body = &raw[HEADER_LEN..];
    if body.len() != expected_body_len {
        return Err(BookError::Truncated {
            expected: HEADER_LEN + expected_body_len,
            found: raw.len(),
        });
    }

    let computed = crc32(body);
    if computed != checksum {
        return Err(BookError::ChecksumMismatch {
            expected: checksum,
            computed,
        });
    }

    let entries = body
        .as_chunks::<ENTRY_LEN>()
        .0
        .iter()
        .map(|chunk| read_entry(chunk))
        .collect();

    Ok((
        Header {
            version,
            ruleset,
            max_ply,
            entry_count,
            checksum,
        },
        entries,
    ))
}

/// Standard CRC-32 (IEEE 802.3, polynomial `0xEDB88320`, reflected), the same
/// checksum used by `zip`/`gzip`. Implemented directly with a precomputed
/// 256-entry table, same as `tk-tablebase::format::crc32` and
/// `tk-nnue::dataset::crc32` -- not shared with either: none of the three
/// crates depends on another, and the algorithm is short enough to own
/// (CLAUDE.md: no new dependency without checking first).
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
            "tk-book-format-{tag}-{}-{}.tkb",
            std::process::id(),
            line!()
        ))
    }

    fn sample_entries() -> Vec<Entry> {
        vec![
            Entry {
                key: 42,
                mv: Move::new(3),
                weight: 120,
            },
            Entry {
                key: 7,
                mv: Move::new(1),
                weight: -5,
            },
            Entry {
                key: 42,
                mv: Move::new(5),
                weight: 200,
            },
        ]
    }

    #[test]
    fn crc32_matches_known_vectors() {
        assert_eq!(crc32(b""), 0x0000_0000);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn round_trip_preserves_header_and_sorts_entries_by_key() {
        let path = temp_path("roundtrip");
        let entries = sample_entries();

        write_book(&path, RulesetTag::Kazakh, 6, &entries).expect("write");
        let (header, read_entries) = read_book(&path).expect("read");

        assert_eq!(header.version, FORMAT_VERSION);
        assert_eq!(header.ruleset, RulesetTag::Kazakh);
        assert_eq!(header.max_ply, 6);
        assert_eq!(header.entry_count, entries.len() as u64);

        // Sorted ascending by key; the two entries sharing key 42 come back
        // sorted by descending weight (best move first).
        let keys: Vec<u64> = read_entries.iter().map(|e| e.key).collect();
        assert_eq!(keys, vec![7, 42, 42]);
        assert_eq!(read_entries[1].weight, 200);
        assert_eq!(read_entries[2].weight, 120);

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_flipped_byte_in_the_body_is_detected() {
        let path = temp_path("corrupt");
        let entries = sample_entries();
        write_book(&path, RulesetTag::Bestemshi, 4, &entries).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        let last = raw.len() - 1;
        raw[last] ^= 0xFF;
        std::fs::write(&path, &raw).expect("rewrite corrupted");

        let err = read_book(&path).unwrap_err();
        assert!(matches!(err, BookError::ChecksumMismatch { .. }));

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn an_unsupported_version_is_rejected() {
        let path = temp_path("bad-version");
        let entries = sample_entries();
        write_book(&path, RulesetTag::Kyrgyz, 4, &entries).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        raw[0..4].copy_from_slice(&99u32.to_le_bytes());
        std::fs::write(&path, &raw).expect("rewrite with bad version");

        let err = read_book(&path).unwrap_err();
        assert!(matches!(err, BookError::UnsupportedVersion(99)));

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn an_unknown_ruleset_tag_is_rejected() {
        let path = temp_path("unknown-ruleset");
        let entries = sample_entries();
        write_book(&path, RulesetTag::Kozdatu, 4, &entries).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        raw[4] = 0xFF;
        std::fs::write(&path, &raw).expect("rewrite with bad ruleset tag");

        let err = read_book(&path).unwrap_err();
        assert!(matches!(err, BookError::UnknownRuleset(0xFF)));

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn ruleset_tag_of_recognises_the_four_canonical_constructors() {
        assert_eq!(
            RulesetTag::of(&tk_core::Ruleset::kazakh()),
            Some(RulesetTag::Kazakh)
        );
        assert_eq!(
            RulesetTag::of(&tk_core::Ruleset::bestemshi()),
            Some(RulesetTag::Bestemshi)
        );
        let mut toy = tk_core::Ruleset::kazakh();
        toy.max_plies = 3;
        assert_eq!(RulesetTag::of(&toy), None);
    }
}
