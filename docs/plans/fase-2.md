# Plan de la Fase 2 — Motor clásico de búsqueda

Referencia: `PROJECT_BRIEF.md` §5 Fase 2, §4.3 (protocolo TKP), §7 (metodología). ADR que la justifican (a escribir en el prerrequisito): 0011 (arquitectura de búsqueda), 0012 (evaluación por rasgos, fichero de pesos y resolución de Q3), 0013 (protocolo TKP y motores externos). Fases 0 y 1 cerradas en `docs/plans/fase-0.md` y `docs/plans/fase-1.md`.

## Objetivo

Un motor alfa-beta serio (`ab-classic`) que sea el suelo de fuerza del proyecto: profundización iterativa con PVS, tabla de transposición, ordenación de jugadas y una evaluación por rasgos con pesos ajustables desde fichero. Al terminar, el motor supera a `greedy-eval` por más de 400 Elo, cada profundidad adicional aporta Elo medible, corre a más de 2 M nodos/s por núcleo, habla TKP por entrada/salida estándar, resuelve Bestemshi y se ha medido contra un ancla externa a igualdad de tiempo (el rival previsto, Fairy-Stockfish, se sustituyó — ver §Desviaciones).

## Alcance

**Entra:**

- `crates/tk-eval` reescrito: rasgos de `docs/evaluation-features.md` (a crear), `Weights` completo, carga de pesos desde fichero (`experiments/configs/eval-*.yaml`, subconjunto plano de YAML `clave: valor`, parser propio).
- `crates/tk-search`: profundización iterativa, ventanas de aspiración, PVS fail-soft, tabla de transposición (reemplazo por profundidad y edad), ordenación (jugada de TT, ganancia de captura/tuzdik, killers, historial), extensión de dominio (cadenas de captura y amenazas de tuzdik), MTD(f) como alternativa medible, gestión de `Budget` (tiempo/nodos/profundidad) e informe `info` por iteración.
- `crates/tk-agents`: agente `ab` (alias `ab-classic`) construido desde `AgentSpec` (`ab:depth=…,hash=…,eval=…`).
- `crates/tk-protocol`: parser/serializador del protocolo TKP (servidor y cliente), `ProcessAgent` (cualquier binario que hable TKP como `Agent` de la arena) y adaptador UCI para Fairy-Stockfish.
- `bins/tk-engine`: binario del motor (TKP por stdin/stdout).
- `tk-arena`: control de tiempo con reloj e incremento (`--tc clock=base+inc`, necesario para `go wtime … btime …`) y agentes externos (`tkp:cmd=…`, `fairy:cmd=…`).
- `bins/tk-tools solve`: resolución exacta de Bestemshi con la búsqueda.
- `docs/evaluation-features.md`, `docs/tkp-protocol.md`, `experiments/configs/`, `experiments/ELO.md` (escalera y resultados negativos), `benches/` (nps, evaluación, TT).

**No entra:** tablas de finales (Fase 3; la búsqueda deja el punto de sonda previsto, sin implementar), NNUE (Fase 4), MCTS (Fase 5), libro de aperturas y ajuste bajo controles oficiales (Fase 6), ligaduras Python. Tampoco la heurística de jugada nula: el brief la prohíbe expresamente para este juego (ceder el turno puede ser ventajoso), y no se implementa ni "para medir".

## Prerrequisitos

Ninguno nuevo en el núcleo. Dependencias: ninguna nueva en producción (parser de pesos y de protocolo propios; `std::process` para los motores externos; `clap` ya está en el workspace). El binario de Fairy-Stockfish es software de terceros que **Gonza descarga a mano** y cuya ruta se pasa por opción; el repo no lo incluye ni lo descarga.

## Decisiones consultadas (CLAUDE.md §Reglas de trabajo) — aprobadas 2026-09-13

