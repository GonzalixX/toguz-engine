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

`uv run pytest -q` (pure logic, no browser or network). `tests/test_replay.py` replays anonymised real PlayOK frames (`tests/fixtures/*.jsonl`: a spectated 178-ply game, and the start of a live game) through `Session` with a fake page and engine (`tests/replay_harness.py`); it also feeds the written `.tkn` to `tk-tools tkn check` when `target/release/tk-tools` exists.

## Protocol notes (calibrated live 2026-10-16, client `/j/tg.js?264`)

- Frames are JSON text `{"i":[ints],"s":[strings]}` over the page's WebSocket (`wss://<host>:17003/ws/`).
- `92` in: one move, `[92, K, idx]`, `s[0]` its notation; `idx` = pit-1 for seat 0, pit+9 for seat 1. Out: `[92, K, 1, hole 0-8, think time in deciseconds]`.
- `91`: the move history; a leading `"-"` (index -1) means seat 1 is White. Colours alternate between games at a table. Tuzdik is written `X`; a `(n)` suffix is the mover's kazan total after the capture.
- `90`: `i[3]` = side to move (-1 = game over); the last four ints are kazan and clock (seconds) of seat 0, then seat 1. A clock is updated when its owner moves.
- `73`/`70`: time control and seat nicks; `95`: PlayOK's game id (written as `PlayOKGame` in the `.tkn`).

## Notes from the first live tests (2026-10-16)

- `--nick` is optional: the bot reads its own nick from the login frame (op 18), which also covers guests (`--guest`).
- `--join K [--seat 0|1]` (default seat 1) enters table K and takes a seat, as PlayOK's seat buttons do (`[72, K]`, then `[83, K, seat]`).
- An earlier "players connected from the same address" notice did not block on 2026-10-17: two connections from the same address could play each other.

## Prepared match: `--create` (calibrated live 2026-10-17, table 101, game tgNNNNNNN, won 82-16)

```
uv run python playok_bot.py --guest --create --tc 10m+5s --invite NICK --games 3 [--seat 0|1] [--no-tc-wait] [--announce "text"]
```

The bot sends `[71]`, takes K from the 73 that follows, makes the table private, sets the time control (`--tc`, whole minutes and seconds), sits in `--seat` (default 0), repeats `[95, K, 0]` (`s: [NICK]`) every 60 s until NICK sits, and presses start (`[85, K]`) once they are seated; after each finished game it presses start again until `--games` were played (rematches at the same table, colours alternate). The chat announcement is sent only when `--announce` is given (with `--join-waiting` the default text is used). A missing echo of privacy prints `ALERT` and the flow goes on. If the time control is not confirmed within 5 s the bot prints `ALERT: time control not confirmed: set it to <tc> in PlayOK's table settings in the Chrome window` and waits, before sitting and inviting, until a 70/73 for K shows the requested time control (set it by hand in that window); `--no-tc-wait` sits and invites anyway. Start is pressed once per (game, opponent sitting): again after each finished game (a game closed before any move counts) and whenever the invitee leaves and sits again. It is never repeated on a timer, because `[85, K]` may toggle; if both are seated, start was pressed and no game began, the bot prints `ALERT ... press start in PlayOK's window` every 20 s. If the seat request is not answered in 5 s it is sent again. `--create` excludes `--join`, `--join-waiting`, `--spectate` and `--dry-run`; `--invite`, `--tc` and `--no-tc-wait` need `--create`; `--games` is at least 1.

`--join K` sits, presses start, and with `--announce "text"` first says it in the table chat: meant for tables arranged in advance with the opponent's consent.

A request for a move waits for the frames that complete the turn (the 91 history, the 90 clocks): at most 0.3 s, except for a game seen in progress with no history yet (clocks below the base time), where the 91 is waited for without limit. New requests are never started while frames are still queued.

Live protocol facts:

- Create a table: `[71]`; the server answers with 73/89 for the new table K and makes us its operator.
- Make it private: `[82, K, 2]` with `s: ["ttype"]`; echo `{"i":[89,K,2],"s":["ttype"]}`, lobby status 2.
- Invite: `[95, K, 0]` with `s: [nick]`. A private table needs the invitation before the invitee can sit.
- Time control: the table settings frame 89 lists `["op:<nick>","ttype","gtype","tm","tg","ud","tch"]` with numeric values in `i[2:]` in the same order (e.g. `[89,102,0,2,1,2,5,0,1]` for "5m+2s"): `tg` = base MINUTES, `tm` = INCREMENT seconds. The client's selects send `V(a,key,value) = send([82,K,value],[key])`, so the bot sends `{"i":[82,K,<minutes>],"s":["tg"]}` and `{"i":[82,K,<seconds>],"s":["tm"]}`. **Unconfirmed live**: as operator of an empty private table, the variants tried (value as string or int, tg 10/7, tm 3) got no echo (no 89, no 70 change). The bot accepts as confirmation an 89 carrying the requested `tg`/`tm`, or a 70/73 for K whose time control equals `--tc`.
- Start: the game begins only after both players send `[85, K]`.
- The first 90 of a game carries `5, <mask>` for the side to move.
- An open table can be taken by anyone in the lobby: make the table private in PlayOK's table settings before the game.
