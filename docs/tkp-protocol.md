# TKP Protocol

Specification of the text protocol between an arbiter and a Toguz
Korgool engine (brief §4.3, ADR 0013). Inspired by UCI, with `tk-core`'s
own move and position notation (`docs/notation.md`). Implemented by
`crates/tk-protocol` (`message`, `server`, `client`) and `bins/tk-engine`;
all examples in this document are taken from the tests of those two
pieces.

A session is lines of text over `stdin`/`stdout`, one per line, ASCII,
with no hidden state between lines except what each command documents.

## 1. Commands from the arbiter to the engine

| Command | Syntax | Response |
| ------- | -------- | --------- |
| Identification | `tkp` | `id name <...>`, `id author <...>`, one `option ...` per option, `tkpok` |
| Synchronization | `isready` | `readyok` (also while the engine is searching) |
| New game | `newgame` | none; the engine forgets the previous game's state and the position returns to the current ruleset's initial position |
| Option | `setoption name <N> value <V>` | none, or `info string error: ...` if `<V>` is not valid |
| Position | `position startpos \| tkfen <7 fields> [moves <m1> <m2> ...]` | none, or `info string error: ...` if a move is not legal (the previous position is kept intact) |
| Search | `go [movetime <ms>] [nodes <n>] [depth <d>] [wtime <ms> btime <ms> [winc <ms>] [binc <ms>]] [infinite]` | one or more `info` lines, then `bestmove <move>` (or `bestmove none`) |
| Abort | `stop` | the engine closes the ongoing search and returns `bestmove` from the last completed iteration |
| Quit | `quit` | none; the engine terminates |

Examples (from `crates/tk-protocol/src/message.rs`, round-trip tests):

```
setoption name Hash value 128
position startpos moves 76 43
position tkfen 9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 - - w 1 moves 76 43
go depth 4
go wtime 60000 btime 58000 winc 1000 binc 1000
go infinite
```

`go infinite` searches until `stop` arrives, with no time limit for the
engine to reason about internally either: `tk_protocol::server::serve`
implements this as a real `Budget::time` of one year
(`server::INFINITE_GO_TIME`), not a distinct "unbounded" search mode
(roadmap §5).

The `moves` moves use the two-digit notation from `docs/notation.md`
§1 (suffix `x` when the move creates a tuzdik). The `tkfen` field is the
seven TK-FEN fields (`docs/notation.md` §2) as-is, space-separated; the
server joins them to pass to `Position::from_tkfen`.

### The `Ruleset` option

The server itself interprets `setoption name Ruleset value <name>`, not
the engine: if `<name>` is one of `Ruleset::by_name` (`kazakh`, `kyrgyz`,
`kozdatu`, `bestemshi`), it changes the current ruleset, the position
returns to that ruleset's initial position, and the server calls
`Engine::new_game` with the new ruleset (the transposition table and any
other engine state would otherwise carry values from the previous
ruleset); if it doesn't recognize it, it responds
`info string error: unknown ruleset "..."` and changes nothing. `tkp`
always announces this option before the engine's own options:

```
option name Ruleset type combo default kazakh var kazakh var kyrgyz var kozdatu var bestemshi
```

### The clock: `wtime`/`btime`

When `go` carries neither `movetime` nor `infinite`, the engine converts
the clock of the player to move into a time budget with the trivial
manager (`clock_budget_trivial`, ADR 0013; `crates/tk-protocol/src/server.rs`):

```
budget = min(remaining / 20 + increment / 2, remaining - 30 ms), with a minimum of 1 ms
```

Examples: `clock_budget_trivial(60000, 1000) == 3500`,
`clock_budget_trivial(20, 0) == 1`. If there is no clock either (a bare
`go` with none of `movetime`/`nodes`/`depth`/`wtime`/`btime`/`infinite`), the
engine no longer searches without limit: it rejects the command with
`info string error: go needs a limit: movetime <ms>, nodes <n>, depth <d>,
wtime/btime <ms>, or infinite` followed by `bestmove none`, instead of
silently falling back to a fixed simulation count.

