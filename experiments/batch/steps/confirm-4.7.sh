# shellcheck shell=bash
# Step: confirm-4.7. Roadmap 4.7 "Done when": the c_base confirmation at 180k
# and 750k simulations (champion with c_base=2000 vs the same net with the
# constant coefficient), and the 1.1 750k cell re-run at 200 pairs with the
# winner. Fixed nodes: shares the machine, but the 750k cells are RAM-bound
# (a game holds two trees of up to 1 GiB, roadmap 4.2).
#   c180k  az:net=<champion>,c_base=2000 vs c_base=1e12 (the constant coefficient:
#          roadmap 4.7's own test `puct_huge_c_base_matches_the_constant_coefficient`),
#          --tc nodes=180000, balanced suite
#   c750k  same at --tc nodes=750000
#   cell11 az:...,tb,nodes=750000 vs az:...,tb under --tc nodes=1500000,
#          --opening-plies 8, the 1.1 protocol (log 2026-09-25), c_base now 2000.
# CELLS="c180k c750k cell11" selects which run (default all).
STEP_DESC="4.7: c_base 2000 vs constant at 180k and 750k nodes; 1.1's 750k cell re-run at 200 pairs"
STEP_ORDER=8
STEP_CLOCK=0
STEP_KIND="arena-nodes"

CELLS=${CELLS:-"c180k c750k cell11"}
_has() { case " $CELLS " in *" $1 "*) return 0 ;; *) return 1 ;; esac; }

step_preflight() {
    need_bin tk-arena-cli tk-arena-cli
    need_file "opening suite" "$SUITE"
    need_file "champion net" "$NET_CHAMPION"
    _has cell11 && need_file "1.1 net (NET_1_1)" "$NET_1_1"
    _has cell11 && need_dir "tablebases (TB_DIR, the 1.1 cell used them)" "$TB_DIR"
    [ -n "$TB" ] && need_dir "tablebases (TB)" "$TB"
    return 0
}

step_outputs() {
    _has c180k && echo "experiments/results/$(R 4.7-cbase2000-vs-const-n180k).json"
    _has c750k && echo "experiments/results/$(R 4.7-cbase2000-vs-const-n750k).json"
    _has cell11 && echo "experiments/results/$(R 1.1-az-n750k-vs-n1500k-cbase${CELL11_C_BASE:-2000}).json"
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
    if _has cell11; then
        local cb=""
        [ -n "$CELL11_C_BASE" ] && cb=",c_base=$CELL11_C_BASE"
        ARENA_OPEN_ARGS="--opening-plies 8" arena_match cell11 arena-nodes "$(R 1.1-az-n750k-vs-n1500k-cbase${CELL11_C_BASE:-2000})" \
            "$PAIRS_1_1_750K" "$PILOT_PAIRS_LONG" "$SEEDK_1_1" "nodes=$((2 * NODES_47_LONG))" "$THREADS_ARENA_LONG" \
            "az:net=$NET_1_1,tb=$TB_DIR,nodes=$NODES_47_LONG${cb}" "az:net=$NET_1_1,tb=$TB_DIR${cb}"
    fi
}

step_advice() {
    cat << EOT
DECISIONS this feeds: roadmap 4.7 (c_base=2000 stays the az default iff it still wins or ties at
180k/750k; the 64k sweep cell was +41.9 [+7.0, +77.6] on 150 pairs) and roadmap 1.1 (the 750k cell of the
node-doubling curve: 2N over N is the SIGN-FLIPPED Elo of the printed line, A is the capped side; the old
cell was -13.9 [-53.8, +25.7] on 50 pairs, i.e. no plateau is established either way).
Results: $(R 4.7-cbase2000-vs-const-n180k).json, $(R 4.7-cbase2000-vs-const-n750k).json,
$(R 1.1-az-n750k-vs-n1500k-cbase${CELL11_C_BASE:-2000}).json (experiments/results/).
RECORD (the AI, via the experiment-runner agent): experiments/log/<date>-roadmap-4.7-confirmation.md,
experiments/ELO.md (1.1 curve row for 750k, the 4.7 index row), roadmap 4.7 (close) and 1.1 (replace the
last cell), ADR 0016 addendum on the PUCT schedule.
ORDER MATTERS: cell11 plays c_base=2000 on both sides. If c750k shows c_base=2000 LOSING to the constant
coefficient, re-run cell11 with CELL11_C_BASE=1e12 (FORCE=1 CELLS=cell11; the result name carries the
c_base) so the 1.1 curve is measured under the schedule that stays.
A killed arena cell restarts from pair 0 (the JSON is written at the end); cell11 is one ~23 h match. IF c_base loses at long budgets: the default goes back
and the schedule code is deleted (ADR 0021 D7).
EOT
}