- **D1 — Crates y grafo de dependencias.** `tk-core ← tk-eval ← tk-search ← tk-agents ← tk-arena ← tk-arena-cli`; `tk-protocol` depende solo de `tk-core` (tipos, parser, `ProcessAgent`); `tk-engine` depende de `tk-protocol` y `tk-agents`; `tk-arena` depende de `tk-protocol` para los agentes externos. Sin ciclos, todo hacia abajo. Alternativa descartada: meter la búsqueda en `tk-agents` (mezclaría motor y registro).
- **D2 — Algoritmo principal: PVS fail-soft** sobre profundización iterativa con ventanas de aspiración. **MTD(f)** se implementa como alternativa en el Paso 5 y se compara por SPRT a nodos fijos; se queda la que gane y la otra permanece tras una opción para futuras medidas. **Jugada nula: no**, por el brief.
- **D3 — Tabla de transposición**: vector de entradas de 16 bytes (`key: u64`, `score: i16`, `eval: i16`, `depth: u8`, `bound: u8` (exacta/inferior/superior), `mv: u8`, `age: u8`), tamaño en MB redondeado a potencia de dos, un cubo de 4 entradas por índice (se mide frente a una entrada por índice), reemplazo: misma clave > menor profundidad > edad antigua. Se indexa por `Position::zobrist()` (incluye kazanes, ADR 0004). El `ply` no está en la clave: dos posiciones iguales a distinta distancia de `max_plies` comparten entrada; imprecisión conocida y aceptada, documentada en el ADR 0011 (solo afecta a partidas que rozan las 500 semijugadas).
- **D4 — `Score` terminal y Q3.** El valor de una posición terminal es `Outcome::margin` tal como lo calcula el núcleo: al alcanzar el umbral, kazanes tal cual, **sin repartir** las piedras que quedan en el tablero. Razón: es exactamente el resultado que registra la arena y que mide el Elo; valorar otra cosa desalinearía la búsqueda de lo que se optimiza. Q3 se cierra así para la Fase 2 en el ADR 0012 (la Fase 3 podrá reabrirla si las tablas de finales lo necesitan). No hay corrección por distancia al final (los `Score` son márgenes de piedras acotados, no "mates"); si se observa que el motor pospone victorias ganadas, se mide una penalización de 1 centésima por semijugada.
- **D5 — Rasgos de evaluación** (brief §5 Fase 2), todos lineales con peso `i16` en centésimas de piedra, simétricos y calculados en O(18) sin asignación: diferencia de kazanes; piedras propias en juego; tuzdik propio/rival con **peso por hoyo** (9 pesos cada uno; el brief documenta la jerarquía 5-6-7 > 3-4 > 2-8 > 1 y Toguz Arena discrepa: se resuelve midiendo, Paso 9); paridad de cada hoyo rival (impar = objetivo); movilidad (jugadas legales propias − rivales); proximidad al atsyrau del rival (piedras rivales en juego por debajo de un umbral); piedras en tránsito (en los últimos hoyos de la fila propia); hoyos rivales grandes (≥ umbral). Los pesos por defecto se fijan a mano y se ajustan por SPRT; el ajuste automático (Texel/SPSA) no entra en esta fase salvo que sobre tiempo.
- **D6 — Fichero de pesos sin `serde`**: formato plano `clave: valor` con comentarios `#` (subconjunto de YAML, así los ficheros de `experiments/configs/*.yaml` cumplen la brief §7.6 y son legibles por cualquier herramienta YAML). Parser de ~40 líneas en `tk-eval`. Mismo criterio que D3 de la Fase 1; si la Fase 4 necesita YAML anidado, se añade `serde` entonces con ADR.
- **D7 — Protocolo TKP** según brief §4.3 más tres comandos que UCI demostró imprescindibles para un árbitro externo: `isready`/`readyok` (sincronización), `stop` (aborta la búsqueda y fuerza `bestmove`) y `setoption name … value …`. Las jugadas van en la notación de `tk-core` (`docs/notation.md`). `go wtime/btime/winc/binc` lo convierte el motor en un `Budget::time` con un gestor de tiempo trivial (`restante / 20 + incremento / 2`, con margen); `Budget` de `tk-core` **no cambia**. La búsqueda corre en un hilo aparte para poder atender `stop`/`quit` mientras piensa.
- **D8 — Adaptador de Fairy-Stockfish**: cliente UCI (`uci`, `setoption name UCI_Variant value togyzkumalak`, `position fen … moves …`, `go movetime …`) con traducción de jugadas y de FEN entre ambos formatos. Requiere investigar (Paso 7, `rules-researcher`) la notación de jugada y el FEN que usa el fork de Mind-Sports-Games y comprobar que sus reglas coinciden con `Ruleset::kazakh()` (tuzdik obligatorio, captura de las 3 piedras, umbral, límite de jugadas). Cualquier discrepancia de reglas va a `docs/rules-open-questions.md`, no se parchea en el adaptador.
- **D9 — Resolver Bestemshi** con la propia búsqueda (`tk-tools solve`): profundidad ilimitada, TT grande, ventana completa, informe del valor exacto y la variante principal. Si el espacio de estados no cabe (Kalah(6,4) necesitó bases de finales), se documenta hasta qué profundidad/tiempo se llegó y el criterio pasa a verificarse con el análisis retrógrado de la Fase 3, como prevé el propio brief.

## Pasos

