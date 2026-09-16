"""Arquitectura de la red NNUE (Fase 4, Paso 3, ADR 0015).

512-32-32-1 MLP (brief §5 Fase 4), ancho de entrada
`tk_nnue::encoding::INPUT_LEN` = 237 (`docs/nnue-encoding.md`).
"""

from __future__ import annotations

import torch
from torch import nn

INPUT_LEN = 237
HIDDEN = (512, 32, 32)


class Nnue(nn.Module):
    """512-32-32-1 MLP (brief §5 Fase 4), input width tk_nnue::encoding::INPUT_LEN = 237.

    Hidden activations use clipped ReLU (clamp to [0, 1]), not plain ReLU:
    Paso 4 (not part of this round) quantises this network to integers for
    Rust inference (ADR 0015 D3), and an unbounded activation would make
    that quantisation's correspondence test (float vs. integer inference)
    far harder to satisfy within a small tolerance. Training with the same
    bounded nonlinearity now is what makes that later step tractable.
    """

    def __init__(self) -> None:
        super().__init__()
        h1, h2, h3 = HIDDEN
        self.fc1 = nn.Linear(INPUT_LEN, h1)
        self.fc2 = nn.Linear(h1, h2)
        self.fc3 = nn.Linear(h2, h3)
        self.fc4 = nn.Linear(h3, 1)

    @staticmethod
    def _clipped_relu(x: torch.Tensor) -> torch.Tensor:
        return x.clamp(0.0, 1.0)

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        # x: (B, INPUT_LEN) -> returns (B, 1). Output is linear (no
        # activation on fc4): a margin in stones, same units as the three
        # dataset labels (eval_score, game_result, tablebase_value), not
        # normalised.
        x = self._clipped_relu(self.fc1(x))
        x = self._clipped_relu(self.fc2(x))
        x = self._clipped_relu(self.fc3(x))
        return self.fc4(x)
