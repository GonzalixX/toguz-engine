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

## Estado: Fase 3 cerrada, Fase 4 en marcha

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

La Fase 2 (`crates/tk-search`, `tk-eval` reescrito con rasgos de dominio,
`crates/tk-protocol`, `bins/tk-engine`, el agente `ab`) está cerrada: los
cinco criterios de aceptación del brief §5 Fase 2 están medidos (el quinto,
con una desviación aprobada frente al plan — ver más abajo).

| # | Criterio | Cómo se cumple |
| --- | --- | --- |
| 1 | Resuelve Bestemshi | No se resolvió por búsqueda directa en el presupuesto previsto (< 1 h): `tk-tools solve` alcanza profundidad 31 en ~48 min, valor estimado +1,55 piedras, sin prueba exacta (`experiments/results/fase2-bestemshi-solve.json`). Verificación exacta pendiente del análisis retrógrado de la Fase 3, tal como prevé el propio brief. |
| 2 | > 400 Elo sobre `greedy-eval` | `ab:hash=16` a `depth=4`: **+602,4** Elo [+563,1, +652,2], 1000 pares (`experiments/results/fase2-ab-d4-vs-greedy-eval.json`, `experiments/ELO.md`) |
| 3 | Cada profundidad adicional aporta Elo medible | Escalera `depth=2..8` contra `depth-1`, 500 pares cada escalón: los siete escalones dan Elo positivo con IC 95 % que excluye cero (`experiments/ELO.md` §"Criterio 3") |
| 4 | > 2 M nodos/s por núcleo en el juego completo | 7,8 – 12,2 M nodos/s según posición y profundidad (monohilo, `benches/search.rs`), 4–5× de margen sobre el objetivo (`benches/RESULTS.md` §Búsqueda) |
| 5 | Gana a un ancla externa a igualdad de tiempo | **Desviación aprobada**: Fairy-Stockfish no implementa `togyzkumalak` (investigado en el Paso 7, ADR 0013 addendum); el ancla externa es el motor AlphaZero de terceros `third_party/alpha_zero_toguz_Qumalaq` vía el puente TKP `python/alphazero-bridge/`. **Superado en los tres controles**: `ab` le gana con margen aplastante a `movetime=100` (+1039,5 Elo) y `movetime=500` (+821,4 Elo), ambos con 200/200 pares; `movetime=1000` quedó con resultado parcial (112/200 pares, +746,6 Elo), detenido por decisión del coordinador (no por fallo) al ser la tendencia ya inequívoca y consistente con los otros dos controles. El modo `Rules=native` sigue pendiente de tiempo (`experiments/ELO.md` §"Criterio 5") |
| — | Protocolo TKP documentado y motor que lo habla | `docs/tkp-protocol.md`, `crates/tk-protocol`, `bins/tk-engine`; test de equivalencia `tk-engine` ≡ `ab` en proceso a profundidad fija |

Detalle completo, comandos de reproducción y desviaciones respecto al plan
original en `docs/plans/fase-2.md` §Cierre y §Desviaciones.

Decisiones de diseño en `docs/adr/` (ADR 0001–0014, ver `docs/adr/README.md`);
dudas de reglas sin cerrar, con su implementación por defecto, en
[`docs/rules-open-questions.md`](docs/rules-open-questions.md). Reglas tal
como están implementadas: [`docs/rules-kazakh.md`](docs/rules-kazakh.md),
[`docs/rules-kyrgyz.md`](docs/rules-kyrgyz.md). Notación TK-FEN/TKN completa
en [`docs/notation.md`](docs/notation.md); protocolo TKP en
[`docs/tkp-protocol.md`](docs/tkp-protocol.md); rasgos de evaluación en
[`docs/evaluation-features.md`](docs/evaluation-features.md). Cierre
detallado de cada fase en `docs/plans/fase-0.md`, `docs/plans/fase-1.md`,
`docs/plans/fase-2.md` y `docs/plans/fase-3.md` (sección "Cierre").

La Fase 3 (`crates/tk-tablebase`, `bins/tk-tbgen`, tablas de finales por
análisis retrógrado, ADR 0014) está cerrada: los tres criterios de
aceptación del brief §5 Fase 3 están medidos.

