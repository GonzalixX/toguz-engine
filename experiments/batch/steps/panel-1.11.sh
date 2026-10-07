# shellcheck shell=bash
# Step: panel-1.11. Roadmap 1.11: a round robin among the panel's nets at
# nodes=1000/8000/64000/512000 on the balanced suite (fixed N, no --sprt) via
# experiments/panel.sh, then the joint maximum-likelihood rating
# (python/plots/joint_rating.py). Fixed nodes: shares the machine.
STEP_DESC="1.11: round-robin panel of the nets at nodes 1k/8k/64k/512k (long budgets: champion lineage only) + joint rating"
STEP_ORDER=7
STEP_CLOCK=0
STEP_KIND="arena-nodes"

_nets() { echo $PANEL_NETS $PANEL_EXTRA_NETS; }
_budgets() { if [ "$MODE" = pilot ]; then echo $PILOT_PANEL_BUDGETS; else echo $PANEL_BUDGETS; fi; }
_pairs() { if [ "$MODE" = pilot ]; then echo $PILOT_PANEL_PAIRS; else echo $PANEL_PAIRS; fi; }
# Nets that play at one budget: the long subset from PANEL_LONG_FROM on, else all.
_budget_nets() { # <budget>
    if [ -n "$PANEL_LONG_FROM" ] && [ "$1" -ge "$PANEL_LONG_FROM" ]; then echo $PANEL_NETS_LONG; else _nets; fi
}

step_preflight() {
    local n count=0
    need_bin tk-arena-cli tk-arena-cli
    need_cmd uv "the joint rating runs under uv"
    need_dir "python/plots project" python/plots
    need_file "opening suite" "$SUITE"
    [ -n "$TB" ] && need_dir "tablebases (TB)" "$TB"
    for n in $(_nets); do need_file "panel net" "$n"; count=$((count + 1)); done
    for n in $PANEL_NETS_LONG; do
        case " $(_nets) " in *" $n "*) ;; *) pf_error "PANEL_NETS_LONG entry $n is not in PANEL_NETS / PANEL_EXTRA_NETS" ;; esac
    done
    [ "$(echo $PANEL_NETS_LONG | wc -w)" -ge 2 ] || pf_error "PANEL_NETS_LONG needs at least 2 nets"
    [ "$count" -ge 2 ] || pf_error "the panel needs at least 2 nets (PANEL_NETS / PANEL_EXTRA_NETS)"
    [ "$(echo $(_budgets) | wc -w)" = "$(echo $(_pairs) | wc -w)" ] || pf_error "budgets and pairs lists differ in length"
}

