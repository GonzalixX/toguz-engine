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

from model import PolicyValueMarginNet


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
    `out_path` (`.safetensors`, the raw `state_dict`, f32 and contiguous) for
    the in-process Rust forward pass.
    """
    model = PolicyValueMarginNet(hidden=hidden)
    model.load_state_dict(state_dict)
    model.eval()

    contiguous_state_dict = {
        name: tensor.to(dtype=torch.float32).contiguous() for name, tensor in model.state_dict().items()
    }
    save_file(contiguous_state_dict, str(Path(out_path).with_suffix(".safetensors")))


def export_checkpoint(checkpoint_path: str | Path, out_path: str | Path) -> None:
    """Carga `checkpoint_path` (`.pt`) y escribe `out_path` (`.safetensors`)."""
    state_dict, config = load_checkpoint(checkpoint_path)
    export_state_dict(state_dict, tuple(config["hidden"]), out_path)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--checkpoint", required=True, help="Fichero .pt de train_az.py")
    parser.add_argument("--out", required=True, help="Fichero .safetensors de salida")
    args = parser.parse_args()

    export_checkpoint(args.checkpoint, args.out)
    print(f"escrito {Path(args.out).with_suffix('.safetensors')}")


if __name__ == "__main__":
    main()
