# External contenders: what this engine can be measured against

Brief §5 requires beating an external anchor at equal time, and §7.5 also
asks for a contrast against human players. The anchor in use since Phase 2
(`third_party/alpha_zero_toguz_Qumalaq`, via `python/alphazero-bridge/`) has
run out of discriminating power: in the Phase 5 champion-network duel it
lost **46 of 48 games**
(`experiments/log/2026-09-17-champion-network-duel-whole-panel.md`
§"External engine `alpha_zero_toguz_Qumalaq`"). This document inventories what else exists in
the world today and which of it is usable for measurement. Investigated on
2026-09-18, in Spanish, English, Russian, Kazakh and Kyrgyz.

**This document proposes no decision and touches no code.** It's the
material on which Gonza decides whether it's worth building a new anchor,
and which one. Same criterion as
`experiments/results/manual/human-data-acquisition.md`: "the source
doesn't say" and "I couldn't read it" are different answers, and both show
up below exactly as they are.

## Summary

1. ~~No open-source rival stronger than the current anchor exists.~~
   **Qualified on 2026-09-19: no longer entirely true.** An open-source
   candidate appeared with demonstrated strength against a third party
   (Zhussupova 2026), though it's unknown whether it publishes trained
   weights or is automatable today. It remains true that, across GitHub,
   academic literature and generic engines, nothing with trained weights
   and demonstrable strength existed before this date. See section 8.1.
2. **Fairy-Stockfish still doesn't implement the game, now with double
   verification.** Neither the official upstream nor the Mind Sports Games
   fork. The Phase 2 decision (ADR 0013) is reinforced, not overturned.
3. **The AIs that have demonstrated strength against strong humans are
   closed and inaccessible.** None publishes Elo, games, a binary or an
   API. There's nothing to automate an SPRT against.
4. **All objective evidence of state-of-the-art strength fits in two
   scorelines**: 6 points in a 2014-or-2015 program championship, and a
   2:0 against two international masters in August 2025. Nothing else is
   measured; the rest is general-audience press.
5. **Absent a source that contradicts it, `tk-tablebase` is the only
   documented endgame tablebase that exists for this game family.**
6. **Update 2026-09-19: there's now a verified win against a strong
   external rival, but manual, not automatable.** The engine won a
   complete game against the top-level bot of the commercial app
   TogyzQumalaq Pro. It doesn't replace an SPRT-capable anchor: it's a
   single loose game, with no Elo or interval. See section 8.2.
7. **Update 2026-10-13 (section 9), which supersedes points 3-5 where they
   differ.** The world championship of programs kept being played at the
   Czech Open: results exist for 2015-2019 and 2023 (Kazakhstan won 2015,
   2017, 2019 and 2023; Czech programs 2016 and 2018), the category was in
   the 2024 programme, and 2025-2026 are unknown. Two strong rivals exist
   that the earlier inventory missed: the AlphaZero of 9qum.com (July 2026,
   publicly playable, ladder of claimed ratings up to ~2700+) and the open
   engine 9Qumalaqv2 (alpha-beta + NNUE + a small tablebase + AlphaZero).
   Neither has been played yet. Contacts and drafts:
   `docs/external-contacts.md`.

## 1. What's automatable today

| Candidate | Automation path | Strength | What it's good for |
| --- | --- | --- | --- |
| `alpha_zero_toguz_Qumalaq` | TKP bridge already written | exhausted (2/48) | historical anchor, no longer discriminates |
| Ludii | headless Java API | unmeasured, presumably low | floor of "general AI without domain knowledge" + third rules source |
| playstrategy.org | HTTP Bot API (OAuth), own bridge (`python/playstrategy-bot/`, ADR 0020) | official bots are weak, 1114-1839 internal Elo | games against humans, not a strength ceiling |
| 9qum.com AI (section 9.2) | public web app and API; a bot account is the likely route, terms unchecked | claimed ratings 2000-2700+ (simulation counts, not measured Elo); the strongest playable rival | candidate external anchor, to be piloted |
| 9Qumalaqv2 (section 9.3) | open repository (Rust engine with a `serve` mode); TKP adapter written (`python/tkp-9qumalaqv2`) | measured only by its authors against 9qum | open engine to match, if the authors agree |
| Pardubice program championship (section 9.1) | physical board, a person replays the moves, 30 s per move | the title-holders: Shambayev (KAZ), Noga (CZE) | the only tournament of programs; needs a registration |

### Ludii — the second anchor with the best cost/value ratio

Ludii (Digital Ludeme Project) **does have the game**, contrary to what an
initial search suggested:
`https://ludii.games/details.php?keyword=Toguz+Kumalak` describes the
2x9 board with two kazans, parity capture and the one-tuzdyk-per-game
rule, and offers the `Toguz Kumalak.lud` file. Verified first-hand while
writing this document.

