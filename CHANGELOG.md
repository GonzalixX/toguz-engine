# Changelog

Format based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
The single release is 1.0.0 (the v1, 2026-10-10). Before it the project was
organized by closed phases (`docs/history/fase-N.md`): each phase entry
below summarizes a phase's closing, with the reference to its plan and to
the figures in `experiments/ELO.md`.

## [1.0.0] - 2026-10-10

The v1: the engine as shipped, selected by default when the repository's
data is present (ADR 0013 addendum 2026-10-10).

- **Champion**: `az` with `data/nets/kazakh/fb311c-gen20.safetensors` (407
  wide), Gumbel MCTS with MCTS-Solver (result-valued terminals,
  `c_base = 2000`), the champion's own opening book
  (`data/books/kazakh-fb311c-gen20.tkb`) and the real-game tablebases
  (`kazakh`, `s = 0..7`, not versioned). A bare `tk-engine` plays this
  configuration when it finds those files (working directory, then the
  repository root above the executable) and is the classical alpha-beta
  searcher otherwise; `NetFile`/`BookFile`/`TbPath` override it and an empty
  value clears it. `tk-arena` pins them empty for `tkp:` agents and
  `tk-play serve` sends them for every rival level, so no earlier
  measurement changes.
- **Hardware-adaptive defaults** (roadmap 4.8): `Threads` automatic
  (`min(cores, 8)`) and `TreeMB` automatic (half the free RAM); the tree
  uses lazy 12-byte edges (about 180 bytes per simulation).
- **Threads inside one game** (roadmap 4.3): `az:...,threads=N` and the TKP
  option `Threads`, identical to one thread at fixed nodes.
- **Book builder**: `tk-tools book build` with fixed-node searches,
  `--uniform-plies` coverage of the first half-moves and additive `--reuse`
  (`.tkb` format version 2, deterministic play).
- **Arena journal and resume** for long matches.
- **Changes made before the v1** (previously listed as unreleased):
  - `tk-play serve` limits body size (1 MiB) and headers (64, 8 KiB per
    line) and rejects `POST` requests with a foreign `Origin` with 403.
  - The `.session.json`'s `gonzaColor` key and the `.tkn`'s
    `[White "Gonza"]` header become `humanColor`, without backward
    compatibility: the old keys and headers are no longer read, and the two
    versioned files from the match against TogyzQumalaq Pro
    (`experiments/results/manual/2026-09-18_vs-togyzqumalaq-pro.session.json`
    and the corresponding `.tkn`) were migrated to the new format.
  - `tk-play play --name` defaults to `Jugador` (it was `Gonza`).
  - The `release` profile no longer carries `debug = 1` (there is a
    `profiling` profile for that); `rust-toolchain.toml` pins 1.98.1.
  - CRC-32 and `splitmix64` now live in `tk_core::checksum` and
    `tk_core::rng`.
- Figures: `experiments/ELO.md` and the logs it indexes.

## Repository layout — 2026-09-20

