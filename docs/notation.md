# Notación: jugada, TK-FEN y TKN

Especificación completa de las tres notaciones que usa `tk-core` (brief §2.4,
ADR 0006, ADR 0008). Todos los ejemplos de este documento están generados
por el propio motor (`crates/tk-core/src/notation.rs`, `crates/tk-core/src/game.rs`
y `tests/notation.rs`), no escritos a mano, salvo que se indique lo
contrario.

## 1. Notación de jugada

Un par de dígitos: el hoyo que se vacía y el hoyo donde cae la última
piedra, cada uno numerado `1..P` **dentro de la fila de quien mueve** (y del
rival, respectivamente): el primer dígito siempre se refiere a la fila de
quien mueve, el segundo a la fila donde termina la siembra (que puede ser la
propia, si la siembra da la vuelta).

- `76`: se vacía el hoyo 7 propio; la última piedra cae en el hoyo 6 rival.
- `36x`: igual, pero además se crea un tuzdik (sufijo `x`).
- `31`: en un reglamento con `tuzdik_mandatory = false`, esta es la variante
  que **declina** un tuzdik disponible (mismo origen y destino que `31x`,
  sin el sufijo). El sufijo ausente es precisamente lo que distingue esa
  jugada de su gemela (ADR 0006).

Desde la posición inicial del reglamento kazajo:

```
1. 76      -- pit 7, la apertura más fuerte
1. 19      -- pit 1, la única que no captura nada
```

API: `Position::move_to_notation(&self, rs, m) -> String` y
`Position::parse_move(&self, rs, text) -> Result<Move, ParseMoveError>`. El
parser comprueba que el segundo dígito coincide con lo que produce la
siembra real y devuelve `ParseMoveError::DestinationMismatch` si no cuadra;
ver `crates/tk-core/src/notation.rs`.

## 2. TK-FEN

Cadena compacta de una posición, siete campos separados por espacio (brief
§2.4, ADR 0008):

```
9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 - - w 1
```

| # | Campo | Formato | Significado |
| - | ----- | ------- | ----------- |
| 1 | hoyos del blanco | `p1,p2,...,pP` | piedras de cada hoyo, en orden de siembra |
| 1 | hoyos del negro | tras `/` | idem, fila del negro |
| 2 | kazan del blanco | entero | piedras capturadas |
| 3 | kazan del negro | entero | piedras capturadas |
| 4 | tuzdik del blanco | `-` o `1..P` | índice **dentro de la fila del negro**, misma numeración que la notación de jugada |
| 5 | tuzdik del negro | `-` o `1..P` | índice dentro de la fila del blanco |
| 6 | turno | `w` / `b` | quién mueve |
| 7 | número de jugada | entero ≥ 1 | jugada completa desde 1, como en ajedrez |

El número de hoyos por lado (`P`) no viaja en la cadena: se toma del
`Ruleset` con el que se interpreta (`Position::from_tkfen(&rs, texto)`), y
las dos filas se validan contra `rs.pits_per_side`. La relación con la
semijugada (`ply`) es:

```
ply = 2 * (número_de_jugada - 1) + (turno == 'b')
```

Posición inicial del reglamento kazajo (verificado en
`tests::initial_position_tkfen_matches_the_brief_exactly` y en el ejemplo
del brief):

```
9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 - - w 1
```

### Validación de `from_tkfen`

Antes de construir la `Position`, el parser comprueba, en este orden:

1. Exactamente 7 campos separados por espacio.
2. El primer campo tiene el separador `/`.
3. Cada fila tiene exactamente `rs.pits_per_side` números.
4. Kazanes y piedras suman `rs.total_stones()`.
5. Cada índice de tuzdik es `-` o está en `1..=rs.pits_per_side`.
6. Si `rs.forbid_last_pit_tuzdik`, ningún tuzdik está en el último hoyo.
7. Si `rs.forbid_symmetric_tuzdik`, los dos tuzdiks no comparten índice.
8. Si `rs.tuzdik_captures_on_creation`, el hoyo de cada tuzdik está a cero
   en la fila donde físicamente se encuentra.
9. El turno es `w` o `b`.
10. El número de jugada es un entero positivo.

