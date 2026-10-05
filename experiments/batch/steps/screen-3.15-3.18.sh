# shellcheck shell=bash
# Step: screen-3.15-3.18. Roadmap 3.15 (phase balance, --late-keep) and 3.18
# (mask illegal pits in the policy loss): one warm-started generation each, on
# the same window and recipe as the base, then nodes=1000 decisions vs the base.
STEP_DESC="3.15 + 3.18: --late-keep 0.5 and --mask-illegal-policy, each vs the base recipe; nodes=1000"
STEP_ORDER=2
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
    case " $TRAIN_BASE_ARGS " in
        *" --late-keep "* | *" --mask-illegal-policy "*)
            pf_error "TRAIN_BASE_ARGS already contains a 3.15/3.18 switch ($TRAIN_BASE_ARGS): this step compares each against a base without it" ;;
    esac
}

step_outputs() {
    echo "data/nets/kazakh/fb315-base.safetensors"
    echo "data/nets/kazakh/fb315-latekeep.safetensors"
    echo "data/nets/kazakh/fb318-mask.safetensors"
    echo "experiments/results/$(R 3.15-latekeep-vs-base-n1000).json"
    echo "experiments/results/$(R 3.18-mask-vs-base-n1000).json"
}

step_run() {
    local ds base late mask
    ds="$(_ds)"
    log "window: $ds"
    log "base recipe (TRAIN_BASE_ARGS): $TRAIN_BASE_ARGS"
    base="$(net_out fb315-base)"
    late="$(net_out fb315-latekeep)"
    mask="$(net_out fb318-mask)"
    train_run train-base "$base" "$ds" "$TRAIN_BASE_ARGS" "$INIT_NET"
    train_run train-latekeep "$late" "$ds" "$TRAIN_BASE_ARGS --late-keep 0.5" "$INIT_NET"
    train_run train-mask "$mask" "$ds" "$TRAIN_BASE_ARGS --mask-illegal-policy" "$INIT_NET"
    arena_match match-latekeep arena-nodes "$(R 3.15-latekeep-vs-base-n1000)" "$PAIRS_SCREEN" "$PILOT_PAIRS" \
        "$SEEDK_315" "nodes=$NODES_SCREEN" "$THREADS_ARENA" \
        "$(agent_az "$late.safetensors")" "$(agent_az "$base.safetensors")"
    arena_match match-mask arena-nodes "$(R 3.18-mask-vs-base-n1000)" "$PAIRS_SCREEN" "$PILOT_PAIRS" \
        "$SEEDK_318" "nodes=$NODES_SCREEN" "$THREADS_ARENA" \
        "$(agent_az "$mask.safetensors")" "$(agent_az "$base.safetensors")"
}

step_advice() {
    cat << EOT
DECISIONS this feeds: roadmap 3.15 (--late-keep 0.5 vs base; it is also screened inside
3.11's campaign, so a tie here still goes there) and 3.18 (adopt if NOT WORSE than base:
it is the consistent choice, roadmap 3.18). 600 pairs resolve about +-12 Elo.
Results: experiments/results/$(R 3.15-latekeep-vs-base-n1000).json and
experiments/results/$(R 3.18-mask-vs-base-n1000).json. Check in fb318-mask.train.json
that policy_target_mass_on_illegal reads 0.
RECORD (the AI, via the experiment-runner agent): experiments/log/<date>-roadmap-3.15-3.18-training-switches.md,
experiments/ELO.md index, roadmap 3.15 and 3.18, ADR 0016 addendum for what is adopted.
IF adopted: append the flag to TRAIN_BASE_ARGS in experiments/batch/config.sh (before 3.8-train and
3.11-campaigns). IF not adopted: delete its code from python/az (ADR 0021 D7).
EOT
}