It ships generic open-source agents with published papers: MCTS/UCT
(with a PUCT variant) and alpha-beta with iterative deepening, runnable
from its headless Java API (`https://github.com/Ludeme/LudiiAI`,
`https://arxiv.org/pdf/1907.00246`), and it has its own annual competition
(`https://github.com/Ludeme/LudiiAICompetition`).

It's not expected to win: these are agents with no domain knowledge or
trained network. Its value is elsewhere, and twofold — an **honest floor
of "general AI, unspecialized"**, which lets us quantify how much this
project's specialization is worth, and a **fourth independent rules
implementation** to cross-check rules. Cost: a bridge similar to
`alphazero-bridge`'s.

No published strength measurement exists for Ludii's agent playing this
specific game.

### playstrategy.org — infrastructure yes, strength no

Open-source fork of Lichess (AGPL) by Mind Sports Games, with
Togyzqumalaq as a native variant of the Mancala family. It's **the most
automatable platform of all** — documented Bot API
(`https://playstrategy.org/api`) and a Python bridge
`Mind-Sports-Games/playstrategy-bot`, a fork of `lichess-bot` — and its
terms explicitly allow engine accounts labeled "Bot."

But its AI is deliberately weak. The only bot that accepts togyzkumalak
is **`PS-Greedy-Four-Move`**, a four-ply greedy heuristic
(`https://playstrategy.org/player/bots`). The "Stockfish levels 1-8" on
the same list are chess-only. A forum thread of theirs says the average
player doesn't beat it at Togyzqumalaq, which says more about how strong
greedy capture is in mancala against amateurs than about its level
against a real engine.

