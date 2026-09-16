# Arquitectura del workspace

Resumen operativo por crate. La justificación de cada decisión está en `docs/adr/`; la visión y los contratos de largo plazo, en `PROJECT_BRIEF.md` §1.2 y §4. Actualiza este fichero al cerrar cada fase.

## `tk-core`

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

`tk-core::agent` (ADR 0009): `Score` (`i16`, centésimas de piedra,
aritmética saturante), `Budget` (`time`/`nodes`/`depth`, `Default` =
ilimitado), `AgentReport` (`best_move, score, pv, nodes, depth`), trait
`Agent: Send { name, new_game(&Ruleset), choose(&Position, Budget) ->
AgentReport }`. Solo tipos y el trait; `tk-core` sigue sin lógica de IA.

## `tk-eval` (Fase 2, ADR 0012)

Evaluación estática por rasgos lineales, no la evaluación mínima de la Fase
1 (`kazan`/`row_stones`/`tuzdik` uniforme):

- `Weights`: `kazan`, `row_stones`, `tuzdik_pit` (`[i16; 9]`, un peso por
  hoyo), `parity`, `mobility`, `atsyrau` + `atsyrau_threshold`, `transit` +
  `transit_pits`, `big_pit` + `big_pit_threshold` — 19 claves en total
  (`KEYS`). `Default` son los pesos ajustados por Texel del Paso 9b (no
  uniformes; ver `docs/evaluation-features.md` para los valores exactos y
  su procedencia). Formato en disco: `key: value` plano (subconjunto de
  YAML), `Weights::{from_yaml, load, to_yaml, get, set}`;
  `experiments/configs/eval-*.yaml` son los juegos de pesos usados en los
  experimentos.
- `evaluate(&Position, &Ruleset, &Weights) -> Score`: cada rasgo se calcula
  como `f(nosotros) − f(rival)`, antisimétrica y sin generación de jugadas
  (excepto `mobility`, que cuenta hoyos jugables en O(9) por lado, no
  jugadas). `terminal_score(&Outcome, Color) -> Score` para posiciones
  terminales (la evaluación en sí no comprueba terminalidad).
- `features()`/`FEATURE_NAMES`: exporta los 15 rasgos ajustables como
  vector `f64` para el ajuste automático (`python/tuning/`, Texel y SPSA,
  Paso 9b).

## `tk-search` (Fase 2, ADR 0011)

PVS fail-soft con profundización iterativa sobre `tk-eval`. Sin poda
null-move (pasar turno puede ser ventajoso en este juego, la poda sería
incorrecta) ni búsqueda de quietud (toda jugada siembra piedras, no hay
jugadas "tranquilas" que saltar).

- `search`: `Searcher` (mantiene la tabla de transposición, el historial y
  las estadísticas entre llamadas; `new_game()` los reinicia), `Options`
  (`hash_mb`, `history: bool`, `extend_capture: u8` — extensión de dominio,
  desactivada por defecto, `algo: Algo::{Pvs, Mtdf}`, ventana de
  aspiración), `Iteration`, `Stats` (nodos, `hashfull`).
- `tt`: `TransTable` en cubos de 4 entradas (reemplazo por antigüedad/
  profundidad dentro del cubo), `Entry`, `Bound::{Exact, Lower, Upper}`.
- Ordenación de jugadas: jugada de la TT primero, después historial. El
  historial (`history: [[i32; 32]; 2]`) es **una sola dimensión** de 32
  casillas indexada por `m.raw() & 0x1F` (hoyo de origen y el bit de
  "declina tuzdik" mezclados en el mismo índice, no dos dimensiones
  separadas) — desviación frente al diseño original de tres dimensiones del
  ADR 0011, documentada en `docs/plans/fase-2.md` §Desviaciones. Killers y
  ordenación estática por ganancia se midieron por SPRT y se **eliminaron**
  del código (no solo desactivados).
- MTD(f) existe como algoritmo alternativo a PVS (`Algo::Mtdf`) pero mide
  peor por SPRT y no es el algoritmo por defecto.
- `probe_tablebase`: punto de conexión con `tk-tablebase` (Fase 3 Paso 4,
  ADR 0014), implementado — `tk-search` depende de `tk-tablebase` desde
  aquí (antes no tenía ninguna dependencia de Fase 3). `Searcher` mantiene
  un `tk_tablebase::Probe` opcional (`load_tablebase`, sin cargar nada
  hasta la primera consulta); `negamax` lo consulta en cada nodo con
  `ply > 0` (nunca en la raíz, para no dejar `best_move` sin una jugada
  real) y corta con el valor exacto si la posición está cubierta.

