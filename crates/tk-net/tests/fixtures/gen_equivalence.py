"""Generates the numerical-equivalence fixtures for `tk-net`'s in-process
Rust forward pass (roadmap item 2.1, precondition before writing the Rust
side): a real-architecture network plus a batch of `(input, policy, value,
margin)` cases computed by PyTorch, so Rust's forward pass can be checked
bit-for-bit-close against the reference implementation.

Writes, next to this script:

    equiv_net.safetensors    -- a `PolicyValueMarginNet(hidden=(256, 256))`
                                 (the real architecture, ADR 0016 D3/D6) with
                                 random weights, `state_dict` names.
    equiv_cases.safetensors  -- `inputs` `[256, 237]`, `policy` `[256, 9]`,
                                 `value` `[256, 1]` (after `tanh`), `margin`
                                 `[256, 1]`, computed by the network above in
                                 float32 on CPU (`model.eval()`,
                                 `torch.no_grad()`).
    dummy.safetensors        -- the tiny `PolicyValueMarginNet(hidden=(32,))`
                                 fixture (same architecture family as
                                 `equiv_net.safetensors`, much smaller), the
                                 only network `tk-net`'s own small-network
                                 tests need. The ONNX Runtime backend and its
                                 own throwaway fixture (`dummy.onnx`,
                                 `gen_dummy_onnx.py`) were removed together
                                 by this same roadmap item's later step.

`inputs` in `equiv_cases.safetensors` are 256 real encodings taken from
`data/datasets/kazakh/selfplay-az-gen15.tksp` (the most recent generation at
the time this fixture was written), not synthesised: exercising the forward
pass on inputs it will actually see keeps the fixture representative of the
real one-hot/near-zero sparsity pattern `tk_nnue::encoding::encode` produces
(`crates/tk-nnue/src/encoding.rs`), which a hand-rolled random tensor would
not reproduce.

Determinism: `torch.manual_seed(1048576)` (the project's seed convention,
`docs/adr/0019...`) before building `equiv_net`'s weights; the dataset read
is itself deterministic (always the file's first 256 records in on-disk
order).

Run with:

    uv run --project python/az python crates/tk-net/tests/fixtures/gen_equivalence.py

Requires `data/datasets/kazakh/selfplay-az-gen15.tksp` to exist (not tracked
in git, see `docs/architecture.md`'s note that datasets stay out of git).
Defaults to `<repo root>/data`, i.e. this script's own checkout; pass
`--data-root` to point at a different checkout's `data/` (needed when
running from a worktree that does not carry `data/`, as this fixture was
first generated from one -- see the roadmap 2.1 report for which checkout
was used).

`main()` always rewrites `dummy.safetensors`/`equiv_net.safetensors`/
`equiv_cases.safetensors`, every run, exactly as it did before the residual
feature existed: same seeds, same code, so the bytes it writes are
deterministic and come out byte-identical run after run (verified by `git
status` after regenerating them for roadmap 3.6). Pass `--with-residual` to
*additionally* write the residual-net fixtures below (roadmap 3.6), in a
separate function (`_write_residual_fixtures`) called only then:

    equiv_res_net.safetensors   -- `PolicyValueMarginNet(hidden=(256, 256),
                                    res_blocks=2)` (the champion's own trunk
                                    width, ADR 0016 D3 addendum 2026-09-27),
                                    `torch.manual_seed(1048577)` (a different
                                    seed from the other fixtures', so this
                                    file's bytes cannot be confused with
                                    theirs), with every `fc2` weight/bias
                                    overwritten by small random values
                                    (`normal_(0, 0.05)`) after construction
                                    -- the default zero-init would make every
                                    block the identity map, which would only
                                    exercise the trunk-only code path all
                                    over again; this exercises the residual
                                    sum for real.
    equiv_res_cases.safetensors -- the same 256 real inputs as
                                    `equiv_cases.safetensors`, `policy`/
                                    `value`/`margin` computed by
                                    `equiv_res_net.safetensors` instead.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

import torch
from safetensors.torch import save_file

SEED = 1048576
RESIDUAL_SEED = 1048577
N_CASES = 256
RESIDUAL_HIDDEN = (256, 256)
RESIDUAL_BLOCKS = 2

FIXTURES_DIR = Path(__file__).resolve().parent
REPO_ROOT = FIXTURES_DIR.parents[3]

# `model.py` and `tkformats` are not installed packages of this script's own
# project; run under `python/az`'s environment (`uv run --project python/az
# python ...`), which has both on `sys.path` via its own `pyproject.toml`
# (`model.py` sits next to it) plus the `tk-formats` dependency. Add
# `python/az` explicitly too, in case this script is invoked with a
# different cwd than that project's root.
sys.path.insert(0, str(REPO_ROOT / "python" / "az"))

from model import PolicyValueMarginNet  # noqa: E402

from tkformats.selfplay_dataset import read_tksp  # noqa: E402


def _real_inputs(dataset_path: Path, n: int) -> torch.Tensor:
    """First `n` encoded inputs of `dataset_path`, in on-disk order."""
    data = read_tksp(dataset_path)
    if len(data) < n:
        raise ValueError(f"{dataset_path} has only {len(data)} records, need {n}")
    return torch.from_numpy(data.inputs[:n].copy())


def _write_residual_fixtures(dataset_path: Path) -> None:
    """Writes `equiv_res_net.safetensors`/`equiv_res_cases.safetensors`
    (roadmap 3.6): a small residual network with non-identity blocks (every
    `fc2` weight/bias overwritten by `normal_(0, 0.05)` after construction,
    so the fixture exercises the residual sum, not just the zero-init
    identity every fresh block starts as) and the same 256 real inputs as
    `equiv_cases.safetensors`, evaluated by that network.
    """
    torch.manual_seed(RESIDUAL_SEED)
    net = PolicyValueMarginNet(hidden=RESIDUAL_HIDDEN, res_blocks=RESIDUAL_BLOCKS)
    for block in net.res:
        torch.nn.init.normal_(block.fc2.weight, mean=0.0, std=0.05)
        torch.nn.init.normal_(block.fc2.bias, mean=0.0, std=0.05)
    net.eval()
    state_dict = {
        name: tensor.to(dtype=torch.float32).contiguous() for name, tensor in net.state_dict().items()
    }
    save_file(state_dict, str(FIXTURES_DIR / "equiv_res_net.safetensors"))

    inputs = _real_inputs(dataset_path, N_CASES)
    with torch.no_grad():
        policy, value, margin = net(inputs)

    save_file(
        {
            "inputs": inputs.contiguous(),
            "policy": policy.contiguous(),
            "value": value.contiguous(),
            "margin": margin.contiguous(),
        },
        str(FIXTURES_DIR / "equiv_res_cases.safetensors"),
    )

    print(f"wrote {FIXTURES_DIR / 'equiv_res_net.safetensors'}")
    print(f"wrote {FIXTURES_DIR / 'equiv_res_cases.safetensors'} (inputs from {dataset_path})")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--data-root",
        default=str(REPO_ROOT / "data"),
        help="Root of the data/ tree to read the dataset from (default: this checkout's own data/)",
    )
    parser.add_argument(
        "--with-residual",
        action="store_true",
        help=(
            "Also write equiv_res_net.safetensors/equiv_res_cases.safetensors (roadmap 3.6). "
            "Does not change the pre-existing fixtures' bytes."
        ),
    )
    args = parser.parse_args()
    dataset_path = Path(args.data_root) / "datasets" / "kazakh" / "selfplay-az-gen15.tksp"

    torch.manual_seed(SEED)
    net = PolicyValueMarginNet(hidden=(256, 256))
    net.eval()
    state_dict = {name: tensor.to(dtype=torch.float32).contiguous() for name, tensor in net.state_dict().items()}
    save_file(state_dict, str(FIXTURES_DIR / "equiv_net.safetensors"))

    inputs = _real_inputs(dataset_path, N_CASES)
    with torch.no_grad():
        policy, value, margin = net(inputs)

    save_file(
        {
            "inputs": inputs.contiguous(),
            "policy": policy.contiguous(),
            "value": value.contiguous(),
            "margin": margin.contiguous(),
        },
        str(FIXTURES_DIR / "equiv_cases.safetensors"),
    )

    torch.manual_seed(SEED)
    dummy = PolicyValueMarginNet(hidden=(32,))
    dummy.eval()
    dummy_state_dict = {
        name: tensor.to(dtype=torch.float32).contiguous() for name, tensor in dummy.state_dict().items()
    }
    save_file(dummy_state_dict, str(FIXTURES_DIR / "dummy.safetensors"))

    print(f"wrote {FIXTURES_DIR / 'equiv_net.safetensors'}")
    print(f"wrote {FIXTURES_DIR / 'equiv_cases.safetensors'} (inputs from {dataset_path})")
    print(f"wrote {FIXTURES_DIR / 'dummy.safetensors'}")

    if args.with_residual:
        _write_residual_fixtures(dataset_path)


if __name__ == "__main__":
    main()
