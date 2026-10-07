# shellcheck shell=bash
# Step: confirm-4.7. Roadmap 4.7 "Done when": the c_base confirmation at 180k
# and 750k simulations (champion with c_base=2000 vs the same net with the
# constant coefficient). Fixed nodes: shares the machine, but the 750k cell is
# RAM-bound (a game holds two trees of up to 1 GiB, roadmap 4.2).
#   c180k  az:net=<champion>,c_base=2000 vs c_base=1e12 (the constant coefficient:
#          roadmap 4.7's own test `puct_huge_c_base_matches_the_constant_coefficient`),
#          --tc nodes=180000, balanced suite
#   c750k  same at --tc nodes=750000
# CELLS="c180k c750k" selects which run (default all).
STEP_DESC="4.7: c_base 2000 vs constant at 180k and 750k nodes"
STEP_ORDER=8
STEP_CLOCK=0
STEP_KIND="arena-nodes"

CELLS=${CELLS:-"c180k c750k"}
_has() { case " $CELLS " in *" $1 "*) return 0 ;; *) return 1 ;; esac; }

step_preflight() {
    need_bin tk-arena-cli tk-arena-cli
    need_file "opening suite" "$SUITE"
    need_file "champion net" "$NET_CHAMPION"
    [ -n "$TB" ] && need_dir "tablebases (TB)" "$TB"
    return 0
}

step_outputs() {
    _has c180k && echo "experiments/results/$(R 4.7-cbase2000-vs-const-n180k).json"
    _has c750k && echo "experiments/results/$(R 4.7-cbase2000-vs-const-n750k).json"
    return 0
}

step_run() {
    if _has c180k; then
        arena_match c180k arena-nodes "$(R 4.7-cbase2000-vs-const-n180k)" "$PAIRS_47_180K" "$PILOT_PAIRS_MID" \
            "$SEEDK_47_180K" "nodes=$NODES_47_MID" "$THREADS_ARENA" \
            "$(agent_az "$NET_CHAMPION" c_base=2000)" "$(agent_az "$NET_CHAMPION" c_base=1e12)"
    fi
    if _has c750k; then
        arena_match c750k arena-nodes "$(R 4.7-cbase2000-vs-const-n750k)" "$PAIRS_47_750K" "$PILOT_PAIRS_LONG" \
            "$SEEDK_47_750K" "nodes=$NODES_47_LONG" "$THREADS_ARENA_LONG" \
            "$(agent_az "$NET_CHAMPION" c_base=2000)" "$(agent_az "$NET_CHAMPION" c_base=1e12)"
    fi
}

step_advice() {
    cat << EOT
DECISION this feeds: roadmap 4.7 (c_base=2000 stays the az default iff it still wins or ties at
180k/750k; the 64k sweep cell was +41.9 [+7.0, +77.6] on 150 pairs). The 1.1 750k cell (cell11) was
dropped on 2026-10-07 (~20 h) and its code deleted.
Results: $(R 4.7-cbase2000-vs-const-n180k).json, $(R 4.7-cbase2000-vs-const-n750k).json (experiments/results/).
RECORD (the AI, via the experiment-runner agent): experiments/log/<date>-roadmap-4.7-confirmation.md,
experiments/ELO.md (the 4.7 index row), roadmap 4.7 (close), ADR 0016 addendum on the PUCT schedule.
A killed arena cell restarts from pair 0 (the JSON is written at the end). IF c_base loses at long
budgets: the default goes back and the schedule code is deleted (ADR 0021 D7).
EOT
}
