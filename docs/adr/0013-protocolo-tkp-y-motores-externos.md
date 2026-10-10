# ADR 0013 — TKP protocol, the `tk-engine` binary, and external engines in the arena

- **Status:** Accepted
- **Date:** 2026-09-13
- **Phase:** 2

## Current status (2026-09-20)

The protocol (brief §4.3 plus `isready`/`stop`/`setoption`),
`ProcessAgent`, and `bins/tk-engine` stand as designed. Later addenda:
the Fairy-Stockfish adapter was never built (2026-09-13) — no such
binary exists, per the Step 7 investigation. This is closed, not open:
Phase 2's criterion 5 (external-anchor) was met with an approved
deviation, substituting the third-party AlphaZero engine
(`third_party/alpha_zero_toguz_Qumalaq`) via the TKP bridge
(`python/alphazero-bridge/tkp_bridge.py`) for Fairy-Stockfish, and
exceeded on all three controls measured
(`experiments/log/2026-09-14-criterion5-alphazero-external-anchor.md`,
`docs/history/fase-2.md` §Closing). Fairy-Stockfish itself is ruled
out, doubly: no fork implements `togyzkumalak`
(`docs/external-contenders.md` §2). A `go`'s `timeout` is now a
floor over the movetime-based wait, and a failed `spawn` no longer
aborts a whole tournament (2026-09-14); `Info::policy` was added to
carry `az`'s root policy, and a filter bug that silently dropped it was
fixed (2026-09-18); a `serve` race that could drop the final `bestmove`
on `quit`/EOF was fixed by joining the search thread (2026-09-19); the
`Threads` option was withdrawn from `tk-engine` — unknown until
multi-threaded search exists (`docs/roadmap.md` §4.3) — but third-party
engines speaking TKP (e.g. `python/alphazero-bridge/tkp_bridge.py`) may
still announce their own.

## Context

Brief §4.3 defines the TKP protocol (inspired by UCI) with
`tkp`/`tkpok`, `id`, `option`, `newgame`, `position startpos|tkfen … moves …`,
`go movetime|nodes|depth|wtime btime`, `info`, `bestmove`, `quit`, and
asks for an adapter for Fairy-Stockfish (a Mind-Sports-Games fork,
`togyzkumalak` variant) as the first external rival and strength anchor
(§7.5). Phase 1's arena only knows in-process agents (`Agent`, ADR
0009) with `TimeControl::{MoveTime, Nodes, Depth, Unlimited}`.

## Options

1. Implement the protocol exactly as the brief sketches it. It is
   missing three things UCI proved indispensable for an external
   referee: synchronization (`isready`), search abort (`stop`), and
   options (`setoption`).
2. Adopt UCI directly. Ruled out: the brief defines TKP, and the move
   and position notation are project-specific.
3. TKP = brief + `isready`/`readyok`, `stop`, `setoption`. Chosen.

For the arena: (a) have the referee speak the protocol directly, (b) a
`ProcessAgent` that implements `Agent` and wraps the process, so the
referee does not change. Chosen: (b).

## Decision

- **Protocol**: the brief's §4.3 plus `isready` → `readyok`, `stop`
  (aborts the search in progress; the engine responds `bestmove` with
  the best move from the last completed iteration), and
  `setoption name <N> value <V>`. Moves use `tk-core`'s notation
  (`docs/notation.md` §1; `x` suffix for tuzdik).
  `position tkfen <7 fields>`. `info` carries `depth`, `nodes`,
  `time` (ms), `nps`, `score` (hundredths of a stone from the mover's
  point of view), and `pv`. Documented in `docs/tkp-protocol.md`; it is
  the specification, the code follows it.
- **Clock**: `go wtime W btime B [winc WI binc BI]` is converted by the
  engine into a `Budget::time` with a trivial manager:
  `remaining / 20 + increment / 2`, capped at `remaining − margin`
  (margin 30 ms). `tk-core`'s `Budget` does not change. The arena adds
  `TimeControl::Clock { base, inc }`, which tracks each player's clock,
  sends `wtime/btime` to external engines, and applies the same
  trivial manager for internal agents.
- **`crates/tk-protocol`**: `Command`/`Response` (parsing and
  `Display`, no I/O), `server::serve(reader, writer, engine)` (the
  engine loop: the search runs on a separate thread with an atomic stop
  flag to service `stop`/`isready`/`quit` while it is thinking), and
  `client::ProcessAgent` (spawns the binary, negotiates `tkp`/`tkpok`,
  applies options, implements `Agent`; `quit` and `kill` on `Drop`; if
  the process dies or does not respond, `choose` panics with a
  descriptive message and the referee records it as `Forfeit::Crash`,
  ADR 0010). Depends only on `tk-core`.
