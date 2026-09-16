"""Entrena la red de política/valor/margen sobre un dataset de autojuego
`.tkds` (Fase 5, Paso 6, ADR 0016).

Uso:

    uv run python train_az.py \
        --dataset ../../experiments/datasets/bestemshi/selfplay-az-v1.tkds \
        --out ../../experiments/nets/bestemshi/az-v1

Escribe `<out>.pt` (state_dict + config) y `<out>.onnx` (ADR 0016 D3-D4, vía
`export.py`), listo para `az:net=<out>.onnx` en `tk-agents`.
"""

from __future__ import annotations

import argparse
import copy
import time
from collections.abc import Iterable
from pathlib import Path

import torch
from torch import nn
from torch.utils.data import DataLoader

from dataset import TkspData, TkspDataset, read_tksp, train_val_split
from export import export_state_dict
from model import HIDDEN, INPUT_LEN, PolicyValueMarginNet

# Tramos de `ply` para la vigilancia de la pérdida por fase de partida
# (`docs/plans/fase-5.md` §Riesgos, pendiente que la Fase 4 aplazó y esta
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
    `docs/plans/fase-5.md` "Stack de entrenamiento en GPU"): si no hay CUDA,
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
    print("python/nnue/README.md para una cifra comparable de la Fase 4, ~9x).")
    print("Esto es una decisión deliberada de esta fase (ADR 0016, addendum")
    print("2026-09-17), distinta de python/nnue (que para con error): lo que no")
    print("se tolera es el silencio, no el fallback a CPU en sí. Si esta máquina")
    print("debería tener GPU, comprueba `nvidia-smi` y el índice de CUDA en")
    print("pyproject.toml. Para exigir GPU y fallar si no hay, usa --device cuda.")
    print("=" * 78)
    return torch.device("cpu"), True


def move_to_device(ds: TkspDataset, device: torch.device) -> TkspDataset:
    """Moves every tensor backing `ds` to `device` in place, returns `ds`."""
    ds.inputs = ds.inputs.to(device)
    ds.policy = ds.policy.to(device)
    ds.result = ds.result.to(device)
    ds.margin = ds.margin.to(device)
    ds.ply = ds.ply.to(device)
    return ds


def iter_batches(ds: TkspDataset, batch_size: int, shuffle: bool):
    """Yields batches straight from `ds`'s own tensors, no `DataLoader`.

    Same rationale as `python/nnue/train_nnue.py::iter_batches`: for a
    network this small, a `DataLoader` over `Dataset.__getitem__` plus a
    host->device transfer per batch costs more wall-clock time than the
    matmuls themselves, once the whole split already lives on the target
    device (`move_to_device`). Only used when `ds`'s tensors already live on
    the target device; the caller falls back to `DataLoader` otherwise.
    """
    n = len(ds)
    perm = (
        torch.randperm(n, device=ds.inputs.device)
        if shuffle
        else torch.arange(n, device=ds.inputs.device)
    )
    for start in range(0, n, batch_size):
        idx = perm[start : start + batch_size]
        yield (
            ds.inputs[idx],
            ds.policy[idx],
            ds.result[idx],
            ds.margin[idx],
            ds.ply[idx],
        )


def per_row_losses(
    policy_logits: torch.Tensor,
    value: torch.Tensor,
    margin: torch.Tensor,
    target_policy: torch.Tensor,
    target_result: torch.Tensor,
    target_margin: torch.Tensor,
    total_stones: float,
    w_result: float,
) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor]:
    """Pérdida sin reducir (una por fila del lote) de las tres cabezas.

    Devuelve `(policy_loss, value_loss, margin_loss)`, cada una `(B,)` --
    sin reducir para que el llamador pueda promediar por lote entero (el
    bucle de entrenamiento) o por tramo de `ply` (`evaluate`, la vigilancia
    de pérdida por fase de partida).

    Política: entropía cruzada estable contra el objetivo blando `policy`
    del registro, vía log-softmax + suma de `target * log_prob` en vez de
    una divergencia KL. El addendum 2026-09-17 "Paso 4" de ADR 0016 documenta
    que ese objetivo satura a one-hot exacto en `f32` con presupuestos
    grandes de Gumbel (ceros exactos en varias entradas) -- una KL que
    dividiera por la probabilidad del modelo, o el propio objetivo, se
    comportaría mal ahí; la entropía cruzada `-sum(target * log_softmax)` no
    divide por nada y es exactamente 0 para las entradas con `target == 0`,
    sea cual sea la predicción.

    Valor: MSE contra `(1 - w_result) * margen_normalizado + w_result *
    result`, donde `margen_normalizado = clamp(margin / total_stones, -1,
    1)` es la semántica que ADR 0016 D2 fija para `LeafEval::value`. La
    Fase 4 aprendió por las malas que `w_result` importa mucho (ADR 0015
    addendum "Paso 7"): aquí por defecto es `0.0` (valor puramente derivado
    del margen final) y hay que barrerlo por SPRT, no fijarlo por fe.

    Margen: MSE contra `margin` en piedras sin normalizar (señal auxiliar
    que densifica el gradiente, D6; el árbol de búsqueda no la consume).
    """
    log_probs = policy_logits - torch.logsumexp(policy_logits, dim=-1, keepdim=True)
    policy_loss = -(target_policy * log_probs).sum(dim=-1)

    margin_normalized = (target_margin / total_stones).clamp(-1.0, 1.0)
    value_target = (1.0 - w_result) * margin_normalized + w_result * target_result
    value_loss = (value.squeeze(-1) - value_target) ** 2

    margin_loss = (margin.squeeze(-1) - target_margin) ** 2

    return policy_loss, value_loss, margin_loss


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


