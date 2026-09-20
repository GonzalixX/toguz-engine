"""Python readers for the on-disk dataset formats written by Rust (`.tkds`
for NNUE, `.tksp` for self-play).

Two independent formats, one per submodule:

- [`tkformats.nnue_dataset`][]: the NNUE training dataset (ADR 0015 D1),
  written by `crates/tk-formats/src/nnue_dataset.rs` (via
  `bins/tk-tools`'s `nnue-dataset` subcommand).
- [`tkformats.selfplay_dataset`][]: the self-play dataset (ADR 0016 D5),
  written by `crates/tk-formats/src/selfplay_dataset.rs` (via
  `bins/tk-selfplay`).

Neither submodule reinterprets its format: each reproduces, byte for byte,
the header/CRC-32/record layout its Rust counterpart writes, so a corrupt or
mismatched file fails here with the same criterion as in Rust, never in
silence. This package only *reads*; training-side logic (train/validation
splitting, windowing across several generations, `torch.utils.data.Dataset`
wrappers) lives in `python/az` and `python/nnue`, which depend on this
package rather than duplicating its readers.
"""

from __future__ import annotations
