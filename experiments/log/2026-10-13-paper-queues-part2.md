# 2026-10-13: paper data cells, part 2 (second seeds, capacity control, 12 epochs, joint panel with the champion, first moves, PlayStrategy window, time fit)

Data record for `docs/paper/draft.md` (revision 2 data). These are paper data, not ladder entries. Part 1 (300 ms and 3 s
cells, terminals, second suite, one-ply `65`/`76`) is `2026-10-10-paper-todo-measurements.md`.

Conventions: Elo is first-named over second, 95 % pentanomial interval; pentanomial order is 0, 0.5, 1, 1.5, 2 points per
pair; W-D-L counts games. Seed is `1048576*K`. Every match below: 0 forfeits (illegal move, timeout, crash) on both sides.
All matches here are fixed N (the pair count set beforehand, no `--sprt`) at fixed nodes, so they are immune to machine load;
they ran **sharing the machine** with GPU training and with each other. The clock cells (machine alone) are in sections 9 and 9b. Result files: `experiments/results/2026-10-1[03]-paper-*.json` and
`experiments/results/2026-10-05-panel-*-vs-fb311c-gen20.json`. Driver scripts (versioned):
`experiments/batch/runs/paper-todo/train-par.sh` (trainings and their matches; it replaced `train.sh`/`train237.sh` on
2026-10-13, same cells and commands), `fixed.sh` (panel), `firstmove.sh`, `bot.sh`.

## 1. Binaries

| Cells | Binary |
| --- | --- |
| all matches below except the panel pairings of the older nets | `target/v1/release/tk-arena-cli` |
| panel pairings among the older nets (2026-10-05, already in the JSONs) | the older build `952a23f` (`2026-10-08-roadmap-1.11-panel.md`) |

`target/v1` has the modification time 2026-10-09 16:04, after `f7f3205` (12:30) and before tag `v1.0` (`9b0e98c`, 2026-10-10 03:01).
Appendix A of the draft calls it the `f7f3205` build; `2026-10-10-paper-todo-measurements.md` calls it "the build of tag
`v1.0`". The two are not the same commit. `git diff` shows no change between them under the search, evaluation and arena
crates (draft, Appendix A), so the figures do not depend on it, but the commit is not recorded by the executable.

## 2. Input ablation: second seeds, equal-parameter control

All at `nodes=1000`, `--pairs 600`, `--openings data/openings/kazakh-balanced-600.txt`, `--threads 16`, no tablebases,
`--ruleset kazakh`, `match --agent az:net=<A> --agent az:net=<B> --seed $((1048576*K))`.

| Pairing (first over second) | K | Pentanomial | W-D-L (score) | Elo [95 % CI] |
| --- | ---: | --- | --- | --- |
| `fb38-new407` over `fb38-control237` (first seed of both, `2026-10-05-fb-3.8-new407-vs-control237-n1000.json`) | | 45 16 198 39 302 | | +167.3 [+145.9, +190.0] |
| `fb38-new407` over `fb38-control237-s1` | 7230 | 36 12 245 33 274 | 825-47-328 (0.7071) | +153.1 [+133.3, +173.9] |
| `fb38-new407-s1` over `fb38-control237` | 7211 | 33 11 230 37 289 | 845-48-307 (0.7242) | +167.7 [+147.4, +189.0] |
| `fb38-new407-s1` over `fb38-control237-s1` | 7231 | 38 15 220 33 294 | 840-50-310 (0.7208) | +164.8 [+144.1, +186.6] |
| `fb38-new407-s1` over `fb38-new407` | 7211 | 134 38 271 34 123 | 549-76-575 (0.4892) | -7.5 [-26.4, +11.3] |
| `fb38-control237-s1` over `fb38-control237` | 7234 | 127 30 284 36 123 | 566-66-568 (0.4992) | -0.6 [-19.1, +18.0] |
| `fb38-new407` over `fb38-control237-w344` | 7232 | 55 5 238 36 266 | 806-41-353 (0.6887) | +138.0 [+117.7, +159.2] |
| `fb38-control237-w344` over `fb38-control237` | 7233 | 108 29 285 29 149 | 610-62-528 (0.5342) | +23.8 [+5.1, +42.6] |

Two matches share K 7211 (and so their openings and seed streams, which every 600-pair match on this suite does anyway).
Wall time 1.2 to 1.4 minutes each.

