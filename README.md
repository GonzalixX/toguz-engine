# Toguz Korgooly

Motor de reglas, búsqueda y aprendizaje para Toguz Korgool (kirguís) /
Togyzqumalaq (kazajo), un juego de mesa tradicional centroasiático de la
familia mancala.

## Sobre el juego

Se juega en un tablero de dos filas de 9 hoyos ("otau") más dos depósitos
("kazan"), con semillas o piedrecillas ("kumalak"/"korgool"). Cada jugador
vacía uno de sus hoyos y siembra sus piedras una a una en sentido
antihorario; capturar piedras rivales y crear un "tuzdik" (hoyo sagrado que
recoge piedras cada turno) son las dos formas de anotar. Gana quien reúna
**82 piedras o más de las 162** en juego (81–81 es tablas). El proyecto
implementa también dos variantes reducidas, `kozdatu` (7×7) y `bestemshi`
(5×5, sin tuzdik, resoluble por completo).

Reglas tal como están implementadas, con sus opciones de configuración:
[`docs/rules-kazakh.md`](docs/rules-kazakh.md),
[`docs/rules-kyrgyz.md`](docs/rules-kyrgyz.md). Dudas de reglas sin cerrar
(implementación por defecto documentada, resolución pendiente de las
federaciones): [`docs/rules-open-questions.md`](docs/rules-open-questions.md).

## Dirección del proyecto

Objetivo: el **motor abierto más fuerte del mundo** para este juego, con
vista a los Juegos Mundiales Nómadas de Kazán (2028). Visión completa,
decisiones ya tomadas y plan por fases en [`PROJECT_BRIEF.md`](PROJECT_BRIEF.md).

Principios que explican cómo se trabaja aquí:

- Núcleo en Rust, sin dependencias pesadas y sin `unsafe` salvo un punto
  caliente medido y justificado con `criterion`.
- Python solo para entrenar redes (PyTorch); el núcleo, la búsqueda, las
  tablas de finales y el autojuego son Rust.
- Nada se optimiza sin medir antes con `criterion`; ninguna mejora de fuerza
  entra sin pasar un SPRT contra la versión de referencia.
- Una decisión de diseño relevante = un ADR en `docs/adr/`. Los ADR no se
  reescriben: se les añaden addenda fechados.

## Fases

| Fase | Qué construye | Estado | Plan |
| --- | --- | --- | --- |
| 0 | Núcleo de reglas (`tk-core`): tablero, movimientos, Zobrist, TK-FEN/TKN, perft | Cerrada (2026-09-13) | [`docs/plans/fase-0.md`](docs/plans/fase-0.md) |
| 1 | Arena y agentes base (`tk-eval`, `tk-agents`, `tk-arena`, `tk-arena-cli`): `random`, `greedy-capture`, `greedy-eval` | Cerrada (2026-09-13) | [`docs/plans/fase-1.md`](docs/plans/fase-1.md) |
| 2 | Motor clásico de búsqueda (`tk-search` PVS/MTD(f), `tk-eval` por rasgos, protocolo TKP, `tk-engine`, agente `ab`) | Cerrada (2026-09-14) | [`docs/plans/fase-2.md`](docs/plans/fase-2.md) |
| 3 | Tablas de finales por análisis retrógrado (`tk-tablebase`, `tk-tbgen`) | Cerrada (2026-09-16) | [`docs/plans/fase-3.md`](docs/plans/fase-3.md) |
| 4 | NNUE (`tk-nnue`, `python/nnue`, agente `ab-nnue`) | Cerrada (2026-09-16) | [`docs/plans/fase-4.md`](docs/plans/fase-4.md) |
| 5 | Agentes neuronales por autojuego: línea base MCTS/UCT, crate `tk-net` (inferencia ONNX), agente Gumbel AlphaZero (`az`), autojuego (`bins/tk-selfplay`), entrenamiento de la red de política/valor/margen | **En curso** | [`docs/plans/fase-5.md`](docs/plans/fase-5.md) (estado paso a paso) |
| 6 | Consolidación competitiva: libro de aperturas, ajuste a controles de tiempo oficiales, interfaz de usuario | No empezada | `PROJECT_BRIEF.md` §5 |

## Criterios de aceptación y resultados

Una fila por fase ya cerrada; criterio del brief §5 y resultado medido.
Detalle y comandos de reproducción en `experiments/ELO.md` y en el §Cierre
de cada plan.

| Fase | Criterio (brief §5) | Resultado |
| --- | --- | --- |
| 0 | Perft 1–11 exacto, invariantes de conservación e ida/vuelta, TK-FEN/TKN, > 20 M `make`/`unmake`/s | Los siete criterios cumplidos; **45,4–68,6 M** `make`/`unmake`/s ([`benches/RESULTS.md`](benches/RESULTS.md)) |
| 1 | `greedy-capture` > `random` con Elo significativo e IC; 10.000 partidas sin fugas | **+647,4 Elo** [+615,7, +685,8], 2000 pares; ≈212.000 partidas/s |
| 2 | Resuelve Bestemshi; > 400 Elo sobre `greedy-eval`; Elo medible por profundidad; > 2 M nodos/s; gana a un ancla externa | Bestemshi no resuelto por búsqueda directa (resuelto en la Fase 3); `ab:depth=4` **+602,4 Elo** [+563,1, +652,2] sobre `greedy-eval`; escalera `depth=2..8` positiva en los siete escalones; 7,8–12,2 M nodos/s; ancla externa superada (ver nota) |
| 3 | Bestemshi resuelto y contrastado con búsqueda exhaustiva independiente; sonda con Elo por SPRT; formato de fichero documentado | `s = 0..20` de 51 capas, 9.406/9.406 muestras verificadas por dos métodos; sonda **+263,4 Elo** [+226,8, +305,8]; [`docs/tablebase-format.md`](docs/tablebase-format.md) |
| 4 | `ab-nnue` gana a `ab-classic` por SPRT con `elo1 = 20` | **+194,3 Elo** [+160,9, +231,4], `--tc nodes=5000`, veredicto H1 |

