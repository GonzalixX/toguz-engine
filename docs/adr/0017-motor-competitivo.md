# ADR 0017 — Motor competitivo: red neuronal en `tk-engine` y gestión de tiempo

- **Estado:** Aceptado
- **Fecha:** 2026-09-17
- **Fase:** 6

## Contexto

El agente más fuerte del proyecto (`az`, con la red campeona
`experiments/nets/kazakh/az-gen7.onnx`) solo existe dentro de `tk-arena-cli`.
`bins/tk-engine` construye un `Searcher` (alfa-beta, `tk-search`) y expone por
TKP las opciones `Hash`, `EvalFile`, `TbPath` y `NnueFile`
(`bins/tk-engine/src/main.rs`), pero no hay forma de que el motor que habla el
protocolo juegue con la red. Todo lo demás de la Fase 6 (libro de aperturas,
interfaz, análisis de partidas, anclas externas) pasa por este binario, así
que va primero (`docs/plans/fase-6.md` §Paso 1).

El mapeo de `go` a `Budget` ya existe y cubre `movetime`, `depth`, `nodes` y
el reloj (`wtime`/`btime`/`winc`/`binc` vía `clock_budget`,
`crates/tk-protocol/src/server.rs:78-86`); no hace falta tocarlo para que el
motor tenga un agente nuevo detrás.

El gestor de tiempo bajo reloj (`clock_budget`,
`crates/tk-arena/src/referee.rs:54`) es, por diseño de ADR 0013, un
marcador de posición nunca medido: `remaining / 20 + inc / 2`. Aparte, la
cadencia con la que `tk-search::mcts` consulta el reloj (`CHECK_EVERY = 32`
simulaciones, `crates/tk-search/src/mcts.rs:370`) ya produjo 19 pérdidas por
tiempo de `uct` sobre 24 partidas a `movetime=1000`
(`experiments/ELO.md` §"Anomalía: `uct` se pasa de reloj a `movetime=1000`").
Con controles de hasta 3 h por jugador y blitz de 7 min (brief §2.1), ambos
riesgos importan más, no menos.

## Opciones

- **Cómo entra la red en `tk-engine`.** (a) Opción TKP nueva y exclusiva de
  otro evaluador (`NetFile`), mismo patrón que `NnueFile`/`TbPath`/`EvalFile`.
  (b) Reutilizar `NnueFile` para apuntar también a un `.onnx`, distinguiendo
  por extensión. Se descarta (b): mezclaría dos formatos y dos crates
  (`tk-nnue::quant` vs. `tk-net`) bajo un mismo nombre de opción, exactamente
  lo que ADR 0016 (addendum "Paso 4") ya evitó al no llamar `nnue=` al
  parámetro del agente `az`.
- **Prioridad entre evaluadores si se configuran varios a la vez.** (a)
  Combinarlos de algún modo (p. ej. NNUE de respaldo si la red no carga). (b)
  Exclusión estricta: `NetFile` manda si tiene valor, y un fallo de carga es
  un error duro, no una degradación silenciosa. Se elige (b), mismo criterio
  que `tb=`/`nnue=`/`net=` en `tk-agents` (ADR 0014 Paso 4, ADR 0015 addendum
  "Paso 5", ADR 0016 D8): la elección de evaluador es explícita, y un fallo
  de carga nunca se convierte en jugar peor sin avisar.
- **Dependencia de `ort` en el binario del motor.** (a) `tk-engine` enlaza
  `tk-agents` (y transitivamente `tk-net`/`ort`) igual que cualquier otro
  consumidor de agentes. (b) Una *feature* de Cargo que permita compilar
  `tk-engine` sin la rama de red, para quien solo quiera alfa-beta sin la
  dependencia nativa. Se elige (a) ahora; (b) queda anotada como salida
  documentada, no como trabajo de esta ronda.
- **Gestión de tiempo.** (a) Dejar `clock_budget` como está, confiando en el
  margen de seguridad. (b) Un gestor que estime jugadas restantes a partir de
  la posición, no de una constante. Se elige (b): en este juego las piedras
  solo salen del tablero (nunca vuelven a los hoyos), así que las piedras en
  juego son un estimador monótono y barato de cuánta partida queda.