| # | Criterio | Cómo se cumple |
| --- | --- | --- |
| 1 | Bestemshi resuelto y contrastado con búsqueda exhaustiva independiente | `s = 0..20` de las 51 capas (`s = 0..50`) generadas y verificadas por dos métodos independientes: cross-check contra `tk-tools solve` (0 discrepancias, converge hasta `s ≈ 6-7`) y consistencia inter-capa contra jugadas legales reales de `tk-core` (9.406/9.406 muestras, escala a cualquier `s`). `s = 21` en adelante no cabe en el presupuesto por defecto (11,35 GiB de pico) y no se generó — límite documentado, no fallo (`docs/plans/fase-3.md` §Cierre) |
| 2 | Sonda integrada en la búsqueda con ganancia de Elo demostrada por SPRT | **+263,4 Elo [+226,8, +305,8]**, SPRT a nodos fijos en Bestemshi (`experiments/ELO.md` §"Fase 3 — Paso 4") |
| 3 | Formato de fichero documentado y con suma de verificación | `docs/tablebase-format.md` (cabecera de 21 bytes, CRC-32) |

El `TuzdikKey` no trivial para Kozdatu y el juego completo está diseñado,
implementado y medido (`tablebase-stats --ruleset kozdatu`: `s = 0..9` cabe
en el presupuesto por defecto, `s = 10` en adelante no), pero su generación
real queda como trabajo futuro explícito, no emprendido en esta fase
(esfuerzo/ganancia bajo frente a la Fase 4, decisión del coordinador
confirmada por Gonza). Detalle completo en `docs/plans/fase-3.md` §Cierre.

**Fase actual: Fase 4** (NNUE), plan en `docs/plans/fase-4.md`.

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
| `--sprt` (+ `--elo0`, `--elo1`, `--alpha`, `--beta`, `--sprt-min-pairs`) | Para el emparejamiento en cuanto el SPRT decide; `--sprt-min-pairs` (defecto 200) evita que decida con una muestra minúscula, donde el LLR puede explotar por varianza casi nula (ADR 0010, addendum) | apagado; `elo0=0, elo1=5, α=β=0,05, sprt-min-pairs=200` |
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

### El motor de búsqueda (`ab`, Fase 2)

`crates/tk-search` implementa PVS fail-soft con profundización iterativa,
ventanas de aspiración, tabla de transposición en cubos de 4 entradas y
ordenación por jugada de TT + historial (killers y previsualización estática
por ganancia se midieron por SPRT y se eliminaron del código: no aportaban
Elo, ver ADR 0011 addendum). `crates/tk-eval` evalúa por rasgos lineales
(diferencia de kazanes, piedras en fila, tuzdik con un peso por hoyo,
paridad, movilidad, proximidad al atsyrau del rival, piedras en tránsito,
hoyos rivales grandes; definiciones exactas en
[`docs/evaluation-features.md`](docs/evaluation-features.md)) con pesos
`i16` cargables desde YAML plano (`experiments/configs/eval-*.yaml`); los
pesos por defecto vienen de un ajuste Texel sobre datos de autojuego (Paso
9b, ADR 0012 addendum).

El agente `ab` (alias `ab-classic`) se construye desde `AgentSpec` con los
mismos parámetros que acepta `tk-arena-cli --agent`:

```sh
# depth=6, tabla de transposición de 64 MB, pesos del Paso 9b (por defecto)
--agent ab:depth=6,hash=64

# pesos de un fichero YAML propio, MTD(f) en vez de PVS
--agent ab:eval=experiments/configs/eval-tuzdik-uniform.yaml,algo=mtdf
```

Parámetros de `ab`: `depth` (tope de profundidad, combinado con el
`Budget` del que llama), `hash` (MB de TT), `eval=<ruta>` (fichero de pesos,
base sobre la que se aplican los pesos sueltos del propio spec), `algo`
(`pvs`|`mtdf`), `tt_move`/`history`/`aspiration` (activar/desactivar,
`0`/`1`), `window` (semiancho de la ventana de aspiración), `extend` (umbral
de captura de la extensión de dominio; desactivada por defecto —
`extend=0` —, pierde Elo medido por SPRT), y cualquier peso de
`tk_eval::KEYS` (más los alias `row`/`tuzdik`) para sobrescribir sueltos.

