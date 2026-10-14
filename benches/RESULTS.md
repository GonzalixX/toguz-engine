# `tk-core` performance results

Historical record of the measurements of `benches/movegen.rs`, `benches/eval.rs`, `benches/search.rs` and
`benches/mcts.rs`. Each entry
notes the machine, compiler and commit measured; without those three data the figures
are not comparable with one another.

How to reproduce:

```
cargo bench --workspace          # all measurements
cargo bench -p tk-benches --bench movegen -- make_unmake   # criterion 7 only
```

Criterion is single-threaded on purpose: the brief's criterion 7 is measured **per
core**. The position corpus is generated with a fixed seed (`SEED` in
`movegen.rs`), so two runs on different machines measure exactly
the same positions.

---

## 2026-09-13 — Phase 0 baseline

| Item | Value |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS w/ Radeon 780M (8 cores / 16 threads, 3.80 GHz nominal) |
| System | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc`, LLVM 22.1.8 |
| Profile | `bench` (inherits `release`: `lto = "thin"`, `codegen-units = 1`; the `profiling` profile adds `debug = 1`) |
| Criterion | 0.5.1, 100 samples, 3 s warm-up, ~5 s of measurement per bench |
| `tk-core` commit measured | `27fa69d` (`fix(core): atsyrau adjudication outside make_move…`) |
| Tree state | clean except `crates/tk-core/src/notation.rs` (work in progress by another agent, off the hot path) |

The intervals are the ones criterion gives (95 % bootstrap). A first run whose
intervals were ±8 % was discarded because of contention with another process on
the same machine; the two clean runs that followed agree within 1 % and are the
ones recorded here.

### Position corpus

64 positions per ruleset and phase, obtained by playing random games with a
fixed seed from `Position::initial` and keeping the position reached at a
specific half-move (games that end earlier are discarded). The half-moves were
chosen from the observed length of random games (median 119 half-moves in
kazakh, 71 in kozdatu, 57 in bestemshi):

| Ruleset | opening | middlegame | endgame | Legal moves in the corpus |
| --- | --- | --- | --- | --- |
| kazakh (9×9, 162 stones) | ply 4 | ply 40 | ply 100 | 538 / 498 / 402 |
| kozdatu (7×7, 98 stones) | ply 4 | ply 30 | ply 70 | 400 / 376 / 267 |
| bestemshi (5×5, 50 stones) | ply 4 | ply 20 | ply 45 | 279 / 265 / 222 |

The opening is sampled at half-move 4 and not 0 because the initial position is
a single position; the "from the initial position" case is covered by the
`perft` macro-benchmark. `kyrgyz` is not measured separately: today it is
identical to `kazakh` except for `capture_leaves_one`, which is still `false`
(Q6).

### `make_move` + `unmake_move` — brief criterion 7

Performance in **moves per second per core**. Each node is copied once and on
that copy all its legal moves are played and unplayed, which is exactly the
inner loop of a search.

| Ruleset / phase | Time per node (mean) | Moves/s (mean) | 95 % CI | ns per move |
| --- | --- | --- | --- | --- |
| kazakh / opening | 11.838 µs | **45.45 M** | 45.25 – 45.59 M | 22.0 |
| kazakh / middlegame | 9.2290 µs | **53.96 M** | 53.88 – 54.03 M | 18.5 |
| kazakh / endgame | 5.8638 µs | **68.56 M** | 68.42 – 68.67 M | 14.6 |
| kozdatu / opening | 7.6573 µs | 52.24 M | 52.05 – 52.39 M | 19.1 |
| kozdatu / middlegame | 6.0535 µs | 62.11 M | 61.74 – 62.38 M | 16.1 |
| kozdatu / endgame | 3.9102 µs | 68.28 M | 68.05 – 68.47 M | 14.6 |
| bestemshi / opening | 4.5135 µs | 61.82 M | 61.62 – 61.96 M | 16.2 |
| bestemshi / middlegame | 3.7089 µs | 71.45 M | 71.35 – 71.55 M | 14.0 |
| bestemshi / endgame | 2.8273 µs | 78.52 M | 78.19 – 78.81 M | 12.7 |

**Key figure: 45.4 M make+unmake per second per core in the worst case
measured (kazakh, opening), 68.6 M in the best; ~54 M in the middlegame, which is
where the search will spend its time.** The brief's target is > 20 M, so
criterion 7 is met with a margin of **2.3× in the worst case and 2.7× in the
representative case**. This confirms the ~50 M that the previous review measured.

The cost per move drops as the game advances because there are fewer stones on
the board and the sowings are shorter: in the opening the origin pit
has 9 stones (half a lap of the 18-pit ring) and in the endgame it usually has
2 or 3.

### `legal_moves`

Performance in positions per second (one call per position, reusing
the same `MoveList`).

| Ruleset / phase | Time per 64 positions | Positions/s (mean) | 95 % CI | ns per position |
| --- | --- | --- | --- | --- |
| kazakh / opening | 577.59 ns | 110.81 M | 110.38 – 111.14 M | 9.03 |
| kazakh / middlegame | 565.56 ns | 113.16 M | 112.80 – 113.45 M | 8.84 |
| kazakh / endgame | 530.36 ns | 120.67 M | 119.77 – 121.42 M | 8.29 |
| kozdatu / opening | 460.62 ns | 138.94 M | 138.34 – 139.37 M | 7.20 |
| kozdatu / middlegame | 457.36 ns | 139.93 M | 139.58 – 140.19 M | 7.15 |
| kozdatu / endgame | 419.57 ns | 152.54 M | 152.22 – 152.80 M | 6.56 |
| bestemshi / opening | 367.54 ns | 174.13 M | 172.68 – 175.23 M | 5.74 |
| bestemshi / middlegame | 359.47 ns | 178.04 M | 177.64 – 178.39 M | 5.62 |
| bestemshi / endgame | 351.84 ns | 181.90 M | 181.11 – 182.42 M | 5.50 |

Generating a node's moves costs ~9 ns in kazakh, less than half of what a
single make/unmake pair costs. With `tuzdik_mandatory = true` (the default
value of the four rulesets) the loop simulates no sowing; with optional
tuzdik (Q1) it would be considerably more expensive, because each candidate
pit would require a `sow_preview`.

### `compute_key` (full Zobrist recomputation)

| Ruleset / phase | Time per 64 keys | Keys/s (mean) | ns per key |
| --- | --- | --- | --- |
| kazakh / opening | 373.80 ns | 171.22 M | 5.84 |
| kazakh / middlegame | 377.19 ns | 169.68 M | 5.89 |
| kazakh / endgame | 378.97 ns | 168.88 M | 5.92 |
| kozdatu / opening | 393.09 ns | 162.81 M | 6.14 |
| kozdatu / middlegame | 379.52 ns | 168.63 M | 5.93 |
| kozdatu / endgame | 375.11 ns | 170.62 M | 5.86 |
| bestemshi / opening | 392.99 ns | 162.86 M | 6.14 |
| bestemshi / middlegame | 438.62 ns | 145.91 M | 6.85 |
| bestemshi / endgame | 388.27 ns | 164.83 M | 6.09 |

The full recomputation costs ~5.9 ns and is independent of the ruleset, as
expected: `compute_key` always walks the 18 pits of `MAX_PITS`, not
only the active ones. Compared with the 14–22 ns of a complete move, **the
whole key recomputation costs between 27 % and 40 % of what a move
costs**. This is the quantitative confirmation of what ADR 0004 anticipates: in
this game incremental update does not save much
compared with recomputation, because a sowing touches almost the whole board. See
candidate optimisation C3.

### `perft(6)` from the kazakh initial position — macro-benchmark

| Metric | Value |
| --- | --- |
| Time | 2.0385 ms (95 % CI: 2.0315 – 2.0466 ms) |
| Tree nodes | 409,114 (= 1 + 9 + 73 + 613 + 5,199 + 43,184 + 360,035) |
| **Nodes/s** | **200.7 M** (95 % CI: 199.9 – 201.4 M) |
| Leaves/s | 176.6 M |
| make/unmake actually executed | 49,078 → **24.1 M/s end to end** |
| `legal_moves` executed | 49,079 |

`perft` cuts at depth 1 and returns `moves.len()` without playing the leaves,
which is why the tree's 409,114 nodes are enumerated with only 49,078 make/unmake
pairs.

This number is the important one for calibrating expectations: **end to
end, with recursion, terminal detection, move generation and without a hot
corpus in L1, the result is 24.1 M make/unmake per second, against the
45–69 M of the microbenchmark.** The microbenchmark is optimistic by a factor of ~2
because its 64 positions and the Zobrist table rows they touch fit
comfortably in cache. Even so, the realistic figure remains above the 20 M
target.

Approximate breakdown of `perft(6)` time, with the unit costs measured
above:

| Component | Calls | Unit cost | Time | % |
| --- | --- | --- | --- | --- |
| `make_move` + `unmake_move` | 49,078 | ~22 ns | ~1.08 ms | ~53 % |
| `legal_moves` | 49,079 | ~9.0 ns | ~0.44 ms | ~22 % |
| Rest (recursion, `is_terminal`, `MoveList::new`, cache misses) | — | — | ~0.52 ms | ~25 % |

---

## Arena (Phase 1)

Measured with `tk-arena-cli`, not with `criterion` (it is a macro-benchmark of the
whole referee + agents + result-writing system, not a hot path of `tk-core`).
Same machine and toolchain as the baseline above, 16 logical threads, `--release` binary.

| Item | Value |
| --- | --- |
| Command | `./target/release/tk-arena-cli match --agent random --agent random --pairs 5000 --seed 3 --threads 8` |
| Games | 5000 pairs = 10,000 games, kazakh ruleset, `tc=depth=1`, random openings of 4 half-moves |
| Threads | 8 |
| Playing time (games only) | 0.047 s → **≈ 212,000 games/s** |
| Full process time (includes writing ~15 MB of TKN) | 0.37 s |
| Peak memory (10,000 games) | 168 MB |
| Peak memory (100,000 games, same configuration) | 963 MB |
| Blockages observed | None |

Meets the brief's acceptance criterion 2 (Phase 1): 10,000 fast games
without memory leaks or blockages.

**Note on memory retention:** peak memory grows
roughly linearly with the number of games (~10 KB per
`GameRecord`), because `tk-arena::tournament` accumulates all the
`GameRecord`s of the run in memory until the end, to write the combined JSON and TKN
in one go (`report::to_json`/`to_tkn`). It is not a
leak — the memory is released when the process ends and is proportional to the
number of games, not growing without bound within a single game —,
but for massive runs (hundreds of thousands or millions of games, typical of
Phase 5, training) the games will have to be written streaming
instead of accumulated. Noted as pending; the `tk-arena` code was not touched in this closing.

## Candidate optimisations

None has been applied. Criterion 7 is already exceeded by 2.3× in the worst case
measured and by 1.2× in the realistic `perft` measurement, and Phase 0's `tk-core`
is being touched by another agent; touching the hot path now only adds
risk of a correctness regression with no need. They are documented here
with their evidence for when Phase 2 (search) asks for them.

### C1 — `MoveList::new()` initialises 18 bytes per node

`MoveList::new()` builds `[Move::NONE; MAX_PITS]`, that is, it writes 18
bytes that `legal_moves` will partially overwrite and that nobody reads
beyond `len`. `tk_core::perft::perft` and `perft_stats` create a new `MoveList`
at every internal node.

- **Evidence:** in `perft(6)` there are ~49,000 internal nodes; 18 bytes of `memset`
  per node are ~0.9 MB of redundant writes. It falls within the ~25 % "rest" of
  the table above. LLVM removes part of the initialisation
  when `legal_moves` is inlined, but not all of it.
- **Estimated gain:** 1–3 % on `perft`. Imperceptible in the microbenchmark,
  which reuses a single `MoveList`.
- **Fix without `unsafe`:** no need to touch `MoveList`. It is enough for the
  caller to reuse one `MoveList` per depth level (`legal_moves` already
  does `out.clear()` on entry). Phase 2's search will anyway have a move
  buffer per ply, so **this fixes itself** once the search exists; in `perft` it
  would be fixed by passing a `&mut [MoveList]`
  through the recursion, at the cost of muddying an API that is readable today.
- **Worth it now?** No.

### C2 — `MoveList::push` uses `assert!` instead of `debug_assert!`

`push` checks `assert!((self.len as usize) < Self::CAPACITY)` on every
generated move, that is 8–9 times per node in kazakh, with its panic branch
on the hot path.

- **Evidence:** `legal_moves` costs 9.0 ns per position (≈1.07 ns per generated
  move) for a loop that only reads a `u8`, compares and writes a `u8`.
  There is room, but little absolute room: `legal_moves` is 22 % of
  `perft` time.
- **Careful:** changing it to a plain `debug_assert!` probably will **not** improve
  anything. Today the `assert!` is exactly what proves to LLVM that
  `self.moves[self.len as usize]` is in range; when removed, the
  indexing recovers its own bounds check and its own panic branch. The
  form that does eliminate both is to write through
  `self.moves.get_mut(self.len as usize)` and treat `None` as a failed
  `debug_assert`, or keep `len` as a type the compiler knows to be
  bounded.
- **Estimated gain:** ≤ 2 % on `legal_moves`, ≤ 0.5 % on `perft`.
  It could be 0 or negative if done the naive way.
- **Worth it now?** No. If it is ever done, with measurement before and
  after, not "because an `assert!` on the hot path looks bad".

### C3 — Zobrist key: recompute at the end instead of incrementally

`make_move` maintains the key incrementally: each `set_pit` does two
reads of `ZOBRIST.pit[i]` and two XORs. A full-lap sowing
touches all 18 pits, that is ~36 scattered reads, plus kazans, tuzdik and turn.

- **Evidence:** `compute_key` walks the whole board in 5.9 ns (18 + 4
  scattered reads), while a complete move costs 14–22 ns.
  For long sowings (middlegame and endgame, where most nodes are) the
  incremental path does **more** table work than a full recomputation.
  For short sowings (1–3 stones) it does much less.
- **Estimated gain:** between −5 % and +10 % depending on the phase; the interesting
  variant is not "always recompute" but "recompute when
  `touched == ring`", which is when the incremental one loses. Optimistic
  estimate: 5 % in the middlegame. It has to be measured, not reasoned.
- **Cost:** the property "the key never goes out of sync by
  construction" that ADR 0004 explicitly values is lost, and there would be two key
  update paths to keep in sync. It does not change the value of
  any key, so it does not break on-disk formats.
- **Worth it now?** No. Review in Phase 2, when the transposition table
  gives a real reason to look at the key cost.

### C4 — Size of the Zobrist tables against the L1 cache

The tables take `18 × 163 + 2 × 163 + 2 × 10 + 1 = 3,281` 64-bit values
= **26.2 KB**. A Zen 4 core's L1d is 32 KB, so the tables
alone are 82 % of L1d.

- **Evidence:** in the microbenchmark, the 18 rows that `compute_key` touches
  are hot and each scattered read comes out at ~0.33 ns, that is, all
  hit in L1. That is precisely the reason the microbenchmark gives
  45–69 M/s and `perft` only 24.1 M/s: as soon as the search tree brings
  cache pressure, the tables are no longer all resident. Each pit
  row measures 163 × 8 = 1,304 B, so two consecutive pits never share a
  cache line: a full-lap sowing touches ~36 distinct lines,
  ~2.3 KB.
- **Option:** ADR 0004 itself contemplates it: reducing the range of hashed
  quantities (e.g. `0..=63` folding by modulo) would take the pit table
  from 23.5 KB to 9.2 KB (total ~11.9 KB, 2.2× less), at the cost of collisions
  between positions that differ by multiples of 64 stones in a pit.
- **Estimated gain:** 5–15 % in a real search context (it would not show
  in the microbenchmark, which already always hits in L1). It is the candidate with
  the most headroom of the four, and also the most costly: it changes the value of
  all keys, and ADR 0004 declares the seed and order of the tables
  part of the on-disk file format.
- **Worth it now?** No, and even less before having a search that
  allows measuring the effect. In Phase 2, with the transposition table
  competing for cache, it is the first thing to measure again.

### C5 — `has_legal_move` on every `make_move`

After each move, `make_move` checks the victory threshold and, if it has not been
reached, calls `has_legal_move` to detect atsyrau: up to 9 more reads
plus a `tuzdik_index`, in a move that costs 14–22 ns in total.

- **Evidence:** indirect. It is not isolated in any bench; it is part of the cost
  per move in the criterion 7 table.
- **Option:** keep in `Position` a per-row stone counter, or a
  bitset of non-empty pits, and query it in O(1).
- **Estimated gain:** 5–8 % on `make_move`, but **requires an ADR**:
  it changes the representation of `Position` (ADR 0003) and the contents of `Undo`,
  and adds redundant state that has to be kept in sync on every
  `set_pit`, which eats part of the gain.
- **Worth it now?** No.

## Recommendation

**Apply no optimisation now.** Criterion 7 is met with 45.4 M
make+unmake per second per core in the worst case measured (2.3× the 20 M
target) and with 24.1 M in the realistic end-to-end `perft` measurement;
the five candidates add up, being optimistic, to 15–25 % and three of them
(C3, C4, C5) touch invariants that ADR 0004 or ADR 0003 declare
stable.

**Postpone to Phase 2**, in this order: C4 (Zobrist tables against the
cache) is the only one with a double-digit gain and can only be really measured
when the transposition table competes for L1; C3 and C5 are re-evaluated
then with the search profile in front; C1 disappears by itself as soon as the
search has a move buffer per ply; C2 is noise.

---

## Search (Phase 2)

Measured with `benches/search.rs` (criterion) and, for the A/B experiments,
with an external harness that runs the same ten positions and takes the best
of 30 timings (depth 7) or of 3 (depth 9). The brief's acceptance criterion 4:
**> 2 M nodes/s per core** in full play.

| Item | Value |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS (same machine as the Phase 0 baseline) |
| System | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc` |
| Profile | `bench` (inherits `release`: `lto = "thin"`, `codegen-units = 1`) |
| Date | 2026-09-13 |
| Commit measured | `7f26d9c` + this step (Step 4 of `docs/plans/fase-2.md`) |
| Command | `cargo bench -p tk-benches --bench search` |
| Search | `Searcher::new(Weights::default(), Options { hash_mb: 16, ..Default })`, `Budget::depth(7)`, single thread, `new_game()` before each measurement (table, killers and history clean, so each repetition walks the same tree) |

### Corpus

Ten kazakh positions: the initial one and nine sampled from random games with a
fixed seed (`SEED = 0x7047_557A_0000_0003`) at half-moves 10, 20, …, 90. The
bench prints each one's TK-FEN.

### Nodes per second at depth 7 — criterion 4

