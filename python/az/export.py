"""Exporta un checkpoint `.pt` de `train_az.py` a ONNX (ADR 0016 D3-D4).

El contrato exacto lo fija `tk_net::PolicyValueNet::load` (ADR 0016 D3,
addendum "Paso 2"): una única entrada `"input"` de forma `[batch, 237]` con
lote dinámico, y tres salidas `"policy"` `[batch, 9]`, `"value"` `[batch,
1]`, `"margin"` `[batch, 1]`, también con lote dinámico. Copia las opciones
de exportación de `crates/tk-net/tests/fixtures/gen_dummy_onnx.py`, la
fixture que ya pasa esa validación.

Uso como script:

    uv run python export.py --checkpoint out.pt --out out.onnx

También se importa desde `train_az.py` (`export_checkpoint_state`) para no
duplicar la lógica de exportación en los dos sitios.
"""

from __future__ import annotations

import argparse
from pathlib import Path

import torch

from model import INPUT_LEN, PolicyValueMarginNet

# Debe coincidir con lo que `tk_net::PolicyValueNet::load` exige (ADR 0016
# D3 addendum "Paso 2"): mismo valor que `gen_dummy_onnx.py`.
OPSET_VERSION = 17


def load_checkpoint(path: str | Path) -> tuple[dict[str, torch.Tensor], dict]:
    """Carga un `.pt` escrito por `train_az.py`: `{"state_dict": ..., "config": ...}`."""
    checkpoint = torch.load(path, map_location="cpu", weights_only=False)
    return checkpoint["state_dict"], checkpoint["config"]


def export_state_dict(
    state_dict: dict[str, torch.Tensor],
    hidden: tuple[int, ...],
    out_path: str | Path,
) -> None:
    """Reconstruye `PolicyValueMarginNet(hidden)`, carga `state_dict` y exporta
    a `out_path` (`.onnx`) con el contrato exacto que valida
    `tk_net::PolicyValueNet::load`.
    """
    model = PolicyValueMarginNet(hidden=hidden)
    model.load_state_dict(state_dict)
    model.eval()

    dummy_input = torch.zeros(1, INPUT_LEN, dtype=torch.float32)

    torch.onnx.export(
        model,
        (dummy_input,),
        str(out_path),
        input_names=["input"],
        output_names=["policy", "value", "margin"],
        dynamic_axes={
            "input": {0: "batch"},
            "policy": {0: "batch"},
            "value": {0: "batch"},
            "margin": {0: "batch"},
        },
        opset_version=OPSET_VERSION,
        dynamo=False,
    )


def export_checkpoint(checkpoint_path: str | Path, out_path: str | Path) -> None:
    """Carga `checkpoint_path` (`.pt`) y escribe `out_path` (`.onnx`)."""
    state_dict, config = load_checkpoint(checkpoint_path)
    export_state_dict(state_dict, tuple(config["hidden"]), out_path)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--checkpoint", required=True, help="Fichero .pt de train_az.py")
    parser.add_argument("--out", required=True, help="Fichero .onnx de salida")
    args = parser.parse_args()

    export_checkpoint(args.checkpoint, args.out)
    print(f"escrito {args.out}")


if __name__ == "__main__":
    main()
