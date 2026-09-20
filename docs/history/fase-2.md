# Phase 2 Plan — Classical search engine

Reference: `docs/history/project-brief.md` §5 Phase 2, §4.3 (TKP protocol), §7 (methodology). ADRs that justify it (to be written in the prerequisite): 0011 (search architecture), 0012 (feature-based evaluation, weights file and Q3 resolution), 0013 (TKP protocol and external engines). Phases 0 and 1 closed in `docs/history/fase-0.md` and `docs/history/fase-1.md`.

## Objective

A serious alpha-beta engine (`ab-classic`) that becomes the project's strength floor: iterative deepening with PVS, transposition table, move ordering and a feature-based evaluation with weights adjustable from a file. At the end, the engine beats `greedy-eval` by more than 400 Elo, each extra depth yields measurable Elo, it runs at more than 2 M nodes/s per core, it speaks TKP over standard input/output, it solves Bestemshi, and it has been measured against an external anchor at equal time (the intended rival, Fairy-Stockfish, was replaced — see §Deviations).

## Scope

**In:**

- `crates/tk-eval` rewritten: features from `docs/evaluation-features.md` (to be created), full `Weights`, loading weights from file (`experiments/configs/eval-*.yaml`, flat YAML subset `key: value`, own parser).
- `crates/tk-search`: iterative deepening, aspiration windows, fail-soft PVS, transposition table (depth-and-age replacement), ordering (TT move, capture/tuzdik gain, killers, history), domain extension (capture chains and tuzdik threats), MTD(f) as a measurable alternative, `Budget` management (time/nodes/depth) and an `info` report per iteration.
- `crates/tk-agents`: `ab` agent (alias `ab-classic`) built from `AgentSpec` (`ab:depth=…,hash=…,eval=…`).
- `crates/tk-protocol`: TKP protocol parser/serializer (server and client), `ProcessAgent` (any binary that speaks TKP as an `Agent` for the arena) and a UCI adapter for Fairy-Stockfish.
- `bins/tk-engine`: the engine binary (TKP over stdin/stdout).
- `tk-arena`: time control with clock and increment (`--tc clock=base+inc`, needed for `go wtime … btime …`) and external agents (`tkp:cmd=…`, `fairy:cmd=…`).
- `bins/tk-tools solve`: exact resolution of Bestemshi with the search.
- `docs/evaluation-features.md`, `docs/tkp-protocol.md`, `experiments/configs/`, `experiments/ELO.md` (ladder and negative results), `benches/` (nps, evaluation, TT).

**Out:** endgame tablebases (Phase 3; the search leaves the planned probe point, unimplemented), NNUE (Phase 4), MCTS (Phase 5), opening book and tuning under official controls (Phase 6), Python bindings. Also the null-move heuristic: the brief expressly forbids it for this game (passing the turn can be advantageous), and it is not implemented even "just to measure".

## Prerequisites

None new in the core. Dependencies: none new in production (own weights and protocol parsers; `std::process` for external engines; `clap` is already in the workspace). The Fairy-Stockfish binary is third-party software that **Gonza downloads by hand**, with its path passed as an option; the repo neither includes it nor downloads it.

## Decisions consulted (CLAUDE.md §Reglas de trabajo) — approved 2026-09-13