## `tk-agents`

`RandomAgent`, `GreedyCapture`, `GreedyEval` (Fase 1) y `AbClassic` (Fase 2,
nombres `ab`/`ab-classic`, sobre `tk-search` + `tk-eval`) — los cuatro
implementan `tk_core::Agent`. RNG propio determinista (`rng::{Rng, mix}`,
sin dependencia externa). `AgentSpec::parse("nombre:clave=valor,...")` y
`build(&AgentSpec, seed) -> Result<Box<dyn Agent>, BuildError>`; `seed` de
la especificación se combina con la semilla del llamador vía `mix`. El
agente `ab` acepta parámetros propios (`hash`, `depth`, `algo`, `tt_move`,
`history`, `aspiration`, `window`, `extend`, `eval=<ruta>`) y, además,
cualquier clave de `tk_eval::Weights` directamente (p. ej. `ab:kazan=120`).

## `tk-arena`, `tk-arena-cli` (ADR 0010, ADR 0013)

- `referee`: `play_game(setup) -> GameRecord`; controles de tiempo
  `TimeControl::{MoveTime{per_move, grace}, Nodes(u64), Depth(u8),
  Unlimited, Clock{base, inc, grace}}` — `Clock` es un reloj estilo Fischer
  (base + incremento por jugada) añadido con TKP/Fase 2 (ADR 0013); el
  presupuesto que recibe cada agente, interno o externo, siempre se calcula
  con el mismo gestor trivial de la arena y se entrega como `Budget::time`
  (`go movetime`, nunca `go wtime/btime` — desviación documentada en ADR
  0013 y `docs/plans/fase-2.md` §Desviaciones). Faltas
  `Forfeit::{IllegalMove, Timeout, Crash}` (captadas con `catch_unwind`
  para agentes internos, y sin abortar el torneo completo cuando falla el
  `spawn` de un agente externo a mitad de partida, ADR 0013 addendum
  2026-09-14), derrota del infractor.
- `openings`: `random_openings(&Ruleset, plies, count, seed)`,
  `opening_notation`.
- `tournament`: `Tournament::{Match, RoundRobin, Gauntlet}`,
  `run(&MatchConfig, &Tournament, Option<ProgressFn>) ->
  Result<TournamentResult, ArenaError>`, `run_match` para un solo
  emparejamiento; concurrencia con `--threads`, resultado idéntico para
  cualquier número de hilos.
- `stats`: pentanomial por par, `elo()` con IC 95 %, `Sprt {elo0, elo1,
  alpha, beta}` (LLR estilo Fishtest, regularización de cubos vacíos,
  `--sprt-min-pairs` como suelo antes de dejar decidir al SPRT — ADR 0010
  addendum 2026-09-13, corrige el LLR explotando con muestras de 2 pares).
- `report`: `to_json`/`to_tkn` (serializador propio, ADR 0010 D3),
  `summary_table`.
- `tk-arena-cli`: subcomandos `match`, `round-robin`, `gauntlet` (mismas
  opciones, `CommonArgs`); `--sprt` es una opción, no un cuarto subcomando
  (desviación respecto al plan original, ver `docs/plans/fase-1.md`
  §Desviaciones). `--tc movetime=…|nodes=…|depth=…`, `--threads N`.

Contratos clave: el **par** (misma apertura, colores intercambiados) es la
unidad estadística y de reproducibilidad, no la partida suelta; la semilla
de cada par se deriva determinista de `(seed, índice)`; `build(spec, seed)`
es la única forma de construir un agente desde texto, y es lo que garantiza
que la ejecución con `T` hilos y con 1 hilo produzcan exactamente las mismas
partidas.

## `tk-protocol`, `bins/tk-engine` (Fase 2, ADR 0013)

TKP: protocolo de texto entre un árbitro y un motor de Toguz Korgool
(`docs/tkp-protocol.md`). Depende solo de `tk-core`. Tres partes:

- `message`: el formato de línea, sin E/S — `Command` (`tkp`, `newgame`,
  `position`, `go`, `stop`, `quit`, `isready`, `setoption`, …),
  `Response`/`Info` (`bestmove`, `info`, `id`, `option`), `GoParams`
  (`movetime`/`wtime`+`btime`+`winc`+`binc`/`nodes`/`depth`/`infinite`),
  `Start` (posición inicial o TK-FEN), `OptionDesc`/`OptionKind` (opciones
  que el motor anuncia, p. ej. `Hash`, `EvalFile`, `TbPath`).
  `ProtocolError`.
- `server`: `serve(engine: impl Engine, ...)`, el bucle de eventos del lado
  motor; `bins/tk-engine` lo instancia sobre `tk-search`/`tk-eval`.
- `client`: `ProcessAgent`, un `tk_core::Agent` que lanza un proceso
  externo y le habla TKP — así es como la arena juega contra motores
  externos (`tkp:cmd=...,args=...,timeout=...,Clave=Valor` en
  `AgentSpec`). `go_wait` calcula la espera como
  `max(movetime + TIME_BUDGET_GRACE, timeout)`: el `timeout` explícito del
  spec es un **suelo**, nunca sustituye el margen basado en presupuesto
  (ADR 0013 addendum 2026-09-14).

`bins/tk-engine`: motor TKP sobre `tk-search` + `tk-eval`; equivalencia
`tk-engine` ≡ `ab` en proceso a profundidad fija verificada por test
(`bins/tk-engine/tests/engine.rs`, `bins/tk-engine/tests/arena.rs`).
`python/alphazero-bridge/tkp_bridge.py` es un motor TKP de terceros (no
Rust) usado como ancla externa del criterio 5 de la Fase 2.

## `tk-tablebase`, `bins/tk-tbgen`, `bins/tk-tools tablebase-stats` (Fase 3, ADR 0014, cerrada)

Fase 3 cerrada el 2026-09-16 con el alcance descrito abajo (Bestemshi
generado y verificado hasta `s = 20`; Kozdatu solo medido, no generado);
detalle completo y mapa de los tres criterios del brief en
`docs/plans/fase-3.md` §Cierre.

Tablas de finales por análisis retrógrado. Depende solo de `tk-core` (sin
ciclos, igual que `tk-protocol`); desde Fase 3 Paso 4, `tk-search` importa
`tk-tablebase` (dependencia nueva, antes `tk-search` no dependía de nada de
Fase 3) para `probe_tablebase`, opcional (`Searcher` funciona sin tabla
cargada, igual que sin `EvalFile`).

- `canonical_index`: `index`/`decode`/`layer_len`, función de índice
  canónica y biyectiva sobre composiciones de `s` piedras en los hoyos de
  una capa, cruzada con el turno. `index_with_kazan_blanco`/
  `decode_with_kazan_blanco` (ADR 0014, addendum 2026-09-15) anteponen
  `kazan_blanco` como factor más significativo, dando una dirección densa
  única a toda una capa cruzando todos sus `kazan_blanco` a la vez; es una
  utilidad para herramientas y verificación cruzada, no la usa el formato
  de fichero en sí (cada `kazan_blanco` sigue teniendo su propio fichero,
  ver más abajo). `TuzdikKey`, `valid_tuzdik_keys`, `tuzdik_key_count`,
  `tuzdik_key_index`, `layer_len_for_ruleset` y `max_tuzdik_key_layer_len`
  (ADR 0014, addendum 2026-09-15 "`TuzdikKey` no trivial", Fase 3 Paso 5)
  implementan el diseño del `TuzdikKey` no trivial para reglamentos con
  tuzdik (Kozdatu, juego completo) — de momento solo para *medir* el
  tamaño real de una capa sin generar nada (`tablebase-stats` ya los usa
  para cualquier ruleset); `index`/`decode`/`layer_len` y `solve_layer`
  siguen sin generalizarse a tuzdik, Bestemshi sigue siendo el único
  reglamento que este crate genera de verdad.
- `fixpoint` (privado): motor de punto fijo **abstracto**, sin ninguna
  referencia a `tk-core`/`Position`/`Ruleset` — solo un grafo genérico de
  nodos con contribuciones fijas y aristas. Componentes fuertemente
  conexas (Tarjan iterativo, sin recursión) procesadas en orden topológico
  inverso; dentro de cada componente no trivial, iteración de valor
  síncrona (Jacobi) sembrada en `0`. **Verificado de forma independiente y
  correcto** (Kosaraju y un oráculo de atractores, 1.600 grafos aleatorios,
  0 discrepancias) tras cinco rondas de algoritmos incorrectos, todas
  documentadas en los addenda de ADR 0014.
