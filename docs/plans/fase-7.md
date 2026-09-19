# Plan de la Fase 7 — Medir bien, y entonces mejorar la red

Referencia: `PROJECT_BRIEF.md` §5 no define ninguna fase posterior a la 6
(`docs/plans/fase-6.md` §Cierre). Como ya hizo la Fase 6 al llegar al final
del brief, esta fase fija sus propios criterios.

## Contexto

La red campeona `az-gen7` gana a `ab-nnue` por 73-142 Elo a igualdad de
tiempo real (`experiments/az-training.md` Ronda 15). Es un margen real pero
modesto, producido por una campaña de unas pocas horas de GPU de portátil
sobre una red de 129.547 parámetros: no hay ningún indicio de estar cerca de
un techo.

El diagnóstico que abre esta fase encontró cuatro cosas, todas medidas antes
de escribir este plan:

1. La red está **infra-entrenada**: 12 de 12 generaciones agotaron sus 16
   épocas sin que saltara la parada temprana, en 6 de 12 el mínimo de
   validación cae en la última época, y el hueco train/val es del 2-6 %.
2. El objetivo de política **satura a un one-hot exacto** en `f32`
   (`docs/adr/0016-mcts-gumbel-alphazero.md`, addendum 2026-09-18 §1).
3. El autojuego **no tiene diversidad**: todas las partidas empiezan desde la
   misma posición inicial, siempre con argmax (sin temperatura, sin apertura
   aleatoria).
4. Lo que condiciona todo lo demás: **todas las decisiones de la campaña
   anterior se tomaron con partidos de 24-60 pares**, cuyo suelo de ruido,
   medido por su propio control nulo (Fase 5, ronda 8, dos redes byte a byte
   idénticas), es de **~±91 Elo**.

## Objetivo

Doble, y en este orden estricto: **construir un instrumento de medida que
distinga 20 Elo, y solo entonces usarlo** para probar mejoras sobre los
puntos 1-3 del diagnóstico. El entregable de la fase no es necesariamente una
red mejor — es un protocolo de medición validado, más el veredicto honesto de
lo que quepa medir con el presupuesto disponible.

**Presupuesto: 6-8 h de máquina.** El formato `.tkds` de autojuego (ADR 0016
D5) queda autorizado a subir a versión 2 dentro de esta fase.

## El protocolo P7-SPRT

Dos etapas, al estilo del procedimiento obligatorio STC→LTC de Fishtest
(ADR 0019 D1), con la segunda de N fijo para que el número que se publica sea
honesto (ADR 0019 D3):

| | Etapa 1 — cribado | Etapa 2 — decisión |
| --- | --- | --- |
| Control | `--tc nodes=1000` (determinista, inmune a la carga de la máquina) | `--tc movetime=100` |
| Método | **SPRT**, `--elo0 0 --elo1 20`, `--alpha 0.05 --beta 0.05` | **N fijo, sin `--sprt`** |
| `--pairs` | 600 (tope) | 600 |
| `--sprt-min-pairs` | 100 | n/a |
| Criterio | veredicto `H1` | `elo_ci95[0] > 0` |
| Coste medido (Bloque A) | 1,3-8 min por corrida | ~25 min por corrida a 400 pares |
| ¿Entra en `experiments/ELO.md`? | No, es *bookkeeping* interno | Sí |

`elo0 = 0`, `elo1 = 20` en la etapa 1 (justificación con la varianza medida
en ADR 0019 D2): el defecto habitual del proyecto (`elo1 = 5`) necesitaría
~7.280 pares solo para aceptar el nulo, más de 4 h; `[0, 20]` decide en
66-456 pares en todo el rango de interés medido en el Bloque A, y es lo que
OpenBench recomienda para motores de fuerza baja/media. Su zona muerta en
+10 Elo real es deliberada: el cribado debe descartar mejoras demasiado
pequeñas para ser rentables con este presupuesto, no solo mejoras nulas.

### Reglas que no se negocian

- **Una semilla nunca se reutiliza entre etapas de la misma candidata.** Es
  lo que hace legítimo multiplicar los niveles de significación de las dos
  etapas (`0,05 × 0,025 = 0,00125` por candidata que llega a publicarse).