Unverified: whether the `/api/bot/*` endpoints actually accept the
`togyzkumalak` variant parameter (the full API YAML couldn't be read).
The bridge's `strategies.py` only ships trivial example strategies
(`RandomMove`, `Alphabetical`, `FirstMove`): the intelligence is
supplied by whoever plugs in their own engine.

Real usefulness for this project: a channel for public games against
humans (brief §7.5) and a third rules source — its rules implementation
is hand-written in Scala in `Mind-Sports-Games/strategygames`.

### Addendum (2026-09-19) — verified in production, own bridge written

What was marked "unverified" above no longer is: the Bot API does accept
the `togyzkumalak` variant (checked with real Bot API games, not just
spec reading) and its rules are equivalent to the `kazakh` ruleset except
for `tk-core`'s 500-half-move cap, which PlayStrategy doesn't have. Full
detail, with the two reference games used to verify it, in
`docs/adr/0020-bot-de-playstrategy.md`.

Bots available in Togyzqumalaq and their rating as of this note:

| Bot | Rating | Accepts challenges |
| --- | --- | --- |
| `PS-Greedy-Two-Move` | 1839 | yes |
| `PS-Greedy-Four-Move` | 1704 | yes |
| `PS-Greedy-One-Move` | 1114 | yes |
| `PST-Greedy-Tom` | 1606 | no (tournament filler) |

Human activity measured on 2026-09-19: more than 200 rated players,
~100 active per month, 10-15 games/day, almost all rated 5+2 blitz, the
historical top (>2000) inactive for months, and one strong player active
daily, `mbappe29` (~1936).

Own bridge built in `python/playstrategy-bot/` (ADR 0020): accepts
incoming challenges with `tk-engine` as the engine, and optionally
challenges connected humans when idle. Project's BOT account: `Priapo`.

## 2. Fairy-Stockfish: doubly ruled out

- **Official upstream**: the full `master` `variants.ini` was read
  (`https://raw.githubusercontent.com/fairy-stockfish/Fairy-Stockfish/master/src/variants.ini`).
  No `togyzkumalak`, `toguz`, `korgool`, `qumalaq` or `mancala` string.
- **Mind Sports Games fork**: `Fairy-Stockfish-Lib` (and its Rust and
  Java bindings) only exposes the Fairy-Stockfish API to other
  languages. Its `src/` contains `fairystockfish.cpp`,
  `fairystockfish.h` and `tabulate.hpp`; it adds no `variants.ini` of
  its own nor mancala. PlayStrategy's Togyzqumalaq rules **do not go
  through Fairy-Stockfish**: they live in the Scala rules engine
  `strategygames`.

The hypothesis that some fork did implement it was expressly
investigated. It's ruled out. ADR 0013's conclusion stands.

## 3. What has demonstrated strength but isn't measurable

(Section 9, 2026-10-13, updates this one: 3.1's dates and the later
editions, and that Master Pro's author now has a contact.)

### 3.1 The world program championship (Pardubice)

It exists, and it's the only documented tournament of *programs* for
this game.

- **III World Championship in togyzkumalak computer programs**,
  Pardubice, organized by the World Federation and the Czech federation.
  The Kazakh team from Pavlodar — **Yernar Shambayev, Diana Kenina and
  Serik Aktayev** — won with **6 points**; second a Kyrgyz program,
  third a Czech one (`https://azh.kz/en/news/view/6748`,
  `https://forbes.kz/news/newsid_92105`).
- **Unresolved date discrepancy.** The two press sources, both published
  2015-07-20, place the tournament on **17-19 July 2015**. The Russian
  Wikipedia places the computer-program category at the **2014** event,
  with the same country podium. There's no third primary source to
  decide. Recorded as a datum with one year of uncertainty.
- **No edition IV, V or VI was found** despite targeted searches from
  2016 to 2023. The *human* championship series does continue (the VII
  was in Ankara, 9-16 November 2024), and Pardubice's Mancala Games
  Festival is still alive every year inside the Czech Open (the 16th in
  2025; the 2026 one is scheduled for 16 July-2 August, with a Mancala
  category). But **no recent source mentions the program category**, and
  the Czech Open results pages couldn't be read (the PDFs return 404 and
  `old.czechopen.net` has a broken TLS certificate). Whether the category
  still exists can neither be confirmed nor ruled out.
- **Tournament rules: no evidence.** No source publishes time control,
  number of games, nor which variant was played.
- **Contact if anyone wanted to ask**: AVE CHESS z.s., the Czech Open
  organizer — `office@avechess.cz`
  (`https://www.czechopen.net/en/mancala/`).

### 3.2 Toguz Kumalak Master / Master Pro — the champion program, closed

**Decided (2026-09-18): this is what we're measuring against**, by hand,
with Gonza acting as the transport layer between `tk-play` and the app.
Protocol, prior rules verification and results in
`experiments/results/manual/master-pro-protocol.md`.

The winning author remains commercially active. He publishes under
`com.yernar.*` on Google Play: `mastertk` and `master2` (Toguz Kumalak
Master and Master Pro, with beginner→expert levels, position analysis,
opening book and game database), `opentk` (openings), `togfind2`
(tactics puzzles), `ratings`, `toguzpod` and **`bestemsh`, an app to play
Bestemshi against the computer** — a curiosity directly related to Phase
3, though closed and therefore useless for cross-checking numbers.

What is **not** available:

- **No description of the algorithm**, anywhere. The author's two public
  repos (`yernarsha/togyz_js`, `yernarsha/togyz_py`) are rules engines
  only: `togyz.js` was read raw and contains no minimax, alpha-beta,
  negamax nor evaluation function, only `init_board()`, `make_move()`
  and `check_position()`. The tournament AI is proprietary.
- **No iOS version** with any evidence (Android only).
- **No official-source APK**: the ones in circulation are third-party
  mirrors.
- **No reliable download data**: Google Play blocked automated reading
  and aggregators give contradictory figures (50,000+ installs, and
  ratings of 2.0 / 3.0 / 4.0 depending on the site). None is taken at
  face value; the listing needs opening by hand.
- **No contact**: the author's personal website (`steveking.ru`) doesn't
  resolve.

### 3.3 Abylai Nurske's AI — the best result against humans that exists

**This is the strongest datum in the whole inventory**, and still a
fragile one.

- **Astana, 7-8 August 2025**, Academy of Physical Culture and Sport,
  for Abai's 180th anniversary. World champions **Asylkhan Kozhanasip**
  and **Ayana Isahan**, both International Masters of Sport, lost **2:0**
  against the AI, one classical game each. Reported by three independent
  outlets (`https://rus.azattyq-ruhy.kz/news/91325-...`,
  `https://informburo.kz/kaz/newskaz/togyzqumalaqtan-...`). The World
  Federation's president, Alihan Baimenov, compared it to Kasparov in
  1997.
- **It's two games.** No published time control, no notation, no Elo,
  no architecture beyond "learns the rules and responds dynamically."
- **Kyzylorda, 5-6 March 2026**, "Champion" international tournament.
  The article announcing it (`https://astanatimes.com/2026/03/...`) is
  **prior to the event**: it describes the AI as "equivalent to
  international master of sports" but gives no results. No later
  coverage with the actual score was found.
- **20 March 2026** (`https://24.kz/kz/.../759741-...`): state coach
  Daulet Abdikarimov claims that "to this day, the AI has not been
  defeated by any human player." The article adds that the system runs
  **on PC**, no app, with plans to bring it to mobile, and that the
  invention was "protected by the Ministry of Artificial Intelligence
  and Digital Development" (a real ministry, created 18-9-2025) — which
  looks like intellectual-property registration, not a technical audit.
- **No public name, no website, no app, no repository, no verified
  contact.** There is no way to play against this system nor to
  replicate the experiment.

### 3.4 The other three Kazakh 2026 initiatives

All three deflate on reading the original source, and none is
measurable:

- **Almaty app** (Nurlykhan Kalzhanov, `almaty.tv`, 11-2-2026). The
  headline says "grandmaster level"; the body says it was tested by
  **Ayazhan Isabayeva, an 8th-grade student, candidate master of
  sport** — junior level, well below international master. One month of
  development, internally inconsistent figures (between "10,000 games"
  and "tens of thousands of algorithms"), and the developers themselves
  propose "robot vs. robot competitions" as future work: **not even they
  have a strength measurement**. No app name, no listing on any store.
- **kumalak.pro** (Alihan Zhumashev, Nazarbayev Intellectual School
  Astana-Nura, `tv7.kz`): a school project. **The domain doesn't
  resolve** as of 2026-09-18.
- **"Digital platform"** presented by Akim Tursyn, president of the
  Republican Federation (`astanatv.kz`, 10-2-2026), with no platform
  name or developer name. Same date and city as the Almaty app:
  probably the same event covered by two outlets, unconfirmed.

## 4. Ruled out with evidence of absence

- **Board Game Arena**: has Kalah and Bao la Kiswahili, **not**
  togyzkumalak.
- **PlayOK** (`playok.com/en/togyzkumalak/`): human vs. human only; no
  computer mode found for this variant.
- **gym-togyzkumalak** (`zhasulan/gym-togyzkumalak`, MIT): a Gym
  environment, i.e. a rules engine for third parties to train against.
  **Ships no trained agent or weights.** Side interest: its
  128-dimension state encoding, inspired by TD-Gammon, is an alternative
  to contrast against our own 237 values (`docs/nnue-encoding.md`).
- **Hobby repos with greedy AI**: `Naharul98/Toguz-Korgol`,
  `danilo-archive/toguz-korgol-java`. Zero value as a rival.
- **Nazarbayev University undergraduate thesis (2024)**, "Creation of a
  Mobile App: Kazakh National Game - Togyz Qumalaq": mentions
  reinforcement learning and three difficulty levels, no algorithm, no
  Elo, no code.
- **App Store `id=1397053103`** ("ToguzKorgool"):
  `itunes.apple.com/lookup` returns `resultCount: 0`. The app no longer
  exists.
- **Zillions of Games**: no ZRF for this game was found. Absence of
  evidence, not evidence of absence.

## 5. Is the game solved?

There's no evidence of any published retrograde-analysis or
endgame-tablebase work for togyzkumalak / toguz korgool outside this
project. Searches for "retrograde analysis" + togyzkumalak only return
general literature on the technique applied to other games. **Absent a
source that contradicts it, `crates/tk-tablebase` (Bestemshi solved,
Phase 3) is the only documented endgame tablebase for this game family.**

## 6. Practical warning: four apps with the same name

There are at least four apps with near-identical names, presumably with
very different strengths: "TogyzQumalaq Pro" (Temir Dyussebayev,
`com.prodeploy.togyzqumalaq`), "ToqyzQumalaq" (Zhanat Nurbekova,
`com.enu.TogyzQumalaq`), "TogyzQumalaq Online" (Talgat Sabyrov, iOS
`id6444885752`) and the one from `togyzkumalak.kz`. Identifying any of
them requires **the developer name** from its listing, not the title.

## 7. What couldn't be verified

- **igGameCenter** (`iggamecenter.com`): a consistent 403 on every
  attempt, across every path and language. A search snippet mentions an
  "igBot" and a room filter with "all games playable against igBot," but
  **whether togyzkumalak is on that list, and at what strength, could not
  be confirmed**. Requires opening it by hand in a browser.
- **KazNU paper** on selfplay for togyzkumalak, in the *Journal of
  Problems in Computer Science and Information Technologies*
  (`https://jpcsit.kaznu.kz/index.php/kaznu/article/download/230/82`):
  the indexed abstract cites AlphaZero and claims "competitive level,"
  but the PDF couldn't be opened. **Title, authors, year and any
  strength figure remain unverified.**
- **Czech Open / Mancala Games Festival results** for 2024-2026: 404 PDFs
  and a broken TLS certificate on the old site.
- **Google Play listings** of the champion's apps: automated reading
  blocked.
- **The actual result of the Kyzylorda tournament** of 6 March 2026.

## 8. Update 2026-09-19

The body of this document is the 2026-09-18 snapshot. Two findings from
the following day leave it outdated on two specific points of the
summary (fixed above, sections 1 and 6). This section doesn't rewrite
the above, it complements it, the same way an ADR addendum does.

### 8.1 An open-source rival with demonstrated strength: Zhussupova (2026)

On 2026-09-19 a candidate was found and verified that partly contradicts
point 1 of the original summary.

- **Citation**: Dinara Zhussupova (2026), "Applying Self-Play
  Reinforcement Learning to Kazakh National Board Games: A Case Study on
  Togyzkumalak," *Journal of Problems in Computer Science and
  Information Technologies*, vol. 4, no. 2, pp. 3-13. DOI
  `https://doi.org/10.26577/jpcsit4220261`. Listing:
  `https://jpcsit.kaznu.kz/index.php/kaznu/article/view/198`. Author
  from the Institute of Mathematics and Mathematical Modeling, Astana.
- **Open source**: `https://github.com/zhus-dika/togyz-qumalaq-agent`.
- **Architecture**: AlphaZero on top of the `suragnair/alpha-zero-general`
  library; convolutional network with 30 residual blocks and 256
  channels, **41,100,362 trainable parameters**, `numMCTSSims = 300`, a
  200,000-example replay buffer, a 40-game promotion arena with a ≥60%
  threshold. **172 hours** of training on a GeForce RTX 4060 Max-Q/Mobile.
- **Demonstrated strength**, verbatim quote from the PDF (section 6.2):
  "The MCTS agent consistently defeated levels 1–3 (as Bastaushy), while
  level 4 remains an open challenge. For context, the best DQN baseline
  reliably beats only levels 1–2, reflecting the limits of a flat MLP
  without spatial inductive bias."

What **couldn't** be checked, with the same frankness as the rest of
this document:

- **Whether the repository publishes usable trained weights**, or only
  the training code. **Resolved 2026-10-10: no weights, see the update
  below.** Without weights, it isn't automatable as an anchor even if the
  code is complete.
- **Whether it has, or can be given, a TKP-like interface** to plug into
  `tk-arena-cli`. Not investigated.
- **Exactly what it measured against.** The article doesn't identify the
  app: it says "The Togyz Qumalaq mobile app" and nothing else. It also
  gives no difficulty levels of its own, only that third-party app's.
- **They only tested playing first** ("as Bastaushy" is the role of
  whoever opens the game, not a difficulty level).
- **Its strength claim carries no figure at all**: no number of games
  played against each level, no win rate, no time control.

**Evaluation as an anchor candidate, under the same criteria as section
1 of this document** (automatable? measurable strength? what would it
be good for?): it's the **first open-source rival with demonstrated
strength against a third party** to appear in this entire inventory —
comfortably ahead of Ludii (no measured strength) and
`alpha_zero_toguz_Qumalaq` (exhausted, 2/48). But as long as it's unknown
whether it publishes weights and how to talk to it, **it isn't
automatable today** and doesn't enter section 1's table. If it were
confirmed to publish weights, the remaining work would follow exactly
the same pattern as Ludii: write a bridge to `tk-arena-cli` (or adapt
theirs, if `alpha-zero-general` already exposes something reusable) and
measure by SPRT before claiming anything about its real strength.

**Update 2026-10-10.**
- **No weights.** The repository publishes code, notebooks and images, but no trained model and no release (checked 2026-10-10). It is not automatable, and a direct match would mean retraining it (172 GPU hours by their account). It stays out of section 1's table.
- **The application.** We now assume that their "Togyz Qumalaq mobile app" is TogyzQumalaq Pro (section 8.2). Gonza surveyed the Togyz Qumalaq applications in both stores, and that is the only one whose built-in opponent has four difficulty levels, which matches their "level 4". It remains an assumption: their text never names the application, and their repository's README links three implementations (igGameCenter, PlayOK and the Android package `kz.enu` of the Eurasian National University), none of them TogyzQumalaq Pro; `kz.enu` is itself a mobile application and so a rival candidate. Checking whether `kz.enu` has four difficulty levels would settle it most cheaply.
- **The comparison.** Under that assumption, our `az-gen7` beat the level their network reports as unbeaten. That is an indirect, conditional comparison resting on one game; the paper states it as an anecdote, discloses the `kz.enu` alternative, and keeps it out of the abstract (`docs/paper/draft.md` §7.6, after review 2).

### 8.2 New external anchor: won, but not automatable

Phase 6 closed its manual external-anchor criterion **unmet**
(`experiments/results/manual/2026-09-18_external-anchor-toguz-arena.md`).
On 2026-09-18, playing autonomously with the `az-gen7` network and the
versioned book, the engine won a complete game against the top-level bot
of the commercial app **TogyzQumalaq Pro** (`com.togyzqumalaq.mobile`,
publisher Temir Dyussebayev, also on iOS). Full notation and detail in
`experiments/results/manual/2026-09-18_win-vs-togyzqumalaq-pro.md`.

Assessed from both sides, same as the rest of this document's
candidates:

- **For**: it's a genuinely strong rival — stronger, as far as it can be
  judged, than the ceiling of section 8.1's academic work, which doesn't
  get past its level 3 — and it's available to anyone for a few euros,
  with no need to contact anyone or obtain special access.
- **Against**: **it isn't automatable**. Every game requires a person to
  transcribe moves one by one between the app and the engine, so no
  SPRT of hundreds of pairs can be built on this. It's good for
  verifiable one-off games — exactly the same kind of evidence as
  Abylai Nurske's AI's 2:0 in section 3.3, or section 8.1's candidate
  before someone measures its strength with figures — not for
  estimating Elo with a confidence interval.

This doesn't change section 1's table (which remains the list of what's
automatable), but it does change the document's overall balance: as of
2026-09-19, the project already has at least one verified win against a
non-trivial commercial external rival, something that didn't exist when
the body of this document was written the day before.

## 9. Update 2026-10-13: the program championship continued, and two strong rivals exist

Searched on 2026-10-13 (Czech, Russian, Kazakh, Kyrgyz, Polish, French,
English; festival archives, store listings, GitHub). It qualifies summary
points 1, 3, 4 and 5 and sections 3.1 and 3.2. Who to write to, with the
addresses and the outreach drafts: `docs/external-contacts.md`.

### 9.1 World championship of programs (Czech Open, Pardubice)

The Czech mancala federation (`mankala.cz`) states that it has run a world
championship of togyzkumalak *programs* in 2013-2019 and 2023. Results
read from the festival's history pages (`old.czechopen.net/en/history-of-festival/year-YYYY/`,
broken TLS certificate, read with `curl -k`) and the 2023 results sheet
(Google Sheets linked from the 2023 page, tab "Toguz počítače"):

