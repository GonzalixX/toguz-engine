[![CI](https://github.com/GonzalixX/toguz-engine/actions/workflows/ci.yml/badge.svg)](https://github.com/GonzalixX/toguz-engine/actions/workflows/ci.yml)

# Toguz Korgooly

Versión en español: [`README.md`](README.md).

A rules, search and learning engine for Toguz Korgool (Kyrgyz) /
Togyzqumalaq (Kazakh), a traditional Central Asian mancala game.

## The game

Two rows of 9 pits ("otau") plus two stores ("kazan"), played with seeds or
small stones ("kumalak"/"korgool"). Each player empties one of their pits
and sows counter-clockwise, one stone per pit; capturing the opponent's
stones and creating a "tuzdik" (a sacred pit that collects stones every
turn) are the two ways to score. Whoever collects **82 or more of the 162**
stones in play wins (81–81 is a draw). The project also implements two
reduced variants, `kozdatu` (7×7) and `bestemshi` (5×5, no tuzdik,
solvable in principle — 21 of its 51 layers are solved so far, see Phase 3
below).

Rules as actually implemented, with their configuration knobs:
[`docs/rules-kazakh.md`](docs/rules-kazakh.md),
[`docs/rules-kyrgyz.md`](docs/rules-kyrgyz.md) (`Ruleset::kyrgyz()` is
field-for-field identical to `kazakh()` today). Open rules questions,
implemented with a documented default pending a federation ruling:
[`docs/rules-open-questions.md`](docs/rules-open-questions.md) — eight of
nine are still open; two of them would force redoing perft, tablebases, the
network and the book if closed the other way from today's default.

## Project direction

Goal: the **strongest open engine in the world** for this game, aimed at
the 2028 World Nomad Games in Kazan. Full vision, decisions already made
and phase plan in [`PROJECT_BRIEF.md`](PROJECT_BRIEF.md) (Spanish).

Working principles:

- Rust core, no heavy dependencies, no `unsafe` except one measured and
  justified hot path.
- Python only for training networks (PyTorch); the core, search, tablebases
  and self-play are Rust.
- Nothing gets optimized without measuring with `criterion` first; no
  strength improvement lands without passing an SPRT against the reference
  version.
- One ADR per relevant design decision, in `docs/adr/`; ADRs are never
  rewritten, only appended to with dated addenda.

## Status by phase

All eight phases are closed. Full detail, criteria and figures are in
[`experiments/ELO.md`](experiments/ELO.md) and each `docs/plans/fase-N.md`
§Cierre (Spanish; that's where the source of truth lives).

| Phase | What it builds | Closed | Result |
| --- | --- | --- | --- |
| 0 | Rules core (`tk-core`): board, moves, Zobrist, TK-FEN/TKN, perft | 2026-09-13 | 7/7 criteria met |
| 1 | Arena and baseline agents (`tk-eval`, `tk-agents`, `tk-arena`) | 2026-09-13 | 6/6 criteria met |
| 2 | Classical search engine (`tk-search` PVS/MTD(f), TKP protocol, `tk-engine`, agent `ab`) | 2026-09-14 | 5/5 met; external anchor beaten in all three time controls measured |
| 3 | Retrograde-analysis endgame tablebases (`tk-tablebase`, `tk-tbgen`) | 2026-09-16 | Bestemshi `s = 0..20` of 51 layers solved and cross-checked; probe +263.4 Elo by SPRT |
| 4 | NNUE (`tk-nnue`, `python/nnue`, agent `ab-nnue`) | 2026-09-16 | `ab-nnue` +194.3 Elo over `ab-classic` (SPRT) |
| 5 | Self-play neural agents: MCTS/UCT baseline, Gumbel AlphaZero (`tk-net`, `tk-selfplay`, `python/az`, agent `az`) | 2026-09-17 | `az` +97.1 Elo over `ab-nnue` at equal wall-clock time (SPRT) |
| 6 | Competitive consolidation: opening book (`tk-book`), time management, real-game tablebases, UI (`tk-play`) | 2026-09-18 | 4 of 6 criteria met with margin, 2 not (adaptive clock manager, manual external anchor) |
| 7 | Two-stage measurement protocol and directed network improvement campaign (ADR 0019) | 2026-09-18 | 8/8 own criteria (C1-C8) met; new champion network `az-p7-gen6` |

The brief only defines phases 0-6; Phase 7 set its own criteria after
noticing that screening-stage SPRT numbers were being read as final
strength measurements. Its protocol in one line (ADR 0019 D3): a cheap
screening stage with SPRT, then a fixed-pair-count decision stage without
`--sprt` — the only one that now enters `experiments/ELO.md`. Consequence:
every headline figure before Phase 7 that came from an `--sprt` run
(+194.3 in Phase 4, +97.1 in Phase 5, +372.2 for the book, +350.3/+707.5 at
the Phase 6 close) is an optimistic estimate from optional stopping, not a
wrong decision — none of them have been recomputed.

The champion (`az-p7-gen6.onnx`) beats the previous champion (`az-gen7`) by
**+162.3 Elo** [+144.9, +180.5] and `ab-nnue` by **+131.6 Elo**
[+112.4, +151.6], both at 600 pairs, `movetime=100`, fixed N, no `--sprt`
(`experiments/ELO.md` §"Fase 7 — Bloque E"). The full "champion" measurement
(network + tablebases + book vs. every project agent and the external
anchor, +350.3 / +707.5 Elo) was done at the Phase 6 close with `az-gen7`
and has **not** been repeated with `az-p7-gen6`.

## What the brief promised and still isn't there

- No measurement at an official clock control (hours per player, or 7-min
  blitz).
- Endgame tablebases aren't published; they have to be regenerated locally.
- The Kyrgyz ruleset (`Ruleset::kyrgyz()`, identical to `kazakh()` today)
  hasn't been measured on its own, e.g. for the Nomad Games.
- No games or Elo against human players, beyond a single hand-played win
  against a strong commercial app (see below).
- No session against Shambayev's program, the only inventoried but
  unreached external candidate (`docs/contendientes-externos.md`, Spanish).
- Experiments aren't versioned as one-command-reproducible YAML files, as
  the brief's methodology section asks for.
- The engine is single-threaded per search, with no batched GPU inference
  and no pondering.
- A **+62.0 Elo anomaly** of the TKP engine over the in-process agent, same
  network, same control, remains unexplained.

## Getting started

Rust via `rustup` (`rust-toolchain.toml` pins `1.98.1` + `rustfmt`/`clippy`);
[`uv`](https://docs.astral.sh/uv/) for the `python/` projects (training and
the AlphaZero bridge).

Two non-obvious requirements:

- Building any binary that links `tk-net` (`tk-tools`, `tk-arena-cli`,
  `tk-engine`, `tk-selfplay`) **downloads ONNX Runtime during `cargo
  build`** (the `ort` crate's `download-binaries` feature). Needs internet
  on first build.
- On **Windows** you need a modern MSVC toolchain or `ort` fails to link
  (see [`docs/architecture.md`](docs/architecture.md), Spanish, for the
  exact fix that worked).

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --message-format=short -- -D warnings
cargo test --workspace --quiet
cargo bench --workspace --no-run
cargo build --release -p tk-tools -p tk-arena-cli -p tk-engine -p tk-tbgen -p tk-selfplay -p tk-play
```

Full CLI reference (subcommands, options, examples — Spanish):
[`docs/cli.md`](docs/cli.md).

## Playing against the engine

The fastest way to play is `tk-play`'s web board. Right after cloning, with
no extra artifacts:

```sh
cargo build --release -p tk-play -p tk-engine
./target/release/tk-play serve --engine ./target/release/tk-engine
```

This prints a URL on `127.0.0.1` only (never `0.0.0.0`: it's a local
single-user tool, not a network service) — open it by hand, it doesn't open
your browser for you. Run it **from the repository root**: network/book/
tablebase discovery uses the current working directory, with no option to
point elsewhere.

Or talk to the engine directly over the TKP protocol:

```sh
printf 'tkp\nnewgame\nposition startpos\ngo depth 6\nquit\n' | ./target/release/tk-engine
```

## Models included

Trained models ship **in the repository**, so you can pick the neural or
NNUE levels in `tk-play serve` right after cloning, with no training step:

| File | What it is |
| --- | --- |
| `experiments/nets/kazakh/az-p7-gen6.onnx` | **Current champion network** (Phase 7) |
| `experiments/nets/kazakh/az-gen7.onnx` | Previous champion (Phase 5/6); the one behind the full Phase 6 "champion" measurement |
| `experiments/nets/kazakh/az-gen4..az-gen15.onnx` | Full Phase 5/6 self-play generational line (12 generations) |
| `experiments/nets/kazakh/az-p7-gen1..az-p7-gen8.onnx` | Full Phase 7 improvement-campaign generational line (8 generations, including gated rejects) |
| `experiments/nets/kazakh/nnue-v3.safetensors` | The NNUE network from Phase 4, used by agent `ab-nnue` |
| `data/books/kazakh-az-gen7-book-fixed.tkb` | The opening book, built on `az-gen7` (no book exists yet for `az-p7-gen6`) |

What's **not** in the repository: endgame tablebases (gigabytes on disk),
regenerate with `tk-tbgen`; self-play datasets, regenerate with
`tk-selfplay`. See [`README.md`](README.md) for exact commands (Spanish).

## Documentation map

Project documentation is written in Spanish; code and doc comments are in
English. Start with [`PROJECT_BRIEF.md`](PROJECT_BRIEF.md) (vision and
phase plan), [`docs/architecture.md`](docs/architecture.md) (per-crate
architecture) and [`docs/plans/`](docs/plans) (each phase's plan and
closure). The full documentation index is in [`README.md`](README.md)
§"Dónde está documentado qué".

## License

This project is published under **GPL-3.0-only**; full text in
[`LICENSE`](LICENSE). The third-party AlphaZero engine used as an external
strength anchor is cloned separately by whoever reproduces those
measurements, in `third_party/alpha_zero_toguz_Qumalaq/`, and is **not**
redistributed in this repository. It's a fork of Eraly-ml
(`https://github.com/Eraly-ml/alpha_zero_toguz_Qumalaq`, commit
`1c4faac94d4d936dfb9b728d9c5021b50753825c`, 2026-02-18), MIT-licensed,
copyright (c) 2023 Michael Hu. Full attribution in
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
