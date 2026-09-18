//! On-disk format for a `tk-selfplay` self-play dataset (ADR 0016 D5).
//!
//! Same spirit and layout as [`tk_nnue::dataset`] (ADR 0015 D1): a small
//! header followed by a flat sequence of fixed-size records, each holding an
//! already-encoded input vector ([`tk_nnue::encoding::encode`]) plus its
//! training labels, closed with a CRC-32 checksum of the body. Deliberately
//! *not* the same format, and living here in the binary rather than in a
//! shared crate: ADR 0016 D5 fixes this dataset's shape as "policy target +
//! result + margin", not NNUE's "eval score + game result + tablebase
//! value", and neither `tk-search` nor `tk-net` ever need to read it back
//! (only Python does, offline) -- same reasoning `bins/tk-tools`'s
//! `nnue-dataset` subcommand already used to *not* justify a shared crate for
//! its own dataset writer.
//!
//! Both formats use the same `.tkds` extension and the same
//! `experiments/datasets/<ruleset>/` directory (ADR 0016 D5), so a 4-byte
//! magic (`TKSP`, absent from [`tk_nnue::dataset`]) is added at the very
//! front: feeding a self-play dataset to the NNUE reader, or vice versa,
//! must fail loudly as "wrong magic" rather than silently succeed on a
//! record layout that happens to overlap in size, or worse, silently
//! misparse a shorter/longer body into garbage.
//!
//! The CRC-32 implementation below is a deliberate duplicate of
//! `tk_nnue::dataset`'s private `crc32` (see its doc comment for why it is
//! hand-rolled rather than a new dependency): `bins/` cannot reach into
//! another crate's private module, and the algorithm is short enough to own
//! twice rather than to promote to a shared crate for two 15-line callers.

use std::fmt;
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

use tk_core::MAX_PITS_PER_SIDE;
use tk_nnue::encoding::INPUT_LEN;

/// Magic bytes at the very start of every file this module writes.
const MAGIC: [u8; 4] = *b"TKSP";

/// Format version written by [`write_dataset`]. Bump on any incompatible
/// change to the header or record layout (including a change to
/// [`INPUT_LEN`] or [`MAX_PITS_PER_SIDE`] themselves, guarded by
/// [`DatasetError::InputLenMismatch`] / [`DatasetError::PolicyLenMismatch`]).
///
/// `2` (Fase 7, Bloque C, sub-paso C3, `docs/plans/fase-7.md`): the record
/// grew three fields (`game_id`, `root_value`, `flags`, see [`Record`]'s doc
/// comments) on top of version 1's `input`/`policy`/`result`/`margin`/`ply`.
/// The header itself did not change shape, only this number.
pub const FORMAT_VERSION: u32 = 2;

/// Byte offset of the checksum field within the header: magic (4) + version
/// (4) + ruleset tag (1) + input length (4) + policy length (4) + record
/// count (8).
const CHECKSUM_OFFSET: usize = 4 + 4 + 1 + 4 + 4 + 8;

/// Size in bytes of the fixed-length header written before the body: magic
/// (4) + version (4) + ruleset tag (1) + input length (4) + policy length
/// (4) + record count (8) + checksum (4).
pub const HEADER_LEN: usize = CHECKSUM_OFFSET + 4;

/// Size in bytes of one on-disk record (format version 2): `INPUT_LEN`
/// little-endian `f32` input values, `MAX_PITS_PER_SIDE` little-endian `f32`
/// policy values, then `result`, `margin`, `ply`, `game_id`, `root_value`
/// (quantized, see [`Record::root_value`]) and `flags`, each little-endian
/// (`i16`, `i16`, `u16`, `u32`, `i16`, `u8`), in that exact order.
const RECORD_LEN: usize = INPUT_LEN * 4 + MAX_PITS_PER_SIDE * 4 + 2 + 2 + 2 + 4 + 2 + 1;

/// Fixed-point scale [`Record::root_value`] is quantized at when written to
/// disk as an `i16`: `(v.clamp(-1.0, 1.0) * ROOT_VALUE_SCALE).round() as i16`
/// to write, `i16 as f32 / ROOT_VALUE_SCALE` to read back. `10_000.0` gives a
/// resolution of `1e-4` over `[-1, 1]`, comfortably inside `i16`'s range
/// (`+-32_767`) and matching the `<= 1e-4` round-trip error this format's
/// tests check for.
pub const ROOT_VALUE_SCALE: f32 = 10_000.0;

