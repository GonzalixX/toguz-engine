# Plan: the final measurement batch on the training machine

Written 2026-10-05. The batch is the list at the top of `docs/roadmap.md` §10
("The final measurement batch"): the confirming runs that several closings left
for the one machine with the GPU, the datasets and the tablebases. This file is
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
| Branch with the batch code (`final-batch-runbook`, or `main` once merged) | roadmap 3.11, 3.16 code and this tooling | `git log --oneline -3` |
| Windows 11, Git Bash, `python` 3 and `uv` on `PATH`, Rust toolchain | the scripts and `train_az.py` | `python --version; uv --version; cargo --version` |
| NVIDIA GPU with a working CUDA torch | training; the trainings **refuse** a CPU run unless `ALLOW_CPU=1` | `nvidia-smi`; `batch.sh build full` prints `cuda available: True` |
| Tablebases `data/tablebases/kazakh` (`s = 0..7`) | 1.12, the 1.1 cell, `TB=` screens | `ls data/tablebases/kazakh` |
| Nets in `data/nets/kazakh/`: `v35c-gen115` (champion, `NET_CHAMPION`), `fb38-new407` (seeds 3.11), `v35b-gen75`, `v34-gen60`, `v33-gen30`, `v31-mix075`, `az-p7-gen6`, `nnue-v3`; for 3.6 `v36-res3-w10` and `v36-mlp256x2-w10` | panel, 4.7, 1.12, 3.6 | each step's preflight lists what is missing |
| Opening suite `data/openings/kazakh-balanced-600.txt` and book `data/books/kazakh-az-gen7-book-fixed.tkb` | every arena step, 1.12 | tracked in git |
| Free disk: ~60 GB for 3.11 (a 407-wide generation is ~3.2 GB) | the datasets | `df -h .` (preflight also checks) |
| Laptop on AC, sleep disabled (`powercfg /change standby-timeout-ac 0`) | a sleep stops the run and wrecks a clock measurement | Windows power settings |

`v36-res3-w10` and `v36-mlp256x2-w10` are not versioned (the 2026-09-28 size
screen, `experiments/log/2026-09-28-roadmap-3.5-v35-and-size-screen.md`); if they
are not on the machine, `cell-3.6` fails its preflight naming them, and they
have to be retrained as that log describes (24 epochs, cosine, value mix 0.75,
from scratch on v34's generations 51-60) or the cell dropped.

Everything tunable lives in `experiments/batch/config.sh` (every value is
`VAR=${VAR:-default}`, so an environment variable overrides it for one run).
**Never edit anything else to tune a run.** The only edits the AI makes between
steps are the decision edits of §5 (`TRAIN_BASE_ARGS`, `PANEL_EXTRA_NETS`), committed together with the record of the decision.

## 2. How a step runs

Every step has the same shape, and the same three views.

1. **Pilot** (`batch.sh <step> pilot`). A few minutes of the real commands at
   small scale. It checks that everything works (binaries, files, GPU, caps) and
   measures the cost per unit and the resource use, so that you can *project* the
   full duration and see whether the machine is used well. Pilots write nothing
   into `data/nets`, `data/datasets`, `experiments/results` or `experiments/`:
   their files go to `data/pilot/` and to the run directory. The one exception is
   the `3.11-campaigns` pilot, which the campaign script makes write there, so
   the step moves or deletes those files when it ends, also when it fails. A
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
knodes); training = weighted row-epochs (training rows plus 2/3 of a validation
row, per epoch) plus the start-up time measured separately; self-play = games.
Read it with these caveats in mind (all in the stated direction):

- **Arena concurrency.** An arena plays one pair per worker thread. A pilot with
  fewer pairs than `--threads` leaves threads idle; the projection corrects by
  `min(threads, pairs)`, but a small pilot still overestimates the tail.
- **Long trees.** A 750k-simulation search is slower per node than the pilot's
  small ones (cache misses); the projection of those cells is a lower bound. The
  panel's 64k and 512k budgets are *extrapolated* from the pilot's 1k/8k at equal
  cost per node, and their RAM is not exercised: one game holds two trees, about
  `2 x nodes x 9 x 72 B` (512k: ~0.7 GB, 750k: ~1 GB, 1.5M: ~2 GB per game).
- **Campaigns.** The pilot runs one generation at 300 games with a tiny window;
  the training projection rescales to a 4-generation window of
  `CAMPAIGN_ROWS_PER_GEN` rows, and the gate to `CAMPAIGN_GATE_PAIRS_EXPECTED`.
  The treatment's growing window makes its training projection a lower bound.
