#!/usr/bin/env bash
# The every-control panel (roadmap 1.11): a round robin among N nets at a
# fixed list of node budgets, on the balanced opening suite, fixed N, no
# --sprt. Every match is load-immune (fixed nodes, roadmap ADR 0019
# addenda), so it can share the machine with anything that is not itself
# under a clock or a bench. After every match has run, it fits a joint Elo
# rating over the whole panel with joint_rating.py and writes the table.
#
# Usage:
#   experiments/panel.sh <net1.safetensors> <net2.safetensors> [more nets...]
#
# Run from the repository root; it uses ./target/release/tk-arena-cli unless BIN
# says otherwise (see the env vars below; RESULTS_DIR and LOG_DIR redirect its output).
#
# Env vars:
#   BUDGETS    node budgets, space-separated (default: "1000 8000 64000 512000")
#   PAIRS      pairs per budget, a parallel list to BUDGETS
#              (default: "600 300 150 50")
#   TB         tablebases directory, optional; when set every agent gets
#              ",tb=$TB" appended
#   THREADS    tk-arena-cli --threads (default: 16)
#   SEED_BASE  seed offset; each match gets a distinct seed
#              1048576*(SEED_BASE + k) (default: 5000)
#   OPENINGS   opening suite file (default: data/openings/kazakh-balanced-600.txt)
#   DATE       date stamp of the result files (default: today); pin it to
#              resume a panel across midnight
#   RESULTS_DIR, LOG_DIR   where the match JSONs and the rating table go
#              (defaults experiments/results, experiments/log)
#   BIN        tk-arena-cli binary (default ./target/release/tk-arena-cli)
#   SKIP_RATING=1   run the matches only, no joint rating at the end
#   LONG_FROM, NETS_LONG   optional pair: budgets >= LONG_FROM play only the
#              nets listed in NETS_LONG (space-separated paths, each one among
#              the nets given as arguments); smaller budgets play all of them.
#              Seeds do not change: K of a pairing is always its index in the
#              round robin over the FULL argument list (budget block of
#              n*(n-1)/2 values), so subset results keep the K they would have
#              had in the full panel and old result files stay valid.
#
# Resumable: a match whose result JSON already exists under
# experiments/results/ is skipped, so a killed or interrupted run can be
# restarted with the same command.
set -u

if [ "$#" -lt 2 ]; then
    echo "usage: $0 <net1.safetensors> <net2.safetensors> [more nets...]" >&2
    exit 2
fi
NETS=("$@")

BUDGETS=${BUDGETS:-"1000 8000 64000 512000"}
PAIRS=${PAIRS:-"600 300 150 50"}
TB=${TB:-}
THREADS=${THREADS:-16}
SEED_BASE=${SEED_BASE:-5000}
OPENINGS=${OPENINGS:-data/openings/kazakh-balanced-600.txt}

read -r -a BUDGET_ARR <<< "$BUDGETS"
read -r -a PAIRS_ARR <<< "$PAIRS"
if [ "${#BUDGET_ARR[@]}" -ne "${#PAIRS_ARR[@]}" ]; then
    echo "BUDGETS and PAIRS must have the same number of entries" >&2
    exit 2
fi

BIN=${BIN:-./target/release/tk-arena-cli}
if [ ! -x "$BIN" ] && [ ! -f "${BIN}.exe" ]; then
    echo "missing $BIN: cargo build --release -p tk-arena-cli" >&2
    exit 2
fi

DATE=${DATE:-$(date +%Y-%m-%d)}
RESULTS_DIR=${RESULTS_DIR:-experiments/results}
LOG_DIR=${LOG_DIR:-experiments/log}
SKIP_RATING=${SKIP_RATING:-0}
mkdir -p "$RESULTS_DIR" "$LOG_DIR"

agent_spec() {
    local net="$1"
    local spec="az:net=$net"
    if [ -n "$TB" ]; then
        spec="$spec,tb=$TB"
    fi
    printf '%s' "$spec"
}

net_name() {
    basename "${1%.safetensors}"
}

