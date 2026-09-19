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
- `checksum`: CRC-32 reflejado, compartido por el resto del workspace —
  `crc32` de un golpe y `Crc32` incremental. Usado por `tk-book`, `tk-nnue`
  y `tk-tablebase` en sus formatos de fichero, y por `tk-selfplay` en el
  suyo.
- `rng`: `splitmix64`, `const fn`. Usado por Zobrist (`tk-core`), y fuera
  del crate por `tk-agents`, `tk-eval` y tests.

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
- `features()`/`FEATURE_NAMES`: exporta los `N_FEATURES = 16` rasgos
  ajustables como vector `f64` para el ajuste automático (`python/tuning/`,
  Texel y SPSA, Paso 9b).

## `tk-search` (Fase 2, ADR 0011)

PVS fail-soft con profundización iterativa sobre `tk-eval`. Sin poda
null-move (pasar turno puede ser ventajoso en este juego, la poda sería
incorrecta) ni búsqueda de quietud (toda jugada siembra piedras, no hay
jugadas "tranquilas" que saltar).

- `search`: `Searcher` (mantiene la tabla de transposición, el historial y
  las estadísticas entre llamadas; `new_game()` los reinicia), `Options`
  (`hash_mb`, `algo: Algo::{Pvs, Mtdf}`, `tt_move: bool`, `history: bool`,
  `aspiration: bool` + `aspiration_window` — ventana de aspiración,
  `extend_capture: u8` — extensión de dominio, desactivada por defecto,
  `prove: bool` — modo prueba, cortes de TT solo desde subárboles enteramente
  terminales, lo que sostiene `tk-tools solve`), `Iteration`, `Stats` (nodos,
  `hashfull`).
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

`RandomAgent`, `GreedyCapture`, `GreedyEval` (Fase 1) y `AbAgent` (Fase 2,
nombres `ab`/`ab-classic`/`ab-nnue`, sobre `tk-search` + `tk-eval`) — los cuatro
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
  Unlimited, Clock{base, inc, grace, white_manager, black_manager}}` —
  `Clock` es un reloj estilo Fischer (base + incremento por jugada) añadido
  con TKP/Fase 2 (ADR 0013); desde ADR 0017 D5 cada lado lleva su propio
  `ClockManager::{Trivial, Adaptive}` (no uno compartido por los dos
  colores), y el presupuesto que recibe el agente de ese lado se calcula con
  el gestor puesto para él y se entrega como `Budget::time` (`go movetime`,
  nunca `go wtime/btime` — desviación documentada en ADR 0013 y
  `docs/plans/fase-2.md` §Desviaciones). `ClockManager::Trivial` es el
  defecto en todas partes tras la reversión de la Fase 6 (`Adaptive` no
  ganó por SPRT); `ClockManager::Adaptive` sigue implementado y
  seleccionable por `clock=<base>[+<inc>][,manager=<m>|<blancas>:<negras>]`.
  Faltas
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
  §Desviaciones). `--tc movetime=…|nodes=…|depth=…|unlimited|clock=…`,
  `--threads N`.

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
  `ProtocolError`. `Info::policy: Vec<PolicyEntry>` (Fase 7, cambio aditivo
  de ADR 0013, addendum de cierre de la Fase 7): la política de la raíz de
  `az` frente al prior de la red, una entrada `{mv, target, logit}` por
  jugada legal, con un recuento explícito por delante en el texto de la
  línea (`policy N mv target logit ...`) para poder convivir con `pv` en la
  misma línea sin ambigüedad de dónde termina una lista y empieza la otra.
  Vacío para la ruta clásica (PVS/MTD(f)), que nunca tiene esto que
  reportar. **`Info`/`Response` pierden `Eq`** (se quedan en `PartialEq`):
  `f32` no tiene orden total, y `Info::policy` lo introduce en el tipo.
  Nada del workspace dependía de `Eq` en concreto (`assert_eq!` solo pide
  `PartialEq + Debug`), pero es un cambio de contrato igualmente. También
  aquí viven los dos gestores de reloj de ADR 0013/ADR 0017 D5:
  `clock_budget_trivial` (el trivial, defecto) y `clock_budget` (el
  adaptativo, opt-in) — ver `docs/tkp-protocol.md` para sus fórmulas y
  `crates/tk-arena::referee::ClockManager` para cómo se seleccionan desde
  fuera del motor.
- `server`: `serve(engine: impl Engine, ...)`, el bucle de eventos del lado
  motor; `bins/tk-engine` lo instancia sobre `tk-search`/`tk-eval` y, para la
  ruta `NetFile`, sobre `AzAgent::choose_with_insight` para poblar
  `Info::policy` en cada línea de progreso.
- `client`: `ProcessAgent`, un `tk_core::Agent` que lanza un proceso
  externo y le habla TKP — así es como la arena juega contra motores
  externos (`tkp:cmd=...,args=...,timeout=...,Clave=Valor` en
  `AgentSpec`). `go_wait` calcula la espera como
  `max(movetime + TIME_BUDGET_GRACE, timeout)`: el `timeout` explícito del
  spec es un **suelo**, nunca sustituye el margen basado en presupuesto
  (ADR 0013 addendum 2026-09-14). `ProcessAgent::choose_watched` (Fase 7):
  como `choose`, pero con una bandera de cancelación y un callback `on_info`
  que recibe cada `Info` en cuanto llega, sin esperar al `bestmove`; `choose`
  delega en ella con una bandera nunca marcada y un callback vacío, mismo
  patrón que `AzAgent::choose_with_insight`. Defecto encontrado al
  implementarla: el filtro que distinguía una línea de progreso real de un
  `info string ...` de diagnóstico comprobaba `info.depth.is_some()`, prueba
  que solo era equivalente a "es progreso real" porque la ruta clásica
  siempre pone `depth`; las líneas de `az` nunca lo hacen (no hay
  profundidad de árbol uniforme que reportar, mismo motivo que
  `AgentReport::depth` es siempre `0` para ese agente), así que ese filtro
  las descartaba todas en silencio, sin ningún fallo ruidoso. Corregido a
  comprobar `info.string.is_none()`.

`bins/tk-engine`: motor TKP sobre `tk-search` + `tk-eval`; equivalencia
`tk-engine` ≡ `ab` en proceso a profundidad fija verificada por test
(`bins/tk-engine/tests/engine.rs`, `bins/tk-engine/tests/arena.rs`).
`python/alphazero-bridge/tkp_bridge.py` es un motor TKP de terceros (no
Rust) usado como ancla externa del criterio 5 de la Fase 2.
`python/playstrategy-bot/` es el otro cliente TKP en Python, del lado
contrario: consume `tk-engine` como subproceso (`tkp_engine.py::TkpEngine`)
en vez de hacer de motor (ADR 0020).

## `tk-tablebase`, `bins/tk-tbgen`, `bins/tk-tools tablebase-stats` (Fase 3, ADR 0014, cerrada; ampliado a tuzdik en Fase 6 Paso 3)

Fase 3 cerrada el 2026-09-16 con el alcance descrito abajo (Bestemshi
generado y verificado hasta `s = 20`; Kozdatu solo medido, no generado);
detalle completo y mapa de los tres criterios del brief en
`docs/plans/fase-3.md` §Cierre.

**El generador ya no es "solo Bestemshi".** Fase 6 Paso 3 (ADR 0014, addendum
2026-09-17) extiende `solve_layer`/`format`/`tk-tbgen` a reglamentos con
tuzdik (kazakh, kyrgyz, Kozdatu), con generación real ya ejecutada para el
juego real (`kazakh`, `s = 0..7`, 5,75 GiB en disco, 7,65 GiB de pico de RAM,
~10 min). El formato de fichero de tres niveles y la simetría de turno que
lo hace posible están en `docs/tablebase-format.md`, que es ahora la
referencia completa (tres formatos de fichero, no uno); esta sección se
queda en la estructura del código, sin repetir ese detalle.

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
  tuzdik. Desde Fase 6 Paso 3 ya no son solo de medición: `index_with_tuzdik_key`/
  `decode_with_tuzdik_key` (la variante de `index`/`decode` que excluye los
  hoyos de tuzdik de la composición) y `mirror_hoyos`/`mirror_tuzdik_key`/
  `layer_len_for_tuzdik_key_symmetric` (la simetría de turno, ADR 0014
  addendum 2026-09-17) son los que usa `solve_layer` para generar de verdad.
  `MAX_K` subió de 15 a 17 en la misma ronda (Fase 6 Paso 3a): con 15, toda
  capa de kazakh/kyrgyz (18 hoyos, incluida `s = 0`) reportaba "no
  representable" por un límite mecánico de la tabla precalculada, no por el
  tamaño real de la capa — bug encontrado al medir `kazakh` con
  `tablebase-stats` por primera vez.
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
  tuzdik_key, lower_layers)` resuelve un único sub-problema independiente por
  `(kazan_blanco, TuzdikKey)` exacto (`kazan_negro` determinado por
  `total_stones - s - kazan_blanco`; para Bestemshi, `!tuzdik_enabled`,
  `tuzdik_key` es siempre el único valor `TuzdikKey(None, None)`), ya que una
  arista sin captura nunca cambia esa clave — se clasifica cada arista por la
  posición **hija** que produce, no por si el que mueve capturó (con tuzdik,
  una jugada puede acreditar piedras a un kazán sin ser una captura clásica,
  ADR 0014 addendum 2026-09-15 "`TuzdikKey` no trivial"). Cuando
  `kazan_blanco` o `kazan_negro` ya alcanzan `win_threshold`, el sub-grafo
  entero es terminal por umbral para cualquier tablero (ADR 0005) y se
  devuelve directamente todo ceros, sin construir grafo. `lower_layers` es
  `&[Vec<Vec<Vec<i16>>>]` (capa → `kazan_blanco` → `TuzdikKey` → valores).
  Verificado contra un ruleset de juguete con `win_threshold` alcanzable
  dentro de sus capas (hand-derivado, `solve.rs::tests`) y por verificación
  cruzada contra `tk-tools solve` sobre Bestemshi real: 0 discrepancias
  (antes, con el reparto arbitrario, había un 1,2 % de discrepancias en
  `s = 6`).
