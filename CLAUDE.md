Actualiza este archivo y la documentación del repositorio según avance el proyecto.

# Qué es esto

Motor de IA para Toguz Korgool / Togyzkumalak (mancala, 2x9 + 2 kazanes, 162 piedras). Visión, decisiones cerradas y plan por fases: `PROJECT_BRIEF.md`. Decisiones de diseño: `docs/adr/`. Dudas de reglas: `docs/rules-open-questions.md`. Fase 0 completada (`docs/plans/fase-0.md`); **fase actual: Fase 1** (arena y agentes de base, plan en `docs/plans/fase-1.md`, ADR 0009–0010).

Al empezar una sesión, lee `docs/adr/README.md` y el plan de la fase en curso antes de tocar código.

# Estado

**Fase 0 completada**: `tk-core` tiene los cuatro reglamentos, posición,
movimientos, siembra/captura/tuzdik, atsyrau, fin de partida, Zobrist,
perft, TK-FEN y TKN. Los siete criterios de aceptación del brief §5 están
cumplidos y medidos (`README.md`, `benches/RESULTS.md`,
`docs/plans/fase-0.md` §Cierre). **Siguiente: Fase 1** (arena y agentes de
base — `random`, `greedy-capture`, `greedy-eval`; brief §5).

- `crates/tk-core`: núcleo de reglas. `#![forbid(unsafe_code)]`, sin dependencias pesadas, cero IA.
- `bins/tk-tools`: CLI (`clap`): perft, tkfen, tkn check.
- `tests/`: paquete `tk-tests` (integración). `benches/`: paquete `tk-benches` (criterion).

# Comandos

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --quiet
cargo test --workspace -- --ignored               # tests lentos: perft 9-11, fuzzing a escala completa
cargo test -p tk-core nombre_del_test             # un test unitario de tk-core
cargo test -p tk-tests --test perft               # un fichero de integración entero
cargo test -p tk-tests --release --test perft -- --ignored nombre_del_test  # un ignorado concreto
cargo bench --workspace                           # --no-run para solo compilar
cargo build --release -p tk-tools
./target/release/tk-tools perft --depth 11 --stats --ruleset kazakh
./target/release/tk-tools tkfen "<TK-FEN>" [--ruleset R]
./target/release/tk-tools tkn check fichero.tkn
```

CI ejecuta fmt, clippy `-D warnings`, test y bench `--no-run`. Todo commit debe pasar los cuatro.

# Arquitectura de `tk-core`

Un módulo por fichero en `crates/tk-core/src/`, sin dependencias entre ellos
más allá de lo necesario (ADR 0002–0008):

- `ruleset`: `Ruleset` (campos + constructores `kazakh/kyrgyz/kozdatu/bestemshi/by_name`), `total_stones`, `win_threshold`.
- `position`: `Position` (33 bytes, ADR 0003), `Color`, `Outcome`, `Termination`, `Undo`, accesores y `Display`.
- `moves`: `Move` de 1 byte con bit `DECLINE_TUZDIK` (ADR 0006), `MoveList` sin heap.
- `zobrist`: tablas `const` generadas en compilación (ADR 0004), `compute_key`, `board_key`.
- `rules`: `legal_moves`, `make_move`/`unmake_move`, `is_terminal` — el camino caliente, cero asignación.
- `perft`: `perft`/`perft_stats` monohilo con histogramas (ADR 0007); el paralelismo con `rayon` vive en `tk-tools`.
- `notation`: notación de jugada, TK-FEN (`to_tkfen`/`from_tkfen`), `NotationError` (ADR 0008, `docs/notation.md`).
- `game`: `Game` (posición + historial + claves), TKN (`to_tkn`/`from_tkn`), cabeceras.

Contratos clave: todo toma `&Ruleset` (`Position` no sabe su propio
reglamento — pasar siempre el mismo); `Undo` es una instantánea completa de
`Position`, no un delta; `Move` es un byte, origen relativo a quien mueve;
`is_terminal` comprueba, en este orden fijo, umbral → atsyrau → tablero
vacío → `max_plies` (ADR 0005).

Verdad de corrección: perft e histogramas exactos del brief §5 (ADR 0007).
Un perft rojo bloquea el avance a la fase siguiente.

# Reglas de trabajo (brief §8)

- Fase por fase: no se empieza la búsqueda antes de que el núcleo pase todos los perft.
- Un ADR por decisión relevante en `docs/adr/`; los existentes no se reescriben, se añaden addenda fechados.
- Benchmarks con `criterion` antes de optimizar cualquier camino caliente. Prohibido optimizar sin medir.
- Nada de `unsafe` salvo un punto caliente concreto, medido y justificado.
- Preguntar antes de cambiar un contrato público de `tk-core`, añadir una dependencia pesada, o tocar algo de terceros.
- Una duda de reglas genuina va a `docs/rules-open-questions.md`, nunca se resuelve por cuenta propia.
- Commits convencionales (`feat:`, `fix:`, `perf:`, `test:`, `docs:`, `chore:`), sin coautoría de Claude.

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
