# ADR 0004 — Clave Zobrist: qué se hashea, tablas generadas en compilación, actualización incremental

- **Estado:** Aceptado
- **Fecha:** 2026-09-13
- **Fase:** 0

## Contexto

La clave se usará en la tabla de transposición (Fase 2), en la detección de repeticiones y como identificador de posición en la arena. El brief exige actualización incremental con test contra el recálculo completo. Particularidad del juego: una siembra cambia hasta 18 hoyos, así que la actualización incremental cuesta casi lo mismo que recalcular; aun así la mantenemos porque el coste marginal dentro del bucle de siembra es un XOR por piedra y garantiza que la clave nunca se desincroniza.

## Qué entra en la clave

| Componente | Entradas de tabla | Comentario |
| --- | --- | --- |
| Piedras en cada hoyo | `18 × 163` | Una entrada por (hoyo, número de piedras `0..=162`). Se XORea la entrada vieja y la nueva cuando cambia un hoyo. |
| Kazanes | `2 × 163` | Por color y cantidad. Dos posiciones con el mismo tablero y distinto reparto de kazanes son posiciones distintas para la búsqueda. |
| Tuzdiks | `2 × 10` | Por propietario y hoyo (`0` = ninguno). |
| Turno | `1` | XOR cuando mueve el negro. |
| `ply` | — | **No** se hashea: dos posiciones iguales alcanzadas en distinto número de jugadas son la misma posición. |

Total ≈ 3.300 valores de 64 bits (26 KB), residentes en `.rodata`.

## Generación de las tablas

`const fn` con un generador SplitMix64 y semilla fija, evaluada en compilación en un `static`. Ventajas: cero dependencias, sin inicialización perezosa en el camino caliente, misma clave en todas las máquinas y compilaciones (necesario para que las tablas de finales y los libros guardados en disco sean portables).

## Decisión

- `Position::key` se mantiene incrementalmente en `make_move` (hoyos tocados por la siembra, captura, tuzdik, kazanes y turno).
- `Position::compute_key()` recalcula desde cero; los tests comprueban `key == compute_key()` tras cada jugada del fuzzing.
- Se expone también `board_key()` (hoyos + tuzdiks + turno, sin kazanes) para uso futuro de las tablas de finales, donde el valor posicional es independiente de las piedras ya capturadas (brief §5 Fase 3). No se usa en Fase 0.

## Consecuencias

- Cambiar la semilla o el orden de las tablas invalida cualquier fichero binario que contenga claves. La semilla y el orden se consideran parte del formato y se versionan.
- 26 KB de tablas compiten por la caché L1 con el resto del motor; si el benchmark lo señala, se puede reducir el rango de cantidades hasheadas (p. ej., `0..=63` con desbordamiento por módulo) a costa de más colisiones. No se hace sin medirlo.
