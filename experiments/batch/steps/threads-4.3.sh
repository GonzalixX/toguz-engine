# shellcheck shell=bash
# Step: threads-4.3. Roadmap 4.3 (threads for a single game,
# docs/plans/single-game-threads.md §5 "Bench and Elo"): `az:...,threads=N` against
# `az:...,threads=1`, same net (the champion) and the tablebases (TB_DIR, as the champion is
# deployed and as portrait-1.12 plays), balanced suite. The whole step runs alone
# (STEP_CLOCK=1: the lib has one clock flag per step, not per cell), but only `bench`,
# `cap-t8` and the clock cells need that; `sanity` is fixed nodes.
#   sanity     two matches with the SAME seed, pairs and nodes: threads=8 vs threads=1, and the
#              reference threads=1 vs threads=1. The threaded search is deterministic in the thread
#              count, so the two TKN files must be IDENTICAL once the [White ]/[Black ]/[Event ]
#              lines (the agent specs and the event name) are stripped. Not "an even score": the
#              arena gives each of the four seats its own seed and az draws its Gumbel noise from
#              it, so pairs are not mirrors (crates/tk-arena/src/tournament.rs). Any difference is
#              a BUG and the step fails.
#   bench      cargo bench -p tk-benches --bench mcts -- mcts_gumbel_threads (the 1/2/4/8/16 curve at 20k
#              simulations; the full run adds mcts_gumbel_threads_200k). Output saved as
#              <run dir>/bench-mcts_gumbel_threads.txt. Fails if the net did not load (SKIPPED).
#   m1000-t2/t4/t8   threads=N vs threads=1 at movetime=1000, one game at a time
#   m100-t8          threads=8 vs threads=1 at movetime=100 (dispatch overhead at short control)
#   cap-t8     tk-engine over TKP, Threads 8, `go movetime 10000` on the start position and on
#              CAP_43_SUITE_POSITIONS positions of the balanced suite: whether, and when, the
#              1 GiB tree cap binds (plan §5, option E). Every info line and the bestmove go to
#              <run dir>/cap-t8/.
# Like every clock step of the batch, the clock cells are a fixed-pair decision with no --sprt
# (no step of this batch screens with SPRT); pairs and seeds are in config.sh.
# CELLS="sanity bench m1000-t2 m1000-t4 m1000-t8 m100-t8 cap-t8" selects which run (default all).
STEP_DESC="4.3: threads=N vs threads=1 for one game: TKN-exactness check, bench curve, movetime=1000 (2/4/8) and 100 (8), cap at 10 s (clock: alone)"
STEP_ORDER=11
STEP_CLOCK=1
STEP_KIND="arena-nodes,bench,arena-clock,tkp"

CELLS=${CELLS:-"sanity bench m1000-t2 m1000-t4 m1000-t8 m100-t8 cap-t8"}
_has() { case " $CELLS " in *" $1 "*) return 0 ;; *) return 1 ;; esac; }

# Absolute path usable by a native Windows program too (`pwd -W` in Git Bash, `pwd` elsewhere):
# criterion runs with the benches package as its working directory.
_abs() { # <path>
    local d
    d="$(cd "$(dirname "$1")" && { pwd -W 2> /dev/null || pwd; })"
    echo "$d/$(basename "$1")"
}

# The champion as it is deployed: net and real-game tablebases (TB_DIR, like portrait-1.12), no book.
# The tablebases also put the threaded probe (one Probe per thread) inside the sanity cell.
_az_threads() { # <threads>
    printf 'az:net=%s,tb=%s,threads=%s' "$NET_CHAMPION" "$TB_DIR" "$1"
}

step_preflight() {
    need_file "champion net" "$NET_CHAMPION"
    if _has sanity || _has m1000-t2 || _has m1000-t4 || _has m1000-t8 || _has m100-t8 || _has cap-t8; then
        need_dir "tablebases (TB_DIR)" "$TB_DIR"
    fi
    if _has sanity || _has m1000-t2 || _has m1000-t4 || _has m1000-t8 || _has m100-t8; then
        need_bin tk-arena-cli tk-arena-cli
        need_file "opening suite" "$SUITE"
    fi
    _has cap-t8 && need_bin tk-engine tk-engine
    _has cap-t8 && need_file "opening suite" "$SUITE"
    _has bench && need_cmd cargo "the mcts_gumbel_threads bench"
    return 0
}

