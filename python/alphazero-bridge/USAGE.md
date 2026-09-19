# TKP bridge for alpha_zero_toguz_Qumalaq

TKP server (`docs/tkp-protocol.md`) that wraps the third-party AlphaZero engine cloned at
`third_party/alpha_zero_toguz_Qumalaq`, a fork of Eraly-ml
(`https://github.com/Eraly-ml/alpha_zero_toguz_Qumalaq`, commit
`1c4faac94d4d936dfb9b728d9c5021b50753825c`, 2026-02-18) whose `LICENSE` is MIT with copyright
"(c) 2023 Michael Hu" (full attribution in `THIRD_PARTY_NOTICES.md`), to pit it against
our agents in `tk-arena-cli`. No file of the author's is modified: the bridge imports its modules from the
clone, rebuilds its environment's state from the TKP position on every `go`, and uses
`kazakh_rules.py` as the source of truth for legality, notation, and the position after its move.

Requirements: the clone at `third_party/alpha_zero_toguz_Qumalaq` (with
`checkpoints/training_steps_4800.ckpt`) and [uv](https://docs.astral.sh/uv/).

## Files

| File | What it is |
| ------- | ------ |
| `kazakh_rules.py` | Literal translation of `tk-core` for `Ruleset::kazakh()` with no dependencies: `Position` (`board`, `kazan`, `tuzdik`, `side`, `ply`), `from_tkfen`/`to_tkfen`, `legal_moves`, `apply`, `is_terminal` (ADR 0005 order), `move_to_notation`, `parse_move`. |
| `tkp_bridge.py` | The TKP server and the `KazakhToguzEnv` subclass (`kazakh_rules` dynamics inside the author's MCTS). |
| `tests/test_rules.py` | Validates `kazakh_rules` by replaying TKN games from our core (versioned fixture plus all local `experiments/results/*.tkn` if present) and scripted positions. |
| `tests/test_bridge.py` | State mapping, `KazakhToguzEnv` ≡ `kazakh_rules` after random moves, history, and a real TKP session over a subprocess. |
| `tests/data/fixture-games.tkn.gz` | 588 games (226 `board-empty` and 200 by threshold from `fase1-10k-random`, 159 from `fase2-ab-d4-vs-greedy-eval` with tuzdiks, 3 adjudicated by time). Regenerated with `uv run python tests/make_fixture.py`. |

## Environment

```bash
cd python/alphazero-bridge
uv sync                     # CPU torch/torchvision from the PyTorch index, gym 0.25.2, numpy...
uv run pytest -q            # includes replaying all local .tkn files (~30 s with 8 processes)
uv run pytest -q -m "not local_tkn"   # without the local .tkn files
```

From the repo root you need to pass the path (or use `--directory`): with no arguments, pytest takes the
root as `rootdir`, does not find this `pyproject.toml`'s configuration, and starts collecting
the tests from the third-party clone.

```bash
uv run --project python/alphazero-bridge pytest -q python/alphazero-bridge
uv run --directory python/alphazero-bridge pytest -q
```

`TK_TEST_WORKERS=N` limits the processes for the local `.tkn` test (default `min(8, cores)`).

## Running it by hand

From the repo root (the default paths are resolved relative to the script's location, not
the working directory):

```bash
printf 'tkp\nnewgame\nisready\nposition startpos\ngo movetime 200\nquit\n' \
  | uv run --project python/alphazero-bridge python python/alphazero-bridge/tkp_bridge.py
```

`--log` writes diagnostics to stderr (startup time, simulations, ms per simulation, rootQ
per move); without it, stdout only carries protocol lines and stderr stays silent except for errors.

### Options (`setoption name <N> value <V>`)

| Option | Type | Default | Effect |
| ------ | ---- | ------- | ------ |
| `Ruleset` | combo | `kazakh` | Only accepts `kazakh`; any other value responds `info string error: ...`. |
| `Checkpoint` | string | absolute path of `third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt` | Loads a different checkpoint (fixed network: 6 blocks / 128 filters / FC 256, no SE). |
| `Simulations` | spin 1..100000 | 200 | Simulations for `go depth`, `go infinite`, or `go` with no limits. |
| `ParallelLeaves` | spin 1..256 | 4 | Leaves per network batch (the author's script's `--num_parallel`); 1 uses `uct_search`. |
| `Threads` | spin 1..64 | 1 | `torch.set_num_threads`. |
| `Rules` | combo `native`/`kazakh` | `native` | `native`: its own environment as-is during simulations. `kazakh`: `KazakhToguzEnv`, with our rules. |
| `Seed` | spin | 1 | The author's `set_seed` (when set and on every `newgame`); move selection is greedy and noise-free, so it barely matters. |

### `go`

- `nodes n` → spends `n` (or `n + ParallelLeaves` with `ParallelLeaves > 1`, due to how
  `parallel_uct_search` iterates) root visits; `depth d`, `infinite`, or nothing → `Simulations`. With
  `ParallelLeaves = 1` a minimum of 2 real simulations is enforced (see "Deviations").
- `movetime T` → `clamp(floor((0.85·T − overhead) / ms_per_sim), 1, Simulations·50)` simulations,
  with `ms_per_sim` as a session EMA (seeded with a 32/192-simulation calibration at
  startup). In addition, the search runs in chunks of 16 simulations and is cut short if the next
  chunk would not fit within 0.85·T (see "Deviations").
- `wtime/btime [winc/binc]` without `movetime` → budget `min(remaining/20 + inc/2, remaining − 30)`
  used as `movetime`.
- Output: `info depth 1 nodes <root visits> time <ms> nps <n> score <rootQ·1000> pv <move>`
  and `bestmove <move>`; `bestmove none` if the position is terminal or there are no moves. `score` is
  the network/MCTS value in [-1000, 1000] from the side to move's perspective, **not** hundredths of a stone.

## Use in the arena

Each game starts a fresh process (`tk-arena` builds the agents per game), so
`timeout=30000` is advisable for the handshake (warm startup is ~3-4 s; the first cold one after
`uv sync` reached ~10.6 s, above the client's default of 10 s).

Tested line (from the repo root), invoking the environment's Python directly:

```bash
./target/release/tk-arena-cli match \
  --agent "tkp:cmd=python/alphazero-bridge/.venv/Scripts/python.exe,args=python/alphazero-bridge/tkp_bridge.py,timeout=30000" \
  --agent ab:hash=16 --tc movetime=200 --pairs 2 --seed 1 --threads 2
```

Alternative with uv (also tested; adds ~0.1 s of startup):

```bash
--agent "tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,timeout=30000,Rules=kazakh"
```

Notes on the `tkp:` spec: parameters are separated by `,`; `args` separates arguments by `;`; any
key other than `cmd`/`args`/`timeout` is sent as a `setoption` (e.g. `Simulations=400`,
`Rules=kazakh`). No value can contain `,`; relative paths with `/` work on Windows.
On Linux/macOS the environment's Python is at `.venv/bin/python`.

## State mapping to its environment

- Our white (moves first) = its P1/"black" (row 0, `black_player`); our black = its P2.
- `board[0]` = white's pits in sowing order, `board[1]` = black's.
- `tuzduks[c]` = 0-based index of `c`'s tuzdik in the opponent's row (`-1` if it has none) = our
  `tuzdik[c] − 1`. `kazans` likewise; `steps = ply`; `winner = None`; `legal_actions` recomputed.
- `board_history` (4 frames, the most recent at index 0): the bridge keeps the positions
  received and the one resulting from each `bestmove`; frames at half-move ≤ 0 go to zero (as its
  `reset` does), unknown ones repeat the oldest known frame, and if the received position does not follow
  from the history (non-increasing ply or a gap of more than two half-moves) it resets.

Rule differences between the author's environment and ours (relevant with `Rules=native`):
stones sown into a tuzdik stay in the pit instead of going to the owner's kazan, and if the
next player has no moves each side takes its own row (instead of our atsyrau). With
`Rules=kazakh` the simulations follow `kazakh_rules`; the network was trained with its dynamics.

## Deviations and implementation details

- **Time cutoff in `movetime`.** The arbiter declares `timeout` if a move exceeds
  `movetime + 50 ms` (default grace period for `--tc movetime`, measured around the whole exchange).
  In the first test, using only the EMA formula, an end-of-game move took 252 ms with
  `movetime=200` (the cost per simulation varies a lot between positions). That's why the search with
  `movetime` runs in chunks over a root we keep (the author's `parallel_uct_search` with
  `root_node`; its loop only depends on the tree, so the tree is the same as in a single call)
  and is cut short if the next chunk would not fit. With `nodes`/`depth` it is a single call.
- **Minimum simulations with `ParallelLeaves = 1`.** `_search` does an initial `expand`+`backup` at
  the root before calling the author's search, so `root.N == 1` already on entry. With
  `ParallelLeaves = 1` it uses `mcts.uct_search`, whose loop is `while root.N < sims`: with `sims == 1`
  that is `1 < 1` (false), no real simulation runs, and `np.argmax(root.child_N)` picks
  action 0 over a vector of zeros, without checking legality (with `ParallelLeaves > 1`,
  `mcts.parallel_uct_search` compares against `sims + ParallelLeaves`, which with `ParallelLeaves >= 2`
  always exceeds 1, so the minimum is not needed there). That's why, with `ParallelLeaves = 1`, `_search`
  raises `sims` to a minimum of 2 before searching.
- The evaluation function is exactly the author's `eval_position` from `create_mcts_player`
  (extracted from its closure); `device` is passed as `torch.device('cpu')`.
- The search is synchronous: `stop` is ignored and `isready` during a `go` is answered once it finishes.
