"""Tests for `tkformats.selfplay_dataset`'s pure format reader.

Moved here from `python/az/tests/test_dataset.py` (Fase de refactor
`tk-formats`): only the header/CRC-32/record-decoding/memmap contract, not
any training-side windowing or splitting -- that stays in `python/az`,
which has its own tests against its own `TkspWindow`/`TkspSplit`
(roadmap 3.4).
"""

from __future__ import annotations

import struct
import zlib
from pathlib import Path

import numpy as np
import pytest

from tkformats.selfplay_dataset import (
    AZ_INPUT_LEN,
    FORMAT_VERSION_V1,
    FORMAT_VERSION_V2,
    HEADER_LEN,
    INPUT_LEN,
    MAGIC,
    POLICY_LEN,
    RECORD_LEN_V1,
    RECORD_LEN_V2,
    ROOT_VALUE_SCALE,
    TkspError,
    open_tksp_memmap,
    record_len,
    read_tksp,
    read_tksp_header,
)

_HEADER_STRUCT = struct.Struct("<4sIBIIQI")


def _pack_record(seed: float, ply: int) -> bytes:
    input_values = np.array([seed + i * 0.5 for i in range(INPUT_LEN)], dtype="<f4")
    policy_values = np.array([i / POLICY_LEN for i in range(POLICY_LEN)], dtype="<f4")
    body = input_values.tobytes() + policy_values.tobytes()
    body += struct.pack("<hhH", 1, 12, ply)
    assert len(body) == RECORD_LEN_V1
    return body


def _write_tksp(path: Path, ruleset_tag: int, records: list[bytes]) -> None:
    body = b"".join(records)
    checksum = zlib.crc32(body) & 0xFFFFFFFF
    header = _HEADER_STRUCT.pack(
        MAGIC, FORMAT_VERSION_V1, ruleset_tag, INPUT_LEN, POLICY_LEN, len(records), checksum
    )
    assert len(header) == HEADER_LEN
    path.write_bytes(header + body)


def _pack_record_v2(
    seed: float, ply: int, game_id: int, root_value_quantized: int, flags: int = 0
) -> bytes:
    input_values = np.array([seed + i * 0.5 for i in range(INPUT_LEN)], dtype="<f4")
    policy_values = np.array([i / POLICY_LEN for i in range(POLICY_LEN)], dtype="<f4")
    body = input_values.tobytes() + policy_values.tobytes()
    body += struct.pack("<hhH", 1, 12, ply)
    body += struct.pack("<IhB", game_id, root_value_quantized, flags)
    assert len(body) == RECORD_LEN_V2
    return body


def _write_tksp_v2(path: Path, ruleset_tag: int, records: list[bytes]) -> None:
    body = b"".join(records)
    checksum = zlib.crc32(body) & 0xFFFFFFFF
    header = _HEADER_STRUCT.pack(
        MAGIC, FORMAT_VERSION_V2, ruleset_tag, INPUT_LEN, POLICY_LEN, len(records), checksum
    )
    assert len(header) == HEADER_LEN
    path.write_bytes(header + body)


def test_round_trip_preserves_shape_and_ruleset(tmp_path: Path) -> None:
    path = tmp_path / "sample.tksp"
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
    path = tmp_path / "bad-magic.tksp"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(0.0, 0)])

    raw = bytearray(path.read_bytes())
    raw[0:4] = b"NOPE"
    path.write_bytes(bytes(raw))

    with pytest.raises(TkspError, match="magic"):
        read_tksp(path)


def test_bad_version_is_rejected(tmp_path: Path) -> None:
    path = tmp_path / "bad-version.tksp"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(0.0, 0)])

    raw = bytearray(path.read_bytes())
    raw[4:8] = (99).to_bytes(4, "little")
    path.write_bytes(bytes(raw))

    with pytest.raises(TkspError, match="version"):
        read_tksp(path)


def test_bad_checksum_is_rejected(tmp_path: Path) -> None:
    path = tmp_path / "bad-checksum.tksp"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(0.0, 0)])

    raw = bytearray(path.read_bytes())
    raw[-1] ^= 0xFF
    path.write_bytes(bytes(raw))

    with pytest.raises(TkspError, match="checksum"):
        read_tksp(path)


def test_unknown_ruleset_tag_is_rejected(tmp_path: Path) -> None:
    path = tmp_path / "bad-ruleset.tksp"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(0.0, 0)])

    raw = bytearray(path.read_bytes())
    raw[8] = 200
    path.write_bytes(bytes(raw))

    with pytest.raises(TkspError, match="ruleset_tag"):
        read_tksp(path)


