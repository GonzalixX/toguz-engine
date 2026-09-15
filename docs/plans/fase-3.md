# Plan de la Fase 3 — Tablas de finales por análisis retrógrado

Referencia: `PROJECT_BRIEF.md` §5 Fase 3, §6 (entorno de máquina: intensivo en disco/memoria, no en GPU). ADR que la justifica: 0014 (índice, algoritmo, formato). Fase 2 cerrada en `docs/plans/fase-2.md`.

## Objetivo

Bestemshi resuelto capa a capa por análisis retrógrado hasta donde quepa en la máquina (con la estimación de cada capa documentada antes de generarla, ADR 0014 D6), contrastado contra `tk-tools solve`; una sonda de tabla de finales integrada en `tk-search` con ganancia de Elo medida por SPRT; formato de fichero documentado y con suma de verificación. Kozdatu y el juego completo quedan diseñados (ADR 0014 ya cubre su índice con tuzdik) pero su generación real solo se acomete si el presupuesto de máquina lo permite; si no, quedan como trabajo futuro explícito con su estimación.

## Alcance

**Entra:**

- `crates/tk-tablebase`: índice canónico (composición de piedras en hoyos × estado de tuzdik × turno, ADR 0014 D2), generador por capas con barrido de punto fijo (D4), lectura/escritura del formato binario por capa (D5).
- `bins/tk-tools tablebase-stats`: estimación de tamaño de capa sin generar nada (D6), primer paso obligatorio antes de generar cualquier capa.
- `bins/tk-tbgen`: generación offline de una capa o un rango de capas, con progreso y opción de reanudar tras interrupción (una capa puede tardar horas).
- `tk-search::Searcher::probe_tablebase`: deja de ser un stub; carga capas resueltas por ruta (opción `TbPath` del agente `ab`, como `EvalFile`) y las consulta en la búsqueda cuando el número de piedras en juego de la posición cae dentro de lo cargado.
- `docs/tablebase-format.md`: formato de fichero, función de índice y su inversa, checksum.
- `experiments/tablebases/` (no versionado, como `experiments/corpus/`) y una entrada en `docs/plans/fase-3.md` §Cierre con la tabla de capas resueltas y su tamaño real.

**No entra:** NNUE (Fase 4), autojuego neuronal (Fase 5), inversión de jugadas en `tk-core` (solo si D4 de la ADR 0014 resulta impracticable y se abre un addendum), generación completa del juego 9×9 si D6 determina que no cabe (se documenta y se para, tal como exige el brief).

## Prerrequisitos

Ninguna dependencia nueva en producción (formato binario propio, sin `serde`; mismo criterio que D6/D12 de fases previas). `tk-tablebase` no depende de `tk-eval` ni de `tk-search` (evita ciclos, ADR 0014 D1); `tk-search` sí depende de `tk-tablebase`.

## Decisiones ya tomadas (ADR 0014, aceptada 2026-09-14, sin discusión previa con Gonza por instrucción expresa de la sesión — revisar si algo no cuadra)

Ver `docs/adr/0014-tablas-de-finales-por-analisis-retrogrado.md` para el detalle. Resumen: capas por piedras en juego, clave sin kazanes (D2), barrido con punto fijo dentro de una capa en vez de listas de predecesores (D4, porque `tk-core` no expone inversión de jugadas), fichero binario indexado (no `HashMap`) con checksum (D5), medición obligatoria antes de generar cada capa (D6), verificación cruzada contra `tk-tools solve` (D7).

## Pasos

Cada paso termina con fmt, clippy `-D warnings`, tests verdes y un commit convencional.

### Paso 0 — Plan y ADR (`docs:`)

Este plan y `docs/adr/0014-...md` (hecho). Actualizar `docs/adr/README.md`.

### Paso 1 — Índice y formato de fichero (`feat(tablebase):`)

- `crates/tk-tablebase`: función de índice canónica para Bestemshi primero (sin tuzdik, D2), con su inversa; tests de biyección (todo índice decodifica a una composición válida de `s` piedras en 10 hoyos y vuelve al mismo índice) sobre capas pequeñas exhaustivas y capas grandes por muestreo aleatorio con semilla fija.
- Lectura/escritura del formato de capa (D5): cabecera, checksum CRC32 (o similar, sin dependencia pesada — mirar si `crc32fast` ya está en el árbol de dependencias por otro crate antes de añadirlo; si no, un CRC32 de tabla escrito a mano son ~20 líneas, igual que el parser de pesos de ADR 0012 D6). Tests de ida y vuelta y de detección de corrupción (bit flippeado → checksum falla).
- `docs/tablebase-format.md`.

