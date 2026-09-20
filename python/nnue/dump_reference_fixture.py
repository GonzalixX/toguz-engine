"""Genera el fixture de correspondencia de `crates/tk-nnue/tests/fixtures/`
(Fase 4, Paso 4, ADR 0015 D3).

Congela una foto fija de un checkpoint real (posiciones de autojuego reales
+ su salida en punto flotante de PyTorch) para que el test de Rust
`tk-nnue` compruebe que la inferencia entera cuantizada reproduce esa salida
dentro de una tolerancia -- una regresión permanente sobre el código de
cuantización, no sobre la calidad de la red de turno. No forma parte del
pipeline de entrenamiento normal; se ejecuta a mano cuando hace falta un
fixture nuevo (p. ej. si `crates/tk-nnue/src/encoding.rs` cambia el ancho de
entrada, o si se decide congelar otra red de referencia).

Uso:

    uv run python dump_reference_fixture.py \
        --checkpoint ../../experiments/nets/kazakh/nnue-v3.pt \
        --dataset ../../experiments/datasets/kazakh/nnue-v3.tkds \
        --out-dir ../../crates/tk-nnue/tests/fixtures \
        --n 300 --seed 42
"""

from __future__ import annotations

import argparse
from pathlib import Path

import numpy as np
import torch

from dataset import train_val_split
from export import export_checkpoint
from model import Nnue
from tkformats.nnue_dataset import read_tkds


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--checkpoint", required=True, help="Fichero .pt de train_nnue.py")
    parser.add_argument("--dataset", required=True, help="Fichero .tkds del que muestrear posiciones reales")
    parser.add_argument("--out-dir", required=True, help="Directorio de salida (reference.safetensors + reference_cases.bin)")
    parser.add_argument("--n", type=int, default=300, help="Numero de casos a muestrear del split de validacion")
    parser.add_argument("--seed", type=int, default=42)
    args = parser.parse_args()

    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)

    checkpoint = torch.load(args.checkpoint, map_location="cpu", weights_only=False)
    model = Nnue()
    model.load_state_dict(checkpoint["state_dict"])
    model.eval()

    export_checkpoint(args.checkpoint, out_dir / "reference.safetensors")

    data = read_tkds(args.dataset)
    _, val = train_val_split(data, val_fraction=0.1)

    rng = np.random.default_rng(args.seed)
    n = min(args.n, len(val))
    idx = np.sort(rng.choice(len(val), size=n, replace=False))

    inputs = val.inputs[idx]
    with torch.no_grad():
        pred = model(inputs).squeeze(-1).numpy().astype(np.float32)
    inputs_np = inputs.numpy().astype(np.float32)

    cases_path = out_dir / "reference_cases.bin"
    with open(cases_path, "wb") as f:
        for i in range(n):
            f.write(inputs_np[i].tobytes())
            f.write(pred[i].tobytes())

    print(f"escritos {out_dir / 'reference.safetensors'} y {cases_path} ({n} casos)")


if __name__ == "__main__":
    main()