- **`bins/tk-engine`**: `tk-protocol::server` + `tk-agents`. Options:
  `Ruleset` (combo), `Hash` (MB, default 256 as in the brief),
  `EvalFile` (path), `Threads` (reserved, only 1).
- **Fairy-Stockfish adapter** (`tk-protocol::fairy`): a UCI client
  (`uci`, `setoption name UCI_Variant value togyzkumalak`,
  `ucinewgame`, `position fen … moves …`, `go movetime|wtime…`) with
  move and position translation between its format and ours, fixed
  after the investigation in plan §Step 7. Any **rules** discrepancy
  between its variant and `Ruleset::kazakh()` goes to
  `docs/rules-open-questions.md`; the adapter does not patch it. The
  binary is third-party: Gonza downloads it, its path is passed as an
  option, and the repo neither includes nor downloads it.
- **Arena spec**: `tkp:cmd=<path>,args=<a b c>,<option>=<value>` and
  `fairy:cmd=<path>,...` in `AgentSpec`; the `build` factory remains the
  only way to construct an agent from text.

## Consequences

- The arena can pit any TKP-speaking binary against another, including
  `tk-engine` against its own earlier version (strength regression
  between commits, brief §7.1).
- An integration test checks that `tk-engine` at a fixed depth produces
  exactly the same moves as the in-process `ab` agent: the protocol
  adds and removes nothing from the search.
- External engines break exact reproducibility by node count (we do
  not control their counting); pairings against them are always by
  time, and are noted as such in `experiments/ELO.md`.
- `ProcessAgent` blocks one arena thread per process; with
  `--threads N`, `N` external processes run at once, which has to be
  taken into account when measuring at fixed time (one free core per
  process).

## Addendum (2026-09-13) — arena clock and external rival

- **`wtime/btime` from the arena.** The `Agent::choose(&Position, Budget)`
  contract (ADR 0009) does not carry each player's clock, and it is
  not changed. The arena, with `TimeControl::Clock`, applies the
  trivial manager itself (`clock_budget`) and hands **every** agent a
  `Budget::time`; `ProcessAgent` translates it to `go movetime`. The
  external engine's own time manager (`go wtime … btime …`) is
  implemented and tested in `tk-engine`, but the arena does not
  exercise it. This is accepted as a deviation: given equal time
  management rules (`clock_budget` is the same function on both sides,
  with a cross-test), the result is equivalent; if an external rival
  ever needed its own manager, a side channel
  (`ProcessAgent::set_clock`) would be added without touching `Budget`.
- **Fairy-Stockfish does not implement togyzkumalak.** The
  investigation in plan §Step 7 (`rules-researcher`, with evidence:
  `variants.ini` and `variant.cpp` from the official repository with no
  mancala variant whatsoever; the Mind-Sports-Games organization has no
  `Fairy-Stockfish` fork, only `Fairy-Stockfish-Lib/-Rust/-Java` with no
  mancala; playstrategy.org plays togyzkumalak with its own Scala rules
  engine in `strategygames`, and its bots are
  `PS-Random-Mover`/`PS-Greedy-*`) disproves brief §4.3 and §5's
  premise. The `tk-protocol::fairy` adapter **is not implemented**:
  there is no binary to adapt to. What to do about acceptance criterion
  5 (external strength anchor) is a brief decision that belongs to
  Gonza; see `docs/history/fase-2.md` §Deviations.

## Addendum (2026-09-14) — a `go`'s `timeout` as a floor, and a failed `spawn` no longer aborts the tournament

A real tournament against an external TKP bridge (AlphaZero) at
`movetime=1000` was aborted completely twice, losing the progress
already played each time (77 pairs each): the laptop entered *modern
standby* mid-run due to external causes, not a resource leak
(confirmed with exhaustive measurement). The diagnosis found two
independent bugs, both fixed:

- **A `go`'s explicit `timeout` was a phantom ceiling, never applied.**
  `timeout=N` from the spec `tkp:cmd=...,timeout=N` never protected the
  wait for a `bestmove` after a `go`: with a time budget
  (`movetime`), the actual wait was always `movetime + 5 s` of constant
  margin (`TIME_BUDGET_GRACE`), ignoring `timeout` entirely, so
  `timeout=15000` gave no extra margin over `movetime=1000` when the
  process took a while to get CPU time back after resuming from
  suspension. Fixed: `ProcessAgent::choose` computes the wait as
  `max(movetime + TIME_BUDGET_GRACE, timeout)` (`go_wait`,
  `crates/tk-protocol/src/client.rs`) — `timeout` becomes a **floor**
  on the budget-based wait, never a substitute. Accepted consequence:
  when the budget is **not** time-based (`nodes`/`depth`/`infinite`)
  and there is an explicit `timeout` smaller than the default margin,
  that `timeout` no longer bounds the wait on its own (it used to);
  the wait stays unbounded, the same as when there is no `timeout` at
  all — accepted because that was not the incident's case, and a long
  wait on `nodes`/`depth` is, if anything, the safe side. Documented in
  `docs/tkp-protocol.md` §5b.
- **A `spawn` failure mid-tournament no longer aborts the whole
  progress.** `crates/tk-arena/src/tournament.rs` propagated any
  `build_agent` failure (including a failed `ProcessAgent::spawn` for
  the same reason: the operating system taking a while to service the
  process) as a fatal error that aborted the entire `match`/tournament
  without writing any partial result. Fixed with an early check in
  `run_match` — a trial `spawn` per agent before handing out pairs,
  fatal if it fails, so it still fails fast and with a clear message
  against a genuinely broken engine (missing binary, a checkpoint that
  does not load) — and tolerance afterwards: inside the game loop, a
  `build_agent` failure for one specific game, with both agents already
  validated at the start of the match, is recorded as that game's
  `Forfeit::Crash` (the same mechanism as a `panic!` in `choose`) and
  the tournament continues with the rest (`run_pair`,
  `crates/tk-arena/src/tournament.rs`). This is not a rules or
  crate-architecture decision, it is arena robustness: no new ADR is
  opened for this.

## Addendum (2026-09-18) — Closing Phase 7: `Info::policy`, and the filter that silently discarded `az`'s progress

Gonza wanted to see, while playing in `bins/tk-play`, the policy the
network proposes at the root against what the search ends up deciding.
The data already existed
(`GumbelReport::policy_target`/`policy_logits`, ADR 0016) and was being
thrown away: nothing in the protocol had anywhere to carry it, and a
`go` that actually thinks blocked the whole server (see the equivalent
addendum in `docs/architecture.md`, `bins/tk-play` section, for the
half of this story that does not touch the protocol).

- **New field, additive change: `Info::policy: Vec<PolicyEntry>`.**
  `PolicyEntry { mv: String, target: f32, logit: f32 }` — one entry per
  legal move at the root, `target` is
  `GumbelReport::policy_target`/`logit` is `GumbelReport::policy_logits`
  for that move, in the project's two-digit notation (same as
  `Info::pv`'s entries). In the line's text it goes as
  `info ... policy <N> <mv> <target> <logit> ...` with **the count `N`
  explicit up front**, unlike `pv`/`string`, which consume up to the
  end of the line because nothing in this project emits anything after
  them — `policy` does need to coexist with `pv` on the same line (both
  are properties of the same completed round of
  `search_gumbel_watched`), so it cannot use that same convention.
  Empty for the classical path (PVS/MTD(f)), which never has a network
  policy to report — absence, not a degenerate per-move entry, is how
  "not applicable here" is written, the same convention already used by
  `depth == 0` for `az`'s lack of a uniform tree depth.
- **`Info` and `Response` lose `Eq`, stay at `PartialEq`.** `f32` has
  no total order, and `Info::policy` introduces it into the type. It is
  a contract change, although no code in the repository depended
  specifically on `Eq` (`assert_eq!` in the tests only requires
  `PartialEq + Debug`, checked by grep before accepting the loss).