@torch.no_grad()
def evaluate(
    model: nn.Module,
    loader: Iterable[tuple[torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor]],
    device: torch.device,
    total_stones: float,
    w_policy: float,
    w_value: float,
    w_margin: float,
    w_result: float,
) -> tuple[float, dict[str, tuple[int, float]]]:
    """Devuelve `(val_loss_medio, perdida_por_tramo_de_ply)`.

    `perdida_por_tramo_de_ply` mapea la etiqueta de cada tramo de `PLY_BINS`
    a `(n_filas, perdida_total_media)` -- `n_filas == 0` para un tramo sin
    ninguna fila en el split de validación (dataset pequeño o partidas
    cortas). Es la vigilancia explícita que `docs/plans/fase-5.md` §Riesgos
    exige desde la primera ronda: una red que aprende bien en el medio juego
    pero mal en el final (o al revés, sobreajuste a finales, el riesgo
    citado de la literatura de Oware) se ve aquí, no solo en el agregado.
    """
    model.eval()

    total_loss = 0.0
    total_n = 0
    bin_loss_sum = {label: 0.0 for label, _, _ in PLY_BINS}
    bin_n = {label: 0 for label, _, _ in PLY_BINS}

    for inputs, target_policy, target_result, target_margin, ply in loader:
        inputs = inputs.to(device)
        target_policy = target_policy.to(device)
        target_result = target_result.to(device)
        target_margin = target_margin.to(device)
        ply = ply.to(device)

        policy_logits, value, margin = model(inputs)
        policy_loss, value_loss, margin_loss = per_row_losses(
            policy_logits, value, margin, target_policy, target_result, target_margin,
            total_stones, w_result,
        )
        row_loss = weighted_total(policy_loss, value_loss, margin_loss, w_policy, w_value, w_margin)

        batch_n = inputs.shape[0]
        total_loss += float(row_loss.sum())
        total_n += batch_n

        for label, low, high in PLY_BINS:
            mask = (ply >= low) & (ply < high)
            n_in_bin = int(mask.sum())
            if n_in_bin > 0:
                bin_loss_sum[label] += float(row_loss[mask].sum())
                bin_n[label] += n_in_bin

    val_loss = total_loss / max(total_n, 1)
    per_bin = {
        label: (bin_n[label], bin_loss_sum[label] / bin_n[label] if bin_n[label] > 0 else float("nan"))
        for label, _, _ in PLY_BINS
    }
    return val_loss, per_bin


