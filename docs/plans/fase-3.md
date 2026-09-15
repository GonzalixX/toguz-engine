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

**Corrección sobre el alcance real del cross-check contra `tk-tools solve` (2026-09-15).** La cifra "0 discrepancias en 35 muestras" de arriba es literalmente correcta pero engañosa sobre qué se puso a prueba de verdad contra una referencia independiente: de esas 35 muestras, solo **2 se resuelven por búsqueda alfa-beta exhaustiva** (`solve_value`, `--max-depth 60 --time-limit-secs 20`); **29 caen en posiciones ya terminales** (comparadas contra `tk_eval::terminal_score`, no contra búsqueda — una referencia independiente, pero no la búsqueda exhaustiva que D7 pide) y **4 quedan sin resolver** dentro del presupuesto de tiempo dado a `solve`. La causa es estructural, no un presupuesto mal elegido: `tk-tools solve` (alfa-beta exhaustivo) crece de forma exponencial y es incapaz de converger más allá de `s ≈ 6-7` de Bestemshi aunque se le den minutos por posición (10x de nodos compra solo 3 plies más, medido empíricamente). Por diseño no puede decir nada de las capas que de verdad importan para esta fase (`s` hasta 20).

**Segundo método de verificación, añadido para cubrir justo eso (2026-09-15, `bins/tk-tools/tests/tablebase_layer_consistency.rs`).** En vez de correr una búsqueda, comprueba una propiedad barata y necesaria (pero no suficiente por sí sola, ver más abajo): para una posición no terminal muestreada, genera sus jugadas legales reales con `tk-core` (no con el motor interno de `tk-tablebase`), calcula el negamax de los valores de tabla de las posiciones hijas (misma capa `s` si la jugada no capturó, `s` estrictamente menor si capturó — usando la propia tabla ya generada de esa capa inferior, no una recomputación) y comprueba que coincide con el valor de tabla de la posición padre; las posiciones terminales de la muestra se comprueban aparte contra `tk_eval::terminal_score`, no se descartan. Al no hacer ninguna búsqueda, es tan barato en `s = 20` como en `s = 0`, así que sí escala a las capas grandes (justo donde el cross-check contra `solve` no llega).

Una primera ronda de esta prueba (muestreo por cuartiles fijos, `0, len/4, len/2, 3len/4, len-1`) dio 64/64 no terminales correctas — pero una revisión encontró el muestreo sesgado: `canonical_index` enumera con el primer hoyo variando más despacio, así que esos cinco índices caen todos cerca de la misma esquina del espacio de composiciones (y dos de ellos, `0` y `len-1`, son siempre terminales), dejando solo ~3 posiciones efectivamente distintas por sub-grafo — el mismo tipo de sesgo que ya había encontrado un bug-hunter en `tablebase_cross_check.rs`. Corregido con muestreo pseudoaleatorio de semilla fija (splitmix64, sin dependencia nueva) y 500 índices por sub-grafo, más `0`/`len-1` como control dedicado de la rama terminal. **Resultado real tras la corrección: 9.406/9.406 muestras coinciden (9.036/9.036 no terminales vía negamax de sucesores reales, 370/370 terminales vía `tk_eval::terminal_score`), 0 discrepancias, en 1,11 s**, cubriendo `s ∈ {0, 1, 2, 4, 6, 10, 14, 18, 20}` con varios repartos de `kazan_blanco` (extremos cerca del umbral y balanceado).

**Qué prueba esto y qué no.** La consistencia de Bellman comprobada aquí (`v(posición) == máximo sobre jugadas de -v(hijo)`) es necesaria pero no suficiente: cualquier punto fijo del sistema la satisface, incluido uno espurio (una componente fuertemente conexa sin escape de jugadas no capturadoras admite `v(a) = -v(b) = k` para cualquier `k`, no solo el `k = 0` que el solver elige por convenio). Esa clase concreta de punto fijo espurio es justo lo que la verificación independiente del propio motor de punto fijo (`crates/tk-tablebase/src/fixpoint.rs`, contra Kosaraju y un oráculo de atractores en 1.600 grafos aleatorios, addendum "quinta ronda" 2026-09-14 de ADR 0014) ya descarta. Este test aporta la pieza que esa verificación no puede dar por sí sola: que las posiciones reales de Bestemshi, con la indexación, el enrutado de `kazan_blanco` y la contabilidad de capturas reales de `tk-core`, satisfacen la misma ecuación sobre los datos ya generados. Las dos verificaciones son complementarias; ninguna basta por sí sola. Este test complementa también al cross-check contra `solve` (que sigue siendo útil, y la referencia más independiente que hay, para las capas muy pequeñas donde sí converge) sin sustituirlo.

