from __future__ import annotations

import pytest
import torch

from model import (
    AZ_INPUT_LEN,
    POLICY_LEN,
    PolicyValueMarginNet,
    infer_architecture_from_state_dict,
)


def test_forward_shapes_are_batch_by_head_width() -> None:
    torch.manual_seed(0)
    model = PolicyValueMarginNet()
    x = torch.rand(8, AZ_INPUT_LEN)

    policy, value, margin = model(x)

    assert policy.shape == (8, POLICY_LEN)
    assert value.shape == (8, 1)
    assert margin.shape == (8, 1)


def test_forward_runs_with_random_weights_no_exceptions() -> None:
    model = PolicyValueMarginNet()
    x = torch.rand(3, AZ_INPUT_LEN)

    policy, value, margin = model(x)

    assert torch.isfinite(policy).all()
    assert torch.isfinite(value).all()
    assert torch.isfinite(margin).all()


def test_value_head_is_bounded_by_tanh() -> None:
    model = PolicyValueMarginNet()
    x = torch.rand(4, AZ_INPUT_LEN) * 1000.0 - 500.0  # push well outside typical range

    _, value, _ = model(x)

    assert bool((value >= -1.0).all())
    assert bool((value <= 1.0).all())


def test_custom_hidden_widths_are_respected() -> None:
    model = PolicyValueMarginNet(hidden=(16, 8, 8))
    x = torch.rand(2, AZ_INPUT_LEN)

    policy, value, margin = model(x)

    assert model.hidden == (16, 8, 8)
    assert policy.shape == (2, POLICY_LEN)
    assert value.shape == (2, 1)
    assert margin.shape == (2, 1)


def test_infer_architecture_from_state_dict_matches_what_it_was_built_with() -> None:
    for hidden in [(256, 256), (16, 8, 8), (32,)]:
        for res_blocks in [0, 3]:
            model = PolicyValueMarginNet(hidden=hidden, res_blocks=res_blocks)

            assert infer_architecture_from_state_dict(model.state_dict()) == (hidden, res_blocks, AZ_INPUT_LEN)


def test_infer_architecture_from_state_dict_rejects_a_state_dict_with_no_trunk() -> None:
    with pytest.raises(KeyError, match="trunk.0.weight"):
        infer_architecture_from_state_dict({"some.other.tensor": torch.zeros(1)})


def test_infer_architecture_from_state_dict_rejects_a_gap_in_res_indices() -> None:
    torch.manual_seed(0)
    model = PolicyValueMarginNet(hidden=(16,), res_blocks=2)
    state_dict = dict(model.state_dict())
    # Rename block 1 to block 2, leaving a gap at index 1.
    for name in list(state_dict):
        if name.startswith("res.1."):
            state_dict[name.replace("res.1.", "res.2.")] = state_dict.pop(name)

    with pytest.raises(KeyError, match="res"):
        infer_architecture_from_state_dict(state_dict)


def test_zero_res_blocks_has_the_same_state_dict_keys_as_the_old_construction() -> None:
    """`res_blocks = 0` (the default) must not register an empty
    `ModuleList` observably: the key set is exactly what a `hidden=(256,)`
    net built before roadmap 3.6 would have had, no `res.*` keys at all.
    """
    torch.manual_seed(0)
    old_style = PolicyValueMarginNet(hidden=(256,))
    torch.manual_seed(0)
    zero_blocks = PolicyValueMarginNet(hidden=(256,), res_blocks=0)

    assert set(old_style.state_dict().keys()) == set(zero_blocks.state_dict().keys())
    assert not any(name.startswith("res.") for name in zero_blocks.state_dict())


def test_fresh_residual_block_is_the_identity_on_non_negative_input() -> None:
    """A freshly constructed block's `fc2` is zero-initialised, so
    `forward(h) = relu(h + fc2(relu(fc1(h)))) == relu(h) == h` for
    non-negative `h` (the trunk's own final `ReLU` guarantees this in
    practice).
    """
    from model import ResidualBlock

    torch.manual_seed(0)
    block = ResidualBlock(width=16)
    h = torch.rand(4, 16)  # non-negative

    out = block(h)

    assert torch.equal(out, h)