Reading, without interpretation beyond the numbers: the four cross-arm estimates span +153.1 to +167.7 (14.6 Elo; each has a
standard error of about 10). The second-seed effect (+164.8) is inside the first seed's interval. The seed-to-seed
head-to-heads contain 0 (upper ends +11.3 and +18.0). Widening the 237-wide network to 344 units gains +23.8 over the 237
network; the 407-wide network is +138.0 above that control.

### Training records (`data/nets/kazakh/*.train.json`)

| Net | Arm | Seed | Trainer commit (from `.train.json`) | Window | Epochs, best | Val loss (EMA) | Training time |
| --- | --- | ---: | --- | --- | --- | ---: | ---: |
| `fb38-new407` | 407 | 0 | `88c7412` | `selfplay-v38-gen1..4` | 24, best 24 | 1.2454 | 4,815 s |
| `fb38-new407-s1` | 407 | 1 | `5348cc0` | same | 24, best 24 | 1.2440 | 4,729 s |
| `fb38-control237` | 237 | 0 | `88c7412` | `selfplay-v35b-gen92..95` | 24, best 24 | 1.3299 | 1,725 s |
| `fb38-control237-s1` | 237 | 1 | `88c7412` (worktree `../toguz-old237`) | same | 24, best 24 | 1.3298 | 2,397 s |
| `fb38-control237-w344` | 237, first layer 344 | 0 | `88c7412` (same worktree) | same | 24, best 24 | 1.3111 | 2,400 s |

Same recipe in the recorded arguments of every arm: 24 epochs, learning rate 1e-3 with cosine decay, batch 1,024, AdamW
weight decay 0.01, EMA 0.9995, `value_mix` 0.75, margin weight 0.2, patience 5, validation fraction 0.1. The two 237-wide
second runs (`-s1`, `-w344`) trained in parallel on the shared 7.6 GB window (`train-par.sh`, 12:33-13:13 UTC), so their
times are not comparable with the first seed's. Validation losses are on each run's own held-out rows (different seeds
split differently) and are not directly comparable across arms.
`git diff 88c7412 5348cc0 -- python/az` removes the replay-budget option and the 237-wide input support (`train_az.py`,
`model.py`, `dataset.py`); the loss, the optimiser and the schedule are unchanged. The 237-wide arms need the older
trainer because 237-wide training was removed from the current one.

### Cost per evaluation of the 344-wide control

Counted from the tensor shapes in the `.safetensors` headers, not benchmarked.

| Net | Parameters | Dense multiply-accumulates per evaluation (first layer + second layer + 11 outputs x 256) |
| --- | ---: | ---: |
| 407-wide (`fb38-new407`) | 173,067 | 407x256 + 256x256 + 2,816 = 172,544 |
| 344-wide control (`fb38-control237-w344`) | 173,019 | 237x344 + 344x256 + 2,816 = 172,408 |
| 237-wide (`fb38-control237`) | 129,547 | 237x256 + 256x256 + 2,816 = 129,024 |

The engine gathers only the active inputs of the first layer, so measured times need not follow these dense counts.
No bench was run. No clock match was made for the second seeds or the control, so the +182.8 at `movetime=100` rests on the
first seed alone.

## 3. 12 epochs against 6 (roadmap 3.22), one generation

`fb311c-gen20-e12`: the window of generation 20 (`selfplay-fb311c-gen17..20` from `data/archive/datasets/kazakh/`),
`--init fb311c-gen19.safetensors`, `--epochs 12 --patience 12 --lr 3e-4 --lr-schedule cosine --value-mix 0.75 --seed 0`
(`train-par.sh`, trainer `5348cc0`); same window, same warm start, same validation split (854,083 rows) as `fb311c-gen20`
(6 epochs, trainer `a4530fc`). Best epoch 12 of 12 (the original: 6 of 6). Validation loss 1.2255 against 1.2260; EMA
validation loss 1.2252 against 1.2255; policy top-1 0.7204 against 0.7214.

`match --agent fb311c-gen20-e12 --agent fb311c-gen20 --pairs 600 --seed $((1048576*7210)) ... nodes=1000`, no tablebases, suite:

| Subset | Pairs | Pentanomial | Elo [95 % CI] |
| --- | ---: | --- | --- |
| all openings | 600 | 101 29 338 33 99 | 0.0 [-16.7, +16.7] |
| first 300 openings (the openings of the Table 1 curve points; recomputed from the `.tkn` pairs) | 300 | 46 14 175 13 52 | +6.4 [-16.9, +29.7] |

Pair `p` of the file is opening `p` of the suite (checked on pair 299). The first row reproduces the JSON exactly. One
generation only: it shows whether the lever exists at this generation, not what a 12-epoch campaign would gain.