**Estado de las capas generadas: `s = 0..20` de Bestemshi, completo y verificado por dos métodos independientes** (cross-check contra `tk-tools solve` en las capas pequeñas donde converge, consistencia inter-capa contra `tk-core` en todo el rango `s = 0..20`, incluidas las capas grandes). `s = 21` en adelante no cabe en el presupuesto por defecto (11,35 GiB de pico contra 8 GiB configurados) y no se ha generado. No es un fallo: es el límite documentado por D6 del presupuesto actual. Cuando se decida intentarlo (más presupuesto de máquina, o aceptar el riesgo con el actual), el comando de reanudación es el ya documentado para `tk-tbgen` en `CLAUDE.md` §Comandos (`--from-layer`/`--to-layer` de `tk-tbgen --help`: toda capa por debajo de `--from-layer` debe existir ya en disco con cabecera y checksum válidos, que es el caso de `s = 0..20`; `--to-layer` por defecto llega hasta la capa inicial del reglamento, así que conviene acotarlo capa a capa), con `N = M = 21`:

```
./target/release/tk-tbgen --ruleset bestemshi --from-layer 21 --to-layer 21
```

Este es un paso manual que decide y ejecuta Gonza cuando quiera intentarlo; no se lanza automáticamente como parte de ningún otro paso.

### Paso 4 — Sonda en la búsqueda (`feat(search):`)

- `Searcher::probe_tablebase` deja de ser `None` fijo: cargas de capas por ruta (opción del agente `ab`, p. ej. `ab:tb=experiments/tablebases/bestemshi/`), consulta cuando la posición cae dentro de las capas cargadas, valor exacto tratado como `Score` (conversión de ADR 0014 D2).
- Criterio de aceptación del brief: SPRT a nodos fijos con la sonda activada contra desactivada, en Bestemshi, con Elo positivo y significativo antes de activarla por defecto en ese reglamento.

**Resultado real (2026-09-15):** implementado. `crates/tk-tablebase/src/probe.rs` (`Probe`, carga perezosa por `(s, kazan_blanco)`, caché en memoria sin desalojo) conectado a `Searcher::probe_tablebase`, con dos puntos de entrada: `ab:tb=<ruta>` (`crates/tk-agents/src/spec.rs`, falla rápido si el directorio no existe) y la opción TKP `TbPath` (`bins/tk-engine`, mismo patrón que `EvalFile`). Revisión independiente (`reviewer`) encontró y se corrigieron dos bugs reales antes de medir: (1) un `Ruleset` con `pits_per_side` distinto al de los datos cargados (p. ej. `TbPath` de Bestemshi mientras se juega Kozdatu) podía hacer que `canonical_index::index` entrara en pánico o leyera con el índice equivocado — arreglado comprobando `layer_len(rs.pits_per_side, s)` contra la longitud real del fichero antes de indexar; (2) `Searcher::negamax` cortaba también en la propia posición raíz (`ply == 0`) de una búsqueda, así que una partida real cuya raíz cayera en una capa cubierta devolvía el valor exacto de tabla sin recorrer ningún movimiento, dejando `AgentReport::best_move` en `Move::NONE` (ilegal) — arreglado restringiendo el corte a `ply > 0` (detalle completo, con los tests de regresión de cada bug, en ADR 0014, addendum 2026-09-15 "sonda en `tk-search` implementada", el último del documento). `cargo fmt`/`clippy -D warnings`/`cargo test --workspace` en verde.

