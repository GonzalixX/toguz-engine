# Plan de la Fase 6 — Consolidación competitiva

Referencia: `PROJECT_BRIEF.md` §5 Fase 6 y §7 (metodología). Fase 5 cerrada en
`docs/plans/fase-5.md` §Cierre. Es la última fase del brief: lo que entra aquí
es lo que convierte el motor en algo jugable y defendible fuera del laboratorio.

## Objetivo

Que el agente más fuerte del proyecto (`az` con la red campeona) sea (1)
**alcanzable desde fuera** —hoy solo existe dentro de `tk-arena-cli`—, (2)
**competente bajo reloj real**, no solo bajo `movetime` fijo, (3) apoyado por
**tablas de finales del juego real**, que es la ventaja competitiva declarada
del proyecto y hoy solo existe para Bestemshi, y (4) usable por Gonza para
jugar y analizar sus propias partidas.

## Decisiones de Gonza que fijan el alcance (2026-09-17)

Tomadas al revisar el cierre de la Fase 5, antes de escribir este plan:

- **El reglamento se queda como está.** Todo el proyecto está entrenado y medido
  bajo `Ruleset::kazakh()`, y `kyrgyz()` es hoy idéntico salvo `capture_leaves_one`.
  Si la federación kirguisa acaba resolviendo Q6 (`docs/rules-open-questions.md`)
  en contra del valor por defecto, el coste es cambiar un parámetro de
  configuración y repetir la campaña de autojuego, no rediseñar nada: una
  generación completa son 642-741 s (`experiments/az-training.md` §Coste real),
  así que rehacer las siete vueltas de la campaña es trabajo de un par de días de
  máquina, no un riesgo estructural. **Riesgo aceptado explícitamente.** No se
  bloquea ninguna fase esperando a las federaciones.
- **Las tablas de finales del juego real sí se calculan, sin exagerar:** unas
  pocas capas, aprovechando primero las eficiencias ya identificadas (simetría de
  turno y lectura desde disco) para que "unas pocas" sean todas las que quepan y
  no menos. No se persigue resolver el juego ni acercarse a ello.

## Alcance

**Entra:**

- `bins/tk-engine`: opción `NetFile` y agente Gumbel AlphaZero dentro del motor
  TKP, para que el binario que habla el protocolo juegue con la fuerza real del
  proyecto y no solo con alfa-beta.
- Gestión de tiempo bajo reloj (base + incremento) digna de un control oficial,
  sustituyendo el gestor trivial `remaining / 20 + inc / 2` de
  `crates/tk-arena/src/referee.rs:54`, y la cadencia de consulta de reloj dentro
  de `mcts` que ya produjo pérdidas por tiempo medidas.
- `crates/tk-tablebase` / `bins/tk-tbgen`: cota binomial suficiente para 9×9,
  simetría de turno en el índice, lectura de capas inferiores desde disco, y
  generación real de las capas de `kazakh` que quepan.
- Sonda de tabla de finales en el agente campeón (`tb=` en `az`, hoy solo en `ab`).
- Libro de aperturas: formato, construcción con el motor más fuerte, y sonda.
- Interfaz mínima para jugar contra el motor y analizar partidas propias.
- Ancla externa manual documentada (`experiments/results/manual/`, brief §7.5).
- `pytest` en la CI (brief §8 lo exige y hoy la CI solo ejecuta `cargo`).

**No entra:**

- Cualquier scraper o acceso automatizado a PlayOK / igGameCenter /
  playstrategy.org **sin preguntar antes a Gonza** (brief §5 Fase 6 lo marca
  explícitamente, y §8 lo repite). El Paso 6 es una pregunta, no una tarea.
- Resolver el juego, ni acercarse: las capas altas de `kazakh` son de orden
  10²⁵ (ADR 0014) y no caben en ninguna máquina de este proyecto.
- Reentrenar la campaña de autojuego por el cambio de reglamento (ver decisión
  de arriba).
- Reabrir el índice de Bestemshi ya generado y verificado: la simetría de turno
  entra como **versión nueva de formato**, conviviendo con las 21 capas
  existentes, no invalidándolas en silencio.

## Prerrequisitos

