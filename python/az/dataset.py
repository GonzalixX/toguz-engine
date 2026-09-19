"""Lector del formato de dataset de autojuego `.tkds` (ADR 0016 D5, addendum
"Paso 5"; extendido a la versión 2 del formato en la Fase 7, Bloque C).

La fuente de verdad del formato es `bins/tk-selfplay/src/dataset.rs`
(`write_dataset`/`read_dataset`, ya escrito y probado en Rust). Este módulo
no reinterpreta nada: reproduce en Python la misma cabecera y el mismo
layout de registro, para que un fichero corrupto, de otra versión, o el
fichero `.tkds` equivocado (el de `python/nnue`, formato hermano pero
distinto) falle aquí con el mismo criterio que en Rust -- nunca en
silencio.

Cabecera (29 bytes, little-endian, sin cambios entre versión 1 y 2):
    magic: b"TKSP" (4)        -- distingue este formato del de python/nnue
    version: u32 (4)          -- 1 o 2 (`SUPPORTED_VERSIONS`)
    ruleset_tag: u8 (1)       -- 0=kazakh, 1=kyrgyz, 2=kozdatu, 3=bestemshi
    input_len: u32 (4)        -- debe ser INPUT_LEN (237)
    policy_len: u32 (4)       -- debe ser POLICY_LEN (9)
    record_count: u64 (8)
    checksum: u32 (4)         -- CRC-32 IEEE 802.3 del cuerpo

Cuerpo, formato de fichero versión 1: `record_count` registros de 990 bytes:
    input: 237 x f32 little-endian     -- tk_nnue::encoding::encode
    policy: 9 x f32 little-endian      -- objetivo de politica de Gumbel,
                                           indexado por Move::source()
    result: i16 little-endian          -- {-1, 0, 1}, perspectiva de quien mueve
    margin: i16 little-endian          -- piedras, perspectiva de quien mueve
    ply: u16 little-endian             -- 0 = posicion inicial de la partida

Cuerpo, formato de fichero versión 2: los mismos cinco campos de arriba
seguidos de tres más, 997 bytes por registro en total:
    game_id: u32 little-endian     -- indice de la partida dentro de la
                                       corrida que escribio el fichero
    root_value: i16 little-endian  -- valor de la raiz cuantizado; el valor
                                       real en [-1, 1] es campo / ROOT_VALUE_SCALE
    flags: u8                      -- mapa de bits por posicion; bit 0
                                       reservado para playout cap
                                       randomization (fuera de alcance de
                                       esta fase, siempre 0 por ahora)

`result` y `margin` van desde el punto de vista de quien mueve en esa
posicion, no desde blancas (mismo criterio que `tk_nnue::dataset`). El
campo `ply` es el que permite la vigilancia de la perdida por fase de
partida que `docs/plans/fase-5.md` §Riesgos exige (ver `PLY_BINS` en
`train_az.py`).

Los ficheros de version 1 se siguen leyendo sin cambios de comportamiento:
`read_tksp`/`read_tksp_header` aceptan ambas versiones, y `TkspData` rellena
los tres campos nuevos (`game_id=-1`, `root_value=0.0`, `flags=0`) y marca
`has_game_id=False` cuando el fichero de origen es de version 1 -- ver el
docstring de `TkspData`.
"""

from __future__ import annotations

import struct
import warnings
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
FORMAT_VERSION_V1 = 1
FORMAT_VERSION_V2 = 2
SUPPORTED_VERSIONS = (FORMAT_VERSION_V1, FORMAT_VERSION_V2)
MAGIC = b"TKSP"
HEADER_LEN = 29

# El valor real de `root_value` en [-1, 1] es el campo cuantizado del
# registro dividido por esta constante (contrato fijado por
# `bins/tk-selfplay/src/dataset.rs`, no una eleccion de este modulo).
ROOT_VALUE_SCALE = 10_000.0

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

