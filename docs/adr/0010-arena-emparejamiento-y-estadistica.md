# ADR 0010 — Arena: árbitro, emparejamiento por pares, pentanomial, SPRT y formato de resultados

- **Estado:** Aceptado
- **Fecha:** 2026-09-13
- **Fase:** 1

## Contexto

El brief §5 Fase 1 exige árbitro con reloj y faltas, round-robin y gauntlet, cada apertura jugada dos veces con colores intercambiados, Elo con intervalo de confianza, estadística pentanomial, SPRT (`elo0 = 0`, `elo1 = 5`, `α = β = 0,05`), concurrencia configurable, semillas deterministas y resultados en `experiments/results/*.json`. Hay que concretar las fórmulas, la unidad de reproducibilidad y el formato.

## Decisión

### Árbitro

- La unidad de trabajo es la **partida**: `Referee::play(rs, opening, white, black, tc)`. Aplica la apertura, alterna `Agent::choose` con el `Budget` derivado del control de tiempo, valida cada jugada contra `legal_moves`, cronometra cada `choose` y captura pánicos con `std::panic::catch_unwind`.
- Faltas (`Forfeit`): `IllegalMove`, `Timeout` (tiempo de `choose` > `movetime + gracia`, gracia por defecto 50 ms), `Crash` (pánico). Una falta es derrota del infractor; la partida guarda el motivo. Sin `movetime` no hay pérdida por tiempo.
- Controles de tiempo de la Fase 1: `movetime`, `nodes`, `depth` (un `Budget` fijo por jugada). El reloj con base e incremento (`wtime/btime`) llega con TKP (Fase 2), porque entonces la gestión del tiempo es del motor.
- Cada partida se guarda como `Game` con cabeceras: `White`, `Black` (spec del agente), `Result`, `Termination` (`threshold|board-empty|atsyrau|max-plies|illegal-move|timeout|crash`), `Opening` (jugadas), `TimeControl`, `Seed`, `Pair`, `Ruleset`.

### Aperturas y pares

- Una apertura es un prefijo legal de `K` semijugadas. Fase 1: prefijos aleatorios deterministas (`Openings::random(rs, K, n, seed)`), o `startpos` (`K = 0`). Los prefijos aleatorios no están balanceados; lo compensa el intercambio de colores, y el libro balanceado es de la Fase 6.
- **Par**: la misma apertura jugada dos veces, con colores intercambiados. El par es la unidad estadística y de reproducibilidad: la semilla del par `i` es `splitmix64(seed ⊕ i)`, de la que se derivan las semillas de los agentes en cada partida. Los pares se ejecutan en `T` hilos que toman índices de un contador atómico y construyen sus propios agentes; los resultados se almacenan por índice, así que **el informe es idéntico con cualquier `T`** siempre que los agentes sean deterministas por semilla (los de tiempo fijo, no).
- Torneos: `Match(A, B)`, `RoundRobin([A…])` (todos los pares no ordenados), `Gauntlet(A, [B…])`. Cada emparejamiento juega `n` pares.

### Estadística

Por emparejamiento A–B, con A blanco en la primera partida del par:

- **Pentanomial**: cubo del par = (puntos de A en la partida 1 + partida 2) ∈ {0, ½, 1, 1½, 2}; se normaliza a puntuación por partida `x ∈ {0, ¼, ½, ¾, 1}`. Con `N` pares y frecuencias `n_i`: `s = Σ n_i x_i / N`, `var = Σ n_i x_i² / N − s²` (varianza **por par**).
- **Elo**: `elo(s) = −400·log10(1/s − 1)`. IC 95 %: `s ± 1,96·√(var/N)` transformado por `elo`. Con `s ∈ {0, 1}` el Elo es infinito y se informa como tal.
- **SPRT** (GSPRT logístico con aproximación normal, la fórmula de Fishtest): `s0 = 1/(1+10^(−elo0/400))`, `s1` análogo, `LLR = N·(s1 − s0)·(2s − s0 − s1) / (2·var)`. Cotas `ln(β/(1−α))` (acepta H0) y `ln((1−β)/α)` (acepta H1). Regularización: si algún cubo es cero se suma `10⁻³` a cada cubo antes de calcular `s` y `var`. El SPRT se comprueba al terminar cada par y detiene el torneo en cuanto cruza una cota; `max_pairs` es la parada de seguridad.

