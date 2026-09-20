"""Entrena la red NNUE sobre un dataset `.tkds` (Fase 4, Paso 3, ADR 0015).

Uso:

    uv run python train_nnue.py \
        --dataset ../../experiments/datasets/kazakh/nnue-v3.tkds \
        --out ../../experiments/nets/kazakh/nnue-v3

Escribe `<out>.pt` (state_dict + config) y `<out>.safetensors` (ADR 0015 D4,
vía `export.py`).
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

from dataset import TkdsDataset, train_val_split
from export import export_safetensors
from model import HIDDEN, INPUT_LEN, Nnue
from tkformats.nnue_dataset import read_tkds


def resolve_device(requested: str) -> torch.device:
    """`"cuda"`/`"cpu"` piden ese dispositivo tal cual (`"cuda"` falla alto y
    claro si `torch.cuda.is_available()` es falso, en vez de que PyTorch
    falle mas adelante con un error mas confuso al mover el primer tensor).

    `"auto"` (el valor por defecto de `--device`) **no es "el que haya"**:
    es "GPU siempre, y parar con un mensaje claro si no hay" (decision de
    Gonza, `docs/adr/0015-nnue.md` addendum "GPU siempre para entrenar").
    Entrenar esta red en CPU es ~9x mas lento (medido, mismo addendum) y
    antes de este cambio pasaba en silencio -- ni un error ni un aviso
    fuerte, solo una linea de log ("dispositivo: cpu") facil de no ver en
    una tanda larga. Si de verdad quieres entrenar en CPU (una maquina sin
    GPU, una prueba rapida), pide `--device cpu` explicitamente: sigue
    funcionando, pero ya no es lo que hace "auto" sin que se note.
    """
    if requested == "cpu":
        return torch.device("cpu")
    if not torch.cuda.is_available():
        raise SystemExit(
            "CUDA no disponible (torch.cuda.is_available() es False): entrenar "
            "en CPU es ~9x mas lento y aqui no se hace en silencio. Si esta "
            "maquina no tiene GPU (o el driver no la expone a este venv), pasa "
            "--device cpu explicitamente. Si deberia tenerla, comprueba "
            "`nvidia-smi` y que python/nnue/pyproject.toml apunte al indice de "
            "`uv` con la version de CUDA correcta (ver README.md)."
        )
    return torch.device("cuda")


def move_to_device(ds: TkdsDataset, device: torch.device) -> TkdsDataset:
    """Moves every tensor backing `ds` to `device` in place, returns `ds`."""
    ds.inputs = ds.inputs.to(device)
    ds.eval_score = ds.eval_score.to(device)
    ds.game_result = ds.game_result.to(device)
    ds.tablebase_value = ds.tablebase_value.to(device)
    ds.has_tablebase = ds.has_tablebase.to(device)
    return ds


def iter_batches(ds: TkdsDataset, batch_size: int, shuffle: bool):
    """Yields batches straight from `ds`'s own tensors, no `DataLoader`.

    For a network this small (~250K parameters), a `DataLoader` over a
    `Dataset.__getitem__` and a host->device transfer per batch cost far
    more wall-clock time than the matmuls themselves -- measured on this
    project's Kazakh dataset (1.96M rows), GPU training was no faster than
    CPU (~33s/epoch either way) until the whole split was moved to the GPU
    once (`move_to_device`) and batches were sliced there directly, with no
    per-batch transfer left at all. Only used when `ds`'s tensors already
    live on the target device (the caller decides that, based on whether
    the split fits in GPU memory); it is not a general-purpose replacement
    for `DataLoader` on data that stays on the CPU.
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
            ds.eval_score[idx],
            ds.game_result[idx],
            ds.tablebase_value[idx],
            ds.has_tablebase[idx],
        )


