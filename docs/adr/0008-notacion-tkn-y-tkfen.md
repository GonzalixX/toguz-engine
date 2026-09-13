# ADR 0008 — Decisiones concretas de TK-FEN y TKN

- **Estado:** Aceptado
- **Fecha:** 2026-09-13
- **Fase:** 0

## Contexto

El brief (§2.4) da el ejemplo `9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 - - w 1` y pide un formato tipo PGN. Quedan detalles sin fijar: con qué numeración se escribe el índice del tuzdik, qué es "número de jugada", cómo indicar una partida que no empieza en la posición inicial, y si el escritor emite las anotaciones de kazan. La especificación completa va en `docs/notation.md`; aquí solo las decisiones.

## Decisión

**TK-FEN** — siete campos separados por espacio:

1. Hoyos del blanco, `1..P`, separados por coma, en orden de siembra.
2. Hoyos del negro, `1..P`, tras `/`.
3. Kazan del blanco. 4. Kazan del negro.
5. Tuzdik del blanco: `-` o el índice `1..P` del hoyo **de la fila del negro** donde está (misma numeración que la notación de jugadas). 6. Tuzdik del negro, análogo, sobre la fila del blanco.
7. Turno `w`/`b`. 8. Número de jugada completa, desde 1 (como en ajedrez); `ply = 2·(n−1) + (turno == b)`.

El número de hoyos por lado se deduce de la cadena; el reglamento no viaja en el FEN. El parser rechaza sumas de piedras que no cuadren con el reglamento con el que se interpreta.

**TKN** — texto tipo PGN:

- Cabeceras `[Clave "valor"]`, una por línea. Obligatorias: `Event`, `White`, `Black`, `Ruleset`, `Result`. Opcionales reconocidas: `TimeControl`, `Date`, `Round`, `Score` (marcador final `88:10`), `TKFEN` (posición inicial distinta de la estándar), `Termination` (`threshold`, `atsyrau`, `max-plies`, `time`, `illegal-move`, `crash`, `adjudication`).
- Jugadas: `N. ab[x] [(k)] cd[x] [(k)]`; `x` = se creó tuzdik; `(k)` = kazan del que acaba de mover tras la jugada. Resultado final `1-0`, `0-1`, `1/2-1/2`, `*`. Comentarios `{...}` se conservan como texto asociado a la jugada anterior; `;` hasta fin de línea se ignora.
- El escritor es determinista: emite siempre `x` cuando procede y emite `(k)` solo si `TknWriteOptions::kazan_annotations` está activo (por defecto activo, es lo que usan las fuentes kazajas). El parser acepta ambas formas y valida cada jugada contra el motor de reglas, de modo que un TKN inconsistente no se importa en silencio.
- Cabeceras se escriben en orden fijo (las obligatorias primero, luego las opcionales en orden alfabético) para que escribir → leer → escribir sea idéntico byte a byte.

## Consecuencias

- Una partida con `tuzdik_mandatory = false` es reproducible desde TKN porque el sufijo `x` desambigua (ADR 0006).
- `Ruleset` se serializa por nombre en la cabecera; un reglamento personalizado (opciones cambiadas) necesitará una cabecera adicional cuando exista (`RulesetOptions`), aún no definida.

## Addendum (2026-09-13)

La arena de la Fase 1 produce partidas que terminan por falta (jugada
ilegal, tiempo, caída del agente): la posición no es terminal para el
motor pero hay un ganador. `Game` gana `set_adjudication(winner,
termination)` / `adjudication()` / `clear_adjudication()` / `winner()`
(`termination` es texto libre en minúsculas kebab-case, p. ej.
`illegal-move`, `timeout`, `crash`, `adjudication`); se ignora por
completo, incluido al escribir, en cuanto la posición se vuelve terminal
para el motor. `to_tkn` escribe `Result`/`Termination` derivados de la
adjudicación cuando no hay `Outcome`, sin `Score` (no hay marcador que
derivar de una adjudicación); `from_tkn` reconstruye la adjudicación
cuando el token final no es `*` y la posición final no es terminal. La
arena también necesita cabeceras libres (`Seed`, `Opening`, `Pair`, ...)
que el lector ya conservaba; el escritor ahora las emite también, tras las
opcionales conocidas, en orden alfabético por clave. Escribir → leer →
escribir sigue siendo idéntico byte a byte, adjudicación y cabeceras
libres incluidas (`tests/notation.rs`).
