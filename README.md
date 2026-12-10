<p align="center">
  <img src="docs/media/banner.svg" alt="Toguz Korgool Engine: Gumbel AlphaZero for the Kazakh/Kyrgyz mancala, trained by self-play on one laptop" width="100%"/>
</p>

<p align="center">
  <a href="https://github.com/GonzalixX/toguz-engine/actions/workflows/ci.yml"><img src="https://github.com/GonzalixX/toguz-engine/actions/workflows/ci.yml/badge.svg" alt="CI"/></a>
  <img src="https://img.shields.io/badge/Rust-workspace-dea584?logo=rust&logoColor=white" alt="Rust"/>
  <img src="https://img.shields.io/badge/unsafe-forbidden-success" alt="no unsafe"/>
  <img src="https://img.shields.io/badge/inference-pure%20Rust%2C%20CPU-7aa2f7" alt="CPU inference"/>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="GPL-3.0"/></a>
</p>

<p align="center">
  <b>The strongest documented engine for <i>Toguz Korgool / Togyzqumalaq</i></b>, the Kyrgyz and Kazakh mancala<br/>
  (2 × 9 pits, 2 kazans, 162 stones; 82 stones win). Every number below has a dated record and a confidence interval.
</p>

<p align="center">
  <a href="#-quick-start">Quick start</a> ·
  <a href="#-strength">Strength</a> ·
  <a href="#-how-it-works">How it works</a> ·
  <a href="#-how-strength-is-measured">Measurement</a> ·
  <a href="#-documentation-map">Docs</a>
</p>

<p align="center">
  <img src="docs/media/tk-play.gif" alt="tk-play: the browser board, playing the champion network. Tuzdiks, kazans, the evaluation bar and the engine's hint are visible" width="880"/>
  <br/><sub><code>tk-play serve</code>: the browser board against the champion network, with hints, an evaluation bar, tuzdiks and full move history (real recording, sped up).</sub>
</p>

---

## ✨ Highlights

<table>
<tr>
<td width="33%" valign="top">

### 🧠 Self-taught
A **Gumbel AlphaZero** search over a small MLP network, trained **only by self-play** on one laptop (Ryzen 7 8845HS + RTX 4060 Laptop). About 160 recorded generations, each one gated by an SPRT before it may produce data.

</td>
<td width="33%" valign="top">

### ⚖️ Exact where it can be
A **verified rules core** (perft to depth 11 against published counts), **MCTS-Solver** for proven wins, and **retrograde endgame tablebases** for the last 0-7 stones on the board.

</td>
<td width="33%" valign="top">

### 📏 Measured, not claimed
Pairs with swapped colours, pentanomial statistics, 95 % intervals, a fixed balanced opening suite and **70 dated measurement logs**. Screening and decisions are never mixed.

</td>
</tr>
<tr>
<td valign="top">

### 📖 Its own opening book
Built by the champion with fixed-node searches and compared against human opening theory, not copied from it.

</td>
<td valign="top">

### 🦀 Plain Rust, no runtime
In-process inference, AVX2, no GPU needed to play. `#![forbid(unsafe_code)]` in every library crate; 23 ADRs record why each piece is the way it is.

</td>
<td valign="top">