step_outputs() {
    _has sanity && echo "experiments/results/$(R 4.3-sanity-t8-vs-t1-nodes$NODES_43_SANITY).json"
    _has sanity && echo "experiments/results/$(R 4.3-sanity-t1-vs-t1-nodes$NODES_43_SANITY).json"
    _has m1000-t2 && echo "experiments/results/$(R 4.3-t2-vs-t1-movetime1000).json"
    _has m1000-t4 && echo "experiments/results/$(R 4.3-t4-vs-t1-movetime1000).json"
    _has m1000-t8 && echo "experiments/results/$(R 4.3-t8-vs-t1-movetime1000).json"
    _has m100-t8 && echo "experiments/results/$(R 4.3-t8-vs-t1-movetime100).json"
    return 0
}

# Fails the step unless the two TKN files are identical once the lines that name the agents and the
# event are stripped: threads=8 must play, move for move, what threads=1 plays from the same seed.
_check_same_tkn() { # <threaded tkn> <reference tkn>
    local a="$1" b="$2" fa fb
    [ -s "$a" ] || { log "sanity: missing or empty $a"; return 1; }
    [ -s "$b" ] || { log "sanity: missing or empty $b"; return 1; }
    fa="$RUN_DIR/sanity-t8.stripped.tkn"
    fb="$RUN_DIR/sanity-t1.stripped.tkn"
    grep -v -e '^\[White ' -e '^\[Black ' -e '^\[Event ' "$a" | tr -d '\r' > "$fa"
    grep -v -e '^\[White ' -e '^\[Black ' -e '^\[Event ' "$b" | tr -d '\r' > "$fb"
    if cmp -s "$fa" "$fb"; then
        log "sanity: TKN identical to the t1-vs-t1 reference ($(grep -c '^\[Result ' "$fa") games): EXACT"
        return 0
    fi
    log "sanity: NOT EXACT, the TKN files differ (first differences, threads=8 then reference):"
    diff "$fa" "$fb" | head -20 | sed 's/^/    /'
    return 1
}

_bench() {
    local filter="mcts_gumbel_threads" out rc net
    # Pilot: two thread counts on the opening, 20k only; full: every id, including the 200k group.
    [ "$MODE" = pilot ] && filter='mcts_gumbel_threads/startpos(_reuse)?/(1|4)$'
    out="$RUN_DIR/bench-mcts_gumbel_threads.txt"
    net="$(_abs "$NET_CHAMPION")"
    # Build first, outside the phase, so the compile is not counted as bench time.
    run_cmd cargo bench -p tk-benches --bench mcts --no-run
    phase_begin bench-threads bench run 1
    quote_cmd env "TK_BENCH_NET=$net" cargo bench -p tk-benches --bench mcts -- "$filter" >> "$COMMAND_TXT"
    log "+ TK_BENCH_NET=$net cargo bench -p tk-benches --bench mcts -- $filter   (output: $out)"
    env "TK_BENCH_NET=$net" cargo bench -p tk-benches --bench mcts -- "$filter" 2>&1 | tee "$out"
    rc=${PIPESTATUS[0]}
    if [ "$rc" -ne 0 ]; then log "FAILED (exit $rc): cargo bench"; exit "$rc"; fi
    # A group whose net did not load prints SKIPPED and succeeds with no data.
    if grep -q SKIPPED "$out"; then
        log "FAILED: the bench skipped a group (the net did not load?): $(grep SKIPPED "$out" | head -n 2 | tr '\n' ' ')"
        exit 1
    fi
    phase_end 1
}

# Moves (before the `;`) of CAP_43_SUITE_POSITIONS lines of the suite, evenly spread, one per line.
_suite_moves() { # <count>
    grep -v '^#' "$SUITE" | tr -d '\r' | grep . | awk -v k="$1" '
        { l[NR] = $0 }
        END { for (i = 0; i < k; i++) { s = l[1 + int(i * NR / k)]; sub(/;.*/, "", s); gsub(/ +$/, "", s); print s } }'
}