- **Cadencia de comprobación del reloj en `mcts`.** (a) Dejar `CHECK_EVERY`
  constante y confiar en el margen de gracia. (b) Comprobar en cada
  simulación. (c) Adaptar la cadencia al coste medido del último bloque. Se
  aplaza la elección entre (b)/(c) a que exista un bench: es una ruta
  caliente y CLAUDE.md exige medir con `criterion` antes de optimizar.

## Decisión

- **D1.** `tk-engine` gana la opción TKP `NetFile` (string, vacío por
  defecto, mismo patrón de declaración que `NnueFile`). Con valor no vacío,
  el motor construye y juega con el agente Gumbel AlphaZero de `tk-agents`
  (`az:net=<ruta>`); con valor vacío, el motor se comporta exactamente como
  hoy (`Searcher` alfa-beta). El comportamiento por defecto no cambia.
- **D2.** `NetFile` tiene prioridad exclusiva sobre `NnueFile`/`EvalFile`: no
  hay mezcla de evaluadores. Si `NetFile` tiene valor y la red no carga, el
  motor falla con el error real (`NetError`/`BuildError` de `tk-agents`) en
  vez de degradar en silencio a alfa-beta — mismo criterio que `net=` en el
  agente `az` y que `tb=`/`nnue=`.
- **D3.** `bins/tk-engine` pasa a depender de `tk-agents` (y por tanto,
  transitivamente, de `tk-net` y `ort`) como dependencia normal, no solo de
  desarrollo. Consecuencia aceptada: el binario del motor arrastra ONNX
  Runtime, la primera vez que esa dependencia nativa sale de `tk-net` hacia
  un binario (`docs/plans/fase-6.md` §Prerrequisitos). Opción de una
  *feature* de Cargo para compilar el motor sin red queda documentada como
  salida si la compilación multiplataforma se vuelve un problema práctico;
  no se implementa ahora.
- **D4.** El mapeo de `go` a `Budget` no se reescribe:
  `crates/tk-protocol/src/server.rs` ya cubre `movetime`, `depth`, `nodes` y
  el reloj (`wtime`/`btime`/`winc`/`binc` vía `clock_budget`). Lo único que
  cambia con D1 es qué agente hay al otro lado.
- **D5.** La gestión de tiempo deja de ser el marcador de posición
  `remaining / 20 + inc / 2` de ADR 0013. El gestor nuevo estima cuántas
  jugadas quedan **a partir de la posición**, usando las piedras en juego
  como estimador monótono barato, en vez de asumir una constante. Mantiene
  el margen de seguridad y el mínimo de 1 ms de `clock_budget` actual. No
  entra sin ganar por SPRT al gestor trivial (`elo1 = 5`) a control de
  reloj; si no gana, se revierte y el resultado negativo se registra igual
  en `experiments/ELO.md` (brief §7.1).
- **D6.** La cadencia de `CHECK_EVERY = 32` deja de ser una constante fija
  sin medir. La decisión concreta — comprobar en cada simulación, o adaptar
  la cadencia al coste medido del último bloque — se toma con `criterion`
  delante, porque afecta a una ruta caliente de `tk-search::mcts`: el
  criterio es "la que no pierda nodos por segundo medibles y garantice no
  pasarse del margen de gracia", y el bench va antes que el cambio.

## Consecuencias

- El motor por protocolo pasa a jugar con la fuerza real del proyecto, no
  solo con alfa-beta: desbloquea libro de aperturas, interfaz y anclas
  externas de la Fase 6, todos apoyados en `tk-engine`.
- Coste aceptado: `tk-engine` arrastra ONNX Runtime incluso cuando `NetFile`
  se deja vacío. Mitigado por D1 (comportamiento por defecto sin cambios) y
  documentado como riesgo con su salida (*feature* de Cargo) en
  `docs/plans/fase-6.md` §Riesgos.
- Comprobación de que D1-D4 no introducen sobrecoste de protocolo: un match
  de control de la arena entre `tkp:cmd=tk-engine,NetFile=…` y `az:net=…`
  (mismo fichero de red, mismo control de reloj) no debe mostrar diferencia
  de fuerza significativa. Si aparece diferencia, es sobrecoste de protocolo
  (serialización, latencia de proceso) y hay que explicarlo antes de seguir
  con el resto de la fase.