### Resultados

- `experiments/results/<nombre>.json`, escrito con un serializador propio (sin `serde`, ver plan D3): `{ "config": {...todo lo necesario para repetir la ejecución...}, "matches": [ { "a", "b", "pairs", "pentanomial": [n0..n4], "score", "elo", "elo_ci95": [lo, hi], "wins", "draws", "losses", "forfeits": {...}, "sprt": { "llr", "lower", "upper", "decision" } | null } ], "games_file", "elapsed_s", "games_per_s" }`. Los valores infinitos se escriben como `null` con el campo `"elo_infinite": true`.
- `experiments/results/<nombre>.tkn`: todas las partidas, separadas por una línea en blanco, cabecera `Pair` para agruparlas. Los `.tkn` masivos van en `.gitignore`; los JSON pequeños se versionan.
- `experiments/ELO.md` se actualiza a mano con cada resultado que cambie la escalera (brief §7.4).

## Consecuencias

- Toda comparación de fuerza del proyecto usa pares con colores intercambiados y se informa en pentanomial; una tabla de partidas sueltas no es un resultado válido.
- La reproducibilidad por semilla queda garantizada para agentes deterministas; los controles por tiempo solo sirven para confirmar que una mejora "sobrevive al coste real" (brief §7.2).
- Añadir un control de tiempo con reloj, un formato de apertura desde libro, o cambiar la fórmula de LLR se registra como addendum aquí o en un ADR nuevo.

## Addendum (2026-09-13) — `--sprt-min-pairs`: el LLR explotaba con muestras de 2 pares

- **Bug.** La regularización de `Pentanomial::score_and_variance` descrita
  más arriba (sumar `10⁻³` a cada cubo cuando alguno está vacío) deja la
  varianza casi a cero cuando la muestra es diminuta y muy unilateral. Con
  solo 2 pares (4 partidas, doble derrota en ambos, cubo `[2,0,0,0,0]`) el
  LLR se disparaba a valores como −7,7, muy por debajo de la cota inferior,
  y `Sprt::status` decidía `AcceptH0` con evidencia insuficiente. Se
  observó en el SPRT de la hipótesis "hoyo 3" del Paso 9
  (`fase2-sprt-eval-tuzdik-arena.json`, ver `experiments/ELO.md`).
- **Corrección** (commit `ea450f7`). `Sprt` gana un campo `min_pairs`
  (`u64`, por defecto `200`, expuesto como `--sprt-min-pairs` en
  `tk-arena-cli` y como `min_pairs` en el JSON de configuración de
  `report.rs`). `Sprt::status` sigue calculando el LLR con la fórmula del
  §Estadística sin cambios, pero la decisión se fuerza a
  `SprtDecision::Continue` mientras `p.pairs() < min_pairs`, por extremo
  que sea el LLR calculado; con `min_pairs = 0` se recupera el
  comportamiento anterior (usado en los tests de regresión de
  `crates/tk-arena/src/stats.rs`).
- **Repetición del SPRT afectado.** El match de la hipótesis "hoyo 3"
  (`ab:hash=16,eval=eval-tuzdik-arena.yaml` vs `ab:hash=16`, `nodes=20000`)
  se repitió sin SPRT a 1000 pares fijos (2000 partidas): **+28,6 Elo**
  [+15,7, +41,5], IC 95 % que no cruza cero — resultado opuesto al `H0`
  original y consistente con la lectura final del Paso 9. Cifra y fichero
  (`experiments/results/fase2-eval-tuzdik-arena-1000.json`) verificados en
  `experiments/ELO.md` (sección "Paso 9 — ajuste de la evaluación").