**Criterio de aceptación cumplido**, con margen amplio: SPRT a nodos fijos (`--tc nodes=20000`) en Bestemshi, `ab` (control) vs `ab:tb=experiments/tablebases/bestemshi` (sonda), **+263,4 Elo [+226,8, +305,8]** a favor de la sonda (veredicto H1 directo, confirmado con las etiquetas invertidas frente a un primer match que decidió H0 para la pregunta contraria con el mismo Elo en el otro sentido, −251,9; sin faltas, sin partidas adjudicadas). Detalle completo en `experiments/ELO.md` §"Fase 3 — Paso 4". Activar la sonda por defecto (sin pasar `tb=`/`TbPath` explícitamente) para Bestemshi no se ha implementado en esta ronda — igual que los pesos de `tk-eval`, la sonda sigue siendo opt-in por ruta (ADR 0014 D1: "todas son opcionales, cargadas por ruta"); queda como decisión de producto, no de este paso, si en algún momento se quiere que `ab` cargue tablas automáticamente para un ruleset con datos disponibles.

### Paso 5 — Kozdatu y juego completo (condicional a recursos, `feat(tablebase):` + `experiments/ELO.md` si se llega)

- Repetir el Paso 2 (medir primero) para Kozdatu (con tuzdik, `TuzdikKey` no trivial de ADR 0014 D2) y para el juego completo 9×9. Si alguna capa no cabe en el presupuesto configurado, **no se genera**: se documenta la estimación y el paso se cierra como trabajo futuro explícito, tal como exige el brief. No se baja el presupuesto de la máquina ni se reinterpreta el criterio para forzar un "sí cabe".

**Resultado real del sub-paso "diseñar y medir" (2026-09-16).** El diseño del `TuzdikKey` no trivial que ADR 0014 D2 dejaba abierto está cerrado: detalle completo en ADR 0014, addendum 2026-09-15 "`TuzdikKey` no trivial: diseño concreto para Kozdatu/juego completo (Paso 5)" (el último del documento). Implementado en `crates/tk-tablebase/src/canonical_index.rs`: `TuzdikKey`, `valid_tuzdik_keys`, `tuzdik_key_count`, `tuzdik_key_index`, `layer_len_for_ruleset` (mide el tamaño real de una capa con tuzdik, suma por clave — no genera nada) y `max_tuzdik_key_layer_len` (el sub-grafo activo más grande de una capa, para estimar RAM de pico); la tabla de binomios se amplió (`MAX_K` de 12 a 15) lo justo para que las capas de Kozdatu (`pits_per_side = 7`) hasta `s` moderado sean representables — el juego completo (9×9) sigue sin serlo, no se tocó para eso en esta ronda. `bins/tk-tools tablebase-stats` ya usa estas funciones para cualquier ruleset, incluido Kozdatu.

Verificación: **43 claves de tuzdik válidas para Kozdatu real**, confirmado por cálculo cerrado y por un test de fuerza bruta independiente (`kozdatu_has_exactly_43_valid_tuzdik_keys`, `valid_tuzdik_keys_matches_an_independent_brute_force_enumeration` en `crates/tk-tablebase/src/canonical_index.rs::tests`); `layer_len_for_ruleset` contrastado contra enumeración exhaustiva de composiciones en rulesets de juguete con tuzdik (`layer_len_for_ruleset_matches_brute_force_composition_enumeration_with_tuzdik`), 0 discrepancias, y coincide exactamente con `layer_len` cuando `!tuzdik_enabled` (`layer_len_for_ruleset_matches_layer_len_without_tuzdik`).

