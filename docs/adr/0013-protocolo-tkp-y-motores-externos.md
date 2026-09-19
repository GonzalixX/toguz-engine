# ADR 0013 — Protocolo TKP, binario `tk-engine` y motores externos en la arena

- **Estado:** Aceptado
- **Fecha:** 2026-09-13
- **Fase:** 2

## Contexto

El brief §4.3 define el protocolo TKP (inspirado en UCI) con `tkp`/`tkpok`, `id`, `option`, `newgame`, `position startpos|tkfen … moves …`, `go movetime|nodes|depth|wtime btime`, `info`, `bestmove`, `quit`, y pide un adaptador para Fairy-Stockfish (fork de Mind-Sports-Games, variante `togyzkumalak`) como primer rival externo y ancla de fuerza (§7.5). La arena de la Fase 1 solo conoce agentes en proceso (`Agent`, ADR 0009) con `TimeControl::{MoveTime, Nodes, Depth, Unlimited}`.

## Opciones

1. Implementar el protocolo tal cual lo dibuja el brief. Le faltan tres cosas que UCI demostró imprescindibles para un árbitro externo: sincronización (`isready`), aborto de búsqueda (`stop`) y opciones (`setoption`).
2. Adoptar UCI directamente. Descartado: el brief define TKP y la notación de jugada y posición son propias.
3. TKP = brief + `isready`/`readyok`, `stop`, `setoption`. Elegida.

Para la arena: (a) que el árbitro hable el protocolo directamente, (b) un `ProcessAgent` que implementa `Agent` y encapsula el proceso, de modo que el árbitro no cambia. Elegida (b).

## Decisión

- **Protocolo**: el del brief §4.3 más `isready` → `readyok`, `stop` (aborta la búsqueda en curso; el motor responde `bestmove` con la mejor jugada de la última iteración completa) y `setoption name <N> value <V>`. Las jugadas usan la notación de `tk-core` (`docs/notation.md` §1; sufijo `x` para tuzdik). `position tkfen <7 campos>`. `info` lleva `depth`, `nodes`, `time` (ms), `nps`, `score` (centésimas de piedra desde el punto de vista del que mueve) y `pv`. Documentado en `docs/tkp-protocol.md`; es la especificación, el código la sigue.
- **Reloj**: `go wtime W btime B [winc WI binc BI]` lo convierte el motor en un `Budget::time` con un gestor trivial: `restante / 20 + incremento / 2`, acotado a `restante − margen` (margen 30 ms). `Budget` de `tk-core` no cambia. La arena añade `TimeControl::Clock { base, inc }` que lleva el reloj de cada jugador, envía `wtime/btime` a los motores externos y aplica el mismo gestor trivial para los agentes internos.
- **`crates/tk-protocol`**: `Command`/`Response` (parse y `Display`, sin E/S), `server::serve(reader, writer, engine)` (bucle del motor: la búsqueda corre en un hilo aparte con bandera atómica de parada para atender `stop`/`isready`/`quit` mientras piensa) y `client::ProcessAgent` (lanza el binario, negocia `tkp`/`tkpok`, aplica opciones, implementa `Agent`; `quit` y `kill` en `Drop`; si el proceso muere o no responde, `choose` entra en pánico con un mensaje descriptivo y el árbitro lo registra como `Forfeit::Crash`, ADR 0010). Depende solo de `tk-core`.
- **`bins/tk-engine`**: `tk-protocol::server` + `tk-agents`. Opciones: `Ruleset` (combo), `Hash` (MB, defecto 256 como en el brief), `EvalFile` (ruta), `Threads` (reservada, solo 1).
- **Adaptador de Fairy-Stockfish** (`tk-protocol::fairy`): cliente UCI (`uci`, `setoption name UCI_Variant value togyzkumalak`, `ucinewgame`, `position fen … moves …`, `go movetime|wtime…`) con traducción de jugadas y de posición entre su formato y el nuestro, fijada tras la investigación del plan §Paso 7. Toda discrepancia de **reglas** entre su variante y `Ruleset::kazakh()` va a `docs/rules-open-questions.md`; el adaptador no la parchea. El binario es de terceros: lo descarga Gonza, la ruta se pasa por opción y el repo no lo incluye ni lo descarga.
- **Especificación en la arena**: `tkp:cmd=<ruta>,args=<a b c>,<opción>=<valor>` y `fairy:cmd=<ruta>,...` en `AgentSpec`; la fábrica `build` sigue siendo la única forma de construir un agente desde texto.

