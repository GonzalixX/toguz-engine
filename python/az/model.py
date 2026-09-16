"""Arquitectura de la red de politica/valor/margen del agente Gumbel
AlphaZero (Fase 5, Paso 6, ADR 0016 D3/D6).

`INPUT_LEN` (237) -> tronco MLP compartido -> tres cabezas:
    - `policy`: 9 logits, uno por hoyo de origen posible (misma convencion
      de indice que `tk_core::Move::source()` / `tk_agents::NetworkEvaluator`).
    - `value`: 1 valor con `tanh`, en `[-1, 1]` (margen normalizado desde el
      punto de vista de quien mueve, ADR 0016 D2).
    - `margin`: 1 valor lineal, en piedras (senal auxiliar, D6: densifica el
      gradiente, el arbol de busqueda no la consume).

Tension de diseno deliberada sobre el tamano del tronco: a diferencia de
`python/nnue` (Fase 4), donde el criterio de aceptacion se mide "a igualdad
de nodos" (una red mas grande solo cuesta tiempo de entrenamiento), el
criterio de esta fase (brief §5 Fase 5) se mide **a igualdad de tiempo
real**, con el coste de inferencia de la red contado dentro de ese tiempo
-- una red de politica/valor/margen se evalua en cada hoja del arbol de
Gumbel/PUCT, no una vez por posicion como NNUE dentro de una hoja de
alfa-beta. Cada microsegundo de mas en `forward` es una simulacion de MCTS
menos con el mismo reloj. Por eso el tronco por defecto es pequeno (dos
capas ocultas de 256, no las 512-32-32 escalonadas de NNUE) y su tamano es
un parametro de CLI (`--hidden`) para poder barrer el compromiso
tamano/Elo por SPRT en vez de fijarlo a ciegas.
"""

from __future__ import annotations

import torch
from torch import nn

INPUT_LEN = 237
POLICY_LEN = 9
HIDDEN = (256, 256)


class PolicyValueMarginNet(nn.Module):
    """`INPUT_LEN -> tronco MLP (ReLU) -> {policy: 9, value: 1 (tanh), margin: 1}`.

    El tronco es una pila de capas lineales + ReLU de ancho `hidden` (por
    defecto `HIDDEN = (256, 256)`, ver el docstring del modulo). Las tres
    cabezas son capas lineales independientes sobre la salida del tronco,
    sin compartir ningun parametro entre si mas alla de el.
    """

    def __init__(self, hidden: tuple[int, ...] = HIDDEN) -> None:
        super().__init__()
        if not hidden:
            raise ValueError("hidden no puede estar vacío: hace falta al menos una capa oculta")
        self.hidden = tuple(hidden)

        layers: list[nn.Module] = []
        in_features = INPUT_LEN
        for width in hidden:
            layers.append(nn.Linear(in_features, width))
            layers.append(nn.ReLU())
            in_features = width
        self.trunk = nn.Sequential(*layers)

        self.policy_head = nn.Linear(in_features, POLICY_LEN)
        self.value_head = nn.Linear(in_features, 1)
        self.margin_head = nn.Linear(in_features, 1)

    def forward(self, x: torch.Tensor) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor]:
        """`x`: `(B, INPUT_LEN)`. Devuelve `(policy_logits, value, margin)`:
        `(B, 9)`, `(B, 1)` en `[-1, 1]`, `(B, 1)` sin acotar (piedras).
        """
        h = self.trunk(x)
        policy_logits = self.policy_head(h)
        value = torch.tanh(self.value_head(h))
        margin = self.margin_head(h)
        return policy_logits, value, margin
