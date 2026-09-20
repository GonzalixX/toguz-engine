"""Reader for the NNUE dataset format `.tkds` (ADR 0015 D1).

The source of truth for the format is `crates/tk-formats/src/nnue_dataset.rs`
(`write_dataset`/`read_dataset`, already written and tested in Rust). This
module does not reinterpret anything: it just reproduces in Python the same
header and the same record layout, so that a corrupt file or one from a
different version fails here with the same criterion as in Rust (never in
silence).

Header (21 bytes, little-endian):
    version: u32 (4)          -- must be FORMAT_VERSION (1)
    ruleset_tag: u8 (1)       -- 0=kazakh, 1=kyrgyz, 2=kozdatu, 3=bestemshi
    input_len: u32 (4)        -- must be INPUT_LEN (237)
    record_count: u64 (8)
    checksum: u32 (4)         -- CRC-32 IEEE 802.3 of the body

Body: `record_count` records of 954 bytes each:
    input: 237 x f32 little-endian
    eval_score: i16 little-endian
    game_result: i16 little-endian
    tablebase_value: i16 little-endian (sentinel i16::MIN == absent)

Read-only: it offers no `train_val_split` nor any
`torch.utils.data.Dataset` wrapper -- that is training-side logic and lives
in `python/nnue/dataset.py`, which imports this module instead of
reimplementing the reader.
"""

from __future__ import annotations

import struct
import zlib
from dataclasses import dataclass
from pathlib import Path

import numpy as np

INPUT_LEN = 237
FORMAT_VERSION = 1
HEADER_LEN = 21
# f32 * INPUT_LEN, then eval_score/game_result/tablebase_value as i16 each.
RECORD_LEN = INPUT_LEN * 4 + 2 * 3
# Sentinel written by Rust for `tablebase_value == None` (i16::MIN).
NONE_TABLEBASE_VALUE = -32768

RULESET_NAMES = {0: "kazakh", 1: "kyrgyz", 2: "kozdatu", 3: "bestemshi"}

_HEADER_STRUCT = struct.Struct("<IBIQI")  # version, ruleset_tag, input_len, record_count, checksum

# A record as a structured NumPy block: 237 f32 + 3 i16, all little-endian,
# exactly the layout `write_record` writes in Rust.
_RECORD_DTYPE = np.dtype(
    [
        ("input", "<f4", (INPUT_LEN,)),
        ("eval_score", "<i2"),
        ("game_result", "<i2"),
        ("tablebase_value", "<i2"),
    ]
)


class TkdsError(ValueError):
    """A corrupt, truncated, or different-version/encoding `.tkds` file."""


@dataclass
class TkdsData:
    """Already-decoded contents of a `.tkds` file.

    `tablebase_value` uses `np.nan` where Rust's sentinel indicated absence
    -- more idiomatic in NumPy/PyTorch than keeping the integer sentinel
    around, and it lets callers use `np.isnan`/`~mask` directly instead of
    comparing against a magic number at every consumption site.
    """

    ruleset_tag: int
    inputs: np.ndarray  # (N, 237) float32
    eval_score: np.ndarray  # (N,) float32
    game_result: np.ndarray  # (N,) float32
    tablebase_value: np.ndarray  # (N,) float32, NaN donde no hay tabla
    has_tablebase: np.ndarray  # (N,) bool

    def __len__(self) -> int:
        return self.inputs.shape[0]


def read_tkds(path: str | Path) -> TkdsData:
    """Reads and validates a `.tkds` file written by
    `tk_formats::nnue_dataset::write_dataset`.

    Raises `TkdsError` on any header mismatch (version, `input_len`,
    checksum) or truncated body -- never fails silently nor tries to "guess"
    a different format.
    """
    path = Path(path)
    raw = path.read_bytes()

    if len(raw) < HEADER_LEN:
        raise TkdsError(
            f"truncated .tkds file: expected a {HEADER_LEN}-byte header, "
            f"found {len(raw)} ({path})"
        )

    version, ruleset_tag, input_len, record_count, checksum = _HEADER_STRUCT.unpack_from(raw, 0)

    if version != FORMAT_VERSION:
        raise TkdsError(
            f"unsupported .tkds format version: {version} (expected {FORMAT_VERSION}) in {path}"
        )
    if ruleset_tag not in RULESET_NAMES:
        raise TkdsError(f"unknown ruleset_tag in .tkds header: {ruleset_tag} in {path}")
    if input_len != INPUT_LEN:
        raise TkdsError(
            f".tkds input_len does not match this encoding: file declares "
            f"{input_len}, expected {INPUT_LEN} in {path}"
        )

    expected_body_len = record_count * RECORD_LEN
    body = raw[HEADER_LEN:]
    if len(body) != expected_body_len:
        raise TkdsError(
            f"truncated .tkds file: expected a {expected_body_len}-byte body "
            f"({record_count} records), found {len(body)} in {path}"
        )

    computed = zlib.crc32(body) & 0xFFFFFFFF
    if computed != checksum:
        raise TkdsError(
            f".tkds checksum mismatch (corrupt file): header says "
            f"{checksum:#010x}, body computes {computed:#010x} in {path}"
        )

    records = np.frombuffer(body, dtype=_RECORD_DTYPE, count=record_count)

    inputs = np.ascontiguousarray(records["input"], dtype=np.float32)
    eval_score = records["eval_score"].astype(np.float32)
    game_result = records["game_result"].astype(np.float32)
    tb_raw = records["tablebase_value"]
    has_tablebase = tb_raw != NONE_TABLEBASE_VALUE
    tablebase_value = np.where(has_tablebase, tb_raw.astype(np.float32), np.nan).astype(np.float32)

    return TkdsData(
        ruleset_tag=ruleset_tag,
        inputs=inputs,
        eval_score=eval_score,
        game_result=game_result,
        tablebase_value=tablebase_value,
        has_tablebase=has_tablebase,
    )
