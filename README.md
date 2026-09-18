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
| 5 | Agentes neuronales por autojuego: línea base MCTS/UCT, crate `tk-net` (inferencia ONNX), agente Gumbel AlphaZero (`az`), autojuego (`bins/tk-selfplay`), entrenamiento de la red de política/valor/margen (`python/az`) | Cerrada (2026-09-17) | [`docs/plans/fase-5.md`](docs/plans/fase-5.md) |
| 6 | Consolidación competitiva: libro de aperturas (`tk-book`), gestión de tiempo, tablas de finales del juego real, interfaz de usuario (`bins/tk-play`) | Cerrada (2026-09-18) | [`docs/plans/fase-6.md`](docs/plans/fase-6.md) |

La Fase 6 es la última que define `PROJECT_BRIEF.md` §5; no hay una Fase 7
planeada.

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
| 5 | `az` gana a `ab-nnue` por SPRT con `elo1 = 20`, a igualdad de reloj (coste de inferencia incluido) | **+97,1 Elo** [+65,2, +130,8], 200 pares a `movetime=100`, veredicto H1. Red campeona `az-gen7`, generación 7 de una campaña de 15 |
| 6 | Seis criterios: motor TKP sin pérdida de fuerza; cero faltas por tiempo; tablas de finales del juego real; libro de aperturas gana por SPRT; interfaz para jugar y analizar; ancla externa manual | Cinco de seis cumplidos. Libro **+372,2 Elo** [+326,9, +429,4] por SPRT; cero faltas por tiempo en 1600 partidas (el gestor de tiempo adaptativo nuevo, medido aparte, no ganó por SPRT al trivial — **−2,2 Elo** [−23,0, +18,6], sin decisión — y se revirtió a `ClockManager::Trivial` por defecto, pero el criterio de cero faltas se cumple igual); tablas `kazakh` `s = 0..7` generadas y verificadas por tres métodos; interfaz entregada (`bins/tk-play`, tablero web incluido). **No cumplido**: el ancla externa manual (ninguna plataforma accesible permitía el enfrentamiento en condiciones válidas) |

**Nota sobre el criterio 5 de la Fase 2 (ancla externa), desviación
aprobada:** Fairy-Stockfish no implementa `togyzkumalak`; el ancla real es
el motor AlphaZero de terceros vía `python/alphazero-bridge/`. `ab` lo
supera en los tres controles de tiempo medidos. Historia completa en
[`docs/plans/fase-2.md`](docs/plans/fase-2.md) §Cierre y §Desviaciones, y en
[`experiments/ELO.md`](experiments/ELO.md).

## Cierre del proyecto: el campeón completo

Al cerrar la Fase 6 se midió, por primera vez todo junto, al agente
campeón —red Gumbel AlphaZero `az-gen7` + sonda de tabla de finales del
juego real + libro de aperturas— contra los seis agentes del proyecto y
contra el ancla externa, en un gauntlet con SPRT (`elo1 = 20`) a
`movetime=100`. Gana a los siete rivales **sin excepción**, con
**+350,3 Elo** [+307,6, +402,8] sobre la red pelada (sin libro ni tablas) y
**+707,5 Elo** sobre el motor AlphaZero de terceros que sirve de ancla
externa, y **cero faltas** (`illegal-move`/`timeout`/`crash`) en las 2800
partidas del gauntlet. Detalle completo en
[`experiments/ELO.md`](experiments/ELO.md) §"Fase 6 — Cierre".

Dos matices honestos sobre esta medición: se hizo enteramente a
`movetime=100`, sin barrer otros controles de reloj como sí se hizo en la
Fase 5; y no separa cuánto del +350,3 Elo pone el libro y cuánto la sonda
de tablas de finales (medidos por separado, el libro solo ya daba +372,2
Elo, y la sonda sola no llegó a un efecto significativo).

