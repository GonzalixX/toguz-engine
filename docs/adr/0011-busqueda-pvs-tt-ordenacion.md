# ADR 0011 — Búsqueda clásica: PVS con profundización iterativa, tabla de transposición, ordenación y extensión de dominio

- **Estado:** Aceptado
- **Fecha:** 2026-09-13
- **Fase:** 2

## Contexto

El brief §5 Fase 2 pide un motor alfa-beta con profundización iterativa, ventanas de aspiración, PVS (o MTD(f), a medir), tabla de transposición con reemplazo por profundidad y edad, ordenación de jugadas y una "búsqueda de estabilización" propia del dominio. Prohíbe expresamente la jugada nula: ceder el turno puede ser ventajoso en este juego, así que la poda es incorrecta. El factor de ramificación es ≤ 9 (≤ 18 con tuzdik opcional), las jugadas son siempre "ruidosas" (toda siembra mueve piedras, no hay jugadas tranquilas ni capturas colgantes como en ajedrez) y `Score` es un margen de piedras acotado (ADR 0009), no un valor de mate.

## Opciones

1. **PVS fail-soft** sobre profundización iterativa con ventanas de aspiración. Estándar, robusto, fácil de instrumentar.
2. **MTD(f)**: búsquedas repetidas de ventana nula que convergen al valor; fue el algoritmo con el que se resolvió Kalah. Depende mucho de la calidad de la TT y de la granularidad de la evaluación (aquí centésimas: muchas iteraciones posibles).
3. Alfa-beta plano sin TT: descartado, no escala.

Para la TT: (a) una entrada por índice, (b) cubos de 2–4 entradas con reemplazo por profundidad/edad. Para la ordenación: jugada de TT, ganancia estática (captura + tuzdik), killers, historial; cada componente se mide por separado.

## Decisión

- **Algoritmo principal: PVS fail-soft** con profundización iterativa (`1..=depth`) y ventana de aspiración de ±50 centésimas alrededor del valor de la iteración anterior, reapertura exponencial (×2, ×4, luego ventana completa). Se devuelve siempre la mejor jugada de la **última iteración completa**; una iteración interrumpida por tiempo/nodos no sustituye la anterior salvo que ya haya mejorado la primera jugada de la raíz.
- **MTD(f)** se implementa como alternativa seleccionable (`algo=pvs|mtdf`) sobre la misma TT y se compara por SPRT a nodos fijos (plan §Paso 5). Gana la que mida mejor; la otra permanece disponible como opción documentada.
- **Sin jugada nula**, ni siquiera como opción: brief §5.
- **Sin búsqueda de reposo ("quiescence")** clásica: no hay jugadas tranquilas que la justifiquen. En su lugar, **extensión de dominio**: +1 semijugada cuando la jugada realizada captura ≥ `k` piedras o crea un tuzdik, y cuando el rival dispone de una captura ≥ `k`; tope de profundidad total = 2 × profundidad nominal. Los parámetros son opciones del agente y la extensión entra solo si pasa SPRT.
- **Tabla de transposición**: `Vec<Bucket>` con 4 entradas de 16 bytes por cubo (`key: u64`, `score: i16`, `eval: i16`, `depth: u8`, `bound: u8` — exacta / cota inferior / cota superior —, `mv: u8`, `age: u8`), tamaño en MB redondeado a potencia de dos, indexada por `Position::zobrist()` (incluye kazanes, ADR 0004). Reemplazo: primero una entrada con la misma clave; si no, la de menor `depth` penalizando las de edad distinta a la actual. La edad avanza en cada `choose` (cada jugada de la partida); `new_game` vacía la tabla. Los `Score` guardados son márgenes absolutos: no hay ajuste por distancia a la raíz como en los mates de ajedrez.
- **`ply` no forma parte de la clave** (ADR 0004): dos posiciones idénticas a distinta distancia de `max_plies` comparten entrada. Imprecisión conocida, solo relevante en partidas que rozan las 500 semijugadas; se acepta.
- **Ordenación**: (1) jugada de la TT; (2) ganancia estática, calculada haciendo y deshaciendo cada jugada legal (≤ 18 `make_move` de 33 bytes; la ganancia es el incremento del kazan propio más un bono por tuzdik creado); (3) dos killers por profundidad; (4) historial `[color][hoyo][declina]` con incremento `depth²` y envejecimiento por división. Cada componente se activa/desactiva por opción para medirlo; los que no aporten Elo se eliminan.
- **Terminales**: `is_terminal` en cada nodo (orden fijo de ADR 0005); valor = `terminal_score(outcome, side)` (ADR 0012). Sin corrección por distancia. Si se observa que el motor pospone victorias ganadas, se medirá una penalización de 1 centésima por semijugada.
- **Presupuesto** (`Budget`, ADR 0009): el reloj se consulta cada 1.024 nodos; los nodos se cuentan exactos; la profundidad detiene la profundización. Se respeta el más restrictivo de los límites presentes. Una bandera atómica externa (`stop`) permite abortar desde otro hilo (protocolo TKP, ADR 0013).
- **Interfaz**: `tk_search::Searcher` reutilizable entre jugadas (TT, killers, historial, estadísticas) con `search(&Position, &Ruleset, &Weights, Budget, on_iteration) -> AgentReport`; `tk-agents` la envuelve en el agente `ab` (`ab-classic` en el brief).
- **Punto de sonda de tablas de finales** (Fase 3): el bucle de búsqueda deja un único punto de entrada `probe(&Position) -> Option<Score>` que en esta fase devuelve `None`; no se diseña más allá.