| Year | Entries | Standings |
| --- | --- | --- |
| 2015 | 4 | 1 Kazakhstan (6), 2 Kyrgyzstan (4), 3 Czech Rep. 1 (2), 4 Czech Rep. 2 (0) |
| 2016 | 4 | 1 Czech Rep. 1, 2 Kyrgyzstan, 3 Czech Rep. 2, 4 Kazakhstan |
| 2017 | 3 | 1 KAZ, 2 CZE, 3 FRA |
| 2018 | 4 | 1 Pavel Noga (CZE), 2 Yernar Shambayev (KAZ), 3 Hana Kotinová (CZE) |
| 2019 | 5 | 1 KAZ, 2 CZE, 3 POL, 4 CZE 2, 5 POL 2 |
| 2023 | 3 | 1 KAZ (author Yernar Shambayev, 2), 2 CZE 1 (Pavel Noga, 1), 3 CZE 2 (Hana Kotinová, 0) |
| 2024 | ? | in the programme (15 July, "Toguz pro počítače"); results not found |
| 2025-2026 | ? | not found |

The 2015 row resolves the 2014-or-2015 doubt of section 3.1: it is 2015.
2024 format: round robin, 30 s per move counted from the moment the
opponent's move is entered, a program or a phone app, each move replayed
on a physical board, any number of programs per country. In 2019 Pavel
Noga received a cup for a program that in 2018 beat the new Kazakh phone
app (`mankala.cz/reportaze/tur19.php`). The authors of the Kyrgyz, French
and Polish entries are unknown; the 2015-2019 result archives
(`old.czechopen.net/en/history-of-festival/uploads/history/results/vyslYYYY.zip`)
were not downloaded.

