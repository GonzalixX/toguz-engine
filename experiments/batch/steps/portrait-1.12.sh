# shellcheck shell=bash
# Step: portrait-1.12. Roadmap 1.12 (machine idle): the opening book's value
# under a clock, the champion's portrait against the panel at
# movetime=100/1000/5000, and the ab-nnue revival trigger (az vs ab-nnue at
# movetime=100 and movetime=20, fixed N, no --sprt).
# Protocols follow the 2026-09 logs (phase6-step4-rerun-opening-book,
# phase6-closing-final-strength-portrait): the book phase uses --opening-plies 0
# so the book is exercised.
#   book-100        az:net,tb,book vs az:net,tb            (opening-plies 0)
#   portrait-N      gauntlet: az:net,tb vs the panel       (balanced suite)
# 2026-10-06: the book (built with az-gen7) loses -292.9 [-339.3, -253.8] for the
# champion fb311c-gen10 at movetime=100 (200 pairs) and lost all 8 pilot pairs at
# 1000 ms, so the portrait's champion plays without it (net + tablebases), on the
# balanced suite rather than from the start position, and the 1000 ms book
# phase was dropped (roadmap 1.12 record).
#   abnnue-100/20   az:net vs ab-nnue:nnue, balanced suite  (bare agents)
# ASSUMPTIONS: pairs 200/100/50 at 100/1000/5000 ms (config.sh); at 1000 and 5000 ms the
# panel is the bare champion, ab-nnue and ab-classic (the weaker rivals' sweeps were saturated
# at 100 ms and would cost hours); ab-nnue and ab-classic play without tablebases or book,
# as in the 2026-09-18 gauntlet.
STEP_DESC="1.12: book on/off at 100 ms, portrait vs panel at 100/1000/5000 ms, ab-nnue trigger at 100/20 ms (clock: alone)"
STEP_ORDER=10
STEP_CLOCK=1
STEP_KIND="arena-clock"

_book_champ() { printf 'az:net=%s,tb=%s,book=%s' "$NET_CHAMPION" "$TB_DIR" "$BOOK"; }
_champ() { printf 'az:net=%s,tb=%s' "$NET_CHAMPION" "$TB_DIR"; }
_bare() { printf 'az:net=%s' "$NET_CHAMPION"; }
_nnue() { printf 'ab-nnue:nnue=%s' "$NNUE_NET"; }

# Rivals of the portrait at a budget (one per line).
_rivals() { # <ms>
    _bare; echo
    _nnue; echo
    echo "ab-classic"
    if [ "$1" = "$MS_SHORT" ]; then
        echo "uct"; echo "greedy-eval"; echo "greedy-capture"; echo "random"
    fi
}

step_preflight() {
    need_bin tk-arena-cli tk-arena-cli
    need_file "opening suite" "$SUITE"
    need_file "champion net" "$NET_CHAMPION"
    need_file "opening book" "$BOOK"
    need_file "NNUE net" "$NNUE_NET"
    need_dir "tablebases (TB_DIR)" "$TB_DIR"
}

step_outputs() {
    echo "experiments/results/$(R 1.12-book-vs-nobook-movetime$MS_SHORT).json"
    echo "experiments/results/$(R 1.12-portrait-movetime$MS_SHORT).json"
    echo "experiments/results/$(R 1.12-portrait-movetime$MS_MID).json"
    echo "experiments/results/$(R 1.12-portrait-movetime$MS_LONG).json"
    echo "experiments/results/$(R 1.12-az-vs-abnnue-movetime$MS_SHORT).json"
    echo "experiments/results/$(R 1.12-az-vs-abnnue-movetime$MS_ABNNUE_SHORT).json"
}