- `format`: tres formatos de fichero conviviendo, distinguidos por el campo
  `version` de la cabecera al leer — `Header`/`FORMAT_VERSION = 1`
  (Bestemshi, plano, sin cambios desde la Fase 3), `TuzdikHeader`/
  `TUZDIK_FORMAT_VERSION = 1` (con tuzdik, ambos turnos) y `TuzdikHeader`/
  `TUZDIK_FORMAT_VERSION_SYMMETRIC = 2` (con tuzdik, solo la mitad
  "blancas al mover", el que escribe `tk-tbgen` hoy). `read_layer`/
  `write_layer` siguen sirviendo solo al primero; `read_tuzdik_layer`/
  `write_tuzdik_layer` a los otros dos, cada uno en su propio espacio de
  numeración de versión (`TuzdikHeader` no cabe en un `Header` de 21 bytes).
  Detalle byte a byte, el layout de directorios de dos/tres niveles y la
  simetría de turno en `docs/tablebase-format.md`.
- `bins/tk-tbgen`: generación offline de una capa o rango de capas; dentro de
  cada capa, itera `kazan_blanco` y, para reglamentos con tuzdik, `TuzdikKey`
  dentro de eso, resolviendo/persistiendo cada sub-grafo antes de pasar al
  siguiente. La memoria pico **no** está acotada a un solo sub-grafo: cada
  sub-grafo ya resuelto (de toda capa inferior y de la propia capa) se queda
  en RAM sin liberarse nunca (2 B/entrada, `i16`), porque una captura puede
  alcanzar cualquier capa inferior, no solo la adyacente; solo el sub-grafo
  que se está resolviendo ahora mismo usa además la estructura más pesada del
  motor de punto fijo (~230 B/entrada). Un generador que leyera las capas
  inferiores de disco bajo demanda en vez de cachearlas todas en RAM haría
  cierta la promesa original de "coste de disco, no de RAM de pico" —
  **adoptada como decisión de diseño** (ADR 0014 addendum 2026-09-17) pero
  **no implementada todavía** (trabajo futuro, ver `bins/tk-tbgen`'s propios
  doc comments). `--from-layer` (reanudar entre invocaciones) deja de
  funcionar cuando las capas por debajo ya están en disco en el formato con
  simetría de turno: el chequeo de reanudación exige el número de entradas de
  **ambos** turnos, que un fichero simétrico ya no tiene — falla con error
  explícito, nunca en silencio; la salida es regenerar el rango completo
  desde `s = 0` en una sola invocación.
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
  antes de generar cualquier capa (ADR 0014 D6). **El modelo no contempla la
  simetría de turno** (Fase 6 Paso 3b): para `kazakh` `s = 7` predijo
  ~5,8 GiB de pico de RAM y la medición real dio 7,65 GiB — sus cifras para
  formatos con simetría son aproximaciones, no mediciones. Medido para
  Kozdatu (`--ruleset kozdatu`, sin la simetría todavía en el modelo): `s =
  0..9` cabe, `s = 10` en adelante no (`docs/plans/fase-3.md` §Paso 5); la
  generación real de Kozdatu no está implementada todavía (`solve_layer` sí
  soporta tuzdik desde Fase 6 Paso 3; es cuestión de lanzar `tk-tbgen`, no de
  código pendiente).
- Los ficheros de capas van a
  `experiments/tablebases/<ruleset>/<s>/<kazan_blanco>.tbz` (Bestemshi,
  formato plano) o
  `experiments/tablebases/<ruleset>/<s>/<kazan_blanco>/<tuzdik_key_ordinal>.tbz`
  (reglamentos con tuzdik), no versionados (`.gitignore`); ver
  `docs/tablebase-format.md` para el formato exacto y qué hay generado de
  verdad hoy (Bestemshi `s = 0..20`, kazakh `s = 0..7`).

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
  cuerpo con checksum CRC-32 de `tk_core::checksum`, sin dependencia de
  serialización externa). Cada registro (`Record`) lleva el vector de
  entrada ya codificado más tres etiquetas, todas relativas a quien mueve:
  `eval_score` (búsqueda de `ab-classic` a profundidad fija), `game_result`
  (margen real final de la partida) y `tablebase_value: Option<i16>`
  (margen exacto cuando una tabla de finales cubre la posición; sentinela
  `i16::MIN` en disco para `None`, fuera de rango de cualquier margen
  real).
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

