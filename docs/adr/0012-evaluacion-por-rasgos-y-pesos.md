# ADR 0012 — Evaluación por rasgos lineales, pesos en fichero y valor de las posiciones terminales

- **Estado:** Aceptado
- **Fecha:** 2026-09-13
- **Fase:** 2

## Contexto

La evaluación de la Fase 1 (`tk-eval`, material + tuzdik) era un mínimo para `greedy-eval`. El brief §5 Fase 2 enumera los rasgos iniciales, exige documentarlos en `docs/evaluation-features.md` con pesos ajustables desde fichero, y señala dos hechos de dominio: el valor del tuzdik depende del hoyo (maestros: 5-6-7 > 3-4 > 2-8 > 1; Toguz Arena: el 3 es el óptimo) y el final es de *zugzwang*, con el tempo como rasgo de primer orden. Además queda por decidir cómo valora la búsqueda las piedras que siguen en el tablero cuando una partida termina por umbral (duda Q3 de `docs/rules-open-questions.md`). Brief §7.6 pide que toda configuración de experimento sea un fichero YAML versionado; ADR 0010 D3 evitó `serde` mientras solo hubiera que escribir JSON.

## Opciones

Rasgos: (1) lineales con pesos enteros, (2) tabla de valores por hoyo y fase, (3) ajuste automático desde el inicio (Texel/SPSA). Fichero de pesos: (a) `serde` + `serde_yaml`/`toml`, (b) subconjunto plano de YAML `clave: valor` con parser propio, (c) argumentos de línea de comandos. Valor terminal por umbral: (i) kazanes tal cual (lo que registra el núcleo y la arena), (ii) repartir cada fila a su dueño, (iii) repartir todo al ganador.

## Decisión

- **Rasgos lineales**, todos desde el punto de vista de quien mueve, antisimétricos (`evaluate(p) == -evaluate(espejo de p)`), calculados en una pasada sobre los 18 hoyos sin asignación de memoria. Pesos `i16` en centésimas de piedra. Lista inicial (definiciones exactas en `docs/evaluation-features.md`):
  - diferencia de kazanes; diferencia de piedras en la fila propia;
  - tuzdik: **un peso por hoyo** (`tuzdik_pit_1..9`) aplicado al propio y restado al rival, para poder medir la jerarquía de los maestros frente a la de Toguz Arena;
  - paridad: número de hoyos rivales con cantidad impar (objetivo de captura) menos hoyos propios impares;
  - movilidad: jugadas legales propias menos rivales (el rival evaluado como si le tocara mover);
  - proximidad al atsyrau del rival: bono creciente cuando las piedras en la fila rival caen por debajo de un umbral;
  - piedras en tránsito: piedras en los `k` últimos hoyos propios (las que sembrarán en campo rival);
  - hoyos rivales grandes: hoyos rivales con ≥ `t` piedras (amenaza de vaciado sobre nuestro campo), y su simétrico.
- Los umbrales (`k`, `t`, umbral de atsyrau) también son pesos del fichero. Pesos iniciales fijados a mano; ajuste por SPRT. Texel/SPSA no entra en esta fase.
- **Fichero de pesos**: formato plano `clave: valor` (enteros), comentarios con `#`, líneas vacías permitidas; claves desconocidas o valores fuera de rango son error. Es un subconjunto de YAML, así que los ficheros de `experiments/configs/*.yaml` son legibles por cualquier herramienta y cumplen el brief §7.6 sin añadir `serde`. `Weights::default()` y `experiments/configs/eval-default.yaml` deben coincidir (test). Si una fase posterior necesita YAML anidado, se añade `serde` con su ADR.
- **Valor terminal (cierra Q3 para la Fase 2)**: `terminal_score(outcome, side)` = `Outcome::margin` del núcleo. Al terminar por umbral, los kazanes **tal cual**, sin repartir el tablero. Razón: es exactamente el marcador que registra la arena y sobre el que se calcula el Elo; valorar las posiciones terminales con otro reparto desalinearía la búsqueda de lo que se optimiza. La adjudicación por `max_plies` y el atsyrau ya reparten en el núcleo (ADR 0005). La Fase 3 puede reabrir Q3 si las tablas de finales necesitan separar marcador y posición.
- La evaluación **no** comprueba si la posición es terminal: la búsqueda llama antes a `is_terminal` (mismo contrato que en la Fase 1).

## Consecuencias

