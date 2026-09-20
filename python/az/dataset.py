"""Lógica de entrenamiento sobre el dataset de autojuego `.tkds` (ADR 0016
D5, addendum "Paso 5"; extendido a la versión 2 del formato en la Fase 7,
Bloque C).

El lector del formato en sí (cabecera, checksum, layout de registro, ambas
versiones) vive en `tkformats.selfplay_dataset` (fuente de verdad en Rust:
`crates/tk-formats/src/selfplay_dataset.rs`); quien necesite esos nombres de
formato (`TkspHeader`, `read_tksp_header`, las constantes de layout, etc.)
los importa directamente de ahí, no de este módulo. Este módulo solo importa
internamente lo que usa y añade la lógica propia de entrenamiento que no
tiene sentido en un lector genérico: ventaneo de varias generaciones
(`read_tksp_many`, `_concat_datas`), y partición entrenamiento/validación
consciente de límites de partida (`train_val_split`/`train_val_split_many`).

`result` y `margin` van desde el punto de vista de quien mueve en esa
posicion, no desde blancas (mismo criterio que `tkformats.nnue_dataset`). El
campo `ply` es el que permite la vigilancia de la perdida por fase de
partida que `docs/history/fase-5.md` §Risks exige (ver `PLY_BINS` en
`train_az.py`).
"""

from __future__ import annotations

import warnings
from collections.abc import Sequence
from pathlib import Path
from typing import NamedTuple

import numpy as np
import torch
from torch.utils.data import Dataset

from tkformats.selfplay_dataset import (
    DATA_FIELD_SPECS,
    DATA_FIELDS,
    RULESET_NAMES,
    TkspData,
    TkspError,
    read_tksp,
)

__all__ = [
    "Split",
    "TkspDataset",
    "read_tksp_many",
    "require_matching_ruleset_tag",
    "train_val_split",
    "train_val_split_many",
]


def _concat_datas(datas: Sequence[TkspData]) -> TkspData:
    """Concatenates a sequence of `TkspData` that share `ruleset_tag`, in order.

    Private helper with a single caller, `read_tksp_many`, which checks
    `ruleset_tag` matches explicitly (raising `TkspError`) before calling
    this -- that is why this function does not validate it itself. (Despite
    an earlier version of this docstring claiming otherwise,
    `train_val_split_many` never calls this: it builds its own
    pre-allocated output arrays instead, see its docstring.) With a single
    element it returns it as-is, no copy.

    `has_game_id` on the result is `True` only if every input `TkspData` has
    it -- concatenating a version 1 file (no real game id) with a version 2
    one degrades to `False` for the whole result, since the -1 filler would
    otherwise be indistinguishable from a real id.

    `game_id` needs care: two different `.tkds` files independently number
    their games starting at 0, so naively concatenating the `game_id` column
    would collide ids that came from different files. When `has_game_id` is
    `True`, each file's ids are shifted by the running maximum id seen so far
    plus one, so the result has ids unique across the whole concatenation.
    """
    if len(datas) == 1:
        return datas[0]
    ruleset_tag = datas[0].ruleset_tag
    has_game_id = all(d.has_game_id for d in datas)

    fields = {
        field: np.concatenate([getattr(d, field) for d in datas], axis=0)
        for field in DATA_FIELDS
        if field != "game_id"
    }

    if has_game_id:
        shifted = []
        offset = 0
        for d in datas:
            shifted.append(d.game_id + offset)
            if len(d.game_id) > 0:
                offset += int(d.game_id.max()) + 1
        fields["game_id"] = np.concatenate(shifted, axis=0)
    else:
        fields["game_id"] = np.concatenate([d.game_id for d in datas], axis=0)

    return TkspData(ruleset_tag=ruleset_tag, has_game_id=has_game_id, **fields)


