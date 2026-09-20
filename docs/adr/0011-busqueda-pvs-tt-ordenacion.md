# ADR 0011 — Classical search: PVS with iterative deepening, transposition table, ordering, and domain extension

- **Status:** Accepted
- **Date:** 2026-09-13
- **Phase:** 2

## Current status (2026-09-20)

Superseded on ordering by the 2026-09-14 addendum: killers and
static-gain move-preview ordering measured no Elo and were **removed
from the code** (no `killers`/`static_order`/`static_min_depth` in
`AgentSpec`); history switched from a `[color][pit]` dimensionality to
a single `[color][5-bit index]` array and stays enabled by default; the
symmetric domain extension (by the opponent's capture) was never
implemented, only the own-capture/tuzdik extension exists, disabled by
default. Fail-soft PVS remains the default algorithm; MTD(f) is an
available option, measured worse by SPRT. No open item;
`crates/tk-search/src/search.rs` still holds the search.

## Context

Brief §5, Phase 2 asks for an alpha-beta engine with iterative
deepening, aspiration windows, PVS (or MTD(f), to be measured), a
transposition table with depth-and-age replacement, move ordering, and
a domain-specific "stabilization search". It explicitly forbids the
null move: passing the turn can be advantageous in this game, so the
pruning would be unsound. The branching factor is ≤ 9 (≤ 18 with
optional tuzdik), moves are always "noisy" (every sowing move shifts
stones, there are no quiet moves or hanging captures like in chess),
and `Score` is a bounded stone margin (ADR 0009), not a mate value.

## Options

1. **Fail-soft PVS** over iterative deepening with aspiration windows.
   Standard, robust, easy to instrument.
2. **MTD(f)**: repeated null-window searches converging to the value;
   the algorithm used to solve Kalah. It depends heavily on TT quality
   and on the evaluation's granularity (here hundredths: many possible
   iterations).
3. Flat alpha-beta with no TT: ruled out, does not scale.

For the TT: (a) one entry per index, (b) buckets of 2–4 entries with
depth/age replacement. For ordering: TT move, static gain (capture +
tuzdik), killers, history; each component measured separately.

## Decision

- **Main algorithm: fail-soft PVS** with iterative deepening
  (`1..=depth`) and an aspiration window of ±50 hundredths around the
  previous iteration's value, exponential reopening (×2, ×4, then full
  window). Always returns the best move from the **last completed
  iteration**; an iteration interrupted by time/nodes does not replace
  the previous one unless it has already improved the root's first
  move.
- **MTD(f)** is implemented as a selectable alternative
  (`algo=pvs|mtdf`) on the same TT and compared by SPRT at fixed nodes
  (plan §Step 5). Whichever measures better wins; the other remains
  available as a documented option.
- **No null move**, not even as an option: brief §5.
- **No classical "quiescence" search**: there are no quiet moves to
  justify it. Instead, **domain extension**: +1 half-move when the move
  played captures ≥ `k` stones or creates a tuzdik, and when the
  opponent has a capture ≥ `k` available; total depth cap = 2 × nominal
  depth. The parameters are agent options, and the extension is only
  kept if it passes SPRT.
- **Transposition table**: `Vec<Bucket>` with 4 entries of 16 bytes per
  bucket (`key: u64`, `score: i16`, `eval: i16`, `depth: u8`,
  `bound: u8` — exact / lower bound / upper bound —, `mv: u8`,
  `age: u8`), size in MB rounded to a power of two, indexed by
  `Position::zobrist()` (includes kazans, ADR 0004). Replacement:
  first an entry with the same key; otherwise the one with the lowest
  `depth`, penalizing entries whose age differs from the current one.
  Age advances on every `choose` (every move of the game); `new_game`
  clears the table. Stored `Score` values are absolute margins: there
  is no adjustment for distance to the root as with chess mates.