- `tk-eval` pasa de 3 pesos a ~25, todos documentados y versionados con la configuración del experimento que los usó.
- La antisimetría hace que un único `evaluate` sirva a ambos colores y permite un test de espejo automático sobre posiciones aleatorias.
- Medir la movilidad exige generar las jugadas legales del rival: ≈ dos generaciones por evaluación. Si el bench del Paso 4 lo señala como cuello de botella, se sustituye por un recuento de hoyos no vacíos (aproximación) y se mide la pérdida de Elo.
- Q3 queda **cerrada para la Fase 2** con la opción (i); la entrada de `docs/rules-open-questions.md` se actualiza sin borrarse.

## Addendum (2026-09-14) — pesos ajustados por Texel (Paso 9b)

El "ajuste por SPRT, salvo que sobre tiempo" de la sección Decisión sí se
acometió: Paso 9b del plan (`docs/plans/fase-2.md`), aprobado por Gonza el
2026-09-13. El ajuste componente a componente por SPRT (Paso 9) mide un peso
a la vez y no ve interacciones entre rasgos; se sustituye, para esta
iteración, por un ajuste conjunto de los 15 pesos libres (`kazan` fijo a 100
como escala) mediante regresión logística sobre datos de autojuego (Texel
tuning).

**Metodología.** `tk-tools dataset` genera un CSV a partir de partidas TKN de
autojuego: por cada posición tras la apertura se hace una búsqueda corta y se
toma la **hoja de la PV** (la posición "tranquila" cuya evaluación estática
coincide con el valor devuelto por la búsqueda), junto con el resultado de la
partida y los rasgos exportables de `tk_eval::features` (`features(pos, rs,
&Weights) -> Features`, con `evaluate == Σ peso·rasgo` exacto). `python/
tuning/texel.py` ajusta primero la escala `K` de la sigmoide con los pesos
vigentes y después los 15 pesos libres por L-BFGS-B, minimizando el
log-loss de `σ(K·eval)` contra el resultado. Validación: SPRT a nodos fijos
más confirmación a tiempo fijo contra los pesos vigentes, tal como exige el
plan antes de tocar `Weights::default()`.

**Datos y resultado del ajuste.** Corpus `experiments/corpus/texel-{a,b,c}.tkn`
(~512k posiciones), log-loss 0,4949 → 0,4267
(`experiments/configs/eval-texel-paso9b.yaml`). Validación registrada en
`experiments/ELO.md` §Paso 9b: SPRT a nodos fijos (LLR +2,95, H1 equivalente
tras corregir la orientación del match) y confirmación a tiempo fijo
(+36,6 Elo, IC 95 % [+21,6, +51,7], 839 pares, H1 directo) del candidato
Texel sobre los pesos vigentes del Paso 9. Ambos controles a favor del
candidato: cumple el criterio de validación del plan.

Nuevos valores por defecto (`Weights::default()` en
`crates/tk-eval/src/weights.rs` y `experiments/configs/eval-default.yaml`;
idénticos, salvo redondeo a `i16`, a los de
`experiments/configs/eval-texel-paso9b.yaml`)[^paso9b-pendiente]:

| Peso | Paso 9 (anterior) | Paso 9b (Texel) |
| --- | --- | --- |
| `row_stones` | 10 | 33 |
| `tuzdik_pit_1` | 280 | 1088 |
| `tuzdik_pit_2` | 280 | 1359 |
| `tuzdik_pit_3` | 280 | 518 |
| `tuzdik_pit_4` | 280 | 189 |
| `tuzdik_pit_5` | 280 | 22 |
| `tuzdik_pit_6` | 280 | 276 |
| `tuzdik_pit_7` | 280 | 412 |
| `tuzdik_pit_8` | 280 | 32 |
| `tuzdik_pit_9` | 280 | 280 (sin cambio, ver nota) |
| `parity` | 0 | 65 |
| `mobility` | 20 | 380 |
| `atsyrau` | 30 | 91 |
| `atsyrau_threshold` | 12 | 12 (sin cambio) |
| `transit` | 5 | **−11** |
| `transit_pits` | 3 | 3 (sin cambio) |
| `big_pit` | 10 | **−335** |
| `big_pit_threshold` | 12 | 12 (sin cambio) |

El Paso 9 había dejado el tuzdik uniforme (280 en los nueve hoyos) y la
paridad desactivada (peso 0) por falta de evidencia SPRT de mejora al
activarla; Texel sí encuentra señal para diferenciar el tuzdik por hoyo y
para activar `parity`, `mobility`, `atsyrau`, `transit` y `big_pit` con
valores no triviales, todos ajustados a la vez.