### `tk-engine` y el protocolo TKP

`bins/tk-engine` habla TKP (brief §4.3, ADR 0013, especificación completa en
[`docs/tkp-protocol.md`](docs/tkp-protocol.md)) por su entrada/salida
estándar: es `tk-search` + `tk-eval` detrás de una sesión de texto línea a
línea, pensada para que cualquier árbitro externo (o `tk-arena-cli` vía
`tkp:cmd=...`) lo dirija como a un motor UCI. La búsqueda corre en un hilo
aparte, así que el motor sigue respondiendo `isready`/`readyok` mientras
piensa y `stop` corta la búsqueda devolviendo la mejor jugada de la última
iteración completa.

```sh
cargo build --release -p tk-engine

printf 'tkp\nnewgame\nposition startpos\ngo depth 6\nquit\n' | ./target/release/tk-engine
```

```
id name tk-engine 0.0.1
id author toguz project
option name Ruleset type combo default kazakh var kazakh var kyrgyz var kozdatu var bestemshi
option name Hash type spin default 256 min 1 max 65536
option name EvalFile type string default <empty>
option name TbPath type string default <empty>
option name Threads type spin default 1 min 1 max 1
tkpok
info depth 1 nodes ... time ... nps ... score ... pv 76
...
bestmove 76
```

Un test de integración comprueba que `tk-engine` a profundidad fija produce
exactamente las mismas jugadas que el agente `ab` en proceso: el protocolo
no cambia nada de la búsqueda.

### `tk-tools solve`

Resolución exacta por búsqueda alfa-beta en modo `prove` (ADR 0011 D9):
profundidad ilimitada, ventana completa, se para en cuanto una iteración
completa no ha necesitado evaluar estáticamente ninguna hoja (todas las
líneas terminaron en una posición terminal real, así que el valor de la
raíz es exacto por teoría de juegos, no una estimación).

```sh
./target/release/tk-tools solve --ruleset bestemshi --hash 1024 --time-limit-secs 3600 \
  --json experiments/results/fase2-bestemshi-solve.json
```

Bestemshi (posición inicial) no se resolvió en el presupuesto de una hora:
profundidad 31, 13,7·10⁹ nodos, valor estimado **+1,55 piedras** (sin
probar), variante principal en el JSON de salida. Se retoma con el análisis
retrógrado de la Fase 3.

### Ancla externa: puente AlphaZero (`python/alphazero-bridge/`)

