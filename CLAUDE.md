Actualiza este archivo y la documentación del repositorio según avance el proyecto.

# Qué es esto

Motor de IA para Toguz Korgool / Togyzkumalak (mancala, 2x9 + 2 kazanes, 162 piedras). Visión, decisiones cerradas y plan por fases: `PROJECT_BRIEF.md`. Decisiones de diseño: `docs/adr/`. Arquitectura por crate: `docs/architecture.md`. Dudas de reglas: `docs/rules-open-questions.md`. Planes de fase: `docs/plans/fase-N.md`.

Fases 0, 1 y 2 completadas. Fase 2 (motor clásico de búsqueda: `tk-search`, `tk-eval` por rasgos, protocolo TKP, `tk-engine`) cerrada con los cinco criterios del brief §5 medidos — el criterio 5 (ancla externa) con una desviación aprobada: Fairy-Stockfish no implementa `togyzkumalak`, se sustituyó por el motor AlphaZero de terceros vía el puente TKP `python/alphazero-bridge/`, **superado en los tres controles de tiempo** (`ab` gana con margen aplastante a `movetime=100/500`, 200/200 pares; `movetime=1000` con resultado parcial suficiente, 112/200 pares, tendencia inequívoca, detenido por decisión, no por fallo; modo `Rules=native` pendiente) — detalle en `docs/plans/fase-2.md` §Cierre y §Desviaciones, cifras en `experiments/ELO.md`.

**Fase 3 cerrada (2026-09-16)**, tablas de finales por análisis retrógrado (`crates/tk-tablebase`, `bins/tk-tbgen`, ADR 0014), plan y cierre en `docs/plans/fase-3.md` §Cierre. Los tres criterios de aceptación del brief §5 Fase 3 están cumplidos: (1) Bestemshi resuelto y contrastado con búsqueda exhaustiva independiente para `s = 0..20` de sus 51 capas (dos métodos de verificación: cross-check contra `tk-tools solve` y consistencia inter-capa contra `tk-core`, 9.406/9.406 muestras), (2) sonda de tabla de finales integrada en `tk-search` con **+263,4 Elo [+226,8, +305,8]** por SPRT (`experiments/ELO.md` §"Fase 3 — Paso 4"), (3) formato de fichero documentado con checksum CRC-32 (`docs/tablebase-format.md`). El `TuzdikKey` no trivial para Kozdatu está diseñado, implementado y medido (`tablebase-stats --ruleset kozdatu`: `s = 0..9` cabe, `s = 10` en adelante no, en el presupuesto por defecto) pero su generación real y la del juego completo quedan como trabajo futuro explícito no emprendido (esfuerzo/ganancia bajo frente a la Fase 4, decisión del coordinador confirmada por Gonza).

**Fase 4 cerrada (2026-09-16)**, NNUE (`crates/tk-nnue`, `python/nnue`, agente `ab-nnue`, ADR 0015), plan y cierre en `docs/plans/fase-4.md` §Cierre. El único criterio de aceptación del brief §5 Fase 4 está cumplido: `ab-nnue` gana a `ab-classic` por SPRT con `elo1 = 20` (**+194,3 Elo [+160,9, +231,4]**, `--tc nodes=5000`, veredicto H1, `experiments/ELO.md` §"Fase 4 — Paso 7"). Resumen de las siete decisiones/hallazgos que importan para tocar este código después: (1) dataset y codificación de entrada en `tk-nnue` (D1/D2 de ADR 0015, `docs/nnue-encoding.md`); (2) abstracción de evaluador en `Searcher` como `nnue: Option<tk_nnue::quant::QuantizedNetwork>` (mismo patrón que `tablebase: Option<Probe>`, no el enum `Evaluator` nombrado que el ADR proponía originalmente — addendum "Paso 5"); (3) cuantización `QSCALE = 256` con acumulador `i32` y activaciones en pila (sin esto, la inferencia era ~437× más lenta por nodo que la evaluación clásica; corregido a ~145× sin `unsafe`, addendum "Paso 6"); (4) sin actualización incremental (techo analítico 3,1×, no compensa); (5) `ab`/`ab-classic`/`ab-nnue` son tres alias puros en `tk-agents`, `nnue=<ruta>` opcional en los tres, `Agent::name()` refleja si hay red cargada de verdad; (6) **`--w-result` de `python/nnue/train_nnue.py` importa mucho**: con `1.0` (peso igual que `eval_score`) las dos primeras redes entrenadas perdían contra `ab-classic`; `0.2` (el valor por defecto ahora) fue lo que pasó el SPRT — addendum "Paso 7"; (7) `ab-nnue` **no es el agente por defecto** de ningún binario, sigue siendo opt-in explícito por `nnue=`/`NnueFile`, igual que la sonda de tablas de finales; (8) `python/nnue` entrena **siempre en GPU** (`--device auto`/`cuda` paran con error claro si no hay CUDA, en vez de caer a CPU en silencio como pasó en las tres rondas de esta fase — ~9× más lento; `--device cpu` sigue existiendo como salida explícita), pero la inferencia en Rust dentro de `tk-search` **no** usa GPU y es una decisión, no un olvido: alfa-beta evalúa una posición a la vez sin nada que agrupar en lotes, así que el despacho a GPU saldría más lento que los ~24 µs de CPU ya conseguidos (addendum "GPU siempre para entrenar" de ADR 0015) — la inferencia por lotes contra GPU sigue siendo el plan correcto, pero para la Fase 5 (autojuego/MCTS, `tk-net`/`ort`, ADR 0016), no para esta.

