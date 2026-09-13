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