def require_matching_ruleset_tag(
    paths: Sequence[str | Path], datas: Sequence[TkspData]
) -> None:
    """Lanza `TkspError` si dos de `datas` (ya leídos de los `paths`
    correspondientes, mismo orden, misma longitud) declaran un `ruleset_tag`
    distinto -- nombra los dos primeros ficheros en desacuerdo.

    Factorizada aparte de `read_tksp_many` (que la usa) para que
    `train_az.py` pueda validar una ventana de repetición que ya ha leído
    del disco **una sola vez** sin repetir esta comprobación a mano ni volver
    a leer los ficheros solo para revalidar -- ver `train_az.py::train`, que
    la llama directamente sobre la lista de `TkspData` que también usa para
    `train_val_split_many`.
    """
    path_list = list(paths)
    data_list = list(datas)
    if len(path_list) != len(data_list):
        raise ValueError(
            f"paths y datas deben tener la misma longitud ({len(path_list)} frente a "
            f"{len(data_list)})"
        )
    if not data_list:
        return

    first_path, first_data = path_list[0], data_list[0]
    for path, data in zip(path_list[1:], data_list[1:]):
        if data.ruleset_tag != first_data.ruleset_tag:
            raise TkspError(
                "ruleset_tag no coincide entre los ficheros .tkds de la ventana de "
                f"entrenamiento: {first_path} declara {first_data.ruleset_tag} "
                f"({RULESET_NAMES[first_data.ruleset_tag]}), {path} declara "
                f"{data.ruleset_tag} ({RULESET_NAMES[data.ruleset_tag]}) -- mezclar "
                "reglamentos distintos en un mismo entrenamiento no tiene sentido"
            )


def read_tksp_many(paths: Sequence[str | Path]) -> TkspData:
    """Lee y concatena varios ficheros `.tkds` de autojuego en un solo `TkspData`.

    Pensado para entrenar sobre una ventana de repetición de varias
    generaciones de autojuego (`train_az.py --dataset gen1.tkds gen2.tkds
    ...`): cada fichero se lee y valida por separado con `read_tksp` de
    siempre (misma magia, versión, longitudes y checksum CRC-32 -- ningún
    camino nuevo de validación) y solo después se concatenan los arrays
    (`_concat_datas`), en el mismo orden en que vienen las rutas. Con una
    sola ruta devuelve exactamente el mismo `TkspData` que `read_tksp(ruta)`.

    Lanza `TkspError` (vía `require_matching_ruleset_tag`) si dos de los
    ficheros declaran un `ruleset_tag` distinto en su cabecera -- mezclar
    reglamentos distintos en un mismo entrenamiento no tiene sentido
    (tablero, `total_stones` y semántica de `margin` distintos entre
    reglamentos).

    Nota de memoria: esta función lee cada fichero de la lista, por lo que
    llamarla y luego volver a llamar a `read_tksp`/`read_tksp_many` sobre las
    mismas rutas duplica el pico de memoria (todo el contenido decodificado
    dos veces a la vez). `train_az.py` evita justo eso: lee cada fichero una
    sola vez y usa `require_matching_ruleset_tag` directamente en vez de
    volver a llamar aquí.
    """
    path_list = [Path(p) for p in paths]
    if not path_list:
        raise ValueError("read_tksp_many requiere al menos una ruta")

    datas = [read_tksp(p) for p in path_list]
    require_matching_ruleset_tag(path_list, datas)
    return _concat_datas(datas)


class TkspDataset(Dataset):
    """Envuelve un `TkspData` como `torch.utils.data.Dataset` para `DataLoader`.

    Cada elemento es una tupla `(input, policy, result, margin, ply)` de
    tensores -- exactamente cinco, sin cambios por la versión 2 del formato:
    `game_id`, `root_value` y `flags` solo se usan para decidir la partición
    train/val (`train_val_split`/`train_val_split_many`), no viajan dentro
    del lote de entrenamiento.
    """

    def __init__(self, data: TkspData, indices: np.ndarray | slice | None = None) -> None:
        if indices is None:
            indices = slice(None)
        self.inputs = torch.from_numpy(np.ascontiguousarray(data.inputs[indices]))
        self.policy = torch.from_numpy(np.ascontiguousarray(data.policy[indices]))
        self.result = torch.from_numpy(np.ascontiguousarray(data.result[indices]))
        self.margin = torch.from_numpy(np.ascontiguousarray(data.margin[indices]))
        self.ply = torch.from_numpy(np.ascontiguousarray(data.ply[indices]))

    def __len__(self) -> int:
        return self.inputs.shape[0]

    def __getitem__(self, idx: int):
        return (
            self.inputs[idx],
            self.policy[idx],
            self.result[idx],
            self.margin[idx],
            self.ply[idx],
        )


class Split(NamedTuple):
    """Partición entrenamiento/validación de un `TkspData`."""

    train: TkspDataset
    val: TkspDataset


# Si la fracción de validación realmente conseguida por el corte de partida
# más cercano se aleja de la pedida más de esto (en valor absoluto), avisamos
# en vez de fallar: un entrenamiento desatendido no debe morir por una
# desviación que sigue siendo un `val_fraction` razonable, solo distinto del
# pedido.
_VAL_FRACTION_WARN_TOLERANCE = 0.05


