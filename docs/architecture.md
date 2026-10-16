# Workspace architecture

Operational summary per crate. The rationale behind each decision is in `docs/adr/`; the long-term vision and original contracts are in `docs/history/project-brief.md` §1.2 and §4. Update this file as the code evolves.

## Repository layout (ADR 0022)

Three tiers, workspace members `["crates/*", "bins/*", "apps/*", "tests", "benches"]`:

- **`crates/`**: libraries. No `main.rs`, no CLI parsing, no process
  lifecycle. Depended on by binaries, apps, other crates and (through
  `python/tkformats`) by Python.
- **`bins/`**: thin CLIs over the crates, argument parsing and dispatch, no
  state beyond one invocation (`tk-tools`, `tk-arena-cli`, `tk-engine`,
  `tk-tbgen`, `tk-selfplay`).
- **`apps/`**: applications with their own UI or long-lived state. Only
  `tk-play` (interactive play, analysis, a web board served locally).

**A module past ~1,500 lines becomes a directory** (ADR 0022 D7). Two cases
so far: `crates/tk-search/src/mcts/` (`mod`, `node`, `chunked`, `forest`,
`reuse`, `parallel`, `evaluator`, `options`, `searcher`, `gumbel`, `session`
and their test modules) and `bins/tk-tools/src/` (one file per subcommand:
`perft`, `tkfen`, `tkn`, `solve`, `dataset`, `tablebase_stats`,
`nnue_dataset`, `book` with its algorithm in `book_build`, `opening_suite`).

