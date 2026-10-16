# 2026-10-14 — Champion against 9Qumalaqv2 (paper §7.6.1, Q5): protocol, pilot, amendment, status

**Status (2026-10-14): done. 25 pairs played, champion 49-0-1; result below.**

## Setup (as pre-registered in the paper, §7.6.1 / Appendix M)

- **Opponent:** 9Qumalaqv2 (Kalzhanov, 2026), commit `a5d3f35`, cloned outside this repository
  (`../ext/9Qumalaqv2`), its `serve` mode (alpha-beta + NNUE of its `engine/` crate), `nobook`, its endgame table built
  with its own `egtb-gen 4 egtb.bin` (67.6 MB, 2 min), `ENGINE_THREADS=1`, `TT_SIZE_MB=1024`, through our adapter
  `python/tkp-9qumalaqv2` (PR #101) with `--margin-ms 50` (it sends `go time 950`).
- **Ours:** the champion `fb311c-gen20`, tablebases on, no book, `threads=1`, `tree_mb=1024`.
- **Arena:** `target/v1` build (`tk-arena-cli` SHA-256 `330a4d31b5d8…`), `--tc movetime=1000` (50 ms grace),
  `--threads 1` (one pair at a time), balanced suite in order, seed `1048576*7300`. The PlayStrategy bot was stopped for the match.
- **Driver:** `experiments/batch/runs/ext-9q/match.sh` (200-pair command) and `match25.sh` (25 pairs), launched
  with PowerShell `Start-Process`; live score `experiments/batch/runs/ext-9q/score.sh`.

## Smoke tests and pilot (not results)

- Smoke tests before the adapter fixes (2 pairs each, vs the champion): at 100 ms without margin, 3 of 4 games lost on
  time by the external side — caused by the adapter sending `newgame` every move (a 1 GiB TT clear, ~42 ms); fixed in
  PR #101 (the adapter now keeps the external game's history and TT).
- Smoke tests after the fix (2 pairs each): 100 ms and 1,000 ms, margin 0 and 50 — 0 forfeits, 0 external-terminal,
  0 external-fallback.
- **Pilot:** 10 pairs at 1,000 ms on the last 10 openings of the suite (no overlap with the match), seed
  `1048576*7299`: champion 20-0-0, pentanomial [0, 0, 0, 0, 10], 0 forfeits, 0 terminal, 0 fallback
  (`experiments/results/2026-10-14-ext-9q-pilot-n10-movetime1000.json`).

## Resource check during the match (2026-10-14, 40 one-second CPU samples)

- The two engines never compute at the same time: per second the arena process (which hosts our search and the
  referee) and `togyzkumalaq-engine` sum to about one core, alternating by turn; neither ponders.
- Each uses at most one core (theirs: 1 thread; ours: 3 threads in the arena process, at most one busy).
- Over the window our side used ~60 % and theirs ~40 % of the CPU time. Reason: their own time manager stops before
  its budget (three standalone `go time 950` searches used 451, 497 and 781 ms, depths 9-10), while ours fills the
  second. Both get the same wall-clock allowance; how much of it each engine uses is part of the engine. These three
  standalone searches ran for about 2 s alongside the pilot (negligible on 16 hardware threads; noted for honesty).

## Amendment (full text: `experiments/batch/runs/ext-9q/AMENDMENT.md`)

The registered 200 pairs became **25 pairs** (the first 25 openings). The match was stopped there because the champion
had won every pair played, which is sufficient evidence for Q5, and the cut saves compute (about 13 hours of the machine
alone). It was decided after 9 complete pairs (18-0) and applied from pair 11. The cut only reduces the precision of the magnitude.
The 15 pairs after the cut (pairs 11 to 25) are 14 pairs 2-0 and one 1-1 (29-0-1 in games): pair sign test 14-0, p = 1.2e-4 two-sided;
Wilson 95 % lower bound for 29 of 30 games 0.833, Elo above +280. Pairs 20 to 25 ran with background builds using 6 of 16 threads
(deviation from the registered idle machine; an idle re-run of those six openings is pending). The 10 pairs played before the cut are part of the 25: the run
resumed from its per-pair journal, whose header (pair count and openings hash) was updated; the played pairs are
untouched and the original is kept as `journal-200-header-backup.journal.0`.

## Result

Champion `fb311c-gen20` over 9Qumalaqv2, `movetime=1000`, first 25 openings of the balanced suite, seed
`1048576*7300`, arena `--threads 1`
(`experiments/results/2026-10-14-ext-9q-champion-vs-9qumalaqv2-movetime1000.json`, `.tkn` gitignored).

| Quantity | Value |
|---|---|
| Pairs / games | 25 / 50 |
| Champion wins-draws-losses | 49-0-1 |
| Pentanomial (0, 0.5, 1, 1.5, 2 points per pair) | [0, 0, 1, 0, 24] |
| Pairs won 2-0 / split 1-1 / lost | 24 / 1 / 0 |
| Game score, Wilson 95 % | 0.98, lower bound 0.895 (Elo >= +372) |
| H0 Elo = 0, binomial on games | one-sided p = 4.5e-14, two-sided 9.1e-14 |
| Pair sign test | 24-0, p = 1.2e-7 two-sided |
| Forfeits | 0 |
| External-terminal / external-fallback markers | 0 / 0 |
| Endings | all 50 games at the 82-stone threshold |
| Wall time | 0.74 h (the resumed part) |

- The arena's pentanomial Elo is not finite (saturated match). Per the paper's convention (ii) the game score is
  reported with a Wilson interval.
- **The loss:** game 45 of 50, pair 23 of 25 (arena index 22), champion White, 57-82 after 188 plies, opening `43 98 78 34 67 56 78`. At ply 180 Black's row is empty with the champion to move (kazans 55-77, rows 30 and 0): under 9Qumalaqv2's rule the game ends there, 85-77 for the champion; under ours the side to move must sow, which feeds Black, who reaches 82. The opening of that pair (`43 98 78 34 67 56 78`) is not balanced for the champion: in its own book, built from 1,000,000-node searches, White's third move `78` is valued at −0.46 for White where `99` scores +0.07, and Black won both games of the pair, so the opponent converted the advantage the opening gave it. The decisive difference is that rule.
- **Sensitivities:** the adapter markers only flag a position where 9Qumalaqv2 itself is asked to move after its
  row-empty rule; they do not show that no game reached one. A replay of the `.tkn` through
  `python/alphazero-bridge/kazakh_rules.py` shows 48 of 50 games reach a row-empty position (47 of them one ply
  before the end; none in games 16 and 19). Sensitivity 1 (stopped there, scored by their rule) is 50-0-0;
  sensitivity 2 (pairs with such a game dropped) is empty, every pair containing one. No game needed an adapter
  fallback.
- **Legality (2026-10-16):** `tk-tools tkn check` on the match `.tkn` (the `tk-core` replay, which also compares
  each written result with the replayed outcome) accepts all 50 games. 9Qumalaqv2's own `perft` (depths 1-8) gives
  9, 73, 613, 5,199, 43,184, 360,035, 3,003,052 and 25,166,174 leaves, the paper's Appendix B values.
- **Idle re-run of pairs 20-25 (2026-10-16, a check, not a replacement):** the six openings
  (`experiments/batch/runs/ext-9q/rerun-20-25-openings.txt`, driver `rerun-20-25.sh`, same agents, `target/v1`
  build and clock, seed 1048576*7301), machine idle (load < 15 %, bot stopped): 12-0-0, pentanomial
  [0, 0, 0, 0, 6], 0 forfeits, 0 adapter terminals or fallbacks, 0.32 h. The opening of the loss
  (`43 98 78 34 67 56 78`) went 88-74 to the champion as White and 90-72 as Black. Result files:
  `experiments/results/2026-10-16-ext-9q-rerun-pairs20-25-movetime1000.{json,tkn}`.
- **Stop:** p-values are nominal under this data-dependent stop; the 15 pairs played after the cut alone are 29-0-1.
- **Load:** pairs 20-25 (1-based, the loss included) ran while cargo builds used 6 of 16 hardware threads in the
  background; the machine had spare cores.
- **N:** 25 of the registered 200 pairs (see Amendment).
