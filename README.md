<p align="center">
  <img src="docs/media/banner.svg" alt="Toguz Korgool Engine" width="100%"/>
</p>

[![CI](https://github.com/GonzalixX/toguz-engine/actions/workflows/ci.yml/badge.svg)](https://github.com/GonzalixX/toguz-engine/actions/workflows/ci.yml)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue)](LICENSE)

An engine for Toguz Korgool (Togyzqumalaq in Kazakh), a mancala game from Central Asia: 2 × 9 pits, two kazans, 162 stones, and 82 stones win. As far as I know it is the strongest documented engine for the game, and every number in this README links to the dated log where it was measured.

It uses Gumbel AlphaZero: an MCTS search guided by a small MLP network that learned only from self-play, trained on my laptop (Ryzen 7 8845HS + RTX 4060 Laptop). Everything is Rust except the training scripts, and inference runs on the CPU, so you don't need a GPU to play against it.

<p align="center">
  <img src="docs/media/tk-play.gif" alt="The browser board playing against the champion network, with hints and the evaluation bar" width="880"/>
  <br/><sub><code>tk-play serve</code> playing against the champion network (real recording, sped up).</sub>
</p>

## Strength

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/media/head-to-head-dark.svg"/>
    <img src="docs/media/head-to-head-light.svg" alt="Head-to-head Elo of the champion lineage against classical engines and earlier champions, with 95 % confidence intervals" width="800"/>
  </picture>
</p>

Elo is always relative to the opponent in that row. Games are played in pairs (same opening, colours swapped) and the intervals are 95 %. Only matches with a fixed number of pairs count as decisions ([ADR 0019](docs/adr/0019-protocolo-de-medicion-y-seleccion-de-modelo.md)). The full ladder is in [`experiments/ELO.md`](experiments/ELO.md).

| Result | Elo | Record |
| --- | ---: | --- |
| `fb311c-gen20` vs the previous champion `fb311c-gen10` (`movetime=100`, 600 pairs, balanced suite, tablebases on both sides) | +52.8 [+35.9, +70.0] | [log](experiments/log/2026-10-09-champion-fb311c-gen20.md) |
| `fb311c-gen10` vs `v35c-gen115` (same protocol) | +197.9 [+177.1, +220.0] | [log](experiments/log/2026-10-06-champion-fb311c-gen10.md) |
| `fb311c-gen10` vs `ab-nnue` (alpha-beta + NNUE), 100 ms / 1 s | +699.6 [+618.6, +851.1] (200 pairs) / +655.0 [+560.5, +864.3] (100 pairs) | [log](experiments/log/2026-10-07-roadmap-1.12-book-and-portrait.md) |
| `fb311c-gen10` vs `ab-classic` (alpha-beta, linear eval), 100 ms / 1 s | +627.6 [+550.7, +763.0] (200 pairs) / +636.3 [+540.2, +852.5] (100 pairs) | same |
| 8 search threads vs 1, 100 ms / 1 s | +120.1 [+89.4, +152.6] / +65.0 [+23.8, +108.1] | [log](experiments/log/2026-10-08-roadmap-4.3-threads.md) |
| Opening book vs no book, from the start position, 100 ms (stopped at 37 pairs, so only a screening) | +285.2 [+204.8, +403.8] | [log](experiments/log/2026-10-10-book-fb311c-gen20.md) |

Against other programs:

- 9Qumalaqv2 (open third-party engine, 2026-10-14): 25 pairs at 1,000 ms, the champion scored 49-0-1 ([log](experiments/log/2026-10-14-ext-9qumalaqv2-match.md)).
- `alpha_zero_toguz_Qumalaq` (open-source AlphaZero for the game, Eraly-ml / M. Hu fork, checkpoint 4800) is the project's external reference. It lost 46 of 48 games to an earlier champion ([`docs/external-contenders.md`](docs/external-contenders.md)).
- The 41M-parameter Togyz AlphaZero from the literature has no public weights, so it is only compared indirectly ([`docs/plans/paper.md`](docs/plans/paper.md), §7.6).
- Against people: one win I played by hand against a strong commercial app, plus the games of the PlayStrategy bot.

<details>
<summary>Notes on the table</summary>

- Champion lineage: `v34-gen60` → `v35b-gen75` → `v35c-gen115` → `fb311c-gen10` → `fb311c-gen20`. Each step was measured against the one before it. Results on the balanced suite and on random openings are not chained (ADR 0019).
- The rows against the classical engines were measured with `fb311c-gen10`. The gap is roughly +600-700 at every time control tried. At 5 s there is no finite estimate (no losses) and some timeouts; see the ladder.
- Long time controls (minutes per move, tournament clocks) are not measured yet. Everything above is 100 ms to 5 s per move.
- Not played yet (2026-10-14): the AlphaZero of 9qum.com and the Pardubice program championship. Details in `docs/external-contenders.md` §9.

</details>

## Quick start

You need Rust (`rustup`; `rust-toolchain.toml` pins the version) and [`uv`](https://docs.astral.sh/uv/) for the Python projects.

```sh
cargo build --release -p tk-tools -p tk-arena-cli -p tk-engine -p tk-tbgen -p tk-selfplay -p tk-play
cargo test --workspace --quiet
./target/release/tk-tools perft --depth 6        # rules check against published counts (ADR 0007)
```

x86-64 builds use AVX2 (see `.cargo/config.toml`). All commands are documented in [`docs/cli.md`](docs/cli.md).

### Play in the browser

```sh
./target/release/tk-play serve --engine ./target/release/tk-engine
```

Then open `http://127.0.0.1:8080`. You can play against the classical engine, the NNUE one or the network (with tablebases if you generated them), with clocks, hints and an optional opening book. Finished games are saved as `.tkn` in `data/games/tk-play/`.

<p align="center">
  <img src="docs/media/tk-play.png" alt="tk-play board in the middle of a game, with the engine's last move and search statistics" width="820"/>
</p>

### Use it from a GUI or a script

The engine speaks a small text protocol, TKP ([`docs/tkp-protocol.md`](docs/tkp-protocol.md)):

```sh
(printf 'tkp\nnewgame\nposition startpos\ngo movetime 1000\n'; sleep 3; printf 'quit\n') | ./target/release/tk-engine
```

If it finds the repository's `data/` folder, a bare `tk-engine` plays the full configuration (network, book and tablebases). With `setoption name NetFile value` (empty) you get the classical searcher.

### Endgame tablebases (optional)

These are the only files you have to generate yourself: 5.75 GiB on disk, about 7.65 GiB of RAM at peak, and around 6 minutes on my laptop.

```sh
./target/release/tk-tbgen --ruleset kazakh --from-layer 0 --to-layer 7
```

Without them the engine still plays, just a bit worse in endgames.

### PlayStrategy bot

The engine plays people on [playstrategy.org](https://playstrategy.org) as the bot `Priapo`. It needs the account token in `PLAYSTRATEGY_TOKEN`: `uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py play`. More in [`python/playstrategy-bot/USAGE.md`](python/playstrategy-bot/USAGE.md).

## How it works

The default engine (`tk-engine`) is:

| Part | Detail |
| --- | --- |
| Network | `fb311c-gen20`: 407 hand-made input features ([`docs/az-encoding.md`](docs/az-encoding.md)), MLP 256 × 256, policy, value and margin heads |
| Search | Gumbel MCTS (top-k + sequential halving) with MCTS-Solver for proven wins, `c_base = 2000`, tree kept between moves |
| Endgame | Retrograde tablebases for the last 0-7 stones (not in git, see above) |
| Openings | Its own book, built with fixed-node searches of the champion |
| Hardware | Threads = min(cores, 8), tree memory = half of the free RAM |
| Clock | remaining / 20 + increment / 2 ([`docs/plans/time-management.md`](docs/plans/time-management.md)) |

```mermaid
flowchart LR
  core["tk-core<br/>rules · Zobrist · perft · notation"]
  core --> eval["tk-eval<br/>linear features"]
  core --> nnue["tk-nnue<br/>NNUE + az encoding"]
  core --> tb["tk-tablebase<br/>retrograde"]
  core --> book["tk-book<br/>opening book"]
  nnue --> net["tk-net<br/>Rust inference"]
  eval --> search["tk-search<br/>alpha-beta · MCTS · Gumbel"]
  net --> search
  tb --> search
  search --> agents["tk-agents"]
  book --> agents
  agents --> engine(["tk-engine<br/>TKP"])
  agents --> arena(["tk-arena-cli<br/>matches · SPRT"])
  agents --> selfplay(["tk-selfplay"])
  engine --> play(["tk-play<br/>browser board"])
  engine --> bot(["playstrategy-bot"])
  selfplay --> az["python/az<br/>PyTorch training"]
  az -- "safetensors" --> net
```

```
crates/       libraries: tk-core (rules only, no AI), tk-eval, tk-search, tk-net, tk-nnue,
              tk-tablebase, tk-book, tk-agents, tk-arena, tk-protocol, tk-clock, tk-formats
bins/         tk-engine, tk-arena-cli, tk-selfplay, tk-tbgen, tk-tools
apps/         tk-play (play, analyse, browser board)
python/       az (training), nnue, tkformats, plots, tuning, alphazero-bridge, playstrategy-bot
data/         nets, books, openings, eval weights (datasets and tablebases stay local)
experiments/  ELO.md (ladder), log/ (dated measurements), results/ (raw JSON), batch/ (run scripts)
docs/         ADRs, architecture, roadmap, rules, plans, reviews
```

Per-crate details are in [`docs/architecture.md`](docs/architecture.md). Library crates use `#![forbid(unsafe_code)]`, and each design decision has its own ADR (23 so far).

### Training

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/media/training-curve-dark.svg"/>
    <img src="docs/media/training-curve-light.svg" alt="Elo of each generation of the last self-play campaign against its seed network, from about +73 to +153" width="800"/>
  </picture>
</p>

Each generation, `tk-selfplay` plays 18,000 games on the CPU (Gumbel search, 128 simulations). `python/az` then trains on the GPU using the last four generations, starting from the current champion. The new network has to beat the champion in an SPRT at `nodes=1000` before it can generate the next batch of games. The current champion came out of about 160 generations across several recipes, roughly 45-51 h of self-play and training plus about 99 h of arena matches ([`experiments/paper/compute.md`](experiments/paper/compute.md)).

More detail: [`experiments/az-training.md`](experiments/az-training.md) and [`python/az/USAGE.md`](python/az/USAGE.md).

## How strength is measured

From [ADR 0019](docs/adr/0019-protocolo-de-medicion-y-seleccion-de-modelo.md):

- The unit is the pair: the same opening twice with colours swapped. Results are pentanomial with 95 % intervals.
- SPRT is only used for quick screening and for the training gate. A result is published only from a match with a fixed number of pairs, because stopping early biases the Elo estimate.
- Openings come from a fixed balanced suite built with the champion's own search (`data/openings/kazakh-balanced-600.txt`).
- Search quality is measured at fixed nodes, speed with benchmarks, and playing strength under a clock on an idle machine.

## The rules

On your turn you pick one of your pits and sow its stones counter-clockwise, one per pit. You score by capturing and with a tuzdik, a pit that pays you every time a stone lands in it. 82 of the 162 stones win and 81-81 is a draw. The core also has two smaller variants (`kozdatu` 7 × 7 and `bestemshi` 5 × 5), but training and testing only use `kazakh`. Rules as implemented: [`docs/rules-kazakh.md`](docs/rules-kazakh.md). Points the sources leave unclear are listed in [`docs/rules-open-questions.md`](docs/rules-open-questions.md).

## Data

Champion and generation networks (each with its training config and losses), the opening book, the balanced suite and the classical evaluation weights are in `data/`. Tablebases and self-play datasets (1.6-2.5 GB per generation) are not, and can be regenerated with `tk-tbgen` and `tk-selfplay`. Every measurement has a log in `experiments/log/` with the exact command and the raw JSON. The charts in this README are generated from those logs by [`python/plots/readme_figures.py`](python/plots/readme_figures.py).

## Limitations

- Only measured from 100 ms to 5 s per move, not at tournament time controls.
- No pondering and no batched GPU inference. Threads inside one game stop helping at around 8.
- No tablebases or networks for the Kyrgyz rules or the small variants.
- No proper rating against humans yet.

Next steps are in [`docs/roadmap.md`](docs/roadmap.md), and there is a paper in progress in [`docs/paper/`](docs/paper/README.md).

## Documentation

| Document | Content |
| --- | --- |
| [`docs/cli.md`](docs/cli.md) | Commands for every binary |
| [`docs/architecture.md`](docs/architecture.md) | Per-crate architecture |
| [`docs/adr/`](docs/adr/index.md) | Design decisions |
| [`docs/roadmap.md`](docs/roadmap.md) | Pending work |
| [`experiments/ELO.md`](experiments/ELO.md) | Elo ladder and index of logs |
| [`docs/tkp-protocol.md`](docs/tkp-protocol.md), [`docs/notation.md`](docs/notation.md) | Engine protocol and notation |
| [`docs/external-contenders.md`](docs/external-contenders.md) | Other engines and competitions |
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Conventions |

Docs are in English; a few older ones are still in Spanish.

## License

GPL-3.0-only ([`LICENSE`](LICENSE)). The third-party AlphaZero engine used as a reference is cloned separately into `third_party/` and is not redistributed (MIT, © 2023 Michael Hu, fork of Eraly-ml). See [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
