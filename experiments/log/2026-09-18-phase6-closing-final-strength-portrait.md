# Phase 6 — Closing: final strength portrait, full champion (network + tablebases + book), 2026-09-18

Windows 11, 16 logical threads, `--release`, commit `768100f` (the working
tree advanced four more commits while this experiment ran — `67cf264`,
`bins/tk-play`, `bins/tk-tools/src/book.rs`/`main.rs`, docs — none of
which touches `crates/`, `bins/tk-arena-cli` or `bins/tk-engine`, verified
with `git diff --stat 768100f..67cf264 -- crates/ bins/tk-arena-cli
bins/tk-engine` producing no output, so the binaries used here don't
change). **kazakh** ruleset. Machine checked before launching: no `tk-*`
processes other than `tk-play.exe` and a child `tk-engine.exe` with 1.4 s
of accumulated CPU (idle UI session, doesn't interfere).

**What's measured, all together for the first time**: the project's
champion agent after Phase 6 — Gumbel AlphaZero network (`az-gen7`) +
tablebase probe for the real game (`experiments/tablebases/kazakh`,
layers `s = 0..7`) + opening book (`kazakh-az-gen7-book-fixed.tkb`) —
against the project's full panel and against the external anchor. Until
now each piece had been measured separately against its own control
(Phase 3 §Step 4 for the probe on `ab`, Phase 6 §Step 3e for the probe on
`az` alone, Phase 6 §Step 1/Step 4 for the book alone).

**Design decision — openings, taken and declared before the data**:
`--opening-plies 0` was used (always starting from the real starting
position), not balanced openings. Reason: the book only activates exactly
at the starting position, so random openings of several half-moves would
leave it never triggered even once and this experiment would stop
measuring what it claims to measure. The risk this brings — repeated
deterministic games within the same pairing if all agents were
deterministic — doesn't apply here: `az` derives its Gumbel exploration
seed from the pair (`AgentSpec::build`, `effective_seed = mix(spec_seed ^
seed)`, `crates/tk-agents/src/spec.rs:411`) and the arena gives each pair
and each seat its own independent seed (`pair_seed = mix(cfg.seed ^
index)`, `crates/tk-arena/src/tournament.rs:261`, with
`seed_w0`/`seed_b0`/`seed_w1`/`seed_b1` derived separately), not a reused
one — the same mechanism this phase's Steps 1 and 4 already used to
measure the book alone. Confirmed in practice: this closing's 2800 games
aren't 14 repeated openings, they have different lengths and outcomes in
the `.tkn`. Declared consequence of this choice: the comparison isolates
what **tablebase + book together** add over the bare network, not what a
never-triggered book would add — which is exactly this measurement's
question ("all together", the task requests), not Phase 5's closing
balanced-opening gauntlet's question.

**Pairs**: 200 per rival (the SPRT minimum, `--sprt-min-pairs` by
default), cap 300. The project's current methodology rule holds: 24 pairs
distinguish nothing below ~100 Elo; with 200 the tightest interval in this
table (`ab-classic`, [+47.2, +115.2]) already excludes zero with margin
and resolves a difference well under 100 Elo — the power aimed for.

### Gauntlet against the panel

`az:net=experiments/nets/kazakh/az-gen7.onnx,tb=experiments/tablebases/kazakh,book=data/books/kazakh-az-gen7-book-fixed.tkb`
(challenger) vs panel, `--tc movetime=100`, `--threads 10`, `--seed 900`,
`--sprt --elo0 0 --elo1 20 --alpha 0.05 --beta 0.05`.

| Rival | Pairs | Record | Score | Elo | 95% CI | LLR | Verdict | Faults (`timeout`/`illegal-move`/`crash`, champion / rival) | Time | Nodes |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `az:net=…/az-gen7.onnx` (bare champion) | 200 | +346 =14 -40 | 0.882 | **+350.3** | [+307.6, +402.8] | 52.17 | H1 | 0/0/0 — 0/0/0 | 602.4 s | 1,184,126,857 |
| `ab-nnue:nnue=…/nnue-v3.safetensors` | 200 | +254 =32 -114 | 0.675 | **+127.0** | [+97.3, +158.6] | 11.92 | H1 | 0/0/0 — 0/0/0 | 639.1 s | 555,736,875 |
| `ab-classic` | 200 | +234 =23 -143 | 0.614 | **+80.4** | [+47.2, +115.2] | 5.14 | H1 | 0/0/0 — 0/0/0 | 653.5 s | 17,839,727,084 |
| `uct` | 200 | +362 =20 -18 | 0.930 | **+449.4** | [+395.1, +523.9] | 84.67 | H1 | 0/0/0 — 0/0/0 | 648.2 s | 2,787,428,444 |
| `greedy-eval` | 200 | +399 =1 -0 | 0.999 | **+1159.3** | [+970.1, +inf] | 8696.13 | H1 | 0/0/0 — 0/0/0 | 178.4 s | 644,383,464 |
| `greedy-capture` | 200 | +400 =0 -0 | 1.000 | **+1961.2**¹ | [+1343.8, +inf] | 297860.41 | H1 | 0/0/0 — 0/0/0 | 293.0 s | 1,070,870,482 |
| `random` | 200 | +400 =0 -0 | 1.000 | **+1961.2**¹ | [+1343.8, +inf] | 297860.41 | H1 | 0/0/0 — 0/0/0 | 240.6 s | 692,562,740 |

¹ Perfect sweep (0 losses, 0 draws): the estimator saturates the same way
as in earlier project measurements with this same pattern (see Phase 5
§Step 7 and §"Duel").

**Zero faults of any kind across the gauntlet's 2800 games** —
`illegal-move`/`timeout`/`crash` = 0 on both sides, across all seven
pairings. In particular, **`uct` never ran out of clock** at
`movetime=100` (the known Phase 5 defect only showed up at `movetime=1000`
in that measurement; its real cause wasn't `CHECK_EVERY`'s cadence, but
the tree's heap deallocation inside the timed call — ruled out by
`criterion`, see ADR 0017 addendum "D6 measured"). Gauntlet time: 3255.3 s
(~54.3 min).

### External anchor: third-party AlphaZero engine (TKP bridge)

Same champion vs `alpha_zero_toguz_Qumalaq` (`training_steps_4800.ckpt`,
`Rules=kazakh`), `--tc movetime=100`, `--threads 2` (Python, one process
per game, contention with more threads already documented in Phase 2 and
in Phase 5's duel), `--seed 950`, `--pairs 30`.

| Rival | Pairs | Record | Score | Elo | 95% CI | Faults (champion / rival) | Time |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `alpha_zero_toguz_Qumalaq` (external anchor) | 30 | +59 =0 -1 | 0.983 | **+707.5**¹ | [+515.3, +inf] | 1 `timeout` / 0/0/0 — 0/0/0 | 374.3 s |

¹ Same estimator saturation case as above (only 1 loss out of 60 games).

**One fault, doesn't invalidate**: the champion lost one game to
`timeout` on its own side (0 `illegal-move`, 0 `crash`, on both sides).
At `movetime=100` the budget is tight and the champion loads the book and
the tablebase probe on top of the network — more work per move than
Phase 5's bare network, which at this same control and with this same
bridge had no faults in 16 games. The experiment isn't repeated over this
(the project's criterion is that only `crash`/`illegal-move` invalidate),
but it's noted as the only defect observed across this closing's 2860
games.

### Reading

- **The full champion beats the project's seven agents and the external
  anchor, without exception**, and in all seven pairings the SPRT decides
  H1 against `elo1 = 20` at the 200-pair minimum — none is left "no
  decision".
- **The effect of tablebase + book together over the bare network is
  large and clear**: +350.3 Elo [+307.6, +402.8], with `--opening-plies 0`
  (book genuinely triggered). The central point matches, within the noise
  margin of a different sample, the +372.2 Elo this phase's Step 1
  measured for the book *alone* — consistent with the tablebase probe,
  measured alone in this same phase's Step 3e, not reaching a
  statistically significant improvement on its own (+6.5 to +16.5 Elo,
  intervals that almost touch zero). **This measurement doesn't separate
  how much each piece contributes on its own** — that wasn't its design,
  it measures the combination — but it's consistent with the book doing
  almost all the work and the probe adding, at most, a small margin on
  top.
- **The panel's internal order holds and narrows against the strong
  rivals**: +127.0 Elo over `ab-nnue`, +80.4 over `ab-classic`, both with
  intervals that exclude zero with a comfortable margin despite being the
  panel's closest. `uct` (+449.4) and the rest of the ladder
  (`greedy-eval`, `greedy-capture`, `random`) confirm the strength ladder
  is still connected end to end, no surprises.
- **What this sample can't claim**: it doesn't separate the tablebase
  probe's contribution from the book's within the +350.3 Elo effect (see
  above); it also says nothing about other clock controls (everything was
  measured at `movetime=100`, the chosen "reasonable clock control",
  without sweeping the full curve the way Phase 5 did).

Files:
`experiments/results/2026-09-18_fase6-cierre-gauntlet-campeon-vs-panel.json`,
`experiments/results/2026-09-18_fase6-cierre-ancla-externa.json`.

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli -p tk-engine -p tk-tools

./target/release/tk-arena-cli gauntlet \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,tb=experiments/tablebases/kazakh,book=data/books/kazakh-az-gen7-book-fixed.tkb" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --agent ab-classic \
  --agent uct \
  --agent greedy-eval \
  --agent greedy-capture \
  --agent random \
  --ruleset kazakh --pairs 300 --seed 900 --opening-plies 0 --tc movetime=100 --threads 10 \
  --sprt --elo0 0 --elo1 20 --alpha 0.05 --beta 0.05 \
  --out 2026-09-18_fase6-cierre-gauntlet-campeon-vs-panel

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,tb=experiments/tablebases/kazakh,book=data/books/kazakh-az-gen7-book-fixed.tkb" \
  --agent "tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=30000" \
  --ruleset kazakh --pairs 30 --seed 950 --opening-plies 0 --tc movetime=100 --threads 2 \
  --out 2026-09-18_fase6-cierre-ancla-externa
```