### De dónde sale esa red

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/img/az-campana-elo-dark.svg">
  <img alt="Elo de cada generación de la campaña de autojuego contra el ancla fija ab-nnue, con intervalo de confianza del 95 %. La red de partida está en -154,1; el bucle cruza el cero en la primera vuelta y se queda arriba. az-gen7, la campeona, sube de +124,5 a +164,8 al repetir la medición con datos nuevos, mientras que az-gen13 cae de +190,8 a +46,6." src="docs/img/az-campana-elo-light.svg">
</picture>

La campaña de autojuego generacional arranca en la generación 4 (desde
`az-v3rm-sims64.onnx`), así que `az-gen7` es la **cuarta vuelta** del bucle,
no la séptima: el número de generación no es el número de vuelta. Cada vuelta
de las generaciones 4 a 11 se entrena sobre las partidas que generó la
anterior y se mide contra un ancla fija (`ab-nnue`); las generaciones 12 a 15
son una segunda tanda, arrancada de nuevo desde `az-gen7` con una ventana de
repetición de dos generaciones, así que esa frase no vale para ellas. El
bucle cruza el cero en la primera vuelta y se queda arriba. La campeona no es
la mejor cifra suelta: `az-gen13`
marcó más (+190,8), pero al repetir la medición con datos nuevos y más pares
cayó a +46,6 mientras `az-gen7` subió a +164,8 — una marca que no se sostiene
era ruido. El cuaderno completo, ronda a ronda, está en
[`experiments/az-training.md`](experiments/az-training.md); la gráfica se
regenera con `cd python/plots && uv run python az_campaign.py`.

## Cómo empezar

Rust estable vía `rustup` (`rust-toolchain.toml` fija el canal `stable` +
`rustfmt`/`clippy`); [`uv`](https://docs.astral.sh/uv/) para los proyectos
de `python/` (entrenamiento y puente AlphaZero).

Dos condiciones que no son obvias:

- Compilar cualquier binario que enlace `tk-net` —`tk-tools`,
  `tk-arena-cli`, `tk-engine`, `tk-selfplay`, es decir cuatro de los seis
  (`tk-tbgen` y `tk-play` quedan libres)— **descarga ONNX Runtime durante
  `cargo build`**, porque `ort` usa la feature `download-binaries`. Hace
  falta conexión a internet en la primera compilación; no hay que instalar
  `onnxruntime` aparte.
- En **Windows** hace falta un MSVC moderno o el enlazado de `ort` falla
  (caso real y su resolución en
  [`docs/architecture.md`](docs/architecture.md), con Visual Studio
  Community 17.14.41).

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --message-format=short -- -D warnings
cargo test --workspace --quiet
cargo bench --workspace --no-run
cargo build --release -p tk-tools -p tk-arena-cli -p tk-engine -p tk-tbgen -p tk-selfplay -p tk-play
```

Los cuatro primeros son parte de lo que ejecuta la CI —que además corre
`pytest` en los cuatro proyectos de `python/` que tienen tests
(`python/plots` no)—, y todo commit debe pasarlos;
el quinto solo hace falta para los comandos que necesitan binarios en
release (perft profundo, torneos, generación de tablas, jugar). Los tests
lentos (perft 9-11, fuzzing completo) van aparte, con
`cargo test --workspace -- --ignored`. Manual completo de subcomandos,
opciones y ejemplos de cada binario: [`docs/cli.md`](docs/cli.md).

## Jugar contra el motor

La forma más rápida de jugar es el tablero web de `tk-play`. Recién
clonado, sin ningún artefacto adicional:

```sh
cargo build --release -p tk-play -p tk-engine
./target/release/tk-play serve --engine ./target/release/tk-engine
```

Esto imprime `tk-play serve: abre http://127.0.0.1:8080 en tu navegador`.
El servidor **no abre el navegador solo**; hay que abrir esa URL a mano.
Escucha en **`127.0.0.1` exclusivamente**, nunca `0.0.0.0`: es una
herramienta local para una sola persona, no un servicio de red.

Hay que lanzarlo **desde la raíz del repositorio**: el descubrimiento de
redes, libros y tablas de finales usa `std::env::current_dir()` y no hay
ninguna opción para apuntar a otra raíz. Desde otro directorio la partida
funciona igual, pero el menú de la página solo ofrece el nivel "Clásico".

`serve` solo tiene tres opciones: `--engine` (obligatoria), `--port`
(por defecto `8080`; `0` elige uno libre y lo imprime) y `--timeout-ms`.
Todo lo demás —reglamento, color, nivel del rival, control de tiempo y
libro de aperturas— se elige en la propia página, no por línea de
comandos. La página ofrece tablero jugable con animación de siembra, barra
de evaluación, historial de jugadas, botones de pista / rendirse / nueva
partida, descarga de la partida en `.tkn` y un explorador del libro de
aperturas.

Qué niveles aparecen depende de qué ficheros haya en el repositorio (ver
la sección siguiente): recién clonado ya aparecen **"Clásico (búsqueda
alfa-beta)"** —el nivel por defecto—, **"NNUE"** y **"Red neuronal (Gumbel
AlphaZero)"**, además de la casilla del libro de aperturas, porque los
modelos correspondientes vienen incluidos en el repositorio. El único nivel
que falta recién clonado es **"Red neuronal + tablas de finales"**, porque
`experiments/tablebases/` no se versiona y hay que generarlas aparte (ver
más abajo). Todos aparecen automáticamente en cuanto los ficheros
correspondientes existen; no hace falta ninguna configuración aparte.

