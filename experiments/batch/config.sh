# shellcheck shell=bash
# Configuration of the final measurement batch (docs/plans/final-batch.md).
#
# Sourced by batch.sh before every step. Every value is `VAR=${VAR:-default}`:
# edit it here, or override it for one invocation from the environment
# (`THREADS_ARENA=8 experiments/batch/batch.sh 3.8-match pilot`).
#
# This file is the one place the AI on the training machine edits between
# steps: after each decision it updates TRAIN_BASE_ARGS (and, for 1.11, 
# PANEL_EXTRA_NETS) with the winning recipe. Commit the edit with the record
# of the decision.

# --- Machine ----------------------------------------------------------------
# Reference machine: Windows 11 laptop, 16 hardware threads, 16 GB RAM,
# RTX 4060 Laptop 8 GB. Tune these from the pilot's summary.json (resource
# means) and `batch.sh status` flags; the pilot of each step says whether
# the machine is used well.

# Fixed-node arena matches (immune to load). Raise if the pilot shows a mean
# CPU below ~60 %; lower if RAM peaks above ~85 %.
THREADS_ARENA=${THREADS_ARENA:-12}
# Arena matches at 750k+ simulations per move: one tree is up to 1 GiB, a game
# holds two (roadmap 4.2), so RAM, not CPU, bounds concurrency.
THREADS_ARENA_LONG=${THREADS_ARENA_LONG:-6}
# Matches under a clock (movetime=/clock=). Leave headroom: the engine plus
# the referee must not fight for cores (8 reproduced the 2026-09 decisions).
THREADS_CLOCK=${THREADS_CLOCK:-8}
# tk-selfplay worker threads (v34/v35 campaigns used 12).
THREADS_SELFPLAY=${THREADS_SELFPLAY:-12}
# The 1.11 panel (fixed nodes; panel.sh default was 16). 8, not 12: it runs beside
# GPU training (~5.4 GB) and the 512k budget holds ~0.7 GB per game (2026-10-06 pilot
# peaked RAM at 15.0 of 15.3 GB beside a training).
THREADS_PANEL=${THREADS_PANEL:-8}

# --- Inputs -----------------------------------------------------------------
NET_CHAMPION=${NET_CHAMPION:-data/nets/kazakh/v35b-gen75.safetensors}
SUITE=${SUITE:-data/openings/kazakh-balanced-600.txt}
TB_DIR=${TB_DIR:-data/tablebases/kazakh}
BOOK=${BOOK:-data/books/kazakh-az-gen7-book-fixed.tkb}
NNUE_NET=${NNUE_NET:-data/nets/kazakh/nnue-v3.safetensors}
# Tablebases for the fixed-node SCREENS (3.15, 3.18, 3.8, 3.11, 4.7).
# Empty = none, like every 2026-09 screen. Set TB=data/tablebases/kazakh to
# play them with the probe. The clock/portrait steps (1.12) always use TB_DIR.
TB=${TB:-}

# --- Training recipe --------------------------------------------------------
# The v35b recipe's non-loss arguments, read from
# data/nets/kazakh/v35b-gen75.train.json (metadata.args): value mix 0.75,
# 6 epochs, lr 3e-4 cosine. The loss (margin scale 12, Huber, w_margin 0.2,
# selection on policy+value) is the only behaviour of train_az.py since
# roadmap 3.14 (2026-10-06); everything else is a train_az.py default (batch
# 1024, weight decay 0.01, w_result 1.0, EMA 0.9995, patience 5, val fraction
# 0.1, seed 0).
RECIPE_V35B_ARGS="--value-mix 0.75 --epochs 6 --lr 3e-4 --lr-schedule cosine"
# The recipe every later training step builds on. THE AI EDITS THIS after each
# decision: after screen-3.15-3.18 append the winners (`--late-keep 0.5`,
# `--mask-illegal-policy`). Record the decision in the same commit.
# --epochs and --samples-per-new-row are mutually exclusive in train_az.py.
TRAIN_BASE_ARGS=${TRAIN_BASE_ARGS:-$RECIPE_V35B_ARGS}

# Window of the one-generation warm-started screens (3.15, 3.18): the
# four 237-wide v35b files the champion itself trained on. Empty = the last
# four data/datasets/kazakh/selfplay-v35b-gen*.tksp by generation number.
DATASETS=${DATASETS:-}
# Net the screens warm-start from.
INIT_NET=${INIT_NET:-$NET_CHAMPION}
# Epochs of the COLD trainings of 3.8 (both arms). A cold net needs more than a
# warm-started generation's 6; the 3.6 size screen used 24.
# ASSUMPTION: 24 (roadmap 3.8 says only "same epochs"). Same for both arms.
COLD_EPOCHS=${COLD_EPOCHS:-24}
# Learning rate of the COLD trainings. The recipe's 3e-4 is a warm-start rate;
# a net from random weights wants train_az.py's own default. ASSUMPTION: 1e-3.
COLD_LR=${COLD_LR:-1e-3}
# 3.15: --late-keep 0.5 keeps 25 % + 75 % x 0.5 = 62.5 % of the rows of an epoch, so at equal
# epochs it trains on ~62 % of the samples of the base. The screen scales the late-keep arm's
# epochs by 1/0.625 = 1.6 (6 -> 10) to equalise samples (= machine time), the roadmap's criterion.
# Set 1 for equal epochs instead. Only applies to a base recipe given in --epochs.
LATEKEEP_EPOCH_SCALE=${LATEKEEP_EPOCH_SCALE:-1.6}
# Rows a PILOT training trains on per epoch (--window-max-records) and its
# validation fraction. Big enough that GPU start-up does not dominate the
# measured seconds per row, small enough to take minutes.
PILOT_TRAIN_ROWS=${PILOT_TRAIN_ROWS:-1000000}
PILOT_VAL_FRACTION=${PILOT_VAL_FRACTION:-0.02}