### 9.2 9qum.com: AlphaZero, publicly playable

Launched July 2026 by the World Togyzqumalaq Association; developers Eldar
Shaimagambet and Ademi Yesenshorayeva (elordainfo.kz, dalanews.kz,
2026-07-20/22). Its public endpoints report (read 2026-10-13): an
AlphaZero loop on a Hetzner AX102, net version 409, 272,537 self-play and
350,086 human games, last report 2026-08-12 marked stale. AI ladder
(`/api/ai/levels`), simulations mapped to *claimed* ratings, not measured
Elo: III 40 sims (2000), II 60 (2100), I 90 (2200), KMS 160 (2350), MS 320
(2500), MSMK 640 (2700), ZMS 1280 (top). It is the strongest rival with
external evidence (9.3) and the only strong one anyone can play against.
Automating games against it is technically possible (9.3 does it); its
terms of use were not checked.

### 9.3 9Qumalaqv2: an open engine close to this one

`github.com/nurkal022/9Qumalaqv2` (created 2026-02, active 2026-09):
rules in Rust, an alpha-beta engine with NNUE, endgame tablebase (board
stones ≤ ~4, one byte per position), Texel tuning and opening book, plus
an AlphaZero/Gumbel engine on ONNX; bots on PlayOK and 9qum.com; data and
weights in a private Hugging Face dataset. Its own measurement protocol
reports its engines scoring 8-31 % against 9qum's AI (at least partly
level I) depending on suite and window. Summary point 5 no longer holds:
it also has a (small) tablebase.

