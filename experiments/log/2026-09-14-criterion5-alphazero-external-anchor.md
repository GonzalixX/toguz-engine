# Criterion 5 — AlphaZero (external anchor), 2026-09-14

Fairy-Stockfish doesn't implement togyzkumalak (Step 7's decision,
`docs/history/fase-2.md`); the substitute external anchor is the third-party
AlphaZero engine `third_party/alpha_zero_toguz_Qumalaq` (checkpoint
`training_steps_4800.ckpt`) via the TKP bridge
`python/alphazero-bridge/tkp_bridge.py`. `ab:hash=16` (classical search, no
weight tuning beyond Step 9b) against the bridge, at equal `movetime`,
kazakh ruleset, random openings of 4 half-moves, seed 1, `--threads 4`,
binary commit `7af3ed4` (the 100 ms and 500 ms controls); the 3rd attempt
at `movetime=1000` ran with binary `33a41d6` (within the `9a6f943` tree),
see the reproduction-commands note below. TKP agent spec (common to all
three controls, only `movetime` changes):

```
tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=15000
```

`Rules=kazakh` mode only (fairer comparison: the arena's referee always
applies `Ruleset::kazakh()`). `native` mode is pending on time budget (see
the note at the end of the section).

| Control | Pairs played | +/=/- (for `ab`) | Score | Elo | 95% CI | Forfeits | File |
| --- | --- | --- | --- | --- | --- | --- | --- |
| movetime=100 | 200 | +399 =0 -1 | 0.9975 | +1039.5¹ | [+850.6, +inf] | 0 | `experiments/results/2026-09-14_fase2-criterio5-kazakh-100ms.json` |
| movetime=500 | 200 | +396 =1 -3 | 0.9912 | +821.4 | [+699.5, +2249.4] | 3 timeout (`ab` side) | `experiments/results/2026-09-14_fase2-criterio5-kazakh-500ms.json` |
| movetime=1000 | **112/200 (partial, stopped on purpose)** | not available (no `.json`, see score/Elo) | 0.987 | +746.6¹ | [+613.8, +inf] | 1 crash (`tkp` side, doesn't invalidate) | not generated (match not completed; log at `experiments/results/logs/criterio5-kazakh-1000ms.attempt3-threads2.log`) |

¹ The `movetime=100` JSON has `"elo": null` (`"elo_infinite": true`, an
edge case of the formula with score 0.9975); the +1039.5 figure and the
`movetime=1000` one (no `.json` at all, match not completed) come from
`tk-arena-cli`'s progress log, not from an `elo` field in a JSON file.

Verdict (100 ms and 500 ms complete, no SPRT — fixed-pairs match; 1000 ms
partial at 112/200 pairs, stopped by decision, not by failure): **`ab`
wins by a crushing margin on all three controls**, 95% CI well above 0 on
all of them. At `movetime=500` there were 3 games adjudicated by `timeout`
on `ab`'s side (not the evaluation's fault, the clock's): with 4
concurrent TKP games on the same machine, CPU contention made `ab`'s
search exceed the grace margin (`movetime + 50 ms`) in 3 of 400 moves;
it's neither `IllegalMove` nor `Crash`, it doesn't invalidate the
experiment (the aggregate result is still a clear `ab` domination), but it
is noted as an anomaly. At `movetime=1000` (3rd attempt, see below) there
was 1 `Crash` on the `tkp` bridge's side around pair 62-63, contained to
that game without aborting the whole match — the first time this
infrastructure failure doesn't take down the whole tournament, direct
evidence that commit `33a41d6`'s fix works as intended. No control had
`IllegalMove` or `Crash` on `ab`'s side. Criterion 5 (met if `ab` wins at
equal time): **exceeded on all three controls** — 100 ms and 500 ms with a
complete result, 1000 ms with a partial result (112/200 pairs) but the
trend is already unambiguous and consistent with the other two.

**Anomaly — 1st `movetime=1000` attempt (`--threads 4`) invalid.** The
process collapsed at pair 71/200 (`agent panicked: tkp engine
alphazero-toguz-qumalaq: timed out waiting for the engine`, twice, at
pairs 48-49; the bridge fully crashed a bit later with `OSError: [Errno
22] Invalid argument` writing to `stdout` after the greeting's
`timeout=15000`) and `tk-arena-cli` aborted the whole `match` without
writing `.json`/`.tkn` (`failed to build external agent: timed out waiting
for the engine`). At `movetime=1000` four concurrent bridge games
(PyTorch per process) saturated the machine enough for a fifth process's
startup (next pair) to exceed the 15 s greeting. Log kept at
`experiments/results/logs/criterio5-kazakh-1000ms.attempt1-FAILED.log`.
Relaunched with `--threads 2` (explicitly authorized by the task: "if you
see timeouts, reduce `--threads`").

**Anomaly — 2nd `movetime=1000` attempt (`--threads 2`) also invalid.**
Same failure, a bit later: `agent panicked: tkp engine
alphazero-toguz-qumalaq: timed out waiting for the engine` at pair 77/200
and `tk-arena-cli` aborted the whole `match` without writing `.json`/
`.tkn`. Log at
`experiments/results/logs/criterio5-kazakh-1000ms.attempt2-threads2-FAILED.log`.
That the failure appears at a similar number of games (≈140-155 `uv run`
processes launched in total, counting both colors) with `--threads 4` and
with `--threads 2` points to degradation accumulating with the number of
bridge processes started in the session (a possible resource leak in the
`uv`/Python process on Windows — handles, cache, or similar) rather than
CPU contention from the arena's parallelism: lowering the threads didn't
avoid it, it only delayed the failure point by two pairs. A third relaunch
hasn't been attempted (`--threads 1` would be even slower and there's no
sign it would avoid the problem); **`movetime=1000` in `kazakh` mode is
left without a valid result** after these two attempts.

