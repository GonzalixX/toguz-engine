# shellcheck shell=bash
# Step: 3.8-data. Roadmap 3.8: four generations of self-play with the 237-wide
# champion; tk-selfplay records 407-wide rows whichever net plays. v35b recipe
# (experiments/v35-sims.sh, experiments/v34-campaign-config.json): 18,000
# games, 128 simulations, 4 random opening plies, temperature 1.0 for 12 plies.
STEP_DESC="3.8: four self-play generations with v35b-gen75 (407-wide records) -> selfplay-v38-gen1..4.tksp"
STEP_ORDER=3
STEP_CLOCK=0
STEP_KIND="selfplay"

_out() { # <gen>
    if [ "$MODE" = pilot ]; then echo "data/pilot/$STEP/selfplay-v38-gen$1.tksp"; else echo "data/datasets/kazakh/selfplay-v38-gen$1.tksp"; fi
}

step_preflight() {
    need_bin tk-selfplay tk-selfplay
    need_file "champion net" "$NET_CHAMPION"
    need_net_width "$NET_CHAMPION" 237
    [ "$MODE" = full ] && need_disk_gb "$DISK_GB_38_DATA"
}

step_outputs() {
    local g
    for g in $V38_GENS; do echo "$(_out "$g")"; done
}

_selfplay_gen() { # <gen> <games>
    local g="$1" games="$2" out part bin res
    out="$(_out "$g")"
    if [ "$MODE" = full ] && res="$(bt header "$out" 2> /dev/null)" && [ "$(echo "$res" | cut -d' ' -f2)" = 407 ]; then
        log "skip gen $g: $out is complete ($res) (resume)"
        return 0
    fi
    bin="$(bin_path tk-selfplay)" || die "tk-selfplay vanished"
    mkdir -p "$(dirname "$out")"
    part="$out.part"
    rm -f "$part"
    if [ "$MODE" = pilot ]; then
        phase_begin "selfplay-pilot" selfplay game $((V38_GAMES * $(echo "$V38_GENS" | wc -w)))
    else
        phase_begin "selfplay-gen$g" selfplay game "$V38_GAMES"
    fi
    run_cmd "$bin" --net "$NET_CHAMPION" --ruleset kazakh --games "$games" \
        --threads "$THREADS_SELFPLAY" --seed $((V38_SEED_BASE + g * 7919)) \
        --simulations "$V38_SIMS" --opening-plies "$V38_OPENING_PLIES" \
        --temperature "$V38_TEMPERATURE" --temperature-plies "$V38_TEMPERATURE_PLIES" \
        --stats --out "$part"
    phase_end "$games"
    res="$(bt header "$part")" || { log "gen $g: $part is not a complete 407-wide dataset ($res)"; return 1; }
    mv "$part" "$out"
    log "gen $g written: $out ($res: records, input width, state)"
}

step_run() {
    local g first
    if [ "$MODE" = pilot ]; then
        first="${V38_GENS%% *}"
        _selfplay_gen "$first" "$PILOT_GAMES" || return 1
    else
        for g in $V38_GENS; do _selfplay_gen "$g" "$V38_GAMES" || return 1; done
    fi
}

step_advice() {
    cat << EOT
This step decides nothing: it produces the data of 3.8-train (the new input's
window: selfplay-v38-gen{$(echo "$V38_GENS" | tr ' ' ',')}.tksp, 407-wide).
NOTE for the record: positions per generation (printed by tk-selfplay above,
~1.9 M expected) should be close to the v35b generations' (1.89-1.91 M); the
roadmap's "same data budget" criterion depends on it. Write them in the 3.8 log.
Next: \`batch.sh 3.8-train pilot\`.
EOT
}
