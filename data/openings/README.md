# Opening suite files

Fixed suites of opening positions for arena measurement (roadmap 1.10),
used with `tk-arena-cli match --openings <file>` instead of
`--opening-plies`'s random draws. Written by `tk-tools opening-suite
generate`/`opening-suite select` (`docs/cli.md`).

## File format

A UTF-8 text file, one opening per line:

```
<moves in the standard two-digit notation, space-separated> ; <White value, 4 decimals>
```

- Lines starting with `#` are comments (a header block, always written by
  `generate`/`select`, recording provenance): the generator's own command
  line, the net file's name and SHA-256, the node budget, the seed, and
  the date; `select` appends one more `#` line recording the band and
  source file it filtered from.
- Blank lines are ignored.
- The move sequence (everything before the first `;`) is in the same
  notation `tk-core`'s `Position::move_to_notation`/`parse_move` use
  everywhere else in this workspace (e.g. `76 43x 21`); an empty sequence
  (no tokens before `;`) is the initial position itself.
- Everything from `;` onward is provenance, not read back by
  `tk-arena-cli`: the White-perspective value the generator's search gave
  that opening (`[-1, 1]`, `AzAgent`'s own `completedQ`
  — `GumbelInsight::best_value`, the value that actually reflects the
  search's node budget, `1.0` for a proven win — never the network's raw,
  budget-independent `root_value`), used only by `opening-suite select` to
  filter by how balanced or unbalanced each opening is.
- Opening `i` (the file's `i`-th non-comment, non-blank line, 1-based) is
  used for pair `i` in `tk-arena-cli match --openings`: both colours, same
  as a random opening.

## How a suite is built

1. `tk-tools opening-suite generate` draws random legal opening candidates
   (distinct by Zobrist key, never terminal, each candidate's own length
   drawn uniformly from `--min-plies..=--max-plies`) and searches each one
   with a real `az` agent at a fixed node budget, writing every candidate
   with its White-perspective value.
2. `tk-tools opening-suite select` reads that file and keeps the lines
   whose `|value|` falls in a chosen band, optionally truncated to the
   first `N` matching lines. A **balanced** suite (`--min-abs 0
   --max-abs 0.10`, say) and a **moderately unbalanced** one
   (`--min-abs 0.15 --max-abs 0.40`) are both produced this way from the
   same generated file, by running `select` twice with different bands.

Both steps are deterministic given the same seed, node budget and network:
`generate`'s own output is byte-identical for any `--threads` count.

## Provenance

`tk-arena-cli match --openings <file>` records the file's path and its own
SHA-256 in the report's `config.openings_file` field, so a measurement can
always be traced back to the exact suite (and, transitively, the exact
network and search budget) that produced it. Elo measured on a suite and
Elo measured on random `--opening-plies` openings are different scales and
must never be chained together (ADR 0019 addendum, roadmap 1.10).
