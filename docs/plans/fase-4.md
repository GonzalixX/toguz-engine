# Plan de la Fase 4 — NNUE

Referencia: `PROJECT_BRIEF.md` §5 Fase 4, §6 (entrenamiento en GPU, autojuego/generación de datos es el cuello de botella, no el entrenamiento), §7 (metodología experimental: SPRT obligatorio, escalera de Elo). ADR que la justificará: 0015 (a escribir en el Paso 0). Fase 3 cerrada en `docs/plans/fase-3.md` §Cierre.

## Objetivo

Sustituir la evaluación manual por rasgos lineales (`tk-eval`, Fase 2) por una red neuronal pequeña evaluada en CPU dentro de la búsqueda alfa-beta (NNUE), sin tocar `tk-search`'s ni `tk-core`'s otros contratos más de lo necesario. Criterio de aceptación del brief: `ab-nnue` gana a `ab-classic` por SPRT con `elo1 = 20`.

## Por qué esta fase y no seguir profundizando en la Fase 3

Los tres criterios de aceptación de la Fase 3 ya están cumplidos (`docs/plans/fase-3.md` §Cierre): Bestemshi resuelto y contrastado hasta `s = 20`, sonda con +263,4 Elo por SPRT, formato documentado con checksum. Kozdatu quedó **medido, no generado** (`s = 0..9` cabe, `s = 10` en adelante no): generar esas 9 capas de verdad exigiría un layout de fichero de tres niveles y una generalización de `solve_layer` con el mismo tipo de riesgo de bug sutil que ya costó varias rondas de addenda en ADR 0014 para el caso más simple (solo `kazan_blanco`), a cambio de cubrir solo el final de un reglamento reducido que no es el juego objetivo. El propio brief describe NNUE como "la vía con mejor relación esfuerzo/ganancia" para jugar bien el juego completo (kazakh/kyrgyz, 9×9) — que es el objetivo final — así que esta fase avanza directamente hacia ahí en vez de seguir invirtiendo en una técnica (tablas de finales exhaustivas) que el propio brief ya reconoce que no escala al tablero completo (orden 10²⁵).

## Alcance

**Entra:**

- Un pipeline de datos: posiciones etiquetadas con (a) la evaluación de `ab-classic` a profundidad fija (Fase 2), (b) el resultado real de la partida que las produjo, y (c) el valor exacto de tabla de finales cuando la posición caiga dentro de lo ya generado de Bestemshi (`experiments/tablebases/bestemshi/{0..20}`) — mezcla de los tres, tal como pide el brief.
- Especificación de la entrada de la red: conteo de piedras por hoyo con codificación mixta (valor normalizado + *one-hot* por tramos), máscara de tuzdiks, kazanes, turno, y un plano explícito de paridad por hoyo (el brief insiste: "la paridad es la esencia del juego, dásela masticada").
- Arquitectura pequeña (orden 512→32→32→1, brief) entrenada en PyTorch con GPU, exportada a `safetensors`.
- Inferencia implementada a mano en Rust (crate nuevo, `tk-nnue`), cuantizada a enteros, sin dependencias pesadas en producción (mismo criterio que el resto del workspace).
- `[DECISIÓN A MEDIR, brief]`: recálculo completo con SIMD vs. actualización incremental parcial tras una jugada (que aquí modifica hasta 18 hoyos, a diferencia del ajedrez) — medir con `criterion`, quedarse con lo que dé más nodos por segundo.
- Un punto de abstracción en `tk-search` para que `Searcher` pueda evaluar con `tk-eval` (lineal, `ab-classic`) o con `tk-nnue` (`ab-nnue`) sin duplicar el resto de la búsqueda.
- Nuevo agente `ab-nnue` en `tk-agents`, mismo patrón de opciones por ruta que `EvalFile`/`TbPath` (ADR 0012/0014).
- SPRT `ab-nnue` vs `ab-classic` (criterio de aceptación del brief, `elo1 = 20`), registrado en `experiments/ELO.md`.