Las otras dos formas de usar `tk-play`, con sus opciones reales:

```sh
./target/release/tk-play play --engine ./target/release/tk-engine --tc movetime=2000 --out mi-partida.tkn
./target/release/tk-play analyse --tkn mi-partida.tkn --engine ./target/release/tk-engine --tc movetime=500
```

`play` juega una partida completa por terminal contra el motor: exige
`--out`, y acepta `--ruleset` (por defecto `kazakh`), `--tc` (por defecto
`movetime=2000`, solo admite `movetime=` o `clock=`), `--color` (por
defecto `white`) y `--name`. `analyse` recorre un `.tkn` ya jugado
marcando las jugadas que conviene revisar: exige `--tkn` y acepta `--tc`
(por defecto `movetime=500`), `--game`, `--all-games`, `--from`, `--to`,
`--threshold` (por defecto `1.0`) y `--out`.

Y el motor a pelo, por el protocolo TKP, sin ninguna interfaz alrededor:

```sh
printf 'tkp\nnewgame\nposition startpos\ngo depth 6\nquit\n' | ./target/release/tk-engine
```

### Modelos publicados

Los modelos entrenados vienen **incluidos en el repositorio**, así que en
cuanto clonas ya puedes elegir "Red neuronal (Gumbel AlphaZero)" o "NNUE" en
`tk-play serve` sin entrenar nada:

| Fichero | Qué es |
| --- | --- |
| `experiments/nets/kazakh/az-gen7.onnx` | **La red campeona**: generación 7 de la campaña de autojuego, la que mide el cierre de la Fase 6 (508 KiB) |
| `experiments/nets/kazakh/az-gen4..az-gen15.onnx` | La línea generacional completa de la campaña, para reproducir 12 de los 13 puntos de la curva de Elo sin volver a entrenar (~510 KiB cada una; falta la red de partida, `az-v3rm-sims64.onnx`, que no se versiona) |
| `experiments/nets/kazakh/az-gen*.train.json` | Registro crudo de cada entrenamiento: hiperparámetros resueltos, checksum del dataset y serie por época |
| `experiments/nets/kazakh/nnue-v3.safetensors` | La red NNUE de la Fase 4, la que usa el agente `ab-nnue` (545 KiB) |
| `data/books/kazakh-az-gen7-book-fixed.tkb` | El libro de aperturas del campeón (12 KiB) |

