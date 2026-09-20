"""Exporta un checkpoint `.pt` de `train_nnue.py` a `.safetensors` (ADR 0015 D4).

Uso como script:

    uv run python export.py --checkpoint out.pt --out out.safetensors

También se importa desde `train_nnue.py` (`export_checkpoint`) para no
duplicar la lógica de escritura del safetensors en los dos sitios.
"""

from __future__ import annotations

import argparse
from pathlib import Path

import torch
from safetensors.torch import save_file

from model import HIDDEN, INPUT_LEN


def load_checkpoint(path: str | Path) -> tuple[dict[str, torch.Tensor], dict]:
    """Carga un `.pt` escrito por `train_nnue.py`: `{"state_dict": ..., "config": ...}`."""
    checkpoint = torch.load(path, map_location="cpu", weights_only=False)
    return checkpoint["state_dict"], checkpoint["config"]


def export_safetensors(
    state_dict: dict[str, torch.Tensor],
    ruleset_tag: int,
    out_path: str | Path,
) -> None:
    """Escribe `state_dict` como `.safetensors` con la metadata que el futuro
    lector en Rust (Paso 4, todavía no implementado) necesita para rechazar
    un fichero de pesos con una forma que no espera, en vez de fallar en
    silencio -- mismo criterio defensivo que `tk_formats::nnue_dataset` y
    `tk_tablebase::format` con sus propias cabeceras.
    """
    tensors = {k: v.detach().to("cpu").contiguous() for k, v in state_dict.items()}
    metadata = {
        "input_len": str(INPUT_LEN),
        "hidden": ",".join(str(h) for h in HIDDEN),
        "ruleset_tag": str(ruleset_tag),
    }
    save_file(tensors, str(out_path), metadata=metadata)


def export_checkpoint(checkpoint_path: str | Path, out_path: str | Path) -> None:
    """Carga `checkpoint_path` (`.pt`) y escribe `out_path` (`.safetensors`)."""
    state_dict, config = load_checkpoint(checkpoint_path)
    export_safetensors(state_dict, config["ruleset_tag"], out_path)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--checkpoint", required=True, help="Fichero .pt de train_nnue.py")
    parser.add_argument("--out", required=True, help="Fichero .safetensors de salida")
    args = parser.parse_args()

    export_checkpoint(args.checkpoint, args.out)
    print(f"escrito {args.out}")


if __name__ == "__main__":
    main()
