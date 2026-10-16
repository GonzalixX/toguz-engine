# playok-bot

Plays Togyzkumalak on playok.com with `tk-engine` (over TKP) by driving a real
Chrome window. PlayOK has no API, so the bot hooks the page's own WebSocket
(`{"i":[ints],"s":[strings]}` JSON frames), mirrors every frame to a JSONL log
and sends moves through the page's socket. **Consensual private games only**:
the opponent must have agreed to play against a bot.

## Install

```
cd python/playok-bot
uv sync
```

Playwright drives the installed Google Chrome (`channel="chrome"`); no browser
download is needed. Build the engine first: `cargo build --release -p tk-engine`.

## First login

Run the bot once (below). A Chrome window opens on PlayOK with a persistent
profile (`--profile`, default `%LOCALAPPDATA%/toguz-playok-profile`). Log in by
hand in that window; the bot never sees or types a password. The session
persists for later runs.

## Playing

1. `uv run python playok_bot.py --nick YourNick` (use the exact logged-in nick).
2. In PlayOK's own UI create the private table (or join the opponent's), set
   the time control and press start. The bot plays only the seat held by
   `--nick` and starts when it sees the table's seat frame.
3. `Ctrl-C` stops it (the game so far is written as `.tkn`).

Useful flags: `--dry-run` (compute and print moves, never send),
`--spectate K` (observe table K with no seat, prints what the engine would
play and checks every move against our rules: use it to calibrate), `--engine`,
`--net`, `--book`, `--tb`, `--long-net` (default: the v1 set; `''` turns a file
off), `--repetition-draw` (default off), `--threads`, `--tree-mb` (default: the
engine's automatic resources), `--latency-ms` (default 300, taken off our own
clock), `--opt Name=Value`.

## Logs

`--log-dir` (default `data/games/playok/`): `session-<stamp>.jsonl` with every
frame in both directions, and `playok-<table>-<stamp>-g<n>-<plies>.tkn` once
PlayOK closes the game (op 90 with no side to move, then the archive id of
op 95, written as `[PlayOKGame "..."]`), on a rematch, or on exit. A game that
is terminal for our rules gets tk-core's result; one ended by clock or
resignation gets the result named in the chat after the game closed (else
`*`) with `[Termination "playok"]`. Chat text during play is never a result.

## Safety

* Every server move is replayed with our rules; any mismatch (illegal move,
  index or turn disagreement) halts sending and prints `ALERT`.
* A move is sent at most once per ply, only if our rules and (when present)
  the server's legal-hole mask accept it. A refused socket send is retried
  while the position is unchanged. A search whose position changed is
  stopped. If the engine fails, the bot retries, then makes one short fixed
  search; it never plays a random move. The clock margin is `--latency-ms` + 500 ms.
* Unverified until live calibration: the `5, mask` pair inside op 90, and the table frames
  seen when joining as a player (op 73 is assumed to carry both nicks).

## Tests

`uv run pytest -q` (pure logic, no browser or network).

## Protocol notes (calibrated live 2026-10-16, client `/j/tg.js?264`)

- Frames are JSON text `{"i":[ints],"s":[strings]}` over the page's WebSocket (`wss://<host>:17003/ws/`).
- `92` in: one move, `[92, K, idx]`, `s[0]` its notation; `idx` = pit-1 for seat 0, pit+9 for seat 1. Out: `[92, K, 1, hole 0-8, think time in deciseconds]`.
- `91`: the move history; a leading `"-"` (index -1) means seat 1 is White. Colours alternate between games at a table. Tuzdik is written `X`; a `(n)` suffix is the mover's kazan total after the capture.
- `90`: `i[3]` = side to move (-1 = game over); the last four ints are kazan and clock (seconds) of seat 0, then seat 1. A clock is updated when its owner moves.
- `73`/`70`: time control and seat nicks; `95`: PlayOK's game id (written as `PlayOKGame` in the `.tkn`).

## Notes from the first live tests (2026-10-16)

- `--nick` is optional: the bot reads its own nick from the login frame (op 18), which also covers guests (`--guest`).
- `--join K [--seat 0|1]` enters table K and takes a seat, as PlayOK's seat buttons do (`[72, K]`, then `[83, K, seat]`).
- PlayOK will not seat two players connected from the same address at one table ("players connected from the same address"): a test game needs the opponent on another network (e.g. a phone on mobile data).
- An open table can be taken by anyone in the lobby: make the table private in PlayOK's table settings before the game.