/// Rule set a dataset was generated for, stored as a single byte in the
/// header.
///
/// A deliberate duplicate of `tk_nnue::dataset::RulesetTag` (same four
/// values, same byte assignment, same tie-break comment below): this format
/// is not allowed to depend on that crate's private layout, and a shared
/// crate for a four-variant enum used by two dataset writers is not worth
/// it (same criterion as duplicating `crc32` above).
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
    /// format only names the four rule sets `tk-selfplay` ever generates
    /// data for.
    ///
    /// `Ruleset::kazakh()` and `Ruleset::kyrgyz()` are equal as structs
    /// today (`capture_leaves_one` is `false` for both, pending
    /// `docs/rules-open-questions.md` Q6): a caller asking for `kyrgyz` gets
    /// tagged `Kazakh` here, since `Kazakh` is checked first. The two rule
    /// sets behave identically either way, so this cannot mislabel any
    /// dataset content, only the tag byte -- documented rather than
    /// resolved by cuenta propia, same as `tk_nnue::dataset::RulesetTag`.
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

/// Header of a dataset file: format version, rule set, input/policy vector
/// lengths and record count, and a checksum of the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// Format version this file was written with.
    pub version: u32,
    /// Rule set every self-play game was played under.
    pub ruleset: RulesetTag,
    /// Length of the encoded input vector in every record
    /// (`tk_nnue::encoding::INPUT_LEN` at write time).
    pub input_len: u32,
    /// Length of the policy vector in every record
    /// (`tk_core::MAX_PITS_PER_SIDE` at write time).
    pub policy_len: u32,
    /// Number of records in the body.
    pub record_count: u64,
    /// CRC-32 (IEEE 802.3) of the body, as written to disk.
    pub checksum: u32,
}

/// One self-play training example: an already-encoded position, the
/// Gumbel-improved policy target over its root moves, and the real game
/// outcome from the point of view of whoever was to move in that position
/// (ADR 0016 D5, addendum "Paso 4").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Record {
    /// The encoded input vector (`tk_nnue::encoding::encode`).
    pub input: [f32; INPUT_LEN],
    /// Gumbel-improved policy target, indexed by `tk_core::Move::source()`
    /// (same indexing convention as `tk_agents::NetworkEvaluator`'s
    /// `policy_logits`). Pits with no legal move are `0.0`. When two legal
    /// moves share a `source()` (the `declining` tuzdik case, `tk_core`'s
    /// known `NetworkEvaluator` limitation), their target probabilities are
    /// summed into that one slot.
    pub policy: [f32; MAX_PITS_PER_SIDE],
    /// Real result of the game from the point of view of whoever was to
    /// move in this position: `1` = won, `0` = drawn, `-1` = lost.
    pub result: i16,
    /// Real final margin, in stones, from the point of view of whoever was
    /// to move in this position (same perspective convention as `result`,
    /// and as `tk_nnue::dataset::Record::game_result`).
    pub margin: i16,
    /// Ply number of this position within its game (`0` = the initial
    /// position). Not part of ADR 0016 D5's original record shape; added so
    /// `docs/plans/fase-5.md` §Riesgos's per-game-phase loss can be computed
    /// straight from the dataset in Python, without replaying every game.
    pub ply: u16,
    /// Index of the game (within the `tk-selfplay` run that wrote this file)
    /// this position was sampled from. Exists so training can split
    /// train/validation by whole game rather than by loose position: the
    /// positions of one game are strongly correlated, and scattering them
    /// across both splits inflates the validation metric (Fase 7, Bloque C,
    /// sub-paso C3, `docs/plans/fase-7.md`).
    pub game_id: u32,
    /// [`tk_search::mcts::GumbelReport::best_value`] at this position: the
    /// search's own value for the surviving move, from the point of view of
    /// whoever is to move, in `[-1, 1]`. Stored for a future blend of the
    /// value target between the real game result and the search's own
    /// estimate; not read by anything yet. Quantized on disk as an `i16` at
    /// [`ROOT_VALUE_SCALE`] (see that constant's doc comment for the exact
    /// round trip); despite the name, this is [`GumbelReport::best_value`],
    /// not [`GumbelReport::root_value`] (the latter is the evaluator's raw,
    /// pre-search opinion and never changes as the search budget grows --
    /// the field name here follows this dataset's own naming, not
    /// `tk-search`'s two similarly named fields).
    pub root_value: f32,
    /// Bits of per-position status. Always `0` today. See
    /// [`FLAG_PCR_LOW_PLAYOUTS`].
    pub flags: u8,
}

/// Reserved flag bit of [`Record::flags`] for a future *playout cap
/// randomization* scheme (a fraction of moves searched with a much smaller
/// simulation budget than the rest, to cut self-play cost without losing the
/// occasional full-strength search a network needs to learn from): out of
/// scope for Fase 7 (`docs/plans/fase-7.md`, table "Lo que queda fuera de
/// alcance"). No writer in this codebase sets this bit yet; it exists so a
/// future writer can start setting it without another format-version bump.
///
/// `#[allow(dead_code)]`: nothing in `bin/main`'s reachable code sets or
/// reads this bit today (only this module's own tests exercise it), and
/// `tk-selfplay` is a binary crate, so `pub` alone does not exempt an
/// otherwise-unused item from `dead_code` the way it would in a library.
#[allow(dead_code)]
pub const FLAG_PCR_LOW_PLAYOUTS: u8 = 1 << 0;