### Paso 2 — `tablebase-stats`: medir antes de generar (`feat(tools):`)

- Cota combinatoria cerrada por capa (fórmula, sin generar nada) para cualquier `ruleset`/`s`.
- Estimación de posiciones realmente alcanzables: BFS/DFS acotado por presupuesto de tiempo/memoria desde la posición inicial hacia adelante, agrupando por capa a medida que se visita (una posición alcanzable en la capa `s` se descubre sembrando desde una posición de una capa `≥ s`); documentar en el propio informe que es una cota inferior (no toda posición alcanzable se visita si el BFS se corta).
- Salida: tabla por capa con cota combinatoria, estimación alcanzable, bytes estimados (`2 · entradas` para `i16`), y un veredicto "cabe" / "no cabe" contra `--budget-mb`/`--budget-disk-mb` (por defecto 8192/51200, ADR 0014 D6).
- Ejecutar para Bestemshi entero y registrar el resultado real en este fichero, §Cierre, antes de generar ninguna capa.

**Resultado real (2026-09-14, `tk-tools tablebase-stats --ruleset bestemshi`, presupuesto por defecto 8192 MiB RAM / 51200 MiB disco):** de las 51 capas (`s = 0..50`), las capas **`s = 0..40` caben** (hasta 7,65 GiB la mayor de ellas); las capas **`s = 41..50` no caben** (9,33 GiB a 46,81 GiB, veredicto `NO CABE`), confirmando el número corregido del addendum de ADR 0014 (`layer_len(5, 50) = 25 131 342 522`, ≈46,81 GiB). El Paso 3 puede generar y verificar las 41 capas que caben (`s = 0..40`); las 10 capas restantes quedan documentadas como trabajo futuro explícito (D6), no generadas.

Observación no verificada formalmente, solo empírica (BFS de alcanzabilidad, presupuesto corto): ninguna capa de `s` impar mostró posiciones visitadas. Es coherente con que Bestemshi arranca en 50 piedras (par) y la regla de captura solo retira piedras de un hoyo con cantidad par, así que el número de piedras en juego debería permanecer par en todo momento — si se confirma, las 25 capas impares no son alcanzables y no hace falta generarlas ni contarlas contra el presupuesto. Pendiente de una prueba formal (o de una enumeración exhaustiva de las capas pequeñas ya cubiertas por el Paso 1) antes de excluirlas del Paso 3 sin más.

**Corrección (2026-09-14, tras implementar el Paso 3): la estimación de "cabe" de arriba usaba bytes/entrada equivocados.** `tablebase-stats` asumía `2 bytes/entrada` (el tamaño en disco de un `i16`, D5), pero `tk-tbgen` generando de verdad mide un pico real de **~230 bytes/entrada** en memoria durante la resolución (el grafo de punto fijo en memoria por capa, no el fichero final ya escrito). Con el presupuesto de 8 GiB por defecto, esto deja caber hasta `s ≈ 21`, no `s = 40` como se creía. `tablebase-stats` (Paso 2) todavía no se ha corregido para medir el coste real de generación en vez del tamaño final en disco — pendiente.

### Paso 3 — Generador de capas: componentes fuertemente conexas + Jacobi local (`feat(tablebase):`, `feat(tools):`)

Cinco rondas de intentos sobre el algoritmo del punto fijo dentro de una capa, todas documentadas en los addenda de `docs/adr/0014-tablas-de-finales-por-analisis-retrogrado.md` (léelos si se retoma este paso): barrido "solo mejora" (depende del orden), barrido con recálculo completo (converge pero a un punto fijo equivocado), Jacobi de capa completa (mismo problema), predecesores + cola (el propio "oráculo" también dependía del orden), y finalmente **componentes fuertemente conexas (Tarjan) + iteración de valor síncrona sembrada en 0 restringida a cada componente** — este último, verificado por fin contra referencias genuinamente independientes (Kosaraju y un oráculo de atractores, 1.600 grafos aleatorios, 0 discrepancias), es el algoritmo correcto (`crates/tk-tablebase/src/fixpoint.rs`, motor genérico sin `tk-core`; `crates/tk-tablebase/src/solve.rs`, la conexión con el juego).

