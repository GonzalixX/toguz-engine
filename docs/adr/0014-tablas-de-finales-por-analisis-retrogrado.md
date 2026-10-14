# ADR 0014 — Endgame tables via retrograde analysis: index, algorithm, and format

- **Status:** Accepted
- **Date:** 2026-09-14
- **Phase:** 3

## Current status (2026-09-20)

D4 (the fixed-point algorithm within a layer) went through five
incorrect attempts before the 2026-09-14 addendum "correct algorithm:
strongly connected components first" fixed it; independently
re-verified by the "quinta ronda" addendum. D2's key gained
`kazan_blanco` as a third field (2026-09-15 addendum "the D2 fix
proposed above does not save what it looked like it would"): layers
split into independent per-`kazan_blanco` sub-problems, keeping peak
RAM constant and moving the cost to disk. Turn symmetry was identified
as future work (2026-09-15), then adopted and implemented for the real
game only, as a new `FORMAT_VERSION` (2026-09-17) — Bestemshi's 21
layers were not regenerated with it. Reading lower layers from disk
stays adopted but unimplemented (2026-09-17 closeout): `s = 7` already
fits without it. `MAX_K` is 17 (raised from 15 in Phase 6,
`canonical_index.rs`, documented in `docs/tablebase-format.md`).
Generated on disk today: Bestemshi `s = 0..20`, `kazakh` (the real
game) `s = 0..7` (with tuzdik and turn symmetry, Phase 6). Kozdatu and
kyrgyz have no tables. Expansion beyond `s = 7` is frozen
(`docs/roadmap.md` §9: no significant Elo, RAM-bound). The values of
12 and 15 that appear further below in this ADR are historical, from
before the `MAX_K` and layer-count expansions above.

The fixed-point engine (`crates/tk-tablebase/src/fixpoint.rs`) is
independently verified and considered correct and closed (the "quinta
ronda" addendum, 2026-09-14). Its connection to the real game
(`solve_layer`, commit `05bd91a`, 2026-09-15) is verified three ways:
(a) a hand-derived toy `Ruleset`
(`crates/tk-tablebase/src/solve.rs::tests::hand_verified_ground_truth_on_a_threshold_reachable_toy_ruleset`),
(b) cross-verification against `tk-tools solve` on real Bestemshi
`s = 0..6` (0 discrepancies across 35 samples, test
`tablebase_layer_matches_tk_tools_solve_across_boundary_and_safe_splits`),
and (c) inter-layer consistency against real legal moves from
`tk-core`: 9,406/9,406 correct samples, 0 discrepancies, at
`s ∈ {0,1,2,4,6,10,14,18,20}` (test
`tablebase_layer_is_consistent_with_tk_core_successors`, both tests
ignored by default, they require already-generated layers).
`bins/tk-tools tablebase-stats` counts what `tk-tbgen` leaves cached
without freeing (every lower layer and every already-solved
`kazan_blanco`, 2 B/entry each); under the default budget (8 GiB RAM /
50 GiB disk) Bestemshi fits up to `s = 20` (7.93 GiB) and does not fit
from `s = 21` on (11.35 GiB) — `s = 21` onward remains a documented
manual step, not generated (`docs/history/fase-3.md` §Step 3). The
on-disk file format is unchanged (`Header`/`FORMAT_VERSION = 1`, no
`kazan_blanco` in the header; robustness risk documented in
`docs/history/fase-3.md` §Risks). Bestemshi's `s = 0..20` is complete
and verified in `experiments/tablebases/bestemshi/{0..20}` (gitignored,
not committed).

## Context

The brief §5 Phase 3 asks for endgame tables via retrograde analysis,
following the Awari pattern (Romein & Bal 2003): layers by stones in
play (monotonically decreasing, ADR 0002/D5 of this phase), score
kept separate from position, and a memory/disk estimate documented
**before** programming each layer, stopping if it doesn't fit. Work
order fixed by the brief: (1) all of Bestemshi, (2) bounded Kozdatu,
(3) the full game layer by layer, as far as the hardware allows.

Bestemshi (`Ruleset::bestemshi()`, `crates/tk-core/src/ruleset.rs`)
has `tuzdik_enabled: false`: it is the only ruleset without tuzdik,
which makes it noticeably simpler to index than Kozdatu or the full
game. Even so, the layer with the most stones in play (50, the
starting position) has a combinatorial bound of `C(50+9, 9) ≈
2.86 · 10¹⁰` stone distributions across 10 pits — the same order of
magnitude as Awari's tables (the real stone count of the full game,
not just Bestemshi's largest layer). "Bestemshi is the gold-standard
test bench" (brief) is true in size *relative* to the full game
(9×9, a bound on the order of 10²⁵), not in absolute size: its large
layers do not fit in a laptop's RAM without disk engineering.
`tk-search::Searcher::probe_tablebase` already exists as a probe
point (stub, always returns `None`, comment "Phase 3").

`tk-core` does not expose any "undo sowing in reverse" operation
(reconstructing predecessors from an index): only forward
`legal_moves`/`make_move`/`unmake_move`. Adding move inversion would
touch a new `tk-core` contract, and CLAUDE.md asks to check first; it
is avoided.

## Options

Index: (a) include the kazans in the key (like the core's Zobrist
key, ADR 0004), (b) separate them as in Awari (key = remaining stones
+ state + turn; value = relative margin, without the kazans) and add
the accumulated score back in at the probe. Algorithm within a layer
(non-capturing moves stay in the same layer and can cycle): (i) build
explicit predecessor lists and iterate over them (classic in chess),
(ii) forward sweep with a fixed point: repeatedly re-read the layer's
unsolved positions and check their successors until nothing changes.
File format: (I) a generic `HashMap`/database, (II) a flat vector
indexed by a bijective canonical index function (perfect hashing over
compositions), with one binary file per layer and a checksum.

## Decision

- **D1 — Crates.** New `crates/tk-tablebase`, depending only on
  `tk-core` (same as `tk-protocol`, no cycles). Holds the index, the
  generator, and the prober. `bins/tk-tbgen` (offline generation
  binary, can take hours/run layer by layer) and
  `bins/tk-tools tablebase-stats` (measures without generating, see
  D6). `tk-search` imports `tk-tablebase` only for
  `probe_tablebase`; it still compiles without tables (all of them
  are optional, loaded by path like `tk-eval`'s weights).
- **D2 — Score/position split (Awari).** The key for a position
  within a layer is `(pits: [u8; 2·pits_per_side], tuzdik: TuzdikKey,
  turn)`, **without the kazans**. `TuzdikKey` is `()` when
  `!Ruleset::tuzdik_enabled` (Bestemshi: the key is just pits +
  turn) and `(Option<u8>, Option<u8>)` (own/opponent tuzdik pit, if
  any) in rulesets with tuzdik. The stored value is a **relative
  margin** `i16` (stones, not centipawns — unlike `Score`, which does
  use them; explicit conversion at the boundary with
  `tk-eval`/`tk-search`): net stones the side to move will gain from
  here to the end under perfect play, not counting what is already
  captured. To use it as a `Score` in search:
  `Score::from_stones(own_kazan - opponent_kazan + table_value)`.
  Closes the Q3 reopening that ADR 0012 D4 left pending for endgame
  tables: the terminal value of an endgame-table layer is exact by
  construction, no other split convention is needed.
- **D3 — Layers.** A layer = every position with exactly `s` stones
  in play (`s` from `0` to `total_stones(ruleset)`), computed as
  `total_stones - kazan[0] - kazan[1]`. They are solved in
  **ascending order of captured stones** (from small `s`, close to
  the end, toward large `s`, the starting position): a capturing move
  goes to a layer with `s' < s` that is already solved; a
  non-capturing move stays within the same layer `s`.
- **D4 — Algorithm within a layer: forward sweep with a fixed
  point** (option ii), not predecessor lists. For layer `s`: (1)
  directly evaluate every already-terminal position with
  `Position::is_terminal`/`Outcome` (threshold, atsyrau, empty
  board — ADR 0005, ordering already implemented in `tk-core`;
  retrograde analysis never reimplements that logic, it reuses it);
  (2) everything else starts with a provisional "unknown" value; (3)
  iterate: for each unsolved position, look at its legal moves —
  capturing ones use the already-fixed value from the lower layer,
  non-capturing ones use the value (if already solved) of the
  successor in the same layer — and set the maximum if it improves on
  what was already proven; repeat until a full pass changes no value;
  (4) whatever is still unsolved once this converges is a **cycle
  with no progress forceable by either side**: it is set to `0` (draw
  by repetition, same as Awari with its 11- and 13-stone loops).
  Cost: several passes per layer instead of a predecessor-driven
  propagation; accepted because `tk-core` does not offer move
  inversion and adding it is out of scope for this phase (a new
  contract, to be checked first). `[DECISION TO BE MEASURED]`: if the
  number of passes to converge turns out impractical on large layers,
  building explicit predecessors is reconsidered with a new ADR.
- **D5 — File format.** One binary file per `(ruleset, layer s)` at
  `experiments/tablebases/<ruleset>/<s>.tbz` (provisional name):
  header (format version, `ruleset`, `s`, entry count, CRC32
  checksum of the body) + a flat vector of `i16` indexed by a
  canonical, bijective index function over "compositions of `s` into
  `2·pits_per_side` parts" crossed with `TuzdikKey` and turn (D2) —
  not a `HashMap`: access by computed index, not by hash, so the
  probe in `tk-search` is O(1) with no allocation. The index function
  and its inverse (for debugging) live in `tk-tablebase` and are
  documented in `docs/tablebase-format.md` (to be created in Step 0
  of the phase plan). The files are not committed (they weigh GBs);
  they go into `.gitignore` like `experiments/corpus/`, and are
  regenerated with `tk-tbgen`.
- **D6 — Measure before generating (brief, mandatory).** Before
  launching real generation of any layer,
  `bins/tk-tools tablebase-stats --ruleset <r> [--layer s]` computes
  and **shows without generating anything**: the combinatorial bound
  of each layer (closed formula), and, via bounded sampling/BFS, an
  estimate of the number of positions actually reachable (the
  combinatorial bound overestimates heavily: not every stone
  distribution is reachable by legal sowing from the starting
  position). If an estimated layer does not fit the machine's budget
  (8 GB RAM / 50 GB disk by default, left configurable), the
  generator **refuses to launch it** and reports so, as the brief
  requires; there is no silent bypass.
- **D7 — Verification.** The value of any position already solved by
  an endgame table must match `tk-tools solve` (alpha-beta search in
  `prove` mode, existing ADR D9 of Phase 2) whenever the latter
  finishes in a reasonable time — used as independent cross-
  validation on a sample set of positions, not as ground truth (the
  endgame table is exact by construction; `solve` may never
  terminate). Round-trip test of the file format (D5): writing and
  re-reading a small layer generated in memory must give the same
  values, and the checksum must detect corruption.

## Addendum (2026-09-14) — D4 was incorrect: the "improve-only" sweep does not converge to a well-defined value

While implementing Step 3 of the plan, a brute-force test
(independent exhaustive minimax, no pruning, on a toy `Ruleset` with
2 pits per side) showed that D4's algorithm as originally written —
"iterate: ... set the maximum if it improves on what was already
proven; repeat until a full pass changes no value" — **depends on
sweep order** and can converge to mutually inconsistent results
depending on whether the layer is traversed in ascending or
descending order. With a single pit per side (no real alternatives
within a cycle) the defect never shows up; with two pits it appears
immediately. Cause: the rule lets a position fix its value from the
**still-provisional** value of a same-layer successor, and that
"improvement" is never revisited when the successor later improves —
which is exactly the opposite of what's needed, because the
contribution of a non-capturing move is `-value(successor)` (negamax
sign): when the successor's value **goes up**, the contribution it
offers **goes down**, so "only improve, never revise downward" drives
the update in the wrong direction precisely in the case that matters.

**Fixed algorithm**, replacing D4 at this point (the rest of D4 —
terminals first, layers solved bottom-up, cycles with no escape
collapsing to `0` — remains in force):

1. Layer terminals: immediate exact value (`Outcome`/relative margin,
   unchanged).
2. Everything else starts "unsolved" (equivalent to `-∞`: not yet
   usable as an option for any other node).
3. **Relaxation to a fixed point via full sweeps, not a single
   "improve-only" step:** on each pass, recompute the value of
   **every** position (solved or not) as the maximum between (a) its
   capturing moves (fixed contribution, already known since it comes
   from an already-solved lower layer) and (b) its non-capturing
   moves whose destination **already has a current value** (use that
   current value, even if not final — it is the best information
   available in that pass), ignoring destinations still unsolved.
   Repeat full passes while any value changes (it can change more
   than once, and can *increase* in later passes as its successors
   improve — it does not freeze at the first improvement).
4. When a full pass changes nothing and unsolved positions remain,
   they form an **inescapable component** (original D4): set them to
   `0` all at once, and **go back to step 3** — the freshly assigned
   `0` can in turn improve the value of positions that already had a
   value fixed some other way (if `0` is better than what they had),
   so another full relaxation round is needed; propagating the `0`
   once is not enough.
5. Ends when a full pass changes nothing and no position remains
   unsolved. Convergence is guaranteed: every real change either
   solves a previously unknown position (at most once per position)
   or increases an already-set integer value within a bounded range
   (the margin cannot exceed the layer's stones), so the total number
   of changes is bounded.

This is exactly the same algorithm the brute-force test itself
already validated as an independent oracle (fixed-point propagation,
without explicit predecessor lists — D4 still avoids them, ADR 0014
D1/§Context: `tk-core` does not expose move inversion), but
**recomputing the whole layer on every pass instead of freezing after
the first improvement**, with step 4 (collapse to `0` and relax
again) explicit as part of the loop itself, not as a single final
step.

Still pending re-verification against the same brute-force test (and
against the new sweep-order-independence test, added as a permanent
regression, not just a diagnostic) before generating any real
Bestemshi layer.

## Addendum (2026-09-14) — the previous addendum was also incorrect; the correct algorithm is synchronous value iteration

The previous addendum's algorithm (recomputing the whole layer every
pass, letting a value rise across successive passes) **did** turn out
to be independent of sweep order, but it converges to a **different,
wrong** fixed point: on the same 2-pit toy `Ruleset`, it already
diverges at `s=3` from the independent predecessor-list oracle
(position `[0,0,0,3]`, black to move: the sweep gives `-3`, the
oracle gives `+3` — a sign flip, not a rounding error). Putting a
"floor" at the previous pass's value on every recomputation (that is,
going back to the "improve-only" rule but keeping the
collapse-and-relax-again step) fixes `s=3` but **reintroduces** order
dependence at `s=4`. Neither of the previous addendum's two natural
variants is simultaneously order-independent and correct.

Root cause (now precisely identified): this is not an implementation
bug, it's that the fixed point `value(v) = max(...)` of a graph with
cycles **does not have a unique self-consistent solution** in general
— different iteration schemes can converge to different fixed points,
all "stable" but only one is the correct game-theoretic value (the
one corresponding to optimal play under the convention that an
infinite game with no way out is worth `0`). Finding THAT specific
fixed point requires an iteration scheme with the right semantics,
not just any traversal that converges.

**Correct algorithm: synchronous (Jacobi) value iteration, seeded at
`0`**, a standard technique for terminal-reward games with a default
escape (equivalent to solving the sequence of "games truncated to `k`
half-moves deep" and taking the limit as `k → ∞`; it converges in a
finite number of iterations because the values are integers bounded
by the layer's stones):

1. Layer terminals: exact value fixed from the start, never
   recomputed.
2. **Everything else starts at `0`** (not "unsolved"/`-∞` as the two
   previous attempts proposed — seeding at `0` is directly the
   hypothesis "0 search steps beyond here = draw", consistent with
   D4: an infinite game with no way out is worth `0`).
3. Iterate in **synchronous** passes (Jacobi, not Gauss-Seidel): in
   pass `k+1`, compute each position's value using **only the values
   from the complete pass `k`** (a frozen snapshot of the whole layer
   before the pass starts) — never a value already updated within the
   same pass `k+1`. `value_{k+1}(v) = max` between its capturing
   moves (fixed contribution) and, for each non-capturing move to a
   same-layer successor `v'`, `-value_k(v')`.
4. Repeat until a pass changes no value (`value_{k+1} == value_k`
   across the whole layer): that is the correct fixed point.

Key difference from the two previous attempts: neither seeded at `0`
from the start (both treated unsolved values as unusable until
something "activated" them, and collapsed to `0` only at the end as a
patch), and the previous attempt used Gauss-Seidel recomputation
(each position saw values already updated from other positions in
the same pass, not a frozen snapshot) — the combination of
seed-at-`0` plus strictly synchronous is what matches standard
terminal-reward game theory (Everett 1957, recursive games;
equivalent to value iteration for an MDP with discount factor 1 and
an absorbing state of reward `0`).

**Safety net if this also fails against the oracle:** the
brute-force test itself already uses, as an independent reference,
propagation over predecessor lists (built in memory during a forward
pass over the layer — no move inversion in `tk-core`, just inverting
the small "no-capture" edge graph already enumerated, D1 unchanged)
with a Bellman-Ford-style propagation queue. That technique **is
already empirically validated across two rounds of adversarial
testing** (it found the two previous bugs) and is what real Awari/
Kalah/chess-tablebase solvers use in practice. If this addendum's
synchronous iteration also fails to pass the oracle, the next
decision is not to try a fourth variant on instinct: it is to adopt
the oracle's own predecessor algorithm directly as the production
algorithm (it would stop being "the test oracle" and become D4),
documented with another addendum.

## Consequences

- Bestemshi may end up **partially solved** in this phase (the
  layers with few stones in play, close to the end) if D6 determines
  the large layers don't fit; the brief explicitly allows this ("if a
  layer doesn't fit, stop and report it"). The brief's acceptance
  criterion ("Bestemshi solved and cross-checked against exhaustive
  search") is met layer by layer: it documents up to which `s` is
  solved and verified, with the rest left as future work along with
  its resource estimate.
- `probe_tablebase` in `tk-search` moves from a fixed `None` to
  optionally loading (by path) the files for solved layers and
  querying them during search; its Elo gain is measured by SPRT
  before it is enabled by default (brief acceptance criterion).
- Kozdatu and the full game reopen D2 (non-trivial `TuzdikKey`) and D6
  (much larger layers); this ADR already leaves the design ready for
  both, but their actual generation is explicit follow-up work in the
  plan, not part of this ADR.
- If D4 (fixed-point sweep) turns out too slow in practice, it is
  replaced with explicit predecessor lists via an addendum, which
  would require deciding whether to add move inversion to `tk-core`
  or to reconstruct predecessors only from `tk-tablebase` by
  reindexing forward (without touching `tk-core`'s contract).

## Addendum (2026-09-14) — correction to the combinatorial bound of Bestemshi's largest layer

This ADR's §Context gives the combinatorial bound for the
50-stones-in-play layer (Bestemshi's starting position,
`2·pits_per_side = 10` pits, no tuzdik) as `C(50+9, 9) ≈ 2.86 · 10¹⁰`.
An independent reviewer, checking with Python's `math.comb`, finds
that the correct calculation for "compositions of 50 stones into 10
pits" is `C(50+10-1, 10-1) = C(59,9) = 12,565,671,261 ≈ 1.26 · 10¹⁰` —
the original figure was off by more than double. The original
§Context text is not corrected (ADRs are not rewritten); this note is
the authorized correction.

Recalculation of the full layer's size per D5 (flat vector of `i16`,
no non-trivial `TuzdikKey` in Bestemshi, D2) and D6 (default budget
8 GB RAM / 50 GB disk):

```
layer_len(pits_per_side=5, s=50) = 2 · C(59,9)   [factor 2 por el turno, D2]
                                  ≈ 2,51·10¹⁰ entradas
tamaño en disco = layer_len · 2 bytes/entrada (i16)
                ≈ 5,03·10¹⁰ bytes ≈ 50,3 GB
```

With the original figure (`2,86·10¹⁰`) the resulting size would have
been ~114 GB, well above D6's default budget; with the corrected
figure (~50.3 GB) Bestemshi's largest layer is **right at the edge**
of D6's disk limit, not far above it as it seemed before. This does
not change any decision in this ADR: D6 still requires measuring with
`tablebase-stats` (Step 2 of the phase plan) before generating
anything, and D6's default budget is not touched. The same error
appeared in `docs/tablebase-format.md` (Step 1 of the plan), where it
has already been corrected separately.

## Addendum (2026-09-14) — the predecessor algorithm (the "oracle" itself) is also order-dependent, and the answer already used twice as a reference was wrong

Following the previous addendum's "safety net": synchronous (Jacobi)
iteration seeded at `0` **also** failed against the predecessor-list
oracle, in exactly the same case as the two previous attempts
(`s = 3`, `idx = 1`, position `[0, 0, 0, 3]`, black to move, 2-pit toy
ruleset: Jacobi gives `-3`, the oracle gives `+3`), and also at every
other position in that layer with any non-capturing edge. Following
the explicit instruction not to improvise a fourth variant,
`crates/tk-tablebase/src/solve.rs` adopted the oracle's own
predecessor + propagation-queue algorithm (Bellman-Ford-style) as the
production algorithm, as the previous addendum anticipated.

While writing the mandatory regression test for that promotion —
comparing the queue processed in FIFO order (what becomes production)
against the same queue processed in LIFO order — **the two orders of
the predecessor propagation itself disagree with each other**,
starting at `s = 3` as well (7 of that layer's 40 entries differ; the
discrepancy grows with `s`: 72 of 240 at `s = 7`). This directly
contradicts the second addendum's argument that predecessor
propagation is "a textbook least-fixed-point computation for a
monotone update rule" whose result does not depend on order: **it is
not**. The contribution an already-solved position `u` offers its
predecessor is `-value(u)`, a *decreasing* function of `value(u)`; a
predecessor that fixes its value from a not-yet-final `u` can end up
with a value that is too optimistic once `value(u)` improves later,
and this update rule ("only goes up, never revised downward") never
corrects it — the same underlying defect as the two previous
attempts, triggered this time by the order of the *work queue*
instead of the order of the *sweep*.

Independent manual verification (bound `|value| ≤ s`, back-
substitution over the 9 full positions of `s = 3`) also showed that
the value the oracle had been treating as correct for two rounds of
tests at `idx = 1` (`+3`) **was the wrong one**: the real value is
`-3`, the same one given by the two already-discarded attempts at
that specific position. The four algorithms tried so far share the
same underlying defect (they let a position fix its value from a
same-layer successor that can still improve, without ever going back
to correct it) across four different implementation routes (sweep,
sweep with floor, whole-layer Jacobi, predecessors/queue) — it is not
an accident of each implementation, it's that **none of the four
first identifies which positions are mutually interdependent (form a
cycle) before trying to give them a value**.

## Addendum (2026-09-14) — correct algorithm: strongly connected components first, fixed point only within each one

The underlying error common to the four previous attempts: all of
them treat the layer as a single, homogeneous fixed-point problem.
The correct approach is first to **decompose the layer's
capture-free move graph into strongly connected components** (Tarjan
or Kosaraju, forward only — no need to invert moves, just the small
"no-capture" edge graph already enumerated while generating the
layer, D1 unchanged) and process the condensation graph (the SCCs, a
directed acyclic graph by construction) in reverse topological order:
an SCC is only solved once **every** SCC it points to is already
solved. Within a trivial SCC (a single node with no self-loop) the
value is immediate — all its non-capturing edges already point to
solved SCCs, with no ambiguity. Within an SCC with more than one node
(or a node with a self-loop), edges that **leave** the SCC are
already fixed constants (SCCs solved earlier) and only the
**internal** edges are the real unknown: they are solved via
synchronous (Jacobi) value iteration seeded at `0`, but restricted to
that SCC's nodes — a much smaller system, already isolated from any
interference with the rest of the layer.

Verified by hand, as a minimal check independent of `tk-core` and of
any real ruleset (a system of just two equations, solvable with no
ambiguity): let A have a single non-capturing move to B, and B have
two moves: one non-capturing move back to A, and one capturing move
with fixed contribution `+5`. `{A, B}` is a single SCC (A→B and
B→A). The equations are `value(A) = -value(B)` and `value(B) =
max(-value(A), 5)`; substituting, `value(B) = max(value(B), 5)`,
which spuriously admits any `value(B) ≥ 5` by pure algebra —
synchronous value iteration seeded at `0`, restricted to `{A, B}`,
converges to the correct solution (the minimum one, the only one
reachable by real play) with no ambiguity:

```
pasada 0: valor(A)=0,  valor(B)=0
pasada 1: valor(A)=-valor(B)_0=0        valor(B)=máx(-valor(A)_0,5)=5
pasada 2: valor(A)=-valor(B)_1=-5       valor(B)=máx(-valor(A)_1,5)=5
pasada 3: valor(A)=-valor(B)_2=-5       valor(B)=máx(-valor(A)_2,5)=5   (estable)
```

`value(A) = -5, value(B) = 5`: B can always capture a guaranteed 5,
so its value cannot be more than 5 (even though pure algebra would
allow it) nor less (it can force it); A, forced to move toward B,
hands it that position. This minimal case (with no `Ruleset` involved
at all, just the fixed-point algebra) should be the first test added,
before touching the toy ruleset: if the implementation does not
reproduce exactly `A=-5, B=5` on an isolated two-node system, the bug
is in the fixed-point engine itself, not in anything game-specific.

This forces reopening a question the two previous addenda considered
closed: if the oracle itself (FIFO over predecessor lists) is
order-sensitive, its reference answer (`+3` at `idx = 1`) cannot
simply be trusted either. Independent verification, by manual
calculation: the margin of any position in layer `s` is bounded,
`|value(v)| ≤ s` (from that position, at most the `s` stones still in
play can change hands), so a capturing move whose contribution
already reaches `s` is optimal by construction, with no need to solve
the rest of the graph. In layer `s = 3` of the 2-pit toy ruleset,
indices `23` and `30` capture all three stones (contribution `= 3 =
s`), which anchors the rest of the graph by unambiguous back-
substitution. Solving nine positions of that layer by hand this way
(`idx` `1, 7, 11, 12, 14, 17, 18, 22, 25`), the correct value at
`idx = 1` is `-3` — the value the first addendum (the "recompute from
scratch" sweep) and the second (Jacobi seeded at 0) would give, not
the `+3` the FIFO oracle had been treating as correct for two rounds
of tests. The other eight positions confirm that neither Jacobi nor
FIFO propagation is correct in general (each gets some right and some
wrong, at different spots); an independent auxiliary test function,
`crates/tk-tablebase/src/solve.rs::tests::solve_layer_wait_for_all`
(AND semantics: a position is only fixed once *all* its successors
within the layer are solved, unlike the predecessor rule's "fires as
soon as one value is known"; with the same collapse-and-relax-again
step for genuine cycles that D4 already proposed), matches the nine
hand-solved positions, but **has not been put through the same two
rounds of adversarial testing** that predecessor propagation did
undergo before this addendum found that validation insufficient — so
it is not adopted as production either, without more.

**Decision for this round:** following the original instruction not
to chain variants without stopping to report,
`crates/tk-tablebase/src/solve.rs` is left in an explicitly
**blocked, unverified** state: `solve_layer` still implements
predecessors + FIFO queue (the least-bad candidate, which only fails
on a subset of positions per layer, not all of them), but its doc
comment clearly states it is unverified and must not be used to
generate real layers; the tests that used to assert its correctness
(`matches_wait_for_all_on_a_two_pit_toy_ruleset`,
`worklist_processing_order_does_not_affect_the_result`) are marked
`#[ignore]` with the failure documented, instead of being deleted or
forced to pass. Blocked by this: the rest of Step 3 of the Phase 3
plan (`bins/tk-tbgen`, real generation of Bestemshi `s = 0..40`, D7
cross-verification) — none of it has been attempted this round.

**Recommendation for the next round** (not carried out here, to avoid
chaining a fifth variant without review): formally implement the
AND-semantics algorithm (`solve_layer_wait_for_all` from
`crates/tk-tablebase/src/solve.rs::tests` as a starting point, with a
pending-successors counter per position instead of walking the
successor list on every pass, so it is `O(edges)` rather than
`O(passes · edges)`) as the production candidate, and put it through
the same two rounds of adversarial testing (independent exhaustive
brute force + order-independence test, this time over the order of
*which counter reaches zero first*, not just FIFO/LIFO of a queue)
before trusting it. This is exactly the standard retrograde-analysis-
with-draws algorithm (used in checkers, Awari, and chess tablebases,
generalized from binary WIN/LOSS/DRAW to an integer margin): a
position is only fixed once **all** its options are solved (an AND
node, unlike an OR node in a binary game where a single winning move
is enough), precisely because we need the true maximum, not just any
value that turns out "good enough".

**Note (2026-09-14): this recommendation was superseded by the fifth
round** (next addendum) — the AND/counter semantics was not
implemented; the production engine is strongly connected components +
local Jacobi. This paragraph is left as is (ADRs are not rewritten)
as a record of what was thought at the time.

## Addendum (2026-09-14) — quinta ronda: the fixed-point engine finally verified correct; the real game needs something the engine didn't have

Following the previous addendum's recommendation (though not the
AND/counter route, but the strongly-connected-components one already
described in the "correct algorithm" addendum above, which until this
round had not been implemented or verified beyond the two-node
hand-worked case): `crates/tk-tablebase/src/fixpoint.rs` implements
an **abstract** fixed-point engine (with no reference at all to
`tk-core`/`Position`/`Ruleset`, just a generic graph of nodes with
fixed contributions and edges) — iterative Tarjan (no recursion) for
the strongly connected components, processed in the order Tarjan
itself emits them (already the condensation's reverse topological
order, with no separate sorting step), Jacobi seeded at `0`
restricted to the nodes of each non-trivial component.

**Independent verification, this time genuinely exhaustive and
external to the code itself:**
- Tarjan cross-checked against Kosaraju (an external reference
  implementation) over 1,600 random graphs (`n = 2..12`, with
  self-loops): 0 differing partitions.
- The reverse-topological-order property: 0 violations on the edges
  between components, over the same 1,600 graphs.
- The value computed per component, cross-checked against a
  genuinely different oracle (attractor-based reachability games,
  with no fixed-point iteration involved at all) over the same 1,600
  graphs: **0 discrepancies**.
- The five hand-verified cases from previous rounds (the two-node
  one, one with a self-loop, a three-node chain, a three-node
  component with a single exit) reproduced exactly.

**This part is now closed: the fixed-point engine (`fixpoint.rs`) is
correct**, with verification considerably more solid than any of the
four previous attempts (which only checked against each other, never
against anything genuinely independent until this point). It is
reusable, general-purpose infrastructure — it knows nothing about
Toguz Korgool — and is committed as such.

**What is not closed: the connection between that engine and the real
game has a design defect, not an implementation one, that ADR 0014 D2
does not anticipate.** `solve_layer` builds every synthetic position
of a layer with an arbitrary kazan split (`kazan_split`, any
below-threshold value that sums to `total_stones − s`), assuming — as
D2 explicitly states — that the specific split chosen does not affect
the computed relative margin. **That assumption is false when the
chosen split crosses the winning threshold differently than the real
split would.** The threshold (`Termination::Threshold`, ADR 0005:
checked *before* atsyrau) is a condition on the **absolute** value of
a kazan, not on how many stones change hands from now on — so if the
synthetic split says `[24, 25]` with `s = 1` and the one remaining
stone is captured by the side with 25, the game ends right there
(25+1=26=threshold) in reality, but it does *not* end with the
synthetic split `[20, 29]` at the same `s` (29 is already over the
threshold, the synthetic position wouldn't even be legal) nor with
`[10, 39]` (39 also illegal) — the set of "below threshold" splits
that `kazan_split` can pick arbitrarily already interacts with the
threshold in ways that change the result. Measured by a reviewer with
a real-game solver (kazans inside the state, no layers): the tables
generated this round for Bestemshi (`s = 0..20`) disagree with the
real game from `s = 3` onward (11 of 440 positions), growing with `s`
(124 of 10,010 at `s = 6`, 1.2%), with errors of up to 2 stones of
margin. **The tables generated today are not correct and must not be
treated as starting data for Step 4 (probe in `tk-search`) nor to
close the brief's acceptance criterion.**

**Design fix for D2 (to be implemented in a future round, not this
one):** the kazan split only matters when it is close enough to the
threshold that the stones still in play in this layer (`s`) can cross
it. Formally: if `kazan_x + s < threshold`, side `x` cannot reach the
threshold by playing out the rest of this layer (it can capture at
most the `s` remaining stones), so every split with `kazan_x` in that
situation is interchangeable ("safe") with respect to the value — and
this property is preserved in every lower layer (`s' < s`): if `x`
was safe at `s`, it remains safe at `s'`, because `kazan_x` can have
grown by at most `s − s'` stones going down a layer, and `kazan_x +
(s−s') + s' = kazan_x + s < threshold` still holds. A position's key
should carry, for each side, either its exact kazan (if it is "at
risk": `kazan_x + s ≥ threshold`) or a single special "SAFE" value (if
it is not) — bounded by the threshold itself (≤ 26 at-risk values per
side in Bestemshi), not by `total_stones` as carrying the full kazan
would be. This requires: (a) extending the canonical key
(`canonical_index.rs`) with this bounded dimension, in addition to
pits and turn; (b) `solve_layer` no longer using an arbitrary split
and instead explicitly iterating over each layer's relevant "at risk"
states (the "safe" ones still get solved with a single representative
split, since by definition the threshold cannot trigger); (c) redoing
Bestemshi's generation once this is implemented and verified — this
round's `.tbz` files are discarded (already outside `git`, in
`.gitignore`).

**What this round does commit:** the `fixpoint.rs` engine (verified,
reusable, no pending changes); the format/generator (`bins/tk-tbgen`)
and `solve_layer`'s overall structure, clearly flagged in its module
doc as **pending the kazan-split fix above** before its output can be
trusted; the cross-verification test
(`bins/tk-tools/tests/tablebase_cross_check.rs`) is kept but flagged
as insufficient (sample biased toward trivial positions, makes no
claim about unsolved positions) — it must not be read as confirmation
that the current tables are correct.

## Addendum (2026-09-15) — the D2 fix proposed above does not save what it looked like it would; the real solution is simpler

While preparing the implementation of the previous addendum's "risk
bucket", a calm re-check of the arithmetic showed the promised saving
(bounding by the threshold instead of by `total_stones`) **does not
hold for most layers**. A side `x` with kazan `kazan_x` is "safe"
(cannot reach the threshold by playing out the rest of the layer) if
`kazan_x + s < threshold`; the opponent is safe if `kazan_opponent + s
< threshold`, i.e. `kazan_x > total_stones − threshold − s` (since
`kazan_x + kazan_opponent = total_stones − s` is fixed within a
layer). For **both** to be safe at once requires `total_stones −
threshold − s < kazan_x < threshold − s`, a range of width
`2·threshold − total_stones − 2s`. In Bestemshi (`total_stones = 50`,
`threshold = 26`) that width is `2 − 2s`: **already empty for `s ≥
1`**. In other words, for almost any real layer, there is no split in
which both sides are simultaneously "safe" — the bucket would
collapse to a single "safe" value far less often than the previous
addendum assumed, and in practice the kazan would have to be carried
almost exactly anyway. The risk bucket is not a bad idea in itself,
but it does not solve the size problem it was meant to solve.

**The correct solution is simpler and needs no bucket at all.** The
key observation: a non-capturing move never touches the kazans, so
within a layer `s`, two positions with the same board and turn but
**different** `kazan_blanco` (with `kazan_negro = total_stones − s −
kazan_blanco` determined) are **never adjacent to each other** — no
move connects a sub-graph `(s, kazan_blanco = a)` to another `(s,
kazan_blanco = b ≠ a)`, because staying in the same layer requires not
capturing (kazans fixed) and capturing requires dropping to a lower
layer. Therefore, for a given `s`, the different values of
`kazan_blanco` (at most `total_stones − s + 1` of them, though the
ones already above the threshold are trivial — terminal for the whole
sub-graph, nothing to solve) are **completely independent
sub-problems**, each the same size (same board compositions) as the
"kazan-less" layer already measured today. There is no need to keep
them all in memory at once: they are solved **one after another,
reusing the same memory**, and each is written to its own file on
disk before moving on to the next. The cost this adds is on **disk**
(one more file per valid `kazan_blanco` of each layer, multiplying
the total by up to `total_stones + 1`), not on **peak memory** (which
stays the same as today, one sub-problem at a time) — and disk is a
much more generous budget (D6: 50 GB) than RAM (8 GB).

Changes this requires, none of them a new algorithm (the fixed-point
engine does not change at all, only which positions are fed to it):

- **`canonical_index.rs`**: a position's key becomes `(pits, turn,
  kazan_blanco)` instead of `(pits, turn)` — the index, already
  bijective over pits/turn, can be left as is and have `kazan_blanco`
  prepended as one more factor (`final_index = kazan_blanco ·
  layer_len(s) + current_index`), without touching the existing
  combinatorial formula.
- **`solve_layer`**: stop calling `kazan_split` with an arbitrary
  split; instead, for each `s`, iterate `kazan_blanco` from `0` to
  `total_stones − s` (`kazan_negro` is derived), cheaply skipping
  those that are already terminal for the whole sub-graph
  (`kazan_blanco ≥ threshold` or `kazan_negro ≥ threshold`: store the
  fixed terminal value without building any graph), and solve with
  the already-verified fixed-point engine only the sub-graphs where
  neither side has reached the threshold.
- **`format.rs`/`bins/tk-tbgen`**: the per-layer file name comes to
  include `kazan_blanco` (e.g.
  `experiments/tablebases/<ruleset>/<s>/<kazan_blanco>.tbz`);
  `tablebase-stats` (Step 2) must recompute the budget with the real
  multiplier (up to `total_stones + 1` files per layer, most of them
  trivial/small) instead of the `2 bytes/entry` of a single layer.
- **Verification**: repeat exactly the same procedure that closed
  Step 3 (brute force/hand-verified on a toy ruleset), but this time
  with a toy ruleset whose `win_threshold` is low and reachable
  within its small layers (the toy rulesets used so far in
  `fixpoint.rs`/`solve.rs` never exercised the threshold at all,
  which is why none of the five previous rounds caught this defect) —
  without that test case, a sixth attempt could "pass every test" and
  still be wrong in exactly the same way.

**Note (2026-09-15): the "risk bucket" proposal from this paragraph
("Design fix for D2...") was superseded by the 2026-09-15 addendum**
(the last one in this document) — the saving it promised did not hold
in practice; the adopted solution is independent sub-problems keyed
by exact `kazan_blanco`. This paragraph is left as is (ADRs are not
rewritten) as a record of what was thought at the time.

## Addendum (2026-09-15) — turn symmetry not exploited, explicit future work, not implemented by express decision

With Bestemshi's `s = 0..20` already generated and verified
(`docs/history/fase-3.md` §Step 3) and `s = 20` at the edge of the
default budget (7.93 GiB peak against 8 GiB, `s = 21` no longer fits),
a symmetry of the canonical index
(`crates/tk-tablebase/src/canonical_index.rs`) has been identified
that goes unexploited and that, if exploited, would halve each
layer's compute and storage.

The current index treats turn (`Color`) as a multiplicative factor
independent of the stone composition in the pits (D2/D5: the key is
`pits, turn` — or `pits, turn, kazan_blanco` since the previous
addendum — and turn enters only as one extra bit in the index, with
no relationship exploited with the rest of the key). Since the rules
are identical for both sides, a position with black to move is
equivalent (same margin value, with pit rows swapped between sides)
to a position with white to move on the mirrored board. Every
position is being computed and stored twice unnecessarily: once per
turn, when a single entry plus a cheap conversion rule on the query
side would be enough.

There is, on the other hand, no left-right mirror symmetry *within* a
pit row: sowing in Toguz Korgool always advances in a fixed direction
(it is never reversed per side), so reversing the order of a row's
pits would change the rules of the game, not give an equivalent
position. The only real symmetry available is turn, not the spatial
one within a row.

Exploiting this symmetry would require changing the canonical index
and, with it, the file format (D2/D5) — invalidating the 21 Bestemshi
layers already generated and verified (`s = 0..20`), which would have
to be regenerated from scratch. **Decision for this round: not
implemented now.** The cost of regenerating what is already generated
and verified does not pay off against the benefit, given that
Bestemshi already has everything solved that fits the current budget,
and the phase's next real step is Step 4 (probe in `tk-search`), not
squeezing out more layer headroom. It is documented as explicit
future work: relevant above all if the machine budget is ever
expanded to attempt `s = 21` onward, or when designing the
Kozdatu/full-game index (Step 5), where halving the cost can be the
difference between a layer fitting or not.

## Addendum (2026-09-15) — Step 4 implemented: tablebase probe in `tk-search`

With Bestemshi's `s = 0..20` generated and verified (previous
addendum), Step 4 of the plan (`docs/history/fase-3.md` §Step 4) —
connecting those tables to real search — is implemented and its tests
pass.

**Design.** `tk_tablebase::Probe` (`crates/tk-tablebase/src/probe.rs`)
lazily loads layers by `(s, kazan_blanco)` from a ruleset directory,
using `crate::layer_file_path` — the same function `tk-tbgen` already
uses to write, the sole source of truth for the path layout — and
keeps them in a `HashMap` cache with no eviction. `Searcher`
(`tk-search`) holds an optional `Probe`, loaded via
`load_tablebase(root)`; converting the stored margin to the
position's `Score` follows D2's formula:
`Score::from_stones(own_kazan - opponent_kazan + table_value)`.

**Bug found and fixed (1): ruleset incompatible with the loaded
data.** If the game's `Ruleset` has a `pits_per_side` different from
the one that generated the data pointed to by `TbPath`/`tb=` (for
example, Bestemshi data while playing Kozdatu), indexing directly
with `canonical_index::index` can panic — a binomial coefficient out
of range of the crate's precomputed table (`MAX_K = 12`) — or, in the
worst case, return a value read with the wrong index without anything
detecting it. Fixed by checking `layer_len(rs.pits_per_side, s)`
against the actually loaded file's length before indexing: if it does
not match (or `layer_len` returns `None` because `pits_per_side`
doesn't even fit the table), the probe answers "not covered" instead
of taking the risk. Regression test:
`crates/tk-tablebase/src/probe.rs::tests::a_ruleset_with_too_many_pits_for_this_crate_is_rejected_instead_of_panicking`.

**Bug found and fixed (2): tablebase cutoff at the search root.**
`Searcher::negamax` also queried the probe at the root position
itself (`ply == 0`). When a real game's root falls inside a covered
layer, this made search return the exact table value **without
walking any move**, leaving `AgentReport::best_move` at `Move::NONE`
— an illegal move — instead of a real one. Fixed by restricting the
tablebase cutoff to `ply > 0`: the root always explores at least one
real ply of moves, and its children (already at `ply >= 1`) cut off
with the exact table value if covered, so the value returned at the
root is still exact (the maximum of the children's exact values),
just now with a genuinely legal move attached. Regression test:
`tests/search.rs::search_uses_a_loaded_tablebase_instead_of_evaluating`
(the `assert!` on `legal_move_list`).

**Entry points**, the same pattern as `EvalFile`/`Weights::load` in
both cases: `ab:tb=<path>` on the `ab`/`ab-classic` agent
(`crates/tk-agents/src/spec.rs`), which validates that the directory
exists at agent construction time — failing fast, unlike the probe's
own lazy loading —; and `bins/tk-engine`'s TKP option `TbPath`,
reloaded whenever `Searcher` is recreated (e.g. when `Hash` changes).

**Known limitations, documented but not resolved this round** (same
approach as other risks already documented in this ADR and in the
plan): the probe's in-memory cache has no limit or eviction — at the
current scale (Bestemshi `s <= 20`) this is not a problem, revisit if
that changes (detail in the module's doc comment,
`crates/tk-tablebase/src/probe.rs`); and the table value assumes
unbounded search depth, so it may not match the real outcome of a
game that only ended via `max_plies` instead of
threshold/atsyrau/empty board — astronomically unlikely in practice
for a `max_plies` in the hundreds and such a small covered layer, but
not something this module checks.

**Status.** Implemented and passing tests. The brief's acceptance
criterion for enabling the probe by default (SPRT with a positive,
significant Elo gain, probe enabled vs. disabled) is being measured;
the result is still to be recorded in `experiments/ELO.md`.

## Addendum (2026-09-15) — `TuzdikKey` not trivial: concrete design for Kozdatu/the full game (Step 5)

D2 already fixed `TuzdikKey`'s shape (`()` without tuzdik,
`(Option<u8>, Option<u8>)` with tuzdik) but not how it enters the
canonical index function or the generator — which the Phase 3 plan
flagged as pending a decision before starting Step 5. Design adopted,
generalizing the same "independent sub-problem" pattern `kazan_blanco`
already uses (previous 2026-09-15 addendum) instead of a combined
index function:

- **Key semantics.** `TuzdikKey.0` = white's tuzdik pit (index
  `1..=pits_per_side` in the black row) or `None`; `.1` = analogous
  for black's tuzdik in the white row (`Position::tuzdik`, `tk-core`).
  A pit with a tuzdik always counts as `0` in the composition: every
  stone landing there instantly passes to its owner's kazan (Q2), so
  it is **not just another free pit** — it is excluded from the
  composition, not fixed to `0` within it.
- **Enumerating valid keys.** For a `Ruleset` with `tuzdik_enabled`,
  `valid_tuzdik_keys(rs)` walks `tw ∈ {None, 1..=P}` and, for each
  one, `tb ∈ {None, 1..=P}`, discarding `tw == Some(P)` or `tb ==
  Some(P)` if `forbid_last_pit_tuzdik`, and `tw == tb` (both `Some`,
  same numeric index) if `forbid_symmetric_tuzdik` — the same
  criterion already applied by `Position::from_parts`/TK-FEN
  (`crates/tk-core/src/notation.rs`), not a new rule. The enumeration
  order (that same walk) gives the `tuzdik_key_index` ordinal. For
  Kozdatu (`P=7`, both restrictions active): `8×8 - 2×8 (for each
  side with a fixed tuzdik, the other side walks 8 candidates: none
  fixed or 1..=7) + 1 (already subtracted twice) - 6 (remaining
  symmetric ones) = 43` valid keys — an exact number the counting
  test must verify, not something taken on faith.
- **Layer size per key.** With `active(key)` = the number of `Some`s
  in the key, that key's composition has `2·P - active(key)` free
  pits: `layer_len_for_key(P, s, key) = composition_count(2P -
  active(key), s) · 2` (the turn's `· 2`, as today). The total size of
  layer `s` is the sum over every valid key — **not**
  `composition_count(2P, s) · 2` as today's `layer_len` computes
  without tuzdik: that formula is only correct when `!tuzdik_enabled`
  (Bestemshi, the only case it's used for today) and would badly
  underestimate for any ruleset with tuzdik if applied as is.
- **File per sub-graph, generalizing `kazan_blanco`'s layout.** When
  `tuzdik_enabled`, each `(s, kazan_blanco, tuzdik_key)` is its own
  fixed-point sub-problem and its own file
  (`<s>/<kazan_blanco>/<tuzdik_key_ordinal>.tbz`); when not
  (`!tuzdik_enabled`), today's layout (`<s>/<kazan_blanco>.tbz`) does
  not change — the 21 Bestemshi layers already generated and verified
  are neither touched nor invalidated. Justification for why this
  partition remains valid (not just convenient): the classification
  of each edge is **not** "capture / no capture" by the mover — with
  tuzdik enabled a move can sow through the opponent's tuzdik pit
  halfway through and credit stones to a kazan without being a
  classic capturing move for the mover (see the comment "This does
  not hold once tuzdik is enabled" in
  `crates/tk-tablebase/src/lib.rs`), so that classification alone is
  not enough to decide which sub-graph an edge points to. The correct
  criterion, and the one the implementation actually uses, is the
  **child** position the move produces: every edge is classified by
  `(s_child, kazan_blanco_child, tuzdik_key_child)`, never by whether
  the mover captured or not. Under that criterion it remains true
  that a tuzdik, once created, is never destroyed or moved to another
  pit (`Position::tuzdik` only grows from `0` to `1..=P`, never
  back), and that creating one always coincides with a capture
  (`tuzdik_captures_on_creation`, Q2) that drops to a lower layer —
  so within a fixed sub-graph `(s, kazan_blanco, tuzdik_key)`, every
  edge whose child keeps `tuzdik_key_child = tuzdik_key` stays inside
  the same sub-graph, and every edge whose child changes
  `tuzdik_key_child` points to an already-solved lower layer with its
  own `tuzdik_key_child` — exactly the same cutoff pattern
  `kazan_blanco` already uses against the threshold, now applied by
  child position instead of by the mover's move type. The fixed-point
  engine (`fixpoint.rs`) does not change.
- **Scope of this round.** Only what's needed to *measure* is
  implemented (Step 5, "repeat Step 2"): `valid_tuzdik_keys`/
  `tuzdik_key_count` and `layer_len_for_ruleset(rs, s)` (sum per key,
  falls back exactly to today's `layer_len` when `!tuzdik_enabled`) in
  `tk-tablebase`, plus widening the binomial table (`MAX_N`/`MAX_K`,
  today sized only for Bestemshi) just enough that Kozdatu's small
  layers don't report "not representable" purely because of the
  table's size rather than the real magnitude. Actual generation (the
  three-level file format, `solve_layer` with the extra dimension) is
  work for the later Step 5 itself, conditional on measurement saying
  something fits.

## Addendum (2026-09-16) — two optimizations identified, not implemented: turn symmetry and inter-layer streaming from disk

While closing out Kozdatu's measurement above, Gonza pointed out two
improvement angles on the `peak_ram_bytes`/`tk-tbgen` cost model that
were already partly anticipated in this ADR and in `tk-tbgen`'s own
module, but never quantified or decided. They are documented here as
explicit future work, with their estimated impact, **without
implementing them this round** — the underlying reason, in both
cases, is that the concrete payoff on Kozdatu is modest against the
risk of introducing the same kind of subtle index/combinatorics bug
that has already cost several rounds in this very ADR, and Kozdatu is
an intermediate test bench, not the final goal (brief §5: 9×9, a
bound on the order of 10²⁵, where neither optimization changes the
problem's order of magnitude).

- **Turn symmetry (already anticipated in the "turn symmetry not
  exploited" addendum, 2026-09-15, for when the Kozdatu index would
  be designed — i.e. now).** A position with black to move is
  structurally the same position as one with white to move on the
  mirrored board (rows swapped, and for `TuzdikKey`, `(tw, tb)` →
  `(tb, tw)`); since the stored value is already "net stones the side
  *to move* will gain", not "net stones for white", the mirrored
  position's value is **identical, not the opposite** — no sign
  change is needed, just redirecting every query with black to move
  to its mirror with white to move. This would remove the turn's
  `· 2` factor from `layer_len`/`layer_len_for_ruleset` almost
  entirely (with care around compositions that are their own mirror,
  a Burnside-style fixed-point case that must be counted separately,
  not ignored). Impact measured on Kozdatu's real cutoff
  (`docs/history/fase-3.md` Step 5): `s = 9` goes from 5.48 to
  ~2.74 GiB, and `s = 10` from 12.22 to ~6.11 GiB — **enough for
  `s = 10` to fit too** within the default budget, but `s = 11`
  (following the same ×2.23 per-layer growth factor observed between
  `s = 9` and `s = 10`) would come out at ~13.6 GiB after the
  improvement, still over budget: the practical gain today is **one
  more layer** (`s = 10`), not a change of order of magnitude. It
  would apply equally well to the full game the day it is attacked,
  so it is not wasted effort — but it requires a new index function,
  verified with the same rigor as the rest of this ADR (exhaustive
  bijection + brute force on a toy ruleset, including the fixed-point
  case), and would touch the existing `index`/`decode`/`layer_len` in
  a way that, unlike the `TuzdikKey` extension above, would invalidate
  the 21 layers already generated if applied to Bestemshi (the same
  reason that earlier addendum already decided not to touch
  Bestemshi).
- **Streaming lower layers from disk instead of a permanent RAM cache
  (already documented as future work in
  `bins/tk-tbgen/src/main.rs`'s own module, not a hidden bug).** Today
  `tk-tbgen` never frees any already-solved `(kazan_blanco,
  TuzdikKey)` sub-graph from any lower layer, so the RAM cost of
  lower layers grows without bound as `s` grows even though each
  one's disk cost is small (2 B/entry). A generator that re-read from
  disk, on demand, the lower layers a specific capturing move needs
  (instead of keeping them all resident) would fulfill the original
  promise of the "the real solution is simpler" addendum (2026-09-15):
  real cost on disk, not in peak RAM. Related to Gonza's observation
  about "how they relate across layers": within a descent from `(s,
  kazan_blanco)`, every reachable lower layer has `kazan_blanco' >=
  kazan_blanco` (kazans are monotonically non-decreasing), so it is
  not even necessary to re-read the *whole* lower layer, only the
  range of `kazan_blanco'` equal to or greater than the layer being
  solved — an additional pruning on top of the streaming itself. This
  would matter far more when attacking the full game (where "never
  freeing anything" is structurally unviable) than for Kozdatu (where
  at small `s` the cost of lower layers, though growing, still doesn't
  dominate the measured total peak). Not implemented this round: it is
  an architectural change to the generator (lazy loading with
  retry/file reopening, analogous to what `probe.rs` already does for
  the search probe, but for the generator itself), with a real risk
  of "using a layer that was thought loaded but isn't" bugs if not
  verified with the same care as the rest of this ADR.

**On a third idea discarded in the same conversation:** computing a
layer's value *just once*, without splitting by `kazan_blanco`, and
determining the "boundary situation" that crosses the threshold
separately — this is exactly the approach the "quinta ronda" addendum
(2026-09-14/15) already tried and found incorrect: an arbitrary kazan
split that ignores the threshold gives values that disagree with the
real game from `s = 3` onward (11/440 positions, growing to 1.2% at
`s = 6`, with errors of up to 2 stones), because the threshold is a
condition on a kazan's *absolute* value, not something that can be
factored out of the margin's recursive computation. D2's kazan-less
relative margin is already the part of the idea that does work (it's
literally what gets stored); what cannot be removed is the exact
kazan split within each sub-graph, precisely because of that
interaction with the threshold. Not reopened.

## Addendum (2026-09-17) — from "future work" to decided: binomial bound, turn symmetry, and inter-layer streaming; and a new defect that precedes them all

Gonza's decision (2026-09-17), while reviewing Phase 5's closeout:
compute endgame tables for the real game (`kazakh`), "without
overdoing it, just a few layers and being efficient with symmetry".
The stated goal is not to solve the game or come close: it is for the
project's stated competitive edge ("nobody has published endgame
tables for this game", brief §5 Phase 3) to stop existing only in
Bestemshi, where today it doesn't contribute a single Elo point in a
real `kazakh` game. Full plan in `docs/history/fase-6.md` §Step 3; this
addendum fixes which of what was already identified in the two
previous addenda (2026-09-15 "turn symmetry not exploited" and
2026-09-16 "two optimizations identified") moves from future work to
decided, and adds a new defect found while preparing that measurement.

**New defect, and it comes first because it blocks measuring anything
else: the binomial bound is broken for the full game, and it is not a
combinatorics problem.** `tk-tools tablebase-stats --ruleset kazakh`
today answers `not representable` and `DOES NOT FIT` for **every**
layer, including `s = 0`, which is a single position (the starting
position with everything already captured, trivially small). The
cause is `MAX_K = 15` (`crates/tk-tablebase/src/canonical_index.rs:77`)
against the `k = pits - 1 = 17` needed to index the full game (18
pits): `binomial()` returns `None` for any `kazakh` layer, with the
layer's actual size never coming into play. The command's own help
message attributes that `not representable` to large layers being on
the order of 10²⁵, which is true for large layers and false for
`s = 0`, and that is why the defect went unnoticed in Phases 3 and 5:
nobody had measured `kazakh` with `tablebase-stats` until now.

**Decision:** raise `MAX_K` to 17 (and `MAX_N` as much as that
requires, checking that the resulting coefficients stay well clear of
overflow) so the full game becomes measurable — `C(64, 17) ≈ 1.38e15`,
four orders of magnitude below `u64::MAX ≈ 1.8e19`, so there is no
need to change `binomial_table`'s type. And fix `tablebase-stats`'s
help text so it explicitly distinguishes "outside this crate's
precomputed table" (a mechanical fix, says nothing about whether the
layer fits) from "too large to fit the memory/disk budget" (what D6
actually decides). Without this, the brief's mandatory step — measure
before generating (this ADR's D6) — cannot be carried out for the real
game, and any figure published so far about how many `kazakh` layers
fit was an unmeasured guess, not a result.

**Turn symmetry: adopted.** Picks up what the 2026-09-15 and
2026-09-16 addenda already reasoned through and quantified: the
stored value is "net stones for the side to move" (D2), so the mirror
position (pit rows swapped, turn flipped, and in `TuzdikKey`, `(tw,
tb)` → `(tb, tw)`) is worth **the same, not the opposite** — no sign
change is needed in the probe, just redirecting every query with black
to move to its mirror with white to move. This removes the turn's
`· 2` factor from `layer_len`/`layer_len_for_ruleset` almost entirely.
It is implemented, and enters as a **new file format version**
(`FORMAT_VERSION` incremented), coexisting with the current version,
so that the 21 Bestemshi layers already generated and verified
(`s = 0..20`, `FORMAT_VERSION = 1`) keep being read as is and are
neither invalidated nor regenerated.

Non-negotiable verification plan, given this ADR's history (five
rounds of subtle index/algorithm bugs before reaching a correct
fixed-point engine): (1) exhaustive bijection test on the new index
function, cross-checked against the current function wherever both
must agree; (2) cross-check against brute force on a toy `Ruleset`,
the same kind of independent oracle that already exposed the five
previous bugs; (3) the fixed-point case (compositions that are their
own mirror under the turn involution, Burnside-style) counted
**explicitly** within the index, not ignored or assumed negligible —
it is exactly the kind of edge case that has already cost whole rounds
in this very ADR, and direct precedent for why a mis-counted edge case
here would produce the same kind of silent error as the five previous
ones.

**Reading lower layers from disk: adopted.** Today `tk-tbgen` never
frees any already-solved `(kazan_blanco, TuzdikKey)` sub-graph from
any lower layer, so the real ceiling is RAM (8 GiB by default), not
disk (50 GiB), even though each layer's disk cost is much smaller
(2 B/entry). The shortcut the 2026-09-16 addendum already identified
is adopted: within a descent from `(s, kazan_blanco)`, every reachable
lower layer has `kazan_blanco' >= kazan_blanco` (kazans are
monotonically non-decreasing), so there is no need to re-read the
whole lower layer, only the range of `kazan_blanco'` equal to or
greater than that of the layer being solved — lazy loading with
retry/file reopening, analogous to what `probe.rs` already does for
the search probe, but on the generator's side.

**Why now and not before.** In the two previous rounds (2026-09-15 and
2026-09-16) both optimizations were deliberately left unimplemented
because the cost of invalidating Bestemshi did not pay off against the
benefit while the next real step was Phase 3's Step 4 (probe in
`tk-search`), not squeezing out more layer headroom. That calculation
changes in Phase 6: the explicit goal is no longer Bestemshi, it is
for the project's competitive edge to also exist in the real game, and
the two optimizations (plus the binomial-bound defect found this same
round) are a direct requirement of that goal — Gonza's decision
(2026-09-17) to compute real-game tables "without overdoing it, just a
few layers and being efficient with symmetry" — not an optional
incremental improvement.

## Addendum (2026-09-17, Phase 6 closeout) — reading from disk stays adopted but unimplemented, and why

The previous addendum from this same date declared both optimizations
**adopted**. Only one was implemented: turn symmetry. Reading lower
layers from disk was **not**, and the reason is not an oversight but
that the criterion justifying it stopped applying partway through.

The reasoning was: generation's ceiling is RAM, not disk, because
`tk-tbgen` never frees any already-solved sub-graph. That remains
true. What changed is that **symmetry alone was enough for this
phase's goal**: with half the entries per file, the real game's layer
`s = 7` came to fit with 7.65 GiB peak against the 8 GiB budget,
measured live, not estimated. And the goal Gonza stated when opening
the phase was "a few layers, without overdoing it", not reaching the
machine's limit.

Implementing *streaming* would have opened up `s = 8` and maybe
`s = 9`, but at a compute cost that grows by a factor of between 3 and
4.4 per layer (measured: `s = 5` 24.5 s, `s = 6` 108 s, and the full
range up to `s = 7` about 10 minutes) and, above all, with the same
kind of index risk this ADR has been paying for across seven addenda.
It did not pay off within this phase.

**It remains adopted as a decision and pending as an implementation**,
with its explicit reopening criterion: the day `s = 7` needs to be
exceeded in the full game, it is the first thing to do, because the
disk budget (50 GiB) is nowhere near exhausted — `s = 0..7` take up
5.75 GiB — and the RAM one is already at the edge. Until that layer is
wanted, there is nothing to gain.

Note for anyone reading the code: `bins/tk-tbgen/src/main.rs`'s doc
comment says it is not implemented. That is not a contradiction with
the previous addendum, it is this addendum: decided yes, written no.

## Addendum (2026-10-14) — non-blocking layer loads under a clock (roadmap 4.9)

**Finding** (`benches/RESULTS.md`, 2026-10-14): `Probe` read a whole
`(s, kazan_blanco, TuzdikKey)` file synchronously on the search thread at its
first use. A page-cache hit costs 0.2-1.4 ms, but a miss after the drive has
idled stalls 27-38 ms. In a 200-pair `movetime=100` replica, 838 sub-graph
loads in 299 tablebase moves, and every one of the 11 moves over 120 ms
contained a 27-38 ms load (the clock is checked per batch, so a move overshoots
by the batch holding the load); the original run had 3 forfeits in 30770
moves.

**Decision.** `Probe` has a `LoadMode` (`set_load_mode`):

- `Blocking` (the default): unchanged, the read happens on the calling thread.
- `NonBlocking`: on a miss of a tuzdik-aware layer the probe queues the read on
  a background thread (one per `Probe`, started on the first miss, joined on
  drop) and answers `None`, so the leaf is valued by the network as for any
  position outside the tablebase. A file is queued once; the loaded, validated
  layer is moved into the cache by the next miss (`try_recv`), so a hit is the
  same lock-free `HashMap` lookup as before. A failed load is cached as "not
  covered", as before. Plain (Bestemshi) layers always load blocking.

`AzAgent` sets `NonBlocking` on its probes (main and per-thread helpers) for a
search whose effective budget has a time limit, and `Blocking` otherwise.
**Fixed nodes or depth stay deterministic and bit-identical to before**; under a
clock a cold layer is unknown for the move that first requests it (and for
following ones until the read lands, normally within a few ms), and a clock
search is not reproducible anyway. Self-play never builds `AzAgent` and stays
blocking. The classical `ab` `tb=` stays `Blocking`: its probes feed a
transposition table and cut-offs, so an "unknown" that later becomes exact
would pollute the table, and it is not part of the measured problem.
