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
