# External anchor against Toguz Arena: why it does not work, and what we did get

**One-line conclusion: there is no usable external-anchor result.** The rival
accessible on this platform is weak and capped from above, and the exercise was
stopped by decision before finishing any game. What there is, and the reason
this document exists, are three methodological findings (§3, §4, §5) that
constrain anyone who wants to measure against this site.

- **Date:** 2026-09-18
- **Platform:** Toguz Arena — <https://toguzkumalak.com/>
  (game backend: `victorious-perception-production-e721.up.railway.app`)
- **Ruleset:** Kazakh (`kazakh`), 2×9 pits, 162 stones, threshold 82.
- **Hygiene:** **no account was created**, no personal data was entered into any
  form, and the cookie consent was left at `essential` (only the necessary
  ones). No bonus or currency of the site was claimed. **No** game was played
  against a person either: see §7.

## 1. Our configuration

| Element | Value |
| --- | --- |
| Engine | `./target/release/tk-engine` (TKP), `tk-engine 0.0.1` |
| Agent | Gumbel AlphaZero (`az`) |
| Network | `data/nets/kazakh/az-gen7.onnx` (Phase 5 champion network) |
| Tablebases | `data/tablebases/kazakh` (`TbPath`) |
| Opening book | `data/books/kazakh-az-gen7-book-fixed.tkb` (`BookFile`) |
| Ruleset | `Ruleset = kazakh` |
| Time control | `go movetime 5000` (games 1 and 2), `4000` (game 3) |
| Hash | 256 MB (default) |

The engine was queried **statelessly**, one invocation per move, rebuilding the
game from the start each time:

```
printf 'tkp\nsetoption name Ruleset value kazakh\nsetoption name NetFile value data/nets/kazakh/az-gen7.onnx\nsetoption name TbPath value data/tablebases/kazakh\nsetoption name BookFile value data/books/kazakh-az-gen7-book-fixed.tkb\nnewgame\nposition startpos moves <history>\ngo movetime 5000\nquit\n' | ./target/release/tk-engine
```

It started with the external-session mode of `tk-play serve`
(`POST /api/new` with `mode=external`), but the local server restarted midway
(recompilation of `tk-play.exe`) and took the session with it. That is why it
switched to the direct TKP path, which does not have that problem.
**Consequence: no `.tkn` was saved of any game**; the record is in this file.

## 2. The rival and the ways in

There are two different entries to the game against the AI, and both end up in
the same place:

1. **"Без регистрации"** (no registration), on the front page. It drops you
   straight into a game against `ai.lv7`. The interface gives it a different
   fancy name each time (`GPTChat Пророк`, `Ансамбль Мудрецов`…), but the
   untranslated internationalisation key the site itself shows is
   `ai.lv7_label`, and its card declares **ELO ~1200**.
2. **"Против компьютера" → "Sage Training"**, available once the site
   provisions an anonymous profile for you (it does so by itself, see §6). It
   offers a ladder of **eight levels** with their own descriptions and Elo:

   | Tier | Name | Declared description |
   | --- | --- | --- |
   | 01 | Случайный бот | chaotic moves, no strategy |
   | 02 | Начинающий стратег | simple rules and attacks |
   | 03 | Опытный игрок | **ELO ~1500**, calculates 2-3 moves |
   | 04 | Мастер тактик | combinations and traps |
   | 05 | Claude Воин | deep neural analysis |
   | 06 | Gemini Оракул | solutions and non-standard patterns |
   | 07 | GPTChat Пророк | probabilistic view of the position |
   | 08 | Ансамбль мудрецов | **ELO ~2500**, consensus of all the previous ones |

## 3. Finding 1: the high level cannot be played, and the site does not say so

**This is the most important point of the document.** Neither of the two ways
of choosing a level works: the interface **accepts the selection, gives no
warning, and the server keeps creating the game at the middle level**.

### 3.1. The selector on the game screen

The game screen has a "Сложность бота" dropdown with
`easy` / `medium` / `hard` ("Лёгкая" / "Средняя" / "Сложная").

- Selecting **`easy` does apply**: `POST /api/games/<id>/difficulty` answers
  `200` and the server state becomes **`ai_level = 1`**.
- Selecting **`hard` does not apply**: the same request also answers **`200`**,
  but on re-reading `GET /api/games/<id>` the server is still at
  **`ai_level = 2`**, and the `<select>` **goes back to "Средняя" by itself** as
  soon as React resynchronises. No message, no lock, no mention that an account
  is needed.
- It was tried **four times**, by **two different paths of the interface
  itself** (a native change event on the `<select>` and the browser's form
  tool), in **two different games**. Same result every time.

### 3.2. The eight-level "Sage Intelligence" ladder

**Tier 08 "Ансамбль мудрецов", ELO ~2500** was selected and "Enter Combat" was
pressed. The game created (`29d6c706`) has on the server:

```
"ai_level": 2,  "ai_model": "ai-level-2"
```

and its own header inside the game shows **"ELO: ~1200"**, which is what the
middle level shows, contradicting the "~2500" of the selection screen you have
just used.

### 3.3. Why it matters

Without an account, **the rival is fixed at `ai_level = 2`** (~1200 declared
Elo) and there is no way to go above it, neither through the dropdown nor
through the eight-level ladder. And the serious part is not the limit: it is
that **the interface simulates that you have changed it**. Whoever measures
against this platform believing they face the hard level, or the "ensemble of
sages of 2500 Elo", **would be publishing a false figure** with no signal that
anything is wrong.

> A note of honesty: this was verified **without an account**, which is the
> condition the exercise was done under. It was **not tried with an account**,
> because none was created. What is shown is that without registration the level
> does not go up and the site does not warn; whether it works with an account,
> this document does not know.

## 4. Finding 2: the guest AI comes from a cache, and its games are not independent samples

Each AI move in the guest games arrives labelled by the backend itself as:

```
"source": "guest_ai_cache"
```

that is, served from a cache, not computed on the spot. And it behaves as such:
games 1 and 2, with us playing the same opening (`43`, from the book),
**repeated the same line move by move for the first 15 half-moves**, with
boards identical pit by pit:

```
43 11 99 24 91x 46 88 59 57 63 82 38 92 95 15 …
```

and only diverged at half-move 16 (game 1: Black `81`; game 2: Black `91`). So:
**it is not perfect determinism, but it is a long identical prefix**; the
answers are strongly correlated between games.

The methodological consequence, which is what to retain: **two guest games
against this rival are not two independent samples**. They cannot be added up
as if they were, nor fed into an Elo calculation or an SPRT: any number coming
out of that would be inflated, because to a large extent it is the same game
counted several times. To obtain truly different games one would have to vary
our own side (for example play without the book), not repeat.

## 5. Finding 3: notation and rules match, zero divergences

It was the risk most watched for, and it is the only positive result of the
exercise. The check was **not** to look at the screen: it was to put our own
core to read the site's board.

On **every move** three checks were made:

1. **The web board, read by `tk-core`.** The backend exposes the exact state
   (`white_pits`, `black_pits`, kazans, tuzdik; a `-1` in a pit's array marks
   that pit as tuzdik) in `GET /api/games/<id>`. With that the corresponding
   **TK-FEN** was built and passed through `tk-tools tkfen`, which prints the
   board pit by pit, the two kazans and the tuzdik, and lists the legal moves.
   If our reading of their board were incompatible with our rules, the TK-FEN
   would not build or would give another position.
2. **The engine's move has to be legal there.** The move was requested through
   the **independent** path `position startpos moves <history>` (our own
   reconstruction of the game, not their board) and it was required to appear
   in the legal list of the web's TK-FEN. Had the two boards diverged, the move
   would almost certainly have stopped being legal, and we would have stopped
   there.
3. **The rival's sowing, redone by hand** from the previous, already agreed
   board (distribution, capture by parity, tuzdik creation) and compared against
   the web's.

**Result: zero divergences in about 45 half-moves** of the two guest games. No
move failed any of the three checks.

This has value on its own: it **confirms that we interpret the Kazakh rules the
same way they do** (sowing order, capture when the last pit sown on the
rival's side ends even, tuzdik when it ends at three, the pit-9 prohibition,
one tuzdik per side, stones that fall into a tuzdik go to its owner's kazan)
and that our notation translates without loss.

The correspondence established, for whoever needs it later:

- Our notation is `origin`+`landing pit`, each 1–9 **within its own row**;
  suffix `x` when the move creates a tuzdik.
- Our pit *N* = the web's hitbox `classic-pit-hitbox-bottom-(N-1)` = the square
  labelled *N* in the bottom row.
- The top row (rival) is labelled **9…1 from left to right**.
- In the site's API, the move is identified only by the **origin pit** (field
  `notation`, one digit); the landing pit has to be derived.

## 6. Finding 4: guest games cannot be resumed

The application is an SPA that **has no URL route for a game**:
`location.pathname` is `/` throughout the game, and `/game/<id>` returns `404`.
The game identifier lives **only in React state**, and is not stored in
`localStorage` or in a cookie. Therefore:

- If the tab is closed, the game is lost even though it stays alive on the
  server (`status: in_progress`).
- If the SPA remounts, the same. And it remounts by itself: midway through the
  session the site **provisioned an anonymous profile** on its own, swapped the
  front page for an application screen (Arena / Battle / Oracle / Nexus), made
  the "Без регистрации" button disappear, and created a new game.

That is how the two games of §7 were lost, neither because of a board problem.

## 7. Actual state of the games: no usable result

**No game finished.** There is no final score, nor a result that can be used as
an external anchor. This is what there is, undecorated:

### Game 1 — `d5d3284d`, us White, `ai_level = 2`, with book, 5 s/move