/// Why a dataset file could not be written or read.
#[derive(Debug)]
pub enum DatasetError {
    /// Could not read or write the file.
    Io(String),
    /// The file does not start with the expected magic bytes: it is not a
    /// `tk-selfplay` dataset (e.g. it is a `tk_nnue::dataset` file, or
    /// something unrelated entirely).
    BadMagic,
    /// The file is shorter than its declared header or body.
    Truncated {
        /// Bytes the header/body declared.
        expected: usize,
        /// Bytes actually found.
        found: usize,
    },
    /// The header's format version is not one this binary can read.
    UnsupportedVersion(u32),
    /// The header's rule-set byte is not a known [`RulesetTag`].
    UnknownRuleset(u8),
    /// The header's `input_len` does not match [`INPUT_LEN`]: this file was
    /// written by a different version of the input encoding.
    InputLenMismatch {
        /// Length `tk_nnue::encoding` produces today.
        expected: u32,
        /// Length declared by the file.
        found: u32,
    },
    /// The header's `policy_len` does not match [`MAX_PITS_PER_SIDE`]: this
    /// file was written by a build with a different board size ceiling.
    PolicyLenMismatch {
        /// Length `tk_core::MAX_PITS_PER_SIDE` is today.
        expected: u32,
        /// Length declared by the file.
        found: u32,
    },
    /// `header.record_count` cannot possibly describe a real body: either
    /// `record_count * RECORD_LEN` overflows `u64`, or the resulting byte
    /// count does not fit in a `usize` on this platform (same rationale as
    /// `tk_nnue::dataset::DatasetError::HeaderOutOfRange`).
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
            DatasetError::BadMagic => {
                write!(f, "not a tk-selfplay dataset file (bad magic)")
            }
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
            DatasetError::PolicyLenMismatch { expected, found } => write!(
                f,
                "dataset policy length mismatch: this build expects {expected}-value policies, file declares {found}"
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

/// Quantizes a [`Record::root_value`] to the `i16` this format stores on
/// disk (see [`ROOT_VALUE_SCALE`]'s doc comment for the exact formula).
fn quantize_root_value(v: f32) -> i16 {
    (v.clamp(-1.0, 1.0) * ROOT_VALUE_SCALE).round() as i16
}

/// Serialises one record into `out` (little-endian, [`RECORD_LEN`] bytes).
fn write_record(out: &mut Vec<u8>, record: &Record) {
    for &x in &record.input {
        out.extend_from_slice(&x.to_le_bytes());
    }
    for &x in &record.policy {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out.extend_from_slice(&record.result.to_le_bytes());
    out.extend_from_slice(&record.margin.to_le_bytes());
    out.extend_from_slice(&record.ply.to_le_bytes());
    out.extend_from_slice(&record.game_id.to_le_bytes());
    out.extend_from_slice(&quantize_root_value(record.root_value).to_le_bytes());
    out.push(record.flags);
}

/// Deserialises one record from a [`RECORD_LEN`]-byte slice. Test-only, like
/// [`read_dataset`] (its only caller): production reads only ever go through
/// [`read_header`], which never parses individual records.
#[cfg(test)]
fn read_record(bytes: &[u8]) -> Record {
    debug_assert_eq!(bytes.len(), RECORD_LEN);
    let mut input = [0f32; INPUT_LEN];
    for (i, chunk) in bytes[..INPUT_LEN * 4].as_chunks::<4>().0.iter().enumerate() {
        input[i] = f32::from_le_bytes(*chunk);
    }
    let policy_bytes = &bytes[INPUT_LEN * 4..INPUT_LEN * 4 + MAX_PITS_PER_SIDE * 4];
    let mut policy = [0f32; MAX_PITS_PER_SIDE];
    for (i, chunk) in policy_bytes.as_chunks::<4>().0.iter().enumerate() {
        policy[i] = f32::from_le_bytes(*chunk);
    }
    let tail = &bytes[INPUT_LEN * 4 + MAX_PITS_PER_SIDE * 4..];
    let result = i16::from_le_bytes(tail[0..2].try_into().expect("2 bytes"));
    let margin = i16::from_le_bytes(tail[2..4].try_into().expect("2 bytes"));
    let ply = u16::from_le_bytes(tail[4..6].try_into().expect("2 bytes"));
    let game_id = u32::from_le_bytes(tail[6..10].try_into().expect("4 bytes"));
    let root_value_raw = i16::from_le_bytes(tail[10..12].try_into().expect("2 bytes"));
    let flags = tail[12];
    Record {
        input,
        policy,
        result,
        margin,
        ply,
        game_id,
        root_value: f32::from(root_value_raw) / ROOT_VALUE_SCALE,
        flags,
    }
}

/// Maps any [`std::io::Error`] to [`DatasetError::Io`].
fn io_err(e: std::io::Error) -> DatasetError {
    DatasetError::Io(e.to_string())
}

/// Parses and validates the fixed [`HEADER_LEN`]-byte header, without
/// touching the body: magic, format version, [`RulesetTag`], and
/// input/policy vector lengths. Shared by [`read_header`] and (in tests)
/// [`read_dataset`] so the two agree on every header-level error by
/// construction.
fn parse_header(bytes: &[u8; HEADER_LEN]) -> Result<Header, DatasetError> {
    if bytes[0..4] != MAGIC {
        return Err(DatasetError::BadMagic);
    }
    let version = u32::from_le_bytes(bytes[4..8].try_into().expect("4 bytes"));
    if version != FORMAT_VERSION {
        return Err(DatasetError::UnsupportedVersion(version));
    }
    let ruleset = RulesetTag::from_byte(bytes[8]).ok_or(DatasetError::UnknownRuleset(bytes[8]))?;
    let input_len = u32::from_le_bytes(bytes[9..13].try_into().expect("4 bytes"));
    if input_len as usize != INPUT_LEN {
        return Err(DatasetError::InputLenMismatch {
            expected: INPUT_LEN as u32,
            found: input_len,
        });
    }
    let policy_len = u32::from_le_bytes(bytes[13..17].try_into().expect("4 bytes"));
    if policy_len as usize != MAX_PITS_PER_SIDE {
        return Err(DatasetError::PolicyLenMismatch {
            expected: MAX_PITS_PER_SIDE as u32,
            found: policy_len,
        });
    }
    let record_count = u64::from_le_bytes(bytes[17..25].try_into().expect("8 bytes"));
    let checksum = u32::from_le_bytes(bytes[25..29].try_into().expect("4 bytes"));
    Ok(Header {
        version,
        ruleset,
        input_len,
        policy_len,
        record_count,
        checksum,
    })
}

/// The body length in bytes `header.record_count` declares, or
/// [`DatasetError::HeaderOutOfRange`] if `record_count * RECORD_LEN`
/// overflows `u64` or does not fit in a `usize` on this platform (a corrupt
/// or adversarial header).
fn expected_body_len(header: &Header) -> Result<usize, DatasetError> {
    header
        .record_count
        .checked_mul(RECORD_LEN as u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or(DatasetError::HeaderOutOfRange {
            record_count: header.record_count,
        })
}

/// Writes `records` to `path` as a dataset file with a fresh header, in a
/// single streaming pass: the header is written first with a zeroed
/// checksum placeholder, then every record is serialised straight to the
/// (buffered) file one at a time while its CRC-32 accumulates, and finally
/// the writer seeks back to overwrite the placeholder with the real
/// checksum. This never holds the whole serialised body (nor a second copy
/// of it) in memory at once, unlike building it up in a `Vec<u8>` first --
/// the on-disk bytes are identical either way. Creates any missing parent
/// directories first: the conventional path
/// (`experiments/datasets/<ruleset>/...`, ADR 0016 D5) may not exist yet.
///
/// # Errors
///
/// [`DatasetError::Io`] if the parent directories or the file cannot be
/// created/written/seeked.
pub fn write_dataset(
    path: impl AsRef<Path>,
    ruleset: RulesetTag,
    records: &[Record],
) -> Result<(), DatasetError> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(io_err)?;
        }
    }
    let file = std::fs::File::create(path).map_err(io_err)?;
    let mut writer = BufWriter::new(file);

    writer.write_all(&MAGIC).map_err(io_err)?;
    writer
        .write_all(&FORMAT_VERSION.to_le_bytes())
        .map_err(io_err)?;
    writer.write_all(&[ruleset.to_byte()]).map_err(io_err)?;
    writer
        .write_all(&(INPUT_LEN as u32).to_le_bytes())
        .map_err(io_err)?;
    writer
        .write_all(&(MAX_PITS_PER_SIDE as u32).to_le_bytes())
        .map_err(io_err)?;
    writer
        .write_all(&(records.len() as u64).to_le_bytes())
        .map_err(io_err)?;
    // The checksum is not known until the whole body has streamed past;
    // reserve its 4 bytes as zero here and come back for them below.
    writer.write_all(&0u32.to_le_bytes()).map_err(io_err)?;

    let mut crc = Crc32::new();
    let mut record_buf = Vec::with_capacity(RECORD_LEN);
    for record in records {
        record_buf.clear();
        write_record(&mut record_buf, record);
        writer.write_all(&record_buf).map_err(io_err)?;
        crc.update(&record_buf);
    }
    let checksum = crc.finish();

    let mut file = writer
        .into_inner()
        .map_err(|e| DatasetError::Io(e.into_error().to_string()))?;
    file.seek(SeekFrom::Start(CHECKSUM_OFFSET as u64))
        .map_err(io_err)?;
    file.write_all(&checksum.to_le_bytes()).map_err(io_err)?;
    file.flush().map_err(io_err)
}

/// Reads and validates the header of a dataset file written by
/// [`write_dataset`] against its body, without materialising the body's
/// records: the header and the body's length and CRC-32 are checked by
/// streaming the file in fixed-size chunks, so peak memory is one small
/// buffer regardless of dataset size. This is the check `tk-selfplay`'s
/// `main` runs on its own freshly written output (full record parsing is
/// for Python, offline, and for [`read_dataset`] in tests).
///
/// # Errors
///
/// [`DatasetError::Io`] if the file cannot be read, [`DatasetError::BadMagic`]
/// if it does not start with the `TKSP` magic, [`DatasetError::Truncated`] if
/// it is shorter or longer than its declared header and body,
/// [`DatasetError::UnsupportedVersion`] / [`DatasetError::UnknownRuleset`] if
/// the header is not one this binary recognises,
/// [`DatasetError::InputLenMismatch`] / [`DatasetError::PolicyLenMismatch`]
/// if the file was encoded with different input/policy lengths than this
/// build's, [`DatasetError::HeaderOutOfRange`] if `header.record_count` is so
/// large that `record_count * RECORD_LEN` cannot be a real byte length (a
/// corrupt or adversarial header), and [`DatasetError::ChecksumMismatch`] if
/// the body does not match the stored CRC-32 (corruption).
pub fn read_header(path: impl AsRef<Path>) -> Result<Header, DatasetError> {
    let path = path.as_ref();
    let total_len = std::fs::metadata(path).map_err(io_err)?.len();
    if total_len < HEADER_LEN as u64 {
        return Err(DatasetError::Truncated {
            expected: HEADER_LEN,
            found: usize::try_from(total_len).unwrap_or(usize::MAX),
        });
    }

    let file = std::fs::File::open(path).map_err(io_err)?;
    let mut reader = BufReader::new(file);
    let mut header_bytes = [0u8; HEADER_LEN];
    reader.read_exact(&mut header_bytes).map_err(io_err)?;
    let header = parse_header(&header_bytes)?;
    let expected_body_len = expected_body_len(&header)? as u64;

    let actual_body_len = total_len - HEADER_LEN as u64;
    if actual_body_len != expected_body_len {
        return Err(DatasetError::Truncated {
            expected: HEADER_LEN + expected_body_len as usize,
            found: usize::try_from(total_len).unwrap_or(usize::MAX),
        });
    }

    let mut crc = Crc32::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = reader.read(&mut chunk).map_err(io_err)?;
        if n == 0 {
            break;
        }
        crc.update(&chunk[..n]);
    }
    let computed = crc.finish();
    if computed != header.checksum {
        return Err(DatasetError::ChecksumMismatch {
            expected: header.checksum,
            computed,
        });
    }

