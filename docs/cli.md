# Uso de la línea de comandos

Manual de los binarios del workspace: subcomandos, opciones y ejemplos reales.
Para qué es cada binario y de qué fase salió, ver `docs/architecture.md` y
`CLAUDE.md` §Crates. Para compilarlos, ver `README.md` §Cómo empezar.

- [`tk-tools`](#tk-tools)
- [`tk-arena-cli`](#tk-arena-cli)
- [`tk-selfplay`](#tk-selfplay)
- [El motor de búsqueda (`ab`, Fase 2)](#el-motor-de-búsqueda-ab-fase-2)
- [`tk-engine` y el protocolo TKP](#tk-engine-y-el-protocolo-tkp)
- [`tk-tools solve`](#tk-tools-solve)
- [`tk-tools book`: libro de aperturas](#tk-tools-book-libro-de-aperturas)
- [`tk-play`: jugar y analizar partidas propias](#tk-play-jugar-y-analizar-partidas-propias)
  - [`tk-play serve`: tablero en el navegador](#tk-play-serve-tablero-en-el-navegador)
- [Ancla externa: puente AlphaZero (`python/alphazero-bridge/`)](#ancla-externa-puente-alphazero-pythonalphazero-bridge)
- [Bot de PlayStrategy (`python/playstrategy-bot/`)](#bot-de-playstrategy-pythonplaystrategy-bot)

## `tk-tools`

Subcomandos: `perft`, `tkfen`, `tkn check`, `solve`, `dataset`,
`tablebase-stats`, `nnue-dataset`, `book build`/`book stat`, `version`
(`bins/tk-tools/src/main.rs`).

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

`dataset`, `tablebase-stats` y `nnue-dataset` tienen su propia ayuda
(`tk-tools <subcomando> --help`); `tablebase-stats` se documenta en el
contexto de las tablas de finales (`docs/tablebase-format.md`,
`docs/plans/fase-3.md`) y `nnue-dataset` en el de NNUE
(`docs/nnue-encoding.md`, `docs/plans/fase-4.md`).

## `tk-arena-cli`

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
| `--agent NAME[:k=v,...]` (repetible) | Especificación de agente: `random`, `greedy-capture`, `greedy-eval`, `ab` (alias `ab-classic`; `ab-nnue` es el mismo agente con `nnue=<ruta>`), `uct` (alias `mcts`, línea base MCTS/UCT sin red, Fase 5), `az` (alias `gumbel-az`, agente Gumbel AlphaZero, requiere `net=<ruta.onnx>`, Fase 5) — lista real en `AGENT_NAMES`, `crates/tk-agents/src/spec.rs`. Admite `seed=`, y `greedy-eval`/`ab` además los pesos de evaluación (`greedy-eval` **no** acepta `tb=`/`nnue=`, solo `ab`). `tb=<ruta>` (tabla de finales, ADR 0014) y `book=<ruta>` (libro de aperturas, ADR 0018) los aceptan `ab` **y** `az`; `nnue=<ruta>` (red NNUE, ADR 0015) solo `ab`. `az`/`gumbel-az` también acepta `simulations=`, `m=`, `c_visit=`, `c_scale=`, `c_puct=` (hiperparámetros de Gumbel top-*k* + *sequential halving*, ADR 0016 D7) y `normalise_q=true\|false` (defecto `false`, Fase 7, ADR 0016 addendum 2026-09-18 — reescala `completedQ` a `[0,1]` antes de `sigma`, matemáticamente equivalente a un `c_scale` adaptativo, **sin efecto por defecto** hasta que pase su propio SPRT). También `tkp:cmd=<ruta>[,...]`: un motor externo que habla TKP (`crates/tk-protocol`, ADR 0013) por su entrada/salida estándar. Para `tkp`, `cmd` es obligatorio; `args=a;b` pasa argumentos al binario (separados por `;`); `timeout=<ms>` acota cuánto puede tardar cada respuesta; cualquier otra clave (`Hash=16`, `EvalFile=...`) se envía al motor como `setoption name <clave> value <valor>` | — |
| `--ruleset` | `kazakh`, `kyrgyz`, `kozdatu`, `bestemshi` | `kazakh` |
| `--pairs` | Número de pares por emparejamiento (cada apertura se juega dos veces, colores intercambiados) | 100 |
| `--opening-plies` | Semijugadas de la apertura aleatoria | 4 |
| `--seed` | Semilla base; la de cada par se deriva determinista de `(seed, índice)` | 1 |
| `--threads` | Hilos trabajadores; el resultado es idéntico con cualquier número | núcleos disponibles |
| `--tc` | `movetime=<ms>[+<gracia_ms>]`, `nodes=<n>`, `depth=<d>`, `unlimited` o `clock=<base_ms>[+<inc_ms>][,manager=<m>\|<blancas>:<negras>]` (reloj Fischer: cada jugador empieza la partida con `base_ms` y gana `inc_ms` tras cada jugada propia; `manager=` elige el gestor de presupuesto por jugada, `trivial` por defecto o `adaptive`, ADR 0017 D5 — un valor por cada color, o uno solo para los dos) | `depth=1` |
| `--sprt` (+ `--elo0`, `--elo1`, `--alpha`, `--beta`, `--sprt-min-pairs`) | Para el emparejamiento en cuanto el SPRT decide; `--sprt-min-pairs` (defecto 200) evita que decida con una muestra minúscula, donde el LLR puede explotar por varianza casi nula (ADR 0010, addendum) | apagado; `elo0=0, elo1=5, α=β=0,05, sprt-min-pairs=200` |
| `--event` | Cabecera `Event` escrita en cada partida del `.tkn` | `tk-arena` |
| `--out NOMBRE` | Escribe `<NOMBRE>.json` y `<NOMBRE>.tkn` en `--results-dir` | no escribe fichero |
| `--results-dir` | Carpeta de salida | `experiments/results` |
| `--quiet` | Sin progreso por `stderr` | apagado |

> **Trampa con los defectos de `--sprt`**: `--pairs` por defecto es **100**,
> pero `--sprt-min-pairs` por defecto es **200**. Un `--sprt` lanzado con los
> dos valores por defecto **no puede decidir nunca** — el emparejamiento se
> queda sin pares antes de que el SPRT tenga permiso para dar un veredicto.
> Si se pide `--sprt` sin más, hay que subir `--pairs` por encima de
> `--sprt-min-pairs` (o del tope que se espere necesitar), o bajar
> `--sprt-min-pairs` explícitamente si el caso lo justifica.

Salida: una tabla resumen por `stdout` siempre; si se da `--out`, además
`experiments/results/<nombre>.json` (config completa, pentanomial, Elo con
IC, SPRT si se pidió: formato en ADR 0010) y
`experiments/results/<nombre>.tkn` (todas las partidas, formato multipartida
que `tk-tools tkn check` valida). Los `.tkn` grandes van a `.gitignore`; los
`.json` se versionan. `experiments/ELO.md` se actualiza a mano con cada
resultado que cambie la escalera.

**Regla de la Fase 7 (ADR 0019 D3): el SPRT decide, un partido de N fijo
estima.** El Elo de una corrida que termina porque el SPRT alcanzó su
frontera está sesgado por parada opcional y su intervalo de confianza no
tiene la cobertura que aparenta. Desde `experiments/ELO.md` §"Fase 7", toda
cifra de Elo que se publica sale de una corrida **sin** `--sprt` (N fijo);
`--sprt` se usa para decidir si una candidata pasa un cribado, no para
producir el número final.

## `tk-selfplay`

Autojuego paralelo con Gumbel top-*k* + *sequential halving* que genera el
dataset de entrenamiento de `az` (ADR 0016 D5, `docs/plans/fase-5.md` Paso 5;
comandos completos en `CLAUDE.md` §Comandos y `experiments/az-training.md`
§"Cómo se generan los datos"). Comparte los hiperparámetros de Gumbel con el
agente `az` de `tk-arena-cli`/`tk-agents` (`--simulations`, `--m`,
`--c-visit`, `--c-scale`, `--c-puct`), más dos banderas propias de este
binario:

- **`--normalise-q`** (defecto: apagada). Reescala `completedQ` a `[0, 1]`
  con el mínimo/máximo de las jugadas candidatas (incluyendo el valor de la
  raíz) antes de aplicar la transformación `sigma` de Gumbel, en vez de usar
  `q` cruda en `[-1, 1]` como hace el proyecto desde la Fase 5. Corresponde
  bit a bit a `tk_search::mcts::GumbelOptions::normalise_q` (Fase 7, ADR
  0016 addendum 2026-09-18): matemáticamente equivalente a un `c_scale`
  adaptativo por posición (`c_scale / den`, con `den` el rango real de `q`
  en esa posición), no un cambio cualitativo de la fórmula. El defecto es
  `false` porque activar esto cambia la fuerza de juego (y el objetivo de
  política que se guarda en el dataset), y la regla del proyecto es que un
  cambio de fuerza se mueve solo detrás de un SPRT — activarlo sin medir
  volvería irreproducibles, sin aviso, los datasets y redes ya entrenados.
- **`--stats`**: estadísticas de tiempo extra (posiciones/segundo, reparto
  entre tiempo de búsqueda y tiempo de evaluación de hoja), sin relación con
  la Fase 7 — documentada aquí solo porque comparte fila de CLI con las
  anteriores.

## El motor de búsqueda (`ab`, Fase 2)

`crates/tk-search` implementa PVS fail-soft con profundización iterativa,
ventanas de aspiración, tabla de transposición en cubos de 4 entradas y
ordenación por jugada de TT + historial (killers y previsualización estática
por ganancia se midieron por SPRT y se eliminaron del código: no aportaban
Elo, ver ADR 0011 addendum). `crates/tk-eval` evalúa por rasgos lineales
(diferencia de kazanes, piedras en fila, tuzdik con un peso por hoyo,
paridad, movilidad, proximidad al atsyrau del rival, piedras en tránsito,
hoyos rivales grandes; definiciones exactas en
[`docs/evaluation-features.md`](evaluation-features.md)) con pesos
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

# con sonda de tabla de finales y red NNUE cargadas
--agent ab:tb=experiments/tablebases/bestemshi,nnue=experiments/nets/kazakh/red.safetensors

# con libro de aperturas (ADR 0018): jugadas del libro sin buscar mientras cubra la posición
--agent ab:book=data/books/kazakh-az-gen7-book-fixed.tkb
```

Parámetros de `ab`: `depth` (tope de profundidad, combinado con el
`Budget` del que llama), `hash` (MB de TT), `eval=<ruta>` (fichero de pesos,
base sobre la que se aplican los pesos sueltos del propio spec), `algo`
(`pvs`|`mtdf`), `tt_move`/`history`/`aspiration` (activar/desactivar,
`0`/`1`), `window` (semiancho de la ventana de aspiración), `extend` (umbral
de captura de la extensión de dominio; desactivada por defecto —
`extend=0` —, pierde Elo medido por SPRT), `tb=<ruta>` (sonda de tabla de
finales de solo lectura, ADR 0014 Paso 4), `nnue=<ruta>` (red NNUE
cuantizada, ADR 0015; con ella el agente reporta su nombre como `ab-nnue`),
`book=<ruta>` (libro de aperturas, ADR 0018, Fase 6 Paso 4; también lo acepta
`az`/`gumbel-az`: si la posición pedida está cubierta, el agente juega una
jugada del libro elegida al azar y ponderada por su peso, sin buscar), y
cualquier peso de `tk_eval::KEYS` (más los alias `row`/`tuzdik`) para
sobrescribir sueltos.

## `tk-engine` y el protocolo TKP

`bins/tk-engine` habla TKP (brief §4.3, ADR 0013, especificación completa en
[`docs/tkp-protocol.md`](tkp-protocol.md)) por su entrada/salida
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
option name NnueFile type string default <empty>
option name NetFile type string default <empty>
option name BookFile type string default <empty>
option name BookSeed type spin default 0 min 0 max 9223372036854775807
option name BookTemperature type spin default 25 min 1 max 10000
tkpok
info depth 1 nodes ... time ... nps ... score ... pv 76
...
bestmove 76
```

`Ruleset` la sirve `crates/tk-protocol/src/server.rs` (el servidor, no el
motor); las demás las anuncia `bins/tk-engine`. `BookSeed` es la semilla del
generador aleatorio con el que el motor elige entre jugadas del libro con
igual peso; `BookTemperature` está en centésimas de piedra (el valor por
defecto, `25`, es `tk_book::DEFAULT_TEMPERATURE_STONES * 100`).

Un test de integración comprueba que `tk-engine` a profundidad fija produce
exactamente las mismas jugadas que el agente `ab` en proceso: el protocolo
no cambia nada de la búsqueda.

`NetFile` (Fase 6 Paso 1, ADR 0017) hace que el motor juegue con el agente
Gumbel AlphaZero (`az:net=<ruta>`) en vez de con `Searcher` alfa-beta;
prioridad exclusiva solo sobre `EvalFile`/`NnueFile` (esas dos opciones se
siguen aceptando y aplicando al buscador clásico, pero no afectan a lo que el
motor juega mientras `NetFile` tenga valor), y falla con el error real si la
red no carga, en vez de degradar en silencio a alfa-beta. `TbPath` y
`BookFile` no son exclusivas con `NetFile`: se combinan con ella, en
cualquier orden en que lleguen los tres `setoption` (`build_net_agent`,
`bins/tk-engine/src/main.rs`). `BookFile` (Fase 6 Paso 4, ADR 0018) se
antepone además a los dos caminos de búsqueda: una posición cubierta por el
libro se juega directamente, con o sin `NetFile` activo. Las tres vacías por
defecto, sin efecto sobre el comportamiento previo a su existencia:

```sh
printf 'tkp\nnewgame\nposition startpos\nsetoption name NetFile value experiments/nets/kazakh/az-gen7.onnx\nsetoption name BookFile value data/books/kazakh-az-gen7-book-fixed.tkb\ngo movetime 500\nquit\n' \
  | ./target/release/tk-engine
```

## `tk-tools solve`

Resolución exacta por búsqueda alfa-beta en modo `prove` (`docs/plans/fase-2.md` §Decisiones consultadas, D9):
profundidad ilimitada, ventana completa, se para en cuanto una iteración
completa no ha necesitado evaluar estáticamente ninguna hoja (todas las
líneas terminaron en una posición terminal real, así que el valor de la
raíz es exacto por teoría de juegos, no una estimación).

```sh
./target/release/tk-tools solve --ruleset bestemshi --hash 1024 --time-limit-secs 3600 \
  --json experiments/results/fase2-bestemshi-solve.json
```

Bestemshi (posición inicial) no se resolvió en el presupuesto de una hora en
la Fase 2: profundidad 31, 13,7·10⁹ nodos, valor estimado **+1,55 piedras**
(sin probar), variante principal en el JSON de salida. La verificación
exacta llegó en la Fase 3, por análisis retrógrado (`docs/plans/fase-3.md`
§Cierre).

## `tk-tools book`: libro de aperturas

Subcomandos `book build` (construcción *best-first* con un agente real,
ADR 0018 D2) y `book stat` (inspección de un libro ya construido).

```sh
$ ./target/release/tk-tools book build --agent ab:depth=2 --ruleset kazakh \
  --tc depth=2 --depth 2 --moves-per-position 2 --seed 1 \
  --out data/books/prueba.tkb
3 posición(es), 6 entrada(s), profundidad máxima 1 escritas en data/books/prueba.tkb
```

```sh
$ ./target/release/tk-tools book stat data/books/prueba.tkb
fichero: data/books/prueba.tkb
reglamento: Kazakh
posiciones: 3
entradas: 6
profundidad máxima: 1
posición inicial:
  98 peso 216
  87 peso 141
```

Opciones de `book build`: `--agent` (obligatoria, misma sintaxis que
`tk-arena-cli --agent`, p. ej. `az:net=experiments/nets/kazakh/az-gen7.onnx`
o `ab:depth=8`), `--ruleset` (`kazakh` por defecto), `--tc` (presupuesto de
búsqueda por posición evaluada, misma sintaxis que `tk-arena-cli --tc`;
`movetime=200` por defecto), `--depth` (techo de profundidad del libro, en
semijugadas desde la raíz; `6` por defecto), `--moves-per-position` (jugadas
candidatas guardadas por posición y **expandidas**; `3` por defecto),
`--save-per-position` (jugadas por posición **guardadas** como entradas del
libro, de las ya puntuadas; igual a `--moves-per-position` por defecto, no
puede ser menor — ADR 0018 addendum 2026-09-18, es como se construyó la
tabla de `docs/aperturas-fuentes.md`), `--seed` (semilla del agente,
determinismo: misma semilla, mismo libro; `1` por defecto), `--out`
(obligatoria, ruta de salida en formato `tk_book`, típicamente
`data/books/*.tkb`, no versionado por defecto — excepción: el libro del
campeón, `data/books/kazakh-az-gen7-book-fixed.tkb`, sí está versionado).
`book stat` solo toma la ruta del fichero.

El libro construido se consulta desde `bins/tk-engine` (`BookFile`, más
arriba) o desde los agentes `ab`/`az` (`book=<ruta>`, ver
[El motor de búsqueda](#el-motor-de-búsqueda-ab-fase-2)).

## `tk-play`: jugar y analizar partidas propias

`bins/tk-play` (Fase 6 Paso 6) habla TKP con un motor externo (`tk-engine` u
otro) igual que `tk-arena-cli --agent tkp:...`, pero para uso interactivo,
sin arena ni estadística: subcomandos `play` (una partida contra el motor),
`analyse` (revisar una partida propia ya jugada) y `serve` (tablero jugable
en el navegador, ver [más abajo](#tk-play-serve-tablero-en-el-navegador)).

```sh
cargo build --release -p tk-play -p tk-engine

./target/release/tk-play play --engine target/release/tk-engine \
  --ruleset kazakh --tc movetime=2000 --color white --out mi-partida.tkn
```

```sh
./target/release/tk-play analyse --tkn mi-partida.tkn \
  --engine target/release/tk-engine --tc movetime=500 --threshold 1.0
```

Opciones comunes a `play`/`analyse` (`EngineArgs`): `--engine` (ruta o
comando del binario TKP, obligatoria), `--engine-arg` (argumento extra para
el proceso del motor, repetible), `--opt Name=Value` (opción del motor por
`setoption`, p. ej. `--opt NetFile=experimentos/nets/kazakh/az-gen7.onnx`,
`--opt Hash=256`, `--opt TbPath=...`, repetible), `--timeout-ms` (margen de
espera más allá del presupuesto de cada jugada, y para el saludo inicial).

Opciones propias de `play`: `--ruleset` (`kazakh` por defecto), `--tc`
(`movetime=<ms>[+<gracia_ms>]` o `clock=<base_ms>[+<inc_ms>]` — `nodes=`/
`depth=` se rechazan, no tiene sentido un reloj de partida real con ellos),
`--color` (`white`/`black`, de qué lado juega Gonza; `white` por defecto),
`--name` (nombre de Gonza en las cabeceras del `.tkn`; `Gonza` por defecto),
`--out` (obligatoria, dónde se guarda la partida terminada, en TKN). Durante
la partida, escribe `resign` o `quit` para rendirse.

Opciones propias de `analyse`: `--tkn` (obligatoria, fichero a analizar),
`--tc` (`movetime=<ms>`, `nodes=<n>` o `depth=<d>`; `movetime=500` por
defecto — un `clock=<base>` también se acepta pero se trata como un
`movetime=<base>` plano por posición, sin incremento), `--game` (qué
partida analizar si el fichero tiene varias, 1-based), `--all-games`
(analizar todas las partidas del fichero en vez de solo una), `--from`/
`--to` (rango de semijugadas a analizar, 1-based, ambos inclusive),
`--threshold` (oscilación de valor en piedras a partir de la cual una
jugada se marca como "revisar"; `1.0` por defecto), `--out` (fichero
adicional donde también escribir el informe; siempre se imprime por
`stdout`).

### `tk-play serve`: tablero en el navegador

Tablero jugable en el navegador, versión gráfica de `play` (misma Fase 6
Paso 6, tarea posterior). Servidor HTTP propio, sin dependencias nuevas.

```sh
cargo build --release -p tk-play -p tk-engine

./target/release/tk-play serve --engine target/release/tk-engine
```

Opciones: `--engine` (ruta o comando del motor TKP lanzado para cada partida
nueva, obligatoria), `--port` (puerto donde escuchar, solo en `127.0.0.1`;
`8080` por defecto; `0` elige un puerto libre y lo imprime al arrancar),
`--timeout-ms` (mismo significado que en `play`/`analyse`).

Al arrancar imprime por `stdout` la URL a abrir
(`tk-play serve: abre http://127.0.0.1:<puerto> en tu navegador`). Escucha
solo en `127.0.0.1` (nunca en `0.0.0.0`): es una herramienta de una sola
persona, no un servicio expuesto. Hay que lanzarlo **desde la raíz del
repositorio**: el descubrimiento de qué redes/NNUE/tablas de finales/libros
hay disponibles para ofrecer en la interfaz escanea
`experiments/nets/<ruleset>/`, `experiments/tablebases/<ruleset>/` y
`data/books/*.tkb` a partir del directorio de trabajo actual
(`std::env::current_dir()`); no hay ninguna opción para apuntar a otra raíz.

La página ofrece: tablero jugable, barra de evaluación, historial de
jugadas, pista (pide al motor su jugada preferida sin jugarla), rendirse,
descarga de la partida en curso en `.tkn`, un explorador del libro de
aperturas cargado (qué jugadas registra y con qué peso en cada posición de
la línea) y un modo de sesión externa para registrar a mano una partida
jugada fuera de `tk-play` (p. ej. en otra plataforma).

## Ancla externa: puente AlphaZero (`python/alphazero-bridge/`)

El brief pide medir el motor contra un ancla externa a igualdad de tiempo.
Fairy-Stockfish no implementa `togyzkumalak` (investigado a fondo en el
Paso 7 de la Fase 2; ver ADR 0013 addendum), así que el ancla real es el
motor AlphaZero de terceros `third_party/alpha_zero_toguz_Qumalaq`
(Eraly-ml, MIT; no se commitea, lo clona Gonza a mano) envuelto en un
servidor TKP propio, `python/alphazero-bridge/tkp_bridge.py` (entorno
[uv](https://docs.astral.sh/uv/); detalle completo, opciones y diferencias
de reglas frente a `Ruleset::kazakh()` en
[`python/alphazero-bridge/USAGE.md`](../python/alphazero-bridge/USAGE.md)).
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

## Bot de PlayStrategy (`python/playstrategy-bot/`)

El cliente TKP del lado contrario al puente anterior: en vez de hacer de
motor, lanza `tk-engine` como subproceso y lo conecta a la Bot API de
[playstrategy.org](https://playstrategy.org) para jugar Togyzqumalaq contra
humanos (ADR 0020). Requiere el token OAuth de la cuenta BOT en la variable
de entorno `PLAYSTRATEGY_TOKEN` y `tk-engine` compilado en `release`. Manual
completo, incluida la creación de la cuenta BOT, en
[`python/playstrategy-bot/USAGE.md`](../python/playstrategy-bot/USAGE.md).

```sh
uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py whoami
uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py play                          # solo acepta retos entrantes
uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py play --matchmaking --dry-run  # dice a quién retaría, sin enviar nada
uv run --project python/playstrategy-bot python python/playstrategy-bot/bot.py play --matchmaking            # reta a humanos conectados (casual, 5+2)
```

Por defecto usa `NetFile=az-p7-gen6.onnx` y `BookFile` del libro versionado,
acepta solo la variante `togyzkumalak` con reloj real de al menos 180 s, una
partida a la vez, y guarda cada partida como `.tkn` en
`python/playstrategy-bot/games/` (fuera de git), revisable con `tk-play
analyse`.
