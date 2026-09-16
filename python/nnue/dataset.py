"""Lector del formato de dataset `.tkds` (ADR 0015 D1).

La fuente de verdad del formato es `crates/tk-nnue/src/dataset.rs`
(`write_dataset`/`read_dataset`, ya escrito y probado en Rust). Este módulo
no reinterpreta nada: se limita a reproducir en Python la misma cabecera y
el mismo layout de registro, para que un fichero corrupto o de otra versión
falle aquí con el mismo criterio que en Rust (nunca en silencio).

Cabecera (21 bytes, little-endian):
    version: u32 (4)          -- debe ser FORMAT_VERSION (1)
    ruleset_tag: u8 (1)       -- 0=kazakh, 1=kyrgyz, 2=kozdatu, 3=bestemshi
    input_len: u32 (4)        -- debe ser INPUT_LEN (237)
    record_count: u64 (8)
    checksum: u32 (4)         -- CRC-32 IEEE 802.3 del cuerpo

Cuerpo: `record_count` registros de 954 bytes cada uno:
    input: 237 x f32 little-endian
    eval_score: i16 little-endian
    game_result: i16 little-endian
    tablebase_value: i16 little-endian (centinela i16::MIN == ausente)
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
FORMAT_VERSION = 1
HEADER_LEN = 21
# f32 * INPUT_LEN, then eval_score/game_result/tablebase_value as i16 each.
RECORD_LEN = INPUT_LEN * 4 + 2 * 3
# Sentinel written by Rust for `tablebase_value == None` (i16::MIN).
NONE_TABLEBASE_VALUE = -32768

RULESET_NAMES = {0: "kazakh", 1: "kyrgyz", 2: "kozdatu", 3: "bestemshi"}

_HEADER_STRUCT = struct.Struct("<IBIQI")  # version, ruleset_tag, input_len, record_count, checksum

# Un registro como bloque estructurado de NumPy: 237 f32 + 3 i16, todo
# little-endian, exactamente el layout que escribe `write_record` en Rust.
_RECORD_DTYPE = np.dtype(
    [
        ("input", "<f4", (INPUT_LEN,)),
        ("eval_score", "<i2"),
        ("game_result", "<i2"),
        ("tablebase_value", "<i2"),
    ]
)


class TkdsError(ValueError):
    """Fichero `.tkds` corrupto, truncado o de una versión/codificación distinta."""


@dataclass
class TkdsData:
    """Contenido ya decodificado de un fichero `.tkds`.

    `tablebase_value` usa `np.nan` donde el centinela de Rust indicaba
    ausencia -- más idiomático en NumPy/PyTorch que seguir cargando el
    centinela entero, y permite usar `np.isnan`/`~mask` directamente en vez
    de comparar contra un número mágico en cada sitio que lo consume.
    """

    ruleset_tag: int
    inputs: np.ndarray  # (N, 237) float32
    eval_score: np.ndarray  # (N,) float32
    game_result: np.ndarray  # (N,) float32
    tablebase_value: np.ndarray  # (N,) float32, NaN donde no hay tabla
    has_tablebase: np.ndarray  # (N,) bool

    def __len__(self) -> int:
        return self.inputs.shape[0]


def read_tkds(path: str | Path) -> TkdsData:
    """Lee y valida un fichero `.tkds` escrito por `tk_nnue::dataset::write_dataset`.

    Lanza `TkdsError` ante cualquier discrepancia de cabecera (versión,
    `input_len`, checksum) o cuerpo truncado -- nunca falla en silencio ni
    intenta "adivinar" un formato distinto.
    """
    path = Path(path)
    raw = path.read_bytes()

    if len(raw) < HEADER_LEN:
        raise TkdsError(
            f"fichero .tkds truncado: cabecera de {HEADER_LEN} bytes esperada, "
            f"{len(raw)} encontrados ({path})"
        )

    version, ruleset_tag, input_len, record_count, checksum = _HEADER_STRUCT.unpack_from(raw, 0)

    if version != FORMAT_VERSION:
        raise TkdsError(
            f"versión de formato .tkds no soportada: {version} (se esperaba {FORMAT_VERSION}) en {path}"
        )
    if ruleset_tag not in RULESET_NAMES:
        raise TkdsError(f"ruleset_tag desconocido en cabecera .tkds: {ruleset_tag} en {path}")
    if input_len != INPUT_LEN:
        raise TkdsError(
            f"input_len de .tkds no coincide con esta codificación: fichero declara "
            f"{input_len}, se esperaba {INPUT_LEN} en {path}"
        )

    expected_body_len = record_count * RECORD_LEN
    body = raw[HEADER_LEN:]
    if len(body) != expected_body_len:
        raise TkdsError(
            f"fichero .tkds truncado: cuerpo de {expected_body_len} bytes esperado "
            f"({record_count} registros), {len(body)} encontrados en {path}"
        )

    computed = zlib.crc32(body) & 0xFFFFFFFF
    if computed != checksum:
        raise TkdsError(
            f"checksum .tkds no coincide (fichero corrupto): cabecera dice "
            f"{checksum:#010x}, cuerpo calcula {computed:#010x} en {path}"
        )

    records = np.frombuffer(body, dtype=_RECORD_DTYPE, count=record_count)

    inputs = np.ascontiguousarray(records["input"], dtype=np.float32)
    eval_score = records["eval_score"].astype(np.float32)
    game_result = records["game_result"].astype(np.float32)
    tb_raw = records["tablebase_value"]
    has_tablebase = tb_raw != NONE_TABLEBASE_VALUE
    tablebase_value = np.where(has_tablebase, tb_raw.astype(np.float32), np.nan).astype(np.float32)

    return TkdsData(
        ruleset_tag=ruleset_tag,
        inputs=inputs,
        eval_score=eval_score,
        game_result=game_result,
        tablebase_value=tablebase_value,
        has_tablebase=has_tablebase,
    )


class TkdsDataset(Dataset):
    """Envuelve un `TkdsData` como `torch.utils.data.Dataset` para `DataLoader`.

    Cada elemento es una tupla `(input, eval_score, game_result,
    tablebase_value, has_tablebase)` de tensores; `tablebase_value` puede
    ser NaN cuando `has_tablebase` es `False` -- el llamador (la función de
    pérdida mixta de `train_nnue.py`) es responsable de enmascarar antes de
    usarlo, nunca de promediar un NaN sin más.
    """

    def __init__(self, data: TkdsData, indices: np.ndarray | slice | None = None) -> None:
        if indices is None:
            indices = slice(None)
        self.inputs = torch.from_numpy(np.ascontiguousarray(data.inputs[indices]))
        self.eval_score = torch.from_numpy(np.ascontiguousarray(data.eval_score[indices]))
        self.game_result = torch.from_numpy(np.ascontiguousarray(data.game_result[indices]))
        self.tablebase_value = torch.from_numpy(np.ascontiguousarray(data.tablebase_value[indices]))
        self.has_tablebase = torch.from_numpy(np.ascontiguousarray(data.has_tablebase[indices]))

    def __len__(self) -> int:
        return self.inputs.shape[0]

    def __getitem__(self, idx: int):
        return (
            self.inputs[idx],
            self.eval_score[idx],
            self.game_result[idx],
            self.tablebase_value[idx],
            self.has_tablebase[idx],
        )


class Split(NamedTuple):
    train: TkdsDataset
    val: TkdsDataset


def train_val_split(data: TkdsData, val_fraction: float = 0.1) -> Split:
    """Divide `data` en entrenamiento/validación por bloque contiguo de índice.

    Deliberadamente NO baraja registros individuales al azar. Los registros
    de un fichero `.tkds` están agrupados por partida de autojuego: cada
    partida aporta un bloque contiguo de posiciones (las de sus plies
    muestreados, en orden) antes de que empiece el bloque de la siguiente
    partida. Un barajado aleatorio por registro individual mezclaría
    posiciones de la misma partida entre entrenamiento y validación --
    fuga de información, porque posiciones consecutivas de una partida
    están muy correlacionadas (comparten la mayor parte del tablero y, si
    hay tabla de finales, a menudo el mismo resultado final). Un corte
    contiguo al final del fichero, en cambio, con miles de partidas por
    fichero y cada partida aportando solo un puñado de posiciones, se
    aproxima a una partición por partida completa sin que el formato
    `.tkds` necesite guardar un identificador de partida por registro.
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
    return Split(train=TkdsDataset(data, train_slice), val=TkdsDataset(data, val_slice))
