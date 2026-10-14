# 2026-10-13: paper final data (champion's node-doubling curve, tuzdik frequency, tablebase generation time)

Data record for `docs/paper/draft.md` (§7.5 Table 4b, formerly 5b, Appendices C, D, F, H). Paper data, not ladder entries. Record A:R37.

Conventions: Elo is first-named over second, 95 % pentanomial interval; pentanomial order is 0, 0.5, 1, 1.5, 2 points per pair
of the first-named side. Seed is `1048576*K`. Machine: the paper's laptop (AMD Ryzen 7 8845HS, 8 cores, 15.3 GB RAM). Driver
scripts and logs: `experiments/batch/runs/paper-final/` (`tbgen-time.sh`/`.log`, `doubling.sh`/`doubling.log`).

## 1. Tablebase generation time (Appendix D)

Command: `target/release/tk-tbgen.exe --ruleset kazakh --from-layer 0 --to-layer 7 --out-dir <scratch>` (binary built from main
`d7d8fcc`; scratch directory deleted afterwards). Run 2026-10-13 20:23:52Z to 20:29:38Z. Conditions: machine load 7, 3, 7 %
(`Win32_Processor.LoadPercentage`) before the start; only the idle PlayStrategy bot connected. One run, not repeated; wall-clock,
so load-sensitive.

| Layer `s` | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| seconds | 5.89 | 5.61 | 6.06 | 6.58 | 8.23 | 20.41 | 60.18 | 230.23 |

Total 343.20 s by the generator, 346 s by wall clock; output 6,179,408,708 bytes (5.755 GiB). Layer 7 is 67 % of the time.

## 2. The champion's node-doubling curve (§7.5, Appendix F)

Protocol: `fb311c-gen20` with tablebases (`tb=data/tablebases/kazakh`) on both sides; side A capped at N by `nodes=N` on the
agent, side B spends the whole `--tc nodes=2N`; balanced suite `data/openings/kazakh-balanced-600.txt`; fixed N, no `--sprt`;
`--threads 16`; binary `target/v1`. Command, per row:

```
tk-arena-cli match --agent az:net=data/nets/kazakh/fb311c-gen20.safetensors,tb=data/tablebases/kazakh,nodes=N \
  --agent az:net=data/nets/kazakh/fb311c-gen20.safetensors,tb=data/tablebases/kazakh --ruleset kazakh --tc nodes=2N \
  --pairs P --seed 1048576*K --openings data/openings/kazakh-balanced-600.txt --threads 16 --quiet --out <name>
```

Ran 2026-10-13 20:34Z to 21:29Z, after the tablebase timing, sharing the machine with the idle PlayStrategy bot. Fixed nodes:
immune to load. 0 forfeits on both sides in all three.

| N (A) vs 2N (B) | K | Pairs | A over B | 2N over N | Pentanomial of A | W-D-L of A (games) |
| --- | ---: | ---: | --- | --- | --- | --- |
| 1,000 vs 2,000 | 7260 | 600 | -119.8 [-138.6, -101.6] | +119.8 [+101.6, +138.6] | [224, 44, 273, 24, 35] | 363-76-761 |
| 8,000 vs 16,000 | 7261 | 300 | -118.5 [-143.7, -94.3] | +118.5 [+94.3, +143.7] | [101, 34, 140, 11, 14] | 177-49-374 |
| 64,000 vs 128,000 | 7262 | 150 | -110.1 [-143.2, -78.8] | +110.1 [+78.8, +143.2] | [46, 13, 83, 3, 5] | 95-18-187 |

Result files: `experiments/results/2026-10-13-paper-doubling-gen20-n{1000-vs-n2000,8000-vs-n16000,64000-vs-n128000}.json`.
A doubling is worth about +110 to +120 Elo from 1,000 to 128,000 nodes; the intervals overlap, so no decline is measurable and
no trend is claimed. Not chained with the historical 237-wide doubling curve (Appendix F: random 8-ply openings, early network,
older search; roadmap 1.1, `2026-09-25-roadmap-1.1-az-node-scaling.md`).

## 3. Tuzdik frequency (Appendix C)

Command (from `python/plots`): `uv run python paper_stats.py --glob 'selfplay-fb311c-gen*.tksp' --skip-compute --out-dir
../../experiments/paper/tuzdik-fb311c`, plus `--datasets-dir <repo with data/>/data/archive/datasets/kazakh` when run from a
worktree (the archive is not in git). Re-run on 2026-10-13 from the worktree: the generated `selfplay-stats.md` is
byte-identical to the committed one (46 s). Output: `experiments/paper/tuzdik-fb311c/selfplay-stats.{md,csv}`. Only the 11 archived fb311c datasets (generations 10 to 20, 198,000
games, 23,267,038 positions) are 407 wide and covered; older ones are 237 wide and skipped.

| Generation | White | Black | Both | None | White ply q1/med/q3 | Black ply q1/med/q3 |
| --- | ---: | ---: | ---: | ---: | --- | --- |
| 10 | 0.864 | 0.817 | 0.701 | 0.021 | 5/11/25 | 8/16/34 |
| 20 | 0.880 | 0.826 | 0.720 | 0.015 | 5/11/27 | 8/18/36 |

Range over generations 10 to 20: White 0.864 to 0.880, Black 0.817 to 0.828, both 0.701 to 0.720, none 0.015 to 0.021; median
first-visible ply White 11, Black 16 to 18 (creation at ply 10 and 15 to 17). The ply is the first recorded position where the tuzdik exists (creation ply + 1); one created during the unrecorded
random opening shows at the first recorded ply (4 in this campaign).

## 4. Multiplicity (Appendix H)

The three doubling cells (2N over N) join the family: m = 49. Holm at 0.05: 21 survive (ranks 1 to 21; the three cells are ranks 9,
12, 15, z = +13.74, +10.17, +7.19). Outside: threads 8 at 1 s (adjusted p 0.052), generation 10 to 20 on the disjoint openings
(0.055), terminals at 100 ms (0.062), time-fit slope (0.089, unchanged from m = 46: rank 25 of 49 and 22 of 46 give the same multiplier 25). The 46 existing rows reproduce their printed z
values with the same script.
