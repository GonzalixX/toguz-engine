# Reglas: togyzqumalaq (kazajo)

Reglas tal como las implementa `Ruleset::kazakh()` en `crates/tk-core/src/rules.rs`
y `crates/tk-core/src/ruleset.rs` (brief §2.1, ADR 0002, ADR 0005, ADR 0006).
Cada punto que depende de una fuente ambigua enlaza a su entrada en
`docs/rules-open-questions.md`.

## Tablero e inicio

Dos filas de 9 hoyos (`pits_per_side = 9`), una por jugador, más un kazan
("caldera") por jugador junto a la fila rival. `Position::initial` llena
cada hoyo con 9 piedras (`initial_stones`), 162 en total
(`Ruleset::total_stones`), kazanes a cero, blancas a mover, `ply = 0`.

## Siembra

`Position::make_move` vacía el hoyo de origen (que no puede ser el tuzdik del
rival) y reparte sus piedras en sentido antihorario, una por hoyo, empezando
por el propio hoyo vaciado:

- **Excepción de una piedra.** Si el hoyo de origen tenía exactamente 1
  piedra, esa piedra va al **siguiente** hoyo y el origen queda vacío (no se
  siembra a sí mismo). Implementado en `make_move`: `start = src + 1` cuando
  `n == 1`, `start = src` en cualquier otro caso.
- **Vueltas completas.** Con `n ≥ 18` piedras (el anillo completo de
  `2 · pits_per_side` hoyos), la siembra reparte `n / 18` piedras a **todos**
  los hoyos del anillo (`laps`) y una piedra extra a los primeros `n % 18`
  hoyos desde el origen (`rem`), incluido el propio hoyo de origen y
  cualquier tuzdik que la vuelta atraviese. Un tuzdik nunca se salta: cada
  vez que la vuelta pasa por él, su parte se desvía directamente al kazan de
  su propietario en lugar de acumularse en el hoyo (tests
  `a_full_lap_refills_the_source_and_feeds_a_tuzdik` y
  `a_sowing_of_more_than_one_lap_still_feeds_two_live_tuzdiks` en
  `crates/tk-core/src/rules.rs`).

## Captura

Si la última piedra sembrada cae en un hoyo **del rival** (que no sea un
tuzdik) y ese hoyo queda con un número **par** de piedras, todas esas
piedras pasan al kazan de quien mueve y el hoyo queda a cero. Los hoyos
propios nunca se capturan, sean pares o impares.

## Tuzdik

Si la última piedra cae en un hoyo del rival (no tuzdik) que queda con
exactamente `tuzdik_target_count` piedras (3 por defecto), ese hoyo puede
convertirse en tuzdik del jugador que sembró, salvo que se incumpla alguna
de las tres prohibiciones:

1. **Uno por jugador en toda la partida** (`self.tuzdik[mover] != 0` lo
   impide).