**Medición real de Kozdatu** (`./target/release/tk-tools tablebase-stats --ruleset kozdatu`, presupuesto por defecto 8192 MiB RAM / 51200 MiB disco, verificado ejecutando el comando): de las 99 capas de Kozdatu (`s = 0..98`), las capas **`s = 0..9` caben** (`s = 9`: 5,48 GiB RAM de pico, 3,04 GiB de disco), y **`s = 10` en adelante NO caben** (`s = 10`: 12,22 GiB de pico, ya por encima del presupuesto de RAM). El corte es un escalón limpio entre `s = 9` y `s = 10`, sin comportamiento no monótono. De `s = 11` a `s = 51` el tamaño exacto sigue siendo representable por la tabla de binomios y sigue creciendo, muy por encima del presupuesto (disco de orden de **10,5 PiB en `s = 51`**, no de terabytes); de `s = 52` a `s = 98` la capa deja de ser representable por la tabla de binomios de esta crate ("no representable", igual que ya ocurre con el juego completo 9×9 en cualquier capa). Contraste de alcance: `tk-tools tablebase-stats --ruleset kazakh --layer 0` (juego completo) sigue dando "no representable" — la ampliación de la tabla de binomios de esta ronda fue solo para Kozdatu, no para 9×9. No se ha generado ninguna capa real de Kozdatu (esto es solo medición, ADR 0014 D6: "medir antes de generar").

Se corrigió además, en esta misma ronda, un bug real (ALTO) en `bins/tk-tools/src/main.rs::peak_ram_bytes`: para capas con más de una clave de tuzdik válida, usaba el tamaño de la capa entera (suma de las 43 claves de Kozdatu) como si fuera el de un único sub-grafo activo, invirtiendo el veredicto de RAM de esas capas — arreglado con la nueva `max_tuzdik_key_layer_len`. Y se corrigió una premisa incorrecta que había quedado escrita en `crates/tk-tablebase/src/lib.rs` y en el propio addendum del ADR ("una jugada sin captura nunca toca los kazanes"): con tuzdik es falsa (una jugada puede sembrar a través de un hoyo de tuzdik a mitad de camino y acreditar piedras al kazan sin ser una "jugada de captura" clásica), documentado para que una futura generalización de `solve_layer` clasifique cada arista por la posición hija real, no por si el que mueve "capturó" en el sentido clásico.

No entra en esta ronda (Paso 5 sigue abierto, condicionado a lo anterior): el layout de fichero de tres niveles (`<s>/<kazan_blanco>/<tuzdik_key_ordinal>.tbz`) y la generalización de `solve_layer` para generar de verdad las capas `s = 0..9` de Kozdatu que sí caben en el presupuesto por defecto.

### Paso 6 — Documentación y cierre (`docs:`)

- `README.md`, `CLAUDE.md` (estado, `tk-tablebase`, `tk-tbgen`, `tablebase-stats`), `docs/architecture.md`, `docs/adr/README.md`, `docs/tablebase-format.md` si necesita ajustes tras la implementación real, `docs/plans/fase-3.md` §Cierre con la tabla de capas resueltas/verificadas por reglamento y los commits.

## Criterios de aceptación (mapa, brief §5 Fase 3)

| # | Criterio del brief | Dónde se comprueba |
| --- | --- | --- |
| 1 | Bestemshi resuelto y contrastado con búsqueda exhaustiva independiente | Paso 3 (hasta la capa que quepa, D7 de ADR 0014), Paso 6 §Cierre documenta el alcance real |
| 2 | Sonda integrada en la búsqueda con ganancia de Elo demostrada por SPRT | **Cumplido** (2026-09-15): +263,4 Elo [+226,8, +305,8], Paso 4, `experiments/ELO.md` §"Fase 3 — Paso 4" |
| 3 | Formato de fichero documentado y con suma de verificación | Paso 1, `docs/tablebase-format.md` |

## Riesgos

