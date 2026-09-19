# Registro de cambios

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/).
Este proyecto se organiza por fases cerradas (`docs/plans/fase-N.md`), no por
versiones semánticas — cada entrada resume el cierre de una fase, con la
referencia a su plan y a las cifras de `experiments/ELO.md`.

## [Unreleased]

Retirada de la opción TKP `Threads` de `tk-engine` (un `setoption name
Threads` ahora responde "unknown option"); el servidor de `tk-play serve`
limita cuerpo (1 MiB), cabeceras (64, 8 KiB por línea) y rechaza con 403 los
`POST` con `Origin` ajeno; la clave `gonzaColor` del `.session.json` y la
cabecera `[White "Gonza"]` de un `.tkn` pasan a `humanColor` — sin
retrocompatibilidad: las claves y cabeceras antiguas ya no se leen, y los
dos ficheros versionados de la partida contra TogyzQumalaq Pro
(`experiments/results/manual/2026-09-18_vs-togyzqumalaq-pro.session.json` y
el `.tkn` correspondiente) se migraron al formato nuevo en esta misma rama;
el nombre por defecto de `tk-play play --name` pasa de `Gonza` a `Jugador`;
el perfil `release` ya no lleva `debug = 1` (hay un perfil `profiling` para
eso); `rust-toolchain.toml` fija 1.98.1; CRC-32 y `splitmix64` viven en
`tk_core::checksum` y `tk_core::rng`.

## Fase 7 — Ciclo de medición y campaña de autojuego — 2026-09-18

Protocolo de medición reproducible (P7-SPRT, ADR 0019) para separar cribado
rápido de decisión publicable, y una campaña de autojuego de ocho
generaciones sobre `az` con diversidad de apertura y temperatura. Los ocho
criterios de aceptación (C1-C8) se cumplen y se miden, no se suponen. Red
campeona `az-p7-gen6`: gana a `az-gen7` por +162,3 Elo y a
`ab-nnue:nnue=nnue-v3.safetensors` por +131,6 Elo, ambas a N fijo sin
`--sprt`. Detalle en `docs/plans/fase-7.md` §Closing.

## Fase 6 — Consolidación competitiva — 2026-09-18

Última fase del brief (`PROJECT_BRIEF.md` §5 no define ninguna posterior).
Libro de aperturas (`tk-book`), gestión de tiempo, tablas de finales del
juego real y una interfaz para jugar y analizar (`bins/tk-play`, con tablero
web). De los seis criterios de aceptación, cuatro se cumplen con margen
(motor TKP sin pérdida de fuerza, con una anomalía de signo sin explicar del
todo; cero faltas por tiempo; tablas del juego real generadas y verificadas;
libro que gana por SPRT tras corregir un bug de raíz), uno no se cumple (el
gestor de tiempo adaptativo no gana por SPRT y se revierte al trivial) y uno
queda incompleto por límites de la plataforma externa usada como ancla
manual. Detalle en `docs/plans/fase-6.md` §Closing.

## Fase 5 — Agentes neuronales por autojuego — 2026-09-17

Línea base MCTS/UCT, crate `tk-net` (inferencia ONNX), agente Gumbel
AlphaZero (`az`), autojuego en Rust (`bins/tk-selfplay`) y entrenamiento de
la red de política/valor/margen (`python/az`). Único criterio de aceptación
cumplido: `az` gana a `ab-nnue` a igualdad de tiempo real por SPRT
(+97,1 Elo). Red campeona `az-gen7`, generación 7 de una campaña de 12
generaciones (gen 4 a 15). Detalle en `docs/plans/fase-5.md` §Closing.

## Fase 4 — NNUE — 2026-09-16

Codificación de entrada, dataset etiquetado y cuantización entera
(`tk-nnue`), entrenamiento en PyTorch (`python/nnue`) y agente `ab-nnue`.
Único criterio de aceptación cumplido: `ab-nnue` gana a `ab-classic` por
SPRT con `elo1 = 20` (+194,3 Elo). Detalle en `docs/plans/fase-4.md`
§Closing.

## Fase 3 — Tablas de finales por análisis retrógrado — 2026-09-16

Índice canónico, motor de punto fijo y formato de fichero de tablas de
finales (`tk-tablebase`, `bins/tk-tbgen`), con sonda opcional integrada en
`tk-search`. Bestemshi resuelto y verificado por dos métodos independientes
para 21 de sus 51 capas (`s = 0..20`); la sonda mide +263,4 Elo por SPRT.
Kozdatu y el juego real quedaron solo medidos, no generados (retomado en
parte por la Fase 6).
Detalle en `docs/plans/fase-3.md` §Closing.

## Fase 2 — Motor clásico de búsqueda — 2026-09-14

PVS fail-soft con profundización iterativa y MTD(f) alternativo
(`tk-search`), evaluación por rasgos lineales ajustada por Texel/SPSA
(`tk-eval`), protocolo TKP (`tk-protocol`, `bins/tk-engine`) y agente `ab`.
Los cinco criterios de aceptación del brief se cumplen; el criterio de ancla
externa se sustituyó por un motor AlphaZero de terceros vía puente TKP, al
no existir un motor de referencia real para `togyzkumalak`. Detalle en
`docs/plans/fase-2.md` §Closing.

## Fase 1 — Arena y agentes base — 2026-09-13

Evaluación mínima, agentes `random`/`greedy-capture`/`greedy-eval`, árbitro
y torneos con estadística Elo/SPRT (`tk-eval`, `tk-agents`, `tk-arena`,
`tk-arena-cli`). `greedy-capture` supera a `random` con +647,4 Elo por SPRT.
Detalle en `docs/plans/fase-1.md`.

## Fase 0 — Núcleo de reglas — 2026-09-13

`tk-core`: tablero, movimientos, hashing Zobrist incremental, notación
TK-FEN/TKN y perft. Perft 1-11 exacto en los cuatro reglamentos y más de
20 M `make`/`unmake` por segundo, los siete criterios de aceptación
cumplidos. Detalle en `docs/plans/fase-0.md`.
