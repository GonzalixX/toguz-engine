# Toguz Korgooly

Motor de reglas, y en el futuro de búsqueda y aprendizaje, para Toguz
Korgool (kirguís) / Togyzqumalaq (kazajo), un juego de mesa tradicional
centroasiático de la familia mancala. Objetivo del proyecto completo: el
motor abierto más fuerte del mundo para este juego, con vista a los Juegos
Mundiales Nómadas de Kazán (2028). Visión y plan por fases completos en
[`PROJECT_BRIEF.md`](PROJECT_BRIEF.md).

## Sobre el juego

Se juega en un tablero de dos filas de 9 hoyos ("otau") más dos depósitos
("kazan"), con semillas o piedrecillas ("kumalak"/"korgool"). Cada jugador
vacía uno de sus hoyos y siembra sus piedras una a una en sentido
antihorario; capturar piedras rivales y crear un "tuzdik" (hoyo sagrado que
recoge piedras cada turno) son las dos formas de anotar. Gana quien reúna
**82 piedras o más de las 162** en juego (81–81 es tablas). El proyecto
implementa también dos variantes reducidas, `kozdatu` (7×7) y `bestemshi`
(5×5, sin tuzdik, resoluble por completo).

## Estado: Fase 1 completada

`crates/tk-core` (Fase 0) está terminado y verificado contra los siete
criterios de aceptación del brief (§5, Fase 0):

| # | Criterio | Cómo se cumple |
| --- | --- | --- |
| 1 | Perft 1–11 exacto desde la posición inicial kazaja | Coincide hoja a hoja con las cifras de Yernar Shambayev, profundidad 11 incluida (`docs/adr/0007-verificacion-por-perft.md`, addendum). Profundidades 1–8 en CI, 9–11 en tests `#[ignore]` y en `tk-tools perft`. |
| 2 | 1.391 partidas terminan en la semijugada 11, 4 de ellas 88:10 | Mismo perft, con histogramas (`tk-tools perft --stats`); reproducido exactamente. |
| 3 | 9 jugadas de apertura, ocho capturan 10, `19` no captura | Test `opening_move_count_and_captures` y verificación aritmética en `docs/rules-kazakh.md`. |
| 4 | Conservación de piedras en 10.000 partidas aleatorias | `tests/invariants.rs`, `debug_assert!` de conservación tras cada jugada. |
| 5 | `make_move`/`unmake_move` restauran bit a bit en 10⁶ posiciones | `tests/invariants.rs` (fuzzing con clave Zobrist comprobada contra el recálculo completo). |
| 6 | TK-FEN y TKN sobreviven a escribir→leer→escribir | `tests/notation.rs`, ida y vuelta sobre partidas aleatorias y ejemplos escritos a mano. |
| 7 | > 20 M `make`/`unmake` por segundo y núcleo | **45,4 M** en el peor caso medido (kazakh, apertura), hasta 68,6 M en el final; ver [`benches/RESULTS.md`](benches/RESULTS.md). |

La Fase 1 (`crates/tk-eval`, `crates/tk-agents`, `crates/tk-arena`,
`bins/tk-arena-cli`: arena reproducible y tres agentes triviales) también
está completa, con sus dos criterios de aceptación cumplidos:

| # | Criterio | Cómo se cumple |
| --- | --- | --- |
| 1 | `greedy-capture` gana a `random` con Elo significativo e IC | Elo **+647,4** [+615,7, +685,8], 2000 pares (`experiments/results/fase1-greedy-capture-vs-random.json`, `experiments/ELO.md`) |
| 2 | 10.000 partidas rápidas sin fugas ni bloqueos | ≈212.000 partidas/s, 168 MB de pico (`benches/RESULTS.md` §Arena (Fase 1)) |

Decisiones de diseño en `docs/adr/` (ADR 0001–0010); dudas de reglas sin
cerrar, con su implementación por defecto, en
[`docs/rules-open-questions.md`](docs/rules-open-questions.md). Reglas tal
como están implementadas: [`docs/rules-kazakh.md`](docs/rules-kazakh.md),
[`docs/rules-kyrgyz.md`](docs/rules-kyrgyz.md). Notación TK-FEN/TKN completa
en [`docs/notation.md`](docs/notation.md). Cierre detallado de cada fase en
`docs/plans/fase-0.md` y `docs/plans/fase-1.md` (sección "Cierre").