Cada paso termina con fmt, clippy `-D warnings`, tests verdes y un commit convencional. Toda mejora de fuerza entra por SPRT a nodos fijos (`elo0 = 0`, `elo1 = 5`) y se confirma a tiempo fijo; los negativos se anotan igual en `experiments/ELO.md` (brief §7.1).

### Paso 0 — Plan y ADR (`docs:`)

- Este plan; ADR 0011 (búsqueda: PVS, TT, ordenación, extensión, sin jugada nula, MTD(f) como alternativa), 0012 (evaluación por rasgos, fichero de pesos, cierre de Q3 para la Fase 2), 0013 (TKP y motores externos). Actualizar `docs/adr/README.md` y `docs/rules-open-questions.md` (Q3).

### Paso 1 — Evaluación por rasgos (`feat(eval):`)

- `tk-eval`: `Weights` completo con `Default`, `Weights::from_yaml(&str)` / `load(path)`, `evaluate` con los rasgos de D5, `terminal_score` sin cambios. `docs/evaluation-features.md` con la definición exacta de cada rasgo, su rango y su peso por defecto. `experiments/configs/eval-default.yaml` con los valores por defecto (el fichero y `Default` deben coincidir: test).
- Tests: simetría (`evaluate(pos) == -evaluate(espejo)`), cada rasgo aislado en una posición de pizarra, parser (comentarios, claves desconocidas → error, valores fuera de rango → error), `Default == from_yaml(eval-default.yaml)`.
- Bench `criterion`: evaluación de la posición inicial y de una posición media (objetivo: < 100 ns).

### Paso 2 — Búsqueda (`feat(search):`)

- `tk-search`: `Searcher { tt, killers, history, stats }`, `search(&Position, &Ruleset, &Weights, Budget, &mut dyn FnMut(&Iteration)) -> AgentReport`. PVS fail-soft, profundización iterativa, aspiración (±50 centésimas, reapertura exponencial), TT según D3, ordenación según D4/ADR 0011, control de `Budget` (comprobación de tiempo cada 1.024 nodos, nodos exactos, profundidad), parada limpia devolviendo la mejor jugada de la última iteración completa. Sin extensión ni MTD(f) todavía.
- Tests: profundidad 1 elige la captura mayor (misma decisión que `greedy-capture` en las 100 primeras aperturas aleatorias); encuentra una victoria forzada en 3 semijugadas en una posición de pizarra; determinismo (misma posición y presupuesto → mismo informe); `Budget::nodes(n)` no se supera; `Budget::depth(d)` produce `depth == d`; con TT vacía y llena a la misma profundidad el valor de la raíz coincide en 50 posiciones aleatorias (la TT solo puede cambiar el valor por injerto; se comprueba a profundidad ≤ 4 con ventana completa); la PV es legal y su última posición evalúa al `score` informado; hash muy pequeño (1 MB) sigue funcionando.

### Paso 3 — Agente `ab` y escalera (`feat(agents):`, `test:`)

- `tk-agents`: `AbAgent` (`ab:depth=D,hash=MB,eval=ruta`), `new_game` limpia TT y killers (envejece la TT entre jugadas de una misma partida). Registrar en `AGENT_NAMES`.
- Criterio 2: `ab:depth=4` (o el presupuesto por nodos equivalente) contra `greedy-eval`, ≥ 1.000 pares → `experiments/ELO.md`.
- Criterio 3: escalera de profundidad `ab:depth=n` contra `ab:depth=n-1`, `n = 2..8`, ≥ 500 pares cada una, todas con Elo positivo y significativo → `experiments/ELO.md` (§"Criterio 3 (escalera de profundidad, n vs n−1)").

### Paso 4 — Rendimiento (`perf:`)

- Bench `criterion` de nodos/s a profundidad fija en 10 posiciones (`benches/search.rs`), perfil con `perf-optimizer`: evaluación, generación ordenada, TT (fallos de caché), `make_move`/`unmake_move`. Objetivo: > 2 M nodos/s por núcleo en el juego completo; resultados en `benches/RESULTS.md`.

### Paso 5 — Extensión de dominio y MTD(f) (`feat(search):` + `experiments/ELO.md`)

- Extensión: +1 semijugada cuando la jugada captura ≥ `k` piedras o crea tuzdik, y cuando el rival tiene una captura ≥ `k` disponible; con tope de profundidad total. Parámetros por `AgentSpec`. SPRT a nodos fijos contra el motor sin extensión; si no pasa, se deja desactivada por defecto y se anota.
- MTD(f) tras una opción (`algo=pvs|mtdf`), misma TT; SPRT a nodos fijos. Se queda la ganadora por defecto.
- Killers/historial: SPRT de cada componente de ordenación (activar/desactivar) para comprobar que cada uno aporta; los que no aporten se eliminan, no se dejan "por si acaso".

