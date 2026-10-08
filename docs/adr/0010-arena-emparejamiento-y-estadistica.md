# ADR 0010 — Arena: referee, pair-based scheduling, pentanomial, SPRT, and results format

- **Status:** Accepted
- **Date:** 2026-09-13
- **Phase:** 1

## Current status (2026-09-20)

Referee, pair-based scheduling, the pentanomial/Elo/SPRT formulas, and
the results format stand as written. The 2026-09-13 addendum adds
`Sprt::min_pairs` (default 200) after a 2-pair sample drove the LLR to
a false H0. The 2026-09-20 addendum gives up this ADR's "T threads and
1 thread play identical games" guarantee for the shared evaluation
queue (roadmap item 1.8 at the time): above one thread, games are
reproducible only statistically; `--threads 1` must stay bit-exact.
Gonza decided later the same evening (dated addendum below) that the
queue stays parked behind in-process inference (roadmap item 2.1): this
ADR's identical-games guarantee is not given up, and the earlier
addendum is the decision on record only if the queue is ever built.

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
  `experiments/log/2026-09-13-phase2-ab-classical-search.md` (section
  "Step 9 — evaluation tuning").

## Addendum (2026-09-20) — the identical-games invariant is given up for the shared evaluation queue, with one guarantee kept

Gonza's decision, 2026-09-20: build the shared evaluation queue (roadmap
1.8) and accept what it costs. This addendum records exactly what is being
given up, because the shorthand it was agreed under — "some precision in
the seventh decimal" — names the cause and understates the effect.

**What this ADR guaranteed.** Running a tournament with `T` threads and
with 1 thread produced *exactly* the same games: same moves, same results,
same Elo. `--threads` was purely a speed control.

**Why the queue breaks it.** Today each concurrent game owns its ONNX
session and evaluates alone. The queue has all games share one session: a
batch is whatever requests happen to be waiting when a server thread pops
it. So game A's positions might be evaluated alongside B and C on one run
and alongside D and E on the next, decided by microseconds of scheduling.
A matrix multiply over 30 positions and one over 90 do not produce
bit-identical rows for the same position — different kernel, different
summation order, differences around the seventh decimal.

**And that is the cause, not the effect.** Those differences are
irrelevant except when two moves are nearly tied at the root, where they
flip which one is chosen, and from there the game diverges completely. So
the real consequence is:

- **Re-running an experiment no longer reproduces it.** The same command
  with the same seed gives slightly different games and a slightly
  different Elo.
- **A game cannot be replayed to ask why the engine played something.**
- **Any test asserting exact games becomes flaky**, which is how a rarely
  taken path rots unnoticed.

**What is *not* lost, and is why the trade is acceptable.** Statistical
validity is untouched. Elo figures are averages over hundreds of games and
the perturbation is symmetric — it favours neither side, and it is far
smaller than the sampling noise any of these measurements already carries.
The seed still governs the openings and the per-seat agent seeds; what it
stops governing is the float arithmetic underneath.

**The guarantee that has to survive, and it is a requirement of this
decision, not a nicety: `--threads 1` stays bit-exact.** With a single game
in flight there is nothing to batch across, so the queue must degenerate to
today's behaviour rather than merely usually doing so. That costs nothing
and it buys back the two things worth keeping: a suspicious game can always
be replayed deterministically, and tests that need exact games have a mode
that provides them. Any implementation of roadmap 1.8 that does not hold
this has not implemented the decision.

**What replaces the invariant**, and belongs in `CLAUDE.md` in its place:
*the pair is still the unit (same opening, colours swapped), and
`--threads 1` still reproduces exactly; above one thread, games are
reproducible only statistically.*

## Addendum (2026-09-20, later) — the queue stays parked; the identical-games invariant is not given up

Gonza's decision the same evening, closing the item `docs/roadmap.md`
§7 listed as his call: the shared evaluation queue (former roadmap
1.8) stays parked behind in-process inference (roadmap 2.1), as the
day's rewrite of the roadmap already had it in §9. This supersedes the
addendum above's "build it and accept the cost" framing — that framing
was itself superseded within the same day, before anything was built.

Nothing in this ADR is given up. `--threads T` and `--threads 1`
continue to produce byte-for-byte identical games, exactly as this
ADR's referee decision specifies; there is no shared session across
concurrent games, so there is nothing to batch and no float-arithmetic
ordering to diverge on.
The addendum above stays on record as what would have to hold — in
particular, `--threads 1` staying bit-exact — if the queue is ever
built instead of superseded by 2.1.

## Addendum (2026-09-24) — the per-seat seed reaches engines behind TKP

Roadmap §5, approved by Gonza on 2026-09-20. `tk-engine` exposes a TKP
option `Seed` (a full `u64`; default 0, so an engine that is never sent it
behaves exactly as before). It seeds the `az` agent behind `NetFile` and
survives `NetFile`/`TbPath`/`BookFile` rebuilds and `newgame`, in either
`setoption` order. It does **not** seed the engine-level opening book,
which stays on `BookSeed`: changing that would change every existing
`BookFile` arena run, a default change nothing has measured.

The arena's `build_agent` sends each `tkp` seat its per-seat seed as
`Seed`, the same seed an in-process agent in that seat receives. An
explicit `Seed` in the `tkp:` spec wins. An engine that answers the
automatic `Seed` with its unknown-option rejection keeps playing (older
engines, third-party engines); any other rejection fails the game, as any
explicit option does. Seats are still built per game from seeds that
depend only on the pair index, so `--threads T` keeps reproducing
`--threads 1` byte for byte.

## Addendum (2026-09-27) — a fifth `Termination` token: `repetition`

ADR 0023 adds `Termination::Repetition` (a threefold repetition of the
same Zobrist key, checked by `Game::outcome`): the referee's own
`Game::outcome`-based end-of-game check (already in place, this ADR's
own `play_game`) picks it up with no referee change needed, so an arena
game can now also end with `Termination` written as `repetition` in the
TKN header this ADR's "results format" section documents. `Result`
becomes `1/2-1/2` for it, same as any other draw.

## Addendum (2026-10-08) — resumable matches (pair journal)

A power cut on 2026-10-08 killed an 8.7 h `movetime=1000` match at 81/100
pairs; the report was only written at the end, so everything was lost.
Every match `tk-arena-cli` reports now journals each finished pair
(`<results-dir>/<name>.journal.<k>`, `crates/tk-arena/src/journal.rs`)
and re-running the identical command resumes from it. The pair stays the
unit: replayed pairs enter the pentanomial and the SPRT in index order
exactly like fresh ones, so this ADR's identity claim extends to resumed
runs — a fixed-node match resumed at any point, with any `--threads`,
produces the same report and games as an uninterrupted one (tested). Under
a clock, resumed pairs are independent samples like any other; the report
says how many were replayed (`resumed_pairs`). The fingerprint includes
the executable's and the agents' files' hashes, so a rebuilt binary or a
changed net never mixes into a half-played match.
