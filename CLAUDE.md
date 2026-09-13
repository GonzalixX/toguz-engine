Actualiza este archivo y la documentación del repositorio según avance el proyecto.

# Qué es esto

Motor de IA para Toguz Korgool / Togyzkumalak (mancala, 2x9 + 2 kazanes, 162 piedras). Visión, decisiones cerradas y plan por fases: `PROJECT_BRIEF.md`. Decisiones de diseño: `docs/adr/`. Arquitectura por crate: `docs/architecture.md`. Dudas de reglas: `docs/rules-open-questions.md`. Planes de fase: `docs/plans/fase-N.md`.

Fases 0 y 1 completadas (núcleo de reglas verificado por perft; arena y agentes de base medidos en `experiments/ELO.md`). **Fase actual: Fase 2**, motor clásico de búsqueda (`tk-search`, `tk-eval` real, protocolo TKP), plan en `docs/plans/fase-2.md`.

Al empezar una sesión, lee `docs/adr/README.md`, `docs/architecture.md` y el plan de la fase en curso antes de tocar código.

# Crates

- `crates/tk-core`: reglas, posición, movimientos, Zobrist, perft, notación, contrato `Agent`. `#![forbid(unsafe_code)]`, sin dependencias pesadas, cero IA.
- `crates/tk-eval`: evaluación estática. `crates/tk-agents`: agentes y fábrica por nombre. `crates/tk-arena`: árbitro, torneos, estadística, informes.
- `bins/tk-tools` (perft, tkfen, tkn check) y `bins/tk-arena-cli` (match, round-robin, gauntlet, `--sprt`).
- `tests/` (`tk-tests`, integración) y `benches/` (`tk-benches`, criterion; resultados en `benches/RESULTS.md`).

# Comandos

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --message-format=short -- -D warnings
cargo test --workspace --quiet
cargo test --workspace -- --ignored                        # lentos: perft 9-11, fuzzing completo
cargo test -p tk-core nombre_del_test                      # un test unitario
cargo test -p tk-tests --release --test perft -- --ignored nombre   # un ignorado concreto
cargo bench --workspace                                    # --no-run para solo compilar
cargo build --release -p tk-tools -p tk-arena-cli
./target/release/tk-tools perft --depth 11 --stats --ruleset kazakh
./target/release/tk-tools tkn check --quiet fichero.tkn
./target/release/tk-arena-cli match --agent A --agent B --pairs 2000 --seed 1 --out nombre [--sprt] [--tc movetime=…|nodes=…|depth=…] [--threads N]
```

CI ejecuta fmt, clippy `-D warnings`, test y bench `--no-run`. Todo commit debe pasar los cuatro.

# Invariantes que no se negocian

- Verdad de corrección del núcleo: perft e histogramas exactos del brief §5 (ADR 0007). Un perft rojo bloquea todo.
- `Position` no conoce su `Ruleset`: pasar siempre el mismo. `Undo` es instantánea completa. `is_terminal` comprueba umbral → atsyrau → tablero vacío → `max_plies`, en ese orden (ADR 0005).
- En la arena la unidad es el **par** (misma apertura, colores intercambiados); la ejecución con `T` hilos y con 1 hilo produce exactamente las mismas partidas.

# Reglas de trabajo (brief §8)

- Un ADR por decisión relevante; los existentes no se reescriben, se añaden addenda fechados.
- Medir con `criterion` antes de optimizar. Nada de `unsafe` salvo un punto caliente medido y justificado.
- Preguntar antes de cambiar un contrato público de `tk-core`, añadir una dependencia pesada, o tocar algo de terceros.
- Una duda de reglas genuina va a `docs/rules-open-questions.md`, nunca se resuelve por cuenta propia.
- Commits convencionales en español (`feat(core):`, `fix:`, `perf:`, `test:`, `docs:`, `chore:`). Nunca poner a Claude como autor ni coautor.
- Documentación de proyecto en español; código y doc comments en inglés. No reabrir decisiones del brief §1 ni de los ADR sin discutirlo con Gonza.

# Subagentes

Están en `.claude/agents/`; el modelo de sesión es el **coordinador**: diseña, decide, escribe las especificaciones, revisa y hace los commits. Los subagentes ejecutan.

- Invoca por `subagent_type` con el nombre del agente. El prompt lleva solo la tarea (objetivo, ficheros, ADR, criterio de éxito, qué no tocar); nunca el rol ni la ruta a su `.md`.
- Ediciones pequeñas (un fichero, pocas líneas): hazlas tú. Tareas de varios ficheros con especificación cerrada: `implementer` / `test-writer`, en paralelo si no comparten ficheros, y `reviewer` después.
- Toda salida larga de `cargo` va por `verifier`. Torneos, SPRT y registro en `experiments/ELO.md` van por `experiment-runner`.
- Fallo sin causa clara (perft, invariante, búsqueda que diverge del minimax de referencia): `bug-hunter`. Cierre de paso: `docs-writer`.
- Nada de sonnet/haiku llega a commit sin pasar por el coordinador o `reviewer`.

# Ahorro de tokens

- `cargo` siempre con `--quiet` / `--message-format=short` y filtrado con `grep`; nunca leer un log entero para sacar una línea.
- Buscar antes de leer (`rg -l` o `| head` si es por Bash); leer rangos, no ficheros enteros. No releer lo que ya está en contexto.
- El directorio de trabajo ya es la raíz del repo y persiste entre comandos: no antepongas `cd "C:/..." &&`; usa rutas relativas.
- Nunca parafrasear un error de compilador o de test: el texto literal es el dato de trabajo. Comprimir el comando es seguro; comprimir el error, no.
