# Human data acquisition: PlayOK, igGameCenter, playstrategy.org

Phase 6, Step 5. The brief (§5 Phase 6 and §8) requires asking Gonza before
writing anything that accesses third-party services, so **this document ends
in a question, not in a decision**. No automated access has been run or tried:
this only characterises what each route would allow and what it would demand.

Date: 2026-09-17. Method: each site's primary sources when accessible;
`robots.txt` as a technical signal, never as a legal norm.

**Declared limitation, which conditions what follows:** several igGameCenter
and PlayOK pages returned HTTP 403 to this investigation's automated reads.
Where that happened it says "not accessible" instead of reconstructing the
content from memory. "It does not say so" and "I could not read it" are
different answers and both appear below as they are.

## PlayOK (playok.com)

A Polish site, formerly Kurnik, with a Togyzkumalak section at
`https://www.playok.com/en/togyzkumalak/`.

1. **Official API or export?** None found. The front page lists "game records"
   among its features, but neither the game page nor the FAQ
   (`https://www.playok.com/en/faq.phtml`) documents how to export them or
   mentions an API. There is nothing equivalent to `database.lichess.org`.
2. **Terms on automated access?** No dedicated terms-of-service page was
   located; only a privacy policy (`https://www.playok.com/en/privacy.phtml`),
   which **does not mention** scraping, bots, automated access, reuse of games
   or model training. It neither allows nor forbids it: it does not address the
   subject.
   Indirect signal, and the most concrete one the site gives: its `robots.txt`
   includes `Disallow: /*/game.phtml`, `Disallow: /*/stat.phtml`,
   `Disallow: /*/tour.phtml` and `Disallow: /*/contacts.phtml`. That is, it
   explicitly asks crawlers not to visit the game pages. It is a guideline for
   indexing crawlers, not a legal prohibition of targeted programmatic access,
   but it points against.
