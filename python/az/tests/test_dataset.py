from __future__ import annotations

import struct
import warnings
import zlib
from pathlib import Path

import numpy as np
import pytest

from dataset import (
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
    read_tksp,
    read_tksp_header,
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


def test_train_val_split_many_consumes_the_input_list(tmp_path: Path) -> None:
    """`train_val_split_many` debe vaciar la lista que recibe (contrato
    explícito de su firma/docstring), no dejarla llena de referencias -- eso
    permitiría a un llamador futuro seguir usándola por error creyendo que
    sigue siendo válida, y una segunda llamada con la misma lista fallaría
    con un error opaco en vez de "lista vacía".
    """
    path_a = tmp_path / "a.tkds"
    path_b = tmp_path / "b.tkds"
    _write_tksp(path_a, ruleset_tag=0, records=[_pack_record(float(i), i) for i in range(20)])
    _write_tksp(path_b, ruleset_tag=0, records=[_pack_record(float(100 + i), i) for i in range(8)])

    data_list = [read_tksp(path_a), read_tksp(path_b)]

    train_val_split_many(data_list, val_fraction=0.25)

    assert data_list == []


def test_train_val_split_many_rounding_to_zero_floors_to_one_val_record(tmp_path: Path) -> None:
    """Cuando `round(n * val_fraction)` da 0 para un fichero, el `max(1, ...)`
    por fichero garantiza al menos un registro de validación en vez de
    fallar o dejarlo sin validación -- sin lanzar `ValueError`.
    """
    path = tmp_path / "small.tkds"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(float(i), i) for i in range(5)])
    data = read_tksp(path)

    # round(5 * 0.1) == round(0.5) == 0 (redondeo a par de Python), así que
    # sin el max(1, ...) esto daría n_val=0.
    split = train_val_split_many([data], val_fraction=0.1)

    assert len(split.val) == 1
    assert len(split.train) == 4


def test_train_val_split_many_rejects_a_single_record_file(tmp_path: Path) -> None:
    """Un fichero de 1 registro no puede aportar entrenamiento y validación a
    la vez: el `max(1, ...)` que salva el caso de redondeo a 0 se come el
    único registro disponible y no deja nada para entrenar. El error debe
    nombrar el índice y el `n` del fichero responsable.
    """
    path = tmp_path / "one.tkds"
    _write_tksp(path, ruleset_tag=0, records=[_pack_record(0.0, 0)])
    data = read_tksp(path)

    with pytest.raises(ValueError, match=r"índice 0.*n=1"):
        train_val_split_many([data], val_fraction=0.1)


def test_train_val_split_many_effective_val_fraction_is_at_least_nominal(
    tmp_path: Path,
) -> None:
    """Con ventana de varios ficheros, la fracción efectiva de validación es
    **>=** `val_fraction`, nunca menor: cada fichero aporta al menos un
    registro de validación (`max(1, ...)`), así que un fichero pequeño de la
    ventana empuja la fracción global por encima de la nominal en vez de
    diluirla.
    """
    path_big = tmp_path / "big.tkds"
    path_small = tmp_path / "small.tkds"
    _write_tksp(
        path_big, ruleset_tag=0, records=[_pack_record(float(i), i) for i in range(200)]
    )
    _write_tksp(
        path_small, ruleset_tag=0, records=[_pack_record(float(1000 + i), i) for i in range(3)]
    )
    data_big = read_tksp(path_big)
    data_small = read_tksp(path_small)
    val_fraction = 0.05

    # big: round(200*0.05)=10 (exacto, sin flooring). small: round(3*0.05)=0
    # -> max(1,0)=1, es decir 1/3 = 0.333 en ese fichero, muy por encima de
    # la fracción nominal.
    split = train_val_split_many([data_big, data_small], val_fraction=val_fraction)

    total = len(split.train) + len(split.val)
    effective_fraction = len(split.val) / total
    assert effective_fraction >= val_fraction
    assert len(split.val) == 10 + 1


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


