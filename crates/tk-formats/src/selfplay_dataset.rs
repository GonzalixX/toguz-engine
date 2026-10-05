//! On-disk format for a `tk-selfplay` self-play dataset (ADR 0016 D5).
//!
//! Same spirit and layout as [`crate::nnue_dataset`] (ADR 0015 D1): a small
//! header followed by a flat sequence of fixed-size records, each holding an
//! already-encoded input vector ([`tk_nnue::az_encoding::encode_az`], or
//! [`tk_nnue::encoding::encode`] in older files) plus its
//! training labels, closed with a CRC-32 checksum of the body. Deliberately
//! *not* the same format: ADR 0016 D5 fixes this dataset's shape as "policy
//! target + result + margin", not NNUE's "eval score + game result +
//! tablebase value", and neither `tk-search` nor `tk-net` ever need to read
//! it back (only Python does, offline). The two formats do share this crate
//! (`tk-formats`), though: both are read from Python (`python/tkformats`),
//! and both used to duplicate the same header/CRC-32/truncation plumbing
//! before it moved here.
//!
//! The self-play format uses the `.tksp` extension while the NNUE format
//! keeps `.tkds`, but both live under the same
//! `data/datasets/<ruleset>/` directory (ADR 0016 D5), so a 4-byte
//! magic (`TKSP`, absent from [`crate::nnue_dataset`]) is added at the very
//! front: feeding a self-play dataset to the NNUE reader, or vice versa,
//! must fail loudly as "wrong magic" rather than silently succeed on a
//! record layout that happens to overlap in size, or worse, silently
//! misparse a shorter/longer body into garbage.
//!
//! The CRC-32 used to close the body is `tk_core::checksum`'s shared
//! implementation, fed incrementally through `tk_core::checksum::Crc32` so
//! [`write_dataset`]/[`read_header`] never need the whole body in memory at
//! once.
//!
//! # Input width
//!
//! The header's `input_len` field declares the width of every record's
//! input vector, which is either [`INPUT_LEN`] (the base 237-value encoding)
//! or [`AZ_INPUT_LEN`] (the self-contained `az` encoding with per-move
//! features, roadmap 3.8): the record size is computed from it, and
//! [`write_dataset`] takes it explicitly. The layout did not change (the
//! field has always been in the header), so [`FORMAT_VERSION`] stays `2` and
//! the 237-wide files already on disk stay readable. `tk-selfplay` now
//! writes [`AZ_INPUT_LEN`]-wide records.

use std::fmt;
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

use tk_core::checksum::Crc32;
use tk_core::MAX_PITS_PER_SIDE;
use tk_nnue::az_encoding::AZ_INPUT_LEN;
use tk_nnue::encoding::INPUT_LEN;

/// Magic bytes at the very start of every file this module writes.
const MAGIC: [u8; 4] = *b"TKSP";

/// Format version written by [`write_dataset`]. Bump on any incompatible
/// change to the header or record layout (including a change to
/// [`MAX_PITS_PER_SIDE`] itself, guarded by
/// [`DatasetError::PolicyLenMismatch`]; the input width is declared per file,
/// see the module documentation).
///
/// `2` (Fase 7, Bloque C, sub-paso C3, `docs/history/fase-7.md`): the record
/// grew three fields (`game_id`, `root_value`, `flags`, see [`Record`]'s doc
/// comments) on top of version 1's `input`/`policy`/`result`/`margin`/`ply`.
/// The header itself did not change shape, only this number.
///
/// Roadmap 3.8 widened the allowed `input_len` (see the module
/// documentation) without touching the layout, so the number stays.
pub const FORMAT_VERSION: u32 = 2;

/// Byte offset of the checksum field within the header: magic (4) + version
/// (4) + ruleset tag (1) + input length (4) + policy length (4) + record
/// count (8).
const CHECKSUM_OFFSET: usize = 4 + 4 + 1 + 4 + 4 + 8;

