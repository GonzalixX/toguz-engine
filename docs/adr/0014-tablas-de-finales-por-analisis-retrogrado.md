# ADR 0014 — Tablas de finales por análisis retrógrado: índice, algoritmo y formato

- **Estado:** Aceptado
- **Fecha:** 2026-09-14
- **Fase:** 3

**Estado vigente (2026-09-18):** el motor de punto fijo por componentes
fuertemente conexas (`crates/tk-tablebase/src/fixpoint.rs`) está verificado
de forma independiente y se da por **correcto y cerrado** (addendum "quinta
ronda", 2026-09-14, sin cambios en esta ronda). La conexión de ese motor con
el juego real (`solve_layer`) está **corregida** (commit `05bd91a`,
2026-09-15): implementa la solución del addendum 2026-09-15 "la corrección de
D2 propuesta arriba no ahorra lo que parecía; la solución real es más
simple" — sub-problemas independientes por `kazan_blanco` exacto dentro de
cada capa, cortando a cero sin construir ningún grafo en cuanto uno de los
dos kazanes ya alcanza `win_threshold`. Verificado con (a) un `Ruleset` de
juguete de umbral alcanzable dentro de sus capas pequeñas (hand-derivado,
`crates/tk-tablebase/src/solve.rs::tests::hand_verified_ground_truth_on_a_threshold_reachable_toy_ruleset`),
(b) verificación cruzada contra `tk-tools solve` sobre Bestemshi real
(`s = 0..6`, muestreando repartos de `kazan_blanco` cerca y lejos del
umbral): 0 discrepancias sobre 35 muestras, pero de esas solo 2 se prueban de
verdad por búsqueda exhaustiva (29 son terminales triviales, 4 quedan sin
resolver dentro del presupuesto — `solve` no escala más allá de `s ≈ 6-7`),
test `tablebase_layer_matches_tk_tools_solve_across_boundary_and_safe_splits`
en `bins/tk-tools/tests/tablebase_cross_check.rs`, y (c) consistencia
inter-capa contra jugadas legales reales de `tk-core` (sin búsqueda, escala a
cualquier `s`; necesaria pero no suficiente por sí sola — no descarta un punto
fijo espurio autoconsistente, eso ya lo descarta (a) sobre el motor genérico —
pieza complementaria, no sustituta): 9.406/9.406 muestras correctas (9.036
no terminales vía negamax de sucesores reales, 370 terminales vía
`tk_eval::terminal_score`), 0 discrepancias, muestreo pseudoaleatorio de
semilla fija (500 índices por sub-grafo, tras que una ronda de revisión
encontrara sesgado el muestreo por cuartiles fijos inicial) en
`s ∈ {0,1,2,4,6,10,14,18,20}`, test
`tablebase_layer_is_consistent_with_tk_core_successors` en
`bins/tk-tools/tests/tablebase_layer_consistency.rs` (ambos tests ignorados
por defecto, exigen capas ya generadas). `bins/tk-tools tablebase-stats` ya
no subestima la RAM real: antes solo contaba el sub-grafo activo
(~230 B/entrada de una capa), ahora también cuenta lo que `tk-tbgen` deja
cacheado sin liberar (todas las capas inferiores y los `kazan_blanco` ya
resueltos de la propia capa, 2 B/entrada cada uno) — con el presupuesto por
defecto (8 GiB RAM / 50 GiB disco), Bestemshi da "cabe" hasta `s = 20`
(7,93 GiB, cerca del límite) y "NO CABE" desde `s = 21` (11,35 GiB). El
formato de fichero en disco no cambió en esta ronda (mismo
`Header`/`FORMAT_VERSION = 1`, sin `kazan_blanco` en la cabecera; riesgo de
robustez documentado en `docs/plans/fase-3.md` §Riesgos). **`s = 0..20` de
Bestemshi está completo y verificado** en
`experiments/tablebases/bestemshi/{0..20}` (gitignored, no comiteadas);
`s = 21` en adelante no cabe en el presupuesto actual y queda como paso
manual documentado, no generado (`docs/plans/fase-3.md` §Paso 3). Una
simetría de turno no aprovechada en el índice canónico, que podría reducir a
la mitad cómputo y almacenamiento, queda documentada como trabajo futuro
explícito en el addendum 2026-09-15 "simetría de turno no aprovechada" (el
último de este documento), no implementada por decisión expresa (invalidaría
las 21 capas ya generadas y verificadas).

`MAX_K` vigente es 17 (subido de 15 en la Fase 6, `canonical_index.rs`,
documentado en `docs/tablebase-format.md`). Las capas realmente generadas en
disco son Bestemshi `s = 0..20` (de sus 51 capas) y `kazakh` (juego real)
`s = 0..7` (con tuzdik y simetría de turno, Fase 6); los valores de 12 y 15
que aparecen más abajo en este ADR son históricos, de antes de esas dos
ampliaciones.

## Contexto

El brief §5 Fase 3 pide tablas de finales por análisis retrógrado, con el patrón de Awari (Romein & Bal 2003): capas por piedras en juego (monótonamente decreciente, ADR 0002/D5 de esta fase), marcador separado de posición, y una estimación de memoria/disco documentada **antes** de programar cada capa, parándose si no cabe. Orden de trabajo fijado por el brief: (1) Bestemshi entero, (2) Kozdatu acotado, (3) juego completo capa a capa según lo que aguante el hardware.

Bestemshi (`Ruleset::bestemshi()`, `crates/tk-core/src/ruleset.rs`) tiene `tuzdik_enabled: false`: es el único reglamento sin tuzdik, lo que lo hace bastante más simple de indexar que Kozdatu o el juego completo. Aun así, la capa de más piedras en juego (50, la posición inicial) tiene una cota combinatoria `C(50+9, 9) ≈ 2,86·10¹⁰` distribuciones de piedras en 10 hoyos — del mismo orden de magnitud que las tablas de Awari (piedras reales de la partida completa, no solo la capa mayor de Bestemshi). "Bestemshi es el banco de pruebas de oro" (brief) es cierto en tamaño *relativo* al juego completo (9×9, cota de orden 10²⁵), no en tamaño absoluto: sus capas grandes no caben en RAM de un portátil sin ingeniería de disco. `tk-search::Searcher::probe_tablebase` ya existe como punto de sonda (stub, devuelve `None` siempre, comentario "Fase 3").

`tk-core` no expone ninguna operación de "deshacer sembrado de forma inversa" (reconstruir predecesores a partir de un índice): solo `legal_moves`/`make_move`/`unmake_move` hacia delante. Añadir inversión de jugadas sería tocar un contrato nuevo de `tk-core` y CLAUDE.md pide preguntar antes; se evita.

## Opciones

Índice: (a) incluir los kazanes en la clave (como hace la zobrist del núcleo, ADR 0004), (b) separarlos como en Awari (clave = piedras restantes + estado + turno; valor = margen relativo, sin los kazanes) y sumar el marcador acumulado en la sonda. Algoritmo dentro de una capa (los movimientos que no capturan quedan en la misma capa y pueden ciclar): (i) construir listas de predecesores explícitas e iterar sobre ellas (clásico en ajedrez), (ii) barrido hacia delante con punto fijo: releer repetidamente las posiciones no resueltas de la capa y comprobar sus sucesores hasta que no cambie nada. Formato de fichero: (I) un `HashMap`/base de datos genérica, (II) un vector plano indexado por una función de índice canónica biyectiva (perfect hashing sobre composiciones), con fichero binario por capa y checksum.

## Decisión

- **D1 — Crates.** `crates/tk-tablebase` nuevo, depende solo de `tk-core` (igual que `tk-protocol`, sin ciclos). Contiene el índice, el generador y el probador. `bins/tk-tbgen` (binario de generación offline, puede tardar horas/ejecutarse por capas) y `bins/tk-tools tablebase-stats` (mide sin generar, ver D6). `tk-search` importa `tk-tablebase` solo para `probe_tablebase`; sigue habiendo compilación sin tablas (todas son opcionales, cargadas por ruta como los pesos de `tk-eval`).
- **D2 — Separación marcador/posición (Awari).** La clave de una posición dentro de una capa es `(hoyos: [u8; 2·pits_per_side], tuzdik: TuzdikKey, turno)`, **sin los kazanes**. `TuzdikKey` es `()` cuando `!Ruleset::tuzdik_enabled` (Bestemshi: la clave es solo hoyos + turno) y `(Option<u8>, Option<u8>)` (hoyo del tuzdik propio/rival, si existen) en reglamentos con tuzdik. El valor guardado es un **margen relativo** `i16` (piedras, no centésimas — distinto de `Score`, que sí las usa; conversión explícita en la frontera con `tk-eval`/`tk-search`): piedras netas que ganará el lado al mover desde aquí hasta el final con juego perfecto, sin contar lo ya capturado. Para usarlo como `Score` en la búsqueda: `Score::from_stones(kazan_propio - kazan_rival + valor_tabla)`. Cierra la reapertura de Q3 que dejó pendiente ADR 0012 D4 para tablas de finales: el valor terminal de una capa de tabla de finales es exacto por construcción, no hace falta ninguna otra convención de reparto.
- **D3 — Capas.** Una capa = todas las posiciones con exactamente `s` piedras en juego (`s` de `0` a `total_stones(ruleset)`), calculado como `total_stones - kazan[0] - kazan[1]`. Se resuelven en orden **ascendente de piedras capturadas** (de `s` pequeño, cerca del final, hacia `s` grande, la posición inicial): una jugada que captura mueve a una capa con `s' < s` ya resuelta; una jugada que no captura se queda en la misma capa `s`.
- **D4 — Algoritmo dentro de una capa: barrido hacia delante con punto fijo** (opción ii), no listas de predecesores. Para la capa `s`: (1) evaluar directamente con `Position::is_terminal`/`Outcome` toda posición ya terminal (umbral, atsyrau, tablero vacío — ADR 0005, orden ya implementado en `tk-core`; el análisis retrógrado nunca reimplementa esa lógica, la reutiliza); (2) para el resto, valor provisional "desconocido"; (3) iterar: para cada posición no resuelta, mirar sus jugadas legales — las que capturan usan el valor ya fijo de la capa inferior, las que no capturan usan el valor (si ya está resuelto) del sucesor en la misma capa — y fijar el máximo si mejora sobre lo ya probado; repetir hasta que una pasada completa no cambie ningún valor; (4) lo que sigue sin resolver al converger es un **ciclo sin progreso forzable por ninguno de los dos lados**: se fija a `0` (empate por repetición, igual que Awari con sus bucles de 11 y 13 piedras). Coste: varias pasadas por capa en vez de una propagación dirigida por predecesores; aceptado porque `tk-core` no ofrece inversión de jugadas y añadirla no entra en esta fase (contrato nuevo, se preguntaría primero). `[DECISIÓN A MEDIR]`: si el número de pasadas hasta converger resulta impracticable en las capas grandes, se reconsidera construir predecesores explícitos con un ADR nuevo.
- **D5 — Formato de fichero.** Un fichero binario por `(ruleset, capa s)` en `experiments/tablebases/<ruleset>/<s>.tbz` (nombre provisional): cabecera (versión de formato, `ruleset`, `s`, número de entradas, checksum CRC32 del cuerpo) + vector plano de `i16` indexado por una función de índice canónica y biyectiva sobre "composiciones de `s` en `2·pits_per_side` partes" cruzada con `TuzdikKey` y turno (D2) — no un `HashMap`: acceso por índice calculado, no por hash, para que la sonda en `tk-search` sea O(1) sin asignación. La función de índice y su inversa (para depuración) viven en `tk-tablebase` y se documentan en `docs/tablebase-format.md` (a crear en el Paso 0 del plan de fase). Los ficheros no se commitean (pesan GB); van a `.gitignore` como `experiments/corpus/`, y se regeneran con `tk-tbgen`.
- **D6 — Medir antes de generar (brief, obligatorio).** Antes de lanzar la generación real de cualquier capa, `bins/tk-tools tablebase-stats --ruleset <r> [--layer s]` calcula y **muestra sin generar nada**: la cota combinatoria de cada capa (fórmula cerrada), y por muestreo/BFS acotado una estimación del número de posiciones realmente alcanzables (la cota combinatoria sobrestima mucho: no toda distribución de piedras es alcanzable por sembrado legal desde la posición inicial). Si una capa estimada no cabe en el presupuesto de la máquina (por defecto 8 GB RAM / 50 GB disco, izquierda configurable), el generador se **niega a lanzarla** y lo reporta, tal como pide el brief; no hay bypass silencioso.
- **D7 — Verificación.** El valor de cualquier posición ya resuelta por tabla de finales debe coincidir con `tk-tools solve` (búsqueda alfa-beta en modo `prove`, ADR existente D9 de la Fase 2) cuando este último termine en un tiempo razonable — se usa como validación cruzada independiente en un conjunto de posiciones de muestra, no como fuente de verdad (la tabla de finales es exacta por construcción; `solve` puede no terminar). Test de round-trip del formato de fichero (D5): escribir y releer una capa pequeña generada en memoria debe dar los mismos valores, y el checksum debe detectar corrupción.

## Addendum (2026-09-14) — D4 era incorrecto: el barrido "solo mejora" no converge a un valor bien definido

Al implementar el Paso 3 del plan, un test de fuerza bruta (minimax exhaustivo independiente, sin poda, sobre un `Ruleset` de juguete de 2 hoyos por lado) demostró que el algoritmo de D4 tal como estaba escrito — "iterar: ... fijar el máximo si mejora sobre lo ya probado; repetir hasta que una pasada completa no cambie ningún valor" — **depende del orden de barrido** y puede converger a resultados mutuamente inconsistentes según se recorra la capa de forma ascendente o descendente. Con un solo hoyo por lado (sin alternativas reales dentro de un ciclo) el defecto nunca se manifiesta; con dos hoyos aparece de inmediato. Causa: la regla permite que una posición fije su valor a partir del valor **todavía provisional** de un sucesor de la misma capa, y esa "mejora" nunca se revisa cuando el sucesor mejora después — que es precisamente lo contrario de lo que necesita, porque la contribución de un movimiento sin captura es `-valor(sucesor)` (signo negamax): cuando el valor del sucesor **sube**, la contribución que ofrece **baja**, así que "solo mejorar, nunca revisar a la baja" dirige la actualización en el sentido equivocado justo en el caso que importa.

**Algoritmo corregido**, que sustituye a D4 en este punto (el resto de D4 — terminales primero, capas resueltas de abajo arriba, ciclos sin escapatoria a `0` — sigue vigente):

1. Terminales de la capa: valor exacto inmediato (`Outcome`/margen relativo, sin cambios).
2. El resto empieza "sin resolver" (equivalente a `-∞`: no utilizable todavía como opción de ningún otro nodo).
3. **Relajación a punto fijo por barridos completos, no un único paso "solo mejora":** en cada pasada, recalcular el valor de **toda** posición (resuelta o no) como el máximo entre (a) sus jugadas de captura (contribución fija, ya conocida por venir de una capa inferior ya resuelta) y (b) sus jugadas sin captura cuyo destino **ya tiene un valor actual** (usar ese valor actual, aunque no sea definitivo — es la mejor información disponible en esa pasada), ignorando los destinos aún sin resolver. Repetir pasadas completas mientras algún valor cambie (puede cambiar más de una vez, y puede *subir* en pasadas sucesivas a medida que sus sucesores mejoran — no se congela en la primera mejora).
4. Cuando una pasada completa no cambia nada y quedan posiciones sin resolver, son un **componente sin escapatoria forzable** (D4 original): fijarlas a `0` de una vez, y **volver al paso 3** — el `0` recién asignado puede a su vez mejorar el valor de posiciones que ya tenían un valor fijado por otra vía (si `0` es mejor que lo que tenían), así que hace falta otra ronda completa de relajación, no basta con propagar el `0` una sola vez.
5. Termina cuando una pasada completa no cambia nada y no queda ninguna posición sin resolver. Convergencia garantizada: cada cambio real o resuelve una posición antes desconocida (a lo sumo una vez por posición) o aumenta un valor ya entero dentro de un rango acotado (el margen no puede exceder las piedras de la capa), así que el número total de cambios está acotado.

Es exactamente el mismo algoritmo que ya validó el propio test de fuerza bruta como oráculo independiente (propagación por punto fijo, sin listas de predecesores explícitas — D4 sigue evitándolas, ADR 0014 D1/§Contexto: `tk-core` no expone inversión de jugadas), pero **recalculando toda la capa en cada pasada en vez de congelar tras la primera mejora**, y con el paso 4 (colapsar a `0` y volver a relajar) explícito como parte del propio bucle, no como un paso final único.

Pendiente de reverificar contra el mismo test de fuerza bruta (y contra el nuevo test de independencia del orden de barrido, que se añade como regresión permanente, no solo diagnóstica) antes de generar ninguna capa real de Bestemshi.

## Addendum (2026-09-14) — el addendum anterior también era incorrecto; algoritmo correcto por iteración de valor síncrona

El algoritmo del addendum anterior (recalcular toda la capa cada pasada, permitiendo que un valor suba en pasadas sucesivas) **sí** resultó independiente del orden de barrido, pero converge a un punto fijo **distinto y equivocado**: en el mismo `Ruleset` de juguete de 2 hoyos, diverge ya en `s=3` frente al oráculo independiente de listas de predecesores (posición `[0,0,0,3]`, negras a mover: barrido da `-3`, el oráculo da `+3` — cambio de signo, no redondeo). Poner un "suelo" con el valor de la pasada anterior en cada recálculo (es decir, volver a la regla "solo mejora" pero conservando el paso de colapsar y volver a relajar) arregla `s=3` pero **reintroduce** la dependencia del orden en `s=4`. Ninguna de las dos variantes naturales del addendum anterior es simultáneamente independiente del orden y correcta.

Causa de fondo (ahora sí identificada con precisión): esto no es un fallo de implementación, es que el punto fijo `valor(v) = máx(...)` de un grafo con ciclos **no tiene una única solución autoconsistente** en general — distintos esquemas de iteración pueden converger a puntos fijos distintos, todos "estables" pero solo uno es el valor de teoría de juegos correcto (el que corresponde a juego óptimo con la convención de que la partida infinita sin salida vale `0`). Encontrar ESE punto fijo concreto exige un esquema de iteración con la semántica correcta, no cualquier recorrido que converja.

**Algoritmo correcto: iteración de valor síncrona (Jacobi), sembrada en `0`**, técnica estándar para juegos de recompensa terminal con una salida por defecto (equivalente a resolver la sucesión de "juegos truncados a `k` semijugadas de profundidad" y tomar el límite cuando `k → ∞`; converge en un número finito de iteraciones porque los valores son enteros acotados por las piedras de la capa):

1. Terminales de la capa: valor exacto fijo desde el principio, nunca se recalculan.
2. **Todo el resto arranca en `0`** (no en "sin resolver"/`-∞` como proponían los dos intentos anteriores — sembrar en `0` es directamente la hipótesis "0 pasos de búsqueda más allá de aquí = empate", coherente con D4: una partida infinita sin salida vale `0`).
3. Iterar por pasadas **síncronas** (Jacobi, no Gauss-Seidel): en la pasada `k+1`, calcular el valor de cada posición usando **únicamente los valores de la pasada `k` completa** (una foto fija de toda la capa antes de empezar la pasada) — nunca un valor ya actualizado dentro de la misma pasada `k+1`. `valor_{k+1}(v) = máx` entre sus jugadas de captura (contribución fija) y, para cada jugada sin captura a un sucesor `v'` de la misma capa, `-valor_k(v')`.
4. Repetir hasta que una pasada no cambie ningún valor (`valor_{k+1} == valor_k` en toda la capa): ese es el punto fijo correcto.

Diferencia clave frente a los dos intentos previos: ninguno sembraba en `0` desde el principio (ambos trataban lo no resuelto como inutilizable hasta que algo lo "activara", y colapsaban a `0` solo al final como parche) y el intento anterior usaba recálculo Gauss-Seidel (cada posición veía valores ya actualizados de otras posiciones de la misma pasada, no una foto fija) — la combinación semilla-en-`0` + estrictamente síncrona es la que corresponde a la teoría de juegos terminal-reward estándar (Everett 1957, juegos recursivos; equivalente a la iteración de valor de una MDP con factor de descuento 1 y un estado absorbente de recompensa `0`).

**Red de seguridad si esto también fallara contra el oráculo:** el propio test de fuerza bruta ya usa, como referencia independiente, propagación por listas de predecesores (construidas en memoria durante una pasada hacia delante sobre la capa — sin inversión de jugadas en `tk-core`, solo invertir el pequeño grafo de aristas "sin captura" ya enumerado, D1 no cambia) con una cola de propagación tipo Bellman-Ford. Esa técnica **ya está validada empíricamente en dos rondas de pruebas adversariales** (encontró los dos bugs anteriores) y es la que usan en la práctica los solucionadores reales de Awari/Kalah/tablas de ajedrez. Si la iteración síncrona de este addendum tampoco pasa el oráculo, la siguiente decisión no es intentar una cuarta variante por instinto: es adoptar directamente el algoritmo de predecesores del propio oráculo como el algoritmo de producción (dejaría de ser "el oráculo de test" y pasaría a ser D4), documentándolo con otro addendum.

## Consecuencias

- Bestemshi puede quedar **parcialmente resuelto** en esta fase (las capas con pocas piedras en juego, cerca del final) si D6 determina que las capas grandes no caben; el brief lo permite explícitamente ("si una capa no cabe, párate y repórtalo"). El criterio de aceptación del brief ("Bestemshi resuelto y contrastado con búsqueda exhaustiva") se cumple capa a capa: se documenta hasta qué `s` está resuelto y verificado, y el resto queda como trabajo futuro con su estimación de recursos.
- `probe_tablebase` en `tk-search` pasa de `None` fijo a cargar (opcionalmente, por ruta) los ficheros de capas resueltas y consultarlas en la búsqueda; se mide su ganancia de Elo por SPRT antes de activarla por defecto (criterio de aceptación del brief).
- Kozdatu y el juego completo reabren D2 (`TuzdikKey` no trivial) y D6 (capas mucho mayores); esta ADR ya deja el diseño preparado para ambos, pero su generación real es trabajo posterior explícito en el plan, no de esta ADR.
- Si D4 (barrido con punto fijo) resulta demasiado lento en la práctica, se sustituye por listas de predecesores explícitas con un addendum, lo que sí exigiría decidir si se añade inversión de jugadas a `tk-core` o se reconstruyen predecesores solo desde `tk-tablebase` reindexando hacia delante (sin tocar el contrato de `tk-core`).

## Addendum (2026-09-14) — corrección de la cota combinatoria de la capa mayor de Bestemshi

El §Contexto de esta ADR da la cota combinatoria de la capa de 50 piedras en juego (posición inicial de Bestemshi, `2·pits_per_side = 10` hoyos, sin tuzdik) como `C(50+9, 9) ≈ 2,86·10¹⁰`. Un reviewer independiente, verificando con `math.comb` en Python, encuentra que el cálculo correcto de "composiciones de 50 piedras en 10 hoyos" es `C(50+10-1, 10-1) = C(59,9) = 12.565.671.261 ≈ 1,26·10¹⁰` — la cifra original estaba mal por más del doble. No se corrige el texto original del §Contexto (los ADR no se reescriben); esta nota es la corrección autorizada.

Recálculo del tamaño de la capa completa según D5 (vector plano de `i16`, sin `TuzdikKey` no trivial en Bestemshi, D2) y D6 (presupuesto por defecto 8 GB RAM / 50 GB disco):

```
layer_len(pits_per_side=5, s=50) = 2 · C(59,9)   [factor 2 por el turno, D2]
                                  ≈ 2,51·10¹⁰ entradas
tamaño en disco = layer_len · 2 bytes/entrada (i16)
                ≈ 5,03·10¹⁰ bytes ≈ 50,3 GB
```

Con la cifra original (`2,86·10¹⁰`) el tamaño resultante habría sido de ~114 GB, muy por encima del presupuesto por defecto de D6; con la cifra corregida (~50,3 GB) la capa mayor de Bestemshi queda **justo en el borde** del límite de disco de D6, no muy por encima como parecía antes. Esto no cambia ninguna decisión de esta ADR: D6 sigue exigiendo medir con `tablebase-stats` (Paso 2 del plan de fase) antes de generar nada, y el presupuesto por defecto de D6 no se toca. El mismo error aparecía en `docs/tablebase-format.md` (Paso 1 del plan), donde ya se ha corregido por separado.

## Addendum (2026-09-14) — el algoritmo de predecesores (el propio "oráculo") también depende del orden, y su respuesta ya usada dos veces como referencia era incorrecta

Siguiendo la "red de seguridad" del addendum anterior: la iteración síncrona (Jacobi) sembrada en `0` **también** falló contra el oráculo de listas de predecesores, exactamente en el mismo caso que los dos intentos previos (`s = 3`, `idx = 1`, posición `[0, 0, 0, 3]`, negras a mover, ruleset de juguete de 2 hoyos: Jacobi da `-3`, el oráculo da `+3`), y además en todas las demás posiciones de esa capa con alguna arista sin captura. Siguiendo la instrucción explícita de no improvisar una cuarta variante, `crates/tk-tablebase/src/solve.rs` adoptó el algoritmo de predecesores + cola de propagación (tipo Bellman-Ford) del propio oráculo como algoritmo de producción, tal como preveía el addendum anterior.

Al escribir el test de regresión obligatorio para esa promoción — comparar la cola procesada en orden FIFO (lo que pasa a ser producción) contra la misma cola procesada en orden LIFO — **las dos órdenes de la propia propagación por predecesores discrepan entre sí**, empezando también en `s = 3` (7 de las 40 entradas de esa capa difieren; la discrepancia crece con `s`: 72 de 240 en `s = 7`). Esto contradice directamente el argumento del segundo addendum de que la propagación por predecesores es "una computación de punto fijo mínimo textbook para una regla de actualización monótona" cuyo resultado no depende del orden: **no lo es**. La contribución que una posición ya resuelta `u` ofrece a su predecesor es `-valor(u)`, una función *decreciente* de `valor(u)`; un predecesor que fija su valor a partir de un `u` todavía no definitivo puede quedar con un valor demasiado optimista en cuanto `valor(u)` suba después, y esta regla de actualización ("solo sube, nunca se revisa a la baja") nunca lo corrige — es el mismo defecto de fondo que los dos intentos anteriores, disparado esta vez por el orden de la *cola de trabajo* en vez del orden del *barrido*.

Verificación independiente a mano (cota `|valor| ≤ s`, sustitución hacia atrás sobre las 9 posiciones completas de `s = 3`) mostró además que el valor que el oráculo llevaba dos rondas de tests dando por correcto en `idx = 1` (`+3`) **era el equivocado**: el valor real es `-3`, el mismo que daban los dos intentos ya descartados en esa posición concreta. Los cuatro algoritmos probados hasta ahora comparten el mismo defecto de fondo (dejan que una posición fije su valor a partir de un sucesor de la misma capa que todavía puede mejorar, sin volver atrás a corregirlo) por cuatro vías de implementación distintas (barrido, barrido con suelo, Jacobi de capa completa, predecesores/cola) — no es un accidente de cada implementación, es que **ninguna de las cuatro identifica primero qué posiciones son mutuamente interdependientes (forman un ciclo) antes de intentar darles un valor**.

## Addendum (2026-09-14) — algoritmo correcto: componentes fuertemente conexas primero, punto fijo solo dentro de cada una

El error de fondo común a los cuatro intentos anteriores: todos tratan la capa como un único problema de punto fijo homogéneo. Lo correcto es primero **descomponer el grafo de movimientos sin captura de la capa en componentes fuertemente conexas** (Tarjan o Kosaraju, hacia delante únicamente — no hace falta invertir jugadas, solo el pequeño grafo de aristas "sin captura" ya enumerado al generar la capa, D1 no cambia) y procesar el grafo de condensación (las CFC, como un grafo dirigido acíclico por construcción) en orden topológico inverso: una CFC solo se resuelve cuando **todas** las CFC a las que apunta ya están resueltas. Dentro de una CFC trivial (un único nodo sin autobucle) el valor es directo — todas sus aristas sin captura ya apuntan a CFC resueltas, sin ambigüedad. Dentro de una CFC con más de un nodo (o un nodo con autobucle), las aristas que **salen** de la CFC ya son constantes fijas (CFC resueltas antes) y solo las aristas **internas** son la incógnita real: se resuelven por iteración de valor síncrona (Jacobi) sembrada en `0`, pero restringida a los nodos de esa CFC — un sistema mucho más pequeño y ya aislado de cualquier interferencia con el resto de la capa.

Verificado a mano, como comprobación mínima independiente de `tk-core` y de cualquier ruleset real (un sistema de solo dos ecuaciones, resoluble sin ambigüedad): sea A con una única jugada sin captura hacia B, y B con dos jugadas: una sin captura de vuelta a A, y una de captura con contribución fija `+5`. `{A, B}` es una única CFC (A→B y B→A). Las ecuaciones son `valor(A) = -valor(B)` y `valor(B) = máx(-valor(A), 5)`; sustituyendo, `valor(B) = máx(valor(B), 5)`, que admite espuriamente cualquier `valor(B) ≥ 5` por álgebra pura — la iteración de valor síncrona sembrada en `0`, restringida a `{A, B}`, converge a la solución correcta (la mínima, la única alcanzable por juego real) sin ambigüedad:

```
pasada 0: valor(A)=0,  valor(B)=0
pasada 1: valor(A)=-valor(B)_0=0        valor(B)=máx(-valor(A)_0,5)=5
pasada 2: valor(A)=-valor(B)_1=-5       valor(B)=máx(-valor(A)_1,5)=5
pasada 3: valor(A)=-valor(B)_2=-5       valor(B)=máx(-valor(A)_2,5)=5   (estable)
```

`valor(A) = -5, valor(B) = 5`: B siempre puede capturar 5 garantizado, así que su valor no puede ser mayor que 5 (aunque el álgebra pura lo permitiera) ni menor (puede forzarlo); A, obligado a mover hacia B, le entrega esa posición. Este caso mínimo (sin ningún `Ruleset` de por medio, solo el álgebra del punto fijo) debe ser el primer test que se añada, antes de tocar el ruleset de juguete: si la implementación no reproduce exactamente `A=-5, B=5` en un sistema de dos nodos aislado, el bug está en el motor de punto fijo en sí, no en nada específico del juego.

Esto obliga a reabrir una pregunta que los dos addenda anteriores daban por cerrada: si el propio oráculo (FIFO sobre listas de predecesores) es sensible al orden, su respuesta de referencia (`+3` en `idx = 1`) tampoco es de fiar sin más. Verificación independiente, por cálculo manual: el margen de cualquier posición de la capa `s` está acotado, `|valor(v)| ≤ s` (desde esa posición, como mucho cambian de manos las `s` piedras que quedan en juego), así que una jugada de captura cuya contribución ya alcanza `s` es óptima por construcción, sin necesidad de resolver nada más del grafo. En la capa `s = 3` del ruleset de juguete de 2 hoyos, los índices `23` y `30` capturan las tres piedras enteras (contribución `= 3 = s`), lo que ancla el resto del grafo por sustitución hacia atrás sin ambigüedad. Resolviendo así a mano nueve posiciones de esa capa (`idx` `1, 7, 11, 12, 14, 17, 18, 22, 25`), el valor correcto en `idx = 1` es `-3` — el valor que darían el primer addendum (barrido "recalcular desde cero") y el segundo (Jacobi sembrado en 0), no el `+3` que el oráculo FIFO llevaba dos rondas de pruebas dando por bueno. Las otras ocho posiciones confirman que ni Jacobi ni la propagación FIFO son correctos de forma general (cada uno acierta en unas y falla en otras, en sitios distintos); una función auxiliar de test independiente, `crates/tk-tablebase/src/solve.rs::tests::solve_layer_wait_for_all` (semántica AND: una posición solo se fija cuando *todos* sus sucesores dentro de la capa están resueltos, a diferencia de la regla de predecesores "se dispara en cuanto se conoce un valor"; con el mismo colapso-y-relaja-otra-vez para ciclos genuinos que ya proponía D4), coincide con las nueve posiciones resueltas a mano, pero **no se ha sometido a las mismas dos rondas de pruebas adversariales** que sí tuvo la propagación por predecesores antes de que este addendum encontrara que esa validación era insuficiente — así que tampoco se adopta como producción sin más.

**Decisión de esta ronda:** siguiendo la instrucción original de no encadenar variantes sin parar a reportar, `crates/tk-tablebase/src/solve.rs` se deja en un estado explícitamente **bloqueado, no verificado**: `solve_layer` sigue implementando predecesores + cola FIFO (el candidato menos malo, que solo falla en un subconjunto de posiciones por capa, no en todas) pero su doc comment dice claramente que no está verificado y que no debe usarse para generar capas reales; los tests que antes afirmaban su corrección (`matches_wait_for_all_on_a_two_pit_toy_ruleset`, `worklist_processing_order_does_not_affect_the_result`) se marcan `#[ignore]` con el fallo documentado en vez de borrarse o forzarse a pasar. Quedan bloqueados por esto: el resto del Paso 3 del plan de Fase 3 (`bins/tk-tbgen`, generación real de Bestemshi `s = 0..40`, verificación cruzada D7) — ninguno se ha intentado en esta ronda.

**Recomendación para la siguiente ronda** (no ejecutada aquí, para no encadenar una quinta variante sin revisión): implementar formalmente el algoritmo de semántica AND (`solve_layer_wait_for_all` de `crates/tk-tablebase/src/solve.rs::tests` como punto de partida, con un contador de sucesores-pendientes por posición en vez de recorrer la lista de sucesores en cada pasada, para que sea `O(aristas)` y no `O(pasadas · aristas)`) como candidato de producción, y someterlo a las mismas dos rondas de pruebas adversariales (fuerza bruta exhaustiva independiente + test de independencia de orden, esta vez sobre el orden de *qué contador llega a cero primero*, no solo FIFO/LIFO de una cola) antes de confiar en él. Esto es exactamente el algoritmo estándar de análisis retrógrado con empates (usado en damas, Awari y tablas de ajedrez, generalizado de WIN/LOSS/DRAW binario a un margen entero): una posición solo se fija cuando **todas** sus opciones están resueltas (nodo AND, a diferencia de un nodo OR en un juego binario donde una sola jugada ganadora basta), precisamente porque necesitamos el máximo verdadero, no cualquier valor que resulte "suficientemente bueno".

**Nota (2026-09-14): esta recomendación quedó superada por la quinta ronda** (siguiente addendum) — no se implementó la semántica AND/contador; el motor de producción es componentes fuertemente conexas + Jacobi local. Este párrafo se deja tal cual (no se reescriben los ADR) como registro de lo que se pensó en su momento.

## Addendum (2026-09-14) — quinta ronda: el motor de punto fijo por fin verificado correcto; el juego real necesita algo que el motor no tenía

Siguiendo la recomendación del addendum anterior (aunque no la ruta AND/contador, sino la de componentes fuertemente conexas ya descrita en el addendum "algoritmo correcto" de más arriba, que hasta esta ronda no se había implementado ni verificado más allá del caso de dos nodos a mano): `crates/tk-tablebase/src/fixpoint.rs` implementa un motor de punto fijo **abstracto** (sin ninguna referencia a `tk-core`/`Position`/`Ruleset`, solo un grafo genérico de nodos con contribuciones fijas y aristas) — Tarjan iterativo (sin recursión) para las componentes fuertemente conexas, procesadas en el orden en que el propio Tarjan las emite (que ya es el orden topológico inverso de la condensación, sin paso de ordenación aparte), Jacobi sembrado en `0` restringido a los nodos de cada componente no trivial.

**Verificación independiente, esta vez sí exhaustiva y ajena al propio código:**
- Tarjan contrastado contra Kosaraju (implementación de referencia externa) sobre 1.600 grafos aleatorios (`n = 2..12`, con autobucles): 0 particiones distintas.
- La propiedad de orden topológico inverso: 0 violaciones en las aristas entre componentes, sobre los mismos 1.600 grafos.
- El valor calculado por componente, contrastado contra un oráculo genuinamente distinto (juegos de alcanzabilidad por atractores, sin ninguna iteración de punto fijo de por medio) sobre los mismos 1.600 grafos: **0 discrepancias**.
- Los cinco casos verificados a mano de rondas anteriores (el de dos nodos, uno con autobucle, una cadena de tres nodos, una componente de tres nodos con una única salida) reproducidos exactamente.

**Esta parte queda cerrada: el motor de punto fijo (`fixpoint.rs`) es correcto**, con una verificación bastante más sólida que cualquiera de los cuatro intentos anteriores (que solo se contrastaban entre sí, nunca contra algo genuinamente independiente hasta este punto). Es infraestructura reutilizable de propósito general — no sabe nada de Toguz Korgool — y se comitea como tal.

**Lo que no está cerrado: la conexión de ese motor con el juego real tiene un defecto de diseño, no de implementación, que ADR 0014 D2 no prevé.** `solve_layer` construye cada posición sintética de una capa con un reparto de kazanes arbitrario (`kazan_split`, cualquier valor por debajo del umbral que sume `total_stones − s`), asumiendo — como dice D2 explícitamente — que la elección concreta del reparto no afecta al margen relativo calculado. **Esa asunción es falsa cuando el reparto elegido cruza el umbral de victoria de forma distinta a como lo haría el reparto real.** El umbral (`Termination::Threshold`, ADR 0005: se comprueba *antes* que el atsyrau) es una condición sobre el valor **absoluto** de un kazan, no sobre cuántas piedras cambian de manos desde ahora — así que si el reparto sintético dice `[24, 25]` con `s = 1` y la única piedra restante la captura el bando de 25, la partida termina ahí (25+1=26=umbral) en la realidad, pero *no* termina con el reparto sintético `[20, 29]` con la misma `s` (29 ya está sobre el umbral, la posición sintética ni siquiera sería legal) ni con `[10, 39]` (39 también ilegal) — el conjunto de repartos "por debajo del umbral" que `kazan_split` puede elegir arbitrariamente ya interactúa con el umbral de formas que cambian el resultado. Medido por un reviewer con un solucionador del juego real (kazanes dentro del estado, sin capas): las tablas generadas en esta ronda para Bestemshi (`s = 0..20`) discrepan del juego real desde `s = 3` (11 de 440 posiciones) creciendo con `s` (124 de 10.010 en `s = 6`, 1,2 %), con errores de hasta 2 piedras de margen. **Las tablas generadas hoy no son correctas y no deben tratarse como datos de partida para el Paso 4 (sonda en `tk-search`) ni para cerrar el criterio de aceptación del brief.**

**Corrección de diseño para D2 (a implementar en una ronda futura, no en esta):** el reparto de kazanes solo importa cuando está lo bastante cerca del umbral como para que las piedras que quedan en juego en esta capa (`s`) puedan cruzarlo. Formalmente: si `kazan_x + s < umbral`, el bando `x` no puede alcanzar el umbral jugando el resto de esta capa (como mucho captura las `s` piedras que quedan), así que todo reparto con `kazan_x` en esa situación es intercambiable entre sí ("seguro") de cara al valor — y esta propiedad se conserva en todas las capas inferiores (`s' < s`): si `x` era seguro en `s`, sigue siéndolo en `s'`, porque `kazan_x` como mucho puede haber crecido en `s − s'` piedras al bajar de capa, y `kazan_x + (s−s') + s' = kazan_x + s < umbral` sigue valiendo. La clave de una posición debe llevar, para cada bando, o bien su kazan exacto (si está "en riesgo": `kazan_x + s ≥ umbral`) o un único valor especial "SEGURO" (si no lo está) — acotado por el propio umbral (≤ 26 valores en riesgo por bando en Bestemshi), no por `total_stones` como sería llevar el kazan completo. Esto exige: (a) extender la clave canónica (`canonical_index.rs`) con esta dimensión acotada, además de hoyos y turno; (b) que `solve_layer` deje de usar un reparto arbitrario y en su lugar itere explícitamente sobre los estados "en riesgo" relevantes de cada capa (los "seguros" siguen resolviéndose con un único reparto representativo, ya que por definición el umbral no puede dispararse); (c) rehacer la generación de Bestemshi una vez esto esté implementado y verificado — los `.tbz` de esta ronda se descartan (ya están fuera de `git`, en `.gitignore`).

**Lo que sí se comitea de esta ronda:** el motor `fixpoint.rs` (verificado, reutilizable, sin cambios pendientes); el formato/generador (`bins/tk-tbgen`) y la estructura general de `solve_layer`, marcados con claridad en su doc de módulo como **pendientes de la corrección de reparto de kazanes de arriba** antes de que su salida sea de fiar; el test de verificación cruzada (`bins/tk-tools/tests/tablebase_cross_check.rs`) se deja pero señalado como insuficiente (muestra sesgada hacia posiciones triviales, no afirma sobre las posiciones sin resolver) — no debe leerse como confirmación de que las tablas actuales son correctas.

## Addendum (2026-09-15) — la corrección de D2 propuesta arriba no ahorra lo que parecía; la solución real es más simple

Al preparar la implementación del "bucket de riesgo" del addendum anterior, revisando la aritmética con calma: el ahorro que prometía (acotar por el umbral en vez de por `total_stones`) **no se cumple para la mayoría de las capas**. Un bando `x` con kazan `kazan_x` es "seguro" (no puede alcanzar el umbral jugando el resto de la capa) si `kazan_x + s < umbral`; el rival es seguro si `kazan_rival + s < umbral`, es decir `kazan_x > total_stones − umbral − s` (ya que `kazan_x + kazan_rival = total_stones − s` es fijo dentro de una capa). Para que **ambos** sean seguros a la vez hace falta `total_stones − umbral − s < kazan_x < umbral − s`, un rango de ancho `2·umbral − total_stones − 2s`. En Bestemshi (`total_stones = 50`, `umbral = 26`) ese ancho es `2 − 2s`: **ya es vacío para `s ≥ 1`**. Es decir, para casi cualquier capa real, no existe ningún reparto en el que ambos bandos sean simultáneamente "seguros" — el bucket colapsaría a un solo valor "seguro" con una frecuencia mucho menor de la que el addendum anterior asumía, y en la práctica habría que llevar el kazan casi exacto de todas formas. El bucket de riesgo no está mal como idea, pero no resuelve el problema de tamaño que se le pedía resolver.

**La solución correcta es más simple y no necesita ningún bucket.** La observación clave: una jugada sin captura nunca toca los kazanes, así que dentro de una capa `s`, dos posiciones con el mismo tablero y turno pero **distinto** `kazan_blanco` (con `kazan_negro = total_stones − s − kazan_blanco` determinado) **nunca son adyacentes entre sí** — ninguna jugada conecta un sub-grafo `(s, kazan_blanco = a)` con otro `(s, kazan_blanco = b ≠ a)`, porque quedarse en la misma capa exige no capturar (kazanes fijos) y capturar exige bajar de capa. Por tanto, para una `s` dada, los distintos valores de `kazan_blanco` (a lo sumo `total_stones − s + 1` de ellos, aunque los que ya superan el umbral son triviales — terminales para todo el sub-grafo, sin resolver nada) son **sub-problemas completamente independientes**, cada uno del mismo tamaño (mismas composiciones de tablero) que la capa "sin kazanes" que ya se mide hoy. No hace falta guardarlos todos en memoria a la vez: se resuelven **uno detrás de otro, reutilizando la misma memoria**, y cada uno se escribe a su propio fichero en disco antes de pasar al siguiente. El coste que esto añade es de **disco** (un fichero más por cada `kazan_blanco` válido de cada capa, multiplicando el total por hasta `total_stones + 1`), no de **memoria de pico** (que se queda igual que hoy, un sub-problema a la vez) — y disco es un presupuesto mucho más holgado (D6: 50 GB) que RAM (8 GB).

Cambios que exige, ninguno de ellos un algoritmo nuevo (el motor de punto fijo no cambia en absoluto, solo qué posiciones se le pasan):

- **`canonical_index.rs`**: la clave de una posición pasa a ser `(hoyos, turno, kazan_blanco)` en vez de `(hoyos, turno)` — el índice ya biyectivo sobre hoyos/turno se puede dejar tal cual y anteponerle `kazan_blanco` como un factor más (`índice_final = kazan_blanco · layer_len(s) + índice_actual`), sin tocar la fórmula combinatoria existente.
- **`solve_layer`**: dejar de llamar a `kazan_split` con un reparto arbitrario; en su lugar, para cada `s`, iterar `kazan_blanco` de `0` a `total_stones − s` (`kazan_negro` se deriva), saltando de forma barata los que ya son terminales para todo el sub-grafo (`kazan_blanco ≥ umbral` o `kazan_negro ≥ umbral`: guardar el valor terminal fijo sin construir ningún grafo), y resolver con el motor de punto fijo ya verificado solo los sub-grafos donde ninguno de los dos ha llegado al umbral.
- **`format.rs`/`bins/tk-tbgen`**: el nombre de fichero por capa pasa a incluir `kazan_blanco` (p. ej. `experiments/tablebases/<ruleset>/<s>/<kazan_blanco>.tbz`); `tablebase-stats` (Paso 2) debe recalcular el presupuesto con el multiplicador real (hasta `total_stones + 1` ficheros por capa, la mayoría triviales/pequeños) en vez del `2 bytes/entrada` de una sola capa.
- **Verificación**: repetir exactamente el mismo procedimiento que cerró el Paso 3 (fuerza bruta/hand-verified sobre un ruleset de juguete), pero esta vez con un ruleset de juguete que tenga un `win_threshold` bajo y alcanzable dentro de sus capas pequeñas (los rulesets de juguete usados hasta ahora en `fixpoint.rs`/`solve.rs` no ejercitaban el umbral en absoluto, por eso este defecto no lo cogió ninguna de las cinco rondas anteriores) — sin ese caso de prueba, un sexto intento podría "pasar todos los tests" y seguir estando mal exactamente en lo mismo.

**Nota (2026-09-15): la propuesta de "bucket de riesgo" de este párrafo
("Corrección de diseño para D2...") quedó superada por el addendum del
2026-09-15** (el último de este documento) — el ahorro que prometía no se
cumplía en la práctica; la solución adoptada es sub-problemas independientes
por `kazan_blanco` exacto. Este párrafo se deja tal cual (no se reescriben
los ADR) como registro de lo que se pensó en su momento.

## Addendum (2026-09-15) — simetría de turno no aprovechada, trabajo futuro explícito, no implementada por decisión expresa

Con `s = 0..20` de Bestemshi ya generado y verificado (`docs/plans/fase-3.md`
§Paso 3) y `s = 20` en el borde del presupuesto por defecto (7,93 GiB de pico
contra 8 GiB, `s = 21` ya no cabe), se ha identificado una simetría del
índice canónico (`crates/tk-tablebase/src/canonical_index.rs`) que no se
aprovecha y que, de aprovecharse, reduciría a la mitad el cómputo y el
almacenamiento de cada capa.

El índice actual trata el turno (`Color`) como un factor multiplicativo
independiente de la composición de piedras en los hoyos (D2/D5: la clave es
`hoyos, turno` — o `hoyos, turno, kazan_blanco` desde el addendum anterior —
y el turno solo entra como un bit adicional en el índice, sin ninguna
relación explotada con el resto de la clave). Como las reglas son idénticas
para ambos bandos, una posición con negras al turno es equivalente (mismo
valor de margen, con las filas de hoyos intercambiadas entre bandos) a una
posición con blancas al turno sobre el tablero reflejado. Cada posición se
está calculando y almacenando dos veces sin necesidad: una vez por cada
turno, cuando bastaría con una sola entrada y una regla de conversión barata
en el lado de la consulta.

No existe, en cambio, ninguna simetría de espejo izquierda-derecha *dentro*
de una fila de hoyos: el sembrado en Toguz Korgool siempre avanza en un
sentido fijo (nunca se invierte por bando), así que invertir el orden de los
hoyos de una fila cambiaría la regla del juego, no daría una posición
equivalente. La única simetría real disponible es la de turno, no la
espacial dentro de una fila.

Aprovechar esta simetría exigiría cambiar el índice canónico y, con él, el
formato de fichero (D2/D5) — invalidando las 21 capas de Bestemshi ya
generadas y verificadas (`s = 0..20`), que habría que regenerar desde cero.
**Decisión de esta ronda: no se implementa ahora.** El coste de regenerar lo
ya generado y verificado no compensa frente al beneficio, dado que Bestemshi
ya tiene resuelto todo lo que cabe en el presupuesto actual y el siguiente
paso real de la fase es el Paso 4 (sonda en `tk-search`), no ganar más margen
de capas. Queda documentado como mejora futura explícita: relevante sobre
todo si en algún momento se decide ampliar el presupuesto de máquina para
intentar `s = 21` en adelante, o al diseñar el índice de Kozdatu/juego
completo (Paso 5), donde el ahorro de la mitad puede ser la diferencia entre
que una capa quepa o no.

## Addendum (2026-09-15) — Paso 4 implementado: sonda de tablebase en `tk-search`

Con `s = 0..20` de Bestemshi generado y verificado (addendum anterior), el
Paso 4 del plan (`docs/plans/fase-3.md` §Paso 4) — conectar esas tablas con
la búsqueda real — está implementado y con tests en verde.

**Diseño.** `tk_tablebase::Probe` (`crates/tk-tablebase/src/probe.rs`) carga
capas de forma perezosa por `(s, kazan_blanco)` desde un directorio de
ruleset, usando `crate::layer_file_path` — la misma función que ya usa
`tk-tbgen` para escribir, única fuente de verdad del layout de rutas — y las
guarda en una caché `HashMap` sin desalojo. `Searcher` (`tk-search`)
mantiene un `Probe` opcional, cargado vía `load_tablebase(root)`; la
conversión del margen guardado al `Score` de la posición sigue la fórmula de
D2: `Score::from_stones(kazan_propio - kazan_rival + valor_tabla)`.

**Bug encontrado y corregido (1): ruleset incompatible con los datos
cargados.** Si el `Ruleset` de la partida tiene un `pits_per_side` distinto
del que generó los datos apuntados por `TbPath`/`tb=` (por ejemplo, datos de
Bestemshi mientras se juega Kozdatu), indexar directamente con
`canonical_index::index` puede entrar en pánico — coeficiente binomial fuera
de rango de la tabla precalculada del crate (`MAX_K = 12`) — o, en el peor
caso, devolver un valor leído con el índice equivocado sin que nada lo
detecte. Arreglado comprobando `layer_len(rs.pits_per_side, s)` contra la
longitud real del fichero cargado antes de indexar: si no coincide (o
`layer_len` da `None` porque `pits_per_side` ni siquiera cabe en la tabla),
la sonda responde "no cubierto" en vez de arriesgarse. Test de regresión:
`crates/tk-tablebase/src/probe.rs::tests::a_ruleset_with_too_many_pits_for_this_crate_is_rejected_instead_of_panicking`.

**Bug encontrado y corregido (2): corte de tablebase en la raíz de la
búsqueda.** `Searcher::negamax` consultaba la sonda también en la propia
posición raíz (`ply == 0`). Cuando la raíz de una partida real cae dentro de
una capa cubierta, esto hacía que la búsqueda devolviera el valor exacto de
tabla **sin recorrer ningún movimiento**, dejando `AgentReport::best_move`
en `Move::NONE` — una jugada ilegal — en vez de una jugada real. Arreglado
restringiendo el corte de tablebase a `ply > 0`: la raíz siempre explora al
menos un ply real de movimientos, y sus hijos (ya en `ply >= 1`) cortan con
el valor exacto de tabla si están cubiertos, así que el valor devuelto en la
raíz sigue siendo exacto (el máximo de valores exactos de los hijos), solo
que ahora con una jugada legal de verdad asociada. Test de regresión:
`tests/search.rs::search_uses_a_loaded_tablebase_instead_of_evaluating`
(el `assert!` sobre `legal_move_list`).

**Puntos de entrada**, mismo patrón que `EvalFile`/`Weights::load` en ambos
casos: `ab:tb=<ruta>` en el agente `ab`/`ab-classic`
(`crates/tk-agents/src/spec.rs`), que valida en el momento de construir el
agente que el directorio existe — falla rápido, a diferencia de la carga
perezosa de la propia sonda —; y la opción TKP `TbPath` de `bins/tk-engine`,
recargada cuando el `Searcher` se recrea (p. ej. al cambiar `Hash`).

**Limitaciones conocidas, documentadas pero no resueltas en esta ronda**
(mismo criterio que otros riesgos ya documentados en esta ADR y en el
plan): la caché en memoria de la sonda no tiene límite ni desalojo — a la
escala actual (Bestemshi `s <= 20`) no es un problema, revisar si esto
cambia (detalle en el doc-comment del módulo,
`crates/tk-tablebase/src/probe.rs`); y el valor de tabla asume profundidad
de búsqueda ilimitada, así que puede no coincidir con el resultado real de
una partida que solo terminase por `max_plies` en vez de por
umbral/atsyrau/tablero vacío — astronómicamente improbable en la práctica
para un `max_plies` en cientos y una capa cubierta tan pequeña, pero no algo
que este módulo compruebe.

**Estado.** Implementado y con tests en verde. El criterio de aceptación
del brief para activar la sonda por defecto (SPRT con Elo positivo y
significativo, sonda activada vs. desactivada) está en curso de medición;
resultado pendiente de registrar en `experiments/ELO.md`.

## Addendum (2026-09-15) — `TuzdikKey` no trivial: diseño concreto para Kozdatu/juego completo (Paso 5)

D2 ya fijaba la forma del `TuzdikKey` (`()` sin tuzdik, `(Option<u8>, Option<u8>)` con
tuzdik) pero no cómo entra en la función de índice canónica ni en el
generador — lo que el plan de Fase 3 señalaba como pendiente de decidir
antes de empezar el Paso 5. Diseño adoptado, generalizando el mismo patrón
de "sub-problema independiente" que ya usa `kazan_blanco` (addendum
2026-09-15 anterior) en vez de una función de índice combinada:

- **Semántica de la clave.** `TuzdikKey.0` = hoyo del tuzdik blanco (índice
  `1..=pits_per_side` en la fila negra) o `None`; `.1` = análogo para el
  tuzdik negro en la fila blanca (`Position::tuzdik`, `tk-core`). Un hoyo con
  tuzdik vale siempre `0` en la composición: toda piedra que cae ahí pasa al
  instante al kazan de su dueño (Q2), así que **no es un hoyo libre más** —
  se excluye de la composición, no se fija a `0` dentro de ella.
- **Enumeración de claves válidas.** Para un `Ruleset` con `tuzdik_enabled`,
  `valid_tuzdik_keys(rs)` recorre `tw ∈ {None, 1..=P}` y, para cada uno,
  `tb ∈ {None, 1..=P}`, descartando `tw == Some(P)` o `tb == Some(P)` si
  `forbid_last_pit_tuzdik`, y `tw == tb` (ambos `Some`, mismo índice numérico)
  si `forbid_symmetric_tuzdik` — el mismo criterio que ya aplica
  `Position::from_parts`/TK-FEN (`crates/tk-core/src/notation.rs`), no una
  regla nueva. El orden de enumeración (ese mismo recorrido) da el ordinal
  `tuzdik_key_index`. Para Kozdatu (`P=7`, ambas restricciones activas):
  `8×8 - 2×8 (por cada lado con tuzdik fijo, el otro lado recorre 8
  candidatos: ninguno fijado o 1..=7) + 1 (ya restada dos veces) - 6
  (simétricas restantes) = 43` claves válidas — número exacto que debe verificar el test
  de conteo, no algo que se dé por bueno de memoria.
- **Tamaño de capa por clave.** Con `activos(key)` = número de `Some` en la
  clave, la composición de esa clave tiene `2·P - activos(key)` hoyos libres:
  `layer_len_for_key(P, s, key) = composition_count(2P - activos(key), s) · 2`
  (el `· 2` del turno, como hoy). El tamaño total de la capa `s` es la suma
  sobre todas las claves válidas — **no** `composition_count(2P, s) · 2` como
  calcula hoy `layer_len` sin tuzdik: esa fórmula solo es correcta cuando
  `!tuzdik_enabled` (Bestemshi, el único caso que usa hoy) y subestimaría mal
  para cualquier ruleset con tuzdik si se le aplicara sin más.
- **Fichero por sub-grafo, generalizando el layout de `kazan_blanco`.**
  Cuando `tuzdik_enabled`, cada `(s, kazan_blanco, tuzdik_key)` es su propio
  sub-problema de punto fijo y su propio fichero
  (`<s>/<kazan_blanco>/<tuzdik_key_ordinal>.tbz`); cuando no
  (`!tuzdik_enabled`), el layout de hoy (`<s>/<kazan_blanco>.tbz`) no cambia
  — las 21 capas ya generadas y verificadas de Bestemshi no se tocan ni se
  invalidan. Justificación de por qué esta partición sigue siendo válida (no
  solo cómoda): la clasificación de cada arista **no** es "captura / sin
  captura" del que mueve — con tuzdik habilitado una jugada puede sembrar a
  través del hoyo de tuzdik del rival a mitad de camino y acreditar piedras a
  un kazan sin ser una jugada de captura clásica para el que mueve (ver el
  comentario "This does not hold once tuzdik is enabled" en
  `crates/tk-tablebase/src/lib.rs`), así que esa clasificación por sí sola no
  basta para decidir a qué sub-grafo apunta la arista. El criterio correcto,
  y el que de verdad usa la implementación, es la posición **hija** que la
  jugada produce: cada arista se clasifica por `(s_child, kazan_blanco_child,
  tuzdik_key_child)`, nunca por si el que mueve capturó o no. Con ese
  criterio sigue siendo cierto que un tuzdik, una vez creado, no se destruye
  ni cambia de hoyo (`Position::tuzdik` solo crece de `0` a `1..=P`, nunca al
  revés), y que crearlo siempre coincide con una captura
  (`tuzdik_captures_on_creation`, Q2) que baja de capa — así que dentro de un
  sub-grafo `(s, kazan_blanco, tuzdik_key)` fijo, toda arista cuya hija
  conserva `tuzdik_key_child = tuzdik_key` queda dentro del mismo sub-grafo, y
  toda arista cuya hija cambia `tuzdik_key_child` apunta a una capa inferior
  ya resuelta con su propio `tuzdik_key_child`, exactamente el mismo patrón
  de corte que ya usa `kazan_blanco` contra el umbral, ahora aplicado por
  posición hija en vez de por el tipo de jugada del que mueve. El motor de
  punto fijo (`fixpoint.rs`) no cambia.
- **Alcance de esta ronda.** Se implementa solo lo necesario para *medir*
  (Paso 5, "repetir el Paso 2"): `valid_tuzdik_keys`/`tuzdik_key_count` y
  `layer_len_for_ruleset(rs, s)` (suma por clave, cae exactamente en el
  `layer_len` de hoy cuando `!tuzdik_enabled`) en `tk-tablebase`, más ampliar
  la tabla de binomios (`MAX_N`/`MAX_K`, hoy dimensionada solo para
  Bestemshi) lo justo para que las capas pequeñas de Kozdatu no reporten "no
  representable" únicamente por el tamaño de la tabla en vez de por la
  magnitud real. La generación real (formato de fichero de tres niveles,
  `solve_layer` con la dimensión extra) es trabajo del propio Paso 5
  posterior, condicionado a que la medición diga que cabe algo.

## Addendum (2026-09-16) — dos optimizaciones identificadas, no implementadas: simetría de turno y streaming inter-capa desde disco

Al cerrar la medición de Kozdatu de arriba, Gonza señaló dos ejes de mejora
sobre el modelo de coste de `peak_ram_bytes`/`tk-tbgen` que ya estaban
parcialmente anticipados en esta ADR y en el propio módulo de `tk-tbgen`,
pero nunca cuantificados ni decididos. Se documentan aquí como trabajo
futuro explícito, con su impacto estimado, **sin implementarlos en esta
ronda** — la razón de fondo, en ambos casos, es que el retorno concreto
sobre Kozdatu es modesto frente al riesgo de introducir el mismo tipo de
bug sutil de índice/combinatoria que ya ha costado varias rondas en esta
misma ADR, y Kozdatu es un banco de pruebas intermedio, no el objetivo
final (brief §5: 9×9, cota de orden 10²⁵, donde ninguna de las dos
optimizaciones cambia el orden de magnitud del problema).

- **Simetría de turno (ya prevista en el addendum "simetría de turno no
  aprovechada", 2026-09-15, para cuando se diseñara el índice de Kozdatu —
  es decir, ahora).** Una posición con negras al mover es estructuralmente
  la misma posición que una con blancas al mover sobre el tablero espejado
  (filas intercambiadas, y para `TuzdikKey`, `(tw, tb)` → `(tb, ta)`); como
  el valor guardado ya es "piedras netas que ganará el lado *al mover*", no
  "piedras netas de blancas", el valor de la posición espejada es
  **idéntico, no el opuesto** — no hace falta ningún cambio de signo, solo
  reconducir toda consulta con negras al mover a su espejo con blancas al
  mover. Esto quitaría el factor `· 2` por turno de `layer_len`/
  `layer_len_for_ruleset` casi en su totalidad (con cuidado en las
  composiciones que son su propio espejo, un caso de punto fijo tipo
  Burnside que hay que contar aparte, no ignorar). Impacto medido sobre el
  corte real de Kozdatu (`docs/plans/fase-3.md` Paso 5): `s = 9` pasa de
  5,48 a ~2,74 GiB, y `s = 10` de 12,22 a ~6,11 GiB — **suficiente para que
  `s = 10` también quepa** en el presupuesto por defecto, pero `s = 11`
  (siguiendo el mismo factor de crecimiento ×2,23 por capa observado entre
  `s = 9` y `s = 10`) rondaría ~13,6 GiB tras la mejora, todavía por encima:
  la ganancia práctica hoy es de **una capa más** (`s = 10`), no un cambio
  de orden de magnitud. Se aplicaría igual de bien al juego completo el día
  que se ataque, así que no es esfuerzo tirado — pero exige una función de
  índice nueva, verificada con la misma rigurosidad que el resto de esta
  ADR (bijección exhaustiva + fuerza bruta en un ruleset de juguete,
  incluyendo el caso de punto fijo), y tocaría `index`/`decode`/
  `layer_len` existentes de un modo que, a diferencia de la extensión de
  `TuzdikKey` de más arriba, si se aplicase a Bestemshi invalidaría las 21
  capas ya generadas (mismo motivo por el que ese addendum anterior ya
  decidió no tocar Bestemshi).
- **Streaming de capas inferiores desde disco en vez de caché permanente en
  RAM (ya documentado como trabajo futuro en el propio módulo de
  `bins/tk-tbgen/src/main.rs`, no un bug oculto).** Hoy `tk-tbgen` no libera
  nunca ningún sub-grafo `(kazan_blanco, TuzdikKey)` ya resuelto de ninguna
  capa inferior, así que el coste en RAM de las capas inferiores crece sin
  límite con `s` aunque el coste en disco de cada una sea pequeño (2
  B/entrada). Un generador que releyera de disco bajo demanda las capas
  inferiores que una jugada de captura concreta necesita (en vez de
  mantenerlas todas residentes) cumpliría la promesa original del addendum
  "la solución real es más simple" (2026-09-15): coste real en disco, no en
  RAM de pico. Relacionado con la observación de Gonza sobre "cómo se
  relacionan de forma intercapa": dentro de un descenso desde `(s,
  kazan_blanco)`, toda capa inferior alcanzable tiene `kazan_blanco' >=
  kazan_blanco` (los kazanes son monótonos no decrecientes), así que ni
  siquiera hace falta releer *toda* la capa inferior, solo el rango de
  `kazan_blanco'` igual o mayor al de la capa que se está resolviendo — una
  poda adicional sobre el propio streaming. Esto importaría mucho más al
  atacar el juego completo (donde "nunca liberar nada" es estructuralmente
  inviable) que a Kozdatu (donde a `s` pequeño el coste de las capas
  inferiores, aunque creciente, todavía no domina el pico total medido). No
  implementado en esta ronda: es un cambio de arquitectura del generador
  (carga perezosa con reintento/reapertura de fichero, análogo a lo que ya
  hace `probe.rs` para la sonda de búsqueda, pero para el propio generador),
  con riesgo real de bugs de "usar una capa que se creía cargada y no lo
  está" si no se verifica con el mismo cuidado que el resto de esta ADR.