**Nota sobre el criterio 5 de la Fase 2 (ancla externa), desviación
aprobada:** Fairy-Stockfish no implementa `togyzkumalak`; el ancla real es
el motor AlphaZero de terceros vía `python/alphazero-bridge/`. `ab` lo
supera en los tres controles de tiempo medidos. Historia completa en
[`docs/plans/fase-2.md`](docs/plans/fase-2.md) §Cierre y §Desviaciones, y en
[`experiments/ELO.md`](experiments/ELO.md).

## Cómo empezar

Rust estable vía `rustup` (`rust-toolchain.toml` fija el canal `stable` +
`rustfmt`/`clippy`); [`uv`](https://docs.astral.sh/uv/) para los proyectos
de `python/` (entrenamiento y puente AlphaZero).

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --message-format=short -- -D warnings
cargo test --workspace --quiet
cargo bench --workspace --no-run
cargo build --release -p tk-tools -p tk-arena-cli -p tk-engine -p tk-tbgen
```

Los cuatro primeros son exactamente lo que ejecuta la CI, y todo commit
debe pasarlos; el quinto solo hace falta para los comandos que necesitan
binarios en release (perft profundo, torneos, generación de tablas). Los
tests lentos (perft 9-11, fuzzing completo) van aparte, con
`cargo test --workspace -- --ignored`. Manual completo de subcomandos,
opciones y ejemplos de cada binario: [`docs/cli.md`](docs/cli.md).

Ya se puede jugar una partida contra el motor y analizar una partida propia
ya jugada con `bins/tk-play` (`tk-play play`/`tk-play analyse`); ver
[`docs/cli.md`](docs/cli.md#tk-play-jugar-y-analizar-partidas-propias).

## Estructura del repositorio

```
toguz/
├── PROJECT_BRIEF.md      # visión, decisiones y plan por fases
├── crates/
│   ├── tk-core/          # reglas, tablero, movimientos, Zobrist, TK-FEN/TKN, perft
│   ├── tk-eval/          # evaluación por rasgos lineales, pesos desde YAML
│   ├── tk-search/        # PVS/MTD(f), TT, ordenación, MCTS/PUCT/Gumbel (mcts)
│   ├── tk-agents/        # agentes y fábrica por nombre (random, greedy-*, ab, uct, az)
│   ├── tk-arena/         # árbitro, torneos, estadística, informes
│   ├── tk-protocol/      # protocolo TKP: mensajes, servidor, ProcessAgent
│   ├── tk-tablebase/     # tablas de finales por análisis retrógrado
│   ├── tk-nnue/          # codificación de entrada y dataset NNUE
│   ├── tk-net/           # inferencia ONNX de la red de política/valor/margen
│   └── tk-book/          # libro de aperturas: formato binario e índice por Zobrist
├── bins/
│   ├── tk-tools/         # perft, tkfen, tkn check, solve, dataset, tablebase-stats, nnue-dataset, book
│   ├── tk-arena-cli/     # match, round-robin, gauntlet, SPRT
│   ├── tk-engine/        # motor TKP: tk-search + tk-eval, o el agente az con NetFile
│   ├── tk-tbgen/         # generación offline de tablas de finales
│   ├── tk-selfplay/      # autojuego paralelo para el entrenamiento por Gumbel AlphaZero
│   └── tk-play/          # jugar contra el motor y analizar partidas propias
├── python/
│   ├── alphazero-bridge/ # puente TKP hacia el motor AlphaZero de terceros (ancla externa)
│   ├── nnue/             # entrenamiento de la red NNUE
│   └── tuning/           # ajuste automático de pesos de tk-eval (Texel, SPSA)
├── tests/, benches/       # paquetes tk-tests y tk-benches
├── experiments/           # ELO.md (escalera) y results/ (JSON/TKN de la arena)
└── docs/                  # ver tabla siguiente
```

Detalle por crate, actualizado a cada fase: [`docs/architecture.md`](docs/architecture.md).

## Dónde está documentado qué

| Documento | Contenido |
| --- | --- |
| [`PROJECT_BRIEF.md`](PROJECT_BRIEF.md) | Visión completa, decisiones ya tomadas, plan por fases con criterios de aceptación |
| [`docs/adr/`](docs/adr/README.md) | Decisiones de diseño, una por fichero, con addenda fechados |
| [`docs/architecture.md`](docs/architecture.md) | Arquitectura por crate, al día |
| [`docs/plans/`](docs/plans) | Plan y cierre de cada fase (`fase-N.md`) |
| [`docs/cli.md`](docs/cli.md) | Uso de la línea de comandos: subcomandos, opciones, ejemplos |
| [`docs/tkp-protocol.md`](docs/tkp-protocol.md) | Protocolo TKP (motores externos, `tk-engine`) |
| [`docs/notation.md`](docs/notation.md) | Notación TK-FEN y TKN |
| [`docs/tablebase-format.md`](docs/tablebase-format.md) | Formato de fichero de las tablas de finales |
| [`docs/nnue-encoding.md`](docs/nnue-encoding.md) | Codificación de entrada NNUE |
| [`docs/evaluation-features.md`](docs/evaluation-features.md) | Rasgos y pesos de la evaluación clásica |
| [`experiments/ELO.md`](experiments/ELO.md) | Escalera de Elo, viva, con cada resultado de SPRT |
| [`CLAUDE.md`](CLAUDE.md) | Comandos y arquitectura de alto nivel para trabajar en el repositorio |