- **Las capas grandes de Bestemshi no caben en una máquina normal** (ADR 0014 §Contexto: cota de orden 10¹⁰ en la capa inicial). Mitigación: Paso 2 mide antes de generar; el criterio 1 se cumple parcialmente y se documenta con números reales, como permite explícitamente el brief.
- **El barrido de punto fijo (D4) puede ser lento** frente a listas de predecesores explícitas. Mitigación: medir con `criterion` en el Paso 3 sobre las primeras capas generadas; si es impracticable, addendum a ADR 0014 evaluando inversión de jugadas o predecesores reindexados.
- **Ciclos mal contados como empate cuando en realidad uno de los lados sí puede forzar progreso** por un error del barrido de punto fijo. Mitigación: el test de fuerza bruta del Paso 3 sobre un reglamento de juguete cubre exactamente este caso antes de confiar el resultado en Bestemshi.
- **Presupuesto de disco/memoria del portátil de Gonza no confirmado con precisión.** Se usa 8 GB RAM / 50 GB disco como valor por defecto conservador (ADR 0014 D6, configurable); si Gonza indica otros números en cualquier momento, se actualizan sin reabrir el resto de la ADR.
- **El índice canónico no aprovecha la simetría de turno** (una posición con negras al turno es equivalente, filas intercambiadas, a una con blancas al turno): cada posición se calcula y almacena dos veces sin necesidad, lo que importa porque `s = 20` ya está al borde del presupuesto y `s = 21` no cabe. No implementado por decisión expresa (invalidaría y obligaría a regenerar las 21 capas ya generadas y verificadas). Detalle y justificación en ADR 0014, addendum 2026-09-15 "simetría de turno no aprovechada" (el último del documento); relevante sobre todo si se amplía el presupuesto para `s = 21` en adelante o al diseñar el índice de Kozdatu (Paso 5).
- **El fichero de una capa no lleva `kazan_blanco` en su cabecera** (`Header`/`FORMAT_VERSION` sin cambios en la corrección del 2026-09-15, ver ADR 0014 addendum del mismo día): un fichero copiado o renombrado por error a la ruta de otro `kazan_blanco` de la misma capa pasa la validación de checksum sin detectarse, porque el número de entradas es igual para cualquier `kazan_blanco` de una capa dada. No se arregla en esta ronda (exigiría subir `FORMAT_VERSION` e invalidar/regenerar todo lo ya generado) porque el flujo real (`tk-tbgen` calcula sus propias rutas, sin manipulación manual de ficheros) no lo dispara hoy; queda como mejora de robustez recomendada antes de tratar estos datos como definitivos para Kozdatu/producción, o si alguna vez se manipulan estos ficheros a mano.

## Cierre (2026-09-16)