**El defecto de diseño de la conexión con el juego real está corregido.** El reparto de kazanes sintético que `solve_layer` usaba para construir cada posición interactuaba con el umbral de victoria y no coincidía con el juego real desde `s = 3` en adelante (addendum del 2026-09-14 a ADR 0014). La solución adoptada — sub-problemas independientes por `kazan_blanco` exacto dentro de cada capa, cortando a cero sin construir grafo en cuanto un kazan alcanza `win_threshold` — está implementada y verificada (commit `05bd91a`, 2026-09-15; detalle completo en el addendum 2026-09-15 de ADR 0014, el último del documento, y en el bloque "Estado vigente" al principio de esa ADR). Los 21 ficheros `.tbz` de la ronda anterior (esquema de nombres antiguo, `<s>.tbz` sin `kazan_blanco`, incorrectos) siguen en disco en `experiments/tablebases/bestemshi/` sin que `tk-tbgen` los toque ni los lea (el generador actual solo usa el layout nuevo, `<s>/<kazan_blanco>.tbz`); no se han borrado todavía (gitignored, inofensivos, pendiente de limpieza manual). Las capas generadas con el layout nuevo sí son válidas.
- Tests: en un `Ruleset` de juguete (no Bestemshi, algo mucho más pequeño construido a mano, p. ej. 2 hoyos con pocas piedras, con `Position::is_terminal` y captura ya cubiertos por el núcleo) el resultado del análisis retrógrado coincide exactamente con una enumeración exhaustiva por fuerza bruta escrita en el propio test (minimax completo sin poda, referencia independiente). Determinismo: misma capa generada dos veces da el mismo fichero (mismo checksum).
- Generar y verificar (D7, contraste con `tk-tools solve`) tantas capas de Bestemshi como el Paso 2 haya determinado que caben, de menos a más piedras en juego. Documentar en §Cierre hasta qué `s` queda resuelto.

**Resultado real (2026-09-15, commit `05bd91a`):** `solve_layer` corregido con sub-problemas independientes por `kazan_blanco` exacto (ver ADR 0014, addendum 2026-09-15). Verificado con un `Ruleset` de juguete de umbral alcanzable dentro de sus capas pequeñas (`hand_verified_ground_truth_on_a_threshold_reachable_toy_ruleset` en `crates/tk-tablebase/src/solve.rs`) y con verificación cruzada contra `tk-tools solve` sobre Bestemshi real (`s = 0..6`, repartos de `kazan_blanco` cerca y lejos del umbral): 0 discrepancias sobre 35 muestras (`tablebase_layer_matches_tk_tools_solve_across_boundary_and_safe_splits` en `bins/tk-tools/tests/tablebase_cross_check.rs`). `tablebase-stats` corregido para contar también la caché que `tk-tbgen` no libera nunca (capas inferiores + `kazan_blanco` ya resueltos de la propia capa): con el presupuesto por defecto, `s = 0..20` de Bestemshi cabe (`s = 20` da 7,93 GiB, cerca del límite), `s = 21` en adelante no cabe (11,35 GiB en `s = 21`). Hay datos reales generados en `experiments/tablebases/bestemshi/{0..20}` (gitignored). `s = 20` terminó de generarse (1.540 s, 31 sub-grafos, 10 triviales por umbral) y su checksum se confirmó re-ejecutando `tk-tbgen` sobre esa capa: cargó los 31 ficheros desde disco sin regenerar ninguno ("0 generated"). Con el presupuesto por defecto, **`s = 0..20` es todo lo que cabe**: `s = 21` exige 11,35 GiB de RAM de pico, por encima de los 8 GiB configurados, así que la generación se detiene aquí (D6: "si no cabe, pararse y reportarlo, no hay bypass silencioso") salvo que se confirme un presupuesto de máquina mayor. Paso 3 se da por cerrado con este alcance (21 capas resueltas de las 51 de Bestemshi, `s = 0..20`); el resto queda documentado como trabajo futuro explícito, tal como permite el brief.

