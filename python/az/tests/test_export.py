from __future__ import annotations

from pathlib import Path

import torch
from safetensors.torch import load_file

from export import export_state_dict
from model import POLICY_LEN, PolicyValueMarginNet
from tkformats.selfplay_dataset import INPUT_LEN


def test_export_produces_the_contract_tk_net_expects(tmp_path: Path) -> None:
    torch.manual_seed(0)
    hidden = (16, 8)
    model = PolicyValueMarginNet(hidden=hidden, input_len=INPUT_LEN)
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


def test_export_carries_residual_block_tensors(tmp_path: Path) -> None:
    """`res_blocks > 0` (roadmap 3.6): the exported `.safetensors` must
    carry the `res.{i}.fc1/fc2.{weight,bias}` tensors and nothing else new.
    """
    torch.manual_seed(0)
    hidden = (16,)
    res_blocks = 3
    model = PolicyValueMarginNet(hidden=hidden, res_blocks=res_blocks, input_len=INPUT_LEN)
    out_path = tmp_path / "residual.safetensors"

    export_state_dict(model.state_dict(), hidden, out_path, res_blocks=res_blocks)

    tensors = load_file(str(out_path))
    expected_names = {
        "trunk.0.weight",
        "trunk.0.bias",
        "policy_head.weight",
        "policy_head.bias",
        "value_head.weight",
        "value_head.bias",
        "margin_head.weight",
        "margin_head.bias",
    }
    for i in range(res_blocks):
        expected_names |= {
            f"res.{i}.fc1.weight",
            f"res.{i}.fc1.bias",
            f"res.{i}.fc2.weight",
            f"res.{i}.fc2.bias",
        }
    assert set(tensors.keys()) == expected_names

    for i in range(res_blocks):
        assert tensors[f"res.{i}.fc1.weight"].shape == (hidden[-1], hidden[-1])
        assert tensors[f"res.{i}.fc2.weight"].shape == (hidden[-1], hidden[-1])
        assert tensors[f"res.{i}.fc1.bias"].shape == (hidden[-1],)
        assert tensors[f"res.{i}.fc2.bias"].shape == (hidden[-1],)


def test_export_checkpoint_round_trips_via_torch_save(tmp_path: Path) -> None:
    """`train_az.py` calls `export_state_dict` straight from an in-memory
    `state_dict`, but `export.export_checkpoint` (the CLI entry point) goes
    through a `.pt` file first -- exercised here so a shape mismatch between
    the two paths is not tested by only one of them.
    """
    from export import export_checkpoint

    torch.manual_seed(2)
    hidden = (16, 8)
    model = PolicyValueMarginNet(hidden=hidden, input_len=INPUT_LEN)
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


def test_export_checkpoint_infers_architecture_from_the_state_dict_not_config(
    tmp_path: Path,
) -> None:
    """`export_checkpoint` infers `(hidden, res_blocks)` from the
    `state_dict`'s own tensor shapes (`infer_architecture_from_state_dict`),
    not from `config` -- a `config["hidden"]`/`config["res_blocks"]` that
    disagrees with the real weights is simply ignored, never causing a
    shape mismatch or silently exporting the wrong architecture.
    """
    from export import export_checkpoint

    torch.manual_seed(4)
    hidden = (16,)
    res_blocks = 2
    model = PolicyValueMarginNet(hidden=hidden, res_blocks=res_blocks, input_len=INPUT_LEN)
    checkpoint_path = tmp_path / "checkpoint.pt"
    torch.save(
        {
            "state_dict": model.state_dict(),
            # Deliberately wrong: the real weights are hidden=(16,),
            # res_blocks=2.
            "config": {"ruleset_tag": 3, "input_len": INPUT_LEN, "hidden": [32], "res_blocks": 0},
        },
        checkpoint_path,
    )

    out_path = tmp_path / "from-checkpoint-mismatched-config.safetensors"
    export_checkpoint(checkpoint_path, out_path)

    tensors = load_file(str(out_path))
    assert tensors["trunk.0.weight"].shape == (16, INPUT_LEN)
    for i in range(res_blocks):
        assert tensors[f"res.{i}.fc1.weight"].shape == (16, 16)


def test_export_checkpoint_honours_a_res_blocks_config(tmp_path: Path) -> None:
    """A `config` carrying `res_blocks` (roadmap 3.6) round-trips through
    `export_checkpoint` via the state dict's own tensor shapes (the config
    itself is no longer read, see the mismatch test above).
    """
    from export import export_checkpoint

    torch.manual_seed(3)
    hidden = (16,)
    res_blocks = 2
    model = PolicyValueMarginNet(hidden=hidden, res_blocks=res_blocks, input_len=INPUT_LEN)
    checkpoint_path = tmp_path / "checkpoint.pt"
    torch.save(
        {
            "state_dict": model.state_dict(),
            "config": {
                "ruleset_tag": 3,
                "input_len": INPUT_LEN,
                "hidden": list(hidden),
                "res_blocks": res_blocks,
            },
        },
        checkpoint_path,
    )

    out_path = tmp_path / "from-checkpoint-residual.safetensors"
    export_checkpoint(checkpoint_path, out_path)

    tensors = load_file(str(out_path))
    for i in range(res_blocks):
        assert tensors[f"res.{i}.fc1.weight"].shape == (hidden[-1], hidden[-1])