### 9.4 Other rivals

- **PlayOK account `mcts`**: togyzkumalak ranking 2508, 1098 games,
  registered 2024-02-12, last seen 2026-07-15; 9Qumalaqv2 calls it a rival
  at Elo ~2520. Owner unknown.
- **Abylai Nurske's AI** (3.3): informburo.kz describes him as a young
  backend developer; still no public name, site or contact. Shown at
  Almaty schools (2026-02) and Kyzylorda (2026-03).
- **PlayOK `pkk1316g`** (2026-10-18): a guest-style nick (three letters,
  four digits, `g`) that accepted private 5m+2s games against our bot
  (`python/playok-bot`, v1). Identity unconfirmed; Gonza's working
  hypothesis is Abylai Nurske's AI (roadmap §10 items 1 and 9). It plays like a
  program: about 3.5 s per move from the first move to the last (median
  3.48-3.52 s; 0.2-1.4 s over its last 16 moves of one game), finishing
  with 211-270 s unused, and not deterministically
  (two different moves from one identical position). **Our v1 lost all
  three games played out** (73-89, 46-62 by resignation, 53-83), each
  decided while our engine thought 2.5-3.5 times longer per move;
  two further games it resigned at ply 3. Analysis:
  `experiments/log/2026-10-18-playok-pkk1316g.md`. It is the strongest
  opponent we have met.
