Actualiza este archivo y la documentación del repositorio según avance el proyecto.

# Qué es esto

Motor de IA para Toguz Korgool / Togyzkumalak (mancala, 2x9 + 2 kazanes, 162 piedras). Visión, decisiones cerradas y plan por fases: `PROJECT_BRIEF.md`. Decisiones de diseño: `docs/adr/`. Arquitectura por crate: `docs/architecture.md`. Dudas de reglas: `docs/rules-open-questions.md`. Planes de fase: `docs/plans/fase-N.md`. Estado del arte externo y qué anclas de medición existen: `docs/contendientes-externos.md`.

Ocho fases, todas cerradas. Una fila por fase; detalle completo en el
§Cierre de cada plan, cifras en `experiments/ELO.md`.

| Fase | Qué construye | Cerrada | Criterios | Cierre |
| --- | --- | --- | --- | --- |
| 0 | Núcleo de reglas (`tk-core`): tablero, movimientos, Zobrist, TK-FEN/TKN, perft | 2026-09-13 | 7/7 cumplidos | `docs/plans/fase-0.md` §Cierre |
| 1 | Arena y agentes base (`tk-eval`, `tk-agents`, `tk-arena`, `tk-arena-cli`) | 2026-09-13 | 6/6 cumplidos | `docs/plans/fase-1.md` §Cierre |
| 2 | Motor clásico de búsqueda (`tk-search` PVS/MTD(f), `tk-eval`, protocolo TKP, `tk-engine`, agente `ab`) | 2026-09-14 | 5/5 cumplidos; ancla externa con desviación aprobada (Fairy-Stockfish no implementa el juego, sustituido por el motor AlphaZero de terceros vía `python/alphazero-bridge/`) | `docs/plans/fase-2.md` §Cierre y §Desviaciones |
| 3 | Tablas de finales por análisis retrógrado (`tk-tablebase`, `tk-tbgen`, ADR 0014) | 2026-09-16 | 3/3 cumplidos, con alcance documentado (Bestemshi `s = 0..20` de 51 capas; Kozdatu y kyrgyz sin generar) | `docs/plans/fase-3.md` §Cierre |
| 4 | NNUE (`tk-nnue`, `python/nnue`, agente `ab-nnue`, ADR 0015) | 2026-09-16 | 1/1 cumplido (`ab-nnue` +194,3 Elo sobre `ab-classic`) | `docs/plans/fase-4.md` §Cierre |
| 5 | Agentes por autojuego: MCTS/UCT y Gumbel AlphaZero (`tk-search::mcts`, `tk-net`, `bins/tk-selfplay`, `python/az`, agentes `uct`/`az`, ADR 0016) | 2026-09-17 | 1/1 cumplido (`az` +97,1 Elo sobre `ab-nnue` a igualdad de reloj) | `docs/plans/fase-5.md` §Cierre |
| 6 | Consolidación competitiva: libro de aperturas (`tk-book`), gestión de tiempo, tablas de finales del juego real, interfaz (`bins/tk-play`), ADR 0017/0018 | 2026-09-18 | 4/6 cumplidos con margen, 1 medido y no cumplido (gestor de tiempo adaptativo), 1 no cumplido (ancla externa manual) | `docs/plans/fase-6.md` §Cierre |
| 7 | Protocolo de medición en dos etapas y campaña de mejora dirigida de la red (ADR 0019) | 2026-09-18 | 8/8 propios cumplidos (C1-C8); campeona nueva `az-p7-gen6` | `docs/plans/fase-7.md` §Cierre |

El brief (`PROJECT_BRIEF.md` §5) solo define las fases 0-6; la Fase 7 se
fijó sus propios criterios al detectar que el SPRT de cribado se estaba
leyendo como si fuera la decisión final. Protocolo en una línea (ADR 0019
D3): etapa 1 de cribado barato con SPRT, etapa 2 de decisión a N fijo sin
`--sprt`, la única que entra en `experiments/ELO.md` desde la Fase 7 — así
que toda cifra de cabecera anterior a la Fase 7 salida de una corrida con
`--sprt` queda como estimación optimista por parada opcional, no
recalculada hacia atrás.

**Hallazgos que condicionan tocar el código después** (detalle completo en
el §Cierre o ADR citado en cada uno):

