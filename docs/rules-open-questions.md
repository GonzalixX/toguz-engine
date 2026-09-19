# Dudas abiertas sobre las reglas

Cada entrada: qué no está claro, qué fuente lo motiva, cómo está implementado ahora (opción de configuración y valor por defecto) y qué hace falta para cerrarla. Cuando se cierre, se deja la entrada con estado **Cerrada** y la resolución; no se borra.

| Id | Estado | Tema | Opción de configuración | Valor por defecto |
| --- | --- | --- | --- | --- |
| Q1 | Abierta, indicio externo a favor del valor por defecto (2026-09-19) | ¿La conversión en tuzdik es obligatoria u opcional? | `Ruleset::tuzdik_mandatory` | `true` |
| Q2 | Abierta, respaldada empíricamente por perft 1–11 y por indicio externo (2026-09-19) | ¿Las 3 piedras que provocan el tuzdik pasan al kazan en ese momento? | `Ruleset::tuzdik_captures_on_creation` | `true` |
| Q3 | Cerrada para la Fase 2 (ADR 0012) | Marcador al alcanzar el umbral: ¿se reparten las piedras del tablero? | (ninguna en el núcleo; afecta a la evaluación) | kazanes tal cual |
| Q4 | Abierta, indicio estructural débil a favor del orden actual (2026-09-19) | Orden entre umbral de victoria y atsyrau en la misma jugada | (ninguna) | umbral primero |
| Q5 | Abierta; posible regla de tablas por repetición triple no implementada, sin decidir (2026-09-19) | Repeticiones y ciclos: ¿hay regla de tablas? ¿límite de jugadas? | `Ruleset::max_plies` | `500`, sin regla de repetición |
| Q6 | Abierta, contraevidencia a la premisa de Wikipedia refuerza el valor por defecto (2026-09-19); de interés menor, el proyecto entrena solo `kazakh` | Diferencia kirguisa "al capturar, una piedra permanece" | `Ruleset::capture_leaves_one` | `false` |
| Q7 | Abierta | ¿Puede crearse tuzdik si el hoyo tenía 2 y la última piedra lo deja en 3 tras una vuelta completa (≥ 18 piedras)? | (ninguna; se trata igual) | sí, cuenta el estado final |
| Q8 | Abierta | Restricción "noveno hoyo" en variantes reducidas: ¿es "último hoyo" (7 en kozdatu)? | `Ruleset::forbid_last_pit_tuzdik` | `true`, aplicado al último hoyo de la fila |
| Q9 | Abierta | Pérdida por tiempo: "las piedras aún no capturadas se adjudican al rival" — ¿todas las del tablero o solo las propias? | (arena, Fase 1) | todas las del tablero al rival |

## Q1 — Tuzdik obligatorio u opcional

- **Fuente:** brief §2.1 (`[VERIFICAR]`). Las fuentes secundarias no lo aclaran.
- **Implementación:** `tuzdik_mandatory = true`. Con `false`, `legal_moves` genera dos jugadas (con y sin tuzdik) cuando se cumple la condición (ADR 0006).
- **Para cerrarla:** reglamento oficial de la federación kazaja o kirguisa.
- **Addendum (2026-09-19, investigación web, sin contacto con federaciones — `rules-researcher`):** el reglamento en inglés publicado por Mind Sports Olympiad (`Rules-toguz-en-official.pdf`, §1.4.1) dice "a player making a move must declare (take) his 'tuzdyk' on this 'otau'", es decir, obligatorio; el club de la diáspora kirguisa toguzkorgool.com coincide para la tradición kirguisa ("del «tuz» no se puede rechazar"). Contraevidencia débil en toguzkumalak.com, que se autodeclara sin afiliación oficial a ninguna federación. Ninguna fuente es el texto primario de la WTF o de la federación kirguisa, así que la duda **sigue Abierta**, pero el indicio ahora apoya con más fuerza `tuzdik_mandatory = true` como valor por defecto correcto.

## Q2 — Captura de las 3 piedras al crear el tuzdik