**Fase actual: Fase 5** (agentes neuronales por autojuego, MCTS/UCT + Gumbel AlphaZero, brief §5 Fase 5). Paso 0 hecho: plan en `docs/plans/fase-5.md`, decisiones de diseño en ADR 0016 (árbol de búsqueda genérico en `tk-search::mcts`, `ort` aislado en el crate nuevo `tk-net`, entrada reutilizando `tk_nnue::encoding`, Gumbel top-*k* + *sequential halving* solo en la raíz). El entrenamiento de la red de política/valor/margen usa el mismo stack que `python/nnue` (Fase 4, ADR 0015): PyTorch resuelto contra un índice CUDA explícito de `uv` (`python/nnue/pyproject.toml`); a diferencia de ADR 0015, si esta fase no encuentra CUDA disponible el entrenamiento avisa de forma bien visible y sigue en CPU en vez de parar con error — matiz explícito de Gonza solo para esta fase (lo que ADR 0015 no tolera es el silencio, no el *fallback*). El Paso 6 (proyecto de entrenamiento en `python/`, dataset real de `bins/tk-selfplay`, exportación a ONNX) lo construye esta misma línea de trabajo, no una sesión paralela. Pasos 1-5 (búsqueda MCTS/PUCT/Gumbel, `tk-net`, `tk-selfplay`) no necesitan una red entrenada de verdad y avanzan primero.

Al empezar una sesión, lee `docs/adr/README.md`, `docs/architecture.md` y el plan de la fase en curso antes de tocar código.

# Crates

- `crates/tk-core`: reglas, posición, movimientos, Zobrist, perft, notación, contrato `Agent`. `#![forbid(unsafe_code)]`, sin dependencias pesadas, cero IA.
- `crates/tk-eval`: evaluación por rasgos lineales, pesos `i16` desde YAML plano (`experiments/configs/eval-*.yaml`), `features()`/`FEATURE_NAMES` exportables para el ajuste automático.
- `crates/tk-search`: PVS fail-soft, profundización iterativa, TT en cubos de 4, ordenación (TT move + historial), extensión de dominio (opción, desactivada por defecto), MTD(f) como alternativa (ADR 0011); sonda de tabla de finales opcional por ruta (`tk_tablebase::Probe`, ADR 0014 Paso 4, `Searcher::load_tablebase`); módulo `mcts` (Fase 5 Paso 1, ADR 0016 D1-D2): motor MCTS/PUCT genérico en arena (`Vec`, sin `Rc`/`RefCell`/`unsafe`), `trait LeafEvaluator`, `UniformRollout` (rollout aleatorio), `enum Selection::{Uct, Puct}` (`Puct` implementada, todavía sin llamador real), presupuesto *anytime* (`Budget::nodes`/`Budget::time` sustituyen a `simulations` por defecto, no solo lo recortan).
- `crates/tk-agents`: agentes y fábrica por nombre (`random`, `greedy-capture`, `greedy-eval`, `ab`/`ab-classic`, `mcts`/`uct`); `ab`/`ab-classic` aceptan `tb=<ruta>` para cargar tablas de finales (ADR 0014 Paso 4); `mcts`/`uct` (Fase 5 Paso 1, ADR 0016) es la línea base MCTS/UCT sin red (`Selection::Uct` + `UniformRollout`, parámetros `simulations`/`c`), `Agent::name()` siempre `"uct"` igual que `ab`/`ab-classic`/`ab-nnue` son alias de un mismo agente.
- `crates/tk-arena`: árbitro, torneos, estadística, informes. `crates/tk-protocol`: protocolo TKP (mensajes, servidor, `ProcessAgent`; ADR 0013).
- `crates/tk-tablebase` (Fase 3): índice canónico, formato de fichero por capas, motor de punto fijo (`fixpoint.rs`) y `solve_layer` (conexión con el juego), ambos verificados; sonda de solo lectura para `tk-search` (`probe.rs`, Paso 4). Generación real solo Bestemshi (sin `TuzdikKey`). `TuzdikKey` no trivial (Kozdatu/juego completo) ya diseñado e implementado para *medir* (`valid_tuzdik_keys`, `layer_len_for_ruleset`); generarlo de verdad es trabajo futuro (ADR 0014 D2, addendum 2026-09-15).
- `crates/tk-nnue` (Fase 4, Pasos 1-2): codificación de entrada NNUE (`encoding::encode`, 237 valores, canonicalizada a la perspectiva de quien mueve, `docs/nnue-encoding.md`) y formato binario propio del dataset etiquetado (`dataset`, checksum CRC-32, ADR 0015 D1). Depende solo de `tk-core`, sin ciclos. Cuantización/inferencia (Paso 4) aún no implementadas.
- `crates/tk-net` (Fase 5 Paso 2, ADR 0016 D3): inferencia ONNX (`ort`) de la futura red de política/valor/margen del agente Gumbel AlphaZero. `PolicyValueNet::{load, evaluate, evaluate_batch, try_evaluate_batch}`, entrada = `tk_nnue::encoding::encode` reutilizada (no duplicada); `load` valida forma/tipo/lote dinámico de `"input"`/`"policy"`/`"value"`/`"margin"`, `evaluate`/`evaluate_batch` son infalibles por contrato (panican con el error real en vez de degradar en silencio a ceros). Único crate del workspace que enlaza `ort`; depende solo de `tk-core` y `tk-nnue`, no de `tk-search` ni `tk-agents`. Sin red entrenada todavía (Paso 6), tests contra una red mínima de pesos aleatorios.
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