- **`ply` is not part of the key** (ADR 0004): two identical positions
  at different distances from `max_plies` share an entry. A known
  imprecision, only relevant in games nearing 500 half-moves; it is
  accepted.
- **Ordering**: (1) TT move; (2) static gain, computed by making and
  unmaking every legal move (≤ 18 33-byte `make_move` calls; the gain
  is the increase in one's own kazan plus a bonus for a created
  tuzdik); (3) two killers per depth; (4) history
  `[color][pit][declines]` with a `depth²` increment and aging by
  division. Each component can be toggled by option to measure it; the
  ones that add no Elo are removed.
- **Terminals**: `is_terminal` at every node (fixed order from ADR
  0005); value = `terminal_score(outcome, side)` (ADR 0012). No
  distance correction. If the engine is observed to delay won
  victories, a 1-hundredth-per-half-move penalty will be measured.
- **Budget** (`Budget`, ADR 0009): the clock is checked every 1,024
  nodes; nodes are counted exactly; depth stops the deepening. Whichever
  present limit is most restrictive is honored. An external atomic
  `stop` flag allows aborting from another thread (TKP protocol, ADR
  0013).
- **Interface**: `tk_search::Searcher`, reusable across moves (TT,
  killers, history, statistics), with
  `search(&Position, &Ruleset, &Weights, Budget, on_iteration) -> AgentReport`;
  `tk-agents` wraps it in the `ab` agent (`ab-classic` in the brief).
- **Endgame-table probe hook** (Phase 3): the search loop leaves a
  single entry point `probe(&Position) -> Option<Score>` that in this
  phase returns `None`; nothing further is designed beyond that.

## Consequences

- The engine is deterministic at fixed nodes and depth (same
  `Position`, `Budget`, weights, and TT size → same `AgentReport`),
  which enables exact tests and reproducible pairings (brief §7.2).
- Every algorithmic variation (MTD(f), extension, killers, history) is
  an agent option measurable by SPRT from `tk-arena-cli`, with no
  recompilation.
- Giving up the null move and quiescence search makes nominal depth
  "honest": depth `n` means `n` full half-moves plus extensions.
- The 4-entry-bucket TT takes up the same space as one entry per index
  but requires measuring the cost of the linear search inside the
  bucket (plan §Step 4).
- **Note (2026-09-14):** the list of ordering and extension components
  in §Decision and §Options describes the design *proposed* in this
  ADR, not the state in force after the SPRT of plan §Step 5. The
  addendum below is the source of truth on what remains active, what
  was left disabled by default, and what was removed from the code.

## Addendum (2026-09-14) — Step 5 SPRT: extension, MTD(f), killers, history, and static ordering

All figures and files are in
`experiments/log/2026-09-13-phase2-ab-classical-search.md`, sections
"Step 5 — search components (SPRT at fixed nodes)" and "Step 5 —
ordering components (SPRT at fixed time)"; agent A is always the variant being
measured
against the `ab:hash=16` base (or against another variant, where
noted).

- **Domain extension (`extend_capture`, D5 above).** Only half of what
  the §Decision describes was implemented and measured: the extension
  from the move itself (capture or tuzdik ≥ `k`). The symmetric
  extension mentioned in the original Step 5 plan — also extending
  when **the opponent** has a capture ≥ `k` available — was **never
  implemented**; there is no option or code for it in
  `crates/tk-search/src/search.rs`. With fixed nodes (`nodes=20000`),
  `extend=2` loses −67.6 Elo [−90.0, −45.8] (346 pairs, H0,
  `fase2-sprt-extend2.json`) and `extend=10` loses −18.2 Elo
  [−29.9, −6.6] (1242 pairs, H0, `fase2-sprt-extend10.json`) against
  the base with no extension. It remains **disabled by default**
  (`extend_capture: 0` in `Options::default()`), available as a
  documented option.