## Consecuencias

- La arena puede enfrentar cualquier binario que hable TKP, incluido `tk-engine` contra su propia versión anterior (regresión de fuerza entre commits, brief §7.1).
- Un test de integración comprueba que `tk-engine` a profundidad fija produce exactamente las mismas jugadas que el agente `ab` en proceso: el protocolo no añade ni quita nada a la búsqueda.
- Los motores externos rompen la reproducibilidad exacta por nodos (no controlamos su recuento); los emparejamientos contra ellos son siempre por tiempo, y se anotan así en `experiments/ELO.md`.
- `ProcessAgent` bloquea un hilo de la arena por proceso; con `--threads N` corren `N` procesos externos a la vez, lo que hay que tener en cuenta al medir a tiempo fijo (un núcleo libre por proceso).

## Addendum (2026-09-13) — reloj en la arena y rival externo

- **`wtime/btime` desde la arena.** El contrato `Agent::choose(&Position, Budget)` (ADR 0009) no transporta el reloj de cada jugador, y no se cambia. La arena, con `TimeControl::Clock`, aplica ella misma el gestor trivial (`clock_budget`) y entrega a **todos** los agentes un `Budget::time`; `ProcessAgent` lo traduce a `go movetime`. El gestor de tiempo del motor externo (`go wtime … btime …`) queda implementado y probado en `tk-engine`, pero la arena no lo ejercita. Se acepta como desviación: a igualdad de reglas de gestión (`clock_budget` es la misma función en ambos lados, con test cruzado), el resultado es equivalente; si un rival externo necesitara su propio gestor, se añadiría un canal lateral (`ProcessAgent::set_clock`) sin tocar `Budget`.
- **Fairy-Stockfish no implementa togyzkumalak.** La investigación del plan §Paso 7 (`rules-researcher`, con evidencia: `variants.ini` y `variant.cpp` del repositorio oficial sin ninguna variante de mancala; la organización Mind-Sports-Games no tiene un fork `Fairy-Stockfish`, solo `Fairy-Stockfish-Lib/-Rust/-Java` sin mancala; playstrategy.org juega togyzkumalak con un motor de reglas Scala propio en `strategygames` y sus bots son `PS-Random-Mover`/`PS-Greedy-*`) desmiente la premisa del brief §4.3 y §5. El adaptador `tk-protocol::fairy` **no se implementa**: no hay binario al que adaptarse. Qué hacer con el criterio de aceptación 5 (ancla externa de fuerza) es una decisión del brief que corresponde a Gonza; ver `docs/plans/fase-2.md` §Desviaciones.

## Addendum (2026-09-14) — el `timeout` de un `go` como suelo, y un `spawn` fallido ya no aborta el torneo

Un torneo real contra un puente TKP externo (AlphaZero) a `movetime=1000` se abortó dos veces por completo, perdiendo el progreso ya jugado (77 pares cada vez): el portátil entró en *modern standby* a mitad de ejecución por causas externas, no por una fuga de recursos (confirmado con medición exhaustiva). El diagnóstico encontró dos fallos independientes, ambos corregidos:

- **El `timeout` explícito de un `go` era un techo fantasma, nunca aplicado.** `timeout=N` del spec `tkp:cmd=...,timeout=N` nunca protegía la espera de un `bestmove` tras un `go`: con presupuesto de tiempo (`movetime`), la espera real era siempre `movetime + 5 s` de margen constante (`TIME_BUDGET_GRACE`), ignorando `timeout` por completo, así que `timeout=15000` no daba ningún margen extra frente a `movetime=1000` cuando el proceso tardaba en recibir CPU al volver de la suspensión. Se corrige: `ProcessAgent::choose` calcula la espera como `max(movetime + TIME_BUDGET_GRACE, timeout)` (`go_wait`, `crates/tk-protocol/src/client.rs`) — `timeout` pasa a ser un **suelo** sobre la espera basada en presupuesto, nunca un sustituto. Consecuencia aceptada: cuando el presupuesto **no** es de tiempo (`nodes`/`depth`/`infinite`) y hay un `timeout` explícito menor que el margen por defecto, ese `timeout` deja de acotar la espera por sí solo (antes sí lo hacía); la espera queda indefinida igual que cuando no hay `timeout` en absoluto — se acepta porque no era el caso del incidente y una espera larga en `nodes`/`depth` es, si acaso, el lado seguro. Documentado en `docs/tkp-protocol.md` §5b.
- **Un fallo de `spawn` a mitad de torneo ya no aborta el progreso entero.** `crates/tk-arena/src/tournament.rs` propagaba cualquier fallo de `build_agent` (incluido un `ProcessAgent::spawn` fallido por el mismo motivo: el sistema operativo tardando en atender al proceso) como un error fatal que abortaba el `match`/torneo completo sin escribir ningún resultado parcial. Se corrige con un chequeo temprano en `run_match` — un `spawn` de prueba por agente antes de repartir pares, fatal si falla, para seguir fallando rápido y con mensaje claro ante un motor genuinamente roto (binario inexistente, checkpoint que no carga) — y tolerancia después: dentro del bucle de partidas, un fallo de `build_agent` para una partida concreta, con ambos agentes ya validados al empezar el match, se registra como `Forfeit::Crash` de esa partida (mismo mecanismo que un `panic!` en `choose`) y el torneo continúa con el resto (`run_pair`, `crates/tk-arena/src/tournament.rs`). No es una decisión de reglas ni de arquitectura de crates, es robustez de la arena: no se abre un ADR nuevo para esto.