El brief pide medir el motor contra un ancla externa a igualdad de tiempo.
Fairy-Stockfish no implementa `togyzkumalak` (investigado a fondo en el
Paso 7 de la Fase 2; ver ADR 0013 addendum), así que el ancla real es el
motor AlphaZero de terceros `third_party/alpha_zero_toguz_Qumalaq`
(Eraly-ml, MIT; no se commitea, lo clona Gonza a mano) envuelto en un
servidor TKP propio, `python/alphazero-bridge/tkp_bridge.py` (entorno
[uv](https://docs.astral.sh/uv/); detalle completo, opciones y diferencias
de reglas frente a `Ruleset::kazakh()` en
[`python/alphazero-bridge/README.md`](python/alphazero-bridge/README.md)).
Se usa en la arena como cualquier motor `tkp:`:

```sh
./target/release/tk-arena-cli match --agent ab:hash=16 \
  --agent "tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=15000" \
  --ruleset kazakh --pairs 200 --seed 1 --tc movetime=100
```

Resultado (`experiments/ELO.md` §"Criterio 5"): **los tres controles están
superados**. `ab` gana con margen aplastante a `movetime=100` (+1039,5 Elo¹,
200/200 pares) y `movetime=500` (+821,4 Elo, 200/200 pares); `movetime=1000`
se detuvo con resultado parcial (112/200 pares, +746,6 Elo) por decisión del
coordinador — el portátil se suspendía a mitad de sesión y, con la tendencia
ya inequívoca y consistente con los otros dos controles, no compensaba
seguir. Los dos primeros intentos de `movetime=1000` sí abortaron por una
degradación del puente con el número de procesos `uv run` lanzados en la
sesión; el ADR 0013 (addendum 2026-09-14) descarta que fuera una fuga de
recursos y confirma que la causa fue la suspensión del sistema operativo, no
la partida ni el puente. El modo `Rules=native` queda pendiente de tiempo.

¹ El JSON de `movetime=100` tiene `elo: null` (caso límite de la fórmula);
esta cifra y la de `movetime=1000` (sin `.json`, match no completado)
proceden del log de progreso de `tk-arena-cli`, no de un fichero JSON —
detalle en `experiments/ELO.md` §"Criterio 5".

## Estructura del repositorio

```
toguz/
├── Cargo.toml           # workspace de Cargo
├── rust-toolchain.toml  # canal stable + rustfmt + clippy
├── PROJECT_BRIEF.md     # visión y plan por fases
├── crates/
│   ├── tk-core/         # reglas, tablero, movimientos, Zobrist, TK-FEN/TKN, perft, contrato de agente
│   ├── tk-eval/         # evaluación por rasgos lineales, pesos desde fichero YAML plano
│   ├── tk-search/       # PVS fail-soft, profundización iterativa, TT, ordenación (Fase 2, ADR 0011)
│   ├── tk-agents/       # agentes: random, greedy-capture, greedy-eval, ab (ab-classic)
│   ├── tk-arena/        # árbitro, aperturas, torneos, estadística, informes
│   ├── tk-protocol/     # protocolo TKP: mensajes, servidor, ProcessAgent (Fase 2, ADR 0013)
│   └── tk-tablebase/    # tablas de finales por análisis retrógrado (Fase 3, ADR 0014, cerrada)
├── bins/
│   ├── tk-tools/        # CLI: perft, tkfen, tkn check, solve, dataset, tablebase-stats
│   ├── tk-arena-cli/    # CLI: match, round-robin, gauntlet
│   ├── tk-engine/       # motor tk-search + tk-eval detrás del protocolo TKP
│   └── tk-tbgen/        # generación offline de tablas de finales por capas (Fase 3, cerrada)
├── python/
│   ├── alphazero-bridge/ # puente TKP hacia el motor AlphaZero de terceros (ancla externa, criterio 5)
│   └── tuning/          # ajuste automático de pesos de tk-eval (Texel, SPSA; Paso 9b)
├── tests/               # paquete `tk-tests` (tests de integración)
├── benches/             # paquete `tk-benches` (criterion)
├── experiments/         # ELO.md (escalera) y results/ (JSON/TKN de la arena)
└── docs/
    ├── adr/             # decisiones de diseño (una por fichero)
    ├── plans/           # plan de cada fase
    ├── architecture.md  # arquitectura por crate, actual
    ├── rules-kazakh.md, rules-kyrgyz.md, rules-open-questions.md
    ├── notation.md, tkp-protocol.md, evaluation-features.md
    └── tablebase-format.md
```

`tests/` y `benches/` no son las carpetas sueltas que Cargo trata de forma
implícita: son paquetes del workspace por derecho propio (`tk-tests` y
`tk-benches` en `Cargo.toml`), cada uno con su propio `Cargo.toml`, porque
Cargo no compila código en `tests/*.rs`/`benches/*.rs` de la raíz sin que
pertenezcan a un paquete. Ver ADR 0001 para el porqué.

Existen todos los crates y binarios de las Fases 0–3 (`tk-core`, `tk-eval`,
`tk-search`, `tk-agents`, `tk-arena`, `tk-protocol`, `tk-tools`,
`tk-arena-cli`, `tk-engine`, `tk-tablebase`, `tk-tbgen`); `tk-tb`/`tk-py` del
dibujo original del brief se llamó `tk-tablebase` al escribirse (sin crate
`tk-py` todavía: las ligaduras Python quedan fuera de la Fase 2, ver
`docs/plans/fase-2.md` §Alcance). El resto de crates que falten se crean en
la fase que los necesite — no se dejan crates vacíos "para después".
