# Openings: what public sources say, and what our engine plays

Contrast required by `docs/adr/0018-libro-de-aperturas.md` §D5: the book is
compared against master knowledge and, if it disagrees, **the discrepancy
is documented and investigated, not patched by hand into the book**.
Investigated on 2026-09-18.

**Current status (2026-10-10).** The comparison below is dated 2026-09-18 and
concerns the `az-gen7` book (364 positions, stone margins), which no longer
ships: it cost the champion -292.9 Elo (roadmap 1.12) and was replaced by the
champion's own book in `data/books/`. The engine's current view of the nine
first moves, the main line, Black's replies and the comparison with
Shambayev and the coaching literature are in
`experiments/log/2026-10-10-book-fb311c-gen20.md` (analysis in
`experiments/paper/book/analysis.txt`). In short: `19` is the worst move for
every source; the champion's best first move is `65` (Shambayev lists it among
the weak ones) and `76` is only 7th; the Spearman correlation of the nine
first moves with Shambayev's listing is +0.38 (+0.27 for the old book). The
open questions at the end of this document are unchanged: no second source
exists.

## Summary

1. **There is no notation mismatch.** That was the most likely hypothesis
   and it's ruled out by the definition the source itself gives: its
   `1.76` is our `76`.
2. **The whole claim traces to a single author and a single article.**
   There's no independent second source that corroborates or contradicts
   it.
3. **The discrepancy is partial, and that's the interesting part:** we
   agree on what the source states most strongly and disagree on two
   specific moves.
4. **Public literature on this game's opening theory is extremely thin.**
   That is, in itself, a relevant result for a project whose stated goal
   is to attack a gap in the state of the art.

## The source, and how far it goes

Everything brief §5 Phase 2 attributes to "master domain knowledge" comes
from **Yernar Shambayev** — author of the world champion program,
Pardubice 2015 and 2019 — in **a single article**, republished by himself
across several platforms between 2023 and 2024: Sports.ru, Habr (Russian
and English), DTF and Деловая неделя. A sixth appearance (znanija.com) is
a third-party copy of the same paragraph.

What it says, literally:

> «Самый распространенный и, видимо, лучший дебют — это **1. 76**.»
> ("The most widespread and, apparently, the best opening is 1.76.")

- `1.43`: "extremely unpleasant for Black."
- `1.87` and `1.21`: "deserve attention."
- `1.32`, `1.54`, `1.65`, `1.98`: the weak group.
- `1.19`: "loses almost immediately."

**Two nuances from the source itself that the brief did not capture**
and that change how it must be read:

- The author **hedges**: "apparently," not "is." He does not present it
  as the result of an exhaustive search nor as his engine's verdict.
- In part three of the series he frames opening knowledge as practical
  lore: "through trial and error people determined reliable openings."
  It's strong-player tradition, not published analysis.

Two later commercial products by the same author might go much further —
an openings app "up to move 15, thousands of variations," **pulled from
Google Play in November 2024**, and a book with no preview — but
**neither is verifiable**: no access could be obtained to the content of
either.

The other platform with strategy material, Toguz Arena, has an openings
theory page, but it gives **general principles and no specific move**:
control holes 4-6, an early tuzdik threat, don't move early from hole 9,
keep flexibility. It never mentions `1.76`. And note that its centre
principle points at holes 4-6, not 7, which is where `76` originates.

**Where there is nothing:** Wikipedia, the Kyrgyz federation's guide, the
Kazakh and Kyrgyz federations' rulebooks, and academic literature. No
federation opening book nor academic article on this game's opening
theory was found.

## The notation check

This was the most likely trap, so it was checked explicitly. Shambayev
defines his notation in the article itself:

> "1.76. Here: 1 = move number, 7 = number of the hole the move was made
> from, 6 = number of the hole where the last seeded stone fell."

It's structurally identical to the project's: origin and destination,
each hole numbered within its own row. No continuous 1-18 numbering, no
mirroring, no counting from the opponent's side. And the arithmetic
checks out: emptying hole 7 with nine stones leaves one in 7, two in the
player's own 8 and 9, and the last six in the opponent's holes 1-6,
ending on the opponent's 6. The nine moves he lists are exactly the nine
legal moves from the starting position.

Further indirect but strong evidence: Shambayev's *perft* counts match
`tk-core`'s **exactly** up to ply 11, which is only possible if sowing,
capture and tuzdik semantics are the same.

**Conclusion: the discrepancy is real, not a notation artifact.**

## Contrast with our book

The table is the `az-gen7` book of 2026-09-18, kept as the record of that
comparison; for the v1 book see the status note at the top.

