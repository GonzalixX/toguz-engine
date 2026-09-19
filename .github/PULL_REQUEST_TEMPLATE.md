## Qué cambia y por qué

## Checklist

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets --message-format=short -- -D warnings`
- [ ] `cargo test --workspace --quiet`
- [ ] `cargo bench --workspace --no-run`
- [ ] `pytest` en los proyectos de `python/` afectados
- [ ] Si este cambio toca búsqueda, evaluación, redes, libro de aperturas o
      gestión de tiempo: medición por SPRT adjunta o enlazada en
      `experiments/ELO.md` (ninguna mejora de fuerza entra sin esto)
- [ ] Si esto es una decisión de diseño relevante: ADR nuevo o addendum
      fechado a uno existente (`docs/adr/`)

## Referencias

ADR/plan de fase relevante, si aplica.