**No entra:** MCTS/autojuego neuronal (Fase 5), libro de aperturas y consolidación competitiva (Fase 6), generación real de tablas de finales de Kozdatu/juego completo (Fase 3, cerrada con ese alcance — sus valores exactos donde existan alimentan el dataset de esta fase como una fuente más, no se amplían aquí), cambios al contrato público de `tk-core` (si alguna de las decisiones de codificación de entrada los necesitara, se para y se pregunta antes, como pide CLAUDE.md).

## Prerrequisitos

- `python/nnue/` nuevo (entrenamiento PyTorch + exportación `safetensors`), con `uv`, mismo patrón que `python/tuning/` y `python/alphazero-bridge/` ya establecido en el repo.
- Nueva dependencia pesada en Rust para leer `safetensors` en `tk-nnue` (o un parser propio si el formato es simple de bastante para no justificarla — a decidir en el Paso 0/ADR 0015, CLAUDE.md pide preguntar antes de añadir una dependencia pesada). PyTorch/entrenamiento vive solo en Python, no entra como dependencia de Rust.
- `tk-nnue` depende solo de lo que necesite para leer pesos y evaluar (sin `tk-search`, para evitar ciclos, mismo criterio que ADR 0014 D1 con `tk-tablebase`); `tk-search` depende de `tk-nnue` igual que ya depende de `tk-eval` y de `tk-tablebase`.

## Decisiones a tomar (Paso 0, ADR 0015)

A diferencia de la Fase 3 (donde el diseño llegó ya prácticamente cerrado desde el brief), aquí el brief fija arquitectura/entrada/pipeline de entrenamiento pero deja abiertas varias decisiones de implementación que necesitan su propio ADR antes de escribir código:

- Formato exacto del dataset de posiciones etiquetadas (columnar, mismo espíritu que el brief pide para Fase 5) y dónde vive (`experiments/` gitignored, como los tableros de finales y el corpus de la Fase 2).
- Punto de abstracción en `tk-search`: ¿un trait `Evaluator` que `tk-eval`/`tk-nnue` implementan, o un enum cerrado dentro de `Searcher`? Afecta a un contrato ya público.
- Esquema de cuantización a enteros (qué bits, qué escala, redondeo) y cómo se verifica que la inferencia entera en Rust coincide con la de PyTorch en floats dentro de una tolerancia — necesita su propio test de ida y vuelta, en la línea de cómo ADR 0012 verificó el formato de pesos de `tk-eval`.
- Formato de comunicación pesos↔Rust: `safetensors` directo, o una capa de export propia (YAML/binario) análoga a `Weights::to_yaml` de `tk-eval` — a decidir por lo simple que resulte leer `safetensors` sin una dependencia pesada.
- Metodología exacta para medir "recálculo completo vs. incremental" (qué posiciones, qué profundidad, criterion o nodos/segundo en una partida real) antes de comprometerse a una de las dos.

## Pasos

Cada paso termina con fmt, clippy `-D warnings`, tests verdes y un commit convencional.

### Paso 0 — Plan y ADR (`docs:`)

Este plan y `docs/adr/0015-nnue.md` con las decisiones de arriba. Actualizar `docs/adr/README.md`.

**Nota de secuencia (ADR 0015 D1):** el dataset del Paso 1 guarda el vector de entrada ya codificado, no el tablero crudo (para que la codificación viva una sola vez, en `tk-nnue`, y Python nunca la reimplemente). Eso obliga a construir primero el núcleo de la codificación de entrada del Paso 2 (`tk-nnue::encoding`, con sus tests de ida y vuelta) y usarlo desde el escritor de registros del Paso 1; los dos pasos se ejecutan como una sola tanda de trabajo, en este orden interno, aunque el alcance y los commits siguen separados por lo que describe cada paso abajo.

### Paso 1 — Pipeline de datos (`feat(nnue):` o herramienta en `bins/tk-tools`) — hecho

Genera el dataset etiquetado: partidas de `ab-classic` (autojuego con aperturas balanceadas, mismo criterio que la arena), posiciones intermedias evaluadas a profundidad fija, resultado real de cada partida, y sustitución por el valor exacto de tabla de finales donde `experiments/tablebases/bestemshi/{0..20}` cubra la posición (vía la misma `Probe` de ADR 0014 Paso 4). Medir tamaño del dataset antes de generarlo a gran escala (mismo espíritu que D6 de ADR 0014, aunque aquí el recurso limitante es tiempo de autojuego, no memoria).

