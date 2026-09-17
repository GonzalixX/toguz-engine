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
///
/// `Kazakh`/`Kyrgyz`/`Kozdatu` added in Fase 6 Paso 3 (tuzdik-enabled
/// rulesets, generated via [`write_tuzdik_layer`]/[`read_tuzdik_layer`]):
/// `Bestemshi`'s byte value is unchanged, so every already-generated
/// Bestemshi layer file ([`FORMAT_VERSION`] 1) keeps reading exactly as
/// before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulesetTag {
    /// `tk_core::Ruleset::bestemshi()`.
    Bestemshi,
    /// `tk_core::Ruleset::kazakh()`.
    Kazakh,
    /// `tk_core::Ruleset::kyrgyz()`.
    Kyrgyz,
    /// `tk_core::Ruleset::kozdatu()`.
    Kozdatu,
}

impl RulesetTag {
    const fn to_byte(self) -> u8 {
        match self {
            RulesetTag::Bestemshi => 0,
            RulesetTag::Kazakh => 1,
            RulesetTag::Kyrgyz => 2,
            RulesetTag::Kozdatu => 3,
        }
    }

    fn from_byte(b: u8) -> Option<Self> {
        match b {
            0 => Some(RulesetTag::Bestemshi),
            1 => Some(RulesetTag::Kazakh),
            2 => Some(RulesetTag::Kyrgyz),
            3 => Some(RulesetTag::Kozdatu),
            _ => None,
        }
    }

