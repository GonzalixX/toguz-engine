# Architecture Decision Records

Una decisión por fichero, numeradas `NNNN-titulo.md`. Formato: contexto, opciones, decisión, consecuencias. Corto (media página). Un ADR no se edita para cambiar la decisión: se escribe uno nuevo que lo reemplaza y el viejo se marca como *Reemplazado por NNNN*. Sí se admiten addenda fechados con lo que se aprendió al aplicarlo.

| Nº | Título | Estado | Fase |
| --- | --- | --- | --- |
| [0001](0001-rust-workspace-y-python.md) | Rust (workspace de Cargo) para el motor, Python/PyTorch para entrenar | Aceptado | 0 |
| [0002](0002-reglamento-como-parametro.md) | El reglamento es un valor en tiempo de ejecución, no un parámetro de tipo | Aceptado | 0 |
| [0003](0003-representacion-de-posicion-y-undo.md) | `Position` compacta (33 bytes) y `Undo` como instantánea completa | Aceptado | 0 |
| [0004](0004-zobrist.md) | Clave Zobrist: qué se hashea, tablas generadas en compilación, actualización incremental | Aceptado | 0 |
| [0005](0005-final-de-partida-y-marcador.md) | Semántica de fin de partida, atsyrau, marcador y límite de jugadas | Aceptado, con dudas abiertas (ver `docs/rules-open-questions.md`, Q2–Q5) | 0 |
| [0006](0006-codificacion-de-move.md) | `Move` de 1 byte con bit opcional para rechazar tuzdik; `MoveList` sin heap | Aceptado | 0 |
| [0007](0007-verificacion-por-perft.md) | Perft de Shambayev como especificación ejecutable; qué hacer si no cuadra | Aceptado | 0 |
| [0008](0008-notacion-tkn-y-tkfen.md) | Decisiones concretas de TK-FEN y TKN | Aceptado | 0 |
| [0009](0009-contrato-de-agente-y-score.md) | Contrato de agente (`Agent`, `Budget`, `AgentReport`) y `Score` en centésimas de piedra | Aceptado | 1 |
| [0010](0010-arena-emparejamiento-y-estadistica.md) | Arena: árbitro, emparejamiento por pares, pentanomial, SPRT y formato de resultados | Aceptado | 1 |
| [0011](0011-busqueda-pvs-tt-ordenacion.md) | Búsqueda clásica: PVS con profundización iterativa, tabla de transposición, ordenación y extensión de dominio | Aceptado | 2 |
| [0012](0012-evaluacion-por-rasgos-y-pesos.md) | Evaluación por rasgos lineales, pesos en fichero y valor de las posiciones terminales | Aceptado | 2 |
| [0013](0013-protocolo-tkp-y-motores-externos.md) | Protocolo TKP, binario `tk-engine` y motores externos en la arena | Aceptado | 2 |
| [0014](0014-tablas-de-finales-por-analisis-retrogrado.md) | Tablas de finales por análisis retrógrado: índice, algoritmo y formato | Aceptado | 3 |
| [0015](0015-nnue.md) | NNUE: dataset, abstracción de evaluador en `tk-search`, cuantización y formato de pesos | Aceptado | 4 |
| [0016](0016-mcts-gumbel-alphazero.md) | Fase 5: MCTS/UCT, red de política/valor/margen y Gumbel AlphaZero | Aceptado | 5 |
| [0017](0017-motor-competitivo.md) | Motor competitivo: red neuronal en `tk-engine` y gestión de tiempo | Aceptado | 6 |
| [0018](0018-libro-de-aperturas.md) | Libro de aperturas | Aceptado | 6 |
| [0019](0019-protocolo-de-medicion-y-seleccion-de-modelo.md) | Protocolo de medición y selección de modelo | Aceptado | 7 |
| [0020](0020-bot-de-playstrategy.md) | Bot de PlayStrategy: puente TKP propio, gestión de retos y guardado de partidas | Aceptado | post-7 / explotación |
| [0021](0021-convenciones-de-documentacion-y-repositorio.md) | Documentation and repository conventions | Aceptado | post-7 / repository health |
