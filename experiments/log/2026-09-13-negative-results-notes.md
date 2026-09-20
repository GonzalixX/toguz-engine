# Negative results / notes

- **`greedy-eval` (default weights) is slightly worse than
  `greedy-capture`**: -18.8 Elo [-31.0, -6.6] in the round-robin, a small
  margin but with a CI that doesn't cross zero. `tk-eval::Weights`'s
  default weights (`kazan=100, row_stones=10, tuzdik=300`) aren't tuned; a
  depth-1 evaluation with these weights isn't enough to beat the simpler
  heuristic of maximizing the immediate capture. Not investigated further
  in this phase: `tk-eval` is explicitly a minimal baseline (see
  `docs/history/fase-1.md`) that Phase 2 replaces with the features from
  `docs/evaluation-features.md`.
- Phase 1's ladder (above) doesn't include any search agent: the three
  agents in that phase play at a look-ahead depth of 1 (or 0, for
  `random`), so their Elo figures mostly measure the quality of the static
  evaluation, not the search. Phase 2 (§"Phase 2 — `ab`", above in this
  same file) already adds the `ab` search agent and its own depth ladder.

