# ADR 0001 — Rust (workspace de Cargo) para el motor, Python/PyTorch para entrenar

- **Estado:** Aceptado
- **Fecha:** 2026-09-13
- **Fase:** 0

## Contexto

`PROJECT_BRIEF.md` §1.1 ya fija los lenguajes. Este ADR deja constancia de la decisión y concreta la disposición del repositorio, que el brief dibuja en §3 pero que Cargo no admite tal cual: los directorios `tests/` y `benches/` de la raíz no son paquetes y Cargo no los compila.

## Opciones consideradas

1. **Todo en C++.** Máximo rendimiento, pero sin red de seguridad de memoria; el autojuego y el análisis retrógrado son código concurrente masivo donde un fallo de memoria cuesta semanas.
2. **Todo en Python (+NumPy/Numba).** Rápido de escribir, inviable para 20 M make/unmake por segundo.
3. **Rust para el núcleo y todo lo que corra en caliente; Python solo para entrenar redes.** Es la opción del brief.

## Decisión

- Workspace de Cargo, edición 2021, `rust-toolchain.toml` fijado a `stable` (la versión concreta se anota al instalar la cadena de herramientas).
- Miembros del workspace: `crates/*`, `bins/*`, y dos paquetes auxiliares:
  - `tests/` es el paquete `tk-tests` (`autotests = false`, cada fichero declarado con `[[test]] path = "..."`), para que los tests de integración vivan donde el brief los pide sin duplicar directorios.
  - `benches/` es el paquete `tk-benches` con `criterion` (`harness = false`).
- En la Fase 0 solo existen `crates/tk-core` y `bins/tk-tools` (perft, conversión de notación). El resto de crates se crea en la fase que los necesite; no se dejan crates vacíos.
- `tk-core` no tiene dependencias en tiempo de ejecución. Las dependencias de desarrollo (`rand`, `criterion`) son aceptables. `rayon` se usa en `tk-tools` para el perft profundo, nunca en `tk-core`.
- Idiomas: documentación, ADR y mensajes al usuario en español; identificadores, comentarios de código y mensajes de commit en inglés (convención de la comunidad Rust, facilita publicar el código).
- Commits convencionales (`feat:`, `fix:`, `perf:`, `test:`, `docs:`, `chore:`), uno por unidad lógica.
- CI en GitHub Actions: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`. `pytest` se añade cuando exista `python/`.

## Consecuencias

- Hay que instalar `rustup` en la máquina de desarrollo (a fecha de este ADR no está instalado).
- El paquete Python (`tk-py`, `maturin`) no forma parte de la Fase 0; se aborda cuando haya algo que exponer (Fase 1 o 2).
- La estructura difiere ligeramente del dibujo del brief (`tests/` y `benches/` son paquetes). Se documenta en `README.md`.

## Addendum (2026-09-19) — `rust-toolchain.toml` deja de flotar en `stable`

La §Decisión fijaba `rust-toolchain.toml` a `stable`. Se cambia a una
versión concreta, `1.98.1`: la CI compila con `cargo clippy -- -D warnings`,
y un canal flotante rompe la build en cuanto sale una versión nueva de Rust
con warnings nuevos, sin que el proyecto haya cambiado una sola línea. El
bump de versión pasa a ser deliberado, en su propio commit, no un efecto
colateral de una release de upstream.