Ninguna dependencia nueva prevista. `bins/tk-engine` pasará a depender de
`tk-net` y `tk-agents` (hoy usa `tk-search` directamente), lo que arrastra `ort`
al binario del motor: es la primera vez que la dependencia nativa pesada sale de
`tk-net` hacia un binario, y es justificable porque sin eso el motor no puede
jugar con la red. Queda anotado en el ADR 0017 como consecuencia, no como
efecto colateral.

## Higiene previa (hecha antes de abrir la fase)

Tres defectos detectados en la revisión de cierre de la Fase 5, arreglados antes
de empezar porque los tres muerden a quien retome el trabajo:

1. Los valores por defecto de `python/az/train_az.py` eran la configuración que
   la campaña midió como **perdedora** (`--w-result 0.0 --w-margin 0.1` frente a
   los `1.0` / `0.01` adoptados, +221,1 Elo), y el comando documentado no pasaba
   ninguna de las dos banderas: reproducir la receta documentada entrenaba la red
   mala sin un solo aviso. Es la misma trampa que la Fase 4 ya pisó con
   `--w-result` en `python/nnue`.
2. `bins/tk-selfplay` no validaba `--m >= 2` ni `--simulations > 0`, al contrario
   que el agente `az`. Con `--m 1` no se ejecuta ni una simulación y el dataset
   resultante es autodestilación pura de la política, sin aviso y tras horas de
   cómputo.
3. `--seed` de `tk-selfplay` no generaba datos independientes, solo los barajaba
   (`mix(cfg.seed ^ i)`): era el primer arreglo pendiente declarado en el cierre
   de la Fase 5, y la Fase 6 necesita lotes independientes para el libro de
   aperturas.

## Deuda acotada de la Fase 5 que esta fase recoge

Detectada en la revisión de cierre, no bloqueante, para que no se pierda. Cada
una entra en el paso donde toca, no como trabajo suelto:

- **Ronda de Gumbel descartada por reloj:** solo `best_move` vuelve a la última
  ronda completada; `policy_target` y `visits` se calculan sobre el árbol final,
  que incluye la ronda abortada y su reparto asimétrico de simulaciones
  (`crates/tk-search/src/mcts.rs:699-754`). El addendum "Paso 4 (corrección)" de
  ADR 0016 dice que vuelven los tres. No contamina ningún dataset (el autojuego
  busca con presupuesto ilimitado, una sola ronda), así que es divergencia
  especificación/implementación: o se congelan los tres al final de cada ronda,
  o el ADR recibe un addendum que diga por qué solo uno. Va con el Paso 2.
- **Espera activa con jugada forzada:** con presupuesto solo de reloj y una sola
  candidata, `search_gumbel` no simula nada y el bucle de rondas quema el
  `movetime` entero girando en vacío (`mcts.rs:681-716`). Frecuente en finales,
  justo donde el reloj importa. Va con el Paso 2.
- **Sin test que cruce la frontera Rust↔Python del `.tkds`:** cada lado se
  prueba contra su propio empaquetador, así que intercambiar dos campos `i16`
  del registro (`result` y `margin`) dejaría ambos lados verdes y el único
  síntoma sería una red entrenada con etiquetas cruzadas. Hace falta un fixture
  pequeño generado de verdad por `tk-selfplay`, versionado, leído desde
  `python/az`. Va con el Paso 0.
- **`NetworkEvaluator` sin test directo** de su enmascarado/renormalización
  (`crates/tk-agents/src/net_eval.rs:88-138`): es el punto exacto donde se
  cruzan los contratos de `tk-net` y `tk-search`, y hoy solo se comprueba
  indirectamente que la búsqueda devuelve jugada legal. Va con el Paso 1, que es
  quien saca ese camino del laboratorio.

## Pasos

Cada paso termina con fmt, clippy `-D warnings`, tests verdes y un commit
convencional. Ninguna mejora de fuerza entra sin SPRT (brief §7.1).

### Paso 0 — Plan, ADRs y CI (`docs:`, `chore(ci):`)

- Este plan.
- **ADR 0017 — Motor competitivo**: el agente neuronal dentro de `tk-engine`
  (opción `NetFile`, relación con `EvalFile`/`NnueFile`/`TbPath`, qué agente
  construye el motor y con qué criterio), y el modelo de gestión de tiempo bajo
  reloj.
- **ADR 0018 — Libro de aperturas**: formato de fichero, cómo se construye, cómo
  se consulta y cómo se mide que aporta.
