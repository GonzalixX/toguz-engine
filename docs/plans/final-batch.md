# Plan: the final measurement batch on the training machine

**Status 2026-10-10: history.** The batch closed on 2026-10-08, every step done. Records are listed in `docs/roadmap.md` §10; this file stays as the runbook's history.

Written 2026-10-05. The batch is the list at the top of `docs/roadmap.md` §10
("The final measurement batch"): the confirming runs that several closings left
for the one machine with the tablebases and an idle CPU. This file is
the runbook for the AI session that drives it on that machine and for Gonza.
What each step feeds, and where its result is recorded, is also printed by
every step when it ends.

The tooling lives in `experiments/batch/` and is driven by one script:

```
experiments/batch/batch.sh list                 # the steps, in order
experiments/batch/batch.sh <step> pilot         # ~5-15 min, small scale, foreground
experiments/batch/batch.sh <step> full          # the real run, detached (nohup)
experiments/batch/batch.sh <step> status        # one step's runs
experiments/batch/batch.sh status [--json]      # every step
experiments/batch/batch.sh <step> stop          # kill a running run
```

Run from the repository root, in Git Bash on Windows (or any Linux shell). The
script records, never decides: it does **not** write the experiment log, the
`ELO.md` row, the roadmap or the ADR. The AI does that after each result,
through the `experiment-runner` agent (CLAUDE.md, "How work flows" §5-6).

## 1. Prerequisites

Check once, before the first step:

| Need | Why | Check |
| --- | --- | --- |
| Branch with the batch code (`final-batch-runbook`, or `main` once merged) | this tooling | `git log --oneline -3` |
| Windows 11, Git Bash, `python` 3 and `uv` on `PATH`, Rust toolchain | the scripts and `python/plots` | `python --version; uv --version; cargo --version` |
| Tablebases `data/tablebases/kazakh` (`s = 0..7`) | 1.12, the 1.1 cell, `TB=` screens | `ls data/tablebases/kazakh` |
| Nets in `data/nets/kazakh/`: `fb311c-gen10` (champion, `NET_CHAMPION`), `v35c-gen115`, `fb38-new407`, `v35b-gen75`, `v34-gen60`, `v33-gen30`, `v31-mix075`, `az-p7-gen6`, `nnue-v3`; for 3.6 `v36-res3-w10` and `v36-mlp256x2-w10` | panel, 4.7, 1.12, 3.6 | each step's preflight lists what is missing |
| Opening suite `data/openings/kazakh-balanced-600.txt` and book `data/books/kazakh-az-gen7-book-fixed.tkb` | every arena step, 1.12 | tracked in git |
| Laptop on AC, sleep disabled (`powercfg /change standby-timeout-ac 0`) | a sleep stops the run and wrecks a clock measurement | Windows power settings |

