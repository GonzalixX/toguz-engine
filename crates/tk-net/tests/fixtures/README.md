# `tk-net` test fixtures

- `dummy.safetensors`: a tiny architecture (`PolicyValueMarginNet(hidden=(32,))`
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
  out of git, see `docs/architecture.md`). `main()` always rewrites these
  two, and `dummy.safetensors`, every run: same seeds, same code, so
  regenerating them is a no-op on their bytes (deterministic weights, the
  same 256 records read in the same on-disk order).

- `equiv_res_net.safetensors`/`equiv_res_cases.safetensors` (roadmap 3.6):
  the same idea as `equiv_net.safetensors`/`equiv_cases.safetensors`, but
  for a network with residual blocks after the trunk --
  `PolicyValueMarginNet(hidden=(256, 256), res_blocks=2)` (the champion's
  own trunk width, ADR 0016 D3 addendum 2026-09-27), `torch.manual_seed(1048577)`
  (a different seed, so its bytes are never confused with the other
  fixtures'), with every `fc2` weight/bias overwritten by `normal_(0, 0.05)`
  after construction so the fixture exercises the residual sum for real, not
  just the identity map a fresh block starts as. `equiv_res_cases.safetensors`
  carries the same 256 real inputs as `equiv_cases.safetensors`, evaluated
  by `equiv_res_net` instead.

  `gen_equivalence.py`'s `main()` always rewrites `equiv_net.safetensors`/
  `equiv_cases.safetensors`/`dummy.safetensors` regardless of this flag
  (their bytes are independent of the residual feature, see above); pass
  `--with-residual` to *additionally* write these two:

  ```
  uv run --project python/az python crates/tk-net/tests/fixtures/gen_equivalence.py --data-root <path to a checkout with data/> --with-residual
  ```