def train(args: argparse.Namespace) -> None:
    torch.manual_seed(args.seed)

    device, cpu_fallback = resolve_device(args.device)
    print(f"dispositivo: {device}" + (" (fallback desde CUDA no disponible)" if cpu_fallback else ""))

    data: TkspData = read_tksp(args.dataset)
    print(
        f"dataset: {args.dataset} -- {len(data)} registros, "
        f"ruleset_tag={data.ruleset_tag}, total_stones={data.total_stones}"
    )

    split = train_val_split(data, val_fraction=args.val_fraction)
    print(f"split: {len(split.train)} entrenamiento, {len(split.val)} validación (corte contiguo)")

    # Mismo patrón que python/nnue/train_nnue.py: mover el split entero a la
    # GPU una vez al arrancar, en vez de un .to(device) por lote, evita que
    # la transferencia domine el tiempo de entrenamiento para una red tan
    # pequeña. Si no cupiera, cae a DataLoader con transferencia por lote.
    on_device = False
    if device.type == "cuda":
        try:
            move_to_device(split.train, device)
            move_to_device(split.val, device)
            on_device = True
        except torch.cuda.OutOfMemoryError:
            print("aviso: el dataset no cabe en la GPU, se transfiere lote a lote (mas lento)")

    if on_device:
        train_loader = lambda: iter_batches(split.train, args.batch_size, shuffle=True)  # noqa: E731
        val_loader = lambda: iter_batches(split.val, args.batch_size, shuffle=False)  # noqa: E731
    else:
        train_dl = DataLoader(split.train, batch_size=args.batch_size, shuffle=True)
        val_dl = DataLoader(split.val, batch_size=args.batch_size, shuffle=False)
        train_loader = lambda: train_dl  # noqa: E731
        val_loader = lambda: val_dl  # noqa: E731

    hidden = tuple(args.hidden)
    model = PolicyValueMarginNet(hidden=hidden).to(device)
    optimizer = torch.optim.AdamW(model.parameters(), lr=args.lr)
    total_stones = float(data.total_stones)

    best_val_loss = float("inf")
    best_state_dict = None
    epochs_without_improvement = 0

    for epoch in range(1, args.epochs + 1):
        model.train()
        t0 = time.time()
        total_loss = 0.0
        total_n = 0

        for inputs, target_policy, target_result, target_margin, _ply in train_loader():
            inputs = inputs.to(device)
            target_policy = target_policy.to(device)
            target_result = target_result.to(device)
            target_margin = target_margin.to(device)

            optimizer.zero_grad()
            policy_logits, value, margin = model(inputs)
            policy_loss, value_loss, margin_loss = per_row_losses(
                policy_logits, value, margin, target_policy, target_result, target_margin,
                total_stones, args.w_result,
            )
            loss = weighted_total(
                policy_loss, value_loss, margin_loss, args.w_policy, args.w_value, args.w_margin
            ).mean()
            loss.backward()
            optimizer.step()

            batch_n = inputs.shape[0]
            total_loss += loss.item() * batch_n
            total_n += batch_n

        train_loss = total_loss / max(total_n, 1)
        val_loss, per_bin = evaluate(
            model, val_loader(), device, total_stones,
            args.w_policy, args.w_value, args.w_margin, args.w_result,
        )
        dt = time.time() - t0

        print(
            f"época {epoch:3d}/{args.epochs}  train_loss={train_loss:.4f}  "
            f"val_loss={val_loss:.4f}  ({dt:.1f}s)"
        )
        for label, (n, bin_loss) in per_bin.items():
            bin_str = f"{bin_loss:.4f}" if n > 0 else "sin datos"
            print(f"    {label}: n={n}  val_loss={bin_str}")

        if val_loss < best_val_loss:
            best_val_loss = val_loss
            best_state_dict = copy.deepcopy(model.state_dict())
            epochs_without_improvement = 0
        else:
            epochs_without_improvement += 1
            if epochs_without_improvement >= args.patience:
                print(
                    f"parada anticipada: sin mejora en {args.patience} épocas "
                    f"(mejor val_loss={best_val_loss:.4f})"
                )
                break

    assert best_state_dict is not None, "al menos una época debe haberse completado"

    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)

    config = {
        "ruleset_tag": int(data.ruleset_tag),
        "input_len": INPUT_LEN,
        "hidden": list(hidden),
        "best_val_loss": best_val_loss,
    }
    checkpoint_path = out_path.with_suffix(".pt")
    torch.save({"state_dict": best_state_dict, "config": config}, checkpoint_path)
    print(f"escrito {checkpoint_path} (mejor val_loss={best_val_loss:.4f})")

    onnx_path = out_path.with_suffix(".onnx")
    export_state_dict(best_state_dict, hidden, onnx_path)
    print(f"escrito {onnx_path}")


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dataset", required=True, help="Ruta al fichero .tkds de autojuego")
    parser.add_argument("--out", required=True, help="Prefijo de salida (sin extensión)")
    parser.add_argument("--val-fraction", type=float, default=0.1)
    parser.add_argument("--epochs", type=int, default=30)
    parser.add_argument("--batch-size", type=int, default=1024)
    parser.add_argument("--lr", type=float, default=1e-3)
    parser.add_argument("--patience", type=int, default=5)
    parser.add_argument(
        "--hidden",
        type=int,
        nargs="+",
        default=list(HIDDEN),
        help=(
            "Anchos de las capas ocultas del tronco, en orden (por defecto 256 256). "
            "Ver model.py sobre por qué el valor por defecto es pequeño: el criterio "
            "de aceptación de esta fase se mide a igualdad de tiempo real, con el "
            "coste de inferencia incluido."
        ),
    )
    parser.add_argument("--w-policy", type=float, default=1.0, help="Peso de la pérdida de política")
    parser.add_argument("--w-value", type=float, default=1.0, help="Peso de la pérdida de valor")
    parser.add_argument(
        "--w-margin",
        type=float,
        default=0.1,
        help=(
            "Peso de la pérdida de margen (señal auxiliar, D6: densifica el gradiente, "
            "no la consume el árbol). Menor que política/valor por defecto para que no "
            "domine el entrenamiento de las dos cabezas que sí usa la búsqueda -- valor "
            "de partida, no medido por SPRT todavía."
        ),
    )
    parser.add_argument(
        "--w-result",
        type=float,
        default=0.0,
        help=(
            "Mezcla del resultado puro {-1,0,1} en el objetivo de valor: "
            "objetivo = (1 - w) * margen_normalizado + w * result. Por defecto 0.0 "
            "(objetivo puramente derivado del margen final). La Fase 4 aprendió por "
            "las malas que este peso importa mucho (ADR 0015 addendum 'Paso 7': dos "
            "redes de NNUE perdieron contra ab-classic por tenerlo mal) -- hay que "
            "barrerlo por SPRT antes de confiar en un valor por defecto a ciegas, "
            "no dejarlo por fe."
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
    return parser.parse_args()


def main() -> None:
    train(parse_args())


if __name__ == "__main__":
    main()
