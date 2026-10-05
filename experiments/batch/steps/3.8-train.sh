# shellcheck shell=bash
# Step: 3.8-train. Roadmap 3.8 "Done when": same data budget, same
# architecture, old vs new input. The new (407-wide) net trains COLD on the
# four selfplay-v38 files; the control (237-wide) trains COLD on the four v35b
# files the champion trained on. Same TRAIN_BASE_ARGS with the cold lr (COLD_LR)
# and epochs (COLD_EPOCHS), same architecture (256x256 MLP), seed 0, no --init.
STEP_DESC="3.8: cold-train the 407-wide net (v38 data) and the 237-wide control (v35b data), same recipe"
STEP_ORDER=4
STEP_CLOCK=0
STEP_KIND="train"

# Sets NEW_DS / CTRL_DS (empty = that arm cannot run). PARTIAL=1 turns a
# missing arm into a warning (smoke tests); otherwise it is a preflight error.
_resolve() {
    local g f ok pilot_ds
    NEW_DS=""; CTRL_DS=""
    ok=1
    for g in $V38_GENS; do
        f="data/datasets/kazakh/selfplay-v38-gen$g.tksp"
        bt header "$f" > /dev/null 2>&1 || ok=0
        NEW_DS="$NEW_DS $f"
    done
    if [ "$ok" = 0 ]; then
        NEW_DS=""
        pilot_ds="data/pilot/3.8-data/selfplay-v38-gen${V38_GENS%% *}.tksp"
        if [ "$MODE" = pilot ] && bt header "$pilot_ds" > /dev/null 2>&1; then
            NEW_DS="$pilot_ds"
            warn "the real selfplay-v38-gen*.tksp are not all there: the pilot trains the new arm on the 3.8-data pilot file $pilot_ds"
        fi
    fi
    CTRL_DS="$(window_or_default "$DATASETS_CONTROL")"
    NEW_DS="${NEW_DS# }"
}

step_preflight() {
    local f n=0
    need_cmd uv "train_az.py runs under uv"
    need_gpu
    _resolve
    if [ -z "$NEW_DS" ]; then
        if [ "${PARTIAL:-0}" = 1 ]; then warn "PARTIAL=1: new arm skipped (no 407-wide data: run 3.8-data first)"
        else pf_error "missing datasets for the NEW arm: data/datasets/kazakh/selfplay-v38-gen{$(echo "$V38_GENS" | tr ' ' ',')}.tksp (run \`batch.sh 3.8-data full\` first)"; fi
    else
        for f in $NEW_DS; do need_tksp "$f" 407; done
    fi
    if [ -z "${CTRL_DS// /}" ]; then
        if [ "${PARTIAL:-0}" = 1 ]; then warn "PARTIAL=1: control arm skipped (no 237-wide data)"
        else pf_error "missing datasets for the CONTROL arm: data/datasets/kazakh/selfplay-v35b-gen*.tksp (the 237-wide window of v35b-gen75; set DATASETS_CONTROL=\"...\")"; fi
    else
        for f in $CTRL_DS; do need_tksp "$f" 237; n=$((n + 1)); done
        [ "$n" -lt 4 ] && [ "$MODE" = full ] && warn "the control window has $n file(s), the champion trained on 4 (same data budget?)"
    fi
}

step_outputs() {
    echo "data/nets/kazakh/fb38-new407.safetensors"
    echo "data/nets/kazakh/fb38-control237.safetensors"
}

step_run() {
    local args
    _resolve
    args="$(args_with_epochs "$(args_with_lr "$TRAIN_BASE_ARGS" "$COLD_LR")" "$COLD_EPOCHS")"
    log "cold recipe (both arms): $args"
    if [ -n "$NEW_DS" ]; then
        # In a pilot that fell back to the 3.8-data pilot file, project the
        # full run from the rows the four real generations will hold.
        if [ "$MODE" = pilot ] && ! bt header "data/datasets/kazakh/selfplay-v38-gen${V38_GENS%% *}.tksp" > /dev/null 2>&1; then
            TRAIN_FULL_WINDOW=$((CAMPAIGN_ROWS_PER_GEN * $(echo "$V38_GENS" | wc -w))) TRAIN_FULL_NEWEST=$CAMPAIGN_ROWS_PER_GEN \
                train_run train-new407 "$(net_out fb38-new407)" "$NEW_DS" "$args"
        else
            train_run train-new407 "$(net_out fb38-new407)" "$NEW_DS" "$args"
        fi
    else
        log "SKIPPED train-new407 (no 407-wide data)"
    fi
    if [ -n "${CTRL_DS// /}" ]; then
        train_run train-control237 "$(net_out fb38-control237)" "$CTRL_DS" "$args"
    else
        log "SKIPPED train-control237 (no 237-wide data)"
    fi
}

step_advice() {
    cat << EOT
This step decides nothing by itself: its two nets are the arms of 3.8-match.
Caveat for the record: the control arm's data (v35b gens 72-75) were self-played by the gen 71-74
champions, the new arm's by v35b-gen75 itself: that favours the new arm slightly. Both arms train from
scratch at COLD_LR for COLD_EPOCHS.
Compare the validation numbers for the record (not a decision): policy_top1_acc and the
opening/middlegame bins in fb38-new407.train.json vs fb38-control237.train.json
(roadmap 3.8's symptom: opening/middlegame loss 2.3-2.6x the endgame's).
Next: \`batch.sh 3.8-match pilot\` (clock step: the machine must be idle).
EOT
}