- **Portrait.** The pilot plays the first rival only; the full run plays all of
  them (`ab-classic` and `ab-nnue` use their whole clock like `az` does).

### What to tune from the pilot

| Pilot says | Do |
| --- | --- |
| Fixed-node arena phase, mean CPU < 60 % (`FLAG`) | raise `THREADS_ARENA` (or `THREADS_PANEL`) in `config.sh` |
| RAM peak > 85-90 % of total | lower threads of the heaviest phase (`THREADS_ARENA_LONG` for the 750k cells, `THREADS_PANEL`, `THREADS_SELFPLAY`) |
| Self-play mean CPU < 60 % | raise `THREADS_SELFPLAY` |
| Training mean GPU util < 50 % (`FLAG`) | data-loading bottleneck: check `run.log` for `device: cuda`, that the datasets are on the SSD and nothing else is reading the disk; do not launch the full run until understood |
| "trained on cpu, not on the GPU" | the GPU stack is broken (`batch.sh build full`, `nvidia-smi`); never `ALLOW_CPU=1` for a real run |
| Clock phase mean CPU > 90 % (`FLAG`) | lower `THREADS_CLOCK`; the result would not be trustworthy under a clock |
| Projection beyond what you want to spend | shrink pairs in `config.sh` (`PAIRS_*`, `PANEL_PAIRS`, `CAMPAIGN_GENS`) and say so in the record, or drop a cell (`CELLS=` in `confirm-4.7`) |

## 3. The order, and what each step costs

Order of roadmap §10: 3.14 (step 1), 3.15/3.18 (step 2) and 3.8 (step 3) are
done (2026-10-06), then the 3.11 campaign with 3.16 inside it. The estimates below are
arithmetic from the earlier logs (per-game cost x pairs / threads), **not**
measurements; the pilot replaces them.

| # | Step | Roadmap | Kind | Rough full cost |
| --- | --- | --- | --- | --- |
| 0 | `build` | all | build | minutes |
| 6 | `3.11-campaigns` | 3.11, 3.16 | 2 campaigns x G generations + end match | ~5-6 h |
| 7 | `panel-1.11` | 1.11 | round robin at four budgets + joint rating | ~15-20 h (the 512k budget is two thirds) |
| 8 | `confirm-4.7` | 4.7, 1.1 | three fixed-node cells at 180k-1.5M | ~35 h (cell11 alone ~25 h) |
| 9 | `cell-3.6` | 3.6 | movetime=1600, **machine alone** | ~4 h |
| 10 | `portrait-1.12` | 1.12 (4.6 cells) | book, portrait, ab-nnue trigger, **machine alone** | ~11 h |

Steps 0 and 6 are sequential by dependency (the campaigns read `build`'s
binaries and `SEED_NET_311`). Steps 7-10 depend on nothing before them except
`PANEL_EXTRA_NETS` (the winners join the panel), so run the panel after the
decision of 3.11 if you want its winner in it; the fixed-node long cells of 4.7 can run beside
training (§6).

## 4. The steps

**Use `--bg` for any pilot you expect to take longer than ~8 minutes** (the tool
timeout is 10): `confirm-4.7` (~45 min), `portrait-1.12` (~15 min), the 3.11
pilot at real scale and `cell-3.6`. Then poll `status`.

For every step: `pilot`, `full`, then `status`. All commands are
`experiments/batch/batch.sh <step> <mode>`; defaults and every knob are in
`experiments/batch/config.sh`. Result names are
`experiments/results/<BATCH_DATE>-fb-<what>.json` (`BATCH_DATE` is pinned in
`experiments/batch/runs/BATCH_DATE` at the first run so that a resume the next
day finds its files); nets are `data/nets/kazakh/fb<item>-<what>.safetensors`
(no dots in the name: `train_az.py` derives its output paths with `with_suffix`).
Seeds are `1048576*K`, `K` in `config.sh` (`SEEDK_*`, 6000+, reserved for this
batch; `panel.sh` uses 6100+).

### 0. `build`

`cargo build --release -p tk-arena-cli -p tk-selfplay`, `uv sync` in
`python/az` and `python/plots`, then prints `nvidia-smi -L` and torch's CUDA
status. Pilot = full. Read the last lines: `cuda available: True` and the GPU
name. Binaries are found under `${CARGO_TARGET_DIR:-./target}/release`.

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
and the training-side 237 paths were deleted (ADR 0021 D7); `tk-net`'s 237 inference stays while the champion, the
panel nets and the bot net are 237 (deferred deletion). `SEED_NET_311` is
`fb38-new407` and the net is in `PANEL_EXTRA_NETS`. Record:
`experiments/log/2026-10-06-roadmap-3.8-move-features.md`. Step numbers are
kept so that citations hold.

