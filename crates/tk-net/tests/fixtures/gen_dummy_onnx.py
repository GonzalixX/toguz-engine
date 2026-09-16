"""Generates the throwaway fixture network `dummy.onnx` for `tk-net`'s tests
(Fase 5, Paso 2, ADR 0016 D3).

This is NOT the real policy/value/margin network (that is Fase 5, Paso 6,
coordinated with the parallel training session): it is a tiny MLP with fixed
random weights, only shaped correctly (input `"input"` of
`[batch, INPUT_LEN]`, outputs `"policy"`/`"value"`/`"margin"` named and
shaped exactly as ADR 0016 D3 fixes), used to exercise `tk-net`'s load +
batched inference wiring in `tests/`.

Ad-hoc script, not a `uv` project (no `pyproject.toml` here on purpose --
`python/nnue/` and the parallel training session are not touched by this
Paso). Run with:

    uv run --with torch --with onnx crates/tk-net/tests/fixtures/gen_dummy_onnx.py

Regenerating this fixture changes `dummy.onnx`'s bytes (and therefore the
exact float outputs `tk-net`'s tests compare against `evaluate` vs.
`evaluate_batch`), but not its shape contract -- the tests only assert
finiteness and batch/single consistency, not specific values, so
regenerating is safe.
"""

from pathlib import Path

import torch
from torch import nn

INPUT_LEN = 237  # tk_nnue::encoding::INPUT_LEN
HIDDEN = 32
MAX_PITS_PER_SIDE = 9  # tk_core::MAX_PITS_PER_SIDE


class DummyPolicyValueMarginNet(nn.Module):
    """`INPUT_LEN -> HIDDEN -> {policy: 9, value: 1 (tanh), margin: 1}`."""

    def __init__(self) -> None:
        super().__init__()
        self.trunk = nn.Linear(INPUT_LEN, HIDDEN)
        self.policy_head = nn.Linear(HIDDEN, MAX_PITS_PER_SIDE)
        self.value_head = nn.Linear(HIDDEN, 1)
        self.margin_head = nn.Linear(HIDDEN, 1)

    def forward(self, x: torch.Tensor):
        h = torch.relu(self.trunk(x))
        policy = self.policy_head(h)
        value = torch.tanh(self.value_head(h))
        margin = self.margin_head(h)
        return policy, value, margin


def main() -> None:
    torch.manual_seed(0)
    model = DummyPolicyValueMarginNet()
    model.eval()

    dummy_input = torch.zeros(1, INPUT_LEN, dtype=torch.float32)
    out_path = Path(__file__).resolve().parent / "dummy.onnx"

    torch.onnx.export(
        model,
        (dummy_input,),
        str(out_path),
        input_names=["input"],
        output_names=["policy", "value", "margin"],
        dynamic_axes={
            "input": {0: "batch"},
            "policy": {0: "batch"},
            "value": {0: "batch"},
            "margin": {0: "batch"},
        },
        opset_version=17,
        dynamo=False,
    )
    print(f"wrote {out_path}")


if __name__ == "__main__":
    main()