No changes on the hot path (see §Experiments): "before" and "after"
are the same search; the second time column is criterion's second run
and gives the scale of the noise (±10 % in searches of 1–3 ms).

| Position | Nodes | Time (1st run) | Time (2nd run) | M nodes/s (criterion median) |
| --- | --- | --- | --- | --- |
| ply000 (initial) | 25,325 | 3.25 ms | 3.09 ms | 7.8 – 8.2 |
| ply010 | 9,515 | 1.22 ms | 1.11 ms | 7.8 – 8.6 |
| ply020 | 15,109 | 1.74 ms | 1.63 ms | 8.7 – 9.2 |
| ply030 | 9,206 | 1.03 ms | 1.04 ms | 8.9 |
| ply040 | 637 | 58.6 µs | 57.7 µs | 10.9 – 11.0 |
| ply050 | 12,342 | 1.39 ms | 1.32 ms | 8.9 – 9.3 |
| ply060 | 4,470 | 470 µs | 470 µs | 9.5 |
| ply070 | 4,593 | 469 µs | 377 µs | 9.8 – 12.2 |
| ply080 | 6,048 | 588 µs | 579 µs | 10.3 – 10.5 |
| ply090 | 5,943 | 578 µs | 499 µs | 10.3 – 11.9 |
| **Total (harness, best of 30)** | **93,188** | **8.6 ms** | | **≈ 10.8** |

At depth 9 (592,057 nodes in total) the harness gives 57–66 ms depending on the
state of the machine, that is **8.9 – 10.3 M nodes/s**. The figure drops
as depth grows because the 16 MB transposition table stops
fitting in cache (see TT in §Experiments).

**Criterion 4 is met with a 4–5× margin**: the worst position of the
corpus exceeds 7.8 M nodes/s. No optimisation was needed for the
target and, following the brief's §8 method, none has been applied that did not
measure an improvement.

### Ordering components — initial position, depth 8

