# shellcheck shell=bash
# Step: build. Sourced by batch.sh (see lib.sh for the helpers).
STEP_DESC="cargo build --release of the batch's binaries; uv sync of python/plots"
STEP_ORDER=0
STEP_CLOCK=0
STEP_KIND="build"

step_preflight() {
    need_cmd cargo "Rust toolchain (rustup)"
    need_cmd uv "https://docs.astral.sh/uv/"
    need_dir "python/plots project" python/plots
}

step_outputs() {
    echo "$(bin_dir)/tk-arena-cli"
}

# Pilot = full: the build is the whole step.
step_run() {
    if [ -n "${RUSTFLAGS:-}" ]; then
        warn "RUSTFLAGS is set ($RUSTFLAGS): it REPLACES .cargo/config.toml's rustflags and silently drops -C target-cpu=x86-64-v3 (AVX2, NNUE 1.55x). Unset it and rebuild unless that is what you want."
    fi
    phase_begin build build step 1
    run_cmd cargo build --release -p tk-arena-cli --message-format=short
    run_cmd uv sync --project python/plots
    phase_end 1
    bin_path tk-arena-cli > /dev/null || { log "binaries missing after the build"; return 1; }
    log "binary: $(bin_path tk-arena-cli)"
}

step_advice() {
    cat << 'EOT'
Next: `batch.sh panel-1.11 pilot`.
EOT
}
