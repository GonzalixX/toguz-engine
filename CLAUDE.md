Actualiza este archivo y la documentación del repositorio según avance el proyecto.

# Qué es esto

Motor de IA para Toguz Korgool / Togyzkumalak (mancala, 2x9 + 2 kazanes, 162 piedras). Visión, decisiones cerradas y plan por fases: `PROJECT_BRIEF.md`. Decisiones de diseño: `docs/adr/`. Arquitectura por crate: `docs/architecture.md`. Dudas de reglas: `docs/rules-open-questions.md`. Planes de fase: `docs/plans/fase-N.md`.

Fases 0, 1 y 2 completadas. Fase 2 (motor clásico de búsqueda: `tk-search`, `tk-eval` por rasgos, protocolo TKP, `tk-engine`) cerrada con los cinco criterios del brief §5 medidos — el criterio 5 (ancla externa) con una desviación aprobada: Fairy-Stockfish no implementa `togyzkumalak`, se sustituyó por el motor AlphaZero de terceros vía el puente TKP `python/alphazero-bridge/`, **superado en los tres controles de tiempo** (`ab` gana con margen aplastante a `movetime=100/500`, 200/200 pares; `movetime=1000` con resultado parcial suficiente, 112/200 pares, tendencia inequívoca, detenido por decisión, no por fallo; modo `Rules=native` pendiente) — detalle en `docs/plans/fase-2.md` §Cierre y §Desviaciones, cifras en `experiments/ELO.md`.

**Fase actual: Fase 3**, tablas de finales por análisis retrógrado (`crates/tk-tablebase`, `bins/tk-tbgen`, ADR 0014), plan en `docs/plans/fase-3.md`. El motor de punto fijo por componentes fuertemente conexas (`tk-tablebase::fixpoint`) está verificado de forma independiente y se da por correcto. La conexión con el juego real (`solve_layer`) ya está corregida y verificada (commit `05bd91a`, 2026-09-15): sub-problemas independientes por `kazan_blanco` exacto dentro de cada capa, cortando a cero sin construir grafo en cuanto un kazan alcanza `win_threshold` (ver ADR 0014, addendum 2026-09-15, el último del documento). Verificado con un ruleset de juguete de umbral alcanzable y con dos métodos independientes: verificación cruzada contra `tk-tools solve` sobre Bestemshi real (`s = 0..6`, 0 discrepancias, pero solo 2 de las 35 muestras están realmente probadas por búsqueda — el resto son terminales triviales o quedan sin resolver, `solve` no escala más allá de `s ≈ 6-7`; detalle en `docs/plans/fase-3.md` §Paso 3) y consistencia inter-capa contra jugadas legales reales de `tk-core` (sin búsqueda, escala a cualquier `s`, necesaria pero no suficiente por sí sola — complementa, no sustituye, la verificación independiente del motor de punto fijo: 9.406/9.406 muestras correctas con muestreo pseudoaleatorio en `s ∈ {0,1,2,4,6,10,14,18,20}`, 0 discrepancias; detalle en `docs/plans/fase-3.md` §Paso 3). `tablebase-stats` ya cuenta la RAM real de generación (incluida la caché que `tk-tbgen` no libera); con el presupuesto por defecto, Bestemshi cabe hasta `s = 20` y no cabe desde `s = 21`. **`s = 0..20` de Bestemshi está completo y verificado** en `experiments/tablebases/bestemshi/{0..20}` (gitignored); `s = 21` en adelante no cabe en el presupuesto actual (11,35 GiB de pico) y queda como paso manual pendiente (comando de reanudación en `docs/plans/fase-3.md` §Paso 3), no como fallo. **Paso 4 (sonda en `tk-search`) cerrado (2026-09-15):** `tk_tablebase::Probe` (carga perezosa por `(s, kazan_blanco)`, caché en memoria) conectada a `Searcher::probe_tablebase`, opt-in por ruta igual que los pesos de `tk-eval` — `ab:tb=<ruta>` en el agente `ab`, opción TKP `TbPath` en `tk-engine`. Dos bugs reales encontrados en revisión y corregidos antes de medir (pánico/lectura errónea si el `Ruleset` cargado no coincide en `pits_per_side`; jugada ilegal si la propia raíz de la búsqueda cae en una capa cubierta) — detalle y tests de regresión en ADR 0014, addendum 2026-09-15 "sonda en `tk-search` implementada" (el último del documento). Criterio de aceptación del brief cumplido con margen amplio: SPRT a nodos fijos en Bestemshi, sonda vs control, **+263,4 Elo [+226,8, +305,8]** (`experiments/ELO.md` §"Fase 3 — Paso 4"); sigue siendo opt-in, no se activa por defecto. **Paso 5, sub-paso "medir" cerrado (2026-09-16):** el `TuzdikKey` no trivial que ADR 0014 D2 dejaba abierto ya está diseñado e implementado en `crates/tk-tablebase/src/canonical_index.rs` (`TuzdikKey`, `valid_tuzdik_keys`, `layer_len_for_ruleset`, `max_tuzdik_key_layer_len`; 43 claves válidas en Kozdatu real, verificado por cálculo cerrado y fuerza bruta) — detalle en ADR 0014, addendum 2026-09-15 "`TuzdikKey` no trivial" (el último del documento). Medido con `tablebase-stats --ruleset kozdatu`: de sus 99 capas, **`s = 0..9` caben** en el presupuesto por defecto (`s = 9`: 5,48 GiB RAM / 3,04 GiB disco) y **`s = 10` en adelante no caben** (12,22 GiB de pico), escalón limpio, sin generar ninguna capa real (D6). De paso se corrigió un bug ALTO en `bins/tk-tools/src/main.rs::peak_ram_bytes` que invertía el veredicto de capas con más de una clave de tuzdik válida (detalle en `docs/plans/fase-3.md` §Paso 5). Siguiente hito: generación real de Kozdatu `s = 0..9` (layout de fichero de tres niveles + generalización de `solve_layer`, condicionado a lo anterior) o, si se prefiere, Paso 6 (documentación y cierre de fase con el alcance actual).

