# shellcheck shell=bash
# Shared helpers of the final measurement batch. Sourced by batch.sh (and so by
# every step in steps/). Runs in Git Bash on Windows and in Linux.
#
# Conventions
#   * Everything runs from the repository root; paths are relative to it (the
#     Rust binaries and train_az.py are given relative paths, never MSYS
#     absolute ones, which Windows programs would not understand).
#   * A run is one invocation of a step in one mode, in
#     experiments/batch/runs/<step>/<pilot|full>-<UTC>/:
#       command.txt  every command executed, literal
#       run.log      all output (gitignored)
#       monitor.csv  resource samples (30 s, pilot 10 s)
#       phases.tsv / results.tsv   units and arena results (see bt.py)
#       meta.json  pid  exit_code  machine.json  outputs.txt  summary.json
#   * Steps call run_cmd, phase_begin/phase_end, arena_match, train_run; they
#     never write the records of the decision (the AI does, docs/plans/final-batch.md).

case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*) IS_WIN=1 ;;
    *) IS_WIN=0 ;;
esac

# --- small utilities ----------------------------------------------------------

utc_now() { date -u +%Y-%m-%dT%H:%M:%SZ; }
log() { printf '[%s] %s\n' "$(date -u +%H:%M:%S)" "$*"; }
warn() { printf '[%s] WARNING: %s\n' "$(date -u +%H:%M:%S)" "$*" >&2; }
die() { printf 'ERROR: %s\n' "$*" >&2; exit 2; }

pick_python() {
    local c
    for c in python python3; do
        if command -v "$c" > /dev/null 2>&1 \
            && "$c" -c 'import sys; sys.exit(0 if sys.version_info[0] == 3 else 1)' > /dev/null 2>&1; then
            echo "$c"
            return 0
        fi
    done
    return 1
}

# Quote a command the way a shell would need it back (command.txt is literal).
quote_cmd() { printf '%q ' "$@"; printf '\n'; }

# Binary directory: honours CARGO_TARGET_DIR like cargo does.
bin_dir() { echo "${CARGO_TARGET_DIR:-$REPO_ROOT/target}/release"; }

