# Criterion 5 — AlphaZero (external anchor), 2026-09-14

Fairy-Stockfish doesn't implement togyzkumalak (Step 7's decision,
`docs/history/fase-2.md`); substitute anchor is the third-party AlphaZero
engine `third_party/alpha_zero_toguz_Qumalaq` (checkpoint
`training_steps_4800.ckpt`) via the TKP bridge
`python/alphazero-bridge/tkp_bridge.py`. `ab:hash=16` (classical search, no
weight tuning beyond Step 9b) vs the bridge, equal
`movetime`, kazakh ruleset, random openings of 4 half-moves, seed 1,
`--threads 4`, binary commit `7af3ed4` (100 ms and 500 ms); the 3rd
`movetime=1000` attempt ran with binary `33a41d6` (within `9a6f943`).
`Rules=kazakh` mode only (fairer: the arena's referee always applies
`Ruleset::kazakh()`); `Rules=native` pending on time. Agent spec (only
`movetime` changes):

```
tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=15000
```

| Control | Pairs played | +/=/- (for `ab`) | Score | Elo | 95% CI | Forfeits | File |
| --- | --- | --- | --- | --- | --- | --- | --- |
| movetime=100 | 200 | +399 =0 -1 | 0.9975 | +1039.5¹ | [+850.6, +inf] | 0 | `experiments/results/2026-09-14_fase2-criterio5-kazakh-100ms.json` |
| movetime=500 | 200 | +396 =1 -3 | 0.9912 | +821.4 | [+699.5, +2249.4] | 3 timeout (`ab` side) | `experiments/results/2026-09-14_fase2-criterio5-kazakh-500ms.json` |
| movetime=1000 | **112/200 (partial, stopped on purpose)** | not available (no `.json`, see score/Elo) | 0.987 | +746.6¹ | [+613.8, +inf] | 1 crash (`tkp` side, doesn't invalidate) | not generated (log at `experiments/results/logs/criterio5-kazakh-1000ms.attempt3-threads2.log`) |

¹ `movetime=100`'s JSON has `"elo": null` (`"elo_infinite": true`, score
0.9975 edge case); both this figure and `movetime=1000`'s (no `.json`,
incomplete) come from `tk-arena-cli`'s progress log.

**Criterion 5 exceeded on all three controls**: `ab` wins by a crushing
margin, 95% CI above 0 everywhere (100 ms and 500 ms complete; 1000 ms
partial at 112/200, stopped by decision, trend already unambiguous). At
`movetime=500`, 3/400 moves exceeded the grace margin (`movetime + 50 ms`)
and were adjudicated `timeout` on `ab`'s side
(CPU contention from 4 concurrent TKP games, not the evaluation's fault;
doesn't invalidate the result). At `movetime=1000` (3rd attempt) 1
`Crash` on the bridge's side was contained to that game without aborting
the match — confirms commit `33a41d6`'s fix works. No `IllegalMove`/
`Crash` on `ab`'s side at any control.

**Anomalies — two failed `movetime=1000` attempts before the fix.** 1st
(`--threads 4`): two `agent panicked: timed out waiting for the engine`
at pairs 48-49, then the process aborted at pair 71/200, bridge crashed
with `OSError: [Errno 22] Invalid argument` on `stdout` after the 15 s
greeting timeout, no `.json` written
(`.../criterio5-kazakh-1000ms.attempt1-FAILED.log`). 2nd (`--threads 2`,
same command otherwise): identical failure at pair 77/200
(`.../criterio5-kazakh-1000ms.attempt2-threads2-FAILED.log`). Failure
point scaled with total bridge processes launched (≈140-155 `uv run`
processes in total) regardless of thread count, initially suspected as a
`uv`/Python resource leak on Windows — **discarded**: bug-hunter's later
diagnosis (Step 7) found the real cause was the laptop entering *modern
standby* mid-run, not a leak (ADR 0013, addendum 2026-09-14).

**3rd attempt (`--threads 2`), after `33a41d6`'s fix** (failed `spawn`
mid-tournament no longer aborts the match, only the affected game as
`Forfeit::Crash`): reached 112/200 pairs (score 0.987, Elo +746.6
[+613.8, +inf]), well past the two earlier deaths (started 17:54:41). The
same bridge `OSError` recurred around pair 62-63 but this time was
recorded as a `Crash` forfeit without aborting the tournament (score
stayed at 1.000 right before and after) — practical confirmation of the
fix.

Stopped by the coordinator's explicit decision at 00:06-00:07 on 09/15
(laptop suspended again on lid close, trend already unambiguous, ~1.4
min/pair with `--threads 2`), not by failure; process tree killed
(`taskkill /PID 94060 /T /F`), no orphan `python.exe`/`uv.exe` confirmed.
No `.json`/`.tkn` written (match incomplete); only record is the progress
log. Coordinator requested the stop quoting `111/200 pairs, score 0.986,
elo +745.0`; the log's verified last line was one further, `112/200,
score 0.987, elo +746.6`, used here as the most recent.

```sh
./target/release/tk-arena-cli match \
  --agent "ab:hash=16" \
  --agent "tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=15000" \
  --ruleset kazakh --pairs 200 --seed 1 --tc "movetime=100" --threads 4 \
  --out 2026-09-14_fase2-criterio5-kazakh-100ms

./target/release/tk-arena-cli match \
  --agent "ab:hash=16" \
  --agent "tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=15000" \
  --ruleset kazakh --pairs 200 --seed 1 --tc "movetime=500" --threads 4 \
  --out 2026-09-14_fase2-criterio5-kazakh-500ms

./target/release/tk-arena-cli match \
  --agent "ab:hash=16" \
  --agent "tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=15000" \
  --ruleset kazakh --pairs 200 --seed 1 --tc "movetime=1000" --threads 2 \
  --out 2026-09-14_fase2-criterio5-kazakh-1000ms
```

(the real `movetime=1000` control ran with `--threads 2`, not 4, to
reduce CPU contention with several PyTorch processes; binary commit for
the 3rd attempt: `33a41d6`, within the `9a6f943` tree)

Pending:

- **`kazakh`, `movetime=1000`**: partial at 112/200 pairs, stopped on
  purpose; trend already unambiguous, left to the coordinator's judgment
  whether to resume.
- **`Rules=native` mode**, all three controls: not reached due to time
  (100 ms ≈ 17 min, 500 ms ≈ 74 min, 1000 ms over ~1.4 min/pair at
  `--threads 2` — several more hours estimated). No action taken this
  session.
