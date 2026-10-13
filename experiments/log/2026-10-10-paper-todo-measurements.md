# 2026-10-10 / 2026-10-13: paper data cells, finished (interim collect)

Data record, no interpretation beyond what each cell supports. These are paper data, not ladder entries.
Cells still running are listed at the end. Conventions: Elo is first-named over second, 95 % pentanomial interval;
pentanomial order is 0, 0.5, 1, 1.5, 2 points per pair; W-D-L counts games. Seed is `1048576*K`. Every cell: 0
forfeits (illegal move, timeout, crash) on both sides. Fixed-node cells (decision-grade: fixed N, no `--sprt`)
shared the machine; clock cells ran with the machine alone. Result files:
`experiments/results/2026-10-1[03]-paper-*.json`.

Drivers (versioned): `experiments/batch/runs/paper-todo/fixed.sh` (cells 3, 4a, 4b, 5a, 5b), `experiments/batch/runs/paper-curves/chain.sh`
(cells 1 and 2, part 2 of the chain; log `chain.log`). Cells 4c and 4d have no script (see section 4). Binary `target/v1` is the build of tag `v1.0`
unless stated.

| # | Cell | K | Binary | Pairs | Control | Machine |
| --- | --- | ---: | --- | ---: | --- | --- |
| 1 | `fb36-res3` over `fb311c-gen20`, 300 ms | 7101 | `target/v1` | 100 | `movetime=300`, tablebases both, `--threads 8` | alone |
| 2 | same, 3 s | 7102 | `target/v1` | 100 | `movetime=3000`, same | alone |
| 3 | terminal `result` over `margin`, `fb311c-gen20` | 7200 | commit `bf1117f` (`target/oldterm`) | 600 | `nodes=1000`, no tablebases, `--threads 16` | shared |
| 4a | second suite: `fb38-new407` over `fb38-control237` | 7201 | `target/v1` | 600 | `nodes=1000`, no tablebases, `--threads 16` | shared |
| 4b | second suite: `fb311c-gen20` over `fb311c-gen10` | 7202 | `target/v1` | 600 | same | shared |
| 4c | disjoint 398: `fb38-new407` over `fb38-control237` | 7240 | `target/v1` | 398 | same | shared |
| 4d | disjoint 398: `fb311c-gen20` over `fb311c-gen10` | 7241 | `target/v1` | 398 | same | shared |
| 5a | self-play after `65` | 7203 | `target/v1` | 200 | `nodes=8000`, tablebases, `--threads 16` | shared |
| 5b | self-play after `76` | 7204 | `target/v1` | 200 | same | shared |

## 1 and 2. `fb36-res3` against the champion under a clock

`tk-arena-cli match --agent az:net=data/nets/kazakh/fb36-res3.safetensors,tb=data/tablebases/kazakh --agent
az:net=data/nets/kazakh/fb311c-gen20.safetensors,tb=data/tablebases/kazakh --ruleset kazakh --pairs 100 --seed
$((1048576*(7100+j))) --openings data/openings/kazakh-balanced-600.txt --tc movetime={300,3000} --threads 8` (`j` = 1, 2),
from `chain.sh`.

| Control | Pentanomial | W-D-L (score) | Elo [95 % CI] | Wall time |
| --- | --- | --- | --- | --- |
| `movetime=300` | 21 7 36 12 24 | 95-21-84 (0.5275) | +19.1 [-28.8, +67.8] | 19.6 min |
| `movetime=3000` | 10 12 46 6 26 | 103-20-77 (0.565) | +45.4 [+2.7, +89.5] | 186.8 min |

Existing cells on the same pairing (`2026-10-09-roadmap-3.6-res3.md`): 100 ms -19.4 [-36.9, -2.0], 1 s +8.7 [-14.6, +32.0].
No crossover conclusion is drawn here from single cells. The fit pre-specified in the draft (weighted linear fit of Elo
against log time over the four clock cells, slope and zero crossing with 95 % intervals) is done at integration.

## 3. Result-valued terminals against margin/162, champion

Old binary of commit `bf1117f` (2026-10-07), the commit that introduced the `terminal=` option (removed in `3b98835`), built from a worktree into `target/oldterm`
(`fixed.sh`). `match --agent az:net=fb311c-gen20,terminal=result --agent az:net=fb311c-gen20,terminal=margin --pairs 600
--seed $((1048576*7200)) --openings kazakh-balanced-600.txt --tc nodes=1000 --threads 16`.

| Pentanomial | W-D-L (score) | Elo [95 % CI] | Wall time |
| --- | --- | --- | --- |
| 71 29 399 31 70 | 557-86-557 (0.5) | 0.0 [-14.2, +14.2] | 1.4 min |

Only the 1,000-node half of the protocol was run, where the historical effect was smallest (screen on the generation-10 net:
+13.9 [-0.1, +27.9]; decision at `movetime=100`: +22.0 [+7.8, +36.3], `2026-10-07-mcts-terminal-value-screen.md`). The 100 ms half
is not run.

## 4. Second opening suite