    Ok(header)
}

/// Reads and fully parses a dataset file written by [`write_dataset`],
/// including every record. Test-only: `tk-selfplay`'s own `main` only needs
/// [`read_header`] (record parsing is Python's job, offline); this is kept
/// `pub(crate)` so both this module's tests and `main`'s own end-to-end
/// `run` -> `write_dataset` -> `read_dataset` test can assert on parsed
/// record content.
///
/// # Errors
///
/// Same as [`read_header`].
#[cfg(test)]
pub(crate) fn read_dataset(path: impl AsRef<Path>) -> Result<(Header, Vec<Record>), DatasetError> {
    let mut raw = Vec::new();
    std::fs::File::open(path)
        .and_then(|mut f| f.read_to_end(&mut raw))
        .map_err(io_err)?;

    if raw.len() < HEADER_LEN {
        return Err(DatasetError::Truncated {
            expected: HEADER_LEN,
            found: raw.len(),
        });
    }
    let header_bytes: [u8; HEADER_LEN] = raw[0..HEADER_LEN].try_into().expect("checked above");
    let header = parse_header(&header_bytes)?;
    let expected_body_len = expected_body_len(&header)?;

    let body = &raw[HEADER_LEN..];
    if body.len() != expected_body_len {
        return Err(DatasetError::Truncated {
            expected: HEADER_LEN + expected_body_len,
            found: raw.len(),
        });
    }

    let computed = crc32(body);
    if computed != header.checksum {
        return Err(DatasetError::ChecksumMismatch {
            expected: header.checksum,
            computed,
        });
    }

    let records = body
        .as_chunks::<RECORD_LEN>()
        .0
        .iter()
        .map(|chunk| read_record(chunk))
        .collect();

    Ok((header, records))
}

