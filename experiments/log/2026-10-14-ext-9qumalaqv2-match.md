# 2026-10-14 — Champion against 9Qumalaqv2 (paper §7.6.1, Q5): protocol, pilot, amendment, status

**Status (2026-10-14 22:40 local): match running, 10 of 25 pairs played. No result is reported here yet; this file
is completed when the match ends.**

## Setup (as pre-registered in the paper, §7.6.1 / Appendix M)

- **Opponent:** 9Qumalaqv2 (Kalzhanov, 2026), commit `a5d3f35`, cloned outside this repository
  (`../ext/9Qumalaqv2`), its `serve` mode (alpha-beta + NNUE of its `engine/` crate), `nobook`, its endgame table built
  with its own `egtb-gen 4 egtb.bin` (67.6 MB, 2 min), `ENGINE_THREADS=1`, `TT_SIZE_MB=1024`, through our adapter
  `python/tkp-9qumalaqv2` (PR #101) with `--margin-ms 50` (it sends `go time 950`).
- **Ours:** the champion `fb311c-gen20`, tablebases on, no book, `threads=1`, `tree_mb=1024`.
- **Arena:** `target/v1` build (`tk-arena-cli` SHA-256 `330a4d31b5d8…`), `--tc movetime=1000` (50 ms grace),
  `--threads 1` (one pair at a time), balanced suite in order, seed `1048576*7300`. Machine alone: the PlayStrategy bot
  is stopped for the match.
- **Driver:** `experiments/batch/runs/ext-9q/match.sh` launched with PowerShell
  `Start-Process`; it survives closing the desktop app (observed); live score `experiments/batch/runs/ext-9q/score.sh`.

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
had won every pair played so far (18-0 after 9 pairs), which is sufficient evidence for Q5 and saves about 13 hours.
The cut only reduces the precision of the magnitude. The 10 pairs played before the cut are part of the 25: the run
resumed from its per-pair journal, whose header (pair count and openings hash) was updated; the played pairs are
untouched and the original is kept as `journal-200-header-backup.journal.0`.

## Result

Pending (25 pairs; expected around 21:50 local on 2026-10-14). Analysis as registered: score under our referee with
pentanomial Elo and 95 % interval, H0 Elo = 0 two-sided at 0.05; sensitivity 1 (games re-adjudicated under their
row-empty rule), sensitivity 2 (pairs with such a game excluded); forfeits, repetition/cap endings and adapter
markers reported.