n=${#NETS[@]}
pair_count=$(( n * (n - 1) / 2 ))
LONG_FROM=${LONG_FROM:-}
NETS_LONG=${NETS_LONG:-}
read -r -a NETS_LONG_ARR <<< "$NETS_LONG"
if [ -n "$LONG_FROM" ] && [ "${#NETS_LONG_ARR[@]}" -lt 2 ]; then
    echo "LONG_FROM needs NETS_LONG with at least 2 nets" >&2
    exit 2
fi
for ln in "${NETS_LONG_ARR[@]}"; do
    found=0
    for x in "${NETS[@]}"; do [ "$x" = "$ln" ] && found=1; done
    if [ "$found" = 0 ]; then
        echo "NETS_LONG entry $ln is not among the panel nets" >&2
        exit 2
    fi
done

# in_budget <budget> <net>: succeeds when <net> plays at <budget>.
in_budget() {
    local x
    if [ -z "$LONG_FROM" ] || [ "$1" -lt "$LONG_FROM" ]; then return 0; fi
    for x in "${NETS_LONG_ARR[@]}"; do [ "$x" = "$2" ] && return 0; done
    return 1
}

# budget_pairings <budget>: number of pairings played at <budget>.
budget_pairings() {
    local m=0 x
    for x in "${NETS[@]}"; do in_budget "$1" "$x" && m=$((m + 1)); done
    echo $(( m * (m - 1) / 2 ))
}

# --- cost estimate -----------------------------------------------------
# games x plies ~ 110 x nodes x ~10us / threads, summed over every pair and
# budget of the panel (a pilot run of ~10 minutes should confirm this before
# trusting the estimate for a multi-hour panel, per the standing mandate).
total_games=0
total_estimate_s=0
for bi in "${!BUDGET_ARR[@]}"; do
    budget="${BUDGET_ARR[$bi]}"
    pairs="${PAIRS_ARR[$bi]}"
    games=$(( pairs * 2 * $(budget_pairings "$budget") ))
    total_games=$(( total_games + games ))
    est=$(awk -v g="$games" -v b="$budget" -v t="$THREADS" \
        'BEGIN { printf "%.1f", g * 110 * b * 10e-6 / t }')
    total_estimate_s=$(awk -v a="$total_estimate_s" -v e="$est" 'BEGIN { printf "%.1f", a + e }')
done
echo "panel: $n net(s), $pair_count pair(s) per budget (fewer at budgets >= ${LONG_FROM:-never}), budgets: ${BUDGET_ARR[*]}"
echo "estimated games: $total_games, estimated wall clock: ~$(awk -v s="$total_estimate_s" 'BEGIN { printf "%.1f", s / 60 }') minute(s) on $THREADS threads"

# --- round robin, one budget at a time ----------------------------------
PANEL_JSONS=()
for bi in "${!BUDGET_ARR[@]}"; do
    budget="${BUDGET_ARR[$bi]}"
    pairs="${PAIRS_ARR[$bi]}"
    seed_k=$(( bi * pair_count - 1 ))
    for ((i = 0; i < n; i++)); do
        for ((j = i + 1; j < n; j++)); do
            seed_k=$((seed_k + 1))
            a="${NETS[$i]}"; b="${NETS[$j]}"
            in_budget "$budget" "$a" && in_budget "$budget" "$b" || continue
            a_name=$(net_name "$a"); b_name=$(net_name "$b")
            out="$DATE-panel-$budget-$a_name-vs-$b_name"
            json="$RESULTS_DIR/$out.json"
            seed=$(( 1048576 * (SEED_BASE + seed_k) ))
            PANEL_JSONS+=("$json")
            if [ -f "$json" ]; then
                echo "skipping $json (already exists)"
                continue
            fi
            echo "=== budget=$budget $a_name vs $b_name ==="
            "$BIN" match \
                --agent "$(agent_spec "$a")" --agent "$(agent_spec "$b")" \
                --ruleset kazakh --pairs "$pairs" --seed "$seed" \
                --openings "$OPENINGS" --tc "nodes=$budget" --threads "$THREADS" \
                --event "panel-$budget" --results-dir "$RESULTS_DIR" --out "$out" || exit 1
        done
    done
done

# --- joint rating over the whole panel -----------------------------------
if [ "$SKIP_RATING" = 1 ]; then
    echo "SKIP_RATING=1: no joint rating"
    exit 0
fi
LOG_FILE="$LOG_DIR/$DATE-panel.md"
uv run --project python/plots python python/plots/joint_rating.py \
    "${PANEL_JSONS[@]}" > "$LOG_FILE" || exit 1
echo "joint rating written to $LOG_FILE"
