"""Reader for the self-play dataset format `.tksp` (ADR 0016 D5, addendum
"Step 5"; extended to format version 2 in Phase 7, Block C).

The source of truth for the format is
`crates/tk-formats/src/selfplay_dataset.rs` (`write_dataset`/`read_dataset`,
already written and tested in Rust). This module does not reinterpret
anything: it reproduces in Python the same header and the same record
layout, so that a corrupt file, one from a different version, or the wrong
`.tksp` file (the one from `tkformats.nnue_dataset`, a sibling but distinct
format) fails here with the same criterion as in Rust -- never in silence.

Header (29 bytes, little-endian, unchanged between version 1 and 2):
    magic: b"TKSP" (4)        -- distinguishes this format from nnue_dataset's
    version: u32 (4)          -- 1 or 2 (`SUPPORTED_VERSIONS`)
    ruleset_tag: u8 (1)       -- 0=kazakh, 1=kyrgyz, 2=kozdatu, 3=bestemshi
    input_len: u32 (4)        -- version 1: must be INPUT_LEN (237); version 2:
                                  INPUT_LEN (237) or AZ_INPUT_LEN (407)
    policy_len: u32 (4)       -- must be POLICY_LEN (9)
    record_count: u64 (8)
    checksum: u32 (4)         -- CRC-32 IEEE 802.3 of the body

Body, file format version 1: `record_count` records of 990 bytes:
    input: 237 x f32 little-endian     -- tk_nnue::encoding::encode
    policy: 9 x f32 little-endian      -- Gumbel policy target,
                                           indexed by Move::source()
    result: i16 little-endian          -- {-1, 0, 1}, from the mover's perspective
    margin: i16 little-endian          -- stones, from the mover's perspective
    ply: u16 little-endian             -- 0 = the game's initial position

Body, file format version 2: the same five fields as above followed by
three more, `input_len * 4 + 9 * 4 + 13` bytes per record (997 at
`input_len` 237, 1677 at 407):
    game_id: u32 little-endian     -- index of the game within the run
                                       that wrote the file
    root_value: i16 little-endian  -- quantized root value; the real value
                                       in [-1, 1] is field / ROOT_VALUE_SCALE
    flags: u8                      -- per-position bit map; bit 0 reserved
                                       for playout cap randomization (out
                                       of scope for this phase, always 0
                                       for now)

The input vector is `input_len` wide, as the header says: 237 is the NNUE
encoding (`INPUT_LEN`), 407 (`AZ_INPUT_LEN`) is the self-contained `az`
encoding (`docs/az-encoding.md`, roadmap 3.8; not an extension of the 237
one). `tk-selfplay` writes 407-wide files; older 237-wide ones keep loading.
Version 1 files are always 237 wide.

`result` and `margin` are from the perspective of whoever moves in that
position, not from white's (same criterion as `tkformats.nnue_dataset`).

Version 1 files keep being read with no change in behaviour: `read_tksp`/
`read_tksp_header` accept both versions, and `TkspData` fills the three new
fields (`game_id=-1`, `root_value=0.0`, `flags=0`) and sets
`has_game_id=False` when the source file is version 1 -- see `TkspData`'s
docstring.

Read-only: it offers no `train_val_split`, no windowing across several
generations, nor any `torch.utils.data.Dataset` wrapper -- that is
training-side logic and lives in `python/az/dataset.py`, which imports this
module instead of reimplementing the reader.

`open_tksp_memmap` (roadmap 3.4) is the disk-backed counterpart of
`read_tksp`: it validates the header the same way but maps the body with
`numpy.memmap` instead of reading it into a `bytes` object, so a caller can
hold a window of several files open at once without decoding all of them
into RAM up front. `TkspMemmap.gather` decodes only the rows a caller asks
for, on demand.
"""

from __future__ import annotations

import functools
import struct
import zlib
from dataclasses import dataclass
from pathlib import Path

