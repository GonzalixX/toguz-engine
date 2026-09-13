# ADR 0009 — Contrato de agente (`Agent`, `Budget`, `AgentReport`) y `Score` en centésimas de piedra

- **Estado:** Aceptado
- **Fecha:** 2026-09-13
- **Fase:** 1

## Contexto

El brief §4.2 fija el trait `Agent` y sus tipos, y dice que la puntuación es un "margen esperado de piedras al final", no centipeones. Deja abiertos dos puntos: **dónde vive** el contrato y **qué tipo concreto** es `Score`.

Dónde vive importa por las dependencias: `tk-search` (Fase 2) implementa `Agent`, y `tk-agents` es el registro que construye agentes de `tk-search` por nombre. Si el trait estuviera en `tk-agents`, habría un ciclo `tk-agents` → `tk-search` → `tk-agents`.

## Opciones

1. `tk_core::agent`: el trait junto a los tipos que usa (`Position`, `Ruleset`, `Move`). El brief lo define en §4 "contratos clave" al lado del contrato de `tk-core`.
2. Crate `tk-agent` (singular) solo con el trait. Un crate más para tres tipos y un trait.
3. En `tk-eval`. Semánticamente forzado: la evaluación no tiene por qué saber qué es un agente.

Para `Score`: (a) `i16` en piedras enteras — insuficiente para pesos fraccionarios de la evaluación; (b) `f32` — sin orden total, comparaciones incómodas en búsqueda y tablas de transposición; (c) `i16` en centésimas de piedra — orden total, cabe en la entrada de una tabla de transposición, ±162 piedras = ±16.200 con margen hasta ±32.767 para valores centinela.

## Decisión

- Nuevo módulo público `tk_core::agent` con `Score`, `Budget`, `AgentReport` y `Agent`. `tk-core` sigue sin lógica de IA: el módulo son definiciones, sin implementaciones de agentes. Es una **adición** al contrato público, no un cambio.
- `pub struct Score(i16)`: centésimas de piedra desde el punto de vista del que mueve. `Score::from_stones(i16)`, `Score::stones() -> f32`, `Score::ZERO`, aritmética y negación **saturantes**. Rango reservado: `Score::MAX_MARGIN = 16_200`; valores por encima quedan para centinelas de búsqueda (`INFINITE`, "sin valor") que definirá `tk-search` en su ADR.
- `Budget { time: Option<Duration>, nodes: Option<u64>, depth: Option<u8> }`, `Default` = ilimitado; el agente debe respetar el más restrictivo de los límites presentes.
- `AgentReport { best_move, score, pv, nodes, depth }` como en el brief. Para agentes triviales `pv = [best_move]`, `depth = 1` o `0`.
- `trait Agent: Send { name, new_game(&Ruleset), choose(&Position, Budget) -> AgentReport }`. `choose` recibe la `Position` sola: el juego no tiene regla de repetición (ADR 0005), así que no hace falta historial. Se llama solo en posiciones no terminales con al menos una jugada legal; devolver una jugada ilegal es una falta que el árbitro sanciona (ADR 0010).

## Consecuencias

- `tk-search`, `tk-agents`, `tk-arena`, `tk-protocol` dependen solo de `tk-core` para hablar entre sí.
- Un `Score` de `+300` se lee "el que mueve espera acabar 3 piedras por encima". Las tablas de finales (Fase 3) devuelven el margen exacto en la misma unidad.
- Cambiar la unidad o el ancho de `Score`, o la firma de `choose`, es un cambio de contrato público de `tk-core` y exige preguntar antes (brief §8).