# --- 3.8 self-play (v35b recipe: experiments/v35-sims.sh, v34 config) ---------
V38_GENS=${V38_GENS:-"1 2 3 4"}
V38_GAMES=${V38_GAMES:-18000}
V38_SIMS=${V38_SIMS:-128}
V38_OPENING_PLIES=${V38_OPENING_PLIES:-4}
V38_TEMPERATURE=${V38_TEMPERATURE:-1.0}
V38_TEMPERATURE_PLIES=${V38_TEMPERATURE_PLIES:-12}
# Same seed formula as az-campaign.sh: 20260918 + gen * 7919.
V38_SEED_BASE=${V38_SEED_BASE:-20260918}
# Control window of 3.8-train: the 237-wide data the champion trained on.
# Empty = same default as DATASETS.
DATASETS_CONTROL=${DATASETS_CONTROL:-}

# --- 3.11 campaigns -----------------------------------------------------------
# Generations per campaign (v34 ran 30, v35b 15; ten is the screening length).
CAMPAIGN_GENS=${CAMPAIGN_GENS:-10}
# Both campaigns start from this 407-wide net (the 3.8 winner; az-campaign.sh
# refuses a 237 seed). Default: the net 3.8-train writes.
SEED_NET_311=${SEED_NET_311:-data/nets/kazakh/fb38-new407.safetensors}
CAMPAIGN_GAMES=${CAMPAIGN_GAMES:-18000}
CAMPAIGN_SIMS=${CAMPAIGN_SIMS:-128}
# 3.16: samples per new row for the treatment (review: 4-8; the control's
# 6 epochs over a 4-generation window is ~24). ASSUMPTION: 6.
SAMPLES_PER_NEW_ROW=${SAMPLES_PER_NEW_ROW:-6}
# Extra train_az flags for the treatment only (e.g. `--late-keep 0.5`).
CAMPAIGN_TREATMENT_EXTRA_ARGS=${CAMPAIGN_TREATMENT_EXTRA_ARGS:-}

# --- Budgets and pairs of the full runs ---------------------------------------
PAIRS_SCREEN=${PAIRS_SCREEN:-600}            # nodes=1000 decisions
NODES_SCREEN=${NODES_SCREEN:-1000}
PAIRS_CLOCK_100=${PAIRS_CLOCK_100:-600}      # 3.8 equal-time leg
# 1.11 panel (panel.sh defaults).
PANEL_BUDGETS=${PANEL_BUDGETS:-"1000 8000 64000 512000"}
PANEL_PAIRS=${PANEL_PAIRS:-"600 300 150 50"}
# Nets of the panel (roadmap 1.11) plus the champion; the AI appends the
# batch's winners (e.g. data/nets/kazakh/fb38-new407.safetensors).
PANEL_NETS=${PANEL_NETS:-"data/nets/kazakh/v34-gen60.safetensors data/nets/kazakh/v33-gen30.safetensors data/nets/kazakh/v31-mix075.safetensors data/nets/kazakh/az-p7-gen6.safetensors data/nets/kazakh/v35b-gen75.safetensors"}
PANEL_EXTRA_NETS=${PANEL_EXTRA_NETS:-"data/nets/kazakh/v35c-gen115.safetensors"}
# 4.7 (roadmap 4.7 and its 2026-09-28 log: balanced suite, fixed N, no --sprt).
# ASSUMPTION: 150 pairs at 180k (the 64k sweep cell's size), 100 at 750k.
PAIRS_47_180K=${PAIRS_47_180K:-150}
PAIRS_47_750K=${PAIRS_47_750K:-100}
# Node budgets of the 4.7 cells (180k / 750k simulations; the 1.1 cell plays N vs 2N).
NODES_47_MID=${NODES_47_MID:-180000}
NODES_47_LONG=${NODES_47_LONG:-750000}
# 1.1's 750k cell, re-run at 100 pairs (Gonza, 2026-10-06: 200 projected ~25 h; 100 halves it,
# twice the original 50-pair cell) with the net of the other 1.1 cells.
# ASSUMPTION: az-p7-gen6 (the net of every 1.1 cell), as the original cell.
NET_1_1=${NET_1_1:-data/nets/kazakh/az-p7-gen6.safetensors}
PAIRS_1_1_750K=${PAIRS_1_1_750K:-100}
# c_base of both sides of the 1.1 cell. Empty = the az default (2000). If c750k shows
# c_base=2000 LOSING to the constant coefficient, re-run cell11 with CELL11_C_BASE=1e12
# (the cell then measures the node-doubling curve under the winning schedule).
CELL11_C_BASE=${CELL11_C_BASE:-}
# 3.6 residual net's movetime=1600 cell (3.5 log: v36-res3-w10 vs the
# 256x256 control, suite, 300 pairs, machine alone).
NET_36_RES=${NET_36_RES:-data/nets/kazakh/v36-res3-w10.safetensors}
NET_36_BASE=${NET_36_BASE:-data/nets/kazakh/v36-mlp256x2-w10.safetensors}
PAIRS_36_1600=${PAIRS_36_1600:-300}
# 1.12. ASSUMPTION: pairs 200/100/50 at movetime 100/1000/5000.
PAIRS_BOOK_100=${PAIRS_BOOK_100:-200}
PAIRS_BOOK_1000=${PAIRS_BOOK_1000:-100}
PAIRS_PORTRAIT_100=${PAIRS_PORTRAIT_100:-200}
PAIRS_PORTRAIT_1000=${PAIRS_PORTRAIT_1000:-100}
PAIRS_PORTRAIT_5000=${PAIRS_PORTRAIT_5000:-50}
# The portrait's clock controls (ms) and the ab-nnue trigger's short control.
MS_SHORT=${MS_SHORT:-100}
MS_MID=${MS_MID:-1000}
MS_LONG=${MS_LONG:-5000}
MS_ABNNUE_SHORT=${MS_ABNNUE_SHORT:-20}
PAIRS_ABNNUE=${PAIRS_ABNNUE:-300}

