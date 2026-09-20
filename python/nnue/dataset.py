"""Envoltorio de entrenamiento sobre el dataset NNUE `.tkds` (ADR 0015 D1).

El lector del formato en sí (cabecera, checksum, layout de registro) vive en
`tkformats.nnue_dataset` (fuente de verdad en Rust:
`crates/tk-formats/src/nnue_dataset.rs`); quien necesite esos nombres de
formato los importa directamente de ahí, no de este módulo. Este módulo solo
importa internamente lo que usa y añade lo específico de entrenamiento que
no tiene sentido en un lector genérico: el envoltorio
`torch.utils.data.Dataset` (`TkdsDataset`) y la partición
entrenamiento/validación por bloque contiguo (`train_val_split`).
"""

from __future__ import annotations

from typing import NamedTuple

import numpy as np
import torch
from torch.utils.data import Dataset

from tkformats.nnue_dataset import TkdsData

__all__ = [
    "Split",
    "TkdsDataset",
    "train_val_split",
]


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