import numpy as np

INPUT_LEN = 237
# Width of the self-contained `az` input encoding (`docs/az-encoding.md`;
# roadmap 3.8). Unrelated column-wise to the `INPUT_LEN` NNUE encoding.
AZ_INPUT_LEN = 407
# Input widths a version 2 file may declare.
SUPPORTED_INPUT_LENS = (INPUT_LEN, AZ_INPUT_LEN)
POLICY_LEN = 9
FORMAT_VERSION_V1 = 1
FORMAT_VERSION_V2 = 2
SUPPORTED_VERSIONS = (FORMAT_VERSION_V1, FORMAT_VERSION_V2)
MAGIC = b"TKSP"
HEADER_LEN = 29

# The real value of `root_value` in [-1, 1] is the record's quantized field
# divided by this constant (a contract fixed by
# `crates/tk-formats/src/selfplay_dataset.rs`, not a choice made by this
# module).
ROOT_VALUE_SCALE = 10_000.0

RULESET_NAMES = {0: "kazakh", 1: "kyrgyz", 2: "kozdatu", 3: "bestemshi"}

# total_stones() per ruleset_tag, derived from `Ruleset::total_stones()`
# (`crates/tk-core/src/ruleset.rs`: `initial_stones * 2 * pits_per_side`).
# There is no way to read it from the .tksp file (the format does not store
# it), so it is hardcoded here from `tk_core::Ruleset`'s four canonical
# constructors: kazakh/kyrgyz 9x9x2=162, kozdatu 7x7x2=98, bestemshi
# 5x5x2=50.
TOTAL_STONES = {0: 162, 1: 162, 2: 98, 3: 50}

_HEADER_STRUCT = struct.Struct("<4sIBIIQI")
# magic, version, ruleset_tag, input_len, policy_len, record_count, checksum

# Fields common to both versions of the format, in the order they appear in
# the file. `None` as "shape" marks a scalar field (no extra dimension);
# `(N,)` marks a vector of N elements per record. The input vector's width
# comes from the header, so it is filled in by `_fields`.
_COMMON_FIELDS: list[tuple[str, str, tuple[int, ...] | None]] = [
    ("policy", "<f4", (POLICY_LEN,)),
    ("result", "<i2", None),
    ("margin", "<i2", None),
    ("ply", "<u2", None),
]

# Fields version 2 adds after the common ones.
_V2_EXTRA_FIELDS: list[tuple[str, str, tuple[int, ...] | None]] = [
    ("game_id", "<u4", None),
    ("root_value", "<i2", None),
    ("flags", "<u1", None),
]


@functools.lru_cache(maxsize=None)
def record_dtype(version: int, input_len: int) -> np.dtype:
    """The `np.dtype` of one record of a `version` file whose input vector is
    `input_len` wide. `input_len` must be a width the version accepts
    (`allowed_input_lens`); anything else raises `ValueError`.
    """
    if input_len not in allowed_input_lens(version):
        raise ValueError(
            f"input_len {input_len} is not valid for format version {version} "
            f"(allowed: {allowed_input_lens(version)})"
        )
    fields = [("input", "<f4", (input_len,)), *_COMMON_FIELDS]
    if version == FORMAT_VERSION_V2:
        fields += _V2_EXTRA_FIELDS
    return np.dtype(
        [(name, kind, shape) if shape is not None else (name, kind) for name, kind, shape in fields]
    )


def allowed_input_lens(version: int) -> tuple[int, ...]:
    """Input widths a file of `version` may declare: only `INPUT_LEN` for
    version 1 (frozen), `SUPPORTED_INPUT_LENS` for version 2."""
    return SUPPORTED_INPUT_LENS if version == FORMAT_VERSION_V2 else (INPUT_LEN,)


def record_len(version: int, input_len: int) -> int:
    """Size in bytes of one record of a `version` file with `input_len`-wide
    inputs (`input_len * 4 + 9 * 4 + 13` for version 2)."""
    return record_dtype(version, input_len).itemsize