def _nearest_game_boundary_split(game_id: np.ndarray, val_fraction: float, context: str) -> int:
    """Devuelve `n_train` tal que `data[:n_train]` es entrenamiento y
    `data[n_train:]` es validación, cortando en el límite de partida (el
    punto donde `game_id` cambia de valor) más cercano al punto fraccional
    `n * (1 - val_fraction)` -- el punto que daría exactamente `val_fraction`
    si se pudiera cortar por registro suelto.

    Solo considera límites interiores (entre el índice 1 y `n - 1`). Si la
    fracción de validación realmente conseguida se aleja de la pedida en más
    de `_VAL_FRACTION_WARN_TOLERANCE`, emite un `warnings.warn` con la
    fracción pedida, la conseguida y cuántas partidas tiene el fichero --
    esto puede pasar con pocas partidas grandes, donde los límites
    interiores están lejos entre sí (p. ej. dos partidas de 9.000 registros
    solo tienen un límite interior, en 9.000, así que cualquier
    `val_fraction` que no sea 0.5 queda desviado).

    Si no existe ningún límite interior -- es decir, todo `game_id` es el
    mismo valor (una sola partida en todo el fichero/split) -- degrada al
    corte contiguo aproximado de siempre (`max(1, round(n * val_fraction))`
    registros de cola, mismo criterio que la rama `has_game_id=False`) y
    avisa con `warnings.warn` explicando por qué, en vez de lanzar
    `ValueError`: un entrenamiento desatendido no debe abortar a mitad de una
    campaña solo porque un fichero de la ventana resultó tener una sola
    partida. `context` identifica el fichero/dataset responsable en el
    mensaje.
    """
    n = len(game_id)
    target = n * (1.0 - val_fraction)
    boundaries = np.nonzero(np.diff(game_id) != 0)[0] + 1
    if boundaries.size == 0:
        n_val = max(1, int(round(n * val_fraction)))
        n_train = n - n_val
        if n_train <= 0:
            raise ValueError(
                f"val_fraction={val_fraction} deja 0 registros de entrenamiento sobre "
                f"{n} totales en {context} (una sola partida, sin corte por límite posible)"
            )
        warnings.warn(
            f"{context} contiene una sola partida (game_id constante, n={n}): no hay "
            "ningún límite de partida donde cortar, se degrada al corte contiguo "
            f"aproximado de siempre ({n_train} entrenamiento / {n_val} validación) en "
            "vez de fallar",
            stacklevel=2,
        )
        return n_train

    closest = boundaries[np.argmin(np.abs(boundaries.astype(np.float64) - target))]
    n_train = int(closest)
    games = int(boundaries.size) + 1
    achieved_fraction = (n - n_train) / n
    if abs(achieved_fraction - val_fraction) > _VAL_FRACTION_WARN_TOLERANCE:
        warnings.warn(
            f"{context}: val_fraction pedido {val_fraction:.4f}, conseguido "
            f"{achieved_fraction:.4f} tras cortar en el límite de partida más cercano "
            f"({games} partidas en el fichero, n={n} registros)",
            stacklevel=2,
        )
    return n_train


def train_val_split(data: TkspData, val_fraction: float = 0.1) -> Split:
    """Divide `data` en entrenamiento/validación.

    Dos ramas, según `data.has_game_id`:

    - `has_game_id` es `True` (fichero de formato versión 2, o una ventana
      concatenada de varios -- ver `_concat_datas`): el corte se ajusta al
      límite de partida más cercano a `val_fraction`
      (`_nearest_game_boundary_split`), de modo que ninguna partida completa
      queda repartida entre entrenamiento y validación. Las posiciones de una
      misma partida están fuertemente correlacionadas (comparten la mayor
      parte del tablero y, sobre todo, el mismo resultado/margen final);
      repartirlas entre los dos lados es fuga de información y hace que la
      pérdida de validación parezca mejor de lo que es.

    - `has_game_id` es `False` (fichero de formato versión 1, sin
      identificador de partida por registro): comportamiento **exactamente
      el de antes** de que existiera esta partición consciente de partida --
      un corte contiguo aproximado al final del fichero
      (`max(1, round(n * val_fraction))` registros de cola), con la misma
      justificación de siempre: los registros de un `.tkds` de autojuego
      están agrupados por partida en el orden en que se escribieron, así que
      un corte contiguo al final se aproxima a una partición por partida
      completa sin que el formato necesite guardar un identificador
      explícito.
    """
    if not 0.0 < val_fraction < 1.0:
        raise ValueError(f"val_fraction debe estar en (0, 1), recibido {val_fraction}")

    n = len(data)
    if data.has_game_id:
        n_train = _nearest_game_boundary_split(data.game_id, val_fraction, context="el dataset")
    else:
        n_val = max(1, int(round(n * val_fraction)))
        n_train = n - n_val
        if n_train <= 0:
            raise ValueError(
                f"val_fraction={val_fraction} deja 0 registros de entrenamiento sobre {n} totales"
            )

    train_slice = slice(0, n_train)
    val_slice = slice(n_train, n)
    return Split(train=TkspDataset(data, train_slice), val=TkspDataset(data, val_slice))