Reorganisation from `docs/reviews/2026-09-20-engine-review.md` §5;
decision record in `docs/adr/0022-repository-layout.md`. No behaviour
change; disk formats and TKP untouched (ADR 0021 D7's two exceptions).

- Split `crates/tk-search/src/mcts.rs` (5,194 lines) into a `mcts/`
  module directory (`mod`, `node`, `evaluator`, `options`, `searcher`,
  `gumbel`, `session`, `tests`, `gumbel_tests`); public API unchanged.
- Split `bins/tk-tools/src/main.rs` (1,887 lines) into one module per
  subcommand (`perft`, `tkfen`, `tkn`, `solve`, `dataset`,
  `tablebase_stats`; `book` and `nnue_dataset` already had their own);
  output, flags and exit codes unchanged byte for byte.
- New `tk-clock` crate: `TimeControl`, `ClockManager`,
  `clock_budget`/`clock_budget_trivial` and `estimate_moves_left`, out of
  `tk-arena`'s referee and `tk-protocol`; both re-export/delegate to it.
- Move `tk-play` from `bins/` to `apps/`, with a `lib.rs`/`main.rs` split
  (8,700 lines of Rust plus 4,100 of frontend, not a thin CLI); `apps/*`
  joins the workspace members.
- New `tk-formats` crate and `python/tkformats` package: the NNUE dataset
  format (`tk-nnue::dataset`) and the self-play dataset format
  (`bins/tk-selfplay/src/dataset.rs`) move there verbatim; the duplicated
  Python readers in `python/az` and `python/nnue` are replaced by one
  dependency on `python/tkformats`. Bytes and extensions unchanged.
- Move `experiments/{nets,datasets,tablebases,corpus,configs}` to
  `data/{nets,datasets,tablebases,corpus,eval}` (the `configs` directory
  held evaluation weights, not configuration) and PlayStrategy bot games
  to `data/games/playstrategy/`; `experiments/` now holds only records.
  Add `third_party/MANIFEST.md`, pinning the external anchor's commit.
- Move closed-phase plans from `docs/plans/` to `docs/history/`; split
  `experiments/ELO.md` (3,763 lines) into a 102-line champion ladder plus
  one dated file per measurement in `experiments/log/`; fix Phase 7
  generation 8's recorded pair count (100, per the JSON/CSV, not 431) in
  prose only.
- Move `PROJECT_BRIEF.md` to `docs/history/project-brief.md`, with a note
  at its top naming what superseded each of its parts; README picks up
  its still-live references table and success criteria.

## Phase 7 — Measurement cycle and self-play campaign — 2026-09-18

Reproducible measurement protocol (P7-SPRT, ADR 0019) to separate cheap
screening from publishable decisions, and an eight-generation self-play
campaign on `az` with opening and temperature diversity. The eight
acceptance criteria (C1-C8) are met and measured, not assumed. Champion
network `az-p7-gen6`: beats `az-gen7` by +162.3 Elo and
`ab-nnue:nnue=nnue-v3.safetensors` by +131.6 Elo, both at fixed N
without `--sprt`. Detail in `docs/history/fase-7.md` §Closing.

## Phase 6 — Competitive consolidation — 2026-09-18

Last phase of the brief (`docs/history/project-brief.md` §5 does not define any
later one). Opening book (`tk-book`), time management, endgame
tablebases for the real game, and an interface for playing and
analyzing (`apps/tk-play`, with a web board). Of the six acceptance
criteria, four are met with margin (TKP engine with no loss of
strength, with a sign anomaly not fully explained; zero time-forfeit
faults; real-game tablebases generated and verified; opening book that
wins by SPRT after fixing a root-cause bug), one is not met (the
adaptive time manager doesn't win by SPRT and is reverted to the
trivial one) and one remains incomplete due to limits of the external
platform used as a manual anchor. Detail in `docs/history/fase-6.md`
§Closing.

## Phase 5 — Neural agents via self-play — 2026-09-17

MCTS/UCT baseline, `tk-net` crate (ONNX inference), Gumbel AlphaZero
agent (`az`), self-play in Rust (`bins/tk-selfplay`), and training of
the policy/value/margin network (`python/az`). Only acceptance
criterion met: `az` beats `ab-nnue` at equal real time by SPRT
(+97.1 Elo). Champion network `az-gen7`, generation 7 of a
12-generation campaign (gen 4 to 15). Detail in `docs/history/fase-5.md`
§Closing.

## Phase 4 — NNUE — 2026-09-16

Input encoding, labeled dataset, and integer quantization (`tk-nnue`),
training in PyTorch (`python/nnue`), and the `ab-nnue` agent. Only
acceptance criterion met: `ab-nnue` beats `ab-classic` by SPRT with
`elo1 = 20` (+194.3 Elo). Detail in `docs/history/fase-4.md` §Closing.

## Phase 3 — Endgame tablebases via retrograde analysis — 2026-09-16

Canonical index, fixed-point engine, and tablebase file format
(`tk-tablebase`, `bins/tk-tbgen`), with an optional probe integrated
into `tk-search`. Bestemshi solved and verified by two independent
methods for 21 of its 51 layers (`s = 0..20`); the probe measures
+263.4 Elo by SPRT. Kozdatu and the real game were only measured, not
generated (picked back up partly in Phase 6).
Detail in `docs/history/fase-3.md` §Closing.

## Phase 2 — Classical search engine — 2026-09-14

Fail-soft PVS with iterative deepening and an alternative MTD(f)
(`tk-search`), linear-feature evaluation tuned by Texel/SPSA
(`tk-eval`), TKP protocol (`tk-protocol`, `bins/tk-engine`), and the
`ab` agent. All five brief acceptance criteria are met; the external
anchor criterion was replaced with a third-party AlphaZero engine via a
TKP bridge, since no real reference engine exists for
`togyzkumalak`. Detail in `docs/history/fase-2.md` §Closing.

## Phase 1 — Arena and baseline agents — 2026-09-13

Minimal evaluation, `random`/`greedy-capture`/`greedy-eval` agents,
arbiter and tournaments with Elo/SPRT statistics (`tk-eval`,
`tk-agents`, `tk-arena`, `tk-arena-cli`). `greedy-capture` beats
`random` by +647.4 Elo by SPRT. Detail in `docs/history/fase-1.md`.

## Phase 0 — Rules core — 2026-09-13

`tk-core`: board, moves, incremental Zobrist hashing, TK-FEN/TKN
notation, and perft. Perft 1-11 exact across the four rulesets and over
20 M `make`/`unmake` per second, all seven acceptance criteria met.
Detail in `docs/history/fase-0.md`.
