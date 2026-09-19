# ADR 0002 — El reglamento es un valor en tiempo de ejecución, no un parámetro de tipo

- **Estado:** Aceptado
- **Fecha:** 2026-09-13
- **Fase:** 0

## Contexto

Hay cuatro reglamentos (togyzqumalaq, toguz korgool, kozdatu, bestemshi) con distinto número de hoyos (9/7/5), piedras iniciales y activación del tuzdik, además de opciones `[VERIFICAR]` que deben poder cambiarse por configuración. Todo el motor, la arena, las tablas de finales y las redes tienen que funcionar con cualquiera de ellos.

## Opciones consideradas

1. **Genéricos constantes** (`Position<const P: usize>`): tamaño de tablero conocido en compilación, módulos y bucles desenrollables, máximo rendimiento. Coste: todo el código aguas arriba (agentes, protocolo, PyO3, arena) se vuelve genérico o necesita un `enum` de despacho por variante; y las opciones booleanas del reglamento seguirían siendo de ejecución igualmente.
2. **`Ruleset` como valor**, pasado por referencia (`&Ruleset`) a cada operación, con `Position` de capacidad fija para el tablero mayor (9 hoyos por lado, 18 en total). Es el contrato que fija el brief (§4.1).
3. **Objeto de rasgo** (`dyn Ruleset`) con despacho dinámico: flexible pero con llamada indirecta en el camino caliente y sin ganar nada sobre la opción 2.

## Decisión

Opción 2. `Ruleset` es una `struct` `Copy` con exactamente los campos del brief más los derivados (`total_stones()`, `win_threshold()`), y constructores con nombre: `Ruleset::kazakh()`, `kyrgyz()`, `kozdatu()`, `bestemshi()`, `by_name(&str)`. `Position` guarda `[u8; 18]` y usa `rs.pits_per_side` para saber cuántos hoyos están activos.

## Consecuencias

- Un único camino de código para las cuatro variantes; los tests de invariantes corren sobre todas.
- La siembra usa aritmética con `2 * pits_per_side` en ejecución. Si el benchmark de la Fase 0 no alcanza los 20 M make/unmake por segundo, la primera optimización a medir es monomorfizar la siembra internamente (`fn sow<const N: usize>`) manteniendo la API pública sin genéricos.
- `Position` no conoce su reglamento: es responsabilidad del llamador pasar siempre el mismo `&Ruleset`. En modo depuración se comprueba la invariante de conservación (`suma = initial_stones * 2 * pits_per_side`) tras cada jugada, lo que detecta una mezcla accidental de reglamentos.

## Addendum (2026-09-19) — el único objetivo de entrenamiento y medición es `kazakh`

El reglamento sigue siendo un valor en tiempo de ejecución tal como decide
esta ADR: nada de esto lo reabre. Lo que se fija ahora, en ADR 0021 D6, es
una política de proyecto ajena al diseño de `Ruleset`: las campañas de
entrenamiento y medición de fuerza tienen como único objetivo el reglamento
`kazakh`. `Ruleset::kyrgyz()` sigue disponible en `tk-core` para perft y
tests, sin cambios; simplemente no es destino de ninguna campaña de
autojuego o medición. Detalle y motivo en
`docs/adr/0021-convenciones-de-documentacion-y-repositorio.md`.
