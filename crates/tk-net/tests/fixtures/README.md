# `tk-net` test fixtures

- `dummy.onnx` / `gen_dummy_onnx.py`: throwaway ONNX network exercising
  `tk-net`'s existing ONNX Runtime wiring. Untouched by roadmap item 2.1;
  removed together with ORT once the in-process Rust forward pass replaces
  it.

- `dummy.safetensors`: the same tiny architecture (`PolicyValueMarginNet(hidden=(32,))`
  from `python/az/model.py`) as `.safetensors`, `state_dict` tensor names,
  for the in-process forward pass's own small-network tests. Regenerate
  with:

  ```
  uv run --project python/az python crates/tk-net/tests/fixtures/gen_equivalence.py --data-root <path to a checkout with data/>
  ```

- `equiv_net.safetensors`: a real-architecture network
  (`PolicyValueMarginNet(hidden=(256, 256))`) with random weights
  (`torch.manual_seed(1048576)`), `state_dict` tensor names. Used together
  with `equiv_cases.safetensors` to check the Rust forward pass
  numerically against PyTorch on the actual architecture, not just the
  tiny dummy one.

- `equiv_cases.safetensors`: `inputs` `[256, 237]` (256 real encodings, the
  first 256 records of `data/datasets/kazakh/selfplay-az-gen15.tksp`),
  `policy` `[256, 9]`, `value` `[256, 1]` (after `tanh`), `margin`
  `[256, 1]`, all computed by `equiv_net.safetensors` in PyTorch, float32,
  CPU, `model.eval()` + `torch.no_grad()`.

  Both `equiv_net.safetensors` and `equiv_cases.safetensors` are regenerated
  together by the same script:

  ```
  uv run --project python/az python crates/tk-net/tests/fixtures/gen_equivalence.py --data-root <path to a checkout with data/>
  ```

  `--data-root` defaults to this checkout's own `data/`; pass it explicitly
  when running from a worktree that does not carry `data/` (datasets stay
  out of git, see `docs/architecture.md`). Regenerating changes both
  files' exact bytes (a different network, hence different outputs) but not
  their shapes or names.