- **Toguz Kumalak Master Pro** (3.2): the developer contact now exists
  (Google Play listing), `steveking.ru` is still down.
- **Apps with a built-in AI** (store listings): TogyzQumalaq Pro (Temir
  Dyussebayev, `com.togyzqumalaq.mobile`), TogyzQumalaq Online / Nine Pits
  (Talgat Sabyrov), Toguzkumalak Arena (Vladislav Baltasar, toguzkumalak.com),
  TogyzQumalaq (omrvamir, togyzqumalaq.kz), Mancala: Togyzqumalaq
  (boo1ean), Toguz Korgool – Strategy Game, Toguz Kumalak: Nine Stones
  (iOS, onlinemangala.com), ToqyzQumalaq (Zhanat Nurbekova, iOS).
- **GitHub engines**: `Artur21344/toguz_kumalak_ai` (PVS, alpha-beta, TT),
  `ansarzeinulla/9Q`, `davidsuragan/9qumalaqAI`,
  `san-fran-cesco/togyzkumalak-ai-game` (MCTS); academic: Nurtay et al.
  2025 (Karaganda, Q-learning/DQN vs minimax).

### 9.5 Future competitions

| When | What | Engines? |
| --- | --- | --- |
| Always | 9qum.com AI ladder and online tournaments; PlayOK; PlayStrategy (ADR 0020) | yes (bots; check each site's terms) |
| March 2027 (inferred, annual) | "Champion" international rating tournament, Kyzylorda; AI exhibition in 2026 | exhibition only |
| July 2027 (inferred: 2024 12-16 Jul, 2026 17-21 Jul) | Czech Open mancala festival, Pardubice; computer category if held | **yes**: the program championship |
| 9-15 Nov 2026 | World Youth Championship U-19, Amasya (Turkey) | no (humans) |

No 2027 date is announced yet; the Czech federation and AVE CHESS are the
ones to ask (`docs/external-contacts.md`).

### 9.6 Consequence for the paper

`docs/paper/draft.md` §2 says the strongest known program is not public
and that a weaker AlphaZero is the only third-party opponent; 9.2 and 9.3
are now related work it should cite, and 9.2 is a candidate external
anchor.

## 10. Integration notes (2026-10-13)

Operational details for playing the rivals of section 9 (Gonza, 2026-10-13/14:
play them before publication; `docs/roadmap.md` §10, "External opponents").
Everything here is unverified until the adapter pilots exist.

### 10.1 9Qumalaqv2 (first to integrate)

- **Result (2026-10-14):** champion 49-0-1 in 25 pairs at `movetime=1000` (registered 200, stopped at 25), game score 0.98, Wilson 95 % lower bound 0.895; `experiments/log/2026-10-14-ext-9qumalaqv2-match.md`.

- **Use it locally; never copy it into this repository** (no licence stated).
- Build: `cargo build --release -p togyzkumalaq-engine`. Weights and book are
  in its git. Tablebase: `egtb-gen 4 egtb.bin`.
- Run from its `engine/` directory (otherwise it does not load the weights)
  and set `ENGINE_THREADS`.
- `serve` protocol: wait for `ready`, then send
  `go time <ms> pos <pos> nobook`; the reply is `bestmove <0..8>`.
- Position string: `w0..w8/b0..b8/kw,kb/tw,tb/side`; initial position
  `9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9/0,0/-1,-1/0`.
- Movetime only, so it is measured under a clock. Always `nobook`: its book
  costs it 76 Elo in its own protocol.
- Rules differences: no move cap, no repetition rule; and **it ends the game
  as soon as any row is empty** (each side keeps its stones), while `tk-core`
  ends it when the side to move has no move. Our referee's rules decide. If a
  player empties their own row the engine answers `terminal` and we continue;
  games where the difference arises are counted separately.
- Protocol (paper 7.6.1, fixed 2026-10-14 before playing): commit `a5d3f35`,
  `serve` mode (the alpha-beta + NNUE engine of its `engine/` crate, not its
  AlphaZero code), `nobook`, endgame table from its own `egtb-gen 4 egtb.bin`
  (67.6 MB), run from `engine/`. Theirs `ENGINE_THREADS=1`, `TT_SIZE_MB=1024`;
  ours champion with tablebases, no book, `Threads 1`, `tree_mb 1024`. One
  pair at a time (arena `--threads 1`), machine idle with the PlayStrategy bot
  stopped. `--tc movetime=1000`; the adapter sends `go time 950`. A move over
  limit + grace is a forfeit, reported, for either side. 200 pairs on the
  first 200 lines of `kazakh-balanced-600`; a 10-pair pilot at 1,000 ms, not a
  decision. Our referee's rules decide (repetition and the 500-half-move cap
  apply to both); games ended by repetition, cap or a row-empty position are
  reported separately. When it answers `terminal` where our rules continue,
  the adapter plays the lowest-numbered legal pit, logs
  `info string external-terminal` and flags the game; in a blocked-pit
  (atsyrau) position it answers `bestmove none`. Analysis: primary = score
  under our rules (pentanomial Elo, H0 Elo = 0, two-sided 0.05, family Q5,
  m = 1); sensitivity 1 = games that reached a row-empty position stopped
  there and scored by their rule (from the legality replay); sensitivity 2 =
  excluding pairs containing such a game (selection caveat). Every game is
  replayed through `tk-core`.