    /// `pits_per_side` of the [`tk_core::Ruleset`] this tag stands for.
    #[must_use]
    pub fn pits_per_side(self) -> u8 {
        match self {
            RulesetTag::Bestemshi => tk_core::Ruleset::bestemshi().pits_per_side,
            RulesetTag::Kazakh => tk_core::Ruleset::kazakh().pits_per_side,
            RulesetTag::Kyrgyz => tk_core::Ruleset::kyrgyz().pits_per_side,
            RulesetTag::Kozdatu => tk_core::Ruleset::kozdatu().pits_per_side,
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
                // Shared between the plain per-`kazan_blanco` format
                // (`FORMAT_VERSION`) and the tuzdik-aware one
                // (`TUZDIK_FORMAT_VERSION`, Fase 6 Paso 3): naming one of the
                // two constants here would be misleading for the other, so
                // this does not repeat either.
                write!(f, "unsupported tablebase format version {v}")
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
///
/// Only for `!tuzdik_enabled` rulesets (Bestemshi, the only one this layout
/// is written for); tuzdik-enabled rulesets use
/// [`layer_file_path_with_tuzdik_key`] instead (Fase 6 Paso 3). Unchanged
/// since the 2026-09-15 addendum: Bestemshi's 21 already-generated and
/// verified layers keep resolving to exactly this path.
#[must_use]
pub fn layer_file_path(ruleset_dir: impl AsRef<Path>, s: u32, kazan_blanco: u16) -> PathBuf {
    ruleset_dir
        .as_ref()
        .join(s.to_string())
        .join(format!("{kazan_blanco}.tbz"))
}

/// Path to one `(s, kazan_blanco, TuzdikKey)` sub-graph file inside a
/// ruleset directory (Fase 6 Paso 3, ADR 0014 2026-09-15 addendum "`TuzdikKey`
/// no trivial"): `<ruleset_dir>/<s>/<kazan_blanco>/<tuzdik_key_ordinal>.tbz`,
/// where `tuzdik_key_ordinal` is [`crate::tuzdik_key_index`]'s ordinal within
/// [`crate::valid_tuzdik_keys`] for the ruleset this layer belongs to.
#[must_use]
pub fn layer_file_path_with_tuzdik_key(
    ruleset_dir: impl AsRef<Path>,
    s: u32,
    kazan_blanco: u16,
    tuzdik_key_ordinal: usize,
) -> PathBuf {
    ruleset_dir
        .as_ref()
        .join(s.to_string())
        .join(kazan_blanco.to_string())
        .join(format!("{tuzdik_key_ordinal}.tbz"))
}

/// Format version written by [`write_tuzdik_layer`] (Fase 6 Paso 3): a
/// version-number space of its own, independent of [`FORMAT_VERSION`] (the
/// plain per-`kazan_blanco` layout Bestemshi already uses) -- a tuzdik-aware
/// header carries two extra fields ([`TuzdikHeader::kazan_blanco`],
/// [`TuzdikHeader::tuzdik_white`]/[`TuzdikHeader::tuzdik_black`]) a version-1
/// [`Header`] has no room for, so the two formats never have to agree on
/// what a given version number means. Bump this on any incompatible change
/// to *this* header/body layout.
pub const TUZDIK_FORMAT_VERSION: u32 = 1;

/// Second, independent format version for a tuzdik-aware layer file (Fase 6
/// Paso 3b, ADR 0014 2026-09-17 addendum "simetría de turno"): everything
/// [`TuzdikHeader`] already carries stays the same field-for-field
/// (`kazan_blanco`/`tuzdik_white`/`tuzdik_black` still describe the *whole*
/// sub-graph, not just the half that gets stored), but the body only ever
/// holds the "white to move" half of that sub-graph
/// (`crate::layer_len_for_tuzdik_key_symmetric`, exactly half of
/// [`TUZDIK_FORMAT_VERSION`]'s body) -- a black-to-move query is answered by
/// mirroring to the equivalent white-to-move query in the *mirror*
/// sub-graph's own file (`crate::probe`'s own doc comments), never by storing
/// black's half here too. [`read_tuzdik_layer`] accepts both
/// [`TUZDIK_FORMAT_VERSION`] and this one side by side (the returned
/// [`TuzdikHeader::version`] tells a caller which body layout it just read);
/// [`write_tuzdik_layer`] does not care which one it is asked to write --
/// it writes `header.version`/`values` exactly as given, so *which* format a
/// caller produces is entirely the caller's choice (`bins/tk-tbgen` writes
/// this one for every tuzdik-enabled ruleset going forward).
pub const TUZDIK_FORMAT_VERSION_SYMMETRIC: u32 = 2;

/// Size in bytes of the fixed-length header [`write_tuzdik_layer`] writes
/// before the body: [`HEADER_LEN`]'s five fields plus `kazan_blanco` (`u16`)
/// and `tuzdik_white`/`tuzdik_black` (`u8` each, `0` = no tuzdik yet, same
/// convention as [`tk_core::Position`]'s own `tuzdik` field).
pub const TUZDIK_HEADER_LEN: usize = HEADER_LEN + 2 + 1 + 1;

/// Header of a layer file for one `(s, kazan_blanco, TuzdikKey)` sub-graph
/// of a tuzdik-enabled ruleset (Fase 6 Paso 3, ADR 0014 2026-09-15 addendum
/// "`TuzdikKey` no trivial"): everything [`Header`] already carries, plus
/// which `kazan_blanco`/tuzdik pair the body belongs to -- so a reader does
/// not have to trust the file's own path alone, the same defence
/// [`Header::s`] already gives the plain format against a misplaced file
/// (`docs/tablebase-format.md`'s "aviso histórico"). A distinct on-disk
/// layout ([`TUZDIK_FORMAT_VERSION`], its own version-number space), not a
/// variant of [`Header`]: every existing reader/writer of `!tuzdik_enabled`
/// layers (Bestemshi) stays byte-for-byte untouched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TuzdikHeader {
    /// Format version this file was written with.
    pub version: u32,
    /// Rule set the layer belongs to.
    pub ruleset: RulesetTag,
    /// Stones in play in this layer (`s` of ADR 0014 D3).
    pub s: u32,
    /// White's kazan for this sub-graph (ADR 0014, 2026-09-15 addendum).
    pub kazan_blanco: u16,
    /// White's tuzdik pit in black's row (`1..=pits_per_side`), or `0` for
    /// none -- [`tk_core::Position::tuzdik`]'s own convention, and
    /// [`crate::TuzdikKey`]`.0` with `None` mapped to `0`.
    pub tuzdik_white: u8,
    /// Black's tuzdik pit in white's row, or `0` for none -- analogous to
    /// `tuzdik_white`, [`crate::TuzdikKey`]`.1`.
    pub tuzdik_black: u8,
    /// Number of `i16` entries in the body.
    pub entries: u64,
    /// CRC-32 (IEEE 802.3) of the body, as written to disk.
    pub checksum: u32,
}

/// Writes a tuzdik-aware layer file (Fase 6 Paso 3): header followed by
/// `values` as little-endian `i16`, same body layout as [`write_layer`].
///
/// `header.entries` must equal `values.len()`; `header.checksum` is
/// recomputed from `values` and does not need to be filled in by the
/// caller.
///
/// # Errors
///
/// [`TablebaseError::EntryCountMismatch`] if `header.entries as usize !=
/// values.len()`, [`TablebaseError::Io`] if the file cannot be written.
pub fn write_tuzdik_layer(
    path: impl AsRef<Path>,
    header: &TuzdikHeader,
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

    let mut out = Vec::with_capacity(TUZDIK_HEADER_LEN + body.len());
    out.extend_from_slice(&header.version.to_le_bytes());
    out.push(header.ruleset.to_byte());
    out.extend_from_slice(&header.s.to_le_bytes());
    out.extend_from_slice(&header.entries.to_le_bytes());
    out.extend_from_slice(&checksum.to_le_bytes());
    out.extend_from_slice(&header.kazan_blanco.to_le_bytes());
    out.push(header.tuzdik_white);
    out.push(header.tuzdik_black);
    out.extend_from_slice(&body);

    let mut file = std::fs::File::create(path).map_err(|e| TablebaseError::Io(e.to_string()))?;
    file.write_all(&out)
        .map_err(|e| TablebaseError::Io(e.to_string()))
}

/// Reads and validates a layer file written by [`write_tuzdik_layer`].
///
/// Accepts either [`TUZDIK_FORMAT_VERSION`] (both turns stored directly) or
/// [`TUZDIK_FORMAT_VERSION_SYMMETRIC`] (only the white-to-move half stored,
/// ADR 0014 2026-09-17 addendum "simetría de turno") -- both share the same
/// header/body byte layout, only the *number* of entries the body holds
/// differs between the two, which the returned [`TuzdikHeader::entries`]
/// already reflects; [`TuzdikHeader::version`] is how a caller (`crate::probe`)
/// tells which one it just read.
///
/// # Errors
///
/// Same error set as [`read_layer`], over the tuzdik-aware header layout
/// ([`TUZDIK_HEADER_LEN`]) instead.
pub fn read_tuzdik_layer(
    path: impl AsRef<Path>,
) -> Result<(TuzdikHeader, Vec<i16>), TablebaseError> {
    let mut raw = Vec::new();
    std::fs::File::open(path)
        .and_then(|mut f| f.read_to_end(&mut raw))
        .map_err(|e| TablebaseError::Io(e.to_string()))?;

    if raw.len() < TUZDIK_HEADER_LEN {
        return Err(TablebaseError::Truncated {
            expected: TUZDIK_HEADER_LEN,
            found: raw.len(),
        });
    }

    let version = u32::from_le_bytes(raw[0..4].try_into().expect("4 bytes"));
    if version != TUZDIK_FORMAT_VERSION && version != TUZDIK_FORMAT_VERSION_SYMMETRIC {
        return Err(TablebaseError::UnsupportedVersion(version));
    }
    let ruleset = RulesetTag::from_byte(raw[4]).ok_or(TablebaseError::UnknownRuleset(raw[4]))?;
    let s = u32::from_le_bytes(raw[5..9].try_into().expect("4 bytes"));
    let entries = u64::from_le_bytes(raw[9..17].try_into().expect("8 bytes"));
    let checksum = u32::from_le_bytes(raw[17..21].try_into().expect("4 bytes"));
    let kazan_blanco = u16::from_le_bytes(raw[21..23].try_into().expect("2 bytes"));
    let tuzdik_white = raw[23];
    let tuzdik_black = raw[24];

    let expected_body_len = entries
        .checked_mul(2)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or(TablebaseError::HeaderOutOfRange { entries })?;
    let body = &raw[TUZDIK_HEADER_LEN..];
    if body.len() != expected_body_len {
        return Err(TablebaseError::Truncated {
            expected: TUZDIK_HEADER_LEN + expected_body_len,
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
        TuzdikHeader {
            version,
            ruleset,
            s,
            kazan_blanco,
            tuzdik_white,
            tuzdik_black,
            entries,
            checksum,
        },
        values,
    ))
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

    #[test]
    fn layer_file_path_with_tuzdik_key_matches_the_three_level_layout() {
        let path = layer_file_path_with_tuzdik_key(
            std::path::Path::new("experiments/tablebases"),
            7,
            12,
            3,
        );
        assert_eq!(
            path,
            std::path::PathBuf::from("experiments/tablebases/7/12/3.tbz")
        );
    }

    #[test]
    fn ruleset_tag_pits_per_side_matches_the_real_rulesets() {
        assert_eq!(RulesetTag::Bestemshi.pits_per_side(), 5);
        assert_eq!(RulesetTag::Kazakh.pits_per_side(), 9);
        assert_eq!(RulesetTag::Kyrgyz.pits_per_side(), 9);
        assert_eq!(RulesetTag::Kozdatu.pits_per_side(), 7);
    }

    #[test]
    fn tuzdik_layer_round_trip_preserves_header_and_values() {
        let path = temp_path("tuzdik-roundtrip");
        let values: Vec<i16> = (0..40).map(|i| i * 3 - 17).collect();
        let header = TuzdikHeader {
            version: TUZDIK_FORMAT_VERSION,
            ruleset: RulesetTag::Kazakh,
            s: 4,
            kazan_blanco: 12,
            tuzdik_white: 3,
            tuzdik_black: 0,
            entries: values.len() as u64,
            checksum: 0, // recomputed by write_tuzdik_layer
        };

        write_tuzdik_layer(&path, &header, &values).expect("write");
        let (read_header, read_values) = read_tuzdik_layer(&path).expect("read");

        assert_eq!(read_header.version, TUZDIK_FORMAT_VERSION);
        assert_eq!(read_header.ruleset, RulesetTag::Kazakh);
        assert_eq!(read_header.s, 4);
        assert_eq!(read_header.kazan_blanco, 12);
        assert_eq!(read_header.tuzdik_white, 3);
        assert_eq!(read_header.tuzdik_black, 0);
        assert_eq!(read_header.entries, values.len() as u64);
        assert_eq!(read_values, values);

        std::fs::remove_file(&path).ok();
    }

    /// A tuzdik-aware file and a plain one live in independent
    /// version-number spaces (`TUZDIK_FORMAT_VERSION` vs. `FORMAT_VERSION`,
    /// both `1` today): reading a tuzdik-aware file with [`read_layer`], or
    /// vice versa, must not silently misparse it just because the version
    /// byte happens to match.
    #[test]
    fn a_tuzdik_layer_is_not_silently_readable_as_a_plain_one_or_vice_versa() {
        let tuzdik_path = temp_path("tuzdik-cross-read-a");
        let values: Vec<i16> = vec![1, -2, 3, -4];
        let tuzdik_header = TuzdikHeader {
            version: TUZDIK_FORMAT_VERSION,
            ruleset: RulesetTag::Kozdatu,
            s: 2,
            kazan_blanco: 5,
            tuzdik_white: 0,
            tuzdik_black: 4,
            entries: values.len() as u64,
            checksum: 0,
        };
        write_tuzdik_layer(&tuzdik_path, &tuzdik_header, &values).expect("write");
        // A plain reader must not silently accept it: at the very least, the
        // body length it expects from a 21-byte header no longer matches
        // the 25-byte one actually written.
        assert!(read_layer(&tuzdik_path).is_err());
        std::fs::remove_file(&tuzdik_path).ok();

        let plain_path = temp_path("tuzdik-cross-read-b");
        let plain_header = Header {
            version: FORMAT_VERSION,
            ruleset: RulesetTag::Bestemshi,
            s: 2,
            entries: values.len() as u64,
            checksum: 0,
        };
        write_layer(&plain_path, &plain_header, &values).expect("write");
        assert!(read_tuzdik_layer(&plain_path).is_err());
        std::fs::remove_file(&plain_path).ok();
    }

    #[test]
    fn read_tuzdik_layer_accepts_the_symmetric_format_version_too() {
        // Fase 6 Paso 3b: a file written with TUZDIK_FORMAT_VERSION_SYMMETRIC
        // (half the body, ADR 0014's 2026-09-17 addendum) must read back
        // exactly like a version-1 file, just with fewer entries -- same
        // header/body byte layout, only the version field and the entry
        // count differ.
        let path = temp_path("tuzdik-symmetric-roundtrip");
        let values: Vec<i16> = (0..20).map(|i| i * 3 - 17).collect();
        let header = TuzdikHeader {
            version: TUZDIK_FORMAT_VERSION_SYMMETRIC,
            ruleset: RulesetTag::Kazakh,
            s: 4,
            kazan_blanco: 12,
            tuzdik_white: 3,
            tuzdik_black: 0,
            entries: values.len() as u64,
            checksum: 0,
        };

        write_tuzdik_layer(&path, &header, &values).expect("write");
        let (read_header, read_values) = read_tuzdik_layer(&path).expect("read");

        assert_eq!(read_header.version, TUZDIK_FORMAT_VERSION_SYMMETRIC);
        assert_ne!(
            TUZDIK_FORMAT_VERSION_SYMMETRIC, TUZDIK_FORMAT_VERSION,
            "the two tuzdik format versions must be distinct"
        );
        assert_eq!(read_values, values);

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_tuzdik_layer_with_an_unknown_version_is_rejected() {
        let path = temp_path("tuzdik-unknown-version");
        let values: Vec<i16> = vec![1, -2];
        let header = TuzdikHeader {
            version: TUZDIK_FORMAT_VERSION,
            ruleset: RulesetTag::Kazakh,
            s: 0,
            kazan_blanco: 0,
            tuzdik_white: 0,
            tuzdik_black: 0,
            entries: values.len() as u64,
            checksum: 0,
        };
        write_tuzdik_layer(&path, &header, &values).expect("write");

        let mut raw = std::fs::read(&path).expect("read back");
        raw[0..4].copy_from_slice(&3u32.to_le_bytes()); // neither 1 nor 2
        std::fs::write(&path, &raw).expect("rewrite with unknown version");

        let err = read_tuzdik_layer(&path).unwrap_err();
        assert!(
            matches!(err, TablebaseError::UnsupportedVersion(3)),
            "expected UnsupportedVersion(3), got {err:?}"
        );

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_tuzdik_layer_mismatched_kazan_blanco_is_detectable_without_trusting_the_path() {
        // Unlike the plain format's known gap (`docs/tablebase-format.md`'s
        // "aviso histórico": `kazan_blanco` is not in a version-1 `Header`
        // at all), a `TuzdikHeader` carries its own `kazan_blanco`/tuzdik
        // pair, so a caller can cross-check it against what the *path*
        // implies without any extra bookkeeping.
        let path = temp_path("tuzdik-kazan-mismatch");
        let values: Vec<i16> = vec![0, 0];
        let header = TuzdikHeader {
            version: TUZDIK_FORMAT_VERSION,
            ruleset: RulesetTag::Kazakh,
            s: 0,
            kazan_blanco: 9,
            tuzdik_white: 0,
            tuzdik_black: 0,
            entries: values.len() as u64,
            checksum: 0,
        };
        write_tuzdik_layer(&path, &header, &values).expect("write");

        let (read_header, _) = read_tuzdik_layer(&path).expect("read");
        // The path this file would live at implies kazan_blanco = 10 (a
        // caller's own responsibility to check, same pattern `tk-tbgen`
        // already uses for `s`); the header disagrees, and can say so.
        assert_ne!(read_header.kazan_blanco, 10);
        assert_eq!(read_header.kazan_blanco, 9);

        std::fs::remove_file(&path).ok();
    }
}
