# shellcheck shell=bash
# Step: 3.11-campaigns. Roadmap 3.11 (with 3.15 and 3.16 inside it): two
# campaigns from the same 407-wide seed net, G generations each, then a fixed-N
# match of their end nets.
#   control    the current recipe: WINDOW=4 WARM_START=1, the v34/v35b asymmetric gate
#              (GATE_ELO0=-20 GATE_ELO1=0 GATE_ACCEPT=not-h0), TRAIN_BASE_ARGS as is
#   treatment  the 3.11 preset: WINDOW=auto WARM_START=1 TRAIN_FROM=latest + the
#              catastrophe gate (elo0=-50, 200 pairs, min 50, not-h0), and 3.16's
#              --samples-per-new-row (SAMPLES_PER_NEW_ROW) instead of --epochs,
#              plus CAMPAIGN_TREATMENT_EXTRA_ARGS (e.g. --late-keep 0.5 for 3.15)
# ASSUMPTION: the control uses the v35b gate, not az-campaign.sh's literal default (+20 H1 gate),
# because "the current recipe" (v34/v35b) used the asymmetric not-h0 gate and the default would reject
# nearly every generation. Both campaigns: SIMS=CAMPAIGN_SIMS (128), GAMES=CAMPAIGN_GAMES (18,000).
# ASSUMPTION: both start at generation 1 with no prior window (identical start by construction).
# The campaigns write experiments/<PREFIX>-campaign-kazakh.csv (+ -config.json), the gate JSONs
# experiments/results/<date>_<PREFIX>-gen<g>-vs-campeona.json, datasets data/datasets/kazakh/selfplay-<PREFIX>-gen*.tksp
# and nets data/nets/kazakh/<PREFIX>-gen*.safetensors.
STEP_DESC="3.11 (+3.15/3.16): control vs treatment campaigns (G gens each) from the 407 seed net; end-net match"
STEP_ORDER=6
STEP_CLOCK=0
STEP_KIND="campaign,arena-nodes"

_prefix_c() { if [ "$MODE" = pilot ]; then echo fbpilot311c; else echo fb311c; fi; }
_prefix_t() { if [ "$MODE" = pilot ]; then echo fbpilot311t; else echo fb311t; fi; }
_gens() { if [ "$MODE" = pilot ]; then echo 1; else echo "$CAMPAIGN_GENS"; fi; }

step_preflight() {
    need_bin tk-selfplay tk-selfplay
    need_bin tk-arena-cli tk-arena-cli
    need_cmd uv "train_az.py and window.py run under uv"
    need_gpu
    need_file "seed net (SEED_NET_311; the 3.8 winner, 407-wide)" "$SEED_NET_311"
    need_net_width "$SEED_NET_311" 407
    need_file "opening suite" "$SUITE"
    [ -n "$TB" ] && need_dir "tablebases (TB)" "$TB"
    [ "$MODE" = full ] && need_disk_gb "$DISK_GB_311"
    case " $TRAIN_BASE_ARGS " in
        *" --samples-per-new-row "*) pf_error "TRAIN_BASE_ARGS has --samples-per-new-row: the control keeps epochs and the treatment adds the replay ratio itself (SAMPLES_PER_NEW_ROW)";;
    esac
}

step_outputs() {
    echo "experiments/fb311c-campaign-kazakh.csv"
    echo "experiments/fb311t-campaign-kazakh.csv"
    echo "experiments/results/$(R 3.11-treatment-vs-control-n1000).json"
}

