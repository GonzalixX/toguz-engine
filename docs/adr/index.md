# Architecture Decision Records

One decision per file, numbered `NNNN-titulo.md`. Format: context, options, decision, consequences. Short (half a page). An ADR is never edited to change the decision: a new one is written that replaces it and the old one is marked *Replaced by NNNN*. Dated addenda with what was learned while applying it are welcome; the *Addenda* column counts them.

**The v1 (2026-10-10)** is the sum of these decisions as shipped: `tk-engine` with the `fb311c-gen20` network, Gumbel MCTS with MCTS-Solver (0016: result-valued terminals, `c_base = 2000`, tree reuse, the lazy-edge chunked tree with a configurable byte cap, threads in one game), kazakh tablebases (0014), the champion's own opening book (0018) and the default clock manager (0017). Status and figures: `docs/roadmap.md`, `experiments/ELO.md`; per-crate view: `docs/architecture.md`.

| No. | Title | Status | Addenda | Phase |
| --- | --- | --- | --- | --- |
| [0001](0001-rust-workspace-y-python.md) | Rust (Cargo workspace) for the engine, Python/PyTorch for training | Accepted | 1 | 0 |
| [0002](0002-reglamento-como-parametro.md) | The ruleset is a runtime value, not a type parameter | Accepted | 1 | 0 |
| [0003](0003-representacion-de-posicion-y-undo.md) | Compact `Position` (33 bytes) and `Undo` as a full snapshot | Accepted | 0 | 0 |
| [0004](0004-zobrist.md) | Zobrist key: what gets hashed, compile-time-generated tables, incremental update | Accepted | 0 | 0 |
| [0005](0005-final-de-partida-y-marcador.md) | End-of-game semantics, atsyrau, score, and move limit | Accepted, with open questions (see `docs/rules-open-questions.md`, Q2–Q5) | 2 | 0 |
| [0006](0006-codificacion-de-move.md) | 1-byte `Move` with an optional bit to decline tuzdik; heap-free `MoveList` | Accepted | 0 | 0 |
| [0007](0007-verificacion-por-perft.md) | Shambayev's perft as an executable specification; what to do if it does not match | Accepted | 1 | 0 |
| [0008](0008-notacion-tkn-y-tkfen.md) | Concrete decisions for TK-FEN and TKN | Accepted | 1 | 0 |
| [0009](0009-contrato-de-agente-y-score.md) | Agent contract (`Agent`, `Budget`, `AgentReport`) and `Score` in hundredths of a stone | Accepted | 2 | 1 |
| [0010](0010-arena-emparejamiento-y-estadistica.md) | Arena: referee, pair-based scheduling, pentanomial, SPRT, and results format | Accepted | 6 | 1 |
| [0011](0011-busqueda-pvs-tt-ordenacion.md) | Classical search: PVS with iterative deepening, transposition table, ordering, and domain extension | Accepted | 1 | 2 |
| [0012](0012-evaluacion-por-rasgos-y-pesos.md) | Linear-feature evaluation, file-based weights, and terminal-position value | Accepted | 2 | 2 |
| [0013](0013-protocolo-tkp-y-motores-externos.md) | TKP protocol, the `tk-engine` binary, and external engines in the arena | Accepted | 8 | 2 |
| [0014](0014-tablas-de-finales-por-analisis-retrogrado.md) | Endgame tables via retrograde analysis: index, algorithm, and format | Accepted | 13 | 3 |
| [0015](0015-nnue.md) | NNUE: dataset, evaluator abstraction in `tk-search`, quantization, and weights format | Accepted | 7 | 4 |
| [0016](0016-mcts-gumbel-alphazero.md) | Phase 5: MCTS/UCT, policy/value/margin network, and Gumbel AlphaZero | Accepted | 30 | 5 |
| [0017](0017-motor-competitivo.md) | Competitive engine: neural network in `tk-engine` and time management | Accepted | 7 | 6 |
| [0018](0018-libro-de-aperturas.md) | Opening book | Accepted | 5 | 6 |
| [0019](0019-protocolo-de-medicion-y-seleccion-de-modelo.md) | Measurement protocol and model selection | Accepted | 8 | 7 |
| [0020](0020-bot-de-playstrategy.md) | PlayStrategy bot: dedicated TKP bridge, challenge management, and game saving | Accepted | 5 | post-7 / exploitation |
| [0021](0021-convenciones-de-documentacion-y-repositorio.md) | Documentation and repository conventions | Accepted | 2 | post-7 / repository health |
| [0022](0022-repository-layout.md) | Repository layout: `crates`/`bins`/`apps`, `data` vs `experiments`, `tk-clock`, `tk-formats` | Accepted | 2 | post-7 / repository health |
| [0023](0023-repetition-draw.md) | Draw by threefold repetition: the rule, `Ruleset::repetition_draw`, the agent contract's `history`, and the search-side heuristic | Accepted | 2 | post-7 |
