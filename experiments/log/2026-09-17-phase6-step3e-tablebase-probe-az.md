# Phase 6 — Step 3e: tablebase probe in `az`, 2026-09-17

Windows 11, `--release`, commit `25eb52b`, **kazakh** ruleset (tablebases
from `experiments/tablebases/kazakh/`, layers `s = 0..7`, verified in the
earlier step). `--threads 4`, machine confirmed free before each launch.

- A: `az:net=experiments/nets/kazakh/az-gen7.onnx,tb=experiments/tablebases/kazakh`
- B: `az:net=experiments/nets/kazakh/az-gen7.onnx`

Probe activates at **7 stones in play or fewer**. Phase 3's `nodes=20000`
budget (for `ab`'s probe) is impractical for `az` (each MCTS node is a
network eval; a 15-pair test at `nodes=20000` hadn't finished after 5 min
and was aborted). Speed probe: `nodes=1000` → 1.18 s/game, `nodes=5000` →
6.6 s/game (~1.3 ms/node, linear) — **`nodes=1000`** chosen, a limitation
on direct comparability with Phase 3, documented not hidden. Expected
effect size small (task warning), so each regime capped at **400 pairs**
instead of the default 2000.

| Regime | Spec A vs B | Pairs | Record | Score (A) | Elo (A) | 95% CI | LLR | Verdict | Faults | Time | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `nodes=1000` (fixed nodes) | `az:…,tb=…/kazakh` vs `az:net=…` | 400 | +395 =48 -357 | 0.524 | +16.5 | [-0.7, +33.9] | 0.90 | **no decision** (`continue`) | 0/0/0 | 880.4 s | `experiments/results/2026-09-17_fase6-paso3e-az-tb-vs-az-noctrl-nodes1000.json` |
| `movetime=100` (real clock) | `az:…,tb=…/kazakh` vs `az:net=…` | 400 | +390 =35 -375 | 0.509 | +6.5 | [-8.9, +22.0] | 0.32 | **no decision** (`continue`) | 0/0/0 | 2892.1 s | `experiments/results/2026-09-17_fase6-paso3e-az-tb-vs-az-noctrl-movetime100.json` |

Zero `illegal-move`/`timeout`/`crash` across the 1600 games of the two
regimes — the experiment isn't invalidated by faults. Total time (sanity
check + two regimes): ~561.1 s + 880.4 s + 2892.1 s ≈ **4333.6 s
(~72.2 min)**.

SPRT doesn't decide in either regime within the 400-pair cap, the result
the task warned was possible. Fixed-node CI (+16.5 [-0.7, +33.9]) barely
brushes zero; real-clock CI (+6.5 [-8.9, +22.0]) crosses it comfortably.
Neither regime shows the probe hurting — both point to a small, not
statistically significant, positive effect. Under the clock regime (disk
read cost included) the central point sits closer to zero than at fixed
nodes, consistent with reading the layers subtracting time from search.

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,tb=experiments/tablebases/kazakh" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --tc nodes=1000 --pairs 400 --seed 30 --threads 4 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso3e-az-tb-vs-az-noctrl-nodes1000

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,tb=experiments/tablebases/kazakh" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --tc movetime=100 --pairs 400 --seed 31 --threads 4 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso3e-az-tb-vs-az-noctrl-movetime100
```

