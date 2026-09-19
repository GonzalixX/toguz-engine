# ADR 0016 — Fase 5: MCTS/UCT, red de política/valor/margen y Gumbel AlphaZero

- **Estado:** Aceptado
- **Fecha:** 2026-09-16
- **Fase:** 5

## Contexto

`docs/plans/fase-5.md` (Paso 0) deja abiertas las decisiones de implementación que el brief (§5 Fase 5, §3) no fija: el brief dice *qué* construir (línea base MCTS/UCT sin red, agente principal Gumbel AlphaZero, red con tres cabezas, autojuego paralelo en Rust con inferencia por lotes) pero no *cómo* encaja en el workspace ya existente (Fases 0-4 cerradas: `tk-core`, `tk-search` con PVS/MTD(f), `tk-eval`, `tk-tablebase`, `tk-nnue`, `tk-agents`).

Restricción de partida importante: **una sesión paralela de Gonza está resolviendo, por su cuenta, qué librería de GPU usar para entrenar la red en Python** (elección de framework/backend de entrenamiento). Este ADR y el plan de Fase 5 no deciden nada sobre esa pieza: fijan el contrato de datos (formato del dataset de autojuego) y el contrato de pesos (ONNX) que la conectan con el lado Rust, para que ambas líneas de trabajo avancen sin bloquearse mutuamente ni pisarse los ficheros.

Dependencia pesada nueva: el brief (§1.1) ya autoriza `ort` (ligaduras de ONNX Runtime) para inferir en Rust las redes de política/valor — no es una decisión que este ADR reabra, solo decide **dónde** en el workspace se enlaza.

## Opciones

- **Dónde vive el árbol de búsqueda MCTS/PUCT.** (a) Un crate nuevo (`tk-mcts`), aislado de `tk-search`. (b) Dentro de `tk-search`, como módulo nuevo junto a `search`/`tt` — el brief (§3) ya lo sitúa ahí explícitamente (`tk-search/ # alfa-beta (PVS), tabla de transposición, MCTS/PUCT`), y comparte `tk-core`/`tk-eval` con la búsqueda clásica sin ganar nada por separarlo.
- **Cómo conviven MCTS/UCT (línea base, sin red) y PUCT/Gumbel (principal, con red).** (a) Dos implementaciones de árbol independientes, una por agente. (b) Un único motor de árbol genérico sobre una hoja evaluable (`LeafEvaluator`): la línea base usa *rollout* aleatorio uniforme + fórmula UCT clásica; el agente principal usa la red (política + valor, sin *rollout*) + selección PUCT/Gumbel. Comparten nodo, expansión, *backpropagation* y contabilidad de visitas.
- **Dónde se enlaza `ort`.** (a) Directamente en `tk-search`, junto al árbol. (b) `tk-search` define el `trait LeafEvaluator` y el árbol genérico, sin depender de `ort` en absoluto; un crate nuevo `tk-net` (dependencia `ort` + `tk-nnue` para reutilizar `encoding::encode`) implementa el evaluador de red; `tk-agents` es quien conecta `tk-net` con `tk-search::mcts` al construir el agente `az`. `ort` es una dependencia bastante más pesada que `safetensors` (enlaza una biblioteca nativa de ONNX Runtime, no solo Rust puro) — mantenerla fuera de `tk-search` evita que todo binario que ya depende de `tk-search` hoy (benches, `tk-engine` sin red, tests de búsqueda clásica) arrastre esa biblioteca nativa sin necesitarla.
- **Formato de entrada de la red.** (a) Especificar una codificación nueva desde cero para Fase 5. (b) Reutilizar `tk_nnue::encoding::encode` (237 valores, ADR 0015 D1) como entrada base, más planos de historia opcionales — evita divergencia entre lo que ya se verificó en Fase 4 y lo nuevo, y AlphaZero no necesita una entrada muy distinta de NNUE (ambas son "estado actual codificado", la diferencia está en las cabezas de salida, no en la entrada).
- **Formato del dataset de autojuego.** (a) Formato columnar real (Arrow/Parquet), fiel a la letra del brief pero dependencia pesada nueva en un binario Rust solo para escribir. (b) Mismo espíritu que `tk_nnue::dataset` (ADR 0015 D1): fichero binario propio de registros de tamaño fijo, checksum CRC-32, sin dependencia nueva, leído desde Python con NumPy estructurado — precedente ya aceptado y ya escrito una vez en este mismo repositorio.
- **Selección en la raíz de Gumbel AlphaZero.** (a) Implementar PUCT estándar de AlphaZero también en la raíz (ruido de Dirichlet clásico). (b) Gumbel top-*k* + *sequential halving* en la raíz (Danihelka et al., *Policy improvement by planning with Gumbel*, ICLR 2022) — es la pieza que el brief pide explícitamente porque funciona bien con pocas simulaciones (16-32), que es el caso de este juego (ramificación ≤ 9). Los nodos interiores (no raíz) usan PUCT determinista simple, sin ruido — el mecanismo de Gumbel del paper solo se aplica en la raíz.

## Decisión

- **D1 — Ubicación del árbol.** Opción (b): nuevo módulo `crates/tk-search/src/mcts.rs`. `Position` se clona en cada nodo (33 bytes, ADR 0003 ya asume que copiar `Position` es barato — `Undo` ya es una instantánea completa) en vez de mantener una pila de `make_move`/`unmake_move` compartida entre ramas del árbol, que no encaja con exploración no lineal. No hay tabla de transposición compartida con PVS: MCTS mantiene su propio árbol en un `Vec` (arena de nodos por índice, sin `Rc`/`RefCell`, sin `unsafe`).
- **D2 — Motor genérico + `LeafEvaluator`.** Opción (b):

  ```rust
  pub trait LeafEvaluator {
      /// Priors sobre las jugadas legales (no necesariamente normalizados;
      /// el árbol los normaliza) y valor de la posición desde el punto de
      /// vista de quien mueve, en `[-1, 1]` (margen normalizado:
      /// `(kazan_propio - kazan_rival) / total_stones`, mismo signo que
      /// `tk_core::Score`, pero flotante y acotado para estabilidad de
      /// entrenamiento — igual convención que AlphaZero).
      fn evaluate(&mut self, rs: &Ruleset, pos: &Position, legal: &MoveList) -> LeafEval;
  }
  pub struct LeafEval { pub priors: Vec<(Move, f32)>, pub value: f32 }
  ```

  Dos implementaciones:
  - `UniformRollout` (línea base, vive en `tk-search`, sin dependencias nuevas): `priors` uniformes (`1/n` sobre jugadas legales), `value` = resultado de un *rollout* aleatorio uniforme hasta posición terminal, usando un xorshift64 propio del módulo (mismo patrón que `tk_agents::rng`, duplicado deliberadamente en vez de compartido — `tk-search` no puede depender de `tk-agents`, que ya depende de `tk-search`, y una utilidad de 15 líneas no justifica tocar el contrato público de `tk-core` para centralizarla, ver ADR 0009).
  - Evaluador de red: fuera de `tk-search` (D-ort más abajo), implementa el mismo `trait LeafEvaluator` pero sin *rollout* — usa directamente política y valor de la red.
  - Selección de nodo: parametrizada por una `enum Selection { Uct { c: f32 }, Puct { c_puct: f32 } }`. `Uct` es la fórmula clásica `Q + c·√(ln(N_padre+1)/(n_hijo+1))` (línea base). `Puct` es la fórmula de AlphaZero `Q + c_puct·P(s,a)·√(N_padre)/(1+n_hijo)` (agente principal, nodos no raíz).
  - Agente `mcts`/`uct` (línea base, `tk-agents`): `Selection::Uct` + `UniformRollout`, sin red, cero dependencia de `ort`/`tk-net`.

- **D3 — `ort` aislado en `tk-net`.** Opción (b): crate nuevo `crates/tk-net`, dependencias `tk-core`, `tk-nnue` (solo por `encoding::encode`) y `ort`. Expone:

  ```rust
  pub struct PolicyValueNet { /* ort::Session */ }
  pub struct NetEval { pub policy_logits: [f32; MAX_PITS_PER_SIDE], pub value: f32, pub margin: f32 }
  impl PolicyValueNet {
      pub fn load(path: &Path) -> Result<Self, NetError>;
      pub fn evaluate(&self, rs: &Ruleset, pos: &Position) -> NetEval;
      pub fn evaluate_batch(&self, rs: &Ruleset, positions: &[Position]) -> Vec<NetEval>;
  }
  ```

  `evaluate_batch` existe desde el primer día (no como optimización tardía): el brief exige "inferencia por lotes contra la GPU" para que el autojuego en Rust sea barato, y diseñar la API sin *batching* obligaría a reescribirla después. `tk-search` no depende de `tk-net` ni de `ort`; `tk-agents` sí, y es quien implementa `LeafEvaluator` para `PolicyValueNet` (adaptador: interpreta `policy_logits` con la máscara de jugadas legales que sí tiene `tk-search::mcts`, hace softmax solo sobre esas y pasa `value` tal cual — `margin` de momento no lo usa el árbol, ver D6).