Dos observaciones sobre el resultado, no sobre la metodología:

- **`transit` y `big_pit` salen negativos**, en el sentido contrario al que
  describe la sección Decisión de este ADR (piedras en tránsito y hoyos
  grandes propios como activo, con peso positivo) y al que fijó el Paso 9
  por SPRT (ambos positivos, 5 y 10). El ajuste conjunto encuentra que, dado
  el resto de rasgos ya en la evaluación, tener piedras concentradas en los
  últimos hoyos propios o un hoyo grande propio se correlaciona con peor
  resultado en los datos de autojuego, probablemente porque ambos son
  también la señal que usa el rival para dirigir sus capturas contra
  nosotros. La validación por SPRT y por tiempo fijo confirma la mejora de
  Elo del vector de pesos en conjunto; no hay, de momento, una lectura
  aislada de por qué cada signo concreto ayuda.
- **`tuzdik_pit_9` no se movió del valor de referencia (280).**
  `Ruleset::kazakh()` fija `forbid_last_pit_tuzdik: true`
  (`crates/tk-core/src/ruleset.rs`), así que el hoyo 9 nunca es tuzdik en
  ninguna posición del reglamento kazajo: el rasgo `tuzdik_pit_9` es siempre
  cero en todo el corpus de autojuego y el ajuste no tiene información con
  la que estimarlo. Es una limitación de los datos (el reglamento hace
  inobservable ese peso), no un resultado sustantivo: no debe leerse como
  que el hoyo 9 "no importa" para el tuzdik, solo que esta metodología no
  puede decir nada sobre él bajo `kazakh()`.

Los valores del Paso 9 (los que sustituye esta iteración) quedan
preservados en `experiments/configs/eval-pre-paso9b.yaml`.

**Trabajo en curso, sin resultado todavía.** El plan (Paso 9b) prevé una
iteración posterior con SPSA (`python/tuning/spsa.py`) que parte de estos
mismos pesos de Texel y optimiza Elo directamente vía `tk-arena-cli match`
a nodos fijos (θ⁺ contra θ⁻ por iteración), en vez de log-loss sobre
autojuego. No se ha ejecutado todavía; su resultado, si mejora sobre estos
pesos, será otro addendum a este mismo ADR.

[^paso9b-pendiente]: Al escribir este addendum, `experiments/configs/eval-default.yaml` y `crates/tk-eval/src/weights.rs` estaban siendo actualizados en paralelo; la tabla usa los valores de `experiments/configs/eval-texel-paso9b.yaml`, que son los que deben quedar también como valores por defecto.

## Addendum (2026-09-15) — SPSA sobre los pesos Texel: resultado negativo

El "trabajo en curso" del addendum anterior se ejecutó (commit `9a6f943`):
`python/tuning/spsa.py` partiendo de los pesos de Texel del Paso 9b, 40
iteraciones × 150 pares (`--nodes 20000 --threads 6 --seed 21`, constantes
de ganancia por defecto del script `a=2.0, c=10.0`). El candidato final,
tras redondear a entero, resultó **exactamente igual** a los pesos de
partida en las 19 claves — las constantes de ganancia por defecto son
demasiado conservadoras para el rango de magnitudes de estos pesos (de 11 en
`transit` a 1359 en `tuzdik_pit_2`) frente al ruido de una partida cabeza a
cabeza a 150 pares por iteración. El SPRT de validación (test de
equivalencia A=A, `elo0=0, elo1=5`) decide H0 (LLR muy extremo en el mínimo
de 200 pares).

Según el criterio del paso (D5): **no se toca `Weights::default()` ni
`eval-default.yaml`**; los pesos vigentes siguen siendo los de Texel del
Paso 9b. Esto no es evidencia de que SPSA "pierda" frente a Texel en sentido
fuerte — no llegó a explorar el espacio de pesos con este presupuesto —,
sino de que el experimento, tal como se lanzó, no tuvo margen para moverse.
El YAML del intento se conserva en
`experiments/configs/eval-spsa-paso9b.yaml` como registro del experimento
negativo, brief §8. Relanzar con constantes `a`/`c` mayores queda pendiente
de que el coordinador decida si merece la pena; no se ha hecho en esta
sesión. Detalle completo, traza de convergencia y comandos de reproducción
en `experiments/ELO.md` §"Paso 9b — SPSA sobre los pesos Texel".
