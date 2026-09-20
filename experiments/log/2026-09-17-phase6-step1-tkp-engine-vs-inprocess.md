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

At 12 threads, the arena runs up to 12 games at once: up to 12 `tk-engine`
processes (each with its own ONNX session) plus 12 in-process instances of
the `az` agent (each also with its own ONNX session), i.e. up to 24
inference sessions competing for 16 logical cores, and that led to 36.2%
of side A's games dying from `timeout` (the wait margin for a `go` is
`movetime + 5 s` of grace, i.e. 5.1 s — a single move exceeding that is a
symptom of real saturation, not of a tight time control). Dropping to 4
threads reduced the saturation but didn't eliminate it (4.25% faults).
Also, while the 2-thread measurement was running, another process
(`tk-tbgen` regenerating tablebases, plus another arena measurement from a
different session) was competing for the same machine — checked with
`tasklist` midway through that run and `tk-tbgen.exe` was still alive —
so even that 2-thread run didn't start from a free machine; only after
confirming with `tasklist` that no `tk-*` process remained was the
150-pair run launched that is registered as the good one. No fourth
measurement was launched: midway through an extra check, the machine was
needed again for other queued SPRTs, and that fourth run was aborted
(`taskkill`) at 3 of 150 pairs without ever writing an output file.

### Which move the time faults fall on

The three runs' `.tkn` files carry `[Termination "timeout"]` per game; the
move number at which each side fails can be read directly from the game's
last line (incomplete move = the side that didn't respond). Combining the
three runs, 236 of the 240 total time faults fall on side A (the TKP
process); the other 4 (the only ones on side B) all happened in the most
contaminated run, the 12-thread one.

Distribution of side A's 236 faults by move number:

| Move | 1-2 | 3-4 | 5-8 | 9-16 | 17-32 | 33-64 | 65+ |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Faults | **0** | 38 (16.1%) | 106 (44.9%) | 21 (8.9%) | 27 (11.4%) | 30 (12.7%) | 14 (5.9%) |

Median: move 7. Mean: move 17.8. Minimum observed: move 3 (no fault at
move 1 or 2, across all three runs combined). In the good run (2 threads)
the only two faults fall at moves 41 and 51, well into the game.

**The inference-session warm-up hypothesis (that the first call to the
network, right after `setoption NetFile`, is the slow one) doesn't hold up
against this data.** If the cause were the first inference's warm-up,
faults would be expected to concentrate at move 1 (or at most 1-2);
instead there is **no** fault there, the minimum is move 3, and in the
cleanest run the two faults happen well into the game (41 and 51). There
is a mild concentration at moves 5-8 (44.9% of the total) that probably
reflects Toguz Korgool's opening having a full board (more legal moves,
more expensive search per position) rather than a process-startup effect;
but the long tail out to move 103 is the mark of occasional CPU
saturation, which can happen at any point in the game, not a fixed cost
of the first call. Conclusion: the cause of the faults is CPU contention,
not session warm-up — there is no "warm up the network on load" fix that
this supports.

### The sign anomaly

The criterion Phase 6 Step 1 wanted to rule out — that the TKP protocol
penalizes playing strength — **is ruled out**: the protocol engine doesn't
play weaker than the same in-process agent. But "there's no difference"
can't be written either: there is one, and the good run's interval
(`+62.0` [`+33.3`, `+91.6`]) excludes zero by a wide margin. The protocol
engine measures **stronger**, with the same network and the same clock
control, and the protocol can't explain that — the protocol can only cost
time, never give it away. This is left recorded as a **bounded anomaly,
without a confirmed code explanation**, with a working hypothesis, not as
if it were a clean successful result.

The very pattern of the three runs argues against time faults being the
cause of the sign: going from 12 to 4 to 2 threads, side A's faults drop
(217 → 17 → 2) and A's Elo **rises** monotonically (-117.8 → +28.7 →
+62.0). If faults were the whole explanation, removing faults should pull
the score back toward a tie, not push it further from zero in A's
direction. Also, the fault data itself measures the "real cost per move"
in its most extreme form (a move that blows past the 5.1 s wait margin):
of the 240 time faults across the three runs, 236 (98.3%) are on side A.
That figure, the only per-side breakdown that survives in the saved files
(`GameRecord::elapsed`/`GameRecord::nodes` are a per-game total, not split
by color, and not even that per-game total reaches the `.tkn`/`.json`,
only the whole match's aggregate), says that when the system is under
pressure, side A is the one that pays the catastrophic cost almost every
time — the opposite of what would explain A playing stronger.

Checked in the code, without instrumenting anything new: `build_agent` is
invoked from scratch **on every game for both sides**
(`crates/tk-arena/src/tournament.rs::play_or_forfeit`), so there's no
"one side's session already warm, the other cold" asymmetry — both load
the network from scratch on every game. `PolicyValueNet::load`
(`crates/tk-net/src/lib.rs`) builds the ORT session with
`Session::builder()` without explicitly setting `intra_op`/`inter_op` on
either side, so the inference thread pool's size is left to ONNX
Runtime's default in each process. What is structurally different: side
B's session lives **inside the same process** as the arena itself
(`tk-arena-cli.exe`), which at `--threads N` keeps up to N simultaneous
games — and therefore up to N ORT sessions of the `az` agent — sharing
that single process, while each of side A's games has its **own isolated
process** (`tk-engine.exe`), with its own ORT environment. This CPU-sharing
asymmetry (arena threads shared by B, its own process for A) is
consistent with the coordinator's hypothesis and with the effect not being
explained by the protocol, but it **can't be measured directly** with
what's on disk: neither the `.tkn` nor the `.json` records time or nodes
per color, only the whole match's aggregate and the combined per-game
total. The only per-side signal that does exist (the near-total split of
time faults toward A) measures A's **tail risk**, not the average cost
per move in the normal case, and that tail risk works against A, not in
its favor — so, with the data available, the asymmetric-CPU-sharing
hypothesis is **neither confirmed nor ruled out**: it's consistent with
the code's structure and with the effect's direction, but the
instrumented data (time/nodes per color, not per game) needed to prove it
is missing, and generating it requires a new measurement that wasn't
launched this session because the machine was needed for other queues.

### Reading

**Phase 6 Step 1's criterion**: the TKP protocol doesn't penalize playing
strength against the same in-process agent — ruled out, with the clean
measurement (2 threads, 150 pairs, machine confirmed free) as evidence:
**+62.0 Elo [+33.3, +91.6]** favoring the protocol engine, 2 faults out of
300 games (0.67%), zero `illegal-move`/`crash`. But the result isn't
"there's no difference": there is a difference with an interval far from
zero, favoring the side that in theory could only lose time to the
protocol, and that direction is left unexplained — it's recorded as a
bounded anomaly with an asymmetric-CPU-sharing hypothesis that is neither
confirmed nor ruled out with the current data, not as a clean, closed
result.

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

