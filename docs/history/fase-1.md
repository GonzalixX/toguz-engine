# Phase 1 Plan — Arena and baseline agents

Reference: `docs/history/project-brief.md` §5 Phase 1, §4.2 (agent contract), §7 (methodology). ADRs that justify it: 0009 (agent contract and `Score`), 0010 (arena: pairing, pentanomial, SPRT, results). Phase 0 closed in `docs/history/fase-0.md`.

## Objective

A reproducible arena to measure any agent against any other, and three trivial agents to exercise it. At the end, `greedy-capture` beats `random` with a significant Elo and the JSON report proves it with its confidence interval; 10,000 fast games run without leaks or hangs.

## Scope

**In:**

- `crates/tk-core/src/agent.rs`: `Agent`, `Budget`, `AgentReport`, `Score` (ADR 0009). Only types and one trait; zero AI logic in `tk-core`.
- `crates/tk-eval`: minimal static evaluation (`evaluate(&Position, &Ruleset, &Weights) -> Score`, material + tuzdik). Base for `greedy-eval`; Phase 2 replaces it with the features from `docs/evaluation-features.md`.
- `crates/tk-agents`: `random` (seeded), `greedy-capture`, `greedy-eval`; registry and factory by name (`AgentSpec` → `Box<dyn Agent>`).
- `crates/tk-arena`: referee, openings, round-robin, gauntlet, statistics (pentanomial, Elo with CI, SPRT), concurrency, JSON report and games in TKN.
- `bins/tk-arena-cli`: launcher (`match`, `round-robin`, `gauntlet`, `sprt`).
- `experiments/ELO.md`, `experiments/results/` (small JSON files versioned; bulky TKN in `.gitignore`).
- Integration tests in `tests/` and arena benches in `benches/` if measurement is needed.

**Out:** search (Phase 2), TKP protocol (Phase 2; the adapter planned then for an external engine, Fairy-Stockfish, turned out not to apply — it doesn't implement `togyzkumalak`, see ADR 0013 and `docs/history/fase-2.md` §Deviations), clock with increment (`wtime/btime`; arrives with TKP), opening book (Phase 6), YAML experiment configs (§7.6; deferred until there's more than one kind of experiment — the results JSON includes the full config needed to reproduce it).

## Prerequisites

None new. Dependencies: `rand` is not used in production (own deterministic RNG, ADR 0010); `rayon` is already in the workspace. JSON serialization: see decision D3 below.

## Decisions consulted (CLAUDE.md §Reglas de trabajo) — approved 2026-09-13

- **D1** ✔ Add the public module `tk_core::agent` (`Agent` trait + types). Alternative: a separate `tk-agent` crate. `tk-core` recommended, because the brief defines the contract alongside the core's, all its types come from `tk-core`, and this way `tk-search`, `tk-agents` and `tk-arena` depend only downward (no `tk-agents` ↔ `tk-search` cycle).
- **D2** ✔ `Score` as `i16` in hundredths of a stone (usable range ±16,200 = ±162 stones). Natural unit from the brief with enough resolution for fractional weights.
- **D3** ✔ Results JSON written by hand (no `serde`). It's a single output format, flat, ~30 fields; an 80-line writer avoids a dependency with derive macros across the whole tree. If reading JSON/YAML is needed later (§7.6 configs), `serde` gets added then with its own ADR.

## Steps

Each step ends with fmt, clippy `-D warnings`, green tests and a conventional commit.

### Step 1 — Agent contract (`feat(core):`)

- `tk-core::agent`: `Score`, `Budget`, `AgentReport`, `Agent` (ADR 0009).
- Tests: `Score` saturating arithmetic, `from_stones`/`stones()`, ordering; `Budget::default()` is unlimited.

### Step 2 — Minimal evaluation and agents (`feat(agents):`)

- `tk-eval`: `Weights` with `Default`, `evaluate`. Symmetric: `evaluate(pos)` from the mover's point of view; `-evaluate` after a side change in the mirrored position.
- `tk-agents`: own deterministic RNG (SplitMix64/xoshiro, no dependency), `RandomAgent::new(seed)`, `GreedyCapture` (maximizes immediate capture, deterministic tie-break by seeded RNG), `GreedyEval` (depth 1 with `tk-eval`, same tie-break). `AgentSpec::parse("random:seed=7")` and `build(&AgentSpec) -> Box<dyn Agent>`.
- Tests: same seed → same game; `greedy-capture` picks `76`/`43`/… (captures 10) and never `19` in the opening; `greedy-eval` prefers winning over not winning in a whiteboard position; the factory rejects unknown names.

### Step 3 — Referee (`feat(arena):`)

- `Referee::play(rs, opening, white, black, tc) -> GameRecord`: applies the opening, alternates `choose`, validates legality, times moves, catches panics (`catch_unwind`), ends by `is_terminal` or by fault (`Forfeit::{IllegalMove, Timeout, Crash}`), produces a `Game` with full headers (agents, seed, opening, control, result, reason).
- Tests: a full `random` vs `random` game finishes and conserves stones; an agent playing an illegal move loses; an agent that `panic!`s loses; an agent that sleeps longer than `movetime + grace` loses on time; the opening ends up in the TKN.