## Consecuencias

- El motor es determinista a nodos y profundidad fijos (mismos `Position`, `Budget`, pesos y tamaño de TT → mismo `AgentReport`), lo que permite tests exactos y emparejamientos reproducibles (brief §7.2).
- Toda variación algorítmica (MTD(f), extensión, killers, historial) es una opción del agente medible por SPRT desde `tk-arena-cli`, sin recompilar.
- Renunciar a la jugada nula y a la búsqueda de reposo hace que la profundidad nominal sea "honesta": profundidad `n` significa `n` semijugadas completas más las extensiones.
- La TT en cubos de 4 ocupa el mismo espacio que una entrada por índice pero exige medir el coste de la búsqueda lineal en el cubo (plan §Paso 4).
- **Nota (2026-09-14):** la lista de componentes de ordenación y extensión del §Decisión y §Opciones describe el diseño *propuesto* en este ADR, no el estado vigente tras el SPRT del plan §Paso 5. El addendum de más abajo es la fuente de verdad sobre qué sigue activo, qué quedó desactivado por defecto y qué se eliminó del código.

## Addendum (2026-09-14) — SPRT del Paso 5: extensión, MTD(f), killers, historial y ordenación estática

Todas las cifras y ficheros están en `experiments/ELO.md`, secciones "Paso 5
— componentes de búsqueda (SPRT a nodos fijos)" y "Paso 5 — componentes de
ordenación (SPRT a tiempo fijo)"; agente A siempre es la variante medida
frente a la base `ab:hash=16` (o frente a otra variante, donde se indica).

- **Extensión de dominio (`extend_capture`, D5 más arriba).** Solo se
  implementó y midió la mitad de lo que describe el §Decisión: la
  extensión por la propia jugada (captura o tuzdik ≥ `k`). La extensión
  simétrica que menciona el plan original del Paso 5 — extender también
  cuando **el rival** dispone de una captura ≥ `k` — **no llegó a
  implementarse**; no hay opción ni código para ella en
  `crates/tk-search/src/search.rs`. Con nodos fijos (`nodes=20000`),
  `extend=2` pierde −67,6 Elo [−90,0, −45,8] (346 pares, H0,
  `fase2-sprt-extend2.json`) y `extend=10` pierde −18,2 Elo [−29,9, −6,6]
  (1242 pares, H0, `fase2-sprt-extend10.json`) frente a la base sin
  extensión. Queda **desactivada por defecto** (`extend_capture: 0` en
  `Options::default()`), disponible como opción documentada.
- **MTD(f) (`algo=mtdf`).** Medido por SPRT a nodos fijos contra PVS:
  −56,2 Elo [−76,4, −36,4] (377 pares, H0, `fase2-sprt-mtdf.json`). PVS
  fail-soft sigue siendo el algoritmo por defecto; MTD(f) queda como
  opción seleccionable (`algo=pvs|mtdf`) tal como preveía el §Decisión, sin
  cambios en ese punto.
