"""Arquitectura de la red de politica/valor/margen del agente Gumbel
AlphaZero (Fase 5, Paso 6, ADR 0016 D3/D6).

`input_len` (237 o 407) -> tronco MLP compartido -> tres cabezas:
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

import re

import torch
from torch import nn

# The two input widths of the `az` network (roadmap 3.8): `INPUT_LEN` is the
# NNUE encoding, `AZ_INPUT_LEN` the self-contained `az` encoding
# (`docs/az-encoding.md`). Same constants the `.tksp` header carries; the two
# are unrelated column-wise, so a network of one width cannot read the other's
# data.
from tkformats.selfplay_dataset import AZ_INPUT_LEN, INPUT_LEN, SUPPORTED_INPUT_LENS

POLICY_LEN = 9
HIDDEN = (256, 256)

# Layout facts `legal_pit_mask` reads (`docs/az-encoding.md`,
# `docs/nnue-encoding.md`): the 407-wide `az` input ends with nine 23-value
# move blocks starting at offset 200, the first 18 values of a block being the
# landing-pit one-hot (zero block = no legal move from that pit); the 237-wide
# NNUE input starts with 18 pit groups of 11 values `[count/162, 8 one-hot
# count buckets, parity, in_row]`, then the 18-value `us_tuzdik_mask` and the
# 18-value `rival_tuzdik_mask` (offset 198 + 18 = 216, `TUZDIK_RIVAL_START` in
# `crates/tk-nnue/src/encoding.rs`).
_AZ_MOVE_BLOCK_OFFSET = 200
_AZ_MOVE_BLOCK_LEN = 23
_AZ_LANDING_LEN = 18
_NNUE_PIT_STRIDE = 11
_NNUE_EMPTY_BUCKET = 1
_NNUE_IN_ROW = 10
_NNUE_RIVAL_TUZDIK_START = 18 * _NNUE_PIT_STRIDE + 18

# Matches a residual block's `fc1.weight` tensor name (`res.{i}.fc1.weight`),
# capturing `i` -- used by `infer_architecture_from_state_dict` to find every
# block index present without also matching `fc2.weight`/`.bias` tensors.
_RES_INDEX_RE = re.compile(r"^res\.(\d+)\.fc1\.weight$")


class ResidualBlock(nn.Module):
    """One residual block appended after the MLP trunk (roadmap 3.6):
    `forward(h) = relu(h + fc2(relu(fc1(h))))`, post-activation `ReLU` so
    the block's own output stays non-negative and sparse -- the Rust
    forward pass (`crates/tk-net/src/mlp.rs`) relies on that to gather only
    the active entries of each block's output, the same way it already does
    for every trunk layer.

    `fc1` uses PyTorch's default `nn.Linear` initialisation; `fc2`'s weight
    and bias are zero-initialised, so a freshly constructed block starts as
    the identity map (`relu(h + 0) == h` for `h >= 0`, which the trunk's own
    final `ReLU` guarantees) -- the standard trick for keeping early
    residual training stable, and what makes appending blocks to an
    existing warm-started net a safe, gradual change rather than an abrupt
    one.
    """

    def __init__(self, width: int) -> None:
        super().__init__()
        self.fc1 = nn.Linear(width, width)
        self.fc2 = nn.Linear(width, width)
        nn.init.zeros_(self.fc2.weight)
        nn.init.zeros_(self.fc2.bias)

    def forward(self, h: torch.Tensor) -> torch.Tensor:
        """`h`: `(B, width)`, non-negative (the trunk's last `ReLU`).
        Returns `(B, width)`, also non-negative.
        """
        return torch.relu(h + self.fc2(torch.relu(self.fc1(h))))


class PolicyValueMarginNet(nn.Module):
    """`input_len -> tronco MLP (ReLU) -> [bloques residuales] ->
    {policy: 9, value: 1 (tanh), margin: 1}`.

    El tronco es una pila de capas lineales + ReLU de ancho `hidden` (por
    defecto `HIDDEN = (256, 256)`, ver el docstring del modulo). Tras el
    tronco, `res_blocks` bloques residuales opcionales (roadmap 3.6,
    `ResidualBlock`) operan sobre el ancho de la ultima capa oculta;
    `res_blocks = 0` (el valor por defecto) no registra ningun submodulo en
    `self.res` y por tanto no anade ninguna clave `res.*` al `state_dict`:
    el conjunto de tensores, las formas y la salida son identicos a los de
    antes de que esta caracteristica existiera. Las tres cabezas son capas
    lineales independientes sobre la salida final (tronco o, si hay,
    ultimo bloque residual), sin compartir ningun parametro entre si mas
    alla de ella.

    `input_len` es el ancho de la entrada: `INPUT_LEN` (237, codificación
    NNUE, el valor por defecto) o `AZ_INPUT_LEN` (407, la codificación propia
    de `az`, independiente de la de 237; roadmap 3.8). Rust (`tk-net`) elige
    el codificador por el `in_features` de la primera capa, así que el ancho
    viaja en el propio `.safetensors`.
    """

    def __init__(
        self,
        hidden: tuple[int, ...] = HIDDEN,
        res_blocks: int = 0,
        input_len: int = INPUT_LEN,
    ) -> None:
        super().__init__()
        if input_len not in SUPPORTED_INPUT_LENS:
            raise ValueError(
                f"input_len debe ser uno de {SUPPORTED_INPUT_LENS}, se recibió {input_len}"
            )
        self.input_len = input_len
        if not hidden:
            raise ValueError("hidden no puede estar vacío: hace falta al menos una capa oculta")
        if res_blocks < 0:
            raise ValueError(f"res_blocks no puede ser negativo, se recibió {res_blocks}")
        self.hidden = tuple(hidden)
        self.res_blocks = res_blocks

        layers: list[nn.Module] = []
        in_features = input_len
        for width in hidden:
            layers.append(nn.Linear(in_features, width))
            layers.append(nn.ReLU())
            in_features = width
        self.trunk = nn.Sequential(*layers)

        self.res = nn.ModuleList([ResidualBlock(in_features) for _ in range(res_blocks)])

        self.policy_head = nn.Linear(in_features, POLICY_LEN)
        self.value_head = nn.Linear(in_features, 1)
        self.margin_head = nn.Linear(in_features, 1)

    def forward(self, x: torch.Tensor) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor]:
        """`x`: `(B, input_len)`. Devuelve `(policy_logits, value, margin)`:
        `(B, 9)`, `(B, 1)` en `[-1, 1]`, `(B, 1)` sin acotar (piedras).
        """
        h = self.trunk(x)
        for block in self.res:
            h = block(h)
        policy_logits = self.policy_head(h)
        value = torch.tanh(self.value_head(h))
        margin = self.margin_head(h)
        return policy_logits, value, margin


def infer_architecture_from_state_dict(
    state_dict: dict[str, torch.Tensor],
) -> tuple[tuple[int, ...], int, int]:
    """Infers the `(hidden, res_blocks, input_len)` a `state_dict` was trained
    with, from the shapes of its `trunk.{2*i}.weight` and `res.{i}.fc1.weight`
    tensors (roadmap 3.4, `--init` warm start, extended by roadmap 3.6 to
    also cover the residual blocks: a `.safetensors` file carries no
    explicit architecture metadata, only the raw tensors -- see
    `export.py`'s docstring -- so the architecture has to be read back out
    of their shapes to reconstruct a matching `PolicyValueMarginNet` before
    `load_state_dict` can work).

    `PolicyValueMarginNet.__init__` builds `self.trunk` as an
    `nn.Sequential` alternating `nn.Linear`/`nn.ReLU` per hidden layer, so
    the `i`-th `nn.Linear` sits at index `2*i` (`trunk.0`, `trunk.2`,
    `trunk.4`, ...); each one's `weight` has shape `(width, in_features)`,
    so `width` is `weight.shape[0]`. `self.res` is an `nn.ModuleList`, so
    its `i`-th block's tensors are named `res.{i}.fc1.weight` etc. directly
    (no `ReLU` interleaved, unlike the trunk's `nn.Sequential`). The input
    width is the second dimension of `trunk.0.weight` (roadmap 3.8); a width
    that is not in `SUPPORTED_INPUT_LENS` raises `ValueError`.

    Raises `KeyError` if `trunk.0.weight` is missing (not a
    `PolicyValueMarginNet` state dict at all), or if the `res.*` indices
    present are not the contiguous run `0, 1, .., N-1` (a gap) -- via the
    surrounding `KeyError` `state_dict["trunk.0.weight"]` naturally raises
    for the first case; the caller (`train_az.py`) is expected to turn
    either into a clearer error message naming the file.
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

    res_indices = sorted(
        {
            int(match.group(1))
            for name in state_dict
            if (match := _RES_INDEX_RE.match(name)) is not None
        }
    )
    res_blocks = len(res_indices)
    if res_indices != list(range(res_blocks)):
        raise KeyError(
            f"state_dict has 'res.*' tensors at indices {res_indices}, expected the "
            f"contiguous run {list(range(res_blocks))} starting from 0 -- a gap in the "
            "residual block indices"
        )

    input_len = int(state_dict["trunk.0.weight"].shape[1])
    if input_len not in SUPPORTED_INPUT_LENS:
        raise ValueError(
            f"trunk.0.weight has {input_len} input columns, expected one of "
            f"{SUPPORTED_INPUT_LENS}"
        )

    return tuple(hidden), res_blocks, input_len


def legal_pit_mask(inputs: torch.Tensor) -> torch.Tensor:
    """Which of our nine source pits have a legal move, from the network input
    alone (roadmap 3.18, `--mask-illegal-policy`): `(B, input_len)` float rows
    -> `(B, POLICY_LEN)` bool, entry `i` is "pit `i` of the side to move can
    be played" (the policy head's logit `i`).

    407-wide (`az`) rows: the move block of pit `i` (offset `200 + 23 * i`) has
    its landing one-hot (first 18 values) summing to 1 exactly when the move is
    legal, 0 for the whole block otherwise. 237-wide (NNUE) rows: pit `c`
    (offset `11 * c`) is legal when its "0 stones" one-hot bucket (offset 1) is
    not set, its `in_row` flag (offset 10) is set, and the rival's tuzdik mask
    (offset `216 + c`) does not mark it: the rival's tuzdik sits in *our* row
    and is not playable. It reads as 0 stones only because kazakh captures the
    pit's stones on creation (`tuzdik_captures_on_creation`, rules question Q2
    still open); under `false` the pit would keep its stones, so the mask is
    checked explicitly (cf. `has_legal_move` in `tk-core`). Any other width
    raises `ValueError`.
    """
    width = int(inputs.shape[-1])
    if width == AZ_INPUT_LEN:
        blocks = inputs[:, _AZ_MOVE_BLOCK_OFFSET:].reshape(
            inputs.shape[0], POLICY_LEN, _AZ_MOVE_BLOCK_LEN
        )
        return blocks[:, :, :_AZ_LANDING_LEN].sum(dim=-1) > 0.5
    if width == INPUT_LEN:
        pits = inputs[:, : POLICY_LEN * _NNUE_PIT_STRIDE].reshape(
            inputs.shape[0], POLICY_LEN, _NNUE_PIT_STRIDE
        )
        rival_tuzdik = inputs[:, _NNUE_RIVAL_TUZDIK_START : _NNUE_RIVAL_TUZDIK_START + POLICY_LEN]
        return (
            (pits[:, :, _NNUE_EMPTY_BUCKET] < 0.5)
            & (pits[:, :, _NNUE_IN_ROW] > 0.5)
            & (rival_tuzdik < 0.5)
        )
    raise ValueError(f"legal_pit_mask: input width must be one of {SUPPORTED_INPUT_LENS}, got {width}")
