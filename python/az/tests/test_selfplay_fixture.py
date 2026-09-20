"""Ancla de contrato entre el escritor real (`bins/tk-selfplay`, Rust) y el
lector real (`tkformats.selfplay_dataset`, Python) del formato `.tkds` (ADR 0016 D5).

A diferencia de `test_dataset.py` (que fabrica sus propios ficheros `.tkds`
con `_pack_record`/`_HEADER_STRUCT`, una reimplementación del formato solo
para probar el lector Python contra sí mismo), este test lee un fichero
generado de verdad por `tk-selfplay` (`fixtures/selfplay-fixture.tkds`, ver
`fixtures/README.md` para el comando exacto) con el lector real
(`read_tksp`), y compara campo a campo contra valores conocidos.

Esto es lo que un desacuerdo de layout entre los dos lados -- por ejemplo,
intercambiar `result` y `margin` en un lado, ambos `i16` y por tanto
indetectable por tipos o longitud -- pondría en rojo: `test_dataset.py` y
los tests de `crates/tk-formats/src/selfplay_dataset.rs` seguirían verdes porque cada
uno solo se prueba contra sí mismo.
"""

from __future__ import annotations

from pathlib import Path

import numpy as np

from tkformats.selfplay_dataset import INPUT_LEN, POLICY_LEN, read_tksp

FIXTURE_PATH = Path(__file__).parent / "fixtures" / "selfplay-fixture.tkds"


def test_fixture_shape_and_ruleset() -> None:
    data = read_tksp(FIXTURE_PATH)

    assert len(data) == 156
    assert data.ruleset_tag == 3  # bestemshi
    assert data.total_stones == 50
    assert data.inputs.shape == (156, INPUT_LEN)
    assert data.policy.shape == (156, POLICY_LEN)


def test_fixture_record_0_matches_known_values() -> None:
    data = read_tksp(FIXTURE_PATH)

    np.testing.assert_allclose(
        data.inputs[0][:5], [0.1, 0.0, 0.0, 0.0, 0.0], atol=1e-6
    )
    np.testing.assert_allclose(
        data.policy[0],
        [
            2.6749929e-17,
            1.0,
            6.2080707e-10,
            2.228571e-16,
            1.0484846e-08,
            0.0,
            0.0,
            0.0,
            0.0,
        ],
        atol=1e-6,
    )
    # Estos tres campos son el ancla real: si `result`/`margin` se
    # intercambiaran en un lado (los dos son `i16`), esta aserción exacta se
    # pondría en rojo aunque la forma y el checksum siguieran perfectos.
    assert float(data.result[0]) == -1.0
    assert float(data.margin[0]) == -6.0
    assert int(data.ply[0]) == 0


def test_fixture_record_1_matches_known_values() -> None:
    data = read_tksp(FIXTURE_PATH)

    np.testing.assert_allclose(
        data.inputs[1][:5], [0.12, 0.0, 0.0, 0.0, 0.0], atol=1e-6
    )
    np.testing.assert_allclose(
        data.policy[1],
        [
            2.9907001e-06,
            0.0,
            0.9999963,
            7.2772917e-07,
            2.6123995e-13,
            0.0,
            0.0,
            0.0,
            0.0,
        ],
        atol=1e-6,
    )
    assert float(data.result[1]) == 1.0
    assert float(data.margin[1]) == 6.0
    assert int(data.ply[1]) == 1


def test_fixture_last_record_matches_known_values() -> None:
    data = read_tksp(FIXTURE_PATH)

    np.testing.assert_allclose(
        data.inputs[-1][:5], [0.02, 0.0, 1.0, 0.0, 0.0], atol=1e-6
    )
    np.testing.assert_allclose(
        data.policy[-1],
        [
            1.0 / 3.0,
            0.0,
            1.0 / 3.0,
            1.0 / 3.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        ],
        atol=1e-6,
    )
    assert float(data.result[-1]) == 1.0
    assert float(data.margin[-1]) == 2.0
    assert int(data.ply[-1]) == 66


# --- Ancla entre versiones del formato (Fase 7, C3) -------------------------
#
# `selfplay-fixture-v2.tkds` se genero con el MISMO comando, la misma semilla
# y los mismos parametros que `selfplay-fixture.tkds`, pero con el escritor
# ya subido a la version 2 del formato. Los tres campos nuevos de v2
# (`game_id`, `root_value`, `flags`) son informacion que antes no se
# guardaba; las opciones nuevas de `tk-selfplay` (`--opening-plies`,
# `--temperature`, `--temperature-plies`) estan en su valor por defecto, que
# es el comportamiento de siempre.
#
# La afirmacion que hace este test es justamente esa: los cinco campos que ya
# existian en v1 valen EXACTAMENTE lo mismo en los dos ficheros, registro a
# registro. Es la prueba de no-regresion que los tests unitarios no pueden
# dar, porque compara dos artefactos reales generados por dos versiones
# distintas del binario, no dos llamadas a la misma version.

FIXTURE_V2_PATH = Path(__file__).parent / "fixtures" / "selfplay-fixture-v2.tkds"


def test_el_fixture_v2_se_lee_y_trae_los_campos_nuevos():
    data = read_tksp(FIXTURE_V2_PATH)

    assert data.has_game_id is True
    assert len(data) == 156
    # Las tres partidas del fixture, numeradas desde cero.
    assert sorted(set(int(g) for g in data.game_id)) == [0, 1, 2]
    # El bit 0 de `flags` esta reservado para *playout cap randomization*,
    # que ningun escritor pone todavia.
    assert set(int(f) for f in data.flags) == {0}
    # `root_value` llega ya desescalado al rango del valor de la busqueda.
    assert float(data.root_value.min()) >= -1.0
    assert float(data.root_value.max()) <= 1.0


def test_v2_conserva_bit_a_bit_los_campos_que_ya_existian_en_v1():
    v1 = read_tksp(FIXTURE_PATH)
    v2 = read_tksp(FIXTURE_V2_PATH)

    assert len(v1) == len(v2) == 156
    assert v1.has_game_id is False
    assert v2.has_game_id is True

    for campo in ("inputs", "policy", "result", "margin", "ply"):
        a = getattr(v1, campo)
        b = getattr(v2, campo)
        assert a.shape == b.shape, campo
        assert np.array_equal(a, b), (
            f"el campo {campo!r} cambio entre la v1 y la v2 del formato: los "
            "valores por defecto de `tk-selfplay` deberian dejar la partida "
            "exactamente igual que antes"
        )
