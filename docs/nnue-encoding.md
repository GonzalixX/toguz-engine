# Codificación de entrada de NNUE (Fase 4, Paso 2)

Especifica el vector de entrada que produce `tk_nnue::encoding` a partir de una `(Position, Ruleset)`. Implementación única (ADR 0015 D1): la usan tanto el generador de datasets (`bins/tk-tools nnue-dataset`, Paso 1) como la inferencia (`tk_nnue::quant::QuantizedNetwork`, Paso 4). Python nunca la reimplementa — el dataset ya lleva estos vectores calculados.

## Canonicalización: relativa a quien mueve, no blanco/negro absoluto

Todas las filas, kazanes y tuzdiks se ordenan **"nosotros" (`pos.side()`) primero, "rival" después**, igual que `tk_eval::evaluate` calcula cada rasgo como `f(nosotros) − f(rival)` (antisimétrico, `docs/architecture.md` §`tk-eval`). Esto evita duplicar el espacio de entrada por color (una posición y su reflejo con el turno intercambiado producen el vector con las dos mitades cruzadas, no dos vectores distintos que la red tenga que aprender por separado) y hace que la salida de la red case directamente con el `Score` que espera `tk-search::negamax` (margen desde el punto de vista de quien mueve, sin conversión de signo en la frontera).

## Ancho fijo, independiente del reglamento

El vector usa siempre `P = tk_core::MAX_PITS_PER_SIDE = 9` hoyos por fila (18 en total), igual que `tk-core` reserva `MAX_PITS` en `Position` y deja a cero los hoyos que un reglamento reducido no usa. Bestemshi (`P_real = 5`) y Kozdatu (`P_real = 7`) dejan sus hoyos `P_real..9` a cero **y marcados como inexistentes** (plano `in_row`, más abajo) — así una misma arquitectura de red sirve para los cuatro reglamentos sin ambigüedad entre "hoyo vacío real" y "hoyo que no existe en este reglamento".

Orden de los 18 hoyos canónicos: índices `0..9` = fila propia (`row_base(rs, us) + 0..P_real`, resto a cero), índices `9..18` = fila rival, en el mismo sentido de sembrado que usa `tk-core` (no se invierte nada dentro de una fila — no hay simetría especular válida, ver ADR 0014 addendum "simetría de turno no aprovechada").

## Rasgos por hoyo (11 por hoyo canónico, 18 hoyos → 198 valores)

Para cada hoyo canónico `i` (con `n = pits(i)` piedras, `0` si `i` está fuera de `0..P_real` de su fila):

1. **Conteo normalizado** (1 valor): `n as f32 / rs.total_stones() as f32`.
2. **Un-hot por tramos** (8 valores): índice `bin(n) = min(n, 7)` a `1.0`, resto a `0.0`. `bin = 7` significa "7 piedras o más". Los tramos bajos son exactos (no agrupados) porque es ahí donde la paridad decide capturas.
3. **Paridad explícita** (1 valor): `1.0` si `n` es impar, `0.0` si es par (incluye `n = 0`, par). Redundante con el un-hot a propósito — el brief pide dársela "masticada", no confiar en que la red la infiera de los tramos.
4. **`in_row`** (1 valor): `1.0` si el hoyo existe en este reglamento (`i mod 9 < rs.pits_per_side`), `0.0` si es relleno de un reglamento reducido.

## Tuzdiks (2 × 18 = 36 valores)

Dos máscaras sobre los mismos 18 hoyos canónicos: `us_tuzdik_mask[i] = 1.0` si el hoyo `i` es el tuzdik de "nosotros" (siempre cae en la mitad `9..18`, la fila rival); `rival_tuzdik_mask[i] = 1.0` si es el tuzdik del rival (siempre en `0..9`). Como máximo un `1.0` por máscara (un jugador crea a lo sumo un tuzdik en toda la partida). Ambas máscaras son todo ceros en Bestemshi (`tuzdik_enabled = false`).

## Kazanes (2 valores)

`us_kazan = pos.kazan(us) as f32 / rs.total_stones() as f32`, `rival_kazan` análogo.

## Turno (1 valor)

`is_white_to_move = 1.0` si `pos.side() == Color::White`, si no `0.0`. El brief pide explícitamente un plano de turno; con la canonicalización de arriba la red no lo necesita para saber de quién es la ventaja (eso ya está en qué fila es "nosotros"), pero se incluye igualmente por si existe alguna asimetría de tempo ligada al color absoluto que valga la pena dejar disponible.

## Total

`198 (hoyos) + 36 (tuzdiks) + 2 (kazanes) + 1 (turno) = 237` valores `f32`, orden fijo: hoyos (hoyo 0 → sus 11 rasgos, hoyo 1 → sus 11 rasgos, ..., hoyo 17), luego `us_tuzdik_mask` (18), luego `rival_tuzdik_mask` (18), luego `us_kazan`, `rival_kazan`, `is_white_to_move`.

## Verificación exigida (Paso 2)

- Test de ida y vuelta: para un conjunto de posiciones de pizarra (inicial de cada reglamento, posiciones con tuzdik, posiciones cerca del atsyrau), el vector debe reproducir a mano los valores esperados componente a componente — no solo "no revienta".
- Invariante: la suma de conteos normalizados de una fila más el kazan normalizado de ese lado es consistente con `Position::conserves_stones`.
- Bestemshi: las 36 posiciones de tuzdik y el `in_row` de los hoyos `5..9`/`14..18` deben salir siempre a cero.
- Reflejo de turno: codificar la misma posición física una vez con blancas a mover y otra con negras a mover (dos `Position` distintas, no una mutación) debe dar el vector con las dos mitades de hoyos, tuzdiks y kazanes exactamente intercambiadas, y solo el valor de `is_white_to_move` distinto.