def test_truncated_body_is_rejected(tmp_path: Path) -> None:
    path = tmp_path / "truncated.tksp"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(0.0, 0), _pack_record(1.0, 1)])

    raw = path.read_bytes()[:-3]
    path.write_bytes(raw)

    with pytest.raises(TkspError, match="truncated"):
        read_tksp(path)


def test_read_tksp_v2_round_trips_the_new_fields(tmp_path: Path) -> None:
    path = tmp_path / "v2.tksp"
    records = [
        _pack_record_v2(1.0, 0, game_id=0, root_value_quantized=5000, flags=0),
        _pack_record_v2(2.0, 1, game_id=0, root_value_quantized=-10000, flags=1),
        _pack_record_v2(3.0, 0, game_id=1, root_value_quantized=10000, flags=0),
    ]
    _write_tksp_v2(path, ruleset_tag=0, records=records)

    data = read_tksp(path)

    assert data.has_game_id is True
    assert len(data) == 3
    assert data.game_id.tolist() == [0, 0, 1]
    assert data.flags.tolist() == [0, 1, 0]
    np.testing.assert_allclose(data.root_value, [5000 / ROOT_VALUE_SCALE, -1.0, 1.0], atol=1e-6)


def test_read_tksp_header_accepts_v2(tmp_path: Path) -> None:
    path = tmp_path / "v2.tksp"
    _write_tksp_v2(
        path, ruleset_tag=3, records=[_pack_record_v2(0.0, 0, game_id=0, root_value_quantized=0)]
    )

    header = read_tksp_header(path)

    assert header.ruleset_tag == 3
    assert header.record_count == 1


def test_read_tksp_v1_still_reads_with_game_id_disabled(tmp_path: Path) -> None:
    path = tmp_path / "v1.tksp"
    records = [_pack_record(1.0, 0), _pack_record(2.0, 5)]
    _write_tksp(path, ruleset_tag=0, records=records)

    data = read_tksp(path)

    assert data.has_game_id is False
    assert data.game_id.tolist() == [-1, -1]
    np.testing.assert_allclose(data.root_value, [0.0, 0.0])
    assert data.flags.tolist() == [0, 0]


# -- open_tksp_memmap / TkspMemmap (roadmap 3.4) -----------------------------


def test_open_tksp_memmap_gather_matches_read_tksp_v1(tmp_path: Path) -> None:
    path = tmp_path / "v1.tksp"
    records = [_pack_record(float(i), i) for i in range(10)]
    _write_tksp(path, ruleset_tag=3, records=records)

    full = read_tksp(path)
    mm = open_tksp_memmap(path)

    assert mm.ruleset_tag == 3
    assert mm.record_count == 10
    assert mm.has_game_id is False
    assert mm.total_stones == 50
    np.testing.assert_array_equal(mm.game_ids(), full.game_id)

    gathered = mm.gather(np.arange(10))
    np.testing.assert_allclose(gathered.inputs, full.inputs)
    np.testing.assert_allclose(gathered.policy, full.policy)
    np.testing.assert_allclose(gathered.result, full.result)
    np.testing.assert_allclose(gathered.margin, full.margin)
    np.testing.assert_array_equal(gathered.ply, full.ply)
    assert gathered.has_game_id is False


def test_open_tksp_memmap_gather_matches_read_tksp_v2(tmp_path: Path) -> None:
    path = tmp_path / "v2.tksp"
    records = [
        _pack_record_v2(1.0, 0, game_id=0, root_value_quantized=5000, flags=0),
        _pack_record_v2(2.0, 1, game_id=0, root_value_quantized=-10000, flags=1),
        _pack_record_v2(3.0, 0, game_id=1, root_value_quantized=10000, flags=0),
    ]
    _write_tksp_v2(path, ruleset_tag=0, records=records)

    full = read_tksp(path)
    mm = open_tksp_memmap(path)

    assert mm.has_game_id is True
    np.testing.assert_array_equal(mm.game_ids(), [0, 0, 1])

    # A subset, out of order and repeating an index -- gather must not
    # require sorted or unique indices.
    subset = np.array([2, 0, 0])
    gathered = mm.gather(subset)
    np.testing.assert_allclose(gathered.inputs, full.inputs[subset])
    np.testing.assert_array_equal(gathered.game_id, full.game_id[subset])
    np.testing.assert_allclose(gathered.root_value, full.root_value[subset])
    np.testing.assert_array_equal(gathered.flags, full.flags[subset])