- Task: a Python TKP-to-`serve` adapter under `python/`, usable as
  `tkp:cmd=...`; a pilot; then ADR 0019 on `kazakh-balanced-600`.

### 10.2 ansarzeinulla/9Q

C++, MIT. `--uci`, move list, `go depth|movetime`, `bestmove 1..9`. Its perft
at depth 2 gives 73, which **agrees** with ours (73 leaves, paper Appendix B:
eight of White's nine first moves capture a ten-stone pit and leave Black
eight replies, pit 1 captures nothing and leaves nine, 8 x 8 + 9 = 73). An
earlier version of this note said ours gives 81; that was wrong (corrected
2026-10-14, paper review 3, M5). Deeper depths are unverified: compare its
perft with the table before relying on its rules.

### 10.3 9qum.com

API as in `tools/9qum/match.py` of 9Qumalaqv2 (unverified): `POST /api/guest`
gives a token; `game/new {human_player, ai_level}` (Bearer); `game/move
{game_id, hole}` and `ai/think {game_id, n_sims}` returns visits (no token);
play the most-visited move. Limit about 0.7 requests/s. Developers: Eldar
Shaimagambet and Ademi Yesenshorayeva. Before any automated play, write to
them in Russian with an English copy (`docs/external-contacts.md`): ask for
the levels MS/MSMK/ZMS (320/640/1280 simulations) or `ai/think` with a high
`n_sims`, permission for automated play and for publishing the results, and
the API documentation. The strong levels are probably paid.

### 10.4 PlayOK and alternatives

- **PlayOK**: no API, owner Marek Futrega, no published terms (contact playok@playok.com). Our client `python/playok-bot` (2026-10-16) plays consensual private games through a real browser; protocol notes in its `USAGE.md`. Options: an internal
  message to the owner of account `mcts` (about 2508), or ask the admin for a
  bot account.
- **Alternatives**: PlayStrategy (our BOT account exists, ADR 0020),
  iggamecenter.com, and the Hugging Face Space "Togyz Kumalak Alphazero" by
  Eraly-ml (unverified).
