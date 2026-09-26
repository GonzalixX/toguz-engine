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


def infer_hidden_from_state_dict(state_dict: dict[str, torch.Tensor]) -> tuple[int, ...]:
    """Infers the `hidden` widths a `state_dict` was trained with, from the
    shapes of its `trunk.{2*i}.weight` tensors (roadmap 3.4, `--init` warm
    start: a `.safetensors` file carries no explicit `hidden` metadata, only
    the raw tensors -- see `export.py`'s docstring -- so the architecture
    has to be read back out of their shapes to reconstruct a matching
    `PolicyValueMarginNet` before `load_state_dict` can work).

    `PolicyValueMarginNet.__init__` builds `self.trunk` as an
    `nn.Sequential` alternating `nn.Linear`/`nn.ReLU` per hidden layer, so
    the `i`-th `nn.Linear` sits at index `2*i` (`trunk.0`, `trunk.2`,
    `trunk.4`, ...); each one's `weight` has shape `(width, in_features)`,
    so `width` is `weight.shape[0]`.

    Raises `KeyError` if `trunk.0.weight` is missing (not a
    `PolicyValueMarginNet` state dict at all) via the surrounding
    `KeyError` `state_dict["trunk.0.weight"]` naturally raises -- the
    caller (`train_az.py`) is expected to turn that into a clearer error
    message naming the file.
    """
    hidden = []
    i = 0
    while f"trunk.{2 * i}.weight" in state_dict:
        hidden.append(int(state_dict[f"trunk.{2 * i}.weight"].shape[0]))
        i += 1
    if not hidden:
        raise KeyError(
            "no 'trunk.0.weight' tensor found in state_dict -- not a "
            "PolicyValueMarginNet checkpoint"
        )
    return tuple(hidden)
