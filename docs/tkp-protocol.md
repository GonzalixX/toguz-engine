# Protocolo TKP

Especificación del protocolo de texto entre un árbitro y un motor de Toguz
Korgool (brief §4.3, ADR 0013). Inspirado en UCI, con notación de jugada y de
posición propias de `tk-core` (`docs/notation.md`). Lo implementan
`crates/tk-protocol` (`message`, `server`, `client`) y `bins/tk-engine`; todos
los ejemplos de este documento están tomados de los tests de esas dos
piezas.

Una sesión son líneas de texto por `stdin`/`stdout`, una por línea, ASCII,
sin estado oculto entre líneas salvo el que documenta cada comando.

## 1. Comandos del árbitro al motor

| Comando | Sintaxis | Respuesta |
| ------- | -------- | --------- |
| Identificación | `tkp` | `id name <...>`, `id author <...>`, un `option ...` por opción, `tkpok` |
| Sincronización | `isready` | `readyok` (también mientras el motor busca) |
| Nueva partida | `newgame` | ninguna; el motor olvida el estado de la partida anterior y la posición vuelve a la inicial del reglamento en curso |
| Opción | `setoption name <N> value <V>` | ninguna, o `info string error: ...` si `<V>` no es válido |
| Posición | `position startpos \| tkfen <7 campos> [moves <m1> <m2> ...]` | ninguna, o `info string error: ...` si una jugada no es legal (la posición anterior se conserva íntegra) |
| Buscar | `go [movetime <ms>] [nodes <n>] [depth <d>] [wtime <ms> btime <ms> [winc <ms>] [binc <ms>]] [infinite]` | una o más líneas `info`, luego `bestmove <jugada>` (o `bestmove none`) |
| Abortar | `stop` | el motor cierra la búsqueda en curso con `bestmove` de la última iteración completa |
| Salir | `quit` | ninguna; el motor termina |

Ejemplos (de `crates/tk-protocol/src/message.rs`, tests de ida y vuelta):

```
setoption name Hash value 128
position startpos moves 76 43
position tkfen 9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 - - w 1 moves 76 43
go depth 4
go wtime 60000 btime 58000 winc 1000 binc 1000
go infinite
```

Las jugadas de `moves` usan la notación de dos dígitos de `docs/notation.md`
§1 (sufijo `x` cuando la jugada crea un tuzdik). El campo `tkfen` son los
siete campos de TK-FEN (`docs/notation.md` §2) tal cual, separados por
espacio; el servidor los reúne para pasarlos a `Position::from_tkfen`.

### La opción `Ruleset`

El servidor mismo interpreta `setoption name Ruleset value <nombre>`, no el
motor: si `<nombre>` es uno de `Ruleset::by_name` (`kazakh`, `kyrgyz`,
`kozdatu`, `bestemshi`), cambia el reglamento en curso, la posición vuelve a
la inicial de ese reglamento y el servidor llama a `Engine::new_game` con el
nuevo reglamento (la tabla de transposición y cualquier otro estado del
motor arrastraban valores del reglamento anterior); si no lo reconoce,
responde `info string error: unknown ruleset "..."` y no cambia nada. `tkp`
siempre anuncia esta opción antes de las propias del motor:

```
option name Ruleset type combo default kazakh var kazakh var kyrgyz var kozdatu var bestemshi
```

### El reloj: `wtime`/`btime`

Cuando `go` no trae `movetime` ni `infinite`, el motor convierte el reloj del
jugador que mueve en un presupuesto de tiempo con un gestor trivial
(`clock_budget`, ADR 0013):

```
presupuesto = min(restante / 20 + incremento / 2, restante - 30 ms), con mínimo 1 ms
```

Ejemplos: `clock_budget(60000, 1000) == 3500`, `clock_budget(20, 0) == 1`. Si
tampoco hay reloj, el motor busca sin límite (`go infinite`), y solo termina
por `stop` o por el límite interno de profundidad del buscador
(`tk_search::MAX_PLY`).

