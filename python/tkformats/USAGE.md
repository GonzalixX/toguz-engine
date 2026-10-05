# `python/tkformats` — Python readers for the on-disk dataset formats

`uv` project with no engine-specific logic: it only reproduces, byte for
byte, the two on-disk formats (`.tkds` for NNUE, `.tksp` for self-play)
whose source of truth is `crates/tk-formats` (ADR 0015 D1, ADR 0016 D5). It
does not train anything
and does not offer any `torch.utils.data.Dataset` wrapper — that is
training-side logic and stays in `python/az` and `python/nnue`, which depend
on this package instead of duplicating its readers.

## Files

| File | Format | Rust source of truth |
| --- | --- | --- |
| `src/tkformats/nnue_dataset.py` | NNUE dataset (ADR 0015 D1) | `crates/tk-formats/src/nnue_dataset.rs` |
| `src/tkformats/selfplay_dataset.py` | Self-play dataset (ADR 0016 D5), versions 1 and 2 | `crates/tk-formats/src/selfplay_dataset.rs` |

Both modules only *read*: a corrupt file, a version mismatch, an unknown
`ruleset_tag`, or a wrong `input_len`/`policy_len` fails here with the same
criterion as in Rust, never in silence.

### `tkformats.nnue_dataset`

- `read_tkds(path) -> TkdsData`: reads a whole `.tkds` NNUE file into NumPy
  arrays (`input`, `eval_score`, `game_result`, `tablebase_value`, with
  `NONE_TABLEBASE_VALUE` as the "absent" sentinel).
- `TkdsData`, `TkdsError`.
- Layout constants: `INPUT_LEN` (237), `FORMAT_VERSION`, `HEADER_LEN` (21),
  `RECORD_LEN`, `NONE_TABLEBASE_VALUE`, `RULESET_NAMES`.

### `tkformats.selfplay_dataset`

- `read_tksp(path) -> TkspData`: reads a whole `.tksp` self-play file,
  accepting both format versions. Version-1 files get
  `game_id=-1`, `root_value=0.0`, `flags=0` filled in and
  `TkspData.has_game_id=False` (see the class docstring).
- `read_tksp_header(path) -> TkspHeader`: header only, without decoding the
  body — used where only `ruleset_tag`/`record_count`/etc. matter.
- `open_tksp_memmap(path, *, verify_checksum=False) -> TkspMemmap`
  (roadmap 3.4): maps the body with `numpy.memmap` instead of decoding it,
  so a caller can hold a window of several files open at once without
  materialising all of them in RAM. `TkspMemmap.gather(indices) -> TkspData`
  decodes only the rows requested; `TkspMemmap.game_ids()` reads only the
  `game_id` column (a single-column strided read), which is all a
  train/validation split needs to decide where to cut. Checksum
  verification defaults to off (computing it touches the whole body
  regardless, which is the cost a memmap is meant to avoid on the common
  path); pass `verify_checksum=True` to check it anyway (streamed in
  fixed-size chunks, `_stream_crc32`, never the whole body in memory at
  once).
- `TkspData`, `TkspHeader`, `TkspMemmap`, `TkspError`.
- Layout constants: `INPUT_LEN` (237), `AZ_INPUT_LEN` (407),
  `SUPPORTED_INPUT_LENS`, `POLICY_LEN` (9), `MAGIC` (`b"TKSP"`),
  `FORMAT_VERSION_V1`/`FORMAT_VERSION_V2`, `SUPPORTED_VERSIONS`,
  `HEADER_LEN` (29), `ROOT_VALUE_SCALE`, `RULESET_NAMES`;
  `record_dtype(version, input_len)` / `record_len(version, input_len)` give
  the record layout for a given width, and `RECORD_LEN_V1`/`RECORD_LEN_V2`
  are those sizes at the base width 237 (990 and 997 bytes).
- **Input width (roadmap 3.8).** A version 2 file's header `input_len` is
  either 237 (the NNUE encoding) or 407 (`AZ_INPUT_LEN`: the self-contained
  `az` encoding, see `docs/az-encoding.md`; not an extension of the 237 one);
  the record size is `input_len * 4 + 9 * 4 + 13` bytes (997 and 1677).
  `tk-selfplay` writes 407-wide files; older 237-wide ones keep loading
  unchanged. Version 1 files are always 237 wide. Any other width is a
  `TkspError`. `TkspData.inputs` and `TkspMemmap.input_len` follow the header.

Neither module offers any dataset windowing or train/validation split:
that lives in `python/nnue/dataset.py` and `python/az/dataset.py`
(`TkspWindow`/`TkspSplit`, roadmap 3.4) respectively, each importing this
package rather than reimplementing its reader.

## How `az` and `nnue` depend on it

`python/az/pyproject.toml` and `python/nnue/pyproject.toml` both declare
`tk-formats` as a dependency resolved to this directory by path:

```toml
[tool.uv.sources]
tk-formats = { path = "../tkformats", editable = true }
```

so `uv sync` in either project installs this package in editable mode from
`python/tkformats`; there is no published package, and no copy of the reader
code in `python/az` or `python/nnue`.

## Installation and tests

```
cd python/tkformats
uv sync
uv run pytest -q
```

`tests/test_nnue_dataset.py` and `tests/test_selfplay_dataset.py` pack
records by hand with `struct`/`zlib` (mirroring the Rust unit tests in
`crates/tk-formats/src/nnue_dataset.rs` and
`crates/tk-formats/src/selfplay_dataset.rs`: round trip, checksum mismatch,
bad version, unknown ruleset, length mismatch) — no compiled binary or
generated dataset is required. `tests/test_selfplay_dataset.py` was moved
here from `python/az/tests/test_dataset.py` when this package was split out;
`python/az`'s own tests now only cover its training-side
`TkspWindow`/`TkspSplit` (roadmap 3.4).