Siguiente fase (no empezada): motor clásico de búsqueda, `tk-search` +
`tk-eval` real (evaluación con rasgos de dominio en vez de la material
mínima de la Fase 1) y el protocolo TKP (brief §5 Fase 2).

## Requisitos

Rust estable, versión ≥ 1.98, instalado vía `rustup` (el `rust-toolchain.toml`
del repositorio fija el canal `stable` y añade `rustfmt` y `clippy`; con
`rustup` instalado, `cargo` en este directorio ya usa la versión correcta).
Medido y verificado con `rustc 1.98.1`, Windows 11 / MSVC.

## Comandos

```sh
# Compilar todo el workspace
cargo build --workspace

# Formato y lint (los mismos que exige la CI)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings

# Toda la batería de tests (CI)
cargo test --workspace

# Tests lentos: perft 9-11, fuzzing a escala completa
cargo test --workspace -- --ignored

# Un test unitario concreto de tk-core
cargo test -p tk-core opening_move_count_and_captures

# Un fichero de test de integración concreto (paquete tk-tests)
cargo test -p tk-tests --test perft

# Un test ignorado concreto, en release (más rápido para perft profundo)
cargo test -p tk-tests --release --test perft -- --ignored kazakh_depth_9

# Benchmarks (criterion); --no-run solo comprueba que compilan
cargo bench --workspace
cargo bench --workspace --no-run

# Construir tk-tools en modo release (necesario para perft profundo)
cargo build --release -p tk-tools
```

### `tk-tools`

Ejemplos reales, ejecutados contra este repositorio:

```sh
$ ./target/release/tk-tools perft --depth 6
perft from the initial position of kazakh (9 pits per side, 162 stones), 16 threads
depth           leaves         time          nodes/s
    1                9       0.000s          1914894
    2               73       0.000s          1224832
    3              613       0.000s         14951220
    4             5199       0.000s         66997423
    5            43184       0.000s        382836879
    6           360035       0.000s        986667580
```

```sh
$ ./target/release/tk-tools tkfen "9,9,9,9,9,9,9,9,9/9,9,9,9,9,9,9,9,9 0 0 - - w 1"
          9   8   7   6   5   4   3   2   1
black     9   9   9   9   9   9   9   9   9   kazan   0
white     9   9   9   9   9   9   9   9   9   kazan   0
          1   2   3   4   5   6   7   8   9
white to move, ply 0

9 legal move(s):
  19
  21
  32
  43
  54
  65
  76
  87
  98
```

```sh
$ ./target/release/tk-tools tkn check partida.tkn
OK: 1 ply, ruleset Ruleset { pits_per_side: 9, ... }, outcome Some(Outcome { winner: White, score: (82, 79), termination: Threshold })
[Event "Example: threshold finish"]
...
1. 91 (82)
1-0
```

`tkn check` reimprime el fichero en su forma canónica por `stdout` y sale
con código 1 si no valida (parseo o jugada ilegal). Con `--quiet`/`-q` solo
informa del número de partidas leídas, sin reimprimirlas (útil para
ficheros multipartida grandes, como los que escribe la arena). Perft
profundo (9–11) usa `rayon` y necesita el binario en modo release; en modo
depuración sería inviable.

### `tk-arena-cli`

Lanzador de la arena de la Fase 1 (`crates/tk-arena`, ADR 0010). Tres
subcomandos, todos con las mismas opciones (`CommonArgs`):

```sh
cargo build --release -p tk-arena-cli

# Un emparejamiento entre exactamente dos agentes
./target/release/tk-arena-cli match --agent greedy-capture --agent random \
  --pairs 2000 --seed 1 --out fase1-greedy-capture-vs-random

# Todos contra todos
./target/release/tk-arena-cli round-robin \
  --agent random --agent greedy-capture --agent greedy-eval \
  --pairs 1000 --seed 1 --out fase1-round-robin

# Un agente (el retador, primero) contra un panel
./target/release/tk-arena-cli gauntlet --agent greedy-capture \
  --agent random --agent greedy-eval --pairs 500 --seed 1

# Un motor externo TKP contra el buscador interno (ADR 0013)
./target/release/tk-arena-cli match \
  --agent "tkp:cmd=target/release/tk-engine.exe,Hash=16" --agent ab:depth=6 \
  --pairs 200 --seed 1 --tc movetime=100
```

Opciones principales:

| Opción | Significado | Por defecto |
| --- | --- | --- |
| `--agent NAME[:k=v,...]` (repetible) | Especificación de agente (`random`, `greedy-capture`, `greedy-eval`, `ab`); admite `seed=`, y `greedy-eval`/`ab` además los pesos de evaluación. También `tkp:cmd=<ruta>[,...]`: un motor externo que habla TKP (`crates/tk-protocol`, ADR 0013) por su entrada/salida estándar. Para `tkp`, `cmd` es obligatorio; `args=a;b` pasa argumentos al binario (separados por `;`); `timeout=<ms>` acota cuánto puede tardar cada respuesta; cualquier otra clave (`Hash=16`, `EvalFile=...`) se envía al motor como `setoption name <clave> value <valor>` | — |
| `--ruleset` | `kazakh`, `kyrgyz`, `kozdatu`, `bestemshi` | `kazakh` |
| `--pairs` | Número de pares por emparejamiento (cada apertura se juega dos veces, colores intercambiados) | 100 |
| `--opening-plies` | Semijugadas de la apertura aleatoria | 4 |
| `--seed` | Semilla base; la de cada par se deriva determinista de `(seed, índice)` | 1 |
| `--threads` | Hilos trabajadores; el resultado es idéntico con cualquier número | núcleos disponibles |
| `--tc` | `movetime=<ms>[+<gracia_ms>]`, `nodes=<n>`, `depth=<d>`, `unlimited` o `clock=<base_ms>[+<inc_ms>]` (reloj Fischer: cada jugador empieza la partida con `base_ms` y gana `inc_ms` tras cada jugada propia) | `depth=1` |
| `--sprt` (+ `--elo0`, `--elo1`, `--alpha`, `--beta`) | Para el emparejamiento en cuanto el SPRT decide | apagado; `elo0=0, elo1=5, α=β=0,05` |
| `--out NOMBRE` | Escribe `<NOMBRE>.json` y `<NOMBRE>.tkn` en `--results-dir` | no escribe fichero |
| `--results-dir` | Carpeta de salida | `experiments/results` |
| `--quiet` | Sin progreso por `stderr` | apagado |

Salida: una tabla resumen por `stdout` siempre; si se da `--out`, además
`experiments/results/<nombre>.json` (config completa, pentanomial, Elo con
IC, SPRT si se pidió: formato en ADR 0010) y
`experiments/results/<nombre>.tkn` (todas las partidas, formato multipartida
que `tk-tools tkn check` valida). Los `.tkn` grandes van a `.gitignore`; los
`.json` se versionan. `experiments/ELO.md` se actualiza a mano con cada
resultado que cambie la escalera.

## Estructura del repositorio

```
toguz/
├── Cargo.toml           # workspace de Cargo
├── rust-toolchain.toml  # canal stable + rustfmt + clippy
├── PROJECT_BRIEF.md     # visión y plan por fases
├── crates/
│   ├── tk-core/         # reglas, tablero, movimientos, Zobrist, TK-FEN/TKN, perft, contrato de agente
│   ├── tk-eval/         # evaluación estática mínima (material + tuzdik)
│   ├── tk-agents/       # agentes triviales: random, greedy-capture, greedy-eval
│   └── tk-arena/        # árbitro, aperturas, torneos, estadística, informes
├── bins/
│   ├── tk-tools/        # CLI: perft, tkfen, tkn check
│   └── tk-arena-cli/    # CLI: match, round-robin, gauntlet
├── tests/               # paquete `tk-tests` (tests de integración)
├── benches/             # paquete `tk-benches` (criterion)
├── experiments/         # ELO.md (escalera) y results/ (JSON/TKN de la arena)
└── docs/
    ├── adr/             # decisiones de diseño (una por fichero)
    ├── plans/           # plan de cada fase
    ├── rules-kazakh.md, rules-kyrgyz.md, rules-open-questions.md
    └── notation.md
```

`tests/` y `benches/` no son las carpetas sueltas que Cargo trata de forma
implícita: son paquetes del workspace por derecho propio (`tk-tests` y
`tk-benches` en `Cargo.toml`), cada uno con su propio `Cargo.toml`, porque
Cargo no compila código en `tests/*.rs`/`benches/*.rs` de la raíz sin que
pertenezcan a un paquete. Ver ADR 0001 para el porqué.

Existen `tk-core`, `tk-tools` (Fase 0), `tk-eval`, `tk-agents`, `tk-arena` y
`tk-arena-cli` (Fase 1); el resto de crates del dibujo del brief
(`tk-search`, `tk-tb`, `tk-protocol`, `tk-engine`, `tk-py`, …) se crean en la
fase que los necesite — no se dejan crates vacíos "para después".
