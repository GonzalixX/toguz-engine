Actualiza este archivo y la documentación del repositorio según avance el proyecto.

# Qué es esto

Motor de IA para Toguz Korgool / Togyzkumalak (mancala, 2x9 + 2 kazanes, 162 piedras). Visión, decisiones cerradas y plan por fases: `PROJECT_BRIEF.md`. Decisiones de diseño: `docs/adr/`. Arquitectura por crate: `docs/architecture.md`. Dudas de reglas: `docs/rules-open-questions.md`. Planes de fase: `docs/plans/fase-N.md`. Estado del arte externo y qué anclas de medición existen: `docs/contendientes-externos.md`.

El brief (`PROJECT_BRIEF.md` §5) define las fases 0-6; la Fase 7 se fijó sus propios criterios al no haber ninguna posterior definida ahí. Las ocho fases (0-7) están cerradas; no hay ninguna fase abierta. Criterios de aceptación y cifras de cada una, en `docs/plans/fase-N.md` §Cierre; la escalera completa de Elo está en `experiments/ELO.md`.

**Agente campeón actual:** `az` con la red `experiments/nets/kazakh/az-p7-gen6.onnx`, tablas de finales del juego real (`kazakh`, `s = 0..7`) y libro de aperturas `data/books/kazakh-az-gen7-book-fixed.tkb`. Gana a `ab-nnue` por **+131,6 Elo** [+112,4, +151,6] a `movetime=100`, N fijo (`experiments/ELO.md` §"Fase 7 — Bloque E").

**Protocolo de medición vigente (ADR 0019):** cribado barato con SPRT a `--tc nodes=1000` (`[0, 20]`, no decide fuerza publicable) y decisión a N fijo (600 pares, `--tc movetime=100`, sin `--sprt`) — solo la segunda entra en `experiments/ELO.md`. `--opening-plies 8` es la política del proyecto para el autojuego y la medición.

**Limitaciones y deuda conocidas:**

- Kozdatu y kyrgyz no tienen tablas de finales generadas: el `TuzdikKey` de Kozdatu está implementado y `s = 0..9` cabe en el presupuesto por defecto, pero no se ha generado ninguna capa.
- El motor TKP mide **+62,0 Elo** [+33,3, +91,6] a favor frente al mismo agente en proceso, misma red, mismo control — anomalía sin explicar (`docs/plans/fase-6.md` §Cierre, `docs/plans/fase-7.md` §Cierre).
- La cabeza de valor de `az` aprende el resultado de la partida, no el margen normalizado: `AzAgent::score` no se lee en piedras. El `.tkds` v2 guarda `root_value` (el valor de la búsqueda) para poder separar esto más adelante.
- Lectura de capas inferiores de tabla de finales desde disco: diseñada, no implementada (ADR 0014, addendum).

Al empezar una sesión, lee `docs/adr/index.md`, `docs/architecture.md` y `docs/plans/fase-7.md` (el plan más reciente) antes de tocar código.

# Crates

