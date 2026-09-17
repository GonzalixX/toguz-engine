"""Lector del formato de dataset de autojuego `.tkds` (ADR 0016 D5, addendum
"Paso 5").

La fuente de verdad del formato es `bins/tk-selfplay/src/dataset.rs`
(`write_dataset`/`read_dataset`, ya escrito y probado en Rust). Este módulo
no reinterpreta nada: reproduce en Python la misma cabecera y el mismo
layout de registro, para que un fichero corrupto, de otra versión, o el
fichero `.tkds` equivocado (el de `python/nnue`, formato hermano pero
distinto) falle aquí con el mismo criterio que en Rust -- nunca en
silencio.

Cabecera (29 bytes, little-endian):
    magic: b"TKSP" (4)        -- distingue este formato del de python/nnue
    version: u32 (4)          -- debe ser FORMAT_VERSION (1)
    ruleset_tag: u8 (1)       -- 0=kazakh, 1=kyrgyz, 2=kozdatu, 3=bestemshi
    input_len: u32 (4)        -- debe ser INPUT_LEN (237)
    policy_len: u32 (4)       -- debe ser POLICY_LEN (9)
    record_count: u64 (8)
    checksum: u32 (4)         -- CRC-32 IEEE 802.3 del cuerpo

Cuerpo: `record_count` registros de 990 bytes cada uno:
    input: 237 x f32 little-endian     -- tk_nnue::encoding::encode
    policy: 9 x f32 little-endian      -- objetivo de politica de Gumbel,
                                           indexado por Move::source()
    result: i16 little-endian          -- {-1, 0, 1}, perspectiva de quien mueve
    margin: i16 little-endian          -- piedras, perspectiva de quien mueve
    ply: u16 little-endian             -- 0 = posicion inicial de la partida

`result` y `margin` van desde el punto de vista de quien mueve en esa
posicion, no desde blancas (mismo criterio que `tk_nnue::dataset`). El
campo `ply` es el que permite la vigilancia de la perdida por fase de
partida que `docs/plans/fase-5.md` §Riesgos exige (ver `PLY_BINS` en
`train_az.py`).
"""

from __future__ import annotations

import struct
import zlib
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import NamedTuple

import numpy as np
import torch
from torch.utils.data import Dataset

INPUT_LEN = 237
POLICY_LEN = 9
FORMAT_VERSION = 1
MAGIC = b"TKSP"
HEADER_LEN = 29
# f32 * INPUT_LEN, f32 * POLICY_LEN, then result/margin/ply as i16/i16/u16.
RECORD_LEN = INPUT_LEN * 4 + POLICY_LEN * 4 + 2 + 2 + 2

RULESET_NAMES = {0: "kazakh", 1: "kyrgyz", 2: "kozdatu", 3: "bestemshi"}

# total_stones() por ruleset_tag, derivado de `Ruleset::total_stones()`
# (`crates/tk-core/src/ruleset.rs`: `initial_stones * 2 * pits_per_side`).
# No hay forma de leerlo del fichero .tkds (el formato no lo guarda), así
# que se cablea aquí a partir de las cuatro constructoras canónicas de
# `tk_core::Ruleset`: kazakh/kyrgyz 9x9x2=162, kozdatu 7x7x2=98, bestemshi
# 5x5x2=50.
TOTAL_STONES = {0: 162, 1: 162, 2: 98, 3: 50}

_HEADER_STRUCT = struct.Struct("<4sIBIIQI")
# magic, version, ruleset_tag, input_len, policy_len, record_count, checksum

_RECORD_DTYPE = np.dtype(
    [
        ("input", "<f4", (INPUT_LEN,)),
        ("policy", "<f4", (POLICY_LEN,)),
        ("result", "<i2"),
        ("margin", "<i2"),
        ("ply", "<u2"),
    ]
)


class TkspError(ValueError):
    """Fichero `.tkds` de autojuego corrupto, truncado, o de otro formato/version."""


@dataclass
class TkspHeader:
    """Cabecera decodificada de un fichero `.tkds`, sin leer el cuerpo.

    Usado por `train_az.py` para registrar la procedencia exacta de un
    dataset (incluido el `checksum`, la única forma de afirmar sin dudas que
    dos rondas de entrenamiento se entrenaron sobre los mismos datos) en los
    metadatos de la ronda, sin repetir la lectura y validación completas que
    `read_tksp` ya hace.
    """

    ruleset_tag: int
    ruleset_name: str
    input_len: int
    policy_len: int
    record_count: int
    checksum: int