# Path of a built binary (relative to the repo when it lives under it), or fail.
bin_path() {
    local d p
    d="$(bin_dir)"
    for p in "$d/$1" "$d/$1.exe"; do
        if [ -f "$p" ]; then
            case "$p" in
                "$REPO_ROOT"/*) echo "./${p#"$REPO_ROOT"/}" ;;
                *) echo "$p" ;;
            esac
            return 0
        fi
    done
    return 1
}

# --- resource sampling --------------------------------------------------------

# CPU load in whole percent, sampled over $1 seconds on Linux (the Windows
# counter is itself an average over the last interval).
cpu_pct_linux() {
    local s="${1:-1}" u1 n1 sy1 i1 w1 q1 sq1 st1 u2 n2 sy2 i2 w2 q2 sq2 st2 t1 t2 id1 id2
    read -r _ u1 n1 sy1 i1 w1 q1 sq1 st1 _ < /proc/stat
    sleep "$s"
    read -r _ u2 n2 sy2 i2 w2 q2 sq2 st2 _ < /proc/stat
    t1=$((u1 + n1 + sy1 + i1 + w1 + q1 + sq1 + st1))
    t2=$((u2 + n2 + sy2 + i2 + w2 + q2 + sq2 + st2))
    id1=$((i1 + w1))
    id2=$((i2 + w2))
    if [ $((t2 - t1)) -le 0 ]; then echo 0; return; fi
    echo $(((100 * ((t2 - t1) - (id2 - id1))) / (t2 - t1)))
}

# Windows: "cpu,ram_used_gb,ram_total_gb" with a '.' decimal point whatever the
# locale (the reference machine is a Spanish Windows).
win_cpu_ram() {
    powershell -NoProfile -Command '$c=(Get-CimInstance Win32_Processor | Measure-Object -Property LoadPercentage -Average).Average; $o=Get-CimInstance Win32_OperatingSystem; $t=$o.TotalVisibleMemorySize/1048576; $u=$t-($o.FreePhysicalMemory/1048576); [string]::Format([Globalization.CultureInfo]::InvariantCulture,"{0},{1:F2},{2:F2}",$c,$u,$t)' 2> /dev/null | tr -d '\r'
}

# "util,mem_mb,power_w" of the first GPU, fields blank when absent/unsupported.
gpu_sample() {
    local out
    command -v nvidia-smi > /dev/null 2>&1 || { echo ",,"; return; }
    out="$(nvidia-smi --query-gpu=utilization.gpu,memory.used,power.draw --format=csv,noheader,nounits 2> /dev/null | head -n 1 | tr -d ' \r')"
    [ -n "$out" ] || { echo ",,"; return; }
    echo "$out" | sed 's/\[N\/A\]//g; s/N\/A//g'
}

# One monitor.csv row (without the trailing newline).
monitor_row() {
    local cpu ram_used ram_total gpu cr
    if [ "$IS_WIN" = 1 ]; then
        cr="$(win_cpu_ram)"
        cpu="${cr%%,*}"
        ram_used="$(echo "$cr" | cut -d, -f2)"
        ram_total="$(echo "$cr" | cut -d, -f3)"
    else
        cpu="$(cpu_pct_linux 1)"
        ram_used="$(awk '/^MemTotal:/ {t=$2} /^MemAvailable:/ {a=$2} END {printf "%.2f", (t-a)/1048576}' /proc/meminfo)"
        ram_total="$(awk '/^MemTotal:/ {printf "%.2f", $2/1048576}' /proc/meminfo)"
    fi
    gpu="$(gpu_sample)"
    printf '%s,%s,%s,%s,%s' "$(utc_now)" "$cpu" "$ram_used" "$ram_total" "$gpu"
}

# Background sampler: appends a row every $2 seconds to $1 until killed.
monitor_loop() {
    local csv="$1" interval="$2"
    trap 'exit 0' TERM INT
    [ -s "$csv" ] || echo "utc,cpu_pct,ram_used_gb,ram_total_gb,gpu_util_pct,gpu_mem_mb,gpu_power_w" > "$csv"
    while :; do
        # Exit when the executor (this subshell's parent, $$) is gone: a killed
        # run must not leave a sampler appending to monitor.csv for ever.
        kill -0 "$$" > /dev/null 2>&1 || exit 0
        monitor_row >> "$csv"
        echo >> "$csv"
        sleep "$interval"
    done
}

MONITOR_PID=""
start_monitor() { # <csv> <interval_s>
    monitor_loop "$1" "$2" &
    MONITOR_PID=$!
}
stop_monitor() {
    if [ -n "$MONITOR_PID" ]; then
        kill "$MONITOR_PID" > /dev/null 2>&1
        wait "$MONITOR_PID" > /dev/null 2>&1
        MONITOR_PID=""
    fi
}

# --- preflight ---------------------------------------------------------------

PREFLIGHT_ERRORS=()
MISSING_PKGS=()

pf_error() { PREFLIGHT_ERRORS+=("$*"); }

need_bin() { # <binary> <cargo package>
    bin_path "$1" > /dev/null || {
        pf_error "missing binary $1 in $(bin_dir)"
        case " ${MISSING_PKGS[*]:-} " in *" $2 "*) ;; *) MISSING_PKGS+=("$2") ;; esac
    }
}
need_file() { # <what> <path>
    [ -f "$2" ] || pf_error "missing $1: $2"
}
need_dir() {
    [ -d "$2" ] || pf_error "missing $1 directory: $2"
}
# A file that must exist AND be a complete .tksp of the given input width.
need_tksp() { # <path> <width|any>
    local out
    if [ ! -f "$1" ]; then pf_error "missing dataset: $1"; return; fi
    out="$(bt header "$1" 2>&1)" || { pf_error "dataset $1 is not a complete .tksp ($out)"; return; }
    if [ "$2" != any ] && [ "$(echo "$out" | cut -d' ' -f2)" != "$2" ]; then
        pf_error "dataset $1 is $(echo "$out" | cut -d' ' -f2) wide, expected $2"
    fi
}
need_net_width() { # <path> <width>
    local w
    [ -f "$1" ] || return 0
    w="$(bt net-width "$1" 2>&1)" || { pf_error "cannot read the net $1 ($w)"; return; }
    [ "$w" = "$2" ] || pf_error "net $1 has $w inputs, expected $2"
}
need_cmd() { # <command> <why>
    command -v "$1" > /dev/null 2>&1 || pf_error "missing command '$1' ($2)"
}
need_disk_gb() { # <gb>
    local avail_kb
    avail_kb="$(df -Pk . 2> /dev/null | awk 'NR==2 {print $4}')"
    if [ -n "$avail_kb" ] && [ "$avail_kb" -lt $(($1 * 1048576)) ]; then
        pf_error "only $((avail_kb / 1048576)) GB free on this disk, this step wants $1 GB (edit DISK_GB_* in config.sh to override)"
    fi
}
# GPU for training: refuse a CPU run unless ALLOW_CPU=1 (days instead of minutes).
need_gpu() {
    local ok
    if [ "${ALLOW_CPU:-0}" = 1 ]; then warn "ALLOW_CPU=1: training may run on the CPU"; return; fi
    ok="$(cd python/az && uv run python -c 'import torch; print(torch.cuda.is_available())' 2> /dev/null | tail -n 1 | tr -d '\r')"
    [ "$ok" = "True" ] || pf_error "torch.cuda.is_available() is '$ok': run \`experiments/batch/batch.sh build full\` (uv sync) and check nvidia-smi; ALLOW_CPU=1 forces a CPU run"
}

preflight_finish() {
    local e
    if [ "${#PREFLIGHT_ERRORS[@]}" -eq 0 ]; then return 0; fi
    printf 'PREFLIGHT FAILED (%s %s):\n' "$STEP" "$MODE" >&2
    for e in "${PREFLIGHT_ERRORS[@]}"; do printf '  - %s\n' "$e" >&2; done
    if [ "${#MISSING_PKGS[@]}" -gt 0 ]; then
        printf 'Build the binaries with:\n  cargo build --release%s\n' \
            "$(printf ' -p %s' "${MISSING_PKGS[@]}")" >&2
        printf '(or `experiments/batch/batch.sh build full`)\n' >&2
    fi
    exit 2
}

# Names of the batch's tools running outside this run, one per line.
other_tool_processes() {
    if [ "$IS_WIN" = 1 ]; then
        { tasklist 2> /dev/null | tr -d '\r' | awk '{print $1}' | grep -iE '^(tk-arena-cli|tk-selfplay|tk-engine)\.exe$'
          powershell -NoProfile -Command "Get-CimInstance Win32_Process -Filter \"Name='python.exe'\" | Where-Object { \$_.CommandLine -match 'train_az' } | ForEach-Object { 'train_az.py (pid ' + \$_.ProcessId + ')' }" 2> /dev/null | tr -d '\r'
        } | sort | uniq -c
    else
        { pgrep -lx 'tk-arena-cli|tk-selfplay|tk-engine'
          pgrep -f '^[^ ]*python[0-9.]* .*train_az\.py' | sed 's/^/train_az.py pid /'
        } 2> /dev/null | head -20
    fi
}

# Is the run dir's process alive? exit_code absent AND (pid alive OR fresh monitor).
run_alive() { # <run_dir>
    local d="$1" pid mtime now
    [ -d "$d" ] || return 1
    [ -f "$d/exit_code" ] && return 1
    [ -f "$d/pid" ] || return 1
    pid="$(cat "$d/pid" 2> /dev/null)"
    if [ -n "$pid" ] && kill -0 "$pid" > /dev/null 2>&1; then return 0; fi
    if [ -f "$d/monitor.csv" ]; then
        mtime="$(date -r "$d/monitor.csv" +%s 2> /dev/null || echo 0)"
        now="$(date +%s)"
        [ $((now - mtime)) -lt 150 ] && return 0
    fi
    return 1
}

# All run dirs of a step (any mode), oldest first.
step_runs() { # <step> [mode]
    local mode="${2:-*}"
    # shellcheck disable=SC2086
    ls -d "$RUNS_DIR/$1/"$mode-* 2> /dev/null | sort
}

# A run still going whose step needs the machine alone (meta clock=true), or
# any run of this step. Prints the offending dirs.
alive_runs() { # [clock-only]
    local d
    for d in "$RUNS_DIR"/*/*/; do
        d="${d%/}"
        run_alive "$d" || continue
        if [ "${1:-}" = clock-only ]; then
            grep -q '"clock": true' "$d/meta.json" 2> /dev/null || continue
        fi
        echo "$d"
    done
}