## `tk-search::mcts`, `tk-net`, `tk-agents` (`uct`, `az`), `bins/tk-selfplay`, `python/az` (Fase 5, cerrada, ADR 0016)

Fase 5 cerrada el 2026-09-17, único criterio del brief §5 Fase 5 cumplido:
`az` gana a `ab-nnue` a igualdad de tiempo real por SPRT (**+97,1 Elo
[+65,2, +130,8]**, `experiments/ELO.md` §"Fase 5 — Paso 7"); detalle completo
de las quince rondas de entrenamiento y de todos los hallazgos en
`docs/plans/fase-5.md` §Cierre y en el cuaderno de laboratorio
`experiments/az-training.md`. Decisiones de diseño completas en
`docs/adr/0016-mcts-gumbel-alphazero.md` (D1-D8 y siete addenda fechados);
plan por pasos en `docs/plans/fase-5.md`. Esta sección cubre solo la
estructura del código, no la narrativa de la campaña.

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
  duplicado deliberadamente en vez de compartido con `tk_core::rng`:
  `tk_core::rng` da `splitmix64`, no el generador que este rollout necesita,
  y `tk-search` ya depende de `tk-core` en cualquier caso, así que la
  duplicación no es por una restricción de dependencias entre crates
  (ADR 0016 D2).
- `enum Selection { Uct { c }, Puct { c_puct } }`. `Uct` es la fórmula
  clásica (`Q + c·√(ln(N_padre+1)/(n_hijo+1))`) y la usa el agente `uct`
  (más abajo). `Puct` (`Q + c_puct·P(s,a)·√(N_padre)/(1+n_hijo)`) la usa
  `search_gumbel` en todo nodo no raíz (Paso 3, sin ruido de Gumbel ahí —
  eso es solo cosa de la raíz).
- `MctsSearcher::search_gumbel(&Position, &Ruleset, Budget, &GumbelOptions, seed) -> GumbelReport`
  (Paso 4, ADR 0016 D7, addenda "Paso 4" y "Paso 4 (corrección)"): Gumbel
  top-*k* + *sequential halving* en la raíz. `GumbelOptions { root_simulations,
  m, c_visit, c_scale, c_puct }` — valores de partida del paper sin barrear
  todavía por SPRT (`m = 16`, `c_visit = 50.0`, `c_scale = 1.0`, `c_puct =
  1.5`, addendum "Pasos 6 y 7"). `GumbelReport { best_move, policy_target,
  root_value, visits, nodes, depth }`: `policy_target` es
  `softmax(logit_a + σ(completedQ(a)))` sobre **todas** las jugadas legales
  de la raíz, no solo las `m` candidatas muestreadas — es el objetivo que
  entrena la cabeza de política en `python/az` (más abajo). `visits`
  (visitas de cada hijo de la raíz) se añadió durante la revisión del Paso 4
  porque sin él el recorte de candidatas por *sequential halving* era
  inobservable desde fuera, y no se podían escribir tests ni diagnosticar el
  autojuego. Constructor específico `MctsSearcher::for_gumbel(evaluator)`
  (no reutiliza `MctsOptions`, que `search_gumbel` nunca lee).
  Con `budget.time` sin `budget.nodes`, el presupuesto de la raíz se reparte
  en **rondas *anytime* de tamaño doblado** (`N₁ = max(root_simulations,
  m)`, cada ronda completada dobla `N`; una ronda a medias se descarta y
  vale el resultado de la última completa) — no la regla más simple del
  addendum "Paso 1" (`Uct`/`search` no necesita repartir `N` por adelantado
  entre candidatas y fases, `search_gumbel` sí).
- `MctsSearcher::search_gumbel_watched(&Position, &Ruleset, Budget, &GumbelOptions, seed, &AtomicBool, &mut dyn FnMut(&GumbelProgress)) -> GumbelReport`
  (Fase 7, `crates/tk-search/src/mcts.rs`): mismo cálculo que `search_gumbel`,
  con una bandera de cancelación y un `on_progress` observacional. `cancel`
  se comprueba a la misma cadencia que `Budget::time` (cada `CHECK_EVERY`
  simulaciones, más una vez entre rondas); observada, corta la ronda en
  curso igual que ya hace un vencimiento de `Budget::time` (mejor candidata
  a mano en ese punto, o la última ronda *completa* si la hubo). **No es una
  heurística**: no puede cambiar qué jugada se elige si se deja terminar la
  búsqueda, solo permite dejar de esperarla antes. `on_progress` reporta como
  mucho una vez por ronda *anytime* completada (una búsqueda de una sola
  ronda —`Budget::nodes` o sin presupuesto de tiempo/nodos— reporta una vez,
  cerca del final: no hay "en progreso" que inventar antes de eso). Único
  llamador: `tk_agents::az::AzAgent::choose_with_insight`, que a su vez usa
  `bins/tk-engine` en su ruta `NetFile` para que un `go` con `movetime` real
  tenga progreso que enviar por TKP mientras piensa (ver `Info::policy` más
  abajo). `search_gumbel` (sin *watched*) sigue siendo la ruta que usa
  `bins/tk-selfplay` y la arena, sin este coste de comprobación extra.
- `GumbelOptions::normalise_q` (Fase 7, opt-in, defecto `false`): reescala
  `q` al rango real de la posición (`den`, en vez del rango teórico
  `[-1, 1]`) antes de calcular `σ(completedQ)` en las dos llamadas de
  `search_gumbel`/`search_gumbel_watched` a `sigma` (el *ranking* de cada
  fase de *sequential halving* y el `policy_target`/`policy_logits`
  guardado). Con `normalise_q = false` (defecto), el comportamiento es
  bit a bit idéntico al anterior a la Fase 7 (test
  `normalise_q_false_reproduces_the_pre_fase_7_target`). Medido por SPRT:
  pasa el cribado de etapa 1 (+18,0 Elo, H1) y no pasa la decisión de etapa 2
  (−2,32 Elo, IC con el cero dentro) — se queda desactivada por defecto
  (`docs/adr/0016-mcts-gumbel-alphazero.md`, addendum de cierre de la
  Fase 7, `experiments/ELO.md` §"Fase 7 — Bloques B y E").