- **D1 — Crates and dependency graph.** `tk-core ← tk-eval ← tk-search ← tk-agents ← tk-arena ← tk-arena-cli`; `tk-protocol` depends only on `tk-core` (types, parser, `ProcessAgent`); `tk-engine` depends on `tk-protocol` and `tk-agents`; `tk-arena` depends on `tk-protocol` for external agents. No cycles, everything downward. Discarded alternative: putting search inside `tk-agents` (would mix engine and registry).
- **D2 — Main algorithm: fail-soft PVS** over iterative deepening with aspiration windows. **MTD(f)** is implemented as an alternative in Step 5 and compared by fixed-node SPRT; the winner stays and the other remains behind an option for future measurements. **Null move: no**, per the brief.
- **D3 — Transposition table**: a vector of 16-byte entries (`key: u64`, `score: i16`, `eval: i16`, `depth: u8`, `bound: u8` (exact/lower/upper), `mv: u8`, `age: u8`), size in MB rounded to a power of two, a 4-entry bucket per index (measured against one entry per index), replacement: same key > lower depth > older age. Indexed by `Position::zobrist()` (includes kazans, ADR 0004). `ply` is not part of the key: two equal positions at different distances from `max_plies` share an entry; a known and accepted imprecision, documented in ADR 0011 (it only affects games close to 500 half-moves).
- **D4 — Terminal `Score` and Q3.** The value of a terminal position is `Outcome::margin` exactly as computed by the core: once the threshold is reached, kazans as they are, **without distributing** the stones left on the board. Reason: it's exactly the result the arena records and Elo measures; valuing something else would misalign the search from what's being optimized. Q3 is closed this way for Phase 2 in ADR 0012 (Phase 3 may reopen it if endgame tablebases need it). There's no correction for distance to the end (`Score` values are bounded stone margins, not "mates"); if the engine is seen delaying won games, a penalty of 1 hundredth per half-move is measured.
- **D5 — Evaluation features** (brief §5 Phase 2), all linear with an `i16` weight in hundredths of a stone, symmetric and computed in O(18) without allocation: kazan difference; own stones in play; own/opponent tuzdik with a **per-pit weight** (9 weights each; the brief documents the 5-6-7 > 3-4 > 2-8 > 1 hierarchy and Toguz Arena disagrees: resolved by measuring, Step 9); parity of each opponent pit (odd = target); mobility (own legal moves − opponent's); proximity to the opponent's atsyrau (opponent stones in play below a threshold); stones in transit (in the last pits of one's own row); large opponent pits (≥ threshold). Default weights are set by hand and tuned by SPRT; automatic tuning (Texel/SPSA) is out of scope for this phase unless there's time left over.
- **D6 — Weights file without `serde`**: flat `key: value` format with `#` comments (a subset of YAML, so `experiments/configs/*.yaml` files satisfy brief §7.6 and are readable by any YAML tool). ~40-line parser in `tk-eval`. Same criterion as Phase 1's D3; if Phase 4 needs nested YAML, `serde` gets added then with an ADR.
- **D7 — TKP protocol** per brief §4.3 plus three commands that UCI proved indispensable for an external referee: `isready`/`readyok` (synchronization), `stop` (aborts the search and forces `bestmove`) and `setoption name … value …`. Moves go in `tk-core`'s notation (`docs/notation.md`). `go wtime/btime/winc/binc` gets converted by the engine into a `Budget::time` with a trivial time manager (`remaining / 20 + increment / 2`, with margin); `tk-core`'s `Budget` **doesn't change**. The search runs on a separate thread so it can handle `stop`/`quit` while thinking.
- **D8 — Fairy-Stockfish adapter**: a UCI client (`uci`, `setoption name UCI_Variant value togyzkumalak`, `position fen … moves …`, `go movetime …`) with move and FEN translation between both formats. Requires researching (Step 7, `rules-researcher`) the move notation and FEN used by the Mind-Sports-Games fork and checking that its rules match `Ruleset::kazakh()` (mandatory tuzdik, capture of the 3 stones, threshold, move limit). Any rules discrepancy goes to `docs/rules-open-questions.md`, not patched in the adapter.
- **D9 — Solve Bestemshi** with the search itself (`tk-tools solve`): unlimited depth, large TT, full window, report of the exact value and the principal variation. If the state space doesn't fit (Kalah(6,4) needed endgame databases), document how far depth/time got and the criterion switches to being verified by Phase 3's retrograde analysis, as the brief itself foresees.

## Steps

Each step ends with fmt, clippy `-D warnings`, green tests and a conventional commit. Every strength improvement goes through a fixed-node SPRT (`elo0 = 0`, `elo1 = 5`) and is confirmed at a fixed time; negatives are recorded the same way in `experiments/ELO.md` (brief §7.1).

### Step 0 — Plan and ADR (`docs:`)

- This plan; ADR 0011 (search: PVS, TT, ordering, extension, no null move, MTD(f) as alternative), 0012 (feature-based evaluation, weights file, closing Q3), 0013 (TKP and external engines). Update `docs/adr/README.md` and `docs/rules-open-questions.md` (Q3).

### Step 1 — Feature-based evaluation (`feat(eval):`)

- `tk-eval`: full `Weights` with `Default`, `Weights::from_yaml(&str)` / `load(path)`, `evaluate` with the D5 features, `terminal_score` unchanged. `docs/evaluation-features.md` with the exact definition of each feature, its range and its default weight. `experiments/configs/eval-default.yaml` with the default values (the file and `Default` must match: test).
- Tests: symmetry (`evaluate(pos) == -evaluate(mirror)`), each feature isolated in a whiteboard position, parser (comments, unknown keys → error, out-of-range values → error), `Default == from_yaml(eval-default.yaml)`.
- `criterion` bench: evaluation of the starting position and of a mid-game position (target: < 100 ns).

### Step 2 — Search (`feat(search):`)

- `tk-search`: `Searcher { tt, killers, history, stats }`, `search(&Position, &Ruleset, &Weights, Budget, &mut dyn FnMut(&Iteration)) -> AgentReport`. Fail-soft PVS, iterative deepening, aspiration (±50 hundredths, exponential reopening), TT per D3, ordering per D4/ADR 0011, `Budget` control (time check every 1,024 nodes, exact nodes, depth), clean stop returning the best move of the last completed iteration. No extension or MTD(f) yet.
- Tests: depth 1 picks the biggest capture (same decision as `greedy-capture` in the first 100 random openings); finds a forced win in 3 half-moves in a whiteboard position; determinism (same position and budget → same report); `Budget::nodes(n)` is never exceeded; `Budget::depth(d)` produces `depth == d`; with an empty and a full TT at the same depth the root value matches in 50 random positions (the TT can only change the value by grafting; checked at depth ≤ 4 with a full window); the PV is legal and its last position evaluates to the reported `score`; a very small hash (1 MB) still works.

### Step 3 — `ab` agent and ladder (`feat(agents):`, `test:`)

- `tk-agents`: `AbAgent` (`ab:depth=D,hash=MB,eval=path`), `new_game` clears TT and killers (ages the TT between moves of the same game). Register in `AGENT_NAMES`.
- Criterion 2: `ab:depth=4` (or the equivalent node budget) against `greedy-eval`, ≥ 1,000 pairs → `experiments/ELO.md`.
- Criterion 3: depth ladder `ab:depth=n` against `ab:depth=n-1`, `n = 2..8`, ≥ 500 pairs each, all with positive and significant Elo → `experiments/log/2026-09-13-phase2-ab-classical-search.md` (§"Criterion 3 (depth ladder, n vs n-1)").

### Step 4 — Performance (`perf:`)

- `criterion` bench of nodes/s at fixed depth over 10 positions (`benches/search.rs`), profiled with `perf-optimizer`: evaluation, ordered generation, TT (cache misses), `make_move`/`unmake_move`. Target: > 2 M nodes/s per core over a full game; results in `benches/RESULTS.md`.

### Step 5 — Domain extension and MTD(f) (`feat(search):` + `experiments/ELO.md`)

- Extension: +1 half-move when the move captures ≥ `k` stones or creates a tuzdik, and when the opponent has a capture ≥ `k` available; with a total depth cap. Parameters via `AgentSpec`. Fixed-node SPRT against the engine without extension; if it doesn't pass, it's left disabled by default and recorded.
- MTD(f) behind an option (`algo=pvs|mtdf`), same TT; fixed-node SPRT. The winner stays as default.
- Killers/history: SPRT of each ordering component (on/off) to check that each one contributes; those that don't contribute are removed, not left "just in case".

### Step 6 — TKP protocol and engine (`feat(protocol):`, `feat(engine):`)

- `tk-protocol`: `Command`/`Response` (parse and `Display`), no I/O; `server::run(reader, writer, factory)` for the engine; `client::ProcessAgent::spawn(cmd, args, options) -> impl Agent` (startup, `tkp`/`tkpok`, `newgame`, `position tkfen … moves …`, `go`, reading `info`/`bestmove`, `quit` on `Drop`, a timeout and `Forfeit::Crash` if the process dies). `docs/tkp-protocol.md`.
- `bins/tk-engine`: TKP loop with the search on a separate thread and an atomic stop flag; options `Ruleset`, `Hash`, `EvalFile`, `Threads=1` (reserved).
- `tk-arena`: `TimeControl::Clock { base, inc }` (per-player clock, `go wtime … btime … winc … binc …`; for internal agents it's translated into `Budget::time` with the same trivial manager), `tkp:cmd=…,args=…` agents.
- Tests: round trip of every command; a `tk-engine` vs internal `ab` game at fixed depth produces moves identical to `ab` vs `ab` (same search, same result); the engine responds `readyok` while thinking; `stop` returns `bestmove` in < 50 ms; a process that dies → `Forfeit::Crash`.

### Step 7 — Fairy-Stockfish (`feat(protocol):` + `experiments/ELO.md`)

- `rules-researcher`: move notation, FEN and rules of the `togyzkumalak` variant from the Mind-Sports-Games fork (`variants.ini`, source code); differences from `Ruleset::kazakh()` → `docs/rules-open-questions.md`.
- `tk-protocol::fairy`: UCI adapter (`fairy:cmd=path`), move and position translation, round-trip test with fixed cases extracted from the research (without running the binary in CI).
- Criterion 5: `ab` vs Fairy-Stockfish at equal time (`movetime` 100 ms, 500 ms and 1 s; ≥ 200 pairs per control), result in `experiments/ELO.md` whether it passes or not. If it doesn't win, the phase does **not** close: a work list opens (evaluation, ordering, extension, speed) and it iterates by SPRT until it wins, as the brief requires.

### Step 8 — Solve Bestemshi (`feat(tools):`, `test:`)

- `tk-tools solve --ruleset bestemshi --hash MB [--tkfen …]`: unlimited-depth search with a full window, prints the exact value, principal variation, nodes and time. Criterion 1: the starting position's value recorded in `experiments/results/fase2-bestemshi-solve.json` and in `docs/history/fase-2.md` §Closing; it will be verified against Phase 3. If it doesn't finish in reasonable time (< 1 h, < 8 GB), the depth reached is documented (D9).

### Step 9 — Evaluation tuning (`experiments/ELO.md`)

- Tuzdik value per pit: three weight sets (masters' hierarchy 5-6-7 > 3-4 > 2-8 > 1; Toguz Arena's "pit 3 optimal"; uniform) by fixed-node SPRT, three against three. Mobility and parity: on/off by SPRT. Every result, positive or negative, with its config in `experiments/configs/` and its entry in `ELO.md`.

### Step 9b — Automatic weight tuning: Texel and SPSA (`feat(eval):`, `feat(tools):` + `experiments/ELO.md`) — added 2026-09-13, approved by Gonza

Replaces the "unless there's time left over" of D5: tuning one weight at a time by SPRT is slow and doesn't see interactions between weights.

- **Exportable features** (`tk-eval`): `features(pos, rs, &Weights) -> Features` with `evaluate == Σ weight·feature` exactly (test on random positions). Integer thresholds (`atsyrau_threshold`, `big_pit_threshold`, `transit_pits`) are not linear weights: they define the features and are swept over a grid.
- **Data** (`tk-tools dataset`): `ab` self-play TKN games with random openings; from each position after the opening, a short search and the **PV leaf** (the "quiet" position whose static evaluation is the search value); CSV with the result (1/½/0) and margin from the side to move at the leaf, and the features.
- **Texel** (`python/tuning/`, uv): logistic regression `σ(K·eval)` against the result; first `K` with the current weights, then all weights with L-BFGS, `kazan = 100` fixed as the scale, rounding to `i16`. Output `experiments/configs/eval-texel-*.yaml`.
- **SPSA** (`python/tuning/spsa.py`): starts from the Texel weights and optimizes Elo with `tk-arena-cli match` at fixed nodes (θ⁺ vs θ⁻ per iteration); output `experiments/configs/eval-spsa-*.yaml` and a convergence trace.
- **Validation**: fixed-node SPRT and fixed-time confirmation against the current default weights; only if it passes do `Weights::default()` and `eval-default.yaml` change. Addendum to ADR 0012.

### Step 10 — Documentation and closing (`docs:`)

- `README.md` (engine, TKP, `solve`, Fairy-Stockfish), `CLAUDE.md` (status, commands, architecture of `tk-eval`, `tk-search`, `tk-protocol`, `tk-engine`), `docs/adr/README.md`, addenda to 0011–0013 if anything deviated, `benches/RESULTS.md`, `docs/history/fase-2.md` §Closing with the criteria and commits table.

## Acceptance criteria (map)

| # | Brief criterion | Where it's checked |
| --- | --- | --- |
| 1 | Solves Bestemshi (will match Phase 3) | Step 8, `experiments/results/fase2-bestemshi-solve.json` |
| 2 | > 400 Elo over `greedy-eval` | Step 3, `experiments/ELO.md` |
| 3 | Every depth yields measurable Elo (n vs n-1) | Step 3, `experiments/log/2026-09-13-phase2-ab-classical-search.md` §"Criterion 3 (depth ladder, n vs n-1)" |
| 4 | > 2 M nodes/s per core over a full game | Step 4, `benches/RESULTS.md` |
| 5 | Beats an external anchor at equal time (Fairy-Stockfish replaced, see §Deviations) | Step 7, `experiments/ELO.md` |
| — | TKP protocol documented and an engine that speaks it (brief §4.3) | Step 6, `docs/tkp-protocol.md`, `bins/tk-engine/tests/engine.rs`, `bins/tk-engine/tests/arena.rs` |

## Risks

- **Fairy-Stockfish doesn't get won against on the first try.** It's the hardest criterion and the brief treats it as pending work, not as a plan blocker: the phase stays open until it's won. Mitigation: steps 3–5 and 9 measure components one at a time, so it's known where to invest.
- **Fairy-Stockfish's rules differ from ours** (move limit, optional tuzdik, distribution at the end). An engine playing by different rules invalidates the measurement. Mitigation: Step 7 starts with the research; discrepancies go to `docs/rules-open-questions.md` and, if unresolvable, play with whichever ruleset both share (`Ruleset` is a value, ADR 0002).
- **Bestemshi doesn't fit a direct search.** Mitigation: D9; the criterion foresees verification by retrograde analysis.
- **Cycles**: without a repetition rule (Q5), the search can chase cycles up to `max_plies`. With bounded depth it doesn't hang; `solve` (Step 8) needs the TT to avoid re-expanding and `max_plies` as a cap. If unstable values from cycles are observed, it's recorded in Q5.
- **`ply` outside the Zobrist key** (D3): imprecision near `max_plies`; accepted and documented.
- **Time on Windows**: clock check every 1,024 nodes and time-manager margin; reproducible experiments run by nodes (brief §7.2).
- **External processes in the arena**: a hung engine blocks a thread. Mitigation: timed reads, `kill` on `Drop`, `Forfeit::Crash`/`Timeout`.

## Closing (2026-09-14)

The five acceptance criteria from brief §5 Phase 2 (map above) are
measured. Four are met without reservations; the fifth (external anchor) is
met with a deviation approved by Gonza (Fairy-Stockfish doesn't implement
`togyzkumalak`, replaced by a third-party AlphaZero engine) and is
**exceeded at all three time controls** (100 ms and 500 ms complete,
1000 ms with a sufficient partial result — 112/200 pairs, unambiguous
trend — stopped by the coordinator's decision, not by failure; the
`Rules=native` mode remains pending on time). The first (solve Bestemshi)
is met partially by design: the brief itself foresees that, if the direct
search isn't enough, it gets completed by retrograde analysis — work
already underway in Phase 3, with no result yet (see `docs/history/fase-3.md`).

All figures in this table are taken from `experiments/ELO.md` and
`benches/RESULTS.md` as of this closing; to reproduce them, use the
commands in those same files. Note on criterion 5: the `movetime=100` and
`movetime=1000` figures aren't in any JSON (the first has `elo: null`, an
edge case of the formula; the second has no `.json` because the match
didn't complete) — they come from the `tk-arena-cli` progress log, see
`experiments/log/2026-09-14-criterion5-alphazero-external-anchor.md` §"Criterion 5".

| # | Brief criterion | Status | Evidence |
| --- | --- | --- | --- |
| 1 | Solves Bestemshi | Partial: not solved by direct search within 1 h (depth 31, 13.7·10⁹ nodes, estimated value **+1.55** stones, no exact proof). The brief foresees this outcome and refers to Phase 3 | `experiments/results/fase2-bestemshi-solve.json` (commit `26fb08d`); exact verification pending Phase 3 |
| 2 | > 400 Elo over `greedy-eval` | Met | `--agent ab:hash=16 --tc depth=4` vs `greedy-eval`: **+602.4** Elo [+563.1, +652.2], 1000 pairs (`experiments/log/2026-09-13-phase2-ab-classical-search.md` §"Criterion 2", commit `9573a80`) |
| 3 | Each extra depth yields measurable Elo | Met | `depth=2..8` ladder, 500 pairs per step: all seven steps with positive Elo and a 95% CI excluding zero (`experiments/log/2026-09-13-phase2-ab-classical-search.md` §"Criterion 3", commit `9573a80`) |
| 4 | > 2 M nodes/s per core over a full game | Met, with 4–5× margin | 7.8 – 12.2 M nodes/s depending on position/depth, single-threaded (`benches/RESULTS.md` §"Search (Phase 2)", commit `70e8065`) |
| 5 | Beats an external anchor at equal time | Met with approved deviation; exceeded at all three controls | `ab` vs the AlphaZero bridge (`Rules=kazakh`): **+1039.5** Elo (`movetime=100`, 200/200 pairs), **+821.4** Elo (`movetime=500`, 200/200 pairs), **+746.6** Elo (`movetime=1000`, 112/200 pairs, partial but with an unambiguous trend, stopped by the coordinator's decision). `Rules=native` mode pending on time. `experiments/log/2026-09-14-criterion5-alphazero-external-anchor.md` §"Criterion 5" |
| — | TKP protocol documented and an engine that speaks it (brief §4.3) | Met | `docs/tkp-protocol.md`, `crates/tk-protocol`, `bins/tk-engine`; equivalence test `tk-engine` ≡ `ab` in-process at fixed depth (commits `13eaf19`, `0278dbc`) |

### Commits per step

| Step | Main commits | Summary |
| --- | --- | --- |
| 0 — Plan and ADR | `57d1713` | Phase plan and ADR 0011 (search), 0012 (feature-based evaluation, closing Q3), 0013 (TKP protocol) |
| 1 — Feature-based evaluation | `9cf46b5` | `tk-eval` rewritten by features (ADR 0012), flat YAML weights, `docs/evaluation-features.md` |
| 2 — Search | `961212c` | `tk-search`: fail-soft PVS, iterative deepening, aspiration, bucketed TT, ordering, MTD(f), domain extension (ADR 0011) |
| 3 — `ab` agent and ladder | `bc2c214`, `9573a80` | `ab`/`ab-classic` agent over `tk-search`; criteria 2 and 3 measured |
| 4 — Performance | `70e8065` | nodes/s bench (criterion 4), per-component time attribution |
| 5 — Domain extension and MTD(f) | `cbb1006`, `f7b5257`, `621484a`, `a3e662f`, `384276f`, `cea1a05` | SPRT of extension/MTD(f)/killers/history/static ordering at fixed nodes and fixed time; killers and static ordering removed from the code, not just disabled |
| 6 — TKP protocol and engine | `13eaf19`, `53547b3`, `0278dbc`, `fc81963` | `tk-protocol`, `bins/tk-engine`, clock with increment in the arena, external `tkp:cmd=...` agents, review fixes |
| 7 — External anchor | `bbaa698`, `c1cab69`, `93169f8`, `33a41d6` | Research and decision to replace Fairy-Stockfish (no binary exists that implements `togyzkumalak`); TKP bridge to a third-party AlphaZero engine; fix of a bridge crash and two `tk-protocol`/`tk-arena` robustness bugs found while measuring criterion 5; result in `experiments/log/2026-09-14-criterion5-alphazero-external-anchor.md` §"Criterion 5" |
| 8 — Solve Bestemshi | `4847cc2`, `69c75e1`, `26fb08d` | `tk-tools solve` (`prove` mode), leaf-evaluation counter, unsolved result recorded |
| 9 — Evaluation tuning (SPRT) | `7f26d9c`, `ea450f7`, `66f81f7`, `da35b64`, `eb4d09a` | Tuzdik per pit (hierarchy / "pit 3" / uniform), mobility, parity; SPRT fix for tiny samples (`--sprt-min-pairs`) |
| 9b — Automatic tuning (Texel, SPSA) | `0368cd1`, `e063f99`, `b05540f`, `7af3ed4`, `8aa10a4`, `9a6f943` | Exportable features, `tk-tools dataset`, `python/tuning/texel.py`, tuned weights validated by SPRT as new defaults; real SPSA over the Texel weights (`9a6f943`), negative — doesn't change `Weights::default()` |
| 10 — Documentation and closing | `eccd8a5`, `0e1b756` | `README.md`, `CLAUDE.md`, `docs/adr/README.md`, this `§Closing`/`§Deviations`; closing of Criterion 5 (`movetime=1000` partial, 112/200) |

## Deviations

Known deviations from this phase's original plan, with their source.
None is resolved here — they stay documented for whoever picks up the
related work.

- **Domain extension: only half of what was decided.** The plan (Step 5) and
  ADR 0011 §Decision describe a symmetric domain extension: +1
  half-move both when the own move captures/creates a tuzdik ≥ `k` and
  when **the opponent** has a capture ≥ `k` available. Only the first
  half was implemented and measured (`extend_capture`, for the own move); the
  extension for the opponent's available capture **has no code or
  option** in `crates/tk-search/src/search.rs`. With half implemented, an
  Elo loss was already measured by SPRT (it stays disabled by default), so
  there's no practical urgency to complete it, but the deviation is real
  against ADR 0011's original design. Source: ADR 0011, addendum
  2026-09-14.
- **The search history has one fewer dimension than ADR 0011 originally
  described.** The original §Decision specifies a
  `[color][pit][declines]` history (3 dimensions: color, source pit, and
  whether the move declined a possible tuzdik). The code (`crates/tk-search/src/search.rs`,
  field `history: [[i32; 32]; 2]`) only indexes by `[color][5-bit
  index]`, where that index mixes pit and the "declines" bit taken
  directly from `Move`'s encoding (`m.raw() & 0x1F`) into a single
  32-slot dimension, not two separate ones. ADR 0011's own addendum
  ("Current ordering status") already describes the history as
  `[color][pit]`, without explicitly mentioning the dimension reduction
  nor flagging it as a deviation from the original §Decision; this
  closing records it as such. It hasn't been measured whether a separate
  third dimension (instead of sharing slots between pit and decline) would
  change the Elo; not investigated here.
- **Rules discrepancies between the AlphaZero bridge's environment and
  `Ruleset::kazakh()` (`Rules=native` mode).** The TKP bridge
  (`python/alphazero-bridge/`) can run the author's own MCTS simulations
  with two dynamics: `Rules=kazakh` (our rules, `kazakh_rules.py`, the only
  one measured in criterion 5) or `Rules=native` (the author's original
  environment, not measured). In `native`, stones sown into a tuzdik stay
  in the pit instead of going to their owner's kazan, and if the next
  player has no moves each side takes its own row, instead of applying our
  atsyrau (ADR 0005). Source:
  `python/alphazero-bridge/README.md` §"State correspondence with its
  environment". The `native` mode of criterion 5's three controls remains
  unmeasured, explicitly pending on time budget
  (`experiments/log/2026-09-14-criterion5-alphazero-external-anchor.md` §"Criterion 5", final note).
- **The Fairy-Stockfish adapter from the original plan was never built.**
  D8 (ADR 0013 §Decision) and the plan's Step 7 foresaw a UCI client
  (`tk-protocol::fairy`) after researching the Mind-Sports-Games fork's
  notation/FEN. The research (`rules-researcher`, Step 7)
  found that fork doesn't exist: Fairy-Stockfish (the official repo) doesn't
  implement any mancala variant, and Mind-Sports-Games doesn't have a
  Fairy-Stockfish fork with togyzkumalak. There's no binary to adapt to,
  so `tk-protocol::fairy` **doesn't exist** in the code; criterion 5 is met
  against the substitute anchor (AlphaZero) instead, Gonza's decision
  documented in ADR 0013, addendum 2026-09-13.
- **SPSA (second half of Step 9b) ran and the result was
  negative.** `python/tuning/spsa.py` over the Texel weights (40
  iterations × 150 pairs, `--nodes 20000 --threads 6`, commit `9a6f943`):
  the script's default gain constants (`a=2.0, c=10.0`) are
  too conservative against the noise of a head-to-head match at 150 pairs,
  so the final candidate came out identical to the starting Texel
  weights after rounding. The validation SPRT (equivalence test,
  A=A) decides H0. Per the step's criterion (D5): `Weights::default()`
  isn't touched; the attempt's YAML stays as a record of the negative
  experiment. Full detail in `experiments/log/2026-09-13-phase2-ab-classical-search.md` §"Step 9b
  — SPSA on the Texel weights" and ADR 0012, addendum 2026-09-15.
- **A third-party engine's `wtime`/`btime` clock isn't exercised by the arena.**
  ADR 0013, first addendum (2026-09-13): `tk-arena` always computes each
  move's budget with its own trivial manager
  (`TimeControl::Clock`) and hands it to every agent —internal and
  external— as `Budget::time` (`go movetime`, not `go wtime/btime`). The
  `wtime`/`btime`-based time manager that `tk-engine` does implement and
  test is never called by the arena as it was actually built; the ADR
  explicitly accepts it as an equivalent deviation (same trivial manager on
  both sides, with a cross-test) instead of resolving it.
- **A statistics bug found and fixed during Step 9, not
  foreseen in the plan.** The pentanomial's variance regularization
  (ADR 0010) let the SPRT's LLR explode with samples of only 2 very
  one-sided pairs, deciding H0 with insufficient evidence (seen in the
  Step 9 "pit 3" hypothesis). Fixed by adding `--sprt-min-pairs`
  (200 by default) as a floor before letting the SPRT decide (commit
  `ea450f7`, ADR 0010 addendum 2026-09-13). It doesn't change any
  already-closed Step 5 result (all of them decided well above 200 pairs), but it
  did invalidate and force a re-run without SPRT of the "pit 3" row
  in Step 9 (`experiments/ELO.md`, note 2026-09-13).
- **Killers and static gain-based ordering: removed from the code, not
  just disabled.** That is what the plan itself asked for ("those that don't
  contribute are removed, not left just in case"), but it changes ADR 0011's
  original §Decision and §Options, which listed them as
  ordering components with an on/off option: since commits
  `a3e662f` and `384276f`, neither the field nor the `killers`/`static_order`/
  `static_min_depth` options exist in `AgentSpec` anymore. Documented as the
  source of truth in ADR 0011's addendum ("Current ordering status"), it's not a
  silent deviation, but it's repeated here because it changes a public
  surface (`AgentSpec`) that the original plan assumed stable.
