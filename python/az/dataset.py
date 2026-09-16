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
    body = raw[HEADER_LEN:]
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