# gauntlet_phase <ms> <full pairs> <pilot pairs> <seed k>
_gauntlet() {
    local ms="$1" full="$2" pilot="$3" seedk="$4" out json pairs bin rivals=() rivals_chk=() r nfull npilot pa
    out="$(R 1.12-portrait-movetime$ms)"
    json="$RUN_RESULTS_DIR/$out.json"
    if [ "$MODE" = full ] && [ -f "$json" ]; then
        rivals_chk=("$(_champ)")
        while IFS= read -r r; do rivals_chk+=("$r"); done < <(_rivals "$ms")
        check_resume_arena "$json" "$full" "$((1048576 * seedk))" "movetime=$ms" "${rivals_chk[@]}"
        log "skip portrait-$ms: $json exists and matches (resume)"
        bt arena-record "$RUN_DIR" "portrait-$ms" --skipped "$json" > /dev/null
        return 0
    fi
    while IFS= read -r r; do rivals+=("$r"); done < <(_rivals "$ms")
    nfull=${#rivals[@]}
    if [ "$MODE" = pilot ]; then pairs="$pilot"; rivals=("${rivals[0]}"); else pairs="$full"; fi
    npilot=${#rivals[@]}
    bin="$(bin_path tk-arena-cli)" || die "tk-arena-cli vanished"
    mkdir -p "$RUN_RESULTS_DIR"
    phase_begin "portrait-$ms" arena-clock pair $((full * nfull))
    phase_conc "$THREADS_CLOCK" "$pairs" "$full"
    local agents=()
    agents+=(--agent "$(_champ)")
    for r in "${rivals[@]}"; do agents+=(--agent "$r"); done
    # Fixed N, no --sprt (the 2026-09-18 gauntlet used one; ADR 0019 wants decisions).
    run_cmd "$bin" gauntlet "${agents[@]}" --ruleset kazakh --pairs "$pairs" \
        --seed $((1048576 * seedk)) --openings "$SUITE" --tc "movetime=$ms" --threads "$THREADS_CLOCK" \
        --event "batch-portrait-$ms" --results-dir "$RUN_RESULTS_DIR" --out "$out"
    pa="$(bt arena-record "$RUN_DIR" "portrait-$ms" "$json")"
    phase_end "${pa% *}" "${pa#* }"
}

step_run() {
    ARENA_OPEN_ARGS="--opening-plies 0" arena_match book-100 arena-clock "$(R 1.12-book-vs-nobook-movetime$MS_SHORT)" \
        "$PAIRS_BOOK_100" "$PILOT_PAIRS_CLOCK" "$SEEDK_BOOK" "movetime=$MS_SHORT" "$THREADS_CLOCK" \
        "$(_book_champ)" "$(_champ)"
    _gauntlet "$MS_SHORT" "$PAIRS_PORTRAIT_100" "$PILOT_PAIRS_CLOCK" "$SEEDK_PORTRAIT"
    _gauntlet "$MS_MID" "$PAIRS_PORTRAIT_1000" "$PILOT_PAIRS_CLOCK" "$((SEEDK_PORTRAIT + 1))"
    _gauntlet "$MS_LONG" "$PAIRS_PORTRAIT_5000" "$PILOT_PAIRS_5000" "$((SEEDK_PORTRAIT + 2))"
    arena_match abnnue-100 arena-clock "$(R 1.12-az-vs-abnnue-movetime$MS_SHORT)" "$PAIRS_ABNNUE" "$PILOT_PAIRS_CLOCK" \
        "$SEEDK_ABNNUE" "movetime=$MS_SHORT" "$THREADS_CLOCK" "$(_bare)" "$(_nnue)"
    arena_match abnnue-20 arena-clock "$(R 1.12-az-vs-abnnue-movetime$MS_ABNNUE_SHORT)" "$PAIRS_ABNNUE" "$PILOT_PAIRS_CLOCK" \
        "$((SEEDK_ABNNUE + 1))" "movetime=$MS_ABNNUE_SHORT" "$THREADS_CLOCK" "$(_bare)" "$(_nnue)"
}

step_advice() {
    cat << EOT
DECISIONS this feeds: roadmap 1.12 (a) the book's value for the champion (NET_CHAMPION, fb311c-gen10) under a clock (book-100: A is the
book side; the 1000 ms leg was dropped on 2026-10-06, see the step header) -> whether the PlayStrategy bot's default net/book moves
(docs/cli.md, python/playstrategy-bot/USAGE.md); (b) the portrait rows of the champion ladder
(experiments/ELO.md "Champion ladder": 1 s and 5 s columns, today "not measured - roadmap 4.6"
for ab-nnue and ab-classic; roadmap 4.6 closes those cells); (c) the ab-nnue revival trigger: revive
the ab-nnue line (roadmap section 9) iff ab-nnue is within ~30 Elo of az at movetime=20.
Results: experiments/results/$(R 1.12-book-vs-nobook-movetime$MS_SHORT).json ... $(R 1.12-az-vs-abnnue-movetime$MS_ABNNUE_SHORT).json.
RECORD (the AI, via the experiment-runner agent): experiments/log/<date>-roadmap-1.12-book-and-portrait.md,
experiments/ELO.md (ladder rows, index), roadmap 1.12 and 2.3/section 9 (trigger verdict), roadmap 4.6
cells it fills. No code is deleted unless the trigger revives or definitively buries ab-nnue.
EOT
}