Al empezar una sesión, lee `docs/adr/README.md`, `docs/architecture.md` y el plan de la fase en curso antes de tocar código.

# Crates

- `crates/tk-core`: reglas, posición, movimientos, Zobrist, perft, notación, contrato `Agent`. `#![forbid(unsafe_code)]`, sin dependencias pesadas, cero IA.
- `crates/tk-eval`: evaluación por rasgos lineales, pesos `i16` desde YAML plano (`experiments/configs/eval-*.yaml`), `features()`/`FEATURE_NAMES` exportables para el ajuste automático.
- `crates/tk-search`: PVS fail-soft, profundización iterativa, TT en cubos de 4, ordenación (TT move + historial), extensión de dominio (opción, desactivada por defecto), MTD(f) como alternativa (ADR 0011); sonda de tabla de finales opcional por ruta (`tk_tablebase::Probe`, ADR 0014 Paso 4, `Searcher::load_tablebase`).
- `crates/tk-agents`: agentes y fábrica por nombre (`random`, `greedy-capture`, `greedy-eval`, `ab`/`ab-classic`); `ab`/`ab-classic` aceptan `tb=<ruta>` para cargar tablas de finales (ADR 0014 Paso 4).
- `crates/tk-arena`: árbitro, torneos, estadística, informes. `crates/tk-protocol`: protocolo TKP (mensajes, servidor, `ProcessAgent`; ADR 0013).
- `crates/tk-tablebase` (Fase 3): índice canónico, formato de fichero por capas, motor de punto fijo (`fixpoint.rs`) y `solve_layer` (conexión con el juego), ambos verificados; sonda de solo lectura para `tk-search` (`probe.rs`, Paso 4). Generación real solo Bestemshi (sin `TuzdikKey`). `TuzdikKey` no trivial (Kozdatu/juego completo) ya diseñado e implementado para *medir* (`valid_tuzdik_keys`, `layer_len_for_ruleset`); generarlo de verdad es trabajo futuro (ADR 0014 D2, addendum 2026-09-15).
- `bins/tk-tools` (perft, tkfen, tkn check, `solve`, `dataset`, `tablebase-stats`), `bins/tk-arena-cli` (match, round-robin, gauntlet, `--sprt`), `bins/tk-engine` (motor TKP), `bins/tk-tbgen` (generación offline de tablas de finales).
- `python/alphazero-bridge/` (puente TKP hacia el motor AlphaZero de terceros, ancla externa del criterio 5) y `python/tuning/` (Texel/SPSA para `tk-eval`); ambos con `uv`.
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
cargo build --release -p tk-tools -p tk-arena-cli -p tk-engine -p tk-tbgen
./target/release/tk-tools perft --depth 11 --stats --ruleset kazakh
./target/release/tk-tools tkn check --quiet fichero.tkn
./target/release/tk-tools solve --ruleset bestemshi --hash 1024 --time-limit-secs 3600 --json out.json
./target/release/tk-tools tablebase-stats --ruleset bestemshi
./target/release/tk-tbgen --ruleset bestemshi --from-layer N --to-layer M   # genera/reanuda capas s=N..M (requiere s<N ya en disco)
./target/release/tk-arena-cli match --agent A --agent B --pairs 2000 --seed 1 --out nombre [--sprt] [--tc movetime=…|nodes=…|depth=…] [--threads N]
printf 'tkp\nnewgame\nposition startpos\ngo depth 6\nquit\n' | ./target/release/tk-engine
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