3. **Game licence?** None declared. The only explicitly licensed material is
   unrelated (the games' rules, CC Attribution-NonCommercial, and the word
   games' dictionary).

## igGameCenter (iggamecenter.com)

Hosts Toguz Kumalak: `https://www.iggamecenter.com/kk/rules/toguzkumalak`.

1. **Official API or export?** There is a public "API Developer Guide", but its
   scope is limited to rankings, not games:
   `https://iggamecenter.com/en/info/api_top_list` ("get the TOP list of players
   sorted by their score, number of wins, and total number of played games"),
   plus a per-game variant documented for Reversi. There is no evidence of any
   endpoint that exports moves or complete games, nor of a bulk dump, nor of an
   equivalent guide for Toguz Kumalak.
2. **Terms of use?** **Not accessible**: attempts to read `/en/info/faq`,
   `/en/info/about` and `/en/info/rules` returned HTTP 403, and targeted
   searches returned no indexed terms page. No text is quoted because it could
   not be read. Its `robots.txt` was accessible and only blocks `/publish/` and
   `/work/`.
3. **Game licence?** It does not say, and it could not be checked against a
   legal document because of the above.

## playstrategy.org

The platform with the most basis for a decision, because it is an open *fork*
of Lichess and supports Togyzqumalaq natively
(`https://playstrategy.org/variant/togyzkumalak`, Mancala family alongside Oware
and Bestemshi).

1. **Official API or export?** Yes, documented at `https://playstrategy.org/api`,
   with an OpenAPI specification in the `Mind-Sports-Games/api` repository
   (a fork of Lichess's). Export endpoints confirmed in the specification:
   `GET /game/export/{gameId}`, `GET /api/games/user/{username}` (PGN or
   ndjson, with filters), `POST /games/export/_ids` (up to 300 IDs),
   `GET /api/games/variant/{variant}` (requires a private OAuth *scope*) and
   `GET /api/tournament/{id}/games`.

   **A nuance to verify before taking this as good:** the `perfType`
   enumeration listed by the public specification is entirely chess and chess
   variants, inherited literally from the *fork*, and **includes no mancala or
   togyzkumalak value**. It may simply be outdated community documentation
   against a backend that does support it, but it is **not confirmed either
   way**: the real endpoint would have to be tried or the backend's enum
   inspected. There is also no evidence of a bulk dump in the style of
   `database.lichess.org` for playstrategy itself.
2. **Terms of use?** Accessible at `https://playstrategy.org/terms-of-service`.
   What matters:
   - Bots are **allowed if labelled**: "This is also the case for
     playing User-developed engine accounts, which must clearly be marked
     'Bot'." It is a transparency rule, not a prohibition of automation.
   - It forbids imposing an unreasonable load on the infrastructure, without
     giving figures.
   - On content: "You retain your rights to any content you submit, post or
     create through the services including chess games", granting the platform
     a broad licence. **It does not say what licence a third party has to
     reuse those games.**
   - Exporting the notation of one's own games is an explicit user right.
   - **No clause was found forbidding scraping**, nor any mentioning model
     training.
3. **Game licence?** The **code** is under AGPL 3
   (`https://playstrategy.org/source`), which says nothing about the data. For
   the games, the ToS only describes the licence the user grants *to the
   platform*; it declares no open licence for third parties. A real difference
   from the original: Lichess does publish its dumps under an explicit CC0, and
   **playstrategy has not inherited (or at least does not advertise) that
   commitment**.

## Alternative corpora

**There is no public, downloadable corpus of human togyzkumalak / toguz korgool
games** (PGN, SGF or a proprietary format) in academic repositories,
federations or championship archives, despite targeted searching. What does
exist, and does not serve here:

- `gym-togyzkumalak` (`https://github.com/zhasulan/gym-togyzkumalak`): a Gym
  environment for reinforcement learning, that is a rules engine, not a
  dataset.
- UNESCO's archive of the game as Intangible Cultural Heritage: documentary
  material and video, not games.
- Toguz Korgool Federation (Bishkek, 1993) and biennial world championships
  since 2010: chronicles and news, with no downloadable games.

This matters for the decision: **there is no shortcut with a clear licence that
makes the discussion unnecessary**. Any human game of this game today goes
through one of the three platforms or through generating it oneself.

## Options for Gonza

The decision asked of you: **whether to authorise some mechanism for acquiring
human games for Phase 6, and with what scope**. No route has been tried or
implemented.

1. **playstrategy.org's official API.** It would allow exporting games as
   PGN/ndjson per user and, if the variant filter really works, per full
   variant, with the official mechanism and its own *throttling*: the route
   closest to "legitimate by design". It would require: (a) first confirming
   that the mancala filter works, because the public specification does not
   guarantee it; (b) accepting that the third-party reuse licence **is not
   declared**: using those games for training enters a grey area unless the
   maintainers are asked; (c) respecting the load limit.
2. **Play with an account labelled as a bot and keep one's own games.** It is
   the only unquestionably lawful route: the ToS explicitly allows labelled
   engine accounts and exporting one's own games, and the opponents accept the
   game knowing it is a bot. It would take calendar time, because it is playing
   game by game, and would give a much smaller volume than a historical
   archive. It has a useful side effect: it would double as an external anchor
   against humans, which brief §7.5 asks for.
3. **Ask directly** the playstrategy maintainers (`contact@playstrategy.org`) or
   the Toguz Korgool Federation. It is the only route that would resolve the
   licence ambiguity at its root, and the only one that could give championship
   games. It requires human contact, with no guarantee of an answer or of a
   deadline, and produces nothing until someone replies.

**No route over PlayOK or igGameCenter is recommended**: neither publishes an
export API or a data licence, their relevant terms are either inaccessible or
do not address the subject, and PlayOK's `robots.txt` explicitly asks that the
game pages not be visited.

**Coordinator's recommendation:** 3 and 2 in parallel: ask in writing (which
costs nothing and may unlock the best outcome) and, meanwhile, not depend on
it. 1 only after someone answers about the licence, because the project aims to
be published and a licence grey area in the training data is exactly the kind
of problem not worth inheriting.

While there is no answer, Phase 6's opening book (Step 4) is built only from
our own analysis and checked against the masters' knowledge already published
in the brief, and the phase closing says so.