There is also `clock_budget` (four arguments: remaining time, increment,
stones on the board, and total stones of the ruleset), the adaptive
estimator from ADR 0017 D5 that takes the position into account instead
of always assuming 20 moves remaining (`clock_budget(60_000, 1_000, 162,
162) == 2_500`, different from the trivial one). It is not the one
`bins/tk-engine` uses by default: it was measured by SPRT directly
against `clock_budget_trivial`, the same agent on both sides, and was
not distinguished from it (−2.2 Elo [−23.0, +18.6], no decision,
`experiments/log/2026-09-17-phase6-step2-rerun-adaptive-vs-trivial.md`),
so the TKP server went back to the
trivial one and stayed there. `clock_budget` remains implemented and
reachable (`tk_clock::ClockManager::Adaptive`), it's just not
the default for any consumer.

## 2. Responses from the engine to the arbiter

| Response | Syntax |
| --------- | -------- |
| Identification | `id name <text>` / `id author <text>` |
| Option | `option name <N> type combo default <D> var <v1> var <v2> ...` / `option name <N> type spin default <D> min <MIN> max <MAX>` / `option name <N> type string default <D>` (the literal `<empty>` when the default is the empty string) / `option name <N> type check default <true\|false>` (ADR 0023: a boolean, set with `value true`/`value false`) |
| End of identification | `tkpok` |
| Ready | `readyok` |
| Search progress | `info depth <d> nodes <n> time <ms> nps <nps> score <hundredths> hashfull <‰> pv <m1> <m2> ...` |
| Diagnostic | `info string <text>` (including `info string error: ...`) |
| Chosen move | `bestmove <move>` or `bestmove none` |

Real example (`crates/tk-protocol` tests):

```
info depth 6 nodes 4210 time 12 nps 350833 score 14 hashfull 3 pv 76 43 21
bestmove 36x
```

`score` is in hundredths of a stone from the point of view of the side
to move in the position passed to `go` (`tk_core::Score`, brief/ADR
0009). `pv` is the full principal variation, each move in two-digit
notation relative to the position in which it is played (not all
relative to the root). `bestmove none` is emitted when the position
passed to `position` is already terminal or has no legal moves; the
engine never gets to search.

## 3. `isready` and `stop` during search

While the engine is searching (after a `go`, before emitting
`bestmove`):

- `isready` responds with `readyok` immediately, without waiting for the
  search to finish.
- `stop` sets the abort flag; the engine closes the ongoing iteration
  and emits `bestmove` with the best move from the last completed
  iteration (or a partial root improvement, if there was one before the
  abort).
- `quit` is equivalent to `stop` followed by waiting for the engine to
  finish before closing the session.
- Any other command (`tkp`, `newgame`, `setoption`, `position`, `go`)
  while searching responds with `info string error: busy` and has no
  effect.

## 4. `docs/notation.md` and TK-FEN

`docs/tkp-protocol.md` does not repeat the move notation or TK-FEN: they
are exactly those of `docs/notation.md` §§1–2. The only addition from
TKP is that the TK-FEN of `position tkfen ...` travels as seven
space-separated tokens instead of a single quoted string.

## 5. `crates/tk-protocol`

- `message`: `Command`/`Response` and their helper types (`GoParams`,
  `Start`, `Info`, `OptionDesc`, `OptionKind`), with `FromStr`/`Display`
  that round-trip exactly; `ruleset_name`, `clock_budget_trivial` (the
  trivial manager from ADR 0013, the one `server` uses by default), and
  `clock_budget` (the adaptive estimator from ADR 0017 D5, opt-in — see
  above).
- `server::serve(reader, writer, engine)`: the loop above, for any type
  that implements `server::Engine`. The search runs on a separate
  thread; the main loop keeps handling `isready`/`stop`/`quit` in the
  meantime.
- `client::ProcessAgent`: implements `tk_core::Agent` by spawning an
  external binary and speaking TKP to it (`ProcessAgent::spawn`,
  `from_params`). An I/O failure, an illegal `bestmove`, or a timed-out
  wait are a `panic!`; the arena's arbiter catches it as
  `Forfeit::Crash` (ADR 0010).

### The greeting has a default timeout

`ProcessAgent::spawn` and `Agent::new_game` wait for `tkpok` and
`readyok` respectively with the `timeout` passed to them; if none was
given, they wait **10 s** instead of indefinitely (an engine that stays
silent at startup or between games is almost certainly stuck). `go`, on
the other hand, keeps the previous behavior when there is no explicit
`timeout`: if the budget is not time-based, it waits with no limit (so
as not to cut off a long `depth`/`nodes` search); if it is time-based
(`movetime`), it waits `movetime` plus a 5 s margin.