def train_val_split_many(datas: list[TkspData], val_fraction: float = 0.1) -> Split:
    """Divide varios `TkspData` (una ventana de repetición de varias
    generaciones de autojuego) en entrenamiento/validación, cortando **cada
    fichero por separado** antes de concatenar.

    **Consume `datas`:** esta función vacía la lista recibida (`pop()`, ver
    la nota de memoria más abajo) a medida que procesa cada elemento, para
    poder soltar cada `TkspData` en cuanto ha aportado sus dos trozos sin
    esperar a que la función entera termine. El llamador no debe volver a
    usar `datas` después de esta llamada -- por eso la firma pide una `list`
    explícita (no un `Sequence` de solo lectura): una tupla u otra secuencia
    inmutable no se puede vaciar y perdería la liberación progresiva en
    silencio.

    El corte de cada fichero sigue el mismo criterio que `train_val_split`:
    si `all(d.has_game_id for d in datas)` es `True`, cada fichero se corta
    en su límite de partida más cercano a `val_fraction`
    (`_nearest_game_boundary_split`); si algún fichero de la ventana es de
    formato versión 1 (sin `game_id` real), los ocho se tratan como si
    ninguno lo tuviera y se usa el corte contiguo aproximado de siempre
    (`max(1, round(n * val_fraction))` registros de cola por fichero) --
    mezclar los dos criterios dentro de una misma ventana sería inconsistente
    sin aportar nada, ya que el resultado igualmente perdería la garantía de
    "ninguna partida partida" en los ficheros de versión 1. Toma
    `ruleset_tag` de `datas[0]` sin validar que el resto coincida --
    contrato del llamador (`train_az.py::train` ya valida la ventana
    completa con `require_matching_ruleset_tag` antes de llamar aquí).

    Motivo (por qué esto no es simplemente concatenar todo y llamar a
    `train_val_split` una vez): si se concatenara primero todos los ficheros
    y se cortara un único bloque contiguo al final del conjunto resultante,
    la validación caería entera dentro del último dataset de la ventana
    (el más reciente, normalmente el más pequeño) y dejaría de medir lo que
    de verdad se está entrenando -- una ventana con varias generaciones
    antiguas de fondo. Cortando por fichero, cada generación de la ventana
    aporta su propio corte final como validación (por límite de partida si
    `has_game_id`, por bloque contiguo aproximado si no) y los recortes se
    concatenan por un lado (entrenamiento) y por otro (validación), en el
    mismo orden en que vienen los ficheros.

    `game_id` en el resultado recibe el mismo tratamiento que en
    `_concat_datas`: cuando `has_game_id` es `True`, cada fichero desplaza
    sus ids por el máximo acumulado visto hasta el momento + 1, para que no
    colisionen ids de ficheros distintos que numeraron sus partidas desde
    cero de forma independiente.

    Con una sola entrada en `datas`, el resultado coincide con
    `train_val_split(datas[0], val_fraction)`.

    Nota de memoria (por qué esto no hace `np.concatenate` sobre trozos
    partidos con slicing): un slice de un array de NumPy es una vista, no una
    copia -- sigue reteniendo vivo el array completo del fichero de origen.
    Partir cada `TkspData` en dos vistas (entrenamiento/validación) y luego
    concatenar cada lado por separado obligaría a tener en memoria a la vez
    los `TkspData` de entrada completos *y* los dos resultados ya
    concatenados, justo el problema de doblar el pico de memoria que esta
    función existe para evitar (ver el addendum de `train_az.py::train`: una
    ventana de dos generaciones son ~4,5 GB decodificados, y la máquina de
    referencia solo tiene ~7 GB libres). En su lugar, esta función reserva de
    antemano los arrays de salida del tamaño final exacto (`DATA_FIELDS`/
    `DATA_FIELD_SPECS`) y copia el trozo de cada fichero directamente a su
    hueco; en cuanto un fichero ha aportado sus dos trozos, esta función lo
    saca de `datas` con `pop(0)` -- al terminar, `datas` queda **vacía** (no
    una lista de `None`: eso seguiría siendo un estado que un llamador futuro
    podría leer por descuido sin darse cuenta de que ya no es válido) -- para
    que, si el llamador tampoco conserva otra referencia propia, ese fichero
    se libere de verdad antes de procesar el siguiente, en vez de esperar a
    que la función entera termine. Por eso `train_az.py` no vuelve a usar su
    lista `per_file_data` después de llamar aquí: pasarla tal cual (no una
    copia) es lo que hace efectiva esta liberación progresiva.
    """
    if not 0.0 < val_fraction < 1.0:
        raise ValueError(f"val_fraction debe estar en (0, 1), recibido {val_fraction}")
    if not datas:
        raise ValueError("train_val_split_many requiere al menos un TkspData")

    has_game_id = all(d.has_game_id for d in datas)

    splits: list[tuple[int, int]] = []
    for index, data in enumerate(datas):
        n = len(data)
        if has_game_id:
            n_train = _nearest_game_boundary_split(
                data.game_id, val_fraction, context=f"el fichero de índice {index} de la ventana"
            )
            n_val = n - n_train
        else:
            n_val = max(1, int(round(n * val_fraction)))
            n_train = n - n_val
            if n_train <= 0:
                raise ValueError(
                    f"val_fraction={val_fraction} deja 0 registros de entrenamiento sobre "
                    f"{n} totales en el fichero de índice {index} de la ventana (n={n})"
                )
        splits.append((n_train, n_val))

    total_train = sum(n_train for n_train, _ in splits)
    total_val = sum(n_val for _, n_val in splits)
    ruleset_tag = datas[0].ruleset_tag

    train_arrays = {
        field: np.empty((total_train, *shape), dtype=dtype)
        for field, (shape, dtype) in DATA_FIELD_SPECS.items()
    }
    val_arrays = {
        field: np.empty((total_val, *shape), dtype=dtype)
        for field, (shape, dtype) in DATA_FIELD_SPECS.items()
    }

    train_offset = 0
    val_offset = 0
    game_id_offset = 0
    for n_train, n_val in splits:
        # pop(0) en vez de indexar: saca este `TkspData` de `datas` antes de
        # copiar sus dos trozos, así `datas` queda vacía al terminar (ver
        # nota de memoria del docstring) y, si el llamador no conserva otra
        # referencia propia, este objeto queda libre para el recolector de
        # basura en cuanto `data` se reasigna en la siguiente vuelta.
        data = datas.pop(0)

        for field in DATA_FIELDS:
            if field == "game_id":
                continue  # tratado aparte, más abajo: necesita un desplazamiento por fichero
            arr = getattr(data, field)
            train_arrays[field][train_offset : train_offset + n_train] = arr[:n_train]
            val_arrays[field][val_offset : val_offset + n_val] = arr[n_train:]

        # Mismo motivo que en `_concat_datas`: dos ficheros distintos numeran
        # sus partidas desde 0 de forma independiente, así que hace falta
        # desplazar cada uno por el máximo id visto hasta ahora + 1 para que
        # no colisionen en el resultado. Cuando `has_game_id` es `False` esto
        # es un no-op en la práctica (todo `game_id` es el -1 de relleno).
        shifted_game_id = data.game_id + game_id_offset if has_game_id else data.game_id
        train_arrays["game_id"][train_offset : train_offset + n_train] = shifted_game_id[:n_train]
        val_arrays["game_id"][val_offset : val_offset + n_val] = shifted_game_id[n_train:]
        if has_game_id and len(data.game_id) > 0:
            game_id_offset += int(data.game_id.max()) + 1

        train_offset += n_train
        val_offset += n_val

    train_data = TkspData(ruleset_tag=ruleset_tag, has_game_id=has_game_id, **train_arrays)
    val_data = TkspData(ruleset_tag=ruleset_tag, has_game_id=has_game_id, **val_arrays)
    return Split(train=TkspDataset(train_data), val=TkspDataset(val_data))
