# Plan de la Fase 5 — Agentes neuronales por autojuego

Referencia: `PROJECT_BRIEF.md` §5 Fase 5, §6 (autojuego es el cuello de botella, no el entrenamiento), §7 (metodología experimental). ADR: 0016 (Paso 0). Fase 4 cerrada en `docs/plans/fase-4.md` §Cierre.

## Objetivo

Dos agentes nuevos: `mcts`/`uct` (línea base MCTS/UCT sin red, referencia) y `az`/`gumbel-az` (Gumbel AlphaZero: red de política/valor/margen + PUCT con selección Gumbel en la raíz). Criterio de aceptación del brief: el agente neuronal gana al mejor agente clásico (`ab-nnue`, Fase 4) **a igualdad de tiempo real**, incluido el coste de inferencia — no a igualdad de nodos.

## Coordinación con la sesión paralela de entrenamiento en GPU

Gonza tiene otra sesión decidiendo, por su cuenta, qué librería de GPU usar para entrenar la red en Python. Este plan no toca esa decisión ni el código de entrenamiento en sí: fija los dos contratos que la conectan con el resto del sistema (ADR 0016, apartado Consecuencias) — el formato del dataset de autojuego que produce `bins/tk-selfplay`, y la forma exacta (entrada/salidas) que `tk-net::PolicyValueNet::load` espera del `.onnx` exportado. Los pasos de este plan que sí requieren una red entrenada de verdad (6-7) esperan a que esa sesión entregue una primera red exportable; los pasos 1-5 (búsqueda MCTS/PUCT/Gumbel, crate `tk-net`, `tk-selfplay`) no la necesitan y avanzan en paralelo.

## Alcance

**Entra:**

- Línea base MCTS/UCT puro (fórmula UCT, sin red, *rollout* aleatorio) para tener referencia de fuerza.
- Motor de árbol genérico en `tk-search` (`LeafEvaluator`, `Selection::{Uct, Puct}`) compartido por ambos agentes (ADR 0016 D1-D2).
- Crate nuevo `tk-net`: inferencia ONNX (`ort`, ya autorizado por el brief §1.1) de la red de política/valor/margen, con `evaluate`/`evaluate_batch` desde el primer día (ADR 0016 D3).
- Selección Gumbel top-*k* + *sequential halving* en la raíz, PUCT simple en el resto del árbol (ADR 0016 D7) — la pieza que hace viable jugar bien con 16-32 simulaciones.
- Entrada de la red = `tk_nnue::encoding::encode` reutilizada (ADR 0016 D4); planos de historia como `[DECISIÓN A MEDIR]`.
- `bins/tk-selfplay`: autojuego paralelo en Rust con inferencia por lotes, dataset columnar propio con tres objetivos (política mejorada por MCTS, resultado, margen — ADR 0016 D5).
- Agentes `mcts`/`uct` y `az`/`gumbel-az` en `tk-agents`.
- SPRT `az` vs. `ab-nnue` a igualdad de tiempo real (criterio de aceptación del brief), registrado en `experiments/ELO.md`.
- Vigilancia explícita de la pérdida por fase de partida (pendiente aplazado de Fase 4, aviso de la literatura de Oware/Neumann y Gros) antes de cerrar esta fase.

**No entra:** entrenamiento en sí ni la elección de librería de GPU (la sesión paralela), libro de aperturas y consolidación competitiva (Fase 6), generalizar tablas de finales a Kozdatu/juego completo (Fase 3, cerrada con ese alcance), cambios al contrato público de `tk-core` (parar y preguntar si alguna decisión los necesitara).

## Prerrequisitos

- `python/` gana el proyecto de entrenamiento de la red de política/valor/margen (nombre y librería de GPU: decisión de la sesión paralela, no de este plan) con exportación a ONNX, mismo patrón `uv` que `python/nnue`/`python/tuning`/`python/alphazero-bridge`.
- Nueva dependencia pesada en Rust: `ort` (ligaduras de ONNX Runtime), ya autorizada por el brief §1.1, aislada en `crates/tk-net` (ADR 0016 D3) para no arrastrarla a `tk-search` ni a binarios que no la necesitan.
- `tk-net` depende de `tk-core` y de `tk-nnue` (solo por `encoding::encode`, ADR 0016 D4); no depende de `tk-search`. `tk-agents` pasa a depender también de `tk-net`.

## Pasos

Cada paso termina con fmt, clippy `-D warnings`, tests verdes y un commit convencional.

### Paso 0 — Plan y ADR (`docs:`)

Este plan y `docs/adr/0016-mcts-gumbel-alphazero.md`. Actualizar `docs/adr/README.md` y `docs/architecture.md`.

### Paso 1 — Motor de árbol genérico + línea base MCTS/UCT (`feat(search):`)

`crates/tk-search::mcts`: nodo/árbol en arena (`Vec`, sin `Rc`/`RefCell`/`unsafe`), `trait LeafEvaluator`, `enum Selection::{Uct, Puct}`, `UniformRollout` (RNG propio del módulo, ADR 0016 D2). Sin dependencia de red: se puede implementar, probar y medir sin esperar a la sesión paralela de entrenamiento. Tests: invariante de conservación de piedras en el *rollout*, `mcts` juega legal siempre, coincide con búsqueda exhaustiva en Bestemshi para posiciones triviales (1-2 piedras en juego), determinismo con semilla fija.