## Addendum (2026-09-18) — Cierre de la Fase 7: `Info::policy`, y el filtro que descartaba en silencio el progreso de `az`

Gonza quería ver, jugando en `bins/tk-play`, la política que la red propone
en la raíz frente a lo que la búsqueda acaba decidiendo. El dato ya existía
(`GumbelReport::policy_target`/`policy_logits`, ADR 0016) y se tiraba: nada
en el protocolo tenía dónde llevarlo, y un `go` que piensa de verdad
bloqueaba el servidor entero (ver el addendum equivalente de
`docs/architecture.md`, sección `bins/tk-play`, para la mitad de esta
historia que no toca al protocolo).

- **Campo nuevo, cambio aditivo: `Info::policy: Vec<PolicyEntry>`.**
  `PolicyEntry { mv: String, target: f32, logit: f32 }` — una entrada por
  jugada legal de la raíz, `target` es
  `GumbelReport::policy_target`/`logit` es `GumbelReport::policy_logits`
  para esa jugada, en la notación de dos dígitos del proyecto (igual que las
  entradas de `Info::pv`). En el texto de la línea va como
  `info ... policy <N> <mv> <target> <logit> ...` con **el recuento `N`
  explícito por delante**, a diferencia de `pv`/`string`, que consumen hasta
  el final de la línea porque nada de este proyecto emite nada después de
  ellos — `policy` sí necesita convivir con `pv` en la misma línea (las dos
  son propiedades de la misma ronda completada de `search_gumbel_watched`),
  así que no puede usar esa misma convención. Vacío para la ruta clásica
  (PVS/MTD(f)), que nunca tiene una política de red que reportar —
  ausencia, no una entrada degenerada por jugada, es como se escribe "no
  aplica aquí", el mismo convenio que ya usa `depth == 0` para la falta de
  profundidad de árbol uniforme de `az`.
- **`Info` y `Response` pierden `Eq`, se quedan en `PartialEq`.** `f32` no
  tiene orden total, y `Info::policy` lo introduce en el tipo. Es un cambio
  de contrato, aunque ningún código del repositorio dependiera en concreto
  de `Eq` (`assert_eq!` en los tests solo exige `PartialEq + Debug`,
  comprobado por grep antes de aceptar la pérdida).
- **Defecto encontrado y corregido al implementarlo, no antes.**
  `ProcessAgent::choose_watched` (nuevo en esta fase: como `choose`, pero
  con una bandera de cancelación y un callback `on_info` invocado en cuanto
  llega cada línea, sin esperar al `bestmove`) distinguía una línea de
  progreso real de un `info string ...` de diagnóstico comprobando
  `info.depth.is_some()`. Esa prueba solo era equivalente a "es progreso
  real" porque, hasta ahora, todo lo que la ruta clásica emite como progreso
  siempre lleva `depth`. Las líneas que emite `az` (vía
  `AzAgent::choose_with_insight` → `search_gumbel_watched`, ADR 0016
  addendum de cierre de la Fase 7) nunca llevan `depth` — no hay una
  profundidad de árbol uniforme que reportar, el mismo motivo por el que
  `AgentReport::depth` de `az` es siempre `0` — así que ese filtro las
  descartaba **todas**, en silencio, sin ningún error ni aviso: la política
  de la red habría llegado muerta por el cable la primera vez que alguien
  usara la funcionalidad de verdad, no por un fallo ruidoso que un test
  contra un doble de motor hubiera cazado antes. Corregido a comprobar
  `info.string.is_none()` (un `info string ...` puro, sin ningún otro campo,
  es justo lo único que de verdad hay que descartar). El test que lo sujeta
  corre contra el binario `tk-engine` real, no contra un doble.