1. El ancla externa real de la Fase 2 es el motor AlphaZero de terceros, no
   Fairy-Stockfish (`docs/plans/fase-2.md` §Cierre).
2. El `TuzdikKey` de Kozdatu está diseñado y medido (`s = 0..9` cabe) pero
   sin generar; Kozdatu y kyrgyz siguen sin tablas (`docs/plans/fase-3.md`
   §Cierre).
3. La cuantización NNUE (`QSCALE = 256`, acumulador `i32`) corrigió una
   inferencia ~437× más lenta que la evaluación clásica a ~145×, sin
   `unsafe` (ADR 0015, addendum "Paso 6").
4. `--w-result` de `python/nnue/train_nnue.py` importa mucho: `1.0` perdía
   el SPRT, `0.2` (defecto) lo pasó (ADR 0015, addendum "Paso 7").
5. `python/nnue`/`python/az` entrenan siempre en GPU (paran con error si no
   hay CUDA); la inferencia en Rust dentro de `tk-search` es en CPU por
   decisión, no por olvido — alfa-beta no agrupa posiciones en lotes (ADR
   0015, addendum "GPU siempre para entrenar").
6. `az`, `ab-nnue`, `uct` y la sonda de tablas de finales **no son el
   agente/opción por defecto** de ningún binario: siempre opt-in explícito
   por `net=`/`nnue=`/`tb=` (`docs/plans/fase-5.md` §Cierre).
7. La cabeza de valor de `az` aprende el **resultado** de la partida, no el
   margen normalizado (desviación de ADR 0016 D2); el `Score` de `AzAgent`
   no se lee en piedras (ADR 0016, addendum "Pasos 6 y 7").
8. `--seed` de `bins/tk-selfplay` no generaba datos independientes hasta el
   arreglo (`mix(mix(seed) ^ i)`) al abrir la Fase 6; datasets de antes y
   después no son comparables a igual semilla.
9. El `Score` que reportaba `az` salía del valor estático previo a la
   búsqueda, no de `best_value`: envenenó la primera medición del libro
   (−272,4 Elo); corregido, remedido en +372,2 Elo (`docs/plans/fase-6.md`
   §Cierre, hallazgo 1).
10. El exceso de reloj de `uct`/`mcts` a controles largos no era la
    cadencia de `CHECK_EVERY`, sino la liberación del árbol en el montón
    dentro de la llamada cronometrada (ADR 0017, addendum "D6 medido").
11. `NetFile` pisaba en silencio a `TbPath`/`BookFile` en el motor TKP;
    corregido, descubierto montando la UI, no midiendo (ADR 0017,
    addendum).
12. **Anomalía sin explicar, sigue abierta**: el motor TKP mide +62,0 Elo
    [+33,3, +91,6] a favor frente al mismo agente en proceso, misma red,
    mismo control (`docs/plans/fase-6.md` §Cierre; sigue viva al cerrar la
    Fase 7, `docs/plans/fase-7.md` §Cierre).
13. La diversidad del autojuego (apertura aleatoria + temperatura + ventana
    de repetición), no el tamaño de la red ni las épocas, fue la palanca
    de la Fase 7: vuelco de ~115,6 Elo frente a un entrenamiento sin
    diversidad (`docs/plans/fase-7.md` §Cierre, hallazgo 1).
14. `.tkds` versión 2 (ADR 0016 D5, addendum): registro de 997 bytes con
    `game_id`, `root_value` (el valor de la **búsqueda**, pese al nombre) y
    `flags`. El lector de Rust solo entiende v2; el de Python, v1 y v2.
15. `bins/tk-play` ya no bloquea su servidor durante la búsqueda (hilo de
    trabajo, cancelación) y enseña la política de la raíz de la red frente
    a lo que la búsqueda prefirió (`docs/plans/fase-7.md` §Cierre,
    hallazgo 7).
16. La única diferencia de reglas entre `tk-core` y la variante
    `togyzkumalak` de PlayStrategy es el tope de 500 medias jugadas
    (`max_plies`), que PlayStrategy no tiene; y su Bot API manda los
    jugadores como `p1`/`p2` aunque el ejemplo de su propia especificación
    siga diciendo `white`/`black` (ADR 0020).