## 4. Joint panel with the champion

Pairings of `fb311c-gen20` against the other nets of the panel at 1,000 (8 pairings, 600 pairs), 8,000 (8 pairings, 300
pairs) and 64,000 nodes (4 pairings, 150 pairs; lineage only), `DATE=2026-10-05` so the file names sort with the original
panel, no tablebases, suite, `--threads 16`, from `experiments/panel.sh` via `fixed.sh` (`panel.log`; started 2026-10-10
16:31, resumed 2026-10-13 11:19 UTC, done 14:49). Binary `target/v1`. The 512,000-node budget was not run with the champion.

Direct pairings (champion over each net; the JSONs hold the net over the champion):

| Net | 1,000 nodes (600 pairs) | 8,000 nodes (300) | 64,000 nodes (150) |
| --- | --- | --- | --- |
| `fb311c-gen10` | +29.6 [+11.3, +48.1] | +40.7 [+16.9, +64.9] | +51.3 [+16.9, +86.8] |
| `fb38-new407` | +133.9 [+113.6, +155.2] | +164.8 [+136.6, +195.1] | |
| `v35c-gen115` | +234.1 [+211.5, +258.6] | +259.5 [+227.0, +296.4] | +253.8 [+209.3, +306.8] |
| `v35b-gen75` | +265.9 [+242.3, +291.7] | +291.3 [+256.5, +331.7] | +303.6 [+257.2, +360.8] |

The joint fit (`python/plots/joint_rating.py`, previous champion A pinned at 0) over all pairings is in
`2026-10-13-panel-with-gen20.md`: champion +328.5 [+316.2, +340.9] (1,000), +359.4 [+341.5, +377.3] (8,000), +399.4
[+365.5, +433.2] (64,000). Refitting moves the rows of the earlier panel by at most 2.3 (1,000), 4.5 (8,000) and 9.7 (64,000)
Elo, inside their intervals (`fb311c-gen10`: +297.3 to +296.8, +328.4 to +325.4, +372.8 to +363.1).

Binary mix: the champion's pairings were all played by `target/v1` (with the in-tree repetition rule and result-valued
terminals); the other pairings by the older `952a23f` build. **No existing pairing was re-run on the new binary as a
check** (neither the option of re-running every pairing nor the single check was taken). This is a limitation: a binary
effect common to the champion's pairings would sit in the champion's offset.

## 5. First moves `65` and `76`

The one-ply self-play of part 1 was uninformative (White scored 0 of 400 after each move; both sets are nearly one game).
Rerun (`firstmove.sh`, K 7250, 2026-10-13): champion against itself with tablebases, no book, `nodes=8000`, `--threads 16`,
from every position of the v1.1 book at plies 4-6 below each first move (uniform, not reach-weighted; files
`book-under-{65,76}-plies4-6.txt`): 202 positions below `65` (54, 81 and 67 at plies 4, 5, 6) and 232 below `76`, one pair
each. Wall time 9.1 and 10.9 minutes.

Pre-stated rule: White's mean per-position score after `65` minus after `76`, bootstrap over positions, 95 %; `65` is
called better only if the interval excludes 0. Per-position score is White's mean over the pair's two games (a draw 0.5),
read from the `.tkn` files (git-ignored; recomputed here, 20,000 resamples).

| First move | Positions | White mean | 95 % bootstrap |
| --- | ---: | ---: | --- |
| `65` | 202 | 0.929 | [0.894, 0.962] |
| `76` | 232 | 0.955 | [0.929, 0.978] |
| `65` minus `76` | | -0.025 | [-0.068, +0.016] |

