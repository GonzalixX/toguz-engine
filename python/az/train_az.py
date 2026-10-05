"""Entrena la red de política/valor/margen sobre un dataset de autojuego
`.tksp` (Fase 5, Paso 6, ADR 0016).

Uso:

    uv run python train_az.py \
        --dataset ../../data/datasets/kazakh/selfplay-az-gen7.tksp \
        --out ../../data/nets/kazakh/az-gen7

`--dataset` acepta varias rutas para entrenar sobre una ventana de
repetición de varias generaciones de autojuego, respaldada en disco vía
`numpy.memmap` (`dataset.TkspWindow`, roadmap 3.4): ningún fichero de la
ventana se decodifica entero en RAM, así que el tamaño de la ventana ya no
está acotado por la memoria disponible:

    uv run python train_az.py \
        --dataset ../../data/datasets/kazakh/selfplay-az-gen6.tksp \
                  ../../data/datasets/kazakh/selfplay-az-gen7.tksp \
        --out ../../data/nets/kazakh/az-gen8

Escribe `<out>.pt` (state_dict + config) y `<out>.safetensors` (ADR 0016
D3-D4, roadmap item 2.1, vía `export.py`), listo para `az:net=<out>.safetensors`
en `tk-agents`.
"""

from __future__ import annotations

import argparse
import copy
import hashlib
import json
import math
import subprocess
import time
from collections.abc import Iterable, Iterator
from dataclasses import dataclass
from datetime import datetime
from pathlib import Path

import torch
import torch.nn.functional as F
from torch import nn
from torch.optim.swa_utils import AveragedModel, get_ema_multi_avg_fn

from dataset import TkspSplit, TkspWindow
from export import export_state_dict, scale_margin_head
from model import (
    HIDDEN,
    POLICY_LEN,
    PolicyValueMarginNet,
    infer_architecture_from_state_dict,
    legal_pit_mask,
)
from safetensors.torch import load_file
from tkformats.selfplay_dataset import TkspError, read_tksp_header

# Tramos de `ply` para la vigilancia de la pérdida por fase de partida
# (`docs/history/fase-5.md` §Risks, pendiente que la Fase 4 aplazó y esta
# fase se comprometió a no repetir). Elegidos como una partición gruesa
# apertura/medio juego/final que no depende del reglamento concreto: los
# cuatro reglamentos (`crates/tk-core/src/ruleset.rs`) tienen `max_plies =
# 500`, pero las partidas reales de autojuego con pocas simulaciones son
# mucho más cortas que ese techo, así que los cortes están pensados para
# partidas típicas de decenas de plies, no para el límite teórico. No es una
# cifra medida contra datos reales todavía (no hay dataset real en este
# paso) -- si un dataset real muestra que las partidas son sistemáticamente
# más largas o más cortas, ajustar estos cortes es la primera palanca antes
# de tocar nada más.
PLY_BINS: list[tuple[str, int, float]] = [
    ("apertura (ply < 10)", 0, 10),
    ("medio juego (10 <= ply < 30)", 10, 30),
    ("final (ply >= 30)", 30, float("inf")),
]


def resolve_device(requested: str) -> tuple[torch.device, bool]:
    """Resuelve `--device`. Devuelve `(device, cuda_was_requested_but_missing)`.

    `"cpu"` y `"cuda"` piden ese dispositivo tal cual -- `"cuda"` falla alto y
    claro si `torch.cuda.is_available()` es falso, igual que
    `python/nnue/train_nnue.py::resolve_device`, porque quien pide `cuda`
    explícitamente espera GPU sin condiciones.

    `"auto"` (el valor por defecto) es donde esta fase diverge
    **deliberadamente** de ADR 0015 (ver el addendum 2026-09-17 de ADR 0016 y
    `docs/history/fase-5.md` "GPU training stack"): si no hay CUDA,
    NO para con un error -- avisa de forma bien visible y sigue en CPU. Lo
    que ADR 0015 no toleraba no era el *fallback* a CPU en sí, sino que
    pasara en **silencio** (una sola línea de log fácil de no ver, en las
    tres primeras rondas de la Fase 4). Aquí el criterio adoptado a propósito
    es "avisa fuerte, no pares".
    """
    if requested == "cpu":
        return torch.device("cpu"), False
    if requested == "cuda":
        if not torch.cuda.is_available():
            raise SystemExit(
                "CUDA no disponible (torch.cuda.is_available() es False) y se pidió "
                "--device cuda explícitamente. Comprueba `nvidia-smi` y que "
                "python/az/pyproject.toml apunte al índice de `uv` con la versión de "
                "CUDA correcta (ver README.md), o usa --device auto/cpu."
            )
        return torch.device("cuda"), False

    assert requested == "auto", f"valor de --device inesperado: {requested!r}"
    if torch.cuda.is_available():
        return torch.device("cuda"), False

    print("=" * 78)
    print("AVISO: CUDA no disponible (torch.cuda.is_available() es False).")
    print("Este entrenamiento va a continuar en CPU, no se detiene.")
    print("Entrenar esta red en CPU es notablemente más lento que en GPU (ver")
    print("python/nnue/USAGE.md para una cifra comparable de la Fase 4, ~9x).")
    print("Esto es una decisión deliberada de esta fase (ADR 0016, addendum")
    print("2026-09-17), distinta de python/nnue (que para con error): lo que no")
    print("se tolera es el silencio, no el fallback a CPU en sí. Si esta máquina")
    print("debería tener GPU, comprueba `nvidia-smi` y el índice de CUDA en")
    print("pyproject.toml. Para exigir GPU y fallar si no hay, usa --device cuda.")
    print("=" * 78)
    return torch.device("cpu"), True


def effective_legal(legal: torch.Tensor) -> torch.Tensor:
    """`legal` `(B, 9)` bool with every all-illegal row turned into all-legal:
    a row with no playable pit cannot be normalised over legal moves, and such
    a row is not in a real dataset (a position with no move is terminal and
    never gets a record).
    """
    return legal | ~legal.any(dim=-1, keepdim=True)