**Sobre una tercera idea que se descartó en la misma conversación:**
calcular el valor de una capa *una sola vez*, sin repartir por
`kazan_blanco`, y determinar aparte la "situación límite" que cruza el
umbral — es exactamente la aproximación que el addendum "quinta ronda"
(2026-09-14/15) ya probó y encontró incorrecta: un reparto de kazanes
arbitrario que ignora el umbral da valores que discrepan del juego real
desde `s = 3` en adelante (11/440 posiciones, creciendo al 1,2% en `s = 6`,
con errores de hasta 2 piedras), porque el umbral es una condición sobre el
valor *absoluto* de un kazan, no algo que se pueda factorizar aparte del
cálculo recursivo del margen. El margen relativo sin kazanes de D2 ya es la
parte de la idea que sí funciona (es literalmente lo que se guarda); lo que
no se puede quitar es el reparto exacto de kazanes dentro de cada
sub-grafo, precisamente por esa interacción con el umbral. No se reabre.

## Addendum (2026-09-17) — de "trabajo futuro" a decidido: cota binomial, simetría de turno y streaming inter-capa; y un defecto nuevo que las precede a todas

Decisión de Gonza (2026-09-17), al revisar el cierre de la Fase 5: calcular
tablas de finales del juego real (`kazakh`), "sin exagerar, solo unas capas y
siendo eficiente con la simetría". El objetivo declarado no es resolver el
juego ni acercarse: es que la ventaja competitiva declarada del proyecto
("nadie ha publicado tablas de finales para este juego", brief §5 Fase 3) deje
de existir solo en Bestemshi, donde hoy no aporta ni un Elo en una partida real
de `kazakh`. Plan completo en `docs/plans/fase-6.md` §Paso 3; este addendum fija
qué de lo ya identificado en los dos addenda anteriores (2026-09-15 "simetría
de turno no aprovechada" y 2026-09-16 "dos optimizaciones identificadas") pasa
de trabajo futuro a decidido, y añade un defecto nuevo encontrado al preparar
esa medición.

**Defecto nuevo, y va primero porque bloquea medir cualquier otra cosa: la cota
binomial está rota para el juego completo, y no es un problema de
combinatoria.** `tk-tools tablebase-stats --ruleset kazakh` responde hoy
`no representable` y `NO CABE` en **todas** las capas, incluida `s = 0`, que es
una sola posición (la posición inicial con todo ya capturado, trivialmente
pequeña). La causa es `MAX_K = 15`
(`crates/tk-tablebase/src/canonical_index.rs:77`) frente a los `k = pits - 1 =
17` que necesita indexar el juego completo (18 hoyos): `binomial()` devuelve
`None` para cualquier capa de `kazakh`, sin que el tamaño real de la capa entre
en juego. El mensaje de ayuda del propio comando atribuye ese `no representable`
a que las capas grandes son de orden 10²⁵, lo cual es cierto para las capas
grandes y falso para `s = 0`, y por eso el defecto pasó desapercibido en las
Fases 3 y 5: nadie había medido `kazakh` con `tablebase-stats` hasta ahora.

**Decisión:** subir `MAX_K` a 17 (y `MAX_N` en la medida que exija, revisando
que los coeficientes resultantes sigan lejos de desbordar) para que el juego
completo sea medible — `C(64, 17) ≈ 1,38e15`, cuatro órdenes de magnitud por
debajo de `u64::MAX ≈ 1,8e19`, así que no hace falta cambiar el tipo de
`binomial_table`. Y corregir el texto de ayuda de `tablebase-stats` para que
distinga explícitamente "fuera de la tabla precomputada de este crate" (arreglo
mecánico, no dice nada sobre si la capa cabe) de "demasiado grande para caber
en el presupuesto de memoria/disco" (lo que D6 sí decide). Sin esto, el paso
obligatorio del brief —medir antes de generar (D6 de esta ADR)— no se puede
ejecutar para el juego real, y cualquier cifra publicada hasta ahora sobre
cuántas capas de `kazakh` caben era una suposición sin medir, no un resultado.

**Simetría de turno: adoptada.** Recoge lo que los addenda de 2026-09-15 y
2026-09-16 ya razonaron y cuantificaron: el valor guardado es "piedras netas
del lado que mueve" (D2), así que la posición espejo (filas de hoyos
intercambiadas, turno invertido, y en `TuzdikKey`, `(tw, tb)` → `(tb, tw)`) vale
**lo mismo, no lo opuesto** — no hace falta ningún cambio de signo en la sonda,
solo reconducir toda consulta con negras al mover a su espejo con blancas al
mover. Esto quita el factor `· 2` por turno de `layer_len`/
`layer_len_for_ruleset` casi en su totalidad. Se implementa, y entra como
**versión nueva del formato de fichero** (`FORMAT_VERSION` incrementado),
conviviendo con la versión actual, de modo que las 21 capas de Bestemshi ya
generadas y verificadas (`s = 0..20`, `FORMAT_VERSION = 1`) se siguen leyendo
tal cual y no se invalidan ni se regeneran.