- **Addendum a ADR 0014** para los tres cambios de la pista de tablas de finales
  (cota binomial, simetría de turno con versión de formato nueva, lectura desde
  disco). Los dos últimos ya están diseñados y cuantificados en los addenda de
  2026-09-15 y 2026-09-16 de esa misma ADR; el addendum nuevo los pasa de
  "trabajo futuro" a "decidido, con su plan de verificación".
- `pytest` en `.github/workflows/ci.yml` para los cuatro proyectos de `python/`.

### Paso 1 — `tk-engine` juega con la red campeona (`feat(engine):`)

Hoy `bins/tk-engine/src/main.rs` construye un `Searcher` (alfa-beta) y expone
`EvalFile`, `TbPath` y `NnueFile`, pero **no** hay forma de que el motor TKP
juegue con la red: el agente más fuerte del proyecto solo existe dentro de
`tk-arena-cli`. Todo lo demás de esta fase (libro, interfaz, análisis, anclas
externas) pasa por este binario, así que va primero.

- Opción `NetFile` (string, como `NnueFile`): con valor, el motor responde con el
  agente Gumbel AlphaZero; sin valor, se comporta exactamente como hoy.
- El mapeo de `go` a `Budget` ya existe y sirve tal cual
  (`crates/tk-protocol/src/server.rs:69-86`, incluido el reloj por
  `wtime`/`btime`/`winc`/`binc` vía `clock_budget`): lo único que falta es qué
  agente hay al otro lado. Cualquier mejora del Paso 2 sobre `clock_budget`
  llega al motor sin tocar nada más.
- `info` durante la búsqueda: al menos jugada actual y valor, para que una
  interfaz pueda mostrar algo.

**Criterio:** un match de control de la arena entre `tkp:cmd=tk-engine,NetFile=…`
y `az:net=…` (el mismo fichero de red, mismo control de reloj) no muestra
diferencia de fuerza significativa: el motor por protocolo juega tan fuerte como
el agente en proceso. Si aparece diferencia, es sobrecoste de protocolo y hay
que explicarlo antes de seguir.

### Paso 2 — Gestión de tiempo bajo controles oficiales (`feat(search,arena):`)

Los controles oficiales son hasta 3 h por jugador y blitz de 7 min
(brief §2.1). Dos problemas conocidos y medidos:

- El gestor de tiempo es un marcador de posición: `remaining / 20 + inc / 2`
  (`crates/tk-arena/src/referee.rs:54`, ADR 0013). Nunca se ha medido.
- `mcts` consulta el reloj **cada 32 simulaciones** (`CHECK_EVERY`,
  `crates/tk-search/src/mcts.rs:370`, y la misma cadencia en `search_gumbel`,
  `:827`). El coste de un bloque de 32 crece con el árbol, y eso ya causó **19
  pérdidas por tiempo de `uct` sobre 24 partidas a `movetime=1000`**
  (`experiments/ELO.md` §Anomalía). Con controles largos el riesgo es mayor, no
  menor, y afecta también a `az` aunque hoy no se dispare.

**Criterio:** (1) cero faltas por tiempo en un gauntlet completo a `clock=` con
un control de blitz y otro largo, con el margen de gracia por defecto, y (2) el
gestor de tiempo nuevo gana al trivial por SPRT a `clock=` (`elo1 = 5`).

### Paso 3 — Tablas de finales del juego real (`feat(tablebase):`)

