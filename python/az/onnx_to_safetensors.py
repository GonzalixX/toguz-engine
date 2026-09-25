"""Converts existing `.onnx` policy/value/margin networks to `.safetensors`
(roadmap item 2.1: precondition for an in-process Rust forward pass that
replaces ONNX Runtime).

Every network trained before this change was only exported as ONNX
(`export.py`, before this same change, only wrote `.onnx`); this script
recovers the raw weights from an already-exported `.onnx` graph instead of
requiring the original `.pt` checkpoint (often not kept around) or a
retrain. It reads the graph's initializers with the `onnx` package,
validates their names and shapes against `model.PolicyValueMarginNet` (any
number of trunk layers, i.e. `trunk.0`, `trunk.2`, `trunk.4`, ... plus the
three heads), and writes `<stem>.safetensors` next to each input file with
`safetensors.torch.save_file`, using exactly the same tensor names and
`float32` dtype as `export.export_state_dict`.

Used as a script:

    uv run python onnx_to_safetensors.py net1.onnx net2.onnx ...

Each `<stem>.onnx` produces a sibling `<stem>.safetensors`.
"""

from __future__ import annotations

import argparse
from pathlib import Path

import onnx
import torch
from onnx import numpy_helper
from safetensors.torch import save_file

from model import INPUT_LEN, POLICY_LEN

# Names and expected `(out_features, in_features)`/`(out_features,)` shapes
# of the three heads, independent of the trunk's width (fixed by
# `model.PolicyValueMarginNet`).
_HEAD_OUT_FEATURES = {"policy_head": POLICY_LEN, "value_head": 1, "margin_head": 1}


class OnnxConversionError(ValueError):
    """The `.onnx` file's initializers do not match a `PolicyValueMarginNet`."""


def _trunk_layer_indices(names: set[str]) -> list[int]:
    """Even `trunk.{2k}` indices found among `names` (the `nn.Linear` layers
    of a `nn.Sequential(Linear, ReLU, Linear, ReLU, ...)` trunk), sorted.

    The odd indices are `nn.ReLU`, which carries no weights and therefore no
    initializer.
    """
    indices: set[int] = set()
    for name in names:
        if not name.startswith("trunk."):
            continue
        rest = name.split(".", 2)
        if len(rest) < 2:
            continue
        try:
            index = int(rest[1])
        except ValueError:
            continue
        if index % 2 == 0:
            indices.add(index)
    return sorted(indices)


def convert_state_dict(initializers: dict[str, torch.Tensor]) -> dict[str, torch.Tensor]:
    """Validates `initializers` (name -> tensor, straight from an ONNX graph)
    against the `PolicyValueMarginNet` contract and returns them re-keyed and
    typed exactly as `model.PolicyValueMarginNet().state_dict()` would.

    Raises `OnnxConversionError` on any missing tensor, unexpected shape, or
    extra name that does not belong to a trunk layer or a head.
    """
    names = set(initializers.keys())
    trunk_indices = _trunk_layer_indices(names)
    if not trunk_indices:
        raise OnnxConversionError("no trunk.{even}.weight/bias initializers found")

    expected_names: set[str] = set()
    for index in trunk_indices:
        expected_names.add(f"trunk.{index}.weight")
        expected_names.add(f"trunk.{index}.bias")
    for head in _HEAD_OUT_FEATURES:
        expected_names.add(f"{head}.weight")
        expected_names.add(f"{head}.bias")

    missing = expected_names - names
    if missing:
        raise OnnxConversionError(f"missing initializers: {sorted(missing)}")
    extra = names - expected_names
    if extra:
        raise OnnxConversionError(f"unexpected initializers: {sorted(extra)}")

    out: dict[str, torch.Tensor] = {}

    in_features = INPUT_LEN
    for index in trunk_indices:
        weight_name = f"trunk.{index}.weight"
        bias_name = f"trunk.{index}.bias"
        weight = initializers[weight_name]
        bias = initializers[bias_name]
        if weight.ndim != 2 or weight.shape[1] != in_features:
            raise OnnxConversionError(
                f"{weight_name}: expected shape (*, {in_features}), got {tuple(weight.shape)}"
            )
        out_features = weight.shape[0]
        if bias.shape != (out_features,):
            raise OnnxConversionError(
                f"{bias_name}: expected shape ({out_features},), got {tuple(bias.shape)}"
            )
        out[weight_name] = weight.to(dtype=torch.float32).contiguous()
        out[bias_name] = bias.to(dtype=torch.float32).contiguous()
        in_features = out_features

    for head, expected_out in _HEAD_OUT_FEATURES.items():
        weight_name = f"{head}.weight"
        bias_name = f"{head}.bias"
        weight = initializers[weight_name]
        bias = initializers[bias_name]
        expected_weight_shape = (expected_out, in_features)
        if tuple(weight.shape) != expected_weight_shape:
            raise OnnxConversionError(
                f"{weight_name}: expected shape {expected_weight_shape}, got {tuple(weight.shape)}"
            )
        if tuple(bias.shape) != (expected_out,):
            raise OnnxConversionError(
                f"{bias_name}: expected shape ({expected_out},), got {tuple(bias.shape)}"
            )
        out[weight_name] = weight.to(dtype=torch.float32).contiguous()
        out[bias_name] = bias.to(dtype=torch.float32).contiguous()

    return out


def convert_onnx_file(onnx_path: str | Path) -> Path:
    """Reads `onnx_path`'s initializers, validates and converts them, and
    writes `<stem>.safetensors` next to it. Returns the written path.
    """
    onnx_path = Path(onnx_path)
    model_proto = onnx.load(str(onnx_path))
    initializers = {
        initializer.name: torch.from_numpy(numpy_helper.to_array(initializer).copy())
        for initializer in model_proto.graph.initializer
    }

    state_dict = convert_state_dict(initializers)

    out_path = onnx_path.with_suffix(".safetensors")
    save_file(state_dict, str(out_path))
    return out_path


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("onnx_paths", nargs="+", help="One or more .onnx files to convert")
    args = parser.parse_args()

    for onnx_path in args.onnx_paths:
        out_path = convert_onnx_file(onnx_path)
        print(f"escrito {out_path}")


if __name__ == "__main__":
    main()