# -- Formato de fichero versión 2 (game_id, root_value, flags) --------------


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


def _write_tksp_v2_games(path: Path, ruleset_tag: int, game_sizes: list[int]) -> None:
    """Writes a v2 `.tkds` file made of consecutive games, one game per
    entry of `game_sizes`, sequential `game_id` starting at 0, `ply`
    resetting to 0 at the start of each game -- for tests of the by-game
    split logic.
    """
    records = []
    for game_id, size in enumerate(game_sizes):
        for ply in range(size):
            root_value = ((game_id * 37 + ply) % 2001) - 1000  # varied, in [-1000, 1000]
            records.append(
                _pack_record_v2(
                    seed=float(game_id * 100 + ply), ply=ply, game_id=game_id,
                    root_value_quantized=root_value,
                )
            )
    _write_tksp_v2(path, ruleset_tag, records)


def test_read_tksp_v2_round_trips_the_new_fields(tmp_path: Path) -> None:
    path = tmp_path / "v2.tkds"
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
    path = tmp_path / "v2.tkds"
    _write_tksp_v2(
        path, ruleset_tag=3, records=[_pack_record_v2(0.0, 0, game_id=0, root_value_quantized=0)]
    )

    header = read_tksp_header(path)

    assert header.ruleset_tag == 3
    assert header.record_count == 1


def test_read_tksp_v1_still_reads_with_game_id_disabled(tmp_path: Path) -> None:
    path = tmp_path / "v1.tkds"
    records = [_pack_record(1.0, 0), _pack_record(2.0, 5)]
    _write_tksp(path, ruleset_tag=0, records=records)

    data = read_tksp(path)

    assert data.has_game_id is False
    assert data.game_id.tolist() == [-1, -1]
    np.testing.assert_allclose(data.root_value, [0.0, 0.0])
    assert data.flags.tolist() == [0, 0]


def test_concat_v1_and_v2_gives_has_game_id_false(tmp_path: Path) -> None:
    path_v1 = tmp_path / "v1.tkds"
    path_v2 = tmp_path / "v2.tkds"
    _write_tksp(path_v1, ruleset_tag=0, records=[_pack_record(1.0, 0)])
    _write_tksp_v2(
        path_v2, ruleset_tag=0, records=[_pack_record_v2(2.0, 0, game_id=0, root_value_quantized=0)]
    )

    combined = read_tksp_many([path_v1, path_v2])

    assert combined.has_game_id is False
    assert len(combined) == 2


def test_concat_two_v2_gives_has_game_id_true_and_unique_game_ids(tmp_path: Path) -> None:
    path_a = tmp_path / "a.tkds"
    path_b = tmp_path / "b.tkds"
    # a tiene partidas 0, 1, 2; b también numera sus partidas 0, 1 -- sin el
    # desplazamiento se solaparían con las de a.
    _write_tksp_v2_games(path_a, ruleset_tag=0, game_sizes=[2, 2, 2])
    _write_tksp_v2_games(path_b, ruleset_tag=0, game_sizes=[3, 3])

    combined = read_tksp_many([path_a, path_b])

    assert combined.has_game_id is True
    # a aporta ids 0, 1, 2 (max=2); b se desplaza en +3 -> 3, 4.
    assert combined.game_id.tolist() == [0, 0, 1, 1, 2, 2, 3, 3, 3, 4, 4, 4]
    # ids únicos en todo el resultado, ninguna colisión entre ficheros.
    assert len(set(combined.game_id.tolist())) == 5


