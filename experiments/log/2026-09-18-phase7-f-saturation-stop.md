# Phase 7 — F: the saturation stop, measured under clock (2026-09-18)

After the phase closed. It comes from an observation Gonza made while
playing: near the end of the game, with the position already decided,
the engine kept spending its full 10 s per move. Analysis of the game
against TogyzQumalaq Pro confirmed it with a number: the search value was
saturated (|value| ≥ 161 out of 162) from ply 63, **44%** of the game.

The right time control isn't `movetime=`: stopping early can't yield Elo
under per-move time by construction (same move, less spent). Savings only
turn into strength **under a clock**. Measured with `--tc clock=10000+100`,
not stage 2's control.

`az:net=…/az-p7-gen6.onnx,early_stop_rounds=3` against the same network
without the option, screening SPRT, seed `1048576*34`.

| Pairs played | Verdict | LLR | Elo | 95% CI | pairs/min |
| --- | --- | --- | --- | --- | --- |
| 122 (of 600) | **H0** | -3.12 | -11.4 | [-34.4, +11.5] | 10.5 |

Pentanomial `[10, 2, 102, 2, 6]`, zero faults across the 244 games.

**Verdict: the stop stays off, now a measured decision.** The hypothesis
(extra time on decided positions costs strength) is falsified: recovering
it doesn't turn into Elo, point estimate leans against it (consistent
with *sequential halving*'s doc-commented risk of flipping a round's
winner). Doesn't mean the time savings are useless for a human analyzing
on the board — the option still exists, cost bounded at [-34.4, +11.5]
Elo under this clock.

Screening figure, `--sprt` active: doesn't enter the Elo ladder (C8).

File: `experiments/results/2026-09-18_fase7-F-earlystop-clock.json`.

```sh
./target/release/tk-arena-cli match   --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx,early_stop_rounds=3"   --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx"   --ruleset kazakh --pairs 600 --seed 35651584 --opening-plies 8   --tc clock=10000+100 --threads 12 --sprt --elo0 0 --elo1 20   --alpha 0.05 --beta 0.05 --sprt-min-pairs 100   --event fase7-F-parada-heuristica --out 2026-09-18_fase7-F-earlystop-clock
```

