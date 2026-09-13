# ADR 0007 — Perft de Shambayev como especificación ejecutable; qué hacer si no cuadra

- **Estado:** Aceptado
- **Fecha:** 2026-09-13
- **Fase:** 0

## Contexto

Los únicos números de verificación externos que tenemos son los de Yernar Shambayev (brief §5, Fase 0): hojas de perft 1–11 desde la posición inicial del togyzqumalaq, 1.391 partidas terminadas exactamente en 11 semijugadas y 4 de ellas con marcador 88:10. Son cifras de terceros sin código público; una discrepancia puede venir de nuestro generador o de un matiz de reglas distinto.

## Definiciones que adoptamos

- `perft(n)` = número de secuencias legales de exactamente `n` semijugadas. Una posición terminal no tiene hijos: una partida que acaba en la semijugada `k < n` aporta 0 a `perft(n)`; una que acaba exactamente en la semijugada `n` aporta 1.
- `perft` recoge además, para el mismo recorrido, un histograma de partidas terminadas por semijugada y un histograma de marcadores finales. Con eso salen los recuentos "1.391" y "4 con 88:10" sin un recorrido aparte.
- Ya hemos comprobado a mano `perft(1) = 9` y `perft(2) = 73` (9 + 8·8: cada jugada `2..9` captura 10 piedras del hoyo rival donde cae y deja al rival con 8 orígenes). El resto lo comprueba el código.

## Protocolo ante una discrepancia

1. **No se toca el código para que cuadre.** Se registra la profundidad a la que aparece la discrepancia y la diferencia.
2. Se enumera qué opciones del reglamento podrían explicarla (orden de las listas de `docs/rules-open-questions.md`): captura de las 3 piedras al crear tuzdik, orden umbral/atsyrau, obligatoriedad del tuzdik, restricciones del tuzdik, tratamiento del noveno hoyo.
3. Se recalcula el perft con cada alternativa **por configuración**, no por edición del código. Si una alternativa cuadra en todas las profundidades, se propone como valor por defecto y se documenta aquí en un addendum con la evidencia.
4. Si ninguna cuadra, se para y se consulta con el autor del proyecto antes de seguir.

## Ejecución

- Profundidades 1–8 en `cargo test` (CI): ~28 M nodos, del orden de segundos.
- Profundidades 9–11 en tests `#[ignore]` y en `tk-tools perft --depth 11`, que reparte los subárboles de la semijugada 2 entre hilos con `rayon` (≈ 16 · 10⁹ nodos; a 20 M/s por núcleo y 16 hilos, del orden de un minuto).
- Para kozdatu y bestemshi no hay cifras externas: se generan las nuestras hasta la profundidad que corra en menos de un segundo, se congelan como test de regresión y se etiquetan como "autogeneradas, sin verificación externa".

## Consecuencias

- El generador de movimientos queda validado hasta 14,8 · 10⁹ hojas contra una implementación independiente (la de Shambayev). No cubre posiciones con tuzdik en hoyos raros ni finales largos; para eso están los tests de invariantes y el fuzzing.
- Los números de las variantes reducidas son solo regresión; el análisis retrógrado de bestemshi (Fase 3) será la primera validación externa real de esas variantes.

## Addendum (2026-09-13) — Resultado: cuadra todo con la configuración por defecto

Ejecutado con `tk-tools perft --ruleset kazakh --depth 11` en modo release
(16 hilos, Windows 11 / MSVC, Rust 1.98.1) sobre la configuración por defecto
del `Ruleset::kazakh()`: `tuzdik_mandatory = true`,
`tuzdik_captures_on_creation = true` (Q2), umbral antes de atsyrau (Q4),
`forbid_last_pit_tuzdik = true`, `forbid_symmetric_tuzdik = true`.

| Semijugadas | Hojas obtenidas | Shambayev | |
| ---: | ---: | ---: | :--- |
| 1 | 9 | 9 | ✔ |
| 2 | 73 | 73 | ✔ |
| 3 | 613 | 613 | ✔ |
| 4 | 5.199 | 5.199 | ✔ |
| 5 | 43.184 | 43.184 | ✔ |
| 6 | 360.035 | 360.035 | ✔ |
| 7 | 3.003.052 | 3.003.052 | ✔ |
| 8 | 25.166.174 | 25.166.174 | ✔ |
| 9 | 210.521.787 | 210.521.787 | ✔ |
| 10 | 1.766.804.407 | 1.766.804.407 | ✔ |
| 11 | 14.811.651.049 | 14.811.651.049 | ✔ |

Profundidad 11 completa en 10,1 s (≈ 1,47 · 10⁹ hojas/s con 16 hilos); con
histogramas, 66,7 s y 16.817.555.583 posiciones visitadas.

**Partidas cortas.** Ninguna partida acaba antes de la semijugada 11; en la 11
acaban **1.391**, todas por umbral. Reparto de marcadores:

| Marcador | Partidas | | Marcador | Partidas |
| --- | ---: | --- | --- | ---: |
| 82:10 | 690 | | 82:24 | 4 |
| 82:12 | 61 | | 84:10 | 153 |
| 82:13 | 5 | | 84:20 | 44 |
| 82:14 | 14 | | 86:10 | 30 |
| 82:15 | 6 | | 86:20 | 4 |
| 82:16 | 18 | | **88:10** | **4** |
| 82:17 | 1 | | | |
| 82:20 | 273 | | | |
| 82:22 | 67 | | | |
| 82:23 | 17 | | | |

Coincide con los dos criterios del brief (1.391 y 4 con 88:10). No hizo falta
probar configuraciones alternativas: **Q2 queda respaldada empíricamente**
(`tuzdik_captures_on_creation = true`) y **Q4 no se ejerce** en estas 11
semijugadas (ninguna partida termina por atsyrau), así que el orden
umbral/atsyrau sigue sin verificación externa. Los marcadores confirman la
lectura de Q3: el marcador registrado son los kazanes tal cual y no suma 162.

**Variantes reducidas** (autogeneradas, sin verificación externa):

| Semijugadas | Kozdatu (7×7) | Bestemshi (5×5) |
| ---: | ---: | ---: |
| 1 | 7 | 5 |
| 2 | 43 | 21 |
| 3 | 274 | 91 |
| 4 | 1.775 | 407 |
| 5 | 11.158 | 1.761 |
| 6 | 70.797 | 7.782 |
| 7 | 447.649 | 34.285 |
| 8 | 2.857.234 | 153.588 |
| 9 | 18.157.320 | 685.630 |
| 10 | 116.107.644 | 3.084.201 |
| 11 | 740.155.204 | 13.861.250 |
| 12 | 4.737.283.466 | 62.304.736 |
| 13 | — | 279.934.773 |
| 14 | — | 1.252.958.921 |
