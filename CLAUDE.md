Actualiza este archivo y la documentación del repositorio según avance el proyecto.

# Qué es esto

Motor de IA para Toguz Korgool / Togyzkumalak (mancala, 2x9 + 2 kazanes, 162 piedras). Visión, decisiones cerradas y plan por fases: `PROJECT_BRIEF.md`. Decisiones de diseño: `docs/adr/`. Dudas de reglas: `docs/rules-open-questions.md`. Fase 0 (`docs/plans/fase-0.md`) y Fase 1 (`docs/plans/fase-1.md`, ADR 0009–0010) completadas; **fase actual: Fase 2** (motor clásico de búsqueda — `tk-search`, `tk-eval` real, protocolo TKP; sin plan escrito todavía, brief §5).

Al empezar una sesión, lee `docs/adr/README.md` y el plan de la fase en curso antes de tocar código.

# Estado

**Fase 0 completada**: `tk-core` tiene los cuatro reglamentos, posición,
movimientos, siembra/captura/tuzdik, atsyrau, fin de partida, Zobrist,
perft, TK-FEN y TKN. Los siete criterios de aceptación del brief §5 están
cumplidos y medidos (`README.md`, `benches/RESULTS.md`,
`docs/plans/fase-0.md` §Cierre).

**Fase 1 completada**: `tk_core::agent` (contrato, ADR 0009), `tk-eval`
(evaluación material mínima), `tk-agents` (`random`, `greedy-capture`,
`greedy-eval`), `tk-arena` (árbitro, aperturas, torneos, estadística,
informes, ADR 0010) y `tk-arena-cli`. Los dos criterios de aceptación del
brief §5 están cumplidos y medidos (`experiments/ELO.md`, `benches/RESULTS.md`
§Arena (Fase 1), `docs/plans/fase-1.md` §Cierre): `greedy-capture` gana a
`random` con Elo +647,4 [+615,7, +685,8]; 10.000 partidas corren a
≈212.000 partidas/s sin fugas ni bloqueos.

**Siguiente: Fase 2** (motor clásico de búsqueda, brief §5): `tk-search`
(profundización iterativa, PVS/MTD(f), tabla de transposición, ordenación de
jugadas), `tk-eval` real (rasgos de `docs/evaluation-features.md`, a crear,
en vez de la evaluación material mínima de la Fase 1) y el protocolo TKP.

- `crates/tk-core`: núcleo de reglas y contrato de agente. `#![forbid(unsafe_code)]`, sin dependencias pesadas, cero IA.
- `crates/tk-eval`: evaluación estática mínima (`evaluate`, `Weights`, `terminal_score`). Base para `greedy-eval`; la Fase 2 la sustituye.
- `crates/tk-agents`: agentes triviales (`RandomAgent`, `GreedyCapture`, `GreedyEval`), RNG propio, `AgentSpec`/`build`.
- `crates/tk-arena`: árbitro, aperturas, torneos, estadística, informes.
- `bins/tk-tools`: CLI (`clap`): perft, tkfen, tkn check.
- `bins/tk-arena-cli`: CLI (`clap`): match, round-robin, gauntlet.
- `tests/`: paquete `tk-tests` (integración). `benches/`: paquete `tk-benches` (criterion).

# Comandos

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --quiet
cargo test --workspace -- --ignored               # tests lentos: perft 9-11, fuzzing a escala completa
cargo test -p tk-core nombre_del_test             # un test unitario de tk-core
cargo test -p tk-tests --test perft               # un fichero de integración entero
cargo test -p tk-tests --release --test perft -- --ignored nombre_del_test  # un ignorado concreto
cargo bench --workspace                           # --no-run para solo compilar
cargo build --release -p tk-tools
./target/release/tk-tools perft --depth 11 --stats --ruleset kazakh
./target/release/tk-tools tkfen "<TK-FEN>" [--ruleset R]
./target/release/tk-tools tkn check fichero.tkn
./target/release/tk-tools tkn check --quiet fichero.tkn   # solo cuenta partidas, no reimprime (ficheros multipartida grandes)

