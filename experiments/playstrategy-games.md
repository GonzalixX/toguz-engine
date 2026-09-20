# PlayStrategy: live games played by `Priapo`

Running log of the games the engine plays as a labelled BOT account on
playstrategy.org (ADR 0020). One entry per game worth recording.

**What this log is and is not.** These are real games against real people
under a real clock, which is the one thing no amount of self-play can give
us. They are also, individually, worth almost nothing as a strength
measurement: this project's own null control — two byte-identical networks
played against each other — produced +29,0 Elo [−60,6, +122,8] over 24
pairs (`experiments/az-training.md`), so a handful of games cannot resolve
anything below roughly 100 Elo. Nothing here belongs in
`experiments/ELO.md`, which is reserved for SPRT-measured results.

Read these entries as evidence that the whole pipeline works against a
live opponent, and as material for analysis — not as a rating.

---

## Game 1 — the first live game, 2026-09-19

**The milestone: the engine's first game ever against a human, and it won
it, against the 18th-ranked player on the platform.**

| | |
| --- | --- |
| Game | `gwb76iHJ` — https://playstrategy.org/gwb76iHJ |
| Record | `experiments/results/manual/playstrategy-gwb76iHJ.tkn` |
| Date | 2026-09-19, 18:38–18:45 CEST |
| Colours | `Priapo` White (P1), `mbappe29` Black (P2) |
| Time control | 300+2, **casual** |
| Result | **1–0**, `mbappe29` resigned on ply 55 |

### The opponent

`mbappe29` is not a casual passer-by, which is what makes the result worth
recording at all:

- **Togyzkumalak rating 1938 over 660 games**, deviation 52 — an
  established rating, not provisional.
- **Ranked #18** on PlayStrategy's togyzkumalak top-200 the day of the
  game. That table ran from 2360 at the top down to 1286 at the bottom.
- 5386 games on the platform overall (3374 wins), with established ratings
  in a dozen other abstract games.

`Priapo` has no rating of its own: the game was casual, so nothing was at
stake and no rating was earned. Its account shows `count.all: 1`,
`rated: 0`.

### Our side

`bins/tk-engine` over TKP, driven by `python/playstrategy-bot`:

- Network `experiments/nets/kazakh/az-p7-gen6.onnx` (the champion).
- Opening book `data/books/kazakh-az-gen7-book-fixed.tkb`.
- Time manager `clock_budget_trivial` (`remaining/20 + inc/2`), the
  default, with the bot holding back a 500 ms latency margin.

### How it went

- **Plies 1 and 3 came straight out of the book** — `nodes 0`, answered
  instantly. The book did its job in a real game.
- **Ply 5 was the first real search**: 499 100 nodes in 16,1 s at 30 923
  nps. That single move cost 1/20 of the clock, which is the time policy
  working as designed, not a fault — see `docs/plans/time-management.md`.
- **Two tuzdiks were created**, one by each side: `44x` by Black on move 2
  and `81x` by White on move 7 (the `x` suffix, `docs/notation.md` §1).
- **The evaluation settled early and never moved again.** From ply 25 to
  ply 51 the root score sat at ~16 160, flat, while the engine kept
  spending 6–10 s per move on a position that was already decided. That
  observation is the origin of step 1 of `docs/plans/time-management.md`.
- Node throughput swung between 13 101 and 32 503 nps for comparable
  budgets — the machine was not idle, and it shows.

### Movetext

```
1. 43 98      2. 78 44x    3. 12 78     4. 25 14     5. 38 12
6. 51 26      7. 81x 94    8. 63 39     9. 97 43    10. 27 53
11. 19 76    12. 32 85    13. 78 23    14. 13 97    15. 83 23
16. 28 56    17. 94 39    18. 91 89    19. 23 56    20. 12 92
21. 64 23    22. 54 36    23. 91 63    24. 14 92    25. 12 72
26. 91 91    27. 13 81    28. 83
```

The saved record validates against our own core:
`tk-tools tkn check` → `1 games OK`.

### What it does and does not prove

**Does:** the full chain works end to end against a live opponent —
challenge, game stream, book, network inference under a real clock, move
submission, and a game record in our own format that our own tools accept.
Two real bugs had to be fixed first for any of this to happen (ADR 0020
addenda): PlayStrategy's event stream closing immediately, and its
challenge endpoint requiring byoyomi clock fields.

**Does not:** say anything quantitative about strength. It is one casual
game against one opponent, who resigned in a position we cannot verify was
resignable from their side. A win over a #18-ranked player is a good sign
and nothing more; the honest measurement remains an SPRT against an engine
we can run ourselves.

### Note on where games are stored

`python/playstrategy-bot/games/` is in `.gitignore` (line 60) by design —
game records would otherwise pile up in the repository. Any game worth
keeping has to be copied into `experiments/results/manual/` explicitly, as
this one was, or it disappears with the working tree.
