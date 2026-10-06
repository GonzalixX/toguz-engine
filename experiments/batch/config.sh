# shellcheck shell=bash
# Configuration of the final measurement batch (docs/plans/final-batch.md).
#
# Sourced by batch.sh before every step. Every value is `VAR=${VAR:-default}`:
# edit it here, or override it for one invocation from the environment
# (`THREADS_ARENA=8 experiments/batch/batch.sh panel-1.11 pilot`).
#
# This file is the one place the AI on the training machine edits between
# steps: after each decision it updates NET_CHAMPION and PANEL_EXTRA_NETS.
# Commit the edit with the record of the decision.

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
# The 1.11 panel (fixed nodes; panel.sh default was 16). 8, not 12: it runs beside
# GPU training (~5.4 GB) and the 512k budget holds ~0.7 GB per game (2026-10-06 pilot
# peaked RAM at 15.0 of 15.3 GB beside a training).
THREADS_PANEL=${THREADS_PANEL:-8}

# --- Inputs -----------------------------------------------------------------
NET_CHAMPION=${NET_CHAMPION:-data/nets/kazakh/fb311c-gen10.safetensors}
SUITE=${SUITE:-data/openings/kazakh-balanced-600.txt}
TB_DIR=${TB_DIR:-data/tablebases/kazakh}
BOOK=${BOOK:-data/books/kazakh-az-gen7-book-fixed.tkb}
NNUE_NET=${NNUE_NET:-data/nets/kazakh/nnue-v3.safetensors}
# Tablebases for the fixed-node SCREENS (4.7).
# Empty = none, like every 2026-09 screen. Set TB=data/tablebases/kazakh to
# play them with the probe. The clock/portrait steps (1.12) always use TB_DIR.
TB=${TB:-}

# --- Budgets and pairs of the full runs ---------------------------------------
# 1.11 panel (panel.sh defaults).
PANEL_BUDGETS=${PANEL_BUDGETS:-"1000 8000 64000 512000"}
PANEL_PAIRS=${PANEL_PAIRS:-"600 300 150 50"}
# Nets of the panel (roadmap 1.11) plus the extra ones (the previous champion
# v35c-gen115, the 3.8 winner fb38-new407 and the champion fb311c-gen10); the AI appends the batch's later winners.
PANEL_NETS=${PANEL_NETS:-"data/nets/kazakh/v34-gen60.safetensors data/nets/kazakh/v33-gen30.safetensors data/nets/kazakh/v31-mix075.safetensors data/nets/kazakh/az-p7-gen6.safetensors data/nets/kazakh/v35b-gen75.safetensors"}
PANEL_EXTRA_NETS=${PANEL_EXTRA_NETS:-"data/nets/kazakh/v35c-gen115.safetensors data/nets/kazakh/fb38-new407.safetensors data/nets/kazakh/fb311c-gen10.safetensors"}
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

