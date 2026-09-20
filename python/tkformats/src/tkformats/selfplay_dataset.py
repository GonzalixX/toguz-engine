"""Lector del formato de dataset de autojuego `.tkds` (ADR 0016 D5, addendum
"Paso 5"; extendido a la versión 2 del formato en la Fase 7, Bloque C).

La fuente de verdad del formato es `crates/tk-formats/src/selfplay_dataset.rs`
(`write_dataset`/`read_dataset`, ya escrito y probado en Rust). Este módulo
no reinterpreta nada: reproduce en Python la misma cabecera y el mismo
layout de registro, para que un fichero corrupto, de otra versión, o el
fichero `.tkds` equivocado (el de `tkformats.nnue_dataset`, formato hermano
pero distinto) falle aquí con el mismo criterio que en Rust -- nunca en
silencio.

Cabecera (29 bytes, little-endian, sin cambios entre versión 1 y 2):
    magic: b"TKSP" (4)        -- distingue este formato del de nnue_dataset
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
posicion, no desde blancas (mismo criterio que `tkformats.nnue_dataset`).

Los ficheros de version 1 se siguen leyendo sin cambios de comportamiento:
`read_tksp`/`read_tksp_header` aceptan ambas versiones, y `TkspData` rellena
los tres campos nuevos (`game_id=-1`, `root_value=0.0`, `flags=0`) y marca
`has_game_id=False` cuando el fichero de origen es de version 1 -- ver el
docstring de `TkspData`.

Solo lee: no ofrece `train_val_split`, `read_tksp_many` ni ningún envoltorio
de `torch.utils.data.Dataset` -- eso es lógica de entrenamiento (ventaneo de
varias generaciones, partición por límite de partida) y vive en
`python/az/dataset.py`, que importa este módulo en vez de reimplementar el
lector.
"""

from __future__ import annotations

import struct
import zlib
from dataclasses import dataclass
from pathlib import Path

import numpy as np

INPUT_LEN = 237
POLICY_LEN = 9
FORMAT_VERSION_V1 = 1
FORMAT_VERSION_V2 = 2
SUPPORTED_VERSIONS = (FORMAT_VERSION_V1, FORMAT_VERSION_V2)
MAGIC = b"TKSP"
HEADER_LEN = 29

# El valor real de `root_value` en [-1, 1] es el campo cuantizado del
# registro dividido por esta constante (contrato fijado por
# `crates/tk-formats/src/selfplay_dataset.rs`, no una eleccion de este
# modulo).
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
            "¿es un dataset de tkformats.nnue_dataset en vez de uno de autojuego?"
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
    respectivamente y `has_game_id` queda en `False` -- para que el código de
    entrenamiento (`python/az/dataset.py`'s `train_val_split`/
    `train_val_split_many`) pueda leer estos campos incondicionalmente sin
    comprobar antes qué versión de fichero los produjo, y decida su
    comportamiento mirando solo `has_game_id`.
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
# lo son), en el mismo orden que los atributos de la dataclase. El código de
# ventaneo de entrenamiento (`python/az/dataset.py`'s `_concat_datas` y
# `train_val_split_many`) recorre esta lista en vez de repetir un bloque
# idéntico por campo.
DATA_FIELDS: tuple[str, ...] = (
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
# `DATA_FIELDS`, usado por `train_val_split_many` para reservar de antemano
# los arrays de salida del tamaño final exacto.
DATA_FIELD_SPECS: dict[str, tuple[tuple[int, ...], type]] = {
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
    `crates/tk-formats/src/selfplay_dataset.rs`'s `write_dataset`, formato
    versión 1 o 2.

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
            "¿es un dataset de tkformats.nnue_dataset en vez de uno de autojuego?"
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