cpu_reading() {
    local r
    if [ "$IS_WIN" = 1 ]; then
        r="$(powershell -NoProfile -Command '(Get-CimInstance Win32_Processor).LoadPercentage' 2> /dev/null | tr -d '\r' | head -n 1)"
    else
        r="$(cpu_pct_linux 1)"
    fi
    # Anything but a plain integer (an empty or localised answer) counts as busy.
    case "$r" in '' | *[!0-9]*) r=100 ;; esac
    echo "$r"
}

# Three CPU readings, all below IDLE_LOAD_MAX, or refuse (ADR 0019 addendum).
idle_check() {
    local i r readings=()
    if [ "${SKIP_IDLE_CHECK:-0}" = 1 ]; then warn "SKIP_IDLE_CHECK=1: not checking that the machine is idle"; return 0; fi
    sleep 2   # let the load of our own startup (powershell, uv, cargo) settle
    for i in 1 2 3; do
        r="$(cpu_reading)"
        readings+=("$r")
        sleep 3
    done
    for r in "${readings[@]}"; do
        if [ "$r" -ge "$IDLE_LOAD_MAX" ]; then
            pf_error "machine not idle: CPU load readings ${readings[*]} % (need all < ${IDLE_LOAD_MAX} %). Close whatever is running (browsers, other agents, an orphaned process) and retry; this step runs under a clock"
            return 1
        fi
    done
    log "idle check passed: CPU load ${readings[*]} %"
}