- **D4 — Entrada de la red: reutiliza `tk_nnue::encoding`.** Opción (b): `PolicyValueNet` construye su entrada con `tk_nnue::encoding::encode` (237 valores, ya especificado en `docs/nnue-encoding.md` y verificado en Fase 4), sin duplicarla. Planos de historia (posiciones de jugadas anteriores) quedan como `[DECISIÓN A MEDIR]`: el Paso de entrenamiento mide si añaden Elo antes de comprometerse — si se añaden, es una extensión aditiva de `tk-nnue::encoding` (un nuevo `encode_with_history`), no una reescritura.
- **D5 — Formato del dataset de autojuego.** Opción (b): mismo espíritu que `tk_nnue::dataset` (ADR 0015 D1), fichero binario propio con cabecera + registros de tamaño fijo + CRC-32. Vive en `bins/tk-selfplay` (no en un crate compartido: ni `tk-search` ni `tk-net` necesitan releerlo, solo Python lo consume, mismo criterio que `nnue-dataset` en `bins/tk-tools` no justificó un crate propio). Cada registro: vector de entrada ya codificado (237 valores, D4) + política objetivo mejorada por MCTS (`π` sobre hasta 9 jugadas, D7) + resultado real de la partida (`z`) + margen final (`m`) — mismo criterio de "tres objetivos" que el brief pide para las tres cabezas. Ruta: `experiments/datasets/<ruleset>/selfplay-az-*.tkds`, gitignored (mismo patrón que Fase 4).
- **D6 — Tres cabezas y su uso en el árbol.** Política (≤ 9 logits, uno por hoyo posible, igual convención de índice que `tk_core::Move`) alimenta los *priors* de PUCT; valor (`[-1,1]`) es lo que retropropaga el árbol; margen (auxiliar, predice piedras exactas de diferencia final) es una señal de entrenamiento adicional que el árbol **no** consume directamente — solo mejora el gradiente de la red durante el entrenamiento (mismo rol que `eval_score`/`tablebase_value` en Fase 4: densifica la señal, no cambia la búsqueda). Esto es una decisión deliberadamente simple para la primera ronda; si se mide que mezclar `margin` en el valor retropropagado ayuda, es una extensión aditiva, no una reescritura.
- **D7 — Gumbel en la raíz, PUCT simple en el resto.** Opción (b), siguiendo Danihelka et al. 2022: en la raíz, con presupuesto total de simulaciones `N` (16-32 por defecto) y `m = min(16, jugadas_legales)`, se muestrean `m` jugadas sin reemplazo vía el truco Gumbel-top-*k* sobre `logit_a + gumbel_a`, y se reparte `N` entre ellas por *sequential halving* (cada fase descarta la mitad peor por `completedQ`, dobla las simulaciones por jugada superviviente). `completedQ(a)` usa el valor medio del hijo si está visitado, o el valor de la red en `a` si no se ha visitado ninguna vez (evita simulación desperdiciada solo para "probar" cada jugada). La política objetivo que se guarda en el dataset (D5) es `softmax(logit_a + σ(completedQ(a)))` sobre **todas** las jugadas legales, no solo las `m` de la raíz — es el objetivo mejorado que el paper usa para entrenar la cabeza de política, y es lo que hace que 16-32 simulaciones basten. Los nodos no raíz usan `Selection::Puct` simple (sin Gumbel, sin ruido) — sería derrochar presupuesto de simulación en re-explorar profundidad con la misma técnica pensada solo para decidir entre pocas alternativas en la raíz.
- **D8 — Agentes nuevos en `tk-agents`.** `mcts`/`uct` (línea base, D2, sin red) y `az`/`gumbel-az` (D3+D7, con red obligatoria por ruta — falla rápido en construcción si no carga, mismo criterio que `tb=`/`nnue=`). Ninguno es agente por defecto de ningún binario (mismo criterio que `ab-nnue` y la sonda de tablas de finales, Fases 3-4).

## Consecuencias

- `tk-search` gana un módulo (`mcts`) y ninguna dependencia nueva: sigue compilando y pesando igual para todo lo que no usa MCTS (PVS/MTD(f), `tk-engine` clásico, benches existentes).
- `tk-net` es el único crate del workspace que enlaza `ort`/ONNX Runtime; un `cargo build` que no toque `tk-agents:az` o `bins/tk-selfplay` no paga ese coste de compilación/enlazado.
- `tk-agents` pasa a depender también de `tk-net` (antes solo de `tk-core`/`tk-search`/`tk-eval`/`tk-tablebase`/`tk-nnue`) — dependencia nueva, pero coherente con que `tk-agents` ya es el punto donde se ensamblan agentes a partir de piezas de crates más abajo en el grafo.
- El contrato Python↔Rust queda fijado en dos puntos, independientes de qué librería de GPU se use para entrenar: (1) el dataset de autojuego (D5, formato de fichero) y (2) los pesos exportados a ONNX que `tk-net::PolicyValueNet::load` espera (forma de entrada = `tk_nnue::encoding::INPUT_LEN`, tres salidas nombradas política/valor/margen) — la sesión paralela que decide la librería de entrenamiento en Python solo necesita respetar estos dos contratos, no coordinar nada más con este ADR.
- Riesgo de sobreajuste a finales (aviso del brief, literatura de Oware/Neumann y Gros): mismo mitigador que Fase 4 (usar tabla de finales como etiqueta en vez de resultado de partida donde exista) más vigilancia explícita de la pérdida por fase de partida — pendiente explícito de Fase 4 que esta fase sí debe comprobar antes de cerrar (no repetir el aplazamiento).

## Addendum 2026-09-16 — Paso 1: presupuesto *anytime* en `MctsSearcher::search`

No estaba fijado en D2: la primera implementación dejaba que `budget.nodes`/`budget.time` solo **recortaran** por debajo de `MctsOptions::simulations`, nunca lo ampliaran — con un control de tiempo real (`movetime=1000`) el árbol paraba tras sus `simulations` por defecto (p. ej. 200) en microsegundos, sin gastar el tiempo disponible. Un `reviewer` lo señaló como incompatible con el criterio de aceptación del Paso 7 ("a igualdad de tiempo real"). Corregido: `budget.nodes = Some(n)` es ahora el tope real (saturado a `u32::MAX`, no recortado por `simulations`); con solo `budget.time = Some(t)` el tope de simulaciones es `u32::MAX` y el único freno es el reloj; solo `Budget::UNLIMITED` (o un presupuesto que MCTS ignora, como uno solo de profundidad) usa `opts.simulations` por defecto. Documentado en el doc comment de `MctsOptions::simulations` y en `docs/architecture.md`.

## Addendum 2026-09-16 — Paso 2: `PolicyValueNet::evaluate`/`evaluate_batch` son infalibles por contrato, no degradan en silencio

D3 fijaba la firma de `evaluate`/`evaluate_batch` sin `Result`, pero no decía qué hacer si `ort::Session::run` fallara en tiempo real (no debería, si `load` validó bien las formas, pero sería posible ante un bug de validación). La primera implementación degradaba a un `NetEval` con todo a cero. Un `reviewer` lo señaló como el modo de fallo silencioso más peligroso posible para este agente: el árbol seguiría jugando jugadas legales y "razonables" con política uniforme y valor cero, indistinguible a simple vista de una red simplemente floja (mismo riesgo que `docs/plans/fase-5.md` ya anotaba para Gumbel mal implementado). Corregido: `evaluate`/`evaluate_batch` mantienen la firma sin `Result` pero `panic!` con el `NetError` real si la inferencia falla — es un error de programación (la validación de `load` debería haberlo impedido), no una condición esperable en uso normal, y así lo documenta su `# Panics`. Se añadió además `try_evaluate_batch(&self, rs, positions) -> Result<Vec<NetEval>, NetError>` como variante recuperable para quien la necesite. De paso, `load()` se hizo más estricto: la dimensión de lote debe ser dinámica (no un entero fijo) tanto en la entrada como en las tres salidas, y el grafo debe declarar exactamente una entrada — antes, un `.onnx` exportado con lote estático pasaba `load` y solo fallaba (en silencio, con el bug de arriba) en el primer `evaluate_batch` con más de una posición.

## Addendum 2026-09-16 — Paso 4: fórmulas exactas de Gumbel top-*k* + *sequential halving*

D7 fijaba el mecanismo en prosa (Danihelka et al. 2022) pero no las fórmulas exactas necesarias para implementarlo sin ambigüedad. Esta es la especificación concreta que usa el Paso 4, con dos simplificaciones deliberadas respecto al paper original (documentadas como tales, no como transcripción literal):

- **Logits de Gumbel a partir de `LeafEval.priors`, no de un logit crudo aparte**: el árbol genérico (`tk-search::mcts`) solo conoce `LeafEval.priors: Vec<(Move, f32)>` (ya restringido a jugadas legales y normalizado por el propio árbol, D2), nunca un logit sin normalizar. Se usa `logit_a := ln(max(prior_a, ε))` (`ε = 1e-9`, guarda contra `ln(0)`). Es matemáticamente equivalente a usar el logit real sin normalizar para todo lo que necesita Gumbel top-*k* y *sequential halving* (ranking y muestreo sin reemplazo vía `gumbel_a + logit_a`): ambos difieren solo en una constante aditiva independiente de `a` (la de la normalización softmax), y esa familia de algoritmos es invariante a un desplazamiento aditivo común. Consecuencia práctica: Gumbel no necesita ningún cambio en `tk-net`/`NetworkEvaluator`, es puramente un mecanismo de `tk-search::mcts` genérico sobre cualquier `LeafEvaluator` (aunque solo tiene sentido real con uno que dé prioridades informativas, no con `UniformRollout`).
- **`completedQ(a)` para una jugada sin ninguna simulación asignada todavía**: `v_root` (el valor devuelto por el `LeafEval` de la propia raíz al expandirla), no una media ponderada de los valores de las jugadas ya visitadas (el `v_mix` exacto del paper). Simplificación deliberada — evita un segundo estado agregado por nodo sin cambiar el comportamiento cualitativo (favorecer jugadas con más simulaciones y mejor `Q` medido), verificada empíricamente en el Paso 4 contra las tablas de finales de Bestemshi antes de darla por buena.
  - Jugada con `n(a) > 0`: `q_hat(a) = -(value_sum(a) / n(a))` (misma convención negamax que el resto del árbol, D2).
  - Jugada con `n(a) = 0`: `q_hat(a) = v_root`.
