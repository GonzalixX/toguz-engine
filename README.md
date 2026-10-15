[![CI](https://github.com/GonzalixX/toguz-engine/actions/workflows/ci.yml/badge.svg)](https://github.com/GonzalixX/toguz-engine/actions/workflows/ci.yml)

# Toguz Korgool engine

The strongest documented engine for **Toguz Korgool / Togyzqumalaq**, the
Kyrgyz / Kazakh mancala (2 x 9 pits, 2 kazans, 162 stones; 82 stones win):
a verified rules core in Rust, a Gumbel AlphaZero search with a small neural
network trained entirely by self-play on one laptop, exact endgame
tablebases, an opening book built by the engine itself, a browser board to
play it, and a bot that plays it on [playstrategy.org](https://playstrategy.org).
Everything measured is on record, with its confidence interval.

## The v1 engine

`tk-engine` (the engine, speaking the TKP text protocol) configured as:

| Part | What it is |
| --- | --- |
| Network | `fb311c-gen20`: 407-value hand-crafted input (`docs/az-encoding.md`), MLP trunk 256 x 256, policy / value / margin heads |
| Search | Gumbel MCTS (top-k + sequential halving), MCTS-Solver (proven wins), result-valued terminals, `c_base = 2000`, tree kept between moves |
| Endgame | Real-game tablebases for `kazakh`, `s = 0..7` stones left (not versioned, see below) |
| Openings | The champion's own book, one `.tkb` built with fixed-node searches |
| Hardware | `Threads` auto = min(cores, 8), `TreeMB` auto = half the free RAM: one configuration, used fully on any machine |
| Clock | `clock_budget_trivial` (remaining / 20 + increment / 2), kept after measuring the adaptive manager (`docs/plans/time-management.md`) |

A bare `tk-engine` plays it when the repository's `data/` is present (override
or clear with `NetFile`, `TbPath`, `BookFile`; without the network it is the
classical alpha-beta searcher): see [`docs/tkp-protocol.md`](docs/tkp-protocol.md) §6.

## Strength

Elo is relative to the stated pairing, in pairs with swapped colours
(pentanomial, 95 % intervals). Only fixed-pair-count matches are decisions
(ADR 0019); the ladder and every record: [`experiments/ELO.md`](experiments/ELO.md).

| Result | Elo | Record |
| --- | ---: | --- |
| `fb311c-gen20` over the previous champion `fb311c-gen10` (`movetime=100`, 600 pairs, balanced suite, tablebases both sides) | **+52.8** [+35.9, +70.0] | [`2026-10-09-champion-fb311c-gen20.md`](experiments/log/2026-10-09-champion-fb311c-gen20.md) |
| `fb311c-gen10` over `v35c-gen115` (same protocol) | +197.9 [+177.1, +220.0] | [`2026-10-06-champion-fb311c-gen10.md`](experiments/log/2026-10-06-champion-fb311c-gen10.md) |
| `fb311c-gen10` over `ab-nnue` (alpha-beta with an NNUE net), 100 ms / 1 s | +699.6 [+618.6, +851.1] (200 pairs) / +655.0 [+560.5, +864.3] (100 pairs) | [`2026-10-07-roadmap-1.12-book-and-portrait.md`](experiments/log/2026-10-07-roadmap-1.12-book-and-portrait.md) |
| `fb311c-gen10` over `ab-classic` (alpha-beta, linear evaluation), 100 ms / 1 s | +627.6 [+550.7, +763.0] (200 pairs) / +636.3 [+540.2, +852.5] (100 pairs) | same |
| 8 search threads in one game over 1 thread, 100 ms / 1 s | +120.1 [+89.4, +152.6] / +65.0 [+23.8, +108.1] | [`2026-10-08-roadmap-4.3-threads.md`](experiments/log/2026-10-08-roadmap-4.3-threads.md) |
| The champion's book over no book, from the initial position, 100 ms (stopped at 37 pairs: a screening, not a decision) | +285.2 [+204.8, +403.8] | [`2026-10-10-book-fb311c-gen20.md`](experiments/log/2026-10-10-book-fb311c-gen20.md) |

Reading notes:

- The champion lineage is `v34-gen60` -> `v35b-gen75` -> `v35c-gen115` ->
  `fb311c-gen10` -> `fb311c-gen20`; each step was measured against its
  predecessor. Figures on the balanced suite and on random openings are not
  chained (ADR 0019).
- The classical-engine rows were measured with `fb311c-gen10`; the gap is
  roughly +600-700 at every control measured. The 5 s cell has no finite
  estimate (no losses) and is not clean (timeouts): see the ladder.
- Strength at long controls (minutes per move, official clocks) is not
  measured yet; everything above is 100 ms to 5 s per move.
- An open-source Togyzkumalak AlphaZero (`alpha_zero_toguz_Qumalaq`, Eraly-ml /
  M. Hu fork, checkpoint 4800), the project's external anchor, lost 46 of 48
  games to an earlier champion ([`docs/external-contenders.md`](docs/external-contenders.md),
  `python/alphazero-bridge/`). The separately published 41M-parameter Togyz
  AlphaZero publishes no weights; it is compared only indirectly (paper §7.6,
  `docs/plans/paper.md`).
- Human play: one hand-played win against a strong commercial app (same
  file); the PlayStrategy bot plays humans on its own account.
- Third-party engine played (2026-10-14): the open engine 9Qumalaqv2, 25 pairs
  at 1,000 ms, champion 49-0-1
  (`experiments/log/2026-10-14-ext-9qumalaqv2-match.md`).
- Not played yet (2026-10-14): the AlphaZero of 9qum.com and the Pardubice
  program championship, which was still run in 2023. Evidence in `docs/external-contenders.md` §9; who to ask in
  `docs/external-contacts.md`.

## Quick start

Rust via `rustup` (`rust-toolchain.toml` pins the toolchain);
[`uv`](https://docs.astral.sh/uv/) for the `python/` projects.

```sh
cargo build --release -p tk-tools -p tk-arena-cli -p tk-engine -p tk-tbgen -p tk-selfplay -p tk-play
cargo test --workspace --quiet           # CI also runs fmt, clippy -D warnings, bench --no-run, doc, pytest
./target/release/tk-tools perft --depth 6        # rules check; depths 9-11 are the published reference counts (ADR 0007)
```

x86-64 builds use AVX2 (`.cargo/config.toml`). Inference is plain Rust: no
GPU, no inference runtime to install. Full command manual:
[`docs/cli.md`](docs/cli.md).

**Endgame tablebases** are the one artifact you generate yourself
(5.75 GiB on disk, ~7.65 GiB peak RAM, about 6 minutes: 343 s on the author's laptop):

```sh
./target/release/tk-tbgen --ruleset kazakh --from-layer 0 --to-layer 7
```

Without them the engine still plays, a little weaker in the endgame.

**Play against it in the browser** (from the repository root):

```sh
./target/release/tk-play serve --engine ./target/release/tk-engine
```

Open the printed URL (`http://127.0.0.1:8080`, local only; the server does not
open the browser). The page offers the classical engine, the NNUE one, the
network, and the network with tablebases (once generated), an optional opening
book, clocks and hints, and saves finished games to disk as `.tkn` in `data/games/tk-play/`. The page is in English.
`tk-play play` (terminal) and `tk-play analyse` (review a saved game) are in
the CLI manual.

**Run the engine over TKP** (the protocol is in
[`docs/tkp-protocol.md`](docs/tkp-protocol.md)):

```sh
(printf 'tkp\nnewgame\nposition startpos\ngo movetime 1000\n'; sleep 3; printf 'quit\n') | ./target/release/tk-engine
```

This is the full v1 configuration (network, book, tablebases) as long as
`data/` is found; `setoption name NetFile value` (empty) gives the classical
searcher.

**Run the PlayStrategy bot** (BOT account `Priapo`; needs the account's token in
`PLAYSTRATEGY_TOKEN`): `uv run --project python/playstrategy-bot python
python/playstrategy-bot/bot.py play`. Setup and options:
[`python/playstrategy-bot/USAGE.md`](python/playstrategy-bot/USAGE.md).

## How it is built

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

Per-crate contracts: [`docs/architecture.md`](docs/architecture.md). Each
`python/*` project has its own `USAGE.md`. Working rules: no `unsafe` outside
measured hot spots, no backward-compatibility code, one ADR per decision
(never rewritten: dated addenda).

## How the network is trained

Generational self-play with a gate. `tk-selfplay` plays 18,000 games per
generation (Gumbel search, 128 simulations, 4 random opening plies, temperature
1 up to ply 12); `python/az` trains on a window of the latest four generations (the recent campaigns)
(policy cross-entropy with an illegal-pit mask, value on a mix of game result
and the search's root value, Huber margin head, EMA of the weights), warm
started from the incumbent; the candidate must pass an SPRT against the
incumbent at `nodes=1000` before it generates the next data. The champion is
the product of about 160 recorded generations over several recipes. Per generation
the self-play is on the CPU and the training on the GPU, on one machine:
Ryzen 7 8845HS, RTX 4060 Laptop, 15.3 GB RAM. Recorded compute: about
45-51 h of campaigns and about 99 h of arena measurement
([`experiments/paper/compute.md`](experiments/paper/compute.md)); self-play
statistics: [`experiments/paper/selfplay-stats.md`](experiments/paper/selfplay-stats.md).
Details and the reasoning behind each choice:
[`experiments/az-training.md`](experiments/az-training.md),
[`docs/plans/training-campaign.md`](docs/plans/training-campaign.md) (the
original plan, partly superseded), the campaign configs in `experiments/`,
and [`python/az/USAGE.md`](python/az/USAGE.md).

## How strength is measured

[ADR 0019](docs/adr/0019-protocolo-de-medicion-y-seleccion-de-modelo.md) and
its addenda:

- The unit is the **pair**: the same opening played with colours swapped;
  results are pentanomial, intervals are 95 %.
- **SPRT** is for cheap screening (and the training gate); a candidate is
  published only from a **fixed-pair-count** match without `--sprt`, because
  optional stopping biases the SPRT's Elo.
- Openings come from a fixed **balanced suite** built with the champion's own
  deep search (`data/openings/kazakh-balanced-600.txt`).
- Search quality is measured at fixed nodes (immune to machine load), speed on
  the bench, and playing strength under a clock, with the machine otherwise idle.
- Results that disagree on suite or control are never chained.

## Data and reproducibility

| Under `data/` | Versioned? |
| --- | --- |
| `nets/kazakh/`: every champion and generational net with its `.train.json` (resolved hyperparameters, dataset checksum, per-epoch losses), and `nnue-v3` | yes |
| `books/`: the champion's opening book | yes |
| `openings/`: the balanced suite | yes |
| `eval/`: classical evaluation weights | yes |
| `tablebases/` (GiB), `datasets/` (1.6-2.5 GB per generation), `games/` | no; regenerate with `tk-tbgen` / `tk-selfplay` |

Self-play datasets from 2026-10-09 on are archived locally for the paper
(`experiments/archive-datasets.sh`). Every measurement has a dated record in
`experiments/log/` with the command that produced it and the raw
`experiments/results/*.json`. Rules are exact: perft to depth 11 and the
published histograms are the correctness gate (ADR 0007).

## The game and its rules

Each player empties one of their pits and sows counter-clockwise, one stone per
pit; captures and the **tuzdik** (a pit that pays its owner every time a stone
lands in it) are how you score; 82 of 162 stones win, 81-81 draws. The core also
implements `kozdatu` (7 x 7) and `bestemshi` (5 x 5, solved in 21 of its 51 layers),
but training and measurement target `kazakh` only. Rules as implemented:
[`docs/rules-kazakh.md`](docs/rules-kazakh.md),
[`docs/rules-kyrgyz.md`](docs/rules-kyrgyz.md) (identical to kazakh today).
Rules questions the sources leave open, each with a documented default: seven of
nine are open, one closed and one half closed
([`docs/rules-open-questions.md`](docs/rules-open-questions.md)). The one
rules difference with PlayStrategy's implementation is the 500 half-move cap
(ADR 0020).

## Known limitations

- Strength is measured at 100 ms to 5 s per move; official clocks (minutes to
  hours per player) are not.
- No pondering, no batched GPU inference; threads inside a game are root
  parallel and stop scaling around 8.
- Kyrgyz and the reduced variants have no tablebases and no networks.
- Games against humans: one hand-played win against a commercial app and the
  bot's own games; no rating study.
- Tablebases are not published; they are regenerated locally.

## What comes next

The paper on the model and the process (`docs/plans/paper.md`: the evidence on
record, the data kept for it, what is still missing: external validation,
strength versus time, a training curve) and the parked ideas in
[`docs/roadmap.md`](docs/roadmap.md): §10 is the pending order and §9 the parked
ideas.

## Where things are documented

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
| [`docs/external-contenders.md`](docs/external-contenders.md), [`docs/external-contacts.md`](docs/external-contacts.md), [`docs/external-engine-practice.md`](docs/external-engine-practice.md) | Rival engines and competitions; who to contact and the drafts (private repo only); how chess and Go engines solve the same problems |
| [`docs/plans/`](docs/plans), [`docs/reviews/`](docs/reviews), [`docs/history/`](docs/history) | One live plan (`paper.md`) and the closed plans, status reviews, closed phases (and the founding brief) |
| [`CLAUDE.md`](CLAUDE.md), [`CONTRIBUTING.md`](CONTRIBUTING.md) | Working workflow and conventions |

Documentation is in English since ADR 0021; a few older documents are still
Spanish and migrate one at a time.

## License

GPL-3.0-only ([`LICENSE`](LICENSE)). The third-party AlphaZero engine used as an
external anchor is cloned separately into `third_party/` and is not
redistributed (MIT, copyright 2023 Michael Hu, fork of Eraly-ml); attribution in
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
