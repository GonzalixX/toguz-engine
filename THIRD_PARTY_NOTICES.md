# Third-party notices

This project (`toguz-engine`, GPL-3.0-only, see [`LICENSE`](LICENSE)) does
not redistribute third-party code in the repository. The only external
component in use is an AlphaZero engine, cloned separately by whoever
reproduces the measurements into `third_party/alpha_zero_toguz_Qumalaq/`.
It serves as an external strength anchor to measure the engine by SPRT, not
as a dependency of our own code. That directory is outside version control
(see `.gitignore`): there are no third-party files in this repository, only
the bridge that calls it over the TKP protocol (`python/alphazero-bridge/`).

## `alpha_zero_toguz_Qumalaq` (Eraly-ml)

- **Original repository**: [`Eraly-ml/alpha_zero_toguz_Qumalaq`](https://github.com/Eraly-ml/alpha_zero_toguz_Qumalaq).
- **Commit cloned and used in this project's measurements**:
  `1c4faac94d4d936dfb9b728d9c5021b50753825c` (2026-02-18).
- **License**: MIT.
- **Copyright**: (c) 2023 Michael Hu.

MIT license text as it appears in that repository's `LICENSE`:

```
MIT License

Copyright (c) 2023 Michael Hu

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

Where it is used in this repository:

- `python/alphazero-bridge/`: TKP bridge (`docs/tkp-protocol.md`) that
  imports the modules of that clone unmodified, to pit the third-party
  engine against this project's agents in `tk-arena-cli`. Details in
  [`python/alphazero-bridge/USAGE.md`](python/alphazero-bridge/USAGE.md).
- `docs/history/fase-2.md`, `docs/external-contenders.md` and
  `experiments/ELO.md`: Elo measurements of this project's engine against
  that external engine, used as a strength anchor (brief §5, external-anchor
  criterion).

The exact commit and checkpoint used in each measurement are also pinned,
under version control, in `third_party/MANIFEST.md`.