- **Fuente:** el brief dice "todas las piedras que caigan en un tuzdik pasan al kazan de su propietario" pero no dice qué pasa con las 3 que ya están en el hoyo en el momento de la conversión. La descripción habitual del juego (Wikipedia en inglés, mancala.fandom) indica que esas 3 piedras van al kazan del nuevo propietario inmediatamente.
- **Implementación:** `tuzdik_captures_on_creation = true` (las 3 piedras se capturan al crearlo). Es un campo adicional al contrato del brief; añadido porque afecta a la contabilidad de piedras y, por tanto, a los perft profundos.
- **Para cerrarla:** los recuentos de perft 5–11 de Shambayev son sensibles a esto y darán la respuesta empírica; después confirmar con reglamento oficial.
- **Addendum (2026-09-13):** con `tuzdik_captures_on_creation = false` las 3 piedras (o las que sean con `tuzdik_target_count` distinto) se quedan para siempre en el hoyo, porque nadie puede sembrar desde un tuzdik ajeno y un tuzdik nunca se vacía por sí solo. Convención adoptada para cuando ese hoyo deba repartirse en un barrido (atsyrau, dentro o fuera de `make_move`, y adjudicación de `max_plies`): esas piedras van siempre a **su propietario** (quien creó el tuzdik), nunca a quien barre ni al dueño de la fila donde están físicamente. Caso de prueba: `tuzdik_captures_on_creation = false`, `pits[0] = 1`, `pits[2] = 3` con tuzdik negro en ese hoyo (`tuzdik = [0, 3]`), fila negra vacía, kazanes `[79, 79]`; blancas juegan el hoyo 1 → blancas 80, negras 82 (las 3 piedras del tuzdik, que es de Black, van a Black aunque White sea quien barre). Ver `rules.rs::atsyrau_credits_stuck_tuzdik_stones_to_their_owner` y el addendum de ADR 0005.
- **Addendum (2026-09-19, investigación web, sin contacto — `rules-researcher`):** dos fuentes terciarias coinciden con el valor por defecto actual: toguzkorgool.com describe que las 3 piedras se toman en el momento de la conversión, y toguzkumalak.com dice explícitamente "las 3 piedras resultantes son capturadas y reemplazadas en el kazan del jugador" de inmediato. Refuerza `tuzdik_captures_on_creation = true` sin cerrar formalmente (siguen sin ser texto primario de federación).

## Q3 — Marcador al alcanzar el umbral

- **Fuente:** el test "4 partidas acaban 88:10" (88 + 10 = 98 ≠ 162) implica que el marcador registrado son los kazanes en el momento de alcanzar 82, sin adjudicar las piedras restantes.
- **Implementación:** el núcleo registra kazanes tal cual (ADR 0005). Sin opción.
- **Resolución (2026-09-13, ADR 0012):** la búsqueda valora una posición terminal por umbral con `Outcome::margin` del núcleo, es decir, kazanes tal cual, **sin** repartir las piedras que quedan en el tablero. Es el marcador que registra la arena y sobre el que se mide el Elo. La Fase 3 puede reabrirla si las tablas de finales necesitan separar marcador y posición.
- **Cerrada para tablas de finales (2026-09-14, ADR 0014 D2):** la clave de una posición dentro de una capa separa marcador (kazanes) de posición (hoyos + turno), como en Awari; el valor guardado es un margen relativo, no el marcador absoluto. Esto no reabre ni contradice la resolución de 2026-09-13 (que sigue rigiendo la evaluación en la búsqueda clásica de la Fase 2), solo añade una convención propia para el análisis retrógrado.

## Q4 — Orden umbral / atsyrau

- **Fuente:** no descrito. Solo importa si una jugada alcanza el umbral y a la vez deja al rival sin piedras.
- **Implementación:** se comprueba primero el umbral; si la partida ha terminado no se recogen las piedras restantes (ADR 0005).
- **Para cerrarla:** perft/estadísticas de Shambayev (los marcadores de las 1.391 partidas cortas) y reglamento oficial.
- **Addendum (2026-09-13):** ninguna de las 1.391 partidas cortas (perft con histogramas hasta la semijugada 11, ADR 0007) termina por atsyrau; las 1.391 acaban por umbral. La duda sigue abierta y sin ejercer: no hay, de momento, ningún caso real en el que umbral y atsyrau compitan en la misma jugada.
- **Addendum (2026-09-19, investigación web, sin contacto — `rules-researcher`):** el reglamento de Mind Sports Olympiad estructura el umbral (§1.5.1, "more than 81 kumalaks") antes del atsyrau (§1.5.3, "in other cases the game continues until..."), lo que sugiere por la propia estructura del texto que el umbral gobierna primero, coincidiendo con la implementación. Es una inferencia de estructura, no una regla explícita para el caso de empate simultáneo: **sigue sin evidencia concluyente** para ese caso exacto.

## Q5 — Repeticiones, ciclos y límite de jugadas