- **Transformación monótona**: `σ(q) = (c_visit + max_n) · c_scale · q`, con `max_n` = la visita máxima entre las jugadas del conjunto de candidatas vivo en ese momento (no de todas las jugadas legales de la raíz). Valores de partida del paper, expuestos como parámetros del agente, no cableados: `c_visit = 50.0`, `c_scale = 1.0` — punto de partida a medir/ajustar por SPRT como cualquier otro hiperparámetro de búsqueda del proyecto (ADR 0011 ya fija este mismo criterio para `window`/`extend`), no un valor final.
- **Reparto de simulaciones por fase**: con `m` candidatas iniciales (`m = min(16, jugadas_legales)`) y presupuesto total `N` para la fase de la raíz, `num_fases = max(1, ⌈log2(m)⌉)`. En la fase `p` (0-indexada) con `current_m` candidatas vivas, cada una recibe `max(1, ⌊N / (num_fases · current_m)⌋)` simulaciones **nuevas** (una simulación = descender forzando la primera jugada de la raíz a esa candidata, luego `Selection::Puct` normal sin Gumbel en el resto del camino — mismo motor de expansión/*backprop* que el resto del árbol). Tras cada fase, se reordenan las candidatas vivas por `gumbel_a + logit_a + σ(completedQ(a))` y sobrevive la mitad mejor (`⌈current_m/2⌉`), hasta quedar 1 sola — esa es la jugada jugada. Si el presupuesto `N` se agota antes de completar todas las fases, se hace el corte final con los valores que haya en ese momento (mejor esfuerzo), no es un error.
- **Objetivo de política para el dataset de autojuego** (Paso 5, `tk-selfplay` lo consume, Paso 4 solo lo calcula y lo expone): `softmax(logit_a + σ(completedQ(a)))` sobre **todas** las jugadas legales de la raíz, no solo las `m` candidatas — las jugadas fuera del muestreo de Gumbel nunca se visitan, así que su `completedQ` cae también en `v_root` (mismo valor para todas ellas, D7 ya lo preveía).
- **Nombre de parámetro del agente**: el agente nuevo (`az`/`gumbel-az`) usa `net=<ruta.onnx>` para la red, no `nnue=<ruta>` como decía D8 literalmente — `nnue=` ya significa "pesos `safetensors` para `tk_nnue::quant`" en `ab`/`ab-classic`/`ab-nnue` (Fase 4); reutilizar el mismo nombre para un fichero `.onnx` de formato y crate distintos (`tk-net`) sería confuso aunque no fuera ambiguo en código, porque cada agente parsea sus propios parámetros por separado.

## Addendum 2026-09-17 — Ya no hay ninguna sesión paralela decidiendo la librería de GPU; el Paso 6 pasa a esta línea de trabajo

La restricción de partida del §Contexto ("una sesión paralela de Gonza está resolviendo, por su cuenta, qué librería de GPU usar para entrenar la red en Python") ya no aplica: no existe tal sesión. El stack de entrenamiento para la red de política/valor/margen de esta fase es el mismo que ya decidió y documentó la Fase 4 para `python/nnue` (ADR 0015, addendum "el entrenamiento no usaba GPU, y el fallo no era el índice de PyPI"): PyTorch, resuelto contra un índice CUDA explícito de `uv` (`[[tool.uv.index]]`/`[tool.uv.sources]` en `python/nnue/pyproject.toml`, CUDA 12.6), mismo patrón `uv` que el resto de `python/`.

**Matiz nuevo respecto a ADR 0015, adoptado deliberadamente solo para esta fase:** si CUDA no está disponible, el entrenamiento de esta fase avisa de forma bien visible y continúa en CPU, en vez de parar con un error como decide ADR 0015 (`resolve_device`, `python/nnue/train_nnue.py`) para `python/nnue`. El motivo de ADR 0015 se respeta igual — lo que no se tolera es que el entrenamiento corra en CPU sin que nadie se entere, como pasó sin aviso claro en las tres rondas de la Fase 4 — pero aquí el criterio adoptado es avisar de forma visible, no parar. Es una diferencia real de criterio entre fases, no una inconsistencia accidental: se deja constancia explícita para que quien retome cualquiera de los dos proyectos de entrenamiento no lo lea como un olvido.

El Paso 6 del plan (`docs/plans/fase-5.md`: crear el proyecto de entrenamiento en `python/`, entrenar la primera red desde un dataset de `bins/tk-selfplay` y exportarla a ONNX) pasa a ser trabajo de esta misma línea de trabajo, no una entrega externa que se espera.

**Qué no cambia:** los dos contratos Python↔Rust fijados en este ADR — D5 (formato del fichero de dataset de autojuego) y D3/D4 (forma de entrada/salidas del `.onnx` que `tk-net::PolicyValueNet::load` valida) — siguen exactamente igual. Nada de lo ya implementado en los Pasos 1-5 (motor de árbol genérico, `tk-net`, adaptador `LeafEvaluator`, Gumbel top-*k* + *sequential halving*) se reabre por este cambio.

## Addendum 2026-09-17 — Paso 4 (corrección): con solo reloj, el calendario de Gumbel va por rondas de presupuesto doblado

El addendum "Paso 4" fija el reparto de simulaciones en función de un `N` **conocido de antemano**, y el addendum "Paso 1" dice que un presupuesto solo de tiempo equivale a un tope de `u32::MAX` simulaciones. Las dos reglas juntas son incompatibles: un `reviewer` lo detectó antes del commit. Con `budget.time = Some(t)` y `budget.nodes = None`, `sims_per_candidate = ⌊u32::MAX / (num_fases · current_m)⌋ ≈ 10⁸`, así que **toda la búsqueda se consumía dentro de la primera fase, sobre la primera candidata**: cero *sequential halving*, `policy_target` one-hot exacto y `best_move` degradado a una muestra de la política contrastada contra `v_root`. Medido antes del arreglo (kazakh, posición inicial, `UniformRollout`, `m = 16`): `movetime=1000` gastaba 131.488 nodos con **una sola** de las 9 jugadas de la raíz visitada. Es exactamente el modo de fallo que `docs/plans/fase-5.md` §Riesgos anticipa para Gumbel (juega legal y plausible, no se ve a simple vista) y afecta justo al control de tiempo con el que se mide el criterio de aceptación del brief en el Paso 7 ("a igualdad de tiempo real").

La regla del addendum "Paso 1" no se puede trasladar aquí tal cual: `search` (UCT) no necesita conocer `N` por adelantado, cada simulación es independiente de las demás; el calendario de Gumbel, en cambio, **divide `N` por adelantado** entre candidatas y fases.

**Decisión:** `N` deja de ser "el presupuesto total de la llamada" y pasa a ser "el presupuesto de **esta ronda**", con rondas *anytime* de presupuesto doblado.

- `budget.nodes = Some(n)`: `N = n` saturado a `u32::MAX`, **una sola ronda** (sin cambio respecto a lo ya especificado). Si además hay reloj, el reloj sigue cortando.
- `budget.nodes = None` y `budget.time = None` (`Budget::UNLIMITED`, o solo profundidad, que MCTS ignora): **una sola ronda** con `N = opts.root_simulations` (sin cambio).
- `budget.nodes = None` y `budget.time = Some(t)`: rondas sucesivas. La primera con `N₁ = max(opts.root_simulations, m_inicial)`; cada ronda **completada** dobla `N` (`saturating_mul(2)`) mientras quede reloj.
- **Qué se muestrea una sola vez para toda la llamada**: el árbol (las visitas y `value_sum` acumulados de rondas anteriores se conservan, que es lo que hace que cada ronda estime mejor que la anterior), el ruido de Gumbel y los logits — volver a muestrear el ruido a mitad de búsqueda cambiaría el conjunto de candidatas, y el ruido es *una* muestra de la política para *esta* posición. Lo que sí se reinicia en cada ronda es el conjunto de candidatas al top-*m* inicial, igual que la profundización iterativa reinicia desde la profundidad 1.
- **Disciplina de ronda incompleta**, la misma que la profundización iterativa de `tk-search::search`: agotar el presupuesto *propio* de una ronda es un final normal y no descarta nada; un corte real del reloj a mitad de ronda **descarta esa ronda** y vale el resultado (`best_move`, `policy_target`, `root_value`) de la última completada. Excepción: si es la primera ronda la que no llega a completarse, se devuelve su mejor esfuerzo, como ya decía el addendum "Paso 4".
- `report.nodes` acumula el trabajo real de todas las rondas, incluida una descartada.

Medido después del arreglo (kazakh, posición inicial, `Budget::time(40 ms)`, `m = 8`): **4.351 nodos y 8 de 9 jugadas de la raíz visitadas**, frente a 1 de 9 antes. El test de regresión correspondiente está en el módulo de tests de `crates/tk-search/src/mcts.rs` y falla con la implementación anterior (comprobado forzando el comportamiento antiguo a propósito).

**Decisiones acompañantes del mismo lote**, todas señaladas por la misma revisión:

- `GumbelReport` gana `visits: Vec<(Move, u32)>` (visitas de cada hijo de la raíz, misma convención que `MctsReport::visits`). Sin esto, el muestreo top-*k* y el calendario de halving son **inobservables desde fuera**: no se podían escribir los tests que comprueban que el recorte de candidatas ocurre de verdad, y el autojuego del Paso 5 se quedaba sin nada con lo que diagnosticar.
- El agente `az` **rechaza** `m < 2` y `simulations = 0` en construcción (`BuildError::BadValue`). Estaban fuera de la especificación de D7 (`m = min(16, jugadas_legales)`) y producían en silencio un agente que no busca nada: `m_inicial = 1`, el bucle de fases no se ejecuta ni una vez, `nodes = 0` y la jugada sale de una muestra pura de la política.
- `NetworkEvaluator::evaluate` **recorta** `value` a `[-1, 1]`. `tk-net` documenta que pasa el valor de la red sin recortar y `LeafEval::value` exige `[-1, 1]` (con `debug_assert` en el árbol): el adaptador de `tk-agents` es el punto exacto donde se cruzan los dos contratos, así que un `.onnx` exportado sin `tanh` en la cabeza de valor deja de romper todo en compilación *debug*. `tk-net` no se toca.
- Con una raíz terminal (violación de contrato del llamador, ya cubierta por un `debug_assert`), `search_gumbel` degrada igual que `search` en release en vez de panicar por índice fuera de rango.
- `MctsSearcher::for_gumbel(evaluator)` como constructor nuevo: `search_gumbel` no lee nunca `MctsOptions`, y obligar al llamador a fabricar uno ficticio era una verruga de API que además impedía detectar por tests si el motor lo usara por error. `MctsSearcher::new` no cambia.

**Dos aclaraciones del addendum "Paso 4"** que el texto original dejaba ambiguas y que la implementación resuelve así:

- El `σ` del `policy_target` final usa `max_n` sobre **todas** las jugadas de la raíz, no sobre el conjunto vivo de candidatas. La frase original ("la visita máxima entre las jugadas del conjunto de candidatas vivo en ese momento") describe el uso de `σ` *dentro* del calendario; al calcular el objetivo de política el conjunto vivo tiene ya un solo elemento, así que no aplica. El valor elegido es el `max_b N(b)` del paper y en la práctica coincide, porque las jugadas no candidatas tienen siempre 0 visitas.
- **Propiedad conocida, no defecto**: con `c_visit = 50` y presupuestos grandes, el `policy_target` satura a one-hot **exacto** en `f32` (en cuanto `(c_visit + max_n)·Δq` supera ≈ 88, los demás términos subdesbordan a cero; medido: con `N = 3000`, siete de nueve entradas salen exactamente `0.0`). Es fiel a la fórmula, y D7 ya dice que `c_visit`/`c_scale` son valores de partida a ajustar por SPRT — pero importa para el Paso 6: una divergencia KL contra un objetivo con ceros exactos no se comporta igual que una entropía cruzada, y la pérdida de la cabeza de política tiene que tenerlo en cuenta.

## Addendum 2026-09-17 — Paso 5: formato real del dataset, hilos, y por qué la inferencia por lotes se aplaza

D5 fija el formato del dataset de autojuego en prosa ("cabecera + registros de tamaño fijo + CRC-32, cada registro = entrada codificada + política mejorada + resultado + margen"). Esto es lo que quedó implementado en `bins/tk-selfplay`, con dos añadidos respecto a D5 que se documentan aquí porque tocan el contrato Python↔Rust:

- **Magia `TKSP` de 4 bytes al principio**, que `tk_nnue::dataset` (ADR 0015 D1) no tiene. Los dos formatos comparten extensión (`.tkds`) y directorio (`experiments/datasets/<ruleset>/`), así que la magia convierte "alimentar un dataset de autojuego al lector de NNUE", o al revés, en un error ruidoso en vez de una lectura basura.
- **Campo `ply: u16` por registro** (número de ply de la posición dentro de su partida, 0 = posición inicial), que D5 no preveía. Sin él, la **vigilancia de la pérdida por fase de partida** que `docs/plans/fase-5.md` §Riesgos exige para el Paso 6 —el pendiente que la Fase 4 aplazó y esta fase se comprometió a no repetir— no se puede calcular desde Python sin rejugar las partidas.

Cabecera (29 bytes, *little-endian*): magia (4) + `version: u32` (1) + `ruleset: u8` + `input_len: u32` + `policy_len: u32` + `record_count: u64` + `checksum: u32` (CRC-32 IEEE 802.3 del cuerpo). Registro (990 bytes): `input: [f32; 237]` (`tk_nnue::encoding::encode`, D4) + `policy: [f32; 9]` + `result: i16` + `margin: i16` + `ply: u16`. La política se indexa por `Move::source()`, la misma convención con la que `NetworkEvaluator` lee `policy_logits`, y las probabilidades de dos jugadas legales que compartan hoyo de origen (el caso `declining` con `tuzdik_mandatory = false`) se **suman** en la misma casilla. `result` y `margin` van desde el punto de vista de quien mueve en esa posición, no desde blancas. `result ∈ {-1, 0, 1}` (resultado) y `margin` en piedras (margen final) son dos etiquetas separadas a propósito: D6 pide tres cabezas y deja a la fase de entrenamiento elegir qué mezcla usar como objetivo de valor, así que el dataset lleva ambas y no prejuzga.

**Hilos: el plan decía `rayon`, la implementación usa `std::thread::scope`.** El plan pide "`rayon`, mismo patrón de hilos que la arena", pero la arena (`tk-arena::tournament::run_match`) no usa `rayon`: usa hilos con ámbito, un `AtomicUsize` de reparto y escritura de cada resultado en `slots[i]` por índice. Eso es lo que se ha copiado, porque es lo que de verdad garantiza el invariante innegociable del repositorio (la ejecución con `T` hilos y con 1 hilo produce exactamente las mismas partidas): la semilla de cada partida sale de su índice y el orden del fichero no depende de qué hilo termine antes. Verificado en ejecución real: los `.tkds` de `--threads 1` y `--threads 4` salen idénticos byte a byte. Efecto secundario bueno: un binario menos que arrastra `rayon`.

**La inferencia por lotes se aplaza, con medición y criterio de reapertura explícito.** El plan la pide en el Paso 5 ("medir primero el reparto de tiempo simulación/inferencia, brief §6, antes de optimizar nada"), y `--stats` mide justo eso. Cifras reales (bestemshi, 4 partidas, red mínima de pesos aleatorios `crates/tk-net/tests/fixtures/dummy.onnx`, `--simulations 32`): **94,5 % del tiempo dentro de la red con 1 hilo y 98,2 % con 4**, ≈ 6,4 µs por evaluación, ≈ 4.900 posiciones/s por hilo. La decisión, con esos números delante:

- El eje de lote natural es **entre partidas**, no dentro de una: una búsqueda Gumbel evalúa una hoja cada vez y no tiene nada que agrupar consigo misma. Aprovecharlo exige que la búsqueda pueda **suspenderse en las hojas** (pérdida virtual + evaluaciones pendientes), lo que es un rediseño de `tk-search::mcts`, no una optimización local de `bins/tk-selfplay`.
- Ese 94-98 % se mide contra una red de juguete con pesos aleatorios, donde lo que domina es el **coste por llamada**, no el cómputo. En términos absolutos el autojuego no es hoy el cuello de botella que el brief §6 anticipaba: generar el primer dataset de este tamaño son minutos, no horas.
- Rediseñar el motor de árbol contra ese número sería optimizar contra un fantasma. **Criterio de reapertura**: se remide con la primera red real del Paso 6; si una ronda de generación de dataset deja de caber en un tiempo razonable, el rediseño entra en esta fase y no se empuja a la siguiente.

**Comprobación pendiente, anotada para el Paso 6:** el determinismo frente al número de hilos está garantizado por el lado Rust, pero `PolicyValueNet` se comparte por referencia y varias llamadas a `Session::run` corren a la vez sobre la misma sesión de ONNX Runtime. Con la red mínima (GEMMs diminutos) los ficheros salen idénticos; con una red real, la partición *intra-op* de un matmul grande es donde podría aparecer una reducción en coma flotante dependiente del reparto de hilos. Hay que repetir la comparación byte a byte de `--threads 1` contra `--threads N` con la primera red entrenada y, si divergiera, fijar los hilos *intra-op* a 1 en `tk-net`.

**Lector Python del dataset**: no se entrega en este paso. La Fase 4 sí entregó el suyo (`python/nnue/dataset.py`) junto al proyecto de entrenamiento; aquí el formato queda especificado arriba y el lector vivirá en el proyecto de entrenamiento del Paso 6, que es su único consumidor.

## Addendum 2026-09-17 — Pasos 6 y 7: lo que la campaña de entrenamiento cambia respecto a lo decidido aquí

Cierre de los Pasos 6 y 7. El cuaderno de laboratorio completo, con las quince
rondas y su razonamiento, está en `experiments/az-training.md`; aquí van solo
las decisiones que tocan lo que este ADR fijó, más las que hay que dejar
escritas porque condicionan cualquier trabajo posterior sobre este código.

**Desviación de D2: el objetivo de la cabeza de valor deja de ser el margen
normalizado y pasa a ser el resultado de la partida.** D2 define la semántica de
`LeafEval::value` como "margen normalizado a `[-1, 1]` desde el punto de vista
de quien mueve". El entrenamiento usa desde la ronda 3 `--w-result 1.0`, con lo
que la cabeza de valor aprende el resultado `{-1, 0, 1}` en vez del margen. La
razón está medida: con el objetivo derivado del margen, la cabeza de valor
—la única que el árbol consume— recibía el **0,04 %** del gradiente, porque su
MSE vivía en ≈ 0,0085 mientras el de la cabeza de margen vivía en ≈ 216; el
cambio, junto con bajar `--w-margin` de 0,1 a 0,01, vale **+221,1 Elo**
[+124,6, +364,1] en un experimento factorial sobre el mismo dataset.

Qué cambia y qué no:

- **El contrato de tipos no cambia.** Sigue siendo un escalar en `[-1, 1]` desde
  la perspectiva de quien mueve, que es lo único que el árbol necesita para
  retropropagar. `tk-search::mcts`, `tk-net` y `NetworkEvaluator` no se tocan.
- **Lo que cambia es lo que el número significa.** La conversión a `Score` de
  `AzAgent` (`root_value × total_stones × Score::PER_STONE`) ya no se puede leer
  como "piedras de ventaja". Comprobado que el efecto es solo cosmético: la
  arena no usa `AgentReport::score` para nada decisivo —ni adjudica, ni ordena,
  ni entra en la estadística, que es su propio marcador pentanómico—, así que
  afecta a los registros y al `info score` de TKP, y a nada más.
- **D6 sigue en pie**: la cabeza de margen sigue siendo señal auxiliar que el
  árbol no lee. Lo que se ha corregido es su **peso**, no su papel.

**La inferencia por lotes se mantiene aplazada, ahora con la medición contra
red real que el addendum "Paso 5" exigía para reabrir el asunto.** Aquel
addendum fijó el criterio: remedir con la primera red real y, si una ronda de
generación de dataset dejaba de caber en un tiempo razonable, el rediseño entra
en esta fase. Los números con red entrenada: **31,3 µs por evaluación de hoja,
77 % del tiempo dentro de la red, ~5.150 posiciones/s con 12 hilos**, y una
generación completa (18.000 partidas a 64 simulaciones, ~2,2 M posiciones, más
el entrenamiento y el partido de arena) en **642-741 s**. Cabe de sobra, así que
el criterio de reapertura no se dispara y el rediseño no entra. Además, el
diagnóstico a igualdad de nodos del Paso 7 acota lo que hay ahí: `az` gana
+154 a +168 Elo a igualdad de nodos frente a +73 a +142 a igualdad de reloj, así
que el coste total de la inferencia vale del orden de 50-80 Elo. Es Elo real,
pero **ya no es requisito para el criterio de la fase**, que se cumple pagando
ese coste.

**La comprobación de determinismo que el addendum "Paso 5" dejó pendiente está
hecha y sale bien.** Aquel texto avisaba de que `PolicyValueNet` se comparte por
referencia entre hilos y que, con una red real, la partición *intra-op* de un
matmul grande podría introducir una reducción en coma flotante dependiente del
reparto de hilos. Repetida la comparación byte a byte con una red entrenada
(`az-gen11.onnx`, 200 partidas, 64 simulaciones): los ficheros de **1, 4 y 12
hilos son idénticos** (mismo MD5). **No** hay que fijar los hilos *intra-op* a 1
en `tk-net`, y el invariante del repositorio se sostiene también con red real.

**Valores de partida de D7 que siguen sin barrer, y por qué importa decirlo.**
`c_visit = 50`, `c_scale = 1`, `c_puct = 1,5` y `m = 16` se han usado tal cual
durante toda la campaña; ninguno se ha ajustado por SPRT, que es lo que D7 y el
addendum "Paso 4" decían que habría que hacer. No es un olvido sino una
priorización: las palancas de datos (simulaciones de autojuego, reparto de
gradiente, bucle generacional) resultaron valer cientos de Elo y se agotaron
primero. Queda además una **pista concreta sobre `c_visit`**: subir las
simulaciones de autojuego de 64 a 128 no aportó nada medible (60 pares, +58 =4
−58), y la explicación que encaja es la que el addendum "Paso 4" ya anticipaba
—con `c_visit = 50` el `policy_target` satura hacia one-hot cuanto mayor es el
presupuesto—, de modo que más simulaciones mejoran el *orden* de las jugadas
pero dejan de añadir información a la cabeza de política. Es hipótesis, no
hecho, y es el primer sitio donde mirar si alguien vuelve a esa palanca.

**Decisiones de entrenamiento que no estaban en este ADR y quedan fijadas**
(el detalle y las cifras, en `experiments/az-training.md`):

- **64 simulaciones** de autojuego por posición. 32 → 64 vale +373,6 Elo;
  64 → 128, nada.
- **Tronco 256×256.** 128×128 se midió dos veces a 60 pares y las dos veces el
  intervalo cruzó el cero. Importa que el partido es a igualdad de reloj, así
  que la ventaja de velocidad de la red pequeña ya está contada dentro del
  resultado.
- **Ventana de repetición de 2 generaciones** en el entrenamiento (+55,5 Elo
  [+7,9, +105,2] contra su control). Su límite hoy es la memoria de la máquina,
  no el criterio: alargarla exige cargar por lotes desde disco.
- **`--epochs 16` con parada temprana.** Subir el tope no cambia nada: la
  parada temprana ya elegía el óptimo, y el `.onnx` de 30 épocas salió byte a
  byte idéntico al de 12.

**Defecto conocido de `bins/tk-selfplay`, no arreglado en esta fase.** La
semilla por partida es `mix(cfg.seed ^ i)` (`selfplay.rs:203`), y como el XOR es
una biyección, dos semillas base que difieran en menos que el número de partidas
recorren **el mismo conjunto de partidas**, solo que asignado a índices
distintos. Comprobado: tres autojuegos con semillas 778, 779 y 780 dan ficheros
de exactamente el mismo tamaño, con las mismas longitudes de partida permutadas
de dos en dos. Consecuencia práctica: no se puede obtener un segundo lote
independiente de autojuego con la misma red cambiando la semilla. No invalida
nada de lo medido —cada generación usa una red distinta, que es la fuente de
variación que importa— pero sí invalida "repetir con otra semilla" como forma de
replicar. No se arregló durante la campaña para no romper su comparabilidad
interna. `tk-arena` **no** tiene este problema: sus aperturas salen de un flujo
único sembrado con `mix(seed)` (`openings.rs:14`) y dos semillas dan aperturas
genuinamente distintas.

---

## Addendum 2026-09-18 — Dos hallazgos de la auditoría del entrenamiento, registrados sin tocar nada

Auditoría de corrección de todo el conducto de entrenamiento (`python/az`,
`bins/tk-selfplay`, `crates/tk-net`, `crates/tk-nnue`) hecha al preparar el
repositorio para publicarse. No se ha cambiado ningún hiperparámetro ni
ninguna constante: los dos hallazgos de abajo tocan decisiones medidas de este
ADR, y la regla del proyecto es que eso se mueve con un SPRT delante, no con
un razonamiento. Quedan escritos aquí para que quien retome el trabajo no
tenga que volver a encontrarlos.

### 1. `sigma` satura el objetivo de política a un *one-hot* en todos los presupuestos, no solo en los grandes

D7 fija `sigma(q) = (c_visit + max_n) · c_scale · q` con `c_visit = 50` y
`c_scale = 1.0`, y el `policy_target` que se guarda en el dataset es
`softmax(logit + sigma(completedQ))` sobre todas las jugadas legales
(`crates/tk-search/src/mcts.rs`, `sigma` y `search_gumbel`).

El addendum "Paso 4" ya registró la saturación a *one-hot* como "propiedad
conocida, no defecto", pero **la midió en otras condiciones**: con
`UniformRollout` y `LeafEval::value = margen / total_stones`, donde `|q| ≈
0,05–0,2` y el rango de `sigma` entre hermanos se quedaba en unidades. El
addendum "Pasos 6 y 7" cambió después el objetivo de la cabeza de valor al
**resultado** de la partida (`--w-result 1.0`), con lo que `|q|` se acerca a 1
y la diferencia típica entre hermanos pasa a `(50 + max_n) · Δq` ≈ 30–120,
por encima del umbral en el que `f32` subdesborda a cero exacto. **La
interacción entre las dos decisiones no estaba registrada en ninguna parte.**

No es una conjetura: el propio fixture de contrato del repositorio, generado
con `--rollout --simulations 8 --m 4` sobre bestemshi, ya guarda un
`policy = [2,7e-17, 1,0, 6,2e-10, 2,2e-16, 1,0e-8, 0, 0, 0, 0]`
(`bins/tk-selfplay/src/dataset.rs`, test del fixture compartido). Con la red
campeona y valores cercanos a ±1 la degeneración es mayor, no menor.

Consecuencia sobre el producto de datos: la cabeza de política se entrena
contra un **argmax duro**, no contra la política mejorada de Gumbel. Se pierde
el reparto de masa entre jugadas casi equivalentes, que es justamente lo que
`--w-policy` pretendía destilar. Dicho de otro modo: la campaña que produjo
`az-gen7` funcionó **a pesar** de esto, no gracias a ello, y aquí hay margen
sin explorar.

**Qué hacer, y en qué orden.** No cambiar `c_scale` a ojo. D7 ya se
comprometió a un barrido por SPRT de `c_visit`/`c_scale`/`c_puct`/`m` que
sigue **sin hacer**; este hallazgo le da su primera hipótesis concreta y
dirigida: bajar `c_scale` (el artículo original lo aplica sobre una `Q` ya
reescalada) o normalizar `q` al rango observado antes de `sigma`, midiendo
contra la campeona actual. Es también la "pista concreta sobre `c_visit`" que
`experiments/az-training.md` dejó abierta.

### 2. La Fase 5 no tiene el ancla numérica entre PyTorch y la inferencia en Rust que sí tiene la Fase 4

`python/az/export.py` asigna `output_names = ["policy", "value", "margin"]`
**por posición** sobre la tupla que devuelve `PolicyValueMarginNet.forward`, y
nada comprueba después que cada nombre lleve el tensor que dice llevar.
Escenario que lo dispara: alguien reordena ese `return` o inserta una cabeza
nueva en medio. Entonces el `.onnx` etiqueta el margen como `"value"`; como
ambos son `[batch, 1]` de `f32`, **pasan** `onnx.checker`, el test de contrato
de `python/az`, la validación de forma y tipo de `tk_net::PolicyValueNet::load`
y la evaluación de hoja — que se limita a hacer `clamp(-1, 1)`, con lo que un
margen en piedras se satura en silencio a ±1 y se usa como valor. El motor
seguiría jugando jugadas legales y solo perdería fuerza: exactamente el modo
de fallo silencioso que este ADR quiso evitar en su addendum "Paso 2".

La Fase 4 **sí** tiene la red de seguridad equivalente
(`crates/tk-nnue/tests/correspondence.rs`: 300 casos reales de PyTorch
contrastados contra la inferencia en Rust, con fixture versionado). La Fase 5
no: los tests de `crates/tk-net` comprueban finitud y consistencia entre lote
e individual, no valores.

**Qué hacer.** El análogo de `correspondence.rs` para `tk-net`: una red
pequeña exportada de verdad más un fichero de N entradas con sus
`(policy, value, margin)` calculados en PyTorch, y un test que compare
`PolicyValueNet::evaluate` contra esos valores con tolerancia estrecha. Es
trabajo acotado y no depende de ninguna decisión pendiente.

### Lo que la auditoría comprobó y estaba bien

Para que no se vuelva a mirar: el índice de la cabeza de política es el mismo
(`Move::source()`) en el generador, en el entrenamiento y en el enmascarado de
legales en inferencia; el signo y la perspectiva de `result`/`margin` son
coherentes entre `.tkds`, la codificación canonicalizada a quien mueve, el
negamax del árbol y la sonda NNUE, sin ningún signo dependiente del turno
fuera de sitio; el layout del registro `.tkds` coincide byte a byte entre el
escritor en Rust y el lector en Python, con el fixture compartido anclando
`result`/`margin`; la ventana de repetición corta cada fichero por separado
antes de concatenar, así que la validación no cae entera en la generación más
reciente; el arreglo de la semilla de `bins/tk-selfplay` está y no queda
ningún otro sitio con el patrón defectuoso; y la cuantización NNUE tiene
margen de sobra en el acumulador `i32` (cota real medida ≈ 7,8·10⁷ frente a
2,1·10⁹).

## Addendum 2026-09-18 — Cierra el §1 del addendum anterior: el álgebra de normalizar `q`

El addendum 2026-09-18 "Dos hallazgos de la auditoría del entrenamiento" (§1,
más arriba) dejó registrada la saturación del objetivo de política a un
*one-hot* y apuntó, sin desarrollarlo, a normalizar `q` como primera
hipótesis dirigida. Esto cierra esa hipótesis con el álgebra completa y su
implementación (Fase 7, commit `d326257`, `crates/tk-search/src/mcts.rs`).

**El resultado central**: normalizar `q` con el min-max del artículo
(Danihelka et al., ICLR 2022; `mctx/_src/qtransforms.py`,
`rescale_values=True`) es **exactamente equivalente** a usar `sigma` con un
`c_scale` adaptativo por posición igual a `c_scale/den`, donde
`den = max(max(q) - min(q), [`Q_RANGE_EPSILON`])` es el rango de
`completedQ` (junto con `v_root`) en esa posición concreta. La prueba es
directa desde la definición: sea
`apply(q) = (q - min) / den` el reescalado y `sigma(q) = (c_visit + max_n) ·
c_scale · q` la transformación monótona de D7/addendum "Paso 4". Entonces

```
sigma(apply(q)) = (c_visit + max_n) · c_scale · (q - min) / den
                 = (c_visit + max_n) · (c_scale / den) · q  −  (c_visit + max_n) · c_scale · min / den
                 =        sigma con c_scale' = c_scale/den        −         término constante en q
```

El término `-(c_visit + max_n) · c_scale · min / den` no depende de `q`
(depende solo de `min`, `den`, `max_n`, que son los mismos para todas las
jugadas candidatas evaluadas con el mismo `QScale`), así que es un
desplazamiento aditivo común. Dos de los tres sitios donde `sigma` se usa son
invariantes a un desplazamiento aditivo común por construcción:

- **El softmax de `gumbel_policy_snapshot`** (`policy_target =
  softmax(logit_a + sigma(completedQ(a)))`): sumar la misma constante a todos
  los argumentos de un softmax no cambia el resultado (`softmax(x + c) =
  softmax(x)`).
- **El argmax/ranking de `MctsSearcher::run_gumbel_round`** (qué candidatas
  sobreviven cada fase de *sequential halving*, ordenadas por
  `gumbel_a + logit_a + sigma(completedQ(a))`): sumar la misma constante a
  todas las candidatas no cambia su orden relativo.

Por eso normalizar no es un cambio cualitativo de la fórmula: es, bit por
bit salvo error de redondeo de punto flotante, un `c_scale` que en vez de ser
fijo (`1.0`) se adapta a la dispersión real de `q` en cada posición. La
implementación (`QScale`, `crates/tk-search/src/mcts.rs`) lo codifica así de
forma literal: `QScale::IDENTITY` (`min = 0.0, inv_den = 1.0`) reproduce el
comportamiento anterior a esta fase bit a bit, y el test
`normalisation_is_an_adaptive_c_scale` comprueba la equivalencia completa
(normalizar con `c_scale = c` da el mismo resultado, salvo el desplazamiento
aditivo ya cancelado, que no normalizar con `c_scale = c / den`).

**Consecuencia numérica con los valores reales del proyecto.** Con 64
simulaciones de autojuego, ~9 jugadas legales, `max_n ≈ 17` y `c_visit = 50`
(los mismos que el addendum 2026-09-18 §1 ya usó), el margen típico entre
`sigma` de dos hermanos pasa de **~134 nats sin normalizar** (`den` implícito
= 2, el rango completo de `q ∈ [-1, 1]`) a **~67 nats normalizando** (`den`
real, típicamente menor que 2 porque `q` no cubre todo `[-1, 1]` en una
posición concreta). El cambio basta para que **dejen de aparecer ceros
exactos en `f32`** (el umbral de subdesbordamiento de `exp(-x)` está
alrededor de `x ≈ 88`, y 67 queda por debajo mientras que 134 lo supera con
margen) — el test
`a_raw_target_underflows_to_exact_zeros_and_a_normalised_one_does_not` lo
comprueba con un caso concreto. Pero **el objetivo sigue siendo un one-hot a
efectos prácticos de gradiente**: un margen de 67 nats entre la mejor
jugada y el resto sigue concentrando el softmax en un solo componente hasta
la última cifra representable de un `f32` normal, muy lejos de "reparto de
masa entre jugadas casi equivalentes". Normalizar resuelve el síntoma exacto
(ceros duros en el objetivo guardado) pero no el problema de fondo (dureza
del objetivo).

**Lo que de verdad desatura** el objetivo, según esta misma álgebra, es bajar
el producto `(c_visit + max_n) · c_scale` un orden de magnitud completo, no
reescalar `q` a `[0, 1]`. Y `--c-scale` ya es una bandera de CLI
(`bins/tk-selfplay/src/main.rs`, `crates/tk-agents/src/spec.rs` para el
agente `az`/`gumbel-az`), disponible para medirse por SPRT sin tocar ninguna
línea de código adicional — la vía de menor coste para explorar esta
hipótesis, señalada como tal en `docs/plans/fase-7.md` §"Fuera de alcance".

**Corolario incómodo, que hay que decir sin suavizarlo.** Con los valores
publicados para juegos de tablero (`c_visit = 50`, `c_scale = 1.0`) aplicados
sobre una `q` **ya normalizada** a `[0, 1]` — que es justamente lo que hace
la implementación de referencia de DeepMind —, el objetivo de Gumbel
AlphaZero **también** resulta casi *greedy*, por el mismo argumento de orden
de magnitud de arriba. La desviación real de este proyecto frente al
artículo es más estrecha de lo que el addendum anterior daba a entender: no
es que este proyecto normalice mal o de más, es que al no normalizar,
`c_scale = 1.0` deja de estar en las unidades que los valores publicados dan
por supuestas (`q` en `[-1, 1]` en vez de en `[0, 1]`), y la dureza del
objetivo quedó atada a la escala de `q` sin que nadie lo revisara — que es
exactamente lo que cambió, sin que nadie lo revisara tampoco, cuando
`--w-result` pasó de `0.0` a `1.0` en la Ronda 3 de `experiments/az-training.md`
(ADR 0016 addendum "Pasos 6 y 7"): `|q|` pasó de vivir en `[0,05, 0,2]`
(margen normalizado) a acercarse a `±1` (resultado de la partida), y el
producto `(c_visit + max_n) · Δq` cruzó el umbral de subdesbordamiento de
`f32` como consecuencia colateral de una decisión sobre otra cabeza de la
red por completo.

**Efecto contraintuitivo, también registrado y con test.** Normalizar
**endurece**, no ablanda, las posiciones tranquilas — aquellas donde `den`
(el rango real de `q` entre las candidatas) es pequeño. Con `den` pequeño,
`inv_den = 1/den` es grande, así que el `c_scale` efectivo (`c_scale/den`)
se dispara precisamente donde las diferencias de `q` son más finas y
merecerían más matiz, no menos. El test
`normalisation_raises_the_max_probability_when_the_range_is_small` lo
codifica con `den = 0.1 < 1`: normalizar sube la probabilidad máxima del
objetivo en vez de bajarla. Es el motivo por el que el defecto de
`normalise_q` queda en `false` incluso conociendo la equivalencia: no es una
mejora garantizada, es un cambio de comportamiento con un efecto que varía
de signo según la posición.

**Qué se implementó y por qué el defecto sigue en `false`.** `normalise_q`
entra como campo booleano de `GumbelOptions` (Fase 7, commit `d326257`),
opt-in en los dos puntos donde `search_gumbel` llama a `sigma` — el cálculo
del *ranking* de cada fase de *sequential halving*
(`MctsSearcher::run_gumbel_round`) y el `policy_target`/`policy_logits` que
se guardan en el dataset (`gumbel_policy_snapshot`) — obligados a compartir
la misma `QScale` por llamada a `search_gumbel`, para que el objetivo
guardado y la jugada realmente elegida por la búsqueda vengan siempre de la
misma fórmula (la misma asimetría deliberada que D7 ya fija para `max_n`:
todas las jugadas de la raíz en un sitio, solo las candidatas vivas en el
otro — documentada para que nadie la "corrija" pensando que es un
descuido). El defecto es `false` por la misma regla que rige todo el
proyecto: un cambio de fuerza de juego se mueve solo detrás de un SPRT
(`CLAUDE.md` "Reglas de trabajo"), y activarlo sin medir habría hecho
irreproducibles, con el mismo comando y sin ningún aviso, todas las cifras
de `experiments/ELO.md` anteriores a esta fase. El test
`normalise_q_false_reproduces_the_pre_fase_7_target` ancla esta garantía:
compara bit a bit el resultado con `normalise_q = false` frente al
comportamiento previo a la Fase 7. Sigue pendiente, como estaba antes de
este addendum, medir `normalise_q = true` (y el barrido de `c_scale` que es
la alternativa de coste más bajo) por SPRT contra la campeona vigente —
`docs/plans/fase-7.md` §"Fuera de alcance" registra por qué no entra en el
Bloque A de esta fase.

## Addendum 2026-09-18 — Bloque C (sub-paso C3): el `.tkds` sube a la versión 2, ocho campos por registro

Cuelga de D5 y de los dos addenda "Paso 5" de 2026-09-17, que fijaban el
registro en 990 bytes y cinco campos (`input`, `policy`, `result`, `margin`,
`ply`). La Fase 7, Bloque C, ha añadido diversidad al autojuego
(`--opening-plies`, `--temperature`, `--temperature-plies`) y tres campos al
registro; la documentación publicada hasta ahora (este ADR y
`docs/architecture.md`) seguía describiendo la v1 y contradecía al código.
Este addendum no reabre D5: registra lo que hay, con fuente en
`bins/tk-selfplay/src/dataset.rs` y `python/az/dataset.py` (los dos lados
duplican el contrato a mano, sin crate compartido, mismo criterio que
`tk_nnue::dataset`).

**1. Layout real de la versión 2, campo a campo.** La cabecera no cambia de
forma, solo de valor: sigue siendo 29 bytes little-endian (magia `TKSP` (4) +
`version: u32` (4, ahora `2`) + `ruleset: u8` (1) + `input_len: u32` (4) +
`policy_len: u32` (4) + `record_count: u64` (8) + `checksum: u32` (4)). El
registro crece de 990 a **997 bytes**: los cinco campos de la v1, en el mismo
orden y con el mismo tamaño (`input: [f32; 237]`, `policy: [f32; 9]`,
`result: i16`, `margin: i16`, `ply: u16`), seguidos de tres campos nuevos, en
este orden exacto:

- `game_id: u32` little-endian.
- `root_value: i16` little-endian (cuantizado; ver punto 2).
- `flags: u8`.

`RECORD_LEN` en Rust es literalmente esa suma:
`INPUT_LEN * 4 + MAX_PITS_PER_SIDE * 4 + 2 + 2 + 2 + 4 + 2 + 1` = 997
(`bins/tk-selfplay/src/dataset.rs:65`). `FORMAT_VERSION = 2`
(`dataset.rs:48`).

**2. Para qué existe cada campo nuevo.**

- `game_id`: el índice de la partida (dentro de la corrida de
  `tk-selfplay` que escribió el fichero) de la que sale ese registro. Existe
  para poder partir entrenamiento/validación por **partida completa**, no por
  posición suelta: las posiciones de una misma partida están fuertemente
  correlacionadas (comparten casi todo el tablero y, sobre todo, el mismo
  resultado/margen final), y repartirlas entre los dos lados es fuga de
  información que hace que la pérdida de validación parezca mejor de lo que
  es. El diagnóstico que abre la Fase 7 apunta a que el hueco train/val del
  2-6 % medido en la campaña anterior está subestimado precisamente por esto.
  En Python, `train_val_split`/`train_val_split_many`
  (`python/az/dataset.py`) usan `game_id` para cortar por el límite de
  partida más cercano al `val_fraction` pedido cuando el fichero es v2
  (`has_game_id = True`); con un fichero v1 caen al corte contiguo aproximado
  de siempre.
- `root_value`: guarda `GumbelReport::best_value` — el valor de la
  **búsqueda** para la jugada superviviente (`completedQ(best_move)` en la
  última ronda completada), no `GumbelReport::root_value` (que es un campo
  distinto y real del mismo informe: la opinión cruda del evaluador en la
  raíz, copiada una vez antes de la primera simulación y nunca actualizada;
  ver el doc comment de ambos campos en `crates/tk-search/src/mcts.rs`).
  **El nombre del campo del dataset desorienta** — se llama `root_value` pero
  guarda `best_value` — y el propio doc comment de
  `bins/tk-selfplay/src/dataset.rs::Record::root_value` lo dice explícitamente
  ("despite the name, this is `GumbelReport::best_value`, not
  `GumbelReport::root_value`"): ese comentario es la fuente de verdad, no el
  nombre del campo. Se escribe desde `selfplay.rs::play_game`
  (`root_value: report.best_value`, `selfplay.rs:519`). Cuantizado en disco
  como `i16` a escala `ROOT_VALUE_SCALE = 10_000.0`
  (`(v.clamp(-1.0, 1.0) * ROOT_VALUE_SCALE).round() as i16` al escribir,
  `i16 as f32 / ROOT_VALUE_SCALE` al leer), con error de ida y vuelta
  `<= 1e-4`. Existe para una futura mezcla resultado/búsqueda del objetivo de
  valor, que D2 y su addendum "Pasos 6 y 7" dejan pendiente; nada lo lee
  todavía.
- `flags`: mapa de bits por posición, hoy siempre `0`. El bit 0
  (`FLAG_PCR_LOW_PLAYOUTS`, `dataset.rs:228`) está **reservado** para
  *playout cap randomization* (una fracción de jugadas buscadas con un
  presupuesto de simulaciones mucho menor que el resto, para abaratar el
  autojuego sin perder la búsqueda a plena fuerza que una red necesita para
  aprender de vez en cuando) — fuera de alcance de la Fase 7 a propósito
  (`docs/plans/fase-7.md`, tabla "Lo que queda fuera de alcance"). Se reserva
  ahora para que adoptarla más adelante no cueste otra subida de versión de
  formato.

**3. Política de versiones, asimétrica a propósito.** El escritor y el
lector de Rust solo entienden la versión 2: `FORMAT_VERSION = 2` es el único
valor que `parse_header` acepta
(`DatasetError::UnsupportedVersion` para cualquier otro), y
`bins/tk-selfplay` en producción **solo escribe** — su lector
(`read_dataset`) es `#[cfg(test)]`, no alcanzable desde `main`. El lector de
Python (`python/az/dataset.py::read_tksp`/`read_tksp_header`) entiende la 1 y
la 2 (`SUPPORTED_VERSIONS = (1, 2)`), porque es el único lado que de verdad
tiene que poder leer ficheros viejos: los datasets generados antes de este
Bloque C no van a regenerarse solo por el cambio de formato. Hay dos ficheros
de contrato en `python/az/tests/fixtures/`: `selfplay-fixture.tkds` (v1) y
`selfplay-fixture-v2.tkds` (v2), generados con el mismo comando, la misma
semilla y los mismos parámetros. El de la versión 1 está **congelado a
propósito** — no se regenera — porque es la única prueba real (no sintética,
a diferencia de `test_dataset.py`, que fabrica sus propios ficheros v1 con un
empaquetador de prueba) de que la compatibilidad hacia atrás del lector
Python sigue funcionando contra un artefacto que ya no se puede volver a
producir con el binario actual.

**4. Los valores por defecto no cambiaron ni un bit.** Es lo más importante
para quien toque esto después. El test
`test_v2_conserva_bit_a_bit_los_campos_que_ya_existian_en_v1`
(`python/az/tests/test_selfplay_fixture.py`) lee los dos fixtures anteriores
y compara, registro a registro, los cinco campos que ya existían en la
versión 1 (`inputs`, `policy`, `result`, `margin`, `ply`) con
`np.array_equal` — exactos, no con tolerancia. No es un test unitario contra
sí mismo: `selfplay-fixture.tkds` y `selfplay-fixture-v2.tkds` son dos
artefactos reales, producidos por dos versiones distintas del binario
`tk-selfplay`, con las opciones nuevas en su valor por defecto. Que el test
esté en verde es la prueba de que subir de formato y añadir diversidad al
autojuego son dos cambios independientes: el segundo no se coló de matute
dentro del primero.

**5. Opciones nuevas de `bins/tk-selfplay` y sus tres flujos de RNG por
partida.**

- `--opening-plies` (`u16`, defecto `0`): número de semijugadas que se
  juegan al principio de cada partida uniformemente al azar entre las
  jugadas legales, sin búsqueda, y sin registrarse en el dataset.
- `--temperature` (`f32`, defecto `0.0`): temperatura del muestreo por
  softmax que decide qué jugada se **juega** después de la apertura; `0.0`
  significa argmax (`report.best_move`), igual que antes de que existiera
  esta opción.
- `--temperature-plies` (`u16`, defecto `0`): techo de ply (contando la
  apertura aleatoria) por debajo del cual se aplica `--temperature`; `0`
  significa que el muestreo por temperatura no se aplica nunca,
  independientemente de `--temperature`.

`play_game` (`bins/tk-selfplay/src/selfplay.rs`) deriva **tres** flujos de
`tk_agents::Rng` independientes desde la semilla de la partida, no tres
extracciones de un único generador:

```
rng             = Rng::new(seed)                    // búsqueda (sin cambios)
opening_rng     = Rng::new(mix(seed))                // apertura aleatoria
temperature_rng = Rng::new(mix(mix(seed)))           // muestreo por temperatura
```

El motivo de separarlos es que, con los valores por defecto
(`opening_plies = 0`, `temperature = 0.0`), los dos flujos nuevos **no se
consumen nunca** (el bucle de apertura no itera, la rama de temperatura no se
toma) y la secuencia de llamadas al flujo de búsqueda queda idéntica a la de
antes de este cambio — que es exactamente lo que el punto 4 verifica con los
dos fixtures. Si los tres flujos compartieran un único `Rng`, activar
`--opening-plies`/`--temperature` desplazaría qué números ve la búsqueda
incluso en las partidas donde esas opciones no cambian ninguna jugada, y el
test de conservación bit a bit no podría existir. La derivación usa
`mix`/`mix∘mix` (`tk_agents::rng::mix`, SplitMix64), no XOR con una etiqueta
de flujo, por el mismo motivo por el que la semilla por partida ya no es
`mix(cfg.seed ^ i)`: el bug de independencia de semillas de la Fase 5
(`mix(cfg.seed ^ i)` solo permutaba el mismo conjunto de partidas entre
índices, XOR es una biyección — `experiments/az-training.md` §"Hallazgo —
`--seed` de `tk-selfplay`...", ya citado en el addendum "Paso 5"). Aplicar
XOR contra una etiqueta de flujo para separar `rng`/`opening_rng`/
`temperature_rng` sería el mismo error con otro nombre: permutaría qué flujo
ve qué estado sin darles trayectorias de verdad independientes.

**6. El muestreo por temperatura parte de `GumbelReport::policy_logits`, no
de `policy_target`.** `sample_by_temperature`
(`bins/tk-selfplay/src/selfplay.rs`) hace `softmax(logit / temperature)`
sobre `report.policy_logits`. El motivo está en el propio doc comment de
`GumbelReport::policy_logits` (`crates/tk-search/src/mcts.rs`):
`policy_target` puede saturar a un *one-hot* exacto en `f32` con los
parámetros de Gumbel por defecto de este proyecto, y una vez una entrada ha
redondeado a `0.0` ninguna temperatura le devuelve masa
(`target.powf(1.0 / tau)` de un `0.0` sigue siendo `0.0`).
`policy_target`/`policy_logits` son coherentes entre sí (mismo orden, uno es
el softmax pre-normalización del otro), pero solo `policy_logits` conserva
información suficiente para rehacer el softmax a otra temperatura. La
jugada que se **registra** como objetivo de entrenamiento
(`Record::policy`, vía `policy_from_target(&report.policy_target)`) no
cambia con la temperatura; solo cambia qué jugada se **juega**.

Matiz medido en esta fase, que corrige el alcance del diagnóstico de apertura
con el que arrancó la Fase 7: sobre un dataset real de 2.165.446 posiciones
generado con la red campeona, el objetivo *one-hot* exacto aparece en el
**2,38 %** de las posiciones, y en **ninguna** posición de apertura o medio
juego. La saturación es real, pero es un fenómeno de final de partida, no la
degeneración general del objetivo de política que el diagnóstico de apertura
daba por hecho.

## Addendum 2026-09-18 — Cierre de la Fase 7: `normalise_q` medido, `c_scale` falsado en las dos direcciones, y `search_gumbel_watched`

Cierra las dos preguntas que el addendum anterior dejó explícitamente
pendientes ("sigue pendiente ... medir `normalise_q = true` ... por SPRT") y
añade un gancho de código que no existía cuando se escribió: la búsqueda
observable y cancelable que usa la interfaz. Cifras y comandos completos en
`experiments/ELO.md` §§"Fase 7 — Bloque B" y "Bloque D"; veredicto del plan
en `docs/plans/fase-7.md` §Cierre.

**1. `normalise_q`: pasa el cribado, no pasa la decisión.** Bajo el
protocolo P7-SPRT de dos etapas (ADR 0019 D1): etapa 1 (`nodes=1000`, SPRT
`[0, 20]`) da **H1, +18,0 Elo [+3,6, +32,4]**, 464 de 600 pares
(`experiments/ELO.md` §"Fase 7 — Bloque B", B2); etapa 2 (`movetime=100`, N
fijo, 600 pares, sin `--sprt`) da **−2,32 Elo, IC 95 % [−13,76, +9,12]**
(`experiments/ELO.md` §"Fase 7 — Bloque E", E3), con el cero dentro del
intervalo. `normalise_q` **se queda en `false`**, la misma decisión que ya
regía por defecto — pero ahora es una decisión medida, no una espera. Matiz
que hay que dejar sin resolver de más: las dos etapas difieren en **dos**
cosas a la vez, el método de parada (SPRT frente a N fijo) y el control de
tiempo (`nodes=1000` frente a `movetime=100`), así que el sesgo de parada
opcional del SPRT de cribado (D3 de ADR 0019) es la explicación más
probable del vuelco — `normalise_q` es una reescala aritmética sobre valores
ya calculados, no debería costar tiempo medible por nodo — pero no está
probada con lo medido aquí; separar las dos causas exigiría otra corrida que
esta fase no lanzó (por ejemplo, repetir B2 a `movetime=100`, o E3 a
`nodes=1000`).

**2. `c_scale`, la única de las cuatro constantes de D7 con una hipótesis
dirigida (el addendum anterior, §"El corolario incómodo"), queda falsada en
las dos direcciones.** `c_scale = 0,5` da H0 (−4,1 Elo [−23,1, +14,9], 254
de 600 pares) y `c_scale = 2,0` da también H0 (−14,7 Elo [−39,7, +10,2], 166
de 600 pares) — ni reducir a la mitad ni doblar el valor por defecto (`1.0`)
cambia la fuerza de forma que el cribado detecte
(`experiments/ELO.md` §"Fase 7 — Bloque B", B1a/B1b). La explicación no es
que el instrumento carezca de potencia (el mismo cribado sí detecta el
control sintético de simulaciones del Bloque A, +37,5 Elo, y la propia
`normalise_q` de arriba, +18,0 Elo): es que la premisa que motivó medir
`c_scale` —que el objetivo de política satura a un *one-hot* general— es
más estrecha de lo que este ADR daba a entender. El diagnóstico offline del
Bloque B (`python/az/diagnose.py` sobre 2.165.446 posiciones reales) mide
**2,38 %** de *one-hot* exacto en todo el dataset y **0,00 %** en apertura y
medio juego (`experiments/ELO.md` §"Fase 7 — Bloque B", B0): si no hay una
masa ya concentrada en un único punto en la inmensa mayoría de posiciones,
no hay nada que el escalado de `c_scale` tenga que repartir o comprimir, y
el resultado deja de ser sorprendente. Los otros tres candidatos de D7
(`c_visit`, `c_puct`, `m`) siguen sin una hipótesis dirigida ni medirse.

**3. `MctsSearcher::search_gumbel_watched` (Fase 7, `crates/tk-search/src/mcts.rs`).**
Mismo cálculo que `search_gumbel`, con dos añadidos aditivos: una bandera
`&AtomicBool` de cancelación, comprobada a la misma cadencia que
`Budget::time` (cada `CHECK_EVERY` simulaciones, más una vez entre rondas
*anytime*), y un `on_progress: &mut dyn FnMut(&GumbelProgress)` invocado una
vez por ronda completada. **La cancelación no es una heurística**: no
cambia qué jugada se elige si la búsqueda se deja terminar — corta la ronda
en curso exactamente igual que ya hace un vencimiento de `Budget::time`
(candidata a mano en ese punto, o la última ronda *completa* si la hubo),
solo permite a quien llama dejar de esperar antes. El callback es
puramente observacional (sin acceso `&mut self`, los valores que recibe ya
estaban calculados para la propia contabilidad de la búsqueda, no se
derivan aparte): llamar a esta función en vez de a `search_gumbel` cambia
qué se reporta y cuándo se puede parar, nunca qué se busca ni qué se
devuelve si se deja terminar. Único llamador:
`tk_agents::az::AzAgent::choose_with_insight`, que a su vez alimenta el
campo `policy` del protocolo TKP (ADR 0013, addendum de cierre de la
Fase 7) — el dato que convierte el tablero de `bins/tk-play` en una
herramienta de experimentación, no solo de juego. `search_gumbel` (la
versión sin *watched*) sigue siendo la que usan `bins/tk-selfplay` y la
arena, sin el coste extra de comprobar `cancel`.