## Addendum (2026-09-19): el canal de devolución del motor no es una señal de terminación

Un test del propio `crates/tk-protocol` empezó a fallar en CI de forma
intermitente —el mismo commit fallaba en una corrida y pasaba en otra— sin
reproducirse en la máquina de desarrollo ni en 60 repeticiones seguidas. La
causa no era el test ni nada de lo añadido ese día: era una **carrera real en
el código de producción**, presente desde el 2026-09-13 (commit `fc81963`).

`serve` lanzaba la búsqueda en un hilo y **descartaba su `JoinHandle`**,
usando el canal por el que ese hilo devuelve el motor como si fuera la señal
de «búsqueda terminada». No lo es. El hilo hace dos cosas, y en este orden:

1. devuelve el motor por el canal,
2. escribe la línea `bestmove`.

Ese orden es deliberado y sigue siendo el correcto: lo fijó `fc81963` para que
un `position`/`go` enviado nada más ver el `bestmove` no se contestara `busy`.
Lo que estaba mal era tratar el paso 1 como si implicara el paso 2. Al
recibir `quit` (o al llegar a EOF), `serve` esperaba en el canal y retornaba
—en el paso 1— **con el `bestmove` todavía sin escribir**. El comentario que
afirmaba «so the worker thread never outlives `serve`» era literalmente falso.

**No era solo fragilidad de test.** `bins/tk-engine` llama a `serve` y su
`main` retorna justo después: un `go` seguido de cierre de la entrada estándar
podía matar el proceso con su última jugada sin escribir, y el árbitro lo
vería como una sesión truncada. Medido con un arnés de 20.000 sesiones: se
perdía el `bestmove` en **21**, un 0,1 %. Es una tasa lo bastante baja como
para no haber aparecido nunca en una medición del proyecto —los cierres de
fase reportan cero faltas en miles de partidas— y lo bastante alta como para
tumbar CI de vez en cuando.

Arreglo: `serve` conserva el `JoinHandle` en una variable propia, separada del
canal, y hace `join()` en los tres puntos donde una búsqueda termina o se
reemplaza (`quit`, EOF, y el `go` siguiente). El orden `send` → `bestmove` del
trabajador no se toca. Con el arreglo: **0 pérdidas en 400.000 sesiones**,
incluidas 100.000 con la CPU saturada.

La lección, que es la razón de este addendum: **un canal que transporta un
recurso de vuelta no sirve como señal de que el trabajo ha terminado**, salvo
que sea lo último que hace el productor. Aquí no lo era, por una escritura.
Los dos tests de regresión (`quit_right_after_go_waits_for_bestmove` y
`eof_right_after_go_waits_for_bestmove`) fuerzan la ventana con un escritor
que retrasa 50 ms **solo** la línea `bestmove`: sin el `join` fallan de forma
determinista y con el síntoma exacto de CI; con él, esos 50 ms transcurren
dentro de `serve`.

## Addendum (2026-09-19) — se retira la opción `Threads`

La §Decisión listaba `Threads` entre las opciones de `bins/tk-engine` como
"reservada, solo 1". Se retira: el motor es monohilo (no hay ninguna
búsqueda paralela en `tk-search`) y anunciar una opción `Threads` con
`min=max=1` inducía a error — sugería un ajuste real donde no lo hay. Un
`setoption name Threads value <N>` responde ahora "unknown option", igual
que cualquier otro nombre no reconocido. Volverá cuando exista búsqueda
multihilo (`docs/hoja-de-ruta.md` §1.1); mientras tanto no es una opción del
motor.

Esto es asunto de `bins/tk-engine`, no del protocolo: `crates/tk-protocol`
no impone qué opciones anuncia un motor. En particular,
`python/alphazero-bridge/tkp_bridge.py` sigue anunciando `Threads` por su
cuenta — es un motor de terceros hablando TKP, no `tk-engine`, y esta
retirada no lo alcanza.