**Historical record.** `killers` and `static_order`/`static_order_min_depth`
were measured here and in Step 5 (see `experiments/ELO.md`), but since commits
`a3e662f` and `384276f` they have been **removed from the code**, not just
disabled: neither the field nor the options `killers`/
`static_order`/`static_min_depth` exist in `AgentSpec` or in
`crates/tk-search::Options`. This section (and the next one, "Static-preview
threshold") is kept as a record of why they were removed, already noted in the
addendum to ADR 0011 ("Estado vigente de la ordenación"); they do not describe
current options.

What matters is **time at fixed depth**, not nodes/s: a heuristic that saves
nodes but costs more than it saves loses.
A single position: these are hints for Step 5's SPRT, not conclusions.

| Variant | Nodes | Time (criterion median) | Nodes/s |
| --- | --- | --- | --- |
| Everything on (default) | 74,428 | 8.9 – 10.3 ms | 5.7 – 8.4 M |
| `static_order_min_depth: 3` | 64,621 | 6.8 ms | 6.5 – 9.5 M |
| `static_order_min_depth: 4` | 69,414 | 7.2 ms | 6.8 – 9.6 M |
| `static_order: false` | 71,139 | 6.3 – 7.5 ms | 8.4 – 11.3 M |
| `killers: false` | 57,453 | 7.3 – 7.8 ms | 7.4 – 8.5 M |
| `history: false` | 64,691 | 7.8 – 8.7 ms | 7.4 – 8.3 M |
| `tt_move: false` | 104,704 | 13.9 – 16.1 ms | 6.5 – 7.5 M |

Readings: (1) the TT move is the only clearly worthwhile component (+40 %
nodes and +60 % time without it); (2) in this position killers and history
**increase** the nodes at fixed depth, to be checked by SPRT before touching
them (plan §Step 5, "those that contribute nothing are removed"); (3) static
preview at depth 2 costs more than it saves, see the next experiment.

### Static-preview threshold (`static_order_min_depth`)

`order_moves` plays each child with `make_move` to measure the static
gain. Temporary counters at depth 7 over the corpus:
**91,528 preview `make/unmake` against 92,739 real ones**: the
ordering doubles the cost of `make_move` (≈ 2 ms of the 8.6 ms, 23 %).
Interior nodes: 29,928, of which 18,201 at remaining depth 1 (no
preview) and 11,727 at depth ≥ 2 (7.8 previews
on average).

Harness, 10 positions, total time at fixed depth (same measurement window,
consecutive runs):

| `static_order_min_depth` | Nodes depth 7 | Time depth 7 | Nodes depth 9 | Time depth 9 |
| --- | --- | --- | --- | --- |
| 2 (default, previous behaviour) | 93,188 | 8.7 ms | 592,057 | 64 – 66 ms |
| 3 | 98,164 | 7.8 ms | 608,913 | 57 – 59 ms |
| 4 | 96,943 | 7.1 ms | 584,332 | 52 ms |
| `static_order: false` | 101,990 | 7.2 ms | 617,979 | 48.6 ms |

With threshold 4, **fewer nodes are searched in less time** than with
threshold 2 at depth 9; without preview the time is the lowest with
4 % more nodes. Since the tree changes (and therefore potentially the
move), **the default value is not changed**: it stays as option
`Options::static_order_min_depth` (parameter `static_min_depth` of
`AgentSpec` for `ab`) and is measured by SPRT at fixed nodes in Step 5 together
with killers and history. Candidates: `static_min_depth=4` and
`static_order=0`.

### Experiments that preserve the tree (all reverted)

Each one with identical `report.nodes` (93,188 / 592,057) and interleaved A/B
with separate binaries. Rule: without a measurable improvement, it is reverted.

| Change | Depth 7 (base → change) | Depth 9 (base → change) | Decision |
| --- | --- | --- | --- |
| 1 MB TT instead of 16 MB (diagnostic only: measures the cost of cache misses) | 8.6 → 8.3 ms | 69 → 58 ms (−15 %) | Not applicable (16 MB is the bench size; a small TT loses entries in long searches). Quantifies the ceiling of a *prefetch*. |
| Safe "prefetch": load the child's TT bucket during the preview, result discarded with `black_box` | 8.7 → 9.0 ms | 69 → 76–80 ms (**worse**) | Reverted. `black_box` forces the load to complete: it blocks instead of anticipating. A real `_mm_prefetch` requires `unsafe`, see §Proposals. |
| Reuse the child positions computed in the preview instead of repeating `make_move` in the main loop | 8.7 → 8.6 ms | 64 → 64 ms | Reverted: within noise. The two matrices of 18 `Position` (≈ 1.2 KB) to initialise per interior node eat the saving; avoiding it would require `MaybeUninit` (`unsafe`). |
| Tandem insertion sort (keys + moves) without the index matrix | 8.3 → 8.1 ms | 57.3 → 58.4 ms | Reverted: within noise (±3 %). A first measurement gave −11 % but it was machine drift: the repeated base dropped as much. |

Discarded by reasoning without testing (estimated cost < 1 %):
`Instant::now()` every 1,024 nodes (≈ 90 calls in 93 k nodes);
`update_pv` (only when improving alpha, copies ≤ 128 bytes); `MoveList` returned
by value (19 bytes); double traversal `is_terminal` + `legal_moves` (the
`has_legal_move` of `is_terminal` exits at the first non-empty square);
`evaluate` (≈ 22 ns, two passes of 9 squares already tight, ≈ 1.4 ms of
the 8.6 ms, inherent to the number of leaves).

### Approximate time attribution (depth 7, 8.6 ms, 93,188 nodes)

| Item | Count | Unit cost (§Phase 0) | Total | % |
| --- | --- | --- | --- | --- |
| real `make_move` + `unmake_move` | 92,739 | ≈ 22 ns | ≈ 2.0 ms | 23 % |
| preview `make_move` + `unmake_move` | 91,528 | ≈ 22 ns | ≈ 2.0 ms | 23 % |
| `evaluate` at leaves | 64,734 | ≈ 22 ns | ≈ 1.4 ms | 17 % |
| TT: 36,099 probes + ≈ 30 k stored, most with a cache miss | — | — | ≈ 1 ms | 12 % |
| `legal_moves` | 29,928 | ≈ 9 ns | ≈ 0.3 ms | 3 % |
| Rest: recursion, `is_terminal`, ordering, statistics | — | — | ≈ 2 ms | 22 % |

### Proposals that need the coordinator's decision

1. **`_mm_prefetch` of the child's TT bucket** from `order_moves`
   (where the child's key is already available). Requires `unsafe` in `tk-search`
   (today `#![forbid(unsafe_code)]`). Measured ceiling: −15 % time at
   depth 9 (TT 1 MB / 16 MB difference); the real gain will be smaller.
   It was not measured directly because it requires removing the `forbid`.
2. **`Position::capture_preview(rs, m) -> (gain, creates_tuzdik)`** in
   `tk-core`: pure arithmetic over `sow_preview` + `tuzdik_created_by` +
   stones that fall into tuzdiks + atsyrau sweep, without mutating. It would eliminate
   the 91 k preview `make/unmake` (≈ 23 % of the time) with the
   same tree. It is new public API of `tk-core` and duplicates part of the
   logic of `make_move` (risk of divergence: it would have to be verified
   against `make_move` on all positions of the corpus). It only makes
   sense if Step 5's SPRT confirms that static ordering contributes
   strength; if `static_order=0` wins, it is redundant.

**Note (2026-09-14):** Step 5's SPRT (`docs/adr/0011-busqueda-pvs-tt-ordenacion.md`,
addendum 2026-09-14; figures in `experiments/ELO.md`) closed against
static ordering by gain (`static_order=0` and `static_min_depth=4`
gain Elo over having it always on) and without evidence in favour of
killers; both mechanisms were removed from the code (commits `384276f` and
`a3e662f`). Proposal 2 above (`capture_preview` in `tk-core`
to speed up the static preview) no longer applies: no static
preview is left to speed up. Proposal 1 (`_mm_prefetch` of the
child's TT bucket "from `order_moves`, where the child's key is already
available") is also obsolete in that anchor point: `order_moves` no longer
computes the child's key (there is no preview), so the prefetch
would have to find another place from which to anticipate the key. The
measurements of this section (node/time tables per component) remain
valid historical data on why that decision was reached; they are not
rewritten.

---

## NNUE (Phase 4, Step 6) — full recomputation versus incremental update

The brief's `[DECISIÓN A MEDIR]` ("decision to measure") item, with the methodology fixed by ADR 0015 D5:
two measurements, not one. (a) a microbenchmark of an isolated evaluation
(`benches/nnue.rs`, new) and (b) nodes per second of a real search with
the network loaded (`benches/search_nnue.rs`, new). The winning variant is the
one that gives more nodes per second in (b); a tie within ±5 % is resolved in
favour of the simpler one (full recomputation).

| Item | Value |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS (same machine as the previous sections) |
| System | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc` |
| Profile | `bench` (inherits `release`: `lto = "thin"`, `codegen-units = 1`) |
| Date | 2026-09-16 |
| Commit measured | `a862c08` (Step 5 closed) + the two new benchmarks |
| Commands | `cargo bench -p tk-benches --bench nnue`, `--bench search_nnue`, `--bench eval` |
| Network | `experiments/nets/kazakh/nnue-v1.safetensors` (full game, `input_len = 237`, `hidden = 512,32,32`), with `Ruleset::kazakh()` |
| Implementation measured | `tk_nnue::quant::QuantizedNetwork`, full recomputation at each leaf; **no incremental version exists**, the comparison in (a) and (b) is against `tk_eval::evaluate` and against the incremental version's analytic ceiling (below) |

The three measurements of this section were taken in the same session and are
comparable with one another. They are **not** comparable with the Phase 0
baseline: in this session `evaluate` gives ≈ 43 ns per call against the ≈ 22 ns
recorded on 2026-09-13, with no change in `tk-eval` — drift from the machine's
state (laptop, thermal management), the same effect already
noted in §Search. All the ratios in this section are computed with
figures from the same session.

### (a) An isolated evaluation — `benches/nnue.rs`

Same corpus as `benches/eval.rs` (256 positions per phase, random games
with a fixed seed, `SEED = 0x7047_557A_0000_0004`), same
`Throughput::Elements`. Time per call = group time / 256.

| Phase | `evaluate` (classical) | `encode` (NNUE) | Full NNUE | NNUE / classical |
| --- | --- | --- | --- | --- |
| `opening` (ply 4) | 42.9 ns | 130.6 ns | **87.0 µs** (11.50 K eval/s) | 2,029× |
| `midgame` (ply 40) | 46.4 ns | 119.2 ns | **90.1 µs** (11.10 K eval/s) | 1,941× |
| `endgame` (ply 100) | 48.0 ns | 114.4 ns | **84.5 µs** (11.84 K eval/s) | 1,761× |

The input encoding is 0.13 – 0.15 % of the cost: **all** the time
is in the forward pass. The network does 121,344 + 16,384 + 1,024 + 32 =
**138,784 multiply-accumulates** per evaluation, so 87 µs is
0.63 ns per MAC, that is ≈ 2.4 cycles at 3.8 GHz: scalar arithmetic, not
vectorised (see §Proposal to the coordinator).

### How much a move invalidates (the datum that decides D5)

`benches/nnue.rs` prints, over all the legal moves of the corpus,
how many pits change content and how many of the network's 237 inputs
change value:

| Phase | Moves | Pits that change (mean / max of 18) | Inputs that change (mean / max of 237) |
| --- | --- | --- | --- |
| `opening` | 2,129 | 8.7 / 13 | 44.2 / 59 (18.6 %) |
| `midgame` | 1,970 | 5.1 / 18 | 59.9 / 77 (25.3 %) |
| `endgame` | 1,655 | 2.8 / 17 | 57.8 / 78 (24.4 %) |

The brief's warning is confirmed: a sowing can touch all 18 pits, and
even in the average case it invalidates ≈ 23 % of the input vector (against the ~1 %
typical of chess). Analytic ceiling of a perfect incremental update,
with no maintenance cost: it would save 77 % of `fc1` and nothing of
`fc2..fc4`, that is 0.228 × 121,344 + 17,440 = 45,106 MAC, **32.5 %** of the
current work → **3.1× at most**. On the 20 K nodes/s of (b) that
would give ≈ 62 K nodes/s, still two orders of magnitude below
classical search.

### (b) Real search — `benches/search_nnue.rs`

Same corpus and protocol as the `search` group of `benches/search.rs` (the
initial position plus nine positions from fixed-seed games at half-moves
10…90, `new_game()` before each measurement, 16 MB TT,
single thread). Depth **5**, not 7: with the NNUE leaf at 87 µs, the initial
position at depth 7 takes several minutes per repetition at least and the
benchmark stops being runnable in practice; at depth 5 each
repetition is under a second and the tree is still real (TT,
ordering and iterative deepening active). The two engines **do not
walk the same tree** (different evaluation → different cutoffs), which is why
nodes per second are compared and the node count is noted beside them.

| Position | `classic` time | nodes | Mnodes/s | `nnue` time | nodes | Knodes/s | classical / NNUE |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `ply000` | 613.1 µs | 4,688 | 7.65 | 234.9 ms | 4,479 | 19.07 | 401× |
| `ply010` | 247.8 µs | 2,083 | 8.40 | 135.4 ms | 2,662 | 19.66 | 427× |
| `ply020` | 455.5 µs | 3,592 | 7.89 | 220.4 ms | 4,338 | 19.69 | 401× |
| `ply030` | 198.9 µs | 1,797 | 9.04 | 76.4 ms | 1,513 | 19.81 | 456× |
| `ply040` | 23.5 µs | 166 | 7.05 | 4.29 ms | 166 | 38.70 | 182× |
| `ply050` | 170.1 µs | 1,425 | 8.38 | 171.5 ms | 3,565 | 20.79 | 403× |
| `ply060` | 131.8 µs | 1,190 | 9.03 | 54.7 ms | 1,142 | 20.89 | 432× |
| `ply070` | 269.5 µs | 2,563 | 9.51 | 104.9 ms | 2,041 | 19.46 | 489× |
| `ply080` | 153.6 µs | 1,547 | 10.07 | 77.1 ms | 1,768 | 22.95 | 439× |
| `ply090` | 149.7 µs | 1,396 | 9.33 | 145.5 ms | 2,903 | 19.95 | 468× |
| **Median** | — | — | **8.72** | — | — | **19.88** | **437×** |

(`ply040` is a tree of 166 nodes, almost all root and TT; its ratio is not
representative.)

Against the brief's criterion 4 (**> 2 M nodes/s per core**): the classical
search meets it with room to spare (7.0 – 10.1 M nodes/s at depth 5);
the NNUE search gives **0.020 M nodes/s**, about **100 times below the
target** and **437 times below the classical one** on the same machine, the
same corpus and the same depth.

### Decision (ADR 0015 D5)

**Incremental update is not implemented.** The two measurements agree and
the margin is nowhere near the tie-break criterion's ±5 %:

1. The incremental one cannot win here. Its measured ceiling is 3.1× (above), and
   that ceiling assumes zero cost of maintaining the accumulator, which would also
   have to be carried in `make_move`/`unmake_move` of all nodes, not
   only the leaves. It would add a second full code path, with its
   risk of desynchronisation, to end up equally two orders of
   magnitude below classical search. It is exactly what the
   brief anticipated with "a sowing modifies up to 18 pits", now with a number:
   **23 % of the input vector invalidated per move**.
2. The real problem is not *recomputation vs. incremental*, it is the absolute cost
   of the forward pass: 0.63 ns per MAC, ≈ 2.4 cycles, not vectorised.
   There is a potential factor there much greater than 3.1× and it does not require a second
   code path (see the proposal below).

### Proposal to the coordinator (outside the scope of Step 6)

At 0.020 M nodes/s, Step 7's SPRT with real time budgets
(`movetime=100`) would give `ab-nnue` about 2,000 nodes per move against
≈ 10⁶ for `ab-classic`: the comparison would measure the slowness of the
implementation, not the quality of the network. Before Step 7 it is worth deciding
what to do with `crates/tk-nnue/src/quant.rs` (not touched in this step, per
the task's specification). The measured diagnosis points at
`Layer::accumulate`:

```rust
let mut acc = i64::from(self.biases[j]);
for (&xi, &wi) in input.iter().zip(row.iter()) {
    acc += i64::from(xi) * i64::from(wi);
}
```

it accumulates in `i64` from `i16` inputs, which prevents LLVM from emitting
`pmaddwd` (`i16 × i16 → i32`, 8 MAC per instruction with AVX2) and forces
scalar expansion to 64 bits; besides, each layer allocates a new `Vec` per
call (four allocations per evaluation). An `i32` accumulator with reused
*buffers* should allow autovectorisation without `unsafe` and
without changing any public API. Theoretical ceiling by register width:
8 – 16 MAC per cycle against the current ≈ 0.42; even a tenth
of that leaves NNUE evaluation in the range of a few microseconds and
Step 7 becomes viable. It requires deciding two things: (i) that touching the
quantisation already validated against PyTorch in Step 4 is accepted (the
correspondence test must keep passing with the same tolerance; with 237
inputs bounded to `QSCALE = 256` the absolute worst case of an `i32`
accumulator is 237 × 256 × 32,767 = 1.99 × 10⁹ against `i32::MAX` = 2.15 × 10⁹,
a narrow margin that has to be bounded with the real weights, not assumed), and (ii) whether
the architecture is also trimmed (512 hidden neurons over 237 inputs is what dominates the
cost: `fc1` is 87 % of the MACs).

## NNUE (Phase 4) — `i32` accumulator and activations on the stack

Execution of the previous proposal, approved by the coordinator after bounding
the worst case with the real weights (`experiments/nets/kazakh/nnue-v1.pt`):
`237 × 256 × 268 ≈ 7.8 × 10⁷`, **27.6× below** `i32::MAX`, not the
`1.99 × 10⁹` of the absolute case. Two changes in
`crates/tk-nnue/src/quant.rs`, no public API touched, no `unsafe`,
no incremental update (D5 stays closed: full recomputation):

1. `Layer::accumulate`/`forward_clipped_relu` accumulate in `i32` (formerly
   `i64`), with plain `+`/`*`. The `debug-assertions`/`overflow-checks`
   that this workspace leaves enabled in `dev`/`test` are the safety net:
   an overflow would make `cargo test` panic, so the hot path
   carries no `checked_`/`saturating_`. The rescaling division stays in
   `i64` (one per neuron, not the bottleneck).
2. `QuantizedNetwork::evaluate` uses fixed-size arrays on the stack
   (`[i16; 237]`, `[i16; 512]`, `[i16; 32]`, `[i16; 32]`, `[i32; 1]`) and the
   layers write into the caller's *buffer*: **zero allocations** per
   leaf, against the four `Vec`s per evaluation before.

| Item | Value |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS (same machine as the previous sections) |
| System | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc` |
| Profile | `bench` (inherits `release`: `lto = "thin"`, `codegen-units = 1`), no `target-cpu` (`x86-64` baseline, i.e. SSE2) |
| Date | 2026-09-16 |
| Commands | `cargo bench -p tk-benches --bench nnue`, `--bench search_nnue` |
| Network and corpus | the same as the previous section (`kazakh/nnue-v1`, `Ruleset::kazakh()`, depth 5 in the search) |

**This section's "before" was measured again in this very session**, not
copied from the previous one: the machine has drifted (`tk-eval`'s `evaluate` and
`encode`, code untouched, come out ≈ 10 % faster than a few hours ago).
All the figures below are before/after from the same session, and where
drift could inflate the factor the ratio against the classical search
measured at the same moment is also given, which is immune to it.

### (a) An isolated evaluation — `benches/nnue.rs`

Time per evaluation = group time / 256 positions.

| Phase | Before | After | Factor | eval/s before → after |
| --- | --- | --- | --- | --- |
| `opening` | 79.9 µs | **23.7 µs** | 3.37× | 12.5 K/s → **42.2 K/s** |
| `midgame` | 80.5 µs | **24.1 µs** | 3.35× | 12.4 K/s → **41.6 K/s** |
| `endgame` | 80.0 µs | **24.0 µs** | 3.34× | 12.5 K/s → **41.7 K/s** |

Drift control: the `nnue_encode` group (code untouched) dropped 8 – 13 %
between the two runs, so the improvement attributable to the change is
≈ **3.0×**, not 3.37×. In MAC: 138,784 MAC / 23.7 µs = 5.85 G MAC/s,
≈ **1.54 MAC per cycle** at 3.8 GHz against the 0.42 before.

### (b) Real search — `benches/search_nnue.rs`

Same methodology, same corpus and same depth 5 as the previous
section. The number of nodes of each position is identical before and after
(the change is exact, it alters no evaluation), so here the time ratio
and the nodes/s ratio coincide.

| Position | nodes | `nnue` before | `nnue` after | Knodes/s before → after | Factor |
| --- | --- | --- | --- | --- | --- |
| `ply000` | 4,479 | 231.0 ms | 72.5 ms | 19.4 → **61.8** | 3.18× |
| `ply010` | 2,662 | 131.7 ms | 42.2 ms | 20.2 → **63.0** | 3.12× |
| `ply020` | 4,338 | 216.0 ms | 56.6 ms | 20.1 → **76.7** | 3.82× |
| `ply030` | 1,513 | 74.1 ms | 24.0 ms | 20.4 → **63.1** | 3.09× |
| `ply040` | 166 | 4.18 ms | 1.10 ms | 39.7 → **150.5** | 3.79× |
| `ply050` | 3,565 | 167.5 ms | 45.0 ms | 21.3 → **79.2** | 3.72× |
| `ply060` | 1,142 | 54.4 ms | 16.9 ms | 21.0 → **67.6** | 3.22× |
| `ply070` | 2,041 | 100.7 ms | 33.9 ms | 20.3 → **60.2** | 2.97× |
| `ply080` | 1,768 | 76.6 ms | 18.6 ms | 23.1 → **94.9** | 4.11× |
| `ply090` | 2,903 | 137.6 ms | 34.6 ms | 21.1 → **83.8** | 3.97× |
| **Median** | — | — | — | 20.7 → **72.2** | **3.49×** |

The drift-immune figure is the ratio against the classical search of the same
moment (median over the ten positions):

| | Before | After |
| --- | --- | --- |
| `classic` (median) | 8.98 M nodes/s | 10.0 M nodes/s |
| `nnue` (median) | 0.0207 M nodes/s | **0.0722 M nodes/s** |
| `classic` / `nnue` | **433×** | **145×** |

That is: **a real 3.0× improvement**, from 433× to 145× slower than the
classical evaluation. The brief's criterion 4 (> 2 M nodes/s) is still not
met with NNUE, by a factor of 28 (meeting it with a network is not the
goal; no NNUE engine does so against its own handcrafted evaluation),
but 72 K nodes/s instead of 21 K does change the order of magnitude of what
`ab-nnue` sees at `movetime=100`: ≈ 7,200 nodes per move instead of
≈ 2,000.

### Correctness: no changes

`cargo test -p tk-nnue --test correspondence` still gives **exactly**
`MAE = 0.1751 stones, max error = 1.1759 stones (case 205)`, bit for bit the
same as with the `i64` accumulator, as it had to be: integer arithmetic
is exact and the margin against `i32::MAX` is 27×. The rest of the workspace
(perft included) stays green, and the NNUE search walks the same
nodes on the ten corpus positions, which confirms that no
evaluation changed value.

### Reverted experiment

**Lane accumulation in `Layer::dot`.** Suspecting that LLVM did not
vectorise a loop of unknown length well, the canonical way of helping it was
tried: `chunks_exact(16)` with 16 independent `i32` accumulators
and a final sum of the lanes, plus a remainder loop.
Result: 6.18 / 6.33 / 6.47 ms (opening/midgame/endgame) against
6.07 / 6.16 / 6.14 ms for the simple loop, that is between 2 % and 5 % **worse**.
Reverted. LLVM is already getting out of the clean loop everything the
instruction set allows.

### What remains on the table (coordinator's decision)

The ceiling is no longer set by the code, it is set by the **instruction set
the compiler is allowed to use**: the workspace does not fix `target-cpu`,
so it compiles for generic `x86-64`, i.e. SSE2 (128 bits, no
AVX2 or VNNI). Control measurement, informative only, touching no
repository configuration (`RUSTFLAGS="-C target-cpu=native"` and a separate
`CARGO_TARGET_DIR`):

| Phase | Today (generic `x86-64`) | With `target-cpu=native` | Extra factor |
| --- | --- | --- | --- |
| `opening` | 23.7 µs | **10.8 µs** | 2.19× |
| `midgame` | 24.1 µs | **11.5 µs** | 2.10× |
| `endgame` | 24.0 µs | **14.0 µs** | 1.72× |

With AVX2 the same leaf would cost ≈ 11 µs, which would put the NNUE search
at around 150 K nodes/s and the ratio against the classical one at ≈ 70×: another 2×
for free, without `unsafe` and without touching a line of code, in exchange for a binary
that no longer starts on a machine without AVX2 (a portability and CI decision,
not a performance one; it would require an ADR). The other two levers remain
those of the previous section and both are more expensive: manual SIMD with `unsafe`
and runtime detection, or trimming the architecture (`fc1` is
87 % of the MACs, and 512 hidden neurons over 237 inputs is a lot of network for
this game).

---

## 2026-09-20 — `search_gumbel` under a time budget: `NODE_CAPACITY_CAP` brakes nothing

| Item | Value |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS w/ Radeon 780M (8 cores / 16 threads, 3.80 GHz nominal) |
| System | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc` |
| Profile | `bench` (inherits `release`) |
| Criterion | 0.5.1, **flat** sampling, 10 samples of one search per point (plus one warm-up) |
| Network | `experiments/nets/kazakh/az-p7-gen6.onnx` (the champion), `ort` with its default configuration |
| Ruleset | `kazakh` |
| Commit measured | `fc5c3eb` (`docs(roadmap): corrige el mecanismo que explicaria el 32 % de nodos`) |
| Machine state | no foreign `tk-*`, `cargo`, `rustc`, `python` or `uv` running, checked before each batch |

Reason: `docs/roadmap.md` (item 1.2, "loose end") noted that the same agent with
the same network delivered 134,962 against 104,541 nodes/s depending on the clock manager, and
proposed as a candidate `time_budget_capacity_hint`, which saturates at
`NODE_CAPACITY_CAP` above 1.11 s of budget. This entry measures that
hypothesis. **Result: false.** What does explain the figure is in point 5.

New benchmark: group `mcts_gumbel_time_budget` in `benches/mcts.rs`, the
first to measure simulations per second of `search_gumbel` (until now there
was none; item 1.2 itself called for the gap to be filled). To measure the network
for real, `tk-benches` now depends on `tk-net` and `tk-agents` in
`dev-dependencies`: where the cap bites depends on the real cost per
simulation, and a calibrated wait loop cannot locate that threshold.

### 1. Baseline curve, with the current cap (2,000,000)

Simulations per second, one search per sample, 11 searches per point:

| Position | 0.25 s | 0.5 s | 1.0 s | 1.5 s | 2.0 s | 3.0 s | 4.0 s |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `startpos` | 53,651 | 42,276 | 42,202 | 42,060 | 42,012 | 41,688 | 41,685 |
| `ply040` | 42,764 | 42,193 | 40,612 | 42,254 | 42,306 | 41,875 | 41,785 |
| `ply090` | 42,974 | 42,817 | 42,925 | 41,509 | 42,492 | 41,188 | 41,387 |
| `ply130` | 12,036,779 | 14,053,030 | 14,191,301 | 13,953,213 | 15,217,627 | 15,105,164 | 15,735,147 |

**There is no knee, neither at 1.11 s nor anywhere else.** The three positions
of the "one simulation is one network call" regime are flat within 3 %
between 0.25 s and 4 s, and the number of simulations is linear in the budget
(`startpos`: 42,318 / 63,251 / 84,264 / 125,358 / 167,130 at 1 / 1.5 / 2 / 3 / 4 s).
The 53,651 of the first cell is the only high value in the table and is the first
point the binary runs, with the CPU still cold.

### 2. Arena instrumentation: 0 reallocations in 231 searches

Temporary patch in `search_gumbel_resumable` (removed when finished), after the
last round and before building the report: it prints `capacity_hint`,
`nodes.len()` and `nodes.capacity()`. Over the 231 searches of a full
curve:

| `capacity_hint` | Searches | mean `len` | max `len` | Peak occupancy | Reallocations |
| --- | --- | --- | --- | --- | --- |
| 450,000 (0.25 s) | 33 | 92,814 | 106,759 | 23.7 % | **0** |
| 900,000 (0.5 s) | 33 | 188,658 | 209,095 | 23.2 % | **0** |
| 1,800,000 (1.0 s) | 33 | 364,419 | 416,998 | 23.2 % | **0** |
| 2,000,000 (1.11 s or more, saturated) | 132 | 944,729 | **1,571,398** | 78.6 % | **0** |

`nodes.capacity()` matched `capacity_hint` in all 231 searches: the
`Vec` did not grow **even once**. The reason is arithmetic: 7.13
nodes per simulation are measured, so the arena reaches 2,000,000 nodes at 280,641
simulations, that is, at about **6.7 s** of budget at the measured rate
(about 5.6 s at the 50 k/s rate of a cold machine). The largest individual budget
of the experiment that raised the suspicion was 3.3 s: the cap
was not even touched.

### 3. The same curve with the cap raised to 32,000,000

Interleaved comparison with two separate binaries (`2M`, `32M`) run in
the order `2M, 32M, 2M, 32M` so that thermal drift affects both equally.
Mean of the two rounds, simulations per second:

| Point | Cap 2 M (before) | Cap 32 M (after) | Difference |
| --- | --- | --- | --- |
| `startpos` 1.0 s (control: same `hint` in both) | 44,674 | 44,957 | +0.6 % |
| `startpos` 2.0 s | 41,484 | 41,625 | +0.3 % |
| `startpos` 3.0 s | 41,296 | 41,659 | +0.9 % |
| `startpos` 4.0 s | 41,218 | 41,577 | +0.9 % |
| `ply090` 1.0 s (control) | 42,018 | 42,115 | +0.2 % |
| `ply090` 2.0 s | 41,692 | 42,331 | +1.5 % |
| `ply090` 3.0 s | 41,793 | 42,585 | +1.9 % |
| `ply090` 4.0 s | 42,072 | 42,299 | +0.5 % |

All the differences are smaller than the dispersion of the **same** binary between
its two rounds (up to 3.7 %: `ply090` 3.0 s with cap 2 M gave 41,038 and 42,547).
And the two control points at 1.0 s, where `time_budget_capacity_hint` returns
1,800,000 in both builds and the code executed is identical, move as much
as the rest: that is exactly the magnitude of the noise. **Raising the cap changes
nothing, because there was nothing to fix.**

### 4. Method warning: the machine drifts 20 % between batches

A first full curve, with the machine cold, gave 49,800–53,900 sim/s in the
network-bound positions; an hour of sustained load later, the same
binary at the same points gave 40,600–45,300. The drift (around 20 %) is
much larger than any effect being sought, and is the reason the
cap comparison was made interleaved and not as "curve A, then curve
B". A first run of the curve with cap 32 M, measured without interleaving,
seemed to show a 17 % drop that turned out to be this: the drop also affected
points (`ply090` at 0.25 s) where the two builds generate the
same `capacity_hint` and run the same code. Discarded.

### 5. What does explain the 32 %: the terminal regime

`search_gumbel`'s simulation rate does not depend on the budget, but
it depends brutally on the position, and not through the branching factor:

| Position | Stones in play | Simulations/s at 1 s | Nodes in the arena |
| --- | --- | --- | --- |
| `startpos` | 162 | 42,202 | about 390,000 |
| `ply090` | 30 | 42,925 | about 390,000 |
| `ply110` | 25 | 44,221 | about 390,000 |
| `ply150` | 20 | 333,849 | 210,000 |
| `ply130` | 31 | **14,191,301** | **70,342** |

Three orders of magnitude. The mechanism is that a simulation that ends in an
already expanded, terminal node **does not call the network**: it costs one descent through the
tree and nothing else. At `ply130` the tree saturates at 70,342 nodes and stops
growing: at 4 s the search reports 62,963,527 simulations over a tree that
has been frozen for seconds at those same 70,342 nodes.

With that, the roadmap's anomaly is closed without needing any bug:

- The tournament (`2026-09-19_roadmap-1.6-paso0_adaptive-vs-trivial-clock60000.json`)
  reports 9,372,067,176 simulations in 6,778.23 s of clock, that is
  **1.383 M simulations/s** of machine. Measured here with 12 concurrent `az`
  searches (what `--threads 12` does), this machine gives 18,900–23,900
  sim/s per search, that is **about 260,000 sim/s aggregate**: 5.3 times
  less. In the network-bound regime that tournament figure is impossible.
- It is reachable, and then some, by mixing half-moves from the terminal regime. The
  mean of nodes per half-move of a game is **entirely dominated**
  by a handful of saturated endgames at 10^5–10^7 sim/s; the opening
  and middlegame half-moves, at 4·10^4, weigh nothing in it.
- The two managers distribute their time differently between those regimes
  (A: 2100 to 975 ms, factor 2.2; B: 3300 to 600 ms, factor 5.5). B pours its
  time into the expensive opening and chokes the cheap endgame; A does the opposite.
  Same total time, very different simulation counts. The 32 % is not
  performance: it is the composition of the mean.

A methodological consequence, more important than the number: **aggregate "nodes/s"
over a game is not a performance metric of this engine** and should not
be used to compare two configurations. The usable metric is the one in this
entry: simulations per second at a fixed budget over fixed positions,
separating the regimes.

### 6. Collateral finding: `size_of::<Node>` is 232 B, not 104

`cargo test -p tk-search --release diag_single_simulation_latency -- --ignored`
prints `size_of::<Node> = 232`. The comments of `CHECK_EVERY` and of
`NODE_CAPACITY_CAP` in `crates/tk-search/src/mcts.rs` say 104 bytes per node and
derive from that the "~208 MiB" that justifies the cap's value. The real
reservation in the saturated case is 2,000,000 × 232 = **442.5 MiB per
search**, not 208; with `--threads 12` that is 5.3 GiB of simultaneous reservation (only
the pages that are written get touched: the real peak observed is 1,571,398 nodes
= 348 MiB). Raising the cap to 32 M, as was tried here, would ask for 7.1 GiB per
search at 4 s. It is not a behavioural bug, but it is a wrong figure
right where it is decided how much memory to reserve.

### Verdict

The cap does **not** explain the 32 % difference, and the explanation is measured:
it is the mix of regimes within the per-game mean. `NODE_CAPACITY_CAP` is
left at 2,000,000 as it was. There is nothing to optimise here.

---

## 2026-09-20 — batched inference in `search_gumbel` (item 1.2): 2.0–2.2× in the network-bound regime

| Item | Value |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS w/ Radeon 780M (8 cores / 16 threads, 3.80 GHz nominal) |
| System | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc` |
| Profile | `bench` (inherits `release`) |
| Criterion | 0.5.1, **flat** sampling, 10 samples of one search per point (plus one warm-up) |
| Network | `experiments/nets/kazakh/az-p7-gen6.onnx` (the champion), fixed with `TK_BENCH_NET` so both revisions read the same file |
| Ruleset | `kazakh` |
| "After" commit | `4f7f6eb` (`perf(search): inferencia por lotes en search_gumbel (item 1.2)`) |
| "Before" commit | `4ea62ac`, the immediately preceding one, built in a separate `git worktree` |
| Machine state | no foreign `cargo`, `rustc`, `tk-*`, `python` or `uv` running (checked with `tasklist` before starting; the only development processes were two idle `node.exe` of the CLI) |

This is the "before and after" measurement that `docs/plans/search-speed.md`
§4.4 asks for to close item 1.2. The benchmark is the group
`mcts_gumbel_time_budget` of `benches/mcts.rs`, the one from the previous entry, untouched: the only change `4f7f6eb` made in that file was adding
`evaluate_batch` to `NetworkLikeEvaluator`, which belongs to the group
`mcts_clock_overshoot`, so **the two revisions run exactly the
same benchmark**.

Method: two full **interleaved** curves in the order `before, after, before,
after` (the 20 % thermal drift documented in the previous entry requires
this), plus a third control round in **reversed** order (`after,
before`) over `startpos` and `ply130`, because the fixed order always puts
"after" second and that would systematically penalise it.

### 1. Full curve, simulations per second

Mean of the two interleaved rounds; in parentheses, the two individual
rounds of `startpos`, so the dispersion can be seen.

**Network-bound regime** (one simulation = one network call):

| Position | Budget | Before | After | Factor |
| --- | --- | --- | --- | --- |
| `startpos` | 0.25 s | 54,128 (54,006 / 54,251) | 107,754 (107,163 / 108,346) | **1.99×** |
| `startpos` | 0.5 s | 42,630 (42,187 / 43,074) | 90,132 (89,651 / 90,614) | **2.11×** |
| `startpos` | 1.0 s | 42,188 (41,745 / 42,631) | 88,761 (88,183 / 89,339) | **2.10×** |
| `startpos` | 1.5 s | 41,984 (41,955 / 42,012) | 84,644 (84,237 / 85,050) | **2.02×** |
| `startpos` | 2.0 s | 42,030 (41,730 / 42,331) | 86,640 (86,071 / 87,209) | **2.06×** |
| `startpos` | 3.0 s | 41,716 (41,647 / 41,785) | 83,810 (83,662 / 83,959) | **2.01×** |
| `startpos` | 4.0 s | 41,730 (41,717 / 41,743) | 83,251 (82,609 / 83,893) | **1.99×** |
| `ply040` | 0.25 s | 42,686 | 92,566 | **2.17×** |
| `ply040` | 0.5 s | 42,524 | 90,772 | **2.13×** |
| `ply040` | 1.0 s | 40,214 | 87,148 | **2.17×** |
| `ply040` | 1.5 s | 42,356 | 85,434 | **2.02×** |
| `ply040` | 2.0 s | 42,590 | 87,950 | **2.07×** |
| `ply040` | 3.0 s | 42,229 | 84,534 | **2.00×** |
| `ply040` | 4.0 s | 42,188 | 84,711 | **2.01×** |
| `ply090` | 0.25 s | 43,921 | 90,469 | **2.06×** |
| `ply090` | 0.5 s | 43,444 | 90,616 | **2.09×** |
| `ply090` | 1.0 s | 42,766 | 88,940 | **2.08×** |
| `ply090` | 1.5 s | 43,227 | 85,912 | **1.99×** |
| `ply090` | 2.0 s | 42,446 | 86,960 | **2.05×** |
| `ply090` | 3.0 s | 42,948 | 84,404 | **1.97×** |
| `ply090` | 4.0 s | 42,763 | 84,703 | **1.98×** |

**Terminal regime** (most simulations land on a node already
expanded as terminal and do not call the network):

| Position | Budget | Before | After | Factor |
| --- | --- | --- | --- | --- |
| `ply130` | 0.25 s | 11,974,566 | 10,068,108 | 0.84× |
| `ply130` | 0.5 s | 14,115,732 | 11,467,404 | 0.81× |
| `ply130` | 1.0 s | 14,085,954 | 12,237,777 | 0.87× |
| `ply130` | 1.5 s | 13,993,244 | 11,920,110 | 0.85× |
| `ply130` | 2.0 s | 15,524,572 | 11,900,536 | 0.77× |
| `ply130` | 3.0 s | 15,115,566 | 12,644,476 | 0.84× |
| `ply130` | 4.0 s | 15,641,008 | 12,764,410 | 0.82× |

The two rounds of the **same** binary agree within 2 % at the 28 points:
this time the machine did not drift, and the dispersion is an order of magnitude smaller than
the effect measured in the first three positions.

### 2. Reversed-order control (`after` first, `before` second)

Over `startpos` and `ply130`, to rule out that the factor comes from the order:

| Position | Budget | Before | After | Factor |
| --- | --- | --- | --- | --- |
| `startpos` | 0.25 s | 52,424 | 109,961 | **2.10×** |
| `startpos` | 0.5 s | 42,515 | 91,509 | **2.15×** |
| `startpos` | 1.0 s | 42,482 | 90,431 | **2.13×** |
| `startpos` | 1.5 s | 42,335 | 85,154 | **2.01×** |
| `startpos` | 2.0 s | 42,344 | 87,701 | **2.07×** |
| `startpos` | 3.0 s | 42,121 | 84,183 | **2.00×** |
| `startpos` | 4.0 s | 41,612 | 84,684 | **2.04×** |
| `ply130` | 0.25 s | 14,554,001 | 9,923,112 | 0.68× |
| `ply130` | 0.5 s | 17,139,096 | 11,459,927 | 0.67× |
| `ply130` | 1.0 s | 17,170,132 | 12,291,497 | 0.72× |
| `ply130` | 1.5 s | 16,662,323 | 12,198,389 | 0.73× |
| `ply130` | 2.0 s | 18,352,457 | 11,972,424 | 0.65× |
| `ply130` | 3.0 s | 17,660,643 | 12,566,048 | 0.71× |
| `ply130` | 4.0 s | 18,349,960 | 12,628,368 | 0.69× |

The `startpos` factor is the same with both orders (2.00–2.15× against
1.99–2.11×): **the effect is not thermal drift**. At `ply130` the "before" revision
did move quite a bit between batches (14.1–15.6 M in the interleaved rounds,
17.1–18.4 M in this one), while "after" gave practically the same
number in all three batches (9.9–12.8 M). The sign is the same in all three, the
magnitude is not: the loss in the terminal regime is between 13 % and 35 %.

### 3. Breakdown by regime: what was expected and what was not

- **Network-bound (`startpos`, `ply040`, `ply090`): 2.0–2.2×, at all 21
  points, in all three batches and with both orders.** It is where the batch can
  act, and it does. The gain is flat in the budget, just as the base
  curve was: the batch saves fixed cost per call, and that saving does not depend on
  how long the search lasts.
- **Terminal (`ply130`): it does not improve, it gets worse.** It was the requested check ("if
  `ply130` improves a lot, something is wrong") and it comes out the other way round: between 13 % and 35 %
  **slower**. It is not a correctness bug, it is cost added in the only
  regime where the batch has nothing to save (point 4).

The 2.0–2.2× factor in time stays, as expected, below the
3.5× in *number of calls* given by `kazakh`'s batch sizes
(`[9, 5, 3, 3, 2, 2, 2, 2]`, 28 simulations in 8 calls): a batch-9 call
costs more than a batch-1 call, and the only thing saved is the fixed cost.

### 4. Where the terminal-regime loss comes from

`MctsSearcher::run_batch` collects the descents before resolving them, and for that
it builds a `Vec<Descent>` per batch (`size_of::<Descent>` = 96 B, measured with a
temporary test since removed). In the network-bound regime that is noise against
an ONNX call. In the terminal one, a simulation costs one descent through the
tree and nothing else (about 65 ns at 15 M sim/s), and then one `malloc`/`free` per
batch plus moving 96 B per simulation into the `Vec` and out of it does weigh. It fits
the observed magnitude and the fact that the batches of the late rounds are of 2
simulations, where the `Vec`'s fixed cost is spread over less useful work.

A detail that rules out the obvious suspicion: `NetworkEvaluator::evaluate_batch`
(`crates/tk-agents/src/net_eval.rs:193`) returns doing nothing when
`items.is_empty()`, and `run_batch` filters the terminal leaves before calling,
so an all-terminal batch does **not** end up running the network with an empty tensor.

**Why this does not translate into a loss of strength:** at `ply130` the tree
saturates at about 70,000 nodes and stops growing (previous entry, point 5); at 4 s
the search reports tens of millions of simulations over a tree frozen
for seconds. Doing 12.6 M sim/s instead of 15.6 M is circling less on
a search that has already converged: the move chosen is the same. It is CPU time
wasted with the change and without it.

### 5. Inference/search split from `tk-selfplay --stats`

What `docs/plans/search-speed.md` §4.4 explicitly asks for. A short run,
interleaved the same as the curves: 24 games, `--threads 1`, `--seed 7`,
`--simulations 32`, the champion network, `kazakh`.

| Revision | Round | Positions/s | Inference / search split | ns per leaf (mean) |
| --- | --- | --- | --- | --- |
| Before (`4ea62ac`) | 1 | 2,082.3 | 96.9 % / 3.1 % | 17,341 |
| Before (`4ea62ac`) | 2 | 2,144.0 | 96.8 % / 3.2 % | 16,820 |
| After (`4f7f6eb`) | 1 | 3,753.4 | 93.4 % / 6.6 % | 9,250 |
| After (`4f7f6eb`) | 2 | 3,904.9 | 93.3 % / 6.7 % | 8,876 |

(The "before" revision did not yet print the two-way split, only the
percentage of the leaf evaluator; the complement is the same number.)

Self-play **1.81× faster** (2,113 → 3,829 positions/s on average). The amortised
cost per evaluated leaf drops from about 17.1 µs to about 9.1 µs (1.89×), the
same factor of 2 as the curves. Inference still dominates, but drops from
96.9 % to 93.3 %: the 3.1 % of "search" before is the same absolute
nanoseconds that are now 6.6 %, only over a total that has halved.
It also confirms that the review fix on
`TimedEvaluator::evaluate_batch` was needed and works: without it self-play
would have seen nothing of this change.

### 6. Tip correctness check: the datasets come out bit-identical

The four `tk-selfplay` runs above (two of each revision) produced the
**same** file: 3,307 positions, 3,297,108 bytes and SHA-256
`6f8e3abe…78cd` in all four, with the same count of evaluated leaves (88,511).
With the production evaluator (deterministic) the batch changes neither the games,
nor the positions, nor the policy targets: it is the end-to-end version, over 3,307 positions, of the equality that §4.4 asked to check with a
test.

### Verdict

**The gain justifies the change, and with room to spare.** 2.0–2.2× simulations per
second in the opening and middlegame (the regime in which games
are decided), reproduced in three independent batches and with both
measurement orders, and 1.81× in self-play, which is the bottleneck of
training. It is the largest performance improvement recorded in this
file.

The 13–35 % regression in the terminal regime is real and has to be noted, but
it does not change the verdict: it costs simulations over a tree that has already stopped growing
and that returns the same move. Nothing is touched for it now.

One small optimisation remains identified and **not** applied, for the
coordinator to decide: `run_batch` could take its `Vec<Descent>` from a pool in the
`MctsSearcher`, exactly as it already does with `descent_path_pool` for the descent
paths. It would recover a good part of that 13–35 % and should touch neither the API
nor the search result. It is a separate change, with its own measurement.

---

## 2026-09-20 — ONNX Runtime threads: the default configuration costs 2.1× with 8–12 concurrent searches

| Item | Value |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS w/ Radeon 780M (8 cores / 16 threads, 3.80 GHz nominal) |
| System | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc` |
| Profile | `release` |
| Harness | `crates/tk-arena/examples/ort_thread_scaling.rs` (new), budget 500 ms, 3 repetitions, median |
| Network | `experiments/nets/kazakh/az-p7-gen6.onnx` (the champion) |
| Ruleset | `kazakh` |
| Commit | `04078c0` plus the harness and `PolicyValueNet::load_with_threads` |
| Machine state | waited for the running match to finish; `tasklist` with no `tk-*`, `cargo`, `rustc`, `python` or `uv` during the whole measurement |

### The hypothesis

`PolicyValueNet::load` builds the session with `Session::builder()?.commit_from_file(path)?`,
**without touching any thread option**, so the ONNX
Runtime defaults apply: `intra_op_num_threads = 0` (one worker thread per physical core **per
session**) and `session.intra_op.allow_spinning = 1` (those threads spin waiting for
work). But here there is **one session per agent and per game**
(`tk_arena::tournament`), so a tournament with `--threads 12` has ~12
sessions, each convinced the machine is its own, over 16 logical
threads. For GEMMs of 237×256 and 256×256 (microseconds of real work),
waking and synchronising that pool can cost more than the arithmetic.

### Method

`ort_thread_scaling` launches `K` concurrent `search_gumbel`s, **each with its
own session**, all with the same clock budget, and reports
`simulations of all / elapsed time`: an aggregate rate, comparable
between rows with different `K`. The sessions are loaded and warmed up with an
inference *before* starting the stopwatch. The configurations are measured
**interleaved** (the repetition is the outer loop), because of this machine's 20 %
drift under sustained load.

The `mcts_gumbel_time_budget` group of `benches/mcts.rs` **cannot** answer
this: it measures a single search, and contention between sessions only exists
when there is more than one. Hence the separate harness.

### 1. The full grid: aggregate simulations/second

Median of 3 repetitions. In parentheses, the factor against `default`.

| position | K | `default` | `intra1` | `intra1-nospin` | `intra2` | `intra4` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `startpos` | 1 | 101,176 | 146,397 (1.45×) | 150,370 (1.49×) | 123,143 (1.22×) | 113,856 (1.13×) |
| `startpos` | 4 | 219,347 | 429,335 (1.96×) | 458,582 (2.09×) | 347,973 (1.59×) | 251,014 (1.14×) |
| `startpos` | 8 | 321,762 | 678,723 (2.11×) | 681,250 (2.12×) | 509,781 (1.58×) | 379,692 (1.18×) |
| `startpos` | 12 | 421,693 | 840,656 (1.99×) | 867,444 (2.06×) | 671,506 (1.59×) | 515,162 (1.22×) |
| `ply040` | 1 | 99,135 | 153,920 (1.55×) | 152,195 (1.54×) | 139,183 (1.40×) | 118,673 (1.20×) |
| `ply040` | 4 | 233,071 | 482,006 (2.07×) | 482,761 (2.07×) | 378,928 (1.63×) | 254,711 (1.09×) |
| `ply040` | 8 | 325,984 | 701,143 (2.15×) | 688,370 (2.11×) | 517,489 (1.59×) | 382,770 (1.17×) |
| `ply040` | 12 | 438,840 | 870,165 (1.98×) | 904,458 (2.06×) | 675,749 (1.54×) | 494,749 (1.13×) |
| `ply090` | 1 | 105,513 | 153,116 (1.45×) | 146,395 (1.39×) | 133,756 (1.27×) | 122,736 (1.16×) |
| `ply090` | 4 | 226,808 | 491,703 (2.17×) | 470,100 (2.07×) | 380,204 (1.68×) | 253,606 (1.12×) |
| `ply090` | 8 | 310,829 | 664,556 (2.14×) | 688,431 (2.21×) | 521,269 (1.68×) | 370,476 (1.19×) |
| `ply090` | 12 | 412,922 | 894,751 (2.17×) | 880,649 (2.13×) | 674,733 (1.63×) | 485,620 (1.18×) |
| `ply130` | 1 | 15,582,158 | 16,198,823 (1.04×) | 16,167,943 (1.04×) | 15,558,591 (1.00×) | 15,530,945 (1.00×) |
| `ply130` | 4 | 43,956,230 | 56,055,288 (1.28×) | 53,122,421 (1.21×) | 43,616,996 (0.99×) | 41,376,761 (0.94×) |
| `ply130` | 8 | 62,450,156 | 69,372,464 (1.11×) | 69,395,017 (1.11×) | 61,445,667 (0.98×) | 59,814,287 (0.96×) |
| `ply130` | 12 | 80,619,923 | 90,241,359 (1.12×) | 95,612,981 (1.19×) | 81,458,906 (1.01×) | 81,659,231 (1.01×) |

`ply130` is three orders of magnitude higher because it is the terminal
regime: almost no simulation ends up calling the network (entry of this
same file for today, §5 of the batch entry). That the improvement drops there to
1.0–1.2× is not an anomaly, it is the check that what is being measured
is network time.

### 2. The real case (8–12 concurrent): **2.1×**

In the opening and middlegame (the regime in which games are decided) and with
the concurrency with which the experiments are run, `intra_op_num_threads = 1`
gives between **1.98× and 2.17×** today's aggregate rate. The gain is already
complete at `K = 4` and stays flat up to 12; at `K = 1` it is smaller but
still real (1.45–1.55×).

Looked at the other way round: today **more than half** of the network's
performance is being thrown away on starting and synchronising thread pools that are not needed.

### 3. Reversed-order control, and where the gain comes from

The fixed order always puts `default` first, so the measurement was repeated
with `intra1` first, adding a configuration that isolates the
mechanism: `nospin` = the usual 16 threads per session, but without *spinning*.

| position | K | `intra1` | `nospin` | `default` |
| --- | ---: | ---: | ---: | ---: |
| `startpos` | 1 | 130,317 | 106,610 (0.82×) | 99,114 (0.76×) |
| `startpos` | 8 | 693,137 | 318,884 (0.46×) | 321,212 (0.46×) |
| `startpos` | 12 | 905,267 | 447,589 (0.49×) | 423,799 (0.47×) |
| `ply090` | 1 | 140,661 | 101,210 (0.72×) | 96,354 (0.69×) |
| `ply090` | 8 | 701,935 | 317,859 (0.45×) | 306,828 (0.44×) |
| `ply090` | 12 | 864,282 | 416,786 (0.48×) | 424,939 (0.49×) |

Two things. The first: with the reversed order the relation holds
(`intra1` ≈ 2.1× `default` with K = 8 and 12), so it is not an artefact of
the measurement order.

The second is the one that explains the phenomenon: **`nospin` on its own gains
nothing** (0.98–1.05× against `default`). The cost is not in the threads
spinning, but in their existing: what is paid for is splitting a 237×256 GEMM
among 16 threads and joining them again, not the *busy-wait*. Consistent with
`intra1` and `intra1-nospin` coming out equal across the whole grid of §1: with a
single thread there is no pool to spin and the *spinning* option is a dead letter.

### 4. The search result does not change

For each configuration and each of the four positions, the harness compares
a fixed-node search (256) against the same search with the ONNX Runtime
defaults: chosen move, `best_value`, `root_value` and simulations. All 16
combinations give **the exact same result**. It was the reasonable doubt
(changing the number of threads can change the floating-point
reduction order) and it does not materialise: MLAS partitions the GEMM by output rows, not
by `K`, so each element is summed in the same order with 1 thread as with 16.

### Verdict

**The hypothesis is true, and it is the cheapest performance improvement left
in the project**: two lines in the session constructor for 2.1× of
aggregate performance in the real case.

The optimum is `intra_op_num_threads = 1` **across the whole grid**, `K = 1`
included: it does not depend on concurrency, so it can be a constant and there is
no need to turn it into an API parameter. `intra2` and `intra4` stay
systematically below, and *spinning* is irrelevant.

An honest caveat: this was measured on a machine with 8 physical cores with the
champion network (237×256, 256×256). With a considerably larger network, or on a machine
with many more cores than simultaneous sessions, the optimum might not be 1; the
harness stays in the tree precisely so the grid can be redone that day.

What was measured **changes no default value**: `PolicyValueNet::load` still
does exactly what it always did. The decision on which configuration stays
is the coordinator's.

## 2026-09-20 — `search_gumbel`'s discarded round (item 1.7): **28 % of the budget on average, up to 50 %**

| Item | Value |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS w/ Radeon 780M (8 cores / 16 threads, 3.80 GHz nominal) |
| System | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc` |
| Profile | `release` |
| Harness | `crates/tk-arena/examples/gumbel_round_waste.rs` (new), 19 budgets from 100 to 4000 ms in √2 steps, 5 repetitions, median |
| Network | `experiments/nets/kazakh/az-p7-gen6.onnx` (the champion), one session, `intra_op = 1` (today's default) |
| Ruleset | `kazakh`, `az` Gumbel options (`root_simulations = 32`, `m = 16`) |
| Commit | `8c24e91` plus the harness |
| Machine state | see the note below: **there were eight orphaned `yes.exe` eating eight cores**, killed before measuring |

### Prior note: the machine was not free, and today's entries noticed

Before measuring, **eight `C:\Program Files\Git\usr\bin\yes.exe` processes**
appeared, started on 19/09 at 1:44:56, with ~65,000 seconds of CPU each: an orphaned
load generator from some earlier session (no redirection, no live
parent), burning eight logical threads continuously for ~18 hours.
They were killed; the machine's load went from ~87 % to 3–18 %.

Consequence: **today's two entries were measured with half the machine busy**.
Their check ("`tasklist` with no `tk-*`, `cargo`, `rustc`, `python` or
`uv`") was true and still insufficient, because the intruder was not on that
list. The effect shows: a single search on `startpos` gave 146,397 sims/s with
`intra1` in the ONNX threads entry, and here it gives **150,000–184,000
sims/s**, 1.15–1.25× more. The *ratios* of that entry (`intra1` vs
`default`, before vs after the batch) remain valid (they were measured
interleaved, under the same load) but **today's absolute rates are
underestimated by around 20 %** and would have to be redone if anyone uses them
as a reference.

### The question

`run_anytime_rounds` (`crates/tk-search/src/mcts.rs`) schedules rounds whose
simulation budget **doubles**: 32, 64, 128, 256… When the clock cuts a
round midway and there was already a complete round before, that round is
**discarded entirely** (ADR 0016, addendum "Paso 4 (corrección)": a half-finished round has a biased
*sequential halving* distribution and can unfairly flip the
winner). The tree it built survives, but the answer returned
is the previous round's, and the tree is thrown away at the end of the move,
because `AzAgent::choose` starts each move with a fresh tree and arena.

Since each round costs as much as all the previous ones together, a budget
that falls at any point of that ladder wastes a non-trivial fraction of the
move. `docs/roadmap.md` §1.7 placed it "around a quarter or a
third" **by arithmetic, unmeasured**. This measures it.

### Method: zero new instrumentation in `tk-search`

There was no need to touch `GumbelReport` or add counters. The public API already
gave everything necessary: `MctsSearcher::search_gumbel_watched` invokes its
`on_progress` callback **exactly once per completed round**, with the cumulative
simulation count, and `GumbelReport::nodes` carries the total
*including* whatever the discarded round managed to run. Therefore, for
one search:

- complete rounds = number of callbacks;
- simulations that reached the answer = `nodes` of the last callback;
- discarded simulations = `report.nodes` − the previous ones.

**Check that the instrumentation measures what it says**: after `r` complete
rounds the schedule predicts `32·(2^r − 1)` cumulative simulations. At
`startpos` at 1600 ms, 12 rounds and 130,947 retained simulations were measured,
against 32·(2¹²−1) = **131,040** predicted (0.07 % difference). At `ply130`
at 4000 ms, 21 rounds and 67,108,686 retained against 32·(2²¹−1) =
**67,108,832**. The small excess is the `max(1, …)` that rounds up the
batch size within a round.

The grid is 19 budgets in √2 steps and not the 6 the item asked for: the
wasted fraction is almost **periodic in log2 of the budget**,
with a period of one octave, and six points separated by octaves cannot
show a period of one octave. Each repetition uses a different Gumbel seed
(`GUMBEL_SEED + rep`), so the range covers both the clock's jitter and a
different draw of candidates.

### 1. Network-bound regime: `startpos`, `ply040`, `ply090`

Median of 5 repetitions. "Disc." = simulations of the discarded round.

| budget | rounds | `startpos` sims | disc. | **%** | `ply040` sims | disc. | **%** | `ply090` sims | disc. | **%** |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 100 ms | 9 | 17,339 | 1,143 | 6.6 | 18,473 | 2,889 | 15.1 | 17,601 | 2,443 | 13.0 |
| 141 ms | 9 | 26,198 | 9,921 | 37.9 | 25,787 | 9,510 | 36.9 | 23,526 | 7,220 | 30.7 |
| 200 ms | 10 | 34,107 | 1,638 | 4.8 | 36,465 | 4,581 | 12.3 | 35,598 | 4,172 | 11.3 |
| 250 ms | 10 | 45,683 | 13,025 | 28.5 | 46,348 | 13,690 | 29.5 | 45,014 | 12,328 | 27.4 |
| 283 ms | 10 | 51,456 | 18,798 | 36.5 | 52,227 | 19,569 | 37.5 | 49,334 | 16,648 | 33.7 |
| 400 ms | 11 | 68,615 | 3,537 | 5.1 | 70,352 | 4,932 | 7.0 | 68,108 | 3,255 | 4.7 |
| 500 ms | 11 | 84,020 | 18,600 | 22.1 | 89,025 | 23,605 | 26.5 | 88,748 | 23,300 | 26.3 |
| 566 ms | 11 | 99,686 | 34,266 | 34.4 | 102,191 | 36,771 | 36.0 | 98,524 | 33,076 | 33.6 |
| 707 ms | 11 | 120,371 | 54,951 | 45.7 | 121,249 | 55,829 | 46.0 | 120,722 | 55,274 | 45.8 |
| 800 ms | 12 | 132,648 | 1,701 | **1.3** | 132,540 | 3,510 | 2.6 | 133,496 | 4,977 | 3.7 |
| 1000 ms | 12 | 171,627 | 40,680 | 23.7 | 167,812 | 36,865 | 22.0 | 174,159 | 43,183 | 24.8 |
| 1131 ms | 12 | 189,207 | 58,260 | 30.8 | 196,613 | 65,666 | 33.4 | 194,315 | 63,339 | 32.6 |
| 1414 ms | 12 | 233,948 | 103,001 | 44.0 | 238,668 | 107,721 | 45.1 | 234,167 | 103,191 | 44.1 |
| 1600 ms | 12 | 258,120 | 127,173 | 49.3 | 257,918 | 126,971 | 49.2 | 260,301 | 129,325 | **49.7** |
| 2000 ms | 13 | 317,095 | 55,089 | 17.4 | 324,538 | 62,532 | 19.3 | 331,320 | 69,279 | 20.9 |
| 2263 ms | 13 | 367,995 | 105,989 | 28.8 | 363,170 | 101,164 | 27.9 | 370,122 | 108,081 | 29.2 |
| 2828 ms | 13 | 452,767 | 190,761 | 42.1 | 457,366 | 195,360 | 42.7 | 454,848 | 192,807 | 42.4 |
| 3200 ms | 13 | 492,297 | 230,291 | 46.8 | 497,277 | 235,271 | 47.3 | 501,856 | 239,815 | 47.8 |
| 4000 ms | 14 | 603,323 | 79,182 | 13.1 | 606,977 | 82,836 | 13.6 | 637,078 | 112,896 | 17.7 |

**Mean over the 19 budgets: 27.3 % (`startpos`), 28.9 % (`ply040`),
28.4 % (`ply090`) — 28.2 % overall. Range: 1.3 % to 49.7 %.**

Theory, for a log-uniformly distributed budget, predicts
`1 − 1/(2·ln 2) = 27.87 %`. What was measured lands right on top of it. The roadmap's arithmetic was
correct.

### 2. The periodicity: a sawtooth in log2, not a constant

Looking at the `startpos` column, the pattern is unmistakable:

```
 800 ms →  1.3 %   1000 → 23.7   1131 → 30.8   1414 → 44.0   1600 → 49.3
2000 ms → 17.4 %   2263 → 28.8   2828 → 42.1   3200 → 46.8   4000 → 13.1
```

It rises from ~0 to ~50 % and resets on crossing the next step, with a period
of **exactly one octave** of budget: the reset at 800 ms repeats
between 1600 and 2000 ms, and again between 3200 and 4000 ms. The number of complete
rounds (9, 9, 10, 10, 10, 11, 11, 11, 11, 12, 12, 12, 12, 12, 13, 13, 13,
13, 14) confirms that each stretch of the sawtooth is a step of the schedule.

The ten budgets that fall in the upper half of a step (≥ 30 %
wasted) are not rare cases: they are **half of the logarithmic axis**. Any
control has ~50 % probability of landing there.

Three reading details:

- **The maximum is 50 %, never more.** It is structural: the discarded round, by
  construction, cannot be larger than all the previous ones together.
- **The phase drifts slowly** because the schedule is in simulations and the
  budget in time, and the rate falls as the tree deepens (172k sims/s
  at 100 ms → 150k at 4000 ms in `startpos`). That is why 100, 200, 400 and 800 ms (an
  exact octave apart) do not all give the same percentage.
- Cells with a bimodal range of the `[5.9–46.7]` type are exactly the ones that
  fall on a step: a few milliseconds of jitter decide whether the next
  round fits or not, and the waste jumps from one extreme to the other.

**A warning to anyone measuring this with the item's short grid (0.1 / 0.25 / 0.5 /
1 / 2 / 4 s): those six give a mean of 20.4 %, not 28 %.** They are six points
separated by octaves, so they sample almost the same phase of the sawtooth and
underestimate the average by 8 points. That is precisely why 19 were measured.

### 3. Terminal regime: `ply130`, separately

Almost no simulation reaches the network, the tree freezes and the rate is
~18 million simulations/second, three orders of magnitude higher.
The rounds are very cheap and go up to the 21st.

| budget | rounds | sims | discarded | **%** |
| ---: | ---: | ---: | ---: | ---: |
| 100 ms | 15 | 1,415,568 | 367,128 | 25.9 |
| 141 ms | 15 | 2,071,570 | 408,484 | 28.0 |
| 200 ms | 16 | 3,097,496 | 1,000,488 | 32.3 |
| 250 ms | 17 | 4,194,522 | 132,696 | 3.1 |
| 283 ms | 17 | 4,862,962 | 668,808 | 13.8 |
| 400 ms | 17 | 7,339,358 | 3,145,204 | 42.9 |
| 500 ms | 18 | 9,255,938 | 867,488 | 9.4 |
| 566 ms | 18 | 10,491,922 | 2,103,472 | 20.0 |
| 707 ms | 18 | 12,547,478 | 4,159,028 | 33.1 |
| 800 ms | 18 | 14,023,690 | 5,635,240 | 40.2 |
| 1000 ms | 19 | 18,032,596 | 1,255,544 | 7.0 |
| 1131 ms | 19 | 20,108,484 | 3,331,432 | 16.6 |
| 1414 ms | 19 | 24,963,120 | 8,186,068 | 32.8 |
| 1600 ms | 19 | 28,892,460 | 12,115,408 | 41.9 |
| 2000 ms | 20 | 36,746,204 | 3,191,944 | 8.7 |
| 2263 ms | 20 | 41,418,652 | 7,864,392 | 19.0 |
| 2828 ms | 20 | 52,289,536 | 18,735,276 | 35.8 |
| 3200 ms | 20 | 58,166,106 | 24,611,846 | 42.3 |
| 4000 ms | 21 | 73,966,718 | 6,858,032 | 9.3 |

**Mean: 24.3 %. Range: 3.1 % to 42.9 %.** The same sawtooth, with the phase
shifted (here the rate is stable, so the period is a clean octave:
the resets fall at 250, 500, 1000, 2000 and 4000 ms). That the relative waste
is similar to that of the network regime is expected: the sawtooth's structure
only depends on the schedule, not on the cost of a simulation.

The practical reading is different, though: in the terminal regime those
discarded simulations are descents over a frozen tree that no longer changes
its mind, so they are worth much less than they would be in the opening.

### 4. What the fix would recover

If the last round were sized to the remaining clock instead of doubling
blindly, those simulations would count towards the answer instead of being thrown away. In
effective simulations per move that is a factor `1/(1 − waste)`:

| waste | case | effective simulations |
| ---: | --- | ---: |
| 1.3 % | best cell measured (`startpos`, 800 ms) | 1.01× |
| 24.3 % | mean, terminal regime | 1.32× |
| **28.2 %** | **mean, network regime** | **1.39×** |
| 49.7 % | worst cell measured (`ply090`, 1600 ms) | **1.99×** |

That is: in the bad half of each step the fix is worth between 1.4× and 2× of
useful simulations at equal clock, and on average **1.39×**. For reference, today's
ONNX threads entry paid +59.6 Elo at equal time for a
speed-up of order 1.45–2.1×.

Two honest cautions before turning 1.39× into Elo:

- The fix **does not recover 100 %**. Sizing the last round to the remaining clock
  requires estimating the simulation rate, and the rate falls as the tree
  grows (13 % between 100 ms and 4 s in `startpos`); a margin will have to be left, and
  the margin is waste too. A fix that recovers three quarters
  would already be ~1.28×.
- A final round whose size is not a power of two changes the
  *sequential halving* distribution relative to today's, so it **changes the move returned
  at equal clock**. That is not a bug here, but it is exactly the kind of thing
  that ADR 0016 §"Paso 4 (corrección)" wanted to bound, and that is why the decision
  is the coordinator's and not this measurement's.

### Verdict

**The waste is real and large: 28.2 % on average in the regime that decides
games, with half of the possible controls above 30 % and a structural
maximum of 50 %.** It is not the 5 % that would have buried the item. The
arithmetic of `docs/roadmap.md` §1.7 ("a quarter or a third") was correct and
is now verified, including its shape: a periodic sawtooth in
log2 of the budget, not a constant.

This measurement **changes no default value and no line of
`tk-search`**. The harness stays in the tree so the grid can be redone the
day the round schedule changes.

---

## 2026-09-25 — target-cpu=x86-64-v3 (roadmap 1.2)

| Item | Value |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS w/ Radeon 780M Graphics (8 cores / 16 threads, Zen 4) |
| System | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc` |
| Profile | `bench` (inherits `release`: thin LTO, `codegen-units = 1`) |
| Commit | `a9e3d74` on both sides; the only difference is `.cargo/config.toml` |
| Before (`v1`) | `RUSTFLAGS="-C target-cpu=x86-64"` (the rustc default, set explicitly so the config cannot apply), `CARGO_TARGET_DIR=target-v1` |
| After (`v3`) | `.cargo/config.toml`: `[target.'cfg(target_arch = "x86_64")'] rustflags = ["-C", "target-cpu=x86-64-v3"]`, `CARGO_TARGET_DIR=target-v3` |
| Networks | `nnue`/`search_nnue`: `data/nets/kazakh/nnue-v1.safetensors` (the kazakh network, not the Bestemshi fallback); `mcts`: `data/nets/kazakh/az-p7-gen6.onnx` (the champion, through ONNX Runtime) |
| Codegen check | `objdump -d` of the `nnue` bench binary: 257 lines with `ymm` registers in `v1`, 12 688 in `v3` |

Commands. Both variants were built first (`cargo bench -p tk-benches --no-run`)
and the bench executables were then run directly, so no `cargo` was running
during measurement:

```
<target-vN>/release/deps/movegen-*.exe     --bench --noplot
<target-vN>/release/deps/nnue-*.exe        --bench --noplot
<target-vN>/release/deps/search_nnue-*.exe --bench --noplot
<target-vN>/release/deps/mcts-*.exe        --bench --noplot 'mcts_gumbel_time_budget/.*/(250|1000|4000)ms$'
```

`mcts_gumbel_time_budget` ran three of its seven budgets (250 ms, 1 s, 4 s) on
all four positions, to keep one batch near 12 minutes.

**Method.** Two rounds, interleaved `v1, v3, v1, v3`. A third, reversed round
was cancelled by the coordinator to save wall-clock. Before every batch a
script required two things, and slept 60 s whenever either failed (ADR 0019,
third 2026-09-20 addendum):

- no `cargo`, `rustc` or bench process in `tasklist`;
- three readings of `Win32_Processor.LoadPercentage` below 10 %.

During the batches `tasklist` was polled every 30 s for foreign builds; none
appeared.

| Batch | Start | Loads at the idle check | Waited for |
| --- | --- | --- | --- |
| r1 `v1` | 10:11 | 0 / 3 / 3 % | a foreign `cargo` + `rustc` build (another worktree), 10:09-10:11 |
| r1 `v3` | 10:24 | 4 / 4 / 3 % | one reading of 27 %, no build running |
| r2 `v1` | 10:37 | 8 / 4 / 3 % | — |
| r2 `v3` | 11:00 | 3 / 3 / 5 % | 10 min of readings between 2 and 23 % with no build running (see below) |

During that last wait:

- **Top consumers by current CPU:** `Taskmgr` (11 %), then `WmiPrvSE`,
  `svchost` and the Claude CLI at 5 % each.
- **Top consumers by accumulated CPU time:** the Claude CLI processes,
  Cloudflare WARP and OneDrive. There was nothing like the orphaned
  `yes.exe` of 2026-09-20.

Medians are criterion's point estimate. **Speed-up** is before/after for times
and after/before for rates, so above 1 means `v3` is faster.

### 1. `nnue`: one full forward pass of the quantised network (256 positions per iteration)

| Benchmark | r1 before | r1 after | r1 | r2 before | r2 after | r2 | Mean |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `nnue/opening` | 3.53 ms | 2.26 ms | 1.56× | 3.52 ms | 2.25 ms | 1.57× | **1.57×** |
| `nnue/midgame` | 3.65 ms | 2.37 ms | 1.54× | 3.60 ms | 2.36 ms | 1.52× | **1.53×** |
| `nnue/endgame` | 3.67 ms | 2.41 ms | 1.52× | 3.65 ms | 2.39 ms | 1.53× | **1.52×** |
| `nnue_encode/opening` | 14.4 µs | 15.7 µs | 0.92× | 14.6 µs | 15.7 µs | 0.92× | 0.92× |
| `nnue_encode/midgame` | 14.8 µs | 15.9 µs | 0.93× | 14.7 µs | 15.9 µs | 0.92× | 0.93× |
| `nnue_encode/endgame` | 13.9 µs | 14.6 µs | 0.95× | 14.0 µs | 14.6 µs | 0.96× | 0.96× |

Per leaf this goes from **13.8 µs to 8.8 µs**, still about three times roadmap
2.2's ≤ 3 µs target. `nnue_encode` is 4-8 % slower: about 4 ns per position,
on about 56 ns. That is 0.05 % of a leaf, and the end-to-end numbers below
already include it.

### 2. `search_nnue`: alpha-beta at depth 5, classical vs NNUE evaluation

| Benchmark | r1 before | r1 after | r1 | r2 before | r2 after | r2 | Mean |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `nnue/ply000` | 42.1 ms | 26.7 ms | 1.58× | 41.7 ms | 26.5 ms | 1.57× | **1.57×** |
| `nnue/ply010` | 24.4 ms | 15.3 ms | 1.59× | 25.2 ms | 15.5 ms | 1.63× | **1.61×** |
| `nnue/ply020` | 39.2 ms | 25.2 ms | 1.56× | 39.7 ms | 25.0 ms | 1.59× | **1.57×** |
| `nnue/ply030` | 13.6 ms | 8.53 ms | 1.60× | 13.7 ms | 8.55 ms | 1.60× | **1.60×** |
| `nnue/ply040` | 765 µs | 440 µs | 1.74× | 794 µs | 440 µs | 1.80× | **1.77×** |
| `nnue/ply050` | 30.3 ms | 19.0 ms | 1.59× | 30.9 ms | 19.0 ms | 1.62× | **1.61×** |
| `nnue/ply060` | 9.84 ms | 6.14 ms | 1.60× | 9.85 ms | 5.99 ms | 1.64× | **1.62×** |
| `nnue/ply070` | 18.8 ms | 12.0 ms | 1.56× | 18.6 ms | 11.9 ms | 1.57× | **1.57×** |
| `nnue/ply080` | 13.7 ms | 8.59 ms | 1.59× | 13.7 ms | 8.56 ms | 1.60× | **1.59×** |
| `nnue/ply090` | 25.1 ms | 15.9 ms | 1.58× | 24.9 ms | 15.9 ms | 1.57× | **1.57×** |
| `classic/ply000` | 307 µs | 281 µs | 1.09× | 323 µs | 291 µs | 1.11× | 1.10× |
| `classic/ply010` | 126 µs | 124 µs | 1.01× | 151 µs | 122 µs | 1.24× | 1.13× |
| `classic/ply020` | 220 µs | 209 µs | 1.05× | 260 µs | 225 µs | 1.16× | 1.10× |
| `classic/ply030` | 104 µs | 99.0 µs | 1.05× | 109 µs | 100 µs | 1.09× | 1.07× |
| `classic/ply040` | 13.4 µs | 11.5 µs | 1.17× | 12.8 µs | 12.1 µs | 1.06× | 1.12× |
| `classic/ply050` | 87.8 µs | 82.6 µs | 1.06× | 90.2 µs | 83.9 µs | 1.08× | 1.07× |
| `classic/ply060` | 70.0 µs | 68.2 µs | 1.03× | 70.8 µs | 68.8 µs | 1.03× | 1.03× |
| `classic/ply070` | 141 µs | 127 µs | 1.11× | 139 µs | 129 µs | 1.07× | 1.09× |
| `classic/ply080` | 86.5 µs | 79.6 µs | 1.09× | 83.7 µs | 81.8 µs | 1.02× | 1.06× |
| `classic/ply090` | 78.4 µs | 75.9 µs | 1.03× | 79.5 µs | 75.3 µs | 1.06× | 1.04× |

NNUE alpha-beta goes from **0.107 to 0.168 M nodes/s** at `ply000`.

- **NNUE rows:** each binary's figures change by at most 4 % between rounds.
- **Classical rows:** these are microsecond-scale searches, and the same
  binary moved by up to 20 % between rounds (`classic/ply010` before: 126
  vs 151 µs). All twenty cells show a speed-up, but its size is only
  roughly known: somewhere in 3-13 %.

### 3. `mcts_gumbel_time_budget`: `search_gumbel` with the champion network, simulations/s

This group uses the **real network through ONNX Runtime**
(`tk_net::PolicyValueNet`), not a synthetic evaluator. ORT is a prebuilt
library that picks its own SIMD kernels at run time, so our `rustflags` do not
reach the forward pass. They only affect the Rust side: tree, input encoding
and batching.

| Position | Budget | r1 before | r1 after | r1 | r2 before | r2 after | r2 | Mean |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `startpos` | 0.25 s | 161 432 | 164 392 | 1.02× | 160 987 | 161 417 | 1.00× | 1.01× |
| `startpos` | 1 s | 154 414 | 156 367 | 1.01× | 154 691 | 155 177 | 1.00× | 1.01× |
| `startpos` | 4 s | 142 206 | 142 836 | 1.00× | 140 676 | 143 905 | 1.02× | 1.01× |
| `ply040` | 0.25 s | 164 729 | 168 137 | 1.02× | 161 636 | 166 981 | 1.03× | 1.03× |
| `ply040` | 1 s | 155 172 | 157 688 | 1.02× | 152 209 | 156 752 | 1.03× | 1.02× |
| `ply040` | 4 s | 140 234 | 143 117 | 1.02× | 136 411 | 136 277 | 1.00× | 1.01× |
| `ply090` | 0.25 s | 162 189 | 169 547 | 1.05× | 159 367 | 155 491 | 0.98× | 1.01× |
| `ply090` | 1 s | 153 756 | 159 350 | 1.04× | 153 747 | 151 477 | 0.99× | 1.01× |
| `ply090` | 4 s | 146 158 | 149 351 | 1.02× | 141 830 | 142 462 | 1.00× | 1.01× |
| `ply130` (terminal) | 0.25 s | 16 657 455 | 17 214 729 | 1.03× | 16 289 819 | 16 847 811 | 1.03× | 1.03× |
| `ply130` (terminal) | 1 s | 17 569 746 | 17 769 976 | 1.01× | 17 243 410 | 16 864 820 | 0.98× | 0.99× |
| `ply130` (terminal) | 4 s | 18 460 617 | 18 935 608 | 1.03× | 17 621 972 | 18 615 487 | 1.06× | 1.04× |

- **Network-bound regime:** neutral to +3 %, within the ±3 % the same binary
  moves between rounds. That is what we expected, because `az` spends its
  time inside ORT.
- **Terminal regime** (`ply130`, no network call): 0-4 %.
- **Absolute rates:** `startpos` runs at 142-161 k simulations/s. That is
  consistent with the 150-184 k clean-machine figure in ADR 0019's third
  2026-09-20 addendum.

### 4. `movegen` (control)

| Benchmark | r1 before | r1 after | r1 | r2 before | r2 after | r2 | Mean |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `perft/kazakh/depth6` | 1.94 ms | 1.93 ms | 1.01× | 1.94 ms | 1.93 ms | 1.01× | 1.01× |
| `make_unmake/kazakh/opening` | 11.5 µs | 11.6 µs | 0.99× | 11.8 µs | 11.4 µs | 1.04× | 1.02× |
| `make_unmake/kazakh/midgame` | 9.02 µs | 9.24 µs | 0.98× | 9.04 µs | 9.00 µs | 1.00× | 0.99× |
| `make_unmake/kazakh/endgame` | 5.78 µs | 5.93 µs | 0.97× | 5.79 µs | 5.83 µs | 0.99× | 0.98× |
| `legal_moves/kazakh/opening` | 569 ns | 573 ns | 0.99× | 577 ns | 565 ns | 1.02× | 1.01× |
| `legal_moves/kazakh/midgame` | 560 ns | 558 ns | 1.00× | 566 ns | 556 ns | 1.02× | 1.01× |
| `legal_moves/kazakh/endgame` | 521 ns | 520 ns | 1.00× | 530 ns | 517 ns | 1.02× | 1.01× |
| `compute_key/kazakh/opening` | 371 ns | 400 ns | 0.93× | 371 ns | 398 ns | 0.93× | 0.93× |
| `compute_key/kazakh/midgame` | 371 ns | 413 ns | 0.90× | 372 ns | 400 ns | 0.93× | 0.91× |
| `compute_key/kazakh/endgame` | 370 ns | 423 ns | 0.88× | 372 ns | 402 ns | 0.93× | 0.90× |

The kozdatu and bestemshi rows follow the same pattern:

- `legal_moves` and `make_unmake`: 0.99-1.02× in both rounds. The exception
  is `bestemshi/midgame` in round 1, where one slow "before" run (400 ns;
  355 ns in round 2) makes it 1.14×.
- `compute_key`: 0.87-0.95× in both rounds, apart from that same noisy
  `bestemshi/midgame` cell.

Move generation, make/unmake and perft are unchanged: 0.98-1.02×, within
noise.

`compute_key` is reproducibly 7-10 % slower, about 0.4 ns on a 5.8 ns full
Zobrist recompute. We did not profile why. Its only callers are the two
`Position` constructors (`crates/tk-core/src/position.rs`, lines 187 and 235);
search updates the key incrementally in make/unmake.

### 5. Results unchanged

- **Workspace tests.** `cargo test --workspace --quiet --no-fail-fast` with
  the flag (`CARGO_TARGET_DIR=<absolute>/target-v3`): every binary reports
  `test result: ok`, **684 passed, 0 failed, 14 ignored**. That covers:
  - `tests/perft.rs`: `kazakh_depths_1_to_8 ... ok`,
    `kozdatu_depths_1_to_8 ... ok`, `bestemshi_depths_1_to_10 ... ok`;
  - `tests/search.rs`: 12 passed;
  - the MCTS fixed-node tests in `tk-search`;
  - `tk-nnue/tests/correspondence.rs`.
- **Fixed-node match in both builds.** Command:
  `tk-arena-cli match --agent az:net=data/nets/kazakh/az-p7-gen6.onnx --agent ab-nnue:nnue=data/nets/kazakh/nnue-v1.safetensors --tc nodes=2000 --pairs 6 --seed 1048576 --threads 1`.
  The two `.tkn` game records are **byte-identical** (12 games, 21 820
  bytes), with `+10 =1 -1` in both runs.
- **Why this was expected.** Rust never fuses `a * b + c` into an FMA unless
  asked. Enabling AVX2/FMA changes which instructions are selected, not the
  floating-point results. The NNUE forward pass is integer arithmetic
  anyway.

A first test run used a *relative* `CARGO_TARGET_DIR` and failed two
`tk-play` `analyse` tests with
`fake_engine not found at "...\\target-v3\\debug\\fake_engine.exe" after building it`.
Those tests spawn a child `cargo build`, which resolves a relative target
directory from `apps/tk-play/`. This comes from how the measurement was set
up, not from the flag: with an absolute path both tests pass.

### Verdict

**Adopt.**

- **Gains.** The NNUE evaluation is 1.52-1.57× faster per call, and NNUE
  alpha-beta 1.57-1.77× faster end to end; the two rounds agree within 4 %.
  Classical alpha-beta gains 3-13 %.
- **Neutral.** `search_gumbel` does not change, because its cost is inside
  ONNX Runtime.
- **Regressions.** Nothing search spends time on regresses beyond noise.
  Two regressions do reproduce, but both are off the hot path and already
  counted in the end-to-end figures:
  - `compute_key`: 7-10 % slower, and it runs only when a `Position` is
    constructed;
  - `nnue_encode`: 4-8 % slower, about 4 ns out of an 8.8 µs leaf.
- **Correctness.** Games are identical move by move at fixed nodes.

The flag stays in `.cargo/config.toml`.

Consequences for the roadmap:

- **2.2:** autovectorisation alone leaves the NNUE leaf at 8.8 µs against the
  ≤ 3 µs target, so restructuring the `i16` accumulation is still needed.
- **2.1:** when `az`'s forward pass moves from ORT into Rust, this flag will
  apply to it as well.

## 2026-09-25 — in-process Rust inference vs ONNX Runtime (roadmap 2.1)

| Item | Value |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS w/ Radeon 780M Graphics (8 cores / 16 threads, Zen 4) |
| System | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc` |
| Profile | `bench` (inherits `release`: thin LTO, `codegen-units = 1`) |
| Codegen | `.cargo/config.toml` `target-cpu=x86-64-v3` (roadmap 1.2, merged in); no `RUSTFLAGS` in the environment |
| Commit | `5cd704c` (branch `roadmap-2.1-inproc-inference`) plus the uncommitted bench change below |
| `ort` backend | `data/nets/kazakh/az-p7-gen6.onnx`, ONNX Runtime, `SessionThreads::SINGLE_THREADED` |
| `native` backend | `data/nets/kazakh/az-p7-gen6.safetensors`, `crates/tk-net/src/mlp.rs` (`f32`, sparse-input axpy per layer, one position at a time) |

Both backends are the same champion weights loaded through
`PolicyValueNet::load`, which picks the backend from the extension.
`benches/mcts.rs` now runs `mcts_gumbel_time_budget` once per backend (ids
`<position>_ort` / `<position>_native`). The backend is the innermost loop, so
every `ort` point is immediately followed by the same `native` point in the same
process. A new `net_evaluate` group times one `PolicyValueNet::evaluate` and one
`evaluate_batch` of `az::DEFAULT_M` = 16 copies of the position (the widest
batch `search_gumbel` sends), for each backend on the same four positions. The
ORT half is the `("ort", "onnx")` entry of `BACKENDS` and nothing else.

Commands:

```
cargo bench -p tk-benches --bench mcts -- --noplot 'net_evaluate|mcts_gumbel_time_budget/.*/(250|1000|1500|3000|4000)ms$'   # round 1
target/release/deps/mcts-*.exe --bench --noplot 'net_evaluate|mcts_gumbel_time_budget/.*/(250|1000|1500|3000|4000)ms$'     # round 2
target/release/deps/mcts-*.exe --bench --noplot 'net_evaluate'                                                              # round 3, microbench only
```

Budgets 1.5 s and 3 s were added to the three requested (0.25 s, 1 s, 4 s)
because those three are exactly two octaves apart. They would all sample the
same phase of `search_gumbel`'s doubling round schedule (ADR 0019, third
2026-09-20 addendum, "do not sample it in doublings").

**Idle checks** (ADR 0019, third 2026-09-20 addendum). Before each batch,
`tasklist` showed no `cargo`/`rustc`/`yes.exe` other than our own, and three
readings of `Win32_Processor.LoadPercentage` were taken. By accumulated CPU,
the top consumers were the Claude CLI processes, `Taskmgr`, Cloudflare WARP and
OneDrive. During round 2, `tasklist` was polled every 30 s and showed no
foreign build.

| Batch | Start | Loads |
| --- | --- | --- |
| r1 (full, under `cargo bench`) | ~19:04 | 12 / 9 / 8 % |
| r2 (full, executable run directly) | 19:21 | 10 / 10 / 2 % |
| r3 (`net_evaluate` only) | 19:39 | 0 / 7 / 10 % |

### 1. `net_evaluate`: price of one network call

Criterion point estimates. Batch rows are per call (16 positions); the last
column divides the r2/r3 mean by 16.

| Position | `ort` single r1 / r2 / r3 | `native` single r1 / r2 / r3 | `ort` batch16 r2 / r3 | per position | `native` batch16 r2 / r3 | per position |
| --- | --- | --- | --- | --- | --- | --- |
| `startpos` | 11.6 / 12.2 / 12.0 µs | 2.90 / 2.64 / 3.15 µs | 42.7 / 42.8 µs | 2.67 µs | 48.6 / 44.5 µs | 2.91 µs |
| `ply040` | 11.6 / 12.1 / 12.0 µs | 3.27 / 2.89 / 3.60 µs | 43.0 / 43.3 µs | 2.69 µs | 45.0 / 49.8 µs | 2.96 µs |
| `ply090` | 11.6 / 11.9 / 12.1 µs | 3.73 / 2.98 / 3.40 µs | 43.0 / 42.6 µs | 2.67 µs | 46.6 / 44.5 µs | 2.85 µs |
| `ply130` | 11.7 / 11.9 / 12.5 µs | 3.55 / 3.58 / 3.15 µs | 42.8 / 43.1 µs | 2.68 µs | 54.9 / 49.4 µs | 3.26 µs |

- **One position:** native is **3.3-4.5× faster** (2.6-3.7 µs against
  11.6-12.5 µs). Almost all of ORT's single-call time is a fixed cost per
  `Session::run`.
- **Batch of 16:** ORT amortises that fixed cost and runs a real GEMM, so it
  gets down to **2.7 µs per position**. Native runs the positions one after
  another and reuses no weights between them, so it stays at 2.8-3.3 µs per
  position: **0.87-0.96× of ORT**, i.e. slower.
- **Noise:** native's single-call figure moves by up to 20 % between rounds of
  the same binary, and ORT's by 3-7 %.

### 2. `mcts_gumbel_time_budget`: `search_gumbel` simulations/s, `ort` vs `native`

Ratio is native/ort, so above 1 means native is faster.

| Position | Budget | r1 ort | r1 native | r1 | r2 ort | r2 native | r2 | Mean |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `startpos` | 0.25 s | 162 448 | 167 162 | 1.03× | 155 653 | 150 800 | 0.97× | **1.00×** |
| `startpos` | 1 s | 154 952 | 158 753 | 1.02× | 150 896 | 149 627 | 0.99× | **1.01×** |
| `startpos` | 1.5 s | 149 730 | 157 003 | 1.05× | 149 872 | 149 902 | 1.00× | **1.02×** |
| `startpos` | 3 s | 146 433 | 155 069 | 1.06× | 144 925 | 141 712 | 0.98× | **1.02×** |
| `startpos` | 4 s | 142 057 | 144 895 | 1.02× | 140 862 | 143 194 | 1.02× | **1.02×** |
| `ply040` | 0.25 s | 159 153 | 179 710 | 1.13× | 161 835 | 165 513 | 1.02× | **1.08×** |
| `ply040` | 1 s | 152 384 | 161 662 | 1.06× | 155 907 | 151 545 | 0.97× | **1.02×** |
| `ply040` | 1.5 s | 153 362 | 162 176 | 1.06× | 149 455 | 151 937 | 1.02× | **1.04×** |
| `ply040` | 3 s | 145 163 | 155 373 | 1.07× | 143 054 | 141 746 | 0.99× | **1.03×** |
| `ply040` | 4 s | 139 909 | 145 500 | 1.04× | 138 016 | 139 024 | 1.01× | **1.02×** |
| `ply090` | 0.25 s | 160 947 | 183 356 | 1.14× | 162 008 | 164 015 | 1.01× | **1.08×** |
| `ply090` | 1 s | 151 196 | 170 376 | 1.13× | 154 160 | 156 406 | 1.01× | **1.07×** |
| `ply090` | 1.5 s | 150 115 | 172 670 | 1.15× | 142 006 | 157 371 | 1.11× | **1.13×** |
| `ply090` | 3 s | 136 214 | 163 229 | 1.20× | 141 959 | 147 057 | 1.04× | **1.12×** |
| `ply090` | 4 s | 142 137 | 163 297 | 1.15× | 145 725 | 147 576 | 1.01× | **1.08×** |
| `ply130` (terminal) | 0.25 s | 15 493 101 | 18 606 301 | 1.20× | 15 221 766 | 18 481 697 | 1.21× | **1.21×** |
| `ply130` (terminal) | 1 s | 16 555 531 | 18 281 525 | 1.10× | 16 617 576 | 17 958 042 | 1.08× | **1.09×** |
| `ply130` (terminal) | 1.5 s | 15 629 634 | 17 158 989 | 1.10× | 15 424 160 | 16 978 521 | 1.10× | **1.10×** |
| `ply130` (terminal) | 3 s | 17 352 994 | 18 416 245 | 1.06× | 17 106 129 | 18 118 433 | 1.06× | **1.06×** |
| `ply130` (terminal) | 4 s | 17 349 200 | 18 147 128 | 1.05× | 17 394 214 | 17 950 319 | 1.03× | **1.04×** |

- **Network-bound regime** (`startpos`, `ply040`, `ply090`):
  - Round 1 has native ahead by 2-20 %. Round 2 has the two at parity (0.97-1.04×
    everywhere except `ply090` at 1.5 s, 1.11×).
  - ORT's own figures agree between rounds to within about 4 %. Native's do not
    (`ply090` at 3 s: 163 k in r1, 147 k in r2), in line with its noisier
    microbench.
  - Across both rounds: **parity at `startpos`, +2-8 % at `ply040`, +7-13 % at
    `ply090`**.
- **Terminal regime** (`ply130`): **+4-21 %**, the same in both rounds. The
  gain shrinks as the budget grows. Short searches still expand non-terminal
  leaves, and there the native call, which has no fixed cost per call, wins.
  Deeper trees end mostly on terminal nodes, which call no network at all.

**Verdict.** Measured end to end, the native forward pass is **not the 2-4× the
roadmap estimated**: parity to +13 % in the network-bound regime and +4-21 % in
the terminal regime. The microbench explains why:

- **Where native wins, and why it barely shows.** It removes ORT's fixed cost
  per call (about 9 µs of a 12 µs single call). Since item 1.2, though,
  `search_gumbel` sends batches of up to 16 positions, and at batch 16 ORT
  already costs 2.7 µs per position.
- **Where native loses.** At batch 16 it costs 2.8-3.3 µs per position, because
  it evaluates positions one at a time. What it gains on small batches, it
  gives back on the widest ones.
- **What the rest of a simulation costs.** A simulation costs about 6.2-7 µs
  (140-165 k/s), and the network takes at most about 3 µs of that on either
  backend. The rest (encoding, softmax/masking, tree, allocation) is now at
  least as large as the forward pass, so making the forward pass even twice
  faster would buy at most about 25 %. This split is inferred from the two
  benches, not profiled.

The speed-up alone does not justify adopting native. The case for it is the
other half of 2.1: it removes the `ort` dependency and the per-call fixed cost
without losing throughput. What would recover the missing factor:

- a batched native kernel, in which each weight row loaded is applied to all
  positions of the batch (register-blocked over positions, still safe Rust);
- a profile of the non-network half of a simulation.

## 2026-09-25 — where a Gumbel simulation spends its time

The question: the previous section prices a `search_gumbel` simulation at about
6.2-7 µs in the network-bound regime, while `net_evaluate` prices the forward
pass at about 2.7-2.9 µs per position at batch 16. Where do the other
3.5-4 µs go?

**The short answer is that they mostly do not exist.** The batch-16 figure is
not the price the search pays:

- On `kazakh` a root has at most 9 legal moves, so `m = min(DEFAULT_M = 16,
  legal moves)` is at most 9. The halving phases send batches of 9, 5, 3 and 2
  leaves, each phase with the same number of simulations. That averages
  **3.5 leaves per `evaluate_batch` call** (3.49 measured at `startpos` and
  `ply040`, 3.36 at `ply090`). Batch 16 never happens.
- The native kernel's cost per position does not fall with the batch size in
  any case (table 2).
- In the search, the forward pass costs **about 1.3× its warm microbench**
  (8.4 µs against 6.0-6.9 µs per position in the same run). The tree's
  traffic evicts the 519 KB of weights between calls (table 3).

The forward pass is about **70 % of a simulation**. The tree takes about
24 %, and encoding and softmax about 2.5-3 % each. The rules themselves cost
nothing measurable.

| Item | Value |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS w/ Radeon 780M Graphics (8 cores / 16 threads, Zen 4) |
| System | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, `target-cpu=x86-64-v3`, `bench` profile |
| Commit | `9f78f74` (branch `roadmap-2.1-inproc-inference`, tiled native kernel) plus the bench change below |
| Network | `data/nets/kazakh/az-p7-gen6.safetensors` (native backend), `az` defaults, no tablebase |

**Machine NOT idle.** A 12-thread fixed-node experiment (`tk-arena-cli`) ran
the whole time. `Win32_Processor.LoadPercentage` read 68-97 % before every
batch, and `tk-arena-cli` was the top consumer by accumulated CPU, far ahead
of the Claude CLI processes. Every absolute figure below is inflated, by
about 1.8× judging by the real search (12 µs/simulation against 6.2-7 µs
idle) and the native single call (5.7-6.5 µs against 2.6-3.7 µs idle).
**Only ratios within one run are meaningful**, and the share of each stage
may itself shift somewhat on an idle machine: memory-bound and compute-bound
code do not slow down equally under load. Repeat on an idle machine before
quoting any absolute figure.

### Method

`benches/mcts.rs` gets a new group, `mcts_gumbel_breakdown`. For each bench
position it runs `search_gumbel` at fixed nodes (`Budget::nodes(60 000)`, one
round, `GUMBEL_SEED`, `az` defaults, native champion). Each criterion
iteration runs four searches back to back, 11 iterations per position, and the
table reports the median of each column:

1. **real**: `tk_agents::net_eval::NetworkEvaluator`, unprofiled.
2. **profiled**: a bench-only copy of that evaluator that times its three
   stages with `Instant::now()`: collect and encode, `PolicyValueNet::
   evaluate_batch`, and masked softmax into `LeafEval`. `evaluate_batch`
   encodes again internally, so the encode is run once more on its own just
   to time it; `forward` is `evaluate_batch` minus that encode. Everything
   outside the evaluator is `tree(prof)`.
3. **memo**: answers each leaf from a table recorded, by Zobrist key, during
   an earlier real search of the same position. It grows **the same tree**
   while evaluation costs a hash lookup. `tree(memo)` is its time minus the
   lookups: the tree and the rules with no network in the cache.
4. **zero**: uniform priors and value 0. It grows a different, flatter tree,
   so it bounds the tree overhead rather than measuring it.

Every iteration asserts that the real, profiled and memo `GumbelReport`s are
equal to a reference search: the copy cannot drift, and the memo tree is the
real one. Profiling overhead is nil: `prof-enc` matches `real` to within 1 %.

Commands:

```
cargo bench -p tk-benches --bench mcts --no-run
target/release/deps/mcts-*.exe --bench --noplot 'net_evaluate|mcts_gumbel_breakdown'
TK_BENCH_BREAKDOWN_NODES=3000 target/release/deps/mcts-*.exe --bench --noplot 'mcts_gumbel_breakdown/(startpos|ply090)'   # and 15000, 200000
```

`net_evaluate` now also times batches of 2, 3, 5 and 9, the sizes the search
actually sends.

### 1. Breakdown, µs per simulation (loaded machine, 60 000 nodes, median of 11)

Run at 20:49; loads 76 / 86 / 85 %.

| Position | batch | real | encode | forward | finish | tree (in real run) | tree (memo) | zero |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `startpos` | 3.49 | 12.09 | 0.31 | 8.41 | 0.34 | 2.97 | 2.36 | 2.09 |
| `ply040` | 3.49 | 11.91 | 0.28 | 8.37 | 0.34 | 2.89 | 2.39 | 1.96 |
| `ply090` | 3.36 | 11.60 | 0.26 | 8.33 | 0.31 | 2.60 | 2.15 | 1.89 |
| `ply130` (terminal) | 0.04 | 0.25 | 0.01 | 0.12 | 0.02 | 0.15 | 0.13 | 0.31 |

Share of a simulation, network-bound positions: **forward 69-72 %**,
**tree 22-25 %**, encode 2.2-2.6 %, finish (softmax, three `Vec`s per leaf)
2.7-2.8 %.

- The tree costs 0.45-0.6 µs more in the real run than in the memo run on the
  same tree. The network and the tree evict each other.
- Scaling the shares to the idle 6.2-7 µs gives roughly forward 4.5 µs, tree
  1.5 µs and encode plus softmax 0.35 µs. That is an estimate, not a
  measurement.
- `ply130` is the terminal regime (0.04 leaves per batch). `zero` is slower
  than `real` there because uniform priors grow a different tree.

### 2. `net_evaluate`, native and ORT, µs per call (same run as table 1)

| Position | native single | native b2 | b3 | b5 | b9 | b16 | per position, b2..b16 | ORT b3 per position |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `startpos` | 5.70 | 13.8 | 19.2 | 30.1 | 53.2 | 94.3 | 6.9 / 6.4 / 6.0 / 5.9 / 5.9 | 10.6 |
| `ply040` | 6.49 | 14.5 | 20.6 | 33.5 | 57.4 | 101.5 | 7.2 / 6.9 / 6.7 / 6.4 / 6.3 | 10.6 |
| `ply090` | 6.41 | 15.1 | 21.1 | 33.8 | 58.1 | 103.8 | 7.6 / 7.0 / 6.8 / 6.5 / 6.5 | 10.4 |

- **The tiled native kernel buys nothing per position.** A single call costs
  5.7-6.5 µs. Batches cost 5.9-7.6 µs per position, and batch 16 is no
  cheaper than one position.
- Weight reuse therefore is not the bottleneck at this size: the weights fit
  in L2. The inner axpy loads and stores its output row once per input
  feature, so the kernel is bound by loads and stores, not by FLOPs or weight
  bandwidth.
- At the batch the search really sends (about 3), ORT costs about 10.5 µs per
  position against native's 6.4-7.0 µs. The batch-16 comparison of the
  previous section is the one point where ORT looks as good.

### 3. The tree's cost grows with the tree, and so does the forward pass's

Same binary, `TK_BENCH_BREAKDOWN_NODES` varied. Each size ran as a separate
batch of runs (loads 84 / 68 / 90 / 80 %), so compare columns within one row
before comparing rows.

| Nodes | `startpos` forward | tree (memo) | real | `ply090` forward | tree (memo) | real |
| --- | --- | --- | --- | --- | --- | --- |
| 3 000 | 5.91 | 1.35 | 8.19 | 5.89 | 0.88 | 7.64 |
| 15 000 | 6.91 | 1.91 | 9.55 | 7.81 | 1.62 | 10.44 |
| 60 000 | 8.19 | 2.33 | 12.05 | 8.19 | 2.09 | 11.37 |
| 200 000 | 8.39 | 2.76 | 12.29 | 8.11 | 2.41 | 12.29 |

- At 3 000 nodes (about 27 000 nodes of 232 bytes, roughly 6 MB, which fits
  in L3), the in-search forward pass costs what the warm microbench says.
- At 60 000 nodes and more (125 MB of arena), the forward pass costs
  2.2-2.5 µs more and the tree 1-1.3 µs more.
- The arena is sized up front for `nodes × 9` nodes, and every expansion
  writes 9 × 232 bytes into pages touched for the first time. A synthetic
  test of exactly that write pattern (540 000 fresh 232-byte pushes) costs
  0.33 µs per 9 nodes on fresh pages and 0.13 µs on pages already mapped.

### 4. Tree details

- **Rules are free.** `legal_move_list` plus nine times (copy, `make_move`,
  `is_terminal`), which is everything an expansion asks of `tk-core`, costs
  **21-23 ns** per expansion. That is under 1 % of the tree's share. Rules
  are not where the time goes, and no legal-move generation is redundant:
  `descend_with` generates the leaf's moves once and `finish_expand` reuses
  them.
- **Node size.** Padding `Node` from 232 to 384 bytes (+65 %), with two
  interleaved runs per binary, cost +0.45-0.6 µs per simulation in `real`
  (+4-5 %) and +0.5 µs in the tree, and left `forward` unchanged. By linear
  extrapolation, shrinking `Node` to about 96 bytes would save about
  0.4 µs/simulation (~3-4 %) under this load.
- The clock check (`Instant::now()` once per batch, about 0.3 per simulation)
  and the per-batch `Vec`s (`descents`, `eval_items`, `positions`, `inputs`,
  `results`) are inside the memo run's 2.1-2.4 µs. There they are dwarfed by
  the tree's memory traffic.

### Changes tried

| Change | Metric | Before | After | Verdict |
| --- | --- | --- | --- | --- |
| `MlpWeights::evaluate_batch_inputs` sizes its two scratch buffers to `min(batch, TILE)` rows instead of always `TILE` (zeroing 32 KiB per call at 3.5 leaves per call) | `net_evaluate/native_batch{2,3,5}`, two interleaved runs per binary | 11.8-32.0 µs | 12.5-32.6 µs | within noise, both signs; **reverted** |

No change to engine code is kept. The bench additions are the only diff:
`mcts_gumbel_breakdown`, and batch sizes 2/3/5/9 in `net_evaluate`.
`cargo test --workspace --quiet` is green. The breakdown group itself asserts,
on every iteration, that its replicas reproduce the real `GumbelReport` bit for
bit.

### Proposals, ranked by expected gain

1. **An output-stationary forward kernel in `tk-net`** (expected 1.3-1.6×
   simulations/s in the network-bound regime).
   - For a block of outputs, for example 16-32 floats, and each position of
     the tile, keep the accumulators in registers and walk the input features
     in ascending order, skipping zeros (for the sparse first layer, gather
     the non-zero indices first).
   - Each weight vector is then loaded once per step and no output row is
     loaded or stored per input. That removes the load/store bound of table 2.
   - Per output it performs the same multiplies and adds in the same order as
     today, so the result can stay **bit-identical**, in safe Rust over
     fixed-size arrays.
   - Arithmetic: the trunk is 70 % of a simulation. If it becomes 2× faster,
     a simulation drops from 1 to 0.65 of its cost, i.e. 1.5×.
   - The tiled kernel of `9f78f74` would then be superseded and deleted
     (ADR 0021 D7).
2. **Compact the MCTS node, then split hot from cold** (expected 3-8 %).
   - `Children` is 152 of `Node`'s 232 bytes, but siblings are always pushed
     contiguously. `first_child: u32` plus the moves (or the move stored in
     the child) and `parent: Option<u32>` bring `Node` to about 96 bytes.
   - A further step would move `visits`, `value_sum` and `prior` into a
     separate array, so that `best_child` reads 2 cache lines per level
     instead of 9 and evicts fewer of the network's weights (table 3).
   - The change is private to `tk_search::mcts` (about 70 sites plus tests)
     and results stay bit-identical. Of the whole list, it is the item that
     attacks the forward pass's own 30 % cache penalty.
3. **Allocation-free leaf finishing** (at most 2-3 %).
   - `finish_leaf_eval` builds three `Vec`s per leaf, and `finish_expand` a
     fourth plus an O(n²) move lookup.
   - Stack arrays of `MAX_PITS_PER_SIDE` with the same operation order,
     including `finish_expand`'s renormalising division, keep the results
     identical.
   - The gain is small; do it only if it comes out readable.
4. **Smaller weights** (f16 or i8 storage, 519 KB down to 130-260 KB) would
   keep the network in L2 despite the tree. It changes the network's outputs,
   and hence the search at fixed nodes, so it needs an ADR and an
   `experiment-runner` measurement. Proposal only.
5. Not worth doing: encoding directly into the kernel's buffer (encode is
   2.4 % in all), trimming the per-batch `Vec`s, and the clock check.

## 2026-09-26 — native kernel shape

Goal: make `crates/tk-net/src/mlp.rs`'s forward pass faster at the batch sizes
`search_gumbel` actually sends (2-9 leaves, mean about 3.5; previous section),
without changing a single output bit.

| Item | Value |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS (Zen 4, 8 cores / 16 threads, 32 KiB L1D, 1 MiB L2 per core) |
| System | Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, `target-cpu=x86-64-v3`, `bench` profile |
| Before | `8ccc84e` (tiled axpy kernel of `9f78f74`) |
| Network | `data/nets/kazakh/az-p7-gen6.safetensors`: 237 → 256 → 256 → fused 16-wide head |

**Machine NOT idle for most of it.** A fixed-node `tk-arena-cli` experiment ran
until about 23:05. `Win32_Processor.LoadPercentage` read 100 % before round 1
of the final comparison and 12-32 % before rounds 2 and 3. Every figure below
is a **ratio within one interleaved run** (binaries built once, copied, and
run alternately `head, new, fma, head, new, fma, ...`). Absolute figures are
inflated and are not to be quoted.

### What the kernel does now

- **Sparse activations everywhere.** Each layer's input is a list of its
  non-zero `(index, value)` entries in ascending order. The encoded input has
  about 73 of 237 non-zero at `startpos`; after `ReLU` about 126 and 109 of
  256 survive. The input list is built branch-free, and so is each layer's
  output list, straight from the accumulators.
- **Output-stationary tiles.** For each block of 64 outputs, eight `[f32; 8]`
  accumulators stay in eight ymm registers while the kernel walks the active
  inputs. Per input it does one `vbroadcastss`, eight `vmulps` with the weight
  row as memory operand and eight `vaddps`. No output is loaded or stored per
  input. The fused head is the same kernel with two accumulators.
- **Bit-identical to `8ccc84e`.** It performs the same unfused multiply and
  add, per output, in the same ascending input order, skipping the same exact
  zeros. A fingerprint over the `f32` bits of all outputs, for 5 170 positions
  from 40 seeded random games on three networks (champion, `equiv_net`,
  `dummy`), single and batched, is the same before and after. Search at fixed
  nodes is therefore unchanged. PyTorch equivalence: max |diff| policy
  8.2e-8, value 6.7e-8, margin 4.5e-8 (tolerance 1e-5).
- A batch runs positions one after another through the same kernel, with one
  scratch buffer. Single and batch are bit-identical by construction.
  `9f78f74`'s tiled kernel (`TILE`, `forward_relu_tile`) is deleted.

### Asm findings

- **The `.s` from `cargo rustc --release -- --emit asm` is misleading here.**
  With `lto = "thin"`, rustc emits the pre-link module, and in that module the
  loop and SLP vectorisers have not run yet. The same kernel showed up there as
  scalar `vmulss`/`vaddss` over stack slots. Inspect with
  `CARGO_PROFILE_RELEASE_LTO=off cargo rustc --release -p tk-net --lib --
  --emit asm -C llvm-args=-x86-asm-syntax=intel`, or disassemble the final
  bench binary (`objdump -d -M intel`). This probably explains why
  "not vectorised" was inferred from the asm in earlier attempts.
- **What vectorises.** Accumulators as `[[f32; 8]; K]` (const `K`), rows taken
  as `as_chunks::<8>()`, and an inner `for l in 0..8 { a[l] += x * w[l] }`.
  In the final binary, the trunk tile loop keeps all eight accumulators in
  ymm1-ymm8, has no spills, and has one bounds check (two compares) per active
  input. A flat `[f32; 64]` accumulator also vectorises, but it is stored back
  to memory on every iteration.
- The per-lane compaction to the next layer's active list is scalar, about
  7 instructions per output.

### Relative numbers (3 interleaved rounds, mean; ratio to `head`)

| Id | `head` | new kernel | new + FMA (not kept) |
| --- | --- | --- | --- |
| `net_evaluate/native/startpos` | 1.00 | 0.91 | 0.81 |
| `net_evaluate/native/ply040` | 1.00 | 0.91 | 0.86 |
| `net_evaluate/native/ply090` | 1.00 | 0.93 | 0.85 |
| `native_batch2` (startpos / ply040 / ply090) | 1.00 | 0.77 / 0.78 / 0.81 | 0.68 / 0.71 / 0.78 |
| `native_batch3` | 1.00 | 0.76 / 0.84 / 0.84 | 0.70 / 0.71 / 0.75 |
| `native_batch5` | 1.00 | 0.80 / 0.81 / 0.88 | 0.76 / 0.74 / 0.78 |
| `native_batch9` | 1.00 | 0.88 / 0.90 / 0.91 | 0.79 / 0.80 / 0.82 |
| `mcts_gumbel_time_budget/startpos_native/1000ms` (sims/s) | 1.00 | **1.38×** | 1.38× |
| `…/ply040_native/1000ms` | 1.00 | **1.35×** | 1.40× |
| `…/ply090_native/1000ms` | 1.00 | **1.31×** | 1.36× |
| `…/{startpos,ply040,ply090}_ort/1000ms` (control) | 1.00 | 1.00 / 1.05 / 1.01 | 0.99 / 0.97 / 0.99 |
| `net_evaluate/ort*` (control) | 1.00 | 0.86-1.11 | 0.92-1.13 |

- The ORT rows are the control: they do not use this code. Their spread,
  ±5-10 % between binaries, is the noise floor of this run.
- The microbench gain (7-9 % single, 12-24 % at batch 2-5) is smaller than the
  search gain (+31-38 % simulations/s). The old kernel read and wrote a
  1 KiB output row once per active input. Inside the search, where the tree
  evicts the network from L1/L2 (previous section, table 3), that traffic cost
  more than it does in a warm microbench.
- An earlier two-round comparison against the same `head`, at 60-100 % load,
  gave the same picture: single 0.83-0.89, batch 2-5 0.71-0.83, simulations/s
  1.21-1.39×.

### Variants tried and not kept

| Variant | Metric | Result | Verdict |
| --- | --- | --- | --- |
| Batch loop with tiles outside and positions inside, so a tile's weight rows stay in L1 across sibling leaves | `native_batch{2..9}`, sims/s, two rounds | 2-7 % slower than positions-outside at every batch size; sims/s equal | **Reverted**: the weights are L2-resident and L2 bandwidth (~75 B/ns measured) is not the limit |
| `ReLU` as one `vmaxps` per accumulator block before compaction | `net_evaluate`, sims/s | within noise in the microbench; sims/s 0.84-0.97× of the kernel without it, under 100 % load | **Reverted**: no measurable gain |
| Weights stored tile-major (`Vec<[[f32; 8]; 8]>`, one contiguous block per tile) | same | batch 3-5 0.79-0.95×, single ±5 %, sims/s 0.88-0.95× | **Reverted**: not a clear win |
| `f32::mul_add` (a real `vfmadd`) instead of multiply plus add | same run as the table | a further 5-12 % in the microbench; sims/s +0-5 %, within noise | **Adopted afterwards**, by coordinator decision (see "FMA adopted" below) |

### Where the time goes now (warm, single position, `startpos`, loaded machine)

Gather of the input about 0.25 µs, layer 1 (73 active) about 1.4 µs, layer 2
(126 active) about 2.2 µs, head about 0.1 µs. A synthetic layer 1 that
repeats one row runs at about 0.9 µs, against 1.25 µs with 73 distinct rows.
The kernel sits close to its issue bound: 4 tiles × 8 multiplies per active
input, on two FP multiply pipes. What remains is the dependent chain of
unfused multiply-add, which FMA would halve.

### FMA adopted (coordinator decision, same day)

The kernel's step is now `a = x.mul_add(w, a)`: one `vfmadd231ps` per
eight outputs (checked in the final bench binary), one rounding instead of
two.

- **Why this was allowed.** It changes output bits: the fingerprint above
  differs from `8ccc84e`, so search at fixed nodes changes. No fixed-node
  result had yet been recorded with the native backend, so nothing needs
  replaying.
- **What still holds.** `evaluate_batch` stays bit-identical to `evaluate`,
  because both go through the same kernel. PyTorch equivalence: max |diff|
  policy 8.2e-8, value 6.0e-8, margin 3.4e-8 (tolerance 1e-5).
- **Relative gain.**
  - Three-round table above: a further 5-12 % in `net_evaluate`.
  - A one-round sanity check against the unfused kernel (load 36-43 %):
    `net_evaluate` at parity (0.99-1.05×) and simulations/s 1.07× at both
    `startpos` and `ply090`.
  - Within this run's noise either way, and never a loss.

## 2026-10-08 - `mcts_gumbel_threads`: one game on several threads (roadmap 4.3)

Bench `mcts_gumbel_threads`, champion `fb311c-gen10`, root-parallel search over
the sequential-halving candidates. Binary: main `f540b72` (`target/post63`).
Reference machine (Ryzen 7 8845HS, 8 cores / 16 threads), machine alone.
Median ms per search. Record: `experiments/log/2026-10-08-roadmap-4.3-threads.md`.

| Position | 1 | 2 | 4 | 8 | 16 | 8 vs 1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| startpos, 20k | 76.4 | 46.4 | 38.8 | 42.7 | 40.8 | 1.79x |
| ply040, 20k | 71.9 | 64.6 | 46.5 | 41.0 | 38.9 | 1.76x |
| ply090, 20k | 66.5 | 60.1 | 43.3 | 38.2 | 38.3 | 1.74x |
| startpos, 200k | 861.6 | 715.0 | 525.1 | 443.2 | 428.1 | 1.94x |
| ply040, 200k | 797.0 | 670.4 | 489.9 | 418.1 | 402.1 | 1.91x |
| ply090, 200k | 709.1 | 607.5 | 437.9 | 391.1 | 391.1 | 1.81x |
| startpos reuse, 200k | 1697.9 | 1382.6 | 1004.2 | 861.4 | 843.3 | 1.97x |

About 2x at 8 threads, against the plan's ceiling of about 3.2x, and nothing
past 8: the root has at most 9 live candidates, halving.

## Roadmap 4.8: lazy MCTS edges and chunked tree storage (2026-10-09)

`mcts_gumbel_threads`, ms per search (median, one run each, machine alone,
`fb311c-gen10`), main `d21cfab` vs branch `feat-4.8-tree-memory` `01b6135`;
raw output in `experiments/batch/runs/post-319/bench-{main,4.8}.txt`.

| Search | main | 4.8 | change |
| --- | ---: | ---: | ---: |
| startpos 20k, 1 thread | 75.9 | 79.3 | +4.5 % |
| startpos 20k, 8 threads | 27.5 | 28.2 | +2.5 % |
| ply040 20k, 1 thread | 72.9 | 74.9 | +2.7 % |
| ply040 20k, 8 threads | 25.7 | 26.4 | +2.5 % |
| startpos 200k, 1 thread | 884.3 | 903.8 | +2.2 % |
| startpos 200k, 8 threads | 298.9 | 311.6 | +4.3 % |
| ply040 200k, 1 thread | 846.8 | 832.5 | −1.7 % |
| ply040 200k, 8 threads | 264.4 | 278.9 | +5.5 % |
| ply090 200k, 1 thread | 681.5 | 737.8 | +8.3 % |
| ply090 200k, 8 threads | 231.6 | 243.5 | +5.1 % |

About 2-5 % slower per simulation below the cap (one ply090 cell +8 %, the
main ply090 20k/1 run was an outlier at 112.5 ms and is left out). Accepted:
the same memory now holds about 3.5× the simulations, so long searches stop
stalling at the cap, and in-search growth no longer copies the tree under a
deadline (the 4.3 time forfeits). No Elo measurement (Gonza, 2026-10-08).

## 2026-10-14 - cost per evaluation of the 237 and 407 network inputs (`net_inputs`)

New bench `benches/net_inputs.rs` (paper, referee question): the cost of one
`az` leaf evaluation (encode plus forward pass) with the 237-wide NNUE `encode`
against the 407-wide `encode_az` (roadmap 3.8), at batch 1 to 5, where a Gumbel
search lives (about 3.5 leaves per `evaluate_batch` on kazakh). Corpus: 240
positions, which are the end positions of `data/openings/kazakh-balanced-600.txt`
and each of them played on by 10, 30 and 60 seeded random plies (seed
`1048576`, terminals skipped, first 240 in file order). Every iteration
evaluates all 240 positions in consecutive batches of `n`, so the work is the
same at every batch size. The figures are criterion **medians divided by
240**, in ns per evaluation. Forward at batch `n` is `total - encode` (a batch
runs the same per-input kernel with one shared scratch buffer). Forward at
batch 1 is also measured directly (`evaluate_input` on inputs encoded
beforehand), as a cross-check.

| Data | Value |
| --- | --- |
| CPU | AMD Ryzen 7 8845HS (8 cores / 16 threads), Windows 11 Pro 10.0.26100 |
| Toolchain | `rustc 1.98.1 (48a229cea 2026-09-01)`, `target-cpu=x86-64-v3`, profile `bench` |
| Code | `origin/main` `be9ea06` plus the new bench (branch `bench-encode-forward`) |
| Run | 2026-10-14 00:39-00:46, one run. The machine was alone: `LoadPercentage` read 5 / 9 / 12 % before the run. The PlayStrategy bot was connected and did not play during the run: its log shows no game between 00:35 and 03:34. Raw criterion output is in `target/criterion/net_inputs_*` |

Networks (all have a 256-wide second layer and three heads):

| Net | Input | First layer | Parameters |
| --- | ---: | ---: | ---: |
| `fb38-control237` | 237 | 256 | 129,547 |
| `fb38-control237-w344` | 237 | 344 | 173,019 |
| `fb38-new407` | 407 | 256 | 173,067 |
| `fb311c-gen20` (champion) | 407 | 256 | 173,067 |

Encoding alone, ns per position:

| Batch | `encode` 237 | `encode_az` 407 | 407/237 |
| ---: | ---: | ---: | ---: |
| 1 | 99.3 | 306.0 | 3.08 |
| 2 | 89.0 | 296.5 | 3.33 |
| 3 | 90.0 | 295.4 | 3.28 |
| 4 | 90.2 | 294.3 | 3.26 |
| 5 | 86.0 | 290.0 | 3.37 |

Total (`evaluate_batch`, encode plus forward), ns per evaluation:

| Batch | control237 | control237-w344 | new407 | gen20 | new407/control237 | gen20/control237 | new407/w344 |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 2565.9 | 2991.8 | 2638.7 | 2783.6 | 1.028 | 1.085 | 0.882 |
| 2 | 2491.3 | 2895.3 | 2535.9 | 2651.0 | 1.018 | 1.064 | 0.876 |
| 3 | 2449.1 | 2877.6 | 2508.8 | 2614.3 | 1.024 | 1.067 | 0.872 |
| 4 | 2433.3 | 2858.3 | 2493.7 | 2574.5 | 1.025 | 1.058 | 0.872 |
| 5 | 2436.7 | 2853.6 | 2488.9 | 2593.4 | 1.021 | 1.064 | 0.872 |

Forward pass (`total - encode`), ns per evaluation:

| Batch | control237 | control237-w344 | new407 | gen20 | new407/control237 |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 2466.6 | 2892.5 | 2332.7 | 2477.6 | 0.946 |
| 2 | 2402.3 | 2806.3 | 2239.4 | 2354.5 | 0.932 |
| 3 | 2359.1 | 2787.6 | 2213.4 | 2318.9 | 0.938 |
| 4 | 2343.1 | 2768.1 | 2199.4 | 2280.2 | 0.939 |
| 5 | 2350.7 | 2767.6 | 2198.9 | 2303.4 | 0.935 |
| 1, measured directly | 2392.8 | 2833.7 | 2238.4 | 2350.2 | 0.935 |

All 95 % confidence intervals of the medians are within ±0.8 % of the median.
The direct batch-1 forward is 2-5 % below `total - encode` at batch 1
(3.0 / 2.0 / 4.0 / 5.1 % for control237 / w344 / new407 / gen20). The cause
was not measured: both paths allocate an input buffer and a scratch buffer,
so possible contributors are the result `Vec` that only `evaluate_batch`
allocates and run-to-run noise between the two groups.

Reading:

- The 407 input costs 2-3 % more per evaluation than the 237 input at equal
  layer widths (new407 against control237, batch 1-5). The encoding is 3.1-3.4×
  dearer (about +200 ns), and that is the whole difference. The forward pass of
  new407 is 5-7 % *cheaper* than control237's, even though its first layer
  reads 170 more inputs.
- The forward pass does not depend on the input width alone. The kernel skips
  zero inputs and zero hidden activations, so trained weights change the cost.
  new407 and gen20 have the same shape, and gen20's forward is 5 % slower. This
  is as large as the gap between the two inputs, so input width is not what
  decides the forward cost. That the reason is how many hidden units are active
  is an inference from the kernel; it was not measured.
- Against the equal-parameter control (`control237-w344`, 344-wide first
  layer), the 407 nets are 12-13 % cheaper (new407) and 7-10 % cheaper (gen20),
  presumably because of its 344-wide hidden layer feeding the second layer
  (not measured; the kernel skips zero hidden activations, so that layer is
  not dense).
- At equal net, batch 5 against batch 1 saves 5-7 % per evaluation
  (4.6-6.8 %); that the saving is one scratch buffer and one allocation shared
  across the batch is inferred from the code, not measured. Encoding is 3-4 %
  of the total with the 237 input (3.5-3.9 % for control237, 3.0-3.3 % for
  w344) and 11-12 % with the 407 input.

## 2026-10-14 - tablebase probe latency under a 100 ms clock (roadmap 4.9, measurement only)

Machine: AMD Ryzen 7 8845HS (8C/16T), 15.3 GB RAM, KIOXIA KBG50ZNV1T02 NVMe, Windows 11, rustc 1.98.1, release
(`x86-64-v3`). Idle by load (`LoadPercentage` 1-6 %) before every run; the PlayStrategy bot connected but not in a game.
Instrumentation was a temporary `eprintln` trace (per sub-graph load in `Probe::tuzdik_layer`, per move in the referee),
reverted after the run; nothing changed in the code.

**Where the time goes.** `Probe` reads a whole `(s, kazan_blanco, TuzdikKey)` file synchronously on the search thread at
its first probe in that agent's life (`read_to_end`, CRC-32 of the body, `i16` conversion; no mmap, no compression, no
lock), and the arena builds agents per game, so every game starts cold. The clock is checked before each batch, so a move
overshoots by at most the batch in which the load happens.

| Cost of one load | s = 5 (33 KB) | s = 6 (118 KB) | s = 7 (378 KB) |
| --- | ---: | ---: | ---: |
| Page-cache hit, `read_tuzdik_layer` p50 / p99 | 0.21 / 0.42 ms | 0.68 / 1.29 ms | 1.43 / 2.87 ms |
| of which bytewise CRC-32 p50 | 0.10 ms | 0.35 ms | 1.13 ms (~3 ns/byte) |
| Page-cache miss, reads back to back (1000 files) | max 2.4 ms | - | max 6.1 ms |
| Page-cache miss after the drive idled 200 ms / 1 s | - | 24/60 and 11/40 reads at 20-40 ms (max 35.5 ms) | - |

The ~33-38 ms stall appears only on a page-cache miss after the storage has been idle (drive/link power-state exit);
back-to-back cold reads and repeated reads never show it. A search under a clock is exactly that pattern: CPU-bound,
then one sporadic read.

**In real games.** Replica of the paper cell (az `fb311c-gen20` + `tb=` vs same without, `movetime=100`, 200 pairs,
seed 1048576*7221, balanced suite, arena `--threads 8`, machine otherwise alone except one 5 s compile at minute ~10):

| Side | Moves | p50 | p99.9 | Max | > 110 ms | > 120 ms | > 150 ms (forfeit) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| tb | 30226 | 99.9 ms | 103.4 ms | 140.1 ms | 21 | 11 | 0 |
| no tb | 30220 | 99.9 ms | 101.1 ms | 121.6 ms | 3 | 1 | 0 |

838 sub-graph loads in 299 tb moves (process RSS stayed < 80 MB). Loads are bimodal: p50 0.4-2 ms by `s`, and a cluster
at 27-38 ms (p99 33-37 ms for every `s` from 3 to 7). Every one of the 11 tb moves over 120 ms contains a 27-38 ms load;
none of the no-tb moves does (their tail is scheduler jitter). This run had no forfeit (the original had 3 of 30770 tb
moves past 150 ms): the forfeit is the tail of stall + jitter + a second load in the same batch.