Los tres criterios de aceptación del brief §5 Fase 3 (mapa más arriba) están
cumplidos, dos sin reservas y el primero con el alcance parcial que el propio
brief permite documentar explícitamente (§6: "si una capa no cabe, párate y
repórtalo").

| # | Criterio del brief | Estado | Evidencia |
| --- | --- | --- | --- |
| 1 | Bestemshi resuelto y contrastado con búsqueda exhaustiva independiente | Cumplido con alcance documentado: `s = 0..20` de las 51 capas (`s = 0..50`) generadas y verificadas por dos métodos independientes — cross-check contra `tk-tools solve` (0 discrepancias, pero solo converge hasta `s ≈ 6-7`) y consistencia inter-capa contra jugadas legales reales de `tk-core` (9.406/9.406 muestras, `s ∈ {0,1,2,4,6,10,14,18,20}`, escala a cualquier `s`). `s = 21` en adelante no cabe en el presupuesto por defecto (11,35 GiB de pico) y no se generó — límite documentado, no fallo | Paso 3, `docs/plans/fase-3.md` §Paso 3, `experiments/tablebases/bestemshi/{0..20}` (gitignored) |
| 2 | Sonda integrada en la búsqueda con ganancia de Elo demostrada por SPRT | Cumplido, con margen amplio | Paso 4: **+263,4 Elo [+226,8, +305,8]**, SPRT a nodos fijos, `experiments/ELO.md` §"Fase 3 — Paso 4" |
| 3 | Formato de fichero documentado y con suma de verificación | Cumplido | Paso 1, `docs/tablebase-format.md` (cabecera de 21 bytes, CRC-32, detección de corrupción probada con un bit volteado) |

### Alcance real en Kozdatu y el juego completo

El Paso 5 se cerró en su sub-paso "diseñar y medir", sin acometer la
generación real. Lo que sí se completó: el `TuzdikKey` no trivial que ADR
0014 D2 dejaba abierto está diseñado e implementado en
`crates/tk-tablebase/src/canonical_index.rs` (`TuzdikKey`,
`valid_tuzdik_keys`, `layer_len_for_ruleset`, `max_tuzdik_key_layer_len`),
verificado por cálculo cerrado y por fuerza bruta (43 claves de tuzdik
válidas en Kozdatu real). Con eso, `tablebase-stats --ruleset kozdatu` mide
—sin generar nada— que de las 99 capas de Kozdatu, **`s = 0..9` caben** en el
presupuesto por defecto (`s = 9`: 5,48 GiB RAM de pico, 3,04 GiB de disco) y
**`s = 10` en adelante no caben** (12,22 GiB de pico), un escalón limpio.

La generación real de esas 9 capas — que exige el layout de fichero de tres
niveles (`<s>/<kazan_blanco>/<tuzdik_key_ordinal>.tbz`) y una generalización
de `solve_layer` a tuzdik, con el mismo tipo de riesgo de bug sutil que ya
costó cinco rondas de intentos en Bestemshi (Paso 3) — **queda como trabajo
futuro explícito, no emprendido en esta fase**. Decisión del coordinador,
confirmada por Gonza: los tres criterios de aceptación ya están cumplidos, y
ninguna tabla de finales exhaustiva (Kozdatu incluida) llega a cubrir una
fracción relevante del espacio del juego completo (orden 10²⁵, kazakh/kyrgyz)
frente al objetivo final del proyecto. La relación esfuerzo/ganancia de
profundizar aquí es baja comparada con empezar la Fase 4 (NNUE), que el
propio brief describe como "la vía con mejor relación esfuerzo/ganancia"
hacia jugar bien el juego real completo. Generar Kozdatu/el juego completo
no se descarta para siempre: si en el futuro conviene, el punto de partida ya
está medido y documentado aquí y en ADR 0014.

### Optimizaciones identificadas y no implementadas

Dos, ya documentadas con su detalle completo en ADR 0014, addendum
2026-09-16 (el último del documento) — solo se referencian aquí, no se
repite el análisis: **simetría de turno** no aprovechada en el índice
canónico (cada posición se calcula y almacena dos veces) y **streaming de
capas inferiores desde disco** en `tk-tbgen` en vez de cachearlas todas en
RAM (D6, §Riesgos de este mismo plan). Ninguna de las dos se implementó
porque invalidaría y obligaría a regenerar las capas de Bestemshi ya
generadas y verificadas; quedan como mejora de presupuesto si se retoma la
generación de capas mayores.

### Commits por paso

| Paso | Commits principales | Resumen |
| --- | --- | --- |
| 0 — Plan y ADR | `7298f9b` | Plan de la fase y ADR 0014 (índice, algoritmo, formato) |
| 1 — Índice y formato de fichero | `e31b613` | `tk-tablebase`: índice canónico, formato binario por capa, `docs/tablebase-format.md` |
| 2 — `tablebase-stats` | `b5a7df7` | `tk-tools tablebase-stats`: medir antes de generar (D6) |
| 3 — Generador de capas | `8661b40`, `05bd91a`, `b7a984d` | Motor de punto fijo por componentes fuertemente conexas; corrección del defecto de diseño de `solve_layer` (sub-problemas por `kazan_blanco`); segundo método de verificación (consistencia inter-capa contra `tk-core`), escala a `s = 20` |
| 4 — Sonda en la búsqueda | `ea0bb8d` | `tk_tablebase::Probe` conectada a `Searcher::probe_tablebase`; dos bugs de revisión corregidos antes de medir; SPRT +263,4 Elo |
| 5 — Kozdatu y juego completo (parcial) | `23eaa88` | `TuzdikKey` no trivial diseñado e implementado para medir; medición real de Kozdatu (`s = 0..9` cabe); corrección de un bug ALTO en `peak_ram_bytes`; generación real no emprendida |
| 6 — Documentación y cierre | (este commit) | `README.md`, `CLAUDE.md`, `docs/architecture.md`, `docs/tablebase-format.md`, este `§Cierre` |

**Fase 3 cerrada.** Empieza la Fase 4 (NNUE), plan en `docs/plans/fase-4.md`.