La ventaja competitiva declarada del proyecto ("nadie ha publicado tablas de
finales para este juego", brief §5 Fase 3) hoy no aporta ni un Elo en el juego
real: solo hay capas de Bestemshi, y el +263,4 Elo de la sonda se midió en
Bestemshi. Esta pista lo corrige sin perseguir resolver nada.

**3a — La cota está rota para 9×9; medir antes de generar (el gate del brief).**
`tk-tools tablebase-stats --ruleset kazakh` responde hoy `no representable` y
`NO CABE` **en todas las capas, incluida `s = 0`**, que es trivialmente
pequeña. No es un problema de combinatoria: `MAX_K = 15` en
`crates/tk-tablebase/src/canonical_index.rs:76` y 18 hoyos necesitan `k = 17`,
así que `binomial()` devuelve `None` para cualquier capa del juego completo. El
mensaje de ayuda del propio comando atribuye el `no representable` a que "las
capas grandes son de orden 10²⁵", que es cierto para las capas grandes y
falso para `s = 0`. Subir `MAX_K` a 17 (y revisar `MAX_N` en consecuencia; los
coeficientes siguen muy lejos de `u64::MAX`) devuelve la medición, que es el
paso obligatorio antes de generar nada. **Hasta que 3a no esté hecho, cualquier
número sobre cuántas capas caben en el juego real es una suposición.**

**3b — Simetría de turno en el índice.** Ya diseñada en el addendum de
2026-09-15 de ADR 0014 y cuantificada en el de 2026-09-16: una posición con
negras al mover es la misma que su espejo con blancas al mover, y como el valor
guardado es "piedras netas del lado que mueve", el valor del espejo es
**idéntico, no el opuesto**. Quita casi entero el factor ×2 por turno. Sobre
Kozdatu el efecto medido era `s = 9` de 5,48 a ~2,74 GiB y `s = 10` de 12,22 a
~6,11 GiB: una capa más. Requisitos que no se negocian, por la historia de esta
ADR (varias rondas perdidas con bugs sutiles de índice): test de biyección
exhaustivo, contraste contra fuerza bruta en un reglamento de juguete, y el
**caso de punto fijo** (composiciones que son su propio espejo) contado aparte,
no ignorado. Entra como **versión nueva de formato de fichero**: las 21 capas de
Bestemshi ya verificadas se siguen leyendo, no se invalidan.

**3c — Lectura de capas inferiores desde disco.** Hoy `tk-tbgen` no libera nunca
ningún sub-grafo ya resuelto, así que el techo es la RAM (8 GiB por defecto) y no
el disco (50 GiB), aunque el coste real por capa en disco sea la mitad o menos.
El addendum de 2026-09-16 ya señala el atajo que lo hace barato: dentro de un
descenso desde `(s, kazan_blanco)` toda capa inferior alcanzable tiene
`kazan_blanco' >= kazan_blanco`, así que no hay que releer la capa entera sino un
rango.

**3d — Generar.** Con 3a/3b/3c hechos: medir las capas de `kazakh`, documentar la
tabla de tamaños **antes** de lanzar nada (brief §5 Fase 3, "si una capa no cabe,
párate y repórtalo"), generar las que quepan y verificarlas con los dos métodos
que ya usó la Fase 3 (cross-check contra `tk-tools solve` y consistencia
inter-capa contra `tk-core`).

**3e — Que sirva de algo: sonda en el agente campeón.** Hoy `tb=` solo lo acepta
`ab` (`crates/tk-agents/src/spec.rs:361`). Sin esto, las capas del juego real no
tocan al agente más fuerte y el trabajo no se convierte en Elo. Entra en `az`
como evaluador exacto de hoja cuando la posición cae dentro de lo cargado.

**Criterio:** no es un número de capas fijado de antemano. Es: la medición de
`kazakh` publicada antes de generar, las capas que quepan generadas y
verificadas por los dos métodos, y la sonda en `az` midiendo ganancia por SPRT
en el juego completo. Si tras 3b/3c resulta que solo caben dos o tres capas y el
SPRT no distingue nada, ese resultado negativo se registra igual
(brief §7.1) y la pista se cierra ahí.

### Paso 4 — Libro de aperturas (`feat(book):`)

Construido con el motor más fuerte (Paso 1) y con la tabla de finales donde
llegue. Ojo con la dependencia de datos: el brief dice "contrastado con partidas
de maestros" y **no tenemos ninguna** (`data/games/` está vacío;
`experiments/corpus/` es corpus autogenerado para el ajuste Texel). O el libro se
construye solo con análisis propio y se dice así, o depende del Paso 5.

Referencias de dominio que el brief ya da y que sirven de comprobación de
cordura: la mejor primera jugada es `1.76`; también fuertes `1.43`, `1.87`,
`1.21`; `1.19` pierde casi de inmediato.

**Criterio:** el motor con libro gana al motor sin libro por SPRT a control de
reloj oficial, y el libro coincide con el conocimiento de maestros en la primera
jugada o la discrepancia está documentada y explicada.

### Paso 5 — Datos humanos: preguntar primero (`docs:`)

El brief marca esto como **pregunta obligatoria a Gonza antes de escribir nada**.
La tarea de esta fase es analizar qué permiten los términos de uso de PlayOK,
igGameCenter y playstrategy.org, presentarle las opciones y esperar. Si hay API o
exportación legítima, se usa; si no, no se hace. Sin respuesta, el Paso 4 se
cierra sin contraste humano y se dice en el cierre.

### Paso 6 — Interfaz mínima (`feat(ui):`)

Para que Gonza juegue contra el motor y analice sus propias partidas. Mínima de
verdad: tablero, jugar una partida contra el motor con un control de reloj,
cargar un `.tkn` y recorrerlo viendo la evaluación y la jugada preferida del
motor en cada posición. Se apoya en el Paso 1 por TKP, sin lógica de juego
propia duplicada.

### Paso 7 — Anclas externas y cierre (`docs:`)

- Sesiones manuales contra el motor de Shambayev (Android) y Toguz Arena (web),
  documentadas en `experiments/results/manual/`, que el brief §7.5 pide desde la
  Fase 1 y que no existe todavía.
- Duelo final de la escalera completa y cierre de la fase con el mismo formato
  que las anteriores.

### Banco de mejoras con Elo ya acotado (opcional, por SPRT, según presupuesto)

De la Fase 5, con su cota conocida; entran solo si pasan SPRT, en este orden de
interés:

1. Ventana de repetición más larga (3-8 generaciones) — la única palanca nueva
   que funcionó, hoy limitada por RAM, no por criterio.
2. Barrido de `c_visit` / `c_scale` / `c_puct` / `m` — ADR 0016 D7 los dejó como
   valores de partida a ajustar por SPRT y nadie los ha tocado.
3. Inferencia por lotes contra GPU en el autojuego — acotada en 50-80 Elo por el
   diagnóstico a igualdad de nodos.
4. Ponderar las posiciones de apertura en la pérdida — el sesgo apertura/final
   está confirmado en todas las rondas medidas y sin atacar.

## Criterios de aceptación de la fase

El brief §5 Fase 6 enumera entregables, no criterios medibles. Se fijan aquí:

| # | Criterio | Dónde se comprueba |
| --- | --- | --- |
| 1 | El motor TKP juega con la red campeona y sin pérdida de fuerza medible frente al agente en proceso | Paso 1 |
| 2 | Cero faltas por tiempo bajo controles de reloj oficiales, y el gestor nuevo gana al trivial por SPRT | Paso 2 |
| 3 | Medición de capas de `kazakh` publicada antes de generar; capas generadas verificadas por dos métodos; sonda en `az` medida por SPRT (positiva o negativa, pero medida) | Paso 3 |
| 4 | Motor con libro gana al motor sin libro por SPRT a control oficial | Paso 4 |
| 5 | Gonza puede jugar una partida completa contra el motor y recorrer un `.tkn` propio con evaluación | Paso 6 |
| 6 | Al menos una sesión manual documentada contra un motor externo no automatizable | Paso 7 |

## Riesgos

- **Bug sutil de índice en la simetría de turno.** Es el riesgo con historial
  real: ADR 0014 acumula cinco addenda de correcciones sobre el índice y el
  algoritmo. Mitigación: biyección exhaustiva, fuerza bruta en reglamento de
  juguete, caso de punto fijo contado explícitamente, y formato versionado para
  que un error no contamine lo ya verificado.
- **Que las capas de `kazakh` que quepan sean tan pocas que la sonda no mida
  nada.** Es un desenlace posible y aceptable: se registra como resultado
  negativo y la pista se cierra. Lo que no es aceptable es generar sin haber
  medido antes.
- **`ort` en el binario del motor.** Complica la compilación de `tk-engine` para
  quien solo quería alfa-beta. Mitigación: `NetFile` sin valor deja el motor
  funcionando exactamente como hoy; si la compilación se vuelve un problema
  práctico, la salida es una *feature* de Cargo, no revertir el paso.
- **Datos humanos bloqueados.** El Paso 5 puede terminar en "no se puede
  legalmente". Entonces el libro del Paso 4 se construye solo con análisis propio
  y el cierre lo dice. No es motivo para no hacer el libro.
- **Q6 y el reglamento kirguís.** Riesgo aceptado por Gonza (ver arriba). Lo que
  sí hace falta es que el cierre de la fase deje escrito, con su coste medido,
  qué habría que rehacer si Q6 se resuelve en contra.
