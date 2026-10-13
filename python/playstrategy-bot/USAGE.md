# PlayStrategy bot for Togyzqumalaq

Bridge between the [playstrategy.org](https://playstrategy.org) Bot API and
`tk-engine` (TKP protocol, ADR 0013): accepts challenges, plays the whole
game with the real clock, and optionally challenges connected humans
when it is free. There is no game logic of its own: the rules live in
`tkrules.py` (re-exports `python/alphazero-bridge/kazakh_rules.py`, the
validated translation of `tk-core` for `Ruleset::kazakh()`) and the move
translation lives in `ps_moves.py`. Context and decisions in
`docs/adr/0020-bot-de-playstrategy.md`.

## Requirements

- [uv](https://docs.astral.sh/uv/).
- The compiled engine: `cargo build --release -p tk-engine` from the repo
  root.
- A PlayStrategy BOT account and its OAuth token (see below).

## BOT account and token

Upgrading to a BOT account is **irreversible** and requires the account to have
played no games yet, so it is best to create a new account just for this.

1. Create the account on playstrategy.org (without playing any game with it).
2. Generate a token with the `bot:play` scope:
   `https://playstrategy.org/account/oauth/token/create?scopes[]=bot:play`
3. Store the token in the `PLAYSTRATEGY_TOKEN` environment variable (never in
   the repository; `.gitignore` covers `.env`). On Windows:

   ```
   setx PLAYSTRATEGY_TOKEN "el-token-generado"
   ```

   Open a new terminal for `setx` to take effect.

4. Check the identity and upgrade the account to BOT:

   ```
   uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py whoami
   uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py upgrade
   ```

## Commands

All examples are run from the repo root.

- **`whoami`**: shows the account behind the token and whether it is already a BOT.
- **`upgrade`**: upgrades the account to BOT (irreversible, zero games played).
- **`play`**: accepts challenges and plays. Main options (all in
  `bot.py play --help`):
  - `--engine`: path to the `tk-engine` binary (default
    `target/release/tk-engine[.exe]`).
  - `--net` / `--book`: the engine's `NetFile`/`BookFile`; by default
    `data/nets/kazakh/fb311c-gen20.safetensors` (the champion; 407 wide,
    `tk-engine` picks the encoder by width) and its own book
    `data/books/kazakh-fb311c-gen20.tkb` (+285.2 [+204.8, +403.8] at
    movetime=100 from the initial position,
    `experiments/log/2026-10-10-book-fb311c-gen20.md`).
    `--net ''` uses the classic searcher with no network; `--book PATH`
    sets another `BookFile`, `--book ''` plays without one.
  - `--tb`: the engine's `TbPath` (kazakh tablebases); by default
    `data/tablebases/kazakh` when that directory exists (they are not
    versioned: generate them with `tk-tbgen`, see the README), `--tb ''` plays
    without them.
  - `--hash`: the engine's `Hash` option in MiB (`0` = engine default).
  - The bot sets neither `Threads` nor `TreeMB`: it plays one game at a time, so
    it takes the engine's automatic defaults (`min(cores, 8)` threads, half the
    available RAM for the tree; roadmap 4.8). `--opt Threads=N` pins them.
  - `--opt Name=Value`: any other TKP option (repeatable).
  - `--min-initial` / `--min-increment`: minimum clock accepted on an
    incoming challenge (default 180 s / 0 s, ADR 0020 D3).
  - `--max-games`: simultaneous games (default 1: one engine, all the
    CPU).
  - `--no-bots` / `--casual-only` / `--rated-only`: extra filters on
    incoming challenges.
  - `--latency-ms`: network margin subtracted from its own clock before
    passing it to the engine (default 500 ms).
  - `--games-dir`: where finished games are saved (default
    `data/games/playstrategy/`).
  - `--no-greeting`: does not send the chat greeting when a game starts.
  - Outgoing challenges (opt-in, ADR 0020 D4): `--matchmaking` (challenge
    connected humans while free), `--challenge USER` (repeatable, implies
    `--matchmaking`), `--mm-clock` (outgoing challenges' clock, default
    `5+2`), `--mm-rated` (casual by default), `--mm-interval`
    (seconds between challenges, default 300), `--mm-no-leaderboard` (do not read
    the top 200 in Togyzqumalaq), `--mm-bots` (also challenge other bots),
    `--state` (file with who has declined or left a challenge unanswered, both on a 24 h cooldown, default `state.json`),
    `--dry-run` (only log who it would challenge, does not send anything).

## Recommended first run

1. Incoming challenges only, to check the engine responds well:

   ```
   uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py play
   ```

2. With outgoing challenges dry-run (sends nothing, only logs candidates):

   ```
   uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py play --matchmaking --dry-run
   ```

3. With real outgoing challenges:

   ```
   uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py play --matchmaking
   ```

## Where games end up

Every finished game is saved as TKN in `data/games/playstrategy/` (gitignored,
along with `state.json`: these are runtime data, not part of the repository).
They are reviewable just like any other game in the project:

```
./target/release/tk-play analyse --tkn data/games/playstrategy/<fichero>.tkn --engine ./target/release/tk-engine
```

## Square and player mapping

| PlayStrategy | tk-core |
| --- | --- |
| `p1` | White (moves first) |
| `p2` | Black |
| `a1`..`i1` | pits 1..9 of P1 (row 1, in order) |
| `i2`..`a2` | pits 1..9 of P2 (row 2, reversed) |
| move `orig+dest` | `dest` is the pit where the last stone falls, same arithmetic as `rules.rs::sow_preview` |

## How to test

```
uv run --project python/playstrategy-bot pytest -q python/playstrategy-bot
```

The tests in `tests/test_tkp.py` are marked `engine` and need
`target/release/tk-engine[.exe]` built; they skip themselves if it is not there.

## What it does not do

- It does not use the lobby, seeks, pools, or tournaments: the PlayStrategy Bot API does not
  allow them for a BOT account, only direct challenges.
- It neither offers nor accepts draws.
- It does not play more than one game at a time by default (`--max-games 1`).
- It does not challenge anyone unless explicitly asked (`--matchmaking` /
  `--challenge`); by default it only responds to incoming challenges.