# Size in bytes of a record at the base width `INPUT_LEN`: 990 (version 1) and
# 997 (version 2). `SUPPORTED_VERSIONS` is the only source of which versions
# the reader accepts; these two constants only describe each one's layout.
RECORD_LEN_V1 = record_len(FORMAT_VERSION_V1, INPUT_LEN)
RECORD_LEN_V2 = record_len(FORMAT_VERSION_V2, INPUT_LEN)


class TkspError(ValueError):
    """A corrupt, truncated, or different-format/version `.tksp` self-play file."""


def _parse_header(raw: bytes, path: Path) -> tuple[int, int, int, int, int, int]:
    """Validates and unpacks the 29-byte header shared by `read_tksp_header`,
    `read_tksp`, and `open_tksp_memmap`, so the three fail with exactly the
    same criterion on a malformed header (magic, version, `ruleset_tag`).

    Returns `(version, ruleset_tag, input_len, policy_len, record_count,
    checksum)`. Does not validate `input_len`/`policy_len` against this
    module's constants -- callers that care (`read_tksp`, `open_tksp_memmap`;
    `read_tksp_header` does not) do that separately with `_check_lengths`.
    """
    if len(raw) < HEADER_LEN:
        raise TkspError(
            f"truncated .tksp file: expected a {HEADER_LEN}-byte header, "
            f"found {len(raw)} ({path})"
        )

    magic, version, ruleset_tag, input_len, policy_len, record_count, checksum = (
        _HEADER_STRUCT.unpack_from(raw, 0)
    )

    if magic != MAGIC:
        raise TkspError(
            f"wrong .tksp magic: {magic!r} (expected {MAGIC!r}) in {path} -- "
            "is this a tkformats.nnue_dataset dataset instead of a self-play one?"
        )
    if version not in SUPPORTED_VERSIONS:
        raise TkspError(
            f"unsupported .tksp format version: {version} (expected one of "
            f"{SUPPORTED_VERSIONS}) in {path}"
        )
    if ruleset_tag not in RULESET_NAMES:
        raise TkspError(f"unknown ruleset_tag in .tksp header: {ruleset_tag} in {path}")

    return (
        int(version), int(ruleset_tag), int(input_len), int(policy_len),
        int(record_count), int(checksum),
    )


def _check_lengths(version: int, input_len: int, policy_len: int, path: Path) -> None:
    """Validates `input_len`/`policy_len` against this encoding's constants:
    `input_len` must be one of `allowed_input_lens(version)`. Shared by
    `read_tksp` and `open_tksp_memmap`."""
    allowed = allowed_input_lens(version)
    if input_len not in allowed:
        raise TkspError(
            f".tksp input_len does not match any supported encoding: file "
            f"declares {input_len}, version {version} files allow {allowed} in {path}"
        )
    if policy_len != POLICY_LEN:
        raise TkspError(
            f".tksp policy_len does not match this encoding: file declares "
            f"{policy_len}, expected {POLICY_LEN} in {path}"
        )


@dataclass
class TkspHeader:
    """Decoded header of a `.tksp` file, without reading the body.

    Used by `train_az.py` to record a dataset's exact provenance (including
    the `checksum`, the only way to state without doubt that two training
    rounds trained on the same data) in the round's metadata, without
    repeating the full read and validation that `read_tksp` already does.
    """

    ruleset_tag: int
    ruleset_name: str
    input_len: int
    policy_len: int
    record_count: int
    checksum: int


