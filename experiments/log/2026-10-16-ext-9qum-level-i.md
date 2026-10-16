# 9qum.com AI, level I: 20 pairs (2026-10-16)

Registration: `experiments/batch/runs/ext-9qum/REGISTRATION.md` (written before the run). Driver: `experiments/batch/runs/ext-9qum/level-i.sh`; client `python/qum-match` (with the 9qum.com owners' permission).

- Opponent: 9qum.com's AI, level `i` ("I разряд"), the strongest free level: 90 simulations, `mix` 0.5, `drop` 0.25, network version 409, as served (the server accepts only its own move for the AI side).
- Our side: `tk-engine` v1 (fb311c-gen20 + book + tablebases, fb36-res3 at >= 1 s), `movetime=1000`, `Threads 1`, `TreeMB 1024`, repetition draw on.
- Design: 20 pairs, each two games from the initial position with colours swapped. Our referee's rules decide; the server's result recorded beside it.

| Games | W-D-L | Void | Server disagreements | Distinct games | Game score, Wilson 95 % |
| ---: | --- | ---: | ---: | ---: | --- |
| 40 | 40-0-0 | 0 | 0 | 40 of 40 | 1.000 [0.912, 1.000], Elo >= +407 |

All 40 games ended at the 82-stone threshold. Pentanomial [0, 0, 0, 0, 20] (saturated; secondary). Run: 2026-10-16 18:22-20:03 UTC; the run was stopped after 4 pairs and resumed from its journal (no pair replayed). PlayStrategy bot stopped throughout; for about 20 minutes of the resumed part a one-thread PlayOK client test shared the machine (our side plays at fixed `movetime`). Pilots before the run (3 pairs, 6-0) are not part of the result.

Context (transitive, not measured by us): 9Qumalaqv2 reports 14-2-32 against this level (its own design note) and lost 1-49 to our champion (`2026-10-14-ext-9qumalaqv2-match.md`).

Files: `experiments/results/2026-10-16-ext-9qum-level-i-20p-summary.json`; the games (`games.tkn`, each with its 9qum game id), the journal and the full request log are kept locally in `data/games/9qum/2026-10-16-level-i-20p/` (gitignored).
