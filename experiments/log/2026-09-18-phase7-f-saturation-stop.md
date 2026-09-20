# Phase 7 — F: the saturation stop, measured under clock (2026-09-18)

After the phase closed. It comes from an observation Gonza made while
playing: near the end of the game, with the position already decided,
the engine kept spending its full 10 s per move. Analysis of the game
against TogyzQumalaq Pro confirmed it with a number: the search value was
saturated (|value| ≥ 161 out of 162) from ply 63, **44%** of the game.

**The right time control for this isn't `movetime=`.** Under per-move
time, stopping early can't yield Elo by construction: less than the
allotment is spent and the same move is played. The savings can only
turn into strength **under a clock**, where time not spent on a decided
position is left for the others. That's why this cell is measured with
`--tc clock=10000+100` and not stage 2's control.

`az:net=…/az-p7-gen6.onnx,early_stop_rounds=3` against the same network
without the option, screening SPRT, seed `1048576*34`.

| Pairs played | Verdict | LLR | Elo | 95% CI | pairs/min |
| --- | --- | --- | --- | --- | --- |
| 122 (of 600) | **H0** | -3.12 | -11.4 | [-34.4, +11.5] | 10.5 |

Pentanomial `[10, 2, 102, 2, 6]`, zero faults across the 244 games.

**Verdict: the stop stays off, and now that's a measured decision, not a
precaution.** The hypothesis being tested — that the extra time spent on
decided positions was costing the engine strength — is falsified under
this control: recovering it doesn't turn into Elo, and the point estimate
leans against it, consistent with the risk its own doc comment declares
(*sequential halving* can flip the winner in a round the heuristic no
longer gets to run).

What the result does **not** say: that the time savings are useless. The
engine does return sooner, and for a person analyzing on the board that's
better even if they're worth the same in Elo. The option still exists for
that use, with its cost already bounded at [-34.4, +11.5] Elo under this
clock.

Screening figure, with `--sprt` active: doesn't enter the project's Elo
ladder (criterion C8).

File: `experiments/results/2026-09-18_fase7-F-earlystop-clock.json`.

```sh
./target/release/tk-arena-cli match   --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx,early_stop_rounds=3"   --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx"   --ruleset kazakh --pairs 600 --seed 35651584 --opening-plies 8   --tc clock=10000+100 --threads 12 --sprt --elo0 0 --elo1 20   --alpha 0.05 --beta 0.05 --sprt-min-pairs 100   --event fase7-F-parada-heuristica --out 2026-09-18_fase7-F-earlystop-clock
```