- `crates/tk-core`: reglas, posición, movimientos, Zobrist, perft, notación, contrato `Agent`, `checksum` (CRC-32) y `rng` (`splitmix64`) compartidos por el resto del workspace. `#![forbid(unsafe_code)]`, sin dependencias pesadas, cero IA.
- `crates/tk-eval`: evaluación por rasgos lineales, pesos `i16` desde YAML plano (`experiments/configs/eval-*.yaml`), `features()`/`FEATURE_NAMES` exportables para el ajuste automático.
- `crates/tk-search`: PVS fail-soft, profundización iterativa, TT en cubos de 4, ordenación (TT move + historial), extensión de dominio (opción, desactivada por defecto), MTD(f) como alternativa (ADR 0011); sonda de tabla de finales opcional por ruta (`tk_tablebase::Probe`, ADR 0014, `Searcher::load_tablebase`); módulo `mcts` (ADR 0016 D1-D2): motor MCTS/PUCT genérico en arena (`Vec`, sin `Rc`/`RefCell`/`unsafe`), `trait LeafEvaluator`, `UniformRollout` (rollout aleatorio), `enum Selection::{Uct, Puct}` (las dos con llamador real: `Uct` en el agente `uct`, `Puct` en nodos no raíz de `search_gumbel`), Gumbel top-*k* + *sequential halving* en la raíz (`search_gumbel`, `GumbelOptions`, ADR 0016 D7), presupuesto *anytime* (`Budget::nodes`/`Budget::time` sustituyen a `simulations` por defecto, no solo lo recortan; con solo reloj, `search_gumbel` reparte en rondas de presupuesto doblado, ADR 0016 addendum).
- `crates/tk-agents`: agentes y fábrica por nombre (`random`, `greedy-capture`, `greedy-eval`, `ab`/`ab-classic`/`ab-nnue`, `mcts`/`uct`, `az`/`gumbel-az`); `ab`/`ab-classic` aceptan `tb=<ruta>` para cargar tablas de finales (ADR 0014); `mcts`/`uct` (ADR 0016 D1-D2) es la línea base MCTS/UCT sin red (`Selection::Uct` + `UniformRollout`, parámetros `simulations`/`c`); `az`/`gumbel-az` (ADR 0016 D3+D7-D8) es el agente Gumbel AlphaZero: red de política/valor/margen (`tk_net::PolicyValueNet`) + `NetworkEvaluator` (adaptador `LeafEvaluator` que enmascara/renormaliza `policy_logits` sobre jugadas legales) + `search_gumbel`, `net=<ruta.onnx>` **obligatorio** (falla en construcción si no carga, mismo criterio que `tb=`/`nnue=`), rechaza `m < 2` y `simulations = 0` en construcción. `Agent::name()` siempre `"uct"`/`"az"` igual que `ab`/`ab-classic`/`ab-nnue` son alias de un mismo agente. Ni `mcts`/`uct` ni `az`/`gumbel-az` son el agente por defecto de ningún binario.
- `crates/tk-arena`: árbitro, torneos, estadística, informes. `crates/tk-protocol`: protocolo TKP (mensajes, servidor, `ProcessAgent`; ADR 0013).
- `crates/tk-tablebase` (tuzdik incluido): índice canónico, formato de fichero por capas (tres versiones conviviendo: plano de Bestemshi, con tuzdik ambos turnos, con tuzdik y simetría de turno — `docs/tablebase-format.md`), motor de punto fijo (`fixpoint.rs`) y `solve_layer` (conexión con el juego), ambos verificados; sonda de solo lectura para `tk-search` y `az` (`probe.rs`). Generación real: Bestemshi `s = 0..20` de 51 capas y `kazakh` (juego real) `s = 0..7` (simetría de turno, ADR 0014 addendum, 5,75 GiB en disco, verificado por biyección exhaustiva + fuerza bruta en reglamento de juguete + equivalencia contra los datos ya existentes). `MAX_K = 17` (`canonical_index.rs`), suficiente para que `tablebase-stats` mida el juego completo. Lectura de capas inferiores desde disco: decidida, no implementada (ADR 0014, addendum). `tablebase-stats` subestima el pico de RAM para formatos con simetría (modelo no la contempla).
- `crates/tk-nnue`: codificación de entrada NNUE (`encoding::encode`, 237 valores, canonicalizada a la perspectiva de quien mueve, `docs/nnue-encoding.md`), formato binario propio del dataset etiquetado (`dataset`, checksum CRC-32, ADR 0015 D1) y cuantización/inferencia (`quant::QuantizedNetwork`, `QSCALE = 256`, acumulador `i32`, activaciones en pila, ~145× más lenta que la evaluación clásica, sin `unsafe`). Depende solo de `tk-core`, sin ciclos.
- `crates/tk-net` (ADR 0016 D3): inferencia ONNX (`ort`) de la red de política/valor/margen del agente Gumbel AlphaZero. `PolicyValueNet::{load, evaluate, evaluate_batch, try_evaluate_batch}`, entrada = `tk_nnue::encoding::encode` reutilizada (no duplicada); `load` valida forma/tipo/lote dinámico de `"input"`/`"policy"`/`"value"`/`"margin"`, `evaluate`/`evaluate_batch` son infalibles por contrato (panican con el error real en vez de degradar en silencio a ceros). Único crate del workspace que enlaza `ort`; depende solo de `tk-core` y `tk-nnue`, no de `tk-search` ni `tk-agents`. Los tests del crate usan una red mínima de pesos aleatorios (`crates/tk-net/tests/fixtures/dummy.onnx`); las redes reales entrenadas viven en `experiments/nets/kazakh/` (`python/az`, campaña en `experiments/az-training.md`).
- `crates/tk-book` (ADR 0018): libro de aperturas, fichero binario propio indexado por clave Zobrist (`format`, checksum CRC-32, mismo patrón que `tk-tablebase`/`tk-nnue`), `Book::{load,save,moves}`, `choice::{shares,probabilities,DEFAULT_TEMPERATURE_STONES}` (la aritmética de pesos a probabilidades, para que el agente que juega y la UI que explica lean el mismo número). Depende solo de `tk-core`. `ab`/`ab-classic`/`ab-nnue` y `az`/`gumbel-az` aceptan `book=<ruta>` opcional (`tk_agents::book::pick`).
- `bins/tk-tools` (perft, tkfen, tkn check, `solve`, `dataset`, `tablebase-stats`, `nnue-dataset`, `book build`/`book stat`, ADR 0018), `bins/tk-arena-cli` (match, round-robin, gauntlet, `--sprt`), `bins/tk-engine` (motor TKP; opción `NetFile` para jugar con la red Gumbel AlphaZero, `BookFile`/`BookSeed`/`BookTemperature` para el libro, ADR 0017/0018), `bins/tk-tbgen` (generación offline de tablas de finales, con tuzdik), `bins/tk-selfplay` (ADR 0016 D5): autojuego paralelo con `search_gumbel`, evaluación de hojas por red (`--net <ruta.onnx>`) o por *rollout* aleatorio sin red (`--rollout`, arranque en frío), dataset propio en `experiments/datasets/<ruleset>/*.tkds` (cabecera + registros de tamaño fijo, checksum CRC-32, formato v2: `game_id`, `root_value`, `flags` con el bit 0 reservado a *playout cap randomization*; el lector de Rust solo entiende v2, el de Python entiende v1 y v2), determinista con `T` hilos igual que la arena (`std::thread::scope`, no `rayon`). `bins/tk-play`: interfaz de experimentación para Gonza — `play` (partida completa contra un motor TKP, con reloj), `analyse` (recorre un `.tkn` propio marcando jugadas a revisar), `serve` (tablero jugable en el navegador). Habla TKP con `tk-engine` vía `tk_protocol::ProcessAgent`, sin lógica de juego propia. La búsqueda corre en un hilo de trabajo y no bloquea el servidor (`start_thinking`/`poll`/`cancel`), se puede **reanudar una partida guardada** (el modo de sesión vive en un `<nombre>.session.json` aparte, nunca dentro del `.tkn`, que es solo la partida), el control de tiempo por defecto es **sin límite para el humano**, se enseña la **política de la raíz** de la red frente a lo que la búsqueda prefirió, y hay un botón de **pensar más** que reanuda la búsqueda anterior sobre el mismo árbol (`GumbelSession`) en vez de empezar de cero — cayendo a una búsqueda nueva, y diciéndolo, cuando no hay nada en caché para esa posición.
- `python/alphazero-bridge/` (puente TKP hacia el motor AlphaZero de terceros, ancla externa de medición) y `python/tuning/` (Texel/SPSA para `tk-eval`); `python/nnue/` (entrenamiento de la red NNUE); `python/az/` (ADR 0016): entrenamiento de la red de política/valor/margen sobre el dataset de `tk-selfplay`, ventana de repetición de varios `.tkds` consecutivos, exportación a ONNX (`train_az.py`, `export.py`, `dataset.py`, `model.py`); `python/plots/` (matplotlib, genera las figuras de `docs/img/` a partir de los datos de `experiments/`, nunca a mano); todos con `uv`.
- **Modelos versionados** (para que un clon pueda jugar y reproducir la curva sin entrenar): `experiments/nets/kazakh/az-gen4..15.onnx` y `az-p7-gen1..8.onnx` con sus `.train.json`, `nnue-v3.safetensors` y `data/books/kazakh-az-gen7-book-fixed.tkb`. La campeona actual es **`az-p7-gen6.onnx`**; las redes rechazadas por la puerta de aceptación se versionan también a propósito, porque un resultado negativo de la campaña es tan parte del historial como uno positivo. El resto de `experiments/nets/`, los datasets y las tablas de finales siguen fuera de git: mira las excepciones del `.gitignore` antes de añadir un artefacto nuevo.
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
cargo build --release -p tk-tools -p tk-arena-cli -p tk-engine -p tk-tbgen -p tk-selfplay -p tk-play
./target/release/tk-tools perft --depth 11 --stats --ruleset kazakh
./target/release/tk-tools tkn check --quiet fichero.tkn
./target/release/tk-tools solve --ruleset bestemshi --hash 1024 --time-limit-secs 3600 --json out.json
./target/release/tk-tools tablebase-stats --ruleset kazakh
./target/release/tk-tbgen --ruleset kazakh --from-layer 0 --to-layer 7    # genera de una vez; no se puede reanudar sobre capas ya en disco en formato simétrico
./target/release/tk-arena-cli match --agent A --agent B --pairs 2000 --seed 1 --out nombre [--sprt] [--tc movetime=…|nodes=…|depth=…|clock=<base>[+<inc>]] [--threads N]
./target/release/tk-arena-cli gauntlet --agent challenger --agent rivalA --agent rivalB --pairs 300 --seed 1 --tc movetime=100 --sprt --elo0 0 --elo1 20 --out nombre
printf 'tkp\nnewgame\nposition startpos\ngo depth 6\nquit\n' | ./target/release/tk-engine
./target/release/tk-selfplay --rollout --ruleset kazakh --games 18000 --threads 12 --seed 1 --simulations 32 --stats --out experiments/datasets/kazakh/selfplay-az-v1.tkds   # arranque en frío, sin red
./target/release/tk-selfplay --net experiments/nets/kazakh/az-vN.onnx --ruleset kazakh --games 18000 --threads 12 --seed 1 --simulations 64 --stats --out experiments/datasets/kazakh/selfplay-az-vN+1.tkds   # generación guiada por la red anterior
(cd python/az && uv run python train_az.py --dataset ../../experiments/datasets/kazakh/selfplay-az-vN.tkds --out ../../experiments/nets/kazakh/az-vN)   # entrena (GPU) y exporta a ONNX en un solo paso; los valores por defecto ya son la configuración recomendada (`--w-result 1.0 --w-margin 0.01 --epochs 16`), no los pases a mano; para más fuerza usa `--epochs 48 --lr-schedule cosine --patience 48` (mejor que las 16 épocas por defecto)
./target/release/tk-tools book build --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" --ruleset kazakh --tc movetime=800 --depth 6 --moves-per-position 3 --out data/books/kazakh-az-gen7-book.tkb
./target/release/tk-play play --engine ./target/release/tk-engine --opt "NetFile=experiments/nets/kazakh/az-gen7.onnx" --opt "BookFile=data/books/kazakh-az-gen7-book-fixed.tkb" --tc movetime=2000 --out partida.tkn   # usa el libro ya versionado del repo, no el que construye el comando anterior
./target/release/tk-play serve --engine ./target/release/tk-engine   # tablero jugable en el navegador, 127.0.0.1 solamente
(cd python/az && uv run python diagnose.py --dataset ../../experiments/datasets/kazakh/<fichero>.tkds)   # entropia/soporte/one-hot del objetivo de politica: segundos de CPU antes de gastar GPU
experiments/az-campaign.sh 1 6 experiments/nets/kazakh/az-p7-gen6.onnx --epochs 48 --lr-schedule cosine --patience 48   # campaña con puerta de aceptación; GAMES/WINDOW/THREADS por variable de entorno
```

CI ejecuta fmt, clippy `-D warnings`, test, bench `--no-run` y además `pytest` en los cuatro proyectos de `python/` (`tk-az-train`, `tk-nnue-train`, `tk-tuning`, `tk-alphazero-bridge`, `.github/workflows/ci.yml`). Todo commit debe pasar los cinco.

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