- `solve`: `solve_layer`, la conexión de `fixpoint` con el juego real
  (`tk-core`). Corregido (ADR 0014, addendum 2026-09-15, "la solución real es
  más simple"): dentro de una capa `s`, `solve_layer(rs, s, kazan_blanco,
  lower_layers)` resuelve un único sub-problema independiente por
  `kazan_blanco` exacto (`kazan_negro` determinado por `total_stones - s -
  kazan_blanco`), ya que una jugada sin captura nunca toca los kazanes y por
  tanto ningún sub-grafo con distinto `kazan_blanco` está conectado con otro.
  Cuando `kazan_blanco` o `kazan_negro` ya alcanzan `win_threshold`, el
  sub-grafo entero es terminal por umbral para cualquier tablero (ADR 0005) y
  se devuelve directamente todo ceros, sin construir grafo. `lower_layers` es
  ahora `&[Vec<Vec<i16>>]` (capa → `kazan_blanco` → valores). Verificado
  contra un ruleset de juguete con `win_threshold` alcanzable dentro de sus
  capas (hand-derivado, `solve.rs::tests`) y por verificación cruzada contra
  `tk-tools solve` sobre Bestemshi real: 0 discrepancias (antes, con el
  reparto arbitrario, había un 1,2 % de discrepancias en `s = 6`).
- `format`: `Header` (versión, `RulesetTag`, `s`, número de entradas,
  checksum CRC32), `read_layer`/`write_layer` — un fichero binario por
  `(ruleset, capa s, kazan_blanco)`, vector plano de `i16` indexado por la
  función de índice canónica (no `HashMap`), acceso O(1) sin asignación; el
  formato del fichero en sí no cambia, solo la ruta (ver más abajo).
- `bins/tk-tbgen`: generación offline de una capa o rango de capas; dentro de
  cada capa, itera `kazan_blanco` y resuelve/persiste cada sub-grafo antes de
  pasar al siguiente. La memoria pico **no** está acotada a un solo
  sub-grafo: cada sub-grafo ya resuelto (de toda capa inferior y de la
  propia capa) se queda en RAM sin liberarse nunca (2 B/entrada, `i16`),
  porque una captura puede alcanzar cualquier capa inferior, no solo la
  adyacente; solo el sub-grafo que se está resolviendo ahora mismo usa
  además la estructura más pesada del motor de punto fijo (~230
  B/entrada). Un generador que leyera las capas inferiores de disco bajo
  demanda en vez de cachearlas todas en RAM haría cierta la promesa
  original de "coste de disco, no de RAM de pico"; esta ronda no lo
  implementa (trabajo futuro, ver `bins/tk-tbgen`'s propios doc comments).
- `bins/tk-tools tablebase-stats`: cota combinatoria cerrada por capa (vía
  `layer_len_for_ruleset`, cualquier ruleset, tuzdik incluido), multiplicador
  de repartos (`total_stones - s + 1` valores de `kazan_blanco`, cruzados con
  cada `TuzdikKey` válida cuando `tuzdik_enabled`) y estimación de posiciones
  alcanzables (BFS acotado), sin generar nada; el veredicto usa un
  presupuesto de RAM y uno de disco por separado. El presupuesto de RAM
  (`peak_ram_bytes`) refleja el modelo real de `bins/tk-tbgen`: 2 B/entrada
  por cada sub-grafo `(kazan_blanco, TuzdikKey)` ya resuelto de toda capa
  inferior y de la propia capa (nunca liberados), más ~230 B/entrada del
  único sub-grafo activo en ese momento (su tamaño, `max_tuzdik_key_layer_len`,
  es el de la mayor `TuzdikKey` de la capa, no la suma de todas — un bug
  corregido el 2026-09-16 invertía este veredicto para capas con más de una
  clave válida, p. ej. Kozdatu) — no solo el sub-grafo activo, que
  subestimaría el pico real de una capa profunda. El presupuesto de disco es
  la suma de todos los repartos de la capa (2 B/entrada). Paso obligatorio
  antes de generar cualquier capa (ADR 0014 D6). Medido para Kozdatu
  (`--ruleset kozdatu`): `s = 0..9` cabe, `s = 10` en adelante no
  (`docs/plans/fase-3.md` §Paso 5); la generación real no está implementada
  todavía (`solve_layer` sigue sin tuzdik).
- Los ficheros de capas van a
  `experiments/tablebases/<ruleset>/<s>/<kazan_blanco>.tbz`, no versionados
  (`.gitignore`); ver `docs/tablebase-format.md` para el formato exacto.

## `tk-nnue`, `python/nnue`, `ab-nnue` (Fase 4, cerrada, ADR 0015)

Fase 4 cerrada el 2026-09-16, criterio único del brief §5 Fase 4 cumplido:
`ab-nnue` gana a `ab-classic` por SPRT con `elo1 = 20` (+194,3 Elo
[+160,9, +231,4], `experiments/ELO.md` "Fase 4 — Paso 7"); detalle completo
y mapa de los siete pasos en `docs/plans/fase-4.md` §Cierre.

Depende solo de `tk-core`, sin ciclos (mismo criterio que ADR 0014 D1 con
`tk-tablebase`); no conoce `tk-search`, `tk-eval` ni `tk-agents`.

- `encoding`: `encode(&Ruleset, &Position) -> [f32; INPUT_LEN]` (`INPUT_LEN =
  237`), la codificación de entrada de la red NNUE, especificada byte a byte
  en `docs/nnue-encoding.md`. Canonicalizada a la perspectiva de quien mueve
  (fila/kazán/tuzdik "nosotros" siempre primero, "rival" después, igual que
  `tk_eval::evaluate`), ancho fijo independiente del reglamento
  (`tk_core::MAX_PITS_PER_SIDE = 9`, con un plano `in_row` explícito para que
  Bestemshi/Kozdatu no confundan "hoyo vacío real" con "hoyo que no existe en
  este reglamento"). Por hoyo: conteo normalizado, un-hot de 8 tramos
  (paridad exacta hasta 6, séptimo tramo "7 o más"), paridad explícita,
  `in_row`; más las dos máscaras de tuzdik, los dos kazanes normalizados y un
  plano de turno.
- `dataset`: formato binario propio del dataset etiquetado (ADR 0015 D1),
  mismo estilo que `tk-tablebase::format` (cabecera de longitud fija +
  cuerpo con checksum CRC-32 propio, sin dependencia de serialización
  externa). Cada registro (`Record`) lleva el vector de entrada ya
  codificado más tres etiquetas, todas relativas a quien mueve: `eval_score`
  (búsqueda de `ab-classic` a profundidad fija), `game_result` (margen real
  final de la partida) y `tablebase_value: Option<i16>` (margen exacto
  cuando una tabla de finales cubre la posición; sentinela `i16::MIN` en
  disco para `None`, fuera de rango de cualquier margen real).
- `bins/tk-tools nnue-dataset`: genera el dataset por autojuego. Juega
  partidas con `ab-classic` (`tk_agents`/`tk_arena::referee::play_game`,
  aperturas aleatorias de `tk_arena::openings`), muestrea posiciones
  intermedias (mismo patrón `skip_plies`/`every` que el subcomando `dataset`
  de la Fase 2), las etiqueta con una búsqueda de profundidad fija
  independiente (`--label-depth`, distinta de `--play-depth`) y, si
  `--tablebase <dir>` apunta a un directorio de capas ya generadas, sustituye
  por el valor exacto de `tk_tablebase::Probe` donde cubra la posición.
- `quant`: `QuantizedNetwork::{load, evaluate, evaluate_position}` (Fase 4,
  Paso 4), inferencia entera cuantizada sobre pesos `safetensors`
  (`fc1..fc4.{weight,bias}`, metadata `input_len`/`hidden` validada al
  cargar). Esquema de un único factor de escala en potencia de dos
  (`QSCALE = 256`, ADR 0015 D3; partía de `64`, subido tras medir con el
  test de correspondencia — `crates/tk-nnue/tests/correspondence.rs`, MAE
  0,175 piedras / error máximo 1,18 sobre 300 casos reales congelados en
  `crates/tk-nnue/tests/fixtures/`). Acumulador `i32` (no `i64`) y
  activaciones en arrays de pila de tamaño fijo (ADR 0015 addendum "Paso
  6"): sin esto, la inferencia era ~437× más lenta por nodo que
  `tk_eval::evaluate` en una búsqueda real; la corrección da 3,0× de
  mejora (razón final ~145×, `benches/RESULTS.md`). Sin actualización
  incremental (mismo addendum: techo analítico 3,1×, no compensa el riesgo
  de una segunda ruta de código).
- `python/nnue/` (Fase 4, Paso 3): proyecto `uv` de entrenamiento en
  PyTorch, mismo patrón que `python/tuning/`. Red `512-32-32-1` con
  activación acotada `[0,1]` en las capas ocultas (pensada para que la
  cuantización del Paso 4 tuviera una correspondencia alcanzable), pérdida
  mixta ponderada sobre los tres objetivos del dataset. `--w-result`
  (peso del resultado real de la partida) es el hiperparámetro que decidió
  el cierre de la fase: con el valor igual a `eval_score` (`1.0`, el
  original) la red entrenada jugaba peor que `ab-classic`; bajarlo a `0.2`
  (el valor por defecto ahora) fue lo que hizo pasar el SPRT — detalle en
  `docs/adr/0015-nnue.md` addendum "Paso 7". Exporta a `.safetensors` con
  metadata defensiva (`export.py`).
- `crates/tk-search::Searcher`: `nnue: Option<tk_nnue::quant::QuantizedNetwork>`
  (`load_nnue`/`nnue_loaded`), mismo patrón que `tablebase: Option<Probe>`
  — no el enum `Evaluator` nombrado que ADR 0015 D2 proponía originalmente
  (addendum "Paso 5"), sustituye a `tk_eval::evaluate` en cada hoja cuando
  está cargado.
- `crates/tk-agents`: `ab`, `ab-classic` y `ab-nnue` son tres alias puros
  del mismo `AbAgent`; `nnue=<ruta>` es un parámetro opcional en los tres
  (falla rápido en tiempo de construcción si la red no carga, mismo
  criterio que `tb=`). `Agent::name()` informa `"ab-nnue"` solo cuando hay
  red cargada de verdad, nunca según qué alias de texto se usó para
  construir el agente. `bins/tk-engine` expone la opción TKP `NnueFile`,
  mismo patrón que `TbPath`.
- `ab-nnue` **no es el agente por defecto** de ningún binario ni de la
  arena — opt-in explícito, igual que la sonda de tablas de finales.

## `tk-search::mcts`, agente `uct`, `tk-net` (Fase 5, Pasos 1-2, ADR 0016, en curso)

Fase 5 no está cerrada; esta sección cubre solo lo comiteado hasta ahora
(Paso 1: `010efe7`, Paso 2: `6812080`). Decisiones completas en
`docs/adr/0016-mcts-gumbel-alphazero.md`; plan por pasos en
`docs/plans/fase-5.md`.

### `crates/tk-search::mcts` (Paso 1, ADR 0016 D1-D2)

Motor de árbol MCTS/PUCT genérico, módulo nuevo de `tk-search` sin
dependencia nueva del crate (sigue compilando y pesando igual para quien no
usa MCTS: PVS/MTD(f), `tk-engine` clásico, benches existentes).

- Árbol en arena (`Vec<Node>` indexado por posición, sin `Rc`/`RefCell`, sin
  `unsafe`, `#![forbid(unsafe_code)]` de `tk-search` intacto). Cada `Node`
  posee su propia `Position` completa (33 bytes, `Copy`, ADR 0003) en vez de
  compartir una única posición mutada con `make_move`/`unmake_move`: MCTS
  explora un árbol, no una línea.
