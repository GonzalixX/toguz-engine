# shellcheck shell=bash
# Step: build. Sourced by batch.sh (see lib.sh for the helpers).
STEP_DESC="cargo build --release of the batch's binaries; uv sync of python/az and python/plots"
STEP_ORDER=0
STEP_CLOCK=0
STEP_KIND="build"

step_preflight() {
    need_cmd cargo "Rust toolchain (rustup)"
    need_cmd uv "https://docs.astral.sh/uv/"
    need_dir "python/az project" python/az
    need_dir "python/plots project" python/plots
}

step_outputs() {
    echo "$(bin_dir)/tk-arena-cli"
    echo "$(bin_dir)/tk-selfplay"
}

# Pilot = full: the build is the whole step.
step_run() {
    if [ -n "${RUSTFLAGS:-}" ]; then
        warn "RUSTFLAGS is set ($RUSTFLAGS): it REPLACES .cargo/config.toml's rustflags and silently drops -C target-cpu=x86-64-v3 (AVX2, NNUE 1.55x). Unset it and rebuild unless that is what you want."
    fi
    phase_begin build build step 1
    run_cmd cargo build --release -p tk-arena-cli -p tk-selfplay --message-format=short
    run_cmd uv sync --project python/az
    run_cmd uv sync --project python/plots
    phase_end 1
    command -v nvidia-smi > /dev/null 2>&1 && run_cmd_soft nvidia-smi -L || log "nvidia-smi not found (no NVIDIA GPU visible)"
    run_cmd_soft uv run --project python/az python -c \
        "import torch; print('torch', torch.__version__, 'cuda available:', torch.cuda.is_available(), torch.cuda.get_device_name(0) if torch.cuda.is_available() else '-')"
    bin_path tk-arena-cli > /dev/null && bin_path tk-selfplay > /dev/null || { log "binaries missing after the build"; return 1; }
    log "binaries: $(bin_path tk-arena-cli) $(bin_path tk-selfplay)"
}

step_advice() {
    cat << 'EOT'
Next: `batch.sh screen-3.15-3.18 pilot`. If the line above says "cuda available: False",
fix the GPU stack first (python/az/USAGE.md "Installation": the CUDA index in
pyproject.toml must match what nvidia-smi reports); trainings refuse to run on
the CPU unless ALLOW_CPU=1.
EOT
}
