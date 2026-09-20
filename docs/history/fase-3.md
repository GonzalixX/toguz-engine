# Phase 3 Plan — Endgame tablebases by retrograde analysis

Reference: `docs/history/project-brief.md` §5 Phase 3, §6 (machine environment: disk/memory intensive, not GPU). ADR that justifies it: 0014 (index, algorithm, format). Phase 2 closed in `docs/history/fase-2.md`.

## Objective

Bestemshi solved layer by layer by retrograde analysis as far as fits on the machine (with each layer's estimate documented before generating it, ADR 0014 D6), cross-checked against `tk-tools solve`; a tablebase probe integrated into `tk-search` with an Elo gain measured by SPRT; a documented file format with a checksum. Kozdatu and the full game are left designed (ADR 0014 already covers their index with tuzdik) but their actual generation is only undertaken if the machine budget allows it; if not, they remain explicit future work with their estimate.

## Scope

**In:**

- `crates/tk-tablebase`: canonical index (stone composition in pits × tuzdik state × turn, ADR 0014 D2), layer generator with fixed-point sweep (D4), read/write of the per-layer binary format (D5).
- `bins/tk-tools tablebase-stats`: layer size estimate without generating anything (D6), mandatory first step before generating any layer.
- `bins/tk-tbgen`: offline generation of a layer or a range of layers, with progress and an option to resume after interruption (a layer can take hours).
- `tk-search::Searcher::probe_tablebase`: stops being a stub; loads solved layers by path (the `ab` agent's `TbPath` option, like `EvalFile`) and queries them during search when the position's stones-in-play count falls within what's loaded.
- `docs/tablebase-format.md`: file format, index function and its inverse, checksum.
- `experiments/tablebases/` (not versioned, like `experiments/corpus/`) and an entry in `docs/history/fase-3.md` §Closing with the table of solved layers and their real size.

**Out:** NNUE (Phase 4), neural self-play (Phase 5), move inversion in `tk-core` (only if ADR 0014's D4 proves impractical and an addendum opens), full 9×9 game generation if D6 determines it doesn't fit (documented and stopped, as the brief expressly requires).

## Prerequisites

No new dependency in production (own binary format, no `serde`; same criterion as D6/D12 from previous phases). `tk-tablebase` doesn't depend on `tk-eval` nor on `tk-search` (avoids cycles, ADR 0014 D1); `tk-search` does depend on `tk-tablebase`.

## Decisions already made (ADR 0014, accepted 2026-09-14, without prior discussion with Gonza per the session's explicit instruction — review if something doesn't add up)

See `docs/adr/0014-tablas-de-finales-por-analisis-retrogrado.md` for detail. Summary: layers by stones in play, key without kazans (D2), sweep with a fixed point within a layer instead of predecessor lists (D4, because `tk-core` doesn't expose move inversion), indexed binary file (not `HashMap`) with checksum (D5), mandatory measurement before generating each layer (D6), cross-check against `tk-tools solve` (D7).

## Steps

Each step ends with fmt, clippy `-D warnings`, green tests and a conventional commit.

### Step 0 — Plan and ADR (`docs:`)

This plan and `docs/adr/0014-...md` (done). Update `docs/adr/README.md`.

### Step 1 — Index and file format (`feat(tablebase):`)

- `crates/tk-tablebase`: canonical index function for Bestemshi first (no tuzdik, D2), with its inverse; bijection tests (every index decodes to a valid composition of `s` stones over 10 pits and returns to the same index) over small exhaustive layers and large layers by random sampling with a fixed seed.
- Reading/writing the layer format (D5): header, CRC32 checksum (or similar, no heavy dependency — check whether `crc32fast` is already in the dependency tree via another crate before adding it; if not, a hand-written table-based CRC32 is ~20 lines, same as ADR 0012 D6's weights parser). Round-trip and corruption-detection tests (flipped bit → checksum fails).
- `docs/tablebase-format.md`.

### Step 2 — `tablebase-stats`: measure before generating (`feat(tools):`)

- Closed-form combinatorial bound per layer (formula, without generating anything) for any `ruleset`/`s`.
- Estimate of truly reachable positions: bounded BFS/DFS by time/memory budget from the starting position forward, grouping by layer as it's visited (a position reachable in layer `s` is discovered by sowing from a position of a layer `≥ s`); document in the report itself that it's a lower bound (not every reachable position is visited if the BFS is cut short).
- Output: a per-layer table with combinatorial bound, reachable estimate, estimated bytes (`2 · entries` for `i16`), and a "fits" / "doesn't fit" verdict against `--budget-mb`/`--budget-disk-mb` (defaults 8192/51200, ADR 0014 D6).
- Run for all of Bestemshi and record the real result in this file, §Closing, before generating any layer.

**Real result (2026-09-14, `tk-tools tablebase-stats --ruleset bestemshi`, default budget 8192 MiB RAM / 51200 MiB disk):** of the 51 layers (`s = 0..50`), layers **`s = 0..40` fit** (up to 7.65 GiB for the largest); layers **`s = 41..50` don't fit** (9.33 GiB to 46.81 GiB, `DOESN'T FIT` verdict), confirming the corrected figure from ADR 0014's addendum (`layer_len(5, 50) = 25,131,342,522`, ≈ 46.81 GiB). Step 3 can generate and verify the 41 layers that fit (`s = 0..40`); the remaining 10 layers stay documented as explicit future work (D6), not generated.

Unverified observation, empirical only (reachability BFS, short budget): no odd-`s` layer showed any visited position. This is consistent with Bestemshi starting at 50 stones (even) and the capture rule only removing stones from a pit with an even count, so the number of stones in play should stay even at all times — if confirmed, the 25 odd layers are unreachable and don't need to be generated or counted against the budget. Pending a formal proof (or an exhaustive enumeration of the small layers already covered by Step 1) before excluding them from Step 3 outright.

**Correction (2026-09-14, after implementing Step 3): the "fits" estimate above used the wrong bytes-per-entry figure.** `tablebase-stats` assumed `2 bytes/entry` (the on-disk size of an `i16`, D5), but `tk-tbgen` actually generating measures a real peak of **~230 bytes/entry** in memory during resolution (the in-memory fixed-point graph per layer, not the already-written final file). With the default 8 GiB budget, this leaves room up to `s ≈ 21`, not `s = 40` as believed. `tablebase-stats` (Step 2) hasn't yet been fixed to measure the real generation cost instead of the final on-disk size — pending.

### Step 3 — Layer generator: strongly connected components + local Jacobi (`feat(tablebase):`, `feat(tools):`)

Five rounds of attempts on the within-layer fixed-point algorithm, all documented in `docs/adr/0014-tablas-de-finales-por-analisis-retrogrado.md`'s addenda (read them if this step is picked back up): "improve-only" sweep (order-dependent), sweep with a full recompute (converges but to a wrong fixed point), full-layer Jacobi (same problem), predecessors + queue (the "oracle" itself was also order-dependent), and finally **strongly connected components (Tarjan) + synchronous value iteration seeded at 0, restricted to each component** — this last one, finally verified against genuinely independent references (Kosaraju and an attractor oracle, 1,600 random graphs, 0 discrepancies), is the correct algorithm (`crates/tk-tablebase/src/fixpoint.rs`, generic engine with no `tk-core`; `crates/tk-tablebase/src/solve.rs`, the connection with the game).

**The design flaw in the connection with the real game is fixed.** The synthetic kazan split that `solve_layer` used to build each position interacted with the win threshold and didn't match the real game from `s = 3` onward (the 2026-09-14 addendum to ADR 0014). The adopted solution — independent sub-problems by exact `kazan_blanco` within each layer, cutting to zero without building a graph as soon as a kazan reaches `win_threshold` — is implemented and verified (commit `05bd91a`, 2026-09-15; full detail in ADR 0014's 2026-09-15 addendum, the last one in the document, and in the "Current status" block at the start of that ADR). The 21 `.tbz` files from the previous round (old naming scheme, `<s>.tbz` without `kazan_blanco`, incorrect) remain on disk in `experiments/tablebases/bestemshi/` untouched by `tk-tbgen`, which neither reads nor writes them (the current generator only uses the new layout, `<s>/<kazan_blanco>.tbz`); they haven't been deleted yet (gitignored, harmless, pending manual cleanup). Layers generated with the new layout are valid.
- Tests: on a toy `Ruleset` (not Bestemshi, something much smaller built by hand, e.g. 2 pits with few stones, with `Position::is_terminal` and capture already covered by the core), the retrograde analysis result matches exactly an exhaustive enumeration by brute force written in the test itself (full minimax without pruning, an independent reference). Determinism: the same layer generated twice gives the same file (same checksum).
- Generate and verify (D7, cross-check against `tk-tools solve`) as many of Bestemshi's layers as Step 2 determined fit, from fewer to more stones in play. Document in §Closing up to which `s` remains solved.

**Real result (2026-09-15, commit `05bd91a`):** `solve_layer` fixed with independent sub-problems by exact `kazan_blanco` (see ADR 0014, addendum 2026-09-15). Verified with a toy `Ruleset` whose threshold is reachable within its small layers (`hand_verified_ground_truth_on_a_threshold_reachable_toy_ruleset` in `crates/tk-tablebase/src/solve.rs`) and with a cross-check against `tk-tools solve` over real Bestemshi (`s = 0..6`, `kazan_blanco` splits near and far from the threshold): 0 discrepancies over 35 samples (`tablebase_layer_matches_tk_tools_solve_across_boundary_and_safe_splits` in `bins/tk-tools/tests/tablebase_cross_check.rs`). `tablebase-stats` fixed to also count the cache `tk-tbgen` never frees (lower layers + already-solved `kazan_blanco` of the same layer): with the default budget, `s = 0..20` of Bestemshi fits (`s = 20` gives 7.93 GiB, close to the limit), `s = 21` onward doesn't fit (11.35 GiB at `s = 21`). Real data has been generated at `experiments/tablebases/bestemshi/{0..20}` (gitignored). `s = 20` finished generating (1,540 s, 31 sub-graphs, 10 trivial by threshold) and its checksum was confirmed by re-running `tk-tbgen` over that layer: it loaded all 31 files from disk without regenerating any ("0 generated"). With the default budget, **`s = 0..20` is everything that fits**: `s = 21` demands 11.35 GiB of peak RAM, above the 8 GiB configured, so generation stops here (D6: "if it doesn't fit, stop and report it, no silent bypass") unless a larger machine budget is confirmed. Step 3 is closed with this scope (21 of Bestemshi's 51 layers solved, `s = 0..20`); the rest remains documented as explicit future work, as the brief allows.

**Correction on the real scope of the cross-check against `tk-tools solve` (2026-09-15).** The "0 discrepancies in 35 samples" figure above is literally correct but misleading about what was really tested against an independent reference: of those 35 samples, only **2 are solved by exhaustive alpha-beta search** (`solve_value`, `--max-depth 60 --time-limit-secs 20`); **29 fall on already-terminal positions** (compared against `tk_eval::terminal_score`, not against search — an independent reference, but not the exhaustive search D7 asks for) and **4 are left unsolved** within the time budget given to `solve`. The cause is structural, not a poorly chosen budget: `tk-tools solve` (exhaustive alpha-beta) grows exponentially and can't converge beyond `s ≈ 6-7` of Bestemshi even given minutes per position (10x the nodes buys only 3 more plies, measured empirically). By design it can't say anything about the layers that actually matter for this phase (`s` up to 20).

**Second verification method, added to cover exactly that (2026-09-15, `bins/tk-tools/tests/tablebase_layer_consistency.rs`).** Instead of running a search, it checks a cheap and necessary property (though not sufficient on its own, see below): for a sampled non-terminal position, it generates its real legal moves with `tk-core` (not with `tk-tablebase`'s internal engine), computes the negamax of the table values of the child positions (same layer `s` if the move didn't capture, strictly lower `s` if it captured — using the already-generated table of that lower layer, not a recomputation) and checks it matches the parent position's table value; the sample's terminal positions are checked separately against `tk_eval::terminal_score`, not discarded. Since it runs no search, it's as cheap at `s = 20` as at `s = 0`, so it does scale to the large layers (exactly where the cross-check against `solve` doesn't reach).

A first round of this test (fixed-quartile sampling, `0, len/4, len/2, 3len/4, len-1`) gave 64/64 correct non-terminals — but a review found the sampling biased: `canonical_index` enumerates with the first pit varying slowest, so those five indices all fall near the same corner of the composition space (and two of them, `0` and `len-1`, are always terminal), leaving only ~3 effectively distinct positions per sub-graph — the same kind of bias a bug-hunter had already found in `tablebase_cross_check.rs`. Fixed with fixed-seed pseudorandom sampling (splitmix64, no new dependency) and 500 indices per sub-graph, plus `0`/`len-1` as a dedicated control for the terminal branch. **Real result after the fix: 9,406/9,406 samples match (9,036/9,036 non-terminal via negamax over real successors, 370/370 terminal via `tk_eval::terminal_score`), 0 discrepancies, in 1.11 s**, covering `s ∈ {0, 1, 2, 4, 6, 10, 14, 18, 20}` with several `kazan_blanco` splits (extremes near the threshold and balanced).

**What this proves and what it doesn't.** The Bellman consistency checked here (`v(position) == max over moves of -v(child)`) is necessary but not sufficient: any fixed point of the system satisfies it, including a spurious one (a strongly connected component with no escape by non-capturing moves admits `v(a) = -v(b) = k` for any `k`, not just the `k = 0` the solver picks by convention). That exact class of spurious fixed point is precisely what the independent verification of the fixed-point engine itself (`crates/tk-tablebase/src/fixpoint.rs`, against Kosaraju and an attractor oracle over 1,600 random graphs, "fifth round" addendum 2026-09-14 of ADR 0014) already rules out. This test contributes the piece that verification can't provide on its own: that Bestemshi's real positions, with `tk-core`'s indexing, `kazan_blanco` routing and real capture accounting, satisfy the same equation over the data already generated. The two checks are complementary; neither is enough on its own. This test also complements the cross-check against `solve` (still useful, and the most independent reference there is, for the very small layers where it does converge) without replacing it.

**State of the generated layers: `s = 0..20` of Bestemshi, complete and verified by two independent methods** (cross-check against `tk-tools solve` on the small layers where it converges, inter-layer consistency against `tk-core` over the whole `s = 0..20` range, including the large layers). `s = 21` onward doesn't fit within the default budget (11.35 GiB peak against 8 GiB configured) and hasn't been generated. It's not a failure: it's the limit documented by D6 for the current budget. When trying it is decided (more machine budget, or accepting the risk with the current one), the resume command is already documented for `tk-tbgen` in `CLAUDE.md` §Comandos (`--from-layer`/`--to-layer` from `tk-tbgen --help`: every layer below `--from-layer` must already exist on disk with a valid header and checksum, which is the case for `s = 0..20`; `--to-layer` defaults to the ruleset's starting layer, so it's best to bound it layer by layer), with `N = M = 21`:

```
./target/release/tk-tbgen --ruleset bestemshi --from-layer 21 --to-layer 21
```

This is a manual step Gonza decides and runs when he wants to try it; it isn't launched automatically as part of any other step.

### Step 4 — Search probe (`feat(search):`)

- `Searcher::probe_tablebase` stops being fixed to `None`: loads layers by path (the `ab` agent's option, e.g. `ab:tb=experiments/tablebases/bestemshi/`), queried when the position falls within the loaded layers, exact value treated as `Score` (ADR 0014 D2 conversion).
- Brief acceptance criterion: fixed-node SPRT with the probe on vs. off, on Bestemshi, with positive and significant Elo before turning it on by default for that ruleset.

**Real result (2026-09-15):** implemented. `crates/tk-tablebase/src/probe.rs` (`Probe`, lazy loading by `(s, kazan_blanco)`, in-memory cache with no eviction) wired into `Searcher::probe_tablebase`, with two entry points: `ab:tb=<path>` (`crates/tk-agents/src/spec.rs`, fails fast if the directory doesn't exist) and the TKP option `TbPath` (`bins/tk-engine`, same pattern as `EvalFile`). Independent review (`reviewer`) found and fixed two real bugs before measuring: (1) a `Ruleset` with a `pits_per_side` different from the loaded data's (e.g. Bestemshi's `TbPath` while playing Kozdatu) could make `canonical_index::index` panic or read with the wrong index — fixed by checking `layer_len(rs.pits_per_side, s)` against the file's real length before indexing; (2) `Searcher::negamax` was also cutting at the search's own root position (`ply == 0`), so a real game whose root fell in a covered layer would return the exact table value without traversing any move, leaving `AgentReport::best_move` as `Move::NONE` (illegal) — fixed by restricting the cut to `ply > 0` (full detail, with each bug's regression tests, in ADR 0014, addendum 2026-09-15 "search probe in `tk-search` implemented", the last one in the document). `cargo fmt`/`clippy -D warnings`/`cargo test --workspace` green.

**Acceptance criterion met**, with a wide margin: fixed-node SPRT (`--tc nodes=20000`) on Bestemshi, `ab` (control) vs `ab:tb=experiments/tablebases/bestemshi` (probe), **+263.4 Elo [+226.8, +305.8]** favoring the probe (direct H1 verdict, confirmed with inverted labels against a first match that decided H0 for the opposite question with the same Elo in the other direction, −251.9; no faults, no adjudicated games). Full detail in `experiments/log/2026-09-15-phase3-step4-tablebase-probe-search.md` §"Phase 3 — Step 4". Turning the probe on by default (without explicitly passing `tb=`/`TbPath`) for Bestemshi hasn't been implemented in this round — just like `tk-eval`'s weights, the probe stays opt-in by path (ADR 0014 D1: "all of them are optional, loaded by path"); it remains a product decision, not this step's, whether `ab` should ever load tablebases automatically for a ruleset with available data.

### Step 5 — Kozdatu and the full game (resource-conditional, `feat(tablebase):` + `experiments/ELO.md` if reached)

- Repeat Step 2 (measure first) for Kozdatu (with tuzdik, non-trivial `TuzdikKey` from ADR 0014 D2) and for the full 9×9 game. If any layer doesn't fit the configured budget, **it isn't generated**: the estimate is documented and the step closes as explicit future work, as the brief requires. Neither is the machine budget lowered nor is the criterion reinterpreted to force a "yes it fits".

**Real result of the "design and measure" sub-step (2026-09-16).** The design of the non-trivial `TuzdikKey` that ADR 0014 D2 left open is closed: full detail in ADR 0014, addendum 2026-09-15 "Non-trivial `TuzdikKey`: concrete design for Kozdatu/full game (Step 5)" (the last one in the document). Implemented in `crates/tk-tablebase/src/canonical_index.rs`: `TuzdikKey`, `valid_tuzdik_keys`, `tuzdik_key_count`, `tuzdik_key_index`, `layer_len_for_ruleset` (measures the real size of a layer with tuzdik, summed by key — generates nothing) and `max_tuzdik_key_layer_len` (the largest active sub-graph of a layer, to estimate peak RAM); the binomial table was extended (`MAX_K` from 12 to 15) just enough for Kozdatu's layers (`pits_per_side = 7`) up to a moderate `s` to be representable — the full game (9×9) is still not representable, not touched for that in this round. `bins/tk-tools tablebase-stats` already uses these functions for any ruleset, including Kozdatu.

Verification: **43 valid tuzdik keys for real Kozdatu**, confirmed by closed-form calculation and by an independent brute-force test (`kozdatu_has_exactly_43_valid_tuzdik_keys`, `valid_tuzdik_keys_matches_an_independent_brute_force_enumeration` in `crates/tk-tablebase/src/canonical_index.rs::tests`); `layer_len_for_ruleset` cross-checked against exhaustive composition enumeration on toy rulesets with tuzdik (`layer_len_for_ruleset_matches_brute_force_composition_enumeration_with_tuzdik`), 0 discrepancies, and it matches `layer_len` exactly when `!tuzdik_enabled` (`layer_len_for_ruleset_matches_layer_len_without_tuzdik`).

**Real measurement of Kozdatu** (`./target/release/tk-tools tablebase-stats --ruleset kozdatu`, default budget 8192 MiB RAM / 51200 MiB disk, verified by running the command): of Kozdatu's 99 layers (`s = 0..98`), layers **`s = 0..9` fit** (`s = 9`: 5.48 GiB peak RAM, 3.04 GiB disk), and **`s = 10` onward do NOT fit** (`s = 10`: 12.22 GiB peak, already above the RAM budget). The cutoff is a clean step between `s = 9` and `s = 10`, with no non-monotonic behavior. From `s = 11` to `s = 51` the exact size remains representable by the binomial table and keeps growing, far above the budget (disk on the order of **10.5 PiB at `s = 51`**, not terabytes); from `s = 52` to `s = 98` the layer stops being representable by this crate's binomial table ("not representable", same as already happens with the full 9×9 game at any layer). Scope contrast: `tk-tools tablebase-stats --ruleset kazakh --layer 0` (full game) still gives "not representable" — this round's binomial table extension was only for Kozdatu, not for 9×9. No real Kozdatu layer has been generated (this is only measurement, ADR 0014 D6: "measure before generating").

Also fixed in this same round, a real (HIGH) bug in `bins/tk-tools/src/main.rs::peak_ram_bytes`: for layers with more than one valid tuzdik key, it used the size of the whole layer (the sum of Kozdatu's 43 keys) as if it were a single active sub-graph's, inverting the RAM verdict for those layers — fixed with the new `max_tuzdik_key_layer_len`. And an incorrect premise that had been written into `crates/tk-tablebase/src/lib.rs` and into ADR 0014's own addendum ("a non-capturing move never touches the kazans") was corrected: with tuzdik it's false (a move can sow through a tuzdik pit partway along and credit stones to the kazan without being a "capturing move" in the classic sense), documented so a future generalization of `solve_layer` classifies each edge by the real child position, not by whether the mover "captured" in the classic sense.

Not in this round (Step 5 stays open, conditional on the above): the three-level file layout (`<s>/<kazan_blanco>/<tuzdik_key_ordinal>.tbz`) and the generalization of `solve_layer` to actually generate Kozdatu's `s = 0..9` layers that do fit the default budget.

### Step 6 — Documentation and closing (`docs:`)

- `README.md`, `CLAUDE.md` (status, `tk-tablebase`, `tk-tbgen`, `tablebase-stats`), `docs/architecture.md`, `docs/adr/README.md`, `docs/tablebase-format.md` if it needs adjustments after the real implementation, `docs/history/fase-3.md` §Closing with the table of solved/verified layers by ruleset and the commits.

## Acceptance criteria (map, brief §5 Phase 3)

| # | Brief criterion | Where it's checked |
| --- | --- | --- |
| 1 | Bestemshi solved and cross-checked against independent exhaustive search | Step 3 (up to whatever layer fits, ADR 0014 D7), Step 6 §Closing documents the real scope |
| 2 | Probe integrated into the search with an Elo gain proven by SPRT | **Met** (2026-09-15): +263.4 Elo [+226.8, +305.8], Step 4, `experiments/log/2026-09-15-phase3-step4-tablebase-probe-search.md` §"Phase 3 — Step 4" |
| 3 | Documented file format with a checksum | Step 1, `docs/tablebase-format.md` |

## Risks

- **Bestemshi's large layers don't fit on a normal machine** (ADR 0014 §Context: bound on the order of 10¹⁰ at the starting layer). Mitigation: Step 2 measures before generating; criterion 1 is met partially and documented with real numbers, as the brief explicitly allows.
- **The fixed-point sweep (D4) can be slow** compared to explicit predecessor lists. Mitigation: measure with `criterion` in Step 3 over the first generated layers; if impractical, an addendum to ADR 0014 evaluating move inversion or reindexed predecessors.
- **Cycles wrongly counted as a draw when one side can actually force progress**, due to a fixed-point sweep bug. Mitigation: Step 3's brute-force test on a toy ruleset covers exactly this case before trusting the result on Bestemshi.
- **Gonza's laptop's disk/memory budget not confirmed precisely.** 8 GB RAM / 50 GB disk is used as a conservative default (ADR 0014 D6, configurable); if Gonza gives other numbers at any point, they get updated without reopening the rest of the ADR.
- **The canonical index doesn't exploit turn symmetry** (a position with Black to move is equivalent, rows swapped, to one with White to move): every position is computed and stored twice unnecessarily, which matters because `s = 20` is already at the budget's edge and `s = 21` doesn't fit. Not implemented by express decision (it would invalidate and force regenerating the 21 layers already generated and verified). Detail and justification in ADR 0014, addendum 2026-09-15 "turn symmetry not exploited" (the last one in the document); most relevant if the budget is ever raised for `s = 21` onward or when designing Kozdatu's index (Step 5).
- **A layer's file doesn't carry `kazan_blanco` in its header** (`Header`/`FORMAT_VERSION` unchanged in the 2026-09-15 fix, see ADR 0014's same-day addendum): a file copied or renamed by mistake to another `kazan_blanco`'s path in the same layer passes checksum validation undetected, because the entry count is the same for any `kazan_blanco` of a given layer. Not fixed in this round (it would require bumping `FORMAT_VERSION` and invalidating/regenerating everything already generated) because the real flow (`tk-tbgen` computes its own paths, without manual file manipulation) doesn't trigger it today; it remains a recommended robustness improvement before treating this data as final for Kozdatu/production, or if these files are ever manipulated by hand.

## Closing (2026-09-16)

The three acceptance criteria from brief §5 Phase 3 (map above) are
met, two without reservations and the first with the partial scope the
brief itself allows documenting explicitly (§6: "if a layer doesn't fit,
stop and report it").

| # | Brief criterion | Status | Evidence |
| --- | --- | --- | --- |
| 1 | Bestemshi solved and cross-checked against independent exhaustive search | Met with documented scope: `s = 0..20` of the 51 layers (`s = 0..50`) generated and verified by two independent methods — cross-check against `tk-tools solve` (0 discrepancies, but only converges up to `s ≈ 6-7`) and inter-layer consistency against `tk-core`'s real legal moves (9,406/9,406 samples, `s ∈ {0,1,2,4,6,10,14,18,20}`, scales to any `s`). `s = 21` onward doesn't fit within the default budget (11.35 GiB peak) and wasn't generated — a documented limit, not a failure | Step 3, `docs/history/fase-3.md` §Step 3, `experiments/tablebases/bestemshi/{0..20}` (gitignored) |
| 2 | Probe integrated into the search with an Elo gain proven by SPRT | Met, with a wide margin | Step 4: **+263.4 Elo [+226.8, +305.8]**, fixed-node SPRT, `experiments/log/2026-09-15-phase3-step4-tablebase-probe-search.md` §"Phase 3 — Step 4" |
| 3 | Documented file format with a checksum | Met | Step 1, `docs/tablebase-format.md` (21-byte header, CRC-32, corruption detection proven with a flipped bit) |

### Real scope for Kozdatu and the full game

Step 5 closed at its "design and measure" sub-step, without undertaking
the real generation. What was completed: the non-trivial `TuzdikKey` that ADR
0014 D2 left open is designed and implemented in
`crates/tk-tablebase/src/canonical_index.rs` (`TuzdikKey`,
`valid_tuzdik_keys`, `layer_len_for_ruleset`, `max_tuzdik_key_layer_len`),
verified by closed-form calculation and by brute force (43 valid tuzdik
keys in real Kozdatu). With that, `tablebase-stats --ruleset kozdatu` measures
—without generating anything— that of Kozdatu's 99 layers, **`s = 0..9` fit**
within the default budget (`s = 9`: 5.48 GiB peak RAM, 3.04 GiB disk) and
**`s = 10` onward don't fit** (12.22 GiB peak), a clean step.

The real generation of those 9 layers — which requires the three-level
file layout (`<s>/<kazan_blanco>/<tuzdik_key_ordinal>.tbz`) and a
generalization of `solve_layer` to tuzdik, with the same kind of subtle-bug
risk that already cost five rounds of attempts in Bestemshi (Step 3) —
**remains explicit future work, not undertaken in this phase**. Coordinator's
decision, confirmed by Gonza: the three acceptance criteria are already
met, and no exhaustive endgame tablebase (Kozdatu included) covers a
relevant fraction of the full game's state space (order 10²⁵, kazakh/kyrgyz)
against the project's ultimate goal. The effort-to-gain ratio of going deeper
here is low compared to starting Phase 4 (NNUE), which the brief itself
describes as "the best effort-to-gain path" toward playing the real full
game well. Generating Kozdatu/the full game isn't discarded forever: if it
becomes worthwhile in the future, the starting point is already measured and
documented here and in ADR 0014.

### Optimizations identified and not implemented

Two, already documented in full detail in ADR 0014, addendum
2026-09-16 (the last one in the document) — only referenced here, the
analysis isn't repeated: **turn symmetry** not exploited in the canonical
index (every position is computed and stored twice) and **streaming of
lower layers from disk** in `tk-tbgen` instead of caching all of them in
RAM (D6, §Risks of this same plan). Neither was implemented because it
would invalidate and force regenerating the already-generated and verified
Bestemshi layers; they remain a budget improvement if larger-layer
generation is picked back up.

### Commits per step

| Step | Main commits | Summary |
| --- | --- | --- |
| 0 — Plan and ADR | `7298f9b` | Phase plan and ADR 0014 (index, algorithm, format) |
| 1 — Index and file format | `e31b613` | `tk-tablebase`: canonical index, binary per-layer format, `docs/tablebase-format.md` |
| 2 — `tablebase-stats` | `b5a7df7` | `tk-tools tablebase-stats`: measure before generating (D6) |
| 3 — Layer generator | `8661b40`, `05bd91a`, `b7a984d` | Fixed-point engine by strongly connected components; fix of `solve_layer`'s design flaw (sub-problems by `kazan_blanco`); second verification method (inter-layer consistency against `tk-core`), scales to `s = 20` |
| 4 — Search probe | `ea0bb8d` | `tk_tablebase::Probe` wired into `Searcher::probe_tablebase`; two review bugs fixed before measuring; SPRT +263.4 Elo |
| 5 — Kozdatu and the full game (partial) | `23eaa88` | Non-trivial `TuzdikKey` designed and implemented to measure; real Kozdatu measurement (`s = 0..9` fits); fix of a HIGH bug in `peak_ram_bytes`; real generation not undertaken |
| 6 — Documentation and closing | (this commit) | `README.md`, `CLAUDE.md`, `docs/architecture.md`, `docs/tablebase-format.md`, this `§Closing` |

**Phase 3 closed.** Phase 4 (NNUE) begins, plan in `docs/history/fase-4.md`.