Plan de verificación no negociable, dada la historia de esta ADR (cinco
rondas de bugs sutiles de índice/algoritmo antes de llegar a un motor de punto
fijo correcto): (1) test de biyección exhaustivo sobre la nueva función de
índice, contrastado contra la función actual allí donde ambas deban coincidir;
(2) contraste contra fuerza bruta en un `Ruleset` de juguete, el mismo tipo de
oráculo independiente que ya destapó los cinco bugs anteriores; (3) el caso de
punto fijo (composiciones que son su propio espejo bajo la involución de
turno, tipo Burnside) contado **explícitamente** dentro del índice, no
ignorado ni asumido despreciable — es exactamente el tipo de caso límite que
ya ha costado rondas enteras en esta misma ADR, y precedente directo de por
qué un caso límite mal contado aquí produciría el mismo tipo de error
silencioso que los cinco anteriores.

**Lectura de capas inferiores desde disco: adoptada.** Hoy `tk-tbgen` no libera
nunca ningún sub-grafo `(kazan_blanco, TuzdikKey)` ya resuelto de ninguna capa
inferior, así que el techo real es la RAM (8 GiB por defecto) y no el disco (50
GiB), aunque el coste en disco de cada capa sea mucho menor (2 B/entrada). Se
adopta el atajo que el addendum de 2026-09-16 ya identificó: dentro de un
descenso desde `(s, kazan_blanco)`, toda capa inferior alcanzable tiene
`kazan_blanco' >= kazan_blanco` (los kazanes son monótonos no decrecientes), así
que no hace falta releer la capa inferior entera, solo el rango de
`kazan_blanco'` igual o mayor al de la capa que se está resolviendo — carga
perezosa con reintento/reapertura de fichero, análogo a lo que ya hace
`probe.rs` para la sonda de búsqueda, pero del lado del generador.