/// Size in bytes of the fixed-length header written before the body: magic
/// (4) + version (4) + ruleset tag (1) + input length (4) + policy length
/// (4) + record count (8) + checksum (4).
pub const HEADER_LEN: usize = CHECKSUM_OFFSET + 4;

/// Size in bytes of one on-disk record (format version 2) whose input holds
/// `input_len` values: `input_len` little-endian `f32` input values,
/// `MAX_PITS_PER_SIDE` little-endian `f32` policy values, then `result`,
/// `margin`, `ply`, `game_id`, `root_value` (quantized, see
/// [`Record::root_value`]) and `flags`, each little-endian (`i16`, `i16`,
/// `u16`, `u32`, `i16`, `u8`), in that exact order.
const fn record_len(input_len: usize) -> usize {
    input_len * 4 + MAX_PITS_PER_SIDE * 4 + 2 + 2 + 2 + 4 + 2 + 1
}

/// Whether `input_len` is a width this format accepts: [`INPUT_LEN`] or
/// [`AZ_INPUT_LEN`].
const fn is_supported_input_len(input_len: usize) -> bool {
    input_len == INPUT_LEN || input_len == AZ_INPUT_LEN
}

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
/// A deliberate duplicate of `crate::nnue_dataset::RulesetTag` (same four
/// values, same byte assignment, same tie-break comment below), even though
/// both now live in this crate (unlike the CRC-32 checksum both writers use,
/// which is common enough and self-contained enough to live in
/// `tk_core::checksum` instead): adding a variant for a new ruleset to a
/// shared enum would silently change which tag bytes the *other* format's
/// `from_byte` accepts, since both would derive their byte assignment from
/// the same variant order. The same duplication is deliberate precedent in
/// `tk_book::format::RulesetTag` and `tk_tablebase::format::RulesetTag`.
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
    /// resolved by cuenta propia, same as `crate::nnue_dataset::RulesetTag`.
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
    /// Length of the encoded input vector in every record:
    /// `tk_nnue::encoding::INPUT_LEN` (the NNUE encoding, older files) or
    /// `tk_nnue::az_encoding::AZ_INPUT_LEN` (`encode_az`).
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
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    /// The encoded input vector: `tk_nnue::az_encoding::encode_az`
    /// ([`AZ_INPUT_LEN`] values) or `tk_nnue::encoding::encode`
    /// ([`INPUT_LEN`] values). Every record of one file has the length the
    /// header declares.
    pub input: Vec<f32>,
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
    /// and as `crate::nnue_dataset::Record::game_result`).
    pub margin: i16,
    /// Ply number of this position within its game (`0` = the initial
    /// position). Not part of ADR 0016 D5's original record shape; added so
    /// `docs/history/fase-5.md` §Risks's per-game-phase loss can be computed
    /// straight from the dataset in Python, without replaying every game.
    pub ply: u16,
    /// Index of the game (within the `tk-selfplay` run that wrote this file)
    /// this position was sampled from. Exists so training can split
    /// train/validation by whole game rather than by loose position: the
    /// positions of one game are strongly correlated, and scattering them
    /// across both splits inflates the validation metric (Fase 7, Bloque C,
    /// sub-paso C3, `docs/history/fase-7.md`).
    pub game_id: u32,
    /// `tk_search::mcts::GumbelReport::best_value` at this position: the
    /// search's own value for the surviving move, from the point of view of
    /// whoever is to move, in `[-1, 1]`. Stored for a future blend of the
    /// value target between the real game result and the search's own
    /// estimate; not read by anything yet. Quantized on disk as an `i16` at
    /// [`ROOT_VALUE_SCALE`] (see that constant's doc comment for the exact
    /// round trip); despite the name, this is `tk_search::mcts::GumbelReport::best_value`,
    /// not `tk_search::mcts::GumbelReport::root_value` (the latter is the evaluator's raw,
    /// pre-search opinion and never changes as the search budget grows --
    /// the field name here follows this dataset's own naming, not
    /// `tk-search`'s two similarly named fields; this crate does not depend
    /// on `tk-search`, so these are plain code spans, not doc links).
    pub root_value: f32,
    /// Bits of per-position status. Always `0` today. See
    /// [`FLAG_PCR_LOW_PLAYOUTS`].
    pub flags: u8,
}

