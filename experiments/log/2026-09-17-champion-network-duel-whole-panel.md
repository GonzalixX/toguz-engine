# Champion network's duel against the whole panel, 2026-09-17

Full strength snapshot of `az:net=experiments/nets/kazakh/az-gen7.onnx`, the
network that closed Phase 5, against **all** the project's agents and against
the third-party external engine, at three clock controls. It doesn't decide
any acceptance criterion — the SPRT in the previous section does that — it's
the portrait of the complete ladder.

**Full official game, no reductions**: all thirteen pairings are played
under `Ruleset::kazakh()` (2x9 pits, 162 stones, tuzdik), not under the
reduced Bestemshi or Kozdatu variants. Windows 11, 16 logical threads,
`--release`, random openings of 4 half-moves, commit `089b91c`.
`--threads 10` in all internal pairings; `--threads 2` in the external
engine's, for the reason explained in its section. Total cost ≈ 83 min of
wall-clock time.

Pairs per pairing drop as the control rises because a game's cost grows
linearly with it (a game at 1000 ms is ~220 s of wall-clock time), so the
intervals widen toward the longer controls. They should be read with that
in mind.

### `movetime=100`, 24 pairs per rival (344 s)

| Rival | Record | Score | `az`'s Elo | 95% CI |
| --- | --- | --- | --- | --- |
| `random` | +48 =0 -0 | 1.000 | ~+1593¹ | unbounded |
| `greedy-eval` | +48 =0 -0 | 1.000 | ~+1593¹ | unbounded |
| `greedy-capture` | +47 =0 -1 | 0.979 | ~+668¹ | unbounded |
| `uct` | +34 =3 -11 | 0.740 | **+181.3** | [+104.5, +279.2] |
| `ab-nnue` | +27 =5 -16 | 0.615 | **+81.1** | [-0.6, +172.8] |
| `ab-classic` | +24 =7 -17 | 0.573 | **+51.0** | [-53.0, +165.4] |

### `movetime=500`, 16 pairs per rival (1064 s)

| Rival | Record | Score | `az`'s Elo | 95% CI |
| --- | --- | --- | --- | --- |
| `greedy-eval` | +30 =0 -2 | 0.937 | ~+470¹ | unbounded |
| `uct` | +30 =0 -2 | 0.937 | ~+470¹ | unbounded |
| `ab-classic` | +22 =3 -7 | 0.734 | **+176.7** | [+48.7, +380.0] |
| `ab-nnue` | +21 =3 -8 | 0.703 | **+149.7** | [+27.7, +324.7] |

### `movetime=1000`, 12 pairs per rival (1299 s)

| Rival | Record | Score | `az`'s Elo | 95% CI |
| --- | --- | --- | --- | --- |
| `ab-nnue` | +18 =2 -4 | 0.792 | **+231.8** | [+100.4, +486.0] |
| `ab-classic` | +16 =2 -6 | 0.708 | **+154.1** | [+25.5, +346.0] |
| `uct` | +22 =0 -2 | 0.916 | **voided**, see below | — |

¹ Elo derived from the simple logistic formula over the score. The
project's pentanomial estimator returns `elo: null` with `elo_infinite:
true` in these cases: with no **pair** lost the model's variance
degenerates and the interval is unbounded above. It's the same edge case
already seen in §"Criterion 5 — AlphaZero (external anchor)".

### External engine `alpha_zero_toguz_Qumalaq` (third-party anchor)

Same TKP bridge and same *checkpoint* (`training_steps_4800.ckpt`) that
Phase 2's criterion 5 used, in `Rules=kazakh` mode. 8 pairs per control.

| Control | Record | Score | `az`'s Elo | Faults | Time |
| --- | --- | --- | --- | --- | --- |
| `movetime=100` | +16 =0 -0 | 1.000 | unbounded | 0/0 | 103 s |
| `movetime=500` | +15 =0 -1 | 0.937 | unbounded | 0/0 | 553 s |
| `movetime=1000` | +15 =0 -1 | 0.937 | unbounded | 0/0 | 1042 s |

**`--threads 2` and not 10, on purpose.** The bridge is Python, it spawns a
process per game and brings its own MCTS with PyTorch. With 4 of its games
concurrent, Phase 2's criterion 5 measurement suffered 3 games adjudicated
by `timeout` on *our* side from CPU contention. Dropping to 2 threads costs
five times more wall-clock time and avoids the artifact: **zero faults on
all three controls**, on both sides.

The external engine takes **one game out of 16** from `az` at 500 and at
1000 ms, and none at 100 ms. For scale: in Phase 2, `ab` (classical search,
no NNUE) already beat it by +1039 Elo at 100 ms.

### Anomaly: `uct` runs out of clock at `movetime=1000`

The `az` vs `uct` pairing at 1000 ms recorded **19 `timeout` on `uct`'s
side** out of 24 games, which is why its row is voided above: that score
doesn't measure strength, it measures the rival losing on time. It isn't
machine contention — `ab-classic` and `ab-nnue` ran in the same *gauntlet*,
with the same 10 threads, with zero faults — nor does it happen at 100 or
500 ms.

Repeated with a wide grace margin (`--tc movetime=1000+3000`, 8 pairs,
`--threads 8`): **zero faults** and `az` wins **+15 =1 -0** (score 0.968).
So the overrun sits between the default 50 ms grace and 3 s, and the
strength conclusion not only holds but comes out clearer than the
contaminated version.

Candidate cause, flagged but not confirmed: `MctsSearcher::search` checks
the clock only **every 32 simulations** (`CHECK_EVERY`,
`crates/tk-search/src/mcts.rs:370` and `:467`), and the cost of those 32
grows with the tree's size, because each simulation walks a longer
selection path. At 1000 ms `UniformRollout`'s tree is large enough for a
block of 32 to exceed the 50 ms grace. Left noted as a defect of `uct` at
long controls, not fixed here.

### Reading

- **`az-gen7` beats the project's six agents and the external engine, on
  all three controls.** There is no pairing, at any control, where it
  loses.
- **Against the strong rivals the margin grows with the clock**: `ab-nnue`
  goes from +81.1 at 100 ms to +149.7 at 500 and +231.8 at 1000;
  `ab-classic`, from +51.0 to +176.7 and +154.1. This is the opposite
  direction from what the journal's round 9 feared, but with 12-24 pairs
  the intervals overlap plenty: it's a suggested trend, not a proven one.
- **The panel's internal order isn't settled by these samples.** At 100
  and at 1000 ms `az` scores more Elo against `ab-nnue` than against
  `ab-classic`, when `ab-nnue` is the stronger of the two by +194.3 Elo
  measured in Phase 4. With intervals of ±100 to ±190, those inversions
  are noise, not information.
- **The simple agents are no longer a useful reference**: `random` and
  `greedy-eval` lose all 48 games at 100 ms. They're only good for
  confirming the ladder is still connected end to end.

Files: `experiments/results/2026-09-17_duelo-gauntlet-{100,500,1000}ms.json`,
`2026-09-17_duelo-externo-{100,500,1000}ms.json` and
`2026-09-17_duelo-uct-1000ms-gracia.json`.

Reproduction commands:

```sh
./target/release/tk-arena-cli gauntlet \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent random --agent greedy-capture --agent greedy-eval \
  --agent uct --agent ab-classic \
  --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --ruleset kazakh --pairs 24 --seed 601 --tc movetime=100 --threads 10 \
  --out 2026-09-17_duelo-gauntlet-100ms

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=30000" \
  --ruleset kazakh --pairs 8 --seed 61100 --tc movetime=100 --threads 2 \
  --out 2026-09-17_duelo-externo-100ms
```