### Paso 6 — Protocolo TKP y motor (`feat(protocol):`, `feat(engine):`)

- `tk-protocol`: `Command`/`Response` (parse y `Display`), sin E/S; `server::run(reader, writer, factory)` para el motor; `client::ProcessAgent::spawn(cmd, args, options) -> impl Agent` (arranque, `tkp`/`tkpok`, `newgame`, `position tkfen … moves …`, `go`, lectura de `info`/`bestmove`, `quit` en `Drop`, tiempo de espera y `Forfeit::Crash` si el proceso muere). `docs/tkp-protocol.md`.
- `bins/tk-engine`: bucle TKP con la búsqueda en un hilo y bandera atómica de parada; opciones `Ruleset`, `Hash`, `EvalFile`, `Threads=1` (reservada).
- `tk-arena`: `TimeControl::Clock { base, inc }` (reloj por jugador, `go wtime … btime … winc … binc …`; para agentes internos se traduce en `Budget::time` con el mismo gestor trivial), agentes `tkp:cmd=…,args=…`.
- Tests: ida y vuelta de todos los comandos; una partida `tk-engine` vs `ab` interno a profundidad fija produce jugadas idénticas a `ab` vs `ab` (misma búsqueda, mismo resultado); el motor responde `readyok` mientras busca; `stop` devuelve `bestmove` en < 50 ms; proceso que muere → `Forfeit::Crash`.

### Paso 7 — Fairy-Stockfish (`feat(protocol):` + `experiments/ELO.md`)

- `rules-researcher`: notación de jugada, FEN y reglas del variant `togyzkumalak` del fork de Mind-Sports-Games (`variants.ini`, código fuente); diferencias con `Ruleset::kazakh()` → `docs/rules-open-questions.md`.
- `tk-protocol::fairy`: adaptador UCI (`fairy:cmd=ruta`), traducción de jugadas y de posición, test de ida y vuelta con casos fijos extraídos de la investigación (sin ejecutar el binario en CI).
- Criterio 5: `ab` vs Fairy-Stockfish a igualdad de tiempo (`movetime` 100 ms, 500 ms y 1 s; ≥ 200 pares por control), resultado en `experiments/ELO.md` pase o no pase. Si no gana, la fase **no** se cierra: se abre una lista de trabajo (evaluación, ordenación, extensión, velocidad) y se itera con SPRT hasta ganar, como exige el brief.

### Paso 8 — Resolver Bestemshi (`feat(tools):`, `test:`)

- `tk-tools solve --ruleset bestemshi --hash MB [--tkfen …]`: búsqueda a profundidad ilimitada con ventana completa, imprime valor exacto, variante principal, nodos y tiempo. Criterio 1: valor de la posición inicial anotado en `experiments/results/fase2-bestemshi-solve.json` y en `docs/plans/fase-2.md` §Cierre; se verificará contra la Fase 3. Si no termina en tiempo razonable (< 1 h, < 8 GB), se documenta la profundidad alcanzada (D9).

### Paso 9 — Ajuste de evaluación (`experiments/ELO.md`)

- Valor del tuzdik por hoyo: tres juegos de pesos (jerarquía de maestros 5-6-7 > 3-4 > 2-8 > 1; "hoyo 3 óptimo" de Toguz Arena; uniforme) en SPRT a nodos fijos, tres a tres. Movilidad y paridad: activar/desactivar por SPRT. Cada resultado, positivo o negativo, con su configuración en `experiments/configs/` y su entrada en `ELO.md`.

### Paso 9b — Ajuste automático de pesos: Texel y SPSA (`feat(eval):`, `feat(tools):` + `experiments/ELO.md`) — añadido 2026-09-13, aprobado por Gonza

Sustituye el "salvo que sobre tiempo" de D5: el ajuste de uno en uno por SPRT es lento y no ve interacciones entre pesos.

