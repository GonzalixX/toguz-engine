# First ladder (Phase 1, 2026-09-13)

Windows 11, 16 logical threads, `--release`, kazakh ruleset, random openings
of 4 half-moves, `tc=depth=1`.

| Agent | Version / spec | Config (pairs, seed) | Relative Elo | 95% CI | Against | File |
| --- | --- | --- | --- | --- | --- | --- |
| `random` | `random:seed=…` | — | 0 (reference) | — | — | — |
| `greedy-capture` | `greedy-capture:seed=…` | 2000 pairs, seed 1 | **+647.4** | [+615.7, +685.8] | `random` | `experiments/results/fase1-greedy-capture-vs-random.json` |
| `greedy-capture` | `greedy-capture:seed=…` | 1000 pairs, seed 1 | +692.3 | [+644.0, +758.4] | `random` (round-robin) | `experiments/results/fase1-round-robin.json` |
| `greedy-eval` | `greedy-eval:seed=…` (default weights `kazan=100,row=10,tuzdik=300`) | 1000 pairs, seed 1 | +520.9 | [+489.0, +559.0] | `random` (round-robin) | `experiments/results/fase1-round-robin.json` |
| `greedy-eval` | same | 1000 pairs, seed 1 | -18.8 | [-31.0, -6.6] | `greedy-capture` (round-robin) | `experiments/results/fase1-round-robin.json` |

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match --agent greedy-capture --agent random \
  --pairs 2000 --seed 1 --out fase1-greedy-capture-vs-random

./target/release/tk-arena-cli match --agent greedy-capture --agent random \
  --pairs 2000 --seed 1 --sprt --out fase1-sprt-greedy-capture-vs-random

./target/release/tk-arena-cli round-robin \
  --agent random --agent greedy-capture --agent greedy-eval \
  --pairs 1000 --seed 1 --out fase1-round-robin
```

Brief acceptance criterion 1 (Phase 1) met: `greedy-capture` beats `random`
with statistically significant Elo, a narrow CI, and no crossing of zero.

### SPRT (`elo0=0, elo1=5, α=β=0.05`)

`fase1-sprt-greedy-capture-vs-random.json`: decides H1 after only 2 pairs
(LLR 7.63, upper bound 2.94). Correct for an Elo difference this large
(+647), but **not representative of how the SPRT behaves for the small
differences that will matter in Phase 2**: with a fully one-sided pentanomial
(all the weight on "greedy-capture wins"), the 10⁻³ regularization from
ADR 0010 leaves a tiny variance and the LLR crosses the bound almost
immediately. **Resolved** in commit `ea450f7`: the SPRT no longer decides
before `--sprt-min-pairs` (200 by default), precisely to avoid closing a
pairing on too small a sample if the real difference were only a few Elo
(ADR 0010, addendum; see also Criterion 5, Step 9b SPSA).

