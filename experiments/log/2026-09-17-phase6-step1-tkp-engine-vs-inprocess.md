# Phase 6 — Step 1: TKP engine vs in-process agent, same network, 2026-09-17

Windows 11, 16 logical threads, `--release`, commit `092efa4`. **kazakh**
ruleset, random openings of 4 half-moves (default), control
**movetime=100**, base seed `1`. Both sides use **the same network**
(`experiments/nets/kazakh/az-gen7.onnx`) and the same clock control; the
only difference is the channel: A speaks TKP with a new process per game
(`tk-engine` + `NetFile=`), B is the `az` agent running inside the arena's
own process.

- A: `tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh`
- B: `az:net=experiments/nets/kazakh/az-gen7.onnx`

**Three** measurements were made, not just one: the first two were
contaminated by CPU contention (documented below with the fault data
itself) and only the third, at `--threads 2` with the machine confirmed
free of any other `tk-*` process, counts as the strength measurement.

| Threads | Pairs | Games | Record | Score (A) | Elo (A) | 95% CI | `timeout` faults (A / B) | Total time | Status | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 12 | 300 | 600 | +196 =12 -392 | 0.337 | **-117.8** | [-145.8, -91.2] | 217 / 4 | 513.0 s | **contaminated** (36.2% of A's games lost on time) | `experiments/results/2026-09-17_fase6-paso1_tkp-vs-az-inproc.json` |
| 4 | 200 | 400 | +208 =17 -175 | 0.541 | **+28.7** | [+3.0, +54.8] | 17 / 0 | 1397.5 s | **contaminated** (4.25% of A's games lost on time) | `experiments/results/2026-09-17_fase6-paso1_tkp-vs-az-inproc-t4.json` |
| 2 | 150 | 300 | +168 =17 -115 | 0.588 | **+62.0** | [+33.3, +91.6] | 2 / 0 | 2154.9 s | **the good one** (0.67% faults, machine confirmed free) | `experiments/results/2026-09-17_fase6-paso1_tkp-vs-az-inproc-t2-clean.json` |

No `illegal-move` or `crash` in any of the three runs.

### Why the first two are contaminated

At 12 threads, up to 12 `tk-engine` processes plus 12 in-process `az`
instances (24 inference sessions) compete for 16 logical cores: 36.2% of
side A's games died from `timeout` (wait margin `movetime + 5 s` = 5.1 s).
4 threads reduced but didn't eliminate it (4.25%). The 2-thread run also
started contaminated (`tk-tbgen` and another arena run competing,
confirmed alive via `tasklist` mid-run); only after `tasklist` confirmed
no `tk-*` process remained was the 150-pair "good" run launched. A fourth
run was aborted (`taskkill`) at 3/150 pairs, machine needed elsewhere, no
output file.

### Which move the time faults fall on

236 of 240 total time faults (across the three runs) fall on side A
(TKP); the other 4 all happened in the 12-thread run.

| Move | 1-2 | 3-4 | 5-8 | 9-16 | 17-32 | 33-64 | 65+ |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Faults | **0** | 38 (16.1%) | 106 (44.9%) | 21 (8.9%) | 27 (11.4%) | 30 (12.7%) | 14 (5.9%) |

Median move 7, mean 17.8, minimum move 3 (none at move 1-2). In the good
run the only two faults fall at moves 41 and 51. This rules out the
inference-session warm-up hypothesis (first call after `setoption
NetFile` being slow: would concentrate faults at move 1-2, not move 3+
with a long tail to move 103+). Conclusion: CPU contention, not session
warm-up — no network-warm-up-on-load fix is supported by this data; the
5-8 bump is the full opening board (more legal moves, costlier search),
not process startup.

### The sign anomaly

Phase 6 Step 1's criterion (TKP protocol doesn't penalize strength vs the
same in-process agent) **is ruled out** as a concern — but "no
difference" is also wrong: the good run's interval (+62.0 [+33.3, +91.6])
excludes zero, favoring the protocol side, which can only cost time, never
give it away. Recorded as a **bounded anomaly without a confirmed code
explanation**.

Against faults being the cause: going 12→4→2 threads, A's faults drop
(217→17→2) while A's Elo **rises** monotonically (-117.8→+28.7→+62.0) —
removing faults should pull the score toward a tie, not away from it.
236/240 (98.3%) of time faults are on side A, the opposite of what would
explain A playing stronger.

Checked in code: `build_agent` runs from scratch **every game, both
sides** (`crates/tk-arena/src/tournament.rs::play_or_forfeit`, no warm/cold
asymmetry); `PolicyValueNet::load` (`crates/tk-net/src/lib.rs`) doesn't set
`intra_op`/`inter_op` explicitly on either side. Structural difference: B's
session lives **inside the arena process** (`tk-arena-cli.exe`, up to N
simultaneous ORT sessions sharing one process at `--threads N`), A's each
has its **own process** (`tk-engine.exe`) with its own ORT environment.
Consistent with the effect's direction but **not measurable directly**
(neither `.tkn` nor `.json` records time/nodes per color, only match
aggregate) — the asymmetric-CPU-sharing hypothesis is **neither confirmed
nor ruled out**; the needed per-color instrumentation wasn't generated
this session.

**Verdict**: Phase 6 Step 1's criterion (TKP protocol doesn't penalize
strength) is ruled out as a concern — clean measurement (2 threads, 150
pairs, machine confirmed free): **+62.0 Elo [+33.3, +91.6]** favoring the
protocol engine, 2/300 faults (0.67%), zero `illegal-move`/`crash`. Not a
clean "no difference" result either: the direction favoring the
protocol side is left as a bounded, unexplained anomaly (see above).

Reproduction commands (the good measurement; the two contaminated ones
only change `--threads` and the `--out` name, with no guarantee of a free
machine):

```sh
cargo build --release -p tk-engine -p tk-arena-cli

./target/release/tk-arena-cli match \
  --agent "tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 150 --seed 1 --tc movetime=100 --threads 2 \
  --out 2026-09-17_fase6-paso1_tkp-vs-az-inproc-t2-clean
```