2. **El último hoyo de la fila rival nunca puede ser tuzdik**
   (`forbid_last_pit_tuzdik = true`; en el juego completo es el noveno hoyo —
   [Q8](rules-open-questions.md#q8--noveno-hoyo-en-variantes-reducidas)).
3. **No puede ser simétrico al tuzdik del rival**: si el rival tiene su
   tuzdik en el hoyo `k` de mi fila, yo no puedo crear el mío en el hoyo `k`
   de la suya (`forbid_symmetric_tuzdik = true`).

Si `tuzdik_mandatory = true` (el valor por defecto), la conversión es
automática cuando se cumplen las condiciones —
[Q1](rules-open-questions.md#q1--tuzdik-obligatorio-u-opcional). Con
`false`, `legal_moves` genera dos jugadas desde el mismo origen: crear el
tuzdik (`Move::new`) o declinarlo (`Move::declining`, sufijo ausente en la
notación, ADR 0006); declinar no anula una captura que aplicase por
separado si el hoyo queda con un número par de piedras distinto de 3 (test
`declining_a_tuzdik_still_captures_when_the_pit_is_even`).

**Vuelta completa sobre el hoyo destino.** Solo importa el número de
piedras del hoyo tras terminar toda la siembra, no si la vuelta pasó por él
más de una vez —
[Q7](rules-open-questions.md#q7--tuzdik-con-vuelta-completa).

**Efecto.** Un tuzdik nunca se salta durante la siembra: toda piedra que le
toque va directa al kazan de su propietario, nunca se acumula en el hoyo. No
puede usarse como hoyo de origen (`legal_moves` excluye el tuzdik del
rival). **Captura de las 3 piedras al crearlo:** con
`tuzdik_captures_on_creation = true` (valor por defecto), las piedras que
provocaron la creación pasan también al kazan del nuevo propietario en el
mismo instante —
[Q2](rules-open-questions.md#q2--captura-de-las-3-piedras-al-crear-el-tuzdik).
Con `false`, esas piedras se quedan para siempre en el hoyo (nadie puede
sembrar desde el tuzdik ajeno y un tuzdik nunca se vacía solo); si ese hoyo
debe repartirse en un barrido posterior (atsyrau o `max_plies`), van siempre
a su propietario, nunca a quien barre ni al dueño de la fila donde están
físicamente (ver el addendum de Q2 y de ADR 0005).

## Atsyrau

Si al jugador que le toca mover no le queda ninguna jugada legal (ningún
hoyo propio con piedras que no sea el tuzdik del rival) mientras aún quedan
piedras en el tablero, el jugador que **acaba de mover** recoge en su kazan
todo lo que queda en el tablero, salvo las piedras aparcadas en un tuzdik
ajeno, que van a su propietario. Dos caminos, mismo reparto:

- **Dentro de `make_move`** (ADR 0005 paso 2): el barrido muta la posición
  inmediatamente después de la jugada que deja al rival sin jugada, así que
  `unmake_move` (instantánea completa, ADR 0003) lo deshace sin lógica
  adicional. El tablero queda vacío.
- **Adjudicación virtual en `is_terminal`** (addendum de ADR 0005): una
  posición construida desde fuera de `make_move` (por ejemplo una futura
  `from_tkfen`) que ya está atascada se detecta sin mutar nada, y se le
  asigna la variante `Termination::Atsyrau`.

Las dos situaciones son indistinguibles una vez que el barrido de
`make_move` ya vació el tablero: `Position` no guarda ninguna bandera de "por
qué" está vacío (ADR 0003), así que `is_terminal` informa `BoardEmpty` en
ese caso, no `Atsyrau`.

## Fin de partida y orden de comprobación

`Position::is_terminal` evalúa, en este orden fijo (ADR 0005), sin mutar
nunca la posición:

1. **Umbral de victoria.** `win_threshold = total_stones / 2 + 1` (82 para
   162 piedras). Se comprueban **ambos** kazanes, porque una siembra puede
   hacer ganar al rival durante mi propia jugada (sembrando sobre su
   tuzdik). Si se alcanza, `Termination::Threshold` y no se reparte nada
   más, aunque la jugada también hubiera dejado al rival sin jugadas
   ([Q4](rules-open-questions.md#q4--orden-umbral--atsyrau)).
2. **Atsyrau** (adjudicación virtual, ver arriba): solo si aún quedan
   piedras en el tablero. `Termination::Atsyrau`.
3. **Tablero vacío.** Si no queda ninguna piedra, `Termination::BoardEmpty`;
   el resultado compara los kazanes tal cual (82:80, 81:81 tablas, etc.).
4. **Límite de jugadas.** Si `ply >= max_plies`
   ([Q5](rules-open-questions.md#q5--repeticiones-ciclos-y-límite-de-jugadas)),
   `Termination::MaxPlies`: cada hoyo se adjudica **virtualmente** (sin
   mutar) a su propietario de fila, o al propietario del tuzdik si el hoyo
   está dentro de uno.

## Marcador

`Outcome::score` es siempre `(blancas, negras)`. Para `Threshold` son los
kazanes tal cual en el momento de alcanzar el umbral — no suman
necesariamente `total_stones`, porque las piedras que quedan en el tablero
no se reparten
([Q3](rules-open-questions.md#q3--marcador-al-alcanzar-el-umbral)). Para
`BoardEmpty`, `Atsyrau` y `MaxPlies` sí suman el total, porque las tres
terminaciones reparten (real o virtualmente) todo el tablero.

## Tabla de campos de `Ruleset` (valores de `kazakh()`)

| Campo | Valor en `kazakh()` | Significado |
| --- | --- | --- |
| `pits_per_side` | `9` | Hoyos por fila. |
| `initial_stones` | `9` | Piedras por hoyo al empezar. |
| `tuzdik_enabled` | `true` | El tuzdik existe en este reglamento. |
| `tuzdik_mandatory` | `true` | Obligatorio si se cumplen las condiciones ([Q1](rules-open-questions.md#q1--tuzdik-obligatorio-u-opcional)). |
| `tuzdik_target_count` | `3` | Piedras que debe tener el hoyo destino. |
| `forbid_last_pit_tuzdik` | `true` | El último hoyo de la fila rival nunca es tuzdik. |
| `forbid_symmetric_tuzdik` | `true` | Prohibido el tuzdik simétrico al del rival. |
| `tuzdik_captures_on_creation` | `true` | Las piedras que crean el tuzdik van al kazan del nuevo dueño ([Q2](rules-open-questions.md#q2--captura-de-las-3-piedras-al-crear-el-tuzdik)). |
| `capture_leaves_one` | `false` | Una captura vacía el hoyo entero, no deja ninguna piedra ([Q6](rules-open-questions.md#q6--regla-kirguisa-una-piedra-permanece)). |
| `max_plies` | `500` | Límite de semijugadas antes de adjudicar por filas ([Q5](rules-open-questions.md#q5--repeticiones-ciclos-y-límite-de-jugadas)). |

## Verificación aritmética de la apertura (brief §2.4)

Desde la posición inicial (9 piedras por hoyo), mover el hoyo propio `i`
(`i = 1..9`) siembra sus 9 piedras dejando la primera en `i` y las 8
restantes en `i+1 … i+8` (numeración dentro de la fila de quien mueve,
envolviendo a la fila rival): la última cae en `i+8`.

- Para `i = 2..9`, `i+8` cae en un hoyo **rival** que tenía 9 piedras y pasa
  a **10** (par) → captura de **10** piedras exactas.
- Para `i = 1`, `i+8 = 9` cae en el **propio** hoyo 9, que pasa a tener 2
  piedras: no hay captura (los hoyos propios nunca se capturan).

Por eso hay exactamente 9 jugadas legales en la apertura, ocho capturan
exactamente 10 piedras y la jugada `19` no captura ninguna. Comprobado por
el test `opening_move_count_and_captures` en `crates/tk-core/src/rules.rs` y
por el perft (`docs/adr/0007-verificacion-por-perft.md`, addendum): `perft(1)
= 9`, `perft(2) = 73 = 9 + 8·8` (cada una de las ocho jugadas que capturan
deja al rival exactamente 8 orígenes con piedras).

## Los cuatro reglamentos

| Reglamento | Hoyos/fila | Piedras/hoyo | Total | Tuzdik | Umbral de victoria |
| --- | --- | --- | --- | --- | --- |
| `kazakh` (togyzqumalaq) | 9 | 9 | 162 | sí | 82 |
| `kyrgyz` (toguz korgool) | 9 | 9 | 162 | sí | 82 |
| `kozdatu` | 7 | 7 | 98 | sí | 50 |
| `bestemshi` | 5 | 5 | 50 | no | 26 |

`kyrgyz` se documenta aparte en `docs/rules-kyrgyz.md`. `kozdatu` es
`kazakh()` con `pits_per_side = initial_stones = 7` y el resto de campos
sin cambiar (incluido el tuzdik). `bestemshi` además pone
`tuzdik_enabled = false`; no tiene tuzdik en absoluto, así que las secciones
de tuzdik y sus prohibiciones no aplican.
