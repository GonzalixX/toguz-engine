# qum-match

Match runner of `tk-engine` (over TKP, v1 + long net like `playok-bot`) against
the AI of 9qum.com through its public HTTP API (the site's owners gave us
permission to play). Pairs of games with colours swapped, resumable, but **not
opening-matched** (see below).

## What it measures

Our engine at a fixed `--movetime` (default 1000 ms) against 9qum's AI at the
level's own settings. Each pair is two games from the initial position, our
engine White then Black. The server only accepts, for the AI side, the `best`
of the `ai/think` just before (anything else is HTTP 403), so openings cannot
be imposed. Diversity comes from the AI's own randomisation (`mix`/`drop` of
its level) and its opening book (`from_book` is recorded per think); the
summary reports `distinct_games` (unique move sequences per colour) and warns
if games repeat.

The AI side is driven by us as 9qum's web client does: `POST /ai/think` with
only `{"game_id"}` (the server uses the level's sims), then `POST /game/move`
with the returned `best`. `game/new` carries the Bearer token; `game/move` and
`ai/think` do not. The result is decided by **our** rules and referee
(threefold repetition draw unless `--no-repetition-draw`, which also turns off
the engine's `RepetitionDraw`; 500-ply cap). The server's own verdict is stored
as `server_result`; it counts as a disagreement when it differs, or when our
rules end the game by threshold/atsyrau/board-empty and the server has not.

Every server move is replayed with our rules (notation, pits, kazans, tuzdiks,
side to move, legal moves). A mismatch is systematic and would bias the
result if skipped, so the run **stops** with a full diagnostic (exit code 1)
and journals nothing for that pair. VOID remains only for a transient engine
failure with the engine still alive (the game is excluded, its pair is left out
of the statistics).

## Auth, levels, prices

- Default: a guest account (`POST /guest`), cached in
  `data/ext/9qum/session.json` (gitignored). A 401 with the cached token
  deletes the file.
- `QUM_TOKEN` (or `--token-env NAME`): if that env var is set, it is used
  instead; needed for paid levels (Gonza's account).
- Levels (`GET /ai/levels`): `iii` 40 sims, `ii` 60, `i` 90 (free); `kms` 160,
  `ms` 320, `msmk` 640, `zms` 1280 (paid, coins per game). The level is printed
  at start.
- The game is never archived or rated.
- Requests are throttled (`--min-gap`, 0.5 s). HTTP 429 is retried (honouring
  `Retry-After`, else 4 s + 2 s per attempt). Network errors and 5xx are
  retried only for GETs: `game/new`, `game/move` and `ai/think` change server
  state, so they raise instead.
- Any API failure, a dead engine or a mismatch ends the run without journaling
  the pair in progress; rerun the same command to resume.

## Commands

```
cd python/qum-match && uv sync
# one game, every step printed, nothing journaled
uv run python qum_match.py --name pilot --dry-run --movetime 200
# pilot: stops after the pair in which 2 games have been played
uv run python qum_match.py --name i-1000 --level i --pairs 20 --games-limit 2
# the match (re-run the identical command to resume)
uv run python qum_match.py --name i-1000 --level i --pairs 20 --movetime 1000
```

Engine resources are pinned (`--threads 1 --tree-mb 1024`, 0 = engine auto);
the net, long net, book and tablebase options default to the repo's `data/`.

## Outputs (`data/games/9qum/<name>/`)

- `requests.jsonl`: every request/response with timestamps; `token`,
  `access_token` and `Authorization` are redacted.
- `journal.jsonl`: header with all parameters (including SHA-256 of the engine
  binary and of the net, long net and book files, and the tablebase path), then
  one line per finished pair. A truncated last line is ignored.
- `games.tkn`: all non-void games, rebuilt from the journal each run (check
  with `tk-tools tkn check`). Event is
  `9qum AI <level> (<sims> sims, mix <m>, drop <d>, net <v>)`; extra headers
  `QumGame`, `QumBookMoves`, `Site`; the date is the game's own.
- `summary.json` and the printed table:
  - W-D-L for us, VOID count, server disagreements, `distinct_games`.
  - **Headline**: Wilson 95 % interval of the game score over the games of
    complete pairs, converted to Elo bounds.
  - **Secondary**: the pentanomial estimate over the same pairs (tk-arena's
    formula); undefined when the pair score is exactly 0 or 1.

## Resume

Re-running the same command skips journaled pairs. Any different parameter
(pairs, level, movetime, repetition, engine options, binary or file hashes) is
refused. Pairs with a VOID game are skipped too unless `--retry-void`.

## Tests

`uv run pytest -q`: fake transport and engine, no network.