# --- run lifecycle (inside the detached/foreground executor) ---------------------

COMMAND_TXT=""
RUN_RESULTS_DIR=""   # where arena JSONs go: run dir (pilot) or experiments/results (full)
PH_NAME=""; PH_KIND=""; PH_UNIT=""; PH_FULL=""; PH_SCALE=1; PH_T0=0; PH_UTC0=""; PH_PC=1; PH_FC=1

# Run a command: log it literally, run it, die with its status on failure.
run_cmd() {
    local rc
    quote_cmd "$@" >> "$COMMAND_TXT"
    log "+ $(quote_cmd "$@")"
    "$@"
    rc=$?
    if [ "$rc" -ne 0 ]; then
        log "FAILED (exit $rc): $(quote_cmd "$@")"
        exit "$rc"
    fi
}
# Same, but returns the status instead of exiting (the caller decides).
run_cmd_soft() {
    local rc
    quote_cmd "$@" >> "$COMMAND_TXT"
    log "+ $(quote_cmd "$@")"
    "$@"
    rc=$?
    [ "$rc" -ne 0 ] && log "exit $rc: $(quote_cmd "$@")"
    return "$rc"
}

phase_begin() { # <name> <kind> <unit> <full_units> [scale]
    PH_NAME="$1"; PH_KIND="$2"; PH_UNIT="$3"; PH_FULL="$4"; PH_SCALE="${5:-1}"; PH_PC=1; PH_FC=1
    PH_T0="$(date +%s.%N)"; PH_UTC0="$(utc_now)"
    log "== phase $PH_NAME ($PH_KIND; unit $PH_UNIT; full run = ${PH_FULL:-?} units)"
}
# Concurrency of the phase (workers busy): a pilot of fewer pairs than threads
# does not fill the machine, the full run will. min(threads, pairs) of each.
phase_conc() { # <threads> <pilot_pairs> <full_pairs>
    PH_PC=$(($2 < $1 ? $2 : $1)); PH_FC=$(($3 < $1 ? $3 : $1))
    [ "$PH_PC" -ge 1 ] || PH_PC=1; [ "$PH_FC" -ge 1 ] || PH_FC=1
}
phase_end() { # <done_units> [seconds] [overhead_s] [note]
    local secs="${2:-$(awk -v a="$PH_T0" -v b="$(date +%s.%N)" 'BEGIN { printf "%.2f", b - a }')}"
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
        "$PH_NAME" "$PH_KIND" "$PH_UNIT" "$1" "$secs" "$PH_FULL" "$PH_SCALE" "$PH_PC" "$PH_FC" "${3:-0}" \
        "$PH_UTC0" "$(utc_now)" "${4:-}" >> "$RUN_DIR/phases.tsv"
    log "== phase $PH_NAME done: $1 $PH_UNIT in ${secs} s"
}