def per_row_losses(
    policy_logits: torch.Tensor,
    value: torch.Tensor,
    margin: torch.Tensor,
    target_policy: torch.Tensor,
    target_result: torch.Tensor,
    target_margin: torch.Tensor,
    target_root_value: torch.Tensor,
    total_stones: float,
    w_result: float,
    value_mix: float,
    margin_scale: float = 1.0,
    margin_huber: bool = False,
    legal: torch.Tensor | None = None,
) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor]:
    """Pérdida sin reducir (una por fila del lote) de las tres cabezas.

    Devuelve `(policy_loss, value_loss, margin_loss, value_target)`, las tres
    pérdidas `(B,)` -- sin reducir para que el llamador pueda promediar por
    lote entero (el bucle de entrenamiento) o por tramo de `ply` (`evaluate`,
    la vigilancia de pérdida por fase de partida) -- y `value_target` `(B,)`,
    el objetivo final de la cabeza de valor (ya mezclado por `w_result` y por
    `value_mix`), para que el llamador pueda derivar de él el error absoluto
    medio de valor sin recalcular la mezcla por su cuenta.

    Política: entropía cruzada estable contra el objetivo blando `policy`
    del registro, vía log-softmax + suma de `target * log_prob` en vez de
    una divergencia KL. El addendum 2026-09-17 "Paso 4" de ADR 0016 documenta
    que ese objetivo satura a one-hot exacto en `f32` con presupuestos
    grandes de Gumbel (ceros exactos en varias entradas) -- una KL que
    dividiera por la probabilidad del modelo, o el propio objetivo, se
    comportaría mal ahí; la entropía cruzada `-sum(target * log_softmax)` no
    divide por nada y es exactamente 0 para las entradas con `target == 0`,
    sea cual sea la predicción.

    Valor: MSE contra `value_target = (1 - value_mix) * z + value_mix *
    root_value`, donde `z = (1 - w_result) * margen_normalizado + w_result *
    result` es exactamente el objetivo de antes de que `--value-mix`
    existiera (`margen_normalizado = clamp(margin / total_stones, -1, 1)` es
    la semántica que ADR 0016 D2 fija para `LeafEval::value`), y
    `root_value` es el valor de raíz de la búsqueda que generó ese registro
    (`.tksp` v2, ya en `[-1, 1]`, roadmap 3.1; `0.0` de relleno en un
    fichero v1 -- el llamador (`train`) valida que `value_mix > 0` nunca se
    combine con un fichero v1, así que ese relleno nunca llega mezclado aquí
    con un peso no nulo). Con `value_mix = 0.0` (el valor por defecto)
    `value_target` es exactamente `z`, bit a bit: `0.0 * root_value` es
    `0.0` sea cual sea `root_value` (siempre finito), y sumarlo a `z` no lo
    cambia.

    La Fase 4 aprendió por las malas que `w_result` importa mucho (ADR 0015
    addendum "Paso 7"); esta fase lo midió con un experimento factorial de
    tres celdas, 24 pares a `movetime=100` contra la red de control (ronda 3
    de la campaña de autojuego, `experiments/az-training.md`, no un SPRT), y
    adoptó `w_result = 1.0` (valor puramente derivado del resultado de la
    partida, no del margen) junto con `w_margin = 0.01`, con +221,1 Elo
    [+124,6, +364,1] frente al reparto anterior -- son los valores por
    defecto de esta función y del parser, y los que entrenó la red campeona
    `az-gen7`.

    Margen: MSE contra `margin` en piedras sin normalizar (señal auxiliar
    que densifica el gradiente, D6; el árbol de búsqueda no la consume).
    Roadmap 3.14 (interruptores de medición, valores por defecto = lo de
    siempre, bit a bit): con `margin_scale = S` la cabeza predice el margen
    en unidades de `S` piedras, es decir se entrena contra `target_margin /
    S` (con `S = 1.0` la división es exacta y nada cambia); con
    `margin_huber` el término es `huber_loss` (delta 1.0, en esas unidades
    escaladas) en vez de MSE. La pérdida de margen devuelta está, pues, en
    unidades escaladas; `export_state_dict` deshace la escala al exportar.

    Roadmap 3.18 (`--mask-illegal-policy`): con `legal` `(B, 9)` bool (de
    `model.legal_pit_mask`) la entropía cruzada se calcula solo sobre los
    hoyos legales -- los logits ilegales pasan a `-inf` antes del
    log-softmax y el término `target * log_prob` de un hoyo ilegal se
    sustituye por 0 *antes* de multiplicar (así un objetivo con masa en un
    hoyo ilegal, o un `0 * -inf`, no produce NaN ni en la pérdida ni en el
    gradiente). Una fila sin ningún hoyo legal (no debería existir en un
    dataset real) se trata como toda legal en vez de dar `-inf - -inf`.
    Sin `legal` (por defecto) es exactamente la fórmula de siempre.
    """
    if legal is None:
        log_probs = policy_logits - torch.logsumexp(policy_logits, dim=-1, keepdim=True)
        policy_loss = -(target_policy * log_probs).sum(dim=-1)
    else:
        legal = effective_legal(legal)
        masked = policy_logits.masked_fill(~legal, float("-inf"))
        log_probs = masked - torch.logsumexp(masked, dim=-1, keepdim=True)
        log_probs = torch.where(legal, log_probs, torch.zeros_like(log_probs))
        policy_loss = -(target_policy * log_probs).sum(dim=-1)

    margin_normalized = (target_margin / total_stones).clamp(-1.0, 1.0)
    z = (1.0 - w_result) * margin_normalized + w_result * target_result
    value_target = (1.0 - value_mix) * z + value_mix * target_root_value
    value_loss = (value.squeeze(-1) - value_target) ** 2

    scaled_margin = target_margin / margin_scale
    if margin_huber:
        margin_loss = F.huber_loss(
            margin.squeeze(-1), scaled_margin, reduction="none", delta=1.0
        )
    else:
        margin_loss = (margin.squeeze(-1) - scaled_margin) ** 2

    return policy_loss, value_loss, margin_loss, value_target


def policy_entropy(target_policy: torch.Tensor) -> torch.Tensor:
    """Entropía (nats) de cada objetivo de política `(B, 9)` -> `(B,)`.

    `xlogy(t, t)` es exactamente 0 donde `t == 0` (el objetivo satura a
    one-hot en f32, ver `per_row_losses`), así que un one-hot da 0 y un
    uniforme de 9 jugadas da `ln 9`.
    """
    return -torch.xlogy(target_policy, target_policy).sum(dim=-1)


SELECT_ON_CHOICES = ("total", "policy-value")


def selection_value(
    total: dict[str, float | int | None],
    select_on: str,
    w_policy: float,
    w_value: float,
) -> float:
    """Cantidad de validación que elige la mejor época y gobierna la parada
    anticipada (roadmap 3.14). `total` es el resumen `"total"` de `evaluate`.

    `"total"` (por defecto, lo de siempre): la pérdida ponderada completa.
    `"policy-value"`: `w_policy * policy + w_value * value`, sin el término de
    margen -- el auxiliar que la búsqueda no lee y que, sin normalizar,
    llegó a ser el 55 % de la suma.
    """
    if select_on == "total":
        return float(total["loss"])
    if select_on == "policy-value":
        return float(w_policy * total["policy_loss"] + w_value * total["value_loss"])
    raise ValueError(f"--select-on must be one of {SELECT_ON_CHOICES}, got {select_on!r}")


def weighted_total(
    policy_loss: torch.Tensor,
    value_loss: torch.Tensor,
    margin_loss: torch.Tensor,
    w_policy: float,
    w_value: float,
    w_margin: float,
) -> torch.Tensor:
    """Combina las tres pérdidas sin reducir `(B,)` en una sola `(B,)`."""
    return w_policy * policy_loss + w_value * value_loss + w_margin * margin_loss


def row_stats(
    policy_logits: torch.Tensor,
    value: torch.Tensor,
    margin: torch.Tensor,
    target_policy: torch.Tensor,
    target_result: torch.Tensor,
    target_margin: torch.Tensor,
    target_root_value: torch.Tensor,
    total_stones: float,
    w_result: float,
    value_mix: float,
    w_policy: float,
    w_value: float,
    w_margin: float,
    margin_scale: float = 1.0,
    margin_huber: bool = False,
    legal: torch.Tensor | None = None,
) -> dict[str, torch.Tensor]:
    """Estadísticas sin reducir `(B,)` de un lote, listas para acumular.

    Junta en un solo diccionario la pérdida ponderada total, las tres
    pérdidas por cabeza sin ponderar (`per_row_losses`) y las tres métricas
    interpretables de validación (acierto *top-1* de política, error
    absoluto de valor en unidades de valor y de margen en piedras) --
    para que `evaluate` y el bucle de entrenamiento acumulen exactamente lo
    mismo sin duplicar la aritmética de la mezcla de `value_target`.

    El error absoluto de valor (`value_abs_err`, que `summary` publica como
    `value_mae`) se expresa en unidades de valor, la escala `[-1, 1]` de la
    cabeza: con el objetivo por defecto `w_result = 1.0` (el resultado puro)
    multiplicarlo por `total_stones` para llamarlo "piedras" no significaría
    nada, así que no se hace (roadmap §6). El margen sí está en piedras
    (`margin_abs_err_stones`).
    """
    policy_loss, value_loss, margin_loss, value_target = per_row_losses(
        policy_logits, value, margin, target_policy, target_result, target_margin,
        target_root_value, total_stones, w_result, value_mix, margin_scale, margin_huber, legal,
    )
    row_loss = weighted_total(policy_loss, value_loss, margin_loss, w_policy, w_value, w_margin)

    # With the legal-pit mask (roadmap 3.18) the top-1 prediction is also the
    # best *legal* pit, and rows whose target puts mass on an illegal pit are
    # counted (`policy_target_mass_on_illegal`; it should stay 0).
    extra: dict[str, torch.Tensor] = {}
    if legal is None:
        scored_logits = policy_logits
    else:
        legal = effective_legal(legal)
        scored_logits = policy_logits.masked_fill(~legal, float("-inf"))
        extra["policy_target_on_illegal"] = (
            (target_policy * (~legal).to(target_policy.dtype)).sum(dim=-1) > 1e-6
        ).float()
    policy_correct = (scored_logits.argmax(dim=-1) == target_policy.argmax(dim=-1)).float()
    value_abs_err = (value.squeeze(-1) - value_target).abs()
    # Back to stones whatever `margin_scale` is (`* 1.0` is exact).
    margin_abs_err_stones = (margin.squeeze(-1) * margin_scale - target_margin).abs()
    policy_target_entropy = policy_entropy(target_policy)

    return {
        "row_loss": row_loss,
        "policy_term": w_policy * policy_loss,
        "value_term": w_value * value_loss,
        "margin_term": w_margin * margin_loss,
        "policy_target_entropy": policy_target_entropy,
        "policy_loss": policy_loss,
        "value_loss": value_loss,
        "margin_loss": margin_loss,
        "policy_correct": policy_correct,
        "value_abs_err": value_abs_err,
        "margin_abs_err_stones": margin_abs_err_stones,
        **extra,
    }


