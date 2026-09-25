from __future__ import annotations

from pathlib import Path

import torch
from safetensors.torch import load_file

from export import export_state_dict
from model import PolicyValueMarginNet
from onnx_to_safetensors import convert_onnx_file


def test_convert_onnx_file_recovers_the_exact_state_dict(tmp_path: Path) -> None:
    torch.manual_seed(1)
    hidden = (32,)
    model = PolicyValueMarginNet(hidden=hidden)
    onnx_path = tmp_path / "net.onnx"

    export_state_dict(model.state_dict(), hidden, onnx_path)

    out_path = convert_onnx_file(onnx_path)
    assert out_path == onnx_path.with_suffix(".safetensors")
    assert out_path.exists()

    converted = load_file(str(out_path))
    expected = model.state_dict()
    assert set(converted.keys()) == set(expected.keys())
    for name, tensor in expected.items():
        assert torch.equal(converted[name], tensor.to(dtype=torch.float32).contiguous())


def test_export_state_dict_writes_a_safetensors_file_matching_the_state_dict(tmp_path: Path) -> None:
    torch.manual_seed(3)
    hidden = (32,)
    model = PolicyValueMarginNet(hidden=hidden)
    onnx_path = tmp_path / "net.onnx"

    export_state_dict(model.state_dict(), hidden, onnx_path)

    safetensors_path = onnx_path.with_suffix(".safetensors")
    assert safetensors_path.exists()

    written = load_file(str(safetensors_path))
    expected = model.state_dict()
    assert set(written.keys()) == set(expected.keys())
    for name, tensor in expected.items():
        assert torch.equal(written[name], tensor.to(dtype=torch.float32).contiguous())