def test_train_val_split_by_game_does_not_cut_any_game(tmp_path: Path) -> None:
    path = tmp_path / "games.tkds"
    # Partidas de tamaños 10, 15, 5, 20, 10 (total 60). Límites interiores:
    # 10, 25, 30, 50. val_fraction=0.2 -> objetivo = 60*0.8 = 48, el límite
    # más cercano es 50 (partida de índice 3 completa cae en entrenamiento).
    _write_tksp_v2_games(path, ruleset_tag=0, game_sizes=[10, 15, 5, 20, 10])
    data = read_tksp(path)

    split = train_val_split(data, val_fraction=0.2)

    assert len(split.train) == 50
    assert len(split.val) == 10
    # `TkspDataset` no expone `game_id` (no cambia de aridad), así que la
    # comprobación de "ninguna partida partida" mira los ids en `data`
    # (la fuente sin partir) en los mismos rangos de índice que produjo
    # `train_val_split`.
    train_ids = set(data.game_id[:50].tolist())
    val_ids = set(data.game_id[50:].tolist())
    assert train_ids == {0, 1, 2, 3}
    assert val_ids == {4}
    assert train_ids.isdisjoint(val_ids)


def _expected_seeds(game_sizes: list[int]) -> list[float]:
    """Reproduces the `seed` sequence that `_write_tksp_v2_games` bakes into
    `input[:, 0]` (`input_values[0] == seed`, see `_pack_record_v2`), so a
    test can check exactly which rows ended up on which side of a split
    without `TkspDataset` needing to expose `game_id`.
    """
    seeds = []
    for game_id, size in enumerate(game_sizes):
        for ply in range(size):
            seeds.append(float(game_id * 100 + ply))
    return seeds


def test_train_val_split_many_by_game_does_not_cut_any_game_across_files(
    tmp_path: Path,
) -> None:
    path_a = tmp_path / "a.tkds"
    path_b = tmp_path / "b.tkds"
    # a: 3 partidas de 10 (total 30). val_fraction=0.3 -> objetivo=21,
    # límites interiores [10, 20], el más cercano es 20 -> n_train=20 (2
    # partidas), n_val=10 (1 partida).
    _write_tksp_v2_games(path_a, ruleset_tag=0, game_sizes=[10, 10, 10])
    # b: 4 partidas de 5 (total 20). val_fraction=0.3 -> objetivo=14,
    # límites interiores [5, 10, 15], el más cercano es 15 -> n_train=15 (3
    # partidas), n_val=5 (1 partida).
    _write_tksp_v2_games(path_b, ruleset_tag=0, game_sizes=[5, 5, 5, 5])

    data_a = read_tksp(path_a)
    data_b = read_tksp(path_b)
    split = train_val_split_many([data_a, data_b], val_fraction=0.3)

    assert len(split.train) == 20 + 15
    assert len(split.val) == 10 + 5

    # `TkspDataset` no expone `game_id` (no cambia de aridad, ver
    # `TkspDataset.__getitem__`): esta comprobación usa `input[:, 0]` (== el
    # `seed` con el que se generó cada fila) para verificar, fila a fila, que
    # entrenamiento y validación contienen exactamente los bloques por
    # partida esperados -- ninguna partida a caballo entre los dos lados, y
    # cada fichero aporta su propio corte antes de concatenar.
    seeds_a = _expected_seeds([10, 10, 10])
    seeds_b = _expected_seeds([5, 5, 5, 5])
    expected_train_seeds = seeds_a[:20] + seeds_b[:15]
    expected_val_seeds = seeds_a[20:] + seeds_b[15:]

    np.testing.assert_allclose(split.train.inputs.numpy()[:, 0], expected_train_seeds)
    np.testing.assert_allclose(split.val.inputs.numpy()[:, 0], expected_val_seeds)


