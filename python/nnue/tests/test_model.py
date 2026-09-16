from __future__ import annotations

import torch

from model import INPUT_LEN, Nnue


def test_forward_shape_is_batch_by_one() -> None:
    torch.manual_seed(0)
    model = Nnue()
    x = torch.rand(8, INPUT_LEN)

    y = model(x)

    # model.py documents this choice: forward returns (B, 1), not (B,).
    # train_nnue.py squeezes the last dim itself before comparing against
    # the (B,)-shaped dataset labels.
    assert y.shape == (8, 1)


def test_forward_runs_with_random_weights_no_exceptions() -> None:
    model = Nnue()
    x = torch.rand(3, INPUT_LEN)

    y = model(x)

    assert torch.isfinite(y).all()


def test_hidden_activations_are_clipped_to_unit_interval() -> None:
    model = Nnue()
    x = torch.rand(4, INPUT_LEN) * 1000.0 - 500.0  # push well outside [0, 1]

    h1 = model._clipped_relu(model.fc1(x))

    assert bool((h1 >= 0.0).all())
    assert bool((h1 <= 1.0).all())