# Cleanup of a pilot campaign's files (CSV and config are kept in the run dir).
_pilot_cleanup() { # <prefix>
    local p="$1" f
    for f in "experiments/${p}-campaign-kazakh.csv" "experiments/${p}-campaign-config.json"; do
        [ -f "$f" ] && mv "$f" "$RUN_DIR/"
    done
    for f in experiments/results/*_"${p}"-gen*-vs-campeona.*; do
        [ -f "$f" ] && mv "$f" "$RUN_DIR/"
    done
    rm -f data/datasets/kazakh/selfplay-"${p}"-gen*.tksp data/nets/kazakh/"${p}"-gen*
}

# Called by the executor on every exit: a pilot (even a failed one) leaves nothing
# in experiments/, experiments/results/ or data/ (its CSVs and gate JSONs move to the run dir).
step_cleanup() {
    [ "$MODE" = pilot ] || return 0
    _pilot_cleanup "$(_prefix_c)"
    _pilot_cleanup "$(_prefix_t)"
}

# Pilot phases of the one generation of a campaign, from the files it left.
_pilot_phases() { # <label> <prefix> <games> <full_gens> <train_args> <window_rows_full>
    local label="$1" p="$2" games="$3" gens="$4" targs="$5" wrows="$6"
    local csv="experiments/${p}-campaign-kazakh.csv" ds net gate sp_end tr_end gate_end t0 seg row
    local ds_f="data/datasets/kazakh/selfplay-${p}-gen1.tksp" net_f="data/nets/kazakh/${p}-gen1"
    gate="$(ls experiments/results/*_"${p}"-gen1-vs-campeona.json 2> /dev/null | head -n 1)"
    [ -f "$csv" ] && [ -f "$ds_f" ] && [ -f "$net_f.safetensors" ] && [ -n "$gate" ] || { log "pilot phases of $label: files missing, no projection"; return 0; }
    seg="$(tail -n 1 "$csv" | awk -F, '{print $NF}')"
    gate_end="$(date -u -r "$gate" +%Y-%m-%dT%H:%M:%SZ)"
    tr_end="$(date -u -r "$net_f.safetensors" +%Y-%m-%dT%H:%M:%SZ)"
    sp_end="$(date -u -r "$ds_f" +%Y-%m-%dT%H:%M:%SZ)"
    t0="$(date -u -d "@$(($(date -r "$gate" +%s) - seg))" +%Y-%m-%dT%H:%M:%SZ)"
    # self-play: games, from the start of the generation to the dataset's mtime
    printf '%s-selfplay\tselfplay\tgame\t%s\t%s\t%s\t1\t1\t1\t0\t%s\t%s\t\n' "$label" "$games" \
        "$(($(date -r "$ds_f" +%s) - $(date -r "$gate" +%s) + seg))" "$((CAMPAIGN_GAMES * gens))" "$t0" "$sp_end" >> "$RUN_DIR/phases.tsv"
    # training: rows x epochs from <net>.train.json; full = the steady-state window x generations
    TRAIN_FULL_WINDOW="$wrows" TRAIN_FULL_NEWEST="$CAMPAIGN_ROWS_PER_GEN" TRAIN_FULL_MULT="$gens" \
        bt train-record "$RUN_DIR" "$label-train" "$net_f.train.json" --full-args="$targs" \
        --full-window-rows "$wrows" --full-newest-rows "$CAMPAIGN_ROWS_PER_GEN" --full-multiplier "$gens" \
        --start-utc "$sp_end" --end-utc "$tr_end"
    # gate: pairs and seconds from the gate JSON, projected at the pairs a gate really plays
    row="$(bt arena-record "$RUN_DIR" "$label-gate" "$gate" 2> /dev/null)"
    printf '%s-gate\tarena-nodes\tpair\t%s\t%s\t%s\t1\t%s\t%s\t0\t%s\t%s\t\n' "$label" "${row% *}" "${row#* }" \
        "$((CAMPAIGN_GATE_PAIRS_EXPECTED * gens))" "$((PILOT_PAIRS < THREADS_ARENA ? PILOT_PAIRS : THREADS_ARENA))" \
        "$((CAMPAIGN_GATE_PAIRS_EXPECTED < THREADS_ARENA ? CAMPAIGN_GATE_PAIRS_EXPECTED : THREADS_ARENA))" "$tr_end" "$gate_end" >> "$RUN_DIR/phases.tsv"
}

# Run (or resume) one campaign to the last generation.
_campaign() { # <label> <prefix> <train args> <extra env...>
    local label="$1" p="$2" targs="$3"; shift 3
    local csv="experiments/${p}-campaign-kazakh.csv" first=1 last seed="$SEED_NET_311" info champ gens games
    gens="$(_gens)"
    if [ "$MODE" = full ] && [ -s "$csv" ]; then
        # Resume only with the recipe the campaign was launched with.
        local a wnd=2 tfrom=champion chk
        for a in "$@"; do
            case "$a" in WINDOW=*) wnd="${a#WINDOW=}" ;; TRAIN_FROM=*) tfrom="${a#TRAIN_FROM=}" ;; esac
        done
        chk="$(bt check-campaign "experiments/${p}-campaign-config.json" --games "$CAMPAIGN_GAMES" \
            --sims "$CAMPAIGN_SIMS" --window "$wnd" --train-from "$tfrom" --train-args="$targs")" || {
            log "REFUSING to resume $label: the campaign was launched with another recipe:"
            printf '%s\n' "$chk" | sed 's/^/    /'
            log "restore the settings, or move $csv and the config aside to start the campaign over"
            exit 1
        }
        info="$(bt csv-last "$csv")"
        if [ -n "$info" ]; then
            first=$(($(echo "$info" | cut -d' ' -f1) + 1))
            champ="$(echo "$info" | cut -d' ' -f2)"
            seed="data/nets/kazakh/$champ"
            log "resume $label: $csv has generation $((first - 1)); champion $champ"
        fi
    fi
    if [ "$first" -gt "$gens" ]; then log "skip $label: $gens generations already in $csv"; return 0; fi
    games="$CAMPAIGN_GAMES"
    [ "$MODE" = pilot ] && games="$PILOT_CAMPAIGN_GAMES"
    if [ "$MODE" = pilot ]; then
        _pilot_cleanup "$p"
        # The pilot's gate sizes come after "$@" so they win over the preset's.
        run_cmd env PREFIX="$p" GAMES="$games" SIMS="$CAMPAIGN_SIMS" THREADS="$THREADS_SELFPLAY" \
            GATE_THREADS="$THREADS_ARENA" WARM_START=1 "$@" \
            GATE_PAIRS="$PILOT_PAIRS" GATE_MIN_PAIRS="$((PILOT_PAIRS / 2))" \
            SELFPLAY_BIN="$(bin_path tk-selfplay)" ARENA_BIN="$(bin_path tk-arena-cli)" \
            bash experiments/az-campaign.sh "$first" "$gens" "$seed" $targs
    else
        run_cmd env PREFIX="$p" GAMES="$games" SIMS="$CAMPAIGN_SIMS" THREADS="$THREADS_SELFPLAY" \
            GATE_THREADS="$THREADS_ARENA" \
            SELFPLAY_BIN="$(bin_path tk-selfplay)" ARENA_BIN="$(bin_path tk-arena-cli)" \
            WARM_START=1 "$@" \
            bash experiments/az-campaign.sh "$first" "$gens" "$seed" $targs
    fi
}

step_run() {
    local pc pt targs_c targs_t gens final_c final_t info
    pc="$(_prefix_c)"; pt="$(_prefix_t)"
    gens="$(_gens)"
    targs_c="$TRAIN_BASE_ARGS"
    targs_t="$(args_with_spnr "$TRAIN_BASE_ARGS" "$SAMPLES_PER_NEW_ROW") $CAMPAIGN_TREATMENT_EXTRA_ARGS"
    log "control   args: $targs_c"
    log "treatment args: $targs_t"
    _campaign control "$pc" "$targs_c" WINDOW=4 GATE_ELO0=-20 GATE_ELO1=0 GATE_ACCEPT=not-h0
    _campaign treatment "$pt" "$targs_t" WINDOW=auto TRAIN_FROM=latest \
        GATE_ELO0=-50 GATE_ELO1=0 GATE_ACCEPT=not-h0 GATE_PAIRS=200 GATE_MIN_PAIRS=50
    if [ "$MODE" = pilot ]; then
        _pilot_phases control "$pc" "$PILOT_CAMPAIGN_GAMES" "$CAMPAIGN_GENS" "$targs_c" $((4 * CAMPAIGN_ROWS_PER_GEN))
        _pilot_phases treatment "$pt" "$PILOT_CAMPAIGN_GAMES" "$CAMPAIGN_GENS" "$targs_t" $((4 * CAMPAIGN_ROWS_PER_GEN))
    fi
    # End-net match: each campaign's final champion.
    info="$(bt csv-last "experiments/${pc}-campaign-kazakh.csv")"; final_c="data/nets/kazakh/$(echo "$info" | cut -d' ' -f2)"
    info="$(bt csv-last "experiments/${pt}-campaign-kazakh.csv")"; final_t="data/nets/kazakh/$(echo "$info" | cut -d' ' -f2)"
    log "end nets: control $final_c, treatment $final_t"
    arena_match match-end-nets arena-nodes "$(R 3.11-treatment-vs-control-n1000)" "$PAIRS_SCREEN" "$PILOT_PAIRS" \
        "$SEEDK_311" "nodes=$NODES_SCREEN" "$THREADS_ARENA" "$(agent_az "$final_t")" "$(agent_az "$final_c")"
}

step_advice() {
    cat << EOT
DECISION this feeds: roadmap 3.11 (does continuous training on a growing window without a
filtering gate beat the current recipe at equal generations?), 3.15 (if --late-keep was in
CAMPAIGN_TREATMENT_EXTRA_ARGS) and 3.16 (the replay ratio). A positive end-net match for the treatment
adopts the whole preset; the three pieces (window=auto, TRAIN_FROM=latest, samples-per-new-row) are
confounded by design: take them or leave them together, or ablate in a second round.
Read in the CSVs (experiments/fb311c-campaign-kazakh.csv, fb311t-...): the gate verdicts per generation (a
catastrophe gate rejecting is an alarm), val_loss per generation, and seconds per generation (the
same-machine-time comparison). Result: experiments/results/$(R 3.11-treatment-vs-control-n1000).json.
RECORD (the AI, via the experiment-runner agent): experiments/log/<date>-roadmap-3.11-continuous-training.md,
experiments/ELO.md, roadmap 3.11/3.15/3.16 (close or re-cost), ADR 0019 addendum on the gate if the
filter is dropped.
CAVEAT, read before the verdict: the campaigns are compared at EQUAL GENERATIONS, not equal machine time.
The treatment spends less per generation (200-pair gate against 600, ~6 against ~24 samples per new row). A
treatment LOSS is therefore inconclusive at equal time (it may win per hour); a win is conservative. The
record must report the total seconds of both campaigns (the "segundos" column of the two CSVs) next to the Elo.
DELETE THE LOSER (ADR 0021 D7): if the preset wins, the fixed window and WARM_START/TRAIN_FROM=champion paths and
the default +20 gate go from az-campaign.sh; if it loses (and the loss is not explained by the compute gap),
window.py, TRAIN_FROM and --samples-per-new-row go, and --late-keep goes ONLY IF screen-3.15-3.18 did not
already adopt it (then it stays and the recipe in TRAIN_BASE_ARGS keeps it).
EOT
}