# 4.3 threads for a single game (docs/plans/single-game-threads.md §5). `az:...,threads=N` vs
# `az:...,threads=1`, same net, tablebases (TB_DIR) and balanced suite. 100 pairs per 1000 ms cell
# (≈ 6.5 h each at one arena thread; a thread doubling is expected to be worth far more than the
# ±35 Elo of 100 pairs, so 200 would only buy precision the decision does not need) and 200 at
# 100 ms (≈ 0.7 h). Those cells measure each N's gain over 1 thread; two of them cannot separate
# t4 from t8, so whether 4 -> 8 threads is flat (the roadmap §4 follow-up) is decided by the BENCH:
# the 8-thread speedup <= 1.15x the 4-thread one.
# The sanity cell is fixed nodes and plays threads=8 vs threads=1 AND the reference threads=1 vs
# threads=1, both with SEEDK_43_SANITY: reusing the one seed K for the reference is deliberate (same
# openings and same seat seeds, so the two TKN files must be identical once the agent and event
# lines are stripped). A few pairs are enough.
PAIRS_43_SANITY=${PAIRS_43_SANITY:-20}
NODES_43_SANITY=${NODES_43_SANITY:-8600}
# Arena threads of the sanity cell (fixed nodes, immune to load): each game's A side runs 8 threads.
THREADS_43_SANITY=${THREADS_43_SANITY:-4}
PAIRS_43_M1000=${PAIRS_43_M1000:-100}
PAIRS_43_M100=${PAIRS_43_M100:-200}
# Arena threads of the clock cells. 1: one game at a time, so the N-thread side really has N cores to
# itself (the plan's protocol). Raise only knowingly: concurrent games steal the cores being measured.
# One 1000 ms cell of 100 pairs is ~200 games of ~2 minutes each, i.e. ~6.5 h.
THREADS_43_ARENA=${THREADS_43_ARENA:-1}
# Pilot pairs of the clock cells: 2 pairs x 2 games x ~2 minutes ~ 8 minutes at one arena thread.
PILOT_PAIRS_43=${PILOT_PAIRS_43:-2}
PILOT_PAIRS_43_SANITY=${PILOT_PAIRS_43_SANITY:-2}
# cap-t8 (plan §5, option E): tk-engine over TKP with this many threads and `go movetime` ms on the
# start position and on this many positions of the balanced suite (evenly spread); the pilot plays
# the start position only.
CAP_43_THREADS=${CAP_43_THREADS:-8}
CAP_43_MS=${CAP_43_MS:-10000}
CAP_43_SUITE_POSITIONS=${CAP_43_SUITE_POSITIONS:-4}

# --- Seeds (ADR 0019: 1048576 * K, K never used before for a pairing) ----------
# K = 6000+ is reserved for this batch (panel.sh uses SEED_BASE 5000+).
SEEDK_47_180K=${SEEDK_47_180K:-6030}
SEEDK_47_750K=${SEEDK_47_750K:-6031}
SEEDK_1_1=${SEEDK_1_1:-6032}
SEEDK_36=${SEEDK_36:-6040}
SEEDK_BOOK=${SEEDK_BOOK:-6050}
SEEDK_PORTRAIT=${SEEDK_PORTRAIT:-6060}   # +0/+1/+2 for 100/1000/5000
SEEDK_ABNNUE=${SEEDK_ABNNUE:-6070}       # +0/+1 for 100/20
SEEDK_43_SANITY=${SEEDK_43_SANITY:-6080}
SEEDK_43_M1000=${SEEDK_43_M1000:-6081}   # +0/+1/+2 for 2/4/8 threads
SEEDK_43_M100=${SEEDK_43_M100:-6084}
PANEL_SEED_BASE=${PANEL_SEED_BASE:-6100}

# --- Pilot scale (override from the environment for smoke tests) --------------
PILOT_PANEL_BUDGETS=${PILOT_PANEL_BUDGETS:-"1000 8000"}
PILOT_PANEL_PAIRS=${PILOT_PANEL_PAIRS:-"10 5"}
# One pair per worker thread: a pilot with as many pairs as threads measures the
# full-concurrency CPU and RAM (the long cells' RAM is the point). Wall time
# equals one pair's.
PILOT_PAIRS_MID=${PILOT_PAIRS_MID:-$THREADS_ARENA}              # 180k cells
PILOT_PAIRS_LONG=${PILOT_PAIRS_LONG:-$THREADS_ARENA_LONG}       # 750k cells: ~15-25 minutes
PILOT_PAIRS_CLOCK=${PILOT_PAIRS_CLOCK:-$THREADS_CLOCK}
PILOT_PAIRS_5000=${PILOT_PAIRS_5000:-$THREADS_CLOCK}

# --- Safety -------------------------------------------------------------------
# A clock step refuses to start unless 3 CPU readings are all below this (%).
IDLE_LOAD_MAX=${IDLE_LOAD_MAX:-15}