@dataclass
class LossAccumulator:
    """Acumula sumas de pérdida/métrica de `row_stats` a lo largo de lotes.

    Sirve tanto para el agregado de todo un split (`mask=None`) como para un
    tramo de `ply` (`mask` booleano) -- es lo que sostiene tanto la serie por
    época como el desglose por tramo de `PLY_BINS` en `evaluate`, sin
    duplicar la aritmética de acumulación en cada sitio.
    """

    n: int = 0
    weighted_sum: float = 0.0
    policy_loss_sum: float = 0.0
    value_loss_sum: float = 0.0
    margin_loss_sum: float = 0.0
    policy_correct_sum: float = 0.0
    value_abs_err_sum: float = 0.0
    margin_abs_err_sum: float = 0.0
    policy_term_sum: float = 0.0
    value_term_sum: float = 0.0
    margin_term_sum: float = 0.0
    policy_target_entropy_sum: float = 0.0
    # Rows whose policy target has mass on a pit the legal-pit mask rules out
    # (roadmap 3.18); `None` until a batch brought the statistic, i.e. unless
    # `--mask-illegal-policy` is on.
    policy_target_on_illegal_rows: int | None = None

    def add(self, stats: dict[str, torch.Tensor], mask: torch.Tensor | None = None) -> None:
        """Añade un lote (o la parte de él que cumple `mask`) al acumulado.

        `detach()` antes de sumar: en el bucle de entrenamiento `stats`
        todavía arrastra el grafo de autograd (el `.backward()` de ese lote
        ya ha corrido para cuando se llama aquí, pero el tensor en sí sigue
        con `requires_grad=True`) -- sin `detach()`, `float(tensor.sum())`
        sigue funcionando pero emite un `UserWarning` en cada lote.
        """
        if mask is not None:
            if not bool(mask.any()):
                return
            stats = {key: value[mask] for key, value in stats.items()}
        stats = {key: value.detach() for key, value in stats.items()}

        n = int(stats["row_loss"].shape[0])
        if n == 0:
            return

        self.n += n
        self.weighted_sum += float(stats["row_loss"].sum())
        self.policy_loss_sum += float(stats["policy_loss"].sum())
        self.value_loss_sum += float(stats["value_loss"].sum())
        self.margin_loss_sum += float(stats["margin_loss"].sum())
        self.policy_correct_sum += float(stats["policy_correct"].sum())
        self.value_abs_err_sum += float(stats["value_abs_err"].sum())
        self.margin_abs_err_sum += float(stats["margin_abs_err_stones"].sum())
        self.policy_term_sum += float(stats["policy_term"].sum())
        self.value_term_sum += float(stats["value_term"].sum())
        self.margin_term_sum += float(stats["margin_term"].sum())
        self.policy_target_entropy_sum += float(stats["policy_target_entropy"].sum())
        if "policy_target_on_illegal" in stats:
            self.policy_target_on_illegal_rows = (self.policy_target_on_illegal_rows or 0) + int(
                stats["policy_target_on_illegal"].sum()
            )

    def summary(self, with_metrics: bool) -> dict[str, float | int | None]:
        """Promedios listos para serializar. `None` (no `NaN`) si `n == 0`,
        para que el JSON resultante sea JSON estándar y no dependa de la
        extensión no estándar de `NaN` que acepta el módulo `json` de
        Python.
        """
        n = self.n
        out: dict[str, float | int | None] = {
            "n": n,
            "loss": (self.weighted_sum / n) if n > 0 else None,
            "policy_loss": (self.policy_loss_sum / n) if n > 0 else None,
            "value_loss": (self.value_loss_sum / n) if n > 0 else None,
            "margin_loss": (self.margin_loss_sum / n) if n > 0 else None,
        }
        if self.policy_target_on_illegal_rows is not None:
            out["policy_target_mass_on_illegal"] = self.policy_target_on_illegal_rows
        if with_metrics:
            out["policy_top1_acc"] = (self.policy_correct_sum / n) if n > 0 else None
            out["value_mae"] = (self.value_abs_err_sum / n) if n > 0 else None
            out["margin_mae_stones"] = (self.margin_abs_err_sum / n) if n > 0 else None
            # Each weighted term's share of the total loss (roadmap 3.14), and
            # the mean entropy of the policy targets in nats.
            total = self.weighted_sum
            share = n > 0 and total > 0.0
            out["policy_share"] = (self.policy_term_sum / total) if share else None
            out["value_share"] = (self.value_term_sum / total) if share else None
            out["margin_share"] = (self.margin_term_sum / total) if share else None
            out["policy_target_entropy"] = (
                (self.policy_target_entropy_sum / n) if n > 0 else None
            )
        return out


def load_state_dict_with_growth(
    model: nn.Module,
    state_dict: dict[str, torch.Tensor],
    inferred_res_blocks: int,
    res_blocks: int,
    source_name: str,
) -> int:
    """Loads `state_dict` (from `source_name`, a checkpoint path, used only
    for the error message) into `model`, a `PolicyValueMarginNet` already
    built with `res_blocks` residual blocks.

    If `res_blocks == inferred_res_blocks` this is a plain `load_state_dict`
    (every tensor in `state_dict` has a matching slot in `model`). If
    `res_blocks > inferred_res_blocks`, this grows fresh residual blocks
    onto a warm-started net (roadmap 3.6): the checkpoint (which only has
    `inferred_res_blocks` of them) is loaded with `strict=False`, and the
    missing keys are required to be exactly the new blocks' `fc1`/`fc2`
    weights and biases -- any other missing key, or any unexpected key,
    means the checkpoint does not actually match this architecture and the
    load is rejected with a `ValueError` naming the mismatch.
    `ResidualBlock.fc2` is zero-initialised (see its docstring in
    `model.py`), so the grown net computes exactly the same outputs as the
    seed checkpoint at step 0.

    Returns the number of blocks grown (`0` when `res_blocks ==
    inferred_res_blocks`). Callers passing `res_blocks < inferred_res_blocks`
    is a caller bug -- `train_az.py`'s CLI handling rejects that case before
    calling this function, with a message about `--res-blocks`.
    """
    if res_blocks == inferred_res_blocks:
        model.load_state_dict(state_dict)
        return 0
    load_result = model.load_state_dict(state_dict, strict=False)
    expected_missing = {
        f"res.{i}.{layer}.{param}"
        for i in range(inferred_res_blocks, res_blocks)
        for layer in ("fc1", "fc2")
        for param in ("weight", "bias")
    }
    if set(load_result.missing_keys) != expected_missing or load_result.unexpected_keys:
        raise ValueError(
            f"--init {source_name}: growing res_blocks from {inferred_res_blocks} to "
            f"{res_blocks} left unexpected keys mismatched -- missing="
            f"{sorted(load_result.missing_keys)}, unexpected="
            f"{sorted(load_result.unexpected_keys)}, expected missing="
            f"{sorted(expected_missing)}"
        )
    grown = res_blocks - inferred_res_blocks
    print(
        f"grown {grown} new residual block(s) onto the warm start "
        f"({inferred_res_blocks} -> {res_blocks}, zero-initialised, identical outputs at step 0)"
    )
    return grown


@torch.no_grad()
def evaluate(
    model: nn.Module,
    loader: Iterable[
        tuple[torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor]
    ],
    device: torch.device,
    total_stones: float,
    w_policy: float,
    w_value: float,
    w_margin: float,
    w_result: float,
    value_mix: float,
    margin_scale: float = 1.0,
    margin_huber: bool = False,
    mask_illegal_policy: bool = False,
) -> dict[str, dict]:
    """Devuelve `{"total": resumen, "bins": {etiqueta: resumen}}`.

    Cada `resumen` (`LossAccumulator.summary(with_metrics=True)`) trae la
    pérdida ponderada, las tres pérdidas por cabeza sin ponderar y las tres
    métricas interpretables (acierto *top-1* de política, MAE de valor en
    unidades de valor y de margen en piedras). `"bins"` desglosa lo mismo por tramo de `PLY_BINS` --
    la vigilancia explícita que `docs/history/fase-5.md` §Risks exige desde
    la primera ronda: una red que aprende bien en el medio juego pero mal en
    el final (o al revés) se ve aquí, no solo en el agregado. Un tramo sin
    ninguna fila en el split de validación tiene `"n": 0` y el resto de
    campos a `None`.
    """
    model.eval()

    total_acc = LossAccumulator()
    bin_acc = {label: LossAccumulator() for label, _, _ in PLY_BINS}

    for inputs, target_policy, target_result, target_margin, ply, target_root_value in loader:
        inputs = inputs.to(device)
        target_policy = target_policy.to(device)
        target_result = target_result.to(device)
        target_margin = target_margin.to(device)
        ply = ply.to(device)
        target_root_value = target_root_value.to(device)

        policy_logits, value, margin = model(inputs)
        stats = row_stats(
            policy_logits, value, margin, target_policy, target_result, target_margin,
            target_root_value, total_stones, w_result, value_mix, w_policy, w_value, w_margin,
            margin_scale, margin_huber, legal_pit_mask(inputs) if mask_illegal_policy else None,
        )
        total_acc.add(stats)
        for label, low, high in PLY_BINS:
            mask = (ply >= low) & (ply < high)
            bin_acc[label].add(stats, mask)

    return {
        "total": total_acc.summary(with_metrics=True),
        "bins": {label: acc.summary(with_metrics=True) for label, acc in bin_acc.items()},
    }