### Step 4 — Openings, pairing and tournaments (`feat(arena):`)

- `Openings::random(rs, plies, count, seed)`: deterministic legal prefixes; `Openings::startpos()`.
- `Pairing`: every opening is played twice with swapped colors; a `Pair` is the statistical unit.
- `Tournament::{Match, RoundRobin, Gauntlet}` generate the list of pairs; run with `N` threads (`std::thread::scope` + atomic counter), agents built per thread from `AgentSpec`, each pair's seed derived from `(seed, index)`. Result independent of thread count.
- Tests: the same tournament with 1 and 4 threads produces identical games; round-robin of 3 agents generates the 3 pairings; a 1-vs-2 gauntlet generates 2.

### Step 5 — Statistics (`feat(arena):`)

- `Pentanomial` (five buckets per pair), `elo_from_score`, 95% CI by normal approximation over pentanomial variance, `Sprt { elo0, elo1, alpha, beta }` with LLR per ADR 0010 and early stop in `run`.
- Tests against known values: LLR of a given pentanomial table; Elo of `s = 0.5` is 0 with symmetric CI; CI narrows with more pairs; SPRT stops at H1 with a clearly favorable sample and at H0 with a neutral one.

### Step 6 — Report and CLI (`feat(arena):`)

- `Report` → JSON (own writer, ADR 0010) at `experiments/results/<name>.json`; TKN of all games at `experiments/results/<name>.tkn` (several games per file, separated by a blank line; check that `Game::from_tkn` supports it or add `games_from_tkn`).
- `tk-arena-cli match|round-robin|gauntlet|sprt --agent … --games N --openings-plies K --seed S --threads T --tc movetime=… | nodes=… | depth=… --out name`.
- `tk-tools tkn check` accepts multi-game files.
- Tests: the generated JSON is re-read with a minimal test parser and contains the required fields; `tkn check` validates the arena's file.

### Step 7 — Acceptance criterion and performance (`test:` / `perf:`)

- Run `greedy-capture` vs `random`, ≥ 2,000 pairs, and `sprt` with the default parameters; record it in `experiments/ELO.md` and save the JSON.
- Run 10,000 fast games (`random` vs `random`, `depth=1`) with 8 threads; check stable memory (RSS before/after via `verifier`) and no hangs; measure games/s and record it in `benches/RESULTS.md`.
- Round-robin of the three agents → first ladder in `experiments/ELO.md`.

### Step 8 — Documentation and closing (`docs:`)

- `README.md` (arena usage), `CLAUDE.md` (status, commands, architecture of the new crates), `docs/adr/README.md` (0009, 0010), addenda if anything deviated, `docs/history/fase-1.md` §Closing.

## Acceptance criteria (map)

| # | Brief criterion | Where it's checked |
| --- | --- | --- |
| 1 | `greedy-capture` > `random` with significant Elo and CI in the report | `experiments/results/fase1-greedy-capture-vs-random.json`, `experiments/ELO.md` |
| 2 | 10,000 games without leaks or hangs | Step 7, recorded in `benches/RESULTS.md` |
| 3 | Openings played twice with swapped colors | `crates/tk-arena/src/tournament.rs` |
| 4 | Pentanomial, Elo with CI, SPRT (`elo0=0, elo1=5, α=β=0.05`) | `tk-arena` unit tests, Step 5 |
| 5 | Configurable concurrency, deterministic seeds, JSON in `experiments/results/` | `crates/tk-arena/src/tournament.rs` (1 thread ≡ 4 threads), Step 6 |
| 6 | Referee: clock, illegal moves, crashes, TKN | `tk-arena` unit tests, Step 3 |

## Risks

- **`movetime` variance on Windows** (timer resolution, competing threads): a time loss with a small grace period can give false positives. Mitigation: a generous default grace period (50 ms), and reproducible experiments run by nodes/depth (§7.2).
- **`catch_unwind` with `panic = "abort"`** catches nothing. Mitigation: the workspace doesn't change the panic profile; documented.
- **Pentanomial with empty buckets** (zero variance early in an SPRT). Mitigation: ADR 0010 regularization.
- **Multi-game TKN files**: Phase 0's parser was written for a single game. Mitigation: check in Step 6 and add a clear separator.

## Closing (2026-09-13)

The six acceptance criteria from the §Acceptance criteria map are met:

| # | Criterion | Status | Evidence |
| --- | --- | --- | --- |
| 1 | `greedy-capture` > `random` with significant Elo and CI | Met | `experiments/results/fase1-greedy-capture-vs-random.json` (Elo +647.4 [+615.7, +685.8], 2000 pairs), `experiments/ELO.md` |
| 2 | 10,000 games without leaks or hangs | Met | `experiments/results/fase1-10k-random.json`, `benches/RESULTS.md` §Arena (Phase 1): 212,000 games/s, 168 MB peak over 10,000 games, no hangs |
| 3 | Openings played twice with swapped colors | Met | `Pairing` in `crates/tk-arena/src/tournament.rs`, unit tests in the same file |
| 4 | Pentanomial, Elo with CI, SPRT (`elo0=0, elo1=5, α=β=0.05`) | Met | `crates/tk-arena/src/stats.rs` (unit tests), `experiments/results/fase1-sprt-greedy-capture-vs-random.json` |
| 5 | Configurable concurrency, deterministic seeds, JSON in `experiments/results/` | Met | `crates/tk-arena/src/tournament.rs` (1 thread ≡ N threads), `experiments/results/*.json` |
| 6 | Referee: clock, illegal moves, crashes, TKN | Met | `crates/tk-arena/src/referee.rs` (`Forfeit::{IllegalMove, Timeout, Crash}`), `experiments/results/*.tkn` |

### Commits per step

| Step | Commit | Summary |
| --- | --- | --- |
| Prerequisite (plan, ADR 0009-0010) | `3b5c9a1` | docs: plan de la fase 1 y ADR 0009 (contrato de agente, Score) y 0010 (arena y estadística) |
| 1 — Agent contract | `49340d8` | feat(core): contrato de agente (Agent, Budget, AgentReport, Score) según ADR 0009 |
| 2 — Minimal evaluation and agents | `e98bc37` | feat(agents): tk-eval (evaluación material mínima) y tk-agents (random, greedy-capture, greedy-eval, fábrica por nombre) |
| (TKN extension needed for step 3, see deviations) | `8fedd1e` | feat(core): adjudicación de partidas y cabeceras libres en TKN (addendum ADR 0008) |
| 5 — Statistics | `5a9a05e` | feat(arena): estadística pentanomial, Elo con IC y SPRT (ADR 0010) |
| 3 and 4 — Referee, openings, pairing and tournaments | `9c9a7b2` | feat(arena): árbitro con faltas, aperturas aleatorias, pares con colores intercambiados y torneos concurrentes |
| 6 — Report and CLI | `508f277` | feat(arena): informe JSON, TKN multipartida y tk-arena-cli (match, round-robin, gauntlet, SPRT) |
| 7 — Acceptance criterion and performance | `c0dcfa8` | test: resultados de la fase 1 (greedy-capture vs random, SPRT, round-robin, 10.000 partidas) |
| (bug fix found while reviewing the TKN, see deviations) | `673622a` | fix(agents): mix() aplicaba el finalizador sin el incremento (mix(0) == 0, semillas de pares colisionaban); tkn check --quiet |
| 7 — Results regenerated after the fix | `4e5d65f` | test: resultados de la fase 1 regenerados con el RNG corregido |
| 8 — Documentation and closing | (this commit) | docs: cierre de la fase 1, escalera de Elo, arena en RESULTS.md, README y CLAUDE.md actualizados |

### Deviations from the plan

- **`tk-core`'s TKN had to be extended** (`8fedd1e`): Phase 0 wrote TKN for a single game with fixed headers; the arena needs explicit fault adjudication (`Termination::{IllegalMove, Timeout, Crash}` or equivalent) and free-form headers (`White`, `Black`, `Seed`, `Pair`, etc., ADR 0010) that Phase 0 didn't foresee. Added as an addendum to ADR 0008, not as a new ADR. `Game::from_tkn_all` was also added to read multi-game files (the risk this same plan anticipated), where `Game::from_tkn` remained valid for a single-game file.
- **Seed bug in `tk-agents::rng::mix`** (`673622a`): `mix(0) == 0` because SplitMix64's finalizer was applied without first adding the increment, so two pairs with different base seeds but `spec_seed = 0` (the default value of every `AgentSpec` without `seed=`) collided into the same move sequence. Found by manually reviewing the TKN of an already-generated result (several identical games between pairs that should have been different), not by a failing test. Fixed, and **all Phase 1 results were regenerated** (`4e5d65f`) after the fix; the figures cited in `experiments/ELO.md` and `benches/RESULTS.md` are the regenerated ones.
- **The review added per-seat seeds** (`SeedWhite`/`SeedBlack` in the TKN headers, instead of a single `Seed` per game) and `White`/`Black` headers with the agent's full spec (not just the name), so an arena TKN is self-contained and reproducible without the JSON that accompanies it.
- **`experiments/ELO.md` already existed** (empty file with a note) before this plan; this closing is its first real entry.
- **There is no separate `sprt` subcommand in `tk-arena-cli`**: the plan (Step 6) drew it as a fourth subcommand (`match|round-robin|gauntlet|sprt`); the real implementation is a `--sprt` option (plus `--elo0/--elo1/--alpha/--beta`) on `match`, `round-robin` and `gauntlet`, so that any tournament can stop by SPRT and not just a standalone match. Documented this way in `README.md` because it's what the binary accepts today; no ADR has been opened for this CLI detail.
