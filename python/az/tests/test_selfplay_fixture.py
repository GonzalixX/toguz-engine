"""Ancla de contrato entre el escritor real (`bins/tk-selfplay`, Rust) y el
lector real (`dataset.py`, Python) del formato `.tkds` (ADR 0016 D5).

A diferencia de `test_dataset.py` (que fabrica sus propios ficheros `.tkds`
con `_pack_record`/`_HEADER_STRUCT`, una reimplementación del formato solo
para probar el lector Python contra sí mismo), este test lee un fichero
generado de verdad por `tk-selfplay` (`fixtures/selfplay-fixture.tkds`, ver
`fixtures/README.md` para el comando exacto) con el lector real
(`read_tksp`), y compara campo a campo contra valores conocidos.

Esto es lo que un desacuerdo de layout entre los dos lados -- por ejemplo,
intercambiar `result` y `margin` en un lado, ambos `i16` y por tanto
indetectable por tipos o longitud -- pondría en rojo: `test_dataset.py` y
los tests de `bins/tk-selfplay/src/dataset.rs` seguirían verdes porque cada
uno solo se prueba contra sí mismo.
"""

from __future__ import annotations

from pathlib import Path

import numpy as np

from dataset import INPUT_LEN, POLICY_LEN, read_tksp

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
