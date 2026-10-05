#!/usr/bin/env bash
# The final measurement batch: one entry point (docs/plans/final-batch.md).
#
#   experiments/batch/batch.sh list                       the steps, in order
#   experiments/batch/batch.sh status [--json]            every step's runs
#   experiments/batch/batch.sh <step> pilot [--bg]        ~5-15 min at small scale
#   experiments/batch/batch.sh <step> full [--fg]         launched detached (nohup)
#   experiments/batch/batch.sh <step> status              one step's runs
#   experiments/batch/batch.sh <step> stop                kill a running run
#
# Pilot runs in the foreground (add --bg to detach it, for pilots longer than
# a tool timeout); full runs are detached and return at once. Each run lives in
# experiments/batch/runs/<step>/<pilot|full>-<UTC>/ with command.txt, run.log,
# monitor.csv and summary.json. Bash: Git Bash on Windows, Linux.
set -u

BATCH_SH="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/$(basename "${BASH_SOURCE[0]}")"
BATCH_DIR="$(dirname "$BATCH_SH")"
REPO_ROOT="$(cd "$BATCH_DIR/../.." && pwd)"
RUNS_DIR="$BATCH_DIR/runs"
cd "$REPO_ROOT" || exit 2

# shellcheck source=config.sh
. "$BATCH_DIR/config.sh"
# shellcheck source=lib.sh
. "$BATCH_DIR/lib.sh"
PY="$(pick_python)" || die "no Python 3 on PATH (python or python3)"

usage() {
    sed -n '2,14p' "$BATCH_SH" | sed 's/^# \{0,1\}//'
    echo
    echo "steps: $(step_names | tr '\n' ' ')"
    exit 2
}