- **Prohibido relanzar el mismo partido con más `--pairs` para ver si ahora
  decide.** Con `pair_seed = mix(cfg.seed ^ index)` (`crates/tk-arena`), subir
  `--pairs` con la misma semilla **reproduce exactamente los pares
  anteriores** y solo añade pares nuevos al final: es un test secuencial sin
  control de alfa, no una repetición independiente. Si hacen falta más
  datos, se corre una semilla nueva y se agregan los pentanomiales de las
  dos corridas (como hace A1 de este mismo bloque).
- **Toda medición a `movetime=` se hace con la máquina dedicada.** Si dos
  corridas que deberían ser comparables difieren más de un 15 % en
  `games_per_s`, no son comparables entre sí y no se combinan ni se
  contrastan como si lo fueran.
- **Se mide siempre en proceso, con `az:net=…`, nunca vía
  `tkp:cmd=tk-engine`**, mientras la anomalía de +62,0 Elo del motor TKP
  frente al agente en proceso (`docs/plans/fase-6.md` §Cierre, hallazgo 3,
  con la misma red y el mismo control) siga sin explicación de código
  confirmada. Esa anomalía es una amenaza viva para cualquier medición hecha
  a través del protocolo.

## Los ocho criterios de aceptación (C1-C8)

- **C1** — El nulo A/A agregado (1600 pares, cuatro corridas de 400) da
  `|Elo| ≤ 10` con el intervalo de confianza conteniendo el cero y semiancho
  ≤ 12.
- **C2** — El mismo nulo, pasado por la regla de decisión de la etapa 1,
  devuelve veredicto `H0`.
- **C3** — Un control de potencia sintético con diferencia real conocida
  decide `H1` en menos de 400 pares.
- **C4** — `--opening-plies` se elige con la tabla medida
  `(P, var, casilla central, N esperado)`, no se deja en el valor por
  defecto del proyecto sin comprobar.
- **C5** — La campeona resultante de la fase gana a `az-gen7` en la medición
  E1 (etapa 2, N fijo) con `elo_ci95[0] > 0`.
- **C6 — Falsabilidad, declarada por adelantado.** Si ninguna candidata
  supera las dos puertas del bucle del Bloque D, la fase se cierra igual con
  la campeona sin cambiar, y el resultado negativo se publica con su
  intervalo de confianza. El entregable de la fase es el protocolo validado
  (C1-C4), no una red nueva a toda costa.
- **C7** — El script de campaña (`az-campaign.sh`) lee Elo/IC/pentanomial/
  veredicto directamente del JSON de cada corrida, no de una traza de texto
  parseada con `sed`; ninguna celda del CSV de campaña sale vacía en una
  corrida de prueba de dos generaciones.
- **C8 — Regla de publicación.** Ninguna cifra de Elo que entre en
  `experiments/ELO.md` desde ahora procede de una corrida con `--sprt`
  activo (ver ADR 0019 D3).

## Bloque A — Validar el instrumento antes de usarlo (cerrado, 2026-09-18)