`data/openings/kazakh-balanced-600-fb311c.txt` (SHA-256 `e4f81842375131fb3bcec59d5d5dac1ef8a461a1e7b60ac480d4656f4c9d8e07`),
from `kazakh-candidates-fb311c-gen10.txt`: `tk-tools opening-suite generate --net fb311c-gen10 --nodes 50000 --candidates 30000
--seed 1048576 --threads 16` with the `post65` build (`target/post65`, per the suite header), then `opening-suite select --max-abs
0.10 --count 600`.

- **Overlap with the original suite: 202 of 600 openings** (compared by move sequence). Same 30,000 candidates (same
  `--candidates`, same seed 1048576); the original was scored by `v34-gen60` at 20,000 nodes, this one by `fb311c-gen10` at 50,000.
- The selector, `fb311c-gen10`, is one of the two nets of the generation-step comparison (4b, 4d), so that comparison keeps the
  selection circularity. The input-ablation pairing (4a, 4c) does not involve it.
- 4a/4b: `match --agent <A> --agent <B> --pairs 600 --seed $((1048576*K)) --openings data/openings/kazakh-balanced-600-fb311c.txt
  --tc nodes=1000 --threads 16`, nets without tablebases, from `fixed.sh`.
- 4c/4d (2026-10-13): the same pairings on the 398 openings of the second suite that are not in the original (0 overlap),
  `data/openings/kazakh-balanced-398-fb311c-disjoint.txt`, `--pairs 398`, `--threads 16`, `nodes=1000`. No driver script; the
  command is the configuration stored in each JSON.

| Pairing | Cell | Pentanomial | W-D-L (score) | Elo [95 % CI] | Wall time | Original suite |
| --- | --- | --- | --- | --- | --- | --- |
| `fb38-new407` over `fb38-control237` | 4a (600) | 30 22 208 40 300 | 847-64-289 (0.7325) | +175.0 [+154.3, +196.9] | 1.2 min | +167.3 [+145.9, +190.0] (same protocol) |
| | 4c (398) | 23 13 135 22 205 | 567-35-194 (0.7343) | +176.6 [+150.7, +204.4] | 1.9 min | |
| `fb311c-gen20` over `fb311c-gen10` | 4b (600) | 80 40 289 41 150 | 627-87-486 (0.5587) | +41.0 [+23.2, +59.0] | 1.4 min | +52.8 [+35.9, +70.0] (`movetime=100`, tablebases) |
| | 4d (398) | 65 20 186 22 105 | 416-46-334 (0.5515) | +35.9 [+13.1, +59.1] | 2.1 min | |

The differences between suites with their intervals, and the signal-to-noise ratio, are computed at integration. The original
suite's generation-step figure is at `movetime=100` with tablebases, a different control from 4b/4d.

## 5. First moves `65` and `76`, champion self-play: uninformative

`match --agent az:net=fb311c-gen20,tb=kazakh --agent <same> --pairs 200 --seed $((1048576*K)) --openings
experiments/batch/runs/paper-todo/opening-{65,76}.txt --tc nodes=8000 --threads 16` (`fixed.sh`; K 7203, 7204). **Budget 8,000
nodes per move.** Wall time 4.0 and 3.3 min.

- White's per-game score is **0/400 after `65` and 0/400 after `76`**: all 400 games in each set are Black wins. The `.tkn`
  game files are git-ignored, so this is a count, not a file. The JSON shows pentanomial 0 0 200 0 0 (200-0-200 as seen from
  the first-named agent), which carries no colour information.
- A bootstrap over pairs of White's score is degenerate: [0, 0] for both.
- The games are nearly deterministic (seeded root noise only). First divergence from game 1: ply 44 to 112 across the 400
  games, median 103 after `65` and 66 after `76`. Each set is essentially one game, so neither separates the moves. A real
  test needs diverse continuations (temperature on the first plies, or a spread of second moves).

## Not yet collected (running, relaunched 2026-10-13 after the shutdown of 2026-10-10 18:32)

Committed by a later branch, each with its own log:
- Joint panel with `fb311c-gen20` (1k/8k/64k nodes; `fixed.sh`, log `panel.log`).
- 12-epoch retrain of generation 20 (`fb311c-gen20-e12`) and a second seed of the 407-wide arm (`fb38-new407-s1`) (`train.sh`).
- Second seed of the 237-wide arm (`fb38-control237-s1`) and the 344-wide control (`fb38-control237-w344`) (`train237.sh`).
- PlayStrategy window (`bot.sh`).
- Clock cells (`clock.sh`, machine alone): threads 8 over 1 and tablebases on over off at `movetime=100` (K 7220, 7221), book
  from 300 in-book positions at `movetime=100` and `1000` (K 7222, 7223).
- `firstmove.sh` (2026-10-13): 65 vs 76 redone with diverse continuations: champion self-play, tablebases, no book, 8,000 nodes, from every v1.1 book position at plies 4-6 below each first move (202 and 232). Pre-stated rule: White's mean score after 65 minus after 76, bootstrap over positions, 95 %; 65 is called better only if the interval excludes 0.