- D5 y D6 son mejoras de fuerza y de robustez, no cambios de contrato: cada
  una se mide por separado (SPRT para D5, `criterion` para D6) y ninguna
  entra sin pasar su propio criterio, siguiendo la regla general del
  proyecto de que nada de fuerza entra sin medir.

## Addendum (2026-09-17) — D6 medido: la cadencia del reloj no era la causa dominante

D6 daba por hecho que el exceso de reloj que tumbó a `uct` a `movetime=1000`
(19 `timeout` sobre 24 partidas, `experiments/ELO.md` §"Anomalía") venía de que
`mcts` solo miraba el reloj cada 32 simulaciones. Medido con `criterion` antes
de tocar nada, como el propio D6 exigía, **esa hipótesis era incompleta**, y
conviene dejar escrito por qué para que nadie la reabra por el mismo camino:

- Una llamada a `Instant::now()` cuesta unos **40 ns**, tres órdenes de
  magnitud por debajo de una simulación (decenas de µs). Bajar `CHECK_EVERY`
  de 32 a 1 no cuesta nodos por segundo medibles, pero **por sí solo tampoco
  arregla el exceso**: 16,6 ms → 13,8 ms de media, sin significación
  estadística.
- La causa real es que cada nodo del árbol tenía su lista de hijos asignada en
  el montón. Soltar un arena de ~850.000 nodos —el tamaño real de una búsqueda
  de un segundo con *rollout*— costaba unos **16 ms** en liberaciones
  individuales, y ese coste caía **dentro** de la llamada cronometrada, después
  de que la búsqueda ya hubiera decidido parar. Con los hijos en un array de
  capacidad fija, `Node` deja de necesitar `Drop` y soltar la arena entera pasa
  a ser prácticamente gratis.
- Resultado: exceso medio de **16,6 ms a 5,7 ms** con *rollout* y **4,3 ms**
  con evaluación por red, contra un margen de gracia por defecto de 50 ms.
  `CHECK_EVERY = 1` se mantiene porque es gratis y elimina un contribuyente
  residual, pero **no es lo que arregló el problema**.
- Techo residual conocido y no atacado: los ~5 ms que quedan son la
  desasignación del propio buffer del arena al final de la llamada. Quitarlo
  exigiría reutilizar el arena entre búsquedas; no se ha hecho porque ya está
  siete veces por debajo del margen de gracia.

Lección de método, que es lo que justifica este addendum: la explicación
plausible y la causa medida no coincidieron, y el orden "medir antes de
optimizar" del brief §8 es justamente lo que evitó cambiar la constante,
declararlo arreglado y seguir perdiendo partidas por reloj.

## Addendum (2026-09-17) — D2 se refería a los evaluadores, no a los complementos

D2 dice que `NetFile` tiene "prioridad exclusiva" sobre las demás opciones. La
frase se escribió pensando en los **evaluadores**, que son alternativas entre
sí: `EvalFile` (rasgos), `NnueFile` (red pequeña en la búsqueda clásica) y
`NetFile` (red de política/valor con Gumbel). Elegir uno descarta a los otros,
y eso sigue vigente.

**`TbPath` y `BookFile` nunca estuvieron dentro de esa exclusividad**, y leerlo
así tuvo consecuencias: el motor aplicaba `TbPath` solo al `Searcher` clásico,
que con `NetFile` activo no se usa para nada, así que pedir "red neuronal más
tablas de finales" daba exactamente lo mismo que pedir la red sola, **en
silencio**. Eso vaciaba buena parte del sentido del Paso 1 —que el motor por
protocolo juegue con la fuerza real del proyecto— y del Paso 3e, que existe
precisamente para que las tablas del juego real lleguen al agente más fuerte.
Se descubrió montando el tablero web, no midiendo: no había ninguna medición
que lo hubiera cazado, porque las dos configuraciones jugaban igual.

Corregido: cuando `NetFile` tiene valor, el agente se construye con `tb=` y
`book=` si esas opciones tienen valor. Como `setoption` puede llegar en
cualquier orden por el protocolo, el agente se reconstruye cuando cambia
cualquiera de las tres, y hay un test que exige que el orden de llegada no
altere la jugada.

