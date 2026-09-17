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
    read_tksp_many,
    train_val_split,
    train_val_split_many,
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


def test_read_tksp_many_single_path_matches_read_tksp(tmp_path: Path) -> None:
    path = tmp_path / "sample.tkds"
    records = [_pack_record(1.0, 0), _pack_record(-3.5, 7)]
    _write_tksp(path, ruleset_tag=3, records=records)

    single = read_tksp(path)
    many = read_tksp_many([path])

    assert many.ruleset_tag == single.ruleset_tag
    np.testing.assert_array_equal(many.inputs, single.inputs)
    np.testing.assert_array_equal(many.policy, single.policy)
    np.testing.assert_array_equal(many.result, single.result)
    np.testing.assert_array_equal(many.margin, single.margin)
    np.testing.assert_array_equal(many.ply, single.ply)


def test_read_tksp_many_concatenates_in_order(tmp_path: Path) -> None:
    path_a = tmp_path / "a.tkds"
    path_b = tmp_path / "b.tkds"
    _write_tksp(path_a, ruleset_tag=3, records=[_pack_record(1.0, 0), _pack_record(2.0, 1)])
    _write_tksp(path_b, ruleset_tag=3, records=[_pack_record(3.0, 2)])

    combined = read_tksp_many([path_a, path_b])
    data_a = read_tksp(path_a)
    data_b = read_tksp(path_b)

    assert len(combined) == len(data_a) + len(data_b)
    assert combined.ply.tolist() == [0, 1, 2]
    np.testing.assert_array_equal(combined.inputs[:2], data_a.inputs)
    np.testing.assert_array_equal(combined.inputs[2:], data_b.inputs)


def test_read_tksp_many_rejects_mismatched_ruleset_tag(tmp_path: Path) -> None:
    path_a = tmp_path / "a.tkds"
    path_b = tmp_path / "b.tkds"
    _write_tksp(path_a, ruleset_tag=3, records=[_pack_record(1.0, 0)])
    _write_tksp(path_b, ruleset_tag=0, records=[_pack_record(2.0, 1)])

    with pytest.raises(TkspError, match="ruleset_tag"):
        read_tksp_many([path_a, path_b])


def test_train_val_split_many_single_dataset_matches_train_val_split(tmp_path: Path) -> None:
    path = tmp_path / "sample.tkds"
    records = [_pack_record(float(i), i) for i in range(20)]
    _write_tksp(path, ruleset_tag=0, records=records)
    data = read_tksp(path)

    old = train_val_split(data, val_fraction=0.25)
    new = train_val_split_many([data], val_fraction=0.25)

    assert len(old.train) == len(new.train)
    assert len(old.val) == len(new.val)
    np.testing.assert_array_equal(old.train.inputs.numpy(), new.train.inputs.numpy())
    np.testing.assert_array_equal(old.val.inputs.numpy(), new.val.inputs.numpy())


def test_train_val_split_many_splits_each_file_before_concatenating(tmp_path: Path) -> None:
    path_a = tmp_path / "a.tkds"
    path_b = tmp_path / "b.tkds"
    # Offset de 100 en b para que sus filas sean distinguibles de las de a.
    records_a = [_pack_record(float(i), i) for i in range(20)]
    records_b = [_pack_record(float(100 + i), i) for i in range(8)]
    _write_tksp(path_a, ruleset_tag=0, records=records_a)
    _write_tksp(path_b, ruleset_tag=0, records=records_b)

    data_a = read_tksp(path_a)
    data_b = read_tksp(path_b)
    split = train_val_split_many([data_a, data_b], val_fraction=0.25)

    # a: n=20 -> n_val=max(1,round(5))=5, n_train=15
    # b: n=8  -> n_val=max(1,round(2))=2, n_train=6
    assert len(split.train) == 15 + 6
    assert len(split.val) == 5 + 2

    train_inputs = split.train.inputs.numpy()
    val_inputs = split.val.inputs.numpy()

    # Los primeros 15 registros de entrenamiento vienen del bloque inicial de
    # a, los 6 siguientes del de b -- no un batido global de ambos ficheros.
    np.testing.assert_allclose(train_inputs[:15], data_a.inputs[:15])
    np.testing.assert_allclose(train_inputs[15:], data_b.inputs[:6])

    # Los primeros 5 de validación vienen del final de a, los 2 siguientes
    # del final de b: cada fichero aporta su propio corte, no solo el total.
    np.testing.assert_allclose(val_inputs[:5], data_a.inputs[15:])
    np.testing.assert_allclose(val_inputs[5:], data_b.inputs[6:])
