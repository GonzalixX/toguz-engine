# Closing roadmap item 2.1 — the `+62.0` Elo anomaly doesn't reproduce, 2026-09-19

Windows 11, `--release`, commit `afa0f6f`. Repeats **exactly** Phase 6
Step 1's "good" run (kazakh ruleset, random openings of 4 half-moves,
`movetime=100`, seed `1`, `az-gen7.onnx` both sides, 150 pairs), one
difference: the JSON now carries per-side time/nodes/half-move
attribution (`totals.a`/`totals.b`, commit `794cc2a`), absent in Phase 6.
Machine confirmed free of `cargo`/`rustc`/`tk-*`/`python`/`uv`.

- A: `tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh`
- B: `az:net=experiments/nets/kazakh/az-gen7.onnx`

Two runs, in this order:

1. **`--threads 1` (the decisive one)**: at a single thread the arena runs
   only one game at a time, and within a game the two agents alternate —
   they never think at the same time. There can be no CPU contention
   between the two channels, not even in principle.
2. **`--threads 2` (the replica of the historical figure)**: same
   parameters as Phase 6 Step 1's "good" run, which measured `+62.0` Elo.

### Result per run

| Threads | Pairs | Games | Record | Score (A) | Elo (A) | 95% CI | `timeout` faults (A/B) | `illegal-move` (A/B) | `crash` (A/B) | Total time | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 150 | 300 | +158 =16 -126 | 0.553 | **+37.2** | [+8.4, +66.5] | 0 / 0 | 0 / 0 | 0 / 0 | 4307.4 s | `experiments/results/2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t1.json` |
| 2 | 150 | 300 | +146 =13 -141 | 0.508 | **+5.8** | [-24.9, +36.6] | 0 / 0 | 0 / 0 | 0 / 0 | 2243.1 s | `experiments/results/2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t2.json` |

Zero faults of any kind (`illegal-move`, `timeout`, `crash`) across the
600 games of the two runs. No `--sprt` in either: this is a fixed-N
measurement (ADR 0019) and it enters the project's Elo ladder.

Final table exactly as `tk-arena-cli` prints it (`summary_table`):

```
tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh vs az:net=experiments/nets/kazakh/az-gen7.onnx: +158 =16 -126  score 0.553  elo +37.2 [+8.4, +66.5]  pentanomial [12, 5, 98, 9, 26]  sprt n/a   # --threads 1
tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh vs az:net=experiments/nets/kazakh/az-gen7.onnx: +146 =13 -141  score 0.508  elo +5.8 [-24.9, +36.6]  pentanomial [21, 4, 96, 7, 22]  sprt n/a   # --threads 2
```

Comparison with Phase 6 Step 1's historical measurement (same setup,
`--threads 2`, commit `092efa4`):

| Run | Commit | Threads | Elo (A) | 95% CI | File |
| --- | --- | --- | --- | --- | --- |
| Phase 6 Step 1 (historical) | `092efa4` | 2 | **+62.0** | [+33.3, +91.6] | `experiments/results/2026-09-17_fase6-paso1_tkp-vs-az-inproc-t2-clean.json` |
| Closing 2.1 (this section) | `afa0f6f` | 1 | **+37.2** | [+8.4, +66.5] | `experiments/results/2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t1.json` |
| Closing 2.1 (this section) | `afa0f6f` | 2 | **+5.8** | [-24.9, +36.6] | `experiments/results/2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t2.json` |

**The historical `+62.0` doesn't reproduce.** At `--threads 2` (exact
replica), the interval `[-24.9, +36.6]` includes zero, upper bound below
the historical point. At `--threads 1` (CPU contention excluded by
construction), still off zero (+37.2 [+8.4, +66.5]) but below historical,
partial overlap (`[+33.3, +66.5]` common). Wide 150-pair intervals: the
three points (+62.0, +37.2, +5.8) are compatible with run-to-run
variance, not a fixed bias — a variance reading, not a cause.

### Per-side attribution (`totals.a` / `totals.b`)

| Run | Side | Agent | ms/half-move | nodes/half-move | nodes/s |
| --- | --- | --- | --- | --- | --- |
| `--threads 1` | A | tkp (`tk-engine` process) | 98.39 | 23,065.3 | 234,437 |
| `--threads 1` | B | az (in-process) | 97.08 | 21,925.5 | 225,859 |
| `--threads 2` | A | tkp (`tk-engine` process) | 98.03 | 27,515.9 | 280,694 |
| `--threads 2` | B | az (in-process) | 97.20 | 26,763.7 | 275,358 |

- **Asymmetric time allocation** (A vs B ms/half-move): **not relevant**
  — 1.3 ms (1.3%) at 1 thread, 0.8 ms (0.85%) at 2 threads, both near the
  ~100 ms `movetime` granted, no systematic deviation explaining 37-62
  Elo.
- **In-process path performance** (A gets more nodes/s at same time): **it
  does show up, both runs**, modestly — A +3.8% nodes/s at 1 thread,
  +1.9% at 2 threads (nodes/half-move +5.2%/+2.8%), i.e. 2-5% more
  throughput — small against the 37-62 Elo it would need to explain.

Neither reading accounts for the full historical effect; the one that
shows up consistently is nodes/s throughput, not clock allocation. Root
cause left for the coordinator.

Reproduction commands (literal, both runs):

```sh
./target/release/tk-arena-cli match \
  --agent "tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 150 --seed 1 --tc movetime=100 --threads 1 \
  --event roadmap-2.1-anomalia-62elo \
  --out 2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t1

./target/release/tk-arena-cli match \
  --agent "tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 150 --seed 1 --tc movetime=100 --threads 2 \
  --event roadmap-2.1-anomalia-62elo \
  --out 2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t2
```