### Paso 4 — Sonda en la búsqueda (`feat(search):`)

- `Searcher::probe_tablebase` deja de ser `None` fijo: cargas de capas por ruta (opción del agente `ab`, p. ej. `ab:tb=experiments/tablebases/bestemshi/`), consulta cuando la posición cae dentro de las capas cargadas, valor exacto tratado como `Score` (conversión de ADR 0014 D2).
- Criterio de aceptación del brief: SPRT a nodos fijos con la sonda activada contra desactivada, en Bestemshi, con Elo positivo y significativo antes de activarla por defecto en ese reglamento.

### Paso 5 — Kozdatu y juego completo (condicional a recursos, `feat(tablebase):` + `experiments/ELO.md` si se llega)

- Repetir el Paso 2 (medir primero) para Kozdatu (con tuzdik, `TuzdikKey` no trivial de ADR 0014 D2) y para el juego completo 9×9. Si alguna capa no cabe en el presupuesto configurado, **no se genera**: se documenta la estimación y el paso se cierra como trabajo futuro explícito, tal como exige el brief. No se baja el presupuesto de la máquina ni se reinterpreta el criterio para forzar un "sí cabe".

### Paso 6 — Documentación y cierre (`docs:`)

- `README.md`, `CLAUDE.md` (estado, `tk-tablebase`, `tk-tbgen`, `tablebase-stats`), `docs/architecture.md`, `docs/adr/README.md`, `docs/tablebase-format.md` si necesita ajustes tras la implementación real, `docs/plans/fase-3.md` §Cierre con la tabla de capas resueltas/verificadas por reglamento y los commits.

## Criterios de aceptación (mapa, brief §5 Fase 3)

| # | Criterio del brief | Dónde se comprueba |
| --- | --- | --- |
| 1 | Bestemshi resuelto y contrastado con búsqueda exhaustiva independiente | Paso 3 (hasta la capa que quepa, D7 de ADR 0014), Paso 6 §Cierre documenta el alcance real |
| 2 | Sonda integrada en la búsqueda con ganancia de Elo demostrada por SPRT | Paso 4, `experiments/ELO.md` |
| 3 | Formato de fichero documentado y con suma de verificación | Paso 1, `docs/tablebase-format.md` |

## Riesgos

- **Las capas grandes de Bestemshi no caben en una máquina normal** (ADR 0014 §Contexto: cota de orden 10¹⁰ en la capa inicial). Mitigación: Paso 2 mide antes de generar; el criterio 1 se cumple parcialmente y se documenta con números reales, como permite explícitamente el brief.
- **El barrido de punto fijo (D4) puede ser lento** frente a listas de predecesores explícitas. Mitigación: medir con `criterion` en el Paso 3 sobre las primeras capas generadas; si es impracticable, addendum a ADR 0014 evaluando inversión de jugadas o predecesores reindexados.
- **Ciclos mal contados como empate cuando en realidad uno de los lados sí puede forzar progreso** por un error del barrido de punto fijo. Mitigación: el test de fuerza bruta del Paso 3 sobre un reglamento de juguete cubre exactamente este caso antes de confiar el resultado en Bestemshi.
- **Presupuesto de disco/memoria del portátil de Gonza no confirmado con precisión.** Se usa 8 GB RAM / 50 GB disco como valor por defecto conservador (ADR 0014 D6, configurable); si Gonza indica otros números en cualquier momento, se actualizan sin reabrir el resto de la ADR.
- **El fichero de una capa no lleva `kazan_blanco` en su cabecera** (`Header`/`FORMAT_VERSION` sin cambios en la corrección del 2026-09-15, ver ADR 0014 addendum del mismo día): un fichero copiado o renombrado por error a la ruta de otro `kazan_blanco` de la misma capa pasa la validación de checksum sin detectarse, porque el número de entradas es igual para cualquier `kazan_blanco` de una capa dada. No se arregla en esta ronda (exigiría subir `FORMAT_VERSION` e invalidar/regenerar todo lo ya generado) porque el flujo real (`tk-tbgen` calcula sus propias rutas, sin manipulación manual de ficheros) no lo dispara hoy; queda como mejora de robustez recomendada antes de tratar estos datos como definitivos para Kozdatu/producción, o si alguna vez se manipulan estos ficheros a mano.
