"""Exports a `train_az.py` checkpoint (`.pt`) to ONNX (ADR 0016 D3-D4) and,
alongside it, to `.safetensors` (roadmap item 2.1: precondition for an
in-process Rust forward pass that replaces ONNX Runtime).

The exact contract for the ONNX file is fixed by
`tk_net::PolicyValueNet::load` (ADR 0016 D3, addendum "Paso 2"): a single
`"input"` entry of shape `[batch, 237]` with dynamic batch, and three
outputs `"policy"` `[batch, 9]`, `"value"` `[batch, 1]`, `"margin"` `[batch,
1]`, also with dynamic batch. It copies the export options from
`crates/tk-net/tests/fixtures/gen_dummy_onnx.py`, the fixture that already
passes that validation.

The `.safetensors` file (same stem as the `.onnx`, `save_file` from
`safetensors.torch`) carries the raw `state_dict` tensor names
(`trunk.0.weight`, `trunk.0.bias`, ..., `policy_head.weight`,
`policy_head.bias`, `value_head.weight`, `value_head.bias`,
`margin_head.weight`, `margin_head.bias`), all `float32` and contiguous, as
PyTorch stores them: no ONNX operator graph, just the weights. The consumer
is `tk_net::PolicyValueNet::load`'s native (`.safetensors`) backend (roadmap
item 2.1, `crates/tk-net/src/mlp.rs`), not ONNX Runtime.

Used as a script:

    uv run python export.py --checkpoint out.pt --out out.onnx

Also imported from `train_az.py` (`export_state_dict`) so the export logic
is not duplicated in both places.
"""

from __future__ import annotations

import argparse
from pathlib import Path

import torch
from safetensors.torch import save_file

from model import INPUT_LEN, PolicyValueMarginNet

# Debe coincidir con lo que `tk_net::PolicyValueNet::load` exige (ADR 0016
# D3 addendum "Paso 2"): mismo valor que `gen_dummy_onnx.py`.
OPSET_VERSION = 17


def load_checkpoint(path: str | Path) -> tuple[dict[str, torch.Tensor], dict]:
    """Loads a `.pt` file written by `train_az.py`: `{"state_dict": ..., "config": ...}`."""
    checkpoint = torch.load(path, map_location="cpu", weights_only=False)
    return checkpoint["state_dict"], checkpoint["config"]


def export_state_dict(
    state_dict: dict[str, torch.Tensor],
    hidden: tuple[int, ...],
    out_path: str | Path,
) -> None:
    """Rebuilds `PolicyValueMarginNet(hidden)`, loads `state_dict`, and writes
    both `out_path` (`.onnx`, the exact contract `tk_net::PolicyValueNet::load`
    validates) and `out_path` with a `.safetensors` extension (the raw
    `state_dict`, f32 and contiguous, for the in-process Rust forward pass of
    roadmap item 2.1).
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

    safetensors_path = Path(out_path).with_suffix(".safetensors")
    contiguous_state_dict = {
        name: tensor.to(dtype=torch.float32).contiguous() for name, tensor in model.state_dict().items()
    }
    save_file(contiguous_state_dict, str(safetensors_path))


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
    print(f"escrito {args.out} y {Path(args.out).with_suffix('.safetensors')}")


if __name__ == "__main__":
    main()