Implementado como `bins/tk-tools nnue-dataset`. Medido antes de generar a escala: ~12.000 posiciones/segundo a profundidad 6-8 (el cuello de botella del brief §6, "generar datos, no entrenar", no se manifiesta a esta escala). Datasets reales generados: `experiments/datasets/kazakh/selfplay-v1.tkds` (312.441 posiciones) y `experiments/datasets/bestemshi/selfplay-v1.tkds` (265.265 posiciones, con `tablebase_value` cubierto en la mayoría vía `--tablebase`), ambos gitignored y regenerables.

### Paso 2 — Codificación de entrada (`feat(nnue):`) — hecho

Especifica y prueba (tests de ida y vuelta, casos de pizarra) la codificación exacta: piedras por hoyo (normalizado + one-hot por tramos), máscara de tuzdiks, kazanes, turno, planos de paridad. Vive donde la use tanto el exportador de datasets (Rust o Python) como la inferencia — evitar dos implementaciones que puedan divergir.

Implementado en `crates/tk-nnue::encoding` (237 valores, especificación byte a byte en `docs/nnue-encoding.md`), canonicalizado a la perspectiva de quien mueve. El dataset del Paso 1 guarda el vector ya codificado (ADR 0015 D1), así que Python nunca reimplementa esta parte — solo lee arrays.

### Paso 3 — Entrenamiento (`python/nnue/`) — hecho

PyTorch + GPU, arquitectura inicial 512→32→32→1 (brief, punto de partida, no cerrado), pérdida mixta sobre los tres objetivos del dataset. Exportación a `safetensors`. Vigilar el aviso de la literatura sobre Oware (brief §5 Fase 5, aplica igual aquí): redes más grandes sobreajustan a finales; no agrandar la red sin comprobar la curva de pérdida por fase de partida.

Proyecto `python/nnue/` (`uv`), red 512-32-32-1 con activación acotada `[0,1]` (pensada para que la cuantización entera del Paso 4 tenga una correspondencia float/entero alcanzable, no una decisión de precisión en sí). Primera ronda real: Bestemshi converge con MAE ≈ 2,0 piedras contra `tablebase_value` en validación (rango ±30, banco de pruebas de oro, criterio de salud cumplido antes de fiarse de Kazakh); Kazakh entrena sin esa ancla (MAE ≈ 7,8 piedras contra `eval_score` en validación, rango ±82). No se ha comprobado todavía la pérdida por fase de partida (aviso de Oware) ni se ha ajustado ningún hiperparámetro más allá de los valores por defecto razonables del Paso 3 — red pequeña (~250K parámetros) y sin señal de sobreajuste evidente en esta primera ronda, pero es una comprobación pendiente antes de dar la arquitectura por cerrada, no una garantía ya verificada. Pesos en `experiments/nets/{kazakh,bestemshi}/nnue-v1.{pt,safetensors}`, gitignored.

### Paso 4 — Inferencia en Rust (`feat(nnue):`, crate `tk-nnue`) — hecho

Lee los pesos exportados, cuantiza a enteros según lo decidido en el ADR 0015, evalúa una posición. Test de correspondencia contra la inferencia en PyTorch (mismas posiciones, floats vs. enteros, dentro de tolerancia) antes de conectar nada a la búsqueda.

Implementado en `crates/tk-nnue::quant` (`QuantizedNetwork::{load, evaluate, evaluate_position}`, dependencia `safetensors` nueva pero ya autorizada por ADR 0015 D4/brief §1.1, solo en este crate). `QSCALE` subido de `64` (punto de partida del ADR) a `256` tras medir con el test de correspondencia (`crates/tk-nnue/tests/correspondence.rs`, fixture congelado de 300 posiciones reales en `crates/tk-nnue/tests/fixtures/`, generado por `python/nnue/dump_reference_fixture.py`): con `QSCALE=64` la tolerancia de ADR 0015 D3 no se cumplía (MAE 1,05 piedras); `256` la cumple con margen (MAE 0,175, error máximo 1,18, contra el límite de 1/3 piedras).

