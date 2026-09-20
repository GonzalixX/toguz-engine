# Phase 6 — Step 3e: tablebase probe in `az`, 2026-09-17

Windows 11, `--release`, commit `25eb52b`, **kazakh** ruleset (tablebases
from `experiments/tablebases/kazakh/`, layers `s = 0..7`, verified in the
earlier step). `--threads 4`, machine confirmed free before each launch.

- A: `az:net=experiments/nets/kazakh/az-gen7.onnx,tb=experiments/tablebases/kazakh`
- B: `az:net=experiments/nets/kazakh/az-gen7.onnx`

**Design notice, stated before the data**: the probe only activates with
**7 stones in play or fewer** (the endgame). Phase 3's node budget for
this same probe on `ab` (`nodes=20000`) proved impractical for `az`: each
Gumbel/MCTS search "node" implies a network evaluation (not a simple move
generation as in alpha-beta), so `nodes=20000` took minutes per game (a
15-pair test at `nodes=20000` hadn't finished after 5 min and was
aborted). With a speed probe (`nodes=1000` → 1.18 s/game, `nodes=5000` →
6.6 s/game, linear scaling, ~1.3 ms/node), **`nodes=1000`** was chosen for
this measurement's "fixed nodes" regime: a budget many times smaller than
Phase 3's in absolute terms, but the only viable order of magnitude for
`az` within a reasonable session time. This is documented as a limitation
on direct comparability with Phase 3's figure, not hidden.

Since the expected effect size is small (an explicit warning from the
task), each regime was capped at **400 pairs** instead of chasing the
SPRT decision at the default 2000 pairs.

| Regime | Spec A vs B | Pairs | Record | Score (A) | Elo (A) | 95% CI | LLR | Verdict | Faults | Time | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `nodes=1000` (fixed nodes) | `az:…,tb=…/kazakh` vs `az:net=…` | 400 | +395 =48 -357 | 0.524 | +16.5 | [-0.7, +33.9] | 0.90 | **no decision** (`continue`) | 0/0/0 | 880.4 s | `experiments/results/2026-09-17_fase6-paso3e-az-tb-vs-az-noctrl-nodes1000.json` |
| `movetime=100` (real clock) | `az:…,tb=…/kazakh` vs `az:net=…` | 400 | +390 =35 -375 | 0.509 | +6.5 | [-8.9, +22.0] | 0.32 | **no decision** (`continue`) | 0/0/0 | 2892.1 s | `experiments/results/2026-09-17_fase6-paso3e-az-tb-vs-az-noctrl-movetime100.json` |

Zero `illegal-move`/`timeout`/`crash` across the 1600 games of the two
regimes — the experiment isn't invalidated by faults. Total time (sanity
check + two regimes): ~561.1 s + 880.4 s + 2892.1 s ≈ **4333.6 s
(~72.2 min)**.

**Reading**: the effect is small and the SPRT doesn't decide in either
regime within the 400-pair cap — exactly the result the task warned was
possible and asked to record all the same, without chasing it with more
pairs. The fixed-node confidence interval (+16.5 [-0.7, +33.9]) barely
brushes zero on the lower side; the real-clock one (+6.5 [-8.9, +22.0])
crosses it with room to spare. Neither regime shows evidence that the
probe hurts — both point to a small positive effect, not significant with
this sample — but there's no firm statistical evidence of improvement at
this house's `elo1=5` level either. With the cost of reading the layers
already included (clock regime), the central point sits even closer to
zero than at fixed nodes, consistent with the intuition that reading disk
costs time that, under a fixed-clock regime, is subtracted from the
search itself.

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