## 2. Respuestas del motor al árbitro

| Respuesta | Sintaxis |
| --------- | -------- |
| Identificación | `id name <texto>` / `id author <texto>` |
| Opción | `option name <N> type combo default <D> var <v1> var <v2> ...` / `option name <N> type spin default <D> min <MIN> max <MAX>` / `option name <N> type string default <D o <empty>>` |
| Fin de identificación | `tkpok` |
| Listo | `readyok` |
| Progreso de la búsqueda | `info depth <d> nodes <n> time <ms> nps <nps> score <centésimas> hashfull <‰> pv <m1> <m2> ...` |
| Diagnóstico | `info string <texto>` (incluido `info string error: ...`) |
| Jugada elegida | `bestmove <jugada>` o `bestmove none` |

Ejemplo real (`crates/tk-protocol` tests):

```
info depth 6 nodes 4210 time 12 nps 350833 score 14 hashfull 3 pv 76 43 21
bestmove 36x
```

`score` son centésimas de piedra desde el punto de vista de quien mueve en
la posición que se le pasó a `go` (`tk_core::Score`, brief/ADR 0009). `pv` es
la variante principal completa, cada jugada en la notación de dos dígitos
relativa a la posición en la que se juega (no todas relativas a la raíz).
`bestmove none` se emite cuando la posición pasada a `position` ya es
terminal o no tiene jugadas legales; el motor no llega a buscar.

## 3. `isready` y `stop` durante la búsqueda

Mientras el motor busca (tras un `go`, antes de emitir `bestmove`):

- `isready` responde `readyok` de inmediato, sin esperar a que termine la
  búsqueda.
- `stop` pone la bandera de aborto; el motor cierra la iteración en curso y
  emite `bestmove` con la mejor jugada de la última iteración completa (o de
  una mejora parcial de la raíz, si la hubo antes del aborto).
- `quit` equivale a `stop` seguido de esperar a que el motor termine antes de
  cerrar la sesión.
- Cualquier otro comando (`tkp`, `newgame`, `setoption`, `position`, `go`)
  mientras se busca responde `info string error: busy` y no tiene efecto.

## 4. `docs/notation.md` y TK-FEN

`docs/tkp-protocol.md` no repite la notación de jugada ni TK-FEN: son
exactamente las de `docs/notation.md` §§1–2. El único añadido de TKP es que
el TK-FEN de `position tkfen ...` viaja como siete tokens separados por
espacio en vez de una sola cadena citada.

## 5. `crates/tk-protocol`

- `message`: `Command`/`Response` y sus tipos auxiliares (`GoParams`,
  `Start`, `Info`, `OptionDesc`, `OptionKind`), con `FromStr`/`Display` que
  hacen ida y vuelta exacta; `ruleset_name`, `clock_budget`.
- `server::serve(reader, writer, engine)`: el bucle anterior, para cualquier
  tipo que implemente `server::Engine`. La búsqueda corre en un hilo aparte;
  el bucle principal sigue atendiendo `isready`/`stop`/`quit` mientras tanto.
- `client::ProcessAgent`: implementa `tk_core::Agent` lanzando un binario
  externo y hablándole en TKP (`ProcessAgent::spawn`, `from_params`). Un
  fallo de E/S, un `bestmove` ilegal o un tiempo de espera agotado son un
  `panic!`; el árbitro de la arena lo recoge como `Forfeit::Crash` (ADR
  0010).

### El saludo tiene un tiempo de espera por defecto

`ProcessAgent::spawn` y `Agent::new_game` esperan `tkpok` e `readyok`
respectivamente con el `timeout` que se les pasó; si no se dio ninguno,
esperan **10 s** en vez de indefinidamente (un motor mudo al arrancar o entre
partidas casi seguro está colgado). `go`, en cambio, conserva el
comportamiento anterior cuando no hay `timeout` explícito: si el presupuesto
no es de tiempo, espera sin límite (para no cortar una búsqueda `depth`/`nodes`
larga); si es de tiempo (`movetime`), espera `movetime` más 5 s de margen.