# Steps in roadmap order (STEP_ORDER of each file).
step_names() {
    local f n
    for f in "$BATCH_DIR"/steps/*.sh; do
        n="$(basename "$f" .sh)"
        printf '%s %s\n' "$(grep -m1 '^STEP_ORDER=' "$f" | cut -d= -f2)" "$n"
    done | sort -n | cut -d' ' -f2
}

load_step() { # <step>
    [ -f "$BATCH_DIR/steps/$1.sh" ] || { echo "unknown step '$1'" >&2; usage; }
    STEP="$1"
    # shellcheck disable=SC1090
    . "$BATCH_DIR/steps/$1.sh"
}

cmd_list() {
    local n desc clock last
    printf '%-18s %-6s %s\n' STEP CLOCK DESCRIPTION
    for n in $(step_names); do
        desc="$(grep -m1 '^STEP_DESC=' "$BATCH_DIR/steps/$n.sh" | sed 's/^STEP_DESC=//; s/^"//; s/"$//')"
        clock="$(grep -m1 '^STEP_CLOCK=' "$BATCH_DIR/steps/$n.sh" | cut -d= -f2)"
        [ "$clock" = 1 ] && clock="alone" || clock="-"
        printf '%-18s %-6s %s\n' "$n" "$clock" "$desc"
    done
    echo
    echo "Per step: batch.sh <step> pilot, then batch.sh <step> full; batch.sh status shows both."
    echo "'alone' = runs under a clock: the machine must be idle and nothing else may run."
}

# --- launcher ---------------------------------------------------------------------

launch() { # <step> <mode> <bg|fg>
    local step="$1" mode="$2" how="$3" d alive last code
    load_step "$step"
    MODE="$mode"
    PREFLIGHT_ERRORS=()
    # 1. Guards against double launches and contaminated clocks.
    alive="$(alive_runs)"
    if [ -n "$alive" ]; then
        if [ "${STEP_CLOCK:-0}" = 1 ]; then
            pf_error "a batch run is still going, and $step runs under a clock (nothing else may run): $(echo "$alive" | tr '\n' ' ')"
        elif [ -n "$(alive_runs clock-only)" ]; then
            pf_error "a clock step is running (it needs the machine alone): $(alive_runs clock-only | tr '\n' ' ')"
        elif echo "$alive" | grep -q "/$step/"; then
            pf_error "$step is already running: $(echo "$alive" | grep "/$step/" | tr '\n' ' ')"
        fi
    fi
    if [ "$mode" = full ] && [ "${FORCE:-0}" != 1 ]; then
        last="$(step_runs "$step" full | tail -n 1)"
        if [ -n "$last" ] && [ -f "$last/exit_code" ] && [ "$(cat "$last/exit_code")" = 0 ]; then
            pf_error "the last full run of $step already finished OK ($last); FORCE=1 re-runs it (finished outputs are skipped anyway)"
        fi
    fi
    # 2. The step's own requirements.
    BATCH_DATE="$(batch_date)"
    step_preflight
    # 3. Clock steps: nothing else on the machine, and it must be idle.
    if [ "${STEP_CLOCK:-0}" = 1 ]; then
        d="$(other_tool_processes)"
        if [ -n "$d" ]; then
            pf_error "other batch tools are running (a clock step needs the machine alone): $(echo "$d" | tr '\n' ';')"
        fi
        idle_check
    else
        d="$(other_tool_processes)"
        [ -n "$d" ] && warn "other tk-arena-cli/tk-selfplay/train_az processes are running (fine for fixed-node work, they share the CPU): $(echo "$d" | tr '\n' ';')"
    fi
    preflight_finish

    START_UTC="$(utc_now)"
    RUN_DIR="experiments/batch/runs/$step/$mode-$(date -u +%Y%m%dT%H%M%SZ)"   # relative: native Windows tools get no MSYS paths
    mkdir -p "$RUN_DIR"
    : > "$RUN_DIR/command.txt"
    if [ "$mode" = full ]; then step_outputs > "$RUN_DIR/outputs.txt"; fi
    printf 'run dir: %s\n' "${RUN_DIR#"$REPO_ROOT"/}"

    if [ "$how" = bg ]; then
        local setsid=""
        command -v setsid > /dev/null 2>&1 && setsid="setsid"
        # shellcheck disable=SC2086
        nohup $setsid bash "$BATCH_SH" __exec "$step" "$mode" "$RUN_DIR" >> "$RUN_DIR/run.log" 2>&1 &
        echo $! > "$RUN_DIR/pid"
        disown 2> /dev/null
        sleep 2
        echo "launched $step $mode (pid $(cat "$RUN_DIR/pid")), detached."
        echo "  follow:  tail -f ${RUN_DIR#"$REPO_ROOT"/}/run.log"
        echo "  status:  experiments/batch/batch.sh $step status"
        echo "  stop:    experiments/batch/batch.sh $step stop"
    else
        bash "$BATCH_SH" __exec "$step" "$mode" "$RUN_DIR" 2>&1 | tee -a "$RUN_DIR/run.log"
        code="$(cat "$RUN_DIR/exit_code" 2> /dev/null || echo 1)"
        echo "exit code $code; summary: ${RUN_DIR#"$REPO_ROOT"/}/summary.json"
        return "$code"
    fi
}

# --- executor: the process that actually runs a step ----------------------------------

on_exit() {
    local rc=$?
    trap - EXIT
    stop_monitor
    echo "$rc" > "$RUN_DIR/exit_code"
    finish_meta
    # Optional per-step cleanup (a failed pilot must not leave files in tracked dirs).
    if declare -F step_cleanup > /dev/null; then step_cleanup; fi
    log "step $STEP ($MODE) finished with exit code $rc"
    bt summarize "$RUN_DIR" || true
    if [ "$rc" -eq 0 ]; then
        echo
        step_advice
    fi
    exit "$rc"
}

execute() { # <step> <mode> <run_dir>
    STEP="$1"; MODE="$2"; RUN_DIR="$3"
    local interval="${MONITOR_INTERVAL:-}"
    load_step "$STEP"
    START_UTC="$(utc_now)"
    COMMAND_TXT="$RUN_DIR/command.txt"
    echo $$ > "$RUN_DIR/pid"
    write_meta "$$" "$(cat /proc/$$/winpid 2> /dev/null || echo 0)"
    if [ "$MODE" = pilot ]; then
        RUN_RESULTS_DIR="$RUN_DIR/results"
        interval="${interval:-10}"
    else
        RUN_RESULTS_DIR="experiments/results"
        interval="${interval:-30}"
    fi
    # Pin the result-file date (full) before any step reads it.
    BATCH_DATE="$(batch_date)"
    trap on_exit EXIT
    trap 'exit 130' INT
    trap 'exit 143' TERM
    log "run $STEP $MODE in $RUN_DIR (git $(git rev-parse --short HEAD 2> /dev/null), batch date $BATCH_DATE)"
    start_monitor "$RUN_DIR/monitor.csv" "$interval"
    step_run
}

# --- stop ------------------------------------------------------------------------------

descendants() { # <pid>: prints the pid and all its descendants (Linux/MSYS ps)
    local p="$1" c
    echo "$p"
    for c in $(pgrep -P "$p" 2> /dev/null); do descendants "$c"; done
}

cmd_stop() { # <step>
    local d pid rec cur n=0
    while IFS= read -r d; do
        [ -n "$d" ] || continue
        run_alive "$d" || continue
        pid="$(cat "$d/pid")"
        # Recorded Windows pid, read with sed (an MSYS path inside `python -c` is not converted).
        rec="$(sed -n 's/.*"winpid": *\([0-9][0-9]*\).*/\1/p' "$d/meta.json" 2> /dev/null | head -n 1)"
        if [ "$IS_WIN" = 1 ]; then
            cur="$(cat "/proc/$pid/winpid" 2> /dev/null)"
            [ -n "$rec" ] && [ "$rec" != 0 ] || rec="$cur"
            if [ -n "$cur" ] && [ -n "$rec" ] && [ "$cur" != "$rec" ]; then
                echo "REFUSED $d: pid $pid is now Windows process $cur, the run recorded $rec (pid reused after a reboot?). Not killing; delete the run's pid file if it is stale." >&2
                continue
            fi
            if [ -n "$rec" ] && [ "$rec" != 0 ]; then
                taskkill //F //T //PID "$rec" > /dev/null 2>&1
            else
                echo "WARNING: no Windows pid known for $d; killing the MSYS pid only (a native child may survive: check tasklist)" >&2
                kill -TERM "$pid" > /dev/null 2>&1
            fi
        else
            # Children first: bash defers its TERM trap while a child runs.
            kill -TERM $(descendants "$pid" | tac) > /dev/null 2>&1
        fi
        sleep 2
        if [ ! -f "$d/exit_code" ]; then
            echo 143 > "$d/exit_code"
            utc_now > "$d/end_utc"
            $PY "$BATCH_DIR/bt.py" summarize "$d" > /dev/null
        fi
        echo "stopped $d"
        n=$((n + 1))
    done < <(step_runs "$1")
    [ "$n" = 0 ] && echo "no running run of $1"
    return 0
}

# --- dispatch ----------------------------------------------------------------------------

[ "$#" -ge 1 ] || usage
case "$1" in
    list) cmd_list ;;
    status) shift; exec "$PY" "$BATCH_DIR/status.py" "$@" ;;
    __exec) shift; execute "$@" ;;
    -h | --help | help) usage ;;
    *)
        step="$1"
        [ "$#" -ge 2 ] || usage
        case "$2" in
            pilot)
                how=fg
                [ "${3:-}" = "--bg" ] && how=bg
                launch "$step" pilot "$how"
                ;;
            full)
                how=bg
                [ "${3:-}" = "--fg" ] && how=fg
                launch "$step" full "$how"
                ;;
            status) exec "$PY" "$BATCH_DIR/status.py" --step "$step" ;;
            stop) cmd_stop "$step" ;;
            *) usage ;;
        esac
        ;;
esac
