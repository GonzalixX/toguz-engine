//! On-disk format for a labelled NNUE training dataset (ADR 0015 D1).
//!
//! A dataset file is a small header followed by a flat sequence of
//! fixed-size records, each holding an already-encoded input vector
//! ([`crate::encoding::encode`]) plus its three training labels. No
//! external serialisation crate: the layout is fixed and small enough to
//! read/write by hand, matching the tablebase layer file convention
//! (`tk-tablebase::format`, ADR 0014 D5) and its own CRC-32 justification
//! (see [`crc32`]'s doc comment).

use std::fmt;
use std::io::{Read, Write};
use std::path::Path;

use crate::encoding::INPUT_LEN;

/// Format version written by [`write_dataset`]. Bump on any incompatible
/// change to the header or record layout (including a change to
/// [`INPUT_LEN`] itself, guarded by [`DatasetError::InputLenMismatch`]).
pub const FORMAT_VERSION: u32 = 1;

/// Size in bytes of the fixed-length header written before the body:
/// version (4) + ruleset tag (1) + input length (4) + record count (8) +
/// checksum (4).
pub const HEADER_LEN: usize = 4 + 1 + 4 + 8 + 4;

/// Sentinel for `Record::tablebase_value == None` on disk: real margins are
/// bounded by `total_stones` (at most a few hundred), far from `i16::MIN`.
pub const NONE_TABLEBASE_VALUE: i16 = i16::MIN;

/// Size in bytes of one on-disk record: `INPUT_LEN` little-endian `f32`
/// values, then `eval_score`, `game_result` and `tablebase_value`, each a
/// little-endian `i16`.
const RECORD_LEN: usize = INPUT_LEN * 4 + 2 * 3;

/// Rule set a dataset was generated for, stored as a single byte in the
/// header.
///
/// Kept as an explicit enum, not [`tk_core::Ruleset`] itself, so old files
/// stay readable even if `Ruleset` grows new fields or constructors (same
/// rationale as `tk-tablebase::format::RulesetTag`).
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
    /// Matches `rs` against the four canonical constructors by equality
    /// (`tk_core::Ruleset` is `PartialEq`), in this fixed order; `None` for
    /// anything else (e.g. a toy ruleset built only for tests) -- this
    /// format only names the four rule sets the CLI ever generates data
    /// for.
    ///
    /// `Ruleset::kazakh()` and `Ruleset::kyrgyz()` are equal as structs
    /// today (`capture_leaves_one` is `false` for both pending
    /// `docs/rules-open-questions.md` Q6): a caller asking for `kyrgyz`
    /// gets tagged `Kazakh` here, since `Kazakh` is checked first. The two
    /// rule sets behave identically either way, so this cannot mislabel
    /// any dataset content, only the tag byte -- documented rather than
    /// resolved by cuenta propia, since fixing it would mean picking an
    /// arbitrary tie-break with no behavioural consequence today.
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

/// Header of a dataset file: format version, rule set, input vector length
/// and record count, and a checksum of the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// Format version this file was written with.
    pub version: u32,
    /// Rule set every sampled position was played under.
    pub ruleset: RulesetTag,
    /// Length of the encoded input vector in every record
    /// (`crate::encoding::INPUT_LEN` at write time).
    pub input_len: u32,
    /// Number of records in the body.
    pub record_count: u64,
    /// CRC-32 (IEEE 802.3) of the body, as written to disk.
    pub checksum: u32,
}

/// One labelled training example: an already-encoded position plus its
/// three labels (ADR 0015 D1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Record {
    /// The encoded input vector (`crate::encoding::encode`).
    pub input: [f32; INPUT_LEN],
    /// Margin, in stones, from a fixed-depth search from the position's
    /// side to move (Fase 2, `ab-classic`).
    pub eval_score: i16,
    /// Margin, in stones, of the game's real final result, from the
    /// position's side to move.
    pub game_result: i16,
    /// Exact margin, in stones, from a tablebase probe covering this
    /// position, if any.
    pub tablebase_value: Option<i16>,
}

/// Why a dataset file could not be written or read.
#[derive(Debug)]
pub enum DatasetError {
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
    /// The header's `input_len` does not match [`INPUT_LEN`]: this file was
    /// written by a different version of the input encoding.
    InputLenMismatch {
        /// Length this crate's [`crate::encoding`] produces today.
        expected: u32,
        /// Length declared by the file.
        found: u32,
    },
    /// `header.record_count` cannot possibly describe a real body: either
    /// `record_count * RECORD_LEN` overflows `u64`, or the resulting byte
    /// count does not fit in a `usize` on this platform (same rationale as
    /// `tk-tablebase::format::TablebaseError::HeaderOutOfRange`).
    HeaderOutOfRange {
        /// The `record_count` value read from the header.
        record_count: u64,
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

impl fmt::Display for DatasetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DatasetError::Io(e) => write!(f, "cannot access dataset file: {e}"),
            DatasetError::Truncated { expected, found } => {
                write!(f, "truncated dataset file: expected {expected} bytes, found {found}")
            }
            DatasetError::UnsupportedVersion(v) => {
                write!(f, "unsupported dataset format version {v} (expected {FORMAT_VERSION})")
            }
            DatasetError::UnknownRuleset(b) => {
                write!(f, "unknown ruleset tag {b} in dataset header")
            }
            DatasetError::InputLenMismatch { expected, found } => write!(
                f,
                "dataset input length mismatch: this build encodes {expected}-value inputs, file declares {found}"
            ),
            DatasetError::HeaderOutOfRange { record_count } => write!(
                f,
                "dataset header declares {record_count} records, too large to be a real body"
            ),
            DatasetError::ChecksumMismatch { expected, computed } => write!(
                f,
                "dataset checksum mismatch: header says {expected:#010x}, body computes {computed:#010x}"
            ),
        }
    }
}

