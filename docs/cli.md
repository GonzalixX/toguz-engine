# Command-line usage

Manual for the workspace binaries: subcommands, options and real examples.
For what each binary is and which phase it came out of, see
`docs/architecture.md` and `CLAUDE.md` §Crates. To build them, see
`README.md` §Quick start.

All examples run from the repository root (the binaries find `data/` by
relative path). Release builds are in `target/release/` (on Windows with
`.exe`).

- [`tk-tools`](#tk-tools)
- [`tk-arena-cli`](#tk-arena-cli)
- [`tk-selfplay`](#tk-selfplay)
- [`tk-tbgen`](#tk-tbgen)
- [The search engine (`ab`, Phase 2)](#the-search-engine-ab-phase-2)
- [`tk-engine` and the TKP protocol](#tk-engine-and-the-tkp-protocol)
- [`tk-tools solve`](#tk-tools-solve)
- [`tk-tools book`: opening book](#tk-tools-book-opening-book)
- [`tk-tools opening-suite`: fixed opening suite](#tk-tools-opening-suite-fixed-opening-suite)
- [`tk-play`: playing and analysing your own games](#tk-play-playing-and-analysing-your-own-games)
  - [`tk-play serve`: browser board](#tk-play-serve-browser-board)
- [External anchor: AlphaZero bridge (`python/alphazero-bridge/`)](#external-anchor-alphazero-bridge-pythonalphazero-bridge)
- [PlayStrategy bot (`python/playstrategy-bot/`)](#playstrategy-bot-pythonplaystrategy-bot)

## `tk-tools`

Subcommands: `perft`, `tkfen`, `tkn check`, `solve`, `dataset`,
`tablebase-stats`, `nnue-dataset`, `book build`/`book stat`,
`opening-suite generate`/`opening-suite select`, `version`
(`bins/tk-tools/src/main.rs`).

Real examples, run against this repository:

```sh
$ ./target/release/tk-tools perft --depth 6
perft from the initial position of kazakh (9 pits per side, 162 stones), 16 threads
depth           leaves         time          nodes/s
    1                9       0.000s          1914894
    2               73       0.000s          1224832
    3              613       0.000s         14951220
    4             5199       0.000s         66997423
    5            43184       0.000s        382836879
    6           360035       0.000s        986667580
```

```sh
$ ./target/release/tk-tools tkfen "9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 - - w 1"
          9   8   7   6   5   4   3   2   1
black     9   9   9   9   9   9   9   9   9   kazan   0
white     9   9   9   9   9   9   9   9   9   kazan   0
          1   2   3   4   5   6   7   8   9
white to move, ply 0

9 legal move(s):
  19
  21
  32
  43
  54
  65
  76
  87
  98
```

```sh
$ ./target/release/tk-tools tkn check partida.tkn
OK: 1 ply, ruleset Ruleset { pits_per_side: 9, ... }, outcome Some(Outcome { winner: White, score: (82, 79), termination: Threshold })
[Event "Example: threshold finish"]
...
1. 91 (82)
1-0
```

`tkn check` reprints the file in its canonical form on `stdout` and exits
with code 1 if it doesn't validate (parse error or illegal move). With
`--quiet`/`-q` it only reports the number of games read, without
reprinting them (useful for large multi-game files, like the ones the
arena writes). Deep perft (9-11) uses `rayon` and needs the binary built
in release mode; in debug mode it would be unfeasible.

`dataset`, `tablebase-stats` and `nnue-dataset` have their own help
(`tk-tools <subcommand> --help`); `tablebase-stats` is documented in the
context of the endgame tablebases (`docs/tablebase-format.md`,
`docs/history/fase-3.md`) and `nnue-dataset` in the context of NNUE
(`docs/nnue-encoding.md`, `docs/history/fase-4.md`).

## `tk-arena-cli`

Launcher for the Phase 1 arena (`crates/tk-arena`, ADR 0010). Three
subcommands, all sharing the same options (`CommonArgs`):

```sh
cargo build --release -p tk-arena-cli

# One pairing between exactly two agents
./target/release/tk-arena-cli match --agent greedy-capture --agent random \
  --pairs 2000 --seed 1 --out fase1-greedy-capture-vs-random

# Everyone against everyone
./target/release/tk-arena-cli round-robin \
  --agent random --agent greedy-capture --agent greedy-eval \
  --pairs 1000 --seed 1 --out fase1-round-robin

# One agent (the challenger, listed first) against a panel
./target/release/tk-arena-cli gauntlet --agent greedy-capture \
  --agent random --agent greedy-eval --pairs 500 --seed 1

# The champion (network + tablebases, no book) against the NNUE baseline,
# on the balanced suite, fixed pair count (a decision under ADR 0019)
./target/release/tk-arena-cli match   --agent "az:net=data/nets/kazakh/fb311c-gen20.safetensors,tb=data/tablebases/kazakh"   --agent "ab:nnue=data/nets/kazakh/nnue-v3.safetensors"   --openings data/openings/kazakh-balanced-600.txt --pairs 200   --tc movetime=100 --seed 1048576 --out champion-vs-ab-nnue

# An external TKP engine against the internal searcher (ADR 0013)
./target/release/tk-arena-cli match \
  --agent "tkp:cmd=target/release/tk-engine.exe,Hash=16" --agent ab:depth=6 \
  --pairs 200 --seed 1 --tc movetime=100
```

Main options:

| Option | Meaning | Default |
| --- | --- | --- |
| `--agent NAME[:k=v,...]` (repeatable) | Agent spec: `random`, `greedy-capture`, `greedy-eval`, `ab` (alias `ab-classic`; `ab-nnue` is the same agent with `nnue=<path>`), `uct` (alias `mcts`, MCTS/UCT baseline with no network, Phase 5, accepts `c=` only — no `simulations=`: MCTS ignores depth, and the caller's `--tc` budget alone decides the search size now, roadmap §5), `az` (alias `gumbel-az`, Gumbel AlphaZero agent, requires `net=<path.safetensors>`, Phase 5) — real list in `AGENT_NAMES`, `crates/tk-agents/src/spec.rs`. Accepts `seed=`, and `greedy-eval`/`ab` also accept the evaluation weights (`greedy-eval` does **not** accept `tb=`/`nnue=`, only `ab` does). `tb=<path>` (endgame tablebase, ADR 0014) and `book=<path>` (opening book, ADR 0018) are accepted by `ab` **and** `az`; `nnue=<path>` (NNUE network, ADR 0015) only by `ab`. `az`/`gumbel-az` also accepts `simulations=` (sizes only the first round under a time-only `--tc`; a `nodes=` `--tc` overrides it outright), `m=`, `c_visit=`, `c_scale=`, `c_puct=` (Gumbel top-*k* + *sequential halving* hyperparameters, ADR 0016 D7), `c_base=<f32>` (roadmap 4.7: AlphaZero's growing-exploration `c_base`, must parse as a strictly positive `f32`; default 2000 (roadmap 4.7, measured 2026-09-28): the non-root PUCT coefficient at a node with `N` parent visits is `c_puct + ln((1 + N + c_base) / c_base)`) and `normalise_q=true\|false` (default `false`, Phase 7, ADR 0016 2026-09-18 addendum — rescales `completedQ` to `[0,1]` before `sigma`, mathematically equivalent to an adaptive `c_scale`, **no effect by default** until it passes its own SPRT). `movetime=<ms>` (roadmap 1.1) caps the wall-clock time `az`/`gumbel-az` spends per move below the `--tc` value shared with the opposing agent — e.g. `--tc movetime=2T` with one side given `az:...,movetime=T` plays `az` at budget `2T` against `az` at budget `T` without either side losing on time against the referee's own grace, which is measured on the common `2T`. Meant for `--tc movetime=`/`clock=` runs only: combined with `--tc nodes=` it still cuts the search short by wall-clock on top of the node limit, so the number of completed simulations becomes machine-dependent and `--threads T` stops reproducing `--threads 1` byte-for-byte for that agent. `nodes=<n>` (roadmap 1.1) is the same idea for `--tc nodes=` scaling curves measured at fixed nodes: it caps the number of nodes `az`/`gumbel-az` spends per move below the `--tc nodes=` value shared with the opposing agent — e.g. `--tc nodes=2N` with one side given `az:...,nodes=N`. Combined with a clock it is a node cap under time, same as any other node budget. `threads=<n>` (roadmap 4.3, `1..=64`, default 1; `az`/`gumbel-az` only, rejected by every other kind) is the total number of search threads one game uses for one move: the calling thread plus `n - 1` helpers, each with its own evaluator over the shared network (`docs/plans/single-game-threads.md`). At fixed nodes (`--tc nodes=`) the result is **identical** to `threads=1`; under `movetime=`/`clock=` more threads buy more search per move. With `tb=` every thread owns a tablebase probe, so the loaded-layer memory is multiplied by `n`. It is not `--threads`, which counts concurrent pairs (below). For a `tkp:` engine the same knob is the TKP option `Threads` (`tkp:cmd=...,Threads=4`). `long_net=<path.safetensors>` and `long_ms=<ms>` (`az`/`gumbel-az` only; `long_ms` default 1000, rejected without `long_net`) give `az` a second network that plays every move whose time budget (the caller's, capped by `movetime=`, before the safety reserve) is at least `long_ms`; no caller time (nodes/depth only) means `net=` plays, even with a `movetime=` cap, and the retained tree is dropped when the network switches. For a `tkp:` engine the TKP options are `LongNetFile`/`LongNetMs`. `tree_mb=<MiB>` (roadmap 4.8, default 1024, `az`/`gumbel-az` only) is the most memory one search tree may hold; below it nothing changes, past it the search stops growing its tree. It is fixed rather than scaled to the machine so a measurement reproduces; `0` and sizes the 32-bit tree indices cannot address (about 49,000 MiB) are rejected. `az`/`gumbel-az` always keeps its tree between moves and resumes onto a subtree of it whenever the position handed to it is exactly one that subtree already covers, at depth 1 or 2 below its own root (roadmap 4.1, measured +15.9 Elo at fixed nodes over always starting fresh); there is no parameter to turn this off — self-play (`bins/tk-selfplay`) is the one caller that never builds `AzAgent` and so is unaffected. Also `tkp:cmd=<path>[,...]`: an external engine that speaks TKP (`crates/tk-protocol`, ADR 0013) over its standard input/output. For `tkp`, `cmd` is mandatory; `args=a;b` passes arguments to the binary (separated by `;`); `timeout=<ms>` caps how long each response can take; any other key (`Hash=16`, `EvalFile=...`) is sent to the engine as `setoption name <key> value <value>` | — |
| `--ruleset` | `kazakh`, `kyrgyz`, `kozdatu`, `bestemshi` | `kazakh` |
| `--pairs` | Number of pairs per pairing (each opening is played twice, colors swapped). Defaults to 100 for random openings, or to the number of openings in the file with `--openings` (asking for more than the file has is an error) | 100 / opening count |
| `--opening-plies` | Half-moves of the random opening. Mutually exclusive with `--openings` | 4 |
| `--openings FILE` | A fixed opening suite (`tk-tools opening-suite`, roadmap 1.10) instead of `--opening-plies`'s random draws: opening `i` (1-based, in file order) is used for pair `i`, both colours, as usual. Mutually exclusive with `--opening-plies`. The report's `config.openings_file` records the path and its SHA-256; `config.opening_plies` is `null` when this is used instead | random openings |
| `--seed` | Base seed; each pair's seed is deterministically derived from `(seed, index)` | 1 |
| `--threads` | Worker threads, i.e. games played concurrently; the result is identical for any number. Search threads inside one game are the agent's own `az:...,threads=N` (or `tkp:...,Threads=N`). Under `--tc movetime=`/`clock=`, `--threads` x the largest per-game thread count of the agents must stay <= the machine's threads: otherwise the CLI prints a `warning: --threads A x B search threads per game = C threads, but only D are available; ...` on stderr and plays on (nothing is refused; the measurement is what is corrupted). No warning at `nodes=`/`depth=`, where load cannot change a result | available cores |
| `--tc` | `movetime=<ms>[+<grace_ms>]`, `nodes=<n>`, `depth=<d>` or `clock=<base_ms>[+<inc_ms>][,manager=<m>\|<white>:<black>]` (Fischer clock: each player starts the game with `base_ms` and gains `inc_ms` after each of their own moves; `manager=` picks the per-move budget manager, `trivial` by default or `adaptive`, ADR 0017 D5 — one value per color, or a single one for both). `unlimited` is rejected (roadmap §5): a time control that sets no limit at all is an error, not a fallback to a fixed simulation count. The default `depth=1` is itself rejected for `uct`/`mcts` and `az`/`gumbel-az` (they ignore depth): pick one of them and pass an explicit `--tc nodes=…`/`movetime=…`/`clock=…` | `depth=1` |
| `--sprt` (+ `--elo0`, `--elo1`, `--alpha`, `--beta`, `--sprt-min-pairs`) | Stop the pairing as soon as the SPRT decides; `--sprt-min-pairs` (default 200) prevents deciding on a tiny sample, where the LLR can blow up from near-zero variance (ADR 0010, addendum) | off; `elo0=0, elo1=5, α=β=0.05, sprt-min-pairs=200` |
| `--event` | `Event` header written into each game in the `.tkn` | `tk-arena` |
| `--out NAME` | Writes `<NAME>.json` and `<NAME>.tkn` to `--results-dir` | does not write a file |
| `--results-dir` | Output folder | `experiments/results` |
| `--quiet` | No progress on `stderr` | off |

> **Trap with `--sprt`'s defaults**: the default `--pairs` is **100**, but
> the default `--sprt-min-pairs` is **200**. An `--sprt` run launched with
> both defaults **can never decide** — the pairing runs out of pairs
> before the SPRT is allowed to give a verdict. If `--sprt` is requested
> on its own, `--pairs` must be raised above `--sprt-min-pairs` (or
> whatever ceiling is expected to be needed), or `--sprt-min-pairs` must
> be lowered explicitly if the case justifies it.

Output: a summary table on `stdout` always; if `--out` is given, also
`experiments/results/<name>.json` (full config, pentanomial, Elo with CI,
SPRT if requested: format in ADR 0010) and
`experiments/results/<name>.tkn` (every game, multi-game format that
`tk-tools tkn check` validates). Large `.tkn` files go into `.gitignore`;
`.json` files are versioned.

With `--out`, every finished pair is also appended (and synced) to
`<results-dir>/<NAME>.journal.<k>` (`k` is the pairing index; `k = 0` for
`match`). Re-running the identical command resumes from the
journal (`resumed N pair(s) from ...` on stderr after the run); `--threads` may change,
anything else fails with a fingerprint error, including a rebuilt
`tk-arena-cli` or a changed net/book/engine file (the fingerprint hashes the
executable and every file an agent names). The journal is deleted once the
JSON and TKN are written. A fixed-node resumed match equals the uninterrupted
one. Format: `crates/tk-arena/src/journal.rs`.

`experiments/ELO.md` is updated by hand with
every result that changes the ladder.

**Phase 7 rule (ADR 0019 D3): the SPRT decides, a fixed-N match
estimates.** The Elo of a run that ends because the SPRT hit its
boundary is biased by optional stopping and its confidence interval
doesn't have the coverage it appears to. Since Phase 7
(`experiments/log/2026-09-18-phase7-blockE-three-publishable-measurements.md`),
every Elo figure published comes from a run **without** `--sprt` (fixed
N); `--sprt` is used to decide whether a candidate passes a screening,
not to produce the final number.

## `tk-selfplay`

Every record of the `.tksp` output carries the 407-value `az` input
(`tk_nnue::az_encoding::encode_az`, `docs/az-encoding.md`) whichever network
plays: a model trained on these files is 407 wide (237-wide training only
uses the pre-3.8 files already on disk).

Parallel self-play with Gumbel top-*k* + *sequential halving* that
generates `az`'s training dataset (ADR 0016 D5, `docs/history/fase-5.md`
Step 5; full commands in `CLAUDE.md` §Comandos and
`experiments/az-training.md` §"How the data is generated"). Shares the
Gumbel hyperparameters with `tk-arena-cli`/`tk-agents`'s `az` agent
(`--simulations`, `--m`, `--c-visit`, `--c-scale`, `--c-puct`), plus two
flags of its own:

- **`--normalise-q`** (default: off). Rescales `completedQ` to `[0, 1]`
  using the min/max of the candidate moves (including the root's value)
  before applying Gumbel's `sigma` transform, instead of using raw `q`
  in `[-1, 1]` as the project has done since Phase 5. Corresponds bit for
  bit to `tk_search::mcts::GumbelOptions::normalise_q` (Phase 7, ADR
  0016 2026-09-18 addendum): mathematically equivalent to a per-position
  adaptive `c_scale` (`c_scale / den`, with `den` the actual range of `q`
  at that position), not a qualitative change to the formula. The
  default is `false` because turning this on changes playing strength
  (and the policy target stored in the dataset), and the project's rule
  is that a strength change only moves behind an SPRT — turning it on
  without measuring would silently make already-trained datasets and
  networks irreproducible.
- **`--stats`**: extra timing statistics (positions/second, split between
  search time and leaf-evaluation time), unrelated to Phase 7 —
  documented here only because it shares a CLI row with the flags above.

All options (`tk-selfplay --help`; defaults from `bins/tk-selfplay/src/main.rs`):

| Option | Meaning | Default |
| --- | --- | --- |
| `--net PATH` / `--rollout` | Leaf evaluator: a `.safetensors` network, or uniform random rollouts for a network-free cold start. Exactly one is required | — |
| `--out PATH` | Output `.tksp` (required) | — |
| `--ruleset` | Rule set | `kazakh` |
| `--games` | Games to play | 100 |
| `--threads` | Worker threads (the dataset is identical for any number) | 1 |
| `--seed` | Base seed | 1 |
| `--simulations`, `--m`, `--c-visit`, `--c-scale`, `--c-puct` | Gumbel search | 32, 16, 50, 1, 1.5 |
| `--opening-plies` | Uniformly random half-moves before the search starts, not recorded (at most 40) | 0 |
| `--temperature`, `--temperature-plies` | Sample the move from `softmax(policy / T)` below that ply; `0` is argmax | 0, 0 |
| `--normalise-q`, `--stats` | See above | off |

The campaigns' real settings (simulations, opening plies, temperature) are in
`experiments/*-campaign-config.json` and `experiments/az-training.md`.

## `tk-tbgen`

Offline endgame-tablebase generator (`bins/tk-tbgen`, ADR 0014). The champion
plays with the kazakh tablebases for `s = 0..7` (`s` = stones left on the
board); they are not versioned and are regenerated locally:

```sh
./target/release/tk-tbgen --ruleset kazakh --from-layer 0 --to-layer 7
```

Options: `--ruleset` (**default `bestemshi`**, not `kazakh`: always pass it),
`--from-layer` (default 0), `--to-layer` (default: every layer of the rule
set), `--out-dir` (default `data/tablebases`, files go under
`<out-dir>/<ruleset>/`). `kazakh` `s = 0..7` takes 5.75 GiB on disk and about
7.65 GiB of peak RAM (`docs/tablebase-format.md`). A from-scratch run of
`s = 0..7` took 343 s (about 6 minutes) on the paper's laptop (Ryzen 7 8845HS;
layer 7 alone is 230 s; `experiments/log/2026-10-13-paper-final-data.md`). Run `tk-tools
tablebase-stats` first to see whether a layer fits the machine. For a tuzdik
ruleset a run cannot be resumed from a later `--from-layer` once the lower
layers are on disk (the generator needs the whole range from layer 0 in one
invocation; header of `bins/tk-tbgen/src/main.rs`). The agents read the result
with `tb=data/tablebases/kazakh` or the engine option `TbPath`.

## The search engine (`ab`, Phase 2)

`crates/tk-search` implements fail-soft PVS with iterative deepening,
aspiration windows, a transposition table in 4-entry buckets and move
ordering by TT + history (killers and static gain preordering were
measured by SPRT and removed from the code: they gained no Elo, see ADR
0011 addendum). `crates/tk-eval` evaluates with linear features (kazan
difference, stones in row, tuzdik with a per-pit weight, parity,
mobility, proximity to the opponent's atsyrau, stones in transit, large
opponent pits; exact definitions in
[`docs/evaluation-features.md`](evaluation-features.md)) with `i16`
weights loadable from plain YAML (`data/eval/eval-*.yaml`);
the default weights come from a Texel tuning pass over self-play data
(Step 9b, ADR 0012 addendum).

The `ab` agent (alias `ab-classic`) is built from `AgentSpec` with the
same parameters `tk-arena-cli --agent` accepts:

```sh
# depth=6, 64 MB transposition table, Step 9b weights (default)
--agent ab:depth=6,hash=64

# weights from a custom YAML file, MTD(f) instead of PVS
--agent ab:eval=data/eval/eval-tuzdik-uniform.yaml,algo=mtdf

# with endgame tablebase probe and NNUE network loaded
--agent ab:tb=data/tablebases/bestemshi,nnue=data/nets/kazakh/nnue-v3.safetensors

# with opening book (ADR 0018): book moves played without searching while it covers the position
--agent ab:book=data/books/<book>.tkb
```

`ab` parameters: `depth` (depth ceiling, combined with the caller's
`Budget`), `hash` (TT size in MB), `eval=<path>` (weights file, the base
onto which the spec's own loose weights are applied), `algo`
(`pvs`|`mtdf`), `tt_move`/`history`/`aspiration` (on/off, `0`/`1`),
`window` (aspiration window half-width), `extend` (capture-extension
threshold; off by default — `extend=0` —, it loses Elo as measured by
SPRT), `tb=<path>` (read-only endgame tablebase probe, ADR 0014 Step 4),
`nnue=<path>` (quantized NNUE network, ADR 0015; with it the agent
reports its name as `ab-nnue`), `book=<path>` (opening book, ADR 0018,
Phase 6 Step 4; also accepted by `az`/`gumbel-az`: if the requested
position is covered, the agent plays a book move chosen at random,
weighted by its weight, without searching), and any weight from
`tk_eval::KEYS` (plus the `row`/`tuzdik` aliases) to override individual
values.

## `tk-engine` and the TKP protocol

`bins/tk-engine` speaks TKP (brief §4.3, ADR 0013, full spec in
[`docs/tkp-protocol.md`](tkp-protocol.md)) over its standard
input/output: a line-by-line text session, meant so that any external
arbiter (or `tk-arena-cli` via `tkp:cmd=...`) can drive it like a UCI
engine.

**The v1 configuration** is the Gumbel AlphaZero agent with the champion
network, the kazakh tablebases and the opening book. **A bare `tk-engine`
plays it** when the repository's `data/` is present (looked up relative to
the working directory, then to the repository root above the executable;
each file independently); otherwise it is the classical alpha-beta searcher
(`tk-search` + `tk-eval`) and prints `info string no default network found`
at the first `go`. The three options override or clear it:

```
setoption name NetFile value data/nets/kazakh/fb311c-gen20.safetensors
setoption name TbPath value data/tablebases/kazakh
setoption name BookFile value <the .tkb in data/books/>
setoption name NetFile value          # empty: back to the classical searcher
```

`tk-arena-cli` pins `NetFile`/`LongNetFile`/`BookFile`/`TbPath` to empty on every `tkp:`
agent whose spec does not set them (as it does `Threads 1`/`TreeMB 1024`),
and `tk-play serve` sends them explicitly for every rival level, so
measurements and the page's levels stay what they say.

`Threads` and `TreeMB` stay at their automatic values (below), so the engine
uses the cores and RAM of the machine it runs on. The PlayStrategy bot and
`tk-play serve` start it this way. The search runs on a
separate thread, so the engine keeps responding to `isready`/`readyok`
while it's thinking, and `stop` cuts the search short, returning the
best move from the last completed iteration.

```sh
cargo build --release -p tk-engine

printf 'tkp\nnewgame\nposition startpos\ngo depth 6\nquit\n' | ./target/release/tk-engine
```

```
id name tk-engine 0.0.1
id author toguz project
option name Ruleset type combo default kazakh var kazakh var kyrgyz var kozdatu var bestemshi
option name Hash type spin default 256 min 1 max 65536
option name EvalFile type string default <empty>
option name TbPath type string default <found path, or <empty>>
option name NnueFile type string default <empty>
option name NetFile type string default <found path, or <empty>>
option name LongNetFile type string default <found path, or <empty>>
option name LongNetMs type spin default 1000 min 1 max 9223372036854775807
option name BookFile type string default <found path, or <empty>>
option name Seed type spin default 0 min 0 max 9223372036854775807
option name Threads type spin default 0 min 0 max 64
option name TreeMB type spin default 0 min 0 max <largest addressable tree in MiB>
option name RepetitionDraw type check default true
tkpok
info depth 1 nodes ... time ... nps ... score ... pv 76
...
bestmove 76
```

`Ruleset` is served by `crates/tk-protocol/src/server.rs` (the server,
not the engine); the rest are announced by `bins/tk-engine`. The book
is played deterministically (the highest-weight entry), so there are no book
seed or temperature options.

`Seed` (roadmap §5) is the seed the `NetFile` agent (`az`) is built
with, mixed the same way an in-process `az` agent's own `seed=` spec
parameter would be. It drives `az`'s own search only (never the book,
which is deterministic); it only changes when set, never automatically at
`new_game`. Setting `Seed` rebuilds `net_agent` in place, the same way
`TbPath`/`BookFile` already do. Defaults to `0`, so a session that
never sends it behaves exactly as before this option existed. The
option carries a full `u64`; the `spin`'s `max` shown above is only
`i64::MAX`, the largest value the wire's `spin` metadata can describe,
not an actual limit on the values `tk-engine` accepts (`str::parse`
into a `u64` directly, no range check against that metadata). The
arena's `build_agent` (`crates/tk-arena/src/agents.rs`) sends its own
per-seat seed as `Seed` automatically to a `tkp:` agent -- unless the
`tkp:` spec sets `Seed` itself, which wins. An engine that does not
know `Seed` (built before it existed) is not broken by this: the arena
tolerates that one option being rejected as unknown, unlike every other
`tkp:` option.

`Threads` (roadmap 4.3, `spin`, default 0 = automatic, 0..64) is the number of search
threads the `NetFile` agent (`az`) uses for one move, passed to it as
`threads=`. It is handled like `Seed`: stored whenever set, and `net_agent` is
rebuilt in place when one exists. It has no effect on the alpha-beta path.
At fixed nodes (`go nodes N`) `Threads=N` plays exactly what `Threads=1`
plays; under `movetime` or a clock it buys more search, so do not run more
engines times `Threads` than the machine has cores. A value outside 0..64 is
rejected. `0` (the default, roadmap 4.8) is `min(available cores, 8)`; the
cap is where the root-parallel threads stop scaling
(`experiments/log/2026-10-08-roadmap-4.3-threads.md`). `TreeMB` (`spin`,
default 0 = automatic) is the byte cap in MiB of the search tree, passed to
`az` as `tree_mb=`; automatic is half the RAM available at start (the other half is left for
tablebase probes, the OS and the network), at least 256 MiB (1024 MiB if the
memory cannot be read). The first `go` prints the
resolved values as `info string config ...`. These adaptive defaults are the
engine's; `az:` specs keep the fixed `threads=1`, `tree_mb=1024`, and the
arena pins `Threads 1`/`TreeMB 1024` on `tkp:` agents that do not set them.

`RepetitionDraw` (ADR 0023, `type check`, the first boolean option this
protocol needed — `value true`/`value false`) sets the engine's own
`Ruleset::repetition_draw`: `true` (the default) draws a game on the third
occurrence of the same Zobrist key and applies the search-side repetition
heuristic (`tk_search::repetition`); `false` reproduces the pre-ADR-0023
behaviour exactly, for a server or opponent that does not apply the rule
(PlayStrategy, ADR 0020, sets this to `false`). Applied to `self.rs`
immediately, and reapplied on every `new_game`/`Ruleset` `setoption` (a
fresh `Ruleset::by_name` would otherwise silently reset it to `true`, the
same pattern `Seed` already follows). `position ...
moves ...` also feeds the engine's own repetition detection: `serve`
rebuilds the key history from the position command via a `tk_core::Game`
and passes `Game::history()` to `Engine::search`.

An integration test checks that `tk-engine` at a fixed depth produces
exactly the same moves as the in-process `ab` agent: the protocol
doesn't change anything about the search. That comparison is per
position, not per game: it goes through `ProcessAgent`, which (ADR 0023
addendum 2026-09-28) never sends `history` over the wire, so it does not
exercise `position … moves …`'s own repetition-history reconstruction
(covered separately by `bins/tk-engine/tests/engine.rs`'s own
`RepetitionDraw` test, which speaks raw TKP by hand instead).

`NetFile` (Phase 6 Step 1, ADR 0017) makes the engine play with the
Gumbel AlphaZero agent (`az:net=<path>`) instead of the alpha-beta
`Searcher`; it takes exclusive priority only over `EvalFile`/`NnueFile`
(those two options are still accepted and applied to the classical
searcher, but don't affect what the engine plays while `NetFile` has a
value), and fails with the real error if the network doesn't load,
instead of silently degrading to alpha-beta. `TbPath` and `BookFile` are
not exclusive with `NetFile`: they combine with it, in whatever order
the three `setoption` calls arrive (`build_net_agent`,
`bins/tk-engine/src/main.rs`). `BookFile` (Phase 6 Step 4, ADR 0018)
also takes precedence over both search paths: a position covered by the
book is played directly, with or without `NetFile` active. All three are
empty by default only when the repository's data is not found (a bare engine
otherwise defaults them to the v1 files). Explicitly:

```sh
(printf 'tkp\nnewgame\nsetoption name NetFile value data/nets/kazakh/fb311c-gen20.safetensors\nposition startpos\ngo movetime 500\n'; sleep 3; printf 'quit\n') \
  | ./target/release/tk-engine
```

`quit` (and end of input) stops a running search at once (ADR 0013), so
piping `go …` and `quit` in one `printf` cancels the search before its first
simulation and prints a 0-node move; wait for `bestmove` (here, `sleep`,
longer than the `movetime`) before sending `quit`.

## `tk-tools solve`

Exact resolution by alpha-beta search in `prove` mode
(`docs/history/fase-2.md` §Decisions consulted, D9): unlimited depth,
full window, stops as soon as one complete iteration needed no static
leaf evaluation at all (every line ended at a real terminal position, so
the root value is exact by game theory, not an estimate).

```sh
./target/release/tk-tools solve --ruleset bestemshi --hash 1024 --time-limit-secs 3600 \
  --json experiments/results/fase2-bestemshi-solve.json
```

Bestemshi (starting position) was not solved within the one-hour budget
in Phase 2: depth 31, 13.7·10⁹ nodes, estimated value **+1.55 stones**
(unproven), principal variation in the output JSON. Exact verification
came in Phase 3, by retrograde analysis (`docs/history/fase-3.md` §Closing).

## `tk-tools book`: opening book

Subcommands `book build` (one deep `az` search per book position, expanded
by reach probability; ADR 0018 addendum 2026-10-09) and `book stat`
(inspecting an already-built book).

```sh
$ ./target/release/tk-tools book build \
  --agent "az:net=data/nets/kazakh/fb311c-gen20.safetensors,tb=data/tablebases/kazakh,tree_mb=256" \
  --nodes 1000000 --min-reach 1e-4 --workers 16 --hours 4 \
  --out data/books/kazakh-champion.tkb
```

That is the command that built the shipped v1 book (4 h on the training
machine; record `experiments/log/2026-10-10-book-fb311c-gen20.md`).

```sh
$ ./target/release/tk-tools book stat data/books/<book>.tkb
fichero: data/books/<book>.tkb
reglamento: Kazakh
posiciones: 12073
entradas: 90480
profundidad máxima: 59
posición inicial:
  65 peso 1158 (valor +0.1158)
  43 peso 206 (valor +0.0206)
  ...
```

(The labels of `book stat` are in Spanish; the figures are the shipped v1
book's.)

`book build` options:

- `--agent` (mandatory): an `az` spec, same syntax as `tk-arena-cli --agent`
  (`book=` and `movetime=` are rejected: they would make the search depend
  on a book or the clock).
- `--nodes` (mandatory): simulations of every position's search; fixed
  nodes, so the book is deterministic and immune to machine load.
- `--ruleset` (`kazakh`), `--seed` (`1`; mixed with every position key).
- `--min-reach` (`1e-4`): smallest reach probability worth expanding.
- `--tau` (`0.05`): temperature of the softmax over the completed-Q values
  that gives each child's reach probability (the search's improved policy is
  one-hot at deep searches).
- `--uniform-plies N` (`0`, off): at positions whose ply is below `N`, every
  legal non-terminal child gets `reach / (number of legal moves)` instead of
  the softmax share; from ply `N` on the softmax rule applies. Part of the
  journal fingerprint when non-zero.
- `--reuse <journal>` (repeatable): additive reuse of earlier builds. A
  position found in the journal is taken from it instead of searched (its
  children's reach is recomputed with this build's rule), and **every**
  position of the journal is kept in the book with its stored entries, even
  if this build's reach rule never reaches it (those are appended, ordered by
  key). New searches go only to positions not in the journal. The journal's
  agent spec, network sha256, tablebase listing, `--nodes`, `--seed`, `--tau`
  and ruleset must equal this build's, else it is an error; `--min-reach`,
  `--wave`, `--max-ply` and `--uniform-plies` may differ. Progress and the
  final line report reused, newly searched and total positions.
- `--wave` (`64`): positions per wave. Part of the book's identity; the
  result is identical for any `--workers`, not for any `--wave`.
- `--workers` (available cores): parallel searches; each holds one search
  tree, so `--workers` times the tree size must fit in RAM.
- `--max-positions`, `--hours` (checked between waves), `--max-ply` (safety
  ceiling, none by default), and the stop file `<out>.stop`.
- `--out` (mandatory): the book (`tk_book` format, typically
  `data/books/*.tkb`). Next to it: `<out>.journal` (one block per wave,
  fsynced), `<out>.tmp` (atomic rewrite, `sync_all` then rename, at most every
  10 minutes and once on exit; the journal is the durable record). Re-running the same command resumes
  from the journal; a journal from different flags, agent or network is an
  error. Progress goes to stderr per wave.

`weight` in the file is `round(completed Q * 10000)` for the mover; the search's
chosen move always has the strictly highest weight of its position, and the
engine plays the highest weight. `book stat` only takes the file path.

`book patch --book in.tkb --corrections c.jsonl --out out.tkb [--dry-run]`
rewrites the chosen move of selected positions. Each line of the corrections
file is `{"moves": ["65","98"], "move": "34", "weight": 1234}`: the line from
the initial position (two-digit notation, `x` suffix allowed; the position must
be in the book), the move to play there and its weight (value x 10000, clamped
to `i16`). The move is set to that weight, or added if it was not an entry; any
other entry of the position with a weight >= it is lowered to `weight - 1`, so
the book plays the corrected move. Nothing else changes; the header is kept and
the output is written atomically. `--dry-run` only prints the changes.

The built book is queried from `bins/tk-engine` (`BookFile`, above) or
from the `ab`/`az` agents (`book=<path>`, see
[The search engine](#the-search-engine-ab-phase-2)).

## `tk-tools opening-suite`: fixed opening suite

Subcommands `opening-suite generate` (draws candidate openings and scores
each one with the champion's own deep search, the UHO idea from computer
chess) and `opening-suite select` (keeps a band of a generated file by how
unbalanced that score judges each candidate). Built for roadmap 1.10:
replacing `tk-arena-cli`'s random `--opening-plies` openings with a fixed,
reproducible suite in measurement decisions. File format:
`data/openings/README.md`.

```sh
$ ./target/release/tk-tools opening-suite generate \
  --net data/nets/kazakh/v34-gen60.safetensors \
  --nodes 20000 --candidates 2000 --min-plies 6 --max-plies 10 \
  --seed 1 --out data/openings/kazakh-az-v34-gen60-generated.txt

$ ./target/release/tk-tools opening-suite select \
  --in data/openings/kazakh-az-v34-gen60-generated.txt \
  --out data/openings/kazakh-balanced.txt \
  --min-abs 0.00 --max-abs 0.10 --count 600
```

`generate` options: `--ruleset` (`kazakh` by default), `--net` (mandatory,
the `az` network, same convention as `net=` in an agent spec), `--tb`
(optional tablebase root, same convention as `tb=`), `--nodes` (search
budget per candidate, `20000` by default), `--candidates` (mandatory,
how many to draw and score), `--min-plies`/`--max-plies` (each
candidate's own length is drawn uniformly in that range, independently
per candidate; `6`/`10` by default), `--seed` (candidate generation;
`1` by default), `--threads` (candidates are scored in parallel; the
output is byte-identical for any thread count given the same seed —
available cores by default), `--out` (mandatory).

Each candidate is a random legal opening (distinct by Zobrist key from
every other candidate in the same run, never terminal) searched from a
fresh game (no tree carried between candidates) at
`Budget::nodes(--nodes)` with the exact `az` agent `--net`/`--tb`
describe. The written value is the search's own `best_value`
(`GumbelInsight::best_value`, `completedQ` — the value that actually
reflects `--nodes`, `1.0` for a proven win; **not** the network's raw
`root_value`, which is frozen before the first simulation and so ignores
`--nodes` entirely), converted to White's perspective, to 4 decimals.

`select` options: `--in` (mandatory, a file `generate` — or a previous
`select` — wrote), `--out` (mandatory), `--min-abs`/`--max-abs`
(mandatory upper bound, `--min-abs` defaults to `0.0`: keep the lines
whose `|value|` falls in `[min-abs, max-abs]`), `--count` (keep at most
this many matching lines, in file order). A **balanced** suite (openings
close to equal, `--min-abs 0 --max-abs 0.10`) and a **moderately
unbalanced** one (`--min-abs 0.15 --max-abs 0.40`) are both produced this
way from the same generated file.

## `experiments/panel.sh` and `python/plots/joint_rating.py`: the every-control panel

Roadmap 1.11. `experiments/panel.sh` runs a round robin among N nets at a
fixed list of node budgets on a fixed opening suite, fixed pairs, no
`--sprt` (load-immune per ADR 0019's fixed-node rule), then fits a joint Elo
rating over the whole panel. Run from the repository root:

```sh
$ experiments/panel.sh data/nets/kazakh/v34-gen60.safetensors \
    data/nets/kazakh/v33-gen30.safetensors data/nets/kazakh/v31-mix075.safetensors
```

Env vars: `BUDGETS` (node budgets, default `"1000 8000 64000 512000"`), `PAIRS`
(pairs per budget, a parallel list to `BUDGETS`, default `"600 300 150 50"`),
`TB` (tablebases directory, optional), `THREADS` (default `16`),
`SEED_BASE` (seed offset, default `5000`; each match gets a distinct seed
`1048576*(SEED_BASE + k)`), `OPENINGS` (default
`data/openings/kazakh-balanced-600.txt`). Writes
`experiments/results/<date>-panel-<budget>-<a>-vs-<b>.json` per match,
skipping a match whose JSON already exists (resumable), then
`experiments/log/<date>-panel.md` with the joint rating table. Prints a
cost estimate (`games * plies ~ 110 * nodes * ~10us / threads`) before
starting; pilot it first per the standing 10-minute-pilot mandate.

`python/plots/joint_rating.py` is the panel's rating fit, usable on its own
over any set of `tk-arena-cli` result files, not only a panel's:

```sh
$ cd python/plots && uv run python joint_rating.py \
    ../../experiments/results/2026-09-28-panel-*.json --anchor v34-gen60 --json out.json
```

Groups matches by (opening set, time control) — never mixed — and fits one
Bradley-Terry/logistic Elo rating per group with a fixed anchor at 0. See
`python/plots/USAGE.md` for the model and `--anchor`/`--json` details.

## `tk-play`: playing and analysing your own games

`apps/tk-play` (Phase 6 Step 6) speaks TKP with an external engine
(`tk-engine` or another) just like `tk-arena-cli --agent tkp:...`, but
for interactive use, without an arena or statistics: subcommands `play`
(one game against the engine), `analyse` (review an already-played game
of your own) and `serve` (browser-playable board, see
[below](#tk-play-serve-browser-board)).

```sh
cargo build --release -p tk-play -p tk-engine

./target/release/tk-play play --engine target/release/tk-engine \
  --ruleset kazakh --tc movetime=2000 --color white --out mi-partida.tkn
```

```sh
./target/release/tk-play analyse --tkn mi-partida.tkn \
  --engine target/release/tk-engine --tc movetime=500 --threshold 1.0
```

Options common to `play`/`analyse` (`EngineArgs`): `--engine` (path or
command of the TKP binary, mandatory), `--engine-arg` (extra argument
for the engine process, repeatable), `--opt Name=Value` (engine option
via `setoption`, e.g. `--opt NetFile=data/nets/kazakh/fb311c-gen20.safetensors`,
`--opt Hash=256`, `--opt TbPath=...`, repeatable), `--timeout-ms` (margin
beyond each move's budget, and for the initial handshake).

`play`-specific options: `--ruleset` (`kazakh` by default), `--tc`
(`movetime=<ms>[+<grace_ms>]` or `clock=<base_ms>[+<inc_ms>]` —
`nodes=`/`depth=` are rejected, a real-game clock doesn't make sense with
them; a `,manager=` naming any manager other than `trivial`, on either side, is
rejected too, `tk-play` only implements the trivial manager), `--color` (`white`/`black`, which side the human plays; `white` by
default), `--name` (the human player's name in the `.tkn` headers; `Player` by
default), `--out` (mandatory, where the finished game is saved, in TKN).
During the game, type `resign` or `quit` to resign.

`analyse`-specific options: `--tkn` (mandatory, file to analyse), `--tc`
(`movetime=<ms>`, `nodes=<n>` or `depth=<d>`; `movetime=500` by default —
a `clock=<base>` is also accepted but treated as a plain
`movetime=<base>` per position, with no increment; a `,manager=` naming any
manager other than `trivial`, on either side, is rejected as in `play`), `--game` (which game
to analyse if the file has several, 1-based), `--all-games` (analyse
every game in the file instead of just one), `--from`/`--to` (half-move
range to analyse, 1-based, both inclusive), `--threshold` (value swing
in stones above which a move is flagged as "review"; `1.0` by default),
`--out` (extra file to also write the report to; always printed on
`stdout` as well).

### `tk-play serve`: browser board

Browser-playable board, the graphical version of `play` (same Phase 6
Step 6, a later task). Its own HTTP server, no new dependencies.

```sh
cargo build --release -p tk-play -p tk-engine

./target/release/tk-play serve --engine target/release/tk-engine
```

Options: `--engine` (path or command of the TKP engine launched for each
new game, mandatory), `--port` (port to listen on, only on `127.0.0.1`;
`8080` by default; `0` picks a free port and prints it on startup),
`--timeout-ms` (same meaning as in `play`/`analyse`).

On startup it prints the URL to open on `stdout`
(`tk-play serve: open http://127.0.0.1:<port> in your browser`). It
only listens on `127.0.0.1` (never on `0.0.0.0`): it's a single-user
tool, not an exposed service. It must be launched **from the repository
root**: discovering which networks/NNUE/tablebases/books are available
to offer in the interface scans `data/nets/<ruleset>/`,
`data/tablebases/<ruleset>/` and `data/books/*.tkb` from the
current working directory (`std::env::current_dir()`); there is no
option to point it at a different root.

The new-game and resume forms (`/api/new`, `/api/resume`) take `file` (a
network stem), an optional `book` and, for the `net`/`net_tb` levels only, an
optional `long_file`: a second network stem sent as the engine's `LongNetFile`
(played on moves with a budget of 1 s or more, ADR 0016 addendum 2026-10-16).
The page preselects `fb36-res3` there when it is detected and the chosen
network is the champion, `fb311c-gen20`; otherwise "none".

The UI and the CLI messages are in English. Finished games are saved to
`data/games/tk-play/` (outside git), and "Resume" lists that folder. Every
connection is served on its own thread with read and write timeouts, so an idle
browser socket blocks nobody. API errors are
`{"ok":false,"code":"...","error":"..."}`: `code` is stable and
machine-readable (list in `apps/tk-play/src/error.rs`, e.g. `no-game`,
`illegal-move`, `engine-busy`, `stale-position`); `error` is for humans.

The setup form opens on the strongest rival available (the champion
network, plus tablebases when present); the rule-set menu says which rule
sets have a trained network and which only the classic search.

The page offers: a playable board (each kazan fills towards the stones
that win the game), an evaluation bar, move history (click a move, or use
the arrow keys, to look at the board after it), a hint (asks the engine
for its preferred move without playing it, and outlines its pit; the
search detail lists visits and value per move), undoing your last move
and the engine's reply (not with a clock or in an external session),
resigning, saving the finished game to disk as `.tkn` (a dialog at the end of the game writes it under `experiments/results/games/`; the page has no download link), a browser for the
loaded opening book (which moves it records and with what weight at each
position in the line) and an external-session mode to manually log a
game played outside `tk-play` (e.g. on another platform).

## External anchor: AlphaZero bridge (`python/alphazero-bridge/`)

The brief calls for measuring the engine against an external anchor at
equal time. Fairy-Stockfish does not implement `togyzkumalak`
(thoroughly investigated in Phase 2 Step 7; see ADR 0013 addendum), so
the real anchor is the third-party AlphaZero engine
`third_party/alpha_zero_toguz_Qumalaq` (Eraly-ml, MIT; not committed,
cloned by hand) wrapped in a homegrown TKP server,
`python/alphazero-bridge/tkp_bridge.py` (environment
[uv](https://docs.astral.sh/uv/); full detail, options and rule
differences from `Ruleset::kazakh()` in
[`python/alphazero-bridge/USAGE.md`](../python/alphazero-bridge/USAGE.md)).
It's used in the arena like any `tkp:` engine:

```sh
./target/release/tk-arena-cli match --agent ab:hash=16 \
  --agent "tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=15000" \
  --ruleset kazakh --pairs 200 --seed 1 --tc movetime=100
```

Result (`experiments/log/2026-09-14-criterion5-alphazero-external-anchor.md`): **all three controls are
passed**. `ab` wins by a crushing margin at `movetime=100` (+1039.5
Elo¹, 200/200 pairs) and `movetime=500` (+821.4 Elo, 200/200 pairs);
`movetime=1000` was stopped with a partial result (112/200 pairs, +746.6
Elo) by the coordinator's decision — the laptop kept suspending mid-
session and, with the trend already unambiguous and consistent with the
other two controls, it wasn't worth continuing. The first two attempts
at `movetime=1000` did abort from a degradation of the bridge tied to
the number of `uv run` processes launched in the session; ADR 0013
(2026-09-14 addendum) rules out a resource leak and confirms the cause
was the operating system suspending, not the game or the bridge. The
`Rules=native` mode remains pending on time.

¹ The `movetime=100` JSON has `elo: null` (edge case of the formula);
this figure and the one for `movetime=1000` (no `.json`, match not
completed) come from `tk-arena-cli`'s progress log, not a JSON file —
detail in `experiments/log/2026-09-14-criterion5-alphazero-external-anchor.md`.

## PlayStrategy bot (`python/playstrategy-bot/`)

The TKP client on the opposite side from the bridge above: instead of
acting as an engine, it launches `tk-engine` as a subprocess and connects
it to [playstrategy.org](https://playstrategy.org)'s Bot API to play
Togyzqumalaq against humans (ADR 0020). Requires the BOT account's OAuth
token in the `PLAYSTRATEGY_TOKEN` environment variable and `tk-engine`
built in `release`. Full manual, including creating the BOT account, in
[`python/playstrategy-bot/USAGE.md`](../python/playstrategy-bot/USAGE.md).

```sh
uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py whoami
uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py play                          # only accepts incoming challenges
uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py play --matchmaking --dry-run  # says who it would challenge, without sending anything
uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py play --matchmaking            # challenges connected humans (casual, 5+2)
```

By default it sends `NetFile=fb311c-gen20.safetensors` (the champion) and
`BookFile` (the champion's own book in `data/books/`; `--book ''` plays
without it), accepts only the `togyzkumalak` variant with a real clock of at
least 180 s, one game at a time, and saves each game as `.tkn` in
`data/games/playstrategy/` (outside git), reviewable with `tk-play analyse`.
It sets `RepetitionDraw false` (PlayStrategy does not apply the rule, ADR 0020)
and leaves `Threads`/`TreeMB` automatic. `TbPath` is sent when
`data/tablebases/kazakh` exists (`--tb PATH` sets another, `--tb ''` plays
without tablebases).
