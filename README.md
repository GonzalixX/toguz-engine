[![CI](https://github.com/GonzalixX/toguz-engine/actions/workflows/ci.yml/badge.svg)](https://github.com/GonzalixX/toguz-engine/actions/workflows/ci.yml)

# Toguz Korgooly

A rules, search and learning engine for Toguz Korgool (Kyrgyz) /
Togyzqumalaq (Kazakh), a traditional Central Asian mancala game.

## The game

Two rows of 9 pits ("otau") plus two stores ("kazan"), played with seeds or
small stones ("kumalak"/"korgool"). Each player empties one of their pits
and sows counter-clockwise, one stone per pit; capturing the opponent's
stones and creating a "tuzdik" (a sacred pit that collects stones every
turn) are the two ways to score. Whoever collects **82 or more of the 162**
stones in play wins (81–81 is a draw). The project also implements two
reduced variants, `kozdatu` (7×7) and `bestemshi` (5×5, no tuzdik, solvable
in principle — 21 of its 51 layers are currently solved).

Rules as actually implemented, with their configuration knobs:
[`docs/rules-kazakh.md`](docs/rules-kazakh.md),
[`docs/rules-kyrgyz.md`](docs/rules-kyrgyz.md) (`Ruleset::kyrgyz()` is
field-for-field identical to `kazakh()` today). Open rules questions,
each implemented with a documented default pending a federation ruling:
[`docs/rules-open-questions.md`](docs/rules-open-questions.md) — eight of
nine are still open, and two of them would force redoing perft, tablebases,
the network, and the book if closed the other way from today's default.

## Project direction

Goal: the **strongest open engine in the world** for this game. The
founding vision and the original phase-by-phase plan are in
[`docs/history/project-brief.md`](docs/history/project-brief.md); its
rules, contracts, phase criteria and methodology have since moved to the
documents named at that file's top.

Working principles:

- Core in Rust, with no heavy dependencies and no `unsafe` except a
  measured, justified hot spot benchmarked with `criterion`.
- Python only for training networks (PyTorch); the core, search, endgame
  tables, and self-play are Rust.
- Nothing gets optimized without measuring first with `criterion`; no
  strength improvement lands without passing an SPRT against the reference
  version.
- One relevant design decision = one ADR in `docs/adr/`. ADRs are never
  rewritten: dated addenda are appended instead.

### What success looks like

1. **Short term:** an open-source engine that beats an external anchor at
   equal time (the third-party AlphaZero engine, via
   `python/alphazero-bridge/`, ADR 0013) — done: 46 of 48 games in the
   Phase 5 champion duel ([`docs/external-contenders.md`](docs/external-contenders.md)).
2. **Medium term:** published endgame tablebases (an original,
   publishable contribution) and a neural agent that clearly beats the
   classical engine.
3. **Long term:** a training tool strong enough to train a human against,
   and an engine that holds its own against the best Kazakh programs.

### References worth keeping handy

| Topic | Source |
| --- | --- |
| Rules and variants | `mancala.fandom.com/wiki/Toguz_Kumalak` · `en.wikipedia.org/wiki/Togyzkumalak` · `en.wikipedia.org/wiki/Toguz_korgool` |
| Kyrgyz rulebook | `worldnomadgames.org` · `toguzkorgool.com` |
| Champion engine's architecture | Shambayev's article at `sports.ru/health/blogs/3229359.html` · `yernarsha.github.io` · `steveking.ru` |
| Awari solved (retrograde analysis) | Romein & Bal, _Solving the Game of Awari using Parallel Retrograde Analysis_, IEEE Computer 36(10), 2003 |
| Kalah solved (MTD(f) + endgame databases) | Irving, Donkers & Uiterwijk, _Solving Kalah_, ICGA Journal 23(3), 2000 |
| AlphaZero scaling in mancala | Neumann & Gros, arXiv:2210.00849 and arXiv:2412.11979 |
| External strength anchor | via the TKP bridge `python/alphazero-bridge/`; provenance and license in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) |
| Prior reinforcement-learning environment | `github.com/zhasulan/gym-togyzkumalak` |

## Current state

Eight phases (0–7) are closed; none is currently open. Per-phase criteria,
figures, and reproduction commands: [`docs/history/`](docs/history) and
[`experiments/ELO.md`](experiments/ELO.md).

The current champion network is `data/nets/kazakh/fb311c-gen20.safetensors`
(407-wide input), run by the `az` agent. It beats the previous champion
(`fb311c-gen10`) by **+52.8 Elo** [+35.9, +70.0] at 600
pairs, `movetime=100`, fixed pair count, no `--sprt`, both with tablebases, on
the balanced opening suite (suite scale, not chained with the figures below).
`fb311c-gen10` had beaten `v35c-gen115` by +197.9 [+177.1, +220.0], `v35c-gen115` had beaten `v35b-gen75` by +62.3 [+44.0, +81.0] and `v34-gen60` had beaten `v33-gen30`
by +76.5 [+63.4, +89.8] under the same protocol — the measurement protocol used for every headline
figure from this point on (ADR 0019: a cheap SPRT screening stage, then a
fixed-N decision stage; only the second is published). `v34-gen60` measured
**+99.0 Elo** [+73.7, +125.4] against the former champion `az-p7-gen6`, directly
in a 200-pair round robin (≈+131 chained through the intermediate
crownings). The opening book and endgame tables currently ship for
`az-gen7`, not yet rebuilt against the current champion. The book costs the
current champion −292.9 [−339.3, −253.8] at `movetime=100` (roadmap 1.12), so
neither the champion nor the PlayStrategy bot uses it. Full architecture,
per-crate contracts, and current invariants:
[`docs/architecture.md`](docs/architecture.md).

## Known limitations

- No measurement at an official clock control (hours per player, or 7-min
  blitz) — everything is measured at seconds or milliseconds per move.
- Endgame tables aren't published; regenerate them locally with `tk-tbgen`
  (see below).
- The Kyrgyz ruleset (`Ruleset::kyrgyz()`, identical to `kazakh()` today)
  hasn't been measured on its own.
- No games or Elo against human players, beyond a single hand-played win
  against a strong commercial app
  ([`docs/external-contenders.md`](docs/external-contenders.md)).
- Experiments aren't versioned as one-command-reproducible YAML files.
- The engine searches single-threaded per game, with no batched GPU
  inference and no pondering.
- A **+62.0 Elo anomaly** of the TKP engine over the in-process agent, same
  network, same control, remains unexplained.

## Getting started

Rust via `rustup` (`rust-toolchain.toml` pins `1.98.1` +
`rustfmt`/`clippy`); [`uv`](https://docs.astral.sh/uv/) for the `python/`
projects (training and the AlphaZero bridge).

`tk-net` runs inference in-process (plain Rust `f32` arithmetic, roadmap
item 2.1): no external inference runtime to install or download, and no
special toolchain requirement beyond the Rust one above.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --message-format=short -- -D warnings
cargo test --workspace --quiet
cargo bench --workspace --no-run
cargo build --release -p tk-tools -p tk-arena-cli -p tk-engine -p tk-tbgen -p tk-selfplay -p tk-play
```

The first four are part of what CI runs —which also runs `pytest` in the
four `python/` projects that have tests (`python/plots` doesn't)— and every
commit must pass them; the fifth is only needed for commands that require
release binaries (deep perft, tournaments, table generation, playing).
Slow tests (perft 9-11, full fuzzing) run separately, with
`cargo test --workspace -- --ignored`. Full CLI manual with subcommands,
options, and examples for every binary: [`docs/cli.md`](docs/cli.md).

## Playing against the engine

The fastest way to play is `tk-play`'s web board. Right after cloning,
with no extra artifacts:

```sh
cargo build --release -p tk-play -p tk-engine
./target/release/tk-play serve --engine ./target/release/tk-engine
```

This prints `tk-play serve: open http://127.0.0.1:8080 in your browser`.
The server **does not open the browser on its own**; you have to open that
URL by hand. It listens on **`127.0.0.1` only**, never `0.0.0.0`: it's a
local single-user tool, not a network service.

It must be launched **from the repository root**: network, book, and
endgame-table discovery use `std::env::current_dir()` and there is no
option to point at a different root. From another directory the game
still works, but the page's menu only offers the "Classic" level.

`serve` has only three options: `--engine` (required), `--port` (defaults
to `8080`; `0` picks a free one and prints it), and `--timeout-ms`.
Everything else —ruleset, color, opponent level, time control, and opening
book— is chosen on the page itself, not on the command line. The page
offers a playable board with sowing animation, an evaluation bar, a move
history, hint / resign / new game buttons, downloading the game as
`.tkn`, and an opening-book browser.

Which levels show up depends on which files exist in the repository (see
the next section): right after cloning you already get **"Classic
(alpha-beta search)"** —the default level—, **"NNUE"**, and **"Neural
network (Gumbel AlphaZero)"**, plus the opening-book checkbox, because the
corresponding models ship inside the repository. The only level missing
right after cloning is **"Neural network + endgame tables"**, because
`data/tablebases/` is not versioned and has to be generated
separately (see below). Every level appears automatically as soon as its
files exist; no extra configuration is needed.

The other two ways to use `tk-play`, with their real options:

```sh
./target/release/tk-play play --engine ./target/release/tk-engine --tc movetime=2000 --out my-game.tkn
./target/release/tk-play analyse --tkn my-game.tkn --engine ./target/release/tk-engine --tc movetime=500
```

`play` plays a full game over the terminal against the engine: it requires
`--out`, and accepts `--ruleset` (default `kazakh`), `--tc` (default
`movetime=2000`, only accepts `movetime=` or `clock=`), `--color` (default
`white`), and `--name`. `analyse` walks an already-played `.tkn` flagging
moves worth reviewing: it requires `--tkn` and accepts `--tc` (default
`movetime=500`), `--game`, `--all-games`, `--from`, `--to`, `--threshold`
(default `1.0`), and `--out`.

And the bare engine, over the TKP protocol, with no interface around it:

```sh
printf 'tkp\nnewgame\nposition startpos\ngo depth 6\nquit\n' | ./target/release/tk-engine
```

To play public games against humans on [playstrategy.org](https://playstrategy.org)
instead, see [`python/playstrategy-bot/USAGE.md`](python/playstrategy-bot/USAGE.md).

### Models included

Trained models ship **inside the repository**, so right after cloning you
can already pick "Neural network (Gumbel AlphaZero)" or "NNUE" in
`tk-play serve` without training anything:

| File | What it is |
| --- | --- |
| `data/nets/kazakh/fb311c-gen20.safetensors` | **Current champion network** (2026-10-09, 407 wide); +52.8 Elo [+35.9, +70.0] over `fb311c-gen10` |
| `data/nets/kazakh/v35c-gen115.safetensors` | Champion earlier on 2026-10-06; +62.3 Elo [+44.0, +81.0] over `v35b-gen75` |
| `data/nets/kazakh/v35b-gen75.safetensors` | Champion 2026-09-28; +104.4 Elo over `v34-gen60` (balanced suite) |
| `data/nets/kazakh/v34-gen60.safetensors` | Champion 2026-09-27; beat `v33-gen30` by +76.5 Elo [+63.4, +89.8] |
| `data/nets/kazakh/v33-gen30.safetensors` | Champion 2026-09-27; +24.4 Elo [+11.5, +37.3] over `v31-mix075`; beaten by `v34-gen60` +76.5 Elo [+63.4, +89.8] |
| `data/nets/kazakh/v31-mix075.safetensors` | Champion 2026-09-26; +26.1 Elo [+12.1, +40.2] over `az-p7-gen6` |
| `data/nets/kazakh/az-p7-gen6.safetensors` | Former champion |
| `data/nets/kazakh/az-gen7.safetensors` | Earlier champion; still the network behind the current opening book |
| `data/nets/kazakh/az-gen4..az-gen15.safetensors` | First self-play campaign's generational line (12 generations) |
| `data/nets/kazakh/az-p7-gen1..az-p7-gen8.safetensors` | Second campaign's generational line (8 generations, including gated rejects) |
| `data/nets/kazakh/*.train.json` | Raw training log for each run: resolved hyperparameters, dataset checksum, and per-epoch series |
| `data/nets/kazakh/nnue-v3.safetensors` | The NNUE network used by the `ab-nnue` agent |
| `data/books/` | Opening books built by `tk-tools book build` (none versioned until the v1 champion's book) |

The **self-play datasets** that produced those networks are not versioned:
they run ~1.6 to ~2.5 GB per generation and are regenerated with
`tk-selfplay`. Full campaign notebook, with every decision explained:
[`experiments/az-training.md`](experiments/az-training.md); the generation
chart is regenerated with `cd python/plots && uv run python az_campaign.py`.

### What is not in the repository

The only thing that is **not** included and has to be regenerated is the
endgame tables, the only artifact that weighs gigabytes:

```sh
./target/release/tk-tbgen --ruleset kazakh --from-layer 0 --to-layer 7
```

5.75 GiB on disk, ~7.65 GiB peak RAM, and it **cannot be resumed** over
layers already generated in the symmetric format if the process is
interrupted midway.

If you also want to train your own network or your own book from scratch
—not needed to play, the network and the book already ship included—:
`python/az` (network training) requires an **NVIDIA GPU with CUDA** and
stops with a clear error if it can't find one. Building the book requires
having the network first: `tk-tools book build`.

## Repository layout

```
toguz/
├── crates/               # libraries: no main.rs, no CLI parsing
│   ├── tk-core/          # rules, board, moves, Zobrist, TK-FEN/TKN, perft
│   ├── tk-eval/          # linear-feature evaluation, weights from YAML
│   ├── tk-search/        # PVS/MTD(f), TT, ordering, MCTS/PUCT/Gumbel (mcts/)
│   ├── tk-agents/        # agents and factory by name (random, greedy-*, ab, uct, az)
│   ├── tk-arena/         # arbiter, tournaments, statistics, reports
│   ├── tk-protocol/      # TKP protocol: messages, server, ProcessAgent
│   ├── tk-tablebase/     # endgame tables via retrograde analysis
│   ├── tk-nnue/          # NNUE input encoding and quantised inference
│   ├── tk-net/           # In-process inference for the policy/value/margin network
│   ├── tk-book/          # opening book: binary format and Zobrist index
│   ├── tk-clock/         # time controls and clock-budget formulas
│   └── tk-formats/       # on-disk NNUE and self-play dataset formats
├── bins/                 # thin CLIs over the crates
│   ├── tk-tools/         # perft, tkfen, tkn check, solve, dataset, tablebase-stats, nnue-dataset, book
│   ├── tk-arena-cli/     # match, round-robin, gauntlet, SPRT
│   ├── tk-engine/        # TKP engine: tk-search + tk-eval, or the az agent with NetFile/BookFile
│   ├── tk-tbgen/         # offline endgame-table generation
│   └── tk-selfplay/      # parallel self-play for Gumbel AlphaZero training
├── apps/                 # applications with their own UI/state
│   └── tk-play/          # play against the engine and analyse your own games (play/analyse/serve)
├── python/
│   ├── alphazero-bridge/ # TKP bridge to the third-party AlphaZero engine (external anchor)
│   ├── playstrategy-bot/ # PlayStrategy bot: plays with tk-engine over the Bot API (ADR 0020)
│   ├── nnue/             # NNUE network training
│   ├── az/               # policy/value/margin network training (Gumbel AlphaZero)
│   ├── tkformats/        # shared Python readers for the tk-formats datasets
│   ├── tuning/           # automatic weight tuning for tk-eval (Texel, SPSA)
│   └── plots/            # documentation charts (matplotlib) from experiments/
├── tests/, benches/       # tk-tests and tk-benches packages
├── data/                  # everything a binary reads or writes: nets, datasets, tablebases, books, eval weights, games
├── experiments/           # records only: ELO.md (ladder), log/ (dated measurements), az-training.md
└── docs/                  # see the table below
```

Per-crate detail, kept up to date: [`docs/architecture.md`](docs/architecture.md).

## Where things are documented

Documentation has been written in English since ADR 0021; a handful of
older documents are still Spanish and are migrated one at a time
(`docs/roadmap.md` §8.1 tracks what's left). Code and doc comments have
always been English.

| Document | Content |
| --- | --- |
| [`docs/history/project-brief.md`](docs/history/project-brief.md) | Founding document: original vision, decisions and phase-by-phase plan (superseded piece by piece, see its own top note) |
| [`docs/adr/`](docs/adr/index.md) | Design decisions, one per file, with dated addenda |
| [`docs/architecture.md`](docs/architecture.md) | Per-crate architecture, kept up to date |
| [`docs/roadmap.md`](docs/roadmap.md) | What is still pending, in priority order; finished work is removed, not archived |
| [`docs/history/`](docs/history) | Plan and closure for each closed phase (`fase-N.md`) |
| [`docs/plans/`](docs/plans) | Standalone plans for roadmap items still open |
| [`docs/plans/time-management.md`](docs/plans/time-management.md) | Why the clock budget is blind to the position, and the four-step plan to fix it |
| [`docs/reviews/`](docs/reviews) | Point-in-time reviews of the engine's state and direction |
| [`docs/cli.md`](docs/cli.md) | Command-line usage: subcommands, options, examples |
| [`docs/tkp-protocol.md`](docs/tkp-protocol.md) | TKP protocol (external engines, `tk-engine`) |
| [`docs/notation.md`](docs/notation.md) | TK-FEN and TKN notation |
| [`docs/tablebase-format.md`](docs/tablebase-format.md) | Endgame table file format |
| [`docs/nnue-encoding.md`](docs/nnue-encoding.md) | NNUE input encoding |
| [`docs/evaluation-features.md`](docs/evaluation-features.md) | Features and weights of the classic evaluation |
| [`docs/opening-sources.md`](docs/opening-sources.md) | Cross-check of the opening book against public sources |
| [`docs/external-engine-practice.md`](docs/external-engine-practice.md) | How chess and Go engines solve the problems this one has: batching, GPU thresholds, adjudication — with sources |
| [`docs/external-contenders.md`](docs/external-contenders.md) | Inventory of external rivals: what's automatable today, what has proven strength but isn't measurable |
| [`docs/img/graphs.md`](docs/img/graphs.md) | Documentation charts: what each one shows, with what data, and how to regenerate them |
| [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) | Attribution and license for the third-party engine used as an external anchor |
| [`experiments/ELO.md`](experiments/ELO.md) | One-screen champion ladder and index; every dated measurement is in `experiments/log/` |
| [`experiments/az-training.md`](experiments/az-training.md) | Notebook of the self-play campaign that trained the champion network; required reading before touching training |
| [`CLAUDE.md`](CLAUDE.md) | Commands and high-level architecture for working in this repository |

## License

This project is published under **GPL-3.0-only**; the full text is in
[`LICENSE`](LICENSE). The third-party AlphaZero engine used as an external
strength anchor is cloned separately, in
`third_party/alpha_zero_toguz_Qumalaq`, and is **not** redistributed in
this repository: anyone who wants to reproduce those measurements clones
it by hand. It's a fork of Eraly-ml
(`https://github.com/Eraly-ml/alpha_zero_toguz_Qumalaq`, commit
`1c4faac94d4d936dfb9b728d9c5021b50753825c`), MIT-licensed, copyright (c)
2023 Michael Hu. Full attribution in
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
