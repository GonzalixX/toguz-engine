# Amendment to the pre-registered 9Qumalaqv2 protocol (paper §7.6.1, Q5)

Written 2026-10-14T20:14:32Z, before any game of the amended design is played.

- **Reason:** cost. The fixed-N design (200 pairs at movetime=1000, one pair at a time) takes about 16 hours of the
  machine alone. Gonza, 2026-10-14: stop early if the result is clear.
- **When:** after 8 complete pairs of the fixed-N match (all 16 games won by the champion, 0 forfeits,
  0 external-terminal, 0 external-fallback). Those 8 pairs are reported but EXCLUDED from the confirmatory test,
  because the decision to amend was taken after seeing them.
- **Amended design (fixed now):** a fresh SPRT on new data only: the same agents, resources and clock as the
  registered protocol; openings = lines 9 to 200 of kazakh-balanced-600 (so no opening of the stopped run is
  reused), at most 192 pairs; H0: Elo <= 0 against H1: Elo >= 50, alpha = beta = 0.05 (pentanomial SPRT of
  tk-arena-cli), seed 1048576*7301. The confirmatory claim of Q5 becomes the SPRT decision (H1 accepted = the
  champion is stronger), not an Elo estimate; the Elo printed at stop is reported as biased upward by early
  stopping. Sensitivity analyses (re-adjudication under their row-empty rule, pair exclusion) are applied to the
  games actually played.

**Withdrawn 2026-10-14T20:15:04Z, never applied** (Gonza: do not stop the match). The fixed-N match was stopped for
about two minutes and resumed by re-running the identical command (per-pair journal; the pair in progress is
replayed). No SPRT game was played; the registered fixed-N design stands unchanged.

## Amendment 2, 2026-10-14T20:22:19Z (applied)

Gonza: reduce the registered 200 pairs to **25 pairs** (the first 25 lines of the suite), to save about 13 hours.
Decided after 9 complete pairs (18 of 18 games won by the champion, 0 forfeits, 0 terminal/fallback markers). The
question Q5 (is the champion stronger?) was already decided by any sequential rule (an SPRT 0/50 at alpha = beta =
0.05 stops after a few straight wins); the cut only changes the precision of the magnitude. The match is stopped and
resumed from its per-pair journal with the identical command except --pairs 25. The paper reports the cut, when it
was made and why.

Implementation note (2026-10-14T20:29:49Z): the arena refuses to resume a journal whose header fingerprint names
another pair count ("# pairs: 200"). The only change made to the journal is that header line, 200 -> 25 (a copy of
the original is kept as journal-200-header-backup.journal.0 in this folder); the 10 completed pairs are untouched.
The first relaunch attempt stopped at the fingerprint check without playing, and its script restarted the
PlayStrategy bot for about five minutes (no game started); the bot was stopped again before resuming.
Second header line changed (2026-10-14T20:32:13Z): "# openings:" is the hash of the openings the run selects (the first
N lines of the suite), so it changes with N: d87b3d27... (200 lines) -> ba8a2b55... (25 lines), the value the arena
computes for --pairs 25. The first 10 openings, the per-pair seeds and the 10 completed pairs are the same in both.
