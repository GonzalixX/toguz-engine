Actualiza este archivo y la documentación del repositorio según avance el proyecto.

# Qué es esto

Motor de IA para Toguz Korgool / Togyzkumalak (mancala, 2x9 + 2 kazanes, 162 piedras). Visión, decisiones cerradas y plan por fases: `PROJECT_BRIEF.md`. Decisiones de diseño: `docs/adr/`. Dudas de reglas: `docs/rules-open-questions.md`. Fase actual: **Fase 0** (`docs/plans/fase-0.md`).

Al empezar una sesión, lee `docs/adr/README.md` y el plan de la fase en curso antes de tocar código.

# Estado

Fase 0, pasos 1–5 hechos: `tk-core` tiene reglamentos, posición, movimientos, siembra/captura/tuzdik, fin de partida, Zobrist y perft; los perft 1–11 cuadran con Shambayev. Pendiente: fuzzing e invariantes (paso 6), notación TK-FEN/TKN completa (7), rendimiento (8), documentación (9).

- `crates/tk-core`: núcleo de reglas. `#![forbid(unsafe_code)]`, sin dependencias pesadas, cero IA.
- `bins/tk-tools`: CLI (`clap`): perft y utilidades.
- `tests/`: paquete `tk-tests` (integración). `benches/`: paquete `tk-benches` (criterion).

# Comandos

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --quiet
cargo test --workspace -- --ignored          # tests lentos (perft ≥ 9, fuzzing grande)
cargo test -p tk-core nombre_del_test        # un test unitario
cargo test -p tk-tests --test perft          # un fichero de integración
cargo bench --workspace                      # --no-run para solo compilar
cargo run --release -p tk-tools -- perft <args>
```

CI ejecuta fmt, clippy `-D warnings`, test y bench `--no-run`. Todo commit debe pasar los cuatro.

# Arquitectura

- `tk-core`: `Ruleset` (kazakh, kyrgyz, kozdatu, bestemshi), `Position`, `make_move`/`unmake_move` con clave Zobrist incremental, perft, notación. Detalle en brief §1.2 y §4 y ADR 0002–0008.
- Fases siguientes: `tk-search`, `tk-eval`, `tk-tb`, arena, protocolo TKP, PyO3. No crear crates vacíos "para después".
- Verdad de corrección: perft e histogramas exactos del brief §5 (ADR 0007). Un perft rojo bloquea el avance.

# Subagentes

Están en `.claude/agents/`; el modelo de sesión es el **coordinador**: diseña, decide, escribe las especificaciones, revisa y hace los commits. Los subagentes ejecutan.

- Invoca por `subagent_type` con el nombre del agente. El prompt lleva solo la tarea (objetivo, ficheros, ADR, criterio de éxito, qué no tocar); nunca el rol ni la ruta a su `.md`.
- Ediciones pequeñas (un fichero, pocas líneas): hazlas tú. Tareas de varios ficheros con especificación cerrada: `implementer` / `test-writer`, en paralelo si no comparten ficheros, y `reviewer` después.
- Toda salida larga de `cargo` (test, clippy, perft, bench) va por `verifier`.
- Perft o invariante en rojo sin causa clara: `bug-hunter`. Cierre de paso: `docs-writer`.
- Nada de sonnet/haiku llega a commit sin pasar por el coordinador o `reviewer`.

# Ahorro de tokens

- `cargo` siempre con `--quiet` / `--message-format=short` y filtrado con `grep`; nunca leer un log entero para sacar una línea.
- Grep antes de leer; leer rangos, no ficheros enteros. No releer lo que ya está en contexto.
- Nunca parafrasear un error de compilador o de test: el texto literal es el dato de trabajo. Comprimir el comando es seguro; comprimir el error, no.

# Preferencias

- Commits convencionales en español (`feat(core):`, `test:`, `docs:`, `perf:`, `chore:`). Nunca poner a Claude como autor ni coautor.
- Documentación de proyecto en español; código y doc comments en inglés.
- No reabrir decisiones del brief §1 ni de los ADR sin discutirlo con Gonza.