- **Rasgos exportables** (`tk-eval`): `features(pos, rs, &Weights) -> Features` con `evaluate == Σ peso·rasgo` exacto (test en posiciones aleatorias). Los umbrales enteros (`atsyrau_threshold`, `big_pit_threshold`, `transit_pits`) no son pesos lineales: definen los rasgos y se barren en rejilla.
- **Datos** (`tk-tools dataset`): partidas TKN de autojuego `ab` con aperturas aleatorias; de cada posición tras la apertura, búsqueda corta y **hoja de la PV** (la posición "tranquila" cuya evaluación estática es el valor de la búsqueda); CSV con resultado (1/½/0) y margen desde el lado que mueve en la hoja, y los rasgos.
- **Texel** (`python/tuning/`, uv): regresión logística `σ(K·eval)` contra el resultado; primero `K` con los pesos actuales, luego todos los pesos con L-BFGS, `kazan = 100` fijo como escala, redondeo a `i16`. Salida `experiments/configs/eval-texel-*.yaml`.
- **SPSA** (`python/tuning/spsa.py`): parte de los pesos de Texel y optimiza Elo con `tk-arena-cli match` a nodos fijos (θ⁺ contra θ⁻ por iteración); salida `experiments/configs/eval-spsa-*.yaml` y traza de la convergencia.
- **Validación**: SPRT a nodos fijos y confirmación a tiempo fijo contra los pesos por defecto vigentes; solo si pasa se cambian `Weights::default()` y `eval-default.yaml`. Addendum al ADR 0012.

### Paso 10 — Documentación y cierre (`docs:`)

- `README.md` (motor, TKP, `solve`, Fairy-Stockfish), `CLAUDE.md` (estado, comandos, arquitectura de `tk-eval`, `tk-search`, `tk-protocol`, `tk-engine`), `docs/adr/README.md`, addenda a 0011–0013 si algo se desvió, `benches/RESULTS.md`, `docs/plans/fase-2.md` §Cierre con la tabla de criterios y commits.

## Criterios de aceptación (mapa)

| # | Criterio del brief | Dónde se comprueba |
| --- | --- | --- |
| 1 | Resuelve Bestemshi (coincidirá con la Fase 3) | Paso 8, `experiments/results/fase2-bestemshi-solve.json` |
| 2 | > 400 Elo sobre `greedy-eval` | Paso 3, `experiments/ELO.md` |
| 3 | Cada profundidad aporta Elo medible (n vs n−1) | Paso 3, `experiments/ELO.md` §"Criterio 3 (escalera de profundidad, n vs n−1)" |
| 4 | > 2 M nodos/s por núcleo en el juego completo | Paso 4, `benches/RESULTS.md` |
| 5 | Gana a un ancla externa a igualdad de tiempo (Fairy-Stockfish sustituido, ver §Desviaciones) | Paso 7, `experiments/ELO.md` |
| — | Protocolo TKP documentado y motor que lo habla (brief §4.3) | Paso 6, `docs/tkp-protocol.md`, `bins/tk-engine/tests/engine.rs`, `bins/tk-engine/tests/arena.rs` |

## Riesgos

- **Fairy-Stockfish no gana a la primera.** Es el criterio más duro y el brief lo trata como trabajo pendiente, no como bloqueo del plan: la fase queda abierta hasta ganar. Mitigación: los pasos 3–5 y 9 miden componentes uno a uno, así se sabe dónde invertir.
- **Reglas de Fairy-Stockfish distintas de las nuestras** (límite de jugadas, tuzdik opcional, reparto al terminar). Un motor que juega con otras reglas invalida la medición. Mitigación: Paso 7 empieza por la investigación; las discrepancias van a `docs/rules-open-questions.md` y, si son insalvables, se juega con el reglamento que ambos compartan (`Ruleset` es un valor, ADR 0002).
- **Bestemshi no cabe en una búsqueda directa.** Mitigación: D9; el criterio prevé la verificación por análisis retrógrado.
- **Ciclos**: sin regla de repetición (Q5), la búsqueda puede perseguir ciclos hasta `max_plies`. Con profundidad acotada no bloquea; `solve` (Paso 8) necesita la TT para no reexpandir y `max_plies` como cota. Si se observan valores inestables por ciclos, se anota en Q5.
- **`ply` fuera de la clave Zobrist** (D3): imprecisión cerca de `max_plies`; aceptada y documentada.
- **Tiempo en Windows**: comprobación de reloj cada 1.024 nodos y margen del gestor de tiempo; los experimentos reproducibles van por nodos (brief §7.2).
- **Procesos externos en la arena**: un motor colgado bloquea un hilo. Mitigación: lectura con tiempo de espera, `kill` en `Drop`, `Forfeit::Crash`/`Timeout`.

## Cierre (2026-09-14)

