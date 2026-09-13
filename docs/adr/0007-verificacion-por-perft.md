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