Los **datasets de autojuego** que produjeron esas redes no se versionan: son
entre ~1,6 y ~2,5 GB por generación (1,57–2,49 M posiciones × 990 bytes por
registro, `experiments/az-campaign-kazakh.csv`) y se regeneran con
`tk-selfplay`.

### Qué no viene en el repositorio

Lo único que **no** viene y hay que regenerar son las tablas de finales, el
único artefacto que pesa gigabytes:

```sh
./target/release/tk-tbgen --ruleset kazakh --from-layer 0 --to-layer 7
```

5,75 GiB en disco, ~7,65 GiB de pico de RAM, y **no se puede reanudar**
sobre capas ya generadas en formato simétrico si el proceso se interrumpe
a medias.

Si además quisieras entrenar tu propia red o tu propio libro desde cero
—no hace falta para jugar, la red y el libro ya vienen incluidos—:
`python/az` (entrenamiento de la red) exige **GPU NVIDIA con CUDA** y para
con un error claro si no la encuentra; el entrenamiento en sí tarda unos 50 s
por generación (16 épocas, `experiments/az-training.md` §"Coste real"). Cada
**generación completa** de la campaña —autojuego + entrenamiento + partido de
arena contra el ancla— tardó entre 619 y 741 s, con una excepción atípica de
21.282 s en la generación 13 (`experiments/az-campaign-kazakh.csv`). El
cuaderno completo de esa campaña, con las quince generaciones y el porqué de
cada decisión, está en
[`experiments/az-training.md`](experiments/az-training.md). El libro se
construye con `tk-tools book build`, pero **requiere tener antes la red**.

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
│   ├── tk-engine/        # motor TKP: tk-search + tk-eval, o el agente az con NetFile/BookFile
│   ├── tk-tbgen/         # generación offline de tablas de finales
│   ├── tk-selfplay/      # autojuego paralelo para el entrenamiento por Gumbel AlphaZero
│   └── tk-play/          # jugar contra el motor y analizar partidas propias (play/analyse/serve)
├── python/
│   ├── alphazero-bridge/ # puente TKP hacia el motor AlphaZero de terceros (ancla externa)
│   ├── nnue/             # entrenamiento de la red NNUE
│   ├── az/               # entrenamiento de la red de política/valor/margen (Gumbel AlphaZero)
│   ├── tuning/           # ajuste automático de pesos de tk-eval (Texel, SPSA)
│   └── plots/            # gráficas de la documentación (matplotlib) a partir de experiments/
├── tests/, benches/       # paquetes tk-tests y tk-benches
├── experiments/           # ELO.md (escalera), az-training.md (diario de la campaña) y results/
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
| [`docs/aperturas-fuentes.md`](docs/aperturas-fuentes.md) | Contraste del libro de aperturas contra las fuentes públicas |
| [`docs/img/README.md`](docs/img/README.md) | Gráficas de la documentación: qué muestra cada una, con qué datos y cómo se regeneran |
| [`experiments/ELO.md`](experiments/ELO.md) | Escalera de Elo, viva, con cada resultado de SPRT |
| [`experiments/az-training.md`](experiments/az-training.md) | Diario de la campaña de autojuego que entrenó la red campeona; lectura obligada antes de tocar el entrenamiento |
| [`CLAUDE.md`](CLAUDE.md) | Comandos y arquitectura de alto nivel para trabajar en el repositorio |

## Licencia

Este proyecto se publica bajo **GPL-3.0-only**; el texto completo está en
[`LICENSE`](LICENSE). El motor AlphaZero de terceros que se usa como ancla
externa (`third_party/alpha_zero_toguz_Qumalaq`, de Eraly-ml, MIT) no se
redistribuye aquí: quien quiera reproducir esas mediciones lo clona a mano.
