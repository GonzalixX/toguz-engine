# shellcheck shell=bash
# Step: screen-3.14. Roadmap 3.14 ("Done when"): one warm-started generation
# from the champion with and without the margin-loss preset, same data, then a
# fixed-N decision at nodes=1000 on the 1.10 suite.
STEP_DESC="3.14: one warm-started generation, v35b loss vs margin-loss preset; nodes=1000 decision"
STEP_ORDER=1
STEP_CLOCK=0
STEP_KIND="train,arena-nodes"

_ds() { window_or_default "$DATASETS"; }

step_preflight() {
    local f ds
    need_bin tk-arena-cli tk-arena-cli
    need_cmd uv "train_az.py runs under uv"
    need_gpu
    need_file "warm-start net (INIT_NET)" "$INIT_NET"
    need_net_width "$INIT_NET" 237
    need_file "opening suite" "$SUITE"
    [ -n "$TB" ] && need_dir "tablebases (TB)" "$TB"
    ds="$(_ds)"
    if [ -z "${ds// /}" ]; then
        pf_error "no 237-wide window: data/datasets/kazakh/selfplay-v35b-gen*.tksp not found (set DATASETS=\"a.tksp b.tksp ...\")"
    fi
    for f in $ds; do need_tksp "$f" 237; done
}

step_outputs() {
    echo "data/nets/kazakh/fb314-legacy.safetensors"
    echo "data/nets/kazakh/fb314-preset.safetensors"
    echo "experiments/results/$(R 3.14-preset-vs-legacy-n1000).json"
}

step_run() {
    local ds legacy preset
    ds="$(_ds)"
    log "window: $ds"
    log "warm start: $INIT_NET; legacy recipe: $RECIPE_V35B_ARGS; preset: $PRESET_314_ARGS"
    legacy="$(net_out fb314-legacy)"
    preset="$(net_out fb314-preset)"
    train_run train-legacy "$legacy" "$ds" "$RECIPE_V35B_ARGS" "$INIT_NET"
    train_run train-preset "$preset" "$ds" "$RECIPE_V35B_ARGS $PRESET_314_ARGS" "$INIT_NET"
    arena_match match-n1000 arena-nodes "$(R 3.14-preset-vs-legacy-n1000)" "$PAIRS_SCREEN" "$PILOT_PAIRS" \
        "$SEEDK_314" "nodes=$NODES_SCREEN" "$THREADS_ARENA" \
        "$(agent_az "$preset.safetensors")" "$(agent_az "$legacy.safetensors")"
}

step_advice() {
    cat << EOT
DECISION this feeds: roadmap 3.14 (preset adopted iff its Elo over legacy is
positive with the interval clear of a loss; 600 pairs resolve about +-12).
Result: experiments/results/$(R 3.14-preset-vs-legacy-n1000).json (full run); trained nets
data/nets/kazakh/fb314-{legacy,preset}.{safetensors,train.json} (compare
margin_share and value_mae in the train.json files).
RECORD (the AI, via the experiment-runner agent): experiments/log/<date>-roadmap-3.14-margin-loss.md,
the index row in experiments/ELO.md, roadmap 3.14 (remove or update the entry), ADR 0016
addendum if adopted. IF the preset won: add \`$PRESET_314_ARGS\` to
TRAIN_BASE_ARGS in experiments/batch/config.sh and delete the loser (ADR 0021 D7): the
legacy default branches of --margin-scale/--margin-huber/--select-on in python/az/train_az.py,
so the preset is the only loss, with their tests and python/az/USAGE.md text.
IF it lost: delete the three switches and their tests instead.
EOT
}