- `trait LeafEvaluator { fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval }`,
  con `LeafEval { priors: Vec<(Move, f32)>, value: f32 }` (valor en
  `[-1, 1]`, punto de vista de quien mueve). El árbol normaliza los
  `priors` que le llegan (caída a distribución uniforme si la suma no es
  positiva), así que un evaluador no tiene que normalizar él mismo.
- `UniformRollout`: evaluador de línea base, sin red. `priors` uniformes,
  `value` = resultado de un *rollout* aleatorio uniforme hasta posición
  terminal con un xorshift64 propio del módulo (`Xorshift64`, privado) —
  duplicado deliberadamente en vez de compartido con `tk_agents::rng`:
  `tk-search` no puede depender de `tk-agents`, que ya depende de
  `tk-search` (ADR 0016 D2).
- `enum Selection { Uct { c }, Puct { c_puct } }`. `Uct` es la fórmula
  clásica (`Q + c·√(ln(N_padre+1)/(n_hijo+1))`) y es lo único que un agente
  real usa hoy (`uct`, más abajo). `Puct` (`Q + c_puct·P(s,a)·√(N_padre)/(1+n_hijo)`)
  **está implementada y probada** (`best_child`, tests de selección) pero
  todavía **sin ningún llamador real**: entra en juego en el Paso 3
  (adaptador de red como `LeafEvaluator`) y el Paso 4 (Gumbel en la raíz),
  ninguno de los dos comiteado todavía.