- **Killers.** Dos SPRT independientes, ninguno mostró aportación
  medible: a nodos fijos, quitarlos (`killers=0`) da −1,9 Elo
  [−7,2, +3,5] (5662 pares, H0, `fase2-sprt-no-killers.json`); a tiempo
  fijo, tenerlos (`killers`, A = con killers) da −3,4 Elo [−9,5, +2,8]
  (4239 pares, H0, `fase2-sprt-t-killers.json`). A diferencia de la
  extensión y de MTD(f), los killers no se dejaron como opción
  desactivada: se **eliminaron del código** (commit `a3e662f`, "elimina
  los killers — no aportan Elo medible"). No existe opción `killers` en
  `AgentSpec` ni campo de killers en `Searcher` desde ese commit; el
  §Decisión y el §Opciones de más arriba, que los listan como componente
  de ordenación, están desactualizados en ese punto.
- **Historial.** Aporta Elo positivo y medible a tiempo fijo: quitarlo
  (`history=0`, A = base con historial, B = sin historial) muestra que
  tenerlo gana +8,1 Elo [+2,1, +14,2] (4363 pares, H1,
  `fase2-sprt-t-history.json`); a nodos fijos, quitarlo no mostró pérdida
  ≥5 Elo (`history=0`: −1,8 Elo [−7,0, +3,5], 5599 pares, H0,
  `fase2-sprt-no-history.json`) pero esa fila solo descarta una pérdida
  grande, no mide si aporta (ver nota de metodología en `ELO.md`). Con el
  SPRT a tiempo fijo como evidencia positiva, el historial **se queda
  activado por defecto** (`Options::history: true`), sin cambios respecto
  al §Decisión.
- **Ordenación por ganancia estática (captura/tuzdik, previsualización con
  `make_move`/`unmake_move`).** Dos SPRT a tiempo fijo, ninguno mostró que
  tenerla activa aporte Elo: desactivarla del todo (`static_order=0`, A =
  sin previsualización) gana +5,4 Elo [+1,1, +9,8] sobre tenerla siempre
  activa (8469 pares, H1, `fase2-sprt-t-no-static.json`); restringirla a
  profundidad restante ≥4 (`static_min_depth=4`, A = con el umbral) gana
  +5,3 Elo [+1,0, +9,7] sobre tenerla siempre activa (8515 pares, H1,
  `fase2-sprt-t-static-min4.json`); y comparando esas dos variantes entre
  sí, el umbral de profundidad no aporta sobre no previsualizar en
  absoluto (−0,9 Elo [−5,5, +3,8], 7510 pares, H0,
  `fase2-sprt-t-static-min4-vs-off.json`). Lectura conjunta: la
  previsualización estática **nunca gana** frente a no tenerla (mismo
  árbol de búsqueda, solo cambia cuánto trabajo de más se hace por nodo).
  Se **eliminó del código** (commit `384276f`, "elimina la ordenación por
  ganancia estática — no aporta Elo; mismo árbol que `static_order=0`").
  No existen las opciones `static_order` ni `static_min_depth` en
  `AgentSpec` desde ese commit. El §Opciones de más arriba, que la lista
  como componente de ordenación con opción de activación, está
  desactualizado en ese punto; y el §Decisión original preveía medirla,
  no que desaparecería del código.

**Estado vigente de la ordenación** (fuente de verdad, sustituye al
§Decisión en este punto): (1) jugada de la TT; (2) historial `[color][índice
de 5 bits de `Move`: hoyo + bit de declina]` — una sola dimensión de 32
casillas (`history: [[i32; 32]; 2]`, indexada por `m.raw() & 0x1F`, no
`[color][hoyo]` con el hoyo y el bit de "declina tuzdik" separados en dos
dimensiones), con incremento `depth²` y envejecimiento por división;
detalle de esta reducción de dimensión frente al diseño original en
`docs/plans/fase-2.md` §Desviaciones. Sin killers, sin ordenación por
ganancia estática. La extensión de dominio por captura/tuzdik propia existe
como opción desactivada por defecto; su variante simétrica (extensión por
captura del rival) no está implementada. Algoritmo por defecto: PVS
fail-soft; MTD(f) sigue disponible como opción.