def read_tksp_header(path: str | Path) -> TkspHeader:
    """Lee solo la cabecera (29 bytes) de un fichero `.tkds`.

    Valida magia y `ruleset_tag` (mismo criterio que `read_tksp`) pero no lee
    ni valida el cuerpo (ni siquiera el checksum contra el cuerpo real) --
    para eso está `read_tksp`, que ya se llama por separado. Esta función
    existe solo para no volver a cargar el fichero entero cuando lo único
    que hace falta es su procedencia.
    """
    path = Path(path)
    with open(path, "rb") as f:
        raw = f.read(HEADER_LEN)

    if len(raw) < HEADER_LEN:
        raise TkspError(
            f"fichero .tkds truncado: cabecera de {HEADER_LEN} bytes esperada, "
            f"{len(raw)} encontrados ({path})"
        )

    magic, version, ruleset_tag, input_len, policy_len, record_count, checksum = (
        _HEADER_STRUCT.unpack_from(raw, 0)
    )

    if magic != MAGIC:
        raise TkspError(
            f"magia .tkds incorrecta: {magic!r} (se esperaba {MAGIC!r}) en {path} -- "
            "¿es un dataset de python/nnue en vez de uno de autojuego?"
        )
    if version != FORMAT_VERSION:
        raise TkspError(
            f"versión de formato .tkds no soportada: {version} (se esperaba {FORMAT_VERSION}) en {path}"
        )
    if ruleset_tag not in RULESET_NAMES:
        raise TkspError(f"ruleset_tag desconocido en cabecera .tkds: {ruleset_tag} en {path}")

    return TkspHeader(
        ruleset_tag=int(ruleset_tag),
        ruleset_name=RULESET_NAMES[int(ruleset_tag)],
        input_len=int(input_len),
        policy_len=int(policy_len),
        record_count=int(record_count),
        checksum=int(checksum),
    )


@dataclass
class TkspData:
    """Contenido ya decodificado de un fichero `.tkds` de autojuego."""

    ruleset_tag: int
    inputs: np.ndarray  # (N, 237) float32
    policy: np.ndarray  # (N, 9) float32
    result: np.ndarray  # (N,) float32, en {-1, 0, 1}
    margin: np.ndarray  # (N,) float32, piedras
    ply: np.ndarray  # (N,) int64

    def __len__(self) -> int:
        return self.inputs.shape[0]

    @property
    def total_stones(self) -> int:
        """`total_stones()` del reglamento con el que se generó este fichero."""
        return TOTAL_STONES[self.ruleset_tag]


def read_tksp(path: str | Path) -> TkspData:
    """Lee y valida un fichero `.tkds` de autojuego escrito por
    `bins/tk-selfplay`'s `dataset::write_dataset`.

    Lanza `TkspError` ante cualquier discrepancia de cabecera (magia,
    versión, `input_len`, `policy_len`, checksum) o cuerpo truncado -- nunca
    falla en silencio ni intenta "adivinar" un formato distinto.
    """
    path = Path(path)
    raw = path.read_bytes()

    if len(raw) < HEADER_LEN:
        raise TkspError(
            f"fichero .tkds truncado: cabecera de {HEADER_LEN} bytes esperada, "
            f"{len(raw)} encontrados ({path})"
        )

    magic, version, ruleset_tag, input_len, policy_len, record_count, checksum = (
        _HEADER_STRUCT.unpack_from(raw, 0)
    )

    if magic != MAGIC:
        raise TkspError(
            f"magia .tkds incorrecta: {magic!r} (se esperaba {MAGIC!r}) en {path} -- "
            "¿es un dataset de python/nnue en vez de uno de autojuego?"
        )
    if version != FORMAT_VERSION:
        raise TkspError(
            f"versión de formato .tkds no soportada: {version} (se esperaba {FORMAT_VERSION}) en {path}"
        )
    if ruleset_tag not in RULESET_NAMES:
        raise TkspError(f"ruleset_tag desconocido en cabecera .tkds: {ruleset_tag} en {path}")
    if input_len != INPUT_LEN:
        raise TkspError(
            f"input_len de .tkds no coincide con esta codificación: fichero declara "
            f"{input_len}, se esperaba {INPUT_LEN} en {path}"
        )
    if policy_len != POLICY_LEN:
        raise TkspError(
            f"policy_len de .tkds no coincide con esta codificación: fichero declara "
            f"{policy_len}, se esperaba {POLICY_LEN} en {path}"
        )

    expected_body_len = record_count * RECORD_LEN
    # memoryview en vez de slicing de bytes: un slice de `bytes` copia el
    # cuerpo entero, dejando `raw` y `body` vivos a la vez (el fichero
    # completo duplicado en memoria mientras se decodifica). Una vista no
    # copia; `zlib.crc32` y `np.frombuffer` aceptan un `memoryview` igual que
    # `bytes`, con el mismo resultado (comprobado con un fichero de prueba).
    body = memoryview(raw)[HEADER_LEN:]
    if len(body) != expected_body_len:
        raise TkspError(
            f"fichero .tkds truncado: cuerpo de {expected_body_len} bytes esperado "
            f"({record_count} registros), {len(body)} encontrados en {path}"
        )

    computed = zlib.crc32(body) & 0xFFFFFFFF
    if computed != checksum:
        raise TkspError(
            f"checksum .tkds no coincide (fichero corrupto): cabecera dice "
            f"{checksum:#010x}, cuerpo calcula {computed:#010x} en {path}"
        )

    records = np.frombuffer(body, dtype=_RECORD_DTYPE, count=record_count)

    inputs = np.ascontiguousarray(records["input"], dtype=np.float32)
    policy = np.ascontiguousarray(records["policy"], dtype=np.float32)
    result = records["result"].astype(np.float32)
    margin = records["margin"].astype(np.float32)
    ply = records["ply"].astype(np.int64)

    return TkspData(
        ruleset_tag=int(ruleset_tag),
        inputs=inputs,
        policy=policy,
        result=result,
        margin=margin,
        ply=ply,
    )


