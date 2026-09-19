# ADR 0020 — Bot de PlayStrategy

- **Estado:** Aceptado
- **Fecha:** 2026-09-19
- **Fase:** post-7 / explotación

## Contexto

El brief §7.5 prevé partidas públicas contra humanos como parte de la
metodología experimental, y `docs/contendientes-externos.md` ya identificaba
playstrategy.org como "la plataforma más automatizable de todas" para este
juego, con fuerza de IA propia irrelevante (§"playstrategy.org —
infraestructura sí, fuerza no").

Verificado hoy (2026-09-19), no solo supuesto: la Bot API de PlayStrategy es
la de Lichess con los jugadores renombrados `p1`/`p2` (los relojes siguen
llamándose `wtime`/`btime`/`winc`/`binc`); las jugadas son `orig+dest` en
casillas `[a-i][1-2]`, con la fila 2 al revés (el hoyo 1 de P2 es `i2`) y
`dest` el hoyo donde cae la última piedra con la misma aritmética que
`rules.rs::sow_preview`; P1 es el Blanco de `tk-core`. Las reglas de la
variante `togyzkumalak` de PlayStrategy (Scala,
`Mind-Sports-Games/strategygames`, `togyzkumalak/variant/Variant.scala`) son
equivalentes al reglamento `kazakh`: siembra, captura par, tuzdik (3 exactas,
no en el hoyo 9, no simétrico, uno por jugador, se capturan las 3), umbral
82; el atsyrau se enuncia distinto ("las piedras van al jugador de cuyo lado
están") pero es equivalente porque el jugador sin jugadas siempre tiene la
fila vacía. Única diferencia real: `tk-core` corta a 500 medias jugadas
(`max_plies`) y PlayStrategy no tiene tope. Verificado reproduciendo dos
partidas reales de la Bot API
(`python/playstrategy-bot/tests/data/PBykA9XB.json`, 44 jugadas, 20+10 contra
`PS-Greedy-Four-Move`; `BEjKEq8j.json`, 147 jugadas, blitz 5+2 entre
humanos): todas las jugadas son legales y `tk-core` coincide en fin de
partida y ganador en ambas.

## Opciones

- **Forkear `Mind-Sports-Games/playstrategy-bot`** (fork de `lichess-bot`
  parado desde 2022). Descartado: atado a `python-chess`, no sabe nada de
  togyzkumalak; adaptarlo sería más trabajo que empezar de cero y arrastraría
  código muerto.
- **Binario Rust con `reqwest`.** Descartado: dependencia pesada con TLS que
  el brief §8 exige justificar antes de añadir, para envolver cuatro
  endpoints HTTP con streaming ndjson — no hay nada aquí que pida el
  rendimiento de Rust.
- **Copiar `kazakh_rules.py` dentro del proyecto nuevo.** Descartado por
  duplicación: ya hay una traducción literal de `tk-core` para
  `Ruleset::kazakh()` validada en `python/alphazero-bridge/kazakh_rules.py`.

## Decisión

- **D1 — Puente Python propio en `python/playstrategy-bot/`**, con
  `requests` y `uv`, reutilizando `kazakh_rules.py` de
  `python/alphazero-bridge/` por `sys.path` (`tkrules.py`) en vez de
  copiarlo o depender del paquete completo (que arrastraría `torch`).
- **D2 — Un proceso `tk-engine` por partida**, hablando TKP con los relojes
  reales (`go wtime btime winc binc`), con un margen de red de 500 ms
  restado al propio reloj antes de mandarlo; la gestión de tiempo la sigue
  haciendo el motor (`clock_budget_trivial`), el puente no calcula
  presupuesto propio. Por defecto `NetFile=az-p7-gen6.onnx` +
  `BookFile=kazakh-az-gen7-book-fixed.tkb`, las mismas piezas versionadas que
  usa `tk-play`.
- **D3 — Política de retos entrantes**: solo variante `togyzkumalak`, reloj
  real de ≥180 s, casual y valorado aceptados, otros bots aceptados, una
  partida a la vez (exceso → `later`), motivos de rechazo con las claves que
  entiende la API (`variant`, `noBot`, `casual`, `rated`, `tooFast`).
- **D4 — Retos salientes opt-in** (`--matchmaking`/`--challenge`), **casual
  por defecto**, uno a la vez, cancelado si nadie responde en 60 s, ≥300 s
  entre retos, nunca durante una partida en curso. Bloqueo permanente ante
  `noBot`/`onlyBot`/`variant`; cooldown de 24 h ante cualquier otro rechazo y
  de 1 h tras haber jugado con alguien. Candidatos: la lista explícita de
  `--challenge`, la página HTML del top 200 de Togyzqumalaq
  (`/player/top/200/togyzkumalak`; la ruta JSON del mismo dato,
  `/api/player/top/...`, responde 404 en PlayStrategy) y los rivales pasados
  del propio bot, todos filtrados por `/api/users/status`.
- **D5 — Cada partida se guarda como TKN** en `python/playstrategy-bot/games/`
  (gitignored), con un `Termination` libre (`timeout`, `resign`,
  `aborted`, …) cuando el final no es terminal para `tk-core`, validable con
  `tk-tools tkn check`.
- **D6 — El token OAuth (scope `bot:play`) solo por la variable de entorno
  `PLAYSTRATEGY_TOKEN`**, nunca en el repositorio; `.gitignore` cubre
  `.env`, `games/` y `state.json`.

## Consecuencias

- Los bots de PlayStrategy no pueden usar lobby, seeks, pools ni torneos:
  solo retos directos, de ahí D3/D4. Los humanos ganan o pierden la mitad de
  los puntos de rating al jugar contra un bot, así que el rating del bot en
  PlayStrategy es un ancla externa orientativa frente a humanos (brief
  §7.5), no un techo de fuerza medido con SPRT como el resto del proyecto.
- A fecha de esta decisión no hay ningún bot de terceros con rating en
  Togyzqumalaq salvo los `PS-Greedy-*` oficiales y `PST-Greedy-Tom` (relleno
  de torneos, no acepta retos); el enfrentamiento automatizado más
  interesante en esta plataforma es, por ahora, contra humanos.
- La cuenta del proyecto es `Priapo`; el paso a cuenta BOT es irreversible y
  exige cero partidas jugadas previamente, así que la cuenta no puede
  reutilizarse para probar el puente jugando partidas normales antes.
- La única divergencia de reglas conocida con `tk-core` (el tope de 500
  medias jugadas) se resuelve jugando cualquier jugada legal cuando el motor
  contesta `bestmove none` con la partida aún viva para PlayStrategy
  (`Game.choose`, `python/playstrategy-bot/bot.py`); no se ha observado en
  ninguna partida real hasta ahora.

## Addendum (2026-09-19): el flujo de eventos de PlayStrategy se cierra solo

Primera verificación en vivo de la cuenta `Priapo`. Lo que funciona quedó
confirmado: el token autentica con permiso `bot:play`, el motor arranca con
`az-p7-gen6.onnx` y el libro, y el emparejamiento localiza rivales reales.

Lo que no se esperaba: **`GET /api/stream/event` no es un flujo de larga
duración en PlayStrategy**. Responde `200` con `Transfer-Encoding: chunked` y
cierra la conexión con el cuerpo vacío en unos 0,7 s. Comprobado con `curl`
directamente contra la API, fuera del bot, para descartar que fuera cosa de
nuestro cliente: no lo es. `PsClient._stream` ya trata bien las líneas de
keep-alive; sencillamente no llega ninguna.

Consecuencia sobre la decisión D4: el bucle de `Bot.run` reconectaba a ritmo
fijo de 1 s, lo que contra un flujo que muere solo son unas 86.000 peticiones
diarias. Los términos de PlayStrategy prohíben expresamente imponer una carga
irrazonable sobre su infraestructura, así que el ritmo fijo pasa a ser
**retroceso exponencial mientras el flujo venga vacío** (1, 2, 4, 8… segundos),
que cualquier evento recibido reinicia a 1 s.

El tope es `IDLE_RECONNECT_CAP_S = 10` y no más, y la razón es que el cierre
del flujo invierte de dónde viene la información: un reto entrante **solo se ve
al reconectar**, no mientras se escucha. Un tope alto rebajaría la carga pero
dejaría retos sin contestar antes de que expiren. Diez segundos es el punto
intermedio elegido, con regresión en
`python/playstrategy-bot/tests/test_bot.py`.

Queda sin averiguar por qué el flujo se cierra: puede ser diseño de
PlayStrategy, o un `proxy_read_timeout` de su nginx. No se ha preguntado a sus
mantenedores. Si algún día el flujo pasa a mantenerse abierto, este retroceso
no estorba: el primer evento lo reinicia.

## Addendum (2026-09-19): los retos salientes nunca habían funcionado

Segundo fallo encontrado en la misma verificación, y el que de verdad explicaba
que la cuenta tuviera cero partidas: **todos los retos salientes fallaban con
HTTP 400**. PlayStrategy corre relojes *byoyomi* y *delay*, que Lichess no
tiene, y su endpoint exige `clock.byoyomi`, `clock.periods` y `clock.delay`
**incluso para un reloj Fischer normal**; omitirlos no toma un valor por
defecto. `PsClient.challenge` solo mandaba `clock.limit` y `clock.increment`.

Ahora manda `0`, `1` y `0` respectivamente (`periods` es 1 y no 0 porque un
reloj siempre tiene al menos un periodo), con un test que fija el *payload*
exacto para que nadie los vuelva a quitar por parecer opcionales.

Todo lo demás —autenticación, arranque del motor, red, libro y búsqueda de
rivales— ya funcionaba antes de este arreglo.

## Addendum (2026-09-19): primera partida en vivo, y ganada

Tras los dos arreglos anteriores, `Priapo` jugó **su primera partida contra un
humano y la ganó**: `gwb76iHJ`, 300+2 casual, abandono del rival en la
semijugada 55. El rival, `mbappe29`, estaba ese día en el **puesto 18** de la
tabla de togyzkumalak de PlayStrategy, con 1938 de valoración establecida sobre
660 partidas.

Vale como prueba de que la cadena completa funciona contra un rival vivo, y no
vale como medida de fuerza: es una partida casual contra un solo rival. El
detalle, la partida entera y las advertencias están en
`experiments/playstrategy-games.md`; el registro validado, en
`experiments/results/manual/playstrategy-gwb76iHJ.tkn`.

De esa partida salió además el material para `docs/time-management-plan.md`: la
evaluación quedó clavada desde la semijugada 25 mientras el motor seguía
gastando entre 6 y 10 s por jugada en una posición ya decidida.