Cuando sí hay un `timeout` explícito, actúa como un **suelo** sobre esa
espera de `go` (`ProcessAgent`'s `go_wait`, `crates/tk-protocol/src/client.rs`):
`max(movetime + 5 s, timeout)` con presupuesto de tiempo, o directamente
`timeout` cuando no lo hay. Antes de esto, un `timeout` grande no protegía en
absoluto una jugada con `movetime` corto (p. ej. `movetime=1000`): la espera
real era siempre `movetime + 5 s`, y un proceso externo que tardara en
recibir CPU (el caso observado: el sistema operativo entrando en
suspensión) podía disparar un `Forfeit::Timeout` espurio pese a un
`timeout=15000` configurado.

## 5b. `tk-arena` como cliente TKP (agente `tkp:...`)

El nombre de agente `tkp` (`AgentSpec::parse("tkp:cmd=...,args=...,...")`,
ver `crates/tk-arena/src/agents.rs`) construye un `ProcessAgent` con
`ProcessAgent::from_params`, que interpreta los parámetros así:

| Clave | Significado |
| ----- | ----------- |
| `cmd` | Ruta del ejecutable (obligatoria). |
| `args` | Argumentos de línea de comandos, separados por `;` (p. ej. `args=--foo;bar`). |
| `timeout` | Tiempo de espera, en **milisegundos**. Acota el saludo (`tkpok`/`readyok`) sin más matices. Para un `go`, es un **suelo**, no un sustituto: si el presupuesto de la jugada es de tiempo (`movetime`), la espera real es `max(movetime + 5 s de margen, timeout)` — nunca menos que `timeout`, aunque `movetime` sea corto. Si el presupuesto no es de tiempo (`nodes`/`depth`/`infinite`), `timeout` no acota nada por sí solo: la espera es siempre indefinida (para no cortar una búsqueda larga), sea cual sea `timeout`. |
| cualquier otra clave | Se envía como `setoption name <clave> value <valor>` tras el saludo. |

Ejemplo: `tkp:cmd=./tk-engine,timeout=30000,Hash=128` lanza `./tk-engine`,
espera hasta 30 s el saludo, aplica `setoption name Hash value 128` y espera
`isready`/`readyok`.

Para cada jugada, si el control de tiempo es `TimeControl::Clock`, la arena
calcula ella misma el presupuesto (con su propio `clock_budget` de
`tk-arena::referee`, matemáticamente idéntico al de `tk_protocol::clock_budget`
-- ver el test `clock_budget_agrees_with_tk_protocol` en
`crates/tk-arena/src/referee.rs`) y envía `go movetime <ms>`, nunca
`go wtime/btime`: el motor externo no necesita llevar su propio reloj de
partida, solo responder a `movetime`. Con `TimeControl::MoveTime` la arena
envía igualmente `movetime`; con `Nodes`/`Depth`/`Unlimited` envía
`nodes`/`depth`/`infinite` en su lugar (`ProcessAgent::choose`,
`crates/tk-protocol/src/client.rs`).

## 6. `bins/tk-engine`

El motor de referencia: `tk-search` + `tk-eval` detrás de `tk-protocol`.
Opciones: `Ruleset` (servida por el servidor, no por el motor), `Hash` (MB,
`spin default 256 min 1 max 65536`), `EvalFile` (`string`, ruta a un fichero
de pesos `Weights::load`), `TbPath` (`string`, ruta a un directorio de capas
de tablebase — mismo patrón que `EvalFile`, Fase 3 Paso 4, ADR 0014,
opcional), `Threads` (`spin default 1 min 1 max 1`, solo admite `1`).

Ver también: ADR 0013, `docs/notation.md`.