### Champion decision (done)

`v35c-gen115` (237 wide, campaign v35c, generations 96-115) beat `v35b-gen75`
by +62.3 [+44.0, +81.0] at `movetime=100`, both with tablebases, balanced suite,
600 pairs, fixed N, machine alone (2026-10-06). It is the champion:
`NET_CHAMPION` in `config.sh` points at it, and steps 8 and 10 use it. Record:
`experiments/log/2026-10-06-champion-v35c-gen115.md`.

### 6. `3.11-campaigns` (roadmap 3.11, with 3.16)

- **Measures.** Two campaigns through `experiments/az-campaign.sh` from the same
  407-wide seed net (`SEED_NET_311`), `CAMPAIGN_GENS` generations (10) each,
  18,000 games at 128 simulations, `PREFIX`es `fb311c` / `fb311t`:
  - **control** = the current recipe: `WINDOW=4 WARM_START=1`, the v34/v35b
    asymmetric gate (`GATE_ELO0=-20 GATE_ELO1=0 GATE_ACCEPT=not-h0`, 600 pairs,
    min 100), `TRAIN_BASE_ARGS` as is;
  - **treatment** = the 3.11 preset: `WINDOW=auto WARM_START=1
    TRAIN_FROM=latest` and the catastrophe gate (`GATE_ELO0=-50 GATE_ELO1=0
    GATE_ACCEPT=not-h0 GATE_PAIRS=200 GATE_MIN_PAIRS=50`), with 3.16's
    `--samples-per-new-row` (`SAMPLES_PER_NEW_ROW`, 6) in place of `--epochs`.
  Then a fixed-N match of the two final champions: `nodes=1000`, 600 pairs, suite
  (seed `6020`). They write `experiments/<PREFIX>-campaign-kazakh.csv` (+
  `-config.json`), the gate JSONs `experiments/results/<date>_<PREFIX>-gen<g>-vs-campeona.json`,
  datasets and nets under `data/`.
- **Pilot.** One generation each at `PILOT_CAMPAIGN_GAMES` (300) games, gate 20
  pairs (min 10), then a 20-pair end match; the pilot's files are moved into the
  run directory or deleted, also when it fails. Needs a 407-wide `SEED_NET_311`.
- **Read the pilot.** The per-campaign phases (`*-selfplay`, `*-train`,
  `*-gate`): self-play dominates; both campaigns run one after the other.
- **Full run.** Resumable per generation: a relaunch reads the CSV and continues
  from the next generation with the champion on record.
- **Result feeds.** 3.11 (the preset is adopted whole: window, `latest` and the
  replay ratio are confounded by design; ablate in a second round if the result
  is surprising) and 3.16. **The comparison is at equal generations, not
  equal machine time:** the treatment spends less per generation (a 200-pair gate
  against 600, ~6 against ~24 samples per new row), so a treatment *loss* is
  inconclusive at equal time (it may still win per hour) and a win is
  conservative; the record must report the total seconds of both campaigns (the
  `segundos` column of the two CSVs) next to the Elo. **Delete the loser** (ADR
  0021 D7): if the preset wins, the fixed window, `TRAIN_FROM=champion` and the
  default +20 gate go from `az-campaign.sh`; if it loses (and the compute gap does
  not explain it), `window.py`, `TRAIN_FROM` and `--samples-per-new-row` go.

### 7. `panel-1.11` (roadmap 1.11)

- **Measures.** `experiments/panel.sh` over `PANEL_NETS` + `PANEL_EXTRA_NETS`
  (`v34-gen60`, `v33-gen30`, `v31-mix075`, `az-p7-gen6`, `v35b-gen75`, plus the
  batch's winners: `v35c-gen115` and `fb38-new407` are already in
  `PANEL_EXTRA_NETS`): a round robin at `nodes=1000/8000/64000/512000` with
  `600/300/150/50` pairs per pairing on the suite, fixed N, no `--sprt`, then the
  joint rating (`python/plots/joint_rating.py`) written to
  `experiments/log/<date>-panel.md`. Fixed nodes: shares the machine.
- **Pilot.** `1000 8000` budgets with `10 5` pairs per pairing; the other two
  budgets are extrapolated in the projection.
- **Full run.** Resumable: a finished match is skipped. After the decision of
  3.11, add its winner to `PANEL_EXTRA_NETS` and relaunch: only the
  new pairings play (`FORCE=1`, since the last run finished).