- `MctsSearcher<E: LeafEvaluator>::search(&Position, &Ruleset, Budget) -> MctsReport`.
  `budget.depth` se ignora siempre (la profundidad de MCTS es emergente, no
  un parámetro de búsqueda). Semántica de presupuesto **anytime**, decidida
  durante la revisión del Paso 1 (no es solo un tope sobre
  `MctsOptions::simulations`, lo sustituye):
  - `budget.nodes = Some(n)`: tope duro que manda por sí solo (se satura a
    `u32::MAX`, no se recorta hacia `opts.simulations`).
  - `budget.nodes = None, budget.time = Some(t)`: sin tope de nodos salvo
    `u32::MAX`; el único freno es el reloj, comprobado cada `CHECK_EVERY = 1`
    simulaciones (subido desde `32` por el addendum "D6 medido" de ADR 0017:
    el exceso de reloj medido no era la cadencia de este chequeo, sino la
    liberación del árbol en el montón dentro de la llamada cronometrada;
    comprobar cada simulación no tiene coste medible aparte). Esto es lo que
    hace que un control de tiempo real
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
  `[N, INPUT_LEN]` apilado, no un bucle de `N` llamadas a `evaluate` — sería
  el mecanismo que hace barato el autojuego contra la GPU si algo lo llamara
  por lotes (brief, ADR 0016 D3). **Hoy no tiene ningún llamador** fuera de
  los tests del propio crate: `bins/tk-selfplay` evalúa una hoja a la vez
  con `evaluate` (más abajo, "inferencia por lotes contra GPU sigue
  aplazada"), así que no es un camino caliente en uso hoy — el plan de
  usarlo sigue vigente, solo que no se ha emprendido.
- `NetEval { policy_logits: [f32; MAX_PITS_PER_SIDE], value: f32, margin: f32 }`.
  `policy_logits` no está enmascarado contra las jugadas legales de una
  posición concreta — `tk-net` no conoce `tk-search::mcts::MoveList`, eso
  es tarea de quien lo consuma (el adaptador `NetworkEvaluator` del Paso 3,
  más abajo). `margin` no lo usa el árbol de búsqueda (ADR 0016 D6): es una
  señal auxiliar solo para el entrenamiento.
- `ort::Session::run` requiere `&mut Session`; `PolicyValueNet::evaluate`/
  `evaluate_batch` toman `&self` (misma forma que
  `tk_nnue::quant::QuantizedNetwork`), así que la sesión vive tras un
  `Mutex<Session>` y llamadas concurrentes se serializan en vez de que cada
  una tenga su propia sesión.
- El Paso 6 entrenó redes reales (`python/az`, más abajo); las hay en
  `experiments/nets/kazakh/az-gen*.onnx`. Desde la Fase 6, `az-gen4.onnx` a
  `az-gen15.onnx` (con sus `.train.json`) están versionadas —excepción
  explícita del `.gitignore`, para que un clon pueda jugar y reproducir la
  curva de Elo sin entrenar—; el resto de redes de `experiments/nets/`, como
  la red de partida de la campaña (`az-v3rm-sims64.onnx`), y los datasets
  siguen fuera. **Eso no cambia los tests de este crate**:
  siguen usando la misma red mínima de pesos aleatorios generada a mano
  (`crates/tk-net/tests/fixtures/dummy.onnx`, por
  `crates/tk-net/tests/fixtures/gen_dummy_onnx.py`) y comprueban forma y
  finitud de las salidas, coherencia entre `evaluate` y `evaluate_batch`
  fila a fila, y los rechazos de `load` (fichero ausente, bytes basura,
  forma/tipo/lote fijo incorrectos) — no que la red juegue bien, que es lo
  que miden `bins/tk-selfplay`/`tk-arena-cli` contra una red de verdad, no
  este crate.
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

### `crates/tk-agents::net_eval` — `NetworkEvaluator` (Paso 3, ADR 0016 D3)

Adaptador que implementa `tk_search::mcts::LeafEvaluator` para
`tk_net::PolicyValueNet`, el punto exacto donde se cruzan los dos crates que
ADR 0016 D3 mantiene deliberadamente sin dependencia mutua (`tk-search` no
conoce `ort`, `tk-net` no conoce `MoveList`). Toma prestada la red
(`&'a PolicyValueNet`, no la posee) para que una misma red cargada respalde
varias búsquedas/agentes a la vez, mismo patrón que el NNUE de `Searcher`.

- `evaluate`: llama a `net.evaluate(rs, pos)`, enmascara `policy_logits`
  contra las jugadas de `legal` (indexando por `Move::source()`) y hace
  softmax numéricamente estable **solo** sobre esas jugadas — los hoyos sin
  jugada legal en esta posición no compiten por masa de probabilidad.
  `margin` se ignora a propósito (D6, señal solo de entrenamiento). `value`
  se recorta a `[-1, 1]` con `.clamp`: `tk-net` documenta que pasa el valor
  de la red sin recortar y `LeafEval::value` lo exige acotado (con
  `debug_assert` en el árbol) — un `.onnx` exportado sin `tanh` en la cabeza
  de valor deja de romper la build de *debug* por este recorte
  (addendum "Paso 4 (corrección)").
- **Limitación conocida, no arreglada aquí**: con `tuzdik_mandatory = false`
  puede haber dos jugadas legales con el mismo `Move::source()` (la jugada
  normal y `Move::declining`, que rechaza el tuzdik). La red tiene un solo
  logit por hoyo de origen y no distingue las dos, así que ese hoyo termina
  con el doble de masa de probabilidad que uno con una sola jugada posible.
  No afecta a `kazakh` (reglamento objetivo, `tuzdik_mandatory = true` por
  defecto).

### `crates/tk-agents::az` — agente `az`/`gumbel-az` (Paso 4, ADR 0016 D3+D7-D8)

`AzAgent`, sobre `PolicyValueNet` + `MctsSearcher::for_gumbel(NetworkEvaluator)`
+ `search_gumbel`. Alias de entrada `az`/`gumbel-az` en `AgentSpec::parse`,
mismo patrón que `mcts`/`uct`: `Agent::name()` siempre `"az"` (`"gumbel-az"`
no aparece en `AGENT_NAMES`). No posee un `MctsSearcher` como campo — cada
`choose` construye un `NetworkEvaluator`/`MctsSearcher` nuevo, barato, porque
el árbol de Gumbel no se reutiliza entre jugadas de todas formas.

- `net=<ruta.onnx>` es **obligatorio** (no opcional como `tb=`/`nnue=` en
  `ab`): sin priors de una red no hay nada que muestrear con Gumbel. Falla
  rápido en construcción (`BuildError::BadValue`/`BuildError::Syntax`) si
  falta o si la ruta no carga — mismo criterio defensivo que `tb=`/`nnue=`.
- Parámetros opcionales `simulations` (→ `GumbelOptions::root_simulations`,
  por defecto `DEFAULT_ROOT_SIMULATIONS = 32`), `m` (por defecto
  `DEFAULT_M = 16`), `c_visit` (`50.0`), `c_scale` (`1.0`), `c_puct` (`1.5`)
  — los mismos valores de partida de D7 sin barrer por SPRT.
  **Rechaza `m < 2` y `simulations = 0`** en construcción
  (`BuildError::BadValue`): fuera de la especificación de D7 y producían en
  silencio un agente que no busca nada (`m_inicial = 1` no ejecuta ninguna
  fase de *halving*).
- `AgentReport::score` sale de **`best_value`** reescalado a `Score`, no de
  `root_value`: son dos campos distintos y reales del mismo informe, y el que
  refleja la búsqueda es el primero. Esta línea decía `root_value` hasta el
  cierre de la Fase 7, desalineada con la corrección de la Fase 6 (§Cierre,
  hallazgo 1: el `Score` salía del valor estático anterior a la búsqueda, lo
  que costó una medición de libro de −272,4 Elo antes de encontrarse). Desde la
  ronda 3 del entrenamiento (`--w-result 1.0`, addendum "Pasos 6 y 7" de ADR
  0016) ese valor es una estimación del **resultado** de la partida, no
  del margen normalizado que D2 define en el contrato de tipos, así que este
  número ya no se lee como piedras de ventaja (efecto cosmético: la arena no
  usa `AgentReport::score` para nada decisivo). `AgentReport::pv` es siempre
  de longitud 1 (`[best_move]`) y `depth` siempre `0`: la *sequential
  halving* de Gumbel no produce una variante principal multi-jugada ni una
  profundidad uniforme de árbol como sí hace PVS o el descenso por visitas
  de `uct`, así que inventar cualquiera de los dos sería falsear el reporte.
- No es el agente por defecto de ningún binario (mismo criterio que
  `ab-nnue`, la sonda de tablas de finales y `uct`).
- `AzAgent::choose_with_insight(&Position, Budget, &AtomicBool, &mut dyn FnMut(&GumbelProgress)) -> (AgentReport, Option<GumbelInsight>)`
  (Fase 7): la única función donde `AzAgent` busca de verdad — `choose`
  (el método del trait `tk_core::Agent`) le delega con una bandera nueva
  nunca marcada y un callback vacío, así que las dos rutas no pueden
  divergir. `GumbelInsight` lleva la política de la raíz (`policy_target`/
  `policy_logits` por jugada legal) que alimenta `Info::policy` del
  protocolo (ver más abajo); un acierto de libro (`AgentReport::nodes == 0`)
  no busca nada y devuelve `None`, no una entrada vacía o degenerada.
- `tk_agents::build_az(&AgentSpec, seed) -> Result<AzAgent, BuildError>`
  (Fase 7, `crates/tk-agents/src/spec.rs`): única ruta de construcción del
  agente `az`, devuelve el tipo concreto (no `Box<dyn Agent>`) que
  `bins/tk-engine` necesita para llamar a `choose_with_insight`, pero
  comparte con `build()` el parseo de parámetros y la construcción en vez de
  duplicarlos. Existe porque este proyecto arrastra una anomalía sin
  explicar de la Fase 6 (el motor por protocolo mide +62 Elo por encima del
  mismo agente en proceso, `docs/plans/fase-6.md` §Cierre) y una segunda
  ruta de construcción sería exactamente el sitio donde una divergencia así
  se siembra sin que nadie la vea. Un test de integración juega varias
  jugadas con las dos rutas y compara informe a informe.

### `bins/tk-selfplay` (Paso 5, ADR 0016 D5, addendum "Paso 5"; diversidad de autojuego en Fase 7, Bloque C, addendum "Bloque C")

Autojuego paralelo en Rust, con `search_gumbel` en cada jugada de cada
partida, y escritura de un dataset de entrenamiento propio.

- **Diversidad de autojuego (Fase 7, Bloque C)**: `--opening-plies` (semijugadas
  aleatorias sin búsqueda al principio de cada partida, no registradas),
  `--temperature`/`--temperature-plies` (muestreo por softmax sobre
  `GumbelReport::policy_logits`, no `policy_target`, que puede saturar a un
  *one-hot* exacto — ver ADR 0016 addendum "Bloque C"). Los tres por defecto
  en `0`/`0.0`, el comportamiento de siempre; derivados con tres flujos de
  `tk_agents::Rng` independientes (`mix`/`mix∘mix` sobre la semilla de la
  partida, no XOR) para que activarlos no desplace la secuencia de la
  búsqueda cuando están en su valor por defecto.
- Hilos: **no usa `rayon`** pese a que el plan lo pedía — usa
  `std::thread::scope` con un `AtomicUsize` de reparto y escritura por
  índice en `slots[i]`, el mismo patrón exacto que
  `tk_arena::tournament::run_match`, porque es lo único que garantiza el
  invariante innegociable del repositorio: `--threads 1` y `--threads N`
  producen ficheros `.tkds` byte a byte idénticos (verificado, también con
  red entrenada de verdad, con 1/4/12 hilos).
- `--net <ruta.onnx>` (evaluador `PolicyValueNet`) o `--rollout`
  (`UniformRollout`, sin cargar ningún `.onnx`) son mutuamente excluyentes;
  `--rollout` es el arranque en frío para generar el primer dataset antes de
  que exista cualquier red entrenada.
- **Defecto arreglado al abrir la Fase 6**: `--seed` derivaba la semilla de
  cada partida con `mix(cfg.seed ^ i)`; como el XOR es una biyección, dos
  semillas base que difirieran en menos que el número de partidas recorrían
  el mismo conjunto de partidas, solo permutado a índices distintos — no
  servía para obtener un segundo lote de autojuego independiente con la
  misma red. Corregido a `mix(mix(cfg.seed) ^ i as u64)`, con test de
  regresión (`selfplay.rs`); los datasets generados antes y después de la
  corrección no son comparables a igualdad de semilla. `tk-arena::openings`
  nunca tuvo este problema (siembra con `mix(seed)` sobre un flujo único,
  `openings.rs:14`).
- Dataset (`bins/tk-selfplay/src/dataset.rs`, formato `.tkds`, mismo
  directorio `experiments/datasets/<ruleset>/` que `tk-nnue::dataset` de
  Fase 4 pero formato distinto a propósito): magia `TKSP` de 4 bytes al
  principio (que `tk_nnue::dataset` no lleva, para no confundir los dos
  lectores), cabecera de 29 bytes (magia + versión + `ruleset` + longitudes
  de entrada/política + número de registros + CRC-32) sin cambios de forma
  entre versiones. **Versión 2 desde la Fase 7, Bloque C** (detalle campo a
  campo, política de versiones y las tres opciones nuevas de CLI que la
  motivaron en ADR 0016 addendum 2026-09-18 "Bloque C"): registros de **997**
  bytes, los cinco de la versión 1 (`input: [f32; 237]` de
  `tk_nnue::encoding::encode` + `policy: [f32; 9]` indexada por
  `Move::source()`, con las dos jugadas de un mismo hoyo origen sumadas en la
  misma casilla en el caso `declining` + `result: i16` + `margin: i16` +
  `ply: u16` — `ply` no estaba en D5 original, existe para vigilar la pérdida
  por fase de partida sin rejugar las partidas en Python) más tres campos
  nuevos: `game_id: u32` (partición entrenamiento/validación por partida
  completa, no por posición suelta), `root_value: i16` cuantizado a
  `ROOT_VALUE_SCALE = 10_000.0` (guarda `GumbelReport::best_value` pese al
  nombre — el doc comment del campo en el código es la fuente de verdad, no
  su nombre) y `flags: u8` (siempre `0` hoy; bit 0 reservado para *playout
  cap randomization*, fuera de alcance de la Fase 7). El escritor y el lector
  de prueba de Rust solo entienden la versión 2; el lector de
  `python/az/dataset.py` entiende la 1 y la 2, con un fixture congelado por
  versión en `python/az/tests/fixtures/` para probar la compatibilidad hacia
  atrás contra un artefacto real. Los valores por defecto de las opciones
  nuevas dejan la partida bit a bit igual que antes (verificado por test
  cruzando los dos fixtures).
- `--stats` mide el reparto de tiempo simulación/red antes de optimizar
  nada (brief §6). La inferencia por lotes contra GPU sigue **aplazada**,
  con criterio de reapertura medido dos veces y sin dispararse ninguna:
  con red mínima, 94,5-98,2 % del tiempo dentro de la red pero autojuego
  barato en términos absolutos; con red real entrenada, 31,3 µs/evaluación,
  77 % del tiempo en la red, y una generación completa (18.000 partidas,
  ~2,2 M posiciones, más entrenamiento y arena) en 642-741 s — cabe de sobra.
  El eje de lote natural sería entre partidas, no dentro de una búsqueda
  Gumbel (que evalúa una hoja a la vez); aprovecharlo exige que el árbol
  pueda suspenderse en las hojas, un rediseño que esta fase no necesitó.
- Sin lector Python propio: lo consume `python/az/dataset.py` (más abajo),
  que es su único consumidor real.

### `python/az` (Paso 6, ADR 0016 addendum 2026-09-17)

Proyecto `uv` de entrenamiento, mismo patrón que `python/nnue/` (Fase 4):
`dataset.py` (lector de `.tkds` de autojuego, con ventana de repetición —
`train_val_split_many` corta entrenamiento/validación **por fichero antes de
concatenar**, para que la validación de cada generación no caiga entera en
el dataset más reciente de la ventana), `model.py`
(`PolicyValueMarginNet`, tronco MLP de dos capas ocultas de 256, medido
contra 128 sin ganancia clara), `train_az.py` (pérdida mixta ponderada sobre
las tres cabezas, registro estructurado `<out>.train.json` con pérdida
desagregada por cabeza y por tramo de `ply`), `export.py` (a ONNX,
contrato D3-D4: entrada `"input"` `[batch, 237]`, salidas `"policy"`
`[batch, 9]`/`"value"`/`"margin"` `[batch, 1]`, lote dinámico).

- **Matiz de GPU distinto de `python/nnue`** (ADR 0016 addendum
  2026-09-17): `--device auto` sin CUDA disponible avisa de forma visible y
  **sigue en CPU**, no para con error como `python/nnue/train_nnue.py`. Lo
  que ninguno de los dos tolera es el silencio, no el *fallback*.
- **Desviación de ADR 0016 D2** (addendum "Pasos 6 y 7"): desde la ronda 3
  de la campaña, `--w-result 1.0` hace que la cabeza de valor aprenda el
  **resultado** de la partida, no el margen normalizado que D2 especifica
  para `LeafEval::value` — con el margen como objetivo, esa cabeza recibía
  el 0,04 % del gradiente. El contrato de tipos (`[-1, 1]`, perspectiva de
  quien mueve) no cambia; lo que cambia es qué representa el número.
- Decisiones de la campaña fijadas para quien retome el entrenamiento (no
  repetidas aquí en detalle, ver `experiments/az-training.md`): 64
  simulaciones de autojuego por posición, tronco 256×256, ventana de
  repetición de 2 generaciones (límite de memoria, no de diseño),
  `--epochs 16` con parada temprana.
- `README.md` de este directorio documenta instalación, generación de
  dataset, entrenamiento, exportación y uso con el agente `az`; no se
  repite aquí.

## Fase 6 — Consolidación competitiva (cerrada, ADR 0017, ADR 0018)

Fase 6 cerrada el 2026-09-18, última fase del brief (`PROJECT_BRIEF.md` §5 no
define ninguna posterior). De los seis criterios de aceptación, cuatro se
cumplen con margen (motor TKP sin pérdida de fuerza — con una anomalía de
signo sin explicar del todo; cero faltas por tiempo; tablas del juego real
medidas, generadas y con sonda medida; libro que gana por SPRT tras
corregir una causa raíz ajena al propio libro), uno no se cumple (el gestor
de tiempo nuevo no gana por SPRT, se revierte al trivial) y uno queda
incompleto por límites de la plataforma externa usada como ancla manual, no
del proyecto. Detalle completo, cifras y hallazgos que condicionan tocar
este código después en `docs/plans/fase-6.md` §Cierre; cifras en
`experiments/ELO.md` (secciones "Fase 6 —…" y "Fase 6 — Cierre"). Las tres
secciones siguientes (`tk-book`, la opción `NetFile` de `tk-engine`,
`bins/tk-play`) y las partes ya integradas en las secciones de `tk-search`,
`tk-tablebase` y `tk-arena`/`tk-protocol` de más arriba cubren la estructura
del código; esta nota cubre solo el estado de la fase.

## `tk-book`, `bins/tk-tools book`, `bins/tk-engine` (`BookFile`), `ab`/`az` (`book=`) (Fase 6, ADR 0018)

Libro de aperturas. Depende solo de `tk-core` (mismo criterio que
`tk-tablebase` y `tk-nnue`, ADR 0018 D1): la construcción *best-first* con un
agente real vive en `bins/tk-tools` (`book build`, más abajo), que sí puede
depender de todo; este crate solo sabe guardar y consultar lo que esa
construcción produjo.

- `format`: `Header` (versión, `RulesetTag`, `max_ply`, número de entradas,
  checksum CRC-32), `Entry` (clave Zobrist `u64`, `tk_core::Move` empaquetada,
  `weight: i16`), `ENTRY_LEN = 11` bytes, `HEADER_LEN = 21` bytes,
  `read_book`/`write_book` — mismo patrón de fichero binario propio que
  `tk-tablebase::format` y `tk-nnue::dataset` (cabecera de longitud fija +
  cuerpo con CRC-32 propio, sin `serde`). `write_book` ordena una copia local
  por clave Zobrist (empates por `weight` descendente) antes de escribir, así
  que el fichero en disco siempre admite búsqueda binaria sin importar el
  orden de construcción.
- `book::Book`: vista en memoria lista para consultar — `Book::load`/
  `Book::save` (fichero), `Book::from_entries` (en memoria, mismo orden que
  `write_book` para que la consulta se comporte igual recién construido que
  recién cargado), `Book::moves(key) -> &[Entry]` (búsqueda binaria por clave
  Zobrist más un barrido lineal de las pocas entradas que comparten posición,
  no un barrido lineal del libro entero), `Book::entries()` (todo el
  contenido, en orden de fichero, lo usa `book stat` para resumir sin
  rederivar los límites de cada posición a mano).
- `weight` es un margen con signo, misma escala que `tk_core::Score` (más alto
  es mejor para quien mueve), no una probabilidad: `Book::moves` devuelve
  todas las entradas de una posición tal cual están, y convertirlas en una
  elección aleatoria ponderada es cosa de quien consulta — mismo reparto de
  responsabilidad que `tk-tablebase`/`tk-nnue`.
- `choice`: `shares`/`probabilities(entries, temperature_stones) -> Vec<u32>`/
  `Vec<f64>`, la aritmética de pesos a probabilidades (*softmax* sobre
  `Entry::weight`), y las dos temperaturas con nombre,
  `DEFAULT_TEMPERATURE_STONES = 0.25` (la medida, la que pasó el SPRT) y
  `VARIED_TEMPERATURE_STONES` (para quien quiera variedad explícita). Vive
  aquí, no en `tk-agents`, desde el addendum de ADR 0018 (2026-09-18): el
  explorador de libro de `bins/tk-play` **no puede depender de `tk-agents`**
  sin arrastrar `tk-search`/`tk-net`/`ort`, así que la aritmética que decide
  "cuán probable era esta jugada" vive donde la puedan leer sin duplicarla
  tanto el agente que juega como la pantalla que explica — un explicador con
  su propia copia de la fórmula podría desmentir a lo que explica.
- Ruta real de los ficheros: `data/books/*.tkb` (no `experiments/books/`,
  que no existe; extensión `.tkb`, no `.tkbk`), no versionados por defecto
  (mismo criterio que tablas de finales y datasets — se regeneran con `book
  build`, no se commitean), con una excepción: el libro del campeón,
  `data/books/kazakh-az-gen7-book-fixed.tkb`, sí está versionado desde la
  Fase 6, para que un clon pueda usar el nivel con libro sin construir uno.
  No están agrupados por reglamento en el
  directorio: un libro no es específico de un reglamento en su ruta, aunque
  su cabecera sí declara el suyo (`bins/tk-play/src/discovery.rs`).
- `bins/tk-tools book build`: expansión *best-first* del árbol desde la
  posición inicial, con un agente real (misma sintaxis de `AgentSpec` que
  `tk-arena-cli --agent`, típicamente `az:net=<ruta.onnx>` o `ab:depth=N`) y
  presupuesto fijo por posición (`--tc`, misma sintaxis que
  `tk-arena-cli --tc`). Cola de prioridad (`BinaryHeap`) ordenada por la
  evaluación de cada posición desde la perspectiva de quien mueve ahí: una
  posición fuerte para su propio mover es una rama que cualquiera de los dos
  bandos jugaría de verdad, así que se explora antes. Por posición no
  terminal ni ya visitada (por clave Zobrist) con `ply < --depth`: cada
  jugada legal se puntúa buscando la posición resultante (o, si esa posición
  ya es terminal, con `tk_eval::terminal_score` exacto, sin buscar), se
  quedan las `--moves-per-position` mejores **expandidas** (sus posiciones
  resultantes vuelven a la cola si no exceden `--depth`); `--save-per-position`
  (ADR 0018 addendum 2026-09-18, por defecto igual a `--moves-per-position`,
  el comportamiento de siempre) decide cuántas de las nueve jugadas legales
  ya puntuadas de cada posición se **guardan** como entradas del libro —
  guardar más es casi gratis (todas se puntuaron igual para decidir cuáles
  expandir) y permite consultar después qué le pareció al motor una jugada
  que no era su favorita, pregunta que un libro que solo guarda sus
  favoritas no puede contestar. Un libro con `--save-per-position` distinto
  de `--moves-per-position` reparte la probabilidad sobre un conjunto de
  jugadas distinto, así que es un libro distinto del medido por SPRT, no un
  simple superconjunto equivalente. Escribe con `tk_book::write_book`.
- `bins/tk-tools book stat`: recuento de posiciones distintas y entradas
  totales, profundidad máxima, y las jugadas registradas para la posición
  inicial del reglamento del propio libro, con su peso.
- `crates/tk-agents::book::pick`/`pick_with_temperature(entries, rng,
  temperature_stones) -> Move`: la mitad de la elección aleatoria ponderada
  que necesita un RNG (la aritmética de pesos a probabilidades es
  `tk_book::shares`, ver arriba) — el peso más bajo del grupo conserva
  siempre una fracción de probabilidad no nula (nunca cero). La usan
  `AbAgent`/`AzAgent` cuando un libro cargado cubre la
  posición que se les pide elegir.
- `crates/tk-agents`: `ab`/`ab-classic`/`ab-nnue` y `az`/`gumbel-az` aceptan
  el parámetro opcional `book=<ruta>` (`AbAgent::with_book`/
  `AzAgent::with_book`), mismo criterio de fallo rápido en construcción que
  `tb=`/`nnue=`/`net=`: si la posición pedida está cubierta, el agente juega
  una jugada del libro sin buscar en absoluto. `AbAgent::with_book` recibe
  además una semilla propia para su RNG del libro (independiente de la
  semilla de búsqueda); `AzAgent::with_book` reutiliza el RNG del propio
  agente. `Agent::new_game` reinicia ese RNG desde la semilla guardada, para
  que la misma semilla reproduzca siempre la misma secuencia de elecciones
  del libro en una partida nueva.
- `bins/tk-engine` gana la opción TKP `BookFile` (ADR 0018, Fase 6 Paso 6):
  se antepone a los dos caminos de búsqueda (clásico y `NetFile`, ver más
  abajo) — una posición cubierta por el libro se juega directamente,
  independientemente de si `NetFile` está activo o no. Vacía por defecto, sin
  efecto observable sobre el comportamiento anterior a esta opción. Dos
  opciones más, ambas con su valor por defecto igual al medido por SPRT
  (ADR 0018, addendum 2026-09-18): `BookSeed` (antes una constante cableada;
  ahora una configuración distinta juega una apertura distinta) y
  `BookTemperature` (ensancha la elección hacia jugadas que el motor
  considera peores; por defecto `tk_book::DEFAULT_TEMPERATURE_STONES`). El
  defecto no cambia sin una medición nueva que lo respalde (brief §7.1).

## `bins/tk-engine`: opción `NetFile` (Fase 6, ADR 0017)

`bins/tk-engine` gana la opción TKP `NetFile` (string, vacía por defecto):
con valor, el motor construye y juega con el agente Gumbel AlphaZero de
`tk-agents` (`az:net=<ruta>`) en vez del `Searcher` alfa-beta clásico; vacía,
el motor se comporta exactamente como antes de que la opción existiera.
`NetFile` tiene prioridad exclusiva solo sobre `EvalFile`/`NnueFile`: esas dos
opciones siguen siendo aceptadas y se siguen aplicando al `Searcher` interno,
pero no afectan a lo que el motor juega de verdad mientras `NetFile` tenga
valor (los dos evaluadores del `Searcher` clásico son excluyentes con el
agente de red, no se combinan). `TbPath`/`BookFile` son distintos: no son
exclusivos con `NetFile`, se combinan con él — `bins/tk-engine/src/main.rs`
reconstruye el agente de red (`build_net_agent`) con la tabla de finales y el
libro que estén cargados en ese momento cada vez que `NetFile`, `TbPath` o
`BookFile` cambian, en cualquier orden en que lleguen esos tres `setoption`
(TKP no garantiza ninguno). Si la red no carga, el motor falla con el error
real (`NetError`/`BuildError`) en vez de degradar en silencio a alfa-beta —
mismo criterio que `net=` en el agente `az` y que `tb=`/`nnue=`.

Consecuencia aceptada de esta opción (ADR 0017 D3): `bins/tk-engine` pasa a
depender de `tk-agents` como dependencia normal, no solo de desarrollo, y por
tanto arrastra transitivamente `tk-net` y `ort` (ONNX Runtime) al binario del
motor. No es la primera vez que esa dependencia nativa sale de `tk-net` hacia
un binario: desde la Fase 5, `bins/tk-selfplay` ya depende de `tk-net`
directamente, y `tk-arena-cli`/`tk-tools` ya la arrastran vía `tk-agents`
(`AzAgent`). Con `bins/tk-engine` son cuatro de los seis binarios del
workspace los que enlazan ONNX Runtime hoy; los dos que no lo hacen son
`bins/tk-play` y `bins/tk-tbgen` (ninguno depende de `tk-agents` ni de
`tk-net`). Con `NetFile` vacío, el comportamiento del motor no cambia; se
documenta como riesgo (con una *feature* de Cargo para compilar sin la rama
de red como salida posible, no implementada) en `docs/plans/fase-6.md`.

## `bins/tk-play` (Fase 6 Paso 6)

Interfaz mínima para jugar contra el motor, para analizar una partida propia
ya jugada, y para servir un tablero jugable en el navegador (`serve`, tarea
posterior a `play`/`analyse` dentro de la misma Fase 6 Paso 6). Sin ninguna
dependencia nueva de terceros más allá de `clap` (ya usada en el resto del
workspace) y del propio servidor HTTP, escrito a mano: ni interfaz gráfica de
escritorio ni de terminal (`ratatui`/`crossterm` descartados), ni framework
web (`axum`/`actix` descartados también). Depende de `tk-core`, `tk-protocol`
y `tk-book`: habla TKP con `tk-engine` (o cualquier motor TKP) como proceso
externo vía `tk_protocol::ProcessAgent`, sin duplicar lógica de juego ni de
búsqueda — la legalidad, el tuzdik y la terminación vienen siempre de
`tk_core::Game`, la jugada del motor viene siempre de `ProcessAgent`;
`tk-book` es para que el explorador de libro de `serve` pueda leer y mostrar
un `.tkb` sin arrastrar `tk-agents`/`tk-net`/`ort`.

- `play`: partida completa entre Gonza (por `stdin`/`stdout`) y un motor TKP,
  con control de reloj (`--tc movetime=<ms>[+<gracia>]` o
  `--tc clock=<base_ms>[+<inc_ms>]`; `nodes=`/`depth=` se rechazan aquí
  porque no tiene sentido un reloj de partida real con ellos, ver
  `docs/cli.md`) y guardado de la partida terminada en `.tkn`
  (`tk_core::Game::to_tkn`). Reconoce `resign`/`quit` como rendición.
- `analyse`: recorre un `.tkn` propio jugada a jugada, preguntando al motor
  qué prefiere en cada posición (`--tc movetime=`/`nodes=`/`depth=`; un
  `clock=<base>` se trata como un `movetime=<base>` plano por posición, sin
  incremento, porque no hay un reloj corriendo entre análisis
  independientes) y marca con "revisar" las jugadas donde la jugada realmente
  jugada difiere de la preferida por el motor y el "swing" (`V_i + V_{i+1}`,
  el margen que la jugada jugada le regaló al rival más allá de lo
  inevitable) supera `--threshold` piedras.
- `serve`: tablero jugable en el navegador, versión gráfica de `play`. Un
  `std::net::TcpListener` HTTP/1.1 propio (`http.rs`, sin framework), que
  escucha **solo en `127.0.0.1`** (nunca `0.0.0.0`: herramienta de una sola
  persona, no un servicio) en el puerto de `--port` (`8080` por defecto; `0`
  elige un puerto libre y lo imprime por `stdout` junto con la URL). Sirve una
  página embebida en el binario (`web/index.html` + `app.css` + módulos ES en
  `web/js/`, todos `include_str!`, sin CDN ni bundler: funciona sin red) que
  habla con el proceso por una API JSON hecha a mano (`api.rs`/`json.rs`)
  sobre `session::Session` (una partida a la vez, sin concurrencia). La
  página ofrece tablero jugable, barra de evaluación, historial de jugadas,
  pista (`/api/hint`), rendirse (`/api/resign`), descarga de la partida en
  `.tkn` (`/api/tkn`), un explorador del libro de aperturas cargado
  (`book_view.rs`, `/api/book`) y un modo de "sesión externa" para registrar a
  mano una partida jugada fuera del motor (`session.rs`). **La búsqueda ya no
  bloquea el servidor mientras piensa (Fase 7)**: `Session::start_thinking`
  lanza un hilo de trabajo dedicado (`spawn_thinking_worker`) y vuelve al
  momento; `POST /api/thinking/poll`, llamado en bucle desde la página,
  consulta el progreso (incluida la política de la red vía `Info::policy`,
  ver la sección de `tk-protocol` más arriba) y `POST /api/thinking/cancel`
  lo aborta de verdad — no solo deja de esperarlo, `search_gumbel_watched`
  corta la búsqueda en curso. Esto **revisa una decisión de la Fase 6**
  (`bins/tk-play` §"Fase 6 Paso 6"): un `go` de hasta 10 s ejecutándose
  *dentro* de la petición HTTP bloqueaba cualquier otra, incluida
  `GET /api/state`, mientras pensaba. El bucle de aceptación de conexiones
  (`serve.rs`) sigue siendo estrictamente secuencial, una conexión detrás de
  otra en el mismo hilo — el invariante que aquella decisión de la Fase 6
  protegía —, pero ahora se cumple **mejor**, no peor: como ninguna petición
  se eterniza dentro de una búsqueda, la cola de conexiones nunca se atasca
  detrás de un `go` largo. El descubrimiento de
  qué redes/NNUE/tablas/libros hay disponibles para ofrecer en la interfaz
  (`discovery.rs`) escanea `experiments/nets/<ruleset>/`,
  `experiments/tablebases/<ruleset>/` y `data/books/*.tkb` a partir de
  `std::env::current_dir()` — sin flag para cambiar la raíz, así que hay que
  lanzar `tk-play serve` desde la raíz del repositorio.
- `board`/`engine`/`tc`: módulos de apoyo comunes a `play`/`analyse` — render
  de tablero en texto, arranque del proceso motor (reutiliza
  `ProcessAgent::from_params` con los mismos parámetros `cmd=`/`args=`/
  `timeout=` más cualquier `--opt Name=Value` como `setoption`, igual que
  `tkp:` en `tk-arena-cli`) y parseo de `--tc` en la misma sintaxis que
  `tk-arena-cli` (reimplementado en vez de reutilizar `tk_arena::TimeControl`,
  para no arrastrar `tk-agents`/`tk-net`/`ort` a este binario solo por
  parsear una opción de línea de órdenes). `api`/`book_view`/`discovery`/
  `gains`/`http`/`json`/`serve`/`session` y `web/` son propios de `serve`, ver
  arriba. El presupuesto por
  jugada bajo reloj sale de `clock_budget_trivial` (ADR 0013), **el mismo
  gestor que usan por defecto `crates/tk-protocol/src/server.rs` y
  `tk_arena::referee::ClockManager`**. No el adaptativo de ADR 0017 D5: los dos
  se enfrentaron directamente por SPRT, mismo agente a los dos lados, y el
  adaptativo no se distinguió del trivial (−2,2 Elo [−23,0, +18,6], sin
  decisión, `experiments/ELO.md` §"Fase 6 — Paso 2 (repetición)"), así que el
  trivial siguió siendo el defecto en todas partes y `tk-play` lo sigue aquí
  también. `tk-play` **no** ofrece elegir gestor, a diferencia de la arena: es
  una herramienta interactiva para jugar, no un banco de medición, y el caso de
  uso que justifica el selector —comparar o recalibrar— vive en
  `tk-arena-cli`.
