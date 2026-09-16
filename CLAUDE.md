Actualiza este archivo y la documentación del repositorio según avance el proyecto.

# Qué es esto

Motor de IA para Toguz Korgool / Togyzkumalak (mancala, 2x9 + 2 kazanes, 162 piedras). Visión, decisiones cerradas y plan por fases: `PROJECT_BRIEF.md`. Decisiones de diseño: `docs/adr/`. Arquitectura por crate: `docs/architecture.md`. Dudas de reglas: `docs/rules-open-questions.md`. Planes de fase: `docs/plans/fase-N.md`.

Fases 0, 1 y 2 completadas. Fase 2 (motor clásico de búsqueda: `tk-search`, `tk-eval` por rasgos, protocolo TKP, `tk-engine`) cerrada con los cinco criterios del brief §5 medidos — el criterio 5 (ancla externa) con una desviación aprobada: Fairy-Stockfish no implementa `togyzkumalak`, se sustituyó por el motor AlphaZero de terceros vía el puente TKP `python/alphazero-bridge/`, **superado en los tres controles de tiempo** (`ab` gana con margen aplastante a `movetime=100/500`, 200/200 pares; `movetime=1000` con resultado parcial suficiente, 112/200 pares, tendencia inequívoca, detenido por decisión, no por fallo; modo `Rules=native` pendiente) — detalle en `docs/plans/fase-2.md` §Cierre y §Desviaciones, cifras en `experiments/ELO.md`.

**Fase 3 cerrada (2026-09-16)**, tablas de finales por análisis retrógrado (`crates/tk-tablebase`, `bins/tk-tbgen`, ADR 0014), plan y cierre en `docs/plans/fase-3.md` §Cierre. Los tres criterios de aceptación del brief §5 Fase 3 están cumplidos: (1) Bestemshi resuelto y contrastado con búsqueda exhaustiva independiente para `s = 0..20` de sus 51 capas (dos métodos de verificación: cross-check contra `tk-tools solve` y consistencia inter-capa contra `tk-core`, 9.406/9.406 muestras), (2) sonda de tabla de finales integrada en `tk-search` con **+263,4 Elo [+226,8, +305,8]** por SPRT (`experiments/ELO.md` §"Fase 3 — Paso 4"), (3) formato de fichero documentado con checksum CRC-32 (`docs/tablebase-format.md`). El `TuzdikKey` no trivial para Kozdatu está diseñado, implementado y medido (`tablebase-stats --ruleset kozdatu`: `s = 0..9` cabe, `s = 10` en adelante no, en el presupuesto por defecto) pero su generación real y la del juego completo quedan como trabajo futuro explícito no emprendido (esfuerzo/ganancia bajo frente a la Fase 4, decisión del coordinador confirmada por Gonza).

**Fase actual: Fase 4** (NNUE), plan en `docs/plans/fase-4.md`. Paso 0 (plan + ADR) cerrado: `docs/adr/0015-nnue.md` fija dataset y codificación de entrada (registros binarios de tamaño fijo en `experiments/datasets/`, codificación implementada una sola vez en `tk-nnue`), abstracción de evaluador en `tk-search` (enum cerrado `Evaluator::{Classic, Nnue}`, sin `dyn`), cuantización (`i16`/`i32`, escala única en potencia de dos, tolerancia empírica frente a PyTorch) y formato de pesos (crate `safetensors` oficial). Pasos 1-2 (pipeline de datos + codificación de entrada) hechos: `crates/tk-nnue` y el subcomando `tk-tools nnue-dataset` (autojuego con `ab-classic`, etiquetado a profundidad fija independiente, sustitución opcional por valor exacto de tabla de finales). **Paso 3 hecho**: `python/nnue/` (PyTorch, `uv`), MLP 512-32-32-1 con activación acotada (pensada para la cuantización del Paso 4), pérdida mixta sobre los tres objetivos, exportación a `safetensors`. Datasets generados (`experiments/datasets/{kazakh,bestemshi}/selfplay-v1.tkds`, gitignored) y primera ronda de entrenamiento hecha (`experiments/nets/{kazakh,bestemshi}/nnue-v1.{pt,safetensors}`, gitignored): Bestemshi converge con MAE ≈ 2,0 piedras contra el valor exacto de tabla de finales en validación (banco de pruebas de oro, criterio de salud cumplido); Kazakh entrena sin esa ancla (sin tablas de finales para el juego completo). **Paso 4 hecho**: `crates/tk-nnue::quant` (`QuantizedNetwork`, dependencia `safetensors` añadida solo a este crate, ADR 0015 D4), esquema `QSCALE = 256` (ADR 0015 D3 partía de `64`, subido tras medir con el test de correspondencia), test de correspondencia contra un fixture congelado de 300 casos reales (`crates/tk-nnue/tests/fixtures/`): MAE 0,175 piedras, error máximo 1,18 piedras, dentro de la tolerancia (≤1 MAE, ≤3 máximo). **Paso 5 hecho**: `Searcher::{load_nnue, nnue_loaded}` (`Option<QuantizedNetwork>`, mismo patrón que `tablebase: Option<Probe>`, ADR 0015 addendum "Paso 5", no el enum `Evaluator` nombrado que D2 proponía originalmente); `ab`/`ab-classic`/`ab-nnue` alias puros en `tk-agents` con `nnue=<ruta>` opcional; opción TKP `NnueFile` en `tk-engine`. Primera medición rápida (100 pares, `tk-arena-cli`, red de la primera ronda de entrenamiento): `ab-nnue` ronda el mismo nivel que `ab-classic` (elo −27,9 [−75,8, +19,1]), por debajo del criterio de aceptación (+20); en curso una segunda ronda de entrenamiento con más datos antes del SPRT oficial del Paso 7. **Paso 6 hecho**: sin incremental (techo analítico 3,1×, D5 ya lo desaconsejaba); el benchmark reveló un problema de rendimiento real de la implementación del Paso 4 (acumulador `i64` sin vectorizar, `Vec` por llamada), corregido sin `unsafe` ni cambiar la API pública — 3,0× de mejora, razón NNUE/clásico de 433× a 145× (`docs/adr/0015-nnue.md` addendum "Paso 6", `benches/RESULTS.md`). El Paso 7 usa profundidad/nodos fijos como control principal del SPRT, no tiempo fijo. En curso: Paso 7 (SPRT y cierre) — mediciones rápidas (100-400 pares) muestran que la red de la primera/segunda ronda de entrenamiento todavía no supera a `ab-classic`, iterando el entrenamiento antes del SPRT oficial.

