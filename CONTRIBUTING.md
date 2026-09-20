# Contribuir

Motor de IA para Toguz Korgool / Togyzkumalak. La visión del proyecto, las
decisiones cerradas y el plan por fases están en `docs/history/project-brief.md`; la
arquitectura por crate, en `docs/architecture.md`; las decisiones de diseño,
en `docs/adr/` (empieza por `docs/adr/index.md`).

## Compilar

Requiere el toolchain de Rust fijado en `rust-toolchain.toml` (`rustup` lo
instala solo la primera vez que se compila en este repositorio) y, para los
proyectos de `python/`, [`uv`](https://docs.astral.sh/uv/).

```
cargo build --release -p tk-tools -p tk-arena-cli -p tk-engine -p tk-tbgen -p tk-selfplay -p tk-play
```

## Antes de cada commit

Todo commit debe pasar los cinco comandos siguientes (son los que ejecuta la
CI):

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --message-format=short -- -D warnings
cargo test --workspace --quiet
cargo bench --workspace --no-run
(cd python/az && uv run pytest -q) && (cd python/nnue && uv run pytest -q) && (cd python/tuning && uv run pytest -q) && (cd python/alphazero-bridge && uv run pytest -q -m "not local_tkn")
```

Los tests marcados `#[ignore]` (perft e invariantes a escala completa) no son
parte de este cribado: son lentos a propósito y se ejecutan bajo demanda
(`cargo test --workspace -- --ignored`) o en la ejecución semanal de la CI.

## Convención de commits

Commits convencionales en español: `feat(core):`, `fix:`, `perf:`, `test:`,
`docs:`, `chore:`, con el nombre del crate afectado entre paréntesis cuando
aplica (`feat(search):`, `fix(tablebase):`, …). El cuerpo del mensaje explica
el porqué, no solo el qué.

## Decisiones de diseño

Una decisión de diseño relevante entra en un ADR nuevo (`docs/adr/`, sigue el
formato de los existentes). Los ADR ya cerrados **no se reescriben**: una
decisión que cambia se documenta como un addendum fechado al final del mismo
ADR, nunca borrando lo anterior. No reabras una decisión del brief (§1) ni de
un ADR existente sin discutirlo primero.

## Documentación y código

Documentación de proyecto (`docs/`, `README.md`, mensajes de commit) en
español; código y comentarios de documentación (`///`, `//!`) en inglés,
incluso dentro de este mismo repositorio bilingüe.

## Cambios de fuerza de juego

Ninguna mejora que afecte a la fuerza de juego (búsqueda, evaluación, redes,
libro de aperturas, gestión de tiempo) se acepta sin una medición por SPRT
registrada en `experiments/ELO.md`. Una mejora "obviamente buena" sin medir
no entra: el historial del proyecto tiene más de un caso de una idea
razonable que midió peor de lo esperado.
