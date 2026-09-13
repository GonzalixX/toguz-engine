# ADR 0003 — `Position` compacta (33 bytes) y `Undo` como instantánea completa

- **Estado:** Aceptado
- **Fecha:** 2026-09-13
- **Fase:** 0

## Contexto

El brief exige `make_move`/`unmake_move` sin asignación de memoria, `Position` ≤ 48 bytes y restauración bit a bit (incluida la clave Zobrist) comprobada por fuzzing. Una siembra modifica hasta 18 hoyos, dos kazanes, posiblemente un tuzdik y la clave: un "undo por deltas" tendría que registrar casi todo el estado de todos modos.

## Disposición de `Position`

| Campo | Tipo | Bytes | Notas |
| --- | --- | --- | --- |
| `pits` | `[u8; 18]` | 18 | Índice absoluto en orden de siembra: hoyos del blanco `0..P-1`, del negro `P..2P-1`. Máximo teórico 162 por hoyo, cabe en `u8`. |
| `kazan` | `[u8; 2]` | 2 | Por color. |
| `tuzdik` | `[u8; 2]` | 2 | Por propietario: `0` = sin tuzdik; `k` en `1..=P` = el tuzdik del jugador está en el hoyo `k` (numeración 1-based) de la fila **del rival**. |
| `side` | `u8` (`Color`) | 1 | Jugador al que le toca mover. |
| `ply` | `u16` | 2 | Semijugadas jugadas desde el inicio de la partida. |
| `key` | `u64` | 8 | Clave Zobrist (ADR 0004). |

Total 33 bytes; con alineación de 8 ocupa 40. Es `Copy`, `Eq`, `Hash`.

## Opciones para `Undo`

1. **Deltas**: guardar la lista de hoyos modificados y sus valores anteriores. Tamaño variable (hasta 18 pares), más lógica, más ramas.
2. **Instantánea**: `Undo` contiene la `Position` completa anterior; `unmake_move` es una asignación de 40 bytes.

## Decisión

Opción 2. `pub struct Undo(Position)`; `unmake_move(&mut self, u: Undo)` hace `*self = u.0`. La restauración bit a bit queda garantizada por construcción, y el test de fuzzing de 10⁶ posiciones pasa a comprobar que `make_move` no corrompe nada y que la clave incremental coincide con la recalculada.

## Consecuencias

- Coste de `make_move` ≈ copia de 40 bytes + siembra; `unmake` ≈ copia de 40 bytes. Es el mínimo posible para este tamaño de estado.
- Una pila de búsqueda de profundidad 64 ocupa 2,5 KB de `Undo`: irrelevante.
- Si más adelante `Position` creciera (p. ej., historia para repeticiones), este ADR debe revisarse. La historia **no** va en `Position`: va en `Game` (ADR 0005).