| Move | Shambayev | `az-gen7`, value | rank |
| --- | --- | ---: | --- |
| `43` | very strong | **+20.82** | 1st of 9 |
| `21` | strong ("deserves attention") | +17.68 | 2nd |
| `54` | **weak** | +11.13 | **3rd** |
| `98` | weak | -14.19 | 4th |
| `65` | weak | -18.55 | 5th |
| `87` | strong ("deserves attention") | -25.24 | 6th |
| `76` | **the best** | **-28.40** | **7th** |
| `32` | weak | -33.70 | 8th |
| `19` | **loses almost immediately** | -47.21 | **9th (worst)** |

The values come from the book rebuilt saving all nine moves
(`--save-per-position 9`, same expansion and budget as the measured
book: `--depth 6 --tc movetime=800`). Before, only three were saved, so
the value our own search gave to `76` was computed and discarded.

### A units warning that changes how to read the table

**Those figures are not stones**, even though the scale suggests it.
They come from the `az` agent, whose value head learns the **game
result**, not the material margin, then rescaled by the stones in play
(a deviation from ADR 0016 D2, documented in its "Steps 6 and 7"
addendum). So `-28.40` doesn't mean "I'm 28 stones behind": it means
something closer to **-17.5% expected result**.

Two clues that the material reading is impossible: between the third
(+11.13) and fourth (-14.19) there's a 25-"stone" jump between two
opening moves, which as a material margin is absurd; and no opening move
in a balanced game loses 47 stones.

This doesn't resolve the discrepancy, but it fixes the unit: what our
engine says about `1.76` is "I expect to end up worse," not "I'm 28
stones down." Any future contrast with the literature should start by
agreeing on what unit is being discussed, because the source gives no
figure at all and we give one that isn't what it looks like.

**Where we agree, and it's not nothing:** `19` is the worst for both.
`43`, `21` and `87` are near the top for both. That a neural engine
trained by selfplay, which never saw that text, reproduces the hierarchy
strong human players fixed by trial and error over decades is evidence
that the book captures something real about the game, not noise.

**Where we disagree:** on two moves, and symmetrically. `76` — the top
for the source — comes out second-to-last for us; `54` — the source's
weak group — comes out third for us.

## What can and can't be concluded

There's no evidence to decide it, and it's worth not pretending there
is. The three hypotheses left open:

1. **`1.76` was best for the engine of its era** (classic alpha-beta,
   2011-2019) and ours, with more depth and a better evaluation, has
   found something better.
2. **`1.76` reflects popularity and tradition more than measured
   strength.** That's what the author's own wording suggests: "the most
   widespread and, apparently, the best," and reliable openings found
   "by trial and error."
3. **There's a nuance we haven't seen**: a real but small difference,
   indistinguishable in human practice, or some rules detail.

What can be stated: **the source we disagree with is considerably
weaker than the brief made it look.** It's not a consensus nor published
analysis: it's the nuanced opinion of a genuine expert, on a personal
blog, republished by himself, with no second source or figure behind it,
and with no published technical reason why `76` would be superior or
why `54` would be weak.

**Decision: the book is not touched** (ADR 0018 §D5). Not for
disagreeing with a single source, and — above all — not because the book
is measured: it gains +372.2 Elo [+326.9, +429.4] by SPRT against
playing without it. Adjusting it by hand to resemble a blog would mean
replacing a measurement with an opinion.

**What would truly close this**, if it ever matters: access to the
content of the pulled openings app or the same author's book, which
according to their description reach move 15 with thousands of
variations; or playing the `1.76` line against ours in the arena with a
high budget and seeing who's right, which is a measurement this machine
can actually make.

## Sources

- Shambayev, «Тогызкумалак — игра, которую невозможно не полюбить»:
  [sports.ru](https://www.sports.ru/health/blogs/3229359.html) ·
  [habr.com (ru)](https://habr.com/ru/articles/800993/) ·
  [habr.com (en)](https://habr.com/en/articles/800993/) ·
  [dtf.ru](https://dtf.ru/games/2564903-igra-kotoruyu-nevozmozhno-ne-polyubit) ·
  [dn.kz](https://dn.kz/news/archive/togyzkumalak-igra-kotoruyu-nevozmozhno-ne-polyubit/) ·
  [dn.kz, part 3](https://dn.kz/news/archive/togyzkumalak-igra-kotoruyu-nevozmozhno-ne-polyubit-3-/)
- Toguz Arena, openings theory (general principles):
  [toguzkumalak.com/wiki](https://toguzkumalak.com/wiki/)
- App "ToguzKumalak Openings," pulled, content unverifiable:
  [appbrain](https://www.appbrain.com/app/toguzkumalak-openings/com.yernar.opentk)
- Book "Togyz Kumalak for Newbies," no preview:
  [amazon](https://www.amazon.com/Togyz-Kumalak-Newbies-Step-step/dp/B0FRSK6WGH)
- No opening theory: [Wikipedia](https://en.wikipedia.org/wiki/Togyzkumalak) ·
  [toguzkorgool.com guide](https://www.toguzkorgool.com/en/game-guide)