- **Result feeds.** Roadmap 1.11 (done when the four nets are rated jointly at
  the four budgets); the table goes into `ELO.md`. Joint ratings are per opening
  set x control and never chained across them (ADR 0019 addendum 2026-09-28).

### 8. `confirm-4.7` (roadmap 4.7 and 1.1; fixed nodes, RAM-bound)

- **Measures.** `CELLS="c180k c750k cell11"` (default all):
  `c180k` and `c750k`: `az:net=v35c-gen115,c_base=2000` vs `c_base=1e12` (the
  constant coefficient: huge `c_base` makes the schedule vanish, the test
  `puct_huge_c_base_matches_the_constant_coefficient`) at `nodes=180000` and
  `nodes=750000`, balanced suite, 150 and 100 pairs (assumed, see §8);
  `cell11`: the 1.1 750k cell re-run at 100 pairs (200 until 2026-10-06; cut for time) with the default `c_base =
  2000`: `az:net=az-p7-gen6,tb,nodes=750000` vs the same uncapped under `--tc
  nodes=1500000`, `--opening-plies 8` (the 2026-09-25 protocol). Threads:
  `THREADS_ARENA` for 180k, `THREADS_ARENA_LONG` (6) for the long cells (a game
  holds two trees of up to 1 GiB).
- **Pilot.** As many pairs as threads (`PILOT_PAIRS_MID` = `THREADS_ARENA`,
  `PILOT_PAIRS_LONG` = `THREADS_ARENA_LONG`), so the pilot measures the full
  concurrency's RAM and CPU; a pair takes ~15 min at 750k and ~25 min in the 1.1
  cell, so the pilot is ~45 min wall (use `--bg`, or `CELLS="c180k"` for a quick
  one). **Order matters:** `cell11` plays `c_base = 2000` on both sides; if `c750k`
  shows 2000 *losing*, re-run `cell11` with `CELL11_C_BASE=1e12` (`FORCE=1
  CELLS=cell11`; the result name carries the `c_base`) so the curve is measured
  under the schedule that stays.
- **Read the pilot.** Peak RAM against 16 GB: 6 games x ~1.5-2 GB is the limit
  for `THREADS_ARENA_LONG`.
- **Result feeds.** 4.7 (`c_base = 2000` stays iff it still wins or ties at the
  long budgets; if it loses, the default goes back and the schedule code is
  deleted) and 1.1 (the 750k cell of the curve is the **sign-flipped** printed
  Elo: A is the capped side; the 50-pair cell was -13.9 [-53.8, +25.7]).

### 9. `cell-3.6` (roadmap 3.6, machine alone)

- **Measures.** The residual net's `movetime=1600` cell: `v36-res3-w10` vs
  `v36-mlp256x2-w10`, suite, 300 pairs (the clock rows of the size screen), seed
  `6040`, `THREADS_CLOCK`.
- **Pilot.** `THREADS_CLOCK` pairs (8) at the real budget, one pair per thread.
- **Result feeds.** Roadmap 3.6's crossover table (at fixed nodes the residual net
  was +43.7, at `movetime=100` -10.4 [-35.3, +14.4]). Nothing is deleted by this
  cell.

### 10. `portrait-1.12` (roadmap 1.12 and the 4.6 cells, machine alone)

- **Measures.** (a) Book on/off for `v35c-gen115` (`NET_CHAMPION`) under a clock: `az:net,tb,book`
  vs `az:net,tb`, `--opening-plies 0`, `movetime=100` (200 pairs) and
  `movetime=1000` (100); (b) the full champion (net + tablebases + book) in a
  `gauntlet` against the panel at `movetime=100/1000/5000` (200/100/50 pairs),
  `--opening-plies 0`, fixed N: rivals the bare champion, `ab-nnue`,
  `ab-classic` (and `uct`, `greedy-eval`, `greedy-capture`, `random` at 100 ms);
  (c) the `ab-nnue` trigger: `az:net` vs `ab-nnue:nnue=nnue-v3` at `movetime=100`
  and `movetime=20` on the suite (300 pairs each).
- **Pilot.** `THREADS_CLOCK` pairs per phase (8) at the real budgets, the first rival
  only: ~15 min.
- **Result feeds.** 1.12 (does the PlayStrategy default net/book move?), the
  champion-ladder rows of `ELO.md` (the 1 s and 5 s columns the ladder lists as
  "not measured - roadmap 4.6"), and the `ab-nnue` trigger: revive that line
  (roadmap §9) iff `ab-nnue` is within ~30 Elo of `az` at `movetime=20`.