def read_tksp_header(path: str | Path) -> TkspHeader:
    """Reads only the header (29 bytes) of a `.tksp` file.

    Validates the magic, version (accepts `SUPPORTED_VERSIONS`, i.e. 1 and
    2), and `ruleset_tag` (same criterion as `read_tksp`) but does not read
    or validate the body (not even the checksum against the real body) --
    that is what `read_tksp` is for, which is already called separately.
    This function exists only to avoid reloading the whole file when all
    that is needed is its provenance.
    """
    path = Path(path)
    with open(path, "rb") as f:
        raw = f.read(HEADER_LEN)

    _version, ruleset_tag, input_len, policy_len, record_count, checksum = _parse_header(raw, path)

    return TkspHeader(
        ruleset_tag=ruleset_tag,
        ruleset_name=RULESET_NAMES[ruleset_tag],
        input_len=input_len,
        policy_len=policy_len,
        record_count=record_count,
        checksum=checksum,
    )


@dataclass
class TkspData:
    """Already-decoded contents of a `.tksp` self-play file.

    `game_id`, `root_value`, and `flags` only really exist in format version
    2 files (`FORMAT_VERSION_V2`). When reading a version 1 file
    (`read_tksp`), these three fields are filled with `-1`, `0.0`, and `0`
    respectively and `has_game_id` is left `False` -- so that training code
    (`python/az/dataset.py`'s `TkspWindow`/`TkspSplit`) can read these
    fields unconditionally without checking beforehand which file version
    produced them, and decide its behaviour by looking only at
    `has_game_id`. A window mixing a version 1 and a version 2 file still
    splits **each file separately** by its own criterion (contiguous cut for
    the version 1 file, game-boundary-aware for the version 2 one) -- see
    `TkspWindow`'s docstring.
    """

    ruleset_tag: int
    inputs: np.ndarray  # (N, input_len) float32, input_len = INPUT_LEN or AZ_INPUT_LEN
    policy: np.ndarray  # (N, 9) float32
    result: np.ndarray  # (N,) float32, in {-1, 0, 1}
    margin: np.ndarray  # (N,) float32, stones
    ply: np.ndarray  # (N,) int64
    game_id: np.ndarray  # (N,) int64, filler -1 if has_game_id is False
    root_value: np.ndarray  # (N,) float32, in [-1, 1] (already unscaled), filler 0.0
    flags: np.ndarray  # (N,) uint8, filler 0 if has_game_id is False
    has_game_id: bool  # True only if the source file is format version 2

    def __len__(self) -> int:
        return self.inputs.shape[0]

    @property
    def total_stones(self) -> int:
        """`total_stones()` of the ruleset this file was generated under."""
        return TOTAL_STONES[self.ruleset_tag]



def read_tksp(path: str | Path) -> TkspData:
    """Reads and validates a `.tksp` self-play file written by
    `crates/tk-formats/src/selfplay_dataset.rs`'s `write_dataset`, format
    version 1 or 2.

    Raises `TkspError` on any header mismatch (magic, version, `input_len`,
    `policy_len`, checksum) or truncated body -- never fails silently nor
    tries to "guess" a different format. The expected record size is chosen
    from the header's `version` and `input_len` fields (`record_len`).
    """
    path = Path(path)
    raw = path.read_bytes()

    version, ruleset_tag, input_len, policy_len, record_count, checksum = _parse_header(
        raw[:HEADER_LEN], path
    )
    _check_lengths(version, input_len, policy_len, path)

    dtype = record_dtype(version, input_len)
    rec_len = dtype.itemsize

    expected_body_len = record_count * rec_len
    # memoryview instead of bytes slicing: a `bytes` slice copies the whole
    # body, keeping `raw` and `body` alive at once (the whole file
    # duplicated in memory while decoding). A view does not copy;
    # `zlib.crc32` and `np.frombuffer` accept a `memoryview` just like
    # `bytes`, with the same result (checked with a test file).
    body = memoryview(raw)[HEADER_LEN:]
    if len(body) != expected_body_len:
        raise TkspError(
            f"truncated .tksp file: expected a {expected_body_len}-byte body "
            f"({record_count} records of {rec_len} bytes), found {len(body)} "
            f"in {path}"
        )

    computed = zlib.crc32(body) & 0xFFFFFFFF
    if computed != checksum:
        raise TkspError(
            f".tksp checksum mismatch (corrupt file): header says "
            f"{checksum:#010x}, body computes {computed:#010x} in {path}"
        )

    records = np.frombuffer(body, dtype=dtype, count=record_count)
    return _decode_records(records, ruleset_tag, version)