Al empezar una sesión, lee `docs/adr/README.md`, `docs/architecture.md` y el plan de la fase en curso antes de tocar código.

# Crates

- `crates/tk-core`: reglas, posición, movimientos, Zobrist, perft, notación, contrato `Agent`. `#![forbid(unsafe_code)]`, sin dependencias pesadas, cero IA.
- `crates/tk-eval`: evaluación por rasgos lineales, pesos `i16` desde YAML plano (`experiments/configs/eval-*.yaml`), `features()`/`FEATURE_NAMES` exportables para el ajuste automático.
- `crates/tk-search`: PVS fail-soft, profundización iterativa, TT en cubos de 4, ordenación (TT move + historial), extensión de dominio (opción, desactivada por defecto), MTD(f) como alternativa (ADR 0011); sonda de tabla de finales opcional por ruta (`tk_tablebase::Probe`, ADR 0014 Paso 4, `Searcher::load_tablebase`).
- `crates/tk-agents`: agentes y fábrica por nombre (`random`, `greedy-capture`, `greedy-eval`, `ab`/`ab-classic`); `ab`/`ab-classic` aceptan `tb=<ruta>` para cargar tablas de finales (ADR 0014 Paso 4).
- `crates/tk-arena`: árbitro, torneos, estadística, informes. `crates/tk-protocol`: protocolo TKP (mensajes, servidor, `ProcessAgent`; ADR 0013).
- `crates/tk-tablebase` (Fase 3): índice canónico, formato de fichero por capas, motor de punto fijo (`fixpoint.rs`) y `solve_layer` (conexión con el juego), ambos verificados; sonda de solo lectura para `tk-search` (`probe.rs`, Paso 4). Generación real solo Bestemshi (sin `TuzdikKey`). `TuzdikKey` no trivial (Kozdatu/juego completo) ya diseñado e implementado para *medir* (`valid_tuzdik_keys`, `layer_len_for_ruleset`); generarlo de verdad es trabajo futuro (ADR 0014 D2, addendum 2026-09-15).
- `crates/tk-nnue` (Fase 4, Pasos 1-2): codificación de entrada NNUE (`encoding::encode`, 237 valores, canonicalizada a la perspectiva de quien mueve, `docs/nnue-encoding.md`) y formato binario propio del dataset etiquetado (`dataset`, checksum CRC-32, ADR 0015 D1). Depende solo de `tk-core`, sin ciclos. Cuantización/inferencia (Paso 4) aún no implementadas.
- `bins/tk-tools` (perft, tkfen, tkn check, `solve`, `dataset`, `tablebase-stats`, `nnue-dataset`), `bins/tk-arena-cli` (match, round-robin, gauntlet, `--sprt`), `bins/tk-engine` (motor TKP), `bins/tk-tbgen` (generación offline de tablas de finales).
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
