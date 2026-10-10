# Contributing

AI engine for Toguz Korgool / Togyzkumalak. Where to read first:

- `README.md`: what the project is, how to build, test and run.
- `CLAUDE.md`: the working workflow, the commands and the gotchas.
- `docs/architecture.md`: per-crate architecture.
- `docs/adr/index.md`: design decisions.
- `docs/roadmap.md`: pending work, in order (§10).
- `docs/history/project-brief.md`: the founding brief (historical).

## Build

You need the Rust toolchain pinned in `rust-toolchain.toml` (`rustup`
installs it the first time you build here) and, for the `python/` projects,
[`uv`](https://docs.astral.sh/uv/). The build and test commands are in the
"Commands" section of `CLAUDE.md`.

## Before every commit

Every commit must pass what CI runs: `cargo fmt`, `cargo clippy -D warnings`,
`cargo test --workspace`, `cargo bench --no-run`, `cargo doc -D warnings`
and `pytest` in every `python/` project that has tests. The exact steps are
in `.github/workflows/ci.yml`; the main commands are in `CLAUDE.md`
("Commands").

Tests marked `#[ignore]` (full-scale perft and invariants) are slow on
purpose. Run them on demand (`cargo test --workspace -- --ignored`); CI runs
them in its weekly scheduled job.

## Commit convention

Conventional commits, written in Spanish: `feat(core):`, `fix:`, `perf:`,
`test:`, `docs:`, `chore:`, with the affected crate in parentheses when it
applies (`feat(search):`, `fix(tablebase):`, ...). The body explains why, not
only what.

## Design decisions

A relevant design decision goes into a new ADR (`docs/adr/`, same format as
the existing ones). Closed ADRs are **never rewritten**: a decision that
changes is recorded as a dated addendum at the end of the same ADR. Do not
reopen a decision of an ADR without discussing it first.

## Language

Project documentation (`docs/`, `README.md`, this file) is in **English**
(ADR 0021 D1). Code and doc comments (`///`, `//!`) are in English too.
Commit messages are in Spanish. A document is never split across two
languages; the few files still in Spanish are listed in `docs/roadmap.md`
§8.1.

## Changes to playing strength

No change that can affect playing strength (search, evaluation, networks,
opening book, time management) is accepted without a measurement recorded in
`experiments/log/YYYY-MM-DD-*.md` and indexed from `experiments/ELO.md`.
How to measure (screening with SPRT, decision at fixed N, seeds, openings,
what enters the ladder) is ADR 0019 and its addenda, summarised in the
"Measuring" section of `CLAUDE.md`. An "obviously good" change without a
measurement does not go in: the project has more than one case of a
reasonable idea that measured worse than expected.