def mixed_loss(
    pred: torch.Tensor,
    eval_score: torch.Tensor,
    game_result: torch.Tensor,
    tablebase_value: torch.Tensor,
    has_tablebase: torch.Tensor,
    w_eval: float,
    w_result: float,
    w_tablebase: float,
    mse: nn.Module,
) -> torch.Tensor:
    """Pérdida mixta sobre los tres objetivos del dataset (brief).

    `has_tablebase` selecciona las filas del lote con `tablebase_value` no
    NaN; si ninguna fila del lote tiene tabla de finales, el tercer término
    se omite (no se divide por cero -- `mse` sobre un tensor vacío daría
    NaN, no un 0 neutro).
    """
    loss = w_eval * mse(pred, eval_score) + w_result * mse(pred, game_result)
    if bool(has_tablebase.any()):
        loss = loss + w_tablebase * mse(pred[has_tablebase], tablebase_value[has_tablebase])
    return loss


@torch.no_grad()
def evaluate(
    model: nn.Module,
    loader: Iterable[tuple[torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor]],
    device: torch.device,
    w_eval: float,
    w_result: float,
    w_tablebase: float,
) -> tuple[float, float | None]:
    """Devuelve `(val_loss_medio, mae_tablebase_o_None)`.

    `mae_tablebase` es el error medio absoluto de la predicción contra
    `tablebase_value` restringido a las filas de validación que tienen
    tabla de finales -- `None` si ninguna fila del split de validación la
    tiene. Es la métrica más fiable del brief para saber si el pipeline
    aprende algo real (ADR 0015, Bestemshi es el "banco de pruebas de oro").
    """
    model.eval()
    mse = nn.MSELoss()
    total_loss = 0.0
    total_n = 0
    abs_err_sum = 0.0
    tb_n = 0

    for inputs, eval_score, game_result, tablebase_value, has_tablebase in loader:
        inputs = inputs.to(device)
        eval_score = eval_score.to(device)
        game_result = game_result.to(device)
        tablebase_value = tablebase_value.to(device)
        has_tablebase = has_tablebase.to(device)

        pred = model(inputs).squeeze(-1)
        loss = mixed_loss(
            pred, eval_score, game_result, tablebase_value, has_tablebase,
            w_eval, w_result, w_tablebase, mse,
        )
        batch_n = inputs.shape[0]
        total_loss += float(loss) * batch_n
        total_n += batch_n

        if bool(has_tablebase.any()):
            diff = (pred[has_tablebase] - tablebase_value[has_tablebase]).abs()
            abs_err_sum += float(diff.sum())
            tb_n += int(has_tablebase.sum())

    val_loss = total_loss / max(total_n, 1)
    mae_tb = (abs_err_sum / tb_n) if tb_n > 0 else None
    return val_loss, mae_tb


