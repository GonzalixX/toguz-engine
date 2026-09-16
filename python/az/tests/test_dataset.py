from __future__ import annotations

import struct
import zlib
from pathlib import Path

import numpy as np
import pytest

from dataset import (
    FORMAT_VERSION,
    HEADER_LEN,
    INPUT_LEN,
    MAGIC,
    POLICY_LEN,
    RECORD_LEN,
    TkspError,
    read_tksp,
    train_val_split,
)

_HEADER_STRUCT = struct.Struct("<4sIBIIQI")


def _pack_record(seed: float, ply: int) -> bytes:
    input_values = np.array([seed + i * 0.5 for i in range(INPUT_LEN)], dtype="<f4")
    policy_values = np.array([i / POLICY_LEN for i in range(POLICY_LEN)], dtype="<f4")
    body = input_values.tobytes() + policy_values.tobytes()
    body += struct.pack("<hhH", 1, 12, ply)
    assert len(body) == RECORD_LEN
    return body


def _write_tksp(path: Path, ruleset_tag: int, records: list[bytes]) -> None:
    body = b"".join(records)
    checksum = zlib.crc32(body) & 0xFFFFFFFF
    header = _HEADER_STRUCT.pack(
        MAGIC, FORMAT_VERSION, ruleset_tag, INPUT_LEN, POLICY_LEN, len(records), checksum
    )
    assert len(header) == HEADER_LEN
    path.write_bytes(header + body)


def test_round_trip_preserves_shape_and_ruleset(tmp_path: Path) -> None:
    path = tmp_path / "sample.tkds"
    records = [_pack_record(1.0, 0), _pack_record(-3.5, 7)]
    _write_tksp(path, ruleset_tag=3, records=records)

    data = read_tksp(path)

    assert data.ruleset_tag == 3
    assert data.total_stones == 50
    assert len(data) == 2
    assert data.inputs.shape == (2, INPUT_LEN)
    assert data.policy.shape == (2, POLICY_LEN)
    assert data.result.shape == (2,)
    assert data.margin.shape == (2,)
    assert data.ply.tolist() == [0, 7]
    np.testing.assert_allclose(data.result, [1.0, 1.0])
    np.testing.assert_allclose(data.margin, [12.0, 12.0])


def test_bad_magic_is_rejected(tmp_path: Path) -> None:
    path = tmp_path / "bad-magic.tkds"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(0.0, 0)])

    raw = bytearray(path.read_bytes())
    raw[0:4] = b"NOPE"
    path.write_bytes(bytes(raw))

    with pytest.raises(TkspError, match="magia"):
        read_tksp(path)


def test_bad_version_is_rejected(tmp_path: Path) -> None:
    path = tmp_path / "bad-version.tkds"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(0.0, 0)])

    raw = bytearray(path.read_bytes())
    raw[4:8] = (99).to_bytes(4, "little")
    path.write_bytes(bytes(raw))

    with pytest.raises(TkspError, match="versión"):
        read_tksp(path)


def test_bad_checksum_is_rejected(tmp_path: Path) -> None:
    path = tmp_path / "bad-checksum.tkds"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(0.0, 0)])

    raw = bytearray(path.read_bytes())
    raw[-1] ^= 0xFF
    path.write_bytes(bytes(raw))

    with pytest.raises(TkspError, match="checksum"):
        read_tksp(path)


def test_unknown_ruleset_tag_is_rejected(tmp_path: Path) -> None:
    path = tmp_path / "bad-ruleset.tkds"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(0.0, 0)])

    raw = bytearray(path.read_bytes())
    raw[8] = 200
    path.write_bytes(bytes(raw))

    with pytest.raises(TkspError, match="ruleset_tag"):
        read_tksp(path)


def test_truncated_body_is_rejected(tmp_path: Path) -> None:
    path = tmp_path / "truncated.tkds"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(0.0, 0), _pack_record(1.0, 1)])

    raw = path.read_bytes()[:-3]
    path.write_bytes(raw)

    with pytest.raises(TkspError, match="truncado"):
        read_tksp(path)


def test_train_val_split_does_not_mix_the_cut(tmp_path: Path) -> None:
    path = tmp_path / "split.tkds"
    records = [_pack_record(float(i), i) for i in range(20)]
    _write_tksp(path, ruleset_tag=0, records=records)

    data = read_tksp(path)
    split = train_val_split(data, val_fraction=0.25)

    assert len(split.train) + len(split.val) == len(data)
    assert len(split.val) == 5
    assert len(split.train) == 15