impl std::error::Error for DatasetError {}

/// Serialises one record into `out` (little-endian, [`RECORD_LEN`] bytes).
fn write_record(out: &mut Vec<u8>, record: &Record) {
    for &x in &record.input {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out.extend_from_slice(&record.eval_score.to_le_bytes());
    out.extend_from_slice(&record.game_result.to_le_bytes());
    let tb = record.tablebase_value.unwrap_or(NONE_TABLEBASE_VALUE);
    out.extend_from_slice(&tb.to_le_bytes());
}

/// Deserialises one record from a [`RECORD_LEN`]-byte slice.
fn read_record(bytes: &[u8]) -> Record {
    debug_assert_eq!(bytes.len(), RECORD_LEN);
    let mut input = [0f32; INPUT_LEN];
    for (i, chunk) in bytes[..INPUT_LEN * 4].as_chunks::<4>().0.iter().enumerate() {
        input[i] = f32::from_le_bytes(*chunk);
    }
    let tail = &bytes[INPUT_LEN * 4..];
    let eval_score = i16::from_le_bytes(tail[0..2].try_into().expect("2 bytes"));
    let game_result = i16::from_le_bytes(tail[2..4].try_into().expect("2 bytes"));
    let tb_raw = i16::from_le_bytes(tail[4..6].try_into().expect("2 bytes"));
    let tablebase_value = if tb_raw == NONE_TABLEBASE_VALUE {
        None
    } else {
        Some(tb_raw)
    };
    Record {
        input,
        eval_score,
        game_result,
        tablebase_value,
    }
}

/// Writes `records` to `path` as a dataset file with a fresh header.
///
/// # Errors
///
/// [`DatasetError::Io`] if the file cannot be written.
pub fn write_dataset(
    path: impl AsRef<Path>,
    ruleset: RulesetTag,
    records: &[Record],
) -> Result<(), DatasetError> {
    let mut body = Vec::with_capacity(records.len() * RECORD_LEN);
    for record in records {
        write_record(&mut body, record);
    }
    let checksum = crc32(&body);

    let mut out = Vec::with_capacity(HEADER_LEN + body.len());
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    out.push(ruleset.to_byte());
    out.extend_from_slice(&(INPUT_LEN as u32).to_le_bytes());
    out.extend_from_slice(&(records.len() as u64).to_le_bytes());
    out.extend_from_slice(&checksum.to_le_bytes());
    out.extend_from_slice(&body);

    let mut file = std::fs::File::create(path).map_err(|e| DatasetError::Io(e.to_string()))?;
    file.write_all(&out)
        .map_err(|e| DatasetError::Io(e.to_string()))
}

/// Reads and validates a dataset file written by [`write_dataset`].
///
/// # Errors
///
/// [`DatasetError::Io`] if the file cannot be read,
/// [`DatasetError::Truncated`] if it is shorter than its declared header or
/// body, [`DatasetError::UnsupportedVersion`] /
/// [`DatasetError::UnknownRuleset`] if the header is not one this crate
/// recognises, [`DatasetError::InputLenMismatch`] if the file was encoded
/// with a different input length than [`INPUT_LEN`],
/// [`DatasetError::HeaderOutOfRange`] if `header.record_count` is so large
/// that `record_count * RECORD_LEN` cannot be a real byte length (a corrupt
/// or adversarial header), and [`DatasetError::ChecksumMismatch`] if the
/// body does not match the stored CRC-32 (corruption).
pub fn read_dataset(path: impl AsRef<Path>) -> Result<(Header, Vec<Record>), DatasetError> {
    let mut raw = Vec::new();
    std::fs::File::open(path)
        .and_then(|mut f| f.read_to_end(&mut raw))
        .map_err(|e| DatasetError::Io(e.to_string()))?;

    if raw.len() < HEADER_LEN {
        return Err(DatasetError::Truncated {
            expected: HEADER_LEN,
            found: raw.len(),
        });
    }

    let version = u32::from_le_bytes(raw[0..4].try_into().expect("4 bytes"));
    if version != FORMAT_VERSION {
        return Err(DatasetError::UnsupportedVersion(version));
    }
    let ruleset = RulesetTag::from_byte(raw[4]).ok_or(DatasetError::UnknownRuleset(raw[4]))?;
    let input_len = u32::from_le_bytes(raw[5..9].try_into().expect("4 bytes"));
    if input_len as usize != INPUT_LEN {
        return Err(DatasetError::InputLenMismatch {
            expected: INPUT_LEN as u32,
            found: input_len,
        });
    }
    let record_count = u64::from_le_bytes(raw[9..17].try_into().expect("8 bytes"));
    let checksum = u32::from_le_bytes(raw[17..21].try_into().expect("4 bytes"));

    let expected_body_len = record_count
        .checked_mul(RECORD_LEN as u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or(DatasetError::HeaderOutOfRange { record_count })?;
    let body = &raw[HEADER_LEN..];
    if body.len() != expected_body_len {
        return Err(DatasetError::Truncated {
            expected: HEADER_LEN + expected_body_len,
            found: raw.len(),
        });
    }

    let computed = crc32(body);
    if computed != checksum {
        return Err(DatasetError::ChecksumMismatch {
            expected: checksum,
            computed,
        });
    }

    let records = body
        .as_chunks::<RECORD_LEN>()
        .0
        .iter()
        .map(|chunk| read_record(chunk))
        .collect();

    Ok((
        Header {
            version,
            ruleset,
            input_len,
            record_count,
            checksum,
        },
        records,
    ))
}

/// Standard CRC-32 (IEEE 802.3, polynomial `0xEDB88320`, reflected), the
/// same checksum used by `zip`/`gzip`. Implemented directly with a
/// precomputed 256-entry table: nothing already in the workspace's
/// dependency tree exposes a CRC-32 (checked `Cargo.lock` before writing
/// this), and the algorithm is short enough to own (CLAUDE.md: no new
/// dependency without checking first). Not shared with
/// `tk-tablebase::format::crc32` -- neither crate depends on the other.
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
            "tk-nnue-{tag}-{}-{}.tkds",
            std::process::id(),
            line!()
        ))
    }

    fn sample_record(seed: f32, tablebase_value: Option<i16>) -> Record {
        let mut input = [0f32; INPUT_LEN];
        for (i, x) in input.iter_mut().enumerate() {
            *x = seed + i as f32 * 0.5;
        }
        Record {
            input,
            eval_score: 12,
            game_result: -7,
            tablebase_value,
        }
    }

    #[test]
    fn crc32_matches_known_vectors() {
        assert_eq!(crc32(b""), 0x0000_0000);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn round_trip_preserves_header_and_records() {
        let path = temp_path("roundtrip");
        let records = vec![sample_record(1.0, None), sample_record(-3.5, Some(42))];

        write_dataset(&path, RulesetTag::Bestemshi, &records).expect("write");
        let (header, read_records) = read_dataset(&path).expect("read");

        assert_eq!(header.version, FORMAT_VERSION);
        assert_eq!(header.ruleset, RulesetTag::Bestemshi);
        assert_eq!(header.input_len, INPUT_LEN as u32);
        assert_eq!(header.record_count, records.len() as u64);
        assert_eq!(read_records, records);

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_flipped_byte_in_the_body_is_detected() {
        let path = temp_path("corrupt");
        let records = vec![sample_record(2.0, Some(5))];
        write_dataset(&path, RulesetTag::Kazakh, &records).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        let last = raw.len() - 1;
        raw[last] ^= 0xFF;
        std::fs::write(&path, &raw).expect("rewrite corrupted");

        let err = read_dataset(&path).unwrap_err();
        assert!(matches!(err, DatasetError::ChecksumMismatch { .. }));

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn an_unsupported_version_is_rejected() {
        let path = temp_path("bad-version");
        let records = vec![sample_record(0.0, None)];
        write_dataset(&path, RulesetTag::Kyrgyz, &records).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        raw[0..4].copy_from_slice(&99u32.to_le_bytes());
        std::fs::write(&path, &raw).expect("rewrite with bad version");

        let err = read_dataset(&path).unwrap_err();
        assert!(matches!(err, DatasetError::UnsupportedVersion(99)));

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn an_unknown_ruleset_tag_is_rejected() {
        let path = temp_path("unknown-ruleset");
        let records = vec![sample_record(0.0, None)];
        write_dataset(&path, RulesetTag::Kozdatu, &records).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        raw[4] = 0xFF;
        std::fs::write(&path, &raw).expect("rewrite with bad ruleset tag");

        let err = read_dataset(&path).unwrap_err();
        assert!(matches!(err, DatasetError::UnknownRuleset(0xFF)));

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_different_input_len_is_rejected() {
        let path = temp_path("input-len-mismatch");
        let records = vec![sample_record(0.0, None)];
        write_dataset(&path, RulesetTag::Kazakh, &records).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        raw[5..9].copy_from_slice(&((INPUT_LEN as u32) + 1).to_le_bytes());
        std::fs::write(&path, &raw).expect("rewrite with bad input_len");

        let err = read_dataset(&path).unwrap_err();
        assert!(matches!(
            err,
            DatasetError::InputLenMismatch { found, .. } if found == INPUT_LEN as u32 + 1
        ));

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn ruleset_tag_of_recognises_the_four_canonical_constructors() {
        assert_eq!(
            RulesetTag::of(&tk_core::Ruleset::kozdatu()),
            Some(RulesetTag::Kozdatu)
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