def test_open_tksp_memmap_detects_truncation_without_reading_the_body(tmp_path: Path) -> None:
    path = tmp_path / "truncated.tksp"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(0.0, 0), _pack_record(1.0, 1)])
    raw = path.read_bytes()[:-3]
    path.write_bytes(raw)

    with pytest.raises(TkspError, match="truncated"):
        open_tksp_memmap(path)


def test_open_tksp_memmap_checksum_is_skipped_by_default(tmp_path: Path) -> None:
    path = tmp_path / "bad-checksum.tksp"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(0.0, 0)])
    raw = bytearray(path.read_bytes())
    raw[-1] ^= 0xFF
    path.write_bytes(bytes(raw))

    # Default: no checksum verification, opens fine despite the corruption.
    mm = open_tksp_memmap(path)
    assert mm.record_count == 1

    # verify_checksum=True catches the same corruption `read_tksp` does.
    with pytest.raises(TkspError, match="checksum"):
        open_tksp_memmap(path, verify_checksum=True)


def _pack_record_v2_wide(input_len: int, seed: float, ply: int, game_id: int) -> bytes:
    input_values = np.array([seed + i * 0.25 for i in range(input_len)], dtype="<f4")
    policy_values = np.array([i / POLICY_LEN for i in range(POLICY_LEN)], dtype="<f4")
    body = input_values.tobytes() + policy_values.tobytes()
    body += struct.pack("<hhH", 1, 12, ply)
    body += struct.pack("<IhB", game_id, 2500, 0)
    assert len(body) == input_len * 4 + POLICY_LEN * 4 + 13
    return body


def _write_tksp_v2_wide(path: Path, input_len: int, records: list[bytes], version: int = 2) -> None:
    body = b"".join(records)
    checksum = zlib.crc32(body) & 0xFFFFFFFF
    header = _HEADER_STRUCT.pack(
        MAGIC, version, 0, input_len, POLICY_LEN, len(records), checksum
    )
    path.write_bytes(header + body)


def test_v2_407_wide_round_trip(tmp_path: Path) -> None:
    path = tmp_path / "wide.tksp"
    records = [_pack_record_v2_wide(AZ_INPUT_LEN, 1.0 + k, ply=k, game_id=k // 2) for k in range(5)]
    _write_tksp_v2_wide(path, AZ_INPUT_LEN, records)

    assert record_len(FORMAT_VERSION_V2, INPUT_LEN) == 997
    assert record_len(FORMAT_VERSION_V2, AZ_INPUT_LEN) == 1677
    assert read_tksp_header(path).input_len == AZ_INPUT_LEN

    data = read_tksp(path)
    assert data.inputs.shape == (5, AZ_INPUT_LEN)
    assert data.has_game_id
    np.testing.assert_array_equal(data.ply, np.arange(5))
    np.testing.assert_array_equal(data.game_id, np.array([0, 0, 1, 1, 2]))
    np.testing.assert_allclose(data.root_value, 0.25)
    np.testing.assert_allclose(
        data.inputs[3], 4.0 + np.arange(AZ_INPUT_LEN, dtype=np.float32) * 0.25
    )

    mm = open_tksp_memmap(path, verify_checksum=True)
    assert mm.input_len == AZ_INPUT_LEN
    gathered = mm.gather(np.array([4, 1]))
    np.testing.assert_array_equal(gathered.inputs, data.inputs[[4, 1]])
    np.testing.assert_array_equal(gathered.ply, [4, 1])


def test_v2_237_wide_still_reads_next_to_407(tmp_path: Path) -> None:
    path = tmp_path / "base.tksp"
    _write_tksp_v2_wide(path, INPUT_LEN, [_pack_record_v2_wide(INPUT_LEN, 1.0, 0, 0)])
    assert read_tksp(path).inputs.shape == (1, INPUT_LEN)
    assert open_tksp_memmap(path).input_len == INPUT_LEN


@pytest.mark.parametrize("input_len", [300, 0, 453])
def test_unsupported_input_len_is_rejected(tmp_path: Path, input_len: int) -> None:
    path = tmp_path / "bad.tksp"
    # Body contents are irrelevant: the header check fires first.
    _write_tksp_v2_wide(path, input_len, [])
    with pytest.raises(TkspError, match="input_len"):
        read_tksp(path)
    with pytest.raises(TkspError, match="input_len"):
        open_tksp_memmap(path)


def test_v1_file_declaring_407_is_rejected(tmp_path: Path) -> None:
    path = tmp_path / "v1wide.tksp"
    _write_tksp_v2_wide(path, AZ_INPUT_LEN, [], version=FORMAT_VERSION_V1)
    with pytest.raises(TkspError, match="input_len"):
        read_tksp(path)