def _git_commit() -> str | None:
    """Hash del commit de git actual, o `None` si no se puede obtener.

    "No se puede obtener" cubre estar fuera de un repositorio, no tener
    `git` instalado, o cualquier otro fallo del subproceso -- el brief de
    esta tarea pide explícitamente que esto se omita sin romper el
    entrenamiento, así que cualquier excepción aquí se traga a propósito.
    """
    try:
        result = subprocess.run(
            ["git", "rev-parse", "HEAD"],
            cwd=Path(__file__).resolve().parent,
            capture_output=True,
            text=True,
            timeout=5,
            check=True,
        )
        return result.stdout.strip()
    except Exception:
        return None


_SHA256_CHUNK_BYTES = 8 * 1024 * 1024


def _epoch_seed(seed: int, epoch: int) -> int:
    """Derives a per-epoch seed from `--seed` and the 1-based epoch number
    (roadmap 3.4): deterministic given `(seed, epoch)`, but different for
    every epoch, so that both the training shuffle order and (with
    `--window-max-records`) the subsampled subset are redrawn each epoch
    instead of the exact same one repeating for the whole run.

    The multiplier is large enough that nearby `--seed` values do not
    produce overlapping epoch-seed ranges for any realistic epoch count.
    """
    return seed * 1_000_003 + epoch


def _sha256_file(path: str | Path) -> str:
    """SHA-256 hex digest of `path`'s contents, streamed in fixed-size
    chunks (roadmap 3.4, `--init` provenance): a `--init` checkpoint can be
    a full-size network, so this never holds the whole file in memory at
    once just to record its hash in `metadata.init`.
    """
    digest = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(_SHA256_CHUNK_BYTES), b""):
            digest.update(chunk)
    return digest.hexdigest()


