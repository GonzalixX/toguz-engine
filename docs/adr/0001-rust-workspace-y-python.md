# ADR 0001 — Rust (Cargo workspace) for the engine, Python/PyTorch for training

- **Status:** Accepted
- **Date:** 2026-09-13
- **Phase:** 0

## Current status (2026-09-20)

Repository layout, workspace members, and the CI command list stand as
written. `rust-toolchain.toml` no longer floats on `stable`: the
2026-09-19 addendum pins it to `1.98.1`.

Not an addendum to this ADR, but relevant to a reader: the original
"documentation, ADRs ... in Spanish" line is superseded project-wide by
ADR 0021 D1 (2026-09-19) — new documents are English, existing ones
migrate one at a time, tracked in `docs/roadmap.md` §8.1. Code,
identifiers, and commit-message conventions from this ADR are
unaffected.

## Context

`docs/history/project-brief.md` §1.1 already fixes the languages. This ADR records
the decision and spells out the repository layout, which the brief
sketches in §3 but which Cargo does not support as-is: the root
`tests/` and `benches/` directories are not packages and Cargo does not
compile them.

## Options considered

1. **Everything in C++.** Maximum performance, but no memory-safety
   net; self-play and retrograde analysis are massively concurrent code
   where a memory bug costs weeks.
2. **Everything in Python (+NumPy/Numba).** Fast to write, unviable for
   20 M make/unmake per second.
3. **Rust for the core and everything that runs hot; Python only for
   training networks.** This is the brief's option.

## Decision

- Cargo workspace, 2021 edition, `rust-toolchain.toml` pinned to
  `stable` (the concrete version is noted when the toolchain is
  installed).
- Workspace members: `crates/*`, `bins/*`, and two auxiliary packages:
  - `tests/` is the `tk-tests` package (`autotests = false`, each file
    declared with `[[test]] path = "..."`), so integration tests live
    where the brief asks without duplicating directories.
  - `benches/` is the `tk-benches` package with `criterion`
    (`harness = false`).
- In Phase 0 only `crates/tk-core` and `bins/tk-tools` exist (perft,
  notation conversion). The remaining crates are created in the phase
  that needs them; no empty crates are left lying around.
- `tk-core` has no runtime dependencies. Development dependencies
  (`rand`, `criterion`) are acceptable. `rayon` is used in `tk-tools`
  for deep perft, never in `tk-core`.
- Languages: documentation, ADRs, and user-facing messages in Spanish;
  identifiers, code comments, and commit messages in English (Rust
  community convention, makes it easier to publish the code).
- Conventional commits (`feat:`, `fix:`, `perf:`, `test:`, `docs:`,
  `chore:`), one per logical unit.
- CI on GitHub Actions: `cargo fmt --check`, `cargo clippy --all-targets
  -- -D warnings`, `cargo test --workspace`. `pytest` is added once
  `python/` exists.

## Consequences

- `rustup` has to be installed on the development machine (as of this
  ADR it is not installed).
- The Python package (`tk-py`, `maturin`) is not part of Phase 0; it is
  tackled once there is something to expose (Phase 1 or 2).
- The structure differs slightly from the brief's sketch (`tests/` and
  `benches/` are packages). This is documented in `README.md`.

## Addendum (2026-09-19) — `rust-toolchain.toml` stops floating on `stable`

The §Decision section pinned `rust-toolchain.toml` to `stable`. It is
changed to a concrete version, `1.98.1`: CI compiles with `cargo
clippy -- -D warnings`, and a floating channel breaks the build as soon
as a new Rust version ships with new warnings, without the project
having changed a single line. The version bump becomes deliberate, in
its own commit, not a side effect of an upstream release.
