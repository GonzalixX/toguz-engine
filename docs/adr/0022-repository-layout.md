# ADR 0022 — Repository layout

- **Status:** Accepted
- **Date:** 2026-09-20
- **Phase:** post-7 / repository health

## Current status (2026-09-20)

D1-D7 stand as decided. D4's deferred question is closed the same
evening (dated addendum below): the self-play dataset gets its own
`.tksp` extension, decided in `docs/adr/0016-mcts-gumbel-alphazero.md`'s
dated addendum; NNUE datasets keep `.tkds`. The other open question,
whether `tk_clock`'s `TimeControl` and `apps/tk-play`'s own should
merge, is unchanged and stays in §"What this ADR does not resolve".

## Context

`docs/reviews/2026-09-20-engine-review.md` §5 found the repository's
organisation had drifted from the code it describes: two 5,000+/1,800+
line files each doing the job of several modules
(`crates/tk-search/src/mcts.rs`, `bins/tk-tools/src/main.rs`); an
application (`tk-play`, 8,700 lines of Rust plus 4,100 of frontend)
living under `bins/` next to genuinely thin CLIs; time-control logic
duplicated between `tk-arena` and `tk-protocol`; a dataset format
duplicated between `tk-nnue` and `bins/tk-selfplay`, and its Python
reader duplicated again between `python/az` and `python/nnue`;
`experiments/` mixing generated data (trained networks, tablebases,
datasets) with the records about them (measurement logs, campaign
notebooks); and closed-phase plans sitting in `docs/plans/` alongside
the handful of plans still open. None of this touches game rules or a
public contract that brief §1 reserves for discussion — it is
repository organisation, ADR 0021's territory extended to the same
kind of decision.

## Options considered

- **Leave it and document the drift.** Rejected: the two oversized files
  were already hard to review in one pass, and the duplicated formats
  had drifted (two Python readers for the same on-disk layout is exactly
  the kind of drift ADR 0021 D7 exists to prevent).
- **Reorganise now, in one review-driven pass, ADR first.** Chosen: the
  review already did the analysis; turning it into seven independent
  refactor commits same-day, each with its own scope, kept every commit
  reviewable and bisectable.

## Decision

- **D1 — Three tiers: `crates/`, `bins/`, `apps/`.** `crates/` are
  libraries with no `main.rs` and no CLI parsing. `bins/` are thin CLIs
  over the crates. `apps/` are applications with their own UI or
  long-lived state; today only `tk-play`, moved here from `bins/` once
  it reached 8,700 lines of Rust plus 4,100 of frontend — an
  application, not a thin CLI, with `lib.rs` declaring its modules and
  a 221-line `main.rs` left with only `clap` and dispatch. `"apps/*"`
  joins the workspace members alongside `"crates/*"` and `"bins/*"`.