/// Running CRC-32 (IEEE 802.3, polynomial `0xEDB88320`, reflected) state, the
/// same checksum used by `zip`/`gzip`, computed incrementally over
/// [`update`](Crc32::update) calls so [`write_dataset`]/[`read_header`] never
/// need the whole body in memory at once to check it. A deliberate duplicate
/// of `tk_nnue::dataset`'s private `crc32` (see this module's doc comment):
/// not shared, since `bins/` cannot reach that crate's private function and
/// the algorithm is short enough to own twice.
struct Crc32 {
    state: u32,
}

impl Crc32 {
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

    fn new() -> Self {
        Crc32 { state: 0xFFFF_FFFF }
    }

    fn update(&mut self, data: &[u8]) {
        let table = Self::table();
        for &byte in data {
            let idx = ((self.state ^ u32::from(byte)) & 0xFF) as usize;
            self.state = table[idx] ^ (self.state >> 8);
        }
    }

    fn finish(self) -> u32 {
        !self.state
    }
}

/// One-shot CRC-32 over a byte slice already fully in memory (test helper
/// around [`Crc32`]; [`write_dataset`]/[`read_header`] use [`Crc32`]
/// directly so they never need to hold the whole body at once).
#[cfg(test)]
fn crc32(data: &[u8]) -> u32 {
    let mut crc = Crc32::new();
    crc.update(data);
    crc.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(tag: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "tk-selfplay-{tag}-{}-{}.tkds",
            std::process::id(),
            line!()
        ))
    }

    fn sample_record(seed: f32, ply: u16) -> Record {
        let mut input = [0f32; INPUT_LEN];
        for (i, x) in input.iter_mut().enumerate() {
            *x = seed + i as f32 * 0.5;
        }
        let mut policy = [0f32; MAX_PITS_PER_SIDE];
        for (i, p) in policy.iter_mut().enumerate() {
            *p = (i as f32) / (MAX_PITS_PER_SIDE as f32);
        }
        Record {
            input,
            policy,
            result: 1,
            margin: 12,
            ply,
            game_id: 0,
            root_value: 0.0,
            flags: 0,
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
        let records = vec![sample_record(1.0, 0), sample_record(-3.5, 1)];

        write_dataset(&path, RulesetTag::Bestemshi, &records).expect("write");
        let (header, read_records) = read_dataset(&path).expect("read");

        assert_eq!(header.version, FORMAT_VERSION);
        assert_eq!(header.ruleset, RulesetTag::Bestemshi);
        assert_eq!(header.input_len, INPUT_LEN as u32);
        assert_eq!(header.policy_len, MAX_PITS_PER_SIDE as u32);
        assert_eq!(header.record_count, records.len() as u64);
        assert_eq!(read_records, records);

        std::fs::remove_file(&path).ok();
    }

    /// Fase 7, Bloque C, sub-paso C3: the three fields added in format
    /// version 2 (`game_id`, `root_value`, `flags`) round-trip through disk,
    /// and [`read_header`]/[`read_dataset`] both report `version == 2`.
    #[test]
    fn round_trip_preserves_the_new_v2_fields() {
        let path = temp_path("v2-fields");
        let mut records = vec![sample_record(1.0, 0), sample_record(-2.0, 1)];
        records[0].game_id = 7;
        records[0].root_value = 0.4321;
        records[0].flags = FLAG_PCR_LOW_PLAYOUTS;
        records[1].game_id = 7;
        records[1].root_value = -1.0;
        records[1].flags = 0;

        write_dataset(&path, RulesetTag::Kazakh, &records).expect("write");
        let (header, read_records) = read_dataset(&path).expect("read");
        let header_only = read_header(&path).expect("read_header");

        assert_eq!(header.version, 2);
        assert_eq!(header_only.version, 2);
        assert_eq!(read_records[0].game_id, 7);
        assert_eq!(read_records[1].game_id, 7);
        assert!((read_records[0].root_value - 0.4321).abs() <= 1e-4);
        assert!((read_records[1].root_value - (-1.0)).abs() <= 1e-4);
        assert_eq!(read_records[0].flags, FLAG_PCR_LOW_PLAYOUTS);
        assert_eq!(read_records[1].flags, 0);

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_flipped_byte_in_the_body_is_detected() {
        let path = temp_path("corrupt");
        let records = vec![sample_record(2.0, 0)];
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
    fn a_bad_magic_is_rejected() {
        let path = temp_path("bad-magic");
        let records = vec![sample_record(0.0, 0)];
        write_dataset(&path, RulesetTag::Kyrgyz, &records).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        raw[0..4].copy_from_slice(b"NOPE");
        std::fs::write(&path, &raw).expect("rewrite with bad magic");

        let err = read_dataset(&path).unwrap_err();
        assert!(matches!(err, DatasetError::BadMagic));

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn an_unsupported_version_is_rejected() {
        let path = temp_path("bad-version");
        let records = vec![sample_record(0.0, 0)];
        write_dataset(&path, RulesetTag::Kozdatu, &records).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        raw[4..8].copy_from_slice(&99u32.to_le_bytes());
        std::fs::write(&path, &raw).expect("rewrite with bad version");

        let err = read_dataset(&path).unwrap_err();
        assert!(matches!(err, DatasetError::UnsupportedVersion(99)));

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn an_unknown_ruleset_byte_is_rejected() {
        let path = temp_path("bad-ruleset");
        let records = vec![sample_record(0.0, 0)];
        write_dataset(&path, RulesetTag::Bestemshi, &records).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        raw[8] = 200;
        std::fs::write(&path, &raw).expect("rewrite with bad ruleset byte");

        let err = read_dataset(&path).unwrap_err();
        assert!(matches!(err, DatasetError::UnknownRuleset(200)));
        let err = read_header(&path).unwrap_err();
        assert!(matches!(err, DatasetError::UnknownRuleset(200)));

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_truncated_body_is_rejected() {
        let path = temp_path("truncated");
        let records = vec![sample_record(1.0, 0), sample_record(2.0, 1)];
        write_dataset(&path, RulesetTag::Kazakh, &records).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        raw.truncate(raw.len() - 3);
        std::fs::write(&path, &raw).expect("rewrite truncated");

        let err = read_dataset(&path).unwrap_err();
        assert!(matches!(err, DatasetError::Truncated { .. }));
        let err = read_header(&path).unwrap_err();
        assert!(matches!(err, DatasetError::Truncated { .. }));

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_record_count_out_of_range_is_rejected() {
        let path = temp_path("out-of-range");
        let records = vec![sample_record(0.0, 0)];
        write_dataset(&path, RulesetTag::Kazakh, &records).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        raw[17..25].copy_from_slice(&u64::MAX.to_le_bytes());
        std::fs::write(&path, &raw).expect("rewrite with absurd record_count");

        let err = read_dataset(&path).unwrap_err();
        assert!(matches!(err, DatasetError::HeaderOutOfRange { .. }));
        let err = read_header(&path).unwrap_err();
        assert!(matches!(err, DatasetError::HeaderOutOfRange { .. }));

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn an_input_len_mismatch_is_rejected() {
        let path = temp_path("bad-input-len");
        let records = vec![sample_record(0.0, 0)];
        write_dataset(&path, RulesetTag::Kazakh, &records).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        raw[9..13].copy_from_slice(&(INPUT_LEN as u32 + 1).to_le_bytes());
        std::fs::write(&path, &raw).expect("rewrite with bad input_len");

        let err = read_dataset(&path).unwrap_err();
        assert!(matches!(
            err,
            DatasetError::InputLenMismatch { found, .. } if found == INPUT_LEN as u32 + 1
        ));
        let err = read_header(&path).unwrap_err();
        assert!(matches!(err, DatasetError::InputLenMismatch { .. }));

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_policy_len_mismatch_is_rejected() {
        let path = temp_path("bad-policy-len");
        let records = vec![sample_record(0.0, 0)];
        write_dataset(&path, RulesetTag::Kazakh, &records).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        raw[13..17].copy_from_slice(&(MAX_PITS_PER_SIDE as u32 + 1).to_le_bytes());
        std::fs::write(&path, &raw).expect("rewrite with bad policy_len");

        let err = read_dataset(&path).unwrap_err();
        assert!(matches!(
            err,
            DatasetError::PolicyLenMismatch { found, .. } if found == MAX_PITS_PER_SIDE as u32 + 1
        ));
        let err = read_header(&path).unwrap_err();
        assert!(matches!(err, DatasetError::PolicyLenMismatch { .. }));

        std::fs::remove_file(&path).ok();
    }

    /// Path to the `.tkds` fixture shared with `python/az/tests` (see
    /// `python/az/tests/fixtures/README.md` for the exact command that
    /// generated it): a *real* file written by `write_dataset` through
    /// `tk-selfplay`'s own binary, not fabricated by a test helper on either
    /// side. Anchors both the Rust and the Python readers against the same
    /// bytes, so a layout disagreement between the two independent
    /// implementations (e.g. swapping `result`/`margin`, both `i16`) shows up
    /// as a concrete, wrong value here rather than as two readers each
    /// passing only against themselves.
    /// The `.tkds` v2 fixture shared with the Python reader.
    ///
    /// Its v1 sibling (`selfplay-fixture.tkds`, same seed and parameters) is
    /// deliberately kept next to it and frozen: `python/az/dataset.py` still
    /// reads both versions, and that older file is the only real -- not
    /// synthetic -- artefact proving it. This reader accepts `FORMAT_VERSION`
    /// only, so the Rust side of the contract anchors on the v2 file.
    fn shared_fixture_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../python/az/tests/fixtures/selfplay-fixture-v2.tkds")
    }

    #[test]
    fn the_shared_python_fixture_has_the_expected_shape() {
        let (header, records) = read_dataset(shared_fixture_path()).expect("read fixture");

        assert_eq!(header.version, FORMAT_VERSION);
        assert_eq!(header.record_count, 156);
        assert_eq!(header.ruleset, RulesetTag::Bestemshi);
        assert_eq!(header.input_len, INPUT_LEN as u32);
        assert_eq!(header.policy_len, MAX_PITS_PER_SIDE as u32);
        assert_eq!(records.len(), 156);
    }

    #[test]
    fn the_shared_python_fixtures_record_0_matches_known_values() {
        let (_, records) = read_dataset(shared_fixture_path()).expect("read fixture");
        let record = &records[0];

        let expected_input_head = [0.1f32, 0.0, 0.0, 0.0, 0.0];
        for (got, want) in record.input[..5].iter().zip(expected_input_head) {
            assert!((got - want).abs() < 1e-6, "got {got}, want {want}");
        }
        let expected_policy = [
            2.6749929e-17,
            1.0,
            6.208_071e-10,
            2.228_571e-16,
            1.0484846e-8,
            0.0,
            0.0,
            0.0,
            0.0,
        ];
        for (got, want) in record.policy.iter().zip(expected_policy) {
            assert!((got - want).abs() < 1e-6, "got {got}, want {want}");
        }
        // The real anchor: if `result`/`margin` were swapped on either side
        // of this contract (both `i16`, so no type/length check would catch
        // it), these exact assertions are what goes red.
        assert_eq!(record.result, -1);
        assert_eq!(record.margin, -6);
        assert_eq!(record.ply, 0);
        // v2 fields. The first position of the first game: game 0, ply 0.
        assert_eq!(record.game_id, 0);
        assert_eq!(record.flags, 0);
        assert!(
            record.root_value.abs() <= 1.0,
            "root_value out of range: {}",
            record.root_value
        );
    }

    #[test]
    fn the_shared_python_fixtures_record_1_matches_known_values() {
        let (_, records) = read_dataset(shared_fixture_path()).expect("read fixture");
        let record = &records[1];

        let expected_input_head = [0.12f32, 0.0, 0.0, 0.0, 0.0];
        for (got, want) in record.input[..5].iter().zip(expected_input_head) {
            assert!((got - want).abs() < 1e-6, "got {got}, want {want}");
        }
        let expected_policy = [
            2.990_7e-6,
            0.0,
            0.9999963,
            7.277_292e-7,
            2.6123995e-13,
            0.0,
            0.0,
            0.0,
            0.0,
        ];
        for (got, want) in record.policy.iter().zip(expected_policy) {
            assert!((got - want).abs() < 1e-6, "got {got}, want {want}");
        }
        assert_eq!(record.result, 1);
        assert_eq!(record.margin, 6);
        assert_eq!(record.ply, 1);
        assert_eq!(record.game_id, 0);
        assert_eq!(record.flags, 0);
    }

    #[test]
    fn the_shared_python_fixtures_last_record_matches_known_values() {
        let (_, records) = read_dataset(shared_fixture_path()).expect("read fixture");
        let record = records.last().expect("fixture has records");

        let expected_input_head = [0.02f32, 0.0, 1.0, 0.0, 0.0];
        for (got, want) in record.input[..5].iter().zip(expected_input_head) {
            assert!((got - want).abs() < 1e-6, "got {got}, want {want}");
        }
        let expected_policy = [
            1.0 / 3.0,
            0.0,
            1.0 / 3.0,
            1.0 / 3.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        ];
        for (got, want) in record.policy.iter().zip(expected_policy) {
            assert!((got - want).abs() < 1e-6, "got {got}, want {want}");
        }
        assert_eq!(record.result, 1);
        assert_eq!(record.margin, 2);
        assert_eq!(record.ply, 66);
        // The last position of the last of the three games in the fixture.
        assert_eq!(record.game_id, 2);
        assert_eq!(record.flags, 0);
    }

    #[test]
    fn read_header_matches_read_datasets_header_on_a_healthy_file() {
        let path = temp_path("header-only");
        let records = vec![sample_record(1.0, 0), sample_record(-2.0, 1)];
        write_dataset(&path, RulesetTag::Bestemshi, &records).expect("write");

        let header_only = read_header(&path).expect("read_header");
        let (header_full, _) = read_dataset(&path).expect("read_dataset");
        assert_eq!(header_only, header_full);

        std::fs::remove_file(&path).ok();
    }
}