### Paso 5 — Integración en la búsqueda (`feat(search):`, `feat(agents):`) — hecho

Punto de abstracción en `tk-search` (ADR 0015) para elegir evaluador; agente `ab-nnue` en `tk-agents`, mismo patrón de opciones por ruta que `EvalFile`/`TbPath`.

Implementado como `Searcher::{load_nnue, nnue_loaded}` (`Option<tk_nnue::quant::QuantizedNetwork>`, mismo patrón que `tablebase: Option<Probe>`, ADR 0015 addendum "Paso 5" — no el enum `Evaluator` nombrado que el texto original de D2 proponía). `ab`/`ab-classic`/`ab-nnue` son tres alias puros en `tk-agents`; `nnue=<ruta>` es un parámetro opcional en los tres, y `Agent::name()` informa `"ab-nnue"` solo cuando hay red cargada de verdad. Opción TKP `NnueFile` en `bins/tk-engine`, mismo patrón que `TbPath`. Probado end to end con `tk-arena-cli match --agent "ab-nnue:nnue=<ruta>" --agent ab-classic` sobre la red real de Kazakh.

### Paso 6 — Medir recálculo completo vs. incremental (`perf(nnue):`) — hecho

`[DECISIÓN A MEDIR]` del brief, con `criterion`, metodología fijada en el ADR 0015. Documentar en `benches/RESULTS.md` y quedarse con la variante que dé más nodos por segundo.

Sin incremental (techo analítico 3,1×, muy por debajo de lo que haría falta). El benchmark reveló un problema de rendimiento real de la implementación del Paso 4 (acumulador `i64` sin vectorizar + `Vec` por llamada), corregido aparte (`benches/nnue.rs`, `benches/search_nnue.rs`, `docs/adr/0015-nnue.md` addendum "Paso 6"): 3,0× de mejora, razón contra el motor clásico de 433× a 145×. El Paso 7 usa profundidad/nodos fijos como control principal, no tiempo fijo, por esta misma razón.

### Paso 7 — SPRT y cierre (`experiment-runner`, `docs:`) — hecho

Criterio de aceptación del brief: SPRT `ab-nnue` vs `ab-classic`, `elo1 = 20`, registrado en `experiments/ELO.md`. Documentación y cierre de fase si se cumple; si no, diagnóstico (probable trabajo de `bug-hunter` sobre la codificación de entrada o la cuantización antes de descartar la arquitectura).

**Cumplido**: +194,3 Elo [+160,9, +231,4] por SPRT (`--tc nodes=5000`, `elo0=0`/`elo1=20`, veredicto H1 directo en la confirmación, `experiments/ELO.md` "Fase 4 — Paso 7"). No hizo falta diagnóstico de `bug-hunter` sobre codificación/cuantización — ambas ya estaban verificadas (Pasos 2 y 4); el problema real era de hiperparámetro de entrenamiento, no de arquitectura: las dos primeras redes (`nnue-v1`, `nnue-v2`) perdían contra `ab-classic` con `--w-result 1.0` (el resultado ruidoso de la partida pesado igual que la evaluación de búsqueda), una tercera con `--w-result 0.2` sí lo cumplió — detalle completo en `docs/adr/0015-nnue.md` addendum "Paso 7", ya aplicado como nuevo valor por defecto en `python/nnue/train_nnue.py`.

## Cierre

**Fase 4 cerrada (2026-09-16).** El único criterio de aceptación del brief §5 Fase 4 está cumplido: `ab-nnue` gana a `ab-classic` por SPRT con `elo1 = 20` (Paso 7, arriba). Los siete pasos del plan están hechos: pipeline de datos y codificación de entrada (Pasos 1-2, `crates/tk-nnue`, `bins/tk-tools nnue-dataset`), entrenamiento (Paso 3, `python/nnue`, red `512-32-32-1`), inferencia cuantizada en Rust con test de correspondencia contra PyTorch (Paso 4, `QSCALE=256`, MAE 0,175/error máx. 1,18 piedras), integración en la búsqueda y el agente `ab-nnue` (Paso 5), decisión recálculo-vs-incremental con una corrección de rendimiento real por el camino (Paso 6, sin incremental, 3,0× de mejora en la implementación de recálculo), y el SPRT de cierre (Paso 7).