Los cinco criterios de aceptación del brief §5 Fase 2 (mapa más arriba) están
medidos. Cuatro se cumplen sin reservas; el quinto (ancla externa) se cumple
con una desviación aprobada por Gonza (Fairy-Stockfish no implementa
`togyzkumalak`, sustituido por el motor AlphaZero de terceros) y está
**superado en los tres controles de tiempo** (100 ms y 500 ms completos,
1000 ms con resultado parcial suficiente — 112/200 pares, tendencia
inequívoca — detenido por decisión del coordinador, no por fallo; el modo
`Rules=native` sigue pendiente de tiempo). El primero (resolver Bestemshi) se
cumple parcialmente por diseño: el propio brief prevé que, si la búsqueda
directa no basta, se complete con el análisis retrógrado — trabajo ya en
marcha en la Fase 3, sin resultado todavía (ver `docs/plans/fase-3.md`).

Todas las cifras de esta tabla están tomadas de `experiments/ELO.md` y
`benches/RESULTS.md` en el momento de escribir este cierre; para
reproducirlas, usar los comandos de esos mismos ficheros. Nota sobre el
criterio 5: las cifras de `movetime=100` y `movetime=1000` no están en
ningún JSON (el primero tiene `elo: null`, caso límite de la fórmula; el
segundo no tiene `.json` porque el match no se completó) — proceden del log
de progreso de `tk-arena-cli`, ver `experiments/ELO.md` §"Criterio 5".

| # | Criterio del brief | Estado | Evidencia |
| --- | --- | --- | --- |
| 1 | Resuelve Bestemshi | Parcial: sin resolver por búsqueda directa dentro de 1 h (profundidad 31, 13,7·10⁹ nodos, valor estimado **+1,55** piedras, sin prueba exacta). El brief prevé este desenlace y remite a la Fase 3 | `experiments/results/fase2-bestemshi-solve.json` (commit `26fb08d`); verificación exacta pendiente de la Fase 3 |
| 2 | > 400 Elo sobre `greedy-eval` | Cumplido | `--agent ab:hash=16 --tc depth=4` vs `greedy-eval`: **+602,4** Elo [+563,1, +652,2], 1000 pares (`experiments/ELO.md` §"Criterio 2", commit `9573a80`) |
| 3 | Cada profundidad adicional aporta Elo medible | Cumplido | Escalera `depth=2..8`, 500 pares por escalón: los siete escalones con Elo positivo e IC 95 % que excluye cero (`experiments/ELO.md` §"Criterio 3", commit `9573a80`) |
| 4 | > 2 M nodos/s por núcleo en el juego completo | Cumplido, 4–5× de margen | 7,8 – 12,2 M nodos/s según posición/profundidad, monohilo (`benches/RESULTS.md` §"Búsqueda (Fase 2)", commit `70e8065`) |
| 5 | Gana a un ancla externa a igualdad de tiempo | Cumplido con desviación aprobada; superado en los tres controles | `ab` vs puente AlphaZero (`Rules=kazakh`): **+1039,5** Elo (`movetime=100`, 200/200 pares), **+821,4** Elo (`movetime=500`, 200/200 pares), **+746,6** Elo (`movetime=1000`, 112/200 pares, parcial pero con tendencia inequívoca, detenido por decisión del coordinador). Modo `Rules=native` pendiente de tiempo. `experiments/ELO.md` §"Criterio 5" |
| — | Protocolo TKP documentado y motor que lo habla (brief §4.3) | Cumplido | `docs/tkp-protocol.md`, `crates/tk-protocol`, `bins/tk-engine`; test de equivalencia `tk-engine` ≡ `ab` en proceso a profundidad fija (commits `13eaf19`, `0278dbc`) |

### Commits por paso