Ninguna candidata se mide hasta que el instrumento esté validado. Es la
inversión que la campaña anterior no hizo (0 % del presupuesto en validar el
instrumento, resultado: una columna de doce Elos con semianchos de hasta
±61 de los que se eligió el máximo — `experiments/az-training.md`, tabla "La
campaña de un vistazo"). Aquí se gasta el 22 % del presupuesto de la fase en
eso.

Cifras exactas, comandos de reproducción y el detalle completo de cada paso
(A0-A5) en `experiments/ELO.md` §"Fase 7 — Bloque A: validación del
instrumento". Resumen:

- **A0 — calibración de coste**: 66,8 pares/min a `nodes=1000`, por debajo
  de los 75-85 extrapolados pero muy por encima del umbral de aborto (50).
- **A1 — control nulo A/A**, agregado de 1600 pares: **Elo −0,11, IC 95 %
  [−8,19, +7,98]**. El suelo de ruido del proyecto pasa de ±91 Elo (Fase 5,
  24 pares) a ±8,09 Elo — factor 11. Anomalía sin explicar: la dispersión
  entre las cuatro corridas es ~4,6× más pequeña de lo que predice su propio
  IC individual (deuda abierta, no invalida el criterio).
- **A2 — el nulo bajo la regla de decisión de etapa 1**: veredicto `H0` en
  330 de 600 pares posibles.
- **A3 — control de potencia sintético** (`simulations=64` contra
  `simulations=56`, misma red): veredicto `H1` en 223 de 600 pares, **+37,5
  Elo [+10,8, +64,7]** — por debajo de los ~+70 Elo que una extrapolación
  ingenua predecía, corrección honesta documentada en `ELO.md`.
- **A4 — suelo de ruido en condiciones de etapa 2** (`movetime=100`): Elo
  −2,17 [−17,6, +13,3], varianza por par 0,05140 (la predicción del plan
  era 0,051, clavada). Semianchos derivados: ±15,45 (400 pares), ±12,61
  (600), ±10,92 (800).
- **A5 — barrido de `--opening-plies`** ∈ {4, 6, 8}: el defecto del proyecto
  (`P = 4`) resulta ser el **peor** de los tres por pares esperados hasta
  decisión (116 frente a 98 y 103). Decisión: `--opening-plies 8`, por la
  regla de desempate declarada antes de medir (empate dentro del ruido → gana
  el `P` mayor), aunque `P = 6` tenga la mejor estimación puntual —
  indistinguible de `P = 8` con el tamaño de muestra de esta celda.

**Veredicto: criterios C1-C4 cumplidos.** Ninguna candidata de la fase se ha
medido todavía con el instrumento, que era el orden que este plan exige.

Trabajo de código que se adelantó junto al Bloque A (no forma parte de él,
pero se hizo en el mismo commit por conveniencia — ver
`crates/tk-search/src/mcts.rs`, commit `d326257`): la opción
`GumbelOptions::normalise_q` (Bloque C, sub-paso C4 más abajo) y la
exposición de `GumbelReport::policy_logits` (Bloque C, sub-paso C1). Los dos
son *opt-in*, con el comportamiento por defecto bit a bit idéntico al previo
a esta fase — no afectan a ninguna cifra del Bloque A.

## Reparto de presupuesto y lo que queda pendiente

| Bloque | Presupuesto | Estado |
| --- | --- | --- |
| Compilación + A0 (con punto de decisión) | 15 min | Hecho |
| **A — Instrumento (A1-A5)** | 62 min | **Hecho, cerrado 2026-09-18** |
| Punto de control C1-C4 | 8 min | Hecho |
| B — Épocas, `weight_decay`, `c_scale` (sin tocar código) | 80 min | Pendiente |
| C — Cambios de código (v2 del `.tkds`, temperatura + apertura aleatoria en autojuego, *scheduler*) | tiempo de desarrollo | C1 y C4 hechos (ver arriba); **C2, C3, C5 pendientes** |
| D — Bucle con puerta estilo KataGo, 6-9 vueltas | 90-135 min | Pendiente |
| E — Las dos mediciones que se publican (E1 criterio de la fase, E2 coronación) | 45 min | Pendiente |
| Reserva | 40 min | — |
| Cierre documental | 40 min | En curso (este lote de documentación) |

Lo que queda por hacer, en orden:

- **Bloque B**: diagnóstico offline barato antes de gastar GPU (entropía del
  objetivo de política, soporte, `KL(objetivo‖prior)` a distintos
  `--c-scale`, para no medir una celda que ya se sabe degenerada);
  reentrenar con más épocas y contrastar por SPRT contra `az-gen15`;
  exponer `weight_decay` como bandera explícita (hoy usa el 1e-2 por defecto
  de `AdamW` sin que ningún flag lo documente); repetir el experimento de
  `--c-scale` (ya disponible como bandera, ver ADR 0019 D-normalización)
  desde `az-gen15.onnx` con ventana de repetición 1.
- **Bloque C, sub-pasos pendientes**: C2 (temperatura + apertura aleatoria
  real en `bins/tk-selfplay`, con tres flujos de RNG por partida derivados
  con `mix`/`mix∘mix` para no reintroducir el bug de independencia de
  semillas que la Fase 5 ya pagó); C3 (`.tkds` versión 2: `game_id` para
  partición train/val por partida completa, `root_value` para una futura
  mezcla resultado/búsqueda del objetivo de valor, `flags` con el bit 0
  reservado para *playout cap randomization*); C5 (*scheduler* de tasa de
  aprendizaje y que `az-campaign.sh` lea del JSON en vez de parsear texto,
  criterio C7).
- **Bloque D**: bucle generacional con puerta (SPRT de cribado en cada
  vuelta, la campeona solo cambia si la retadora gana; autojuego siempre
  con la mejor red aceptada, no con la última entrenada) — corrige la causa
  más probable de la oscilación +190,8 → +46,6 de `az-gen13`
  (`experiments/az-training.md` Ronda 12) documentada en ADR 0019 D7.
- **Bloque E**: E1 (criterio C5, campeona final contra `az-gen7`, etapa 2 de
  N fijo) y E2 (coronación contra `ab-nnue`, la cifra que entra en
  `experiments/ELO.md`, no E1 — E1 está condicionado a haber pasado la
  puerta y por tanto ligeramente inflado).

## Lo que queda fuera de alcance, y por qué

| Fuera | Motivo |
| --- | --- |
| **PCR (*playout cap randomization*)** | 1,37× medido en KataGo, técnica portable tal cual, pero es una ganancia de **eficiencia a lo largo de muchas generaciones**: con las 6-9 vueltas que caben en el presupuesto de esta fase es inmedible. El bit 0 de `flags` en el `.tkds` v2 (Bloque C, C3) queda reservado a propósito para que adoptarla más adelante no cueste otro bump de formato. |
| **Forced playouts + policy target pruning** | Fuera **por inaplicabilidad**, no por presupuesto: las dos técnicas corrigen visitas infladas por ruido de Dirichlet en la raíz, y Gumbel top-*k* + *sequential halving* no usa ruido de Dirichlet por diseño (ADR 0016 D7) — no hay nada que podar. |
| **Inferencia por lotes contra GPU en el autojuego** | Acotada en 50-80 Elo, real pero ya no crítica (ADR 0016 addendum "Pasos 6 y 7"); es un rediseño de `tk-net`/`MctsSearcher` que no se puede medir sin implementarlo entero, incompatible con el presupuesto de esta fase. |
| **Ventana de repetición > 2 generaciones** | +55,5 Elo medidos para la ventana de 2 (`experiments/az-training.md` Ronda 11), pero el límite es la RAM de la máquina (~4,5 GB de arrays decodificados), no el criterio. Alargarla exige un cargador por lotes desde disco. |
| **Red mayor / `LayerNorm`** | 128 frente a 256 se midió dos veces en la campaña anterior y las dos veces el intervalo cruzó el cero. Con presupuesto pequeño, la literatura (Jones 2021) recomienda invertir en datos y búsqueda antes que en parámetros. `LayerNorm` además toca el grafo ONNX exportado y no existe todavía una red de seguridad numérica PyTorch↔Rust para `tk-net` (ADR 0016 addendum 2026-09-18 §2). |
| **`c_visit`, `c_puct`, `m`** | `m` es **inerte** en la práctica: `min(16, jugadas_legales)` con ~9 jugadas legales típicas nunca poda nada. `c_visit` es casi redundante con `c_scale` cuando `max_n ≈ 17` (`sigma(q) = (c_visit + max_n) · c_scale · q`: subir o bajar cualquiera de los dos factores del producto tiene el mismo efecto en ese rango). `c_puct` no tiene ninguna hipótesis dirigida detrás, a diferencia de `c_scale` (ver ADR 0019 y el addendum de ADR 0016). |
| **Objetivo de valor mezclado resultado/búsqueda** | La palanca más prometedora que queda sin tocar, pero exige el campo `root_value` del `.tkds` v2 (Bloque C, C3, todavía pendiente) para no perder otro bump de formato más adelante. |

## Punto de honestidad sobre el orden de los criterios

Los ocho criterios C1-C8 de más arriba, y las reglas de desempate que
aparecen en el Bloque A (por ejemplo, la de A5: "empate dentro del ruido →
gana el `P` mayor"), se **declararon antes de medir** — pero en un fichero de
plan aprobado por Gonza que vive fuera de este repositorio
(`~/.claude/plans/`), no en el propio repositorio. Lo que aparece en
`docs/plans/fase-7.md` (este fichero) y en `experiments/ELO.md` es una
**transcripción hecha después de las mediciones**, aunque el contenido
transcrito sea idéntico al del fichero externo previo.

Esto importa decirlo con claridad porque quien lea este plan dentro de un
año, sin haber visto el fichero externo, **no puede distinguir por sí mismo**
"esto se decidió antes de ver los números" de "esto se escribió después para
que encajara con los números" — el repositorio, por sí solo, no prueba el
orden temporal real. En este caso concreto sí hubo declaración previa (y el
Bloque A la respeta al pie de la letra, incluida la decisión de A5 que *no*
favorece la estimación puntual más limpia), pero esa garantía descansa en la
palabra de quien lo escribió, no en un artefacto verificable del propio
repositorio.

**Propuesta para adelante:** que los criterios de aceptación y las reglas de
desempate de cualquier fase futura se commiteen al repositorio (aunque sea
en un plan todavía incompleto, antes del Bloque A correspondiente) en vez de
vivir solo en un fichero externo hasta el cierre. Un commit con marca de
tiempo en el propio historial de git sí es una prueba verificable del orden;
un fichero fuera del repositorio, no.

## Verificación

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
  --message-format=short -- -D warnings`, `cargo test --workspace --quiet`.
- Tests de `QScale`/`normalise_q` y de `policy_logits` en
  `crates/tk-search/src/mcts.rs` (ver ADR 0016 addendum 2026-09-18 y el
  commit `d326257`).
- Los tests de determinismo de `bins/tk-selfplay` (`--threads 1` idéntico a
  `--threads N` byte a byte) siguen verdes; cuando entre el Bloque C2
  (temperatura + apertura aleatoria) tendrán que duplicarse con esas dos
  piezas activas, no solo con el comportamiento por defecto.

## Cierre (2026-09-18)

Fase 7 cerrada. De los ocho criterios de aceptación (C1-C8), los ocho están
cumplidos y medidos, no supuestos — con cifras en `experiments/ELO.md` y en
`experiments/az-p7-campaign-kazakh.csv`.

| # | Criterio | Resultado |
| --- | --- | --- |
| C1 | Nulo A/A agregado, `\|Elo\| ≤ 10`, IC con el cero, semiancho ≤ 12 | **Cumplido.** −0,11 Elo, IC 95 % [−8,19, +7,98], semiancho 8,09 (Bloque A, A1). |
| C2 | El mismo nulo, bajo la regla de decisión de etapa 1, da `H0` | **Cumplido.** `H0` en 330 de 600 pares (Bloque A, A2). |
| C3 | Control de potencia sintético decide `H1` en menos de 400 pares | **Cumplido.** `H1` en 223 de 600 pares, +37,5 Elo [+10,8, +64,7] (Bloque A, A3). |
| C4 | `--opening-plies` elegido con la tabla medida, no con el defecto sin comprobar | **Cumplido.** `P = 8` adoptado; el defecto del proyecto (`P = 4`) resultó ser el peor de los tres barridos (Bloque A, A5). |
| C5 | La campeona de la fase gana a `az-gen7` en la etapa 2 con `elo_ci95[0] > 0` | **Cumplido.** E1: `az-p7-gen6` gana a `az-gen7` por **+162,28 Elo [+144,89, +180,47]**, 600 pares, `movetime=100`, N fijo (Bloque E). |
| C6 | Falsabilidad declarada por adelantado | **Cumplido, sin activarse en su forma literal.** La fase sí produjo una campeona nueva, así que la cláusula de resultado negativo del bucle no se disparó — pero el mecanismo de falsabilidad **funcionó de verdad en otro sitio**: `normalise_q` pasó el cribado de etapa 1 (Bloque B, B2, H1) y no pasó la decisión de etapa 2 (Bloque E, E3), y se queda desactivada por defecto. Y el propio bucle del Bloque D se detuvo por una regla de parada declarada antes de medir la generación 8, no por agotar las doce planificadas. |
| C7 | El script de campaña lee del JSON, ninguna celda vacía | **Cumplido.** `experiments/az-p7-campaign-kazakh.csv`, 8 generaciones, 17 columnas, ninguna celda vacía ni descolocada. Una pasada de humo de dos generaciones, antes de lanzar la campaña completa, cazó un fallo real: un Elo infinito (pentanomial con algún cubo a cero) dejaba `elo_ci95` a `null` en el JSON y tumbaba el parseo del script — encontrado y corregido **antes** de gastar las ~3 h 45 min que las ocho vueltas reales acabaron costando. |
| C8 | Ninguna cifra de `ELO.md` sale de una corrida con `--sprt` | **Cumplido.** Los Bloques A (salvo A3/A5, controles de calibración declarados como tales), B y D están marcados explícitamente como cribado no publicable; solo las tres cifras del Bloque E (E1, E2, E3), las tres a N fijo y sin `--sprt`, entran en la escalera de Elo del proyecto. |

**Cifra de coronación de la fase**: `az` con la campeona `az-p7-gen6` gana a
`ab-nnue:nnue=nnue-v3.safetensors` por **+131,61 Elo [+112,44, +151,58]**,
600 pares, `movetime=100`, N fijo, sin `--sprt` (Bloque E, E2) — la primera
medición de esta magnitud en el proyecto que cumple el criterio de
publicación C8 desde el primer partido, sin ninguna comparación heredada de
una corrida con `--sprt` (ADR 0019 D3).

### Lo que hay que saber para tocar este código después

1. **La diversidad del autojuego fue la palanca, no el tamaño de la red ni
   las épocas de entrenamiento.** El contraste entre B3b y la generación 1
   del Bloque D es el hallazgo central de la fase: `az-p7b-long` (48 épocas,
   recocido coseno, entrenada desde cero sobre una **sola** generación de
   datos **sin diversidad** — apertura fija, argmax) perdió contra
   `az-gen7` por **−66,8 Elo** (Bloque B, B3b). La generación 1 del bucle
   del Bloque D — **misma arquitectura, mismas 48 épocas con recocido
   coseno**, y de hecho **menos** datos (1.825.742 posiciones frente a
   2.165.446) — **ganó** a `az-gen7` por **+48,8 Elo**. Lo único que cambió
   entre los dos experimentos fue la diversidad del autojuego (apertura
   aleatoria real y temperatura, Bloque C) más la ventana de repetición de 2
   generaciones: un vuelco de **~115,6 Elo** (48,8 − (−66,8)) atribuible a
   esas dos palancas, no a las épocas, que ya estaban presentes en los dos
   experimentos por igual.
2. **El objetivo de política no satura como decía el diagnóstico de
   apertura de la fase.** El diagnóstico que abre este plan (punto 2 del
   contexto) afirmaba que "el objetivo de política satura a un *one-hot*
   exacto" sin más matiz. Medido sobre 2.165.446 posiciones reales del
   dataset del Bloque B: **2,38 %** de *one-hot* exacto en todo el dataset,
   **0,00 %** en apertura y medio juego — un fenómeno de final de partida,
   no la degeneración general que la fase daba por hecha al arrancar. La
   propia fase corrigió su propia premisa de partida con datos, antes de
   gastar presupuesto en una solución para un problema del tamaño
   equivocado. Esto explica por qué `c_scale` dio `H0` en las dos
   direcciones medidas (0,5 y 2,0, Bloque B, B1a/B1b): sin una masa ya
   concentrada en un único punto en la inmensa mayoría de posiciones, no
   hay nada que el escalado de `c_scale` tenga que repartir o comprimir.
3. **El infra-entrenamiento era real.** 48 épocas con recocido coseno ganan
   a las 16 de siempre sobre los mismos datos (Bloque B, B3a: `H1`,
   +29,0 Elo [+6,7, +51,5]), confirmando el punto 1 del diagnóstico de
   apertura. Pero **la mejor época sigue siendo la última incluso con 48**
   (`val_loss` mínimo en la época 48 de 48, ni con recocido coseno la red
   llega a sobreajustar sobre este dataset, Bloque B). El problema está
   aliviado, no resuelto: la campaña no sabe todavía cuántas épocas bastan,
   solo que 16 no bastaban.
4. **La meseta del bucle generacional.** Los pares hasta decidir crecen
   conforme la mejora por vuelta encoge (129, 100, 279, 476, 600, 370, 557,
   431 — Bloque D), la firma de acercarse al umbral de 20 Elo del cribado.
   La regla de parada de dos rechazos consecutivos (generaciones 7 y 8,
   ambas `H0`) se declaró **antes** de medir la generación 8, no después de
   verla, y cerró el bucle en la vuelta 8 de un máximo planificado de 12
   (ver ADR 0019, addendum de cierre de la Fase 7).
5. **Deuda viva.** La anomalía de dispersión del Bloque A (A1: las cuatro
   corridas del control nulo son ~4,6× más consistentes entre sí de lo que
   predice el ancho de sus propios intervalos individuales) sigue sin
   explicar. La anomalía de **+62,0 Elo** del motor TKP frente al agente en
   proceso, heredada de la Fase 6 (`docs/plans/fase-6.md` §Cierre, hallazgo
   3), **sigue abierta** — y esta fase añadió una razón nueva para no
   agravarla por accidente, no una explicación: `tk_agents::build_az` (ADR
   0016 addendum de cierre de la Fase 7) unifica la construcción del agente
   `az` entre la fábrica `build()` y `bins/tk-engine` precisamente para que
   una segunda ruta de construcción divergente no sea el sitio donde la
   anomalía crece sin que nadie lo note (verificado con un test de
   integración que juega **seis** jugadas con las dos rutas y compara
   informe a informe, `crates/tk-agents/src/spec.rs`). Las palancas de datos se están
   agotando (diversidad ya explotada, ventana de repetición ya en su límite
   de memoria, épocas ya subidas y con la última todavía ganando): lo
   siguiente que tendría sentido medir es una **red mayor** — descartada de
   esta fase por presupuesto y por falta de red de seguridad numérica
   PyTorch↔Rust (ADR 0016, addendum del 2026-09-18, §2), y con más justificación
   ahora que antes, precisamente porque las palancas más baratas ya se
   están agotando. Y queda la **mezcla resultado/búsqueda del objetivo de
   valor**, la palanca más prometedora sin tocar, con su campo `root_value`
   del `.tkds` v2 ya esperando en disco sin que nada lo lea todavía (ADR
   0016, addendum "Bloque C").
6. **Presupuesto real por bloque**, frente al presupuesto planificado más
   arriba:

   | Bloque | Presupuesto | Coste real |
   | --- | --- | --- |
   | Compilación + A0 | 15 min | incluido en la cifra de A de abajo |
   | A — Instrumento (A0-A5) | 62 min | **~67 min** (`experiments/ELO.md` §"Fase 7 — Bloque A", A0) |
   | Punto de control C1-C4 | 8 min | — |
   | B — Épocas, `weight_decay`, `c_scale` | 80 min | sin agregado propio en `ELO.md` (seis corridas de arena a `nodes=1000` más dos entrenamientos de red; ver comandos de reproducción de la sección) |
   | C — Cambios de código | tiempo de desarrollo | completado: C1-C5, más el trabajo no presupuestado de `bins/tk-play`/`tk-protocol` (búsqueda no bloqueante, `Info::policy`) que se hizo en el mismo tramo de la fase |
   | D — Bucle con puerta, 8 de 12 vueltas planificadas | 90-135 min (puerta) | puerta sola: **≈2757 s (~46 min)**, ocho puertas; autojuego + entrenamiento + puerta de las ocho vueltas completas: **≈13.513 s (~3 h 45 min)** (`experiments/az-p7-campaign-kazakh.csv`, columna `segundos`) |
   | E — Las tres mediciones publicables | 45 min | **≈4297,5 s (~71,6 min)**: 1554,7 s (E1) + 1342,5 s (E2) + 1400,3 s (E3) (`experiments/ELO.md` §"Fase 7 — Bloque E") |
   | Reserva | 40 min | — |
   | Cierre documental | 40 min | este lote |

   Solo con A + D + E ya medidos, el coste real (~67 min + ~225 min +
   ~71,6 min ≈ **6 h 04 min**) iguala el extremo inferior del presupuesto de
   6-8 h de máquina fijado en el contexto, sin contar el Bloque B (sin
   cifra agregada de tiempo en `ELO.md`) ni el tiempo de desarrollo del
   Bloque C (que incluyó
   trabajo de interfaz no presupuestado explícitamente en este plan). La
   fase se cerró dentro de rango, pero sin margen ocioso.