## 5. Between steps: the only edits

| After | Edit in `experiments/batch/config.sh` (commit with the record) |
| --- | --- |
| `3.11-campaigns` | add the end champion to `PANEL_EXTRA_NETS` if it is a candidate |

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
with compiling, training and self-play. Anything under a clock, and benches, get
the machine alone.

| Step | Under a clock? | May run beside |
| --- | --- | --- |
| `build` | no | anything (but not during a clock step) |
| `3.11-campaigns` | no (fixed simulations/nodes) | training, a fixed-node arena step with few threads |
| `panel-1.11`, `confirm-4.7` | no (nodes) | training; **not** both memory-heavy cells together: `c750k`/`cell11` hold up to ~12 GB at 6 threads and the panel's 512k budget ~8 GB |
| `cell-3.6`, `portrait-1.12` | **yes** | **nothing**: idle check at start, and while one runs no other batch step starts (and a clock step refuses to start while one runs) |

The launcher enforces the clock rules (refuses a clock step if anything else of
the batch or any `tk-arena-cli`/`tk-selfplay`/`train_az` runs, and any step while
a clock step is going). It only *warns* when a fixed-node step starts beside
other batch tools: the CPU is shared, so lower `THREADS_*` when you stack them
(the sum of the threads should stay near 16; self-play 12 + an arena of 12
oversubscribes). On Windows the monitor itself runs two short PowerShell/`nvidia-smi` calls per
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
| arena matches (all) | a result JSON already in `experiments/results/` **whose agents, time control, pairs and seed are the requested ones** (else the launch refuses, naming the difference). An arena cell resumes from pair 0: its JSON is written at the end, so a killed `cell11` (one ~23 h match) loses everything |
| training | `<out>.safetensors` and `<out>.train.json` both present **and made by the requested recipe** (datasets, `--init`, flags checked against the `.train.json`; else the launch refuses). A training killed mid-way restarts from its start |
| `3.11-campaigns` | whole generations: the CSV's last row gives the next generation and the champion (refused if the campaign's config JSON shows another games/simulations/window/`TRAIN_FROM`/train arguments); a generation killed mid-way restarts from its self-play |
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
2. **1.1 cell:** the net is `az-p7-gen6` (the net of every other 1.1 cell), with
   tablebases, `--opening-plies 8`, as the 2026-09-25 protocol.
3. **3.6 cell:** 300 pairs, `THREADS_CLOCK` threads, no tablebases (the size
   screen's clock rows were on the suite without them).
4. **1.12:** pairs 200/100/50 at 100/1000/5000 ms; the panel at 1000/5000 ms is the
   bare champion, `ab-nnue` and `ab-classic`; rivals play without tablebases or
   book; the portrait uses `--opening-plies 0` (so the book is exercised), as
   the 2026-09-18 closing did; the book is tested at 100 and 1000 ms; `ab-nnue`
   trigger on the balanced suite with bare agents, 300 pairs.
5. **3.11:** the control uses the v34/v35b asymmetric gate, not
   `az-campaign.sh`'s literal default (a +20 H1 gate would reject nearly every
   generation); both campaigns start at generation 1 with no prior window;
   `SAMPLES_PER_NEW_ROW = 6`; the final comparison is between the two final
   *champions*; 10 generations each. The comparison is at equal generations, not
   equal machine time (§4, step 6): the record reports both CSVs' total seconds.
6. **Panel threads:** 12 (`panel.sh` default 16), for RAM headroom at 512k.
7. **Pilot pairs** equal the threads of the phase (`PILOT_PAIRS_*` in
    `config.sh`), except the `nodes=1000` screens (20) and the panel (10/5).

## 9. When something goes wrong

- *"machine not idle"*: read the three CPU readings it prints; close browsers,
  other agent sessions, OneDrive/WARP sync; a stuck `yes.exe`-like process is
  found by load, not by name.
- *"missing binary"*: run the `cargo build --release ...` line it prints (or
  `batch.sh build full`).
- *GPU util low in a training pilot*: do not launch the full run; look at
  `run.log` (device), the dataset location and the disk; the 407-wide window
  does not fit the OS cache.
- *A run is `dead`*: relaunch (§7). *A run is `failed`*: `tail -n 50 run.log`;
  the failing command is the last `+ ...` line of `command.txt`.
- A result that looks wrong (a forfeit count, an Elo of `inf`): it goes to
  `bug-hunter`, not into a record.