- **A defect found and fixed while implementing it, not before.**
  `ProcessAgent::choose_watched` (new in this phase: like `choose`, but
  with a cancellation flag and an `on_info` callback invoked as soon as
  each line arrives, without waiting for `bestmove`) distinguished a
  real progress line from a diagnostic `info string ...` by checking
  `info.depth.is_some()`. That test was only equivalent to "this is
  real progress" because, until now, everything the classical path
  emits as progress always carries `depth`. The lines `az` emits (via
  `AzAgent::choose_with_insight` → `search_gumbel_watched`, ADR 0016's
  Phase-7-closing addendum) never carry `depth` — there is no uniform
  tree depth to report, the same reason `AgentReport::depth` for `az`
  is always `0` — so that filter discarded **all** of them, silently,
  with no error or warning: the network's policy would have arrived
  dead over the wire the first time anyone used the feature for real,
  not from a noisy failure a test against a double of the engine would
  have caught earlier. Fixed to check `info.string.is_none()` (a pure
  `info string ...`, with no other field, is exactly the only thing
  that truly needs to be discarded). The test backing this runs against
  the real `tk-engine` binary, not against a double.

## Addendum (2026-09-19): the engine's return channel is not a termination signal

A test in `crates/tk-protocol` itself started failing intermittently in
CI — the same commit failed in one run and passed in another — without
reproducing on the development machine or in 60 consecutive
repetitions. The cause was neither the test nor anything added that
day: it was a **real race in production code**, present since
2026-09-13 (commit `fc81963`).

`serve` spawned the search on a thread and **discarded its
`JoinHandle`**, using the channel through which that thread returns the
engine as if it were the "search finished" signal. It is not. The
thread does two things, in this order:

1. it returns the engine through the channel,
2. it writes the `bestmove` line.

That order is deliberate and remains correct: `fc81963` fixed it so
that a `position`/`go` sent right after seeing `bestmove` would not be
answered `busy`. What was wrong was treating step 1 as if it implied
step 2. On receiving `quit` (or on reaching EOF), `serve` waited on the
channel and returned — at step 1 — **with `bestmove` still unwritten**.
The comment claiming "so the worker thread never outlives `serve`" was
literally false.

**It was not just test fragility.** `bins/tk-engine` calls `serve` and
its `main` returns right after: a `go` followed by closing standard
input could kill the process with its last move unwritten, and the
referee would see it as a truncated session. Measured with a harness of
20,000 sessions: `bestmove` was lost in **21**, 0.1%. That is a low
enough rate to never have shown up in any project measurement — phase
closeouts report zero forfeits across thousands of games — and high
enough to bring CI down every so often.

Fix: `serve` keeps the `JoinHandle` in its own variable, separate from
the channel, and calls `join()` at the three points where a search
finishes or gets replaced (`quit`, EOF, and the next `go`). The
worker's `send` → `bestmove` order is not touched. With the fix:
**0 losses in 400,000 sessions**, including 100,000 with the CPU
saturated.

The lesson, which is the reason for this addendum: **a channel that
carries a resource back is not a valid signal that the work has
finished**, unless it is the last thing the producer does. Here it was
not, by one write. The two regression tests
(`quit_right_after_go_waits_for_bestmove` and
`eof_right_after_go_waits_for_bestmove`) force the window with a writer
that delays **only** the `bestmove` line by 50 ms: without the `join`
they fail deterministically and with CI's exact symptom; with it, those
50 ms elapse inside `serve`.

## Addendum (2026-09-19) — the `Threads` option is withdrawn

The §Decision section listed `Threads` among `bins/tk-engine`'s options
as "reserved, only 1". It is withdrawn: the engine is single-threaded
(there is no parallel search anywhere in `tk-search`) and announcing a
`Threads` option with `min=max=1` was misleading — it suggested a real
setting where there is none. A `setoption name Threads value <N>` now
responds "unknown option", the same as any other unrecognized name. It
will come back once multi-threaded search exists
(`docs/roadmap.md` §1.1); until then it is not an engine option.

This is `bins/tk-engine`'s business, not the protocol's:
`crates/tk-protocol` does not dictate which options an engine
announces. In particular, `python/alphazero-bridge/tkp_bridge.py`
still announces `Threads` on its own — it is a third-party engine
speaking TKP, not `tk-engine`, and this withdrawal does not reach it.

## Addendum (2026-09-24) — `go` needs a limit; `go infinite` searches until `stop`

Consequence of the ADR 0009 addendum of the same date. A `go` with no
limit is a protocol error: the server answers
`info string error: go needs a limit: …` and `bestmove none` (the
`bestmove` is required: `ProcessAgent` would otherwise wait forever).
`go infinite` is a real search until `stop`, internally a one-year time
budget; before, the `az` path ran 32 simulations and returned. The
server asks the engine's new `Engine::check_budget` (default: accept)
before searching, so `tk-engine` with `NetFile` rejects a depth-only
`go` the same way. The client never sends `go infinite` for a limitless
budget any more; it asserts the budget instead. `python/alphazero-bridge`
is a third-party engine and keeps its own behaviour.