Agente `mcts`/`uct` en `tk-agents` (`Selection::Uct` + `UniformRollout`, parámetros `simulations`/`c` en el spec, mismo patrón `nombre:clave=valor` que el resto).

### Paso 2 — Crate `tk-net` (`feat(net):`)

`PolicyValueNet::{load, evaluate, evaluate_batch}` sobre `ort`, entrada vía `tk_nnue::encoding::encode` (ADR 0016 D4), tres salidas nombradas (política/valor/margen) validadas al cargar (mismo criterio defensivo que `tk_nnue::quant::QuantizedNetwork::load` con la metadata de `safetensors`). Se puede probar con una red mínima exportada a mano (pesos aleatorios, arquitectura fija) sin esperar a que la sesión paralela entrene nada de verdad — el test de este paso es "carga y produce salidas con la forma correcta", no "juega bien".

### Paso 3 — `Selection::Puct` + adaptador de red como `LeafEvaluator` (`feat(search,agents):`)

`Selection::Puct` en `tk-search::mcts` (nodos no raíz). Adaptador en `tk-agents` que implementa `LeafEvaluator` para `tk_net::PolicyValueNet`: enmascara/renormaliza `policy_logits` sobre las jugadas legales de `tk-search` (que `tk-net` no conoce), pasa `value` sin transformar. Con la red mínima del Paso 2 basta para probar el cableado end-to-end.

### Paso 4 — Selección Gumbel en la raíz (`feat(search):`)

Gumbel top-*k* + *sequential halving* + `completedQ` (ADR 0016 D7), aislado en el árbol de `tk-search::mcts` (parámetro de la raíz, no afecta a nodos interiores). Tests: con `m = jugadas_legales` (sin recorte) y presupuesto grande, la política objetivo converge hacia jugar la jugada de mayor valor exacto en posiciones de Bestemshi donde se conoce la verdad (tabla de finales, Fase 3); determinismo con semilla fija en el muestreo Gumbel.

Agente `az`/`gumbel-az` en `tk-agents` (D3+D7, `nnue=<ruta ONNX>` obligatorio, falla rápido si no carga).

### Paso 5 — `bins/tk-selfplay` (`feat(selfplay):`)

Autojuego paralelo (`rayon`, mismo patrón de hilos que la arena) con inferencia por lotes contra `tk-net` (medir primero el reparto de tiempo simulación/inferencia, brief §6, antes de optimizar nada). Dataset columnar propio (ADR 0016 D5) a `experiments/datasets/<ruleset>/selfplay-az-*.tkds`, gitignored. Puede ejercitarse de punta a punta con la red mínima del Paso 2 (sin jugar bien, pero validando formato/paralelismo/*checksum*) antes de tener una red entrenada de verdad.

### Paso 6 — Entrenamiento real y primera red (coordinado con la sesión paralela)

Cuando la sesión paralela tenga elegida la librería de GPU y un primer proyecto de entrenamiento, generar un dataset real con `tk-selfplay` (red mínima o `ab-nnue`-guiado como arranque en frío si hace falta *bootstrap*), entrenar la red de tres cabezas, exportar a ONNX y validar con `tk-net` que carga y produce salidas razonables. Vigilar pérdida por fase de partida (pendiente aplazado de Fase 4) desde la primera ronda, no al final.

### Paso 7 — SPRT y cierre

Criterio de aceptación del brief: `az` gana a `ab-nnue` por SPRT **a igualdad de tiempo real** (no de nodos, porque la inferencia de red tiene un coste real que el criterio exige contabilizar), registrado en `experiments/ELO.md`. Si no lo cumple, diagnóstico antes de descartar la arquitectura (candidatos: pocas simulaciones, dataset de autojuego demasiado pequeño/poco diverso, sobreajuste a finales — comprobar la pérdida por fase antes que nada más).

## Criterios de aceptación (brief §5 Fase 5)

| # | Criterio del brief | Dónde se comprueba |
| --- | --- | --- |
| 1 | El agente neuronal gana al mejor agente clásico a igualdad de tiempo real (con coste de inferencia incluido) | Paso 7, SPRT `az` vs. `ab-nnue`, `experiments/ELO.md` |

## Riesgos

- **Sobreajuste a finales** (mismo aviso de la literatura de Oware que Fase 4 aplazó vigilar explícitamente): esta vez no se aplaza — Paso 6 vigila la pérdida por fase desde la primera ronda de entrenamiento.
- **Gumbel mal implementado es difícil de detectar a simple vista** (el árbol sigue jugando jugadas razonables incluso con un `completedQ` sutilmente incorrecto): mitigación, Paso 4 verifica contra la verdad exacta de las tablas de finales de Bestemshi donde existan, no solo "juega jugadas que parecen razonables".
- **`ort` es una dependencia nativa pesada** (biblioteca de ONNX Runtime, no solo Rust): aislada en `tk-net` (ADR 0016 D3) para no penalizar la compilación de quien no la necesita; si en la práctica complica la compilación multiplataforma más de lo esperado, es una revisión de esa decisión, no un motivo para no empezar.
- **La sesión paralela puede cambiar de librería de GPU o de arquitectura de red a mitad de esta fase**: mitigación, los contratos de ADR 0016 (formato de dataset, forma de entrada/salida ONNX) son el único acoplamiento real; mientras se respeten, el resto de esta fase no necesita reabrirse.
