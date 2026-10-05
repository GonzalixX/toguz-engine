# shellcheck shell=bash
# Step: cell-3.6. Roadmap 3.6: the residual net's movetime=1600 cell. Protocol
# from experiments/log/2026-09-28-roadmap-3.5-v35-and-size-screen.md: the size
# screen's clock rows are v36-res3-w10 vs v36-mlp256x2-w10 on the balanced suite,
# machine alone (300 pairs at movetime=100); this is the same pairing at 1600 ms.
# ASSUMPTION: 300 pairs (the log's clock rows), threads THREADS_CLOCK.
STEP_DESC="3.6: residual net (res3, 256+3 blocks) vs the 256x256 control at movetime=1600 (clock: machine alone)"
STEP_ORDER=9
STEP_CLOCK=1
STEP_KIND="arena-clock"

step_preflight() {
    need_bin tk-arena-cli tk-arena-cli
    need_file "opening suite" "$SUITE"
    need_file "residual net (NET_36_RES; the 2026-09-28 size screen's v36-res3-w10, not versioned: retrain it per the log)" "$NET_36_RES"
    need_file "control net (NET_36_BASE; v36-mlp256x2-w10)" "$NET_36_BASE"
    [ -n "$TB" ] && need_dir "tablebases (TB)" "$TB"
    return 0
}

step_outputs() {
    echo "experiments/results/$(R 3.6-res3-vs-mlp256-movetime1600).json"
}

step_run() {
    arena_match cell-movetime1600 arena-clock "$(R 3.6-res3-vs-mlp256-movetime1600)" "$PAIRS_36_1600" "$PILOT_PAIRS_CLOCK" \
        "$SEEDK_36" "movetime=1600" "$THREADS_CLOCK" \
        "$(agent_az "$NET_36_RES")" "$(agent_az "$NET_36_BASE")"
}

step_advice() {
    cat << EOT
DECISION this feeds: roadmap 3.6 (the crossover budget of the residual net: at fixed nodes it was
+43.7 over the 256x256 MLP, at movetime=100 -10.4 [-35.3, +14.4]; the longer control decides whether
it is the long-control candidate). Result: experiments/results/$(R 3.6-res3-vs-mlp256-movetime1600).json.
RECORD (the AI, via the experiment-runner agent): experiments/log/<date>-roadmap-3.6-movetime1600-cell.md,
experiments/ELO.md index row, roadmap 3.6 (the cell moves from the batch to the crossover table).
No code is deleted by this cell (the full sweep, 3.6 step 3 of roadmap section 10, decides sizes).
EOT
}