Al empezar una sesión, lee `docs/adr/README.md`, `docs/architecture.md` y el plan de la fase en curso antes de tocar código.

# Crates

- `crates/tk-core`: reglas, posición, movimientos, Zobrist, perft, notación, contrato `Agent`, `checksum` (CRC-32) y `rng` (`splitmix64`) compartidos por el resto del workspace. `#![forbid(unsafe_code)]`, sin dependencias pesadas, cero IA.
- `crates/tk-eval`: evaluación por rasgos lineales, pesos `i16` desde YAML plano (`experiments/configs/eval-*.yaml`), `features()`/`FEATURE_NAMES` exportables para el ajuste automático.
- `crates/tk-search`: PVS fail-soft, profundización iterativa, TT en cubos de 4, ordenación (TT move + historial), extensión de dominio (opción, desactivada por defecto), MTD(f) como alternativa (ADR 0011); sonda de tabla de finales opcional por ruta (`tk_tablebase::Probe`, ADR 0014 Paso 4, `Searcher::load_tablebase`); módulo `mcts` (Fase 5, ADR 0016 D1-D2): motor MCTS/PUCT genérico en arena (`Vec`, sin `Rc`/`RefCell`/`unsafe`), `trait LeafEvaluator`, `UniformRollout` (rollout aleatorio), `enum Selection::{Uct, Puct}` (las dos con llamador real: `Uct` en el agente `uct`, `Puct` en nodos no raíz de `search_gumbel`), Gumbel top-*k* + *sequential halving* en la raíz (`search_gumbel`, `GumbelOptions`, ADR 0016 D7), presupuesto *anytime* (`Budget::nodes`/`Budget::time` sustituyen a `simulations` por defecto, no solo lo recortan; con solo reloj, `search_gumbel` reparte en rondas de presupuesto doblado, addendum "Paso 4" de ADR 0016).
- `crates/tk-agents`: agentes y fábrica por nombre (`random`, `greedy-capture`, `greedy-eval`, `ab`/`ab-classic`/`ab-nnue`, `mcts`/`uct`, `az`/`gumbel-az`); `ab`/`ab-classic` aceptan `tb=<ruta>` para cargar tablas de finales (ADR 0014 Paso 4); `mcts`/`uct` (ADR 0016 D1-D2) es la línea base MCTS/UCT sin red (`Selection::Uct` + `UniformRollout`, parámetros `simulations`/`c`); `az`/`gumbel-az` (ADR 0016 D3+D7-D8) es el agente Gumbel AlphaZero: red de política/valor/margen (`tk_net::PolicyValueNet`) + `NetworkEvaluator` (adaptador `LeafEvaluator` que enmascara/renormaliza `policy_logits` sobre jugadas legales) + `search_gumbel`, `net=<ruta.onnx>` **obligatorio** (falla en construcción si no carga, mismo criterio que `tb=`/`nnue=`), rechaza `m < 2` y `simulations = 0` en construcción. `Agent::name()` siempre `"uct"`/`"az"` igual que `ab`/`ab-classic`/`ab-nnue` son alias de un mismo agente. Ni `mcts`/`uct` ni `az`/`gumbel-az` son el agente por defecto de ningún binario.
- `crates/tk-arena`: árbitro, torneos, estadística, informes. `crates/tk-protocol`: protocolo TKP (mensajes, servidor, `ProcessAgent`; ADR 0013).
- `crates/tk-tablebase` (Fase 3, ampliado a tuzdik en Fase 6): índice canónico, formato de fichero por capas (tres versiones conviviendo: plano de Bestemshi, con tuzdik ambos turnos, con tuzdik y simetría de turno — `docs/tablebase-format.md`), motor de punto fijo (`fixpoint.rs`) y `solve_layer` (conexión con el juego), ambos verificados; sonda de solo lectura para `tk-search` y `az` (`probe.rs`, Fase 3 Paso 4 + Fase 6 Paso 3e). Generación real: Bestemshi `s = 0..20` de 51 capas y `kazakh` (juego real) `s = 0..7` (simetría de turno, ADR 0014 addendum 2026-09-17, 5,75 GiB en disco, verificado por biyección exhaustiva + fuerza bruta en reglamento de juguete + equivalencia contra los datos ya existentes). `MAX_K` subió de 15 a 17 (`canonical_index.rs`) para que `tablebase-stats` pudiera medir el juego completo. Lectura de capas inferiores desde disco: decidida, no implementada (ADR 0014, addendum "cierre de la Fase 6"). `tablebase-stats` subestima el pico de RAM para formatos con simetría (modelo no la contempla).
- `crates/tk-nnue` (Fase 4): codificación de entrada NNUE (`encoding::encode`, 237 valores, canonicalizada a la perspectiva de quien mueve, `docs/nnue-encoding.md`), formato binario propio del dataset etiquetado (`dataset`, checksum CRC-32, ADR 0015 D1) y cuantización/inferencia (`quant::QuantizedNetwork`, `QSCALE = 256`, acumulador `i32`). Depende solo de `tk-core`, sin ciclos.
- `crates/tk-net` (Fase 5, ADR 0016 D3): inferencia ONNX (`ort`) de la red de política/valor/margen del agente Gumbel AlphaZero. `PolicyValueNet::{load, evaluate, evaluate_batch, try_evaluate_batch}`, entrada = `tk_nnue::encoding::encode` reutilizada (no duplicada); `load` valida forma/tipo/lote dinámico de `"input"`/`"policy"`/`"value"`/`"margin"`, `evaluate`/`evaluate_batch` son infalibles por contrato (panican con el error real en vez de degradar en silencio a ceros). Único crate del workspace que enlaza `ort`; depende solo de `tk-core` y `tk-nnue`, no de `tk-search` ni `tk-agents`. Ya hay redes reales entrenadas (`python/az`, campaña en `experiments/az-training.md`); los tests del crate siguen usando una red mínima de pesos aleatorios (`crates/tk-net/tests/fixtures/dummy.onnx`), eso no ha cambiado.
- `crates/tk-book` (Fase 6, ADR 0018): libro de aperturas, fichero binario propio indexado por clave Zobrist (`format`, checksum CRC-32, mismo patrón que `tk-tablebase`/`tk-nnue`), `Book::{load,save,moves}`, `choice::{shares,probabilities,DEFAULT_TEMPERATURE_STONES}` (la aritmética de pesos a probabilidades, para que el agente que juega y la UI que explica lean el mismo número). Depende solo de `tk-core`. `ab`/`ab-classic`/`ab-nnue` y `az`/`gumbel-az` aceptan `book=<ruta>` opcional (`tk_agents::book::pick`).
- `bins/tk-tools` (perft, tkfen, tkn check, `solve`, `dataset`, `tablebase-stats`, `nnue-dataset`, `book build`/`book stat` — Fase 6, ADR 0018), `bins/tk-arena-cli` (match, round-robin, gauntlet, `--sprt`), `bins/tk-engine` (motor TKP; opción `NetFile` desde Fase 6 para jugar con la red Gumbel AlphaZero, `BookFile`/`BookSeed`/`BookTemperature` para el libro, ADR 0017/0018), `bins/tk-tbgen` (generación offline de tablas de finales, con tuzdik desde Fase 6), `bins/tk-selfplay` (Fase 5, ADR 0016 D5): autojuego paralelo con `search_gumbel`, evaluación de hojas por red (`--net <ruta.onnx>`) o por *rollout* aleatorio sin red (`--rollout`, arranque en frío), dataset propio en `experiments/datasets/<ruleset>/*.tkds` (cabecera + registros de tamaño fijo, checksum CRC-32), determinista con `T` hilos igual que la arena (`std::thread::scope`, no `rayon`). `bins/tk-play` (Fase 6 Paso 6, ampliado en la Fase 7): interfaz de experimentación para Gonza — `play` (partida completa contra un motor TKP, con reloj), `analyse` (recorre un `.tkn` propio marcando jugadas a revisar), `serve` (tablero jugable en el navegador). Habla TKP con `tk-engine` vía `tk_protocol::ProcessAgent`, sin lógica de juego propia. Desde la Fase 7: la búsqueda corre en un hilo de trabajo y no bloquea el servidor (`start_thinking`/`poll`/`cancel`), se puede **reanudar una partida guardada** (el modo de sesión vive en un `<nombre>.session.json` aparte, nunca dentro del `.tkn`, que es solo la partida), el control de tiempo por defecto es **sin límite para el humano**, se enseña la **política de la raíz** de la red frente a lo que la búsqueda prefirió, y hay un botón de **pensar más** que reanuda la búsqueda anterior sobre el mismo árbol (`GumbelSession`) en vez de empezar de cero — cayendo a una búsqueda nueva, y diciéndolo, cuando no hay nada en caché para esa posición.
- `python/alphazero-bridge/` (puente TKP hacia el motor AlphaZero de terceros, ancla externa del criterio 5) y `python/tuning/` (Texel/SPSA para `tk-eval`); `python/nnue/` (entrenamiento de la red NNUE de Fase 4); `python/az/` (Fase 5, ADR 0016): entrenamiento de la red de política/valor/margen sobre el dataset de `tk-selfplay`, ventana de repetición de varios `.tkds` consecutivos, exportación a ONNX (`train_az.py`, `export.py`, `dataset.py`, `model.py`); `python/plots/` (matplotlib, genera las figuras de `docs/img/` a partir de los datos de `experiments/`, nunca a mano); `python/playstrategy-bot/` (post-Fase 7, ADR 0020): bot de PlayStrategy que juega con `tk-engine` sobre la Bot API, cuenta `Priapo`, retos salientes opt-in (`--matchmaking`/`--challenge`) y casuales por defecto; todos con `uv`.
- **Modelos versionados** (desde 2026-09-18, para que un clon pueda jugar y reproducir la curva sin entrenar): `experiments/nets/kazakh/az-gen4..15.onnx` y `az-p7-gen1..8.onnx` con sus `.train.json`, `nnue-v3.safetensors` y `data/books/kazakh-az-gen7-book-fixed.tkb`. La campeona actual es **`az-p7-gen6.onnx`**; las redes rechazadas por la puerta del Bloque D se versionan también a propósito, porque la generación 8 retrocedió 50 Elo y esa fila es tan parte del resultado como las que pasaron. El resto de `experiments/nets/`, los datasets y las tablas de finales siguen fuera de git: mira las excepciones del `.gitignore` antes de añadir un artefacto nuevo.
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
(cd python/az && uv run python train_az.py --dataset ../../experiments/datasets/kazakh/selfplay-az-vN.tkds --out ../../experiments/nets/kazakh/az-vN)   # entrena (GPU) y exporta a ONNX en un solo paso; los valores por defecto son ya la configuración medida de la campaña (`--w-result 1.0 --w-margin 0.01 --epochs 16`), no los pases a mano; la Fase 7 midió que `--epochs 48 --lr-schedule cosine --patience 48` gana +29,0 Elo a las 16 épocas sobre los mismos datos
./target/release/tk-tools book build --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" --ruleset kazakh --tc movetime=800 --depth 6 --moves-per-position 3 --out data/books/kazakh-az-gen7-book.tkb
./target/release/tk-play play --engine ./target/release/tk-engine --opt "NetFile=experiments/nets/kazakh/az-gen7.onnx" --opt "BookFile=data/books/kazakh-az-gen7-book-fixed.tkb" --tc movetime=2000 --out partida.tkn   # usa el libro ya versionado del repo, no el que construye el comando anterior
./target/release/tk-play serve --engine ./target/release/tk-engine   # tablero jugable en el navegador, 127.0.0.1 solamente
(cd python/az && uv run python diagnose.py --dataset ../../experiments/datasets/kazakh/<fichero>.tkds)   # entropia/soporte/one-hot del objetivo de politica: segundos de CPU antes de gastar GPU
experiments/az-campaign.sh 1 6 experiments/nets/kazakh/az-p7-gen6.onnx --epochs 48 --lr-schedule cosine --patience 48   # campana con puerta (Fase 7); GAMES/WINDOW/THREADS por variable de entorno
uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py whoami
uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py play --matchmaking --dry-run   # bot de PlayStrategy (ADR 0020); token en PLAYSTRATEGY_TOKEN
```

CI ejecuta fmt, clippy `-D warnings`, test, bench `--no-run` y además `pytest` en los cinco proyectos de `python/` (`tk-az-train`, `tk-nnue-train`, `tk-tuning`, `tk-alphazero-bridge`, `tk-playstrategy-bot`, `.github/workflows/ci.yml`). Todo commit debe pasar los cinco.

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