Estado de `ab-nnue` al cerrar la fase: **no es el agente por defecto** de ningún binario ni de la arena — sigue siendo opt-in por `nnue=<ruta>`/`ab-nnue:nnue=<ruta>`/opción TKP `NnueFile`, exactamente igual que `tb=`/`TbPath` para las tablas de finales (ADR 0014). Activarlo por defecto, si se decide, es una decisión aparte del coordinador, no automática por haber pasado el SPRT (mismo criterio que Fase 3 dejó explícito para la sonda de tablas de finales).

Trabajo futuro explícito, no bloqueante para el cierre:
- **Búsqueda de hiperparámetros de `python/nnue`** más allá de `--w-result` (arquitectura, tasa de aprendizaje, tamaño de lote, diversidad del autojuego — hoy siempre la misma `ab-classic` a la misma profundidad fija): `0.2` es el primer valor de `--w-result` que funcionó, no un óptimo buscado.
- **Vigilar la pérdida por fase de partida** (aviso de sobreajuste a finales de la literatura de Oware, Neumann y Gros, brief §5 Fase 5): no se ha comprobado explícitamente en esta fase; Kazakh no tiene tabla de finales que sirva de ancla para detectarlo como si tuvo Bestemshi.
- **`target-cpu` distinto de genérico** para la inferencia NNUE (ADR 0015 addendum "Paso 6"): otro 1,7-2,2× disponible, aparcado por ser una decisión de portabilidad de todo el workspace, no de esta fase.
- **`ab-nnue` solo se ha medido sobre Kazakh** (el juego real, el objetivo del brief) con la red de `nnue-v3`; no se ha repetido el SPRT sobre Bestemshi/Kozdatu ni se ha reentrenado con el dataset de Bestemshi más allá de la validación de pipeline del Paso 3.

## Criterios de aceptación (brief §5 Fase 4)

| # | Criterio del brief | Dónde se comprueba |
| --- | --- | --- |
| 1 | `ab-nnue` gana a `ab-classic` por SPRT con `elo1 = 20` | **Cumplido.** Paso 7, `experiments/ELO.md` "Fase 4 — Paso 7": +194,3 Elo [+160,9, +231,4] |

## Riesgos

- **Sobreajuste a finales** (aviso explícito del brief, tomado de la literatura de Oware/Neumann y Gros): mitigación ya prevista, usar valores exactos de tabla de finales como etiqueta en el final en vez del resultado de partida, y vigilar la pérdida por fase. La sustitución por tabla de finales se implementó (Bestemshi); la vigilancia explícita de la pérdida por fase queda como trabajo futuro (ver §Cierre).
- **La actualización incremental puede no compensar** frente al recálculo completo con SIMD, dado que una siembra toca hasta 18 hoyos (a diferencia del ajedrez). Mitigación: es justo la decisión a medir del Paso 6, no una apuesta previa. **Confirmado**: techo analítico 3,1×, no se implementó.
- **El cuello de botella es generar datos de autojuego, no entrenar** (brief §6): el Paso 1 puede ser el más lento de la fase en tiempo real de máquina, aunque no en esfuerzo de diseño. **No se confirmó en la práctica**: la generación resultó barata (~12 000 posiciones/segundo); el propio entrenamiento (varias rondas de hasta 50 épocas sobre ~2M posiciones) fue el paso más lento en tiempo real de máquina de toda la fase.
- **Cuantización a enteros puede perder precisión suficiente para cambiar la jugada elegida** cerca de posiciones reñidas: mitigación, el test de correspondencia del Paso 4 contra PyTorch en floats, con una tolerancia explícita a decidir (no "cero discrepancias" a ciegas, que podría ser inalcanzable con cuantización real). **No se materializó**: tolerancia cumplida con margen amplio (D3), y el SPRT de cierre confirma que la red cuantizada juega mejor que la clásica en la práctica, no solo que se parece a su propia versión en floats.
