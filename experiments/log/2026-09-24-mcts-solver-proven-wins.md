# MCTS-Solver: the tree proves wins and plays the shortest one, 2026-09-24

A player testing the champion reported that `az` sometimes waits instead
of winning: it avoids reaching 82 when it could, and plays on. Cause: a
win reached inside the MCTS tree was worth only its normalised stone
margin (`outcome_value`), so a line the evaluator or the visit count
rated higher could beat a move that ends the game. Commit `9f181b6`
gives every tree node an exact proof (MCTS-Solver, Winands, Björnsson &
Saito 2008) and makes the fastest proven win decide the move, margin
ignored (ADR 0016, addendum 2026-09-24). This file records the three
runs that checked it.

**None of this is an ADR 0019 decision measurement**: no SPRT
screening, no fixed-N decision at the protocol's size. Nothing here
enters the ladder. It checks behaviour (does the engine now take its
wins) and that nothing is lost at equal search.

## Setup

- Champion configuration without the book: `az` with
  `data/nets/kazakh/az-p7-gen6.onnx` and the `kazakh` tablebases
  (`s = 0..7`).
- **Old** = base commit `a9e3d74`, built in release from a clean
  `git archive`. **New** = `9f181b6`. Same machine, same data.
- **Missed immediate win**: a half-move where the side to move had a
  legal move ending the game in its favour and played something else.
  Counted by replaying every game of the `.tkn` with `tk-core` (scratch
  tool, not committed).

## 1. Self-play before and after, fixed nodes

Same command with each binary; at `nodes=` both are deterministic, so a
game is identical in both runs until the change first acts.

```sh
tk-arena-cli match --agent "az:net=<net>,tb=<tb>" --agent "az:net=<net>,tb=<tb>" \
  --pairs 100 --seed 1048576 --tc nodes=1000 --threads 6 --out selfplay-{old,new}
```

| | old | new |
| --- | ---: | ---: |
| Missed immediate wins | 679 (in 134 of 200 games) | **0** |
| Mean game length (plies) | 151.8 | **122.0** (−20%) |
| Draws (81–81) | 15 | 10 |

166 of 200 games differ; 5,960 plies saved in total. Ten results
changed, and in all ten the side whose move first differed, the one
that took a proven win, is the new winner: four were games the old
engine **lost** while holding a win (pair 6, game 2: Black had `97`,
capturing to 83, at move 46; the old engine played `89` and lost 78–84
after 225 plies), six were 81–81 draws turned into wins.

## 2. New against old, fixed nodes

Both as TKP engines, so the only difference is the binary.

```sh
tk-arena-cli match \
  --agent "tkp:cmd=<new tk-engine>,NetFile=<net>,TbPath=<tb>" \
  --agent "tkp:cmd=<old tk-engine>,NetFile=<net>,TbPath=<tb>" \
  --pairs 150 --seed 3145728 --tc nodes=2000 --threads 6 --out duel-nodes-new-vs-old
```

`+150 =4 −146`, score 0.507, Elo **+4.6 [−0.9, +10.2]**, pentanomial
`[0, 0, 147, 2, 1]`: **no pair where the new engine did worse**, three
where it did better. Missed immediate wins: new 0, old 648 (in 113
games). Time per half-move 24.23 ms new, 23.96 ms old: equal within
noise, the proof bookkeeping costs nothing measurable. No forfeits.

## 3. New against old, `movetime=100` — the instrument failed

Same agents as run 2, `--pairs 100 --seed 2097152 --tc movetime=100
--threads 6`: `+87 =8 −105`, Elo −31.4 [−72.7, +9.1], pentanomial
`[21, 5, 58, 3, 13]`. **46 of the 200 games were lost on time** (new
25, old 21), so this run measures the clock overhead of two external
TKP engines at 100 ms with six games in parallel, not play. Missed
immediate wins: new 0, old 256 (in 55 games).

The aggregate node counts of this run (new 13.9k per half-move, old
19.6k) are not comparable either: the old engine spends far more
half-moves in won positions full of terminal simulations, which cost
~70 ns instead of ~12 µs (`CLAUDE.md`, "Measuring").

**Finding**: two TKP engines at `movetime=100` with six parallel games
lose almost a quarter of their games on time. Not a usable instrument
for anything; a clock comparison of `az` against itself belongs
in-process, or at a longer control.