def _decode_records(records: np.ndarray, ruleset_tag: int, version: int) -> TkspData:
    """Decodes a structured record array (either `np.frombuffer` over a full
    body, as `read_tksp` does, or a small slice gathered from a
    `TkspMemmap`) into a `TkspData` -- the field-by-field dtype conversion
    (including the `root_value` unscaling and the version 1 filler values)
    used by both.
    """
    inputs = np.ascontiguousarray(records["input"], dtype=np.float32)
    policy = np.ascontiguousarray(records["policy"], dtype=np.float32)
    result = records["result"].astype(np.float32)
    margin = records["margin"].astype(np.float32)
    ply = records["ply"].astype(np.int64)

    if version == FORMAT_VERSION_V2:
        game_id = records["game_id"].astype(np.int64)
        root_value = records["root_value"].astype(np.float32) / ROOT_VALUE_SCALE
        flags = records["flags"].astype(np.uint8)
        has_game_id = True
    else:
        n = int(records.shape[0])
        game_id = np.full(n, -1, dtype=np.int64)
        root_value = np.zeros(n, dtype=np.float32)
        flags = np.zeros(n, dtype=np.uint8)
        has_game_id = False

    return TkspData(
        ruleset_tag=int(ruleset_tag),
        inputs=inputs,
        policy=policy,
        result=result,
        margin=margin,
        ply=ply,
        game_id=game_id,
        root_value=root_value,
        flags=flags,
        has_game_id=has_game_id,
    )


# Chunk size used by `_stream_crc32` to verify a body's checksum without ever
# holding it whole in memory -- 8 MiB is large enough that the per-chunk
# Python-level overhead is negligible next to the I/O itself, small enough
# that it does not defeat the point of `open_tksp_memmap`.
_CRC_STREAM_CHUNK_BYTES = 8 * 1024 * 1024


def _stream_crc32(path: Path, offset: int, length: int) -> int:
    """CRC-32 (IEEE 802.3, same as `zlib.crc32`) of `length` bytes of `path`
    starting at `offset`, read in fixed-size chunks instead of as one
    contiguous `bytes` object -- used by `open_tksp_memmap(verify_checksum=True)`
    so that verifying a window file's checksum does not itself require
    holding the whole body in memory at once.
    """
    crc = 0
    remaining = length
    with open(path, "rb") as f:
        f.seek(offset)
        while remaining > 0:
            chunk = f.read(min(_CRC_STREAM_CHUNK_BYTES, remaining))
            if not chunk:
                break
            crc = zlib.crc32(chunk, crc)
            remaining -= len(chunk)
    return crc & 0xFFFFFFFF