def plan_replay_budget(
    samples_per_new_row: float, newest_rows: int, epoch_size: int
) -> tuple[int, int]:
    """Training budget of `--samples-per-new-row K` (roadmap 3.16): returns
    `(budget, n_epochs)` where `budget = max(1, round(K * newest_rows))`
    samples and `n_epochs = ceil(budget / epoch_size)` epochs of
    `epoch_size` samples each, the last one truncated to what is left of the
    budget (a fractional epoch). `n_epochs` is what the cosine schedule must
    span, the truncated epoch included.
    """
    if not (math.isfinite(samples_per_new_row) and samples_per_new_row > 0.0):
        raise ValueError(
            f"--samples-per-new-row must be finite and > 0, got {samples_per_new_row}"
        )
    if epoch_size <= 0:
        raise ValueError("--samples-per-new-row needs a training split with at least one row")
    budget = max(1, int(round(samples_per_new_row * newest_rows)))
    return budget, -(-budget // epoch_size)


def train(args: argparse.Namespace) -> None:
    run_start = time.time()
    start_time_iso = datetime.now().astimezone().isoformat()

    if not 0.0 <= args.value_mix <= 1.0:
        raise ValueError(f"value_mix must be in [0, 1], got {args.value_mix}")
    if args.window_max_records is not None and args.window_max_records <= 0:
        raise ValueError(f"--window-max-records must be > 0, got {args.window_max_records}")
    # EMA is always on (roadmap 3.7, measured +14.5 [+3.6, +25.4] Elo over the
    # raw weights at nodes=1000, 600 pairs,
    # experiments/results/2026-09-27-ema-vs-raw-n1000.json): `--ema-decay` is
    # a hyperparameter, not an on/off switch, so there is no "EMA off" path
    # left to fall back to (ADR 0021 D7).
    ema_decay = args.ema_decay
    if not 0.0 < ema_decay < 1.0:
        raise ValueError(f"--ema-decay must be in (0, 1), got {ema_decay}")

    margin_scale = float(args.margin_scale)
    if not (math.isfinite(margin_scale) and margin_scale > 0.0):
        raise ValueError(f"--margin-scale must be finite and > 0, got {args.margin_scale}")

    if args.late_ply < 0:
        raise ValueError(f"--late-ply must be >= 0, got {args.late_ply}")
    if not 0.0 < args.late_keep <= 1.0:
        raise ValueError(f"--late-keep must be in (0, 1], got {args.late_keep}")

    torch.manual_seed(args.seed)

    device, cpu_fallback = resolve_device(args.device)
    print(f"dispositivo: {device}" + (" (fallback desde CUDA no disponible)" if cpu_fallback else ""))
    gpu_name = torch.cuda.get_device_name(device) if device.type == "cuda" else None

    # Header-only metadata (cheap, 29 bytes/file) for the round's provenance
    # record, same as before this rewrite.
    headers = [read_tksp_header(p) for p in args.dataset]

    # Disk-backed window (roadmap 3.4): `TkspWindow` opens each file with
    # `numpy.memmap` (`tkformats.selfplay_dataset.open_tksp_memmap`) and
    # decides the per-file train/validation split point from a cheap
    # `game_id`-only read -- none of the window's records are decoded here.
    # This is what lifts the old ~2-file cap (a two-generation window was
    # ~4.5 GB decoded, and the reference machine only had ~7 GB free): a
    # window of any size can be opened, because opening one no longer means
    # decoding it. `verify_checksum=True`: unlike a screening `open_tksp_memmap`
    # call that reopens the same window every batch, a training round opens
    # each file exactly once for its whole run, so paying the CRC-32 streamed
    # once per file per round (`_stream_crc32`, chunked, never the whole body
    # in memory at once) is cheap next to the training that follows it, and
    # catches a corrupt or truncated window file before any epoch runs on it.
    #
    # The network's input width is the window's (roadmap 3.8): 237 (NNUE
    # encoding) or 407 (`az` encoding), whatever the files share. A window
    # mixing widths is a `TkspError` -- the two encodings are unrelated
    # column-wise, so there is nothing to slice or pad.
    window = TkspWindow(args.dataset, val_fraction=args.val_fraction, verify_checksum=True)
    input_len = window.input_len

    # `--value-mix > 0` mixes `root_value` into the value target
    # (`per_row_losses`), and `root_value` only exists for real in a format
    # version 2 `.tksp` file -- a version 1 file fills it with the `0.0`
    # filler (`tkformats.selfplay_dataset.TkspData`'s docstring), which is
    # not a real search value and must never be silently mixed in with a
    # non-zero weight. `TkspMemmap.has_game_id` is `False` exactly on a
    # version 1 file (both `game_id` and `root_value` are format version 2
    # additions filled the same way), so it doubles as the check here
    # instead of adding a second, redundant flag.
    if args.value_mix > 0.0:
        v1_paths = [
            str(path)
            for path, mm in zip(args.dataset, window.memmaps)
            if not mm.has_game_id
        ]
        if v1_paths:
            raise TkspError(
                f"--value-mix {args.value_mix} > 0 mixes root_value into the value "
                "target, but the following .tksp file(s) are format version 1 (no "
                f"real root_value, only the 0.0 filler): {', '.join(v1_paths)}. "
                "Regenerate them with a current tk-selfplay (format version 2), or "
                "train with --value-mix 0.0 (the default)."
            )

    ruleset_tag = window.ruleset_tag
    total_stones = float(window.total_stones)
    print(
        f"dataset: {len(args.dataset)} fichero(s), {window.record_count} registros, "
        f"ruleset_tag={ruleset_tag}, total_stones={total_stones}"
    )

    # A representative split just for the sizes reported below and for
    # `metadata.split` at the end -- `len()` does not depend on which seed
    # drew the subsample, only on `window_max_records` vs. what is
    # available, so this one does not need to be the same object each
    # epoch actually trains on.
    train_split = window.train_split(
        max_records=args.window_max_records, seed=args.seed,
        late_ply=args.late_ply, late_keep=args.late_keep,
    )
    val_split = window.val_split()
    if len(train_split) == 0:
        raise ValueError(
            "the training split is empty after --late-ply "
            f"{args.late_ply} / --late-keep {args.late_keep} / --window-max-records "
            f"{args.window_max_records} (window has {window.n_train()} training records)"
        )

    # Replay ratio (roadmap 3.16): `--samples-per-new-row K` replaces
    # `--epochs`. The budget is K samples per record of the newest dataset (the
    # last `--dataset` path); epochs run until it is spent, the last one cut
    # short, and the cosine schedule below spans that epoch count. An epoch's
    # size is what `train_split` yields after 3.15's subsampling; that size is
    # the same every epoch (the draws keep exact counts), so the representative
    # split above gives it.
    replay: dict | None = None
    if args.samples_per_new_row is not None:
        if args.epochs is not None:
            raise ValueError(
                "--epochs and --samples-per-new-row are mutually exclusive: the replay "
                "ratio sets the number of epochs itself"
            )
        newest_rows = window.memmaps[-1].record_count
        sample_budget, n_epochs = plan_replay_budget(
            float(args.samples_per_new_row), newest_rows, len(train_split)
        )
        replay = {
            "samples_per_new_row": float(args.samples_per_new_row),
            "newest_dataset": str(args.dataset[-1]),
            "newest_rows": newest_rows,
            "epoch_size": len(train_split),
            "budget": sample_budget,
            "epochs_planned": n_epochs,
        }
        print(
            f"presupuesto de repetición: {args.samples_per_new_row} muestras por registro "
            f"nuevo x {newest_rows} = {sample_budget} muestras = {n_epochs} épocas de "
            f"{len(train_split)} (la última truncada a "
            f"{sample_budget - (n_epochs - 1) * len(train_split)})"
        )
    else:
        if args.epochs is None or args.epochs < 1:
            raise ValueError(f"--epochs must be >= 1, got {args.epochs}")
        sample_budget, n_epochs = None, args.epochs

    print(
        f"split: {len(train_split)} entrenamiento, {len(val_split)} validación "
        "(corte contiguo por fichero, ventana en disco vía numpy.memmap)"
        + (
            f" -- entrenamiento submuestreado a {args.window_max_records} de "
            f"{window.n_train()} disponibles, redibujado cada época"
            if args.window_max_records is not None and args.window_max_records < window.n_train()
            else ""
        )
        + (
            f" -- fases: se conservan todos los registros con ply < {args.late_ply} y una "
            f"fracción {args.late_keep} de los demás, redibujada cada época (roadmap 3.15)"
            if args.late_keep < 1.0
            else ""
        )
    )

    def epoch_train_split(epoch: int) -> TkspSplit:
        # A fresh `TkspSplit` every epoch, not the `train_split` above
        # reused: with `--window-max-records`, `window.train_split(...)`
        # is what redraws the subsampled subset (`TkspSplit.__init__`'s
        # `rng.choice`), so reusing one `TkspSplit` object across epochs
        # would train on the exact same subset every time. The shuffle
        # order also varies by epoch (still deterministic given `--seed`),
        # via the same per-epoch seed -- `TkspSplit.iter_batches` itself is
        # stateless across calls, unlike the old `torch.randperm`-based
        # loop, which advanced PyTorch's global RNG from one epoch to the
        # next.
        return window.train_split(
            max_records=args.window_max_records, seed=_epoch_seed(args.seed, epoch),
            late_ply=args.late_ply, late_keep=args.late_keep,
        )

    def val_loader() -> Iterator[
        tuple[torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor]
    ]:
        return val_split.iter_batches(args.batch_size, shuffle=False)

    # `--init` (roadmap 3.4, warm start): load an existing `.safetensors`
    # checkpoint's weights instead of PolicyValueMarginNet's fresh random
    # initialisation, and continue training from them. Only the weights
    # carry over -- the optimizer below is always created fresh (AdamW's
    # momentum/variance state from a previous round is not saved anywhere,
    # and warm-starting it would need re-deriving from that round's own
    # gradient history, which this phase does not attempt); see
    # `python/az/USAGE.md` for recommended hyperparameters when warm
    # starting (fewer epochs, lower LR).
    if args.init is not None:
        state_dict = load_file(args.init)
        try:
            inferred_hidden, inferred_res_blocks, inferred_input_len = (
                infer_architecture_from_state_dict(state_dict)
            )
        except (KeyError, ValueError) as exc:
            raise TkspError(f"--init {args.init}: {exc}") from exc
        # A checkpoint only warm-starts a window of its own input width: the
        # 237 and 407 encodings are unrelated column-wise, so there is no
        # sound way to carry the first layer over.
        if inferred_input_len != input_len:
            raise ValueError(
                f"--init {args.init} carries a {inferred_input_len}-wide network, but the "
                f"dataset window is {input_len}-wide -- warm start needs the same input "
                "width (train from scratch on this window, or pass a checkpoint of "
                f"width {input_len})"
            )
        # `--hidden` defaults to `None` (not `HIDDEN`) precisely so this
        # check can tell "the user did not pass --hidden at all" (use the
        # checkpoint's own widths, no complaint) apart from "the user passed
        # --hidden explicitly, and it happens to disagree with the
        # checkpoint" (fail loud and clear) -- with a `HIDDEN` default there
        # would be no way to tell those two cases apart, and the common case
        # (warm start, no --hidden given) would demand redundantly typing
        # out the checkpoint's own architecture just to avoid a spurious
        # mismatch error. `--res-blocks` mirrors the same convention (roadmap
        # 3.6).
        if args.hidden is not None and tuple(args.hidden) != inferred_hidden:
            raise ValueError(
                f"--init {args.init} carries a network with hidden={list(inferred_hidden)}, "
                f"but --hidden={args.hidden} was requested -- these must match to warm-start "
                "from this checkpoint (pass --hidden matching the file, or omit --hidden "
                "entirely to use the checkpoint's own widths)"
            )
        hidden = inferred_hidden
        if args.res_blocks is not None and args.res_blocks < inferred_res_blocks:
            raise ValueError(
                f"--init {args.init} carries a network with res_blocks={inferred_res_blocks}, "
                f"but --res-blocks={args.res_blocks} was requested -- growing blocks needs "
                f"--res-blocks >= {inferred_res_blocks} (pass --res-blocks matching the file, "
                "omit --res-blocks entirely to use the checkpoint's own value, or a larger "
                "value to grow new blocks onto it)"
            )
        res_blocks = args.res_blocks if args.res_blocks is not None else inferred_res_blocks
        model = PolicyValueMarginNet(
            hidden=hidden, res_blocks=res_blocks, input_len=input_len
        ).to(device)
        load_state_dict_with_growth(model, state_dict, inferred_res_blocks, res_blocks, args.init)
        # The file carries the margin head in stones; training runs in units
        # of `margin_scale` stones (roadmap 3.14), the inverse of the export.
        scale_margin_head(model, 1.0 / margin_scale)
        init_sha256 = _sha256_file(args.init)
        print(
            f"pesos iniciales cargados de {args.init} (warm start, hidden={list(hidden)}, "
            f"res_blocks={res_blocks}, sha256={init_sha256})"
        )
    else:
        init_sha256 = None
        hidden = tuple(args.hidden) if args.hidden is not None else HIDDEN
        res_blocks = args.res_blocks if args.res_blocks is not None else 0
        model = PolicyValueMarginNet(
            hidden=hidden, res_blocks=res_blocks, input_len=input_len
        ).to(device)
    optimizer = torch.optim.AdamW(model.parameters(), lr=args.lr, weight_decay=args.weight_decay)

    # EMA of the weights and buffers, always on (roadmap 3.7, +14.5 Elo over
    # the raw weights at nodes=1000, see `--ema-decay`'s help text), updated
    # after every optimizer step below. `AveragedModel` deepcopies `model`
    # right here, so with `--init` this starts as the same warm-started
    # weights `model` just loaded -- both copies are initialised from the
    # checkpoint. `use_buffers=True` averages buffers too, not just
    # parameters (this net has none today, but the flag is correct either
    # way). `get_ema_multi_avg_fn`'s first update (`n_averaged == 0`) copies
    # `model`'s parameters exactly rather than blending them, so the EMA's
    # value at step 0 is `model`'s own value at step 0.
    ema_model = AveragedModel(model, multi_avg_fn=get_ema_multi_avg_fn(ema_decay), use_buffers=True)

    # 'constant' (the default) keeps every epoch at --lr, unchanged from
    # before this flag existed. 'cosine' anneals it to ~0 over the epochs
    # that will run (--epochs, or the replay budget's epoch count); scheduler.step() runs once per epoch, after that epoch's
    # validation (see the call site below), so the "lr" recorded for an
    # epoch is always the rate that epoch actually trained with.
    scheduler = None
    if args.lr_schedule == "cosine":
        scheduler = torch.optim.lr_scheduler.CosineAnnealingLR(optimizer, T_max=n_epochs)

    # `best_selection_loss` is whichever metric decides "improvement": the
    # EMA's own val_loss (roadmap 3.7): best-epoch selection and early
    # stopping are decided on the EMA, not on the raw weights. `best_val_loss`
    # and `best_ema_val_loss` are always the raw/EMA figures actually
    # observed at that selected epoch, kept separate so `best_epoch` in the
    # JSON never conflates the two.
    # (Roadmap 3.14: which quantity "selection loss" is, is `--select-on`.)
    best_selection_loss = float("inf")
    best_val_loss = float("inf")
    best_ema_val_loss = float("inf")
    best_state_dict = None
    best_ema_state_dict = None
    best_epoch_number: int | None = None
    epochs_without_improvement = 0
    epoch_records: list[dict] = []

    samples_seen = 0
    for epoch in range(1, n_epochs + 1):
        model.train()
        t0 = time.time()
        train_acc = LossAccumulator()
        epoch_samples = 0
        # Captured before this epoch's optimizer.step() calls and before any
        # scheduler.step(), so this is the rate actually used to train this
        # epoch, not the one that will apply to the next one.
        epoch_lr = optimizer.param_groups[0]["lr"]

        epoch_split = epoch_train_split(epoch)
        epoch_seed = _epoch_seed(args.seed, epoch)
        for (
            inputs, target_policy, target_result, target_margin, _ply, target_root_value
        ) in epoch_split.iter_batches(args.batch_size, shuffle=True, seed=epoch_seed):
            if sample_budget is not None:
                # Last epoch of a replay budget: cut the batch that crosses it.
                left = sample_budget - samples_seen
                if inputs.shape[0] > left:
                    inputs, target_policy, target_result, target_margin = (
                        t[:left] for t in (inputs, target_policy, target_result, target_margin)
                    )
                    target_root_value = target_root_value[:left]
            epoch_samples += int(inputs.shape[0])
            samples_seen += int(inputs.shape[0])
            inputs = inputs.to(device)
            target_policy = target_policy.to(device)
            target_result = target_result.to(device)
            target_margin = target_margin.to(device)
            target_root_value = target_root_value.to(device)

            optimizer.zero_grad()
            policy_logits, value, margin = model(inputs)
            stats = row_stats(
                policy_logits, value, margin, target_policy, target_result, target_margin,
                target_root_value, total_stones, args.w_result, args.value_mix,
                args.w_policy, args.w_value, args.w_margin,
                margin_scale, args.margin_huber,
                legal_pit_mask(inputs) if args.mask_illegal_policy else None,
            )
            loss = stats["row_loss"].mean()
            loss.backward()
            optimizer.step()
            ema_model.update_parameters(model)

            train_acc.add(stats)
            if sample_budget is not None and samples_seen >= sample_budget:
                break

        train_summary = train_acc.summary(with_metrics=False)
        train_loss = train_summary["loss"]
        val_stats = evaluate(
            model, val_loader(), device, total_stones,
            args.w_policy, args.w_value, args.w_margin, args.w_result, args.value_mix,
            margin_scale, args.margin_huber, args.mask_illegal_policy,
        )
        val_loss = val_stats["total"]["loss"]

        val_ema_stats = evaluate(
            ema_model, val_loader(), device, total_stones,
            args.w_policy, args.w_value, args.w_margin, args.w_result, args.value_mix,
            margin_scale, args.margin_huber, args.mask_illegal_policy,
        )
        val_ema_loss = val_ema_stats["total"]["loss"]

        dt = time.time() - t0

        print(
            f"época {epoch:3d}/{n_epochs}  train_loss={train_loss:.4f}  "
            f"val_loss={val_loss:.4f}  ({dt:.1f}s)"
        )
        val_total = val_stats["total"]
        print(
            f"    cabezas (val): policy={val_total['policy_loss']:.4f}  "
            f"value={val_total['value_loss']:.4f}  margin={val_total['margin_loss']:.4f}"
        )
        print(
            f"    métricas (val): policy_top1={val_total['policy_top1_acc']:.3f}  "
            f"value_mae={val_total['value_mae']:.4f}  "
            f"margin_mae={val_total['margin_mae_stones']:.2f} piedras"
        )
        for label, bin_summary in val_stats["bins"].items():
            n = bin_summary["n"]
            bin_str = f"{bin_summary['loss']:.4f}" if n > 0 else "sin datos"
            print(f"    {label}: n={n}  val_loss={bin_str}")

        val_ema_total = val_ema_stats["total"]
        print(f"    val_loss (ema, decay={ema_decay})={val_ema_loss:.4f}")
        for label, share_total in (("val", val_total), ("val ema", val_ema_total)):
            print(
                f"    reparto ({label}): policy={share_total['policy_share']:.3f}  "
                f"value={share_total['value_share']:.3f}  "
                f"margin={share_total['margin_share']:.3f}  "
                f"entropía objetivo política={share_total['policy_target_entropy']:.3f} nats"
            )
        print(
            f"    selección ({args.select_on}, ema)="
            f"{selection_value(val_ema_stats['total'], args.select_on, args.w_policy, args.w_value):.4f}"
        )
        print(
            f"    cabezas (val ema): policy={val_ema_total['policy_loss']:.4f}  "
            f"value={val_ema_total['value_loss']:.4f}  margin={val_ema_total['margin_loss']:.4f}"
        )
        print(
            f"    métricas (val ema): policy_top1={val_ema_total['policy_top1_acc']:.3f}  "
            f"value_mae={val_ema_total['value_mae']:.4f}  "
            f"margin_mae={val_ema_total['margin_mae_stones']:.2f} piedras"
        )

        epoch_records.append(
            {
                "epoch": epoch,
                "duration_seconds": dt,
                "lr": epoch_lr,
                # Rows this epoch trained on; `early`/`late` (ply below / at
                # or above --late-ply) are only counted with --late-keep < 1
                # (roadmap 3.15), `None` otherwise.
                "train_records": {
                    "total": len(epoch_split),
                    "samples_trained": epoch_samples,
                    "early": epoch_split.n_early,
                    "late": epoch_split.n_late,
                },
                "train": {
                    "loss": train_summary["loss"],
                    "policy_loss": train_summary["policy_loss"],
                    "value_loss": train_summary["value_loss"],
                    "margin_loss": train_summary["margin_loss"],
                    # Only with --mask-illegal-policy (roadmap 3.18); should be 0.
                    **(
                        {"policy_target_mass_on_illegal":
                            train_summary["policy_target_mass_on_illegal"]}
                        if args.mask_illegal_policy
                        else {}
                    ),
                },
                "val": val_stats,
                "val_ema": val_ema_stats,
            }
        )

        # Best-epoch selection and early stopping are decided on the EMA's
        # validation loss (roadmap 3.7), not the raw one.
        selection_loss = selection_value(
            val_ema_stats["total"], args.select_on, args.w_policy, args.w_value
        )
        if selection_loss < best_selection_loss:
            best_selection_loss = selection_loss
            best_val_loss = val_loss
            best_ema_val_loss = val_ema_loss
            best_state_dict = copy.deepcopy(model.state_dict())
            best_ema_state_dict = copy.deepcopy(ema_model.module.state_dict())
            best_epoch_number = epoch
            epochs_without_improvement = 0
        else:
            epochs_without_improvement += 1
            if epochs_without_improvement >= args.patience:
                print(
                    f"parada anticipada: sin mejora en {args.patience} épocas "
                    f"(mejor {args.select_on} (ema)={best_selection_loss:.4f})"
                )
                break

        if scheduler is not None:
            scheduler.step()

    assert best_state_dict is not None, "al menos una época debe haberse completado"
    assert best_epoch_number is not None, "al menos una época debe haberse completado"

    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)

    assert best_ema_state_dict is not None, "al menos una época debe haberse completado"

    config = {
        "ruleset_tag": int(ruleset_tag),
        "input_len": input_len,
        "hidden": list(hidden),
        "res_blocks": res_blocks,
        "margin_scale": margin_scale,
        "best_val_loss": best_val_loss,
        "best_ema_val_loss": best_ema_val_loss,
    }
    checkpoint_path = out_path.with_suffix(".pt")
    torch.save({"state_dict": best_state_dict, "config": config}, checkpoint_path)
    print(f"escrito {checkpoint_path} (mejor val_loss={best_val_loss:.4f}, raw)")

    # <out>.safetensors always carries the EMA weights (roadmap 3.7), so every
    # downstream consumer (campaign script, arena, --init) picks up the EMA
    # net with no change on its side. The raw weights stay only in
    # <out>.pt -- enough for diagnostics, so there is no separate
    # <out>.raw.safetensors export.
    safetensors_path = out_path.with_suffix(".safetensors")
    export_state_dict(
        best_ema_state_dict, hidden, safetensors_path, res_blocks=res_blocks,
        margin_scale=margin_scale,
    )
    print(f"escrito {safetensors_path} (media móvil exponencial, decay={ema_decay})")

    stats_path = Path(args.stats) if args.stats else out_path.with_suffix(".train.json")
    stats_path.parent.mkdir(parents=True, exist_ok=True)

    git_commit = _git_commit()
    metadata: dict = {
        "start_time": start_time_iso,
        "duration_seconds": time.time() - run_start,
        "args": vars(args),
        "device": device.type,
        "cuda_fallback": cpu_fallback,
        "gpu_name": gpu_name,
        "dataset": {
            "files": [
                {
                    "path": str(path),
                    "record_count": header.record_count,
                    "checksum": header.checksum,
                }
                for path, header in zip(args.dataset, headers)
            ],
            "record_count": sum(header.record_count for header in headers),
            "ruleset_tag": headers[0].ruleset_tag,
            "ruleset_name": headers[0].ruleset_name,
            "input_len": headers[0].input_len,
            "policy_len": headers[0].policy_len,
        },
        "split": {
            "n_train": len(train_split),
            "n_val": len(val_split),
            "n_train_available": window.n_train(),
            "window_max_records": args.window_max_records,
            "late_ply": args.late_ply,
            "late_keep": args.late_keep,
            "val_fraction": args.val_fraction,
            "seed": args.seed,
        },
        "model": {
            "hidden": list(hidden),
            "res_blocks": res_blocks,
            "input_len": input_len,
            "policy_len": POLICY_LEN,
            "num_parameters": sum(p.numel() for p in model.parameters()),
        },
        # `--samples-per-new-row` (roadmap 3.16): `null` without it.
        "replay": (
            {**replay, "samples_seen": samples_seen, "epochs_run": len(epoch_records)}
            if replay is not None
            else None
        ),
        "init": (
            {"path": str(args.init), "sha256": init_sha256} if args.init is not None else None
        ),
    }
    if git_commit is not None:
        metadata["git_commit"] = git_commit

    best_epoch = {
        "epoch": best_epoch_number,
        "val_loss": best_val_loss,
        "ema_val_loss": best_ema_val_loss,
        "select_on": args.select_on,
        "selection_loss": best_selection_loss,
    }

    outputs = {
        "checkpoint": str(checkpoint_path),
        "safetensors": str(safetensors_path),
        "stats": str(stats_path),
    }

    stats = {
        "metadata": metadata,
        "epochs": epoch_records,
        "best_epoch": best_epoch,
        "outputs": outputs,
    }
    stats_path.write_text(json.dumps(stats, indent=2), encoding="utf-8")
    print(f"escrito {stats_path}")


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--dataset",
        required=True,
        nargs="+",
        help=(
            "Ruta a uno o varios ficheros .tksp de autojuego. Pasar varios forma una "
            "ventana de repetición (replay buffer) de varias generaciones de "
            "autojuego, respaldada en disco vía numpy.memmap (dataset.TkspWindow, "
            "roadmap 3.4): ningún fichero se decodifica entero en RAM, y cada uno "
            "aporta su propio corte de validación antes de concatenar -- ver "
            "dataset.py. Todos deben compartir ruleset_tag."
        ),
    )
    parser.add_argument("--out", required=True, help="Prefijo de salida (sin extensión)")
    parser.add_argument(
        "--stats",
        default=None,
        help=(
            "Ruta del JSON de estadísticas estructuradas de la ronda (metadatos, "
            "serie por época, métricas interpretables de validación). Por defecto "
            "<out>.train.json."
        ),
    )
    parser.add_argument("--val-fraction", type=float, default=0.1)
    parser.add_argument(
        "--epochs",
        type=int,
        default=None,
        help=(
            "Número de épocas (por defecto 16). Excluyente con --samples-per-new-row, "
            "que fija las épocas a partir de su presupuesto de muestras."
        ),
    )
    parser.add_argument("--batch-size", type=int, default=1024)
    parser.add_argument("--lr", type=float, default=1e-3)
    parser.add_argument("--patience", type=int, default=5)
    parser.add_argument(
        "--hidden",
        type=int,
        nargs="+",
        default=None,
        help=(
            "Anchos de las capas ocultas del tronco, en orden. Por defecto `None`, "
            "no una lista fija: sin --init, `None` se resuelve a HIDDEN (256 256, "
            "ver model.py sobre por qué el valor por defecto es pequeño -- el "
            "criterio de aceptación de esta fase se mide a igualdad de tiempo real, "
            "con el coste de inferencia incluido); con --init, `None` usa los anchos "
            "que el propio fichero declara (infer_architecture_from_state_dict) en vez de "
            "obligar a repetirlos a mano. Si se pasa explícitamente junto con --init "
            "y no coincide con lo que el fichero declara, train() falla alto y claro."
        ),
    )
    parser.add_argument(
        "--res-blocks",
        type=int,
        default=None,
        help=(
            "Número de bloques residuales (roadmap 3.6, model.ResidualBlock) tras el "
            "tronco MLP, operando sobre el ancho de su última capa oculta. Por defecto "
            "`None`, no una cifra fija: sin --init, `None` se resuelve a 0 (comportamiento "
            "idéntico al de antes de que esta característica existiera: ningún tensor "
            "'res.*' en el checkpoint); con --init, `None` usa el número de bloques que el "
            "propio fichero declara (infer_architecture_from_state_dict) en vez de obligar "
            "a repetirlo a mano. Con --init, un valor mayor que el del checkpoint hace crecer "
            "bloques nuevos sobre la red ya entrenada (fc2 se inicializa a cero, misma salida "
            "en el primer paso); un valor menor que el del checkpoint, o distinto de --hidden, "
            "falla alto y claro."
        ),
    )
    parser.add_argument("--w-policy", type=float, default=1.0, help="Peso de la pérdida de política")
    parser.add_argument("--w-value", type=float, default=1.0, help="Peso de la pérdida de valor")
    parser.add_argument(
        "--w-margin",
        type=float,
        default=0.01,
        help=(
            "Peso de la pérdida de margen (señal auxiliar, D6: densifica el gradiente, "
            "no la consume el árbol). Menor que política/valor por defecto para que no "
            "domine el entrenamiento de las dos cabezas que sí usa la búsqueda -- valor "
            "adoptado tras medirlo con un experimento factorial de tres celdas, 24 pares "
            "a movetime=100 contra la red de control (+221,1 Elo [+124,6, +364,1] frente "
            "al reparto de partida, `experiments/az-training.md` ronda 3; no un SPRT)."
        ),
    )
    parser.add_argument(
        "--margin-scale",
        type=float,
        default=1.0,
        help=(
            "Roadmap 3.14 (interruptor de medición): la cabeza de margen se entrena "
            "contra margen / S, es decir predice en unidades de S piedras. Por defecto "
            "1.0 (piedras, como siempre). La exportación multiplica de vuelta el peso "
            "y el sesgo de la cabeza por S: el .safetensors sigue hablando en piedras. "
            "Con --init, la cabeza se divide por S al cargar."
        ),
    )
    parser.add_argument(
        "--margin-huber",
        action="store_true",
        help=(
            "Roadmap 3.14 (interruptor de medición): pérdida de Huber (delta 1.0, en "
            "las unidades escaladas por --margin-scale) en vez de MSE para el margen."
        ),
    )
    parser.add_argument(
        "--select-on",
        choices=SELECT_ON_CHOICES,
        default="total",
        help=(
            "Roadmap 3.14 (interruptor de medición): qué cantidad de validación (EMA) "
            "elige la mejor época y gobierna la parada anticipada. 'total' (por defecto): "
            "la pérdida ponderada completa; 'policy-value': w_policy*policy + "
            "w_value*value, sin el margen."
        ),
    )
    parser.add_argument(
        "--mask-illegal-policy",
        action="store_true",
        help=(
            "Roadmap 3.18 (interruptor de medición): la entropía cruzada de la política "
            "se calcula solo sobre los hoyos legales (los logits ilegales pasan a -inf "
            "antes del log-softmax; la máscara sale de la propia entrada, "
            "model.legal_pit_mask, para anchos 237 y 407); el top-1 de validación "
            "también se puntúa solo entre legales. Por defecto desactivado: la fórmula "
            "de siempre. Las filas cuyo objetivo tenga masa en un hoyo ilegal (no "
            "debería haber ninguna) se cuentan en policy_target_mass_on_illegal del "
            "<out>.train.json, no abortan."
        ),
    )
    parser.add_argument(
        "--w-result",
        type=float,
        default=1.0,
        help=(
            "Mezcla del resultado puro {-1,0,1} en el objetivo de valor: "
            "objetivo = (1 - w) * margen_normalizado + w * result. Por defecto 1.0 "
            "(objetivo puramente derivado del resultado de la partida, no del margen "
            "normalizado). La Fase 4 aprendió por las malas que este peso importa mucho "
            "(ADR 0015 addendum 'Paso 7': dos redes de NNUE perdieron contra ab-classic "
            "por tenerlo mal); esta fase lo midió con un experimento factorial de tres "
            "celdas, 24 pares a movetime=100 contra la red de control (no un SPRT), y "
            "adoptó este valor junto con `--w-margin 0.01` "
            "(+221,1 Elo [+124,6, +364,1] frente al reparto anterior, "
            "`experiments/az-training.md` ronda 3): la red campeona `az-gen7` se "
            "entrenó con estos valores."
        ),
    )
    parser.add_argument(
        "--value-mix",
        type=float,
        default=0.0,
        help=(
            "Mezcla del valor de raiz de la busqueda (root_value, .tksp v2) en el "
            "objetivo de la cabeza de valor: value_target = (1 - value_mix) * z + "
            "value_mix * root_value, donde z es el objetivo de siempre (la mezcla de "
            "--w-result). Por defecto 0.0: comportamiento identico bit a bit al de "
            "antes de que esta bandera existiera. Un dataset .tksp version 1 (sin "
            "root_value real, solo el relleno 0.0) con --value-mix > 0 hace que train() "
            "falle alto y claro en vez de mezclar ese relleno en silencio (roadmap 3.1)."
        ),
    )
    parser.add_argument(
        "--weight-decay",
        type=float,
        default=0.01,
        help=(
            "Weight decay (L2 desacoplado) de torch.optim.AdamW. El valor por defecto "
            "es el mismo que AdamW ya aplicaba en silencio antes de que esta bandera "
            "existiera (la llamada no pasaba weight_decay explícitamente, así que caía "
            "en el 0.01 por defecto de PyTorch): este cambio solo lo hace visible y "
            "barrible por línea de comandos, no altera el comportamiento de hoy."
        ),
    )
    parser.add_argument(
        "--lr-schedule",
        choices=["constant", "cosine"],
        default="constant",
        help=(
            "'constant' (por defecto) mantiene --lr fijo durante todo el entrenamiento, "
            "comportamiento idéntico al de antes de que esta bandera existiera. "
            "'cosine' usa torch.optim.lr_scheduler.CosineAnnealingLR(T_max=--epochs), "
            "con un scheduler.step() por época tras la validación de esa época."
        ),
    )
    parser.add_argument(
        "--ema-decay",
        type=float,
        default=0.9995,
        help=(
            "Decay (0, 1) exclusivo de la media móvil exponencial (EMA) de los "
            "pesos y buffers del modelo, actualizada tras cada paso del optimizador "
            "(roadmap 3.7 -- torch.optim.swa_utils.AveragedModel con "
            "get_ema_multi_avg_fn). Siempre activa (no es un interruptor, es un "
            "hiperparámetro): +14.5 [+3.6, +25.4] Elo de la EMA sobre los pesos "
            "crudos de la misma ronda, medido a nodes=1000 con 600 pares "
            "(`experiments/results/2026-09-27-ema-vs-raw-n1000.json`, arranque en "
            "caliente de una generación desde v35a-gen65 sobre su ventana de 4 "
            "generaciones, 6 épocas, decay 0.9995 -- el valor por defecto de esta "
            "bandera). La validación de cada época se calcula tanto con los pesos "
            "crudos como con la EMA (ambas se registran en <out>.train.json y en "
            "la consola), la selección de mejor época y la parada anticipada usan "
            "el val_loss de la EMA, y <out>.safetensors lleva los pesos EMA (lo "
            "que consume cualquier az:net=<out>.safetensors sin cambios); los "
            "pesos crudos siguen siendo los que lleva <out>.pt, como siempre "
            "-- suficiente para diagnóstico, así que no hay un "
            "<out>.raw.safetensors aparte. --init arranca ambas copias (cruda y "
            "EMA) desde el mismo checkpoint."
        ),
    )
    parser.add_argument(
        "--init",
        default=None,
        help=(
            "Ruta a un .safetensors existente (p. ej. un campeón previo) para "
            "arrancar en caliente (roadmap 3.4): carga sus pesos en vez de la "
            "inicialización aleatoria de PolicyValueMarginNet y continúa entrenando "
            "desde ahí. El estado del optimizador (momentos de AdamW) nunca se "
            "conserva entre rondas: cada ronda crea un optimizador nuevo, "
            "arranque en caliente o no. Los anchos ocultos se infieren de las "
            "formas de los tensores del fichero (infer_architecture_from_state_dict); si "
            "--hidden también se pasa explícitamente y no coincide con lo inferido, "
            "train() falla alto y claro en vez de intentar encajar pesos "
            "incompatibles. Ver python/az/USAGE.md para valores recomendados de "
            "--epochs/--lr con arranque en caliente (a medir, no un valor fijado a "
            "ciegas)."
        ),
    )
    parser.add_argument(
        "--window-max-records",
        type=int,
        default=None,
        help=(
            "Debe ser > 0. Si se da y es menor que el total de registros de "
            "entrenamiento disponibles en la ventana, submuestrea uniformemente "
            "hasta ese número en vez de entrenar sobre la ventana entera "
            "(roadmap 3.4) -- pensado para una ventana de varias generaciones "
            "demasiado grande para que una época entera sobre ella sea asequible. "
            "El subconjunto se redibuja en cada época (semilla derivada de --seed "
            "y del número de época, ver _epoch_seed), no el mismo subconjunto fijo "
            "durante toda la corrida. La validación nunca se submuestrea con este "
            "mando: sigue siendo la ventana de validación completa (ver "
            "dataset.TkspWindow.train_split)."
        ),
    )
    parser.add_argument(
        "--samples-per-new-row",
        type=float,
        default=None,
        help=(
            "Roadmap 3.16 (interruptor de medición, razón de repetición): float > 0. "
            "Por defecto sin fijar: --epochs épocas completas, como siempre. Si se da, "
            "el presupuesto de la generación es K x registros del dataset más reciente "
            "(la última ruta de --dataset) muestras de entrenamiento, ya con el "
            "submuestreo de --late-keep/--window-max-records aplicado a lo que rinde "
            "una época; se entrena por épocas hasta gastarlo, la última truncada, y el "
            "calendario 'cosine' abarca ese número de épocas (la truncada incluida). "
            "Excluyente con --epochs (error si se dan ambas). El presupuesto, las "
            "muestras vistas y las épocas ejecutadas van a <out>.train.json "
            "(metadata.replay)."
        ),
    )
    parser.add_argument(
        "--late-ply",
        type=int,
        default=30,
        help=(
            "Roadmap 3.15 (interruptor de medición, equilibrio de fases): los registros "
            "con ply < N son la parte 'temprana' del entrenamiento y se conservan "
            "siempre; los de ply >= N son la 'tardía' y --late-keep decide cuántos. "
            "Por defecto 30 (el corte medio juego/final de PLY_BINS), sin efecto con "
            "--late-keep 1.0."
        ),
    )
    parser.add_argument(
        "--late-keep",
        type=float,
        default=1.0,
        help=(
            "Roadmap 3.15 (interruptor de medición): fracción P en (0, 1] de los "
            "registros de entrenamiento con ply >= --late-ply que se conserva en cada "
            "época (todos los de ply menor se conservan), redibujada por época desde la "
            "semilla de la época (determinista para un --seed dado). Por defecto 1.0: "
            "sin submuestreo, bit a bit lo de siempre. La validación nunca se "
            "submuestrea. Se aplica antes de --window-max-records. Los recuentos "
            "conservados por época van a <out>.train.json (train_records)."
        ),
    )
    parser.add_argument("--seed", type=int, default=0)
    parser.add_argument(
        "--device",
        choices=["auto", "cpu", "cuda"],
        default="auto",
        help=(
            "'auto' (por defecto) prefiere GPU pero avisa fuerte y sigue en CPU si no "
            "hay CUDA -- distinto de python/nnue, ver resolve_device. 'cuda' exige GPU "
            "y para con error si no hay. 'cpu' fuerza CPU explícitamente."
        ),
    )
    args = parser.parse_args()
    if not 0.0 <= args.value_mix <= 1.0:
        parser.error(f"--value-mix must be in [0, 1], got {args.value_mix}")
    if args.window_max_records is not None and args.window_max_records <= 0:
        parser.error(f"--window-max-records must be > 0, got {args.window_max_records}")
    if args.samples_per_new_row is not None:
        if args.epochs is not None:
            parser.error("--epochs and --samples-per-new-row are mutually exclusive")
        if not (math.isfinite(args.samples_per_new_row) and args.samples_per_new_row > 0.0):
            parser.error(f"--samples-per-new-row must be > 0, got {args.samples_per_new_row}")
    elif args.epochs is None:
        args.epochs = 16
    if args.late_ply < 0:
        parser.error(f"--late-ply must be >= 0, got {args.late_ply}")
    if not 0.0 < args.late_keep <= 1.0:
        parser.error(f"--late-keep must be in (0, 1], got {args.late_keep}")
    if not 0.0 < args.ema_decay < 1.0:
        parser.error(f"--ema-decay must be in (0, 1), got {args.ema_decay}")
    return args


def main() -> None:
    train(parse_args())


if __name__ == "__main__":
    main()