/// Reserved flag bit of [`Record::flags`] for a future *playout cap
/// randomization* scheme (a fraction of moves searched with a much smaller
/// simulation budget than the rest, to cut self-play cost without losing the
/// occasional full-strength search a network needs to learn from): out of
/// scope for Fase 7 (`docs/history/fase-7.md`, table "Lo que queda fuera de
/// alcance"). No writer in this codebase sets this bit yet; it exists so a
/// future writer can start setting it without another format-version bump.
pub const FLAG_PCR_LOW_PLAYOUTS: u8 = 1 << 0;

/// Why a dataset file could not be written or read.
#[derive(Debug)]
pub enum DatasetError {
    /// Could not read or write the file.
    Io(String),
    /// The file does not start with the expected magic bytes: it is not a
    /// `tk-selfplay` dataset (e.g. it is a `crate::nnue_dataset` file, or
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
    /// The header's `input_len` (or, when writing, a record's input length)
    /// is neither [`INPUT_LEN`] nor [`AZ_INPUT_LEN`]: no encoding of this
    /// build produces it.
    UnsupportedInputLen {
        /// The unsupported length.
        found: u32,
    },
    /// While writing, a record's input length differs from the width the
    /// caller declared: one file holds one input width.
    RecordInputLenMismatch {
        /// The declared width.
        expected: u32,
        /// Length of the offending record's input.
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
    /// `record_count * record_len(input_len)` overflows `u64`, or the resulting byte
    /// count does not fit in a `usize` on this platform (same rationale as
    /// `crate::nnue_dataset::DatasetError::HeaderOutOfRange`).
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
            DatasetError::UnsupportedInputLen { found } => write!(
                f,
                "unsupported dataset input length {found}: this build encodes {INPUT_LEN}-value (`encode`) or {AZ_INPUT_LEN}-value (`encode_az`) inputs"
            ),
            DatasetError::RecordInputLenMismatch { expected, found } => write!(
                f,
                "a record has {found} input values but the dataset declares {expected}"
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

/// Serialises one record into `out` (little-endian,
/// `record_len(record.input.len())` bytes).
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

/// Deserialises one record whose input holds `input_len` values from a
/// `record_len(input_len)`-byte slice. Used only by
/// [`read_dataset`] (its only caller): `tk-selfplay`'s own production reads
/// only ever go through [`read_header`], which never parses individual
/// records.
fn read_record(bytes: &[u8], input_len: usize) -> Record {
    debug_assert_eq!(bytes.len(), record_len(input_len));
    let input: Vec<f32> = bytes[..input_len * 4]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|chunk| f32::from_le_bytes(*chunk))
        .collect();
    let policy_bytes = &bytes[input_len * 4..input_len * 4 + MAX_PITS_PER_SIDE * 4];
    let mut policy = [0f32; MAX_PITS_PER_SIDE];
    for (i, chunk) in policy_bytes.as_chunks::<4>().0.iter().enumerate() {
        policy[i] = f32::from_le_bytes(*chunk);
    }
    let tail = &bytes[input_len * 4 + MAX_PITS_PER_SIDE * 4..];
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
/// `read_dataset` so the two agree on every header-level error by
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
    if !is_supported_input_len(input_len as usize) {
        return Err(DatasetError::UnsupportedInputLen { found: input_len });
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
/// [`DatasetError::HeaderOutOfRange`] if `record_count * record_len(..)`
/// overflows `u64` or does not fit in a `usize` on this platform (a corrupt
/// or adversarial header).
fn expected_body_len(header: &Header) -> Result<usize, DatasetError> {
    header
        .record_count
        .checked_mul(record_len(header.input_len as usize) as u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or(DatasetError::HeaderOutOfRange {
            record_count: header.record_count,
        })
}

/// Writes `records` to `path` as a dataset file with a fresh header
/// declaring `input_len` ([`INPUT_LEN`] or [`AZ_INPUT_LEN`]), in a
/// single streaming pass: the header is written first with a zeroed
/// checksum placeholder, then every record is serialised straight to the
/// (buffered) file one at a time while its CRC-32 accumulates, and finally
/// the writer seeks back to overwrite the placeholder with the real
/// checksum. This never holds the whole serialised body (nor a second copy
/// of it) in memory at once, unlike building it up in a `Vec<u8>` first --
/// the on-disk bytes are identical either way. Creates any missing parent
/// directories first: the conventional path
/// (`data/datasets/<ruleset>/...`, ADR 0016 D5) may not exist yet.
///
/// # Errors
///
/// [`DatasetError::UnsupportedInputLen`] if `input_len` is neither
/// [`INPUT_LEN`] nor [`AZ_INPUT_LEN`],
/// [`DatasetError::RecordInputLenMismatch`] if a record's input is not
/// `input_len` values long (both checked before the file is created), [`DatasetError::Io`] if the parent directories or the file
/// cannot be created/written/seeked.
pub fn write_dataset(
    path: impl AsRef<Path>,
    ruleset: RulesetTag,
    input_len: usize,
    records: &[Record],
) -> Result<(), DatasetError> {
    let path = path.as_ref();
    if !is_supported_input_len(input_len) {
        return Err(DatasetError::UnsupportedInputLen {
            found: input_len as u32,
        });
    }
    if let Some(odd) = records.iter().find(|r| r.input.len() != input_len) {
        return Err(DatasetError::RecordInputLenMismatch {
            expected: input_len as u32,
            found: odd.input.len() as u32,
        });
    }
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
        .write_all(&(input_len as u32).to_le_bytes())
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
    let mut record_buf = Vec::with_capacity(record_len(input_len));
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
/// for Python, offline, and for `read_dataset` in tests).
///
/// # Errors
///
/// [`DatasetError::Io`] if the file cannot be read, [`DatasetError::BadMagic`]
/// if it does not start with the `TKSP` magic, [`DatasetError::Truncated`] if
/// it is shorter or longer than its declared header and body,
/// [`DatasetError::UnsupportedVersion`] / [`DatasetError::UnknownRuleset`] if
/// the header is not one this binary recognises,
/// [`DatasetError::UnsupportedInputLen`] / [`DatasetError::PolicyLenMismatch`]
/// if the file was encoded with input/policy lengths this build does not
/// know, [`DatasetError::HeaderOutOfRange`] if `header.record_count` is so
/// large that `record_count * record_len(..)` cannot be a real byte length (a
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
/// including every record. `tk-selfplay`'s own `main` only needs
/// [`read_header`] (record parsing is Python's job, offline); this is `pub`
/// so both this module's tests and `tk-selfplay`'s own end-to-end
/// `run` -> `write_dataset` -> `read_dataset` test (now living in
/// `bins/tk-selfplay`, an external crate to this one) can assert on parsed
/// record content.
///
/// # Errors
///
/// Same as [`read_header`].
pub fn read_dataset(path: impl AsRef<Path>) -> Result<(Header, Vec<Record>), DatasetError> {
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

    let computed = tk_core::checksum::crc32(body);
    if computed != header.checksum {
        return Err(DatasetError::ChecksumMismatch {
            expected: header.checksum,
            computed,
        });
    }

    let input_len = header.input_len as usize;
    let records = body
        .chunks_exact(record_len(input_len))
        .map(|chunk| read_record(chunk, input_len))
        .collect();

    Ok((header, records))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(tag: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "tk-selfplay-{tag}-{}-{}.tksp",
            std::process::id(),
            line!()
        ))
    }

    fn sample_record(seed: f32, ply: u16) -> Record {
        sample_record_with_width(seed, ply, INPUT_LEN)
    }

    fn sample_record_with_width(seed: f32, ply: u16, width: usize) -> Record {
        let input: Vec<f32> = (0..width).map(|i| seed + i as f32 * 0.5).collect();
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
    fn round_trip_preserves_header_and_records() {
        let path = temp_path("roundtrip");
        let records = vec![sample_record(1.0, 0), sample_record(-3.5, 1)];

        write_dataset(&path, RulesetTag::Bestemshi, INPUT_LEN, &records).expect("write");
        let (header, read_records) = read_dataset(&path).expect("read");

        assert_eq!(header.version, FORMAT_VERSION);
        assert_eq!(header.ruleset, RulesetTag::Bestemshi);
        assert_eq!(header.input_len, INPUT_LEN as u32);
        assert_eq!(header.policy_len, MAX_PITS_PER_SIDE as u32);
        assert_eq!(header.record_count, records.len() as u64);
        assert_eq!(read_records, records);

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn round_trip_at_both_input_widths() {
        for width in [INPUT_LEN, AZ_INPUT_LEN] {
            let path = temp_path("widths");
            let records = vec![
                sample_record_with_width(1.0, 0, width),
                sample_record_with_width(-3.5, 1, width),
            ];

            write_dataset(&path, RulesetTag::Kazakh, width, &records).expect("write");
            let expected_len = HEADER_LEN + records.len() * record_len(width);
            assert_eq!(
                std::fs::metadata(&path).expect("stat").len(),
                expected_len as u64
            );
            let (header, read_records) = read_dataset(&path).expect("read");
            let header_only = read_header(&path).expect("read_header");

            assert_eq!(header.input_len, width as u32);
            assert_eq!(header_only, header);
            assert_eq!(header.version, FORMAT_VERSION);
            assert_eq!(read_records, records);

            std::fs::remove_file(&path).ok();
        }
    }

    #[test]
    fn a_record_of_the_wrong_width_is_rejected_on_write() {
        let path = temp_path("wrong-width");
        let records = vec![
            sample_record_with_width(1.0, 0, AZ_INPUT_LEN),
            sample_record_with_width(2.0, 1, INPUT_LEN),
        ];
        let err = write_dataset(&path, RulesetTag::Kazakh, AZ_INPUT_LEN, &records).unwrap_err();
        assert!(matches!(
            err,
            DatasetError::RecordInputLenMismatch { expected, found }
                if expected == AZ_INPUT_LEN as u32 && found == INPUT_LEN as u32
        ));
        assert!(!path.exists(), "nothing is written for a rejected dataset");
    }

    #[test]
    fn an_unsupported_input_width_is_rejected_on_write() {
        let path = temp_path("odd-width");
        let width = INPUT_LEN + 1;
        let records = vec![sample_record_with_width(1.0, 0, width)];
        let err = write_dataset(&path, RulesetTag::Kazakh, width, &records).unwrap_err();
        assert!(matches!(
            err,
            DatasetError::UnsupportedInputLen { found } if found == width as u32
        ));
        assert!(!path.exists());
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

        write_dataset(&path, RulesetTag::Kazakh, INPUT_LEN, &records).expect("write");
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
        write_dataset(&path, RulesetTag::Kazakh, INPUT_LEN, &records).expect("write");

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
        write_dataset(&path, RulesetTag::Kyrgyz, INPUT_LEN, &records).expect("write");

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
        write_dataset(&path, RulesetTag::Kozdatu, INPUT_LEN, &records).expect("write");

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
        write_dataset(&path, RulesetTag::Bestemshi, INPUT_LEN, &records).expect("write");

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
        write_dataset(&path, RulesetTag::Kazakh, INPUT_LEN, &records).expect("write");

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
        write_dataset(&path, RulesetTag::Kazakh, INPUT_LEN, &records).expect("write");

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
    fn an_unsupported_input_len_in_the_header_is_rejected() {
        let path = temp_path("bad-input-len");
        let records = vec![sample_record(0.0, 0)];
        write_dataset(&path, RulesetTag::Kazakh, INPUT_LEN, &records).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        raw[9..13].copy_from_slice(&(INPUT_LEN as u32 + 1).to_le_bytes());
        std::fs::write(&path, &raw).expect("rewrite with bad input_len");

        let err = read_dataset(&path).unwrap_err();
        assert!(matches!(
            err,
            DatasetError::UnsupportedInputLen { found } if found == INPUT_LEN as u32 + 1
        ));
        let err = read_header(&path).unwrap_err();
        assert!(matches!(err, DatasetError::UnsupportedInputLen { .. }));

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_policy_len_mismatch_is_rejected() {
        let path = temp_path("bad-policy-len");
        let records = vec![sample_record(0.0, 0)];
        write_dataset(&path, RulesetTag::Kazakh, INPUT_LEN, &records).expect("write");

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

    /// Path to the `.tksp` fixture shared with `python/az/tests` (see
    /// `python/az/tests/fixtures/NOTES.md` for the exact command that
    /// generated it): a *real* file written by `write_dataset` through
    /// `tk-selfplay`'s own binary, not fabricated by a test helper on either
    /// side. Anchors both the Rust and the Python readers against the same
    /// bytes, so a layout disagreement between the two independent
    /// implementations (e.g. swapping `result`/`margin`, both `i16`) shows up
    /// as a concrete, wrong value here rather than as two readers each
    /// passing only against themselves.
    /// The `.tksp` v2 fixture shared with the Python reader.
    ///
    /// Its v1 sibling (`selfplay-fixture.tksp`, same seed and parameters) is
    /// deliberately kept next to it and frozen: `python/az/dataset.py` still
    /// reads both versions, and that older file is the only real -- not
    /// synthetic -- artefact proving it. This reader accepts `FORMAT_VERSION`
    /// only, so the Rust side of the contract anchors on the v2 file.
    fn shared_fixture_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../python/az/tests/fixtures/selfplay-fixture-v2.tksp")
    }

    fn shared_az_fixture_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../python/az/tests/fixtures/selfplay-fixture-az.tksp")
    }

    /// Roadmap 3.8's contract anchor: a real 407-wide file written by
    /// `tk-selfplay` (command in `python/az/tests/fixtures/NOTES.md`), read
    /// here and by `python/az/tests/test_selfplay_fixture.py`. Record 0 is
    /// the initial position (no random opening), so its input must be
    /// exactly `encode_az` of it.
    #[test]
    fn the_shared_az_fixture_has_the_extended_input_of_its_first_position() {
        let (header, records) = read_dataset(shared_az_fixture_path()).expect("read az fixture");

        assert_eq!(header.version, FORMAT_VERSION);
        assert_eq!(header.ruleset, RulesetTag::Bestemshi);
        assert_eq!(header.input_len, AZ_INPUT_LEN as u32);
        assert_eq!(header.record_count, 121);
        assert_eq!(records.len(), 121);

        let rs = tk_core::Ruleset::bestemshi();
        let expected = tk_nnue::az_encoding::encode_az(&rs, &tk_core::Position::initial(&rs));
        assert_eq!(records[0].ply, 0);
        assert_eq!(records[0].input, expected.to_vec());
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
        write_dataset(&path, RulesetTag::Bestemshi, INPUT_LEN, &records).expect("write");

        let header_only = read_header(&path).expect("read_header");
        let (header_full, _) = read_dataset(&path).expect("read_dataset");
        assert_eq!(header_only, header_full);

        std::fs::remove_file(&path).ok();
    }
}