cargo build --release -p tk-arena-cli
./target/release/tk-arena-cli match --agent greedy-capture --agent random --pairs 2000 --seed 1 --out nombre
./target/release/tk-arena-cli round-robin --agent random --agent greedy-capture --agent greedy-eval --pairs 1000 --seed 1 --out nombre
./target/release/tk-arena-cli gauntlet --agent A --agent B --agent C --pairs 500 --seed 1
# --sprt (+ --elo0/--elo1/--alpha/--beta) para cualquiera de los tres; --tc movetime=…|nodes=…|depth=…|unlimited; --threads N
```

CI ejecuta fmt, clippy `-D warnings`, test y bench `--no-run`. Todo commit debe pasar los cuatro.

# Arquitectura de `tk-core`

Un módulo por fichero en `crates/tk-core/src/`, sin dependencias entre ellos
más allá de lo necesario (ADR 0002–0008):

- `ruleset`: `Ruleset` (campos + constructores `kazakh/kyrgyz/kozdatu/bestemshi/by_name`), `total_stones`, `win_threshold`.
- `position`: `Position` (33 bytes, ADR 0003), `Color`, `Outcome`, `Termination`, `Undo`, accesores y `Display`.
- `moves`: `Move` de 1 byte con bit `DECLINE_TUZDIK` (ADR 0006), `MoveList` sin heap.
- `zobrist`: tablas `const` generadas en compilación (ADR 0004), `compute_key`, `board_key`.
- `rules`: `legal_moves`, `make_move`/`unmake_move`, `is_terminal` — el camino caliente, cero asignación.
- `perft`: `perft`/`perft_stats` monohilo con histogramas (ADR 0007); el paralelismo con `rayon` vive en `tk-tools`.
- `notation`: notación de jugada, TK-FEN (`to_tkfen`/`from_tkfen`), `NotationError` (ADR 0008, `docs/notation.md`).
- `game`: `Game` (posición + historial + claves), TKN (`to_tkn`/`from_tkn`), cabeceras.

Contratos clave: todo toma `&Ruleset` (`Position` no sabe su propio
reglamento — pasar siempre el mismo); `Undo` es una instantánea completa de
`Position`, no un delta; `Move` es un byte, origen relativo a quien mueve;
`is_terminal` comprueba, en este orden fijo, umbral → atsyrau → tablero
vacío → `max_plies` (ADR 0005).

Verdad de corrección: perft e histogramas exactos del brief §5 (ADR 0007).
Un perft rojo bloquea el avance a la fase siguiente.

`tk-core::agent` (ADR 0009): `Score` (`i16`, centésimas de piedra,
aritmética saturante), `Budget` (`time`/`nodes`/`depth`, `Default` =
ilimitado), `AgentReport` (`best_move, score, pv, nodes, depth`), trait
`Agent: Send { name, new_game(&Ruleset), choose(&Position, Budget) ->
AgentReport }`. Solo tipos y el trait; `tk-core` sigue sin lógica de IA.

# Arquitectura de `tk-eval`, `tk-agents`, `tk-arena`, `tk-arena-cli` (Fase 1)

- `tk-eval`: `Weights` (`kazan`, `row_stones`, `tuzdik`, con `Default`),
  `evaluate(&Position, &Ruleset, &Weights) -> Score` (simétrica: material +
  tuzdik desde el punto de vista de quien mueve), `terminal_score(&Outcome,
  Color) -> Score`. Evaluación mínima; la Fase 2 la sustituye por los rasgos
  de `docs/evaluation-features.md`.
- `tk-agents`: `RandomAgent`, `GreedyCapture`, `GreedyEval` (los tres
  implementan `tk_core::Agent`), RNG propio determinista (`rng::{Rng, mix}`,
  sin dependencia externa), `AgentSpec::parse("nombre:k=v,...")` y
  `build(&AgentSpec, seed) -> Result<Box<dyn Agent>, BuildError>`. `seed` de
  la especificación se combina con la semilla del llamador vía `mix`.
- `tk-arena` (ADR 0010), un módulo por responsabilidad:
  - `referee`: `play_game(setup) -> GameRecord`; controles de tiempo
    `TimeControl::{MoveTime{per_move, grace}, Nodes, Depth, Unlimited}`;
    faltas `Forfeit::{IllegalMove, Timeout, Crash}` (captadas con
    `catch_unwind`), derrota del infractor.
  - `openings`: `random_openings(&Ruleset, plies, count, seed)`,
    `opening_notation`.
  - `tournament`: `Tournament::{Match, RoundRobin, Gauntlet}`,
    `run(&MatchConfig, &Tournament, Option<ProgressFn>) ->
    Result<TournamentResult, ArenaError>`, `run_match` para un solo
    emparejamiento; concurrencia con `--threads`, resultado idéntico para
    cualquier número de hilos.
  - `stats`: pentanomial por par, `elo()` con IC 95 %, `Sprt {elo0, elo1,
    alpha, beta}` (LLR estilo Fishtest, regularización de cubos vacíos).
  - `report`: `to_json`/`to_tkn` (serializador propio, ADR 0010 D3),
    `summary_table`.
- `tk-arena-cli`: subcomandos `match`, `round-robin`, `gauntlet` (mismas
  opciones, `CommonArgs`); `--sprt` es una opción, no un cuarto subcomando
  (desviación respecto al plan original, ver `docs/plans/fase-1.md`
  §Desviaciones).

Contratos clave: el **par** (misma apertura, colores intercambiados) es la
unidad estadística y de reproducibilidad, no la partida suelta; la semilla
de cada par se deriva determinista de `(seed, índice)`; `build(spec, seed)`
es la única forma de construir un agente desde texto, y es lo que garantiza
que la ejecución con `T` hilos y con 1 hilo produzcan exactamente las mismas
partidas.

# Reglas de trabajo (brief §8)

- Fase por fase: no se empieza la búsqueda antes de que el núcleo pase todos los perft.
- Un ADR por decisión relevante en `docs/adr/`; los existentes no se reescriben, se añaden addenda fechados.
- Benchmarks con `criterion` antes de optimizar cualquier camino caliente. Prohibido optimizar sin medir.
- Nada de `unsafe` salvo un punto caliente concreto, medido y justificado.
- Preguntar antes de cambiar un contrato público de `tk-core`, añadir una dependencia pesada, o tocar algo de terceros.
- Una duda de reglas genuina va a `docs/rules-open-questions.md`, nunca se resuelve por cuenta propia.
- Commits convencionales (`feat:`, `fix:`, `perf:`, `test:`, `docs:`, `chore:`), sin coautoría de Claude.

# Subagentes

Están en `.claude/agents/`; el modelo de sesión es el **coordinador**: diseña, decide, escribe las especificaciones, revisa y hace los commits. Los subagentes ejecutan.

- Invoca por `subagent_type` con el nombre del agente. El prompt lleva solo la tarea (objetivo, ficheros, ADR, criterio de éxito, qué no tocar); nunca el rol ni la ruta a su `.md`.
- Ediciones pequeñas (un fichero, pocas líneas): hazlas tú. Tareas de varios ficheros con especificación cerrada: `implementer` / `test-writer`, en paralelo si no comparten ficheros, y `reviewer` después.
- Toda salida larga de `cargo` (test, clippy, perft, bench) va por `verifier`.
- Perft o invariante en rojo sin causa clara: `bug-hunter`. Cierre de paso: `docs-writer`.
- Nada de sonnet/haiku llega a commit sin pasar por el coordinador o `reviewer`.

# Ahorro de tokens

- `cargo` siempre con `--quiet` / `--message-format=short` y filtrado con `grep`; nunca leer un log entero para sacar una línea.
- Grep antes de leer; leer rangos, no ficheros enteros. No releer lo que ya está en contexto.
- El directorio de trabajo ya es la raíz del repo y persiste entre comandos: no antepongas `cd "C:/..." &&`; usa rutas relativas.
- Nunca parafrasear un error de compilador o de test: el texto literal es el dato de trabajo. Comprimir el comando es seguro; comprimir el error, no.

# Preferencias

- Commits convencionales en español (`feat(core):`, `test:`, `docs:`, `perf:`, `chore:`). Nunca poner a Claude como autor ni coautor.
- Documentación de proyecto en español; código y doc comments en inglés.
- No reabrir decisiones del brief §1 ni de los ADR sin discutirlo con Gonza.
