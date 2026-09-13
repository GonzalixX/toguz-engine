# Plan de la Fase 1 — Arena y agentes de base

Referencia: `PROJECT_BRIEF.md` §5 Fase 1, §4.2 (contrato de agente), §7 (metodología). ADR que la justifican: 0009 (contrato de agente y `Score`), 0010 (arena: emparejamiento, pentanomial, SPRT, resultados). Fase 0 cerrada en `docs/plans/fase-0.md`.

## Objetivo

Una arena reproducible con la que medir cualquier agente contra cualquier otro, y tres agentes triviales que la ejerciten. Al terminar, `greedy-capture` gana a `random` con un Elo significativo y el informe JSON lo demuestra con su intervalo de confianza; 10.000 partidas rápidas corren sin fugas ni bloqueos.

## Alcance

**Entra:**

- `crates/tk-core/src/agent.rs`: `Agent`, `Budget`, `AgentReport`, `Score` (ADR 0009). Solo tipos y un trait; cero lógica de IA en `tk-core`.
- `crates/tk-eval`: evaluación estática mínima (`evaluate(&Position, &Ruleset, &Weights) -> Score`, material + tuzdik). Base para `greedy-eval`; la Fase 2 la sustituye por los rasgos de `docs/evaluation-features.md`.
- `crates/tk-agents`: `random` (semilla), `greedy-capture`, `greedy-eval`; registro y fábrica por nombre (`AgentSpec` → `Box<dyn Agent>`).
- `crates/tk-arena`: árbitro, aperturas, round-robin, gauntlet, estadística (pentanomial, Elo con IC, SPRT), concurrencia, informe JSON y partidas en TKN.
- `bins/tk-arena-cli`: lanzador (`match`, `round-robin`, `gauntlet`, `sprt`).
- `experiments/ELO.md`, `experiments/results/` (JSON pequeños versionados; TKN masivos en `.gitignore`).
- Tests de integración en `tests/` y benches de la arena en `benches/` si hace falta medir.

**No entra:** búsqueda (Fase 2), protocolo TKP y adaptador de Fairy-Stockfish (Fase 2, cuando exista un motor que lo hable), reloj con incremento (`wtime/btime`; llega con TKP), libro de aperturas (Fase 6), configs YAML de experimentos (§7.6; se difiere hasta tener más de un tipo de experimento — el JSON de resultados incluye la configuración completa para reproducirlo).

## Prerrequisitos

Ninguno nuevo. Dependencias: `rand` no se usa en producción (RNG propio determinista, ADR 0010); `rayon` ya está en el workspace. Serialización JSON: ver decisión D3 abajo.

## Decisiones consultadas (CLAUDE.md §Reglas de trabajo) — aprobadas 2026-09-13

- **D1** ✔ Añadir el módulo público `tk_core::agent` (trait `Agent` + tipos). Alternativa: crate `tk-agent` aparte. Recomendado `tk-core`, porque la brief define el contrato junto al del núcleo, sus tipos son todos de `tk-core`, y así `tk-search`, `tk-agents` y `tk-arena` dependen solo hacia abajo (sin ciclo `tk-agents` ↔ `tk-search`).
- **D2** ✔ `Score` como `i16` en centésimas de piedra (rango útil ±16.200 = ±162 piedras). Unidad natural del brief con resolución suficiente para pesos fraccionarios.
- **D3** ✔ JSON de resultados escrito a mano (sin `serde`). Es un único formato de salida, plano, ~30 campos; un escritor de 80 líneas evita una dependencia con derive-macros en todo el árbol. Si más adelante hace falta leer JSON/YAML (configs de §7.6), se añade `serde` entonces con su ADR.

## Pasos

Cada paso termina con fmt, clippy `-D warnings`, tests verdes y un commit convencional.

### Paso 1 — Contrato de agente (`feat(core):`)

- `tk-core::agent`: `Score`, `Budget`, `AgentReport`, `Agent` (ADR 0009).
- Tests: `Score` aritmética saturante, `from_stones`/`stones()`, orden; `Budget::default()` es ilimitado.

### Paso 2 — Evaluación mínima y agentes (`feat(agents):`)

- `tk-eval`: `Weights` con `Default`, `evaluate`. Simétrica: `evaluate(pos)` desde el punto de vista del que mueve; `-evaluate` tras un cambio de turno en posición espejo.
- `tk-agents`: RNG determinista propio (SplitMix64/xoshiro, sin dependencia), `RandomAgent::new(seed)`, `GreedyCapture` (maximiza captura inmediata, desempate determinista por RNG con semilla), `GreedyEval` (profundidad 1 con `tk-eval`, mismo desempate). `AgentSpec::parse("random:seed=7")` y `build(&AgentSpec) -> Box<dyn Agent>`.
- Tests: misma semilla → misma partida; `greedy-capture` elige `76`/`43`/… (captura 10) y nunca `19` en la apertura; `greedy-eval` prefiere ganar a no ganar en una posición de pizarra; la fábrica rechaza nombres desconocidos.

### Paso 3 — Árbitro (`feat(arena):`)