When there is an explicit `timeout`, it acts as a **floor** on that
`go` wait (`ProcessAgent`'s `go_wait`, `crates/tk-protocol/src/client.rs`):
`max(movetime + 5 s, timeout)` with a time-based budget, or directly
`timeout` when there isn't one. Before this, a large `timeout` gave no
protection at all to a move with a short `movetime` (e.g.,
`movetime=1000`): the actual wait was always `movetime + 5 s`, and an
external process that took a while to get CPU time (the observed case:
the operating system entering suspend) could trigger a spurious
`Forfeit::Timeout` despite a configured `timeout=15000`.

## 5b. `tk-arena` as a TKP client (agent `tkp:...`)

The agent name `tkp` (`AgentSpec::parse("tkp:cmd=...,args=...,...")`,
see `crates/tk-arena/src/agents.rs`) builds a `ProcessAgent` with
`ProcessAgent::from_params`, which interprets the parameters as
follows:

| Key | Meaning |
| ----- | ----------- |
| `cmd` | Path to the executable (required). |
| `args` | Command-line arguments, `;`-separated (e.g., `args=--foo;bar`). |
| `timeout` | Wait time, in **milliseconds**. Bounds the greeting (`tkpok`/`readyok`) with no further nuance. For a `go`, it is a **floor**, not a substitute: if the move's budget is time-based (`movetime`), the actual wait is `max(movetime + 5 s margin, timeout)` — never less than `timeout`, even if `movetime` is short. If the budget is not time-based (`nodes`/`depth`/`infinite`), `timeout` bounds nothing by itself: the wait is always unbounded (so as not to cut off a long search), whatever `timeout` is. |
| any other key | Sent as `setoption name <key> value <value>` after the greeting. |

Example: `tkp:cmd=./tk-engine,timeout=30000,Hash=128` launches
`./tk-engine`, waits up to 30 s for the greeting, applies
`setoption name Hash value 128`, and waits for `isready`/`readyok`.

For each move, if the time control is `TimeControl::Clock`, the arena
itself computes the budget with the `ClockManager` set for that side
(`ClockManager::Trivial` by default, which wraps
`tk_clock::clock_budget_trivial`; `ClockManager::Adaptive`, opt-in,
which wraps `tk_clock::clock_budget` — see the test
`clock_budget_trivial_agrees_with_tk_clock` in
`crates/tk-protocol/src/message.rs` for the mathematical equivalence of
`tk-protocol`'s own `clock_budget_trivial` wrapper with its `tk-clock`
counterpart) and sends `go movetime
<ms>`, never `go wtime/btime`: the external engine doesn't need to
keep its own game clock, just respond to `movetime`. With
`TimeControl::MoveTime` the arena likewise sends `movetime`; with
`Nodes`/`Depth` it sends `nodes`/`depth` instead
(`ProcessAgent::choose`, `crates/tk-protocol/src/client.rs`). There is no
`TimeControl::Unlimited` any more (roadmap §5): a `Budget` that sets none of
time/nodes/depth is an error, and `ProcessAgent::choose_watched` asserts this
before ever building a `go` string — it never sends the literal `infinite`
token itself; only `tk_protocol::server::serve` (the TKP server loop every
engine binary, including `bins/tk-engine`, is built on) parses `infinite` as
a distinct `go` argument, for a caller other than `ProcessAgent` that sends
it.

## 6. `bins/tk-engine`

The reference engine: `tk-search` + `tk-eval` behind `tk-protocol`, with
`tk-agents`' Gumbel AlphaZero agent as an alternative path since Phase 6
(`NetFile`). **The v1 configuration is that alternative path, and a bare engine plays
it**: at start the engine looks for the champion's files
(`data/nets/kazakh/fb311c-gen20.safetensors`,
`data/books/kazakh-fb311c-gen20.tkb`, `data/tablebases/kazakh`; the tablebases
are not versioned) and, optionally, the long-budget network
`data/nets/kazakh/fb36-res3.safetensors` (`LongNetFile`) relative to its working directory and then relative to the
repository root above its executable (at most four levels up), each file
independently. The `option` lines advertise what was found as their
`default` (`<empty>` when nothing). Without the network the engine is the
classical alpha-beta searcher and says so in an `info string` at the first
`go`; the book and tablebases are only applied together with the network. An
explicit `setoption name NetFile value` with an empty value (likewise
`BookFile`, `TbPath`) clears the option, which makes the engine classical
again. `Threads` and `TreeMB` adapt to the machine (below). The first `go`
prints `info string config Threads ... TreeMB ... NetFile ... LongNetFile ... (from N ms) BookFile ... TbPath ...`
(`none` for an unset file). The PlayStrategy bot sends its own files.
Options: `Ruleset` (served by the server, not the engine),
`Hash` (MB, `spin default 256 min 1 max 65536`), `EvalFile` (`string`,
path to a `Weights::load` weights file), `TbPath` (`string`, path to a
tablebase layer directory — same pattern as `EvalFile`, Phase 3 Step 4,
ADR 0014, optional), `NnueFile` (`string`, path to a quantized NNUE
network, ADR 0015, Phase 4), `NetFile` (`string`, path to a Gumbel
AlphaZero `.safetensors` network; when given a value, the engine plays with
`az:net=<path>` instead of the classic `Searcher`, ADR 0017, Phase 6
Step 1), `BookFile` (`string`, path to an opening book `.tkb`; a
covered position is played directly without searching, with or without
`NetFile`, ADR 0018, Phase 6 Step 4), `LongNetFile` (`string`, path to a
second `az` network that plays every move whose time budget is at least
`LongNetMs`; no effect without `NetFile`; a search with no `go` time budget
always uses `NetFile`'s network) and `LongNetMs` (`spin default 1000 min 1`,
milliseconds), and
`Seed` (`spin default 0 min 0 max 9223372036854775807`, roadmap §5: the
seed `NetFile`'s `az` agent is built with; rebuilds `net_agent` in place
when one already exists). `Seed` drives `az`'s own search only -- the
book is deterministic (ADR 0018 addendum 2026-10-09: the former `BookSeed` and
`BookTemperature` options were removed). `Seed` carries a
full `u64`; the `spin`'s `max` above (`i64::MAX`) is only the largest
value the wire's `spin` metadata can describe, not an actual limit
(`tk-engine` parses the value straight into a `u64`, no range check
against that metadata). All strings are empty by default, with no
effect on behavior prior to their existence until given a value.

`RepetitionDraw` (`check default true`, ADR 0023) sets the engine's own
`Ruleset::repetition_draw`: `true` draws a game on the third occurrence of the
same Zobrist key (and enables the search-side repetition heuristic); `false`
is for a server that does not apply the rule (PlayStrategy, ADR 0020). It
survives `newgame` and `Ruleset` changes. Any other value is rejected.

`tk-arena`'s `build_agent` (`crates/tk-arena/src/agents.rs`) sends its
own per-seat `seed` to a `tkp:` agent as `Seed` automatically, unless
the spec sets `Seed` itself. Sent with `ProcessAgent::try_set_option`
rather than through the usual `spec`-params-become-`setoption`s path,
so an engine that rejects `Seed` as an unknown option does not forfeit
the match over it, unlike every other `tkp:` option; any other kind of
rejection (the option is known but the value is bad, say) still fails
loudly.

`Threads` (`spin default 0 min 0 max 64`, roadmap 4.3; `0` = automatic since
roadmap 4.8) is the number of search threads `NetFile`'s `az` agent uses for
one move (`az:...,threads=N`). Automatic is `min(available cores, 8)`.
It is handled like `Seed`: stored whenever set, and `net_agent` is rebuilt in
place when one already exists; the alpha-beta path ignores it. A value
outside 0..64, or one that is not a number, is rejected. At fixed nodes
(`go nodes N`) the result is exactly `Threads=1`'s, so the option matters
only under a clock; the engine does not check it against the machine's
cores. An arbiter that never sends it gets the automatic value, so a
measuring arbiter must send it explicitly: the arena pins `Threads 1` (and
`TreeMB 1024`) on every `tkp:` agent whose spec does not set them, tolerating
an engine that does not know the option; a `tkp:` spec sets another value
(`tkp:cmd=...,Threads=4`), and `tk-arena-cli` counts it when it warns about
oversubscription.

`TreeMB` (`spin default 0 min 0 max <largest addressable tree>`, roadmap 4.8;
`0` = automatic) is the byte cap in MiB of one search tree of the `az` agent
(`az:...,tree_mb=N`), handled like `Threads`. Automatic is
`clamp(available RAM at engine start / 2, 256 MiB, max)`: the other half is
left for tablebase probes (which load layer files lazily), the OS and the
network; if the available memory cannot be read it is 1024 MiB. A value above
the maximum is rejected. The first `go` with a network loaded reports the
resolved values in `info string config Threads N (auto|set) TreeMB M
(auto|set)`.

See also: ADR 0013, `docs/notation.md`.
