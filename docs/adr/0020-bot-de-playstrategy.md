# ADR 0020 — PlayStrategy bot

- **Status:** Accepted
- **Date:** 2026-09-19
- **Phase:** post-7 / exploitation

## Current status (2026-09-20)

D1-D6 stand as implemented; the account (`Priapo`) is live. Three
2026-09-19 addenda, all found during first real use: the event stream
closes on its own after ~0.7 s (not a long-lived stream), fixed with
exponential backoff capped at 10 s instead of fixed 1 s polling; every
outgoing challenge had been failing with HTTP 400 because
`clock.byoyomi`/`clock.periods`/`clock.delay` are mandatory even for a
plain Fischer clock; and the bot played and won its first live game
(300+2 casual, opponent resignation at half-move 55). That game also
surfaced the material behind `docs/plans/time-management.md`
(evaluation pinned from half-move 25 onward while the engine kept
spending 6-10 s per move).

## Context

Brief §7.5 plans for public games against humans as part of the
experimental methodology, and `docs/external-contenders.md` already
identified playstrategy.org as "the most automatable platform of all"
for this game, with irrelevant native AI strength (§"playstrategy.org —
infrastructure yes, strength no").

Verified today (2026-09-19), not just assumed: PlayStrategy's Bot API is
Lichess's with the players renamed `p1`/`p2` (the clocks are still called
`wtime`/`btime`/`winc`/`binc`); moves are `orig+dest` on `[a-i][1-2]`
squares, with row 2 reversed (P2's pit 1 is `i2`) and `dest` the pit
where the last stone lands, with the same arithmetic as
`rules.rs::sow_preview`; P1 is `tk-core`'s White. The rules of
PlayStrategy's `togyzkumalak` variant (Scala,
`Mind-Sports-Games/strategygames`, `togyzkumalak/variant/Variant.scala`)
are equivalent to the `kazakh` ruleset: sowing, pair capture, tuzdik (3
exact, not in pit 9, not symmetric, one per player, all 3 captured),
threshold 82; atsyrau is stated differently ("stones go to the player on
whose side they are") but is equivalent because the player with no
moves always has an empty row. Only real difference: `tk-core` cuts off
at 500 half-moves (`max_plies`) and PlayStrategy has no cap. Verified by
replaying two real Bot API games
(`python/playstrategy-bot/tests/data/PBykA9XB.json`, 44 moves, 20+10
against `PS-Greedy-Four-Move`; `BEjKEq8j.json`, 147 moves, 5+2 blitz
between humans): every move is legal and `tk-core` matches game end and
winner in both.

## Options

- **Fork `Mind-Sports-Games/playstrategy-bot`** (a fork of `lichess-bot`
  stalled since 2022). Discarded: tied to `python-chess`, knows nothing
  about togyzkumalak; adapting it would be more work than starting from
  scratch and would drag in dead code.
- **Rust binary with `reqwest`.** Discarded: a heavyweight TLS
  dependency that brief §8 requires justifying before adding, to wrap
  four HTTP endpoints with ndjson streaming — there is nothing here
  that calls for Rust's performance.
- **Copy `kazakh_rules.py` into the new project.** Discarded due to
  duplication: there's already a literal translation of `tk-core` for
  `Ruleset::kazakh()`, validated, in
  `python/alphazero-bridge/kazakh_rules.py`.

## Decision

- **D1 — Own Python bridge in `python/playstrategy-bot/`**, with
  `requests` and `uv`, reusing `kazakh_rules.py` from
  `python/alphazero-bridge/` via `sys.path` (`tkrules.py`) instead of
  copying it or depending on the full package (which would drag in
  `torch`).
- **D2 — One `tk-engine` process per game**, speaking TKP with the real
  clocks (`go wtime btime winc binc`), with a 500 ms network margin
  subtracted from the clock itself before sending it; time management is
  still handled by the engine (`clock_budget_trivial`), the bridge does
  not compute its own budget. Default `NetFile=az-p7-gen6.onnx` +
  `BookFile=kazakh-az-gen7-book-fixed.tkb`, the same versioned pieces
  `tk-play` uses.
- **D3 — Incoming challenge policy**: only the `togyzkumalak` variant,
  real clock ≥180 s, casual and rated accepted, other bots accepted, one
  game at a time (excess → `later`), rejection reasons using the keys
  the API understands (`variant`, `noBot`, `casual`, `rated`,
  `tooFast`).
- **D4 — Outgoing challenges are opt-in**
  (`--matchmaking`/`--challenge`), **casual by default**, one at a time,
  cancelled if nobody responds in 60 s, ≥300 s between challenges, never
  while a game is in progress. Permanent block on
  `noBot`/`onlyBot`/`variant`; 24 h cooldown on any other rejection and
  1 h after having played someone. Candidates: the explicit
  `--challenge` list, the HTML page of Togyzqumalaq's top 200
  (`/player/top/200/togyzkumalak`; the JSON route for the same data,
  `/api/player/top/...`, returns 404 on PlayStrategy) and the bot's own
  past opponents, all filtered through `/api/users/status`.
- **D5 — Every game is saved as TKN** in
  `python/playstrategy-bot/games/` (gitignored), with a free-form
  `Termination` (`timeout`, `resign`, `aborted`, …) when the ending
  isn't terminal for `tk-core`, checkable with `tk-tools tkn check`.
- **D6 — The OAuth token (`bot:play` scope) only via the environment
  variable `PLAYSTRATEGY_TOKEN`**, never in the repository; `.gitignore`
  covers `.env`, `games/` and `state.json`.

## Consequences

- PlayStrategy bots cannot use the lobby, seeks, pools or tournaments:
  only direct challenges, hence D3/D4. Humans gain or lose half the
  rating points when playing against a bot, so the bot's rating on
  PlayStrategy is an orientative external anchor against humans (brief
  §7.5), not an SPRT-measured strength ceiling like the rest of the
  project.
- As of this decision there is no third-party bot with a rating in
  Togyzqumalaq besides the official `PS-Greedy-*` ones and
  `PST-Greedy-Tom` (tournament filler, does not accept challenges); the
  most interesting automated matchup on this platform is, for now,
  against humans.
- The project's account is `Priapo`; converting to a BOT account is
  irreversible and requires zero games played beforehand, so the account
  cannot be reused to test the bridge by playing normal games first.
- The only known rules divergence from `tk-core` (the 500-half-move cap)
  is resolved by playing any legal move when the engine answers
  `bestmove none` while the game is still alive for PlayStrategy
  (`Game.choose`, `python/playstrategy-bot/bot.py`); it has not been
  observed in any real game so far.

## Addendum (2026-09-19): PlayStrategy's event stream closes on its own

First live verification of the `Priapo` account. What works was
confirmed: the token authenticates with `bot:play` permission, the
engine starts with `az-p7-gen6.onnx` and the book, and matchmaking
finds real opponents.

What wasn't expected: **`GET /api/stream/event` is not a long-lived
stream on PlayStrategy**. It responds `200` with
`Transfer-Encoding: chunked` and closes the connection with an empty
body in about 0.7 s. Checked with `curl` directly against the API,
outside the bot, to rule out this being our client's fault: it isn't.
`PsClient._stream` already handles keep-alive lines fine; nothing ever
arrives.

Consequence for decision D4: `Bot.run`'s loop reconnected at a fixed
rate of 1 s, which against a stream that dies on its own is about 86,000
requests a day. PlayStrategy's terms expressly prohibit placing an
unreasonable load on their infrastructure, so the fixed rate becomes
**exponential backoff while the stream comes back empty** (1, 2, 4,
8… seconds), reset to 1 s by any event received.

The cap is `IDLE_RECONNECT_CAP_S = 10` and no more, and the reason is
that the stream closing inverts where information comes from: an
incoming challenge is **only seen on reconnect**, not while listening. A
high cap would lower the load but would leave challenges unanswered
before they expire. Ten seconds is the chosen middle ground, with a
regression test in `python/playstrategy-bot/tests/test_bot.py`.

Still unresolved: why the stream closes. It could be PlayStrategy's
design, or an nginx `proxy_read_timeout` on their side. Their
maintainers haven't been asked. If the stream ever stays open, this
backoff doesn't get in the way: the first event resets it.

## Addendum (2026-09-19): outgoing challenges had never worked

Second bug found during the same verification, and the one that really
explained why the account had zero games: **every outgoing challenge
was failing with HTTP 400**. PlayStrategy runs *byoyomi* and *delay*
clocks, which Lichess doesn't have, and its endpoint requires
`clock.byoyomi`, `clock.periods` and `clock.delay` **even for a normal
Fischer clock**; omitting them does not fall back to a default.
`PsClient.challenge` was only sending `clock.limit` and
`clock.increment`.

It now sends `0`, `1` and `0` respectively (`periods` is 1 and not 0
because a clock always has at least one period), with a test that
pins the exact payload so nobody drops them again for looking
optional.

Everything else — authentication, engine startup, network, book and
opponent search — already worked before this fix.

## Addendum (2026-09-19): first live game, and won

After the two previous fixes, `Priapo` played **its first game against a
human and won**: `gwb76iHJ`, 300+2 casual, opponent resignation at
half-move 55. The opponent, `mbappe29`, was that day ranked **18th** on
PlayStrategy's togyzkumalak leaderboard, with an established rating of
1938 over 660 games.

It counts as proof that the whole chain works against a live opponent,
and does not count as a strength measurement: it's a casual game
against a single opponent. Details, the full game and the caveats are
in `experiments/playstrategy-games.md`; the validated record is in
`experiments/results/manual/playstrategy-gwb76iHJ.tkn`.

That game also produced the material for
`docs/plans/time-management.md`: the evaluation stayed pinned from
half-move 25 onward while the engine kept spending 6 to 10 s per move
in an already-decided position.

## Addendum (2026-10-07) — default net and book

The bot's default is now `NetFile=fb311c-gen10.safetensors` (the champion) and
**no `BookFile`**, replacing the `az-p7-gen6` + book default stated above. The
`az-gen7` book costs the current champion −292.9 [−339.3, −253.8] at
`movetime=100` (ADR 0018 addendum 2026-10-07, roadmap 1.12). `--book PATH` still
sets one. Record: `experiments/log/2026-10-07-roadmap-1.12-book-and-portrait.md`.

## Addendum (2026-10-09) — default net is `fb311c-gen20`

The bot's default net is now `NetFile=fb311c-gen20.safetensors`, the new
champion (+52.8 [+35.9, +70.0] over `fb311c-gen10` at `movetime=100`,
`experiments/log/2026-10-09-champion-fb311c-gen20.md`). The no-book default is
unchanged. No logic changed: `DEFAULT_NET` in `python/playstrategy-bot/bot.py`.

## Addendum (2026-10-10) — the bot plays the v1 engine

`python/playstrategy-bot` defaults to the v1 configuration: `NetFile` =
`fb311c-gen20`, `BookFile` = the champion's own book in `data/books/`
(`experiments/log/2026-10-10-book-fb311c-gen20.md`; `--book ''` turns it off),
and `TbPath` = `data/tablebases/kazakh` when that directory exists (`--tb ''`
turns it off; before this addendum the bot played without tablebases unless
`--opt TbPath=…` was given). It sets neither `Threads` nor `TreeMB`, so the
engine's hardware-adaptive defaults apply (ADR 0016 addendum 2026-10-09).
This supersedes the 2026-10-09 note that the bot plays without a book.

## Addendum (2026-10-13) — an unanswered challenge cools the user down

A two-hour rated window (2026-10-13, 5+2, `--mm-interval 300`) played no game:
of 22 challenges, 21 went to the same user, the only suitable one online, who
never answered. An unanswered challenge was cancelled after its timeout and the
same user was asked again five minutes later. Now a challenge left unanswered
until it is cancelled puts that user on the same 24 h cooldown as a decline
(`matchmaking.py`, persisted in `state.json`). Gonza, 2026-10-13: the bot stays
connected for several days, rated 5+2, with `--mm-interval 3600` (one challenge
an hour at most), launched by `experiments/batch/runs/bot-long/bot-long.sh`.
While it runs, a game can start at any moment, so no `movetime=`/`clock=`
measurement or bench is valid until it is stopped (stop it first, or check that
no game is in progress and none can start).