# Campos comunes a las dos versiones del formato, en el orden en que
# aparecen en el fichero. `None` como "shape" marca un campo escalar (sin
# dimensión adicional); `(N,)` marca un vector de N elementos por registro.
_COMMON_FIELDS: list[tuple[str, str, tuple[int, ...] | None]] = [
    ("input", "<f4", (INPUT_LEN,)),
    ("policy", "<f4", (POLICY_LEN,)),
    ("result", "<i2", None),
    ("margin", "<i2", None),
    ("ply", "<u2", None),
]

# Campos que la versión 2 añade a continuación de los comunes.
_V2_EXTRA_FIELDS: list[tuple[str, str, tuple[int, ...] | None]] = [
    ("game_id", "<u4", None),
    ("root_value", "<i2", None),
    ("flags", "<u1", None),
]


def _record_dtype(fields: list[tuple[str, str, tuple[int, ...] | None]]) -> np.dtype:
    """Builds the `np.dtype` of a fixed-size record from a field list."""
    return np.dtype(
        [(name, kind, shape) if shape is not None else (name, kind) for name, kind, shape in fields]
    )


_RECORD_DTYPE_V1 = _record_dtype(_COMMON_FIELDS)
_RECORD_DTYPE_V2 = _record_dtype(_COMMON_FIELDS + _V2_EXTRA_FIELDS)

# Tamaño en bytes de un registro de formato versión 1 (990). `SUPPORTED_VERSIONS`
# es la única fuente sobre qué versiones acepta el lector; estas dos
# constantes solo describen el layout de cada una.
RECORD_LEN_V1 = _RECORD_DTYPE_V1.itemsize
RECORD_LEN_V2 = _RECORD_DTYPE_V2.itemsize

