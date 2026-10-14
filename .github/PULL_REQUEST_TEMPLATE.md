## What changes and why

## Checklist

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets --message-format=short -- -D warnings`
- [ ] `cargo test --workspace --quiet`
- [ ] `cargo bench --workspace --no-run`
- [ ] `pytest` in the affected `python/` projects
- [ ] If this change touches search, evaluation, networks, the opening book or
      time management: an SPRT measurement attached or linked in
      `experiments/ELO.md` (no strength improvement lands without it)
- [ ] If this is a relevant design decision: a new ADR or a dated addendum to
      an existing one (`docs/adr/`)

## References

Relevant ADR/phase plan, if any.
