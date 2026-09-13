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