The interval contains 0: the hypothesis is not supported. The test is also not valid as a test of the value of the first
move: the book deliberately covers every Black reply, so uniform positions below each move are dominated by Black errors
(after `76` the book's only good reply is `98`), and the near-best subtree has only 3 to 6 positions at plies 4-6. Decision
(coordinator): no valid cheap empirical test exists; the paper keeps the book-value hypothesis (root values `65` +0.116,
`76` -0.206 at 1,000,000 nodes per position) and mentions the two attempts.

## 6. PlayStrategy window

`bot.sh`: `python/playstrategy-bot` `bot.py play --matchmaking --mm-rated --mm-clock 5+2` with `target/v1/release/tk-engine.exe`
(champion net, its book, tablebases; `RepetitionDraw=false`), account Priapo. 2026-10-13, 11:20 to 13:20 UTC (2 h; the log
holds local time, UTC+2).

- 22 challenges sent, one about every 5 minutes (21 to `monkftw`, 1 to `kj`; rated, 300+2); none was accepted, each was
  cancelled by the bot after 60 s unanswered (the log has 26 cancellation lines, 4 more than challenges: the extra lines come from `cancel_challenge` tracebacks during the network errors, which retried).
  **0 games played.** No opponent rating is available because no game started.
- Network trouble in the window: 6 event-stream errors (3 name-resolution failures, 3 connection resets) and 10 matchmaking
  ticks that failed with a connection error; the stream was re-opened each time (7 `listening` lines).
- The first attempt, 2026-10-10 from 16:19 UTC, was cut by the shutdown of 18:32 after about 12 minutes, also without games.
- A rated series, if any, remains for a later window. No rating claim.

The bot and the fixed-node cells of this record ran at the same time on the machine.

## 7. The pre-specified time fit (draft Section 7.5)

Cells (`fb36-res3` over `fb311c-gen20`, tablebases on both sides, balanced suite, eight pairs in parallel, machine alone):

| `movetime` | Pairs | Pentanomial | Elo [95 % CI] | SE = half-width / 1.96 | Forfeits | Source |
| ---: | ---: | --- | --- | ---: | ---: | --- |
| 100 ms | 600 | 126 39 300 46 89 | -19.4 [-36.9, -2.0] | 8.90 | 0 | `2026-10-09-roadmap-3.6-res3.md` |
| 300 ms | 100 | 21 7 36 12 24 | +19.1 [-28.8, +67.8] | 24.66 | 0 | part 1 |
| 1 s | 300 | 43 24 158 25 50 | +8.7 [-14.6, +32.0] | 11.90 | 0 | `2026-10-09-roadmap-3.6-res3.md` |
| 3 s | 100 | 10 12 46 6 26 | +45.4 [+2.7, +89.5] | 22.14 | 0 | part 1 |

Weighted least squares of Elo on `x = log10(time in seconds)`, weights `1/SE^2` (interval half-width on the Elo scale
over 1.96, from the unrounded JSON values), four cells, two parameters, treating cells as independent (they share the
first 100, 300 or 600 openings, which the fit ignores).

| Quantity | Value |
| --- | --- |
| Elo at 1 s (intercept) | +16.3, SE 9.2 |
| Slope per decade of time | **+35.2 Elo per decade [+11.5, +58.9]** (SE 12.09, z = 2.91, two-sided p = 0.0036) |
| Residual chi-square | 1.46 on 2 degrees of freedom (p = 0.48); standardised residuals -0.06, +0.86, -0.64, +0.56 |
| Zero crossing, delta method | `x0 = -a/b = -0.463`, i.e. **345 ms**, SE 0.187 decades, 95 % interval **148 ms to 802 ms** |
| Zero crossing, Fieller (check) | **125 ms to 1,250 ms** |

The slope interval excludes 0, so by the pre-specified rule a crossover is reported. The delta-method interval is the
pre-specified one (it assumes the crossing is well estimated, which the slope z of 2.9 only roughly allows); Fieller is
wider and is given as a check. The scale of the fit is Elo against decades, with no allowance for the cells' dependence.
The computation is a few lines of Python (weighted normal equations; delta method with the covariance of intercept and
slope; Fieller by scanning `x` for `|a + b x| <= 1.96 sqrt(var)`); it was run once, outside the repository.

## 8. Multiplicity

The new comparisons were added to Appendix H of the draft (family of 46 with the four clock comparisons, Holm at 0.05, sorted by |z|); see the draft for the table. Eighteen survive. Just outside: threads at 1 s on the generation-10 net (adjusted p 0.052), the generation step on the disjoint openings (0.055), terminals at 100 ms (0.062) and the time fit's slope (0.089). The panel check is not in the family.

## 9. Clock cells (machine alone)

Played 2026-10-13, 17:44 to 21:25 local, machine alone (load below 15 % before each cell, `clock.log`). `clock.sh` (started
15:44 UTC) was stopped at 18:48 local before the 1 s book cell and relaunched as `clock2.sh` (same cells; the threads match
resumed 129 pairs from its journal; the 1 s book cell uses a stratified file). Binary `target/v1`. Fixed N, no `--sprt`.
`--ruleset kazakh`, champion `fb311c-gen20`, balanced suite unless stated, `--quiet`.

| Cell | K | Pairs | Control | Arena `--threads` | Pentanomial | W-D-L (score) | Elo [95 % CI] | Forfeits | Wall time |
| --- | ---: | ---: | --- | ---: | --- | --- | --- | --- | ---: |
| threads 8 over 1, tablebases both sides (`threads=8` on the first agent) | 7220 | 200 | `movetime=100` | 1 | 9 7 81 28 75 | 259-35-106 | **+140.0 [+109.2, +173.0]** | 0 | 34.8 min |
| tablebases on over off | 7221 | 200 | `movetime=100` | 8 | 25 15 126 12 22 | 179-33-188 | **-7.8 [-32.9, +17.1]** | **3 timeouts by the tablebase side**, none by the other | 13.0 min |
| book over no book, both with tablebases, from `book-diverse-300.txt` | 7222 | 300 | `movetime=100` | 8 | 15 6 248 10 21 | 299-18-283 | **+9.3 [-5.1, +23.6]** | 0 | 15.2 min |
| same, from `book-diverse-100-strat.txt` | 7223 | 100 | `movetime=1000` | 8 | 1 1 89 5 4 | 102-6-92 | **+17.4 [+0.3, +34.5]** | 1 timeout by the side without the book | 50.2 min |

Historical figures on the generation-10 net: threads +120.1 [+89.4, +152.6] at 100 ms; tablebases +22.6 [-1.3, +46.7]
(100 ms) and -1.7 [-25.6, +22.1] (1 s). Reading: the threads gain on the champion (+140.0) overlaps the historical one. The
tablebase null excludes a gain above about +17 Elo at 100 ms; its three time forfeits are all on the tablebase side, so the
probe's latency under a 100 ms clock (likely first access to a layer file) is a cost inside the interval; it is the evidence
for roadmap 4.9. The book cells are the practical value of precomputation at that control, not book quality: 248 of the 300
pairs (100 ms) and 89 of the 100 (1 s) are 1-1, because once out of the book the same deterministic network plays both sides.

Population of the book cells: `book-diverse-300.txt` holds 300 in-book positions at plies 4 to 8 of the v1.1 book, evenly
spaced over the file's sorted list (uniform over positions, not reach-weighted): 60, 77, 64, 52 and 47 positions at plies 4,
5, 6, 7, 8. The file is sorted by ply, so its first 100 lines would be plies 4 and 5 only; for that reason the 1 s cell uses
`book-diverse-100-strat.txt`: every third data line of the 300, 100 positions at plies 4 to 8 with counts 20, 26, 21, 18, 15.
The `book-near-*` files of the training machine are not staged: they are unused (the near-best subtree has only 3 to 6
positions at plies 4 to 6).

## 9b. Panel binary check

Spec item 5 asks either for every pairing on one binary or for the mix plus one re-run. `panelcheck.sh` re-ran the
2026-10-05 pairing `v35c-gen115` vs `fb311c-gen10` on `target/v1` with its original command: `nodes=1000`, 600 pairs, seed
6423576576 (K 6126), `--threads 8`, balanced suite, no tablebases, machine alone (1.7 min).

| Binary | Pentanomial | Elo [95 % CI] |
| --- | --- | --- |
| `952a23f` (2026-10-05) | 309 36 214 11 30 | -184.3 [-206.5, -163.5] |
| `target/v1` (2026-10-13) | 313 36 210 13 28 | -188.2 [-210.5, -167.2] |

Difference (new minus old) -3.9; SE 15.6 from the two interval half-widths, treating the runs as independent; 95 % interval
-34.4 to +26.6. One pairing at one budget, so it does not certify the champion's offset. It is a contrast, not a family member
of Appendix H.

## 9c. Gotcha of `experiments/panel.sh`

Run with fewer budgets than the original panel, `experiments/panel.sh` overwrote the 2026-10-05 panel log
(`2026-10-05-panel.md`) and dropped its 512,000-node section; the file was restored from git. Run it with an output name
of its own, or restore the log afterwards.

## 10. Training hours

`experiments/batch/runs/paper-todo/training_hours.py`, run on 2026-10-13 from the training machine's `data/nets/kazakh/`
(148 `.train.json`, output not saved): **52.86 GPU hours** over 148 networks, against the 49.14 h over 144 networks of
`training-hours.txt` (2026-10-10). The 3.72 h difference is the four networks trained for revision 2 (`fb38-new407-s1`,
`fb38-control237-s1`, `fb38-control237-w344`, 2.62 h in all; `fb311c-gen20-e12`, 1.09 h). Their durations were measured while
other jobs shared the machine (two trainings in parallel, matches alongside), so they are longer than an isolated run.
