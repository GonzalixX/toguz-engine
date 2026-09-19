# Changelog

Format based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
This project is organized by closed phases (`docs/plans/fase-N.md`), not
semantic versions — each entry summarizes a phase's closing, with the
reference to its plan and to the figures in `experiments/ELO.md`.

## [Unreleased]

Removal of `tk-engine`'s TKP `Threads` option (a `setoption name
Threads` now responds "unknown option"); `tk-play serve`'s server now
limits body size (1 MiB), headers (64, 8 KiB per line) and rejects
`POST` requests with a foreign `Origin` with 403; the `.session.json`'s
`gonzaColor` key and the `.tkn`'s `[White "Gonza"]` header become
`humanColor` — without backward compatibility: the old keys and headers
are no longer read, and the two versioned files from the match against
TogyzQumalaq Pro
(`experiments/results/manual/2026-09-18_vs-togyzqumalaq-pro.session.json`
and the corresponding `.tkn`) were migrated to the new format on this
same branch; `tk-play play --name`'s default name changes from `Gonza`
to `Jugador`; the `release` profile no longer carries `debug = 1` (there
is a `profiling` profile for that); `rust-toolchain.toml` pins 1.98.1;
CRC-32 and `splitmix64` now live in `tk_core::checksum` and
`tk_core::rng`.

## Phase 7 — Measurement cycle and self-play campaign — 2026-09-18

Reproducible measurement protocol (P7-SPRT, ADR 0019) to separate cheap
screening from publishable decisions, and an eight-generation self-play
campaign on `az` with opening and temperature diversity. The eight
acceptance criteria (C1-C8) are met and measured, not assumed. Champion
network `az-p7-gen6`: beats `az-gen7` by +162.3 Elo and
`ab-nnue:nnue=nnue-v3.safetensors` by +131.6 Elo, both at fixed N
without `--sprt`. Detail in `docs/plans/fase-7.md` §Closing.

## Phase 6 — Competitive consolidation — 2026-09-18

Last phase of the brief (`PROJECT_BRIEF.md` §5 does not define any
later one). Opening book (`tk-book`), time management, endgame
tablebases for the real game, and an interface for playing and
analyzing (`bins/tk-play`, with a web board). Of the six acceptance
criteria, four are met with margin (TKP engine with no loss of
strength, with a sign anomaly not fully explained; zero time-forfeit
faults; real-game tablebases generated and verified; opening book that
wins by SPRT after fixing a root-cause bug), one is not met (the
adaptive time manager doesn't win by SPRT and is reverted to the
trivial one) and one remains incomplete due to limits of the external
platform used as a manual anchor. Detail in `docs/plans/fase-6.md`
§Closing.

## Phase 5 — Neural agents via self-play — 2026-09-17

MCTS/UCT baseline, `tk-net` crate (ONNX inference), Gumbel AlphaZero
agent (`az`), self-play in Rust (`bins/tk-selfplay`), and training of
the policy/value/margin network (`python/az`). Only acceptance
criterion met: `az` beats `ab-nnue` at equal real time by SPRT
(+97.1 Elo). Champion network `az-gen7`, generation 7 of a
12-generation campaign (gen 4 to 15). Detail in `docs/plans/fase-5.md`
§Closing.

## Phase 4 — NNUE — 2026-09-16

Input encoding, labeled dataset, and integer quantization (`tk-nnue`),
training in PyTorch (`python/nnue`), and the `ab-nnue` agent. Only
acceptance criterion met: `ab-nnue` beats `ab-classic` by SPRT with
`elo1 = 20` (+194.3 Elo). Detail in `docs/plans/fase-4.md` §Closing.

## Phase 3 — Endgame tablebases via retrograde analysis — 2026-09-16

Canonical index, fixed-point engine, and tablebase file format
(`tk-tablebase`, `bins/tk-tbgen`), with an optional probe integrated
into `tk-search`. Bestemshi solved and verified by two independent
methods for 21 of its 51 layers (`s = 0..20`); the probe measures
+263.4 Elo by SPRT. Kozdatu and the real game were only measured, not
generated (picked back up partly in Phase 6).
Detail in `docs/plans/fase-3.md` §Closing.

## Phase 2 — Classical search engine — 2026-09-14

Fail-soft PVS with iterative deepening and an alternative MTD(f)
(`tk-search`), linear-feature evaluation tuned by Texel/SPSA
(`tk-eval`), TKP protocol (`tk-protocol`, `bins/tk-engine`), and the
`ab` agent. All five brief acceptance criteria are met; the external
anchor criterion was replaced with a third-party AlphaZero engine via a
TKP bridge, since no real reference engine exists for
`togyzkumalak`. Detail in `docs/plans/fase-2.md` §Closing.

## Phase 1 — Arena and baseline agents — 2026-09-13

Minimal evaluation, `random`/`greedy-capture`/`greedy-eval` agents,
arbiter and tournaments with Elo/SPRT statistics (`tk-eval`,
`tk-agents`, `tk-arena`, `tk-arena-cli`). `greedy-capture` beats
`random` by +647.4 Elo by SPRT. Detail in `docs/plans/fase-1.md`.

## Phase 0 — Rules core — 2026-09-13

`tk-core`: board, moves, incremental Zobrist hashing, TK-FEN/TKN
notation, and perft. Perft 1-11 exact across the four rulesets and over
20 M `make`/`unmake` per second, all seven acceptance criteria met.
Detail in `docs/plans/fase-0.md`.