# --- Seeds (ADR 0019: 1048576 * K, K never used before for a pairing) ----------
# K = 6000+ is reserved for this batch (panel.sh uses SEED_BASE 5000+).
SEEDK_315=${SEEDK_315:-6002}
SEEDK_318=${SEEDK_318:-6003}
SEEDK_38_NODES=${SEEDK_38_NODES:-6010}
SEEDK_38_CLOCK=${SEEDK_38_CLOCK:-6011}
SEEDK_311=${SEEDK_311:-6020}
SEEDK_47_180K=${SEEDK_47_180K:-6030}
SEEDK_47_750K=${SEEDK_47_750K:-6031}
SEEDK_1_1=${SEEDK_1_1:-6032}
SEEDK_36=${SEEDK_36:-6040}
SEEDK_BOOK=${SEEDK_BOOK:-6050}
SEEDK_PORTRAIT=${SEEDK_PORTRAIT:-6060}   # +0/+1/+2 for 100/1000/5000
SEEDK_ABNNUE=${SEEDK_ABNNUE:-6070}       # +0/+1 for 100/20
PANEL_SEED_BASE=${PANEL_SEED_BASE:-6100}

# --- Pilot scale (override from the environment for smoke tests) --------------
PILOT_PAIRS=${PILOT_PAIRS:-20}           # nodes=1000 screens and 3.8-match
PILOT_GAMES=${PILOT_GAMES:-200}          # 3.8-data self-play
PILOT_CAMPAIGN_GAMES=${PILOT_CAMPAIGN_GAMES:-300}  # 3.11 pilot: games per campaign generation
PILOT_PANEL_BUDGETS=${PILOT_PANEL_BUDGETS:-"1000 8000"}
PILOT_PANEL_PAIRS=${PILOT_PANEL_PAIRS:-"10 5"}
# One pair per worker thread: a pilot with as many pairs as threads measures the
# full-concurrency CPU and RAM (the long cells' RAM is the point). Wall time
# equals one pair's.
PILOT_PAIRS_MID=${PILOT_PAIRS_MID:-$THREADS_ARENA}              # 180k cells
PILOT_PAIRS_LONG=${PILOT_PAIRS_LONG:-$THREADS_ARENA_LONG}       # 750k cells: ~15-25 minutes
PILOT_PAIRS_CLOCK=${PILOT_PAIRS_CLOCK:-$THREADS_CLOCK}
PILOT_PAIRS_5000=${PILOT_PAIRS_5000:-$THREADS_CLOCK}

# Pairs a campaign gate really plays before its SPRT stops it (the v35b CSV:
# 100-108), for the projection of 3.11's full run.
CAMPAIGN_GATE_PAIRS_EXPECTED=${CAMPAIGN_GATE_PAIRS_EXPECTED:-120}
# Rows one 18,000-game generation yields (v35b CSV: ~1.9 M), for the projection.
CAMPAIGN_ROWS_PER_GEN=${CAMPAIGN_ROWS_PER_GEN:-1900000}

# --- Safety -------------------------------------------------------------------
# A clock step refuses to start unless 3 CPU readings are all below this (%).
IDLE_LOAD_MAX=${IDLE_LOAD_MAX:-15}
# Free disk (GB) a heavy full run requires at start.
DISK_GB_38_DATA=${DISK_GB_38_DATA:-20}
DISK_GB_311=${DISK_GB_311:-60}
