# ADR 0010 — Arena: referee, pair-based scheduling, pentanomial, SPRT, and results format

- **Status:** Accepted
- **Date:** 2026-09-13
- **Phase:** 1

## Context

Brief §5, Phase 1 requires a referee with a clock and forfeits,
round-robin and gauntlet, each opening played twice with colors
swapped, Elo with a confidence interval, pentanomial statistics, SPRT
(`elo0 = 0`, `elo1 = 5`, `α = β = 0.05`), configurable concurrency,
deterministic seeds, and results in `experiments/results/*.json`. The
formulas, the unit of reproducibility, and the format need to be
spelled out.

## Decision

### Referee

- The unit of work is the **game**:
  `Referee::play(rs, opening, white, black, tc)`. It applies the
  opening, alternates `Agent::choose` with the `Budget` derived from
  the time control, validates every move against `legal_moves`, times
  each `choose`, and catches panics with `std::panic::catch_unwind`.
- Forfeits (`Forfeit`): `IllegalMove`, `Timeout` (`choose` time >
  `movetime + grace`, grace 50 ms by default), `Crash` (panic). A
  forfeit is a loss for the offender; the game records the reason.
  With no `movetime` there is no loss by time.
- Phase 1's time controls: `movetime`, `nodes`, `depth` (a fixed
  `Budget` per move). The clock with base and increment
  (`wtime/btime`) arrives with TKP (Phase 2), because time management
  then belongs to the engine.
- Every game is saved as a `Game` with headers: `White`, `Black` (agent
  spec), `Result`, `Termination`
  (`threshold|board-empty|atsyrau|max-plies|illegal-move|timeout|crash`),
  `Opening` (moves), `TimeControl`, `Seed`, `Pair`, `Ruleset`.

### Openings and pairs

- An opening is a legal prefix of `K` half-moves. Phase 1: deterministic
  random prefixes (`Openings::random(rs, K, n, seed)`), or `startpos`
  (`K = 0`). Random prefixes are not balanced; this is compensated by
  color swapping, and the balanced book is Phase 6's job.
- **Pair**: the same opening played twice, with colors swapped. The
  pair is the statistical and reproducibility unit: pair `i`'s seed is
  `splitmix64(seed ⊕ i)`, from which the agents' seeds for each game
  are derived. Pairs run on `T` threads that pull indices from an
  atomic counter and build their own agents; results are stored by
  index, so **the report is identical with any `T`** as long as the
  agents are deterministic by seed (fixed-time ones are not).
- Tournaments: `Match(A, B)`, `RoundRobin([A…])` (all unordered pairs),
  `Gauntlet(A, [B…])`. Each pairing plays `n` pairs.

### Statistics

Per A–B pairing, with A as white in the pair's first game:

- **Pentanomial**: the pair's bucket = (A's points in game 1 + game 2)
  ∈ {0, ½, 1, 1½, 2}; normalized to a per-game score `x ∈ {0, ¼, ½, ¾, 1}`.
  With `N` pairs and frequencies `n_i`: `s = Σ n_i x_i / N`,
  `var = Σ n_i x_i² / N − s²` (variance **per pair**).
- **Elo**: `elo(s) = −400·log10(1/s − 1)`. 95% CI: `s ± 1.96·√(var/N)`
  transformed through `elo`. With `s ∈ {0, 1}` the Elo is infinite and
  is reported as such.
- **SPRT** (logistic GSPRT with normal approximation, the Fishtest
  formula): `s0 = 1/(1+10^(−elo0/400))`, `s1` analogous,
  `LLR = N·(s1 − s0)·(2s − s0 − s1) / (2·var)`. Bounds `ln(β/(1−α))`
  (accepts H0) and `ln((1−β)/α)` (accepts H1). Regularization: if any
  bucket is zero, `10⁻³` is added to each bucket before computing `s`
  and `var`. SPRT is checked at the end of every pair and stops the
  tournament as soon as it crosses a bound; `max_pairs` is the safety
  stop.

### Results

- `experiments/results/<name>.json`, written with an in-house
  serializer (no `serde`, see plan D3):
  `{ "config": {...everything needed to reproduce the run...}, "matches": [ { "a", "b", "pairs", "pentanomial": [n0..n4], "score", "elo", "elo_ci95": [lo, hi], "wins", "draws", "losses", "forfeits": {...}, "sprt": { "llr", "lower", "upper", "decision" } | null } ], "games_file", "elapsed_s", "games_per_s" }`.
  Infinite values are written as `null` with the field
  `"elo_infinite": true`.
- `experiments/results/<name>.tkn`: all games, separated by a blank
  line, with a `Pair` header to group them. Bulk `.tkn` files go in
  `.gitignore`; the small JSON files are versioned.
- `experiments/ELO.md` is updated by hand with every result that moves
  the ladder (brief §7.4).

## Consequences

- Every strength comparison in the project uses pairs with swapped
  colors and is reported in pentanomial form; a table of loose games is
  not a valid result.
- Seed-based reproducibility is guaranteed for deterministic agents;
  time-based controls only serve to confirm that an improvement
  "survives its real cost" (brief §7.2).
- Adding a clock-based time control, an opening format from a book, or
  changing the LLR formula is recorded as an addendum here or in a new
  ADR.

## Addendum (2026-09-13) — `--sprt-min-pairs`: the LLR would explode with samples of 2 pairs

- **Bug.** The regularization in `Pentanomial::score_and_variance`
  described above (adding `10⁻³` to each bucket when one is empty)
  drives the variance almost to zero when the sample is tiny and very
  one-sided. With just 2 pairs (4 games, a double loss in both, bucket
  `[2,0,0,0,0]`) the LLR would shoot to values like −7.7, well below
  the lower bound, and `Sprt::status` would decide `AcceptH0` with
  insufficient evidence. This was observed in the SPRT of the "pit 3"
  hypothesis from Step 9 (`fase2-sprt-eval-tuzdik-arena.json`, see
  `experiments/ELO.md`).
- **Fix** (commit `ea450f7`). `Sprt` gains a `min_pairs` field (`u64`,
  default `200`, exposed as `--sprt-min-pairs` in `tk-arena-cli` and as
  `min_pairs` in `report.rs`'s configuration JSON). `Sprt::status`
  still computes the LLR with the §Statistics formula unchanged, but
  the decision is forced to `SprtDecision::Continue` while
  `p.pairs() < min_pairs`, however extreme the computed LLR is; with
  `min_pairs = 0` the previous behavior is recovered (used in
  `crates/tk-arena/src/stats.rs`'s regression tests).
- **Rerun of the affected SPRT.** The "pit 3" hypothesis match
  (`ab:hash=16,eval=eval-tuzdik-arena.yaml` vs `ab:hash=16`,
  `nodes=20000`) was rerun without SPRT at a fixed 1000 pairs (2000
  games): **+28.6 Elo** [+15.7, +41.5], 95% CI that does not cross
  zero — the opposite result from the original `H0` and consistent
  with Step 9's final reading. Figure and file
  (`experiments/results/fase2-eval-tuzdik-arena-1000.json`) verified in
  `experiments/ELO.md` (section "Step 9 — evaluation tuning").