- **Fuente:** brief §2.1 (`[VERIFICAR]`). Se conocen ciclos teóricos; en Awari hubo que tratarlos explícitamente en el análisis retrógrado.
- **Implementación:** `max_plies = 500`; al alcanzarlo cada jugador recibe las piedras de su fila y se compara. `Game::repetition_count()` existe para diagnóstico, sin efecto en el resultado.
- **Para cerrarla:** reglamento oficial. Candidatos: tablas por triple repetición (como ajedrez) o adjudicación por el árbitro.
- **Nota (2026-09-14, ADR 0014 D4):** la Fase 3 adoptó de facto, solo para el análisis retrógrado (tablas de finales), la convención "un ciclo sin escapatoria forzable por ninguno de los dos lados vale `0` (empate)". Esto **no** cierra la pregunta para el reglamento del juego real (no hay ninguna regla de tablas por repetición en la partida jugada), solo la resuelve dentro del propio algoritmo de análisis retrógrado, donde hace falta una convención para que el punto fijo converja.
- **Addendum (2026-09-19, investigación web, sin contacto — `rules-researcher`), hallazgo a decidir por Gonza:** dos fuentes independientes describen una regla de tablas por **triple repetición a reclamación de un jugador** (no automática, como en ajedrez): Mind Sports Olympiad §1.5.5 ("the game may be drawn if any identical position has appeared on the board at least three times and one of the players declares that the game must be drawn") y toguzkumalak.com, que menciona la misma condición entre sus causas de tablas. Esto contradice la premisa con la que se abrió esta pregunta ("no hay ninguna regla de tablas por repetición en la partida jugada") con evidencia secundaria/terciaria, no primaria de la WTF o de la federación kirguisa. **No se ha implementado ningún cambio**: `max_plies = 500` sigue sin ninguna regla de repetición, y esta duda sigue abierta por diseño (CLAUDE.md: "una duda de reglas genuina va a `docs/rules-open-questions.md`, nunca se resuelve por cuenta propia"). Queda pendiente de decisión de Gonza si merece implementarse (afectaría a la búsqueda, a la arena y potencialmente a las tablas de finales) o si se espera a una fuente primaria antes de tocar código.

## Q6 — Regla kirguisa "una piedra permanece"

- **Fuente:** Wikipedia en inglés, artículo *Toguz korgool*. El brief sospecha una mala traducción de la regla de siembra.
- **Implementación:** `Ruleset::kyrgyz()` es idéntico a `kazakh()` con `capture_leaves_one = false`. Si se pone a `true`, una captura deja una piedra en el hoyo y se lleva el resto.
- **Para cerrarla:** reglamento oficial de la Federación de Toguz Korgool de Kirguistán (worldnomadgames.org, toguzkorgool.com).
- **Addendum (2026-09-19, investigación web, sin contacto — `rules-researcher`):** contraevidencia razonable a la premisa de Wikipedia. El artículo inglés de Wikipedia se contradice a sí mismo (el resumen dice "one stone remains" pero el detalle de reglas del mismo artículo describe la captura como llevarse todas las piedras, igual que en kazajo); y toguzkorgool.com, centrado específicamente en la tradición kirguisa, describe la captura ordinaria idéntica a la kazaja, sin ninguna piedra que quede. Esto refuerza la sospecha ya registrada en el brief §2.2 (mala traducción/confusión con la regla de siembra) y apoya que `capture_leaves_one = false` es correcto. **De interés menor a partir de ahora**: el proyecto entrena y mide solo sobre `kazakh` (`docs/hoja-de-ruta.md` §0), así que esta pregunta no bloquea nada mientras `Ruleset::kyrgyz()` siga siendo idéntico a `kazakh()`.

## Q7 — Tuzdik con vuelta completa

- **Fuente:** no descrito. Con ≥ 18 piedras la siembra vuelve a pasar por el mismo hoyo rival.
- **Implementación:** se mira únicamente el número de piedras del hoyo donde cae la última piedra, tras terminar la siembra. Si es exactamente 3 y el hoyo es elegible, hay tuzdik.
- **Para cerrarla:** reglamento oficial. Probablemente irrelevante en la práctica (raras veces hay 18+ piedras en un hoyo con hoyos rivales tan vacíos).

## Q8 — "Noveno hoyo" en variantes reducidas

- **Fuente:** la regla habla del noveno hoyo porque el tablero tiene nueve. En kozdatu (7) y bestemshi (5, sin tuzdik) no hay fuente.
- **Implementación:** `forbid_last_pit_tuzdik` se aplica al último hoyo de la fila (`P`), sea cual sea `P`.
- **Para cerrarla:** reglamento de las variantes, si existe. Kozdatu se usa como banco de pruebas interno, así que la convención basta mientras sea consistente.

## Q9 — Adjudicación por tiempo

- **Fuente:** brief §2.1: "las piedras aún no capturadas se adjudican al rival".
- **Implementación:** la arena **no** reparte las piedras del tablero al agotar el tiempo. `crates/tk-arena/src/referee.rs` adjudica la **partida entera** al rival del infractor (`Forfeit::Timeout`, `Game::set_adjudication(winner, ...)`) sin tocar el marcador de piedras — es una adjudicación de resultado (quién gana la partida), no un reparto de piedras como sugiere la lectura literal del brief.
- **Para cerrarla:** reglamento oficial de competición.
- **Addendum (2026-09-19, investigación web, sin contacto — `rules-researcher`):** sin evidencia nueva. Ninguna fuente encontrada (Mind Sports Olympiad §1.5.7 solo cubre puntos de torneo, no piedras del tablero) precisa qué ocurre con las piedras no capturadas al perder por tiempo. La implementación actual (adjudicación de la partida entera, sin repartir piedras) sigue sin confirmar ni contradecir.
