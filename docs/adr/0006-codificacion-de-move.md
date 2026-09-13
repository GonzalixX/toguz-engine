# ADR 0006 — `Move` de 1 byte con bit opcional para rechazar tuzdik; `MoveList` sin heap

- **Estado:** Aceptado
- **Fecha:** 2026-09-13
- **Fase:** 0

## Contexto

El brief fija `pub struct Move(u8)` como "índice del hoyo de origen, compacto". Una jugada queda totalmente determinada por el hoyo de origen **salvo** cuando `tuzdik_mandatory = false`: entonces, si la última piedra deja 3 en un hoyo rival elegible, el jugador puede crear el tuzdik o no, y son dos jugadas distintas con el mismo origen. Además la notación estándar (`76`, `36x`) incluye el hoyo de destino, que es redundante pero sirve de comprobación.

## Decisión

- `Move(u8)`: bits `0..=3` = hoyo de origen relativo al jugador que mueve (`0..P-1`); bit `4` = `DECLINE_TUZDIK` ("la última piedra cumple la condición de tuzdik y el jugador renuncia a crearlo"). Los bits 5–7 quedan a cero. `Move::NONE = 0xFF` como valor centinela.
- Con `tuzdik_mandatory = true` (valor por defecto) el bit 4 nunca se genera y `legal_moves` solo mira qué hoyos propios tienen piedras (y no son el tuzdik del rival): coste O(P) sin simular la siembra.
- Con `tuzdik_mandatory = false`, `legal_moves` simula cada siembra para saber si procede ofrecer las dos variantes. Es más caro, pero es una opción de investigación, no el camino caliente por defecto.
- `MoveList`: `[Move; 18]` + `len: u8`, en pila, sin heap. Capacidad 18 = 9 orígenes × 2 variantes.
- La notación (`76`, `36x`) se calcula a partir de `Position` + `Move` con `Position::move_to_notation`; el parser (`Position::parse_move`) acepta `ab`, `abx` y comprueba que el destino coincide con el que produce la siembra, devolviendo error si no.

## Consecuencias

- `Move` sigue siendo de 1 byte; una variante principal de 64 jugadas cabe en una línea de caché.
- El protocolo TKP y el TKN transportan la notación de dos dígitos; el sufijo `x` distingue las dos variantes cuando `tuzdik_mandatory = false` (sin `x` = jugada con bit `DECLINE_TUZDIK` cuando procedía tuzdik).
- Cambiar el significado de los bits es un cambio de contrato público de `tk-core` y exige preguntar antes (brief §8).