`v36-res3-w10` and `v36-mlp256x2-w10` are not versioned (the 2026-09-28 size
screen, `experiments/log/2026-09-28-roadmap-3.5-v35-and-size-screen.md`); if they
are not on the machine, `cell-3.6` fails its preflight naming them, and they
have to be retrained as that log describes (24 epochs, cosine, value mix 0.75,
from scratch on v34's generations 51-60) or the cell dropped.

Everything tunable lives in `experiments/batch/config.sh` (every value is
`VAR=${VAR:-default}`, so an environment variable overrides it for one run).
**Never edit anything else to tune a run.** The only edits the AI makes between
steps are the decision edits of §5 (`NET_CHAMPION`, `PANEL_EXTRA_NETS`), committed together with the record of the decision.

## 2. How a step runs

Every step has the same shape, and the same three views.

1. **Pilot** (`batch.sh <step> pilot`). A few minutes of the real commands at
   small scale. It checks that everything works (binaries, files, caps) and
   measures the cost per unit and the resource use, so that you can *project* the
   full duration and see whether the machine is used well. Pilots write nothing
   into `data/nets`, `data/datasets`, `experiments/results` or `experiments/`:
   their files go to `data/pilot/` and to the run directory. A
   pilot that takes longer than a tool timeout can be detached:
   `batch.sh <step> pilot --bg`.
2. **Full** (`batch.sh <step> full`). The same commands at full scale, launched
   as an independent process (`nohup`, own session) that survives the AI session,
   returning at once with the run directory and the `tail -f` command. It resumes
   where the tools can (§7).
3. **Status** (`batch.sh status`, or `batch.sh <step> status`). A table per step:
   last pilot, last full run, results.

Preflight runs before any launch and exits 2 with *every* problem listed: missing
binaries (with the exact `cargo build --release -p ...` line), nets, datasets,
the suite, the tablebases, a second run of the same step, a clock step while
anything else runs. Steps under a clock additionally need the machine idle: three
CPU readings (`(Get-CimInstance Win32_Processor).LoadPercentage` on Windows), all
below 15 %, or the step refuses to start (`SKIP_IDLE_CHECK=1` bypasses it; only
for smoke tests).

### The run directory

`experiments/batch/runs/<step>/<pilot|full>-<UTC>/`:

| File | Content |
| --- | --- |
| `command.txt` | every command executed, literal (shell-quoted) |
| `run.log` | all output (`*.log` is gitignored) |
| `monitor.csv` | resource samples every 30 s (pilot 10 s): UTC, CPU %, RAM used/total GB, GPU util %, VRAM MB, GPU power W (blank without `nvidia-smi`) |
| `summary.json` | written when the run ends (below) |
| `phases.tsv`, `results.tsv` | the units and the arena results the summary is built from |
| `meta.json`, `pid`, `exit_code`, `end_utc`, `machine.json`, `outputs.txt` | bookkeeping; `outputs.txt` lists the files a full run must produce |

`summary.json`: `step`, `mode`, `start_utc`, `end_utc`, `duration_s`,
`exit_code`, `state`, `units` and `phases` (per phase: unit, units done, seconds,
seconds per unit, full units, the projected full seconds, mean CPU, mean GPU
util, peak RAM and VRAM *within that phase*), `projected_full` (pilot only),
`results` (arena Elo, CI, pairs), `resources` (means and maxima over the whole
run), `machine` (CPU model, logical cores, RAM, GPU, git commit), `flags`.

### Reading a pilot

The pilot's `PROJECTION: full run ~ X h` line (and `status`) is, per phase,
`full units / pilot units x pilot seconds`, corrected where the pilot
under-fills the machine, then summed. Units: arena = pairs (the panel: pairs x
knodes).
Read it with these caveats in mind (all in the stated direction):

- **Arena concurrency.** An arena plays one pair per worker thread. A pilot with
  fewer pairs than `--threads` leaves threads idle; the projection corrects by
  `min(threads, pairs)`, but a small pilot still overestimates the tail.
- **Long trees.** A 750k-simulation search is slower per node than the pilot's
  small ones (cache misses); the projection of those cells is a lower bound. The
  panel's 64k and 512k budgets are *extrapolated* from the pilot's 1k/8k at equal
  cost per node, and their RAM is not exercised: one game holds two trees, about
  `2 x nodes x 9 x 72 B` (512k: ~0.7 GB, 750k: ~1 GB, 1.5M: ~2 GB per game).
- **Portrait.** The pilot plays the first rival only; the full run plays all of
  them (`ab-classic` and `ab-nnue` use their whole clock like `az` does).

### What to tune from the pilot

| Pilot says | Do |
| --- | --- |
| Fixed-node arena phase, mean CPU < 60 % (`FLAG`) | raise `THREADS_ARENA` (or `THREADS_PANEL`) in `config.sh` |
| RAM peak > 85-90 % of total | lower threads of the heaviest phase (`THREADS_ARENA_LONG` for the 750k cells, `THREADS_PANEL`) |
| Clock phase mean CPU > 90 % (`FLAG`) | lower `THREADS_CLOCK`; the result would not be trustworthy under a clock |
| Projection beyond what you want to spend | shrink pairs in `config.sh` (`PAIRS_*`, `PANEL_PAIRS`) and say so in the record, or drop a cell (`CELLS=` in `confirm-4.7`) |

## 3. The order, and what each step costs

Order of roadmap §10: 3.14 (step 1), 3.15/3.18 (step 2), 3.8 (step 3) and 3.11
(step 6, with 3.16) are done (2026-10-06). **Cut 2026-10-07** (Gonza: shorten
the remaining ~3 days without losing quality): steps 7, 8 and 11 were reduced,
and the terminal-value decision (roadmap 1.14, step 12) was added. The
estimates below are arithmetic from the earlier logs (per-game cost x pairs /
threads), **not** measurements; the pilot replaces them.

| # | Step | Roadmap | Kind | Rough full cost |
| --- | --- | --- | --- | --- |
| 0 | `build` | all | build | minutes |
| 7 | `panel-1.11` | 1.11 | round robin at four budgets + joint rating; budgets >= 64000 only the champion lineage (6 pairings each) | ~15 h of the remainder (512k: 6 pairings x ~2 h; the ~20 h first projected became ~80 h with all 28 pairings per budget) |
| 8 | `confirm-4.7` | 4.7 | two fixed-node cells at 180k and 750k (`cell11` dropped 2026-10-07: it was ~20 h) | done 2026-10-07: +68.0 [+32.7, +104.8] at 180k, +59.6 [+18.4, +102.6] at 750k (`experiments/log/2026-10-07-roadmap-4.7-confirmation.md`) |
| 9 | `cell-3.6` | 3.6 | movetime=1600, **machine alone** | done 2026-10-06 (4.5 h) |
| 10 | `portrait-1.12` | 1.12 (4.6 cells) | book, portrait, ab-nnue trigger, **machine alone** | done 2026-10-07 (10.9 h) |
| 11 | `threads-4.3` | 4.3 | TKN-exactness check, bench, `m1000-t8` and `m100-t8` cells, cap at 10 s, **machine alone** (`CELLS="sanity bench m1000-t8 m100-t8 cap-t8"`) | ~8 h (was ~21 h with the 2- and 4-thread cells) |
| 12 | terminal value (run by hand) | 1.14 | result vs margin at `movetime=100`, **machine alone** | done 2026-10-07: +22.0 [+7.8, +36.3], adopted (`experiments/log/2026-10-07-mcts-terminal-value-screen.md`) |

Steps 7-12 depend on nothing before them except `PANEL_EXTRA_NETS` (the
winners join the panel); the fixed-node long cells of 4.7 can run beside
other fixed-node work (§6).

## 4. The steps

**Use `--bg` for any pilot you expect to take longer than ~8 minutes** (the tool
timeout is 10): `confirm-4.7` (~45 min), `portrait-1.12` (~15 min), `threads-4.3` (~40 min) and
`cell-3.6`. Then poll `status`.

For every step: `pilot`, `full`, then `status`. All commands are
`experiments/batch/batch.sh <step> <mode>`; defaults and every knob are in
`experiments/batch/config.sh`. Result names are
`experiments/results/<BATCH_DATE>-fb-<what>.json` (`BATCH_DATE` is pinned in
`experiments/batch/runs/BATCH_DATE` at the first run so that a resume the next
day finds its files); nets are `data/nets/kazakh/fb<item>-<what>.safetensors`
Seeds are `1048576*K`, `K` in `config.sh` (`SEEDK_*`, 6000+, reserved for this
batch; `panel.sh` uses 6100+).

### 0. `build`

`cargo build --release -p tk-arena-cli` and `uv sync` in `python/plots`. Pilot =
full. No GPU is needed by any remaining step. Binaries are found under `${CARGO_TARGET_DIR:-./target}/release`.

### 1. Roadmap 3.14 (done)

Ran on 2026-10-06 as `screen-3.14`: one generation warm-started from
`v35b-gen75` with the margin-loss preset beat the same generation with the v35b
loss by +18.3 [+5.7, +30.9] (1,200 pairs, `nodes=1000`, screening scale,
balanced suite; `experiments/log/2026-10-06-roadmap-3.14-margin-loss.md`). The
step and its switches (`--margin-scale`, `--margin-huber`, `--select-on`) were
deleted (ADR 0021 D7); the preset (margin scale 12, Huber, `w_margin` 0.2,
selection on policy + value) is now `train_az.py`'s only behaviour. Step
numbers below are kept so that citations hold.

### 2. Roadmap 3.15 and 3.18 (done)

Ran on 2026-10-06 as `screen-3.15-3.18`, three one-generation warm starts
screened at `nodes=1000` (600 pairs each, balanced suite). 3.18 (illegal pits
masked out of the policy loss) was not worse, -0.6 [-16.7, +15.5], and is now
`train_az.py`'s only behaviour. 3.15 (`--late-keep 0.5` at equal samples) tied,
+0.6 [-16.3, +17.4], at twice the training time: not adopted, and it does not
ride along in step 6. The step, `--mask-illegal-policy`, `--late-keep`,
`--late-ply` and `LATEKEEP_EPOCH_SCALE` were deleted (ADR 0021 D7); record
`experiments/log/2026-10-06-roadmap-3.15-3.18-screens.md`.

### 3. Roadmap 3.8 (done)

Ran on 2026-10-06 as `3.8-data`, `3.8-train` and `3.8-match`. Four generations
of 18,000 games by `v35b-gen75` (rows 1,924,626 / 1,926,292 / 1,929,426 /
1,921,515), then two cold trainings on equal data budgets, 407-wide
(`fb38-new407`) against 237-wide (`fb38-control237`). The 407 net won by
+167.3 [+145.9, +190.0] at `nodes=1000` and +182.8 [+162.0, +205.0] at
`movetime=100` (machine alone), 600 pairs each, balanced suite, fixed N,
decision. The 407-wide input is adopted: the three steps, their config
and the training-side 237 paths were deleted (ADR 0021 D7); `tk-net`'s 237 inference stays while the panel nets
and the bot net are 237 (deferred deletion). `fb38-new407` is in
`PANEL_EXTRA_NETS`. Record:
`experiments/log/2026-10-06-roadmap-3.8-move-features.md`. Step numbers are
kept so that citations hold.

### Champion decision (done, twice on 2026-10-06)

`v35c-gen115` (237 wide, campaign v35c, generations 96-115) beat `v35b-gen75`
by +62.3 [+44.0, +81.0] at `movetime=100`, both with tablebases, balanced suite,
600 pairs, fixed N, machine alone. Record:
`experiments/log/2026-10-06-champion-v35c-gen115.md`. The same day
**`fb311c-gen10`** (407 wide, step 6's control campaign) beat `v35c-gen115` by
+197.9 [+177.1, +220.0] under the same protocol and is the champion now:
`NET_CHAMPION` in `config.sh` points at it, and steps 8 and 10 use it. Record:
`experiments/log/2026-10-06-champion-fb311c-gen10.md`.

### 6. `3.11-campaigns` (roadmap 3.11, with 3.16) — done

Ran on 2026-10-06 (run directory `experiments/batch/runs/3.11-campaigns/`). Two
10-generation campaigns from `fb38-new407`, 18,000 games at 128 simulations per
generation: the control (the current recipe, window 4, v34/v35b asymmetric
gate) and the treatment (the 3.11 preset with 3.16's replay ratio). The preset
lost at equal generations, −31.6 [−49.5, −14.0], and tied at equal machine
time, −4.6 [−21.9, +12.6] (`nodes=1000`, 600 pairs, screening scale), so it is
not adopted: `window.py`, `TRAIN_FROM`, `--samples-per-new-row`, the step and
its config were deleted (ADR 0021 D7). The control's last net `fb311c-gen10` is
the champion. Record: `experiments/log/2026-10-06-roadmap-3.11-campaign-preset.md`.
Step numbers are kept so that citations hold.

### 7. `panel-1.11` (roadmap 1.11)

- **Done 2026-10-08.** The step ran over five relaunches as nets were added
  (`experiments/batch/runs/panel-1.11/`: pilot `pilot-20261005T231606Z`; full
  `full-20261005T232057Z`, `full-20261006T033607Z`, `full-20261006T100537Z`
  stopped by hand, exit 143; `full-20261007T092804Z` and
  `full-20261007T143631Z` finished, exit 0, the last 35,461 s with all four
  budgets). 72 result files `experiments/results/2026-10-05-panel-*.json`;
  binary built at 952a23f (pre-#58, pre-1.14). Verdict: the same ranking at
  every budget and the champion's lead over `v35c-gen115` holds (+187 / +202 /
  +242 / +238 at 1k / 8k / 64k / 512k). Record:
  `experiments/log/2026-10-08-roadmap-1.11-panel.md`; the joint rating tables
  are `experiments/log/2026-10-05-panel.md`. The paragraphs below describe
  the step as designed and cut.

- **Measures.** `experiments/panel.sh` over `PANEL_NETS` + `PANEL_EXTRA_NETS`
  (`v34-gen60`, `v33-gen30`, `v31-mix075`, `az-p7-gen6`, `v35b-gen75`, plus the
  batch's winners: `v35c-gen115`, `fb38-new407` and `fb311c-gen10` are in
  `PANEL_EXTRA_NETS`): a round robin at `nodes=1000/8000/64000/512000` with
  `600/300/150/50` pairs per pairing on the suite, fixed N, no `--sprt`, then the
  joint rating (`python/plots/joint_rating.py`) written to
  `experiments/log/<date>-panel.md`. Fixed nodes: shares the machine.
- **Cut 2026-10-07.** With 8 nets a budget has 28 pairings and a 512k pairing
  costs ~2 h, so the remainder was ~80 h, not the ~20 h projected earlier.
  Budgets >= `PANEL_LONG_FROM` (64000) play only `PANEL_NETS_LONG` (the
  champion lineage `v34-gen60`, `v35b-gen75`, `v35c-gen115`, `fb311c-gen10`;
  6 pairings per budget); 1000 and 8000 keep all 8 nets. Resume skips
  existing result files by name; the new seed formula equals the old one for a
  fixed net list, but about half of the 1k/8k files carry seeds of the shorter
  6- and 7-net lists they were played with (and at 1000 two pairings share
  K=6106); the results stay valid as fixed-N matches (checked for `v34-gen60`
  vs `v35b-gen75` and vs `v35c-gen115` at 64000). The 64000 results played before the cut outside
  the lineage (`v34-gen60` vs `az-p7-gen6`, `fb38-new407`, `v31-mix075`,
  `v33-gen30`) stay on disk but out of the joint rating. Why: 1.11 asks
  whether the ranking changes with the budget; the older nets are rated at 1k
  and 8k. A later winner must join `PANEL_NETS_LONG` as well to be rated at
  64k/512k.
- **Pilot.** `1000 8000` budgets with `10 5` pairs per pairing; the other two
  budgets are extrapolated in the projection (with the lineage's 6 pairings).
- **Full run.** Resumable: a finished match is skipped. To add a net to
  `PANEL_EXTRA_NETS`, relaunch: only the new pairings play (`FORCE=1`, since
  the last run finished).
- **Result feeds.** Roadmap 1.11 (done when the older nets are rated jointly at
  1k/8k and the lineage at all four budgets); the table goes into `ELO.md`. Joint ratings are per opening
  set x control and never chained across them (ADR 0019 addendum 2026-09-28).

### 8. `confirm-4.7` (roadmap 4.7 and 1.1; fixed nodes, RAM-bound)

- **Cut 2026-10-07: `cell11` is dropped.** It was the 1.1 750k cell re-run
  with `az-p7-gen6` (~20 h at 100 pairs): it measures an obsolete 237 net, and
  the champion's long-budget behaviour comes from `c750k`. A watcher,
  `experiments/batch/runs/confirm-4.7/stop-after-c750k.sh`, stops the step once
  the `c750k` result exists. Roadmap 1.1: re-measure the node-doubling curve
  with the current champion later (pending). **Done 2026-10-07 (decision):**
  `c180k` +68.0 [+32.7, +104.8] (150 pairs), `c750k` +59.6 [+18.4, +102.6]
  (100 pairs), binary `target/post58` built at 9072bd0 (includes #57 threads
  and #58's in-tree repetition fix); `c_base = 2000` stays. Record:
  `experiments/log/2026-10-07-roadmap-4.7-confirmation.md`. The cell and its tooling (`NET_1_1`,
  `PAIRS_1_1_750K`, `CELL11_C_BASE`, `SEEDK_1_1`) were deleted (ADR 0021 D7).
- **Measures.** `CELLS="c180k c750k"` (the default):
  `c180k` and `c750k`: `az:net=fb311c-gen10,c_base=2000` vs `c_base=1e12` (the
  constant coefficient: huge `c_base` makes the schedule vanish, the test
  `puct_huge_c_base_matches_the_constant_coefficient`) at `nodes=180000` and
  `nodes=750000`, balanced suite, 150 and 100 pairs (assumed, see §8);
  threads: `THREADS_ARENA` for 180k, `THREADS_ARENA_LONG` (6) for 750k (a game
  holds two trees of up to 1 GiB).
- **Pilot.** As many pairs as threads (`PILOT_PAIRS_MID` = `THREADS_ARENA`,
  `PILOT_PAIRS_LONG` = `THREADS_ARENA_LONG`), so the pilot measures the full
  concurrency's RAM and CPU; a pair takes ~15 min at 750k, so the pilot is ~25-40 min
  wall (use `--bg`, or `CELLS="c180k"` for a quick one).
- **Read the pilot.** Peak RAM against 16 GB: 6 games x ~1.5-2 GB is the limit
  for `THREADS_ARENA_LONG`.
- **Result feeds.** 4.7 (`c_base = 2000` stays iff it still wins or ties at the
  long budgets; if it loses, the default goes back and the schedule code is
  deleted) (roadmap 1.1's 750k cell is dropped, see the cut above).

### 9. `cell-3.6` (roadmap 3.6) — done 2026-10-06

Ran 2026-10-06 (4.5 h, machine alone, no forfeits; `tk-arena-cli` at 952a23f, pre-#58): `v36-res3-w10` vs
`v36-mlp256x2-w10`, suite, `movetime=1600`, 300 pairs, **+8.7 [−16.5, +33.9]**,
pentanomial [52, 24, 139, 27, 58]. A tie: with the screen's −10.4 at 100 ms and
+43.7 at fixed nodes, the gap narrows and turns positive with time. Nothing
deleted. Record: `experiments/log/2026-10-07-roadmap-3.6-movetime1600.md`.

### 10. `portrait-1.12` (roadmap 1.12) — done 2026-10-07

Ran 2026-10-06/07 (10.9 h, machine alone, peak RAM 13.4 of 15.3 GB). **7 timeout
forfeits, all in the 5 s run** (none at 100 ms or 1 s): 4 by the champion and 2 by
the bare champion in their row (the −6.9 includes 6 forfeits), 1 by the champion
against `ab-classic` (one of its 2 losses there). Probable cause: RAM near the
limit with eight concurrent clocked pairs.
Record: `experiments/log/2026-10-07-roadmap-1.12-book-and-portrait.md`.

- **Book:** `az:net,tb,book` vs `az:net,tb`, `--opening-plies 0`, `movetime=100`,
  200 pairs: **−292.9 [−339.3, −253.8]**. The 1000 ms leg was dropped (its pilot
  lost 8 pairs of 8). The book is harmful; the champion plays without it.
- **Change of protocol (2026-10-06, after the 100 ms leg):** the portrait's
  champion is `az:net,tb` (no book) on the balanced suite, not `--opening-plies 0`;
  `steps/portrait-1.12.sh` and `config.sh` (`PAIRS_BOOK_1000` removed) changed
  accordingly. The book-100 leg was run by hand with the step's exact arguments.
- **Portrait** (200/100/50 pairs at 100/1000/5000 ms): `ab-nnue` +699.6 / +655.0
  and `ab-classic` +627.6 / +636.3 at 100 ms / 1 s; at 5 s no losses to `ab-nnue`
  (99-1-0) and 2 to `ab-classic` (97-1-2, one a timeout), no finite estimate; the
  champion's tablebases are worth +22.6 [−1.3, +46.7] / −1.7 / −6.9.
- **`ab-nnue` trigger: not fired.** +636.4 [+575.1, +729.3] at 100 ms, +683.5
  [+616.1, +792.4] at 20 ms (300 pairs each); the `ab-nnue` line stays parked.

### 11. `threads-4.3` (roadmap 4.3, machine alone)

- **Measures.** `az:net=fb311c-gen10,tb=<TB_DIR>,threads=N` (`NET_CHAMPION`, the
  tablebases as the champion is deployed and as `portrait-1.12` plays, no book)
  against the same with `threads=1`, balanced suite, fixed pairs, no `--sprt`; A is
  the threaded side. Each helper thread owns its own tablebase probe, so the
  sanity cell also covers threaded probe determinism and the pilot shows the real
  RAM. `CELLS=` picks which run (default all):

  | Cell | What | Pairs | Seed |
  | --- | --- | ---: | --- |
  | `sanity` | `threads=8` vs `threads=1` at `nodes=8600`, `--threads 4`, **and** the reference `threads=1` vs `threads=1` with the same seed, pairs and nodes (result `…-sanity-t1-vs-t1-…`). The two TKN files must be **identical** once the `[White `, `[Black ` and `[Event ` lines are stripped (the step fails otherwise). Not an even score: each of the four seats of a pair has its own seed, so pairs are not mirrors; reusing K `6080` for the reference is deliberate | 20 | `6080` |
  | `bench` | `cargo bench -p tk-benches --bench mcts -- mcts_gumbel_threads` (1/2/4/8/16 threads at 20k simulations, fresh and reused tree; the full run adds the `mcts_gumbel_threads_200k` group, with `TK_BENCH_NET` set to the champion). Output in `<run dir>/bench-mcts_gumbel_threads.txt`; the cell fails if a group printed `SKIPPED` (the net did not load) | - | - |
  | `m1000-t8` | `threads=8` vs `threads=1` at `movetime=1000`, one game at a time (`THREADS_43_ARENA=1`) | 100 | `6083` |
  | `m100-t8` | `threads=8` vs `threads=1` at `movetime=100` (dispatch overhead at a short control) | 200 | `6084` |
  | `cap-t8` | `tk-engine` over TKP (`NetFile` = champion, `TbPath` = `TB_DIR`, `Threads 8`), `go movetime 10000` on the start position and on 4 evenly spread positions of the balanced suite (the pilot: the start position only, `CAP_43_*` in `config.sh`). Every `info` line and the `bestmove` go to `<run dir>/cap-t8/`, with a `summary.txt` of the last reported nodes and time. The engine reports no tree size, so the size is estimated as nodes × 9 × 72 bytes against the 1 GiB cap (`CLAUDE.md`); the cap binds at about 1.66 M simulations. Feeds plan §5, option E. About one minute per position | - | - |

- **Cut 2026-10-07: `CELLS="sanity bench m1000-t8 m100-t8 cap-t8"`.** The
  `m1000-t2` and `m1000-t4` cells are dropped and deleted from the tooling
  (ADR 0021 D7): 8 threads is what would be deployed, and the bench gives the
  scaling curve. ~21 h becomes ~8 h. This is the decided protocol.
- **Machine alone for the whole step** (`STEP_CLOCK=1`: the batch library has one
  clock flag per step, not per cell), though only `bench` and the four clock cells
  need it; `sanity` is fixed nodes. Do not raise `THREADS_43_ARENA` above 1
  unless you know why: concurrent games steal the cores being measured, and the
  `N`-thread side must have `N` cores to itself.
- **Cost, about 8 h with the cut cells** (arithmetic from earlier logs, not a
  measurement; ~21 h with all three `movetime=1000` cells): a 100-pair
  `movetime=1000` cell is ~200 games of ~2 minutes each at one arena thread,
  ~6.5 h, plus ~0.7 h for `m100-t8`, the sanity cell, the bench and `cap-t8`
  (~5 minutes). A killed arena cell
  resumes from its journal (§7).
- **Pilot** (`--bg`, ~40 min): 2 pairs per clock cell (`PILOT_PAIRS_43`, ~8
  minutes each), 2 pairs of `sanity` (and of its reference), the bench reduced
  to the 1 and 4 thread ids at 20k, and `cap-t8` on the start position only.
  It checks that `sanity` is TKN-identical to the reference, that the clock cells
  play with no forfeit, and the RAM of a threaded game. Read the projection
  before launching the full run: with 8 threads on a box with fewer than 8
  free cores the cell is meaningless, and the CLI says so with its
  oversubscription warning.
- **Result feeds.** Roadmap 4.3 (the only item left in it). Two numbers per
  thread count: the bench's speedup (fresh and reused tree, 20k and 200k)
  against the plan §2.5 ceiling (≈ 1.72 / 2.55 / 3.19× at 2 / 4 / 8 threads),
  with the 1-thread forest within ±2 % of `main`; and the Elo of `threads=N`
  over `threads=1` at equal clock. Whether 4 → 8 threads is flat is decided by
  the **bench alone**: open a roadmap §4 follow-up (leaf-parallel with virtual
  loss, or cross-round pipelining; plan §2.5) iff the bench's 8-thread speedup
  is ≤ 1.15× the 4-thread one. The `movetime=1000` cell plays 100 pairs
  (about ±35 Elo) and measures the 8-thread gain over 1 thread; with only the
  t8 cell run, there is no t4-vs-t8 Elo comparison. `cap-t8` feeds plan §5, option E (whether and when
  the 1 GiB cap binds at 8 threads).
- **Record.** `experiments/log/<date>-roadmap-4.3-threads.md` (the
  experiment-runner; the bench through the perf-optimizer), the `experiments/ELO.md`
  row, the `mcts_gumbel_threads` table in `benches/RESULTS.md`, an ADR 0016
  addendum, roadmap 4.3 closed, and CLAUDE.md's `threads=N` gotcha updated.
  Result files: `experiments/results/<BATCH_DATE>-fb-4.3-*.json`.
- **If `sanity` is not exact** (its TKN differs from the `t1-vs-t1`
  reference). The step has already failed, and that is a bug in the threaded
  search, not noise. Record **no** Elo, not even from clock cells that ran
  before it in an earlier run. Keep both result JSON/TKN files, find the first
  differing game in the diff printed in `run.log`, hand it to `bug-hunter`, fix
  it, and re-run only that cell (`FORCE=1 CELLS=sanity`). The clock cells mean
  nothing until it is exact.

### 12. Terminal value (roadmap 1.14) — done 2026-10-07

Run by hand (no `batch.sh` step), machine alone, 14:00-14:36 UTC: valuing a
real MCTS terminal as the game result (+1/-1/0) over `margin / 162`, `fb311c-gen10`
with tablebases, `--tc movetime=100`, balanced suite, 600 pairs, 8 threads, fixed
N, no `--sprt`: **+22.0 [+7.8, +36.3]**, pentanomial [53, 31, 392, 35, 89]
(screening at `nodes=1000`: +13.9 [−0.1, +27.9]). Adopted: the margin path and
the `terminal=` option are deleted, so nothing is left to run. Self-play data
from now on carries result-valued terminals. Record:
`experiments/log/2026-10-07-mcts-terminal-value-screen.md`.

## 5. Between steps: the only edits

No edit is pending: the remaining steps need none between them. A new
candidate net joins `PANEL_EXTRA_NETS` in `experiments/batch/config.sh`
(commit with the record).

After every result, and before the next step: write the record (below), delete
the loser, commit.

**Recording** (CLAUDE.md "How work flows" §5-6, through `experiment-runner` and
`docs-writer`): `experiments/log/<YYYY-MM-DD>-<what>.md` with the command lines
(from `command.txt`), the pentanomial and Elo with CI, the machine state (idle
or shared) and the run directory; the row in `experiments/ELO.md`'s index;
the roadmap entry (remove or update); an ADR addendum when a decision changes
the code; `CLAUDE.md` gotchas if a default changed; and delete what lost, in the
same commit (ADR 0021 D7). Every number says whether it is a decision, a
screening, loaded or idle (CLAUDE.md "Mandates").

## 6. Sharing the machine

Fixed-node work is immune to load (ADR 0019 addenda): it can share the machine
with compiling and other fixed-node work. Anything under a clock, and benches, get
the machine alone.

| Step | Under a clock? | May run beside |
| --- | --- | --- |
| `build` | no | anything (but not during a clock step) |
| `panel-1.11`, `confirm-4.7` | no (nodes) | other fixed-node work; **not** both memory-heavy cells together: `c750k` holds up to ~12 GB at 6 threads and the panel's 512k budget ~8 GB |
| `cell-3.6`, `portrait-1.12`, `threads-4.3`, the terminal-value decision (step 12) | **yes** | **nothing**: idle check at start, and while one runs no other batch step starts (and a clock step refuses to start while one runs) |

The launcher enforces the clock rules (refuses a clock step if anything else of
the batch or any `tk-arena-cli` runs, and any step while
a clock step is going). It only *warns* when a fixed-node step starts beside
other batch tools: the CPU is shared, so lower `THREADS_*` when you stack them
(the sum of the threads should stay near 16). On Windows the monitor itself runs two short PowerShell/`nvidia-smi` calls per
sample (every 30 s), a small periodic load during clock steps; say so in the
record of a clock measurement. Check "idle" by load, never by a list of process names
(CLAUDE.md): `status` and the pilot's `monitor.csv` give the load of the run; the
check itself reads `LoadPercentage` three times.

## 7. Resuming

A full run killed by a reboot, a sleep, `batch.sh <step> stop` or a rate limit
leaves `exit_code` (143/130, or nothing after a power loss: `status` then says
`dead`). Relaunch with the same command (`batch.sh <step> full`); finished work
is skipped:

| Step | What is skipped |
| --- | --- |
| arena matches (all) | a result JSON already in `experiments/results/` **whose agents, time control, pairs and seed are the requested ones** (else the launch refuses, naming the difference). A killed arena cell resumes from its journal (`experiments/results/<name>.journal.<k>`, `k = 0` for a match, one block per finished pair, replayed when the identical command is rerun; deleted once the JSON and TKN are written), so a killed long match (`c750k`) loses at most the pairs in flight |
| `panel-1.11` | finished matches (`panel.sh`); the joint rating is refit at the end |

`batch.sh <step> full` refuses when the last full run of that step finished OK
(`FORCE=1` overrides, e.g. to add nets to the panel) or when it is still running.
The result-file date is pinned in `experiments/batch/runs/BATCH_DATE`, so a resume
after midnight finds its files; delete that file to start a new batch.

## 8. Assumptions (the protocol details the records do not fix)

These are choices made when the tooling was written; each is a line in
`config.sh` or the step header, and any can be changed there:

1. **4.7 pairs:** 150 pairs at 180k, 100 at 750k (the 2026-09-28 log gives the
   64k cell's 150 only); the "constant coefficient" arm is `c_base=1e12`.
2. **1.1 cell:** dropped 2026-10-07 (it would have been `az-p7-gen6`, with
   tablebases, `--opening-plies 8`, as the 2026-09-25 protocol); the curve is
   to be re-measured with the current champion later.
3. **3.6 cell:** 300 pairs, `THREADS_CLOCK` threads, no tablebases (the size
   screen's clock rows were on the suite without them).
4. **1.12:** pairs 200/100/50 at 100/1000/5000 ms; the panel at 1000/5000 ms is the
   bare champion, `ab-nnue` and `ab-classic`; rivals play without tablebases or
   book; the book was tested at 100 ms only, with `--opening-plies 0`, and the
   portrait itself plays the balanced suite with no book (changed 2026-10-06,
   see step 10); `ab-nnue` trigger on the balanced suite with bare agents,
   300 pairs.
5. **Panel threads:** 12 (`panel.sh` default 16), for RAM headroom at 512k.
   **Panel nets:** all 8 below 64000 nodes, the 4-net champion lineage from
   there (2026-10-07); the older nets are rated at 1k/8k only.
6. **Pilot pairs** equal the threads of the phase (`PILOT_PAIRS_*` in
    `config.sh`), except the panel (10/5).
7. **Threads 4.3 cells:** `sanity bench m1000-t8 m100-t8 cap-t8` (2026-10-07).

## 9. When something goes wrong

- *"machine not idle"*: read the three CPU readings it prints; close browsers,
  other agent sessions, OneDrive/WARP sync; a stuck `yes.exe`-like process is
  found by load, not by name.
- *"missing binary"*: run the `cargo build --release ...` line it prints (or
  `batch.sh build full`).
- *A run is `dead`*: relaunch (§7). *A run is `failed`*: `tail -n 50 run.log`;
  the failing command is the last `+ ...` line of `command.txt`.
- A result that looks wrong (a forfeit count, an Elo of `inf`): it goes to
  `bug-hunter`, not into a record.