# bt.py never prints "\r" (see its main), but strip it anyway: a stray one would
# break the `[ "$a" = "$b" ]` comparisons of Git Bash.
bt() {
    local out rc
    out="$($PY "$BATCH_DIR/bt.py" "$@")"
    rc=$?
    printf '%s\n' "${out//$'\r'/}"
    return $rc
}

# --- arena ------------------------------------------------------------------------

# Agent spec of an az net, with the screen's tablebases (TB) when set.
agent_az() { # <net> [extra k=v,...]
    local spec="az:net=$1"
    [ -n "${TB:-}" ] && spec="$spec,tb=$TB"
    [ -n "${2:-}" ] && spec="$spec,$2"
    printf '%s' "$spec"
}

# Refuse to skip an existing result that is not the match being asked for.
check_resume_arena() { # <json> <pairs> <seed> <tc> [agents...]
    local json="$1" pairs="$2" seed="$3" tc="$4" chk
    shift 4
    chk="$(bt check-arena "$json" --pairs "$pairs" --seed "$seed" --tc "$tc" --agents "$@")" || {
        log "REFUSING to resume: $json is not the requested match:"
        printf '%s\n' "$chk" | sed 's/^/    /'
        log "move or delete $json (or restore the settings) and relaunch"
        exit 1
    }
}