- `MctsSearcher<E: LeafEvaluator>::search(&Position, &Ruleset, Budget) -> MctsReport`.
  `budget.depth` se ignora siempre (la profundidad de MCTS es emergente, no
  un parámetro de búsqueda). Semántica de presupuesto **anytime**, decidida
  durante la revisión del Paso 1 (no es solo un tope sobre
  `MctsOptions::simulations`, lo sustituye):
  - `budget.nodes = Some(n)`: tope duro que manda por sí solo (se satura a
    `u32::MAX`, no se recorta hacia `opts.simulations`).
  - `budget.nodes = None, budget.time = Some(t)`: sin tope de nodos salvo
    `u32::MAX`; el único freno es el reloj, comprobado cada `CHECK_EVERY =
    32` simulaciones. Esto es lo que hace que un control de tiempo real
    (`movetime=1000`) gaste de verdad ese tiempo — criterio de aceptación
    del Paso 7 del plan — en vez de devolver siempre tras exactamente
    `opts.simulations` simulaciones.
  - Ninguno de los dos (`Budget::UNLIMITED`, o un presupuesto solo de
    profundidad, que MCTS ignora): usa `opts.simulations` por defecto del
    agente.
  `MctsReport` incluye `best_move` (más visitas, empate al índice de jugada
  más bajo), `root_value`, `visits` por jugada de la raíz, `pv` (sigue el
  hijo más visitado, se detiene en un nodo sin expandir o sin ningún hijo
  visitado, tope 32 plies), `nodes` (simulaciones realmente ejecutadas) y
  `depth` (profundidad máxima alcanzada por cualquier simulación).
