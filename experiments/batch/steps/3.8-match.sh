# shellcheck shell=bash
# Step: 3.8-match. Roadmap 3.8 "Done when": old vs new input, a fixed-N decision
# at nodes=1000 on the 1.10 suite, then equal time at movetime=100 (the
# feature cost is paid at the clock). Whole step runs alone: its second leg is
# under a clock.
STEP_DESC="3.8: new 407 net vs control 237 net, nodes=1000 then movetime=100 (clock: machine alone)"
STEP_ORDER=5
STEP_CLOCK=1
STEP_KIND="arena-nodes,arena-clock"

# Pilot falls back to the nets 3.8-train's pilot left in data/pilot/.
_nets() {
    NEW_NET="data/nets/kazakh/fb38-new407.safetensors"
    CTRL_NET="data/nets/kazakh/fb38-control237.safetensors"
    if [ "$MODE" = pilot ] && { [ ! -f "$NEW_NET" ] || [ ! -f "$CTRL_NET" ]; }; then
        NEW_NET="data/pilot/3.8-train/fb38-new407.safetensors"
        CTRL_NET="data/pilot/3.8-train/fb38-control237.safetensors"
    fi
}

step_preflight() {
    need_bin tk-arena-cli tk-arena-cli
    need_file "opening suite" "$SUITE"
    _nets
    need_file "new 407-wide net (run 3.8-train)" "$NEW_NET"
    need_file "control 237-wide net (run 3.8-train)" "$CTRL_NET"
    need_net_width "$NEW_NET" 407
    need_net_width "$CTRL_NET" 237
    [ -n "$TB" ] && need_dir "tablebases (TB)" "$TB"
}

step_outputs() {
    echo "experiments/results/$(R 3.8-new407-vs-control237-n1000).json"
    echo "experiments/results/$(R 3.8-new407-vs-control237-movetime100).json"
}

step_run() {
    _nets
    log "new: $NEW_NET   control: $CTRL_NET"
    arena_match match-n1000 arena-nodes "$(R 3.8-new407-vs-control237-n1000)" "$PAIRS_SCREEN" "$PILOT_PAIRS" \
        "$SEEDK_38_NODES" "nodes=$NODES_SCREEN" "$THREADS_ARENA" \
        "$(agent_az "$NEW_NET")" "$(agent_az "$CTRL_NET")"
    arena_match match-movetime100 arena-clock "$(R 3.8-new407-vs-control237-movetime100)" "$PAIRS_CLOCK_100" "$PILOT_PAIRS" \
        "$SEEDK_38_CLOCK" "movetime=100" "$THREADS_CLOCK" \
        "$(agent_az "$NEW_NET")" "$(agent_az "$CTRL_NET")"
}

step_advice() {
    cat << EOT
DECISION this feeds: roadmap 3.8 (does the 407-wide move-consequence input beat the 237-wide
one at the same data budget?). Fixed-N decision: $(R 3.8-new407-vs-control237-n1000).json; equal time
at movetime=100: $(R 3.8-new407-vs-control237-movetime100).json. Adopt the new input iff it wins at
nodes=1000 AND is not worse at movetime=100 (the sowing cost is paid there, roadmap 3.8).
RECORD (the AI, via the experiment-runner agent): experiments/log/<date>-roadmap-3.8-move-features.md,
experiments/ELO.md index, roadmap 3.8 (close or re-cost), ADR 0016 addendum 2026-10-05 follow-up.
DELETE THE LOSER (ADR 0021 D7): if 407 wins, the 237 path (encoding in tk-nnue/tk-net, the 237
datasets, the 237 branches in train_az.py/az-campaign.sh) goes; if 237 wins, the 407 encoding and
its records go. Either way 3.11-campaigns' seed net must be 407-wide (az-campaign.sh requires it).
EOT
}