def _concat_datas(datas: Sequence[TkspData]) -> TkspData:
    """Concatenates a sequence of `TkspData` that share `ruleset_tag`, in order.

    Private helper with a single caller, `read_tksp_many`, which checks
    `ruleset_tag` matches explicitly (raising `TkspError`) before calling
    this -- that is why this function does not validate it itself. (Despite
    an earlier version of this docstring claiming otherwise,
    `train_val_split_many` never calls this: it builds its own
    pre-allocated output arrays instead, see its docstring.) With a single
    element it returns it as-is, no copy.
    """
    if len(datas) == 1:
        return datas[0]
    ruleset_tag = datas[0].ruleset_tag
    return TkspData(
        ruleset_tag=ruleset_tag,
        inputs=np.concatenate([d.inputs for d in datas], axis=0),
        policy=np.concatenate([d.policy for d in datas], axis=0),
        result=np.concatenate([d.result for d in datas], axis=0),
        margin=np.concatenate([d.margin for d in datas], axis=0),
        ply=np.concatenate([d.ply for d in datas], axis=0),
    )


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
    (`inputs`, `policy`, `result`, `margin`, `ply`), en el mismo orden en que
    vienen las rutas. Con una sola ruta devuelve exactamente el mismo
    `TkspData` que `read_tksp(ruta)`.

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
    tensores.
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