Cualquier fallo devuelve una variante de `NotationError` (ver §4) en vez de
construir una posición inconsistente; nunca se usan valores por defecto
silenciosos.

## 3. TKN (Toguz Kumalak Notation)

Formato de partida completa, tipo PGN (brief §2.4, ADR 0008). Un fichero
tiene tres partes: cabeceras, líneas de jugadas, resultado final.

### 3.1 Cabeceras

Una por línea, `[Clave "valor"]`. El escritor (`Game::to_tkn`) las emite en
este orden fijo, para que escribir → leer → escribir sea idéntico byte a
byte:

**Obligatorias**, en este orden:

1. `Event`
2. `White`
3. `Black`
4. `Ruleset` — nombre canónico (`kazakh`, `kyrgyz`, `kozdatu`, `bestemshi`),
   **derivado** del `Ruleset` real de la partida, nunca escrito a mano. Si
   el reglamento no coincide por valor con ninguno de los cuatro conocidos,
   escribir falla con `NotationError::UnknownRuleset` (ADR 0008: "un
   `Ruleset` sin nombre conocido devuelve error al escribir por ahora").
5. `Result` — `1-0` / `0-1` / `1/2-1/2` / `*`, **derivado** de
   `Game::outcome()` si la posición final es terminal para el motor; si no
   lo es pero la partida tiene una adjudicación (`Game::set_adjudication`,
   Fase 1: derrota por jugada ilegal, tiempo, caída del agente...), el
   token del ganador adjudicado; `*` en cualquier otro caso.

**Opcionales**, si proceden, en orden alfabético:

- `Date`, `Round` — texto libre, se fijan con `Game::set_header`.
- `Score` — marcador final `"blanco:negro"` (p. ej. `"88:10"`), derivado del
  `Outcome`; solo se escribe si la partida ha terminado para el motor (una
  adjudicación no tiene marcador que escribir).
- `Termination` — una de `threshold`, `atsyrau`, `board-empty`,
  `max-plies`, derivada de `Outcome::termination` si la partida ha
  terminado para el motor; si no, pero hay adjudicación, el token de
  terminación que se le dio a `Game::set_adjudication` (texto libre por
  convención en minúsculas y kebab-case: `illegal-move`, `timeout`,
  `crash`, `adjudication`); si no hay ni una cosa ni la otra, no se escribe
  esta cabecera.
- `TimeControl` — texto libre.
- `TKFEN` — la posición inicial en TK-FEN; solo se escribe si la partida
  **no** empieza en la posición inicial estándar del reglamento.

Tras estas, cualquier otra cabecera fijada con `Game::set_header` que no
sea una de las anteriores (por ejemplo `Seed`, `Opening`, `Pair`, que usa
la arena de la Fase 1) se escribe también, en orden alfabético por clave.

`Ruleset`, `Result`, `Score` y `Termination` nunca se guardan como
metadatos libres: siempre se recalculan a partir del estado real de
`Game` (`Outcome` o, en su ausencia, `Game::adjudication()`), para que no
puedan quedar desincronizados del resultado que el propio motor calcula o
de lo que decidió la adjudicación explícita; `Game::set_header` con
cualquiera de esas cuatro claves no tiene efecto alguno al escribir.
`Event`, `White`, `Black`, `Date`, `Round`, `TimeControl` y cualquier otra
clave sí son metadatos libres (`Game::header` / `Game::set_header`).

### 3.1.1 Ficheros multipartida

Un fichero puede contener varias partidas seguidas (la arena de la Fase 1
escribe así sus `.tkn`, ADR 0010): cada partida separada de la siguiente
por una línea en blanco. `Game::from_tkn_all` las divide y lee cada una
con `Game::from_tkn`; el separador exacto no importa (basta con que una
nueva partida empiece con una cabecera `[...]` tras haber visto ya jugadas
de la partida en curso), pero el escritor siempre deja la línea en blanco.
`tk-tools tkn check` acepta estos ficheros multipartida.

### 3.2 Jugadas

Una línea por par de jugadas:

```
N. ab[x] [(k)] cd[x] [(k)]
```

- `N.`: número de jugada completa (blancas + negras), empezando en 1.
- `ab` / `cd`: notación de jugada estándar (§1), con sufijo `x` si se creó
  tuzdik.
- `(k)`: anotación de kazan opcional, piedras acumuladas por quien acaba de
  mover justo después de esa jugada. Controlado por
  `TknWriteOptions::kazan_annotations` (por defecto `true`, activo: es lo
  que usan las fuentes kazajas). El lector la valida contra la posición
  real y falla con `NotationError::KazanMismatch` si no cuadra.
- Comentarios `{...}` inmediatamente después de una jugada (y su anotación
  de kazan, si la hay) se asocian a esa jugada
  (`Game::comment` / `Game::set_comment`).
- `;` hasta el final de la línea física se ignora por completo (comentario
  de línea, tolerado al leer; el escritor nunca lo genera).
- Si la partida acaba tras la jugada de las blancas, la línea de ese par
  solo lleva la jugada blanca.

Después de la última línea de jugadas va el resultado final, en su propia
línea: `1-0`, `0-1`, `1/2-1/2` o `*`. Debe coincidir con la cabecera
`Result`; si no coincide, error `NotationError::ResultHeaderMismatch`. Si la
posición final es terminal para el motor, el resultado escrito también debe
coincidir con el `Outcome` que el motor calcula al reproducir la partida;
si no, error `NotationError::ResultMismatch` (ver §4 para la decisión sobre
qué hacer con esa inconsistencia).

### 3.3 Ejemplo real: partida corta aleatoria (semilla fija)

Generada reproduciendo `Ruleset::kazakh()` con jugadas aleatorias (semilla
`0xD0C5EED`) hasta que el motor la da por terminada; 30 jugadas completas
(60 semijugadas), termina por umbral 83:18 a favor de negras:

```
[Event "tk-core notation test suite"]
[White "random-0-w"]
[Black "random-0-b"]
[Ruleset "kazakh"]
[Result "0-1"]
[Score "18:83"]
[Termination "threshold"]

1. 19 (0) 54 (0)
2. 34 (10) 11x (3)
3. 91 (10) 92 (5)
4. 68 (10) 26 (8)
5. 92 (12) 37 (23)
6. 82 (12) 85 (25)
7. 89 (12) 89 (25)
8. 67 (12) 95 (42)
9. 67 (12) 74 (43)
10. 89 (12) 53 (52)
11. 89 (12) 89 (52)
12. 67 (12) 93 (53)
13. 43 (12) 43 (55)
14. 97 (12) 67 (56)
15. 74 (16) 31 (57)
16. 81 (16) 83 (58)
17. 67 (16) 14 (59)
18. 57 (16) 12 (59)
19. 79 (16) 45 (59)
20. 56 (16) 21 (60)
21. 38 (16) 81 (61)
22. 78 (16) 77 (64)
23. 29 (16) 78 (65)
24. 41 (18) 91 (66)
25. 45 (18) 78 (66)
26. 86 (18) 56 (77)
27. 71 (18) 13 (77)
28. 45 (18) 64 (80)
29. 89 (18) 56 (80)
30. 26 (18) 92 (83)
0-1
```

La misma partida con `TknWriteOptions { kazan_annotations: false }` omite
todos los `(k)` pero conserva el resto byte a byte (incluida `2. 34 11x`,
donde `x` marca la creación de un tuzdik).

### 3.4 Ejemplo real: fin por umbral en una sola jugada

Igual que el test `rules.rs::the_win_threshold_is_checked_before_atsyrau`:
blancas capturan y llegan a 82 en una sola jugada, empezando desde un
TK-FEN no inicial:

```
[Event "Example: threshold finish"]
[White "White"]
[Black "Black"]
[Ruleset "kazakh"]
[Result "1-0"]
[Score "82:79"]
[Termination "threshold"]
[TKFEN "0,0,0,0,0,0,0,0,2/1,0,0,0,0,0,0,0,0 80 79 - - w 1"]

1. 91 (82)
1-0
```

### 3.5 Ejemplo escrito a mano

Los comentarios `{...}` y `;` de este ejemplo están escritos a mano; las
jugadas se comprobaron con el motor para que el ejemplo sea válido (test
`a_hand_written_tkn_with_comments_parses_and_replays_correctly` en
`tests/notation.rs`):

```
[Event "Hand-written example"]
[White "Gonza"]
[Black "Claude"]
[Ruleset "kazakh"]
[Result "*"]

1. 76 (10) {the strongest opening, per the brief} 76 (10) ; both sides captured a full pit
2. 43 {comments attach to the move right before them}
*
```

## 4. Errores

`NotationError` (en `crates/tk-core/src/notation.rs`) cubre TK-FEN y TKN en
un solo tipo, con `Display` y `std::error::Error`. Selección de variantes y
cuándo aparecen (lista completa en el rustdoc del tipo):

| Situación | Variante |
| --- | --- |
| TK-FEN con un número de campos distinto de 7 | `TkfenFieldCount` |
| Falta el `/` entre filas | `MissingRowSeparator` |
| Una fila no tiene `pits_per_side` números | `WrongPitCount` |
| Un campo numérico no es un entero válido | `InvalidNumber` |
| La suma de piedras no cuadra con el reglamento | `StoneCountMismatch` |
| Índice de tuzdik fuera de rango | `TuzdikOutOfRange` |
| Tuzdik en el último hoyo prohibido | `TuzdikOnLastPit` |
| Tuzdik simétrico al del rival, prohibido | `SymmetricTuzdik` |
| Hoyo de tuzdik no vacío debiendo estarlo | `TuzdikPitNotEmpty` |
| Turno que no es `w`/`b` | `InvalidTurn` |
| Número de jugada no positivo | `InvalidMoveNumber` |
| Falta `Event`, `White`, `Black`, `Ruleset` o `Result` | `MissingHeader` |
| Cabecera que no es `[Clave "valor"]` | `MalformedHeader` |
| `[Ruleset "..."]` no reconocido, o el `Ruleset` de un `Game` no tiene nombre conocido al escribir | `UnknownRuleset` |
| Token de jugada que no es número, jugada, kazan ni comentario | `MalformedMove` |
| Jugada no legal en la posición en que aparece (incluye destino que no cuadra, ver `ParseMoveError` anidado) | `IllegalMove` |
| El marcador `N.` no coincide con el par de jugadas real | `MoveNumberMismatch` |
| `(k)` no coincide con el kazan real tras la jugada | `KazanMismatch` |
| Token de resultado que no es `1-0`/`0-1`/`1/2-1/2`/`*` | `InvalidResult` |
| La cabecera `Result` y el token final no coinciden entre sí | `ResultHeaderMismatch` |
| El resultado escrito no coincide con el `Outcome` que calcula el motor | `ResultMismatch` |
| No hay ningún token de resultado en la partida | `MissingResult` |

### Decisión: resultado inconsistente con el `Outcome`

Cuando la posición final de una partida importada **es terminal para el
motor** (`Game::outcome().is_some()`), el resultado escrito (cabecera y
token final, que ya deben coincidir entre sí) debe coincidir también con lo
que el motor calcula al reproducir la partida entera. Si no coincide, el
lector **rechaza la partida** con `NotationError::ResultMismatch` en vez de
importarla en silencio con un resultado contradictorio (test
`errors::tkn_result_inconsistent_with_the_computed_outcome` en
`tests/notation.rs`).

Si la posición final **no** es terminal para el motor (por ejemplo, una
partida detenida por tiempo o abandono, terminaciones que
`crate::position::Termination` todavía no modela — ver ADR 0008,
"time / illegal-move / crash / adjudication" son conceptos de la Fase 1,
la arena), el resultado escrito se acepta tal cual: el núcleo no tiene
manera de verificar una terminación que no conoce. Si además el token
final no es `*`, `Game::from_tkn` lo registra como una adjudicación
(`Game::adjudication`, `Game::winner`) con el token de `Termination` si lo
hay, o `"adjudication"` por defecto; una cabecera `Termination` junto a un
token `*` se ignora, porque no hay nada que adjudicar.

## 5. Herramientas

- `tk-tools tkfen <cadena> [--ruleset R]`: imprime el tablero (`Display`) y
  la lista de jugadas legales con su notación.
- `tk-tools tkn check <fichero>`: parsea y valida un `.tkn`, lo reimprime en
  forma canónica por `stdout` y sale con código 1 si no es válido.
