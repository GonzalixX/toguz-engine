# Phase 0 Plan — Scaffolding and rules

Reference: `docs/history/project-brief.md` §5 Phase 0. ADRs that justify it: 0001–0008. Rules questions: `docs/rules-open-questions.md`.

## Objective

A complete and verified `tk-core`: rulesets, position, move generation, sowing, capture, tuzdik, atsyrau, game end, Zobrist, TK-FEN and TKN; with the brief's seven acceptance criteria met and measured.

## Scope

**In:** `crates/tk-core`, `bins/tk-tools` (perft, notation conversion), `tests/` (integration), `benches/` (criterion), CI, `docs/rules-kazakh.md`, `docs/rules-kyrgyz.md`, `docs/notation.md`, `README.md`, `CLAUDE.md`.

**Out:** search, evaluation, agents, arena, TKP protocol, PyO3/Python, endgame tablebases. No empty crate "for later".

## Prerequisites

1. Install Rust (`rustup`, `stable` channel) on the machine. Not installed.
2. `git init` and first commit with the brief, the plan and the ADRs.

## Steps

Each step ends with green tests and a conventional commit.

### Step 1 — Scaffolding (`chore:`)

- Workspace `Cargo.toml`, `rust-toolchain.toml`, `.gitignore` (`target/`, `data/**` except small files), `.github/workflows/ci.yml`.
- `tk-core`, `tk-tools`, `tk-tests`, `tk-benches` packages with a minimal `lib.rs`/`main.rs` that compiles with clippy `-D warnings`.

### Step 2 — Base types (`feat(core):`)

- `Color`, `Ruleset` (fields from the brief + `tuzdik_captures_on_creation`, see Q2), `kazakh/kyrgyz/kozdatu/bestemshi/by_name` constructors, `total_stones()`, `win_threshold()`.
- `Position` (ADR 0003), `Position::initial(&Ruleset)`, accessors, `Display` as a readable board.
- `Move`, `MoveList` (ADR 0006).
- `Outcome`, `Undo`.
- Test: `Position` size ≤ 48 bytes (`size_of`), starting position sums to 162/98/50.

### Step 3 — Zobrist (`feat(core):`)

- `const` tables with SplitMix64 (ADR 0004); `compute_key()`, `board_key()`.
- Test: two positions differing in a single pit have different keys; stable keys (concrete value of the starting position frozen in a test to catch seed changes).

### Step 4 — Sowing, capture, tuzdik, atsyrau (`feat(core):`)

- `legal_moves`, `make_move` (with incremental key update and internal atsyrau), `unmake_move`, `is_terminal` (ADR 0005).
- Conservation invariant in `debug_assert!` after every move.
- "Whiteboard" unit tests:
  - Opening: 9 moves; `19` does not capture; the other eight capture 10 (criterion 3).
  - Sowing a pit with 1 stone (goes to the next one, origin left empty).
  - Sowing with a full lap (≥ 18 stones) passing through the origin and a tuzdik.
  - Tuzdik creation and its three prohibitions; only one per player.
  - Stones falling into a tuzdik go to the owner's kazan (including the opponent's during my move).
  - Atsyrau: the mover collects the rest; empty board; 81–81 draws.
  - Threshold reached by the opponent during my move.
  - `max_plies`.
  - The same parametrized tests for kozdatu and bestemshi where applicable.

### Step 5 — Perft and short games (`test:`)

- `perft` with histograms (ADR 0007) in `tk-core::perft` (no parallelism) and a parallel `tk-tools perft` command with `rayon`.
- Tests: exact perft 1–8 (CI); perft 9–11 `#[ignore]`; 1,391 games finished at half-move 11 and 4 with 88:10.
- If something doesn't add up: the ADR 0007 protocol. **Do not move to step 6 with a red perft.**

### Step 6 — Fuzzing and invariants (`test:`)

- 10,000 random games per ruleset (fixed seed): stone conservation on every move, termination before `max_plies` or correct adjudication (criterion 4).
- 10⁶ random positions (sampled from random games): `make` + `unmake` restores bit for bit and `key == compute_key()` (criterion 5).