- Tests: conservación de piedras y terminación del *rollout* en los cuatro
  reglamentos, jugada siempre legal, determinismo con semilla fija,
  coincidencia con minimax exhaustivo (no con `tk-tablebase`, deliberado —
  `tk-search` no depende de Fase 3 desde aquí) en posiciones casi
  terminales de Bestemshi con blancas y negras a mover, y tests unitarios
  de `best_child` para `Uct` y `Puct` (incluido un caso donde el término de
  exploración solo no basta para predecir el ganador, para que un `Q` con
  el signo invertido no pase inadvertido).

### `crates/tk-agents::mcts` — agente `uct` (Paso 1)

`MctsAgent`, envoltorio de `MctsSearcher<UniformRollout>` tras el contrato
`tk_core::Agent`. Alias de entrada `mcts`/`uct` en `AgentSpec::parse`
(`is_uct`), mismo patrón que `ab`/`ab-classic`/`ab-nnue`: `Agent::name()`
siempre devuelve `"uct"`, el nombre canónico (`"mcts"` no aparece en
`AGENT_NAMES`, solo se acepta al analizar la especificación). Parámetros
`simulations` (por defecto `DEFAULT_SIMULATIONS = 200`) y `c` (por defecto
`DEFAULT_C = √2`). `new_game` reconstruye el generador del *rollout* desde
la semilla propia del agente, para que la misma semilla juegue siempre la
misma partida sin importar cuántas jugadas haya pedido una partida
anterior.

### `crates/tk-net` (Paso 2, ADR 0016 D3-D4)

Crate nuevo, único del workspace que enlaza `ort`/ONNX Runtime
(`ort = "2.0.0-rc.13"`, features `std`/`api-27`/`download-binaries`/
`tls-rustls`). Depende solo de `tk-core` y `tk-nnue` (esta última solo por
`encoding::encode`, ADR 0016 D4 — la entrada de la red es exactamente la
codificación de 237 valores ya verificada en Fase 4, sin duplicarla); no
depende de `tk-search` ni de `tk-agents` (ADR 0016 D3): un `cargo build`
que no toque el agente `az`/`gumbel-az` ni `bins/tk-selfplay` no paga el
coste de compilación/enlazado de `ort`.

