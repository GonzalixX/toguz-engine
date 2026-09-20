# Closing roadmap item 2.1 — the `+62.0` Elo anomaly doesn't reproduce, 2026-09-19

Windows 11, `--release`, commit `afa0f6f`. Repeats **exactly** the
parameters of Phase 6 Step 1's "good" run (kazakh ruleset, random openings
of 4 half-moves, `movetime=100`, seed `1`, network
`experiments/nets/kazakh/az-gen7.onnx` on both sides, 150 pairs), with one
difference: the match's JSON now carries per-side time/nodes/half-move
attribution (`totals.a` / `totals.b`, commit `794cc2a`), which didn't
exist in Phase 6. Machine confirmed free of `cargo`/`rustc`/`tk-*`/
`python`/`uv` before each run.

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

**The historical `+62.0` doesn't reproduce with the same parameters.** At
`--threads 2`, the exact replica of Phase 6's measurement, the interval
becomes `[-24.9, +36.6]` — it includes zero, and its upper bound (`+36.6`)
sits below the historical point estimate (`+62.0`). At `--threads 1`,
where CPU contention between the two channels is excluded by
construction, the interval still doesn't touch zero (`+37.2` [`+8.4`,
`+66.5`]) but is also below the historical figure, with partial overlap
with Phase 6's interval (`[+33.3, +66.5]` in common). With 150-pair
samples the intervals are wide; the three points (`+62.0`, `+37.2`,
`+5.8`) are compatible with high run-to-run variance rather than a fixed,
stable-magnitude bias — but that's a variance reading, not an explanation
of cause.

### Per-side attribution (`totals.a` / `totals.b`)

| Run | Side | Agent | ms/half-move | nodes/half-move | nodes/s |
| --- | --- | --- | --- | --- | --- |
| `--threads 1` | A | tkp (`tk-engine` process) | 98.39 | 23,065.3 | 234,437 |
| `--threads 1` | B | az (in-process) | 97.08 | 21,925.5 | 225,859 |
| `--threads 2` | A | tkp (`tk-engine` process) | 98.03 | 27,515.9 | 280,694 |
| `--threads 2` | B | az (in-process) | 97.20 | 26,763.7 | 275,358 |

The two possible readings of the experiment's design, evaluated:

- **Asymmetric time allocation** (A spends more ms/half-move than B):
  **doesn't show up in a relevant way.** The difference is 1.3 ms (1.3%)
  at 1 thread and 0.8 ms (0.85%) at 2 threads; both sides hover around the
  ~100 ms of `movetime` granted, as expected, with no systematic deviation
  that could explain 37-62 Elo.
- **In-process path performance** (same time, A gets more nodes/s): **it
  does show up, in both runs**, though of modest magnitude: A gets 3.8%
  more nodes/s than B at 1 thread and 1.9% more at 2 threads
  (nodes/half-move: +5.2% and +2.8% respectively). It's the pattern
  observed consistently, but its magnitude (2-5% more throughput) is
  small against the size of the Elo effect it's meant to explain (37-62
  points) — not enough on its own as a complete explanation.

Neither reading alone accounts for the full size of the historical
effect; the one that does show up consistently in both runs is the
second (nodes/s throughput), not the first (clock allocation). No further
interpretation beyond this: the root cause is left for the coordinator to
decide with these numbers.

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

