# Arquitectura del workspace

Resumen operativo por crate. La justificación de cada decisión está en `docs/adr/`; la visión y los contratos de largo plazo, en `PROJECT_BRIEF.md` §1.2 y §4. Actualiza este fichero al cerrar cada fase.

## `tk-core`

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

## `tk-eval`, `tk-agents`, `tk-arena`, `tk-arena-cli` (Fase 1)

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