# arena_match <phase> <kind> <out> <full_pairs> <pilot_pairs> <seed_k> <tc> <threads> <agentA> <agentB> [extra match args]
#   Fixed-N decision: no --sprt. Opening args default to the balanced suite;
#   override per call with `ARENA_OPEN_ARGS="--opening-plies 0" arena_match ...`.
#   pilot: pilot pairs, JSON in the run dir; full: full pairs, JSON in
#   experiments/results, skipped if it already exists (resume).
arena_match() {
    local phase="$1" kind="$2" out="$3" full="$4" pilot="$5" seedk="$6" tc="$7" threads="$8" a="$9" b="${10}"
    shift 10
    local pairs json bin pa
    if [ "$MODE" = pilot ]; then pairs="$pilot"; else pairs="$full"; fi
    json="$RUN_RESULTS_DIR/$out.json"
    if [ "$MODE" = full ] && [ -f "$json" ]; then
        check_resume_arena "$json" "$full" "$((1048576 * seedk))" "$tc" "$a" "$b"
        log "skip $phase: $json already exists and matches (resume; an arena cell restarts from pair 0, its JSON is written at the end)"
        bt arena-record "$RUN_DIR" "$phase" --skipped "$json" > /dev/null
        return 0
    fi
    bin="$(bin_path tk-arena-cli)" || die "tk-arena-cli vanished"
    # shellcheck disable=SC2086
    phase_begin "$phase" "$kind" pair "$full"
    phase_conc "$threads" "$pairs" "$full"
    mkdir -p "$RUN_RESULTS_DIR"
    # shellcheck disable=SC2086
    run_cmd "$bin" match --agent "$a" --agent "$b" --ruleset kazakh --pairs "$pairs" \
        --seed $((1048576 * seedk)) ${ARENA_OPEN_ARGS:---openings $SUITE} --tc "$tc" \
        --threads "$threads" --event "batch-$phase" --results-dir "$RUN_RESULTS_DIR" --out "$out" "$@"
    pa="$(bt arena-record "$RUN_DIR" "$phase" "$json")" || { log "arena-record failed for $phase ($json missing?)"; exit 1; }
    phase_end "${pa% *}" "${pa#* }"
}

# --- training ---------------------------------------------------------------------

# Argument string without its epoch budget (--epochs N and
# --samples-per-new-row K are mutually exclusive in train_az.py), with the
# given budget appended: `args_with_epochs "<args>" 6` or
# `args_with_spnr "<args>" 6`.
_strip_epoch_flags() {
    local out="" skip=0 t
    for t in $1; do
        if [ "$skip" = 1 ]; then skip=0; continue; fi
        case "$t" in
            --epochs | --samples-per-new-row) skip=1 ;;
            --epochs=* | --samples-per-new-row=*) ;;
            *) out="$out $t" ;;
        esac
    done
    echo "${out# }"
}
# Argument string with `--lr X` (or `--lr=X`) replaced by `--lr <value>`.
args_with_lr() { # <args> <lr>
    local out="" skip=0 t
    for t in $1; do
        if [ "$skip" = 1 ]; then skip=0; continue; fi
        case "$t" in
            --lr) skip=1 ;;
            --lr=*) ;;
            *) out="$out $t" ;;
        esac
    done
    echo "${out# } --lr $2"
}
args_with_epochs() { echo "$(_strip_epoch_flags "$1") --epochs $2"; }
args_with_spnr() { echo "$(_strip_epoch_flags "$1") --samples-per-new-row $2"; }

# The default 237-wide window: the last four selfplay-v35b-gen*.tksp by number.
default_window() {
    local f g
    for f in data/datasets/kazakh/selfplay-v35b-gen*.tksp; do
        [ -f "$f" ] || continue
        g="${f##*-gen}"; g="${g%.tksp}"
        case "$g" in '' | *[!0-9]*) continue ;; esac
        echo "$g $f"
    done | sort -n | tail -n 4 | cut -d' ' -f2
}

