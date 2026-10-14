# TKP adapter for 9Qumalaqv2

Lets `tk-arena-cli` play the external engine 9Qumalaqv2 (commit a5d3f35, no
licence: cloned outside the repo, never copied into it) as a `tkp:` agent. The
adapter speaks TKP (`docs/tkp-protocol.md`) to the arena and the engine's own
`serve` protocol to the process. Rules come from
`python/alphazero-bridge/kazakh_rules.py` (imported by path, one source of
truth for the Python side).

## Requirements

- [uv](https://docs.astral.sh/uv/) (or any Python >= 3.13; no dependencies).
- The engine built: `cargo build --release -p togyzkumalaq-engine` in its
  clone.
- Its endgame tablebase, once: `togyzkumalaq-engine egtb-gen 4 egtb.bin`
  (run from its `engine/` directory).
- **The working directory must be the clone's `engine/` directory** (`--cwd`):
  the binary looks for `nnue_weights.bin` and `egtb.bin` next to itself, else in
  the working directory. Without them it plays without network or tablebase;
  the adapter reports `info string error: ... not found`, failing the handshake.

## Usage

```
uv run --project python/tkp-9qumalaqv2 python python/tkp-9qumalaqv2/tkp_9qumalaqv2.py \
    --engine <clone>/target/release/togyzkumalaq-engine --cwd <clone>/engine
```

Flags: `--engine PATH` (required), `--cwd DIR`, `--engine-arg ARG`
(repeatable, placed before `serve`), `--margin-ms N` (shaved off every budget,
default 0, see Margin below).

TKP options: `Threads` (default 1, becomes `ENGINE_THREADS`), `Hash` (MiB,
default 1024, becomes `TT_SIZE_MB`), `Ruleset` (only `kazakh`). The external
process is started lazily at the first `isready`/`go`, and restarted if
`Threads`/`Hash` change afterwards.

From the arena (`args=` separates with `;`, other keys become `setoption`):

```
./target/release/tk-arena-cli match \
  --agent "az:net=data/nets/kazakh/fb311c-gen20.safetensors" \
  --agent "tkp:cmd=uv,args=run;--project;python/tkp-9qumalaqv2;python;python/tkp-9qumalaqv2/tkp_9qumalaqv2.py;--engine;C:/.../9Qumalaqv2/target/release/togyzkumalaq-engine;--cwd;C:/.../9Qumalaqv2/engine,Threads=1,timeout=15000" \
  --pairs 100 --seed 1 --out vs-9q --tc movetime=1000
```

Starting `uv run` costs time on the first call; the engine loads its tables
before `readyok`.

## Margin

Smoke runs against the champion (`az` + tablebases, 2 pairs = 4 games on two
fixed openings, `--threads 1`, machine otherwise idle), after the
history fix (no `newgame` per move):

| `movetime` | `--margin-ms` | forfeits (timeout / illegal / crash, both sides) |
| ---------- | ------------- | ------------------------------------------------ |
| 100 | 0 | 0 |
| 100 | 50 | 0 |
| 1000 | 0 | 0 |
| 1000 | 50 | 0 |

Margin 0 never overran (the earlier 100 ms time losses came from the
per-move `newgame`, ~42 ms with a 1 GiB table), so the default is 0 and 9Q
keeps its whole budget. Four games are a smoke test, not a proof: if a long
run shows `timeout` forfeits for the external side, raise the margin (20-50
ms at 100 ms controls) and record it with the result.

## Stderr markers

The arena drops stdout lines once a legal `bestmove` follows, so
diagnostics that must survive are on stderr:

- `info string external-terminal <result>`: the external engine called the
  position over while our rules go on; the first legal move was played.
- `info string external-fallback <reason>`: the external engine died, timed
  out, or returned an unexpected or illegal reply; the first legal move was
  played and the process restarted.
- `info string 9q-summary terminals=N fallbacks=M`: once per adapter process,
  on `quit`. The arena may start several adapter processes per match (one per
  agent instance it builds), so sum the counts over every `9q-summary` line in
  the arena's stderr, or count the per-event markers above with `grep`.
- Missing `nnue_weights.bin`/`egtb.bin` are an `info string error`, which
  fails the arena's handshake (also copied to stderr).

## Behaviour

- Budgets: `go movetime N` and `go wtime/btime [winc binc]` (same
  `min(remaining/20 + inc/2, remaining - 30)` as `tk-engine`). `nodes`/`depth`
  alone, `infinite` or a bare `go` are rejected (`info string error` and
  `bestmove none`); `nodes`/`depth` next to a time are ignored with a note.
  `stop` is a no-op: the search is synchronous.
- Always `nobook`.
- Position translation: rows are in sowing order in both programs; tuzdik is
  0-based and `-1` when absent for them (1-based and `0` for us); side is `0`
  White (first mover) / `1` Black.
- Repetition: the external engine keeps a history of game positions. The
  adapter sends `position <pos>` for every position it has not seen (its own
  reply is pushed by `go`). The arena sends a bare `position tkfen <fen>`
  each move, with no `moves`: when it is a child of the position after our
  last move the adapter extends the game instead of resetting it. `newgame`
  (which clears their table, ~42 ms at 1 GiB) is sent only for a TKP
  `newgame` or a real divergence.
- **External `terminal`** (marker above): the external engine ends the game as soon as any row
  is empty (each side keeps its stones); ours ends when the side to move has no
  move. If it answers `terminal` on a position our rules still play, the
  adapter returns the first legal move and writes `info string
  external-terminal <result>` to **stderr**, so those games can be counted
  apart. A dead or timed out external, or an illegal `bestmove`, also returns
  the first legal move (`external-fallback` on stderr, `info string error` on
  stdout) and restarts the process.
- A position already over by our rules gets `bestmove none` without asking.

## Tests

```
(cd python/tkp-9qumalaqv2 && uv run pytest -q)
```

They run against `tests/fake_9q.py`, a fake `serve` engine; the real one is
never needed.