def train(args: argparse.Namespace) -> None:
    torch.manual_seed(args.seed)

    device = resolve_device(args.device)
    print(f"dispositivo: {device}")

    data = read_tkds(args.dataset)
    print(f"dataset: {args.dataset} -- {len(data)} registros, ruleset_tag={data.ruleset_tag}")

    split = train_val_split(data, val_fraction=args.val_fraction)
    print(f"split: {len(split.train)} entrenamiento, {len(split.val)} validación (corte contiguo)")

    # Si el split cabe en la GPU, se mueve entero una sola vez y los lotes se
    # recortan ahi mismo (`iter_batches`): sin eso, `DataLoader` + un `.to()`
    # por lote dejaba el entrenamiento en GPU igual de lento que en CPU (ver
    # el docstring de `iter_batches`). Si no cabe (`OutOfMemoryError`), cae a
    # `DataLoader` con transferencia por lote, mas lento pero siempre corre.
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

    model = Nnue().to(device)
    optimizer = torch.optim.AdamW(model.parameters(), lr=args.lr)
    mse = nn.MSELoss()

    best_val_loss = float("inf")
    best_state_dict = None
    epochs_without_improvement = 0

    for epoch in range(1, args.epochs + 1):
        model.train()
        t0 = time.time()
        total_loss = 0.0
        total_n = 0

        for inputs, eval_score, game_result, tablebase_value, has_tablebase in train_loader():
            inputs = inputs.to(device)
            eval_score = eval_score.to(device)
            game_result = game_result.to(device)
            tablebase_value = tablebase_value.to(device)
            has_tablebase = has_tablebase.to(device)

            optimizer.zero_grad()
            pred = model(inputs).squeeze(-1)
            loss = mixed_loss(
                pred, eval_score, game_result, tablebase_value, has_tablebase,
                args.w_eval, args.w_result, args.w_tablebase, mse,
            )
            loss.backward()
            optimizer.step()

            batch_n = inputs.shape[0]
            total_loss += loss.item() * batch_n
            total_n += batch_n

        train_loss = total_loss / max(total_n, 1)
        val_loss, mae_tb = evaluate(
            model, val_loader(), device, args.w_eval, args.w_result, args.w_tablebase
        )
        dt = time.time() - t0

        mae_str = f", mae_tablebase={mae_tb:.4f}" if mae_tb is not None else ""
        print(
            f"época {epoch:3d}/{args.epochs}  train_loss={train_loss:.4f}  "
            f"val_loss={val_loss:.4f}{mae_str}  ({dt:.1f}s)"
        )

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
        "hidden": list(HIDDEN),
        "best_val_loss": best_val_loss,
    }
    checkpoint_path = out_path.with_suffix(".pt")
    torch.save({"state_dict": best_state_dict, "config": config}, checkpoint_path)
    print(f"escrito {checkpoint_path} (mejor val_loss={best_val_loss:.4f})")

    safetensors_path = out_path.with_suffix(".safetensors")
    export_safetensors(best_state_dict, data.ruleset_tag, safetensors_path)
    print(f"escrito {safetensors_path}")


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dataset", required=True, help="Ruta al fichero .tkds")
    parser.add_argument("--out", required=True, help="Prefijo de salida (sin extensión)")
    parser.add_argument("--val-fraction", type=float, default=0.1)
    parser.add_argument("--epochs", type=int, default=30)
    parser.add_argument("--batch-size", type=int, default=1024)
    parser.add_argument("--lr", type=float, default=1e-3)
    parser.add_argument("--patience", type=int, default=5)
    parser.add_argument("--w-eval", type=float, default=1.0)
    # 0.2, not 1.0: medido empiricamente en el cierre de la Fase 4 (Paso 7).
    # Con w_result=1.0 sobre un dataset de autojuego de una sola profundidad
    # fija (todas las partidas jugadas por la misma ab-classic a la misma
    # profundidad), el resultado final de la partida es una senal mucho mas
    # ruidosa que eval_score (la propia busqueda de ab-classic que genero la
    # etiqueta) -- pesarla igual empeoro la red medible en partidas reales
    # (kazakh: -47,6 Elo [-70,0, -25,7] contra ab-classic con w_result=1.0,
    # 30-50 epocas) pese a que la perdida de validacion mejoraba. Bajar a
    # 0.2 dio +194,3 Elo [+160,9, +231,4] por SPRT (elo1=20, nodes=5000,
    # experiments/ELO.md "Phase 4 -- Step 7"). No se ha probado si un valor
    # distinto de 0.2 es mejor todavia; es el primer valor que se probo tras
    # el hallazgo, no un optimo buscado.
    parser.add_argument("--w-result", type=float, default=0.2)
    parser.add_argument("--w-tablebase", type=float, default=2.0)
    parser.add_argument("--seed", type=int, default=0)
    parser.add_argument(
        "--device",
        choices=["auto", "cpu", "cuda"],
        default="auto",
        help=(
            "'auto' (por defecto) y 'cuda' exigen GPU y paran con un mensaje "
            "claro si CUDA no esta disponible -- entrenar en CPU es ~9x mas "
            "lento y aqui no se hace en silencio (ver resolve_device). Pide "
            "'cpu' explicitamente si de verdad quieres eso."
        ),
    )
    return parser.parse_args()


def main() -> None:
    train(parse_args())


if __name__ == "__main__":
    main()
