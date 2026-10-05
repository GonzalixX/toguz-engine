"""Exports a `train_az.py` checkpoint (`.pt`) to `.safetensors` (roadmap item
2.1: the in-process Rust forward pass, `crates/tk-net/src/mlp.rs`, is the
only backend `tk_net::PolicyValueNet::load` supports since ONNX Runtime was
removed).

The `.safetensors` file (`save_file` from `safetensors.torch`) carries the
raw `state_dict` tensor names (`trunk.0.weight`, `trunk.0.bias`, ...,
`policy_head.weight`, `policy_head.bias`, `value_head.weight`,
`value_head.bias`, `margin_head.weight`, `margin_head.bias`), all `float32`
and contiguous, as PyTorch stores them: no operator graph, just the weights.
The exact tensor set and shapes this architecture requires are validated by
the consumer, `tk_net::PolicyValueNet::load`'s native backend
(`crates/tk-net/src/mlp.rs`), not by this script.

Used as a script:

    uv run python export.py --checkpoint out.pt --out out.safetensors

Also imported from `train_az.py` (`export_state_dict`) so the export logic
is not duplicated in both places.
"""

from __future__ import annotations

import argparse
from pathlib import Path

import torch
from safetensors.torch import save_file

from model import PolicyValueMarginNet, infer_architecture_from_state_dict


def load_checkpoint(path: str | Path) -> tuple[dict[str, torch.Tensor], dict]:
    """Loads a `.pt` file written by `train_az.py`: `{"state_dict": ..., "config": ...}`."""
    checkpoint = torch.load(path, map_location="cpu", weights_only=False)
    return checkpoint["state_dict"], checkpoint["config"]


def scale_margin_head(model: PolicyValueMarginNet, factor: float) -> None:
    """Multiplies the margin head's weight and bias by `factor` in place
    (no-op for `1.0`). Used by the export (`factor = S`) and by `--init`
    (`factor = 1 / S`).
    """
    if factor == 1.0:
        return
    with torch.no_grad():
        model.margin_head.weight.mul_(factor)
        model.margin_head.bias.mul_(factor)


def export_state_dict(
    state_dict: dict[str, torch.Tensor],
    hidden: tuple[int, ...],
    out_path: str | Path,
    res_blocks: int = 0,
    margin_scale: float = 1.0,
) -> None:
    """Rebuilds `PolicyValueMarginNet(hidden, res_blocks, input_len)` (the
    input width, 237 or 407, is read off `state_dict`'s first layer: the file
    carries whatever width the model has and Rust infers it), loads
    `state_dict`, and writes `out_path` (`.safetensors`, the raw
    `state_dict`, f32 and contiguous) for the in-process Rust forward pass.
    `res_blocks` defaults to `0` (no residual blocks, roadmap 3.6), matching
    every checkpoint written before that feature existed.

    `margin_scale` (roadmap 3.14): a net trained by `train_az.py` has a
    margin head that speaks in units of `S` stones (`MARGIN_SCALE`). The file always carries
    stones (the consumer's contract), so the head's weight and bias are
    multiplied by `S` here. `1.0` (the default) leaves them untouched.
    """
    input_len = int(state_dict["trunk.0.weight"].shape[1])
    model = PolicyValueMarginNet(hidden=hidden, res_blocks=res_blocks, input_len=input_len)
    model.load_state_dict(state_dict)
    scale_margin_head(model, margin_scale)
    model.eval()

    contiguous_state_dict = {
        name: tensor.to(dtype=torch.float32).contiguous() for name, tensor in model.state_dict().items()
    }
    save_file(contiguous_state_dict, str(Path(out_path).with_suffix(".safetensors")))


def export_checkpoint(checkpoint_path: str | Path, out_path: str | Path) -> None:
    """Carga `checkpoint_path` (`.pt`) y escribe `out_path` (`.safetensors`).

    La arquitectura (`hidden`, `res_blocks`, `input_len`) se infiere directamente de las
    formas de los tensores del propio `state_dict`
    (`infer_architecture_from_state_dict`), no de `config` -- la misma
    fuente de verdad que `--init` usa en `train_az.py`, así que un
    `config["hidden"]` desactualizado o sin `res_blocks` nunca puede
    desacoplarse de los pesos reales que se exportan.
    """
    state_dict, config = load_checkpoint(checkpoint_path)
    hidden, res_blocks, _input_len = infer_architecture_from_state_dict(state_dict)
    export_state_dict(
        state_dict, hidden, out_path, res_blocks=res_blocks,
        margin_scale=float(config.get("margin_scale", 1.0)),
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--checkpoint", required=True, help="Fichero .pt de train_az.py")
    parser.add_argument("--out", required=True, help="Fichero .safetensors de salida")
    args = parser.parse_args()

    export_checkpoint(args.checkpoint, args.out)
    print(f"escrito {Path(args.out).with_suffix('.safetensors')}")


if __name__ == "__main__":
    main()