### Step 7 — Notation (`feat(core):`)

- Complete `docs/notation.md` (ADR 0008).
- TK-FEN: `to_tkfen`, `from_tkfen`, with validation.
- Move notation: `move_to_notation`, `parse_move`.
- TKN: `Game` (position + ruleset + move and key history), `to_tkn`, `from_tkn`, `TknWriteOptions`.
- Tests: write → read → write round trip identical over random games and over hand-written examples; clear errors on invalid input (criterion 6).
- `tk-tools`: `tkfen` (print board from TK-FEN), `tkn check` (validate file).

### Step 8 — Performance (`perf:`)

- `benches/movegen.rs` with criterion: `legal_moves`, `make_move`+`unmake_move` over a fixed set of positions (opening, middlegame, endgame), and perft(6) as a macro-benchmark.
- Target: > 20 M make/unmake per second per core (criterion 7). Result recorded in `benches/RESULTS.md` with CPU, Rust version and date.
- If not reached: measure where the time goes first; candidates in order: full-lap sowing with arithmetic instead of a stone-by-stone loop, internal monomorphization by `P`, reducing the Zobrist table. Each change with before/after.

### Step 9 — Documentation and closing (`docs:`)

- `docs/rules-kazakh.md` and `docs/rules-kyrgyz.md`: rules as implemented, with references to open questions.
- `README.md` updated (what it is, how to build, how to test, how to run perft).
- `CLAUDE.md` updated with `tk-core` commands and architecture.
- Addendum to ADR 0007 with the perft table obtained and, if there were discrepancies, their explanation.

## Acceptance criteria (map)

| # | Brief criterion | Where it's checked |
| --- | --- | --- |
| 1 | Exact perft 1–11 | `tests/perft.rs` (1–8 in CI, 9–11 `#[ignore]`) |
| 2 | 1,391 games at half-move 11, 4 with 88:10 | `tests/perft.rs` (histograms) |
| 3 | 9 opening moves, eight capture 10, `19` does not | `tk-core` unit test + `tests/opening.rs` |
| 4 | Conservation across 10,000 random games | `tests/invariants.rs` |
| 5 | bit-for-bit make/unmake over 10⁶ positions | `tests/invariants.rs` |
| 6 | TK-FEN and TKN round trip | `tests/notation.rs` |
| 7 | > 20 M make/unmake per second per core | `benches/movegen.rs`, `benches/RESULTS.md` |

## Risks

- **Perft doesn't add up** because of a rules nuance (Q2, Q4 are the most likely candidates). Mitigation: configuration options from the start and the ADR 0007 protocol.
- **Performance** below target on Windows/MSVC. Mitigation: benchmark before optimizing; the three candidate optimizations are identified.
- **Notation ambiguity** from Kazakh sources (kazan annotations, symbols). Mitigation: the parser is tolerant, the writer is deterministic, and the spec is in `docs/notation.md`.

## Closing (2026-09-13)

The brief's seven acceptance criteria §5 (Phase 0) are met:

| # | Criterion | Status | Evidence |
| --- | --- | --- | --- |
| 1 | Exact perft 1–11 (kazakh) | Met | `docs/adr/0007-verificacion-por-perft.md` addendum; matches leaf-for-leaf up to depth 11 against Yernar Shambayev |
| 2 | 1,391 games at half-move 11, 4 with 88:10 | Met | Same addendum, histograms from `tk-tools perft --stats` |
| 3 | 9 opening moves, eight capture 10, `19` does not capture | Met | `opening_move_count_and_captures` (`crates/tk-core/src/rules.rs`), arithmetic verification in `docs/rules-kazakh.md` |
| 4 | Conservation across 10,000 random games | Met | `tests/invariants.rs` |
| 5 | bit-for-bit make/unmake over 10⁶ positions | Met | `tests/invariants.rs`, Zobrist key checked against `compute_key()` |
| 6 | TK-FEN and TKN round trip | Met | `tests/notation.rs` |
| 7 | > 20 M make/unmake per second and core | Met | 45.4 M in the worst measured case, up to 68.6 M in the endgame (`benches/RESULTS.md`) |