Cut at move 36 (half-move 70) when the tab was closed (§6). **No board
discrepancy.** Score at that moment: **White (us) 78 — Black 38**, threshold 82,
with 46 stones on the board and a tuzdik of ours on the rival's pit 1. The
engine evaluated the position as won (saturated score) from move 12.

```
 1. 43  11     2. 99  24     3. 91x 46     4. 88  59
 5. 57  63     6. 82  38     7. 92  95     8. 15  81
 9. 91  48    10. 27  51    11. 39  62    12. 82  83
13. 89  91    14. 51  46    15. 89  57    16. 23  36
17. 41  69    18. 89  72    19. 56  92    20. 76  91
21. 23  82    22. 78  91    23. 89  57    24. 89  23
25. 23  91    26. 12  89    27. 23  91    28. 12  79
29. 68  91    30. 78  36    31. 67  78    32. 78  91
33. 67  81    34. 82  91    35. 78  61    36. (cut)
```

Position reached: `0,2,6,3,3,0,1,2,14/0,0,1,5,3,1,2,2,1 78 38 1 - w 36`

### Game 2 — `b8de205d`, us White, `ai_level = 2`, with book, 5 s/move

Cut at move 11 (half-move 20) when the SPA remounted (§6). Score: **White 60 —
Black 16**. Exact replica of game 1 up to half-move 15 (§4).

```
 1. 43  11     2. 99  24     3. 91x 46     4. 88  59
 5. 57  63     6. 82  38     7. 92  95     8. 15  91
 9. 38  49    10. 34  51    11. (cut)
```

Position reached: `1,15,0,7,5,16,15,3,3/0,2,3,1,1,5,5,2,2 60 16 1 - w 11`

### Game 3 — `29d6c706`, Tier 08 selected (= really `ai_level 2`, §3.2)

Two half-moves played (`43`, Black `22`) and stopped by decision. It served for
finding §3.2 and for a minor datum: in this variant the API
(`time_control: "blitz"`, 5-minute clock) **does not expose the board**:
`GET /api/games/<id>` carries no `board` field and `/history` only returns the
origin pit of each move, so the verification of §5 would have to be done by
screen, not by API.

### Nothing against people

While looking for the entry to play against the AI in the new interface, the
matchmaking against humans ("Поиск соперника") was opened by accident. **It was
cancelled immediately**, before pairing. Not a single move was played against a
person, and it must not be: relaying an engine's moves against a human who does
not know it is cheating, not measuring.

## 8. Honest reading

**Of the rival.** From what was seen (one game won easily up to half-move 70
and another that repeated it), `ai.lv7` at middle level is **weak**. It shows
above all in the tuzdik: it let us make a tuzdik on its pit 1 on the third
move, which is the worst possible place for it, and it got no tuzdik of its own
in the whole game. It does not anticipate captures by parity either: repeatedly
it left pits of its own with an even count within reach of our sowing. The only
thing it did consistently was the small capture of our pit 1 (`91`, `81`),
which was its only counterplay. By move 9 the score was already 45–14.

**What CANNOT be concluded from here.**

1. **Nothing, strictly, about our strength.** There is not a single finished
   game. There is no result.
2. **Nothing about the platform "with a neural network" at its serious level.**
   Only `ai_level = 2` could be measured; the high levels are not applied
   without an account and the site does not warn (§3).
3. **Nothing statistical, even had there been results.** Guest games share a
   prefix (§4): they are not independent samples and admit neither Elo nor SPRT.
4. **Nothing comparable in time.** We played at 4-5 s per move with network,
   tablebases and book; the rival answers instantly from a cache. It is not a
   comparable time control in any sense.
5. **The "~1200" (or the "~2500") is on their internal scale**, with no known
   relation to ours or to any published scale.

## 9. Recommendation for whoever comes next

**For brief §7.5's external anchor, free web platforms do not work.** Not out
of hostility, but for three structural reasons this exercise documents: the
high level is not accessible and the site pretends it is (§3); the accessible
rival comes from a cache and its games are not independent (§4); and games
cannot be resumed, so any interruption throws the work away (§6). On top of
that, the channel is manual, one move every several seconds of wall-clock time,
which makes any sample size that would give a useful interval unviable.

**The real external anchor this project already has is the third-party
AlphaZero engine through the TKP bridge (`python/alphazero-bridge/`)**: it is
automatable, runs in the arena with pairs and equal conditions, and is already
measured (`docs/history/fase-2.md` §Closing and §Deviations, figures in
`experiments/ELO.md`). If a second anchor is ever wanted, the criterion should
be the same: an engine that speaks a protocol and can be launched a thousand
times, not a website that has to be clicked.

The only thing this exercise contributes that the TKP bridge cannot is §5: the
confirmation, against an independent and foreign implementation, that our
Kazakh rules and our notation are the same ones the rest of the world uses.
That was achieved, with zero divergences.
