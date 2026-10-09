# 2026-10-09 — Champion decision: `fb311c-gen20` vs `fb311c-gen10`

**Verdict: `fb311c-gen20` is the new champion**, superseding `fb311c-gen10`
(`experiments/log/2026-10-06-champion-fb311c-gen10.md`). It beat `fb311c-gen10`
by **+52.8 [+35.9, +70.0]** at `movetime=100`, both with tablebases, on the
balanced suite (600 pairs, fixed N, no `--sprt`; decision). Suite scale: not
chained with random-opening figures (ADR 0019 addendum 2026-09-28). 407 wide,
like its parent. Roadmap 3.19 is closed by this record.

## The campaign (roadmap 3.19)

`fb311c` generations 11-20, warm start from `fb311c-gen10`, the unchanged
recipe: window 4, 18,000 games per generation at 128 simulations, 6 epochs,
`lr` 3e-4 cosine, margin loss and illegal-pit mask, the asymmetric SPRT gate at
`nodes=1000` with bounds `[-20, 0]`. The search now had 1.14's result-valued
terminals and 4.7's `c_base = 2000`. Machine alone; fixed simulations. Records:
`experiments/fb311c-campaign-config.json`, `experiments/fb311c-campaign-kazakh.csv`
and `experiments/results/2026-10-0[89]_fb311c-gen*-vs-campeona.json`. Datasets
of generations 10-20 are archived in `data/archive` (hard links).

Every generation was accepted. Gate Elo against the incumbent (SPRT
bookkeeping, screening, not publishable):

| Gen | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Gate Elo | +13.7 | +21.6 | +10.5 | −2.9 | +5.0 | +4.3 | +1.2 | −10.1 | +8.5 | +2.4 |

Plateau: the gate Elo is positive in 8 of 10 generations but shrinks from gen 11
and sits around zero from gen 14. The decision below is the only publishable
figure.

## Method

- Agents: `az:net=data/nets/kazakh/fb311c-gen20.safetensors,tb=data/tablebases/kazakh`
  against the same with `fb311c-gen10`. Both 407 wide.
- Suite `data/openings/kazakh-balanced-600.txt`, 600 pairs, seed
  `1048576*6200`, `--threads 8`, `--tc movetime=100`.
- Binary built from `main` at #66 (`target/post66`).
- Machine alone (idle check passed), 2026-10-09 07:50:42Z to 08:27:57Z.
- Raw: `experiments/results/2026-10-09-champion-fb311c-gen20-vs-fb311c-gen10-movetime100.json`.

## Result

| Control | Pairs | Pentanomial | W-D-L (games) | Score | Elo |
| --- | ---: | --- | --- | ---: | --- |
| `movetime=100`, both with tablebases (clock, machine alone, decision) | 600 | [65, 28, 312, 51, 144] | +649 =83 −468 | 0.575 | **+52.8 [+35.9, +70.0]** |

## Consequences

- `NET_CHAMPION` in `experiments/batch/config.sh` is `fb311c-gen20`.
- `tk-play`'s default net and the PlayStrategy bot's default net
  (`python/playstrategy-bot/bot.py`) are `fb311c-gen20`.
- `data/nets/kazakh/fb311c-gen20.safetensors` is versioned in git.
- The opening book is unchanged: the `az-gen7` book stays harmful (−292.9 for
  `fb311c-gen10`, roadmap 1.12); the champion plays without it. A new book will
  be built by this champion (roadmap end state, item 5).
- Figures in `experiments/ELO.md` and the logs it indexes that name
  `fb311c-gen10` (portrait, panel, 4.7 confirmation) are historical: they were
  measured with that net and are not re-run.