### Commits per step

| Step | Commit | Summary |
| --- | --- | --- |
| Prerequisite (brief, plan, ADRs) | `498e473` | docs: project brief, phase 0 plan, ADRs 0001-0008 and rules open questions |
| 1 — Scaffolding | `f872223` | chore: cargo workspace scaffolding, tk-core/tk-tools/tests/benches packages and CI |
| 2 — Base types | `6e4db84` | feat(core): ruleset, position, move and outcome types |
| 3 — Zobrist | `5c46bf0` | feat(core): zobrist hashing with compile-time tables |
| 4 — Sowing, capture, tuzdik, atsyrau | `1d2bfd9` | feat(core): move generation, sowing, captures, tuzdik and game end |
| 5 — Perft and short games | `3937081` | test: perft against Shambayev counts and short-game histograms |
| (session infrastructure, out of plan scope) | `90ce1a7` | chore: sistema de subagentes en .claude/agents y CLAUDE.md operativo |
| 6 — Fuzzing and invariants | `818924e` | test: conservation, make/unmake round-trip and rare-rule fuzzing |
| (rules fix, see deviations) | `27fa69d` | fix(core): atsyrau adjudication outside make_move, tuzdik-stuck stones and decline-then-capture |
| 8 — Performance | `52d4f37` | perf: criterion benchmarks for movegen, make/unmake, zobrist and perft; record baseline |
| 7 — Notation | `20e5b65` | feat(core): TK-FEN, TKN and Game history |
| 9 — Documentation and closing | (this commit) | docs: phase 0 closure, rules as implemented, README and CLAUDE.md refresh |

### Deviations from the plan

- **`tests/` and `benches/` are workspace packages** (`tk-tests`, `tk-benches`), not the loose folders the brief §3 draws: Cargo doesn't compile code in root-level `tests/*.rs`/`benches/*.rs` unless they belong to their own package. Documented in ADR 0001 and in `README.md`.
- **Extra `tuzdik_captures_on_creation` field** in `Ruleset`, not listed in the brief's §4.1 contract: needed to answer whether the 3 stones that create the tuzdik are captured on the spot (Q2). See ADR 0002 and the Q2 entry of `docs/rules-open-questions.md`.
- **`Termination` as an explicit field of `Outcome`**, not just winner/score: the brief didn't detail how to distinguish the four ways a game ends (threshold, empty board, atsyrau, move limit) in the result type. See ADR 0005 and `crates/tk-core/src/position.rs`.
- **Virtual atsyrau adjudication inside `is_terminal`**, in addition to the sweep that already happens inside `make_move`: needed so that a position built from outside the engine (for example, a future `from_tkfen`) stuck with no legal moves is recognized as terminal without having to play it first. ADR 0005 addendum (code review) and `docs/rules-open-questions.md` Q2.
- **Step 8 (performance) ran before step 7 (notation) finished being committed**: the `tk-core` commit measured by `benches/RESULTS.md` is `27fa69d`, earlier than `20e5b65` (notation); `RESULTS.md` itself notes that `crates/tk-core/src/notation.rs` was "in progress by another agent, outside the hot path" at measurement time. It doesn't affect the numbers (notation doesn't touch `make_move`/`legal_moves`), but the real commit order differs from the plan's 1→9 order.
- **No performance optimization was applied**: criterion 7 was exceeded by 2.3× in the worst measured case without touching the hot path. The five candidates identified (reused `MoveList` buffer, `assert!` vs `debug_assert!` in `MoveList::push`, recompute vs. incremental Zobrist update, Zobrist table size against the L1 cache, per-row stone counter for `has_legal_move`) are documented with their evidence in `benches/RESULTS.md` and deferred to Phase 2, when the transposition table gives a real reason to measure the cache again.