_RECORD_DTYPE_BY_VERSION = {FORMAT_VERSION_V1: _RECORD_DTYPE_V1, FORMAT_VERSION_V2: _RECORD_DTYPE_V2}
_RECORD_LEN_BY_VERSION = {FORMAT_VERSION_V1: RECORD_LEN_V1, FORMAT_VERSION_V2: RECORD_LEN_V2}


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

    Valida magia, versión (acepta `SUPPORTED_VERSIONS`, es decir 1 y 2) y
    `ruleset_tag` (mismo criterio que `read_tksp`) pero no lee ni valida el
    cuerpo (ni siquiera el checksum contra el cuerpo real) -- para eso está
    `read_tksp`, que ya se llama por separado. Esta función existe solo para
    no volver a cargar el fichero entero cuando lo único que hace falta es
    su procedencia.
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
    if version not in SUPPORTED_VERSIONS:
        raise TkspError(
            f"versión de formato .tkds no soportada: {version} (se esperaba una de "
            f"{SUPPORTED_VERSIONS}) en {path}"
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
    """Contenido ya decodificado de un fichero `.tkds` de autojuego.

    `game_id`, `root_value` y `flags` solo existen de verdad en ficheros de
    formato versión 2 (`FORMAT_VERSION_V2`). Al leer un fichero de versión 1
    (`read_tksp`), estos tres campos se rellenan con `-1`, `0.0` y `0`
    respectivamente y `has_game_id` queda en `False` -- para que el resto del
    módulo (`train_val_split`, `train_val_split_many`) pueda leer estos
    campos incondicionalmente sin comprobar antes qué versión de fichero los
    produjo, y decida su comportamiento mirando solo `has_game_id`.
    """

    ruleset_tag: int
    inputs: np.ndarray  # (N, 237) float32
    policy: np.ndarray  # (N, 9) float32
    result: np.ndarray  # (N,) float32, en {-1, 0, 1}
    margin: np.ndarray  # (N,) float32, piedras
    ply: np.ndarray  # (N,) int64
    game_id: np.ndarray  # (N,) int64, -1 de relleno si has_game_id es False
    root_value: np.ndarray  # (N,) float32, en [-1, 1] (ya desescalado), 0.0 de relleno
    flags: np.ndarray  # (N,) uint8, 0 de relleno si has_game_id es False
    has_game_id: bool  # True solo si el fichero de origen es de formato versión 2

    def __len__(self) -> int:
        return self.inputs.shape[0]

    @property
    def total_stones(self) -> int:
        """`total_stones()` del reglamento con el que se generó este fichero."""
        return TOTAL_STONES[self.ruleset_tag]


# Nombres de los campos por registro que `TkspData` expone como arrays de
# longitud N (todos sus atributos salvo `ruleset_tag` y `has_game_id`, que no
# lo son), en el mismo orden que los atributos de la dataclase. `_concat_datas`
# y `train_val_split_many` recorren esta lista en vez de repetir un bloque
# idéntico por campo (antes de este refactor, "un campo más" tocaba cinco
# sitios distintos: el dtype del registro, la extracción en `read_tksp`, esta
# concatenación, y dos bloques paralelos de `np.empty` + copia en
# `train_val_split_many` -- ahora solo hace falta añadir una entrada aquí y
# en `_DATA_FIELD_SPECS`).
_DATA_FIELDS: tuple[str, ...] = (
    "inputs",
    "policy",
    "result",
    "margin",
    "ply",
    "game_id",
    "root_value",
    "flags",
)

# Forma adicional (sin contar el eje N) y dtype de cada campo de
# `_DATA_FIELDS`, usado por `train_val_split_many` para reservar de antemano
# los arrays de salida del tamaño final exacto.
_DATA_FIELD_SPECS: dict[str, tuple[tuple[int, ...], type]] = {
    "inputs": ((INPUT_LEN,), np.float32),
    "policy": ((POLICY_LEN,), np.float32),
    "result": ((), np.float32),
    "margin": ((), np.float32),
    "ply": ((), np.int64),
    "game_id": ((), np.int64),
    "root_value": ((), np.float32),
    "flags": ((), np.uint8),
}


def read_tksp(path: str | Path) -> TkspData:
    """Lee y valida un fichero `.tkds` de autojuego escrito por
    `bins/tk-selfplay`'s `dataset::write_dataset`, formato versión 1 o 2.

    Lanza `TkspError` ante cualquier discrepancia de cabecera (magia,
    versión, `input_len`, `policy_len`, checksum) o cuerpo truncado -- nunca
    falla en silencio ni intenta "adivinar" un formato distinto. El tamaño de
    registro esperado (990 u 997 bytes) se elige según el campo `version` de
    la cabecera.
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
    if version not in SUPPORTED_VERSIONS:
        raise TkspError(
            f"versión de formato .tkds no soportada: {version} (se esperaba una de "
            f"{SUPPORTED_VERSIONS}) en {path}"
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

    record_dtype = _RECORD_DTYPE_BY_VERSION[version]
    record_len = _RECORD_LEN_BY_VERSION[version]

    expected_body_len = record_count * record_len
    # memoryview en vez de slicing de bytes: un slice de `bytes` copia el
    # cuerpo entero, dejando `raw` y `body` vivos a la vez (el fichero
    # completo duplicado en memoria mientras se decodifica). Una vista no
    # copia; `zlib.crc32` y `np.frombuffer` aceptan un `memoryview` igual que
    # `bytes`, con el mismo resultado (comprobado con un fichero de prueba).
    body = memoryview(raw)[HEADER_LEN:]
    if len(body) != expected_body_len:
        raise TkspError(
            f"fichero .tkds truncado: cuerpo de {expected_body_len} bytes esperado "
            f"({record_count} registros de {record_len} bytes), {len(body)} "
            f"encontrados en {path}"
        )

    computed = zlib.crc32(body) & 0xFFFFFFFF
    if computed != checksum:
        raise TkspError(
            f"checksum .tkds no coincide (fichero corrupto): cabecera dice "
            f"{checksum:#010x}, cuerpo calcula {computed:#010x} en {path}"
        )

    records = np.frombuffer(body, dtype=record_dtype, count=record_count)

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
        n = int(record_count)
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
        for field in _DATA_FIELDS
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
    antemano los arrays de salida del tamaño final exacto (`_DATA_FIELDS`/
    `_DATA_FIELD_SPECS`) y copia el trozo de cada fichero directamente a su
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
        for field, (shape, dtype) in _DATA_FIELD_SPECS.items()
    }
    val_arrays = {
        field: np.empty((total_val, *shape), dtype=dtype)
        for field, (shape, dtype) in _DATA_FIELD_SPECS.items()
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

        for field in _DATA_FIELDS:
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