- **D2 — `data/` is for what a binary reads or writes; `experiments/`
  is for records.** Trained networks, datasets, tablebases, opening
  books, evaluation weight sets and recorded bot games moved from
  `experiments/{nets,datasets,tablebases,corpus,configs}` and
  `data/games/playstrategy/` (the last previously nested inside the
  bot's own project directory) to `data/{nets,datasets,tablebases,
  corpus,eval,games}`. `experiments/` keeps only the champion ladder,
  dated measurement logs and campaign notebooks — nothing a binary
  consumes as input or produces as its primary output.
- **D3 — `tk-clock` owns time control.** `TimeControl` and
  `ClockManager` (and the `clock_budget`/`clock_budget_trivial`/
  `estimate_moves_left` formulas) moved out of `tk-arena`'s referee and
  `tk-protocol`'s message module, which had each accumulated their own
  copy, into a new crate depending only on `tk-core`. Both re-export
  the same API under its original names.
- **D4 — `tk-formats` and `python/tkformats` own the dataset formats.**
  The NNUE dataset format (`tk-nnue::dataset`) and the self-play dataset
  format (`bins/tk-selfplay/src/dataset.rs`) moved verbatim into a new
  `crates/tk-formats`, and their two independently-duplicated Python
  readers (in `python/az` and `python/nnue`) were unified into a new
  `python/tkformats` package that both depend on by path. Bytes,
  extensions and version numbers are unchanged; splitting the self-play
  format onto its own `.tksp` extension (today both formats are
  `.tkds`, distinguished only by the `TKSP` magic) is deferred — a
  disk-format change, one of ADR 0021 D7's two exceptions, needs
  Gonza's call (`docs/roadmap.md` §7).
- **D5 — `docs/history/` for closed phases, `experiments/log/` for
  dated measurements, one screen for the champion ladder.**
  `docs/plans/fase-0..7.md` moved to `docs/history/`, leaving
  `docs/plans/` with only the plans still open.
  `experiments/ELO.md` (3,763 lines, no single view of the current
  state) was split into a 102-line champion ladder and index, with
  every dated measurement moved verbatim to its own file in
  `experiments/log/`, headings preserved so existing citations by
  heading keep resolving after the path change.
- **D6 — `third_party/MANIFEST.md` pins the external anchor's
  commit.** `third_party/` is fully gitignored (ADR 0013); nothing
  recorded, in version control, which commit and checkpoint of
  `alpha_zero_toguz_Qumalaq` actually produced the measurements in
  `experiments/ELO.md`. This file now does.
- **D7 — a module past ~1,500 lines becomes a directory.** Applied to
  `crates/tk-search/src/mcts.rs` (5,194 lines → a `mcts/` directory of
  nine files) and `bins/tk-tools/src/main.rs` (1,887 → 457 lines, one
  file per subcommand). No change to public APIs, output, flags or exit
  codes in either case.

## Consequences

- `docs/architecture.md`, `CLAUDE.md`, `docs/cli.md`, `README.md` and
  `CHANGELOG.md` are updated in the same effort as this ADR, including
  every citation to a path that moved.
- ADR 0015 (dataset module), ADR 0016 (D1, D5) and ADR 0017 (clock
  managers) get dated addenda pointing here, since D3 and D4 relocate
  code their original decisions specified; the decisions themselves are
  unchanged.
- `docs/roadmap.md` §9's code-quality backlog loses the three items D1
  and D7 close (splitting `tk-tools`/`mcts.rs`, `tk-play` as its own
  app, a shared Python package for dataset readers); the `.tksp`
  extension split moves to §7, waiting on Gonza.
- No disk format changed, and TKP is untouched: both of ADR 0021 D7's
  exceptions to "no backward compatibility" were respected — this ADR
  moves code and documents, not bytes on disk or wire format.

## What this ADR does not resolve

Whether the self-play dataset should get its own `.tksp` extension
(D4) and whether the two `TimeControl` implementations (`tk_clock`'s
and `apps/tk-play`'s own, deliberately smaller one) should ever merge
are both left open, the first explicitly pending Gonza, the second
because the two serve different call sites with different needs, not
because it is unresolved.

## Addendum (2026-09-20, later) — D4's deferred question is closed: the self-play dataset gets its own `.tksp` extension

Gonza's call, the same evening: split it. The self-play dataset format
(`crates/tk-formats::selfplay_dataset`, ADR 0016 D5) moves from the
`.tkds` extension it shared with the NNUE dataset format
(`crates/tk-formats::nnue_dataset`, ADR 0015 D1) onto its own `.tksp`
extension. Bytes, header layout, record layout and the `TKSP` magic
are all unchanged — this is a rename of the file suffix, not a
disk-format change to either format's content, though it falls under
ADR 0021 D7's disk-format exception because it changes what a file on
disk is named and any glob that matches it by extension. Full decision
recorded in `docs/adr/0016-mcts-gumbel-alphazero.md`'s dated addendum,
since D5 (the format itself) lives there; this addendum only closes
the question D4 deferred. `docs/roadmap.md` §9's code-quality backlog
entry stops waiting on Gonza; `docs/architecture.md` is updated the
same session. Renaming the
already-generated `.tkds` self-play files on disk to `.tksp`, if any
exist worth keeping, is separate implementation work, not part of this
decision.

## Addendum (2026-10-05) — the `TimeControl` question is closed: one implementation

`apps/tk-play` now uses `tk_clock::TimeControl` and its parser; its own
enum and `--tc` parser in `apps/tk-play/src/tc.rs` are deleted (roadmap
§9 code-quality backlog). The reason they were kept apart no longer
holds: `tk-clock` depends only on `tk-core`, so reusing it pulls nothing
heavy into `tk-play`. What stays in `tk-play` is what only an interactive
session needs: `ClockState` (per-side remaining time) and the private
`analyse::flat_budget` (a `clock=` degrades to a flat per-position
budget of `base`). `tk-play` implements only the trivial clock manager,
so a `,manager=` naming anything other than `trivial` is rejected at
argument parsing in both `play` and `analyse`. Every `--tc` string the
old parser accepted parses to the same value.

## Addendum (2026-10-10) — closed plans stay in `docs/plans/`; old-to-new path map

**D5 clarified: closed plans stay where they are.** D5 says `docs/plans/`
holds only open plans. Six closed plans remain there (`evaluation-queue.md`,
`final-batch.md`, `search-speed.md`, `single-game-threads.md`,
`time-management.md`, `training-campaign.md`) because code, ADRs and logs
cite them by path (`search-speed`, `single-game-threads` and `final-batch`
from code comments). The convention from now on: a closed plan stays in
`docs/plans/` with a status line at the top, and **only `paper.md` is live**.
Closed-phase plans (`fase-N.md`) and the founding brief stay in
`docs/history/` (`docs/history/README.md`).

**Path map for paths that ADRs cite.** Older ADRs and their addenda are not
rewritten, so a path they cite may predate a move. Where it points today:

| Cited in older ADRs | Now |
| --- | --- |
| `bins/tk-play` | `apps/tk-play` |
| `crates/tk-search/src/mcts.rs` | `crates/tk-search/src/mcts/` (a module directory) |
| `experiments/configs/*.yaml` | `data/eval/` |
| `experiments/nets`, `datasets`, `tablebases`, `corpus` | `data/nets`, `datasets`, `tablebases`, `corpus` |
| `python/nnue/README.md` | `python/nnue/USAGE.md` |
| `python/playstrategy-bot/games` | `data/games/playstrategy/` |
| `experiments/{v35-sims,v35b-continue,v35b-continue2,v35c-311,fb311c-continue,night-2026-09-28,sweep-4.7}.sh`, `experiments/az-p7-campaign-config.json` | `experiments/batch/runs/legacy-scripts/` |

Deleted, not moved: `crates/tk-net/tests/fixtures/dummy.onnx` (ONNX Runtime
was removed, ADR 0016 addendum 2026-09-26) and the `az-gen7` opening book
`data/books/kazakh-az-gen7-book-fixed.tkb` (harmful for the current champion,
roadmap 1.12; replaced by `data/books/kazakh-fb311c-gen20.tkb`).
