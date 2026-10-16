#!/usr/bin/env bash
# Local check before merging: the steps of .github/workflows/ci.yml's `rust`
# and `python` jobs, run against the existing development environment
# instead of a fresh one. Cargo builds incrementally; Python runs in each
# project's existing `.venv` (`uv run --frozen`, which only syncs when the
# lockfile changed). The pre-merge hook (.claude/hooks/premerge-ci.sh) runs
# it; it can also be run by hand from anywhere inside a checkout.
#
# Usage:
#   ./ci-local.sh            # rust + python (what the pre-merge hook runs)
#   ./ci-local.sh rust       # only the rust steps
#   ./ci-local.sh python     # only the python steps
#   ./ci-local.sh bench      # cargo bench --no-run (release + LTO build, ~4 min
#                            # after main moves; left out of the hook, run it
#                            # when a change touches benches/ or the CI on GitHub)
#   ./ci-local.sh slow       # the slow tests (perft 9-11, full fuzzing)
set -u

cd "$(git rev-parse --show-toplevel)" || exit 2

JOBS=("$@")
[ ${#JOBS[@]} -eq 0 ] && JOBS=(rust python)

declare -a NAMES=()
declare -a RESULTS=()
declare -a TIMES=()
FAILED=0

step() {
    # step <name> <dir> <command...>
    local name="$1" dir="$2"
    shift 2
    echo
    echo "=== $name ==="
    local start=$SECONDS
    if (cd "$dir" && "$@"); then
        RESULTS+=("ok")
    else
        RESULTS+=("FAILED")
        FAILED=1
    fi
    NAMES+=("$name")
    TIMES+=($((SECONDS - start)))
}

rust_job() {
    step "cargo fmt" . cargo fmt --all -- --check
    step "cargo clippy" . cargo clippy --workspace --all-targets --locked --message-format=short -- -D warnings
    step "cargo test" . cargo test --workspace --locked --quiet
    step "cargo doc" . env RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --quiet
}

python_job() {
    # tk-nnue-train's dataset fixture test calls the tk-tools binary.
    step "cargo build tk-tools" . cargo build --locked --quiet -p tk-tools
    local project marker
    for spec in "tkformats|" "az|" "nnue|" "tuning|" "alphazero-bridge|not local_tkn" "plots|" "playstrategy-bot|not engine" "tkp-9qumalaqv2|" "playok-bot|" "qum-match|"; do
        project="${spec%%|*}"
        marker="${spec#*|}"
        if [ -n "$marker" ]; then
            step "pytest $project" "python/$project" uv run --frozen --quiet pytest -q -m "$marker"
        else
            step "pytest $project" "python/$project" uv run --frozen --quiet pytest -q
        fi
    done
}

bench_job() {
    step "cargo bench --no-run" . cargo bench --workspace --locked --no-run --quiet
}

slow_job() {
    step "perft (ignored)" . cargo test -p tk-tests --release --locked --test perft -- --ignored
    step "invariants (ignored)" . cargo test -p tk-tests --release --locked --test invariants -- --ignored
}

for job in "${JOBS[@]}"; do
    case "$job" in
        rust) rust_job ;;
        python) python_job ;;
        bench) bench_job ;;
        slow) slow_job ;;
        *) echo "unknown job '$job' (expected rust, python, bench or slow)" >&2; exit 2 ;;
    esac
done

echo
echo "=== summary ($(git rev-parse --short HEAD 2>/dev/null)) ==="
for i in "${!NAMES[@]}"; do
    printf '  %-8s %5ss  %s\n' "${RESULTS[$i]}" "${TIMES[$i]}" "${NAMES[$i]}"
done
if [ "$FAILED" -ne 0 ]; then
    echo "LOCAL CI: FAILED"
    exit 1
fi
echo "LOCAL CI: OK"