- **MTD(f) (`algo=mtdf`).** Measured by SPRT at fixed nodes against
  PVS: −56.2 Elo [−76.4, −36.4] (377 pairs, H0, `fase2-sprt-mtdf.json`).
  Fail-soft PVS remains the default algorithm; MTD(f) stays as a
  selectable option (`algo=pvs|mtdf`) as the §Decision foresaw, no
  changes on that point.
- **Killers.** Two independent SPRTs, neither showed a measurable
  contribution: at fixed nodes, removing them (`killers=0`) gives
  −1.9 Elo [−7.2, +3.5] (5662 pairs, H0,
  `fase2-sprt-no-killers.json`); at fixed time, having them (`killers`,
  A = with killers) gives −3.4 Elo [−9.5, +2.8] (4239 pairs, H0,
  `fase2-sprt-t-killers.json`). Unlike the extension and MTD(f),
  killers were not left as a disabled option: they were **removed from
  the code** (commit `a3e662f`, "remove killers — no measurable Elo
  contribution"). There is no `killers` option in `AgentSpec` nor a
  killers field in `Searcher` since that commit; the §Decision and
  §Options above, which list them as an ordering component, are
  outdated on that point.
- **History.** Contributes positive, measurable Elo at fixed time:
  removing it (`history=0`, A = base with history, B = without
  history) shows that having it gains +8.1 Elo [+2.1, +14.2]
  (4363 pairs, H1, `fase2-sprt-t-history.json`); at fixed nodes,
  removing it showed no loss ≥5 Elo (`history=0`: −1.8 Elo
  [−7.0, +3.5], 5599 pairs, H0, `fase2-sprt-no-history.json`) but that
  row only rules out a large loss, it does not measure whether it
  contributes (see the methodology note in `ELO.md`). With the
  fixed-time SPRT as positive evidence, history **stays enabled by
  default** (`Options::history: true`), unchanged from §Decision.
- **Static-gain ordering (capture/tuzdik, previewed with
  `make_move`/`unmake_move`).** Two fixed-time SPRTs, neither showed
  that having it active contributes Elo: disabling it entirely
  (`static_order=0`, A = without preview) gains +5.4 Elo [+1.1, +9.8]
  over always having it active (8469 pairs, H1,
  `fase2-sprt-t-no-static.json`); restricting it to remaining depth ≥4
  (`static_min_depth=4`, A = with the threshold) gains +5.3 Elo
  [+1.0, +9.7] over always having it active (8515 pairs, H1,
  `fase2-sprt-t-static-min4.json`); and comparing those two variants
  against each other, the depth threshold adds nothing over not
  previewing at all (−0.9 Elo [−5.5, +3.8], 7510 pairs, H0,
  `fase2-sprt-t-static-min4-vs-off.json`). Combined reading: static
  preview **never wins** against not having it (same search tree, only
  the amount of extra per-node work changes). It was **removed from
  the code** (commit `384276f`, "remove static-gain ordering — no Elo
  contribution; same tree as `static_order=0`"). Neither `static_order`
  nor `static_min_depth` exist in `AgentSpec` since that commit. The
  §Options above, which lists it as an ordering component with an
  activation option, is outdated on that point; and the original
  §Decision anticipated measuring it, not that it would vanish from the
  code.

**Current state of ordering** (source of truth, supersedes §Decision on
this point): (1) TT move; (2) history `[color][5-bit `Move` index: pit
+ decline bit]` — a single 32-slot dimension
(`history: [[i32; 32]; 2]`, indexed by `m.raw() & 0x1F`, not
`[color][pit]` with the pit and the "decline tuzdik" bit as two
separate dimensions), with a `depth²` increment and aging by division;
detail on this dimensionality reduction from the original design in
`docs/history/fase-2.md` §Deviations. No killers, no static-gain
ordering. The domain extension by own capture/tuzdik exists as an
option disabled by default; its symmetric variant (extension by the
opponent's capture) is not implemented. Default algorithm: fail-soft
PVS; MTD(f) remains available as an option.