def train_val_split(data: TkspData, val_fraction: float = 0.1) -> Split:
    """Divide `data` en entrenamiento/validación por bloque contiguo de índice.

    Deliberadamente NO baraja registros individuales al azar, por el mismo
    motivo que `python/nnue/dataset.py::train_val_split`: los registros de un
    fichero `.tkds` de autojuego están agrupados por partida (cada partida
    aporta un bloque contiguo de posiciones muestreadas, en orden de ply,
    antes de que empiece la siguiente partida). Barajar registro a registro
    filtraría posiciones de una misma partida entre entrenamiento y
    validación -- fuga de información, porque comparten la mayor parte del
    tablero y, sobre todo, el mismo `result`/`margin` final. Un corte
    contiguo al final del fichero se aproxima a una partición por partida
    completa sin que el formato necesite guardar un identificador de partida
    por registro.
    """
    if not 0.0 < val_fraction < 1.0:
        raise ValueError(f"val_fraction debe estar en (0, 1), recibido {val_fraction}")

    n = len(data)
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
    silencio. Toma `ruleset_tag` de `datas[0]` sin validar que el resto
    coincida -- contrato del llamador (`train_az.py::train` ya valida la
    ventana completa con `require_matching_ruleset_tag` antes de llamar
    aquí).

    Motivo (por qué esto no es simplemente concatenar todo y llamar a
    `train_val_split` una vez): si se concatenara primero todos los ficheros
    y se cortara un único bloque contiguo al final del conjunto resultante,
    la validación caería entera dentro del último dataset de la ventana
    (el más reciente, normalmente el más pequeño) y dejaría de medir lo que
    de verdad se está entrenando -- una ventana con varias generaciones
    antiguas de fondo. Cortando por fichero, cada generación de la ventana
    aporta su propio corte contiguo final como validación (mismo criterio de
    `train_val_split`: por partida completa, nunca registro a registro,
    dentro de cada fichero) y los recortes se concatenan por un lado
    (entrenamiento) y por otro (validación), en el mismo orden en que vienen
    los ficheros.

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
    antemano los arrays de salida del tamaño final exacto y copia el trozo de
    cada fichero directamente a su hueco; en cuanto un fichero ha aportado
    sus dos trozos, esta función lo saca de `datas` con `pop(0)` -- al
    terminar, `datas` queda **vacía** (no una lista de `None`: eso seguiría
    siendo un estado que un llamador futuro podría leer por descuido sin
    darse cuenta de que ya no es válido) -- para que, si el llamador tampoco
    conserva otra referencia propia, ese fichero se libere de verdad antes de
    procesar el siguiente, en vez de esperar a que la función entera
    termine. Por eso `train_az.py` no vuelve a usar su lista `per_file_data`
    después de llamar aquí: pasarla tal cual (no una copia) es lo que hace
    efectiva esta liberación progresiva.
    """
    if not 0.0 < val_fraction < 1.0:
        raise ValueError(f"val_fraction debe estar en (0, 1), recibido {val_fraction}")
    if not datas:
        raise ValueError("train_val_split_many requiere al menos un TkspData")

    splits: list[tuple[int, int]] = []
    for index, data in enumerate(datas):
        n = len(data)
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

    train_inputs = np.empty((total_train, INPUT_LEN), dtype=np.float32)
    train_policy = np.empty((total_train, POLICY_LEN), dtype=np.float32)
    train_result = np.empty((total_train,), dtype=np.float32)
    train_margin = np.empty((total_train,), dtype=np.float32)
    train_ply = np.empty((total_train,), dtype=np.int64)

    val_inputs = np.empty((total_val, INPUT_LEN), dtype=np.float32)
    val_policy = np.empty((total_val, POLICY_LEN), dtype=np.float32)
    val_result = np.empty((total_val,), dtype=np.float32)
    val_margin = np.empty((total_val,), dtype=np.float32)
    val_ply = np.empty((total_val,), dtype=np.int64)

    train_offset = 0
    val_offset = 0
    for n_train, n_val in splits:
        # pop(0) en vez de indexar: saca este `TkspData` de `datas` antes de
        # copiar sus dos trozos, así `datas` queda vacía al terminar (ver
        # nota de memoria del docstring) y, si el llamador no conserva otra
        # referencia propia, este objeto queda libre para el recolector de
        # basura en cuanto `data` se reasigna en la siguiente vuelta.
        data = datas.pop(0)

        train_inputs[train_offset : train_offset + n_train] = data.inputs[:n_train]
        train_policy[train_offset : train_offset + n_train] = data.policy[:n_train]
        train_result[train_offset : train_offset + n_train] = data.result[:n_train]
        train_margin[train_offset : train_offset + n_train] = data.margin[:n_train]
        train_ply[train_offset : train_offset + n_train] = data.ply[:n_train]

        val_inputs[val_offset : val_offset + n_val] = data.inputs[n_train:]
        val_policy[val_offset : val_offset + n_val] = data.policy[n_train:]
        val_result[val_offset : val_offset + n_val] = data.result[n_train:]
        val_margin[val_offset : val_offset + n_val] = data.margin[n_train:]
        val_ply[val_offset : val_offset + n_val] = data.ply[n_train:]

        train_offset += n_train
        val_offset += n_val

    train_data = TkspData(
        ruleset_tag=ruleset_tag,
        inputs=train_inputs,
        policy=train_policy,
        result=train_result,
        margin=train_margin,
        ply=train_ply,
    )
    val_data = TkspData(
        ruleset_tag=ruleset_tag,
        inputs=val_inputs,
        policy=val_policy,
        result=val_result,
        margin=val_margin,
        ply=val_ply,
    )
    return Split(train=TkspDataset(train_data), val=TkspDataset(val_data))