La lectura correcta de D2, entonces: `EvalFile`, `NnueFile` y `NetFile` son
**alternativas**; `TbPath` y `BookFile` son **complementos** que se suman a
cualquiera de ellas.

## Addendum (2026-09-17) — D5 medido: el gestor adaptativo no pasa, y se revierte

D5 se puso a sí mismo la condición de ganar al gestor trivial de ADR 0013 por
SPRT antes de adoptarse. Se midió dos veces.

La primera no pudo decidir, y el motivo era de diseño: como el gestor era
simétrico por partida, solo cabía comparar **dos series independientes** del
mismo agente contra una referencia común (+146,2 y +136,0 Elo, intervalos muy
solapados). Eso no tiene potencia para distinguir un reparto de reloj.

Para poder decidirlo se implementó en la arena un gestor **por lado**, atado
al agente y no al color, de modo que se intercambie junto con los colores en
la segunda partida del par —si se atara al color, la ventaja de las blancas
contaminaría la medición—. Con eso, la comparación directa: **−2,2 Elo
[−23,0, +18,6]**, 400 pares a `clock=8000+80`, SPRT sin decisión, LLR −0,21,
que nunca se acercó a ninguna cota. **Cero faltas por tiempo en las 800
partidas con los dos gestores**, que es el criterio duro del Paso 2 y sí se
cumple.

**Decisión: el gestor por defecto vuelve a ser el trivial.** No porque gane
—no gana—, sino porque el brief §7.1 dice que sin SPRT no entra y el titular
se queda. El adaptativo sigue implementado, seleccionable y con su
calibración documentada: no es trabajo tirado, es trabajo sin adoptar.

**Lo que esta medición no responde, y conviene no olvidarlo:** se midió a 8
segundos de base. Los controles oficiales son de hasta 3 horas por jugador y
blitz de 7 minutos, que es justo donde un estimador de jugadas restantes
debería notarse. Una sola partida a ese control dura más que las 800 de esta
medición juntas, así que la pregunta de si importa en torneo real sigue
abierta y esta máquina no puede contestarla. El criterio de reapertura es
tener forma de medir a un control realista, no otra ronda al mismo.

Consecuencia menor anotada: `bins/tk-play` llama directamente al estimador
adaptativo, así que de momento no sigue este defecto. Es inconsistente y hay
que alinearlo.

## Nota de cierre (2026-09-18) — la inconsistencia de `tk-play` queda alineada

El addendum anterior dejó anotado que `bins/tk-play` llamaba directamente al
estimador adaptativo y por tanto no seguía la reversión al gestor trivial. Ya
está alineado: usa `clock_budget_trivial`, el mismo que el servidor del
protocolo y el gestor por defecto de la arena.

**No se le ha añadido un selector de gestor** como el que tiene la arena, y es
una decisión, no un olvido: `tk-play` es una herramienta interactiva para jugar
contra el motor, no un banco de medición, y el caso de uso que justificaría el
selector —comparar los dos gestores o recalibrar uno— ya vive en
`tk-arena-cli`, que es donde se midieron. Duplicar esa superficie aquí no
tendría consumidor.

## Addendum (2026-09-18) — D3 no era la primera vez que `ort` salía de `tk-net`

D3 decía que `bins/tk-engine` arrastrando ONNX Runtime era "la primera vez
que esa dependencia nativa sale de `tk-net` hacia un binario". Es falso desde
la Fase 5: `bins/tk-selfplay` ya depende de `tk-net` directamente, y
`bins/tk-arena-cli`/`bins/tk-tools` ya la arrastraban transitivamente vía
`tk-agents`. Con la incorporación de `tk-engine` en esta fase, **cuatro de los
seis binarios del workspace enlazan ONNX Runtime** (`tk-tools`,
`tk-arena-cli`, `tk-engine` y `tk-selfplay`); los dos que no lo hacen son
`bins/tk-tbgen` —solo `tk-core` y `tk-tablebase`— y `bins/tk-play`.
Comprobado con `cargo tree -p <binario> -e normal | grep tk-net`.
El riesgo que D3 describía —coste de compilación y
enlazado nativo— sigue siendo real, pero no era nuevo de la Fase 6: ya se
había aceptado en la Fase 5 al introducir `tk-net`/`ort` (ADR 0016).
