# ADR 0005 — Semántica de fin de partida, atsyrau, marcador y límite de jugadas

- **Estado:** Aceptado, con dudas abiertas (ver `docs/rules-open-questions.md`, Q2–Q5)
- **Fecha:** 2026-09-13
- **Fase:** 0

## Contexto

El brief describe tres formas de acabar (≥ 82 piedras, 81–81, atsyrau) y pide una regla configurable `max_plies` y detección de repeticiones. No dice explícitamente en qué orden se evalúan, si al llegar a 82 se reparten las piedras restantes, ni qué resultado tiene una repetición. Los tests de la Fase 0 fijan parte de la respuesta: "4 partidas acaban 88:10 en 11 semijugadas" solo es posible si el marcador registrado son los kazanes tal cual en el momento de alcanzar 82, sin adjudicar las 64 piedras que quedan en el tablero.

## Decisión

Tras `make_move`, en este orden:

1. **Umbral de victoria.** `win_threshold = total_stones / 2 + 1` (82, 50 y 26 para 162, 98 y 50 piedras). Si **cualquiera** de los dos kazanes alcanza el umbral, la posición es terminal. Se comprueban ambos porque, al sembrar sobre el tuzdik del rival, el rival gana piedras durante mi jugada. No se hace ningún reparto adicional.
2. **Atsyrau.** Si la posición no es terminal y el jugador al que le toca mover no tiene piedras en su fila, el jugador que acaba de mover recoge en su kazan todas las piedras que quedan en el tablero. Esto se aplica **dentro de `make_move`** (mutando la posición) para que `unmake_move` por instantánea (ADR 0003) lo deshaga sin lógica extra. El tablero queda vacío.
3. **Tablero vacío.** Si no queda ninguna piedra en el tablero, la posición es terminal; el resultado se decide comparando kazanes (81–81 es tablas).
4. **Límite de jugadas.** Si `ply >= max_plies`, la posición es terminal y se adjudica **virtualmente** (sin mutar) a cada jugador las piedras de su propia fila; el resultado se decide comparando esas sumas.

`is_terminal(&self, rs) -> Option<Outcome>` solo lee estado; no muta. `Outcome` lleva el ganador (o tablas) y el marcador final `(white, black)` tal como se registra en TKN.

**Repeticiones.** `Position` no guarda historia. Un tipo `Game` (posición + reglamento + historial de jugadas y claves Zobrist) ofrece `repetition_count()`. Por defecto **no** existe regla de tablas por repetición; `max_plies` es el único cortafuegos contra bucles. Cuando se resuelva la duda Q5 se añadirá `repetition_rule` al `Ruleset` sin cambiar el contrato.

## Consecuencias

- El marcador registrado de una partida terminada por umbral no suma 162. Los agentes que optimicen "margen esperado de piedras" (brief §4.2) tienen que decidir cómo valorar las piedras que quedan en el tablero al acabar; es una decisión de la Fase 2 (evaluación), no del núcleo. Queda registrada en Q3.
- Como el atsyrau muta dentro de `make_move`, la invariante de conservación sigue cumpliéndose en todo momento y `Position` es siempre un estado "consistente" sin banderas de "partida acabada".
- El orden 1 → 2 significa que si un jugador alcanza el umbral y simultáneamente deja al rival sin piedras, **no** recoge las restantes. Es la lectura literal del reglamento (la partida ya ha terminado). Los recuentos de la Fase 0 (1.391 y 4) lo contrastarán; si no cuadran, se revisa aquí y se documenta (ADR 0007).