**Por qué ahora y no antes.** En las dos rondas anteriores (2026-09-15 y
2026-09-16) ambas optimizaciones se dejaron sin implementar de forma deliberada
porque el coste de invalidar Bestemshi no compensaba frente al beneficio
mientras el siguiente paso real era el Paso 4 de la Fase 3 (sonda en
`tk-search`), no ganar más margen de capas. Ese cálculo cambia en la Fase 6: el
objetivo explícito ya no es Bestemshi, es que la ventaja competitiva del
proyecto exista también en el juego real, y las dos optimizaciones (más el
defecto de la cota binomial encontrado en esta misma ronda) son requisito
directo de ese objetivo — decisión de Gonza (2026-09-17) de calcular tablas
del juego real "sin exagerar, solo unas capas y siendo eficiente con la
simetría" — no una mejora incremental opcional.

## Addendum (2026-09-17, cierre de la Fase 6) — la lectura desde disco queda adoptada pero sin implementar, y por qué

El addendum anterior de esta misma fecha declaró **adoptadas** las dos
optimizaciones. Solo una se implementó: la simetría de turno. La lectura de
capas inferiores desde disco **no**, y el motivo no es un olvido sino que el
criterio que la justificaba dejó de aplicarse a mitad de camino.

El razonamiento era: el techo de la generación es la RAM, no el disco, porque
`tk-tbgen` no libera nunca ningún sub-grafo ya resuelto. Eso sigue siendo
cierto. Lo que cambió es que **la simetría sola bastó para el objetivo de esta
fase**: con la mitad de entradas por fichero, la capa `s = 7` del juego real
pasó a caber con 7,65 GiB de pico contra el presupuesto de 8 GiB, medido en
vivo, no estimado. Y el objetivo declarado por Gonza al abrir la fase era
"unas pocas capas sin exagerar", no llegar al límite de la máquina.

Implementar el *streaming* habría abierto `s = 8` y quizá `s = 9`, pero con un
coste de cómputo que crece por un factor de entre 3 y 4,4 por capa (medido:
`s = 5` 24,5 s, `s = 6` 108 s, y el rango completo hasta `s = 7` unos 10
minutos) y, sobre todo, con el mismo tipo de riesgo de índice que esta ADR
lleva siete addenda pagando. No compensaba dentro de esta fase.

**Queda adoptada como decisión y pendiente como implementación**, con su
criterio de reapertura explícito: el día que se quiera pasar de `s = 7` en el
juego completo, es lo primero que hay que hacer, porque el presupuesto de
disco (50 GiB) está muy lejos de agotarse —`s = 0..7` ocupan 5,75 GiB— y el de
RAM ya está al borde. Mientras no se quiera esa capa, no hay nada que ganar.

Nota para quien lea el código: el doc comment de `bins/tk-tbgen/src/main.rs`
dice que no está implementada. No es una contradicción con el addendum
anterior, es este addendum: decidida sí, escrita no.
