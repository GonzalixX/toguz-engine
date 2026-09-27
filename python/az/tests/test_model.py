from __future__ import annotations

import pytest
import torch

from model import INPUT_LEN, POLICY_LEN, PolicyValueMarginNet, infer_hidden_from_state_dict


def test_forward_shapes_are_batch_by_head_width() -> None:
    torch.manual_seed(0)
    model = PolicyValueMarginNet()
    x = torch.rand(8, INPUT_LEN)

    policy, value, margin = model(x)

    assert policy.shape == (8, POLICY_LEN)
    assert value.shape == (8, 1)
    assert margin.shape == (8, 1)


def test_forward_runs_with_random_weights_no_exceptions() -> None:
    model = PolicyValueMarginNet()
    x = torch.rand(3, INPUT_LEN)

    policy, value, margin = model(x)

    assert torch.isfinite(policy).all()
    assert torch.isfinite(value).all()
    assert torch.isfinite(margin).all()


def test_value_head_is_bounded_by_tanh() -> None:
    model = PolicyValueMarginNet()
    x = torch.rand(4, INPUT_LEN) * 1000.0 - 500.0  # push well outside typical range

    _, value, _ = model(x)

    assert bool((value >= -1.0).all())
    assert bool((value <= 1.0).all())


def test_custom_hidden_widths_are_respected() -> None:
    model = PolicyValueMarginNet(hidden=(16, 8, 8))
    x = torch.rand(2, INPUT_LEN)

    policy, value, margin = model(x)

    assert model.hidden == (16, 8, 8)
    assert policy.shape == (2, POLICY_LEN)
    assert value.shape == (2, 1)
    assert margin.shape == (2, 1)


def test_infer_hidden_from_state_dict_matches_the_widths_it_was_built_with() -> None:
    for hidden in [(256, 256), (16, 8, 8), (32,)]:
        model = PolicyValueMarginNet(hidden=hidden)

        assert infer_hidden_from_state_dict(model.state_dict()) == hidden


def test_infer_hidden_from_state_dict_rejects_a_state_dict_with_no_trunk() -> None:
    with pytest.raises(KeyError, match="trunk.0.weight"):
        infer_hidden_from_state_dict({"some.other.tensor": torch.zeros(1)})