# One `go movetime` through tk-engine over TKP: <out> gets every line the engine printed (info and
# bestmove). The feeder waits for the bestmove before sending quit (quit stops a running search).
_tkp_go() { # <moves or empty> <ms> <out>
    local bin pos="position startpos" i=0 max
    bin="$(bin_path tk-engine)" || die "tk-engine vanished"
    [ -n "$1" ] && pos="$pos moves $1"
    max=$(($2 / 500 + 240))   # polls of 0.5 s: the search plus a minute of slack
    : > "$3"
    quote_cmd "$bin" "<TKP: NetFile=$NET_CHAMPION TbPath=$TB_DIR Threads=$CAP_43_THREADS; $pos; go movetime $2>" >> "$COMMAND_TXT"
    log "+ tk-engine: $pos; go movetime $2 (Threads $CAP_43_THREADS) -> $3"
    {
        printf 'tkp\nsetoption name NetFile value %s\nsetoption name TbPath value %s\nsetoption name Threads value %s\n' \
            "$NET_CHAMPION" "$TB_DIR" "$CAP_43_THREADS"
        printf 'isready\nnewgame\n%s\ngo movetime %s\n' "$pos" "$2"
        while ! grep -q '^bestmove' "$3" 2> /dev/null && [ "$i" -lt "$max" ]; do sleep 0.5; i=$((i + 1)); done
        printf 'quit\n'
    } | "$bin" > "$3" 2>&1
    grep -q '^bestmove' "$3" || { log "FAILED: no bestmove in $3"; exit 1; }
}

# Last reported nodes and time of an engine output, and what they would occupy: about 9 nodes per
# simulation x 72 bytes (size_of::<Node>()) against the 1 GiB cap (CLAUDE.md; ADR 0016 addendum 2026-09-26).
_cap_summary() { # <label> <out>
    awk -v label="$1" '
        /^info .*nodes/ { for (i = 1; i < NF; i++) { if ($i == "nodes") n = $(i + 1); if ($i == "time") t = $(i + 1) } }
        /^info string error/ { err = $0 }
        END { gib = n * 9 * 72 / 1073741824
              printf "cap-t8 %-9s nodes=%d time_ms=%d est_tree=%.2f GiB (%.0f %% of the 1 GiB cap)%s\n", label, n, t, gib, 100 * gib, (err == "" ? "" : "  ERROR: " err) }' "$2"
}

_cap() {
    local dir="$RUN_DIR/cap-t8" n=0 total out moves label
    mkdir -p "$dir"
    total=$((1 + CAP_43_SUITE_POSITIONS))
    [ "$MODE" = pilot ] && total=1
    phase_begin cap-t8 tkp position "$((1 + CAP_43_SUITE_POSITIONS))"
    _tkp_go "" "$CAP_43_MS" "$dir/startpos.txt"
    _cap_summary startpos "$dir/startpos.txt" | tee -a "$dir/summary.txt"
    n=1
    if [ "$total" -gt 1 ]; then
        while IFS= read -r moves; do
            label="suite$n"
            out="$dir/$label.txt"
            _tkp_go "$moves" "$CAP_43_MS" "$out"
            _cap_summary "$label" "$out" | tee -a "$dir/summary.txt"
            n=$((n + 1))
        done < <(_suite_moves "$CAP_43_SUITE_POSITIONS")
    fi
    phase_end "$n"
}

step_run() {
    local json jsonref n
    if _has sanity; then
        arena_match sanity arena-nodes "$(R 4.3-sanity-t8-vs-t1-nodes$NODES_43_SANITY)" "$PAIRS_43_SANITY" "$PILOT_PAIRS_43_SANITY" \
            "$SEEDK_43_SANITY" "nodes=$NODES_43_SANITY" "$THREADS_43_SANITY" "$(_az_threads 8)" "$(_az_threads 1)"
        # The reference reuses the same seed K on purpose: same openings, same seat seeds.
        arena_match sanity-ref arena-nodes "$(R 4.3-sanity-t1-vs-t1-nodes$NODES_43_SANITY)" "$PAIRS_43_SANITY" "$PILOT_PAIRS_43_SANITY" \
            "$SEEDK_43_SANITY" "nodes=$NODES_43_SANITY" "$THREADS_43_SANITY" "$(_az_threads 1)" "$(_az_threads 1)"
        json="$RUN_RESULTS_DIR/$(R 4.3-sanity-t8-vs-t1-nodes$NODES_43_SANITY)"
        jsonref="$RUN_RESULTS_DIR/$(R 4.3-sanity-t1-vs-t1-nodes$NODES_43_SANITY)"
        _check_same_tkn "$json.tkn" "$jsonref.tkn" || { log "SANITY FAILED: threads=8 differs from threads=1 at fixed nodes; this is a bug, see the advice"; exit 1; }
    fi
    if _has bench; then _bench; fi
    for n in 2 4 8; do
        if _has "m1000-t$n"; then
            arena_match "m1000-t$n" arena-clock "$(R 4.3-t$n-vs-t1-movetime1000)" "$PAIRS_43_M1000" "$PILOT_PAIRS_43" \
                "$((SEEDK_43_M1000 + n / 4))" "movetime=1000" "$THREADS_43_ARENA" "$(_az_threads "$n")" "$(_az_threads 1)"
        fi
    done
    if _has m100-t8; then
        arena_match m100-t8 arena-clock "$(R 4.3-t8-vs-t1-movetime100)" "$PAIRS_43_M100" "$PILOT_PAIRS_43" \
            "$SEEDK_43_M100" "movetime=100" "$THREADS_43_ARENA" "$(_az_threads 8)" "$(_az_threads 1)"
    fi
    if _has cap-t8; then _cap; fi
}

