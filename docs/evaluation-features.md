# Rasgos de evaluación (`tk-eval`, ADR 0012)

Definición exacta de cada rasgo de `tk_eval::evaluate`, su rango y su peso por defecto. Los pesos están en **centésimas de piedra por unidad** (`Score`, ADR 0009), salvo los umbrales y los recuentos de hoyos, que son piedras u hoyos. Todo rasgo se calcula como `f(nosotros) − f(rival)` con "nosotros" = quien mueve, así que la evaluación es antisimétrica: la misma posición con el turno cambiado da el valor opuesto, y la posición espejo (filas, kazanes, tuzdiks y turno intercambiados) da el mismo valor. `tests/eval.rs` lo comprueba sobre posiciones aleatorias de los cuatro reglamentos.

La evaluación **no** comprueba si la posición es terminal: la búsqueda llama antes a `is_terminal` y, si lo es, usa `terminal_score(outcome, side)` = margen de piedras de `Outcome` (kazanes tal cual al alcanzar el umbral; Q3 cerrada para la Fase 2 en el ADR 0012).

## Fichero de pesos

Formato plano `clave: valor`, una clave por línea, comentarios con `#`, líneas vacías y `---` ignorados. Es un subconjunto de YAML: cualquier herramienta YAML lo lee. Las claves que faltan conservan su valor por defecto; una clave desconocida o un valor fuera de rango es un error. `experiments/configs/eval-default.yaml` contiene exactamente `Weights::default()` (test `default_weights_file_matches_default`). API: `Weights::from_yaml`, `Weights::load(path)`, `Weights::to_yaml`, `Weights::set(clave, valor)` (acepta además los alias `row` = `row_stones` y `tuzdik` = las nueve `tuzdik_pit_*` a la vez), `Weights::get`.

Desde la arena: `greedy-eval:kazan=120,mobility=0` acepta cualquiera de estas claves; el agente `ab` acepta además `eval=<ruta>` para cargar un fichero completo.

## Rasgos

| Clave | Rasgo | Definición (`f`) | Rango de `f(nos) − f(rival)` | Defecto |
| --- | --- | --- | --- | --- |
| `kazan` | Diferencia de kazanes | Piedras en el kazan propio | −162 … +162 | 100 |
| `row_stones` | Piedras en juego | Piedras en la fila propia | −162 … +162 | 33 |
| `tuzdik_pit_1` … `tuzdik_pit_9` | Tuzdik por hoyo | Peso del hoyo `k` (1..9, numeración de la fila rival, la misma que en la notación de jugada y el TK-FEN) si tenemos tuzdik en él; 0 si no | ±max(peso) | 1088, 1359, 518, 189, 22, 276, 412, 32, 280 |
| `parity` | Paridad | Número de hoyos **rivales** con cantidad impar menos hoyos propios impares (un hoyo rival impar es objetivo de captura: nuestra última piedra lo deja par) | −9 … +9 | 65 |
| `mobility` | Movilidad / tempo | Hoyos propios jugables (no vacíos y que no sean el tuzdik rival) menos hoyos rivales jugables, evaluando al rival como si le tocara mover. Con tuzdik obligatorio coincide con el número de jugadas legales | −9 … +9 | 380 |
| `atsyrau` | Proximidad al atsyrau del rival | `max(0, atsyrau_threshold − piedras en la fila rival)` menos el término simétrico para nuestra fila | −umbral … +umbral | 91 |
| `atsyrau_threshold` | (umbral, piedras) | A partir de cuántas piedras en fila empieza a contar el término anterior | 0 … | 12 |
| `transit` | Piedras en tránsito | Piedras en los últimos `transit_pits` hoyos de la fila propia (las que sembrarán en campo rival) menos las del rival | −162 … +162 | −11 |
| `transit_pits` | (recuento, hoyos) | Cuántos hoyos finales cuentan como "en tránsito" | 0 … 9 | 3 |
| `big_pit` | Hoyos grandes | Hoyos propios con ≥ `big_pit_threshold` piedras menos hoyos rivales grandes. Con peso positivo un hoyo grande propio es un activo (amenaza de vaciarlo sobre el campo rival); con peso negativo, un pasivo. El signo se decide midiendo (plan Fase 2 §Paso 9) | −9 … +9 | −335 |
| `big_pit_threshold` | (umbral, piedras) | Desde cuántas piedras un hoyo es "grande" | 0 … | 12 |

Notas:

- **Tuzdik por hoyo.** El brief recoge la jerarquía de los maestros (5-6-7 > 3-4 > 2-8 > 1) y la discrepancia de Toguz Arena (el 3 es el óptimo por "tráfico"). El hoyo 9 nunca puede ser tuzdik en los reglamentos por defecto (`forbid_last_pit_tuzdik`), su peso solo se usa con reglamentos que lo permitan. El Paso 9 midió (SPRT) el peso uniforme como ganador frente a la jerarquía de maestros; desde el Paso 9b los nueve pesos están ajustados por Texel (`experiments/ELO.md` §Paso 9b) y ya no son uniformes entre sí. Los juegos de pesos previos siguen en `experiments/configs/eval-tuzdik-*.yaml` y `experiments/configs/eval-pre-paso9b.yaml`.
- **Paridad** tiene el peso ajustado por Texel en el Paso 9b (`experiments/ELO.md` §Paso 9b); antes del ajuste había estado desactivada (peso 0) desde el Paso 9 por falta de evidencia de mejora vía SPRT.
- **Movilidad** es el rasgo de tempo del brief ("quien se queda sin jugadas útiles pierde piedras"). Se cuenta por hoyos jugables, no generando jugadas: mismo valor con tuzdik obligatorio y O(9) por lado.
- **Atsyrau.** Cuando la fila rival cae por debajo del umbral, cada piedra de menos vale `atsyrau` centésimas: acerca al rival a quedarse sin jugadas (atsyrau, ADR 0005) y refleja que las piedras que aún tiene irán a parar en buena parte a nuestro campo.
- El resultado se **satura** en `±Score::MAX_MARGIN` (±162 piedras), así que ningún juego de pesos produce un valor fuera del rango de márgenes reales.

## Coste

Dos pasadas de 9 hoyos (una por lado), sin generación de jugadas ni asignación: `benches/eval.rs` (grupo `evaluate`) mide el coste por posición; resultado en `benches/RESULTS.md`.