- `Referee::play(rs, opening, white, black, tc) -> GameRecord`: aplica la apertura, alterna `choose`, valida legalidad, mide tiempo, captura pánicos (`catch_unwind`), termina por `is_terminal` o por falta (`Forfeit::{IllegalMove, Timeout, Crash}`), produce `Game` con cabeceras completas (agentes, semilla, apertura, control, resultado, motivo).
- Tests: partida completa `random` vs `random` termina y conserva piedras; agente que juega ilegal pierde; agente que hace `panic!` pierde; agente que se duerme más que `movetime + gracia` pierde por tiempo; la apertura queda en el TKN.

### Paso 4 — Aperturas, emparejamiento y torneos (`feat(arena):`)

- `Openings::random(rs, plies, count, seed)`: prefijos legales deterministas; `Openings::startpos()`.
- `Pairing`: cada apertura se juega dos veces con colores intercambiados; un `Pair` es la unidad estadística.
- `Tournament::{Match, RoundRobin, Gauntlet}` generan la lista de pares; ejecución con `N` hilos (`std::thread::scope` + contador atómico), agentes construidos por hilo desde `AgentSpec`, semilla de cada par derivada de `(seed, índice)`. Resultado independiente del número de hilos.
- Tests: el mismo torneo con 1 y 4 hilos produce partidas idénticas; round-robin de 3 agentes genera los 3 emparejamientos; gauntlet de 1 contra 2 genera 2.

### Paso 5 — Estadística (`feat(arena):`)

- `Pentanomial` (cinco cubos por par), `elo_from_score`, IC 95 % por aproximación normal sobre la varianza pentanomial, `Sprt { elo0, elo1, alpha, beta }` con LLR según ADR 0010 y parada temprana en `run`.
- Tests contra valores conocidos: LLR de una tabla pentanomial dada; Elo de `s = 0,5` es 0 con IC simétrico; IC se estrecha con más pares; SPRT para en H1 con una muestra claramente favorable y en H0 con una neutra.

### Paso 6 — Informe y CLI (`feat(arena):`)

- `Report` → JSON (escritor propio, ADR 0010) en `experiments/results/<nombre>.json`; TKN de todas las partidas en `experiments/results/<nombre>.tkn` (varias partidas por fichero, separadas por línea en blanco; comprobar que `Game::from_tkn` lo admite o añadir `games_from_tkn`).
- `tk-arena-cli match|round-robin|gauntlet|sprt --agent … --games N --openings-plies K --seed S --threads T --tc movetime=… | nodes=… | depth=… --out nombre`.
- `tk-tools tkn check` acepta ficheros multipartida.
- Tests: el JSON generado se vuelve a leer con un parser mínimo del test y contiene los campos obligatorios; `tkn check` valida el fichero de la arena.

### Paso 7 — Criterio de aceptación y rendimiento (`test:` / `perf:`)

- Ejecutar `greedy-capture` vs `random`, ≥ 2.000 pares, y `sprt` con los parámetros por defecto; anotar en `experiments/ELO.md` y guardar el JSON.
- Ejecutar 10.000 partidas rápidas (`random` vs `random`, `depth=1`) con 8 hilos; comprobar memoria estable (RSS antes/después vía `verifier`) y sin bloqueos; medir partidas/s y anotarlo en `benches/RESULTS.md`.
- Round-robin de los tres agentes → primera escalera en `experiments/ELO.md`.

### Paso 8 — Documentación y cierre (`docs:`)

- `README.md` (uso de la arena), `CLAUDE.md` (estado, comandos, arquitectura de los crates nuevos), `docs/adr/README.md` (0009, 0010), addenda si algo se desvió, `docs/plans/fase-1.md` §Cierre.

## Criterios de aceptación (mapa)

| # | Criterio del brief | Dónde se comprueba |
| --- | --- | --- |
| 1 | `greedy-capture` > `random` con Elo significativo e IC en el informe | `experiments/results/fase1-greedy-capture-vs-random.json`, `experiments/ELO.md` |
| 2 | 10.000 partidas sin fugas ni bloqueos | Paso 7, anotado en `benches/RESULTS.md` |
| 3 | Aperturas jugadas dos veces con colores intercambiados | `tests/arena.rs` |
| 4 | Pentanomial, Elo con IC, SPRT (`elo0=0, elo1=5, α=β=0,05`) | `tk-arena` unit tests, Paso 5 |
| 5 | Concurrencia configurable, semillas deterministas, JSON en `experiments/results/` | `tests/arena.rs` (1 hilo ≡ 4 hilos), Paso 6 |
| 6 | Árbitro: reloj, ilegales, caídas, TKN | `tk-arena` unit tests, Paso 3 |

## Riesgos

- **Varianza de `movetime` en Windows** (resolución del temporizador, hilos compitiendo): la pérdida por tiempo con gracia pequeña puede dar falsos positivos. Mitigación: gracia por defecto generosa (50 ms), y los experimentos reproducibles se hacen por nodos/profundidad (§7.2).
- **`catch_unwind` con `panic = "abort"`** no captura nada. Mitigación: el workspace no cambia el perfil de pánico; se documenta.
- **Pentanomial con cubos vacíos** (varianza cero al principio de un SPRT). Mitigación: regularización de ADR 0010.
- **Ficheros TKN multipartida**: el parser de Fase 0 se escribió para una partida. Mitigación: comprobar en el Paso 6 y añadir un separador claro.