def test_train_val_split_by_game_degrades_to_contiguous_on_a_single_game(
    tmp_path: Path,
) -> None:
    """Sin ningún límite interior de partida (una sola partida en todo el
    fichero) ya no se lanza `ValueError`: se degrada al corte contiguo
    aproximado de siempre, con un aviso explicando por qué.
    """
    path = tmp_path / "one-game.tkds"
    _write_tksp_v2_games(path, ruleset_tag=0, game_sizes=[20])
    data = read_tksp(path)

    with pytest.warns(UserWarning, match="una sola partida"):
        split = train_val_split(data, val_fraction=0.2)

    # Mismo criterio que la rama has_game_id=False: max(1, round(20*0.2)) = 4.
    assert len(split.val) == 4
    assert len(split.train) == 16


def test_train_val_split_by_game_warns_when_achieved_fraction_is_far_off(
    tmp_path: Path,
) -> None:
    """Con dos partidas de 9.000 registros y `val_fraction=0.1`, el único
    límite interior está en 9.000 -- un 50/50 muy lejos de lo pedido -- y eso
    debe avisar, no fallar en silencio.
    """
    path = tmp_path / "two-big-games.tkds"
    _write_tksp_v2_games(path, ruleset_tag=0, game_sizes=[9000, 9000])
    data = read_tksp(path)

    with pytest.warns(UserWarning, match=r"pedido 0\.1000, conseguido 0\.5000"):
        split = train_val_split(data, val_fraction=0.1)

    assert len(split.train) == 9000
    assert len(split.val) == 9000


def test_train_val_split_by_game_does_not_warn_when_close_enough(tmp_path: Path) -> None:
    """Con un límite de partida razonablemente cerca de lo pedido, no debe
    emitirse ningún aviso.
    """
    path = tmp_path / "close-enough.tkds"
    # Partidas de 90 y 10 (total 100). val_fraction=0.1 -> objetivo=90, el
    # único límite interior es justo 90: conseguido == pedido, sin aviso.
    _write_tksp_v2_games(path, ruleset_tag=0, game_sizes=[90, 10])
    data = read_tksp(path)

    with warnings.catch_warnings():
        warnings.simplefilter("error")
        split = train_val_split(data, val_fraction=0.1)

    assert len(split.train) == 90
    assert len(split.val) == 10


def test_train_val_split_many_warns_when_a_single_window_file_has_one_game(
    tmp_path: Path,
) -> None:
    """La ventana mixta de `train_val_split_many` decide el corte de toda una
    generación: si uno de los ficheros de la ventana tiene una sola partida,
    ese fichero se degrada al corte contiguo con un aviso, pero el resto de
    la ventana (y el entrenamiento entero) no aborta.
    """
    path_multi = tmp_path / "multi.tkds"
    path_single = tmp_path / "single.tkds"
    _write_tksp_v2_games(path_multi, ruleset_tag=0, game_sizes=[10, 10, 10])
    _write_tksp_v2_games(path_single, ruleset_tag=0, game_sizes=[20])

    data_multi = read_tksp(path_multi)
    data_single = read_tksp(path_single)

    with pytest.warns(UserWarning, match="una sola partida"):
        split = train_val_split_many([data_multi, data_single], val_fraction=0.2)

    # multi: n=30, objetivo=24, límites interiores [10, 20] -> el más cercano
    # es 20 -> n_train=20, n_val=10.
    # single: n=20, sin límite interior -> degrada a max(1, round(4))=4 val,
    # 16 train.
    assert len(split.train) == 20 + 16
    assert len(split.val) == 10 + 4


def test_train_val_split_has_game_id_false_matches_pre_existing_cut(tmp_path: Path) -> None:
    """Ancla de no regresión: con `has_game_id=False` (fichero v1), el corte
    debe seguir siendo exactamente el bloque contiguo aproximado de siempre,
    no el corte por límite de partida.
    """
    path = tmp_path / "v1.tkds"
    records = [_pack_record(float(i), i) for i in range(20)]
    _write_tksp(path, ruleset_tag=0, records=records)
    data = read_tksp(path)
    assert data.has_game_id is False

    split = train_val_split(data, val_fraction=0.25)

    assert len(split.train) == 15
    assert len(split.val) == 5