**Resource-leak hypothesis discarded.** The later diagnosis (bug-hunter,
Step 7) confirmed that the real cause of the two aborts was the laptop
entering *modern standby* mid-run (a cause external to the session), not a
resource leak in the `uv`/Python process — an exhaustive measurement, with
no sign of a leak (ADR 0013, addendum 2026-09-14). The reasoning above is
left as is since it was the diagnosis at the time; the leak hypothesis is
discarded as an explanation for these two aborts.

**3rd `movetime=1000` attempt (`--threads 2`), after commit `33a41d6`'s
fix.** Relaunched with the exact same command as the 2nd attempt, now with
`tk-arena-cli`'s fix that makes a failed `spawn` of an external engine
mid-tournament no longer abort the whole match (only the affected game, as
`Forfeit::Crash`) and with the agent spec's `timeout=` protecting the wait
for a `go` as a minimum floor. Started at 17:54:41, it progressed healthily
for hours (confirmed with `tk-arena-cli.exe`'s CPU time growing in step
with the wall clock, no signs of hanging) up to **112/200 pairs** (score
0.987, Elo +746.6 [+613.8, +inf]), well past where the two earlier
attempts had died (pairs 71 and 77). Around pair 62-63 the exact same
bridge failure seen in the two earlier attempts happened again (`OSError:
[Errno 22] Invalid argument` doing `flush()` on `stdout` during the `tkp`
greeting, with the full traceback in the log) — but this time **the match
didn't abort**: the affected game was recorded as a forfeit (`Crash` on
the `tkp` side, with no `agent panicked` message in the output, unlike
attempts 1 and 2) and the tournament continued normally up to pair 112
(the score stayed at 1.000 right before and after the incident, i.e. that
forfeit didn't cost `ab` the game). This is the practical confirmation
that commit `33a41d6`'s fix works as intended.

The experiment was stopped **by the coordinator's explicit decision** at
00:06-00:07 on 09/15 (not by a failure): the laptop had suspended again
when the lid closed, and with the trend already unambiguous on all three
controls, investing the time to complete it wasn't considered necessary
(at this rate, ~1.4 min/pair with `--threads 2`, hours remained for the
200 pairs). The whole process tree was killed (`taskkill /PID 94060 /T
/F`, `tk-arena-cli.exe`'s native PID) and it was confirmed that no orphan
`python.exe`/`uv.exe` processes remained. Since the match didn't complete,
`tk-arena-cli` never wrote `.json`/`.tkn` (expected binary behavior, not a
bug: it only writes on completion); the only record is the progress log
at
`experiments/results/logs/criterio5-kazakh-1000ms.attempt3-threads2.log`,
kept. Precision note: the coordinator quoted as the last line `111/200
pairs, score 0.986, elo +745.0` when requesting the stop; between that
notice and the actual execution of `taskkill` the process wrote one more
line (`112/200 pairs, score 0.987, elo +746.6`), confirmed twice by
reading the log directly before killing the process — this later figure
is used since it's the most recent and verified.

Reproduction commands:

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

(the real `movetime=1000` control was launched with `--threads 2`, not 4,
to reduce CPU contention with several PyTorch processes at once — see the
anomalies above; binary commit for the 3rd attempt: `33a41d6`, within the
`9a6f943` tree)

Pending (explicit work for the coordinator, not silently omitted):

- **`kazakh`, `movetime=1000`**: partial result at 112/200 pairs, stopped
  on purpose (see the 3rd attempt above), not by failure. The trend is
  already unambiguous and consistent with 100 ms and 500 ms, so completing
  the 200 pairs isn't considered a priority; it's left to the
  coordinator's judgment whether to resume it at some point (e.g. splitting
  it into shorter batches with a process restart to avoid the long `uv
  run`/PyTorch session, or simply accepting the partial result as
  sufficient).
- **`Rules=native` mode** on all three controls: not reached due to time.
  At this rate — 100 ms ≈ 17 min, 500 ms ≈ 74 min, 1000 ms at over
  ~1.4 min/pair with `--threads 2` — all three controls in `native` are
  estimated at several additional hours, more if the bridge infrastructure
  failure seen in `kazakh`/1000 ms reappears (contained, not avoided, by
  commit `33a41d6`'s fix). No action taken this session.