@dataclass
class TkspMemmap:
    """A `.tksp` self-play file mapped with `numpy.memmap` instead of decoded
    into RAM (roadmap 3.4): `records` is a structured-dtype view directly
    over the file's body on disk (`record_dtype(version, input_len)`) -- the
    OS pages bytes in on demand as `records`
    is indexed, instead of this call reading the whole body up front the way
    `read_tksp` does.

    Construct with `open_tksp_memmap`, not directly (the header must be
    read and validated first to know `version`/`record_count`, which pick
    `records`'s dtype and shape).
    """

    path: Path
    ruleset_tag: int
    version: int
    input_len: int  # width of the `input` field (INPUT_LEN or AZ_INPUT_LEN)
    record_count: int
    checksum: int
    records: np.ndarray  # numpy.memmap, structured dtype, read-only

    def __len__(self) -> int:
        return self.record_count

    @property
    def has_game_id(self) -> bool:
        """`True` only for a format version 2 file -- same convention as
        `TkspData.has_game_id`."""
        return self.version == FORMAT_VERSION_V2

    @property
    def total_stones(self) -> int:
        """`total_stones()` of the ruleset this file was generated under."""
        return TOTAL_STONES[self.ruleset_tag]

    def game_ids(self) -> np.ndarray:
        """All `game_id` values across the whole file, or the `-1` filler
        repeated `record_count` times on a format version 1 file.

        Reads only this one column (a strided read over the memmap, not the
        whole record), which is all the by-game-boundary split needs to
        decide where to cut -- it does not require decoding `inputs` or any
        other field.
        """
        if not self.has_game_id:
            return np.full(self.record_count, -1, dtype=np.int64)
        return np.asarray(self.records["game_id"]).astype(np.int64)

    def gather(self, indices: np.ndarray) -> TkspData:
        """Decodes only `records[indices]` into a `TkspData`, in the order
        `indices` gives (may repeat or reorder; this does not require
        `indices` to be sorted). Fancy indexing over a `numpy.memmap` reads
        only the rows requested and returns them as a regular, in-memory
        `ndarray` -- the rest of the file is never touched.
        """
        rows = self.records[np.asarray(indices)]
        return _decode_records(rows, self.ruleset_tag, self.version)


def open_tksp_memmap(path: str | Path, *, verify_checksum: bool = False) -> TkspMemmap:
    """Opens a `.tksp` self-play file as a `TkspMemmap`: same header
    validation as `read_tksp` (magic, version, `ruleset_tag`, `input_len`,
    `policy_len`), but the body is mapped with `numpy.memmap` instead of
    read into a `bytes` object -- suitable for a replay window spanning
    several generations that would not fit decoded in RAM at once
    (roadmap 3.4).

    Body-size validation compares the file's size on disk against the
    header's declared `record_count` (`path.stat().st_size`) instead of
    reading the body to measure it, for the same reason.

    `verify_checksum` defaults to `False`: computing the CRC-32 touches
    every byte of the body regardless (a disk cost this function cannot
    avoid), but with the default it is skipped entirely, so opening a window
    of several files stays cheap -- the common case (repeated per training
    round, over files this same machine just wrote and already validated
    once at write time). Pass `True` to verify it anyway (`_stream_crc32`,
    chunked so the check itself never holds the whole body in memory), e.g.
    when opening a file of uncertain provenance.
    """
    path = Path(path)
    with open(path, "rb") as f:
        raw = f.read(HEADER_LEN)

    version, ruleset_tag, input_len, policy_len, record_count, checksum = _parse_header(raw, path)
    _check_lengths(version, input_len, policy_len, path)

    dtype = record_dtype(version, input_len)
    rec_len = dtype.itemsize
    expected_body_len = record_count * rec_len
    expected_total = HEADER_LEN + expected_body_len

    actual_total = path.stat().st_size
    if actual_total != expected_total:
        raise TkspError(
            f"truncated .tksp file: expected {expected_total} bytes total "
            f"(a {HEADER_LEN}-byte header plus {record_count} records of "
            f"{rec_len} bytes), found {actual_total} in {path}"
        )

    if verify_checksum:
        computed = _stream_crc32(path, HEADER_LEN, expected_body_len)
        if computed != checksum:
            raise TkspError(
                f".tksp checksum mismatch (corrupt file): header says "
                f"{checksum:#010x}, body computes {computed:#010x} in {path}"
            )

    if record_count > 0:
        records = np.memmap(path, dtype=dtype, mode="r", offset=HEADER_LEN, shape=(record_count,))
    else:
        records = np.empty(0, dtype=dtype)

    return TkspMemmap(
        path=path,
        ruleset_tag=ruleset_tag,
        version=version,
        input_len=input_len,
        record_count=record_count,
        checksum=checksum,
        records=records,
    )
