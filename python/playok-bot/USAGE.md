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

The bot enters the game client in its own tab: it sets the cookies of the
site's START button (`kbexp=0`, `kbeta=tg`) and calls the page's `gstart('tg', 0)`
with `window.name = 'tg'`, which reloads in place. Pressing START by hand opens
the client in a **new tab** (`window.open`) that the bot does not hook: it then
sees no frames at all (2026-10-18). Do not open PlayOK in another tab of that
window, and do not close the window while a game is on (the bot stops with it).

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

## Agreed opening: `--opening`

```
uv run python playok_bot.py --create --invite NICK --tc 5m+2s --games 3 --opening "6 9 5"
```

`--opening LINE` is a line agreed with the opponent: the moves of **both**
sides from the initial position, in order, separated by spaces or commas. A
move is a pit number 1-9 of the side to move (`"6 9 5"`) or two-digit notation
(`"65 98 55"`); both may be mixed. The line is checked with our rules at start
(an illegal move is a usage error, exit 2) and printed in canonical notation
(`agreed opening: 65 98 55`). In every game, while the moves played so far are
a prefix of the line, our next move of the line is sent without asking the
engine (through the same gates as an engine move: our rules, the server's
mask, one send per ply); the log says `ply N: agreed opening move M`. Once the
line is exhausted, or either side leaves it, the engine plays. Since colours
alternate between games, the same line serves both colours: as White the bot
plays its odd moves, as Black its even ones. With `--dry-run`/`--spectate` the
agreed move is printed as what would be played. Strangers agreed to no line:
`--opening` is rejected with `--auto`, `--public` and `--join-waiting`.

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

**Foreign history on entering a table.** On entering a table PlayOK sends the history (`91`), the closing `90` and the archive id (`95`) of the *previous* game played there. A game is ours only if we were seated when we saw it begin (a `90` with a side to move and no moves) or when its history or first move arrived while seated; anything received before we sat is foreign: never counted (`--games`, `--auto` series), never written as `.tkn`, never played, and with no game-over side effects. The next game start discards it. Independently, no leave path (`--auto` leaving, `--wait-start`/`--host-wait` timeouts, the chat-refused stop) ever leaves a table while a game of ours is started and unfinished (an ALERT is printed instead).

A request for a move waits for the frames that complete the turn (the 91 history, the 90 clocks): at most 0.3 s, except for a game seen in progress with no history yet (clocks below the base time), where the 91 is waited for without limit. New requests are never started while frames are still queued.

Live protocol facts:

- Create a table: `[71]`; the server answers with 73/89 for the new table K and makes us its operator.
- Make it private: `[82, K, 2]` with `s: ["ttype"]`; echo `{"i":[89,K,2],"s":["ttype"]}`, lobby status 2.
- Invite: `[95, K, 0]` with `s: [nick]`. A private table needs the invitation before the invitee can sit.
- Time control: the table settings frame 89 lists `["op:<nick>","ttype","gtype","tm","tg","ud","tch"]` with numeric values in `i[2:]` in the same order (e.g. `[89,102,0,2,1,2,5,0,1]` for "5m+2s"): `tg` = base MINUTES, `tm` = INCREMENT seconds. The client's selects send `V(a,key,value) = send([82,K,value],[key])`, so the bot sends `{"i":[82,K,<minutes>],"s":["tg"]}` and `{"i":[82,K,<seconds>],"s":["tm"]}`. **Unconfirmed live**: as operator of an empty private table, the variants tried (value as string or int, tg 10/7, tm 3) got no echo (no 89, no 70 change). The bot accepts as confirmation an 89 carrying the requested `tg`/`tm`, or a 70/73 for K whose time control equals `--tc`.
- Start: the game begins only after both players send `[85, K]`.
- The first 90 of a game carries `5, <mask>` for the side to move.
- An open table can be taken by anyone in the lobby: make the table private in PlayOK's table settings before the game.

## Public play (strangers)

```
uv run python playok_bot.py --create --public --tc 10m+5s [--games N | --games 0] [--seat 0|1] [--announce "text"] [--disclosure-optional]
uv run python playok_bot.py --join-waiting [--disclosure-optional]
```

**Permission (2026-10-17):** PlayOK's owners, contacted by Gonza, allow this bot to play the public, guest accounts included; their users are used to bots, and a chat announcement should be attempted but is not required. That permission is only used through the explicit flag `--disclosure-optional`; the default stays strict.

`--create --public` creates the table with `[71]` but leaves it public (no `ttype` frame, no invitation), sets the time control as `--create` does (same confirmation, manual fallback and `--no-tc-wait`), and sits in `--seat`. When any opponent sits down the bot first says in the table chat that it is a program (`--announce` text or the default), and only presses start once that frame was accepted by the socket and 1.5 s passed with no "cannot use chat" answer. A new opponent sitting later, and every game, is announced again before its start press; an opponent who stands up before the game starts is simply waited out. Finished games are written as `.tkn` as usual and the table stays open for a rematch or a new opponent while games remain. `--games N` stops after N games; `--games 0` (public only) plays until Ctrl-C. `--public` needs `--create` and excludes `--invite`.

**Chat guard, default (strict)** (`--create --public` and `--join-waiting`): if PlayOK answers "cannot use chat", the bot never presses start, stands up (`[84, K, seat]`), leaves the table, prints an ALERT explaining that strangers cannot be told it is a program, and stops (no further tables; never in the middle of a game). Guests cannot chat, so `--guest` is rejected with both options. A newly registered account may also be blocked from chat for a while ("as a new user you cannot use chat yet").

**`--disclosure-optional`** (needs `--create --public` or `--join-waiting`): the announcement is still sent on each new opponent sitting, but if the chat is refused the bot logs one info line (`chat refused for this account; playing without disclosure, as PlayOK's owners allow`, no ALERT), stops asking the chat, presses start at once and keeps playing and joining tables. It is also what allows `--guest` with `--create --public` or `--join-waiting`.

### `--auto`: seek, host, repeat

```
uv run python playok_bot.py --auto [--tc 10m+5s] [--seek 60] [--host-wait 300] [--games N | --games 0] [--disclosure-optional] [--guest]
```

One cycle: (1) **seek**: look for an open table where one player waits and join it (`--join-waiting` logic: take the free seat, announce, press start; leave after `--wait-start` seconds without a game). If nothing suitable appears within `--seek` seconds (default 60), or every candidate was tried, (2) **host**: create a public table (`--create --public` logic; `--tc` sets the time control, otherwise PlayOK's default stays) and wait for an opponent. If nobody sits within `--host-wait` seconds (default 300; an opponent or a game in progress resets it), leave the table and go back to seeking. After each finished game the bot waits for the `.tkn` (up to 3 s), leaves the table, and the cycle restarts with a seek. `--games N` counts games over the whole session (0 = until Ctrl-C). The disclosure rules are those of public play: every new opponent is announced; the strict guard applies unless `--disclosure-optional`, and `--guest` is allowed only together with `--disclosure-optional`. `--auto` excludes `--create`, `--public`, `--join`, `--join-waiting`, `--spectate`, `--dry-run` and `--invite`.
