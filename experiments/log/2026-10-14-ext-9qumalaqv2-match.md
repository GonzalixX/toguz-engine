# 2026-10-14 — Champion against 9Qumalaqv2 (paper §7.6.1, Q5): protocol, pilot, amendments, status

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
  is stopped for the match (`experiments/batch/runs/bot-long/stop`) and restarted by the driver at the end.
- **Driver:** `experiments/batch/runs/ext-9q/match.sh` (then `match25.sh`, below), launched with PowerShell
  `Start-Process` so it survives restarts of the desktop app; live score `experiments/batch/runs/ext-9q/score.sh`.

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

## Amendments (full text: `experiments/batch/runs/ext-9q/AMENDMENT.md`)

1. **Withdrawn, never applied:** a switch to a fresh SPRT on new openings was written after 8 pairs and withdrawn by
   Gonza within minutes; the fixed-N run was stopped for about two minutes and resumed from its per-pair journal.
2. **Applied:** the registered 200 pairs were cut to **25 pairs** (the first 25 openings) by Gonza, to save about
   13 hours, after 9 complete pairs (18-0). Q5 (is the champion stronger?) was already decided by any sequential rule;
   the cut changes only the precision of the magnitude (with every game won, a 95 % Wilson lower bound of about
   +450 Elo at 50 games against about +800 at 400). To resume, the journal's header fingerprint was edited in two
   lines only (`# pairs: 200` → `25`, and the `# openings:` hash of the selected first-N lines,
   `d87b3d27…` → `ba8a2b55…`); a copy of the original journal is kept; the 10 completed pairs are untouched. Two
   relaunch attempts stopped at the fingerprint check without playing, and each time the driver restarted the
   PlayStrategy bot for a few minutes (no game was started); it was stopped again before the match resumed.

## Result

Pending (25 pairs; expected around 21:50 local on 2026-10-14). Analysis as registered: score under our referee with
pentanomial Elo and 95 % interval, H0 Elo = 0 two-sided at 0.05; sensitivity 1 (games re-adjudicated under their
row-empty rule), sensitivity 2 (pairs with such a game excluded); forfeits, repetition/cap endings and adapter
markers reported.