| Paso | Commits principales | Resumen |
| --- | --- | --- |
| 0 — Plan y ADR | `57d1713` | Plan de la fase y ADR 0011 (búsqueda), 0012 (evaluación por rasgos, cierre de Q3), 0013 (protocolo TKP) |
| 1 — Evaluación por rasgos | `9cf46b5` | `tk-eval` reescrito por rasgos (ADR 0012), pesos YAML plano, `docs/evaluation-features.md` |
| 2 — Búsqueda | `961212c` | `tk-search`: PVS fail-soft, profundización iterativa, aspiración, TT por cubos, ordenación, MTD(f), extensión de dominio (ADR 0011) |
| 3 — Agente `ab` y escalera | `bc2c214`, `9573a80` | Agente `ab`/`ab-classic` sobre `tk-search`; criterios 2 y 3 medidos |
| 4 — Rendimiento | `70e8065` | Bench de nodos/s (criterio 4), atribución de tiempo por componente |
| 5 — Extensión de dominio y MTD(f) | `cbb1006`, `f7b5257`, `621484a`, `a3e662f`, `384276f`, `cea1a05` | SPRT de extensión/MTD(f)/killers/historial/ordenación estática a nodos y a tiempo fijos; killers y ordenación estática eliminados del código, no solo desactivados |
| 6 — Protocolo TKP y motor | `13eaf19`, `53547b3`, `0278dbc`, `fc81963` | `tk-protocol`, `bins/tk-engine`, reloj con incremento en la arena, agentes externos `tkp:cmd=...`, correcciones de revisión |
| 7 — Ancla externa | `bbaa698`, `c1cab69`, `93169f8`, `33a41d6` | Investigación y decisión de sustituir Fairy-Stockfish (no existe binario que implemente `togyzkumalak`); puente TKP hacia AlphaZero de terceros; corrección de un crash del puente y de dos bugs de robustez de `tk-protocol`/`tk-arena` hallados al medir el criterio 5; resultado en `experiments/ELO.md` §"Criterio 5" |
| 8 — Resolver Bestemshi | `4847cc2`, `69c75e1`, `26fb08d` | `tk-tools solve` (modo `prove`), contador de evaluaciones de hoja, resultado sin resolver anotado |
| 9 — Ajuste de evaluación (SPRT) | `7f26d9c`, `ea450f7`, `66f81f7`, `da35b64`, `eb4d09a` | Tuzdik por hoyo (jerarquía / "hoyo 3" / uniforme), movilidad, paridad; corrección del SPRT con muestras minúsculas (`--sprt-min-pairs`) |
| 9b — Ajuste automático (Texel, SPSA) | `0368cd1`, `e063f99`, `b05540f`, `7af3ed4`, `8aa10a4`, `9a6f943` | Rasgos exportables, `tk-tools dataset`, `python/tuning/texel.py`, pesos ajustados y validados por SPRT como nuevos valores por defecto; SPSA real sobre los pesos Texel (`9a6f943`), negativo — no cambia `Weights::default()` |
| 10 — Documentación y cierre | `eccd8a5`, `0e1b756` | `README.md`, `CLAUDE.md`, `docs/adr/README.md`, este `§Cierre`/`§Desviaciones`; cierre del Criterio 5 (`movetime=1000` parcial, 112/200) |

## Desviaciones

Desviaciones conocidas respecto al plan original de esta fase, con su
fuente. Ninguna se resuelve aquí — quedan documentadas para quien retome el
trabajo relacionado.

- **Extensión de dominio: solo la mitad de lo decidido.** El plan (Paso 5) y
  el ADR 0011 §Decisión describen una extensión de dominio simétrica: +1
  semijugada tanto cuando la propia jugada captura/crea tuzdik ≥ `k` como
  cuando **el rival** dispone de una captura ≥ `k`. Solo se implementó y
  midió la primera mitad (`extend_capture`, por la propia jugada); la
  extensión por la captura disponible del rival **no tiene código ni
  opción** en `crates/tk-search/src/search.rs`. Con la mitad implementada ya
  se midió una pérdida de Elo por SPRT (queda desactivada por defecto), así
  que no hay urgencia práctica en completarla, pero la desviación es real
  frente al diseño del ADR 0011 original. Fuente: ADR 0011, addendum
  2026-09-14.
- **El historial de búsqueda tiene una dimensión menos de la que describía
  el ADR 0011 original.** El §Decisión original especifica un historial
  `[color][hoyo][declina]` (3 dimensiones: color, hoyo de origen, y si la
  jugada declinó un tuzdik posible). El código (`crates/tk-search/src/search.rs`,
  campo `history: [[i32; 32]; 2]`) solo indexa por `[color][índice de 5
  bits]`, donde ese índice mezcla hoyo y el bit de "declina" tomados
  directamente de la codificación de `Move` (`m.raw() & 0x1F`) en una sola
  dimensión de 32 casillas, no en dos separadas. El propio addendum del ADR
  0011 ("Estado vigente de la ordenación") ya describe el historial como
  `[color][hoyo]`, sin mencionar la reducción de dimensión de forma
  explícita ni marcarla como una desviación frente al §Decisión original;
  este cierre la deja anotada como tal. No se ha medido si una tercera
  dimensión separada (en vez de compartir casillas entre hoyo y declina)
  cambiaría el Elo; no se investiga aquí.