### 🌐 Plays people
A browser board (`tk-play`), the TKP text protocol for any GUI, and a bot that plays humans on [playstrategy.org](https://playstrategy.org).

</td>
</tr>
</table>

## 🏆 Strength

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/media/head-to-head-dark.svg"/>
    <img src="docs/media/head-to-head-light.svg" alt="Head-to-head Elo of the champion lineage against classical engines and earlier champions, with 95 % confidence intervals" width="800"/>
  </picture>
</p>

Elo is relative to the stated pairing, in pairs with swapped colours (pentanomial, 95 % intervals). Only fixed-pair-count matches are decisions ([ADR 0019](docs/adr/0019-protocolo-de-medicion-y-seleccion-de-modelo.md)); the full ladder and every record live in [`experiments/ELO.md`](experiments/ELO.md).

| Result | Elo | Record |
| --- | ---: | --- |
| `fb311c-gen20` over the previous champion `fb311c-gen10` (`movetime=100`, 600 pairs, balanced suite, tablebases both sides) | **+52.8** [+35.9, +70.0] | [`2026-10-09-champion-fb311c-gen20.md`](experiments/log/2026-10-09-champion-fb311c-gen20.md) |
| `fb311c-gen10` over `v35c-gen115` (same protocol) | +197.9 [+177.1, +220.0] | [`2026-10-06-champion-fb311c-gen10.md`](experiments/log/2026-10-06-champion-fb311c-gen10.md) |
| `fb311c-gen10` over `ab-nnue` (alpha-beta with an NNUE net), 100 ms / 1 s | +699.6 [+618.6, +851.1] (200 pairs) / +655.0 [+560.5, +864.3] (100 pairs) | [`2026-10-07-roadmap-1.12-book-and-portrait.md`](experiments/log/2026-10-07-roadmap-1.12-book-and-portrait.md) |
| `fb311c-gen10` over `ab-classic` (alpha-beta, linear evaluation), 100 ms / 1 s | +627.6 [+550.7, +763.0] (200 pairs) / +636.3 [+540.2, +852.5] (100 pairs) | same |
| 8 search threads in one game over 1 thread, 100 ms / 1 s | +120.1 [+89.4, +152.6] / +65.0 [+23.8, +108.1] | [`2026-10-08-roadmap-4.3-threads.md`](experiments/log/2026-10-08-roadmap-4.3-threads.md) |
| The champion's book over no book, from the initial position, 100 ms (stopped at 37 pairs: a screening, not a decision) | +285.2 [+204.8, +403.8] | [`2026-10-10-book-fb311c-gen20.md`](experiments/log/2026-10-10-book-fb311c-gen20.md) |

**Against other programs**

- 🥇 **9Qumalaqv2** (open third-party engine, 2026-10-14): 25 pairs at 1,000 ms, champion **49-0-1** ([log](experiments/log/2026-10-14-ext-9qumalaqv2-match.md)).
- 🥇 **`alpha_zero_toguz_Qumalaq`** (open-source Togyzkumalak AlphaZero, Eraly-ml / M. Hu fork, checkpoint 4800), the project's external anchor: lost **46 of 48** games to an earlier champion ([`docs/external-contenders.md`](docs/external-contenders.md), `python/alphazero-bridge/`).
- The separately published 41M-parameter Togyz AlphaZero publishes no weights; it is compared only indirectly (paper §7.6, [`docs/plans/paper.md`](docs/plans/paper.md)).
- Human play: one hand-played win against a strong commercial app; the PlayStrategy bot plays humans on its own account.

<details>
<summary><b>Reading notes on the table</b></summary>

- The champion lineage is `v34-gen60` → `v35b-gen75` → `v35c-gen115` → `fb311c-gen10` → `fb311c-gen20`; each step was measured against its predecessor. Figures on the balanced suite and on random openings are not chained (ADR 0019).
- The classical-engine rows were measured with `fb311c-gen10`; the gap is roughly +600-700 at every control measured. The 5 s cell has no finite estimate (no losses) and is not clean (timeouts): see the ladder.
- Strength at long controls (minutes per move, official clocks) is not measured yet; everything above is 100 ms to 5 s per move.
- Not played yet (2026-10-14): the AlphaZero of 9qum.com and the Pardubice program championship, which was still run in 2023. Evidence in `docs/external-contenders.md` §9.

</details>

## 🚀 Quick start

Rust via `rustup` (`rust-toolchain.toml` pins the toolchain); [`uv`](https://docs.astral.sh/uv/) for the `python/` projects.

```sh
cargo build --release -p tk-tools -p tk-arena-cli -p tk-engine -p tk-tbgen -p tk-selfplay -p tk-play
cargo test --workspace --quiet                   # CI also runs fmt, clippy -D warnings, bench --no-run, doc, pytest
./target/release/tk-tools perft --depth 6        # rules check; depths 9-11 are the published reference counts (ADR 0007)
```

x86-64 builds use AVX2 (`.cargo/config.toml`). Inference is plain Rust: no GPU, no inference runtime to install. Full command manual: [`docs/cli.md`](docs/cli.md).

### 🎮 Play against it in the browser

```sh
./target/release/tk-play serve --engine ./target/release/tk-engine
```

Open the printed URL (`http://127.0.0.1:8080`, local only). The page offers the classical engine, the NNUE one, the network, and the network with tablebases (once generated), an optional opening book, clocks and hints, and saves finished games to disk as `.tkn` in `data/games/tk-play/`. `tk-play play` (terminal) and `tk-play analyse` (review a saved game) are in the CLI manual.

<p align="center">
  <img src="docs/media/tk-play.png" alt="tk-play board mid-game: both tuzdiks created, kazans at 35 and 43, the engine's last move and search statistics on the right" width="820"/>
</p>

### 🔌 Talk to the engine over TKP

The protocol is in [`docs/tkp-protocol.md`](docs/tkp-protocol.md):

```sh
(printf 'tkp\nnewgame\nposition startpos\ngo movetime 1000\n'; sleep 3; printf 'quit\n') | ./target/release/tk-engine
```

A bare `tk-engine` plays the full v1 configuration (network, book, tablebases) as long as the repository's `data/` is found; `setoption name NetFile value` (empty) gives the classical searcher.

### 🧊 Endgame tablebases (optional)

The one artifact you generate yourself (5.75 GiB on disk, ~7.65 GiB peak RAM, about 6 minutes: 343 s on the author's laptop):

```sh
./target/release/tk-tbgen --ruleset kazakh --from-layer 0 --to-layer 7
```

Without them the engine still plays, a little weaker in the endgame.

### 🤖 The PlayStrategy bot

BOT account `Priapo`; needs the account's token in `PLAYSTRATEGY_TOKEN`: `uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py play`. Setup and options: [`python/playstrategy-bot/USAGE.md`](python/playstrategy-bot/USAGE.md).

## 🧩 How it works

### The v1 engine

`tk-engine` (the engine, speaking the TKP text protocol) configured as:

| Part | What it is |
| --- | --- |
| Network | `fb311c-gen20`: 407-value hand-crafted input ([`docs/az-encoding.md`](docs/az-encoding.md)), MLP trunk 256 × 256, policy / value / margin heads |
| Search | Gumbel MCTS (top-k + sequential halving), MCTS-Solver (proven wins), result-valued terminals, `c_base = 2000`, tree kept between moves |
| Endgame | Real-game tablebases for `kazakh`, `s = 0..7` stones left (not versioned, see above) |
| Openings | The champion's own book, one `.tkb` built with fixed-node searches |
| Hardware | `Threads` auto = min(cores, 8), `TreeMB` auto = half the free RAM: one configuration, used fully on any machine |
| Clock | `clock_budget_trivial` (remaining / 20 + increment / 2), kept after measuring the adaptive manager ([`docs/plans/time-management.md`](docs/plans/time-management.md)) |

A bare `tk-engine` plays it when the repository's `data/` is present (override or clear with `NetFile`, `TbPath`, `BookFile`; without the network it is the classical alpha-beta searcher): see [`docs/tkp-protocol.md`](docs/tkp-protocol.md) §6.

### Architecture

```mermaid
flowchart LR
  subgraph core["tk-core · rules, Zobrist, perft, notation (zero AI)"]
  end
  core --> eval["tk-eval<br/>linear features"]
  core --> nnue["tk-nnue<br/>NNUE + az encoding"]
  core --> tb["tk-tablebase<br/>retrograde, with tuzdik"]
  core --> book["tk-book<br/>Zobrist-indexed book"]
  nnue --> net["tk-net<br/>pure-Rust inference"]
  eval --> search["tk-search<br/>alpha-beta · MCTS · Gumbel"]
  net --> search
  tb --> search
  search --> agents["tk-agents<br/>random … ab-nnue … az"]
  book --> agents
  agents --> engine(["tk-engine<br/>TKP protocol"])
  agents --> arena(["tk-arena-cli<br/>matches · SPRT"])
  agents --> selfplay(["tk-selfplay<br/>training data"])
  engine --> play(["tk-play<br/>browser board"])
  engine --> bot(["playstrategy-bot"])
  selfplay --> az["python/az<br/>PyTorch training"]
  az -- "safetensors" --> net
```

```
crates/    libraries (no main.rs): tk-core (rules, Zobrist, perft, notation; zero AI),
           tk-eval, tk-search (alpha-beta and MCTS/Gumbel), tk-net (in-process inference),
           tk-nnue, tk-tablebase, tk-book, tk-agents, tk-arena, tk-protocol, tk-clock, tk-formats
bins/      tk-engine (TKP engine), tk-arena-cli (matches, SPRT), tk-selfplay (training data),
           tk-tbgen (tablebases), tk-tools (perft, books, opening suites, ...)
apps/      tk-play (play, analyse, browser board)
python/    az (network training), nnue, tkformats (dataset readers), plots, tuning,
           alphazero-bridge (external anchor), playstrategy-bot
data/      everything a binary reads or writes: nets, books, openings, eval weights; datasets and tablebases stay local
experiments/  records only: ELO.md (ladder), log/ (dated measurements), results/ (raw match JSON), batch/ (run scripts and logs), campaign CSVs and configs, paper/ (statistics for the paper)
docs/      ADRs, architecture, roadmap, rules, plans, reviews
```

Per-crate contracts: [`docs/architecture.md`](docs/architecture.md). Each `python/*` project has its own `USAGE.md`. Working rules: no `unsafe` outside measured hot spots, no backward-compatibility code, one ADR per decision (never rewritten: dated addenda).

### How the network is trained

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/media/training-curve-dark.svg"/>
    <img src="docs/media/training-curve-light.svg" alt="Elo of each generation of the final self-play campaign against its seed network, rising from about +73 to +153, above the three earlier champions" width="800"/>
  </picture>
</p>

```mermaid
flowchart LR
  A["Incumbent network"] -->|"18,000 games<br/>Gumbel, 128 sims"| B["tk-selfplay<br/>(CPU)"]
  B --> C["Window of the last<br/>4 generations"]
  C --> D["python/az<br/>(GPU) policy + value + margin"]
  D --> E{"SPRT gate<br/>vs incumbent<br/>nodes=1000"}
  E -->|pass| A
  E -->|fail| D
```

Generational self-play with a gate. `tk-selfplay` plays 18,000 games per generation (Gumbel search, 128 simulations, 4 random opening plies, temperature 1 up to ply 12); `python/az` trains on a window of the latest four generations (policy cross-entropy with an illegal-pit mask, value on a mix of game result and the search's root value, Huber margin head, EMA of the weights), warm started from the incumbent; the candidate must pass an SPRT against the incumbent at `nodes=1000` before it generates the next data. The champion is the product of about 160 recorded generations over several recipes. Per generation the self-play is on the CPU and the training on the GPU, on one machine: Ryzen 7 8845HS, RTX 4060 Laptop, 15.3 GB RAM. Recorded compute: about 45-51 h of campaigns and about 99 h of arena measurement ([`experiments/paper/compute.md`](experiments/paper/compute.md)); self-play statistics: [`experiments/paper/selfplay-stats.md`](experiments/paper/selfplay-stats.md). Details and the reasoning behind each choice: [`experiments/az-training.md`](experiments/az-training.md), [`docs/plans/training-campaign.md`](docs/plans/training-campaign.md) (the original plan, partly superseded), the campaign configs in `experiments/`, and [`python/az/USAGE.md`](python/az/USAGE.md).

## 📐 How strength is measured

[ADR 0019](docs/adr/0019-protocolo-de-medicion-y-seleccion-de-modelo.md) and its addenda:

- The unit is the **pair**: the same opening played with colours swapped; results are pentanomial, intervals are 95 %.
- **SPRT** is for cheap screening (and the training gate); a candidate is published only from a **fixed-pair-count** match without `--sprt`, because optional stopping biases the SPRT's Elo.
- Openings come from a fixed **balanced suite** built with the champion's own deep search (`data/openings/kazakh-balanced-600.txt`).
- Search quality is measured at fixed nodes (immune to machine load), speed on the bench, and playing strength under a clock, with the machine otherwise idle.
- Results that disagree on suite or control are never chained.

## 🎲 The game and its rules

Each player empties one of their pits and sows counter-clockwise, one stone per pit; captures and the **tuzdik** (a pit that pays its owner every time a stone lands in it) are how you score; 82 of 162 stones win, 81-81 draws. The core also implements `kozdatu` (7 × 7) and `bestemshi` (5 × 5, solved in 21 of its 51 layers), but training and measurement target `kazakh` only. Rules as implemented: [`docs/rules-kazakh.md`](docs/rules-kazakh.md), [`docs/rules-kyrgyz.md`](docs/rules-kyrgyz.md) (identical to kazakh today). Rules questions the sources leave open, each with a documented default: seven of nine are open, one closed and one half closed ([`docs/rules-open-questions.md`](docs/rules-open-questions.md)). The one rules difference with PlayStrategy's implementation is the 500 half-move cap (ADR 0020).

## 🗄️ Data and reproducibility

| Under `data/` | Versioned? |
| --- | --- |
| `nets/kazakh/`: every champion and generational net with its `.train.json` (resolved hyperparameters, dataset checksum, per-epoch losses), and `nnue-v3` | yes |
| `books/`: the champion's opening book | yes |
| `openings/`: the balanced suite | yes |
| `eval/`: classical evaluation weights | yes |
| `tablebases/` (GiB), `datasets/` (1.6-2.5 GB per generation), `games/` | no; regenerate with `tk-tbgen` / `tk-selfplay` |

Self-play datasets from 2026-10-09 on are archived locally for the paper (`experiments/archive-datasets.sh`). Every measurement has a dated record in `experiments/log/` with the command that produced it and the raw `experiments/results/*.json`. Rules are exact: perft to depth 11 and the published histograms are the correctness gate (ADR 0007). The charts in this README are generated from those records by [`python/plots/readme_figures.py`](python/plots/readme_figures.py).

## 🚧 Known limitations

- Strength is measured at 100 ms to 5 s per move; official clocks (minutes to hours per player) are not.
- No pondering, no batched GPU inference; threads inside a game are root parallel and stop scaling around 8.
- Kyrgyz and the reduced variants have no tablebases and no networks.
- Games against humans: one hand-played win against a commercial app and the bot's own games; no rating study.
- Tablebases are not published; they are regenerated locally.

## 🔭 What comes next

The paper on the model and the process ([`docs/plans/paper.md`](docs/plans/paper.md): the evidence on record, the data kept for it, what is still missing: external validation, strength versus time, a training curve) and the parked ideas in [`docs/roadmap.md`](docs/roadmap.md): §10 is the pending order and §9 the parked ideas.

## 📚 Documentation map

| Document | Content |
| --- | --- |
| [`docs/cli.md`](docs/cli.md) | Command manual for every binary |
| [`docs/architecture.md`](docs/architecture.md) | Per-crate architecture |
| [`docs/adr/`](docs/adr/index.md) | Design decisions, one per file, with dated addenda |
| [`docs/roadmap.md`](docs/roadmap.md) | Pending work, in priority order |
| [`experiments/ELO.md`](experiments/ELO.md) | The ladder and the index of dated records |
| [`docs/tkp-protocol.md`](docs/tkp-protocol.md), [`docs/notation.md`](docs/notation.md) | The engine protocol; move, TK-FEN and TKN notation |
| [`docs/tablebase-format.md`](docs/tablebase-format.md), [`docs/az-encoding.md`](docs/az-encoding.md), [`docs/nnue-encoding.md`](docs/nnue-encoding.md), [`docs/evaluation-features.md`](docs/evaluation-features.md) | File formats and encodings |
| [`docs/opening-sources.md`](docs/opening-sources.md) | The opening book against public sources |
| [`docs/external-contenders.md`](docs/external-contenders.md), [`docs/external-engine-practice.md`](docs/external-engine-practice.md) | Rival engines and competitions; how chess and Go engines solve the same problems |
| [`docs/plans/`](docs/plans), [`docs/reviews/`](docs/reviews), [`docs/history/`](docs/history) | One live plan (`paper.md`) and the closed plans, status reviews, closed phases (and the founding brief) |
| [`docs/paper/`](docs/paper/README.md) | The paper draft, its figures and its review rounds |
| [`CLAUDE.md`](CLAUDE.md), [`CONTRIBUTING.md`](CONTRIBUTING.md) | Working workflow and conventions |

Documentation is in English since ADR 0021; a few older documents are still Spanish and migrate one at a time.

## 📄 License

GPL-3.0-only ([`LICENSE`](LICENSE)). The third-party AlphaZero engine used as an external anchor is cloned separately into `third_party/` and is not redistributed (MIT, copyright 2023 Michael Hu, fork of Eraly-ml); attribution in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

<p align="center"><sub>Built by <a href="https://github.com/GonzalixX">@GonzalixX</a> · Madrid</sub></p>