# train_run <phase> <out_prefix> <datasets (space separated)> <args> [--init net]
#   Trains one net with python/az/train_az.py from the repo root. Pilot: out
#   under data/pilot/, args shrunk (1 epoch, PILOT_TRAIN_ROWS rows, small
#   validation) and no resume. Full: skipped when <out>.safetensors and
#   <out>.train.json both exist.
#   `args` is the FULL argument string (with its epoch budget); the pilot
#   rewrites it itself. The projection of the full run's seconds takes its
#   rows from the dataset headers, or from TRAIN_FULL_WINDOW/_NEWEST/_MULT when
#   the full files do not exist yet.
train_run() {
    local phase="$1" out="$2" datasets="$3" fargs="$4" init="${5:-}"
    local run_args="$fargs" ds=()
    # shellcheck disable=SC2206
    ds=($datasets)
    if [ "$MODE" = pilot ]; then
        run_args="$(args_with_epochs "$fargs" 1) --window-max-records $PILOT_TRAIN_ROWS --val-fraction $PILOT_VAL_FRACTION"
    elif [ -f "$out.safetensors" ] && [ -f "$out.train.json" ]; then
        local chk chk_init=()
        [ -n "$init" ] && chk_init=(--init "$init")
        chk="$(bt check-train "$out.train.json" --datasets "${ds[@]}" "${chk_init[@]}" --args="$fargs")" || {
            log "REFUSING to resume: $out.* was not trained by the requested recipe:"
            printf '%s\n' "$chk" | sed 's/^/    /'
            log "move or delete $out.* (or restore the recipe) and relaunch"
            exit 1
        }
        log "skip $phase: $out.safetensors already trained with this recipe (resume)"
        return 0
    fi
    local init_args=()
    [ -n "$init" ] && init_args=(--init "$init")
    phase_begin "$phase" train row-epoch ""
    mkdir -p "$(dirname "$out")"
    # shellcheck disable=SC2086
    run_cmd uv run --project python/az python python/az/train_az.py \
        --dataset "${ds[@]}" --out "$out" "${init_args[@]}" $run_args
    if [ -n "${TRAIN_FULL_WINDOW:-}" ]; then
        # The full run's files do not exist yet (campaigns, pilot fallback):
        # TRAIN_FULL_WINDOW rows in the window, TRAIN_FULL_NEWEST in the newest
        # file, TRAIN_FULL_MULT trainings.
        bt train-record "$RUN_DIR" "$phase" "$out.train.json" --full-args="$fargs" \
            --full-window-rows "$TRAIN_FULL_WINDOW" --full-newest-rows "${TRAIN_FULL_NEWEST:-$TRAIN_FULL_WINDOW}" \
            --full-multiplier "${TRAIN_FULL_MULT:-1}" || { log "train-record failed for $phase"; exit 1; }
    else
        bt train-record "$RUN_DIR" "$phase" "$out.train.json" --full-args="$fargs" --full-datasets "${ds[@]}" \
            || { log "train-record failed for $phase"; exit 1; }
    fi
    # train-record wrote the phases.tsv row itself; drop the phase state.
    PH_NAME=""
}

# Name of a result JSON of the batch: <batch date>-fb-<what> ("fb" = final batch).
R() { echo "${BATCH_DATE}-fb-$1"; }

# Datasets of the 237-wide screens/control: $1 if non-empty, else the default window.
window_or_default() { # <override>
    if [ -n "$1" ]; then echo "$1"; else default_window | tr '\n' ' '; fi
}

# --- run bookkeeping -----------------------------------------------------------------

write_meta() { # <pid> <winpid>
    local clock=false
    [ "${STEP_CLOCK:-0}" = 1 ] && clock=true
    cat > "$RUN_DIR/meta.json" << EOF
{
  "step": "$STEP",
  "mode": "$MODE",
  "start_utc": "$START_UTC",
  "clock": $clock,
  "kind": "${STEP_KIND:-}",
  "pid": ${1:-0},
  "winpid": ${2:-0},
  "git_commit": "$(git rev-parse --short HEAD 2> /dev/null)",
  "host": "$(hostname 2> /dev/null)"
}
EOF
}

finish_meta() { utc_now > "$RUN_DIR/end_utc"; }

# Output prefix of a net a step trains: data/pilot/<step>/ in a pilot (never
# mistaken for a finished net on resume), data/nets/kazakh/ in a full run.
net_out() { # <name>
    if [ "$MODE" = pilot ]; then echo "data/pilot/$STEP/$1"; else echo "data/nets/kazakh/$1"; fi
}

# The date the batch's result files carry, pinned on first use so a resume the
# next day still finds its files.
batch_date() {
    local f="$RUNS_DIR/BATCH_DATE"
    if [ ! -s "$f" ]; then mkdir -p "$RUNS_DIR"; date -u +%Y-%m-%d > "$f"; fi
    cat "$f"
}
