# Network by time budget: adaptive agent against the champion under a clock (2026-10-16)

Roadmap §10 item 5, ADR 0016 addendum 2026-10-16. Decision match, fixed N, no `--sprt`.

- A: `az:net=fb311c-gen20,long_net=fb36-res3,long_ms=1000,tb=kazakh,threads=1,tree_mb=1024` (the adaptive agent a bare `tk-engine` plays).
- B: `az:net=fb311c-gen20,tb=kazakh,threads=1,tree_mb=1024` (the champion).
- Control: `--tc clock=120000+1000` (trivial manager: about 6.5 s on the first move, falling towards 1 s per move), so each game crosses the 1 s threshold and the agent switches network inside it.
- Balanced suite `data/openings/kazakh-balanced-600.txt`, 100 pairs, seed 1048576*7400, arena `--threads 8`, machine alone (load < 15 % at start, bot stopped), binary built at `a3db5c9` (copy `experiments/batch/runs/netbudget/tk-arena-cli.exe`, SHA-256 begins `1aece6922ba`). Driver: `experiments/batch/runs/netbudget/verify.sh`.

| Pairs | W-D-L (A) | Pentanomial | Elo (A) | Forfeits |
| ---: | --- | --- | --- | ---: |
| 100 | 101-18-81 | [8, 8, 57, 10, 17] | **+34.9 [-1.6, +72.1]** | 0 |

Score 0.550 over 200 games; 182 games ended at the threshold, 18 on an empty board; 2.58 h. Result files: `experiments/results/2026-10-16-netbudget-adaptive-vs-gen20-clock120+1.{json,tkn}`.

**Verdict:** the adaptive agent is not worse than the champion at a control that straddles the threshold (lower bound -1.6, point estimate +34.9); it stays the default of a bare `tk-engine`. The match does not separate the gain of the long moves from any cost of the switch.
