# 9qum.com AI, level I: registration (2026-10-16, before the run)

- Opponent: 9qum.com's AI at level `i` ("I разряд", 90 simulations, as served: the server picks its own move with the level's `mix`/`drop` randomisation and its book; net version recorded per game). Played through `python/qum-match` with the owners' permission.
- Our side: `tk-engine` v1 (fb311c-gen20 + book + tablebases, fb36-res3 at >= 1 s), `movetime=1000`, `Threads 1`, `TreeMB 1024`, repetition draw on.
- Design: 20 pairs, each two games from the initial position with colours swapped. Our referee's rules decide every game; the server's result is recorded beside it.
- Analysis: headline per-game score with its Wilson 95 % interval (as Elo bounds) over complete pairs; the pentanomial is secondary. Descriptive (not a confirmatory family). Context: 9Qumalaqv2 reports 14-2-32 against this level (its own design note), and lost 1-49 to our champion.
- Stopping: none (all 20 pairs). A systematic rules mismatch aborts the run and is reported.
- Machine: PlayStrategy bot stopped during the run (our side plays under `movetime`).