step_advice() {
    cat << EOT
DECISION this feeds: roadmap 4.3 close (threads for a single game). Two numbers per thread count:
the SPEEDUP of the bench (experiments/batch/runs/<step>/<run>/bench-mcts_gumbel_threads.txt: the
printed "speedup" column and criterion's times, fresh tree and _reuse, 20k and 200k) against the
ceiling of docs/plans/single-game-threads.md §5/§2.5, about 1.72 / 2.55 / 3.19x at 2 / 4 / 8 threads, and
the ELO of threads=N over threads=1 at equal clock (m1000-t2/t4/t8 at movetime=1000, m100-t8 at 100):
A is the threaded side. The 1-thread forest must stay within +-2 % of main (compare the 1-thread rows
with the bench of main).
FLATNESS (the roadmap section 4 follow-up: leaf-parallel with virtual loss, or cross-round pipelining) is
decided by the BENCH ALONE: open it iff the 8-thread speedup is <= 1.15x the 4-thread one. The 1000 ms
cells play 100 pairs (about +-35 Elo each) and measure each N's gain over 1 thread; two such cells cannot
separate t4 from t8, so they do not decide flatness.
SANITY: the cell plays threads=8 vs threads=1 and the reference threads=1 vs threads=1, same seed, pairs and
nodes, and requires the two TKN files to be identical once the [White ]/[Black ]/[Event ] lines are stripped
(<run dir>/sanity-t8.stripped.tkn and sanity-t1.stripped.tkn). If it printed NOT EXACT the step has already
failed: that is a bug in the threaded search, not noise. Do NOT record any Elo; keep both result JSON/TKN
files, take the first differing game from the diff in run.log, hand it to a bug-hunter and re-run the cell
after the fix (FORCE=1 CELLS=sanity). The clock cells are meaningless until it is exact.
CAP: <run dir>/cap-t8/{startpos,suite1..}.txt hold every info line and the bestmove of Threads $CAP_43_THREADS at
movetime=$CAP_43_MS, and summary.txt the last reported nodes and time. tk-engine reports no tree size, so the
size is ESTIMATED as nodes x 9 x 72 bytes (about 9 nodes per simulation, size_of::<Node>() = 72; CLAUDE.md)
against the 1 GiB cap: the cap binds at about 1 GiB / (9 x 72 B) = 1.66 M simulations, so a position near or
above 100 % is one where it binds. The progress info lines carry only nodes (no time), so WHEN it binds is
read from the nodes-per-second of the final line (nodes / time). Compare with monitor.csv's RAM peak over the
cap-t8 phase (phases.tsv). Feeds plan §5 option E.
Results: experiments/results/$(R 4.3-sanity-t8-vs-t1-nodes$NODES_43_SANITY).json (+ .tkn), $(R 4.3-sanity-t1-vs-t1-nodes$NODES_43_SANITY).json (+ .tkn),
$(R 4.3-t2-vs-t1-movetime1000).json, $(R 4.3-t4-vs-t1-movetime1000).json, $(R 4.3-t8-vs-t1-movetime1000).json,
$(R 4.3-t8-vs-t1-movetime100).json.
RECORD (the AI, via the experiment-runner agent; the bench via perf-optimizer): experiments/log/<date>-roadmap-4.3-threads.md,
an experiments/ELO.md row, benches/RESULTS.md (the mcts_gumbel_threads table), an ADR 0016 addendum,
roadmap 4.3 close, and the roadmap section 4 follow-up if the bench says 4 -> 8 threads is flat (above).
COST: the clock cells play one game at a time (THREADS_43_ARENA=1): a 100-pair movetime=1000 cell is ~6.5 h,
so the full step is ~21 h; cap-t8 is ~1 minute per position. Read the pilot's projection before launching.
A killed arena cell restarts from pair 0.
EOT
}
