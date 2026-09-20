# Phase 6 — Closing: final strength portrait, full champion (network + tablebases + book), 2026-09-18

Windows 11, 16 logical threads, `--release`, commit `768100f` (tree
advanced four more commits mid-run — `67cf264`, docs/tk-play/tk-tools only,
verified `git diff --stat 768100f..67cf264 -- crates/ bins/tk-arena-cli
bins/tk-engine` empty, binaries unaffected). **kazakh** ruleset. Machine
confirmed free (only idle `tk-play.exe`/`tk-engine.exe`, 1.4 s CPU).

**Measured together for the first time**: the champion after Phase 6 —
`az-gen7` + tablebase probe (`experiments/tablebases/kazakh`, `s = 0..7`)
+ opening book (`kazakh-az-gen7-book-fixed.tkb`) — vs the full panel and
the external anchor. Previously each piece was measured separately
(Phase 3 §Step 4 probe on `ab`, Phase 6 §Step 3e probe on `az` alone,
Phase 6 §Step 1/Step 4 book alone).

**Design decision**: `--opening-plies 0`, not balanced openings, since the
book only activates at the starting position. Repeated-game risk doesn't
apply: `az`'s Gumbel seed derives per pair/seat independently
(`AgentSpec::build`, `crates/tk-agents/src/spec.rs:411`;
`crates/tk-arena/src/tournament.rs:261`) — confirmed in practice, the
2800 games have different lengths/outcomes. Consequence: isolates what
**tablebase + book together** add over the bare network, not a
never-triggered book.

**Pairs**: 200 per rival (SPRT minimum), cap 300 — resolves the tightest
interval here (`ab-classic`, [+47.2, +115.2]) well under 100 Elo.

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

Zero faults across the gauntlet's 2800 games, all seven pairings. `uct`
never ran out of clock at `movetime=100` (the Phase 5 defect only showed
at `movetime=1000`; real cause was the tree's heap deallocation inside
the timed call, not `CHECK_EVERY`'s cadence — ruled out by `criterion`,
ADR 0017 addendum "D6 measured"). Gauntlet time: 3255.3 s (~54.3 min).

### External anchor: third-party AlphaZero engine (TKP bridge)

Same champion vs `alpha_zero_toguz_Qumalaq` (`training_steps_4800.ckpt`,
`Rules=kazakh`), `--tc movetime=100`, `--threads 2` (Python, one process
per game, contention with more threads already documented in Phase 2 and
in Phase 5's duel), `--seed 950`, `--pairs 30`.

| Rival | Pairs | Record | Score | Elo | 95% CI | Faults (champion / rival) | Time |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `alpha_zero_toguz_Qumalaq` (external anchor) | 30 | +59 =0 -1 | 0.983 | **+707.5**¹ | [+515.3, +inf] | 1 `timeout` / 0/0/0 — 0/0/0 | 374.3 s |

¹ Same estimator saturation case as above (only 1 loss out of 60 games).

One fault, doesn't invalidate: champion lost 1 game to `timeout` on its
own side (0 `illegal-move`/`crash` both sides) — tight `movetime=100`
budget plus book+probe overhead vs Phase 5's bare network (no faults in
16 games at this control/bridge). Only defect across this closing's 2860
games.

### Reading

- The full champion beats all seven agents and the external anchor
  without exception, SPRT H1 at `elo1=20` in all seven at the 200-pair
  minimum.
- Tablebase + book together: +350.3 Elo [+307.6, +402.8] over the bare
  network, matching (within noise) the +372.2 Elo Step 1 measured for the
  book *alone*, consistent with the probe alone (Step 3e, +6.5 to +16.5,
  not significant) contributing little on top — this measurement doesn't
  separate the two contributions, it measures the combination.
- Panel order holds and narrows against strong rivals: +127.0 over
  `ab-nnue`, +80.4 over `ab-classic`, both CI off zero; `uct` (+449.4) and
  the rest confirm the ladder is connected end to end.
- Doesn't separate probe from book within +350.3 Elo, and says nothing
  about other clock controls (everything at `movetime=100`).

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

