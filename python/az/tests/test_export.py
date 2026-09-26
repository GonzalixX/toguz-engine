from __future__ import annotations

from pathlib import Path

import torch
from safetensors.torch import load_file

from export import export_state_dict
from model import INPUT_LEN, POLICY_LEN, PolicyValueMarginNet


def test_export_produces_the_contract_tk_net_expects(tmp_path: Path) -> None:
    torch.manual_seed(0)
    hidden = (16, 8)
    model = PolicyValueMarginNet(hidden=hidden)
    out_path = tmp_path / "tiny.safetensors"

    export_state_dict(model.state_dict(), hidden, out_path)

    assert out_path.exists()
    tensors = load_file(str(out_path))

    expected_names = {
        "trunk.0.weight",
        "trunk.0.bias",
        "trunk.2.weight",
        "trunk.2.bias",
        "policy_head.weight",
        "policy_head.bias",
        "value_head.weight",
        "value_head.bias",
        "margin_head.weight",
        "margin_head.bias",
    }
    assert set(tensors.keys()) == expected_names

    assert tensors["trunk.0.weight"].shape == (hidden[0], INPUT_LEN)
    assert tensors["trunk.0.bias"].shape == (hidden[0],)
    assert tensors["trunk.2.weight"].shape == (hidden[1], hidden[0])
    assert tensors["trunk.2.bias"].shape == (hidden[1],)

    assert tensors["policy_head.weight"].shape == (POLICY_LEN, hidden[-1])
    assert tensors["policy_head.bias"].shape == (POLICY_LEN,)
    assert tensors["value_head.weight"].shape == (1, hidden[-1])
    assert tensors["value_head.bias"].shape == (1,)
    assert tensors["margin_head.weight"].shape == (1, hidden[-1])
    assert tensors["margin_head.bias"].shape == (1,)

    for tensor in tensors.values():
        assert tensor.dtype == torch.float32
        assert tensor.is_contiguous()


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

    out_path = tmp_path / "from-checkpoint.safetensors"
    export_checkpoint(checkpoint_path, out_path)

    assert out_path.exists()
    tensors = load_file(str(out_path))
    assert tensors["policy_head.weight"].shape == (POLICY_LEN, hidden[-1])
