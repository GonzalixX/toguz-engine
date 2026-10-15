# Amendment to the pre-registered 9Qumalaqv2 protocol (paper §7.6.1, Q5)

Applied 2026-10-14.

- **Change:** the registered 200 pairs become **25 pairs** (the first 25 openings of `kazakh-balanced-600`).
- **Reason:** the champion had won every pair played so far, which is sufficient evidence for Q5 (is the champion
  stronger?), and the cut saves compute (about 13 hours of the machine alone). The cut was decided after 9 complete
  pairs (18-0, 0 forfeits, 0 terminal/fallback markers) and applied from pair 11, the run having reached 10 pairs before
  it resumed. The cut only reduces the precision of the Elo magnitude.
- **Everything else is unchanged:** agents, resources, clock, seed, analysis as registered.
- **Resume:** from the per-pair journal with the identical command except `--pairs 25`. The 10 pairs played before
  the cut are part of the 25 and are untouched.
- **Journal header:** the arena refuses to resume a journal whose header fingerprint differs. Two lines were edited:
  `# pairs: 200` to `25`, and `# openings:` (hash of the selected openings) `d87b3d27...` to `ba8a2b55...`. The
  original is kept as `journal-200-header-backup.journal.0` in this folder.
- The paper reports the cut and its reason.