**`data/` holds everything a binary reads or writes**: trained networks
(`data/nets/`), datasets (`data/datasets/`), tablebases
(`data/tablebases/`), opening books (`data/books/`), opening suites
(`data/openings/`), the evaluation weight sets (`data/eval/`), the reference
corpus (`data/corpus/`) and recorded bot games (`data/games/playstrategy/`).
**`experiments/` holds only records**: dated measurement logs
(`experiments/log/`), the champion ladder and index (`experiments/ELO.md`),
campaign CSVs and scripts, the paper's data (`experiments/paper/`) and
narrative accounts (`experiments/az-training.md`). Closed-phase plans live in
`docs/history/`; only live plans stay in `docs/plans/`.
`third_party/MANIFEST.md` pins the commit of the external anchor
(`python/alphazero-bridge`'s upstream).

**Shipped configuration (v1, 2026-10-10).** `tk-engine` with
`NetFile=data/nets/kazakh/fb311c-gen20.safetensors` (407-wide `az` network),
`BookFile=data/books/kazakh-fb311c-gen20.tkb`, `TbPath=data/tablebases/kazakh`
(`s = 0..7`, not versioned) and `Threads`/`TreeMB` automatic. A bare
engine binary plays this configuration when it finds those files (working
directory, then the repository root above the executable), else it is the
classic alpha-beta searcher; `tk-arena` pins the three file options empty for
`tkp:` agents. `python/playstrategy-bot` defaults
`NetFile` and `BookFile` to the two files above and sets `RepetitionDraw` to
`false`; it sets no `TbPath` (pass `--opt TbPath=...`). Ladder and figures:
`experiments/ELO.md`.

## `tk-core`

One module per file in `crates/tk-core/src/`, with no dependencies between
them beyond what's necessary (ADR 0002-0008):

- `ruleset`: `Ruleset` (fields + `kazakh/kyrgyz/kozdatu/bestemshi/by_name` constructors), `total_stones`, `win_threshold`, `repetition_draw` (ADR 0023 D3, `true` for every built-in constructor).
- `position`: `Position` (33 bytes, ADR 0003), `Color`, `Outcome`, `Termination` (including `Repetition`, only ever produced by `Game::outcome`, never by `Position::is_terminal`), `Undo`, accessors and `Display`.
- `moves`: 1-byte `Move` with `DECLINE_TUZDIK` bit (ADR 0006), heapless `MoveList`.
- `zobrist`: `const` tables generated at compile time (ADR 0004), `compute_key`, `board_key`.
- `rules`: `legal_moves`, `make_move`/`unmake_move`, `is_terminal` — the hot path, zero allocation.
  `Position::sow_preview(&Ruleset, src_abs) -> (landing_abs, count)` is public since roadmap 3.8: pure arithmetic giving where a sowing's last stone lands and how many stones that pit would hold (meaningful only when the landing pit is not a tuzdik); `tk-nnue::az_encoding` reads it.
- `perft`: single-threaded `perft`/`perft_stats` with histograms (ADR 0007); `rayon`-based parallelism lives in `tk-tools`.
- `notation`: move notation, TK-FEN (`to_tkfen`/`from_tkfen`), `NotationError` (ADR 0008, `docs/notation.md`).
- `game`: `Game` (position + history + keys), TKN (`to_tkn`/`from_tkn`), headers. `Game::outcome` (ADR 0023 D1): a terminal `Position` outcome other than `MaxPlies` wins outright; otherwise, with `rs.repetition_draw`, a third occurrence of the current key reports `Termination::Repetition` (kazans as they stand, winner `Draw`); otherwise the position's own outcome. `Game::history()` returns the keys of the positions before the current one that can still recur: those since the last capture (kazans never decrease, so anything earlier is unreachable), oldest first, tracked via a `capture_free_start` index into `keys` kept alongside the undo stack (a slice, not a rescan). This is exactly the `history` argument `Agent::choose` expects.
- `checksum`: reflected CRC-32, shared with the rest of the workspace —
  single-shot `crc32` and incremental `Crc32`. Used by `tk-book`, `tk-nnue`
  and `tk-tablebase` in their file formats, and by `tk-selfplay` in its
  own. Also SHA-256 (`sha256`, `to_hex`, roadmap 1.10): file provenance
  (a network, an opening-suite file) recorded in a report or a header
  comment, not on-disk format integrity, which stays CRC-32.
- `rng`: `splitmix64`, `const fn`. Used for Zobrist (`tk-core`), and outside
  the crate by `tk-agents`, `tk-eval` and tests.

Key contracts: everything takes `&Ruleset` (`Position` does not know its own
ruleset — always pass the same one); `Undo` is a complete snapshot of
`Position`, not a delta; `Move` is a byte, origin relative to whoever moves;
`is_terminal` checks, in this fixed order, threshold → atsyrau → empty
board → `max_plies` (ADR 0005).

Source of correctness truth: exact perft and histograms from brief §5 (ADR 0007).
A red perft blocks all progress.

`tk-core::agent` (ADR 0009): `Score` (`i16`, hundredths of a stone,
saturating arithmetic), `Budget` (`time`/`nodes`/`depth`, no `Default`: a
`Budget` that sets none of the three is an error, not "unlimited",
`Budget::check(honours_depth) -> Result<(), BudgetError>`, roadmap §5),
`AgentReport` (`best_move, score, pv, nodes, depth`), trait
`Agent: Send { name, new_game(&Ruleset), choose(&Position, history: &[u64], Budget) ->
AgentReport }`. `history` (ADR 0023 D4) is the calling game's
`Game::history()`: the keys of the positions before `pos` that can still
recur, oldest first, empty when unknown (a search-quality heuristic, not a
correctness requirement — passing more, older keys than strictly necessary
is harmless, only slower). Agents that do not search ignore it. Types and
the trait only; `tk-core` still has no AI logic.

## `tk-eval` (ADR 0012)

Static evaluation via linear features:

- `Weights`: `kazan`, `row_stones`, `tuzdik_pit` (`[i16; 9]`, one weight per
  pit), `parity`, `mobility`, `atsyrau` + `atsyrau_threshold`, `transit` +
  `transit_pits`, `big_pit` + `big_pit_threshold` — 19 keys in total
  (`KEYS`). `Default` is the weight set tuned by Texel (not uniform; see
  `docs/evaluation-features.md` for the exact values and their provenance).
  On-disk format: flat `key: value` (a subset of YAML),
  `Weights::{from_yaml, load, to_yaml, get, set}`;
  `data/eval/eval-*.yaml` are the weight sets used in the
  experiments.
- `evaluate(&Position, &Ruleset, &Weights) -> Score`: each feature is computed
  as `f(us) − f(opponent)`, antisymmetric and without move generation
  (except `mobility`, which counts playable pits in O(9) per side, not
  moves). `terminal_score(&Outcome, Color) -> Score` for terminal
  positions (the evaluation itself does not check for terminality).
- `features()`/`FEATURE_NAMES`: exports the `N_FEATURES = 16` tunable
  features as an `f64` vector for automatic tuning (`python/tuning/`,
  Texel and SPSA).

## `tk-search` (ADR 0011)

Fail-soft PVS with iterative deepening over `tk-eval`. No null-move
pruning (passing the turn can be advantageous in this game, so pruning
would be incorrect) and no quiescence search (every move sows stones, there
are no "quiet" moves to skip).

- `search`: `Searcher` (holds the transposition table, history and
  statistics across calls; `new_game()` resets them), `Options`
  (`hash_mb`, `algo: Algo::{Pvs, Mtdf}`, `tt_move: bool`, `history: bool`,
  `aspiration: bool` + `aspiration_window` — aspiration window,
  `extend_capture: u8` — domain extension, disabled by default,
  `prove: bool` — proof mode, TT cutoffs only from subtrees that are entirely
  terminal, which underpins `tk-tools solve`), `Iteration`, `Stats` (nodes,
  `hashfull`).
- `tt`: `TransTable` in 4-entry buckets (replacement by age/depth within
  the bucket), `Entry`, `Bound::{Exact, Lower, Upper}`.
- Move ordering: TT move first, then history. History
  (`history: [[i32; 32]; 2]`) is a **single dimension** of 32
  slots indexed by `m.raw() & 0x1F` (source pit and the "decline
  tuzdik" bit mixed into the same index, not two separate
  dimensions) — a deviation from the original three-dimensional design of
  ADR 0011, documented in `docs/history/fase-2.md` §Deviations. Killers and
  static ordering by gain were measured via SPRT and **removed**
  from the code (not just disabled).
- MTD(f) exists as an alternative algorithm to PVS (`Algo::Mtdf`) but measures
  worse under SPRT and is not the default algorithm.
- `probe_tablebase`: connection point with `tk-tablebase` (ADR 0014);
  `tk-search` depends on `tk-tablebase` for this. `Searcher` holds an
  optional `tk_tablebase::Probe` (`load_tablebase`, nothing loaded until the
  first query); `negamax` queries it at every node with `ply > 0` (never
  at the root, so `best_move` is never left without a real move) and cuts
  off with the exact value if the position is covered.
- `repetition` (ADR 0023 D4): `KeyStack` is alpha-beta's — seeded from the
  caller's `history: &[u64]` plus the root (`KeyStack::new`), pushed/popped
  alongside the kazan sum of every position actually descended into.
  `is_repetition(key, kazan_sum)` scans backwards over the same-side
  (even-distance) entries and stops at the first entry whose kazan sum
  differs (a capture makes everything earlier unreachable).
  `Searcher::search`/`MctsSearcher::search`/`search_gumbel*` all take
  `history` and skip this entirely when `rs.repetition_draw` is `false`
  (bit-identical to before the ADR). In alpha-beta, `negamax` returns a draw
  (`0`) at any `ply > 0` node whose key is a repetition, before the TT probe,
  and stores nothing for that node. MCTS does not use `KeyStack`: it has
  `mcts::node::RepetitionAncestors`, built once per expansion
  (`finish_expand`) from the expanded node's parent chain (through a Gumbel
  sub-arena's `outer` forest root) and holding the ancestors at **odd**
  distance from that node, the same side to move as its children. Its
  `is_repetition` walks them nearest first, stops at the first differing
  kazan sum, checks `root_sum` (the tree root's) and only then scans
  `history`. A repetition child becomes a terminal leaf with value `0`
  (`Node::terminal = Some(0)`) that is **never proven** (`Node::proof` stays
  `None` forever, since it is never expanded), which keeps the MCTS-Solver
  from resolving a parent to a proven loss through it alone — a proven win
  via another child still applies. (`node::is_repetition` is a
  `#[cfg(test)]` helper.) Tree reuse (roadmap
  4.1) stays consistent because a node's ancestor chain up to the (possibly
  re-rooted) arena root is always one real sequence of positions, and the
  caller extends `history` by exactly what fell off the front of the tree.

## `tk-agents`

Agent factory and the agents themselves, all implementing `tk_core::Agent`:
`RandomAgent`, `GreedyCapture`, `GreedyEval`, `AbAgent` (`ab`/`ab-classic`/
`ab-nnue`, `tk-search` + `tk-eval`), `MctsAgent` (`uct`) and `AzAgent` (`az`),
the last two below. Its own deterministic RNG (`rng::{Rng, mix}`, no external
dependency). `AgentSpec::parse("name:key=value,...")` and `build(&AgentSpec,
seed) -> Result<Box<dyn Agent>, BuildError>` (`spec.rs`); the spec's `seed`
is combined with the caller's via `mix`. `ab` accepts `hash`, `depth`, `algo`,
`tt_move`, `history`, `aspiration`, `window`, `extend`, `eval=<path>` and any
key of `tk_eval::Weights` directly (e.g. `ab:kazan=120`); `ab` and `az` also
take `tb=`, `book=` (and `nnue=` for `ab`). The agents' defaults are
explicit opt-ins: none of `az`, `ab-nnue`, `uct`, the tablebase probe or a
book is the default of any binary.

## `tk-arena`, `tk-arena-cli` (ADR 0010, ADR 0013)

- `referee`: `play_game(setup) -> GameRecord`; time controls
  `TimeControl::{MoveTime{per_move, grace}, Nodes(u64), Depth(u8),
  Clock{base, inc, grace, white_manager, black_manager}}` (no `Unlimited`
  variant: "unlimited" is a rejected `--tc` value) — `TimeControl` and
  `ClockManager` live in `tk-clock` (below); `referee` re-exports both. `Clock` is a Fischer-style clock (base + increment per move, ADR 0013).
  Each side carries its own `ClockManager::{Trivial, Adaptive}` (not one
  shared by both colors, ADR 0017 D5), and the budget that side's agent
  receives is computed with the manager set for it and delivered
  as `Budget::time` (`go movetime`, never `go wtime/btime` — a deviation
  documented in ADR 0013 and `docs/history/fase-2.md` §Deviations).
  `ClockManager::Trivial` is the default everywhere (`Adaptive` did not win
  under SPRT); `ClockManager::Adaptive` remains implemented and selectable via
  `clock=<base>[+<inc>][,manager=<m>|<white>:<black>]`. Failures
  `Forfeit::{IllegalMove, Timeout, Crash}` (caught with `catch_unwind`
  for internal agents, and without aborting the whole tournament when the
  `spawn` of an external agent fails mid-game, ADR 0013), loss for the
  offender. `GameRecord` also carries `elapsed_by`/`nodes_by`/`plies_by`,
  each a `[_; 2]` indexed by the colour that actually spent it (not the
  agent — colours swap sides across the two games of a pair).
- `openings`: `random_openings(&Ruleset, plies, count, seed)`,
  `opening_notation`. Roadmap 1.10 adds the fixed opening suite:
  `random_unique_candidates(&Ruleset, min_plies, max_plies, count, seed) ->
  Result<Vec<Vec<Move>>, CandidateGenerationError>` (each candidate's own
  length drawn uniformly in `min_plies..=max_plies`, distinct by Zobrist
  key, never terminal; errors rather than looping forever once a shared
  redraw budget across the whole batch runs out — e.g. `min_plies ==
  max_plies == 0` with `count >= 2`, where only the initial position is
  reachable at all) and `parse_opening_suite(&Ruleset, text) ->
  Result<Vec<Vec<Move>>, OpeningSuiteError>` (reads the text format
  `tk-tools opening-suite generate`/`select` write, `data/openings/README.md`:
  `#`/blank lines skipped, moves before the first `;` validated legal and
  non-terminal from the initial position, `OpeningSuiteError::{BadMove,
  IllegalMove, Terminal, Empty}` naming the offending 1-based line).
- `tournament`: `Tournament::{Match, RoundRobin, Gauntlet}`,
  `run(&MatchConfig, &Tournament, Option<ProgressFn>) ->
  Result<TournamentResult, ArenaError>`, `run_match` for a single
  pairing; concurrency via `--threads`, identical result regardless of
  thread count. `MatchResult` also carries `totals_a`/`totals_b`
  (public type `AgentTotals`: `elapsed`, `nodes`, `plies`), the per-colour
  `GameRecord` counters re-summed *by agent* across every pair, so they
  survive the colour swap between a pair's two games.
  `--threads` counts concurrent *pairs*, not search threads inside a game
  (those are the agent's `az:...,threads=N`, roadmap 4.3). `tk-arena-cli`'s
  `oversubscription_warning` prints a warning on stderr (never refuses) before
  a `movetime=`/`clock=` match when `--threads` x the largest
  `tk_agents::search_threads` of its agents exceeds the available threads;
  at `nodes=`/`depth=` it stays silent, since load cannot change a result.
- `stats`: pentanomial per pair, `elo()` with 95% CI, `Sprt {elo0, elo1,
  alpha, beta}` (Fishtest-style LLR, empty-bucket regularization,
  `--sprt-min-pairs` as a floor of pairs before letting SPRT decide,
  so the LLR doesn't fire off with very small samples — ADR 0010).
- `report`: `to_json`/`to_tkn` (a homegrown serializer, ADR 0010 D3),
  `summary_table`. `to_json`'s output includes a `totals` object with
  `MatchResult::totals_a`/`totals_b`.
- `journal` (2026-10-08): `MatchConfig::journal` names a file where
  `run_match` appends and syncs every finished pair (`run` uses
  `<path>.<k>` per pairing). On start it replays the complete blocks
  (a torn last block is truncated) through the same in-index-order
  accounting as fresh pairs, and workers skip those indices; a header
  fingerprint (ruleset, tc, seed, SPRT, agents, openings hash, sha256 of
  the executable and of every file an agent names) must match exactly,
  else `ArenaError::Journal`. `MatchResult::resumed_pairs` and the JSON's
  `resumed_pairs` count replayed pairs; `elapsed`/`games_per_s` cover only
  fresh ones. `tk-arena-cli` journals whenever it writes reports and
  deletes the journal after them.
- `tk-arena-cli`: subcommands `match`, `round-robin`, `gauntlet` (same
  options, `CommonArgs`); `--sprt` is a flag, not a separate subcommand
  (`docs/history/fase-1.md` §Deviations). `--tc movetime=…|nodes=…|depth=…|clock=…`
  (`unlimited` rejected), `--threads N`. `--openings <file>`
  (roadmap 1.10, mutually exclusive with `--opening-plies`) reads a fixed
  suite via `parse_opening_suite` instead of drawing random openings;
  `--pairs` then defaults to the suite's own opening count instead of 100,
  and asking for more pairs than it has is an error. The report's
  `config.openings_file` records the suite's path and SHA-256
  (`tk_core::checksum::sha256`); `config.opening_plies` is `null` when a
  suite was used instead of a random draw.

Key contracts: the **pair** (same opening, colors swapped) is the
statistical and reproducibility unit, not the individual game; the seed
for each pair is deterministically derived from `(seed, index)`;
`build(spec, seed)` is the only way to build an agent from text, and that's
what guarantees that running with `T` threads and with 1 thread produce
exactly the same games.

## `tk-clock` (ADR 0010 §Referee, ADR 0013, ADR 0017 D5)

Time controls and per-move clock budgeting, factored out of `tk-arena`'s
referee and `tk-protocol` on 2026-09-20 so both — and any future engine
binary — share one implementation instead of each carrying its own.
Depends only on `tk-core` (for `Budget`), same criterion as `tk-tablebase`/
`tk-nnue`/`tk-book`.

- `time_control`: `TimeControl::{MoveTime, Nodes, Depth,
  Clock}` and `ClockManager::{Trivial, Adaptive}` — see the `tk-arena`
  section above for the field-level detail, unchanged by the move.
- `budget`: `clock_budget` (the adaptive formula) and
  `clock_budget_trivial` (the default), plus `estimate_moves_left`.
- Consumers: `tk-arena::referee` re-exports `TimeControl`/`ClockManager`
  under their original names; `tk-protocol` depends on it for the same
  two formulas; `apps/tk-play` depends on it directly for its own
  `--tc` parsing and the `TimeControl` type (it rejects a `Clock` whose
  `ClockManager` is not `Trivial`, the only one it implements) as well as
  its clock-budget calculation.

## `tk-protocol`, `bins/tk-engine` (ADR 0013)

TKP: a text protocol between a referee and a Toguz Korgool engine
(`docs/tkp-protocol.md`). Depends on `tk-core` and, for the two
clock-budget formulas it re-exports, `tk-clock`. Three parts:

- `message`: the line format, no I/O — `Command` (`tkp`, `newgame`,
  `position`, `go`, `stop`, `quit`, `isready`, `setoption`, …),
  `Response`/`Info` (`bestmove`, `info`, `id`, `option`), `GoParams`
  (`movetime`/`wtime`+`btime`+`winc`+`binc`/`nodes`/`depth`/`infinite`),
  `Start` (starting position or TK-FEN), `OptionDesc`/`OptionKind` (options
  the engine announces, e.g. `Hash`, `EvalFile`, `TbPath`).
  `ProtocolError`. `Info::policy: Vec<PolicyEntry>` (an additive change from ADR
  0013): `az`'s root policy versus the network's prior, one
  entry `{mv, target, logit}` per legal move, with an explicit count up
  front in the line's text (`policy N mv target logit ...`) so it can
  coexist with `pv` on the same line without ambiguity about where one
  list ends and the other begins. Empty for the classical path (PVS/MTD(f)), which
  never has this to report. `Info`/`Response` are `PartialEq` only (`f32` has no total order). `message` re-exports the two clock-budget formulas
  from `tk-clock` (ADR 0013/ADR 0017 D5): `clock_budget_trivial` (the
  trivial one, the default) and `clock_budget` (the adaptive one,
  opt-in) — see `docs/tkp-protocol.md` for their formulas and
  `crates/tk-arena::referee::ClockManager` for how they're selected from
  outside the engine.
- `server`: `serve(engine: impl Engine, ...)`, the event loop on the
  engine side; `bins/tk-engine` instantiates it over `tk-search`/`tk-eval` and, for
  the `NetFile` path, over `AzAgent::choose_with_insight` to populate
  `Info::policy` in every progress line. A bare `go` with no limit at all is
  rejected (roadmap §5: `info string error: go needs a limit: ...` then
  `bestmove none`, never a silent fallback); `go infinite` becomes a real
  `Budget::time` of one year (`INFINITE_GO_TIME`), not an unbounded budget.
  `Engine::check_budget(&Budget) -> Result<(), String>` (default `Ok`) lets
  an engine reject a budget its active search mode cannot honour beyond
  that generic bound — `bins/tk-engine` overrides it to reject a depth-only
  `go` while `NetFile` is set (Gumbel MCTS ignores depth) — reported the
  same way, `info string error: <text>` then `bestmove none`, before
  `Engine::search` is ever called. `Engine::search` takes `history: &[u64]`
  (ADR 0023 D4): `serve` rebuilds it as a `tk_core::Game` every
  `position ... moves ...`/`newgame`/`Ruleset` `setoption` and passes
  `Game::history()` through, so the engine's own repetition heuristic sees
  the real game history, not just the current position. `bins/tk-engine`
  exposes `RepetitionDraw` (`OptionKind::Check`, default `true`), applied to
  its own `Ruleset::repetition_draw` and reapplied on every `new_game` (a
  fresh `Ruleset::by_name` would otherwise reset it, the same pattern
  `Seed` already follows).
- `client`: `ProcessAgent`, a `tk_core::Agent` that launches an external
  process and speaks TKP to it — this is how the arena plays against
  external engines (`tkp:cmd=...,args=...,timeout=...,Key=Value` in
  `AgentSpec`). `ProcessAgent::choose`/`choose_watched` accept ADR 0023
  D4's `history: &[u64]` for parity with the trait but do not send it: they
  always issue `position tkfen <fen>` with no `moves`, and TKP has no
  message for an opaque Zobrist key, so a remote search reached only
  through `ProcessAgent` never gets the repetition *heuristic*'s history
  (the rule itself is unaffected: a server driven with real `position …
  moves …`, e.g. `tk-engine` itself, still detects it independently —
  ADR 0023 addendum 2026-09-28). `go_wait` computes the wait as
  `max(movetime + TIME_BUDGET_GRACE, timeout)`: the spec's explicit
  `timeout` is a **floor**, never a replacement for the budget-based margin
  (ADR 0013). `ProcessAgent::choose_watched`: like `choose`, but with a
  cancellation flag and an `on_info` callback that receives every `Info` as
  soon as it arrives, without waiting for `bestmove`; `choose` delegates to it with a
  flag that's never set and an empty callback, the same pattern as
  `AzAgent::choose_with_insight`. The filter that distinguishes a real
  progress line from a diagnostic `info string ...` checks
  `info.string.is_none()` (not `info.depth.is_some()`, which is not
  equivalent: `az`'s lines never carry `depth` — there's no uniform tree
  depth to report, the same reason `AgentReport::depth` is
  always `0` for that agent).

`bins/tk-engine`: a TKP engine over `tk-search` + `tk-eval`; the equivalence
`tk-engine` ≡ `ab` in-process at fixed depth is verified by test
(`bins/tk-engine/tests/engine.rs`, `bins/tk-engine/tests/arena.rs`).
`python/alphazero-bridge/tkp_bridge.py` is a third-party TKP engine (not
Rust) used as an external measurement anchor (brief §5).
`python/tkp-9qumalaqv2/tkp_9qumalaqv2.py` is the same kind of adapter for the
external engine 9Qumalaqv2: it speaks TKP to the arena and that engine's
`serve` protocol (`go time <ms> pos <pos> nobook`) to the process, translating
positions and moves with `kazakh_rules` (`docs/external-contenders.md`).
`python/playstrategy-bot/` is the other TKP client in Python, on the
opposite side: it consumes `tk-engine` as a subprocess (`tkp_engine.py::TkpEngine`)
rather than acting as an engine itself (ADR 0020).

## `tk-tablebase`, `bins/tk-tbgen`, `bins/tk-tools tablebase-stats` (ADR 0014)

The generator supports rulesets with tuzdik (kazakh, kyrgyz, Kozdatu),
as well as Bestemshi (ADR 0014). Real generation has run for the
actual game (`kazakh`, `s = 0..7`, 5.75 GiB on disk, 7.65 GiB peak RAM,
~10 min). The three-level file format and the turn symmetry that
makes it possible are in `docs/tablebase-format.md`, the full
reference (three file formats, not one); this section covers only the
code structure.

Endgame tablebases via retrograde analysis. Depends only on `tk-core` (no
cycles, same criterion as `tk-protocol`); `tk-search` imports `tk-tablebase` for
`probe_tablebase`, which is optional (`Searcher` works without a loaded table, just
like without `EvalFile`).

- `probe`: `Probe`, the lazy per-layer cache. `LoadMode` (roadmap 4.9, ADR 0014
  addendum 2026-10-14): `Blocking` (default) reads a missing tuzdik-aware layer
  on the calling thread; `NonBlocking` queues it to a per-`Probe` background
  thread and answers `None` until it lands (`AzAgent` uses it when the move's
  budget has a time limit). `wait_for_pending_loads` is for warm-up and tests.
- `canonical_index`: `index`/`decode`/`layer_len`, the canonical
  bijective index function over compositions of `s` stones across the pits of
  a layer, crossed with the turn. `index_with_kazan_blanco`/
  `decode_with_kazan_blanco` (ADR 0014) prepend `kazan_blanco` as the
  most significant factor, giving a single dense address to a whole
  layer across all its `kazan_blanco` values at once; it's a utility for
  tools and cross-checking, not used by the file format itself
  (each `kazan_blanco` still has its own file, see below).
  `TuzdikKey`, `valid_tuzdik_keys`, `tuzdik_key_count`, `tuzdik_key_index`,
  `layer_len_for_ruleset` and `max_tuzdik_key_layer_len` (ADR 0014,
  "`TuzdikKey` no trivial") implement the non-trivial `TuzdikKey` design for
  rulesets with tuzdik. `index_with_tuzdik_key`/
  `decode_with_tuzdik_key` (the `index`/`decode` variant that excludes the
  tuzdik pits from the composition) and `mirror_hoyos`/`mirror_tuzdik_key`/
  `layer_len_for_tuzdik_key_symmetric` (turn symmetry, ADR 0014) are
  the ones `solve_layer` actually uses to generate. `MAX_K = 17`: the mechanical
  limit of `canonical_index`'s precomputed table, needed so that
  every layer of kazakh/kyrgyz (18 pits, including `s = 0`) is
  representable.
- `fixpoint` (private): an **abstract** fixed-point engine, with no
  reference at all to `tk-core`/`Position`/`Ruleset` — just a generic graph
  of nodes with fixed contributions and edges. Strongly connected
  components (iterative Tarjan, no recursion) processed in reverse
  topological order; within each non-trivial component, synchronous value
  iteration (Jacobi) seeded at `0`. Independently verified
  (Kosaraju and an attractor oracle, 1,600 random graphs, 0
  discrepancies); the design process is documented in the ADR 0014
  addenda.
- `solve`: `solve_layer`, the connection between `fixpoint` and the real game
  (`tk-core`). Within a layer `s`, `solve_layer(rs, s, kazan_blanco,
  tuzdik_key, lower_layers)` solves a single independent sub-problem
  per exact `(kazan_blanco, TuzdikKey)` (ADR 0014) (`kazan_negro`
  determined by `total_stones - s - kazan_blanco`; for Bestemshi,
  `!tuzdik_enabled`, `tuzdik_key` is always the single value
  `TuzdikKey(None, None)`), since a non-capturing edge never changes that
  key — each edge is classified by the **child** position it produces, not
  by whether the mover captured (with tuzdik, a move can credit
  stones to a kazan without being a classic capture, ADR 0014 "non-trivial
  `TuzdikKey`"). When `kazan_blanco` or `kazan_negro` already reach
  `win_threshold`, the entire sub-graph is terminal by threshold for
  any board (ADR 0005) and all-zeros is returned directly, without
  building a graph. `lower_layers` is `&[Vec<Vec<Vec<i16>>>]` (layer →
  `kazan_blanco` → `TuzdikKey` → values). Verified against a toy ruleset
  with `win_threshold` reachable within its layers
  (hand-derived, `solve.rs::tests`) and by cross-checking against
  `tk-tools solve` over real Bestemshi: 0 discrepancies.
- `format`: three file formats coexisting, distinguished by the
  `version` field in the header when reading — `Header`/`FORMAT_VERSION = 1`
  (Bestemshi, flat), `TuzdikHeader`/`TUZDIK_FORMAT_VERSION = 1` (with
  tuzdik, both turns) and `TuzdikHeader`/`TUZDIK_FORMAT_VERSION_SYMMETRIC =
  2` (with tuzdik, only the "white to move" half, the one `tk-tbgen`
  writes today). `read_layer`/`write_layer` still serve only the
  first; `read_tuzdik_layer`/`write_tuzdik_layer` serve the other two, each
  in its own version-numbering space (`TuzdikHeader` doesn't
  fit in a 21-byte `Header`). Byte-by-byte detail, the two/three-level
  directory layout and turn symmetry are in
  `docs/tablebase-format.md`.
- `bins/tk-tbgen`: offline generation of one layer or a range of layers; within
  each layer, it iterates `kazan_blanco` and, for rulesets with tuzdik, `TuzdikKey`
  within that, solving/persisting each sub-graph before moving on to the
  next. Peak memory is **not** bounded to a single sub-graph: every
  already-solved sub-graph (from every lower layer and the current
  layer) stays in RAM and is never freed (2 B/entry, `i16`), because a
  capture can reach any lower layer, not just the adjacent one; only the
  sub-graph being solved right now additionally uses the heavier
  fixed-point engine structure (~230 B/entry). A generator that read the
  lower layers from disk on demand instead of caching them all in RAM would make
  the original "disk cost, not peak RAM" promise
  true — adopted as a design decision (ADR 0014) but not implemented
  (future work, see the doc comments of `bins/tk-tbgen`). `--from-layer`
  (resuming across invocations) stops working once the layers
  below are already on disk in the turn-symmetric format: the
  resumption check requires the entry count for **both** turns, which a
  symmetric file no longer has — it fails with an explicit error, never
  silently; the way out is to regenerate the whole range from `s = 0` in a
  single invocation.
- `bins/tk-tools tablebase-stats`: a closed-form combinatorial bound per layer (via
  `layer_len_for_ruleset`, any ruleset, tuzdik included), a distribution
  multiplier (`total_stones - s + 1` values of `kazan_blanco`, crossed with
  each valid `TuzdikKey` when `tuzdik_enabled`) and an estimate of reachable
  positions (bounded BFS), without generating anything; the verdict uses a
  separate RAM budget and disk budget. The RAM budget
  (`peak_ram_bytes`) reflects `bins/tk-tbgen`'s real model: 2 B/entry
  for every already-solved `(kazan_blanco, TuzdikKey)` sub-graph from every
  lower layer and the current layer (never freed), plus ~230 B/entry from the
  single sub-graph active at that moment (its size,
  `max_tuzdik_key_layer_len`, is that of the layer's largest `TuzdikKey`, not
  the sum of all of them) — not just the active sub-graph, which would underestimate the
  real peak of a deep layer. The disk budget is the sum of all
  distributions in the layer (2 B/entry). A mandatory step before generating
  any layer (ADR 0014 D6). **The model does not account for turn
  symmetry**: for `kazakh` `s = 7` it predicts ~5.8 GiB peak RAM versus
  a real measurement of 7.65 GiB — its figures for symmetric formats are
  approximations, not measurements. Measured for Kozdatu (`--ruleset kozdatu`,
  without symmetry in the model yet): `s = 0..9` fits, `s = 10` and
  above doesn't. Real generation for Kozdatu hasn't been done (`solve_layer`
  does support tuzdik; it's a matter of running `tk-tbgen`, not of code
  still to be written).
- Layer files go to
  `data/tablebases/<ruleset>/<s>/<kazan_blanco>.tbz` (Bestemshi,
  flat format) or
  `data/tablebases/<ruleset>/<s>/<kazan_blanco>/<tuzdik_key_ordinal>.tbz`
  (rulesets with tuzdik), not versioned (`.gitignore`); see
  `docs/tablebase-format.md` for the exact format and what's actually
  generated today (Bestemshi `s = 0..20`, kazakh `s = 0..7`).

## `tk-nnue`, `python/nnue`, `ab-nnue` (ADR 0015)

Depends only on `tk-core`, no cycles (same criterion as ADR 0014 D1 with
`tk-tablebase`); it doesn't know about `tk-search`, `tk-eval` or `tk-agents`.

- `encoding`: `encode(&Ruleset, &Position) -> [f32; INPUT_LEN]` (`INPUT_LEN =
  237`), the NNUE network's input encoding, specified byte by byte
  in `docs/nnue-encoding.md`. Canonicalized to the mover's perspective
  (row/kazan/tuzdik "us" always first, "opponent" second, same as
  `tk_eval::evaluate`), fixed width independent of the ruleset
  (`tk_core::MAX_PITS_PER_SIDE = 9`, with an explicit `in_row` plane so
  Bestemshi/Kozdatu don't confuse "genuinely empty pit" with "pit that doesn't exist in
  this ruleset"). Per pit: normalized count, 8-bucket one-hot
  (exact parity up to 6, seventh bucket "7 or more"), explicit parity,
  `in_row`; plus the two tuzdik masks, the two normalized kazans and a
  turn plane.
- The on-disk labelled dataset format (`Record`: the already-encoded input
  vector plus `eval_score`/`game_result`/`tablebase_value`, ADR 0015 D1)
  used to live here as `dataset`; it moved verbatim to
  `tk_formats::nnue_dataset` (2026-09-20, see `tk-formats` below) so the
  format doesn't have to live inside whichever crate first needed it.
  `tk-nnue` now has `encoding`, `az_encoding` and `quant`.
- `az_encoding` (roadmap 3.8, layout in `docs/az-encoding.md`):
  `encode_az(&Ruleset, &Position) -> [f32; AZ_INPUT_LEN]` (`AZ_INPUT_LEN =
  407`), the `az` network's own, self-contained input (not an extension of
  `encode`). A 200-value base block (`BASE_LEN`): per canonical pit the count
  over `initial_stones`, a bucket one-hot and parity (absent pits all zero,
  no `in_row`); one-hots of the two tuzdiks' local index; each side's
  distance to the winning kazan; no turn plane. Then a 207-value move block
  (`MOVE_BLOCK_LEN`, `MOVE_FEATURES = 23` per own canonical pit): landing pit
  one-hot over the 18 canonical pits (all zero for an illegal pit), captures,
  own and rival kazan delta over `initial_stones`, creates a tuzdik, ends
  the game. The landing pit comes from the public
  `tk_core::Position::sow_preview`; the deltas, tuzdik creation and game end
  from `make_move` on a local copy; the capture flag restates the even-count
  rule (with `capture_leaves_one` it is still set, the delta is count-1).
  Tests compare every block with a stone-by-stone oracle written in the test
  module. `encode`/`INPUT_LEN` (237) is untouched: it is the NNUE's input
  (`ab-nnue`, `quant`) and what 237-wide `az` networks read.
- `bins/tk-tools nnue-dataset`: generates the dataset via self-play. Plays
  games with `ab-classic` (`tk_agents`/`tk_arena::referee::play_game`,
  random openings from `tk_arena::openings`), samples intermediate
  positions (same `skip_plies`/`every` pattern as the `dataset`
  subcommand), labels them with an independent fixed-depth search
  (`--label-depth`, distinct from `--play-depth`) and, if
  `--tablebase <dir>` points to a directory of already-generated layers, substitutes
  the exact `tk_tablebase::Probe` value wherever it covers the position.
- `quant`: `QuantizedNetwork::{load, evaluate, evaluate_position}`,
  quantized integer inference over `safetensors` weights (`fc1..fc4.{weight,bias}`,
  `input_len`/`hidden` metadata validated on load). Single power-of-two scale
  factor scheme (`QSCALE = 256`, ADR 0015 D3),
  verified with a correspondence test
  (`crates/tk-nnue/tests/correspondence.rs`, MAE 0.175 stones / max
  error 1.18 over 300 real cases frozen in
  `crates/tk-nnue/tests/fixtures/`). `i32` accumulator (not `i64`) and
  fixed-size stack activation arrays (ADR 0015): without this, inference
  would be ~437× slower per node than `tk_eval::evaluate` in a real
  search; with it, the ratio is ~145× (`benches/RESULTS.md`). No
  incremental update (analytical ceiling of 3.1×, doesn't offset the risk of
  a second code path; ADR 0015).
- `python/nnue/`: a `uv` PyTorch training project, same pattern
  as `python/tuning/`. `512-32-32-1` network with `[0,1]`-bounded activation in
  the hidden layers (designed so quantization would have an
  achievable correspondence), weighted mixed loss over the three
  dataset targets. `--w-result` (weight of the actual game result
  versus `eval_score`) defaults to `0.2`: higher values
  (up to `1.0`, same as `eval_score`) make the trained network play
  worse than `ab-classic` (ADR 0015). Exports to `.safetensors` with defensive
  metadata (`export.py`).
- `crates/tk-search::Searcher`: `nnue: Option<tk_nnue::quant::QuantizedNetwork>`
  (`load_nnue`/`nnue_loaded`), same pattern as `tablebase: Option<Probe>`
  — not the named `Evaluator` enum ADR 0015 D2 originally proposed,
  it replaces `tk_eval::evaluate` at every leaf when
  it's loaded.
- `crates/tk-agents`: `ab`, `ab-classic` and `ab-nnue` are three plain
  aliases of the same `AbAgent`; `nnue=<path>` is an optional parameter on all three
  (fails fast at build time if the network doesn't load, same
  criterion as `tb=`). `Agent::name()` reports `"ab-nnue"` only when a
  network is actually loaded, never based on which text alias was used to
  build the agent. `bins/tk-engine` exposes the TKP option `NnueFile`,
  same pattern as `TbPath`.
- `ab-nnue` **is not the default agent** for any binary or for the
  arena — opt-in explicit, same as the tablebase probe.

## `tk-search::mcts`, `tk-net`, `tk-agents` (`uct`, `az`), `bins/tk-selfplay`, `python/az` (ADR 0016)

`az` beats `ab-nnue` at equal real time (see `experiments/ELO.md`);
the training campaign log is in `experiments/az-training.md`. Full
design decisions are in
`docs/adr/0016-mcts-gumbel-alphazero.md` (D1-D8). This section covers only
the code structure, not the campaign narrative.

### `crates/tk-search::mcts` (ADR 0016 D1-D2)

Generic MCTS/PUCT tree engine, a new module in `tk-search` with no
new crate dependency (still compiles and weighs the same for whoever doesn't
use MCTS: PVS/MTD(f), classic `tk-engine`, existing benches).

- Arena tree (`node::Arena`: a `Vec<Node>` of materialised nodes and a
  `Vec<Edge>` of children, both addressed by index, no `Rc`/`RefCell`, no
  `unsafe`, `tk-search`'s `#![forbid(unsafe_code)]` intact). Each `Node`
  owns its own complete `Position` (33 bytes, `Copy`, ADR 0003) instead of
  sharing a single position mutated with `make_move`/`unmake_move`: MCTS
  explores a tree, not a line.
- **Node layout (roadmap 4.2).** `Node` is 72 bytes (pinned by a
  `size_of::<Node>()` test), down from 232: a node no longer owns a
  `Children` list of `(Move, child index)` pairs. It stores only
  `first_edge: u32` and `num_children: u8`, since `finish_expand` always
  pushes one node's edges contiguously. `parent: u32` (sentinel `NO_PARENT`
  for the root), the terminal outcome as a bare `Option<i16>` stone margin
  and the proof stay in the node. A node counts as "expanded" exactly when
  `num_children > 0`.
- **Lazy children (roadmap 4.8).** Expansion no longer builds a `Node` per
  legal move. It pushes one 12-byte `Edge` per move (`size_of::<Edge>()`
  pinned): the move, the prior, the child's terminal margin and its
  creation-time proof, computed by applying the move exactly as `Node::new`
  did. The child's `Node` (with its `Position`) is built by
  `Arena::materialise` the first time `descend_with` selects it; until then
  its statistics are the edge's (0 visits, `Q = 0`, the prior, the proof), and
  `best_edge`, `combine_children_proof` and the report readers
  (`Arena::edge_visits`/`edge_proof`) read them from there, in the same order
  and with the same f32 arithmetic as before (golden hashes recorded on the
  eager tree pin it). `node_children` yields `(move, edge index)`. A forest
  sub-arena's root child keeps its own move and prior in `SubArena::edge`.
  About 180 bytes per simulation (a node and nine edges) instead of 650.
- **Byte cap (roadmap 4.2, in bytes since 4.8).** `ARENA_BYTE_CAP` (1 GiB) is
  a **hard** ceiling on `nodes * size_of::<Node>() + edges *
  size_of::<Edge>()` (`MctsSearcher::byte_cap`, `Arena::bytes`): past it, a
  newly reached, non-terminal leaf is left unexpanded (the cap-checked
  expansion path, everywhere except the root's mandatory expansion) and its
  evaluator value is simply returned to backpropagate; a visited leaf that
  cannot expand backs up its own mean (`CappedMean`). Materialising a child
  needs room for one more node: when there is none, selection skips the
  children without a node, and a node with none left ends the descent with its
  own mean. The check happens before anything is pushed. The vectors are
  `Chunked` (fixed segments of 16,384 nodes / 131,072 edges, 1.125 / 1.5 MiB,
  appended when one fills, `mcts/chunked.rs`): growing the tree never
  reallocates or copies what it holds, so no growth copies a large block
  inside a batch the clock cannot interrupt, and an element never changes
  address; the memory allocated exceeds `Arena::bytes` by at most one segment
  per sequence per sub-arena. Segments stay above the Windows heap's
  direct-allocation threshold (about 1 MiB): smaller ones went through the
  process heap's single lock and stalled every game of an arena process
  together (ADR 0016 addendum 2026-10-15, root cause). The
  logical budgets (`Room::claim`) are separate from memory. The cap is a runtime setting: `MctsSearcher::with_tree_bytes(TreeBytes)`
  (default 1 GiB), `AzAgent::with_tree_bytes`, spec parameter `az:...,tree_mb=<MiB>`
  (default 1024, fixed so measurements reproduce). `TreeBytes::new` rejects, with
  a `TreeBytesError`, a size whose node and edge indices would overflow `u32`
  (about 49,000 MiB for edges), or zero. `with_byte_cap_for_test` sets any
  value, test-only. With every child visited a node costs 84 bytes per
  child instead of 72, so a fully explored tree fits up to 14 % fewer positions
  than before.
- **Forest (roadmap 4.3, `docs/plans/single-game-threads.md` §2.2).** A
  Gumbel search does not grow one arena: `forest::Forest { root: Node, subs:
  Vec<SubArena> }` holds the root and one `SubArena { nodes: Arena,
  budget, edge }` per legal move, local index 0 being the root child (its `parent`
  `NO_PARENT`). Sequential halving forces every simulation of a phase down one
  root child and nothing reads another root child's statistics, so the
  subtrees are disjoint by construction; the forest makes that structural.
  `descend_with`/`finish_simulation`/`finish_expand`/`expand_within_cap`/
  `RepetitionAncestors` stay single and work on "an arena whose index 0 is its
  local root" (plain UCT `search` uses them on its one arena, with
  `TreeContext::root_is_tree_root`; a sub-arena passes `outer`, the forest
  root's key and kazan sum, as the step beyond its local root for repetition).
  The root is expanded in a temporary one-node arena by the same
  `finish_expand`, then split. The root's `visits`/`value_sum`/`proof` are
  folded in once per phase, in candidate order (`Forest::fold_phase`).
  `GumbelSession` holds the forest; `reuse::find_reuse_root` returns
  `(sub, local)` and `retain_forest` rebuilds the forest around that subtree
  (the root's children become the new sub-arenas).
- **Cap accounting on the forest.** The invariant is `size_of::<Node>() + Σ
  budget <= byte_cap`, where `budget` is each sub-arena's *logical*
  reservation in bytes (never `Vec::capacity()`). At each halving phase start
  every live candidate gets `allowance = (byte_cap - Σ budget - root) / live
  candidates`; a leaf is expanded iff `bytes + edges <= budget +
  allowance_left` (`Room`), and the budget grows to `min(max(2·budget, need),
  limit)`. This depends only on the phase-start state, so it is the same for
  any number of threads. **Eliminated candidates give their space back
  (roadmap 4.8):** once the forest actually uses (nodes plus edges, not reservations) three
  quarters of the cap, each halving
  step that leaves more than one survivor frees the eliminated candidates'
  subtrees (`Forest::release_eliminated`, `SubArena::shed_subtree`): the root
  child keeps its `visits`/`value_sum`/`proof`/`terminal`, move and prior and
  reads as unexpanded, its budget returns to the spare the next phase divides,
  and a later descent re-expands it. A proven root child is never freed. Below
  that pressure nothing is released, so fixed-node searches that do not reach
  the cap are untouched. Near the cap a candidate is limited to its share
  instead of the shared remainder.
  `Forest::reserve_for_call` reserves up to half of what the cap leaves free
  for the time-budget capacity hint, split in proportion to each candidate's
  share of the simulations under the halving schedule (`halving_weights`:
  the candidate at position `k` of `order` weighs `Σ 1/m_j` over the phases
  with `k < m_j`; root children beyond `m_initial` get nothing). The
  reservation is logical only (storage is chunked and never moves): it
  pre-splits the spare cap along the halving schedule so the finalists get
  their share of memory when the cap binds; the time-based hint is per thread
  times `MctsSearcher::threads()`. The clock is charged for everything a call does before its
  first simulation (previous forest, root expansion or reuse, reservation).
- **Root-parallel threads (roadmap 4.3, `mcts/parallel.rs`,
  `docs/plans/single-game-threads.md` §2.4).** `MctsSearcher::with_helpers(Vec<E>)`
  gives a Gumbel search `1 + helpers` threads (`threads()`); plain `search`
  ignores the helpers, and the Gumbel `impl` needs `E: Send`
  (`bins/tk-selfplay`'s `TimedEvaluator` counts on `Arc<AtomicU64>` for it). The
  candidates of a halving phase are dealt round-robin into `min(T, m)` groups;
  what each simulates and its cap allowance are fixed at phase start. A group's
  sub-arenas (inside their `Lane`s) travel by value to a worker and back over
  `mpsc`; there is one `std::thread::scope` pool per search call, no `unsafe`,
  no new dependency. The reduction (`Forest::fold_phase`) runs in candidate
  order. A phase with fewer than `MIN_PARALLEL_PHASE_SIMS = 64` simulations runs
  inline on the calling thread (correctness does not depend on the value).
  Workers check the deadline and `cancel` once per batch, as the single thread
  does. **Determinism contract:** `T` threads give exactly 1 thread's reports at
  fixed nodes whenever the evaluator's output depends only on `(rs, pos,
  legal)` (`NetworkEvaluator`, with or without tablebases). `UniformRollout`
  (stateful RNG) does not meet it above 1 thread; it lives only in tests and
  in self-play's rollout cold start, which stays at 1 thread. The ceiling is
  sequential halving's load balance, about 1.72x / 2.55x / 3.19x at 2 / 4 / 8
  threads with 9 legal moves (plan §2.5). Measured: about 2x on the bench at 8
  threads and flat past 8; +120.1 at `movetime=100`, +65.0 at 1000 ms
  (`experiments/log/2026-10-08-roadmap-4.3-threads.md`).
- `trait LeafEvaluator { fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval }`,
  with `LeafEval { priors: Vec<(Move, f32)>, value: f32 }` (value in
  `[-1, 1]`, from the mover's point of view). The tree normalizes the
  `priors` it receives (falls back to a uniform distribution if the sum isn't
  positive), so an evaluator doesn't have to normalize on its own.
- `UniformRollout`: baseline evaluator, no network. Uniform `priors`,
  `value` = result of a uniform random *rollout* to a terminal position
  with the module's own xorshift64 (`Xorshift64`, private) —
  deliberately duplicated rather than shared with `tk_core::rng`:
  `tk_core::rng` provides `splitmix64`, not the generator this rollout needs,
  and `tk-search` already depends on `tk-core` in any case, so the
  duplication isn't due to a dependency restriction between crates
  (ADR 0016 D2).
- `enum Selection { Uct { c }, Puct { c_puct, c_base } }`. `Uct` is the classic
  formula (`Q + c·√(ln(N_parent+1)/(n_child+1))`) and it's used by the `uct` agent
  (below). `Puct` (`Q + c(N_parent)·P(s,a)·√(N_parent)/(1+n_child)`) is used by
  `search_gumbel` at every non-root node (no Gumbel noise there, that's
  a root-only thing); `c(N_parent)` is the constant `c_puct` when `c_base =
  None` or AlphaZero's growing-exploration schedule `c_puct + ln((1 + N_parent
  + c_base) / c_base)` when `c_base = Some(_)`. The `az` agent defaults to
  `Some(2000)` (roadmap 4.7); self-play keeps `None`.
- `MctsSearcher::search_gumbel(&Position, &Ruleset, Budget, &GumbelOptions, seed) -> GumbelReport`
  (ADR 0016 D7): Gumbel top-*k* + *sequential halving* at the root.
  `GumbelOptions { root_simulations, m, c_visit, c_scale, c_puct, c_base, ... }`
  (`root_simulations` only sizes the *first* round under a time-only
  `Budget`; a `Budget::nodes` overrides it outright, and `Budget`s that set
  neither are rejected before ever reaching this function). `az` defaults:
  `m = 16`, `c_visit = 50.0`, `c_scale = 1.0`, `c_puct = 1.5` (the paper's
  values; kept). `GumbelReport {
  best_move, policy_target, root_value, visits, nodes, depth }`:
  `policy_target` is `softmax(logit_a + σ(completedQ(a)))` over **all**
  legal root moves, not just the `m` sampled candidates —
  it's the target that trains the policy head in `python/az` (below).
  `visits` (visit count for each root child) exists because without it
  the candidate pruning done by *sequential halving* would be unobservable
  from outside, and no tests could be written nor self-play diagnosed.
  A dedicated constructor `MctsSearcher::for_gumbel(evaluator)` (doesn't reuse
  `MctsOptions`, which `search_gumbel` never reads). With `budget.time` and no
  `budget.nodes`, the root budget is spread over **anytime rounds that double
  until one would not fit the clock left, and are then sized to fit**
  (`N₁ = max(root_simulations, m)`; a round is sized from a rate measured
  inside the search itself so that it completes, with a floor of
  `num_fases × m`; a half-finished round is still discarded and the result of
  the last complete one used) — unlike `Uct`/`search`, which doesn't need
  to distribute `N` up front across candidates and phases. Sizing replaced
  blind doubling on 2026-09-20, after the discarded round was measured to eat
  28.2% of every move's budget (ADR 0016's addendum of that date).
- `MctsSearcher::search_gumbel_watched(&Position, &Ruleset, Budget, &GumbelOptions, seed, &AtomicBool, &mut dyn FnMut(&GumbelProgress)) -> GumbelReport`
  (`crates/tk-search/src/mcts/gumbel.rs`): same computation as `search_gumbel`, with
  a cancellation flag and an observational `on_progress`. `cancel`
  is checked at the same cadence as `Budget::time` (every `CHECK_EVERY`
  simulations, plus once between rounds); when observed, it cuts the round in
  progress just like a `Budget::time` expiry already does (best
  candidate at hand at that point, or the last *complete* round if there was
  one). **It's not a heuristic**: it cannot change which move gets chosen if the
  search is left to finish, it only allows waiting for it less. `on_progress` reports at
  most once per completed anytime round (a search with a single
  round — `Budget::nodes` — reports once,
  near the end: there's no "in progress" to invent before that). Sole
  caller: `tk_agents::az::AzAgent::choose_with_insight`, which in turn is used by
  `bins/tk-engine` on its `NetFile` path so a `go` with a real `movetime`
  has progress to send over TKP while it thinks (see `Info::policy`
  below). `search_gumbel` (without *watched*) remains the path used by
  `bins/tk-selfplay` and the arena, without this extra checking overhead.
- `GumbelOptions::normalise_q` (opt-in, `false`): rescales `q` to the
  position's actual range instead of `[-1, 1]` before computing
  `σ(completedQ)` (halving ranking and the saved `policy_target`/
  `policy_logits`). Measured, no decisive gain, off (ADR 0016).
- `GumbelOptions::early_stop` (`EarlyStopHeuristic`, `None`; spec parameters
  `early_stop_rounds=`/`early_stop_saturation=`): stop once the completed Q
  saturates. Tried and lost (−11.4, `docs/plans/time-management.md`); kept
  only until roadmap 8.2 deletes it.
- `MctsSearcher<E: LeafEvaluator>::search(&Position, &Ruleset, Budget) -> MctsReport`.
  `budget.depth` is always ignored (MCTS's depth is emergent, not
  a search parameter), so a depth-only (or fully empty) `Budget` is rejected
  with `assert!` before any simulation runs (`budget.check(false)`, roadmap
  §5: `MctsOptions` no longer has a `simulations` fallback field at all).
  - `budget.nodes = Some(n)`: a hard cap that governs on its own (saturates to
    `u32::MAX`).
  - `budget.nodes = None, budget.time = Some(t)`: no node cap other than
    `u32::MAX`; the only brake is the clock, checked every `CHECK_EVERY = 1`
    simulations (checking every simulation has no measurable cost; the
    time overrun of a real clock control didn't come from this check's cadence
    but from freeing the tree on the heap inside the timed
    call, ADR 0017). This is what makes a real time control
    (`movetime=1000`) actually spend that time.
  `MctsReport` includes `best_move` (the fastest proven win if there is
  one, see below; otherwise most visits, ties broken by lowest move
  index), `root_value`, `visits` per root move, `pv` (follows the fastest
  proven win where there is one and the most-visited child otherwise,
  stops at an unexpanded node or one with no visited children, capped at
  32 plies), `nodes` (simulations actually run) and `depth` (maximum
  depth reached by any simulation).
- **Proven results (MCTS-Solver, ADR 0016 addendum 2026-09-24).** Every
  `Node` carries `proof: Option<Proof>`, `Proof::{Win, Draw, Loss} {
  distance }` from the node's own mover's view, `distance` in plies to
  the proven terminal. Set at `Node::new` for a real terminal (from
  `Outcome::winner`, never the margin); `combine_children_proof`
  recomputes it when a node is expanded (`finish_expand`: a move that
  ends the game is proven the moment its parent is expanded, with no
  simulation) and up the backpropagation path only while an ancestor's
  proof keeps changing (`finish_simulation`). Rule: one child lost for
  its mover makes the node a win, the fastest such child sets the
  distance; otherwise the node stays open until every child is proven,
  then it is a draw if any child draws, else a loss at its longest
  defence. `fastest_proven_win` decides the move whenever a root child is
  proven lost for its mover: in `search` (over max visits) and in
  `search_gumbel` (over the halving survivor, in every round and again
  after the round loop, so a proof found in a round the clock cut is not
  lost; there only `best_value` follows it, `policy_target`/`visits` stay
  from the last completed round). A proven win reports `best_value =
  1.0`. Proofs never touch `best_child`, PUCT/UCT selection or the
  Gumbel ranking: when nothing is proven, the search is bit-for-bit what
  it was. The stone margin never ranks wins. Real terminals in the tree are
  valued by the result for the mover (`terminal_value`: +1 win, -1 loss, 0
  draw), the scale of network and tablebase leaves (roadmap 1.14). Tablebase leaves are not
  proofs (the tablebase stores no distance; `net_eval` passes only their
  sign as a value).
- Tests: stone conservation and rollout termination across all four
  rulesets, always-legal move, determinism with a fixed seed,
  agreement with exhaustive minimax (no tablebase probe involved) in nearly
  terminal Bestemshi positions with white and black to move, and unit tests
  of `best_child` for `Uct` and `Puct` (including a case where the
  exploration term alone isn't enough to predict the winner, so that a `Q` with
  the sign flipped doesn't go unnoticed).

### `crates/tk-agents::mcts` — `uct` agent

`MctsAgent`, a wrapper around `MctsSearcher<UniformRollout>` behind the
`tk_core::Agent` contract. Entry aliases `mcts`/`uct` in `AgentSpec::parse`
(`is_uct`), same pattern as `ab`/`ab-classic`/`ab-nnue`: `Agent::name()`
always returns `"uct"`, the canonical name (`"mcts"` doesn't appear in
`AGENT_NAMES`, it's only accepted when parsing the spec). Only parameter:
`c` (default `DEFAULT_C = √2`) — no `simulations` (removed by roadmap §5:
the caller's `Budget` decides the search size, and `choose` asserts
`budget.check(false)` since this agent ignores depth). `new_game` rebuilds
the rollout generator from the
agent's own seed, so the same seed always plays the
same game regardless of how many moves a previous game
had requested.

### `crates/tk-net` (ADR 0016 D3-D4, native backend adopted by roadmap item 2.1)

Depends only on `tk-core`, `tk-nnue` (for `encoding::encode` and
`az_encoding::encode_az`, ADR 0016 D4: the input is the 237-value NNUE
encoding or the 407-value `encode_az`, never duplicated here) and
`safetensors`; not on `tk-search` or `tk-agents` (ADR 0016 D3). Runs
inference in-process (`mlp.rs`, plain `f32` arithmetic over `Vec<f32>`): no
external runtime, no GPU. The encoder is inferred from the first layer's
width; 237-wide nets still play (deferred deletion, ADR 0016 addendum
2026-10-06). Benchmarks: `benches/RESULTS.md`.

- `PolicyValueNet::load(path) -> Result<Self, NetError>`: only accepts a
  `.safetensors` extension; `NetError::UnknownExtension` for anything else.
  Validates the file against the fixed
  `PolicyValueMarginNet` state-dict contract: a trunk of `Linear + ReLU`
  layers named `trunk.{2k}.{weight,bias}` for a contiguous `k = 0..K`, each
  layer's input width chaining from the previous layer's output (the first
  from the file's own `trunk.0.weight` width, which must be exactly
  `INPUT_LEN` = 237 or `AZ_INPUT_LEN` = 407, else
  `NativeNetError::UnsupportedInputWidth` naming both), optionally followed by `N` residual blocks
  (`res.{i}.fc1.{weight,bias}`/`res.{i}.fc2.{weight,bias}` for a contiguous
  `i = 0..N-1`, ADR 0016 D3 addendum 2026-09-27, roadmap 3.6) each operating
  on the last trunk layer's width, and `{policy,value,margin}_head.{weight,bias}`
  with the fixed output widths (`MAX_PITS_PER_SIDE`, `1`, `1`) — every tensor
  `F32` and no tensor outside that fixed name set (ADR 0021 D7: no silently
  ignored extra tensor). `N = 0` (no `res.*` tensor at all) is the default,
  byte-for-byte what every network trained before residual blocks existed
  already was. See `mlp::NativeNetError` for the exact failure variants.
- `PolicyValueNet::{evaluate, evaluate_batch}` do not return `Result`: the
  native forward pass has no failure mode past `load` (no I/O, no runtime
  shape mismatch to hit), so there is nothing left for them to report.
  `evaluate_batch` reuses one scratch buffer across the whole batch and
  evaluates each position through the exact same per-position kernel as
  `evaluate`, so a batch's result is bit-identical to calling `evaluate`
  once per position — no separate "batched" numerical path to diverge from
  the single-position one, unlike an external runtime that might pick a
  different kernel per batch size.
- `NetEval { policy_logits: [f32; MAX_PITS_PER_SIDE], value: f32, margin: f32 }`.
  `policy_logits` isn't masked against a specific position's legal moves
  — `tk-net` doesn't know about `tk-search::mcts::MoveList`, that's the job
  of whoever consumes it (the `NetworkEvaluator` adapter, below). `margin` isn't
  used by the search tree (ADR 0016 D6): it's an auxiliary
  signal only for training.
- The native forward pass holds no interior mutable state (`MlpWeights` is
  plain immutable `Vec<f32>` weights); `PolicyValueNet::evaluate`/
  `evaluate_batch` take `&self` with no lock at all, unlike the removed ONNX
  Runtime backend, whose session required `&mut Session` and therefore a
  `Mutex` serializing concurrent callers.
- Trained networks (`python/az`, below) are versioned in
  `data/nets/kazakh/` (an explicit exception to `.gitignore`, so a clone can
  play and reproduce the ladder without training): the `az-*` series, the
  `v3x`/`v35x` campaigns, `fb38-new407`, `fb311c-gen10`, the champion
  `fb311c-gen20` (407 wide, 256+256 trunk) and `fb36-res3` (trunk plus three
  residual blocks, the long-control candidate, not adopted). Datasets stay
  outside git. **The crate's tests do not depend on them**: they use a
  minimal random-weights network built by
  `crates/tk-net/tests/fixtures/gen_equivalence.py` (`dummy.safetensors`) and
  check shape and finiteness, `evaluate`/`evaluate_batch` agreement row by
  row, and `load`'s rejections (missing file, garbage, wrong shape/type/dtype,
  malformed trunk, unexpected tensor). `crates/tk-net/tests/native_backend.rs` checks
  numerical agreement with the PyTorch reference on the real architecture
  (`equiv_net.safetensors`/`equiv_cases.safetensors`) and on a trunk with two
  residual blocks (`equiv_res_*`). Whether a network plays well is what
  `tk-selfplay` and `tk-arena-cli` measure.

### `crates/tk-agents::net_eval` — `NetworkEvaluator` (ADR 0016 D3)

An adapter implementing `tk_search::mcts::LeafEvaluator` for
`tk_net::PolicyValueNet`, the exact point where the two crates that
ADR 0016 D3 deliberately keeps free of mutual dependency (`tk-search` doesn't
know about `tk-net`, `tk-net` doesn't know about `MoveList`) cross. Borrows the
network (`&'a PolicyValueNet`, doesn't own it) so a single loaded network can back
several searches/agents at once, the same pattern as `Searcher`'s NNUE.

- `evaluate`: calls `net.evaluate(rs, pos)`, masks `policy_logits`
  against `legal`'s moves (indexed by `Move::source()`) and applies a numerically
  stable softmax **only** over those moves — pits with no
  legal move in this position don't compete for probability mass.
  `margin` is deliberately ignored (D6, training-only signal). `value`
  is clamped to `[-1, 1]` with `.clamp`: `tk-net` documents that it passes the
  network's value unclamped and `LeafEval::value` requires it bounded (with
  a `debug_assert` in the tree) — a network whose value head is not bounded
  no longer breaks the *debug* build because of this clamp.
- **Known limitation, not fixed here**: with `tuzdik_mandatory = false`
  there can be two legal moves with the same `Move::source()` (the normal
  move and `Move::declining`, which declines the tuzdik). The
  network has a single logit per source pit and doesn't distinguish the two, so that pit ends
  up with twice the probability mass of one with only one possible move.
  Doesn't affect `kazakh` (the target ruleset, `tuzdik_mandatory = true` by
  default).

### `crates/tk-agents::az` — `az`/`gumbel-az` agent (ADR 0016 D3+D7-D8)

`AzAgent`, built on `PolicyValueNet` + `MctsSearcher::for_gumbel(NetworkEvaluator)`
+ `search_gumbel_resumable`. Entry aliases `az`/`gumbel-az` in `AgentSpec::parse`,
same pattern as `mcts`/`uct`: `Agent::name()` always `"az"` (`"gumbel-az"`
doesn't appear in `AGENT_NAMES`). Doesn't hold an `MctsSearcher` as a field — each
`choose` builds a new `NetworkEvaluator`/`MctsSearcher`, which is cheap regardless
of the Gumbel tree itself being reused between moves (below): the tree lives
in `self.tree`, not in the evaluator/searcher pair.

Keeps its tree between moves and always tries to resume onto a subtree of
it, whenever the position it is asked to search from is exactly one that
subtree already covers at depth 1 or 2 below its own root (roadmap 4.1,
ADR 0016 addendum 2026-09-27; measured +15.9 [+6.1, +25.8] Elo at fixed
`nodes=8600` over always searching fresh): there is no parameter to turn
this off — self-play (`bins/tk-selfplay`) is the one caller that never
builds `AzAgent` and so keeps a fresh search per move. `Agent::new_game`
and a book hit both clear the held tree; `AzAgent::forget_tree` lets a
caller drop it from outside (`bins/tk-engine`'s own book path). `bins/tk-engine`'s
ordinary `go` resumes the same way, since it calls `AzAgent::choose_with_insight`
whenever `go continue` does not itself apply; `go continue`'s own semantics
(an *intra*-move continuation of the exact same position via
`AzAgent::continue_thinking`) are unchanged.

- **Threads (roadmap 4.3).** `AzAgent::with_threads(n)` and the spec parameter
  `threads=<n>` (`1..=MAX_THREADS = 64`, default 1; `with_threads` panics
  outside it, the spec reports `BadValue`) set the search threads of one move.
  `choose_with_insight` and `continue_thinking` build `n - 1` extra
  `NetworkEvaluator`s over the one shared `&PolicyValueNet` (`tk-net` asserts
  `Send + Sync` in a test) and hand them to `MctsSearcher::with_helpers`. With a
  tablebase, a `tk_tablebase::Probe` caches layers and needs `&mut`, so each
  helper owns its own (`helper_tablebases`, rebuilt from `tablebase_root` in
  whichever order `with_tablebase` and `with_threads` run, kept across moves and
  `new_game`): the loaded-layer memory is multiplied by `n`. That was chosen
  over making `Probe` `&self + Sync`; probed values are identical either way.
  `tk_agents::search_threads(&AgentSpec) -> usize` reports what a spec asks for
  (`threads=` for `az`/`gumbel-az`, `Threads` for `tkp:`, 1 otherwise; a missing
  or malformed value counts as 1) so a caller can budget cores: `tk-arena-cli`
  uses it for its oversubscription warning (below). `AzAgent` at `threads=4`
  plays exactly what `threads=1` plays at fixed nodes, with tree reuse (test
  `four_threads_play_exactly_what_one_thread_plays_with_tree_reuse`, and
  `tk-arena`'s `search_threads_do_not_change_a_fixed_node_match`).
- `net=<path.safetensors>` is **required** (not optional like `tb=`/`nnue=` in
  `ab`): without priors from a network there's nothing to sample with Gumbel.
  Fails fast at build time (`BuildError::BadValue`/`BuildError::Syntax`) if
  it's missing or the path doesn't load — same defensive criterion as `tb=`/`nnue=`.
- Optional parameters `simulations` (→ `GumbelOptions::root_simulations`,
  default `DEFAULT_ROOT_SIMULATIONS = 32`), `m` (default
  `DEFAULT_M = 16`), `c_visit` (`50.0`), `c_scale` (`1.0`), `c_puct` (`1.5`)
  and `c_base` (default `DEFAULT_C_BASE = Some(2000.0)`, roadmap 4.7). Also
  `normalise_q`, `early_stop_rounds`/`early_stop_saturation` (opt-in, above),
  `threads` and `tree_mb`.
  **Rejects `m < 2` and `simulations = 0`** at build time
  (`BuildError::BadValue`): outside D7's specification and they would silently
  produce an agent that searches nothing (`m_initial = 1` runs no
  *halving* phase).
- `AgentReport::score` comes from **`best_value`** rescaled to `Score`, not from
  `root_value`: they're two distinct, real fields of the same report, and the
  one that reflects the search is the first. With `--w-result 1.0` (ADR 0016 D2),
  that value is an estimate of the game's **result**, not
  the normalized margin D2 defines in the type contract,
  so this number shouldn't be read as stones of advantage (a cosmetic effect:
  the arena doesn't use `AgentReport::score` for anything decisive). `AgentReport::pv`
  is always length 1 (`[best_move]`) and `depth` always `0`: Gumbel's
  *sequential halving* doesn't produce a multi-move principal variation
  nor a uniform tree depth the way PVS or `uct`'s
  visit-count descent do, so inventing either
  would misrepresent the report.
- Not the default agent for any binary (same criterion as
  `ab-nnue`, the tablebase probe and `uct`).
- `AzAgent::choose_with_insight(&Position, history: &[u64], Budget, &AtomicBool, &mut dyn FnMut(&GumbelProgress)) -> (AgentReport, Option<GumbelInsight>)`:
  the only function where `AzAgent` actually searches — `choose` (the
  `tk_core::Agent` trait method) delegates to it with a flag that's never
  set and an empty callback, so the two paths can't diverge.
  `GumbelInsight` carries the root policy (`policy_target`/
  `policy_logits` per legal move) that feeds the protocol's `Info::policy`
  (see below); a book hit (`AgentReport::nodes == 0`)
  searches nothing and returns `None`, not an empty or degenerate entry.
- `tk_agents::build_az(&AgentSpec, seed) -> Result<AzAgent, BuildError>`
  (`crates/tk-agents/src/spec.rs`): the sole build path for the `az`
  agent, returns the concrete type (not `Box<dyn Agent>`) that
  `bins/tk-engine` needs to call `choose_with_insight`, but
  shares parameter parsing and construction with `build()` instead of
  duplicating them. It exists because the project carries an unexplained
  anomaly (the engine measures +62 Elo over the protocol
  compared to the same agent in-process, `docs/history/fase-6.md` §Closing)
  and a second build path would be exactly where a divergence like
  that gets planted unnoticed. An integration test plays several
  moves via both paths and compares report by report.

### `bins/tk-selfplay` (ADR 0016 D5)

Parallel self-play in Rust, running `search_gumbel` on every move of every
game, and writing its own training dataset.

- **Self-play diversity**: `--opening-plies` (random half-moves without
  search at the start of each game, not recorded),
  `--temperature`/`--temperature-plies` (softmax sampling over
  `GumbelReport::policy_logits`, not `policy_target`, which can saturate to an
  exact *one-hot* — see ADR 0016). All three default to `0`/`0.0`, the
  usual behavior; derived from three independent `tk_agents::Rng` streams
  (`mix`/`mix∘mix` over the game's seed, not XOR)
  so that turning them on doesn't shift the search sequence when they're
  at their default value.
- Threads: it **doesn't use `rayon`** despite the plan calling for it — it uses
  `std::thread::scope` with an `AtomicUsize` work distributor and index-based
  writes into `slots[i]`, the exact same pattern as
  `tk_arena::tournament::run_match`, because that's the only thing that guarantees the
  repository's non-negotiable invariant: `--threads 1` and `--threads N`
  produce byte-for-byte identical `.tksp` files (verified, also with a
  real trained network, with 1/4/12 threads).
- `--net <path.safetensors>` (`PolicyValueNet` evaluator) or `--rollout`
  (`UniformRollout`, without loading any network) are mutually exclusive;
  `--rollout` is the cold start for generating the first dataset before
  any trained network exists.
- `--seed` derives each game's seed with `mix(mix(cfg.seed) ^ i as
  u64)` (regression test in `selfplay.rs`), so that two different base
  seeds generate independent sets of games, not just a
  reshuffling of the same games. `tk-arena::openings` uses a
  different scheme (`mix(seed)` over a single stream, `openings.rs:14`).
- Every record's `input` is `tk_nnue::az_encoding::encode_az` (407 values)
  whichever network plays (roadmap 3.8): a model trained on these files is
  407 wide (`python/az` trains 407 only since 2026-10-06, ADR 0016 addendum
  of that date), and leaf evaluation uses the net's own width through
  `tk-net`, which still reads 237-wide nets.
- Dataset (`crates/tk-formats/src/selfplay_dataset.rs`, `.tksp` format
  (its own extension since 2026-09-20, same bytes as before), same
  directory `data/datasets/<ruleset>/` as `tk_formats::nnue_dataset`
  (`.tkds`) but a deliberately different format, moved here verbatim from
  `bins/tk-selfplay/src/dataset.rs` 2026-09-20, see `tk-formats` below):
  4-byte `TKSP` magic at the start (which `tk_formats::nnue_dataset`
  doesn't carry, so as not to confuse the two readers),
  29-byte header (magic + version + `ruleset` + input/policy
  lengths + record count + CRC-32). **997-byte** records at the base width,
  **1677-byte** at the 407-wide one (version 2, ADR 0016; the header's
  `input_len` is `INPUT_LEN` = 237 or `AZ_INPUT_LEN` = 407 and sizes the
  record, the layout and version are unchanged by roadmap 3.8, so the
  237-wide files already on disk stay readable by the Rust and `tkformats`
  readers (no training path reads them); `write_dataset` takes the
  width as a parameter and rejects an unsupported one or a record that
  disagrees with it):
  `input: Vec<f32>` from `tk_nnue::az_encoding::encode_az` (or
  `tk_nnue::encoding::encode`) + `policy: [f32; 9]` indexed by
  `Move::source()` (with the two moves from the same source pit summed into
  the same slot in the `declining` case) + `result: i16` + `margin: i16`
  + `ply: u16` (to track loss by game phase without replaying
  the games in Python) + `game_id: u32` (train/validation
  split by whole game, not by loose position) +
  `root_value: i16` quantized to `ROOT_VALUE_SCALE = 10_000.0` (holds
  `GumbelReport::best_value` despite the name; since roadmap 1.14 it is on
  the result scale, so data before 2026-10-07 is not comparable) + `flags: u8`
  (always `0` today; bit 0 reserved for *playout cap randomization*, roadmap
  3.20). The Rust writer and
  test reader understand only version 2; the `python/az/dataset.py`
  reader understands both 1 and 2, with a frozen fixture per
  version in `python/az/tests/fixtures/` to test backward
  compatibility against a real artifact. The diversity options' default
  values leave the dataset bit-for-bit the same as without them
  (verified by test).
- `--stats` measures the simulation/network time split before optimising
  anything (brief §6). Self-play evaluates one leaf at a time per game, so
  the network sees ~3.5 leaves per `evaluate_batch`; batching across games on
  a GPU is parked (`docs/roadmap.md` §9, item 3.9). Self-play never reuses
  the tree between moves and keeps the constant PUCT coefficient (`c_base =
  None`). Campaign values (128 simulations, window of 4 generations) live in
  `experiments/*-campaign-config.json`, not in these defaults (32
  simulations).
- The Python reader (`python/tkformats/src/tkformats/selfplay_dataset.py`,
  below) is a dedicated module now, not code duplicated inside
  `python/az`; `python/az/dataset.py` (below) imports it and adds only
  the training-specific logic (windowing, train/validation split).

### `python/az` (ADR 0016)

`uv` training project, same pattern as `python/nnue/`, depending on
`python/tkformats` by path for the `.tksp` format itself:
`dataset.py` (the training-specific layer over
`tkformats.selfplay_dataset` — `TkspWindow`/`TkspSplit`, roadmap 3.4:
disk-backed via `numpy.memmap`, windowing across generations with a
train/validation split **per file before concatenating** so that each
generation's validation doesn't fall entirely into the most recent dataset
in the window, and no cap on window size from decoding it into RAM), `model.py`
(`PolicyValueMarginNet`, an MLP trunk of two 256-wide layers by default,
`--hidden`, plus optional `--res-blocks`, roadmap 3.6), `train_az.py` (weighted mixed loss over
the three heads, structured logging in `<out>.train.json` with loss
broken down by head and by `ply` bucket), `export.py` (to `.safetensors`,
roadmap item 2.1: the raw `PolicyValueMarginNet` state dict, `trunk.{2k}.
{weight,bias}` plus the three heads, `f32` and contiguous, the exact
contract `tk_net::PolicyValueNet::load`'s native backend validates). The replay window of `experiments/az-campaign.sh` is a fixed
number of newest generation files (`WINDOW`).

- **Input width: 407 only** (roadmap 3.8, ADR 0016 addendum 2026-10-06):
  `train_az.py` and `diagnose.py` reject a 237-wide window and a 237-wide
  `--init`. `tk-net` keeps both widths for inference (deferred deletion while
  the older panel nets are 237; the champion `fb311c-gen20` is 407).
- **GPU nuance different from `python/nnue`** (ADR 0016): `--device auto`
  without CUDA available warns visibly and **stays on CPU**, doesn't stop
  with an error like `python/nnue/train_nnue.py`. What neither of the two
  tolerates is silence, not the *fallback*.
- **Deviation from ADR 0016 D2**: `--w-result 1.0` (the default value)
  makes the value head learn the game's **result**, not
  the normalized margin D2 specifies for `LeafEval::value` — with the
  margin as the target, that head received 0.04% of the gradient. The
  type contract (`[-1, 1]`, mover's perspective) doesn't change; what
  changes is what the number represents.
- Loss (fixed): policy cross-entropy with the illegal-pit mask, value on the
  game result mixed with the root value (`--value-mix`), margin head with
  Huber at scale 12 and `w_margin` 0.2, EMA of the weights (`--ema-decay`,
  0.9995), selection on policy+value (ADR 0016 addendum 2026-10-06). The
  champion's recipe (`experiments/fb311c-campaign-config.json`): 128
  self-play simulations, a window of 4 generations, warm start, 6 epochs,
  `--lr 3e-4` cosine, gate at `nodes=1000` on the balanced suite. The
  campaign narrative is `experiments/az-training.md`.
- This directory's `USAGE.md` documents installation, dataset generation,
  training, export and use with the `az` agent; not
  repeated here.

## `tk-formats`, `python/tkformats` (ADR 0022 D4, addenda to ADR 0015 and ADR 0016)

Both on-disk dataset formats that Rust writes and Python reads used to be
scattered across whichever crate or binary happened to write them first:
the NNUE dataset lived in `tk-nnue::dataset`, the self-play dataset in
`bins/tk-selfplay/src/dataset.rs`. Moved verbatim (bytes and extensions
unchanged) into `crates/tk-formats` on 2026-09-20, alongside a new Python
package that unifies what `python/az` and `python/nnue` were each
duplicating.

- `crates/tk-formats`: depends only on `tk-core` (checksum,
  `MAX_PITS_PER_SIDE`) and `tk-nnue` (for `encoding::INPUT_LEN` and
  `az_encoding::AZ_INPUT_LEN`, the widths the record layouts embed) — never `tk-search`/`tk-eval`/`tk-agents`.
  Two public modules, `nnue_dataset` (from `tk-nnue`) and
  `selfplay_dataset` (from `bins/tk-selfplay`); see the `tk-nnue` and
  `bins/tk-selfplay` sections above for what each format holds. Consumers:
  `bins/tk-selfplay` (writer), `bins/tk-tools nnue-dataset` (writer), and,
  via `python/tkformats`, `python/az` and `python/nnue` (readers).
- `python/tkformats` (distribution `tk-formats`, importable as
  `tkformats`): a `uv` project with no training logic of its own, only the
  two readers (`tkformats.nnue_dataset`, `tkformats.selfplay_dataset`),
  each a direct port of the matching Rust module. `python/az` and
  `python/nnue` depend on it by path; there is no re-export facade in
  either project (ADR 0021 D7) — importers point at the new package
  directly. CI runs `pytest` here too.
- The self-play format has its own `.tksp` extension (decided
  2026-09-20, `docs/adr/0016-mcts-gumbel-alphazero.md` dated addendum,
  closing `docs/adr/0022-repository-layout.md` D4's deferred
  question); the NNUE format keeps `.tkds`. Same bytes and the same
  `TKSP` magic as before — readers still key on the magic, not the
  extension — so this is a rename, not a new format.

## Competitive consolidation (ADR 0017, ADR 0018)

The next three sections (`tk-book`, `tk-engine`'s network options,
`apps/tk-play`) cover the opening book, the network's integration into the
TKP engine, and the play/analysis interface.

## `tk-book`, `bins/tk-tools book`, `bins/tk-engine` (`BookFile`), `ab`/`az` (`book=`) (ADR 0018)

Opening book. Depends only on `tk-core` (same criterion as
`tk-tablebase` and `tk-nnue`, ADR 0018 D1): the construction (per-position deep
`az` searches, reach-ordered anytime waves) lives in `bins/tk-tools` (`book build`, below), which
can depend on anything; this crate only knows how to store and query what that
construction produced.

- `format`: `Header` (version, `RulesetTag`, `max_ply`, entry count,
  CRC-32 checksum), `Entry` (Zobrist key `u64`, packed `tk_core::Move`,
  `weight: i16`), `ENTRY_LEN = 11` bytes, `HEADER_LEN = 21` bytes,
  `read_book`/`write_book` — the same homegrown binary file pattern as
  `tk-tablebase::format` and `tk-nnue::dataset` (fixed-length header +
  body with its own CRC-32, no `serde`). `write_book` sorts a local copy
  by Zobrist key (ties broken by descending `weight`) before writing, so
  the file on disk always supports binary search regardless of the
  order it was built in.
- `book::Book`: an in-memory view ready to be queried — `Book::load`/
  `Book::save` (file), `Book::from_entries` (in memory, same order as
  `write_book` so lookups behave the same whether freshly built or
  freshly loaded), `Book::moves(key) -> &[Entry]` (binary search by Zobrist
  key plus a linear scan of the few entries that share a position,
  not a linear scan of the whole book), `Book::entries()` (all
  content, in file order, used by `book stat` to summarize without
  re-deriving each position's bounds by hand).
- `weight` is the search's completed-Q value of the move for the mover on the
  result scale `[-1, 1]` times `WEIGHT_SCALE = 10000` (ADR 0018 addendum
  2026-10-09), not a probability; the book plays the entry with the highest
  weight, deterministically. `Book::moves` returns all of a position's
  entries as they are, best weight first. There is no weight-to-probability
  arithmetic any more (`choice`, `shares`, `probabilities` and the two
  temperatures were deleted with the lottery).
- File location: `data/books/*.tkb`, not grouped by ruleset (the header
  declares its own). Books are not versioned except the champion's,
  `data/books/kazakh-fb311c-gen20.tkb` (format version 2, 17,626 positions after the additive v1.1 build,
  +285.2 over no book at `movetime=100`,
  `experiments/log/2026-10-10-book-fb311c-gen20.md`); the rest is regenerated
  with `book build`. `apps/tk-play` lists them (`discovery.rs`).
- `bins/tk-tools book build` (`book.rs` = `az` scorer and CLI glue,
  `book_build.rs` = the algorithm behind a `Scorer` trait): **one deep
  `az` search per book position** (fixed `--nodes`, a fresh `new_game`, empty
  history, agent seed mixed with the position key), read through
  `AzAgent::choose_with_insight`: the best move and, for every legal move,
  its completed Q (`policy_q`). Every legal move is saved with
  `weight = round(Q * 10000)`; the search's best move is forced to be the
  strict maximum (`max(others) + 1` if Q ties or a proven-win rule picked
  another). Children that are terminal take the exact value of the outcome.
  Expansion is **anytime and ordered by reach probability**: the root has
  reach 1, a child gets `reach * pi(move)` where `pi` is a softmax over the
  completed Q values at `--tau` (the search's improved policy is one-hot at
  deep searches, which would reduce the book to one line), pushed if
  `>= --min-reach` and not terminal nor already known (transpositions merge,
  keeping the larger reach); the highest reach is expanded first, ties by
  Zobrist key. Positions are processed in **waves** of `--wave`: pop the top
  ones, search them on `--workers` threads (one agent each), merge in key
  order. The book is identical for any `--workers`. After every wave the wave
  is appended to `<out>.journal` (fsync); `<out>` is rewritten atomically
  (`<out>.tmp`, `sync_all`, rename) when 10 minutes have passed since the
  last rewrite and once on exit; re-running the same command resumes from the
  journal (fingerprint: agent spec, SHA-256 of the net, nodes, min-reach,
  wave, ruleset, seed, tau, max-ply, name and size of every file under `tb=`); a torn trailing wave is discarded.
  Stops when the frontier is empty, at `--max-positions`, after `--hours`
  or when `<out>.stop` appears. Memory: each worker holds one search tree.
  Two options shape coverage (ADR 0018 addendum 2026-10-10):
  `--uniform-plies N` gives every non-terminal child of a position below ply
  `N` reach `r / legal moves` instead of `r * pi`, so the first plies are all
  covered whatever the engine rates poorly (part of the fingerprint when
  non-zero); `--reuse <journal>` (repeatable) takes the record of a position
  from an earlier build's journal instead of searching it, and keeps every
  position of that journal in the book even if this build's reach rule never
  gets to it (additive). A reuse journal must have the same agent, network,
  tablebases, nodes, seed, tau and ruleset, so a search is a pure function of
  its inputs and the expansion equals that of a build without `--reuse`.
  The champion book: `--nodes 1000000 --workers 16 --hours 4`, `tau 0.05`,
  `min-reach 1e-4`.
- `bins/tk-tools book stat`: count of distinct positions and total
  entries, max depth, and the recorded moves for the
  ruleset's own starting position, with their weight and value.
- `crates/tk-agents::book::pick(entries) -> Move`: the entry with the highest
  weight (ties: first in file order). Used by `AbAgent`/`AzAgent` when a
  loaded book covers the position they are asked to choose for.
- `crates/tk-agents`: `ab`/`ab-classic`/`ab-nnue` and `az`/`gumbel-az` accept
  the optional parameter `book=<path>` (`AbAgent::with_book`/
  `AzAgent::with_book`), same fail-fast-at-build criterion as
  `tb=`/`nnue=`/`net=`: if the requested position is covered, the agent plays
  the book move without searching at all. No seed is involved.
- `bins/tk-engine` gains the TKP option `BookFile` (ADR 0018): it takes precedence over
  the two search paths (classic and `NetFile`, see below) — a
  position covered by the book is played directly, regardless
  of whether `NetFile` is active or not. Empty by default, with no
  observable effect on behavior prior to this option. The former options
  `BookSeed` and `BookTemperature` were removed with the weighted lottery
  (ADR 0018 addendum 2026-10-09).
- `Seed` (ADR 0010 addendum 2026-09-24) seeds the `az` agent behind
  `NetFile`, not the book; the arena sends each `tkp` seat its per-seat
  seed through it, tolerating only an unknown-option rejection
  (`ProcessAgent::try_set_option`).

## `bins/tk-engine`: `NetFile`, `Threads`, `TreeMB` (ADR 0017)

Since 2026-10-10 (ADR 0013 addendum) a bare `tk-engine` resolves the champion's `NetFile`/`BookFile`/`TbPath` at start (`resolve_default`: working directory, then the repository root above the executable) and falls back to the classical searcher when the network is not found; an empty `setoption` value clears each option.

`bins/tk-engine` gains the TKP option `NetFile` (string, empty by default):
with a value, the engine builds and plays with `tk-agents`'s Gumbel AlphaZero agent
(`az:net=<path>`) instead of the classic alpha-beta `Searcher`; empty,
the engine behaves exactly as it did before the option existed.
`NetFile` takes exclusive priority only over `EvalFile`/`NnueFile`: those two
options are still accepted and still get applied to the internal `Searcher`,
but they don't affect what the engine actually plays while `NetFile` has a
value (the classic `Searcher`'s two evaluators are exclusive with the
network agent, they don't combine). `TbPath`/`BookFile` are different: they aren't
exclusive with `NetFile`, they combine with it — `bins/tk-engine/src/main.rs`
rebuilds the network agent (`build_net_agent`) with whatever tablebase and
book are currently loaded every time `NetFile`, `TbPath` or
`BookFile` change, in whatever order those three `setoption`s
arrive in (TKP guarantees none of them). If the network fails to load, the engine fails with the
real error (`NetError`/`BuildError`) instead of silently degrading to alpha-beta —
same criterion as `net=` in the `az` agent and as `tb=`/`nnue=`.

**Hardware-adaptive defaults (roadmap 4.3, 4.8).** `Threads` (spin, default
0 = automatic, 0..64) and `TreeMB` (spin, default 0 = automatic) are resolved
by the pure `resolve_auto` every time the `az` agent is built:
`Threads = min(cores, 8)` (the root has at most 9 live candidates, so more
threads do not scale), `TreeMB = clamp(available RAM / 2, 256 MiB, max)`
(`sysinfo` reads the RAM once at start; 1024 MiB if it cannot be read; the
other half is left to tablebase layers, the OS and the network). The first
`go` with a net reports the result in an `info string config Threads N (...)
TreeMB M (...) NetFile ... LongNetFile ... (from N ms) BookFile ... TbPath ...`. `build_net_agent` passes them to `az` as `threads=`/
`tree_mb=`; they are stored and applied like `Seed` (rebuild in place when a
net agent exists, ignored on the alpha-beta path). Fixed-node results do not
depend on `Threads` (`bins/tk-engine/tests/engine.rs` compares 4 and 1). A
measurement context must fix both: the arena pins `Threads 1` and `TreeMB 1024`
on any `tkp:` seat that does not set them (`tk-arena/src/agents.rs`), the
defaults of an `az:` spec, so a match never depends on the machine.

Consequence of the option (ADR 0017 D3): `bins/tk-engine` depends on
`tk-agents` (and through it `tk-net`, pure Rust, no runtime to link). With
`NetFile` empty the engine behaves as the classic searcher.

## `apps/tk-play`

A minimal interface for playing against the engine, for analyzing an already-
played own game, and for serving a playable board in the browser (`serve`). No
new third-party dependency beyond `clap` (already used across
the rest of the workspace) and its own hand-written HTTP server: no
desktop or terminal GUI (`ratatui`/`crossterm`
ruled out), no web framework (`axum`/`actix` ruled out too).
Depends on `tk-core`, `tk-protocol`, `tk-book` and `tk-clock`: it speaks TKP
with `tk-engine` (or any TKP engine) as an external process via
`tk_protocol::ProcessAgent`, without duplicating game or search logic —
legality, tuzdik and termination always come from `tk_core::Game`, the
engine's move always comes from `ProcessAgent`; `tk-book` is so `serve`'s
book explorer can read and display a `.tkb` without dragging in
`tk-agents`/`tk-net`; `tk-clock` for the same per-move budget
formula `tk-arena` and `tk-protocol` use (see `tk-clock` above), behind
`tc.rs`'s `ClockState` (per-side remaining time).

`lib.rs` declares the modules; `main.rs` is `clap` and dispatch. Only what
`main.rs` calls is `pub`; everything else is `pub(crate)`.

- `play`: a full game between a human (via `stdin`/`stdout`) and a TKP engine,
  with clock control (`--tc movetime=<ms>[+<grace>]` or
  `--tc clock=<base_ms>[+<inc_ms>]`; `nodes=`/`depth=` are rejected here
  because a real game clock doesn't make sense with them, see
  `docs/cli.md`) and saving of the finished game to `.tkn`
  (`tk_core::Game::to_tkn`). Recognizes `resign`/`quit` as resignation.
- `analyse`: walks through a `.tkn` of its own move by move, asking the engine
  what it prefers at each position (`--tc movetime=`/`nodes=`/`depth=`; a
  `clock=<base>` is treated as a plain `movetime=<base>` per position, without
  an increment, because there's no clock running between independent
  analysis steps) and flags with "review" the moves where the move actually
  played differs from the engine's preferred one and the "swing" (`V_i + V_{i+1}`,
  the margin the played move gave away to the opponent beyond what was
  inevitable) exceeds `--threshold` stones.
- `serve`: a playable board in the browser, the graphical version of `play`. A
  homegrown HTTP/1.1 `std::net::TcpListener` (`http.rs`, no framework), that
  listens **only on `127.0.0.1`** (never `0.0.0.0`: a single-user tool,
  not a service) on the `--port` port (`8080` by default; `0`
  picks a free port and prints it to `stdout` along with the URL). Serves a
  page embedded in the binary (`web/index.html` + `app.css` + ES modules in
  `web/js/`, all `include_str!`, no CDN or bundler: works without network) that
  talks to the process through a hand-written JSON API (`api.rs`/`json.rs`)
  over `session::Session` (one game at a time; the session sits behind one lock). The
  page offers a playable board, an evaluation bar, move history, a
  hint (`/api/hint`), resign (`/api/resign`), undo of the human player's
  last move plus the engine's reply (`/api/undo`, `Session::undo`: not under
  a real clock, not in an external session, not after a resignation or a
  flag fall), a read-only look back at any earlier position from the move
  list (`/api/board`, `Session::board_at`), saving of the finished game to
  disk as `.tkn` (`experiments/results/games/`, offered in a dialog at the end;
  the raw `GET /api/tkn` exists but the page has no download link), an explorer for the loaded opening book
  (`book_view.rs`, `/api/book`) and an "external session" mode to record by
  hand a game played outside the engine (`session.rs`). **The search doesn't
  block the server while it thinks**: `Session::start_thinking` spawns a
  dedicated worker thread (`spawn_thinking_worker`) and returns immediately;
  `POST /api/thinking/poll`, called in a loop from the page, queries
  progress (including the network's policy via `Info::policy`, see the
  `tk-protocol` section above) and `POST /api/thinking/cancel` actually aborts
  the search — `search_gumbel_watched` genuinely cuts the ongoing
  search, not just stops waiting for it. Each accepted connection
  is handled on its own thread (`serve.rs`) with read and write timeouts, so
  idle sockets block nobody; the session lock is never held across a search
  or a socket write. API errors carry a stable machine-readable `code`
  (`error.rs`). Games are saved to `data/games/tk-play/` (gitignored), the
  folder "Resume" lists. Discovering which networks/NNUE/tables/
  books are available to offer in the interface (`discovery.rs`)
  scans `data/nets/<ruleset>/`, `data/tablebases/<ruleset>/`
  and `data/books/*.tkb` from `std::env::current_dir()` — no flag
  to change the root, so `tk-play serve` has to be launched from the
  repository root.
- `board`/`engine`/`tc`: support modules shared by `play`/`analyse` — text
  board rendering, starting the engine process (reuses
  `ProcessAgent::from_params` with the same `cmd=`/`args=`/
  `timeout=` parameters plus any `--opt Name=Value` as a `setoption`, same as
  `tkp:` in `tk-arena-cli`) and `ClockState`, the per-side remaining time of
  a running clock game. `--tc` is parsed by `tk_clock::TimeControl` (same
  syntax as `tk-arena-cli`); `main.rs` rejects a `clock=` with a
  non-`Trivial` `,manager=`, and `analyse` degrades a clock to a flat
  `movetime=<base>` per position (`analyse::flat_budget`). `api`/`book_view`/`discovery`/
  `gains`/`http`/`json`/`serve`/`session` and `web/` belong to `serve`, see
  above. The per-move budget under a clock comes from
  `clock_budget_trivial` (ADR 0013), **the same manager used by default by
  `crates/tk-protocol/src/server.rs` and `tk_arena::referee::ClockManager`**.
  Not the adaptive one from ADR 0017 D5: measured directly by SPRT against the
  trivial one, same agent on both sides, no distinction was found (see
  `experiments/ELO.md`), so the trivial one is the default everywhere, and
  `tk-play` follows suit here too. `tk-play` does **not** offer a manager choice,
  unlike the arena: it's an interactive tool for playing, not a
  measurement bench, and the use case that justifies the selector — comparing or
  recalibrating — lives in `tk-arena-cli`.