- **Discrepancias de reglas entre el entorno del puente AlphaZero y
  `Ruleset::kazakh()` (modo `Rules=native`).** El puente TKP
  (`python/alphazero-bridge/`) puede ejecutar las simulaciones del propio
  MCTS del autor con dos dinámicas: `Rules=kazakh` (nuestras reglas,
  `kazakh_rules.py`, la única medida en el criterio 5) o `Rules=native` (el
  entorno original del autor, no medido). En `native`, las piedras
  sembradas en un tuzdik se quedan en el hoyo en vez de ir al kazan de su
  dueño, y si el siguiente jugador no tiene jugadas cada bando se lleva su
  propia fila, en vez de aplicar nuestro atsyrau (ADR 0005). Fuente:
  `python/alphazero-bridge/README.md` §"Correspondencia de estado con su
  entorno". El modo `native` de los tres controles del criterio 5 sigue sin
  medirse, explícitamente pendiente por presupuesto de tiempo
  (`experiments/ELO.md` §"Criterio 5", nota final).
- **El adaptador de Fairy-Stockfish del plan original nunca se construyó.**
  D8 (ADR 0013 §Decisión) y el Paso 7 del plan preveían un cliente UCI
  (`tk-protocol::fairy`) tras investigar la notación/FEN del fork de
  Mind-Sports-Games. La investigación (`rules-researcher`, Paso 7)
  encontró que ese fork no existe: Fairy-Stockfish (repositorio oficial) no
  implementa ninguna variante de mancala, y Mind-Sports-Games no tiene un
  fork de Fairy-Stockfish con togyzkumalak. No hay ningún binario al que
  adaptarse, así que `tk-protocol::fairy` **no existe** en el código; el
  criterio 5 se cumple contra el ancla sustituta (AlphaZero) en su lugar,
  decisión de Gonza documentada en el ADR 0013, addendum 2026-09-13.
- **SPSA (segunda mitad del Paso 9b) se ejecutó y el resultado fue
  negativo.** `python/tuning/spsa.py` sobre los pesos de Texel (40
  iteraciones × 150 pares, `--nodes 20000 --threads 6`, commit `9a6f943`):
  las constantes de ganancia por defecto del script (`a=2.0, c=10.0`) son
  demasiado conservadoras frente al ruido de una partida cabeza a cabeza a
  150 pares, así que el candidato final resultó idéntico a los pesos Texel
  de partida tras redondear. El SPRT de validación (test de equivalencia
  A=A) decide H0. Según el criterio del paso (D5): no se toca
  `Weights::default()`; el YAML del intento queda como registro del
  experimento negativo. Detalle completo en `experiments/ELO.md` §"Paso 9b
  — SPSA sobre los pesos Texel" y ADR 0012, addendum 2026-09-15.
- **El reloj `wtime`/`btime` de un motor externo no lo ejercita la arena.**
  ADR 0013, primer addendum (2026-09-13): `tk-arena` siempre calcula el
  presupuesto de cada jugada con su propio gestor trivial
  (`TimeControl::Clock`) y se lo entrega a todos los agentes —internos y
  externos— como `Budget::time` (`go movetime`, no `go wtime/btime`). El
  gestor de tiempo basado en `wtime`/`btime` que sí implementa y prueba
  `tk-engine` nunca lo llama la arena tal como quedó construida; el ADR lo
  acepta explícitamente como desviación equivalente (mismo gestor trivial a
  ambos lados, con test cruzado) en vez de resolverlo.
- **Bug de estadística encontrado y corregido durante el Paso 9, no
  previsto en el plan.** La regularización de varianza del pentanomial
  (ADR 0010) dejaba el LLR del SPRT explotar con muestras de solo 2 pares
  muy unilaterales, decidiendo H0 con evidencia insuficiente (visto en la
  hipótesis "hoyo 3" del Paso 9). Se corrigió añadiendo `--sprt-min-pairs`
  (200 por defecto) como suelo antes de dejar decidir al SPRT (commit
  `ea450f7`, ADR 0010 addendum 2026-09-13). No cambia ningún resultado ya
  cerrado del Paso 5 (todos decidieron muy por encima de 200 pares), pero sí
  invalidó y obligó a repetir sin SPRT la fila "hoyo 3" del Paso 9
  (`experiments/ELO.md`, nota 2026-09-13).
- **Killers y ordenación estática por ganancia: eliminados del código, no
  solo desactivados.** Es lo que pedía el propio plan ("los que no aporten
  se eliminan, no se dejan por si acaso"), pero cambia el §Decisión y
  §Opciones originales del ADR 0011, que los listaban como componentes de
  ordenación con opción de activación: desde los commits `a3e662f` y
  `384276f` no existen ni el campo ni las opciones `killers`/`static_order`/
  `static_min_depth` en `AgentSpec`. Documentado como fuente de verdad en el
  addendum del ADR 0011 ("Estado vigente de la ordenación"), no es una
  desviación silenciosa, pero se repite aquí porque cambia una superficie
  pública (`AgentSpec`) que el plan original daba por estable.