step_outputs() {
    local i j b a c
    local all=($(_nets)) sub
    echo "experiments/log/${BATCH_DATE}-panel.md"
    for b in $PANEL_BUDGETS; do
        sub=" $(_budget_nets "$b") "
        for ((i = 0; i < ${#all[@]}; i++)); do
            case "$sub" in *" ${all[$i]} "*) ;; *) continue ;; esac
            for ((j = i + 1; j < ${#all[@]}; j++)); do
                case "$sub" in *" ${all[$j]} "*) ;; *) continue ;; esac
                a=$(basename "${all[$i]%.safetensors}"); c=$(basename "${all[$j]%.safetensors}")
                echo "experiments/results/${BATCH_DATE}-panel-$b-$a-vs-$c.json"
            done
        done
    done
}

# Pairs and elapsed seconds of the panel JSONs of one budget in RUN_RESULTS_DIR.
_budget_totals() { # <budget>
    local files=("$RUN_RESULTS_DIR"/${BATCH_DATE}-panel-"$1"-*.json)
    [ -f "${files[0]}" ] || { echo "0 0"; return; }
    bt arena-record "$RUN_DIR" "panel-nodes$1" "${files[@]}" 2> /dev/null
}

step_run() {
    local nets=($(_nets)) budgets=($(_budgets)) pairs=($(_pairs)) bi b p np nets_n bin phase tot units pool_units=0 pool_secs=0 pool_conc=1 secs
    local full_b=($PANEL_BUDGETS) full_p=($PANEL_PAIRS) bn
    nets_n=${#nets[@]}
    np=$((nets_n * (nets_n - 1) / 2))
    bin="$(bin_path tk-arena-cli)" || die "tk-arena-cli vanished"
    mkdir -p "$RUN_RESULTS_DIR"
    log "panel: $nets_n nets, $np pairings per budget below ${PANEL_LONG_FROM:-never} (long budgets: $(echo $PANEL_NETS_LONG | wc -w) nets); budgets ${budgets[*]} pairs ${pairs[*]} (full run: ${full_b[*]} / ${full_p[*]})"
    for bi in "${!budgets[@]}"; do
        b="${budgets[$bi]}"; p="${pairs[$bi]}"
        phase="panel-nodes$b"
        bn=($(_budget_nets "$b")); np=$(( ${#bn[@]} * (${#bn[@]} - 1) / 2 ))
        # Pilot unit = pair x knode, so a pilot at 1k/8k projects 64k/512k at equal cost per node.
        # Refuse to resume onto matches played at another size.
        local ej
        for ej in "$RUN_RESULTS_DIR"/${BATCH_DATE}-panel-"$b"-*.json; do
            [ -f "$ej" ] || continue
            chk="$(bt check-arena "$ej" --pairs "$p" --tc "nodes=$b")" || {
                log "REFUSING to resume: $ej is not a panel match at nodes=$b with $p pairs:"
                printf '%s\n' "$chk" | sed 's/^/    /'
                exit 1
            }
        done
        phase_begin "$phase" arena-nodes pair-knode ""
        run_cmd env BUDGETS="$b" PAIRS="$p" TB="$TB" THREADS="$THREADS_PANEL" \
            LONG_FROM="$PANEL_LONG_FROM" NETS_LONG="$PANEL_NETS_LONG" \
            SEED_BASE=$((PANEL_SEED_BASE + bi * 100)) OPENINGS="$SUITE" DATE="$BATCH_DATE" \
            RESULTS_DIR="$RUN_RESULTS_DIR" LOG_DIR="$RUN_DIR" BIN="$bin" SKIP_RATING=1 \
            bash experiments/panel.sh "${nets[@]}"
        tot="$(_budget_totals "$b")"
        units=$(awk -v n="${tot% *}" -v b="$b" 'BEGIN{printf "%.0f", n * b / 1000}')
        secs="${tot#* }"
        # Full-run units of this budget: full pairs at this budget (if listed) x pairings x knodes.
        local fp=0 k
        for k in "${!full_b[@]}"; do [ "${full_b[$k]}" = "$b" ] && fp="${full_p[$k]}"; done
        PH_FULL=$(awk -v p="$fp" -v np="$np" -v b="$b" 'BEGIN{printf "%.0f", p * np * b / 1000}')
        # Matches run one after another, THREADS_PANEL pairs at a time.
        phase_conc "$THREADS_PANEL" "$p" "$fp"
        phase_end "$units" "$secs"
        pool_units=$((pool_units + units))
        pool_conc=$PH_PC
        pool_secs=$(awk -v a="$pool_secs" -v s="$secs" 'BEGIN{print a + s}')
    done
    if [ "$MODE" = pilot ] && [ "$pool_units" -gt 0 ]; then
        # Budgets of the full run that the pilot did not play: same cost per knode.
        local k fb fpp
        for k in "${!full_b[@]}"; do
            fb="${full_b[$k]}"; fpp="${full_p[$k]}"
            case " ${budgets[*]} " in *" $fb "*) continue ;; esac
            bn=($(_budget_nets "$fb")); np=$(( ${#bn[@]} * (${#bn[@]} - 1) / 2 ))
            printf 'panel-nodes%s\tarena-nodes\tpair-knode\t%s\t%s\t%s\t1\t%s\t%s\t0\t%s\t%s\textrapolated from the pilot budgets at equal cost per knode (RAM at this budget NOT exercised: ~2 trees x nodes x 9 x 72 B per game)\n' \
                "$fb" "$pool_units" "$pool_secs" \
                "$(awk -v p="$fpp" -v np="$np" -v b="$fb" 'BEGIN{printf "%.0f", p * np * b / 1000}')" \
                "$pool_conc" "$((fpp < THREADS_PANEL ? fpp : THREADS_PANEL))" \
                "$(utc_now)" "$(utc_now)" >> "$RUN_DIR/phases.tsv"
        done
    fi
    # The joint rating over everything (every match exists now: panel.sh skips them).
    run_cmd env BUDGETS="${budgets[*]}" PAIRS="${pairs[*]}" TB="$TB" THREADS="$THREADS_PANEL" \
        SEED_BASE="$PANEL_SEED_BASE" OPENINGS="$SUITE" DATE="$BATCH_DATE" \
        LONG_FROM="$PANEL_LONG_FROM" NETS_LONG="$PANEL_NETS_LONG" \
        RESULTS_DIR="$RUN_RESULTS_DIR" LOG_DIR="$RUN_DIR" BIN="$bin" \
        bash experiments/panel.sh "${nets[@]}"
    if [ "$MODE" = full ]; then
        cp "$RUN_DIR/${BATCH_DATE}-panel.md" "experiments/log/${BATCH_DATE}-panel.md" 2> /dev/null \
            && log "joint rating table: experiments/log/${BATCH_DATE}-panel.md"
    else
        log "pilot joint rating table: $RUN_DIR/${BATCH_DATE}-panel.md"
    fi
}

step_advice() {
    cat << EOT
DECISION this feeds: roadmap 1.11 (every net rated at the four budgets; the table goes into
experiments/ELO.md). The joint rating is in experiments/log/${BATCH_DATE}-panel.md (copied from the run
dir). Ratings are per opening set x control and never chained with other suites (ADR 0019 addendum
2026-09-28).
RECORD (the AI, via the experiment-runner agent): experiments/log/<date>-roadmap-1.11-panel.md (the
table, per-budget match JSONs by name), experiments/ELO.md "every-control panel" table and index row,
roadmap 1.11 (close it). v35b-gen75 is a panel member and v35c-gen115, fb38-new407 and fb311c-gen10 are in PANEL_EXTRA_NETS; add later winners there and
re-run (finished matches are skipped, only the new pairings play) once they have decided. Budgets
>= PANEL_LONG_FROM (64000) play only PANEL_NETS_LONG (v34-gen60, v35b-gen75, v35c-gen115, fb311c-gen10);
a later winner must be added to PANEL_NETS_LONG as well to be rated at 64k/512k.
EOT
}
