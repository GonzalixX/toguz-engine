from __future__ import annotations

from pathlib import Path

import onnx
import torch

from export import export_state_dict
from model import INPUT_LEN, POLICY_LEN, PolicyValueMarginNet


def test_export_produces_the_contract_tk_net_expects(tmp_path: Path) -> None:
    torch.manual_seed(0)
    hidden = (16, 8)
    model = PolicyValueMarginNet(hidden=hidden)
    out_path = tmp_path / "tiny.onnx"

    export_state_dict(model.state_dict(), hidden, out_path)

    assert out_path.exists()
    model_proto = onnx.load(str(out_path))
    onnx.checker.check_model(model_proto)

    graph = model_proto.graph
    assert [inp.name for inp in graph.input] == ["input"]
    assert [out.name for out in graph.output] == ["policy", "value", "margin"]

    def dims(value_info) -> list[str | int]:
        shape = value_info.type.tensor_type.shape
        result: list[str | int] = []
        for d in shape.dim:
            if d.dim_param:
                result.append(d.dim_param)
            else:
                result.append(d.dim_value)
        return result

    input_dims = dims(graph.input[0])
    assert len(input_dims) == 2
    assert isinstance(input_dims[0], str)  # dynamic batch axis
    assert input_dims[1] == INPUT_LEN

    policy_dims = dims(graph.output[0])
    assert isinstance(policy_dims[0], str)
    assert policy_dims[1] == POLICY_LEN

    value_dims = dims(graph.output[1])
    assert isinstance(value_dims[0], str)
    assert value_dims[1] == 1

    margin_dims = dims(graph.output[2])
    assert isinstance(margin_dims[0], str)
    assert margin_dims[1] == 1


def test_export_checkpoint_round_trips_via_torch_save(tmp_path: Path) -> None:
    """`train_az.py` calls `export_state_dict` straight from an in-memory
    `state_dict`, but `export.export_checkpoint` (the CLI entry point) goes
    through a `.pt` file first -- exercised here so a shape mismatch between
    the two paths is not tested by only one of them.
    """
    from export import export_checkpoint

    torch.manual_seed(2)
    hidden = (16, 8)
    model = PolicyValueMarginNet(hidden=hidden)
    checkpoint_path = tmp_path / "checkpoint.pt"
    torch.save(
        {
            "state_dict": model.state_dict(),
            "config": {"ruleset_tag": 3, "input_len": INPUT_LEN, "hidden": list(hidden)},
        },
        checkpoint_path,
    )

    out_path = tmp_path / "from-checkpoint.onnx"
    export_checkpoint(checkpoint_path, out_path)

    assert out_path.exists()
    onnx.checker.check_model(onnx.load(str(out_path)))