## Addendum (2026-09-28) — `RepetitionDraw` and a new option type, `check`

ADR 0023 adds `tk-engine`'s `RepetitionDraw` option (`type check default
true`, applied to the engine's own `Ruleset::repetition_draw` and
reapplied on every `new_game`/`Ruleset` `setoption`, the same pattern
`Seed`/`BookTemperature` already follow). This is the first boolean
option this protocol needed, so `OptionKind` gains a fourth variant,
`Check { default: bool }`, alongside `Combo`/`Spin`/`Str`: `option name
<N> type check default <true|false>`, set with `setoption name <N> value
true|false`. `Engine::search` also gains `history: &[u64]`
(`tk_core::Game::history`): `serve` rebuilds it from `position …
moves …` via a `tk_core::Game` and passes it through, so the engine's own
repetition heuristic sees the real game history, not just the current
position. Both are additive: no existing `Command`/`Response`/`OptionKind`
variant changes shape, and an engine or arbiter that does not know
`RepetitionDraw`/`type check` is unaffected (the arena already tolerates
an unknown option being rejected, ADR 0010's addendum on `Seed`).
`tk_protocol::client::ProcessAgent` accepts `history` for parity with the
`Agent` trait but does not send it -- see ADR 0023's own addendum on that
limitation.

## Addendum 2026-10-05: `info policy` carries visits and Q per move

Approved by Gonza on 2026-10-05, changing the wire format of the "Bloque 2"
`policy` field above (TKP is one of the two compatibility exceptions of ADR
0021 D7, hence the explicit approval).

- **`PolicyEntry` grows two fields**: `visits: u32` (`GumbelReport::visits`,
  the root visit count of that move) and `q: f32` (`GumbelReport::policy_q`:
  expected result from the side to move's point of view, in `[-1, 1]`; `1.0`
  for a proven win, otherwise the move's `completedQ`, the same value
  `best_value` takes for the chosen move).
- **Wire format**: `info ... policy <N> <mv> <target> <logit> <visits> <q> ...`,
  five tokens per entry, the leading count `N` unchanged. Example:
  `info nodes 128 policy 2 19 0.5 -1.5 12 0.25 28 0.25 -0.75 0 -1 pv 19`.
  A line in the old three-token format is a syntax error (no compatibility
  shim).
- **Why**: the web analysis panel shows visits and Q per move. Under Gumbel
  `target` is nearly one-hot (the sigma transform dwarfs the prior), so on its
  own it says little about how the search ranked the alternatives; visits and
  Q do.

## Addendum 2026-10-10: a bare `tk-engine` plays the v1

TKP is untouched (same options, same grammar); only the engine's defaults
change, for the v1 end state.

- **Defaults.** At start `tk-engine` looks for the champion's `NetFile`
  (`data/nets/kazakh/fb311c-gen20.safetensors`), `BookFile`
  (`data/books/kazakh-fb311c-gen20.tkb`) and `TbPath` (`data/tablebases/kazakh`)
  relative to the working directory, then relative to the repository root found
  by walking up at most four directories from the executable (the first one
  containing `data/nets/kazakh`). The three relative paths are one constant
  block in `bins/tk-engine/src/main.rs`; crowning a new champion edits it.
- **Fallback.** Without the network the engine is the classical searcher (the
  book and tablebases are only applied together with the network) and prints
  `info string no default network found; playing the classical searcher (set
  NetFile)` at its first `go`. A default set that fails to load falls back the
  same way, with the error on stderr.
- **Advertised and clearable.** The `option` lines show the resolved paths as
  `default` (`<empty>` when none). `setoption name NetFile|BookFile|TbPath value`
  with an empty value clears the option (`TbPath` accepts it now); an empty
  `NetFile` selects the classical searcher.
- **Measurements stay explicit.** `tk-arena` pins `NetFile`, `BookFile` and
  `TbPath` empty on every `tkp:` agent whose spec does not set them, but only
  those the engine advertised with a non-empty default (`ProcessAgent::clear_advertised_defaults`; third-party engines are sent nothing) (next to
  `Threads 1`/`TreeMB 1024`, roadmap 4.8), and `tk-play serve` sends all three
  for every rival level. No existing measurement changes.
- **Config line.** The first-`go` `info string config` also reports
  `NetFile`/`BookFile`/`TbPath` (`none` when unset).