- `PolicyValueNet::load(path) -> Result<Self, NetError>`: valida al cargar
  que el grafo declara exactamente un tensor de entrada `"input"` de forma
  `[batch, INPUT_LEN]` y tres salidas `"policy"` `[batch, MAX_PITS_PER_SIDE]`,
  `"value"`/`"margin"` `[batch, 1]`, todas `f32` y con la dimensión de lote
  **dinámica** (no fijada a un tamaño concreto por la exportación) —
  rechaza explícitamente un grafo exportado con lote fijo, que pasaría una
  comprobación ingenua de "-1 acepta cualquier cosa" pero fallaría en
  cualquier llamada con un tamaño de lote distinto del fijado.
- `PolicyValueNet::{evaluate, evaluate_batch}` no devuelven `Result`:
  **entran en pánico** si la inferencia falla o si el grafo produce en
  tiempo de ejecución una forma de tensor distinta de la validada al
  cargar. Decisión tomada durante la revisión del Paso 2, no estaba escrita
  así en el ADR (que solo fijaba la firma sin `Result`): la alternativa de
  degradar en silencio a política uniforme/valor cero es exactamente el
  modo de fallo que `docs/plans/fase-5.md` avisa que es difícil de detectar
  a simple vista (el árbol seguiría jugando jugadas que parecen
  razonables). Existe además `try_evaluate_batch`, variante falible con
  `Result<Vec<NetEval>, NetError>`, para quien necesite recuperarse de
  verdad en vez de tratarlo como un error de programación; `evaluate`/
  `evaluate_batch` son wrappers finos sobre ella que hacen `panic!` en el
  caso `Err`. `evaluate_batch` existe desde el primer día (no como
  optimización tardía): una sola llamada de inferencia sobre un tensor
  `[N, INPUT_LEN]` apilado, no un bucle de `N` llamadas a `evaluate` — es
  el mecanismo que hace barato el autojuego contra la GPU (brief, ADR 0016
  D3).
- `NetEval { policy_logits: [f32; MAX_PITS_PER_SIDE], value: f32, margin: f32 }`.
  `policy_logits` no está enmascarado contra las jugadas legales de una
  posición concreta — `tk-net` no conoce `tk-search::mcts::MoveList`, eso
  es tarea de quien lo consuma (el adaptador `LeafEvaluator` del Paso 3,
  todavía sin comitear). `margin` no lo usa el árbol de búsqueda (ADR 0016
  D6): es una señal auxiliar solo para el entrenamiento.
- `ort::Session::run` requiere `&mut Session`; `PolicyValueNet::evaluate`/
  `evaluate_batch` toman `&self` (misma forma que
  `tk_nnue::quant::QuantizedNetwork`), así que la sesión vive tras un
  `Mutex<Session>` y llamadas concurrentes se serializan en vez de que cada
  una tenga su propia sesión.
- Sin red entrenada todavía (eso es el Paso 6, coordinado con la sesión
  paralela de entrenamiento en Python): los tests de este crate cargan una
  red mínima de pesos aleatorios generada a mano
  (`crates/tk-net/tests/fixtures/dummy.onnx`, por
  `crates/tk-net/tests/fixtures/gen_dummy_onnx.py`) y comprueban forma y
  finitud de las salidas, coherencia entre `evaluate` y `evaluate_batch`
  fila a fila, y los rechazos de `load` (fichero ausente, bytes basura,
  forma/tipo/lote fijo incorrectos) — no que la red juegue bien, eso no
  tiene sentido todavía con pesos aleatorios.
- Nota de entorno (no bloqueaba CI, que es `ubuntu-latest`, pero sí bloqueaba
  el desarrollo local en Windows y, sin corregirlo, habría bloqueado también
  el enlazado real de `tk-agents`/`bins/tk-selfplay` contra `tk-net` en los
  pasos siguientes): con un Visual Studio Build Tools desactualizado,
  `cargo test -p tk-net` no enlazaba (símbolos de Abseil/MSVC ausentes del
  binario estático prebuilt de ONNX Runtime que descarga
  `download-binaries`). Se consideró `load-dynamic` como alternativa y se
  descartó: exige que el usuario aporte a mano un `onnxruntime.dll`
  compatible, el mismo problema que `download-binaries` existe para evitar.
  Resuelto actualizando Visual Studio Community a 17.14.41 — confirmado con
  `cargo clean -p tk-net && cargo test -p tk-net` (11/11 tests, enlazado y
  ejecución reales, no solo compilación) y lo mismo para `tk-agents` tras el
  Paso 3.
