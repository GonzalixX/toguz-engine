# Escalera de Elo

Referencia = `random`, fijado en Elo 0. Se elige `random` como referencia, y
no `greedy-capture`, porque es el único agente sin parámetros ajustables ni
evaluación: cualquier agente futuro (incluidos los de la Fase 2) se puede
anclar contra él sin depender de que `greedy-capture`/`greedy-eval` no
cambien. El Elo de cada agente es relativo al emparejamiento indicado, no una
escala absoluta común (no hay un único torneo que los una a todos todavía).

Metodología en todos los resultados: `tk-arena-cli`, pares con colores
intercambiados (ADR 0010), pentanomial, IC 95 % por aproximación normal.
Reproducción exacta en cada fila con el comando de la columna correspondiente.

## Índice

Marca de vigencia: `[vigente]` (la cifra sigue siendo la lectura correcta),
`[superado por §…]` (una sección posterior repite la misma medición con un
resultado distinto y mejor fundamentado) o `[invalidado]` (el propio texto de
la sección la descarta). Si una sección no aparece marcada de otro modo, es
`[vigente]`.

- [Primera escalera (Fase 1, 2026-09-13)](#primera-escalera-fase-1-2026-09-13) `[vigente]`
- [Fase 2 — `ab` (búsqueda clásica), 2026-09-13](#fase-2--ab-búsqueda-clásica-2026-09-13) `[vigente]`
- [Criterio 5 — AlphaZero (ancla externa), 2026-09-14](#criterio-5--alphazero-ancla-externa-2026-09-14) `[vigente]`
- [Fase 3 — Paso 4: sonda de tabla de finales en la búsqueda (SPRT a nodos fijos), 2026-09-15](#fase-3--paso-4-sonda-de-tabla-de-finales-en-la-búsqueda-sprt-a-nodos-fijos-2026-09-15) `[vigente]`
- [Resultados negativos / notas](#resultados-negativos--notas) `[vigente]`
- [Fase 4 — Paso 7: `ab-nnue` vs `ab-classic` (SPRT a nodos fijos), 2026-09-16](#fase-4--paso-7-ab-nnue-vs-ab-classic-sprt-a-nodos-fijos-2026-09-16) `[vigente]`
- [Fase 5 — Paso 7: `az` (gen7) vs `ab-nnue` (SPRT a igualdad de reloj), 2026-09-17](#fase-5--paso-7-az-gen7-vs-ab-nnue-sprt-a-igualdad-de-reloj-2026-09-17) `[vigente]`
- [Duelo de la red campeona contra todo el panel, 2026-09-17](#duelo-de-la-red-campeona-contra-todo-el-panel-2026-09-17) `[vigente]`
- [Fase 6 — Paso 4: libro de aperturas (ADR 0018), 2026-09-17](#fase-6--paso-4-libro-de-aperturas-adr-0018-2026-09-17) `[superado por §Fase 6 — Paso 4 (repetición)]`
- [Fase 6 — Paso 1: motor TKP vs agente en proceso, misma red, 2026-09-17](#fase-6--paso-1-motor-tkp-vs-agente-en-proceso-misma-red-2026-09-17) `[vigente]`
- [Fase 6 — Paso 4 (repetición): libro de aperturas tras el arreglo del `Score` de `az`, 2026-09-17](#fase-6--paso-4-repetición-libro-de-aperturas-tras-el-arreglo-del-score-de-az-2026-09-17) `[vigente]`
- [Fase 6 — Paso 3e: sonda de tabla de finales en `az`, 2026-09-17](#fase-6--paso-3e-sonda-de-tabla-de-finales-en-az-2026-09-17) `[vigente]`
- [Fase 6 — Paso 2: gestor de tiempo adaptativo vs trivial (ADR 0017 D5), 2026-09-17](#fase-6--paso-2-gestor-de-tiempo-adaptativo-vs-trivial-adr-0017-d5-2026-09-17) `[superado por §Fase 6 — Paso 2 (repetición)]`
- [Fase 6 — Paso 2 (repetición): gestor de tiempo adaptativo vs trivial, comparación directa (ADR 0017 D5), 2026-09-17](#fase-6--paso-2-repetición-gestor-de-tiempo-adaptativo-vs-trivial-comparación-directa-adr-0017-d5-2026-09-17) `[vigente]`
- [Fase 6 — Cierre: retrato de fuerza final, campeón completo (red + tablas de finales + libro), 2026-09-18](#fase-6--cierre-retrato-de-fuerza-final-campeón-completo-red--tablas-de-finales--libro-2026-09-18) `[vigente]`
- [Fase 7 — Bloque A: validación del instrumento (2026-09-18)](#fase-7--bloque-a-validación-del-instrumento-2026-09-18) `[vigente]`
- [Fase 7 — Bloque B: diagnóstico offline y reentrenamiento sin tocar código (2026-09-18)](#fase-7--bloque-b-diagnóstico-offline-y-reentrenamiento-sin-tocar-código-2026-09-18) `[vigente]`
- [Fase 7 — Bloque D: bucle generacional con puerta (2026-09-18)](#fase-7--bloque-d-bucle-generacional-con-puerta-2026-09-18) `[vigente]`
- [Fase 7 — Bloque E: las tres mediciones publicables (2026-09-18)](#fase-7--bloque-e-las-tres-mediciones-publicables-2026-09-18) `[vigente]`
- [Fase 7 — F: la parada por saturación, medida bajo reloj (2026-09-18)](#fase-7--f-la-parada-por-saturación-medida-bajo-reloj-2026-09-18) `[vigente]`

## Máquina de referencia

- **CPU**: AMD Ryzen 7 8845HS w/ Radeon 780M (8 núcleos / 16 hilos, 3,80 GHz
  nominal). **SO**: Windows 11 Pro 10.0.26100. Fuente: `benches/RESULTS.md`
  (tabla "2026-09-13 — línea base de la Fase 0").
- **GPU**: RTX 4060 Laptop. **RAM**: 15,3 GB. Fuente: `experiments/az-training.md`
  (tabla "Coste real de cada pieza" y nota de la ventana de repetición en
  "Estado de la campaña y siguientes pasos").
- **Toolchain**: Rust 1.98.1 (`rustc 1.98.1 (48a229cea 2026-09-01)`). Fuente:
  `benches/RESULTS.md`.

Las anotaciones de "Windows 11, 16 hilos lógicos" repetidas en el cuerpo de
este documento no se han tocado: describen la misma máquina de referencia,
repetirlas en cada sección deja cada medición autocontenida.

## Primera escalera (Fase 1, 2026-09-13)

Windows 11, 16 hilos lógicos, `--release`, reglamento kazakh, aperturas
aleatorias de 4 semijugadas, `tc=depth=1`.

| Agente | Versión / spec | Config (pares, seed) | Elo relativo | IC 95 % | Contra | Fichero |
| --- | --- | --- | --- | --- | --- | --- |
| `random` | `random:seed=…` | — | 0 (referencia) | — | — | — |
| `greedy-capture` | `greedy-capture:seed=…` | 2000 pares, seed 1 | **+647,4** | [+615,7, +685,8] | `random` | `experiments/results/fase1-greedy-capture-vs-random.json` |
| `greedy-capture` | `greedy-capture:seed=…` | 1000 pares, seed 1 | +692,3 | [+644,0, +758,4] | `random` (round-robin) | `experiments/results/fase1-round-robin.json` |
| `greedy-eval` | `greedy-eval:seed=…` (pesos por defecto `kazan=100,row=10,tuzdik=300`) | 1000 pares, seed 1 | +520,9 | [+489,0, +559,0] | `random` (round-robin) | `experiments/results/fase1-round-robin.json` |
| `greedy-eval` | ídem | 1000 pares, seed 1 | −18,8 | [−31,0, −6,6] | `greedy-capture` (round-robin) | `experiments/results/fase1-round-robin.json` |

Comandos de reproducción:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match --agent greedy-capture --agent random \
  --pairs 2000 --seed 1 --out fase1-greedy-capture-vs-random

./target/release/tk-arena-cli match --agent greedy-capture --agent random \
  --pairs 2000 --seed 1 --sprt --out fase1-sprt-greedy-capture-vs-random

./target/release/tk-arena-cli round-robin \
  --agent random --agent greedy-capture --agent greedy-eval \
  --pairs 1000 --seed 1 --out fase1-round-robin
```

Criterio de aceptación 1 del brief (Fase 1) cumplido: `greedy-capture` gana a
`random` con Elo estadísticamente significativo, IC estrecho y sin cruzar
cero.

### SPRT (`elo0=0, elo1=5, α=β=0,05`)

`fase1-sprt-greedy-capture-vs-random.json`: decide H1 tras solo 2 pares
(LLR 7,63, cota superior 2,94). Correcto para una diferencia de Elo tan
grande como esta (+647), pero **no es representativo del comportamiento del
SPRT para las diferencias pequeñas que importarán en la Fase 2**: con un
pentanomial totalmente unilateral (todo el peso en "gana greedy-capture"),
la regularización de 10⁻³ del ADR 0010 deja una varianza minúscula y el LLR
cruza la cota casi de inmediato. **Resuelto** en el commit `ea450f7`: el
SPRT ya no decide antes de `--sprt-min-pairs` (200 por defecto), justo para
evitar cerrar un emparejamiento con una muestra demasiado pequeña si la
diferencia real fuera de unos pocos Elo (ADR 0010, addendum; ver también
Criterio 5, Paso 9b SPSA).

## Fase 2 — `ab` (búsqueda clásica), 2026-09-13

Windows 11, 16 hilos lógicos (`--threads 15`), `--release`, reglamento
kazakh, aperturas aleatorias de 4 semijugadas, semilla 2, commit `bc2c214`.

### Criterio 2 (> 400 Elo sobre `greedy-eval`)

| Agente | Spec | Config (pares, seed, tc) | Elo relativo | IC 95 % | Contra | Fichero |
| --- | --- | --- | --- | --- | --- | --- |
| `ab` | `ab:hash=16` | 1000 pares, seed 2, `tc=depth=4` | **+602,4** | [+563,1, +652,2] | `greedy-eval` | `experiments/results/fase2-ab-d4-vs-greedy-eval.json` |

Criterio cumplido a la primera tanda (`depth=4`): Elo muy por encima de
+400 y el IC no lo cruza; no hizo falta repetir con `depth=6`.

### Criterio 3 (escalera de profundidad, n vs n−1)

`--tc unlimited`; cada agente usa su propio tope `ab:hash=16,depth=N`. 500
pares por escalón, seed 2. Ningún match superó los 20 s (ver tiempos).

| n | Spec A vs B | Pares | Elo relativo | IC 95 % | IC excluye 0 | Tiempo | Fichero |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2 | `depth=2` vs `depth=1` | 500 | +426,6 | [+390,8, +470,1] | sí | ~5 s | `experiments/results/fase2-ladder-d2-vs-d1.json` |
| 3 | `depth=3` vs `depth=2` | 500 | +245,2 | [+220,2, +272,6] | sí | ~5 s | `experiments/results/fase2-ladder-d3-vs-d2.json` |
| 4 | `depth=4` vs `depth=3` | 500 | +98,8 | [+79,3, +119,0] | sí | ~5 s | `experiments/results/fase2-ladder-d4-vs-d3.json` |
| 5 | `depth=5` vs `depth=4` | 500 | +143,5 | [+123,1, +164,8] | sí | ~5 s | `experiments/results/fase2-ladder-d5-vs-d4.json` |
| 6 | `depth=6` vs `depth=5` | 500 | +98,1 | [+79,4, +117,4] | sí | ~5 s | `experiments/results/fase2-ladder-d6-vs-d5.json` |
| 7 | `depth=7` vs `depth=6` | 500 | +112,5 | [+92,4, +133,4] | sí | ~9 s | `experiments/results/fase2-ladder-d7-vs-d6.json` |
| 8 | `depth=8` vs `depth=7` | 500 | +56,8 | [+38,9, +74,9] | sí | ~20 s | `experiments/results/fase2-ladder-d8-vs-d7.json` |

Todos los escalones, n = 2..8, tienen Elo positivo con IC 95 % que excluye
cero: criterio 3 cumplido. La tendencia no es monótona en magnitud (n=5 y
n=7 puntúan por encima de sus vecinos pares), esperable con 500 pares y sin
implicar nada sobre la búsqueda; no se interpreta más aquí.

Comandos de reproducción:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match --agent ab:hash=16 --agent greedy-eval \
  --tc depth=4 --pairs 1000 --seed 2 --threads 15 \
  --out fase2-ab-d4-vs-greedy-eval

# n en 2..=8
./target/release/tk-arena-cli match \
  --agent ab:hash=16,depth=N --agent ab:hash=16,depth=$((N-1)) \
  --tc unlimited --pairs 500 --seed 2 --threads 15 \
  --out fase2-ladder-dN-vs-dN-1
```

Sin faltas (`IllegalMove`/`Timeout`/`Crash`) ni partidas adjudicadas en
ningún match de esta sección.

### Paso 5 — componentes de búsqueda (SPRT a nodos fijos)

Windows 11, 16 hilos lógicos (`--threads 15`), `--release`, reglamento
kazakh, aperturas aleatorias de 4 semijugadas, semilla 5, commit `70e8065`.
`--tc nodes=20000` (control por nodos, no por reloj); SPRT con `elo0=0,
elo1=5, α=β=0,05`; tope de 20000 pares por match, agente A la variante,
agente B la base `ab:hash=16`.

| Variante | Spec A vs B | Pares jugados | Elo relativo | IC 95 % | LLR | Veredicto SPRT | Fichero |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `extend=2` | `ab:hash=16,extend=2` vs `ab:hash=16` | 346 | −67,6 | [−90,0, −45,8] | −2,95 | H0 | `experiments/results/fase2-sprt-extend2.json` |
| `extend=10` | `ab:hash=16,extend=10` vs `ab:hash=16` | 1242 | −18,2 | [−29,9, −6,6] | −2,95 | H0 | `experiments/results/fase2-sprt-extend10.json` |
| `algo=mtdf` | `ab:hash=16,algo=mtdf` vs `ab:hash=16` | 377 | −56,2 | [−76,4, −36,4] | −2,96 | H0 | `experiments/results/fase2-sprt-mtdf.json` |
| `killers=0` | `ab:hash=16,killers=0` vs `ab:hash=16` | 5662 | −1,9 | [−7,2, +3,5] | −2,95 | H0 | `experiments/results/fase2-sprt-no-killers.json` |
| `history=0` | `ab:hash=16,history=0` vs `ab:hash=16` | 5599 | −1,8 | [−7,0, +3,5] | −2,94 | H0 | `experiments/results/fase2-sprt-no-history.json` |

Los cinco matches cerraron con veredicto H0 (rechaza la hipótesis de mejora
de +5 Elo) antes de llegar a los 20000 pares tope. Nota de metodología (ver
más arriba, sección Fase 1): con diferencias de Elo grandes el SPRT decide
con pocos pares; aquí `extend=2`, `extend=10` y `algo=mtdf` decidieron con
muestras pequeñas (346, 1242 y 377 pares) porque la diferencia real es
grande y unilateral. `killers=0` y `history=0`, con Elo relativo cercano a
cero, necesitaron una muestra mucho mayor (5662 y 5599 pares) antes de que
el LLR cruzara la cota inferior; siguen siendo H0 (no hay evidencia de
mejora de +5 Elo), no una prueba de equivalencia total. Sin faltas
(`IllegalMove`/`Timeout`/`Crash`) ni partidas adjudicadas en ningún match de
esta sección.

Comandos de reproducción:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match --agent ab:hash=16,extend=2 --agent ab:hash=16 \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 5 --threads 15 \
  --out fase2-sprt-extend2

./target/release/tk-arena-cli match --agent ab:hash=16,extend=10 --agent ab:hash=16 \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 5 --threads 15 \
  --out fase2-sprt-extend10

./target/release/tk-arena-cli match --agent ab:hash=16,algo=mtdf --agent ab:hash=16 \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 5 --threads 15 \
  --out fase2-sprt-mtdf

./target/release/tk-arena-cli match --agent ab:hash=16,killers=0 --agent ab:hash=16 \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 5 --threads 15 \
  --out fase2-sprt-no-killers

./target/release/tk-arena-cli match --agent ab:hash=16,history=0 --agent ab:hash=16 \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 5 --threads 15 \
  --out fase2-sprt-no-history
```

### Paso 5 — componentes de ordenación (SPRT a tiempo fijo)

Windows 11, 16 hilos lógicos (`--threads 14`; en paralelo corría una
búsqueda monohilo de `tk-tools solve`, de ahí 14 y no 15), `--release`,
reglamento kazakh, aperturas aleatorias de 4 semijugadas, semilla 6, commit
`cbb1006`. `--tc movetime=5+100` (5 ms por jugada + 100 ms de gracia;
control por reloj, no por nodos). SPRT con `elo0=0, elo1=5, α=β=0,05`; tope
de 15000 pares por match, agente A la variante con el componente activo (o
la más cara) y agente B la base `ab:hash=16` según la fila. Antes del
primero, match de prueba de 30 pares (sin `--sprt` ni `--out`) confirmó 0
faltas por `Timeout`/`Crash`/`IllegalMove` con `movetime=5+100`; no hizo
falta ampliar la gracia a +250.

Motivo: a nodos fijos la previsualización estática no se cuenta como nodos
(su coste es de tiempo), y la tanda anterior (`killers=0`/`history=0` vs
base, H0, más arriba) solo mostró que quitarlos no mejora ≥5 Elo, no que
aporten. Aquí la pregunta es "¿el componente aporta ≥5 Elo?" (agente A =
con el componente) o, para la previsualización estática, "¿la variante más
barata mejora?".

| Variante | Spec A vs B | Pares jugados | Elo relativo | IC 95 % | LLR | Veredicto SPRT | Fichero |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `killers` | `ab:hash=16` vs `ab:hash=16,killers=0` | 4239 | −3,4 | [−9,5, +2,8] | −2,95 | H0 | `experiments/results/fase2-sprt-t-killers.json` |
| `history` | `ab:hash=16` vs `ab:hash=16,history=0` | 4363 | +8,1 | [+2,1, +14,2] | +2,97 | H1 | `experiments/results/fase2-sprt-t-history.json` |
| `static_order` (desactivada) | `ab:hash=16,static_order=0` vs `ab:hash=16` | 8469 | +5,4 | [+1,1, +9,8] | +2,96 | H1 | `experiments/results/fase2-sprt-t-no-static.json` |
| `static_min_depth=4` | `ab:hash=16,static_min_depth=4` vs `ab:hash=16` | 8515 | +5,3 | [+1,0, +9,7] | +2,95 | H1 | `experiments/results/fase2-sprt-t-static-min4.json` |
| `static_min_depth=4` vs `static_order=0` | `ab:hash=16,static_min_depth=4` vs `ab:hash=16,static_order=0` | 7510 | −0,9 | [−5,5, +3,8] | −2,98 | H0 | `experiments/results/fase2-sprt-t-static-min4-vs-off.json` |

Pregunta que responde cada fila: `killers` — ¿tener killers aporta ≥5 Elo
sobre no tenerlos, a tiempo fijo? (A = con killers). `history` — la misma
pregunta para el historial (A = con historial). `static_order`
(desactivada) — ¿desactivar la previsualización estática (más barata por
jugada) mejora ≥5 Elo sobre tenerla siempre activa? (A = sin
previsualización). `static_min_depth=4` — ¿restringir la previsualización
estática a profundidad restante ≥4 (más barata, se activa en menos nodos)
mejora ≥5 Elo sobre aplicarla siempre? (A = con el umbral).
`static_min_depth=4` vs `static_order=0` — ¿la previsualización estática
limitada a profundidad restante ≥4 aporta ≥5 Elo frente a no tener
previsualización estática en absoluto? (A = con el umbral de profundidad,
B = previsualización desactivada del todo).

`killers` cerró en H0 (sin evidencia de que aporte ≥5 Elo a tiempo fijo).
`history`, `static_order` (desactivada) y `static_min_depth=4` cerraron en
H1: la fila de `history` mide "con historial" (A) contra "sin" (B), así
que el +8,1 favorece tenerlo; las dos filas de previsualización estática
miden la variante más barata (A) contra tenerla siempre activa (B), y
ambas ganan Elo. Ningún match llegó al tope de 15000 pares. Sin faltas
(`IllegalMove`/`Timeout`/`Crash`) ni partidas adjudicadas en ningún match
de esta sección; tiempo total de los cuatro matches ≈ 2097 s (~35 min).

La fila `static_min_depth=4` vs `static_order=0` es un match aparte, con
parámetros propios: semilla 7, `--threads 15`, `--pairs 15000` (tope),
commit `f7b5257` (binario de `tk-arena-cli` compilado en ese commit; el
`HEAD` del repositorio avanzó a `f32f3af` durante la ejecución por trabajo
en paralelo de otro agente, sin afectar al binario ya compilado que corrió
el match). Compara directamente las dos variantes de previsualización
estática entre sí (ninguna es la base `ab:hash=16` sin modificar), para
saber si restringir por profundidad aporta algo sobre no tener
previsualización en absoluto. Terminó en H0 a los 7510 pares (no llegó al
tope de 15000): −0,9 Elo [−5,5, +3,8], sin evidencia de que el umbral de
profundidad ≥4 mejore ≥5 Elo sobre no previsualizar nada. A diferencia del
resto de la sección, este match sí registró `Timeout`: 29 partidas
adjudicadas contra A y 37 contra B (0 `IllegalMove`, 0 `Crash`); con 15
hilos (uno más que en los matches anteriores de esta sección, a 14) y
`movetime=5+100` el margen de gracia se agotó ocasionalmente. No hay
`IllegalMove` ni `Crash`, por lo que el experimento no queda invalidado,
pero la tasa de timeouts (66 de 15020 partidas, ~0,44 %) es una anomalía a
tener en cuenta frente al resto de la sección (0 timeouts). Tiempo total:
603,5 s (~10 min).

Comandos de reproducción:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match --agent ab:hash=16 --agent ab:hash=16,killers=0 \
  --tc movetime=5+100 --pairs 30 --seed 6 --threads 14 --quiet

./target/release/tk-arena-cli match --agent ab:hash=16 --agent ab:hash=16,killers=0 \
  --tc movetime=5+100 --sprt --elo0 0 --elo1 5 --pairs 15000 --seed 6 --threads 14 --quiet \
  --out fase2-sprt-t-killers

./target/release/tk-arena-cli match --agent ab:hash=16 --agent ab:hash=16,history=0 \
  --tc movetime=5+100 --sprt --elo0 0 --elo1 5 --pairs 15000 --seed 6 --threads 14 --quiet \
  --out fase2-sprt-t-history

./target/release/tk-arena-cli match --agent ab:hash=16,static_order=0 --agent ab:hash=16 \
  --tc movetime=5+100 --sprt --elo0 0 --elo1 5 --pairs 15000 --seed 6 --threads 14 --quiet \
  --out fase2-sprt-t-no-static

./target/release/tk-arena-cli match --agent ab:hash=16,static_min_depth=4 --agent ab:hash=16 \
  --tc movetime=5+100 --sprt --elo0 0 --elo1 5 --pairs 15000 --seed 6 --threads 14 --quiet \
  --out fase2-sprt-t-static-min4

./target/release/tk-arena-cli match --agent ab:hash=16,static_min_depth=4 \
  --agent ab:hash=16,static_order=0 \
  --tc movetime=5+100 --sprt --elo0 0 --elo1 5 --pairs 15000 --seed 7 --threads 15 --quiet \
  --out fase2-sprt-t-static-min4-vs-off
```

### Paso 9 — ajuste de la evaluación (SPRT)

Windows 11, 16 hilos lógicos (`--threads 15` a nodos fijos, `--threads 14`
en el match a tiempo fijo), `--release`, reglamento kazakh, aperturas
aleatorias de 4 semijugadas, semilla 9 (semilla 10 en el match a tiempo
fijo), commit `384276f` (la búsqueda de este commit ya no tiene killers ni
ordenación estática, a diferencia del Paso 5). `--tc nodes=20000` en los
cinco primeros matches (control por nodos); el sexto repite la pregunta de
movilidad con `--tc movetime=5+100` (5 ms por jugada + 100 ms de gracia)
porque la movilidad cuenta jugadas legales de ambos lados y a nodos fijos
ese coste no se refleja. SPRT con `elo0=0, elo1=5, α=β=0,05`; tope de 20000
pares por match.

Configuraciones (YAML plano que sobrescribe `Weights::default()`; la base
`ab:hash=16` sin `eval=` usa los pesos por defecto de `tk-eval::Weights`:
`tuzdik_pit=[150,250,300,300,350,350,350,250,200]` — la jerarquía de
maestros del brief §5, 5-6-7 > 3-4 > 2-8 > 1 —, `parity=15`, `mobility=20`):

- `eval-tuzdik-masters.yaml`: idéntico a los valores por defecto; existe
  solo para nombrar la hipótesis "jerarquía de maestros" del Paso 9, no se
  ha usado como brazo aparte porque B ya es la base sin modificar.
- `eval-tuzdik-arena.yaml`: hipótesis "hoyo 3" de Toguz Arena (el hoyo 3 es
  el óptimo por "tráfico"); `tuzdik_pit=[200,300,400,350,300,250,250,250,200]`,
  mismo valor total aproximado que la jerarquía de maestros, redistribuido.
- `eval-tuzdik-uniform.yaml`: hipótesis nula, el hoyo no importa;
  `tuzdik=280` (mismo valor en los nueve hoyos, la media de la jerarquía de
  maestros).
- `eval-no-mobility.yaml`: `mobility=0`, resto como los valores por defecto.
- `eval-no-parity.yaml`: `parity=0`, resto como los valores por defecto.

| Pregunta | Spec A vs B | TC | Pares jugados | Elo relativo | IC 95 % | LLR | Veredicto SPRT | Fichero |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ~~¿"hoyo 3" (arena) mejora ≥5 Elo sobre la jerarquía de maestros?~~ | ~~`ab:hash=16,eval=eval-tuzdik-arena.yaml` vs `ab:hash=16`~~ | ~~nodes=20000~~ | ~~2~~ | ~~−1161,5~~ | ~~[−inf, −536,5]~~ | ~~−7,74~~ | ~~H0~~ | **invalidado**: SPRT cerrado con 2 pares (4 partidas, doble derrota en ambos) por varianza casi nula en una muestra diminuta, defecto de la estadística de la arena que se está corrigiendo aparte — ver fila siguiente. `experiments/results/fase2-sprt-eval-tuzdik-arena.json` |
| Repetición sin SPRT, pares fijos: ¿"hoyo 3" (arena) mejora sobre la jerarquía de maestros? | `ab:hash=16,eval=experiments/configs/eval-tuzdik-arena.yaml` vs `ab:hash=16` | nodes=20000 | 1000 (2000 partidas) | **+28,6** | [+15,7, +41,5] | n/a (sin SPRT) | — | `experiments/results/fase2-eval-tuzdik-arena-1000.json` |
| ¿el peso uniforme mejora ≥5 Elo sobre la jerarquía de maestros? | `ab:hash=16,eval=eval-tuzdik-uniform.yaml` vs `ab:hash=16` | nodes=20000 | 593 | +46,9 | [+29,7, +64,2] | +2,95 | H1 | `experiments/results/fase2-sprt-eval-tuzdik-uniform.json` |
| Desempate: ¿"hoyo 3" (arena) mejora ≥5 Elo sobre el uniforme (ganador)? | `ab:hash=16,eval=eval-tuzdik-arena.yaml` vs `ab:hash=16,eval=eval-tuzdik-uniform.yaml` | nodes=20000 | 1074 | −21,2 | [−33,7, −8,8] | −2,96 | H0 | `experiments/results/fase2-sprt-eval-tuzdik-desempate.json` |
| ¿la movilidad aporta ≥5 Elo? (A = con movilidad) | `ab:hash=16` vs `ab:hash=16,eval=eval-no-mobility.yaml` | nodes=20000 | 452 | +59,4 | [+39,8, +79,3] | +2,94 | H1 | `experiments/results/fase2-sprt-eval-mobility.json` |
| ¿la paridad aporta ≥5 Elo? (A = con paridad) | `ab:hash=16` vs `ab:hash=16,eval=eval-no-parity.yaml` | nodes=20000 | 1100 | −18,8 | [−30,7, −7,0] | −2,95 | H0 | `experiments/results/fase2-sprt-eval-parity.json` |
| ¿la movilidad aporta ≥5 Elo, a tiempo fijo? (repite la fila anterior, A = con movilidad) | `ab:hash=16` vs `ab:hash=16,eval=eval-no-mobility.yaml` | movetime=5+100 | 339 | +77,6 | [+54,9, +101,1] | +2,94 | H1 | `experiments/results/fase2-sprt-t-eval-mobility.json` |

Ningún match llegó al tope de 20000 pares; el primero (`eval-tuzdik-arena`)
decidió con solo 2 pares (4 partidas, doble derrota en ambos pares:
pentanomial `[2,0,0,0,0]`) porque la diferencia es tan extrema y unilateral
que el LLR cruza la cota inferior casi de inmediato — mismo patrón de
metodología señalado en el Paso 5 para `extend=2`/`extend=10`/`algo=mtdf`.
Los demás matches decidieron entre 339 y 1100 pares. Sin faltas
(`IllegalMove`/`Timeout`/`Crash`) ni partidas adjudicadas en ningún match
de esta sección (`forfeits` a 0 en los seis ficheros JSON). Tiempo total de
los seis matches ≈ 251 s (~4 min).

Lectura literal de los veredictos (sin interpretar más allá): la hipótesis
"hoyo 3" de Toguz Arena no mejora sobre la jerarquía de maestros (H0, de
hecho pierde con claridad) ni sobre el peso uniforme (H0, desempate). El
peso uniforme sí mejora sobre la jerarquía de maestros (H1, +46,9 Elo). La
movilidad aporta ≥5 Elo tanto a nodos fijos (H1, +59,4) como a tiempo fijo
(H1, +77,6). La paridad no muestra evidencia de aportar ≥5 Elo a nodos
fijos; el match terminó en H0 con un Elo relativo negativo (−18,8) para la
variante con paridad activada.

**Nota (2026-09-13):** la fila "hoyo 3" (arena) de la tabla anterior está
invalidada: el SPRT decidió H0 con solo 2 pares (4 partidas, doble derrota
en ambos) por varianza casi nula en una muestra diminuta, un defecto de la
estadística de la arena que se está corrigiendo aparte, no una propiedad
real del emparejamiento. La repetición sin SPRT, a 1000 pares fijos
(`fase2-eval-tuzdik-arena-1000.json`, mismo commit `384276f`, semilla 9,
`nodes=20000`, `--threads 15`), da el resultado contrario: A (`eval=
eval-tuzdik-arena.yaml`) gana a B (`ab:hash=16` sin modificar) con **+28,6
Elo** [+15,7, +41,5] sobre 2000 partidas, IC 95 % que no cruza cero. Sin
faltas (`IllegalMove`/`Timeout`/`Crash`) en ninguno de los dos agentes;
67,7 s de duración. No se reinterpreta aquí el resto de la sección (peso
uniforme, movilidad, paridad): sus veredictos SPRT decidieron con muestras
de 339 a 1100 pares, muy por encima de los 2 pares degenerados de esta
fila, y quedan como están.

Comandos de reproducción:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match \
  --agent ab:hash=16,eval=experiments/configs/eval-tuzdik-arena.yaml --agent ab:hash=16 \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 9 --threads 15 --quiet \
  --out fase2-sprt-eval-tuzdik-arena
# invalidado (ver fila anterior); repetido sin SPRT, a pares fijos, con el
# binario del commit 384276f (sin recompilar, ver nota más abajo):
./target/release/tk-arena-cli match \
  --agent ab:hash=16,eval=experiments/configs/eval-tuzdik-arena.yaml --agent ab:hash=16 \
  --tc nodes=20000 --pairs 1000 --seed 9 --threads 15 --quiet \
  --out fase2-eval-tuzdik-arena-1000

./target/release/tk-arena-cli match \
  --agent ab:hash=16,eval=experiments/configs/eval-tuzdik-uniform.yaml --agent ab:hash=16 \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 9 --threads 15 --quiet \
  --out fase2-sprt-eval-tuzdik-uniform

./target/release/tk-arena-cli match \
  --agent ab:hash=16,eval=experiments/configs/eval-tuzdik-arena.yaml \
  --agent ab:hash=16,eval=experiments/configs/eval-tuzdik-uniform.yaml \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 9 --threads 15 --quiet \
  --out fase2-sprt-eval-tuzdik-desempate

./target/release/tk-arena-cli match \
  --agent ab:hash=16 --agent ab:hash=16,eval=experiments/configs/eval-no-mobility.yaml \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 9 --threads 15 --quiet \
  --out fase2-sprt-eval-mobility

./target/release/tk-arena-cli match \
  --agent ab:hash=16 --agent ab:hash=16,eval=experiments/configs/eval-no-parity.yaml \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 9 --threads 15 --quiet \
  --out fase2-sprt-eval-parity

./target/release/tk-arena-cli match \
  --agent ab:hash=16 --agent ab:hash=16,eval=experiments/configs/eval-no-mobility.yaml \
  --tc movetime=5+100 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 10 --threads 14 --quiet \
  --out fase2-sprt-t-eval-mobility
```

### Paso 9b — pesos ajustados con Texel (SPRT)

Windows 11, 16 hilos lógicos (`--threads 15` en el SPRT a nodos fijos,
`--threads 14` en la confirmación a tiempo fijo), `--release`, reglamento
kazakh, aperturas aleatorias de 4 semijugadas, semilla 11 (semilla 12 en la
confirmación a tiempo fijo), commit `7af3ed4`. Candidato:
`experiments/configs/eval-texel-paso9b.yaml`, ajuste Texel/logístico
(`python/tuning/texel.py`) sobre el corpus `experiments/corpus/texel-{a,b,c}.tkn`
(~512k posiciones), log-loss 0,4949 → 0,4267. SPRT con `elo0=0, elo1=5,
α=β=0,05`; tope de 20000 pares por match.

El primer match (`--tc nodes=20000`) se lanzó con agente A = `ab:hash=16`
(base) y agente B = el candidato Texel, probando la hipótesis "¿A mejora ≥5
Elo sobre B?". El SPRT decidió H0 para esa hipótesis, pero el Elo relativo de
A es fuertemente negativo con IC 95 % que no cruza cero (A pierde, no hay
empate). Elo, IC y pentanomial son simétricos ante el intercambio de
etiquetas A/B (son las mismas partidas), así que este resultado equivale
exactamente a H1 (LLR +2,95) para la pregunta que interesa de verdad: "¿el
candidato Texel mejora ≥5 Elo sobre la base?". La confirmación a tiempo fijo
se lanzó ya con el candidato como agente A para que la tabla se lea en la
dirección correcta, y decidió H1 de forma directa.

| Pregunta | Spec A vs B | TC | Pares jugados | Elo relativo | IC 95 % | LLR | Veredicto SPRT | Fichero |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ¿la base mejora ≥5 Elo sobre el candidato Texel? (orden tal cual se lanzó) | `ab:hash=16` vs `ab:hash=16,eval=experiments/configs/eval-texel-paso9b.yaml` | nodes=20000 | 712 | −35,0 | [−50,9, −19,3] | −2,95 | H0 (equivale a H1 para "Texel mejora" al invertir el orden, ver nota arriba) | `experiments/results/fase2-sprt-texel-paso9b.json` |
| ¿el candidato Texel mejora ≥5 Elo sobre la base? (confirmación a tiempo fijo, candidato = A) | `ab:hash=16,eval=experiments/configs/eval-texel-paso9b.yaml` vs `ab:hash=16` | movetime=5+100 | 839 | **+36,6** | [+21,6, +51,7] | +2,95 | H1 | `experiments/results/fase2-sprt-t-texel-paso9b.json` |

Ambos matches decidieron muy por debajo del tope de 20000 pares. Sin faltas
(`illegal-move`/`timeout`/`crash`) ni partidas adjudicadas en ninguno de los
dos agentes de ninguno de los dos matches (`forfeits` a 0 en ambos ficheros
JSON). Tiempo total: 38,6 s (nodos fijos) + 79,5 s (tiempo fijo) ≈ 118 s.

Lectura literal: el SPRT a nodos fijos y su confirmación a tiempo fijo
coinciden en que los pesos ajustados con Texel del Paso 9b ganan con un
margen amplio y estadísticamente significativo (~35–37 Elo, IC que no cruza
cero en ninguno de los dos controles) sobre los pesos por defecto vigentes
de `Weights::default()`. Cumple el criterio de validación del plan (SPRT a
nodos fijos + confirmación a tiempo fijo, ambos a favor del candidato). No
se ha tocado `Weights::default()` ni `eval-default.yaml`: queda pendiente de
que el coordinador decida el cambio a la vista de este resultado.

Comandos de reproducción:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match --agent "ab:hash=16" \
  --agent "ab:hash=16,eval=experiments/configs/eval-texel-paso9b.yaml" \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 11 --threads 15 --quiet \
  --out fase2-sprt-texel-paso9b

./target/release/tk-arena-cli match \
  --agent "ab:hash=16,eval=experiments/configs/eval-texel-paso9b.yaml" --agent "ab:hash=16" \
  --tc "movetime=5+100" --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 12 --threads 14 --quiet \
  --out fase2-sprt-t-texel-paso9b
```

### Paso 9b — SPSA sobre los pesos Texel

Windows 11, 16 hilos lógicos, `--release`, reglamento kazakh, aperturas
aleatorias de 4 semijugadas, commit `eccd8a5`. `python/tuning/spsa.py`
partiendo de `experiments/configs/eval-default.yaml` (los pesos Texel
vigentes del Paso 9b): `--iterations 40 --pairs-per-iter 150 --nodes 20000
--threads 6 --seed 21 --out paso9b` (constantes de ganancia por defecto del
script: `a=2.0, c=10.0, alpha=0.602, gamma=0.101`). `--threads 6` para no
competir en exceso con el proceso de Criterio 5 (puente AlphaZero) corriendo
en paralelo. 40 iteraciones × 150 pares (300 partidas) por iteración a
`nodes=20000`; ~15 minutos de reloj en total.

Al lanzar `spsa.py` por primera vez de verdad se encontró un gap real (no un
bug de cálculo, sino de interfaz): el script no exponía `--threads`, así que
cada iteración habría usado por defecto todos los núcleos disponibles (16),
compitiendo de lleno con el proceso de Criterio 5. Corregido sin tocar el
algoritmo: `--threads` añadido como parámetro opcional en `_parse_args` y
reenviado a `tk-arena-cli match` en `run_match` (`python/tuning/spsa.py`).
`python/tuning/tests/test_spsa.py` (5 tests, matemática pura del update rule y los
gain schedules) sigue en verde tras el cambio.

Traza de convergencia completa (40 filas) en
`experiments/results/spsa-paso9b-trace.csv`. El score cabeza a cabeza
`theta+` vs `theta-` osciló entre 0,335 y 0,650 por iteración (media 0,5195,
desviación típica 0,096 sobre 40 iteraciones — error estándar de la media
≈0,015, la media no se distingue de 0,5 dentro del ruido), y el Elo relativo
por iteración entre −119,1 y +107,5. Muestreo cada 10 iteraciones (columna
final = desviación máxima acumulada, sobre cualquiera de los 15 pesos
libres, respecto al valor de partida):

| Iteración | score(+ vs −) | Elo | máx `|Δ peso|` acumulada |
| --- | --- | --- | --- |
| 1 | 0,648 | +106,3 | 0,011 |
| 10 | 0,443 | −39,5 | 0,065 |
| 20 | 0,442 | −40,7 | 0,102 |
| 30 | 0,392 | −76,5 | 0,123 |
| 40 | 0,443 | −39,5 | 0,152 (máximo, en `row_stones`) |

Con `a=2, c=10` por defecto, el paso efectivo por iteración es demasiado
pequeño frente al ruido de una sola partida a 150 pares: la desviación
máxima acumulada en 40 iteraciones, para cualquiera de los 15 pesos libres,
fue 0,152 (`row_stones`) — muy por debajo de 0,5. Al redondear a entero
(`int(round(...))`, como hace `save_weights`), los pesos finales de SPSA son
**exactamente iguales** a los de partida: `experiments/configs/eval-spsa-paso9b.yaml`
y `experiments/configs/eval-default.yaml` coinciden en las 19 claves,
byte a byte salvo el bloque de comentarios (`diff` confirmado a mano).

#### Validación (SPRT)

Dado que el candidato final de SPSA es idéntico a los pesos Texel vigentes,
la validación (mismo patrón que el Paso 9b de Texel) es en este caso un test
de equivalencia A=A; se lanzó igual para tener la cifra formal, con el mismo
criterio SPRT (`elo0=0, elo1=5, α=β=0,05`) y tope de 20000 pares.

| Pregunta | Spec A vs B | TC | Pares jugados | Elo relativo | IC 95 % | LLR | Veredicto SPRT | Fichero |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ¿el candidato SPSA mejora ≥5 Elo sobre la base Texel? | `ab:hash=16` vs `ab:hash=16,eval=experiments/configs/eval-spsa-paso9b.yaml` | nodes=20000 | 200 | −0,0 | [−0,17, +0,17] | −1656,66 | H0 | `experiments/results/fase2-sprt-spsa-paso9b.json` |

Decidido en el mínimo de 200 pares que impone `--sprt-min-pairs` (LLR ya
extremo). Pentanomial `[0, 0, 200, 0, 0]`: los 200 pares terminaron todos
1-1 o ½-½ (score exactamente 0,5 par a par; `wins:190, draws:20, losses:190`
sobre las 400 partidas individuales) — coherente con dos evaluadores bit a
bit idénticos jugando a nodos fijos (búsqueda determinista, ADR de
reproducibilidad del §invariantes). Sin faltas (`illegal-move`/`timeout`/
`crash`) en ninguno de los dos agentes (`forfeits` a 0 en el JSON). Tiempo
total del match ≈3 s.

SPRT decide H0: SPSA no mejora sobre Texel porque, con el presupuesto
lanzado (40 iteraciones × 150 pares, `a=2, c=10` por defecto), no llegó a
producir un candidato distinto del punto de partida. Según el criterio del
paso (D5, CLAUDE.md §7.1): **no se toca `Weights::default()` ni
`eval-default.yaml`**; los pesos vigentes siguen siendo los de Texel del
Paso 9b. No procede la confirmación a tiempo fijo (condicionada a que el
SPRT decida a favor del candidato, y aquí no lo hace). El YAML del intento
se guarda igualmente en `experiments/configs/eval-spsa-paso9b.yaml` como
registro del experimento negativo.

Lectura para el coordinador: esto no es evidencia de que SPSA "pierda"
frente a Texel en sentido fuerte — no llegó a explorar el espacio de pesos
con este presupuesto —, sino de que las constantes de ganancia por defecto
del script (`a=2.0, c=10.0`, "arbitrarias" según su propio docstring) son
demasiado conservadoras para el rango de magnitudes de estos pesos (de 11 en
`transit` a 1359 en `tuzdik_pit_2`) frente al ruido de una partida cabeza a
cabeza a 150 pares (desviación típica del Elo por iteración de ese orden).
Sin relanzar con `a`/`c` mayores — una decisión de diseño del experimento,
no un bug, y fuera del alcance de esta sesión — no hay manera de distinguir
"SPSA no ha tenido tiempo de moverse" de "SPSA confirmaría que estos pesos
ya son un óptimo local"; ese siguiente paso queda pendiente de que el
coordinador decida si merece la pena.

Comandos de reproducción:

```sh
cargo build --release -p tk-arena-cli

cd python/tuning
uv run python spsa.py --start-weights ../../experiments/configs/eval-default.yaml \
  --iterations 40 --pairs-per-iter 150 --nodes 20000 --threads 6 --seed 21 \
  --out paso9b
cd ../..

./target/release/tk-arena-cli match --agent "ab:hash=16" \
  --agent "ab:hash=16,eval=experiments/configs/eval-spsa-paso9b.yaml" \
  --tc nodes=20000 --sprt --elo0 0 --elo1 5 --pairs 20000 --seed 31 --threads 6 --quiet \
  --out fase2-sprt-spsa-paso9b
```

## Criterio 5 — AlphaZero (ancla externa), 2026-09-14

Fairy-Stockfish no implementa togyzkumalak (decisión del Paso 7,
`docs/plans/fase-2.md`); el ancla externa sustituta es el motor AlphaZero de
terceros `third_party/alpha_zero_toguz_Qumalaq` (checkpoint
`training_steps_4800.ckpt`) vía el puente TKP
`python/alphazero-bridge/tkp_bridge.py`. `ab:hash=16` (búsqueda clásica,
sin ajuste de pesos más allá del Paso 9b) contra el puente, a igualdad de
`movetime`, reglamento kazakh, aperturas aleatorias de 4 semijugadas, semilla
1, `--threads 4`, commit del binario `7af3ed4` (los controles de 100 ms y
500 ms); el 3er intento de `movetime=1000` corrió con el binario `33a41d6`
(dentro del árbol de `9a6f943`), ver nota de comandos de reproducción más
abajo. Especificación del agente TKP (común a los tres controles, solo
cambia `movetime`):

```
tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=15000
```

Modo `Rules=kazakh` únicamente (comparación más justa: el árbitro de la
arena aplica siempre `Ruleset::kazakh()`). El modo `native` queda pendiente
por presupuesto de tiempo (ver nota al final de la sección).

| Control | Pares jugados | +/=/− (para `ab`) | Score | Elo | IC 95 % | Forfeits | Fichero |
| --- | --- | --- | --- | --- | --- | --- | --- |
| movetime=100 | 200 | +399 =0 −1 | 0,9975 | +1039,5¹ | [+850,6, +inf] | 0 | `experiments/results/2026-09-14_fase2-criterio5-kazakh-100ms.json` |
| movetime=500 | 200 | +396 =1 −3 | 0,9912 | +821,4 | [+699,5, +2249,4] | 3 timeout (lado `ab`) | `experiments/results/2026-09-14_fase2-criterio5-kazakh-500ms.json` |
| movetime=1000 | **112/200 (parcial, detenido a propósito)** | no disponible (sin `.json`, ver score/Elo) | 0,987 | +746,6¹ | [+613,8, +inf] | 1 crash (lado `tkp`, no invalida) | no generado (match no completado; log en `experiments/results/logs/criterio5-kazakh-1000ms.attempt3-threads2.log`) |

¹ El JSON de `movetime=100` tiene `"elo": null` (`"elo_infinite": true`, caso
límite de la fórmula con score 0,9975); la cifra +1039,5 y la de
`movetime=1000` (sin `.json` en absoluto, match no completado) proceden del
log de progreso de `tk-arena-cli`, no de un campo `elo` de fichero JSON.

Veredicto (100 ms y 500 ms completos, sin SPRT — match a pares fijos;
1000 ms parcial a 112/200 pares, detenido por decisión, no por fallo): **`ab`
gana con margen aplastante en los tres controles**, IC 95 % muy por encima de
0 en todos. Con `movetime=500` hubo 3 partidas adjudicadas por `timeout` del
lado de `ab` (no de la evaluación, del reloj): con 4 partidas TKP
concurrentes en la misma máquina la contención de CPU hizo que la búsqueda
de `ab` superase el margen de gracia (`movetime + 50 ms`) en 3 de 400
jugadas; no es `IllegalMove` ni `Crash`, no invalida el experimento (el
resultado agregado sigue siendo un dominio claro de `ab`), pero se deja
anotado como anomalía. Con `movetime=1000` (3er intento, ver abajo) hubo 1
`Crash` del lado del puente `tkp` alrededor del par 62-63, contenido a esa
partida sin abortar el match completo — la primera vez que este fallo de
infraestructura no tira todo el torneo abajo, evidencia directa de que el
fix del commit `33a41d6` funciona como se esperaba. En ningún control hubo
`IllegalMove` ni `Crash` del lado de `ab`. Criterio 5 (cumple si `ab` gana a
igualdad de tiempo): **superado en los tres controles** — 100 ms y 500 ms
con resultado completo, 1000 ms con resultado parcial (112/200 pares) pero
la tendencia ya es inequívoca y consistente con los otros dos.

**Anomalía — 1er intento de `movetime=1000` (`--threads 4`) inválido.** El
proceso colapsó en el pair 71/200 (`agent panicked: tkp engine
alphazero-toguz-qumalaq: timed out waiting for the engine`, dos veces, en
los pairs 48–49; el puente cayó del todo poco después con
`OSError: [Errno 22] Invalid argument` al escribir en `stdout` tras el
`timeout=15000` del saludo) y `tk-arena-cli` abortó todo el `match` sin
escribir `.json`/`.tkn` (`failed to build external agent: timed out waiting
for the engine`). Con `movetime=1000` cuatro partidas concurrentes del
puente (PyTorch por proceso) saturaron la máquina lo bastante para que el
arranque de un quinto proceso (siguiente par) superase los 15 s de saludo.
Log conservado en
`experiments/results/logs/criterio5-kazakh-1000ms.attempt1-FAILED.log`. Se
relanzó con `--threads 2` (autorizado explícitamente por la tarea: "si ves
timeouts, reduce `--threads`").

**Anomalía — 2º intento de `movetime=1000` (`--threads 2`) también
inválido.** Mismo fallo, algo más tarde: `agent panicked: tkp engine
alphazero-toguz-qumalaq: timed out waiting for the engine` en el pair 77/200
y `tk-arena-cli` abortó el `match` entero sin escribir `.json`/`.tkn`. Log en
`experiments/results/logs/criterio5-kazakh-1000ms.attempt2-threads2-FAILED.log`.
Que el fallo aparezca a un número de partidas similar (≈140–155 procesos
`uv run` lanzados en total, contando ambos colores) con `--threads 4` y con
`--threads 2` apunta a una degradación acumulada con el número de procesos
del puente arrancados en la sesión (posible fuga de recursos del proceso
`uv`/Python en Windows — descriptores, caché, o similar) más que a
contención de CPU por paralelismo de la arena: bajar los hilos no lo evitó,
solo retrasó dos pares el punto de fallo. No se ha intentado un tercer
relanzamiento (con `--threads 1` sería aún más lento y no hay indicio de que
evite el problema); **`movetime=1000` en modo `kazakh` queda sin resultado
válido** tras estos dos intentos.

**Hipótesis de la fuga de recursos descartada.** El diagnóstico posterior
(bug-hunter, Paso 7) confirmó que la causa real de los dos abortos era el
portátil entrando en *modern standby* a mitad de ejecución (causa externa a
la sesión), no una fuga de recursos del proceso `uv`/Python — medición
exhaustiva, sin indicios de fuga (ADR 0013, addendum 2026-09-14). El
razonamiento de arriba se deja tal cual por ser el diagnóstico en el
momento; la hipótesis de fuga queda descartada como explicación de estos
dos abortos.

**3er intento de `movetime=1000` (`--threads 2`), tras el fix del commit
`33a41d6`.** Relanzado el mismo comando exacto que el 2º intento, ya con el
fix de `tk-arena-cli` que hace que un `spawn` fallido de un motor externo a
mitad de torneo ya no aborte el match completo (solo la partida afectada,
como `Forfeit::Crash`) y con el `timeout=` del spec del agente protegiendo
como suelo mínimo la espera de un `go`. Arrancado a las 17:54:41, avanzó de
forma sana durante horas (confirmado con tiempo de CPU de `tk-arena-cli.exe`
creciendo en paralelo al reloj, sin señales de cuelgue) hasta **112/200
pares** (score 0,987, Elo +746,6 [+613,8, +inf]), muy por delante de donde
habían muerto los dos intentos anteriores (pares 71 y 77). Alrededor del par
62-63 se repitió exactamente el mismo fallo del puente visto en los dos
intentos anteriores (`OSError: [Errno 22] Invalid argument` al hacer
`flush()` sobre `stdout` durante el saludo `tkp`, con el traceback completo
en el log) — pero esta vez **el match no abortó**: la partida afectada quedó
como forfeit (`Crash` del lado `tkp`, sin mensaje de `agent panicked` en la
salida, a diferencia de los intentos 1 y 2) y el torneo continuó con
normalidad hasta el par 112 (score se mantuvo en 1,000 justo antes y después
del incidente, es decir, ese forfeit no le costó la partida a `ab`). Esto es
la confirmación práctica de que el fix del commit `33a41d6` funciona como se
pretendía.

El experimento se detuvo **por decisión explícita del coordinador** a las
00:06-00:07 del 15/09 (no por un fallo): el portátil había vuelto a
suspenderse al cerrar la tapa, y con la tendencia ya inequívoca en los tres
controles no se consideró necesario invertir el tiempo (a este ritmo,
~1,4 min/par con `--threads 2`, quedaban horas para los 200 pares) en
completarlo. Se mató el árbol de procesos completo (`taskkill /PID 94060 /T
/F`, PID nativo de `tk-arena-cli.exe`) y se confirmó que no quedaron
procesos `python.exe`/`uv.exe` huérfanos. Al no completar el match, `tk-arena-cli`
no llegó a escribir `.json`/`.tkn` (es un comportamiento esperado del
binario, no un bug: solo escribe al terminar); el único registro es el log
de progreso en
`experiments/results/logs/criterio5-kazakh-1000ms.attempt3-threads2.log`,
conservado. Nota de precisión: el coordinador citó como última línea
`111/200 pairs, score 0,986, elo +745,0` al pedir la parada; entre ese aviso
y la ejecución efectiva del `taskkill` el proceso escribió una línea más
(`112/200 pairs, score 0,987, elo +746,6`), confirmada dos veces por lectura
directa del log antes de matar el proceso — se usa esta última cifra por ser
la más reciente y verificada.

Comandos de reproducción:

```sh
./target/release/tk-arena-cli match \
  --agent "ab:hash=16" \
  --agent "tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=15000" \
  --ruleset kazakh --pairs 200 --seed 1 --tc "movetime=100" --threads 4 \
  --out 2026-09-14_fase2-criterio5-kazakh-100ms

./target/release/tk-arena-cli match \
  --agent "ab:hash=16" \
  --agent "tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=15000" \
  --ruleset kazakh --pairs 200 --seed 1 --tc "movetime=500" --threads 4 \
  --out 2026-09-14_fase2-criterio5-kazakh-500ms

./target/release/tk-arena-cli match \
  --agent "ab:hash=16" \
  --agent "tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=15000" \
  --ruleset kazakh --pairs 200 --seed 1 --tc "movetime=1000" --threads 2 \
  --out 2026-09-14_fase2-criterio5-kazakh-1000ms
```

(el control `movetime=1000` real se lanzó con `--threads 2`, no 4, para
reducir la contención de CPU con varios procesos PyTorch a la vez — ver
anomalías arriba; commit del binario para el 3er intento: `33a41d6`, dentro
del árbol de `9a6f943`)

Pendiente (trabajo explícito para el coordinador, no omitido en silencio):

- **`kazakh`, `movetime=1000`**: resultado parcial a 112/200 pares,
  detenido a propósito (ver 3er intento arriba), no por fallo. La tendencia
  ya es inequívoca y consistente con 100 ms y 500 ms, así que completar los
  200 pares no se considera prioritario; queda a criterio del coordinador si
  se retoma en algún momento (p. ej. trocear en tandas más cortas con
  reinicio del proceso para evitar la sesión larga de `uv run`/PyTorch, o
  simplemente aceptar el resultado parcial como suficiente).
- **Modo `Rules=native`** en los tres controles: no se ha llegado por
  tiempo. A este ritmo — 100 ms ≈ 17 min, 500 ms ≈ 74 min, 1000 ms a más de
  ~1,4 min/par con `--threads 2` — el conjunto de los tres controles en
  `native` se estima en varias horas adicionales, más si reaparece el fallo
  de infraestructura del puente visto en `kazakh`/1000 ms (contenido, no
  evitado, por el fix del commit `33a41d6`). Sin acción tomada en esta
  sesión.

## Fase 3 — Paso 4: sonda de tabla de finales en la búsqueda (SPRT a nodos fijos), 2026-09-15

Windows 11, 16 hilos lógicos (`--threads 15`), `--release`, reglamento
**bestemshi** (obligatorio: es donde hay tablas generadas, `s = 0..20` en
`experiments/tablebases/bestemshi/`, ~3,8 GiB, verificadas en el Paso 3),
aperturas aleatorias de 4 semijugadas, `--tc nodes=20000` (control por
nodos, exigido por el criterio de aceptación del brief para este paso, no
por reloj), commit `b7a984d`. SPRT con `elo0=0, elo1=5, α=β=0,05`
(`min_pairs=200`); tope de 2000 pares por match. Agentes comparados,
idénticos salvo la sonda: `ab` (control, sin sonda) vs
`ab:tb=experiments/tablebases/bestemshi` (con sonda, ADR 0014, Paso 4 del
plan de Fase 3).

Antes del SPRT real, match de prueba de 30 pares (sin `--sprt` ni `--out`,
seed 15) confirmó que ambos agentes juegan partidas legales, sin
`IllegalMove`/`Timeout`/`Crash`, y a un ritmo práctico (~35 s para 60
partidas, ~0,58 s/partida) — no hizo falta bajar `nodes=` ni `--pairs`
respecto a los valores de partida sugeridos por la tarea.

| Pregunta | Spec A vs B | Pares jugados | Elo relativo (A) | IC 95 % | LLR | Veredicto SPRT | Fichero |
| --- | --- | --- | --- | --- | --- | --- | --- |
| ¿el control mejora ≥5 Elo sobre la sonda? (orden tal cual pidió la tarea, A = control) | `ab` vs `ab:tb=experiments/tablebases/bestemshi` | 200 | −251,9 | [−292,8, −216,2] | −7,66 | H0 (equivale a H1 para "la sonda mejora" al invertir el orden, ver nota) | `experiments/results/2026-09-15_paso4-tb-probe-vs-control.json` |
| ¿la sonda mejora ≥5 Elo sobre el control? (confirmación, orden invertido, A = sonda) | `ab:tb=experiments/tablebases/bestemshi` vs `ab` | 200 | **+263,4** | [+226,8, +305,8] | +7,90 | **H1** | `experiments/results/2026-09-15_paso4-tb-probe-vs-control-confirmacion.json` |

Mismo patrón de lectura que el Paso 9b de Texel (más arriba, Fase 2): el
primer match se lanzó con la etiqueta A = control tal como especifica la
tarea, y el SPRT decidió H0 para la pregunta literal "¿A mejora ≥5 Elo
sobre B?" — pero el Elo relativo de A es fuertemente negativo con IC 95 %
muy lejos de cero (A pierde con claridad, no hay empate ni ambigüedad), así
que esto equivale exactamente a H1 para la pregunta que importa de verdad
("¿la sonda mejora ≥5 Elo?"). La confirmación, lanzada con las etiquetas
invertidas (sonda = A, semilla 21) para que la tabla se lea en la
dirección correcta, decide H1 de forma directa y con una magnitud
coherente con la primera corrida (~252-263 Elo, incluso en pentanomial:
`[124,0,76,0,0]` en la primera corrida y `[0,0,72,0,128]` en la
confirmación, ambos completamente unilaterales). Ambos matches decidieron
en el mínimo de 200 pares (`--sprt-min-pairs`) porque la diferencia real es
grande y unilateral, igual que otros casos ya vistos en Fase 2
(`eval-tuzdik-arena`, `extend=2`/`extend=10`/`algo=mtdf`).

Sin faltas (`illegal-move`/`timeout`/`crash`) en ninguno de los dos agentes
en ninguno de los dos matches (`forfeits` a 0 en ambos ficheros JSON).
Tiempo total: 120,0 s (primera corrida, 363,2 M nodos) + 112,3 s
(confirmación, 348,7 M nodos) ≈ 232 s (~3,9 min), más el match de prueba de
30 pares (~35 s).

**Criterio de aceptación del brief para el Paso 4 cumplido**: SPRT a nodos
fijos, ruleset Bestemshi, sonda activada contra desactivada, con Elo
positivo y significativo a favor de la sonda (+263,4 [+226,8, +305,8],
veredicto H1 directo en la confirmación; la corrida con el orden literal de
la tarea es equivalente, H0 con −251,9 Elo para el control). Con esta
evidencia, activar la sonda por defecto en el ruleset Bestemshi queda a
criterio del coordinador (esta medición no cambia código, según el alcance
de la tarea).

Comandos de reproducción:

```sh
cargo build --release -p tk-arena-cli -p tk-agents

# match de prueba (no registrado como fichero, solo confirma ausencia de faltas)
./target/release/tk-arena-cli match \
  --agent ab --agent "ab:tb=experiments/tablebases/bestemshi" \
  --ruleset bestemshi --tc nodes=20000 --pairs 30 --seed 15 --threads 15 --quiet

./target/release/tk-arena-cli match \
  --agent ab --agent "ab:tb=experiments/tablebases/bestemshi" \
  --ruleset bestemshi --tc nodes=20000 --sprt --elo0 0 --elo1 5 \
  --pairs 2000 --seed 20 --threads 15 --quiet \
  --out 2026-09-15_paso4-tb-probe-vs-control

./target/release/tk-arena-cli match \
  --agent "ab:tb=experiments/tablebases/bestemshi" --agent ab \
  --ruleset bestemshi --tc nodes=20000 --sprt --elo0 0 --elo1 5 \
  --pairs 2000 --seed 21 --threads 15 --quiet \
  --out 2026-09-15_paso4-tb-probe-vs-control-confirmacion
```

## Resultados negativos / notas

- **`greedy-eval` (pesos por defecto) es ligeramente peor que
  `greedy-capture`**: −18,8 Elo [−31,0, −6,6] en el round-robin, un margen
  pequeño pero con IC que no cruza cero. Los pesos por defecto de
  `tk-eval::Weights` (`kazan=100, row_stones=10, tuzdik=300`) no están
  ajustados; una evaluación de profundidad 1 con estos pesos no basta para
  superar la heurística, más simple, de maximizar la captura inmediata. No
  se investiga más en esta fase: `tk-eval` es explícitamente una base mínima
  (ver `docs/plans/fase-1.md`) que la Fase 2 sustituye por los rasgos de
  `docs/evaluation-features.md`.
- La escalera de la Fase 1 (arriba) no incluye ningún agente de búsqueda: los
  tres agentes de esa fase juegan a profundidad 1 de mirada (o 0, para
  `random`), así que sus cifras de Elo miden sobre todo la calidad de la
  evaluación estática, no de la búsqueda. La Fase 2 (§"Fase 2 — `ab`", más
  arriba en este mismo fichero) ya añade el agente de búsqueda `ab` y su
  propia escalera de profundidad.

## Fase 4 — Paso 7: `ab-nnue` vs `ab-classic` (SPRT a nodos fijos), 2026-09-16

Windows 11, 16 hilos lógicos (`--threads 15`), `--release`, reglamento
**kazakh**, aperturas aleatorias de 4 semijugadas, `--tc nodes=5000` (control
por nodos, no por reloj: la inferencia NNUE es ~145× más lenta por nodo que
la evaluación clásica — `docs/adr/0015-nnue.md`, addendum "Paso 6" — así que
un `movetime` fijo mediría sobre todo esa diferencia de velocidad de
implementación, no la calidad de la red; a 5000 nodos una jugada de
`ab-nnue` tarda ≈70 ms), commit `826f066`. SPRT con `elo0=0, elo1=20,
α=β=0,05` (`min_pairs=200`, exigido por el criterio de aceptación de la
Fase 4, no los `elo1=5` del SPRT genérico de otras fases); tope de 2000
pares por match. Agentes comparados: `ab-classic` (control) vs
`ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors` (red de la
tercera ronda de entrenamiento, la que dio +70,0 Elo [+48,6, +91,9] en la
comprobación rápida previa a 400 pares/`depth=4`, no SPRT).

Antes del SPRT real, match de prueba de 30 pares (sin `--sprt` ni `--out`
en el registro, seed 15, `experiments/results/` temporal fuera del
repositorio para inspección) confirmó que ambos agentes juegan partidas
legales, sin `illegal-move`/`timeout`/`crash` (`forfeits` a 0 en ambos
lados), a un ritmo práctico (~28,7 s para 60 partidas, ~0,48 s/partida).

| Pregunta | Spec A vs B | Pares jugados | Elo relativo (A) | IC 95 % | LLR | Veredicto SPRT | Fichero |
| --- | --- | --- | --- | --- | --- | --- | --- |
| ¿el control mejora ≥20 Elo sobre la red? (orden tal cual pidió la tarea, A = control) | `ab-classic` vs `ab-nnue:nnue=…/nnue-v3.safetensors` | 200 | −223,7 | [−262,5, −189,3] | −26,20 | H0 (equivale a H1 para "la red mejora" al invertir el orden, ver nota) | `experiments/results/2026-09-16_paso7-ab-nnue-vs-ab-classic.json` |
| ¿la red mejora ≥20 Elo sobre el control? (confirmación, orden invertido, A = red) | `ab-nnue:nnue=…/nnue-v3.safetensors` vs `ab-classic` | 200 | **+194,3** | [+160,9, +231,4] | +18,91 | **H1** | `experiments/results/2026-09-16_paso7-ab-nnue-vs-ab-classic-confirmacion.json` |

Mismo patrón de lectura que el Paso 4 de Fase 3 (más arriba): el primer
match se lanzó con la etiqueta A = control tal como especifica la tarea, y
el SPRT decidió H0 para la pregunta literal "¿A mejora ≥20 Elo sobre B?"
— pero el Elo relativo de A es fuertemente negativo (−223,7, IC 95 % muy
lejos de cero), así que esto equivale exactamente a H1 para la pregunta que
importa de verdad ("¿`ab-nnue` mejora ≥20 Elo?"). La confirmación, lanzada
con las etiquetas invertidas (red = A, semilla 21) para que la tabla se lea
en la dirección correcta, decide H1 de forma directa (+194,3 Elo
[+160,9, +231,4]), con una magnitud coherente con la primera corrida
(~194-224 Elo) y con la comprobación rápida previa (+70,0 Elo a `depth=4`,
un control mucho menos exigente en nodos por jugada — el orden de magnitud
sube con nodos fijos porque el margen de búsqueda entre las dos evaluaciones
se explota más a igualdad de nodos que a igualdad de profundidad). Ambos
matches decidieron en el mínimo de 200 pares (`--sprt-min-pairs`) porque la
diferencia real es grande y unilateral, igual que otros casos ya vistos en
fases anteriores (Fase 3 Paso 4, `eval-tuzdik-arena`, `extend=2`/`extend=10`).

Sin faltas (`illegal-move`/`timeout`/`crash`) en ninguno de los dos agentes
en ninguno de los dos matches (`forfeits` a 0 en ambos ficheros JSON).
Tiempo total: 28,7 s (match de prueba, 30 pares) + 171,0 s (primera corrida,
266,7 M nodos) + 178,1 s (confirmación, 278,4 M nodos) ≈ 378 s (~6,3 min).

**Criterio de aceptación del brief para la Fase 4 cumplido**: `ab-nnue` gana
a `ab-classic` por SPRT con `elo1=20` — la confirmación decide H1 de forma
directa (+194,3 Elo [+160,9, +231,4]), y la corrida con el orden literal de
la tarea es equivalente (H0 con −223,7 Elo para el control). Con esta
evidencia, cerrar la Fase 4 y decidir si `ab-nnue` pasa a ser el agente por
defecto queda a criterio del coordinador (esta medición no cambia código,
según el alcance de la tarea).

Comandos de reproducción:

```sh
cargo build --release -p tk-arena-cli -p tk-agents

# match de prueba (no registrado como fichero, solo confirma ausencia de faltas)
./target/release/tk-arena-cli match \
  --agent ab-classic --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --ruleset kazakh --tc nodes=5000 --pairs 30 --seed 15 --threads 15 --quiet

./target/release/tk-arena-cli match \
  --agent ab-classic --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --ruleset kazakh --tc nodes=5000 --sprt --elo0 0 --elo1 20 \
  --pairs 2000 --seed 20 --threads 15 --quiet \
  --out 2026-09-16_paso7-ab-nnue-vs-ab-classic

./target/release/tk-arena-cli match \
  --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" --agent ab-classic \
  --ruleset kazakh --tc nodes=5000 --sprt --elo0 0 --elo1 20 \
  --pairs 2000 --seed 21 --threads 15 --quiet \
  --out 2026-09-16_paso7-ab-nnue-vs-ab-classic-confirmacion
```

## Fase 5 — Paso 7: `az` (gen7) vs `ab-nnue` (SPRT a igualdad de reloj), 2026-09-17

Windows 11, 16 hilos lógicos (`--threads 10`), `--release`, reglamento
**kazakh** (por defecto de `tk-arena-cli`), aperturas aleatorias de 4
semijugadas (por defecto), control **movetime=100** (declarado antes de
medir la curva, para no elegirlo a posteriori — es el mismo control con el
que se midió toda la campaña generacional, `experiments/az-training.md`),
commit `fd46d8e`. SPRT con `elo0=0, elo1=20, α=β=0,05`,
`--sprt-min-pairs 200` (mismo listón que el criterio de aceptación de la
Fase 4, no los `elo1=5` del SPRT genérico de otras fases); tope de 400
pares por match. Agentes comparados: `az:net=experiments/nets/kazakh/az-gen7.onnx`
(red campeona de una campaña generacional de autojuego de 15 generaciones,
elegida por su historial contra `ab-nnue` — rondas 10 y 14 del diario,
+124,5 Elo con 32 pares en la campaña, +164,8 [+106,5, +233,4] con 60
pares en la eliminatoria) vs `ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors`
(mejor agente clásico, Fase 4 Paso 7).

| Pregunta | Spec A vs B | Pares jugados | Elo relativo (A) | IC 95 % | LLR | Veredicto SPRT | Fichero |
| --- | --- | --- | --- | --- | --- | --- | --- |
| ¿la red mejora ≥20 Elo sobre el control? (match principal, A = red, orden pedido en la tabla) | `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors` | 200 | **+97,1** | [+65,2, +130,8] | +7,11 | **H1** | `experiments/results/2026-09-17_fase5-paso7-az-vs-abnnue.json` |
| ¿el control mejora ≥20 Elo sobre la red? (confirmación, orden invertido, A = control) | `ab-nnue:nnue=…/nnue-v3.safetensors` vs `az:net=…/az-gen7.onnx` | 200 | −110,4 | [−142,9, −79,6] | −11,00 | H0 (equivale a H1 para "la red mejora" al invertir el orden) | `experiments/results/2026-09-17_fase5-paso7-abnnue-vs-az-confirmacion.json` |

Mismo patrón de lectura que el Paso 7 de Fase 4: el match principal, con la
red como A tal como pide la tarea, decide H1 de forma directa (+97,1 Elo
[+65,2, +130,8]). La confirmación, con las etiquetas invertidas (control =
A, semilla 502), decide H0 para la pregunta literal "¿el control mejora
≥20 Elo?" — pero el Elo relativo de A es fuertemente negativo (−110,4, IC
95 % lejos de cero, en la misma dirección y del mismo orden de magnitud que
el match principal), así que equivale exactamente a H1 para la pregunta que
importa de verdad ("¿`az` mejora ≥20 Elo?"). Ambos matches decidieron en el
mínimo de 200 pares (`--sprt-min-pairs`) porque la diferencia real es
grande y unilateral, igual que otros casos ya vistos en fases anteriores
(Fase 3 Paso 4, Fase 4 Paso 7).

Curva completa a igualdad de tiempo real de `az-gen7` contra `ab-nnue`
(seeds y aperturas de la campaña, no las de este SPRT; medida antes del
SPRT para no elegir el control a posteriori), sin faltas en ninguna de las
ocho mediciones:

| Control | Pares | Marcador | Elo | IC 95 % |
| --- | --- | --- | --- | --- |
| `movetime=50` | 60 | +80 =6 −34 | +140,4 | [+83,1, +206,0] |
| `movetime=100` | 60 | +69 =7 −44 | +73,5 | [+15,5, +135,8] |
| `movetime=250` | 40 | +52 =7 −21 | +142,1 | [+76,3, +219,3] |
| `movetime=500` | 32 | +34 =10 −20 | +77,2 | [−3,5, +167,4] |
| `movetime=1000` | 24 | +28 =6 −14 | +104,4 | [+1,2, +230,1] |
| `movetime=2000` | 16 | +20 =3 −9 | +124,5 | [−7,3, +307,1] |

Las seis estimaciones centrales son positivas, pero hay que leerlas con su
precisión delante y no presentarlas como seis victorias significativas:
**cuatro** de los seis intervalos excluyen el cero (50, 100, 250 y 1000 ms)
y **dos lo incluyen** (500 ms, [−3,5, +167,4]; 2000 ms, [−7,3, +307,1]).
Eso es consecuencia de los pocos pares que caben en los controles largos
—el coste por partida sube linealmente con el control, así que la muestra
baja de 60 a 16 pares—, no de que la ventaja se desvanezca: las dos
estimaciones centrales afectadas son +77,2 y +124,5. Lo que sí se puede
afirmar es que **no hay ningún control en el que `ab-nnue` recupere la
delantera**, ni tendencia a ello: el punto de 2000 ms está por encima del
de 100 ms. El recorrido entre +73,5 y +142,1 no describe una tendencia
sino el ruido propio de muestras de este tamaño. El `movetime=100` del
SPRT (+73,5 Elo en la curva de 60 pares, +97,1 en los 200 pares del SPRT)
cae dentro del rango de la curva, ni el mejor punto ni el peor.

Diagnóstico a igualdad de nodos (esto **no es el criterio** del brief,
solo contexto): `nodes=5000`, 40 pares, +53 =10 −17, **+168,4**
[+100,3, +251,3]; `nodes=20000`, 24 pares, +30 =8 −10, **+154,1**
[+58,6, +279,3]. `az` gana también a igualdad de nodos, y por más margen
que a igualdad de reloj — lectura esperada porque a igual número de nodos
no se le cobra el coste de la inferencia de la red — pero la ventaja de
`az` **no depende** de esa diferencia de coste, porque gana igualmente a
igualdad de reloj en los seis controles medidos.

Sin faltas (`illegal-move`/`timeout`/`crash`) en ninguno de los dos
agentes en ninguno de los diez matches de esta sección (`forfeits` a 0 en
los diez ficheros JSON: los dos del SPRT y los ocho de la curva/diagnóstico).
Tiempo total de los dos matches del SPRT: 581,6 s (principal, 909,7 M
nodos) + 577,3 s (confirmación) ≈ 1159 s (~19,3 min).

**Criterio de aceptación del brief para la Fase 5 cumplido.** Lo que lo
decide es el SPRT formal a `movetime=100`: +97,1 Elo [+65,2, +130,8], H1
directo, y la confirmación con etiquetas invertidas en la misma dirección.
`az` gana a `ab-nnue` **a igualdad de tiempo real**, con el coste de
inferencia de la red incluido, que es exactamente lo que el brief exige.

Sobre "a partir de qué control": el criterio se cumple **en todo el rango
medido**, de 50 a 2000 ms, en el sentido de que las seis estimaciones son
positivas y ningún control favorece a `ab-nnue`. Con rigor estadístico
individual, la afirmación fuerte se sostiene en **cuatro** de los seis
controles (50, 100, 250 y 1000 ms), donde el intervalo excluye el cero; en
500 y 2000 ms la muestra (32 y 16 pares) no da para afirmarlo por separado,
aunque las estimaciones centrales sean +77,2 y +124,5. Dicho de la forma
más conservadora posible: no hay evidencia de ningún control en el que el
agente clásico siga siendo el mejor, y hay evidencia significativa a favor
de `az` en cuatro de los seis puntos medidos más en el SPRT.

Comandos de reproducción:

```sh
cargo build --release -p tk-arena-cli -p tk-agents -p tk-net

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --pairs 400 --seed 501 --tc movetime=100 --threads 10 \
  --sprt --elo0 0 --elo1 20 --sprt-min-pairs 200 \
  --out 2026-09-17_fase5-paso7-az-vs-abnnue

./target/release/tk-arena-cli match \
  --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --pairs 400 --seed 502 --tc movetime=100 --threads 10 \
  --sprt --elo0 0 --elo1 20 --sprt-min-pairs 200 \
  --out 2026-09-17_fase5-paso7-abnnue-vs-az-confirmacion
```

## Duelo de la red campeona contra todo el panel, 2026-09-17

Foto completa de fuerza de `az:net=experiments/nets/kazakh/az-gen7.onnx`, la red
que cerró la Fase 5, contra **todos** los agentes del proyecto y contra el motor
externo de terceros, a tres controles de reloj. No decide ningún criterio de
aceptación —eso lo hace el SPRT de la sección anterior—; es el retrato de la
escalera completa.

**Juego oficial completo, sin reducciones**: los trece emparejamientos se juegan
bajo `Ruleset::kazakh()` (2×9 hoyos, 162 piedras, tuzdik), no bajo las variantes
reducidas Bestemshi ni Kozdatu. Windows 11, 16 hilos lógicos, `--release`,
aperturas aleatorias de 4 semijugadas, commit `089b91c`. `--threads 10` en todos
los emparejamientos internos; `--threads 2` en los del motor externo, por el
motivo que se explica en su apartado. Coste total ≈ 83 min de reloj.

Los pares por emparejamiento bajan al subir el control porque el coste de una
partida crece linealmente con él (una partida a 1000 ms son ~220 s de reloj),
así que los intervalos se ensanchan hacia los controles largos. Hay que leerlos
con eso delante.

### `movetime=100`, 24 pares por rival (344 s)

| Rival | Marcador | Score | Elo de `az` | IC 95 % |
| --- | --- | --- | --- | --- |
| `random` | +48 =0 −0 | 1,000 | ~+1593¹ | no acotado |
| `greedy-eval` | +48 =0 −0 | 1,000 | ~+1593¹ | no acotado |
| `greedy-capture` | +47 =0 −1 | 0,979 | ~+668¹ | no acotado |
| `uct` | +34 =3 −11 | 0,740 | **+181,3** | [+104,5, +279,2] |
| `ab-nnue` | +27 =5 −16 | 0,615 | **+81,1** | [−0,6, +172,8] |
| `ab-classic` | +24 =7 −17 | 0,573 | **+51,0** | [−53,0, +165,4] |

### `movetime=500`, 16 pares por rival (1064 s)

| Rival | Marcador | Score | Elo de `az` | IC 95 % |
| --- | --- | --- | --- | --- |
| `greedy-eval` | +30 =0 −2 | 0,937 | ~+470¹ | no acotado |
| `uct` | +30 =0 −2 | 0,937 | ~+470¹ | no acotado |
| `ab-classic` | +22 =3 −7 | 0,734 | **+176,7** | [+48,7, +380,0] |
| `ab-nnue` | +21 =3 −8 | 0,703 | **+149,7** | [+27,7, +324,7] |

### `movetime=1000`, 12 pares por rival (1299 s)

| Rival | Marcador | Score | Elo de `az` | IC 95 % |
| --- | --- | --- | --- | --- |
| `ab-nnue` | +18 =2 −4 | 0,792 | **+231,8** | [+100,4, +486,0] |
| `ab-classic` | +16 =2 −6 | 0,708 | **+154,1** | [+25,5, +346,0] |
| `uct` | +22 =0 −2 | 0,916 | **anulado**, ver abajo | — |

¹ Elo derivado de la fórmula logística simple sobre el score. El estimador
pentanómico del proyecto devuelve `elo: null` con `elo_infinite: true` en estos
casos: sin ningún **par** perdido la varianza del modelo degenera y el intervalo
no está acotado por arriba. Es el mismo caso límite ya visto en §"Criterio 5 —
AlphaZero (ancla externa)".

### Motor externo `alpha_zero_toguz_Qumalaq` (ancla de terceros)

Mismo puente TKP y mismo *checkpoint* (`training_steps_4800.ckpt`) que usó el
criterio 5 de la Fase 2, en modo `Rules=kazakh`. 8 pares por control.

| Control | Marcador | Score | Elo de `az` | Faltas | Tiempo |
| --- | --- | --- | --- | --- | --- |
| `movetime=100` | +16 =0 −0 | 1,000 | no acotado | 0/0 | 103 s |
| `movetime=500` | +15 =0 −1 | 0,937 | no acotado | 0/0 | 553 s |
| `movetime=1000` | +15 =0 −1 | 0,937 | no acotado | 0/0 | 1042 s |

**`--threads 2` y no 10 a propósito.** El puente es Python, arranca un proceso
por partida y trae su propio MCTS con PyTorch. Con 4 partidas suyas concurrentes,
la medición del criterio 5 de la Fase 2 sufrió 3 partidas adjudicadas por
`timeout` del lado *nuestro* por contención de CPU. Bajar a 2 hilos cuesta cinco
veces más reloj y evita el artefacto: **cero faltas en los tres controles**, de
los dos lados.

El motor externo le arrebata **una partida de 16** a 500 y a 1000 ms, y ninguna a
100 ms. Para dimensionarlo: en la Fase 2, `ab` (búsqueda clásica sin NNUE) ya le
ganaba por +1039 Elo a 100 ms.

### Anomalía: `uct` se pasa de reloj a `movetime=1000`

El emparejamiento `az` vs `uct` a 1000 ms registró **19 `timeout` del lado de
`uct`** sobre 24 partidas, y por eso su fila está anulada arriba: ese marcador
no mide fuerza, mide que el rival pierde por reloj. No es contención de máquina
—`ab-classic` y `ab-nnue` corrieron en el mismo *gauntlet*, con los mismos 10
hilos, con cero faltas— ni ocurre a 100 ni a 500 ms.

Repetido con margen de gracia amplio (`--tc movetime=1000+3000`, 8 pares,
`--threads 8`): **cero faltas** y `az` gana **+15 =1 −0** (score 0,968). Así que
el exceso está entre los 50 ms de gracia por defecto y 3 s, y la conclusión de
fuerza no solo se sostiene sino que sale más clara que la versión contaminada.

Causa candidata, señalada pero no confirmada: `MctsSearcher::search` consulta el
reloj solo **cada 32 simulaciones** (`CHECK_EVERY`, `crates/tk-search/src/mcts.rs:370`
y `:467`), y el coste de esas 32 crece con el tamaño del árbol, porque cada
simulación recorre un camino de selección más largo. A 1000 ms el árbol de
`UniformRollout` es lo bastante grande como para que un bloque de 32 supere los
50 ms de gracia. Queda anotado como defecto de `uct` a controles largos, no
arreglado aquí.

### Lectura

- **`az-gen7` gana a los seis agentes del proyecto y al motor externo, en los
  tres controles.** No hay ningún emparejamiento, a ningún control, en el que
  pierda.
- **Contra los rivales fuertes el margen crece con el reloj**: `ab-nnue` pasa de
  +81,1 a 100 ms a +149,7 a 500 y +231,8 a 1000; `ab-classic`, de +51,0 a +176,7
  y +154,1. Es la dirección contraria a la que temía la ronda 9 del diario, pero
  con 12-24 pares los intervalos se solapan de sobra: es una tendencia sugerida,
  no demostrada.
- **El orden interno del panel no se resuelve con estas muestras.** A 100 y a
  1000 ms `az` marca más Elo contra `ab-nnue` que contra `ab-classic`, cuando
  `ab-nnue` es el más fuerte de los dos por +194,3 Elo medidos en la Fase 4. Con
  intervalos de ±100 a ±190 esas inversiones son ruido, no información.
- **Los agentes simples ya no son referencia útil**: `random` y `greedy-eval`
  pierden las 48 partidas a 100 ms. Solo sirven para confirmar que la escalera
  sigue conectada de punta a punta.

Ficheros: `experiments/results/2026-09-17_duelo-gauntlet-{100,500,1000}ms.json`,
`2026-09-17_duelo-externo-{100,500,1000}ms.json` y
`2026-09-17_duelo-uct-1000ms-gracia.json`.

Comandos de reproducción:

```sh
./target/release/tk-arena-cli gauntlet \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent random --agent greedy-capture --agent greedy-eval \
  --agent uct --agent ab-classic \
  --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --ruleset kazakh --pairs 24 --seed 601 --tc movetime=100 --threads 10 \
  --out 2026-09-17_duelo-gauntlet-100ms

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=30000" \
  --ruleset kazakh --pairs 8 --seed 61100 --tc movetime=100 --threads 2 \
  --out 2026-09-17_duelo-externo-100ms
```

## Fase 6 — Paso 4: libro de aperturas (ADR 0018), 2026-09-17

Windows 11, 16 hilos lógicos, `--release`, reglamento **kazakh**, red campeona
`experiments/nets/kazakh/az-gen7.onnx` (Fase 5). Commit `28b0d80` (el árbol de
trabajo tenía además cambios sin confirmar de una pista distinta —
`tk-tablebase`/`tk-tbgen`, Fase 6 Paso 3—, no tocados por este experimento ni
por el binario del agente `az`/libro).

### 1. Construcción del libro

Ya existía un libro de humo, `data/books/kazakh-az-gen7-smoke.tkb`
(`--tc nodes=128`, presupuesto deliberadamente mínimo). Antes de construir el
libro bueno, se midió cómo escala el coste con `--depth` (barato, `nodes=128`,
un solo hilo, herramienta `tk-tools book build` no paralelizada) para elegir la
combinación de profundidad y presupuesto que cupiera en ~45 min:

| `--depth` | Posiciones (`nodes=128`) | Tiempo |
| --- | --- | --- |
| 4 | 40 | 0,7 s |
| 5 | 121 | 2,0 s |
| 6 | 364 | 9,3 s |
| 7 | 1093 | 31,8 s |
| 8 (≈ libro de humo) | ≈3280 | — |

(La coincidencia entre "≈3280" extrapolado y las 3280 posiciones reales del
libro de humo confirma que este se construyó con `--depth 8`, aunque no había
quedado documentado.) Con `--tc movetime=300` medido aparte (mismo agente,
`--depth 6`): 2,48 s/posición; con `movetime=800`: 6,62 s/posición — la razón
6,62/2,48 = 2,67 coincide con la razón de presupuesto 800/300 = 2,67, así que
el coste escala linealmente con `movetime` y no depende apenas de la
profundidad ya alcanzada. Mantener `--depth 8` (como el libro de humo) sólo
habría dejado presupuesto para `movetime≈90 ms` en 45 min — apenas más que los
`nodes=128` del libro de humo. Siguiendo el criterio pedido (presupuesto por
posición antes que profundidad), se bajó la profundidad a **6** para poder
subir el presupuesto a **`movetime=800`** (8× el control de reloj estándar del
proyecto, `movetime=100`), quedando dentro de los ~45 min:

```sh
./target/release/tk-tools book build \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" --ruleset kazakh \
  --tc movetime=800 --depth 6 --moves-per-position 3 --seed 1 \
  --out data/books/kazakh-az-gen7-book.tkb
```

364 posiciones, 1092 entradas, profundidad máxima 5, **2360 s (39,3 min)** —
dentro del presupuesto de tiempo pedido.

`tk-tools book stat` del libro bueno:

```
fichero: data/books/kazakh-az-gen7-book.tkb
reglamento: Kazakh
posiciones: 364
entradas: 1092
profundidad máxima: 5
posición inicial:
  21 peso 3719
  76 peso 1323
  87 peso 621
```

Para contraste, el mismo `book stat` del libro de humo:

```
fichero: data/books/kazakh-az-gen7-smoke.tkb
reglamento: Kazakh
posiciones: 3280
entradas: 9840
profundidad máxima: 7
posición inicial:
  21 peso 3719
  76 peso 1323
  87 peso 621
```

**El orden de la posición inicial NO se corrigió — y los pesos son
literalmente idénticos** entre el libro de humo (`nodes=128`, `--depth 8`) y
el libro bueno (`movetime=800`, `--depth 6`, un presupuesto por posición muy
superior, 8× el control de reloj estándar del proyecto). La hipótesis del
enunciado ("el orden se corrige con más presupuesto") **no se confirma**: con
mucho más presupuesto, el motor sigue prefiriendo `21` (peso 3719) sobre `76`
(peso 1323) sobre `87` (peso 621), mientras que el brief §5 Fase 2 cita `76`
como la mejor primera jugada conocida, con `21` solo entre las "también
fuertes". Por ADR 0018 D5, esta discrepancia **se documenta y no se corrige a
mano**: el conjunto de jugadas que el libro considera fuertes para la
posición inicial ({`21`, `76`, `87`}) sí coincide con tres de las cuatro
jugadas "también fuertes" del brief (falta `43`, que no entra en las
`moves-per-position=3` guardadas) y excluye correctamente `19` (la que el
brief dice que "pierde casi de inmediato") — el desacuerdo con el
conocimiento de maestros está solo en el **orden interno**, no en el conjunto.
Queda anotado para que Gonza decida qué hacer con él; no se ha tocado nada del
libro ni del agente para "arreglarlo".

### 2. Comprobación de variabilidad antes de medir (ADR 0018 D4)

`--opening-plies 0` (obligatorio para que el libro se ejerza, ADR 0018 D4)
elimina la fuente habitual de variación entre pares. Antes de lanzar la
medición se comprobó si esto deja las partidas repetidas:

- **Control sin libro, `az` contra sí mismo** (misma red en los dos lados, sin
  libro, 20 pares, `--seed 4242`, `movetime=100`, `--opening-plies 0`): la
  primera jugada de Blancas fue **`87` en las 20 partidas** (20/20, ninguna
  otra jugada), y la respuesta de Negras fue `87` en 18/20 y `55` en 2/20. Es
  decir, **sin libro el agente es prácticamente determinista en la posición
  inicial**, con semillas distintas por partido: el ruido de Gumbel no basta
  para cambiar la jugada de apertura a este control de reloj.
- **Lado con libro (libro de humo, 20 pares, `--seed 999`)**: la primera
  jugada de Blancas cuando le toca al lado con libro fue `21` en 17/20 y `76`
  en 3/20 — **sí varía**, por la elección ponderada al azar del libro (ADR
  0018 D3).

**Lectura**: la medición no está "vacía" — el lado con libro sí genera
aperturas distintas entre pares (concentradas en 2 de las 3 candidatas de la
posición inicial, con la proporción que marcan los pesos) — pero **toda la
variación de apertura del emparejamiento viene del libro, no del control**: el
lado sin libro repite la misma primera jugada en la práctica totalidad de las
partidas. Esto está anotado como limitación de esta medición concreta, no
como fallo: dado que hay variación real (aunque concentrada), se procedió a
medir.

### 3. SPRT (`elo0=0, elo1=5, α=β=0,05`, `--sprt-min-pairs 200`)

Control **movetime=100** (el de toda la escalera del proyecto), reglamento
kazakh, **`--opening-plies 0`** (obligatorio, ADR 0018 D4). Agentes:
`az:net=experiments/nets/kazakh/az-gen7.onnx,book=data/books/kazakh-az-gen7-book.tkb`
(A = con libro) contra `az:net=experiments/nets/kazakh/az-gen7.onnx` (B = sin
libro).

| Pregunta | Spec A vs B | Pares jugados | Marcador | Elo relativo (A) | IC 95 % | LLR | Veredicto SPRT | Fichero |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ¿el libro mejora ≥5 Elo sobre el motor sin libro? (match principal, A = con libro) | `az:…,book=…/kazakh-az-gen7-book.tkb` vs `az:net=…/az-gen7.onnx` | 200 | +63 =12 −325 | **−272,4** | [−316,2, −234,8] | −8,34 | **H0** | `experiments/results/2026-09-17_fase6-paso4-az-book-vs-az-nobook.json` |
| ¿el motor sin libro mejora ≥5 Elo sobre el libro? (confirmación, orden invertido, A = sin libro) | `az:net=…/az-gen7.onnx` vs `az:…,book=…/kazakh-az-gen7-book.tkb` | 200 | +315 =11 −74 | **+242,2** | [+206,5, +282,9] | +6,83 | **H1** | `experiments/results/2026-09-17_fase6-paso4-az-nobook-vs-az-book-confirmacion.json` |

Ambos matches decidieron en el mínimo de 200 pares porque la diferencia real
es grande: el LLR ya había cruzado la cota de decisión mucho antes de los 200
pares (por ejemplo, −2,94 a los 90 pares en el match principal) y solo
esperaba al piso `--sprt-min-pairs`. Las dos mediciones son consistentes entre
sí (con las etiquetas invertidas, el Elo relativo cambia de signo y es del
mismo orden de magnitud: −272,4 y +242,2).

**El criterio de aceptación de la Fase 6 Paso 4 ("el motor con libro tiene que
ganar al motor sin libro por SPRT") NO se cumple. Al contrario: el libro
pierde con claridad**, tanto en el match principal (H0 para "el libro mejora"
— y con un Elo relativo fuertemente negativo, no solo "sin evidencia") como en
la confirmación (H1 directo para "el motor sin libro mejora ≥5 Elo sobre el
libro"). No es un resultado sin decisión: el SPRT decidió con claridad en las
dos direcciones, en el mínimo de pares permitido.

Sin interpretar más allá de los números (fuera del alcance de este informe):
el libro escogió `21` como jugada dominante para la posición inicial con un
presupuesto de construcción sustancialmente mayor que el de la partida
(`movetime=800` por posición evaluada frente a `movetime=100` de la medición),
y aun así el motor que juega sin libro —eligiendo su propia jugada con el
mismo presupuesto de la partida real— le gana con holgura al que sigue el
libro.

**Faltas**: un único `timeout` (lado B, sin libro) en 400 partidas del match
principal; cero en las otras 399 y cero en las 400 de la confirmación. Ningún
`illegal-move` ni `crash` en ninguno de los dos matches — el experimento no
está invalidado por ese criterio. Tiempo: 481,6 s (match principal,
658,4 M nodos) + 495,6 s (confirmación, 584,2 M nodos) ≈ 977,2 s (~16,3 min).

Comandos de reproducción:

```sh
cargo build --release -p tk-tools -p tk-arena-cli

./target/release/tk-tools book build \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" --ruleset kazakh \
  --tc movetime=800 --depth 6 --moves-per-position 3 --seed 1 \
  --out data/books/kazakh-az-gen7-book.tkb

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,book=data/books/kazakh-az-gen7-book.tkb" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 2000 --seed 8001 --tc movetime=100 --opening-plies 0 --threads 12 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso4-az-book-vs-az-nobook

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,book=data/books/kazakh-az-gen7-book.tkb" \
  --ruleset kazakh --pairs 2000 --seed 8002 --tc movetime=100 --opening-plies 0 --threads 12 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso4-az-nobook-vs-az-book-confirmacion
```

## Fase 6 — Paso 1: motor TKP vs agente en proceso, misma red, 2026-09-17

Windows 11, 16 hilos lógicos, `--release`, commit `092efa4`. Reglamento
**kazakh**, aperturas aleatorias de 4 semijugadas (por defecto), control
**movetime=100**, semilla base `1`. Los dos lados usan **la misma red**
(`experiments/nets/kazakh/az-gen7.onnx`) y el mismo control de reloj; la
única diferencia es el canal: A habla TKP con un proceso nuevo por partida
(`tk-engine` + `NetFile=`), B es el agente `az` corriendo dentro del propio
proceso de la arena.

- A: `tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh`
- B: `az:net=experiments/nets/kazakh/az-gen7.onnx`

Se hicieron **tres** mediciones, no una sola: las dos primeras quedaron
contaminadas por contención de CPU (documentado más abajo con el propio
dato de las faltas) y solo la tercera, a `--threads 2` con la máquina
comprobada libre de cualquier otro proceso `tk-*`, es la que cuenta como
medida de fuerza.

| Hilos | Pares | Partidas | Marcador | Score (A) | Elo (A) | IC 95 % | Faltas `timeout` (A / B) | Tiempo total | Estado | Fichero |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 12 | 300 | 600 | +196 =12 −392 | 0,337 | **−117,8** | [−145,8, −91,2] | 217 / 4 | 513,0 s | **contaminada** (36,2 % de las partidas de A perdidas por tiempo) | `experiments/results/2026-09-17_fase6-paso1_tkp-vs-az-inproc.json` |
| 4 | 200 | 400 | +208 =17 −175 | 0,541 | **+28,7** | [+3,0, +54,8] | 17 / 0 | 1397,5 s | **contaminada** (4,25 % de las partidas de A perdidas por tiempo) | `experiments/results/2026-09-17_fase6-paso1_tkp-vs-az-inproc-t4.json` |
| 2 | 150 | 300 | +168 =17 −115 | 0,588 | **+62,0** | [+33,3, +91,6] | 2 / 0 | 2154,9 s | **la buena** (0,67 % de faltas, máquina confirmada libre) | `experiments/results/2026-09-17_fase6-paso1_tkp-vs-az-inproc-t2-clean.json` |

Ningún `illegal-move` ni `crash` en ninguna de las tres corridas.

### Por qué las dos primeras están contaminadas

A 12 hilos, la arena mueve hasta 12 partidas a la vez: hasta 12 procesos
`tk-engine` (cada uno con su propia sesión ONNX) más 12 instancias del
agente `az` en proceso (cada una con su propia sesión ONNX también), es
decir hasta 24 sesiones de inferencia compitiendo por 16 núcleos lógicos, y
eso llevó a que el 36,2 % de las partidas del lado A murieran por
`timeout` (el margen de espera de un `go` es `movetime + 5 s` de gracia,
o sea 5,1 s — que una sola jugada supere eso es un síntoma de saturación
real, no de un control de tiempo ajustado). Bajar a 4 hilos redujo la
saturación pero no la eliminó (4,25 % de faltas). Además, mientras corría
la medición a 2 hilos, otro proceso (`tk-tbgen` regenerando tablas de
finales, más otra medición de arena de otra sesión) competía por la misma
máquina — se comprobó con `tasklist` a mitad de esa corrida y aún había
`tk-tbgen.exe` vivo — así que ni siquiera esa corrida a 2 hilos partió de
una máquina libre; solo tras confirmar con `tasklist` que no quedaba
ningún proceso `tk-*` se lanzó la corrida de 150 pares que sí se registra
como la buena. No se lanzó ninguna cuarta medición: a media carrera de una
verificación adicional, la máquina volvió a hacer falta para otros SPRT en
cola, y esa cuarta corrida se abortó (`taskkill`) a los 3 de 150 pares sin
llegar a escribir fichero de salida.

### En qué jugada caen las faltas por tiempo

Los `.tkn` de las tres corridas llevan `[Termination "timeout"]` por
partida; el número de jugada en la que falla cada lado se puede leer
directamente de la última línea de la partida (jugada incompleta = el
lado que no respondió). Combinando las tres corridas, 236 de las 240
faltas por tiempo totales caen del lado A (el proceso TKP); las otras 4
(las únicas del lado B) ocurrieron todas en la corrida más contaminada, la
de 12 hilos.

Distribución de las 236 faltas del lado A por número de jugada:

| Jugada | 1–2 | 3–4 | 5–8 | 9–16 | 17–32 | 33–64 | 65+ |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Faltas | **0** | 38 (16,1 %) | 106 (44,9 %) | 21 (8,9 %) | 27 (11,4 %) | 30 (12,7 %) | 14 (5,9 %) |

Mediana: jugada 7. Media: jugada 17,8. Mínimo observado: jugada 3 (ninguna
falta en la jugada 1 ni en la 2, en las tres corridas juntas). En la
corrida buena (2 hilos) las dos únicas faltas caen en las jugadas 41 y 51,
bien entrada la partida.

**La hipótesis del calentamiento de la sesión de inferencia (que la
primera llamada a la red, justo tras el `setoption NetFile`, sea la lenta)
no se sostiene con este dato.** Si la causa fuera el calentamiento de la
primera inferencia, se esperaría que las faltas se concentraran en la
jugada 1 (o como mucho la 1–2); en cambio no hay **ninguna** falta ahí, el
mínimo es la jugada 3, y en la corrida más limpia las dos faltas ocurren
bien avanzada la partida (41 y 51). Hay una concentración suave en las
jugadas 5–8 (44,9 % del total) que probablemente responde a que la
apertura de Toguz Korgool tiene el tablero completo (más jugadas legales,
búsqueda más cara por posición) y no a un efecto de arranque de proceso;
pero la cola larga hasta la jugada 103 es la marca de saturación de CPU
puntual, que puede darse en cualquier momento de la partida, no de un
coste fijo de la primera llamada. Conclusión: la causa de las faltas es
contención de CPU, no calentamiento de sesión — no hay arreglo de
"calentar la red al cargar" que esto respalde.

### La anomalía del signo

El criterio que la Fase 6 Paso 1 quería descartar —que el protocolo TKP
penalice la fuerza de juego— **queda descartado**: el motor por protocolo
no juega más débil que el mismo agente en proceso. Pero no se puede
escribir "no hay diferencia": la hay, y el intervalo de la corrida buena
(`+62,0` [`+33,3`, `+91,6`]) excluye el cero por un margen amplio. El
motor por protocolo mide **más fuerte**, con la misma red y el mismo
control de reloj, y eso no lo puede explicar el protocolo — el protocolo
solo puede costar tiempo, nunca regalarlo. Se deja registrado como
**anomalía acotada, sin explicación de código confirmada**, con una
hipótesis de trabajo, no como si fuera un resultado exitoso limpio.

El propio patrón de las tres corridas apunta en contra de que las faltas
por tiempo sean la causa del signo: al bajar de 12 a 4 a 2 hilos, las
faltas del lado A caen (217 → 17 → 2) y el Elo de A **sube** de forma
monótona (−117,8 → +28,7 → +62,0). Si las faltas fueran la explicación
completa, quitar faltas debería devolver el marcador hacia el empate, no
alejarlo más de cero en la dirección de A. Además, el propio dato de las
faltas mide el "coste real por jugada" en su forma más extrema (una
jugada que se dispara más allá del margen de 5,1 s de espera): de las 240
faltas por tiempo de las tres corridas, 236 (98,3 %) son del lado A. Ese
dato, el único desglosado por lado que sobrevive en los ficheros
guardados (`GameRecord::elapsed`/`GameRecord::nodes` son un total por
partida, sin separar por color, y ni siquiera ese total por partida llega
al `.tkn`/`.json`, solo el agregado de todo el match), dice que cuando el
sistema está bajo presión, el lado A es el que paga el coste catastrófico
casi siempre — lo contrario de lo que explicaría que A juegue más fuerte.

Comprobado en el código, sin instrumentar nada nuevo: `build_agent` se
invoca de cero **en cada partida para los dos lados**
(`crates/tk-arena/src/tournament.rs::play_or_forfeit`), así que no hay
asimetría de "sesión ya caliente de un lado, fría del otro" — ambos cargan
la red desde cero en cada partida. `PolicyValueNet::load`
(`crates/tk-net/src/lib.rs`) construye la sesión de ORT con
`Session::builder()` sin fijar `intra_op`/`inter_op` explícitamente en
ningún lado, así que el tamaño del pool de hilos de inferencia queda en
manos del valor por defecto de ONNX Runtime en cada proceso. Lo que sí es
estructuralmente distinto: la sesión del lado B vive **dentro del mismo
proceso** que la propia arena (`tk-arena-cli.exe`), que a `--threads N`
mantiene hasta N partidas simultáneas — y por tanto hasta N sesiones ORT
del agente `az` — compartiendo ese único proceso, mientras que cada
partida del lado A tiene su **propio proceso** aislado
(`tk-engine.exe`), con su propio entorno de ORT. Esta asimetría de reparto
de CPU (hilos de la arena compartidos por B, proceso propio para A) es
consistente con el hipótesis del coordinador y con que el efecto no se
explique por el protocolo, pero **no se puede medir directamente** con lo
que hay en disco: ni el `.tkn` ni el `.json` registran tiempo o nodos por
color, solo el agregado del match completo y el total combinado por
partida. La única señal por lado que sí existe (el reparto casi total de
las faltas por tiempo hacia A) mide el **riesgo de cola** de A, no el
coste medio por jugada en el caso normal, y ese riesgo de cola juega en
contra de A, no a favor — así que, con los datos disponibles, la
hipótesis del reparto asimétrico de CPU **ni se confirma ni se
descarta**: es consistente con la estructura del código y con la
dirección del efecto, pero falta el dato instrumentado (tiempo/nodos por
color, no por partida) para probarlo, y generarlo requiere una medición
nueva que no se ha lanzado en esta sesión porque la máquina hacía falta
para otras colas.

### Lectura

**Criterio de la Fase 6 Paso 1**: el protocolo TKP no penaliza la fuerza
de juego frente al mismo agente en proceso — descartado, con la medición
limpia (2 hilos, 150 pares, máquina comprobada libre) como evidencia:
**+62,0 Elo [+33,3, +91,6]** a favor del motor por protocolo, 2 faltas de
300 partidas (0,67 %), cero `illegal-move`/`crash`. Pero el resultado no
es "no hay diferencia": hay una diferencia con intervalo lejos de cero, a
favor del lado que en teoría solo podía perder tiempo por el protocolo, y
esa dirección queda sin explicar — se registra como anomalía acotada con
una hipótesis de reparto asimétrico de CPU que ni se confirma ni se
descarta con los datos actuales, no como un resultado limpio y cerrado.

Comandos de reproducción (la medición buena; las dos contaminadas solo
cambian `--threads` y el nombre de `--out`, sin garantía de máquina
libre):

```sh
cargo build --release -p tk-engine -p tk-arena-cli

./target/release/tk-arena-cli match \
  --agent "tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 150 --seed 1 --tc movetime=100 --threads 2 \
  --out 2026-09-17_fase6-paso1_tkp-vs-az-inproc-t2-clean
```

## Fase 6 — Paso 4 (repetición): libro de aperturas tras el arreglo del `Score` de `az`, 2026-09-17

Windows 11, `--release`, reglamento **kazakh**, red campeona
`experiments/nets/kazakh/az-gen7.onnx`, commit `25eb52b` (incluye el arreglo
`092efa4`: el `Score` que reporta `az` ahora sale de `best_value` de la
búsqueda, no del valor estático anterior a buscar). Repite exactamente la
medición de la sección "Fase 6 — Paso 4" de más arriba, que con el binario
viejo había dado **−272,4 Elo** para el libro. Máquina comprobada libre de
procesos `tk-*` antes de cada lanzamiento; `--threads 4` en las dos SPRT
(pocos hilos, sin motores externos de por medio, mismo criterio que el resto
de esta sesión).

### 1. Comprobación de cordura: ¿los pesos cambian con el presupuesto?

Libro diminuto, profundidad 1 (solo las 9 jugadas de la posición inicial),
`--moves-per-position 9` para ver el ránking completo, a dos presupuestos
muy distintos (30x):

```sh
./target/release/tk-tools book build --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --tc movetime=50 --depth 1 --moves-per-position 9 --seed 1 \
  --out data/books/sanity-fast.tkb
./target/release/tk-tools book build --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --tc movetime=1500 --depth 1 --moves-per-position 9 --seed 1 \
  --out data/books/sanity-slow.tkb
```

| `movetime=50` | `movetime=1500` |
| --- | --- |
| 43 peso 2390 | 21 peso 3341 |
| 21 peso 1601 | 43 peso 2082 |
| 54 peso 224 | 54 peso 495 |
| 98 peso 212 | 87 peso -624 |
| 76 peso 132 | 98 peso -1567 |
| 87 peso -964 | 65 peso -2097 |
| 65 peso -3565 | 32 peso -3370 |
| 19 peso -3853 | 76 peso -4107 |
| 32 peso -6840 | 19 peso -5067 |

**Los pesos ya no son idénticos entre presupuestos** (antes del arreglo, dos
libros con presupuestos de órdenes de magnitud distintos salían cifra a cifra
iguales) — el criterio de parada de esta comprobación no se disparó, se
siguió adelante.

Contraste con el conocimiento de maestros del brief §5 Fase 2 (`76` la
mejor, también fuertes `43`/`87`/`21`, `19` pierde casi de inmediato), usando
el presupuesto mayor (`movetime=1500`, más fiable): `19` queda **correctamente
último** (peso más negativo, -5067). `21` y `43` quedan 1º y 2º, dentro del
grupo "también fuerte". Pero `87` (4º, peso ya negativo) y sobre todo `76`
—la jugada que el brief marca como la **mejor**— queda **8ª de 9, con peso
muy negativo (-4107)**, casi tan mal valorada como `19`. El arreglo cambia
los pesos de verdad, pero no corrige el desacuerdo de `76` con el
conocimiento de maestros; queda anotado, sin tocar nada para "arreglarlo".

### 2. Libro bueno

Mismo mando que la vez anterior (`--depth 6 --tc movetime=800`, mismo orden
de magnitud, ~39 min):

```sh
./target/release/tk-tools book build \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" --ruleset kazakh \
  --tc movetime=800 --depth 6 --moves-per-position 3 --seed 1 \
  --out data/books/kazakh-az-gen7-book-fixed.tkb
```

364 posiciones, 1092 entradas, profundidad máxima 5, **2365,6 s (39,4 min)**.

```
fichero: data/books/kazakh-az-gen7-book-fixed.tkb
reglamento: Kazakh
posiciones: 364
entradas: 1092
profundidad máxima: 5
posición inicial:
  43 peso 2082
  21 peso 1768
  54 peso 1113
```

Para contraste, el libro viejo (binario sin arreglar) tenía en la posición
inicial `21` (3719), `76` (1323), `87` (621) — un conjunto y un orden
completamente distintos del nuevo (`43`, `21`, `54`). `76` y `87`, que antes
estaban en el top 3, ya no aparecen; `54` sí. Sigue sin aparecer `76` (la
mejor jugada según el brief) en ningún top 3, ni antes ni ahora.

### 3. SPRT (`elo0=0, elo1=5, α=β=0,05`, `--sprt-min-pairs 200`, `--opening-plies 0`, `movetime=100`)

| Pregunta | Spec A vs B | Pares | Marcador | Elo relativo (A) | IC 95 % | LLR | Veredicto | Faltas | Tiempo | Fichero |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ¿el libro (arreglado) mejora >=5 Elo sobre sin libro? (A = con libro) | `az:…,book=…/kazakh-az-gen7-book-fixed.tkb` vs `az:net=…/az-gen7.onnx` | 200 | +349 =18 -33 | **+372,2** | [+326,9, +429,4] | +14,68 | **H1** | 0/0/0 | 1400,2 s | `experiments/results/2026-09-17_fase6-paso1-med1-az-book-fixed-vs-az-nobook.json` |
| ¿sin libro mejora >=5 Elo sobre el libro? (confirmación, orden invertido, A = sin libro) | `az:net=…/az-gen7.onnx` vs `az:…,book=…/kazakh-az-gen7-book-fixed.tkb` | 200 | +29 =14 -357 | **-401,9** | [-463,1, -354,5] | -18,29 | **H0** (equivale a H1 para "el libro mejora") | 0/0/0 | 1456,2 s | `experiments/results/2026-09-17_fase6-paso1-med1-az-nobook-vs-az-book-fixed-confirmacion.json` |

Cero `illegal-move`/`timeout`/`crash` en las 800 partidas de las dos
corridas. Tiempo total de la medición (sanity + libro + dos SPRT):
14,1 s + 2365,6 s + 1400,2 s + 1456,2 s ≈ **5236,1 s (~87,3 min)**.

**Vuelco completo respecto a la medición anterior con el binario sin
arreglar**: donde antes el libro perdía −272,4 Elo (H0 directo, confirmación
+242,2 a favor de jugar sin libro), ahora el libro **gana con la misma
contundencia en la dirección opuesta**: +372,2 Elo en el match principal
(H1 directo) y −401,9 Elo para "sin libro mejora" en la confirmación (H0,
equivalente a H1 para el libro). Ambos matches decidieron en el mínimo de
200 pares por la misma razón de siempre: la diferencia real es grande y
unilateral (pentanomial `[1, 0, 31, 18, 150]` en el principal, totalmente
sesgado hacia el libro).

**Criterio de aceptación de la Fase 6 Paso 4 CUMPLIDO** con el binario
arreglado: el motor con libro gana con claridad al motor sin libro por SPRT,
en las dos direcciones de la comparación. La causa raíz que invalidaba la
medición anterior (`Score` estático en vez de `best_value` de la búsqueda,
commit `092efa4`) queda confirmada como la explicación: con el mismo tipo de
libro, construido con el mismo procedimiento y presupuesto, el único cambio
es el binario, y el resultado se invierte por completo.

Sigue sin resolverse el desacuerdo puntual con el conocimiento de maestros
sobre `76` (documentado en la sección 1 de arriba): el libro arreglado
tampoco la elige, y aun así gana con claridad a jugar sin libro — la
comparación que importa para el criterio de aceptación (libro vs. sin
libro) es independiente de si el libro coincide con la teoría de maestros en
el detalle de qué jugada exacta es la mejor.

Comandos de reproducción:

```sh
cargo build --release -p tk-tools -p tk-arena-cli

./target/release/tk-tools book build \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" --ruleset kazakh \
  --tc movetime=800 --depth 6 --moves-per-position 3 --seed 1 \
  --out data/books/kazakh-az-gen7-book-fixed.tkb

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,book=data/books/kazakh-az-gen7-book-fixed.tkb" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 2000 --seed 9001 --tc movetime=100 --opening-plies 0 --threads 4 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso1-med1-az-book-fixed-vs-az-nobook

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,book=data/books/kazakh-az-gen7-book-fixed.tkb" \
  --ruleset kazakh --pairs 2000 --seed 9002 --tc movetime=100 --opening-plies 0 --threads 4 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso1-med1-az-nobook-vs-az-book-fixed-confirmacion
```

## Fase 6 — Paso 3e: sonda de tabla de finales en `az`, 2026-09-17

Windows 11, `--release`, commit `25eb52b`, reglamento **kazakh** (tablas de
`experiments/tablebases/kazakh/`, capas `s = 0..7`, verificadas en el paso
previo). `--threads 4`, máquina comprobada libre antes de cada lanzamiento.

- A: `az:net=experiments/nets/kazakh/az-gen7.onnx,tb=experiments/tablebases/kazakh`
- B: `az:net=experiments/nets/kazakh/az-gen7.onnx`

**Aviso de diseño, dicho antes del dato**: la sonda solo se activa con **7
piedras en juego o menos** (final de la partida). El presupuesto de nodos de
la Fase 3 para esta misma sonda en `ab` (`nodes=20000`) resultó impracticable
para `az`: cada "nodo" de la búsqueda Gumbel/MCTS implica una evaluación de
red (no una simple generación de jugadas como en alfa-beta), así que
`nodes=20000` tardaba minutos por partida (una prueba de 15 pares a
`nodes=20000` no había terminado a los 5 min y se abortó). Con un sondeo de
velocidad (`nodes=1000` → 1,18 s/partida, `nodes=5000` → 6,6 s/partida,
escala lineal, ~1,3 ms/nodo) se eligió **`nodes=1000`** para el régimen "a
nodos fijos" de esta medición: un presupuesto muchas veces menor que el de
Fase 3 en términos absolutos, pero el único orden de magnitud viable para
`az` en un tiempo de sesión razonable. Esto se documenta como limitación de
comparabilidad directa con la cifra de Fase 3, no se oculta.

Dado que el tamaño de efecto esperado es pequeño (advertencia explícita de
la tarea), se acotó cada régimen a **400 pares** en vez de perseguir la
decisión SPRT a los 2000 pares por defecto.

| Régimen | Spec A vs B | Pares | Marcador | Score (A) | Elo (A) | IC 95 % | LLR | Veredicto | Faltas | Tiempo | Fichero |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `nodes=1000` (nodos fijos) | `az:…,tb=…/kazakh` vs `az:net=…` | 400 | +395 =48 -357 | 0,524 | +16,5 | [-0,7, +33,9] | 0,90 | **sin decisión** (`continue`) | 0/0/0 | 880,4 s | `experiments/results/2026-09-17_fase6-paso3e-az-tb-vs-az-noctrl-nodes1000.json` |
| `movetime=100` (reloj real) | `az:…,tb=…/kazakh` vs `az:net=…` | 400 | +390 =35 -375 | 0,509 | +6,5 | [-8,9, +22,0] | 0,32 | **sin decisión** (`continue`) | 0/0/0 | 2892,1 s | `experiments/results/2026-09-17_fase6-paso3e-az-tb-vs-az-noctrl-movetime100.json` |

Cero `illegal-move`/`timeout`/`crash` en las 1600 partidas de los dos
regímenes — el experimento no está invalidado por faltas. Tiempo total
(sanity + dos regímenes): ~561,1 s + 880,4 s + 2892,1 s ≈ **4333,6 s
(~72,2 min)**.

**Lectura**: el efecto es pequeño y el SPRT no decide en ninguno de los dos
regímenes dentro de los 400 pares acotados — exactamente el resultado que la
tarea avisó como posible y pidió registrar igual, sin perseguirlo con más
pares. El intervalo de confianza a nodos fijos (+16,5 [-0,7, +33,9]) apenas
roza el cero por el lado inferior; el de reloj real (+6,5 [-8,9, +22,0]) lo
cruza con margen. Ninguno de los dos regímenes muestra evidencia de que la
sonda perjudique — ambos apuntan a un efecto positivo pequeño, no
significativo con esta muestra —, pero tampoco hay evidencia estadística
firme de mejora al nivel `elo1=5` de esta casa. Con el coste de leer las
capas ya incluido (régimen de reloj), el punto central es incluso más
próximo a cero que a nodos fijos, coherente con la intuición de que leer
disco cuesta tiempo que en un régimen de reloj fijo se resta de la propia
búsqueda.

Comandos de reproducción:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,tb=experiments/tablebases/kazakh" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --tc nodes=1000 --pairs 400 --seed 30 --threads 4 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso3e-az-tb-vs-az-noctrl-nodes1000

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,tb=experiments/tablebases/kazakh" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --tc movetime=100 --pairs 400 --seed 31 --threads 4 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso3e-az-tb-vs-az-noctrl-movetime100
```

## Fase 6 — Paso 2: gestor de tiempo adaptativo vs trivial (ADR 0017 D5), 2026-09-17

Windows 11, `--release`, commit `25eb52b`, reglamento **kazakh**,
`--threads 4`, máquina comprobada libre antes de cada lanzamiento.

**Cómo se montó, y por qué**: el gestor de reloj (`ClockManager::Adaptive`
por defecto, o `Trivial` con `manager=trivial`) es una propiedad de
`--tc clock=...` que se aplica **igual a los dos lados de una misma
partida** — no existe forma de darle un gestor a cada lado dentro de un
mismo match. Por tanto no se puede hacer una "partida espejo con un gestor
por lado"; en su lugar se jugaron **dos series independientes**, siempre el
mismo agente bajo prueba (A = `ab`, que usa de verdad el presupuesto que le
da el reloj vía profundización iterativa) contra el mismo rival de
referencia fijo (B = `ab:depth=8`, que **ignora el reloj**: su búsqueda para
en profundidad 8 aunque le sobre tiempo, así que su fuerza no depende de qué
gestor esté activo — verificado indirectamente: a este control de reloj
corto, `ab:depth=8` nunca necesita cerca de todo su presupuesto para acabar
la profundidad 8). Se usó la **misma semilla** (`--seed 50`) en las dos
series para que las aperturas aleatorias sean idénticas entre series, y así
la única diferencia entre "Serie A" y "Serie B" sea el gestor.

`ab:depth=8` se eligió tras probar rivales más simples: `greedy-eval` (ab
100 %-0 en 20 pares, techo saturado, sin sensibilidad), `ab:depth=3`
(95 %) y `ab:depth=6` (77,5 %) — `depth=8` fue el primero con marcador
lejos de los extremos (68,7 % en el sondeo de 20 pares) y con derrotas y
tablas reales, es decir con margen para que un mejor o peor reparto de
tiempo de A se note en el marcador.

Control de reloj corto: `clock=3000+30` (Fischer, 3 s base + 30 ms de
incremento por jugada) — partidas de segundos, no de minutos, tal como
pedía la tarea.

| Serie | `--tc` | Pares | Marcador (A=`ab`) | Score (A) | Elo (A) | IC 95 % | LLR | Veredicto | Faltas `timeout` (A/B) | Tiempo | Fichero |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| A: gestor **adaptativo** (por defecto) | `clock=3000+30` | 200 | +269 =21 -110 | 0,699 | +146,2 | [+114,0, +180,8] | 3,32 | H1 | 0 / 0 | 469,9 s | `experiments/results/2026-09-17_fase6-paso2-manager-adaptive-ab-vs-ab-depth8.json` |
| B: gestor **trivial** | `clock=3000+30,manager=trivial` | 200 | +268 =13 -119 | 0,686 | +136,0 | [+106,8, +167,0] | 3,66 | H1 | 0 / 0 | 486,4 s | `experiments/results/2026-09-17_fase6-paso2-manager-trivial-ab-vs-ab-depth8.json` |

**Cero faltas por tiempo en las 800 partidas de las dos series** (0
`timeout` en A y B, en ambas series) — el criterio del Paso 2 de "cero
faltas" se cumple en las dos. Tampoco hay `illegal-move` ni `crash`. Tiempo
total: 469,9 s + 486,4 s ≈ 956,3 s, más ~160,5 s de sondeos de rival ≈
**1116,8 s (~18,6 min)**.

**Lectura**: cada serie por separado decide H1 con margen frente al rival
fijo (`ab` gana claramente a `ab:depth=8` bajo cualquiera de los dos
gestores, nada sorprendente dado que `ab` busca sin techo de profundidad).
Pero la pregunta de esta medición no es esa — es si el **gestor adaptativo
saca más partido al mismo presupuesto de reloj que el trivial**, comparando
las dos series entre sí. Los dos intervalos se solapan ampliamente
(A: [+114,0, +180,8]; B: [+106,8, +167,0]) y la diferencia entre los puntos
centrales (146,2 frente a 136,0, ~10 Elo) es mucho menor que la anchura de
cualquiera de los dos intervalos. **Con este diseño y este tamaño de
muestra, no hay evidencia de que el gestor adaptativo juegue mejor que el
trivial** frente al mismo rival fijo — el criterio de aceptación de ADR
0017 D5 ("el gestor nuevo tiene que ganar al viejo por SPRT") **no queda
demostrado por esta medición**: no es que el trivial gane, es que esta
comparación indirecta (dos series contra una referencia común, no un
enfrentamiento directo entre gestores) no tiene potencia suficiente para
distinguirlos a este control de reloj y este tamaño de muestra. Nota de
alcance: esta medición no puede sustituir a un enfrentamiento directo
gestor-contra-gestor porque la herramienta no permite asignar un gestor por
lado dentro de una misma partida; cualquier intento de comparación más fina
necesitaría un rival de referencia con más partidas, un control de reloj
distinto, o instrumentación nueva fuera del alcance de esta tarea (no se ha
tocado código).

Comandos de reproducción:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match \
  --agent "ab" --agent "ab:depth=8" \
  --ruleset kazakh --tc clock=3000+30 --pairs 400 --seed 50 --threads 4 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso2-manager-adaptive-ab-vs-ab-depth8

./target/release/tk-arena-cli match \
  --agent "ab" --agent "ab:depth=8" \
  --ruleset kazakh --tc clock=3000+30,manager=trivial --pairs 400 --seed 50 --threads 4 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso2-manager-trivial-ab-vs-ab-depth8
```

## Fase 6 — Paso 2 (repetición): gestor de tiempo adaptativo vs trivial, comparación directa (ADR 0017 D5), 2026-09-17

Windows 11, `--release`, commit `d9ec5e2` (la arena ya soporta un gestor de
reloj por lado), reglamento **kazakh**, `--threads 4`, máquina comprobada
libre de procesos `tk-*` antes de lanzar.

**En qué se diferencia esta medición de la anterior** (sección "Fase 6 —
Paso 2" justo arriba): aquella comparó **dos series independientes** del
mismo agente (`ab`) contra un rival fijo (`ab:depth=8`), una vez con cada
gestor activo, porque la arena de entonces solo admitía un gestor por
partida, igual para los dos colores. Eso no tiene potencia: los dos
intervalos frente al rival fijo se solapaban por completo (+146,2 y +136,0
Elo) y, además, se midió a `clock=3000+30`, una base de 3 s demasiado corta
para que un gestor de reloj tenga margen real que repartir. Esta repetición
usa la arena ya actualizada (commit `d9ec5e2`, "un gestor de reloj por
lado") para enfrentar **al mismo agente contra sí mismo dentro del mismo
par**, un lado con cada gestor, atado al agente y no al color —verificado
por el test construido para fallar si se atara al color,
`clock_manager_follows_the_agent_across_the_pairs_colour_swap`
(`crates/tk-arena/src/tournament.rs:589`)—, con un control de reloj bastante
mayor. Es un enfrentamiento **directo** gestor-contra-gestor, no una
comparación indirecta contra una referencia común, que es justo lo que
hacía falta para poder decidir.

**Agente elegido:** `ab` (alfa-beta con profundización iterativa): usa el
presupuesto de reloj de verdad, buscando más profundo cuanto más tiempo se
le da, a diferencia de `ab:depth=N`, que ignora el reloj por completo y no
serviría para que un gestor de reloj se note en el marcador. `az` también
depende del reloj, pero es mucho más caro por jugada y aquí no aporta nada
extra: al enfrentar al mismo agente contra sí mismo (un lado con cada
gestor), no hace falta un rival de referencia distinto.

**Control de reloj:** calibrado con un piloto de 5 pares por punto (ambos
lados `ab`, con `manager=adaptive:trivial`, sin rival de referencia) a
`clock=4000+40`, `6000+60`, `8000+80`, `10000+100`, `20000+200` y
`30000+300`, midiendo el tiempo real de pared. Escala aproximadamente
lineal con la base: ~4,6 s/partida a 4 s de base, ~6,2 s a 6 s, ~8,4 s a 8 s,
~11,4 s a 10 s. Se eligió **`clock=8000+80`** (8 s base + 80 ms de
incremento por jugada): casi el triple de base que el intento anterior (más
margen real para que la redistribución de tiempo de un gestor frente al
otro llegue a notarse a lo largo de la partida), mientras que cada partida
sigue durando solo unos segundos de reloj real, no minutos — justo el punto
que pedía la tarea. Las 800 partidas completas tardaron 4519,1 s (~75,3
min), consistente con la escala observada en el piloto.

| Comparación | `--tc` | Pares | Marcador (A=adaptativo) | Score (A) | Elo (A) | IC 95 % | LLR | Veredicto | Faltas `timeout`/`illegal-move`/`crash` (A / B) | Tiempo | Nodos | Fichero |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| A: **adaptativo** vs B: **trivial** (mismo agente `ab`, mismo par, gestor atado al agente) | `clock=8000+80,manager=adaptive:trivial` | 400 | +384 =27 -389 | 0,497 | -2,2 | [-23,0, +18,6] | -0,21 | `continue` (sin decisión) | 0/0/0 — 0/0/0 | 4519,1 s | 134.958.321.311 | `experiments/results/2026-09-17_fase6-paso2-manager-direct-adaptive-vs-trivial-ab.json` |

**Cero faltas de ningún tipo en las 800 partidas** (`illegal-move`/`timeout`/
`crash` = 0 tanto en A como en B): el criterio de "cero faltas" del Paso 2
se cumple también en este diseño directo, y con una base casi el triple de
la del intento anterior no ha aparecido ninguna falta por tiempo en ninguno
de los dos gestores. No hay `illegal-move` ni `crash`.

**SPRT no decide** tras los 400 pares completos: el LLR terminó en -0,21,
dentro de la banda `[-2,9444, +2,9444]` durante todo el experimento, sin
acercarse a ningún límite en ningún momento (trayectoria completa en
`experiments/results/2026-09-17_fase6-paso2-manager-direct-adaptive-vs-trivial-ab.json`
y en el log de progreso). El marcador es prácticamente 50 % (0,497), Elo
-2,2 [-23,0, +18,6]: el intervalo de confianza al 95 % contiene el cero y
ambos signos por igual.

**Qué diferencia se descarta con esta muestra:** el intervalo de confianza
al 95 % excluye diferencias mayores de ~20-23 Elo en cualquier dirección
entre los dos gestores. El umbral que el SPRT quería contrastar (`elo1 =
5`) queda muy por debajo de esa resolución: esta muestra (400 pares, 800
partidas, ~75 min de cómputo) no tiene potencia para distinguir una
ventaja de 5 Elo de la ausencia de ventaja, solo para descartar efectos de
un orden de magnitud mayor. Alcanzar la resolución de 5 Elo por SPRT con
esta misma configuración exigiría, por la escala habitual de LLR frente al
tamaño de muestra, un número de pares muy superior al de esta medición
(miles, no cientos) — no se ha intentado, por el coste de tiempo que
supondría con este control de reloj.

**Veredicto sobre el criterio de aceptación de ADR 0017 D5** ("el gestor
nuevo gana al viejo por SPRT, `elo1 = 5`"): **no se cumple con esta
medición**, y esta vez sí es una respuesta con potencia real, no un diseño
sin capacidad de decidir como la vez anterior. No es que el gestor trivial
gane: es que, en un enfrentamiento directo gestor-contra-gestor —el diseño
correcto que la comparación anterior no podía hacer—, con este control de
reloj y este tamaño de muestra, **no hay evidencia de que ningún gestor
juegue mejor que el otro**. Contraste con la medición indirecta anterior:
aquella daba +146,2 y +136,0 Elo para A y B frente a un rival fijo (ambos
claramente positivos, sin decir nada sobre la diferencia entre gestores
entre sí); esta, directa, da -2,2 Elo, compatible con "sin diferencia
detectable". Esta es la medición que sí puede decidir, y con la potencia
alcanzada, decide que no hay diferencia medible entre los dos gestores.

Comandos de reproducción:

```sh
cargo build --release -p tk-arena-cli

./target/release/tk-arena-cli match \
  --agent "ab" --agent "ab" \
  --ruleset kazakh --tc clock=8000+80,manager=adaptive:trivial --pairs 400 --seed 60 --threads 4 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso2-manager-direct-adaptive-vs-trivial-ab
```

## Fase 6 — Cierre: retrato de fuerza final, campeón completo (red + tablas de finales + libro), 2026-09-18

Windows 11, 16 hilos lógicos, `--release`, commit `768100f` (el árbol de
trabajo avanzó cuatro commits más durante la ejecución de este experimento
—`67cf264`, `bins/tk-play`, `bins/tk-tools/src/book.rs`/`main.rs`, docs—; ninguno
toca `crates/`, `bins/tk-arena-cli` ni `bins/tk-engine`, verificado con `git
diff --stat 768100f..67cf264 -- crates/ bins/tk-arena-cli bins/tk-engine`
sin salida, así que los binarios usados aquí no cambian). Reglamento
**kazakh**. Máquina comprobada antes de lanzar: sin más procesos `tk-*` que
`tk-play.exe` y un `tk-engine.exe` hijo suyo con 1,4 s de CPU acumulados
(sesión de UI inactiva, no interfiere).

**Qué se mide, por primera vez todo junto**: el agente campeón del proyecto
tras la Fase 6 —red Gumbel AlphaZero (`az-gen7`) + sonda de tabla de finales
del juego real (`experiments/tablebases/kazakh`, capas `s = 0..7`) + libro
de aperturas (`kazakh-az-gen7-book-fixed.tkb`)— contra el panel completo del
proyecto y contra el ancla externa. Hasta ahora cada pieza se había medido
por separado contra su propio control (Fase 3 §Paso 4 para la sonda en `ab`,
Fase 6 §Paso 3e para la sonda en `az` en solitario, Fase 6 §Paso 1/Paso 4
para el libro en solitario).

**Decisión de diseño — aperturas, tomada y declarada antes del dato**: se
usó `--opening-plies 0` (arranque siempre desde la posición inicial real),
no aperturas balanceadas. La razón: el libro solo se activa exactamente en
la posición inicial, así que aperturas aleatorias de varios semimovimientos
lo dejarían sin ejercer ni una sola vez y este experimento dejaría de medir
lo que dice medir. El riesgo que esto trae — partidas deterministas
repetidas dentro de un mismo emparejamiento si todos los agentes fueran
deterministas — no aplica aquí: `az` deriva su semilla de exploración
Gumbel del par (`AgentSpec::build`, `effective_seed = mix(spec_seed ^ seed)`,
`crates/tk-agents/src/spec.rs:411`) y la arena da a cada par y cada asiento
una semilla propia e independiente (`pair_seed = mix(cfg.seed ^ index)`,
`crates/tk-arena/src/tournament.rs:261`, con `seed_w0`/`seed_b0`/`seed_w1`/
`seed_b1` derivadas aparte), no una reutilizada — es el mismo mecanismo que
ya usaron los pasos 1 y 4 de esta fase para medir el libro en solitario.
Confirmado en la práctica: las 2800 partidas de este cierre no son 14
aperturas repetidas, tienen longitudes y desenlaces distintos en el
`.tkn`. Consecuencia declarada de esta elección: la comparación aísla lo
que suman **tabla + libro juntos** frente a la red pelada, no lo que sumaría
un libro nunca invocado — que es exactamente la pregunta de esta medición
("todo junto", pide la tarea), no la del gauntlet de aperturas balanceadas
del cierre de Fase 5.

**Pares**: 200 por rival (el mínimo de SPRT, `--sprt-min-pairs` por
defecto), tope 300. Se mantiene la regla de método del proyecto presente:
24 pares no distinguen nada por debajo de ~100 Elo; con 200 el intervalo
más ajustado de esta tabla (`ab-classic`, [+47,2, +115,2]) ya excluye el
cero con margen y resuelve una diferencia bastante menor que 100 Elo — la
potencia buscada.

### Gauntlet contra el panel

`az:net=experiments/nets/kazakh/az-gen7.onnx,tb=experiments/tablebases/kazakh,book=data/books/kazakh-az-gen7-book-fixed.tkb`
(challenger) vs panel, `--tc movetime=100`, `--threads 10`, `--seed 900`,
`--sprt --elo0 0 --elo1 20 --alpha 0.05 --beta 0.05`.

| Rival | Pares | Marcador | Score | Elo | IC 95 % | LLR | Veredicto | Faltas (`timeout`/`illegal-move`/`crash`, campeón / rival) | Tiempo | Nodos |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `az:net=…/az-gen7.onnx` (campeona pelada) | 200 | +346 =14 −40 | 0,882 | **+350,3** | [+307,6, +402,8] | 52,17 | H1 | 0/0/0 — 0/0/0 | 602,4 s | 1.184.126.857 |
| `ab-nnue:nnue=…/nnue-v3.safetensors` | 200 | +254 =32 −114 | 0,675 | **+127,0** | [+97,3, +158,6] | 11,92 | H1 | 0/0/0 — 0/0/0 | 639,1 s | 555.736.875 |
| `ab-classic` | 200 | +234 =23 −143 | 0,614 | **+80,4** | [+47,2, +115,2] | 5,14 | H1 | 0/0/0 — 0/0/0 | 653,5 s | 17.839.727.084 |
| `uct` | 200 | +362 =20 −18 | 0,930 | **+449,4** | [+395,1, +523,9] | 84,67 | H1 | 0/0/0 — 0/0/0 | 648,2 s | 2.787.428.444 |
| `greedy-eval` | 200 | +399 =1 −0 | 0,999 | **+1159,3** | [+970,1, +inf] | 8696,13 | H1 | 0/0/0 — 0/0/0 | 178,4 s | 644.383.464 |
| `greedy-capture` | 200 | +400 =0 −0 | 1,000 | **+1961,2**¹ | [+1343,8, +inf] | 297860,41 | H1 | 0/0/0 — 0/0/0 | 293,0 s | 1.070.870.482 |
| `random` | 200 | +400 =0 −0 | 1,000 | **+1961,2**¹ | [+1343,8, +inf] | 297860,41 | H1 | 0/0/0 — 0/0/0 | 240,6 s | 692.562.740 |

¹ Barrido perfecto (0 derrotas, 0 tablas): el estimador satura igual que en
mediciones anteriores del proyecto con el mismo patrón (ver Fase 5 §Paso 7
y §"Duelo").

**Cero faltas de cualquier tipo en las 2800 partidas del gauntlet** —
`illegal-move`/`timeout`/`crash` = 0 en los dos lados, en los siete
emparejamientos. En particular, **`uct` no se pasó de reloj ninguna vez** a
`movetime=100` (el defecto conocido de la Fase 5 solo se manifestó a
`movetime=1000` en aquella medición; su causa real no era la cadencia de
`CHECK_EVERY`, sino la liberación del árbol en el montón dentro de la
llamada cronometrada — descartado por `criterion`, ver ADR 0017 addendum
"D6 medido"). Tiempo del gauntlet: 3255,3 s (~54,3 min).

### Ancla externa: motor AlphaZero de terceros (puente TKP)

Mismo campeón vs `alpha_zero_toguz_Qumalaq` (`training_steps_4800.ckpt`,
`Rules=kazakh`), `--tc movetime=100`, `--threads 2` (Python, un proceso por
partida, contención con más hilos ya documentada en la Fase 2 y en el
duelo de Fase 5), `--seed 950`, `--pairs 30`.

| Rival | Pares | Marcador | Score | Elo | IC 95 % | Faltas (campeón / rival) | Tiempo |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `alpha_zero_toguz_Qumalaq` (ancla externa) | 30 | +59 =0 −1 | 0,983 | **+707,5**¹ | [+515,3, +inf] | 1 `timeout` / 0/0/0 — 0/0/0 | 374,3 s |

¹ Mismo caso de saturación del estimador que arriba (solo 1 derrota sobre
60 partidas).

**Una falta, no invalida**: el campeón perdió una partida por `timeout` de
su propio lado (0 `illegal-move`, 0 `crash`, en ambos lados). Con
`movetime=100` el presupuesto es apretado y el campeón carga libro y sonda
de tabla además de la red — más trabajo por jugada que la red pelada de la
Fase 5, que a este mismo control y con este mismo puente no tuvo ninguna
falta en 16 partidas. No se repite el experimento por esto (el criterio del
proyecto es que solo `crash`/`illegal-move` invalidan), pero queda anotado
como el único defecto observado en las 2860 partidas de este cierre.

### Lectura

- **El campeón completo gana a los siete agentes del proyecto y al ancla
  externa, sin excepción**, y en los siete emparejamientos el SPRT decide
  H1 frente a `elo1 = 20` con el mínimo de 200 pares — ninguno se queda
  "sin decisión".
- **El efecto de tabla + libro juntos frente a la red pelada es grande y
  claro**: +350,3 Elo [+307,6, +402,8], con `--opening-plies 0` (libro
  ejercido de verdad). El punto central coincide, dentro del margen de
  ruido de una muestra distinta, con el +372,2 Elo que midió el libro *solo*
  en el Paso 1 de esta fase — coherente con que la sonda de tabla, medida
  en solitario en el Paso 3e de esta misma fase, no llegó a una mejora
  estadísticamente significativa por sí sola (+6,5 a +16,5 Elo, intervalos
  que casi tocan el cero). **Esta medición no separa cuánto pone cada pieza
  por separado** — no era su diseño, mide el conjunto — pero es consistente
  con que el libro es quien hace casi todo el trabajo y la sonda aporta,
  como mucho, un margen pequeño encima.
- **El orden interno del panel se mantiene y se estrecha frente a los
  rivales fuertes**: +127,0 Elo sobre `ab-nnue`, +80,4 sobre `ab-classic`,
  ambos con intervalos que excluyen el cero con margen cómodo pese a que son
  los más cercanos del panel. `uct` (+449,4) y el resto de la escalera
  (`greedy-eval`, `greedy-capture`, `random`) confirman que la escalera de
  fuerza sigue conectada de punta a punta, sin sorpresas.
- **Lo que esta muestra no puede afirmar**: no separa la contribución de la
  sonda de tabla de la del libro dentro del efecto de +350,3 Elo (ver arriba);
  tampoco dice nada sobre otros controles de reloj (todo se midió a
  `movetime=100`, el "control de reloj razonable" elegido, sin barrer la
  curva completa como sí se hizo en la Fase 5).

Ficheros:
`experiments/results/2026-09-18_fase6-cierre-gauntlet-campeon-vs-panel.json`,
`experiments/results/2026-09-18_fase6-cierre-ancla-externa.json`.

Comandos de reproducción:

```sh
cargo build --release -p tk-arena-cli -p tk-engine -p tk-tools

./target/release/tk-arena-cli gauntlet \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,tb=experiments/tablebases/kazakh,book=data/books/kazakh-az-gen7-book-fixed.tkb" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --agent ab-classic \
  --agent uct \
  --agent greedy-eval \
  --agent greedy-capture \
  --agent random \
  --ruleset kazakh --pairs 300 --seed 900 --opening-plies 0 --tc movetime=100 --threads 10 \
  --sprt --elo0 0 --elo1 20 --alpha 0.05 --beta 0.05 \
  --out 2026-09-18_fase6-cierre-gauntlet-campeon-vs-panel

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,tb=experiments/tablebases/kazakh,book=data/books/kazakh-az-gen7-book-fixed.tkb" \
  --agent "tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=third_party/alpha_zero_toguz_Qumalaq/checkpoints/training_steps_4800.ckpt,Rules=kazakh,timeout=30000" \
  --ruleset kazakh --pairs 30 --seed 950 --opening-plies 0 --tc movetime=100 --threads 2 \
  --out 2026-09-18_fase6-cierre-ancla-externa
```

## Fase 7 — Bloque A: validación del instrumento (2026-09-18)

Windows 11, 16 hilos lógicos, `--release`, reglamento kazakh, 12 hilos de
arena (salvo donde se indica). Protocolo P7-SPRT completo en
`docs/plans/fase-7.md` y ADR 0019. Objetivo del bloque: antes de medir
ninguna candidata de esta fase, comprobar que el instrumento de medida (la
propia arena, con las reglas de método nuevas) distingue de verdad ~20 Elo, y
no solo lo parece. **Ninguna cifra de este bloque compara redes distintas**
salvo A3 y A5, que comparan diferencias sintéticas o conocidas a propósito
para calibrar, no candidatas reales de la fase.

### A0 — Calibración de coste

`az:net=experiments/nets/kazakh/az-gen7.onnx` contra sí misma, `nodes=1000`,
12 hilos, 100 pares, semilla 1048576.

| Pares | games/s | pares/min |
| --- | --- | --- |
| 100 | 2,2250 | **66,8** |

Por debajo de los 75-85 pares/min extrapolados de una medición previa a 4
hilos, pero muy por encima del umbral de aborto (50 pares/min, que habría
obligado a recortar el resto del plan). Consecuencia: el Bloque A completo
sale en ~67 min en vez de los ~62 presupuestados. Elo de esta propia corrida
sobre verdad conocida 0: +13,9 [−16,4, +44,5] (100 pares, no es una medición
del suelo de ruido, es un subproducto de la calibración — para eso está A1).

### A1 — Control nulo A/A

Misma red contra sí misma, `nodes=1000`, `--opening-plies 4`, cuatro corridas
independientes de 400 pares con semillas `1048576*K` (K = 1..4, ADR 0019 D4).
Verdad conocida: 0 Elo.

| K | Semilla | Pares | Elo | IC 95 % | pares/min |
| --- | --- | --- | --- | --- | --- |
| 1 | 1.048.576 | 400 | +0,43 | [−15,5, +16,3] | 61,1 |
| 2 | 2.097.152 | 400 | −1,74 | [−18,3, +14,9] | 60,1 |
| 3 | 3.145.728 | 400 | +2,17 | [−14,3, +18,6] | 58,9 |
| 4 | 4.194.304 | 400 | −1,30 | [−17,0, +14,4] | 66,1 |

Agregado de las 1600 pares (pentanomial sumado): `[163, 70, 1135, 69, 163]`,
score 0,49984, varianza por par 0,05637, **Elo −0,11, IC 95 % [−8,19, +7,98]**,
casilla central 0,709.

**Criterio C1 cumplido** (`|Elo| ≤ 10` con el intervalo conteniendo el cero y
semiancho ≤ 12). El titular: el suelo de ruido pasa de los **±91 Elo** del
control nulo de la Fase 5 (ronda 8, dos redes byte a byte idénticas, 24
pares, +29,0 [−60,6, +122,8]) a **±8,09 Elo** — factor 11.

**Anomalía sin explicar, dejada como deuda abierta.** La desviación típica de
los cuatro puntos es **1,79 Elo**, cuando cada corrida individual tiene un IC
de ±16 y debería rondar 8,2 de dispersión entre sí. Es ~4,6× más consistente
de lo que daría el azar (p ≈ 1,4 % con 3 grados de libertad). Las semillas
son disjuntas por construcción (`1048576*K` con índices de par < 512 no
puede solaparse en `mix(seed ^ index)`, comprobado) — o es casualidad con una
muestra de cuatro, o las corridas están más correlacionadas de lo que
aparentan, en cuyo caso el IC del agregado sería optimista. No invalida C1,
que se juzga sobre el agregado, pero cualquiera que use esta cifra como
suelo de ruido de referencia debe saber que el error real podría ser algo
mayor que ±8,09.

### A2 — El nulo pasado por la regla de decisión de etapa 1

Mismo A/A, ahora bajo el SPRT de cribado completo (`--tc nodes=1000 --sprt
--elo0 0 --elo1 20 --alpha 0.05 --beta 0.05 --sprt-min-pairs 100`, tope 600
pares), semilla `1048576*6`.

| Pares jugados | Veredicto | LLR | Elo | IC 95 % |
| --- | --- | --- | --- | --- |
| 330 (de 600, predicho ~456) | **H0** | −3,11 | −2,1 | [−19,4, +15,2] |

Pentanomial `[33, 12, 242, 12, 31]`. **Criterio C2 cumplido**: la regla de
decisión de la etapa 1 no dispara sobre un nulo real.

### A3 — Control de potencia sintético

Un nulo prueba que el instrumento no ve lo que no hay; hace falta además
probar que ve lo que sí hay. Contendiente sintético con signo garantizado y
sin entrenar nada: la misma red campeona con `simulations=64` contra
`simulations=56`, `--tc unlimited` (para que `search_gumbel` use su propio
presupuesto en vez del control externo), semilla `1048576*11`.

**Comprobación previa obligatoria** de que el *sequential halving* no
cuantiza los dos presupuestos a la misma búsqueda de hecho (si lo hiciera,
el control mediría diferencia cero por construcción, no por falta de
potencia del instrumento): 20 pares de 64-vs-64 dan 286.605 nodos y 20 de
56-vs-56 dan 215.205 — difieren, el control vale.

| Pares jugados | Veredicto | LLR | Elo | IC 95 % |
| --- | --- | --- | --- | --- |
| 223 (de 600, criterio: <400) | **H1** | 2,97 | **+37,5** | [+10,8, +64,7] |

Pentanomial `[25, 12, 122, 18, 46]`. **Criterio C3 cumplido.**

**Corrección honesta de la extrapolación del plan.** Se esperaban ~+70 Elo,
extrapolando log-linealmente desde el +373,6 que la Ronda 5 de
`experiments/az-training.md` midió al pasar el autojuego de 32 a 64
simulaciones. Lo medido aquí es +37,5 Elo. La curva de simulaciones es más
plana cerca de 64 de lo que aquel salto sugería, coherente con que la Ronda
6 ya encontrara saturación entre 64 y 128 simulaciones. El control sirve
igual, y de hecho mejor: demuestra que el instrumento resuelve un efecto de
~37 Elo, que es justo la banda donde viven las mejoras que esta fase quiere
medir — no una diferencia enorme y fácil.

### A4 — Suelo de ruido en las condiciones de la etapa 2

A/A a `movetime=100` (la etapa de decisión de verdad, no el cribado), 400
pares, semilla `1048576*5`.

| Pares | Elo | IC 95 % | var/par | casilla central | pares/min |
| --- | --- | --- | --- | --- | --- |
| 400 | −2,17 | [−17,6, +13,3] | 0,05140 | 0,725 | 24,9 |

La varianza predicha por el plan era 0,051: clavada. Semianchos derivados de
esta varianza real, para lo que la etapa 2 podrá afirmar en el resto de la
fase:

| Pares | Semiancho |
| --- | --- |
| 400 | ±15,45 Elo |
| 600 | ±12,61 Elo |
| 800 | ±10,92 Elo |

### A5 — Barrido de `--opening-plies`

`az:net=…/az-gen7.onnx` contra `az:net=…/az-gen11.onnx` (diferencia real
fija, no sintética), 250 pares por celda, `nodes=1000`, `P ∈ {4, 6, 8}`,
semillas `1048576*8`/`1048576*9`/`1048576*10`.

La cantidad que se minimiza no es la varianza sola —minimizarla a secas
lleva al caso degenerado del pentanomial colapsado— sino los pares
esperados hasta decisión bajo el SPRT de etapa 1,
`N = 2·2,944·var / [(s1−s0)(2s−s0−s1)]` con `elo1 = 20`:

| `--opening-plies` | Elo | IC 95 % | casilla central | var/par | N esperado |
| --- | --- | --- | --- | --- | --- |
| 4 (defecto del proyecto) | +62,5 | [+37,0, +88,7] | 0,532 | 0,08433 | 116 |
| 6 | +67,5 | [+42,8, +93,0] | 0,536 | 0,07828 | **98** |
| 8 | +67,5 | [+42,2, +93,6] | 0,556 | 0,08228 | 103 |

**El defecto del proyecto (`P = 4`) es el peor de los tres.** Ninguna celda
se acerca al umbral de aborto (casilla central > 0,85 con varianza < 0,02),
así que no hay degeneración del pentanomial en ningún punto barrido.

**Decisión: `--opening-plies 8`**, por la regla de desempate declarada
*antes* de medir (empate dentro del ruido → gana el `P` mayor, por el
depósito de aperturas: `perft(4) = 5.199`, pequeño para 1600 pares, frente a
`perft(8)` mucho mayor). Hay que decir con la misma franqueza que `P = 6`
tiene la mejor estimación puntual de `N` (98 contra 103, un 5 %) y que con
250 pares por celda el error típico de una `var` medida ronda el 9 % — 6 y 8
son indistinguibles con esta muestra. Quedarse con el 6 *después* de ver los
números habría sido exactamente el sesgo de selección que este protocolo
existe para evitar; la regla se declaró antes y se aplica tal cual, aunque
el resultado no sea el más limpio posible.

### Veredicto del Bloque A

**Criterios C1-C4 cumplidos.** El instrumento está validado con las cuatro
piezas que el protocolo exigía (nulo agregado, nulo bajo la regla de
decisión, control de potencia, elección de apertura medida) y ninguna
candidata de la fase se ha medido todavía con él, que era el orden que el
plan exigía explícitamente. El Bloque A no entra en la escalera de Elo del
proyecto (ninguna de estas corridas compara agentes distintos con intención
de decidir fuerza real, excepto A3 y A5, que son controles de calibración
declarados como tales): se registra aquí por trazabilidad y para que
cualquier medición futura de la fase pueda citar su propio suelo de ruido
sin tener que repetirlo.

Ficheros: `experiments/results/2026-09-18_fase7-A0-calibracion.json`,
`experiments/results/2026-09-18_fase7-A1-aa-nodes1000-k{1,2,3,4}.json`,
`experiments/results/2026-09-18_fase7-A2-aa-sprt.json`,
`experiments/results/2026-09-18_fase7-A3b-sims64-vs-56.json`,
`experiments/results/2026-09-18_fase7-A4-aa-movetime100.json`,
`experiments/results/2026-09-18_fase7-A5-plies{4,6,8}.json`.

Comandos de reproducción:

```sh
cargo build --release -p tk-arena-cli

# A0 — calibración de coste
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 100 --seed 1048576 --opening-plies 4 \
  --tc nodes=1000 --threads 12 --event fase7-calibracion \
  --out 2026-09-18_fase7-A0-calibracion

# A1 — control nulo A/A, K=1..4 (repetir con seed = 1048576*K)
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 400 --seed 1048576 --opening-plies 4 \
  --tc nodes=1000 --threads 12 --event fase7-control-nulo \
  --out 2026-09-18_fase7-A1-aa-nodes1000-k1

# A2 — el nulo bajo el SPRT de etapa 1
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 600 --seed 6291456 --opening-plies 4 \
  --tc nodes=1000 --threads 12 --sprt --elo0 0 --elo1 20 \
  --alpha 0.05 --beta 0.05 --sprt-min-pairs 100 \
  --event fase7-control-nulo-sprt --out 2026-09-18_fase7-A2-aa-sprt

# A3 — control de potencia sintético
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,simulations=64" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,simulations=56" \
  --ruleset kazakh --pairs 600 --seed 11534336 --opening-plies 4 \
  --tc unlimited --threads 12 --sprt --elo0 0 --elo1 20 \
  --alpha 0.05 --beta 0.05 --sprt-min-pairs 100 \
  --event fase7-potencia-banda --out 2026-09-18_fase7-A3b-sims64-vs-56

# A4 — suelo de ruido en condiciones de etapa 2
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 400 --seed 5242880 --opening-plies 4 \
  --tc movetime=100 --threads 12 --event fase7-control-nulo-mt100 \
  --out 2026-09-18_fase7-A4-aa-movetime100

# A5 — barrido de --opening-plies (repetir con plies = 4, 6, 8 y su semilla)
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen11.onnx" \
  --ruleset kazakh --pairs 250 --seed 8388608 --opening-plies 4 \
  --tc nodes=1000 --threads 12 --event fase7-barrido-aperturas \
  --out 2026-09-18_fase7-A5-plies4
```

## Fase 7 — Bloque B: diagnóstico offline y reentrenamiento sin tocar código (2026-09-18)

Windows 11, 16 hilos lógicos, `--release`, reglamento kazakh, 12 hilos de
arena. Mismo protocolo P7-SPRT de la etapa 1 (`docs/plans/fase-7.md`, ADR
0019): `--tc nodes=1000`, SPRT `[0, 20]`, `α = β = 0,05`,
`--sprt-min-pairs 100`, tope 600 pares, `--opening-plies 8` (la política de
la fase desde el cierre del Bloque A). Semillas `1048576*K` con K = 21..25,
disjuntas de las K = 1..11 ya gastadas por el Bloque A. Todas las corridas
de arena parten de `az-gen7.onnx` o de redes entrenadas sobre el mismo
dataset del bloque, `experiments/datasets/kazakh/selfplay-p7b.tkds`
(2.165.446 posiciones, generado con `az-gen7.onnx`, 64 simulaciones,
semilla 20260918).

**Todo lo que sigue es cribado de etapa 1.** Ninguna cifra de este bloque es
publicable como Elo del proyecto (criterio C8, ADR 0019 D3): lo que decide
es el **veredicto** del SPRT (H0/H1), no el punto estimado, que se da solo
para orientar la lectura de cada resultado y queda sujeto al sesgo de
parada opcional propio de una corrida detenida por SPRT. Las cifras que sí
entrarán en la escalera de Elo del proyecto saldrán del Bloque E, con N
fijo, `movetime=100` y sin `--sprt`.

### B0 — Diagnóstico offline del dataset

`python/az/diagnose.py` sobre `selfplay-p7b.tkds`, sin lanzar ninguna
partida.

| Tramo | n | entropía media (nats) | soporte medio (de 9) | one-hot exacto |
| --- | --- | --- | --- | --- |
| Total | 2.165.446 | 0,62 | 6,1 | 2,38 % |
| Apertura (ply < 10) | 180.000 | 0,18 | 8,1 | 0,00 % |
| Medio juego (10 ≤ ply < 30) | 359.972 | 0,58 | 7,6 | 0,00 % |
| Final (ply ≥ 30) | 1.625.474 | 0,68 | 5,6 | 3,17 % |

El punto 2 del diagnóstico que abre `docs/plans/fase-7.md` afirma que "el
objetivo de política satura a un *one-hot* exacto". Medido sobre las
2.165.446 posiciones reales del dataset de la fase, eso es **falso tal como
está enunciado**: el *one-hot* exacto aparece en el 2,38 % de las
posiciones, y en el 0,00 % de las de apertura y medio juego — es un
fenómeno de **final de partida** (3,17 % con ply ≥ 30), no una degeneración
general. La entropía media del objetivo es 0,62 nats sobre un máximo de
log 9 = 2,20, con soporte medio de 6,1 casillas de 9. **Esto no invalida la
observación original**: la saturación existe y es real donde existe, y es
la razón de que el muestreo por temperatura tenga que partir de
`policy_logits` y no del objetivo ya normalizado — pero sí invalida el
tamaño del problema que la fase le suponía.

La segunda mitad del diagnóstico va en el otro sentido y **confirma** el
punto 3 del plan: la entropía del objetivo en apertura es de solo 0,18
nats (mediana 0,014 nats: la mayoría de posiciones de apertura son
prácticamente deterministas, con una cola de unas pocas que suben la
media), o sea que jugar por argmax reproduce casi siempre la misma
partida. La diversidad no se consigue con temperatura sobre un objetivo
tan picudo, se consigue con apertura aleatoria real — la palanca que
implementó el Bloque C.

### B1 — `c_scale`, falsado en las dos direcciones

Única de las cuatro constantes de Gumbel de ADR 0016 D7 con una hipótesis
dirigida detrás (las otras tres, `c_visit`, `c_puct` y `m`, quedaron fuera
de alcance por inertes o casi redundantes — adenda de ADR 0016 de
2026-09-18, tabla de `docs/plans/fase-7.md`). Dos corridas de `az-gen7` con
`c_scale` modificado contra `az-gen7` sin tocar (valor por defecto).

**B1a — `c_scale = 0,5` (semilla 22.020.096):**

| Pares jugados | Veredicto | LLR | Elo | IC 95 % |
| --- | --- | --- | --- | --- |
| 254 (de 600) | **H0** | −3,01 | −4,1 | [−23,1, +14,9] |

Pentanomial `[23, 12, 189, 8, 22]`.

**B1b — `c_scale = 2,0` (semilla 23.068.672):**

| Pares jugados | Veredicto | LLR | Elo | IC 95 % |
| --- | --- | --- | --- | --- |
| 166 (de 600) | **H0** | −3,06 | −14,7 | [−39,7, +10,2] |

Pentanomial `[19, 9, 120, 3, 15]`.

Las dos direcciones dan H0: ni reducir a la mitad ni doblar `c_scale`
cambia la fuerza de forma que este cribado detecte. Encaja con B0: si el
objetivo de política no está saturado como suponía la premisa de la fase
(2,38 % de one-hot exacto en todo el dataset, no una degeneración general),
`c_scale` no es la restricción que está atando la búsqueda — no hay una
masa concentrada en un único punto que su escalado tenga que repartir o
comprimir — y eso explica el resultado en vez de solo describirlo.

### B2 — `normalise_q`, la primera candidata que pasa el cribado

`az-gen7` con `normalise_q=true` (opción que entró desactivada por defecto
con el Bloque A, adenda de ADR 0016 de 2026-09-18, a la espera justamente
de este SPRT) contra `az-gen7` sin tocar, semilla 24.117.248.

| Pares jugados | Veredicto | LLR | Elo | IC 95 % |
| --- | --- | --- | --- | --- |
| 464 (de 600) | **H1** | +2,97 | +18,0 | [+3,6, +32,4] |

Pentanomial `[33, 18, 334, 26, 53]`. Es la primera candidata de la fase que
pasa el cribado. **El cribado no basta para activarla por defecto**: es
barato y determinista pero, por C8, no publicable — falta la medición de
etapa 2 del Bloque E, a `movetime=100`, N fijo y sin `--sprt`, antes de
tocar el valor por defecto de `tk-search`.

### B3 — Las épocas

Dos redes entrenadas sobre el mismo dataset (`selfplay-p7b.tkds`, ventana
de repetición 1, sin generar autojuego nuevo): `az-p7b-base` (16 épocas,
tasa de aprendizaje constante, igual que las 12 generaciones anteriores de
la campaña) y `az-p7b-long` (48 épocas, `--lr-schedule cosine --patience
48`, es decir, sin parada temprana real).

| Red | Épocas | Mejor época | `val_loss` en la mejor época |
| --- | --- | --- | --- |
| `az-p7b-base` | 16 | 16 de 16 | 2,6985 |
| `az-p7b-long` | 48 | 48 de 48 | 2,6347 |

En las dos corridas la mejor época es la última: **ni con 48 épocas y
recocido coseno la red llega a sobreajustar** sobre este dataset.

**B3a — `az-p7b-long` contra `az-p7b-base` (semilla 25.165.824):**

| Pares jugados | Veredicto | LLR | Elo | IC 95 % |
| --- | --- | --- | --- | --- |
| 240 (de 600) | **H1** | +2,95 | +29,0 | [+6,7, +51,5] |

Pentanomial `[19, 8, 168, 4, 41]`. 48 épocas con recocido coseno gana a las
16 de hoy **sobre los mismos datos**, lo que confirma el punto 1 del
diagnóstico de apertura de la fase (infra-entrenamiento): no es un defecto
de esta ronda concreta, las 12 generaciones anteriores de la campaña
agotaron igualmente sus 16 épocas sin parada temprana.

**B3b — `az-p7b-long` contra `az-gen7` (semilla 26.214.400):**

| Pares jugados | Veredicto | LLR | Elo | IC 95 % |
| --- | --- | --- | --- | --- |
| 100 (de 600, mínimo del protocolo) | **H0** | −3,88 | −66,8 | [−108,1, −27,3] |

Pentanomial `[23, 13, 52, 3, 9]`. Es el hallazgo caro del bloque: esa misma
red, mejor entrenada, pero desde cero sobre **una sola generación** de
datos, se queda muy por debajo de `az-gen7` — el producto de siete vueltas
del bucle generacional de la Fase 5 con ventana de repetición de 2
(+55,5 Elo [+7,9, +105,2] medido en su momento contra su propio control,
Fase 5 ronda 11). Entrenar mejor sobre poco no sustituye a entrenar sobre
más generaciones: es lo que fija la configuración del Bloque D, que no
puede saltarse la ventana de repetición.

### Veredicto del Bloque B

De las tres candidatas cribadas: `c_scale` queda **descartada en las dos
direcciones** (B1a y B1b, ambas H0); `normalise_q` queda **aceptada en
cribado y pendiente de etapa 2** (B2, H1, +18,0 Elo estimado); y el barrido
de épocas deja dos lecturas con signos opuestos que juntas fijan una
decisión de diseño: más épocas sobre los mismos datos ayuda (B3a, H1,
+29,0 Elo estimado) pero no sustituye a más datos de más generaciones
(B3b, H0, −66,8 Elo estimado) — el Bloque D reentrena con más épocas **y**
mantiene la ventana de repetición de 2, no una cosa en vez de la otra. El
diagnóstico offline (B0) revisa a la baja el tamaño del problema de
saturación de política que motivó parte de esta fase (2,38 % de one-hot
exacto medido, no una degeneración general, y 0,00 % en apertura y medio
juego) sin invalidar la observación que sí motiva el resto de la fase: la
entropía del objetivo en apertura es de solo 0,18 nats, por lo que jugar
por argmax en apertura reproduce casi siempre la misma partida, y la
diversidad tiene que venir de apertura aleatoria real — la palanca que
implementó el Bloque C — y no de temperatura sobre un objetivo tan picudo.

Ficheros: `experiments/results/2026-09-18_fase7-B0-diagnostico.json`,
`experiments/results/2026-09-18_fase7-B1a-cscale0.5.json`,
`experiments/results/2026-09-18_fase7-B1b-cscale2.0.json`,
`experiments/results/2026-09-18_fase7-B2-normaliseq.json`,
`experiments/results/2026-09-18_fase7-B3a-long-vs-base.json`,
`experiments/results/2026-09-18_fase7-B3b-long-vs-gen7.json`,
`experiments/nets/kazakh/az-p7b-base.train.json`,
`experiments/nets/kazakh/az-p7b-long.train.json`.

Comandos de reproducción:

```sh
cargo build --release -p tk-arena-cli -p tk-selfplay

# B0 — dataset del bloque, y el diagnóstico offline sobre él
./target/release/tk-selfplay --net experiments/nets/kazakh/az-gen7.onnx --ruleset kazakh \
  --games 18000 --threads 12 --seed 20260918 --simulations 64 --stats \
  --out experiments/datasets/kazakh/selfplay-p7b.tkds

(cd python/az && uv run python diagnose.py \
  --dataset ../../experiments/datasets/kazakh/selfplay-p7b.tkds)

# B1a/B1b — c_scale, en las dos direcciones
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,c_scale=0.5" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 600 --seed 22020096 --opening-plies 8 \
  --tc nodes=1000 --threads 12 --sprt --elo0 0 --elo1 20 \
  --alpha 0.05 --beta 0.05 --sprt-min-pairs 100 \
  --event fase7-B-cribado --out 2026-09-18_fase7-B1a-cscale0.5

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,c_scale=2.0" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 600 --seed 23068672 --opening-plies 8 \
  --tc nodes=1000 --threads 12 --sprt --elo0 0 --elo1 20 \
  --alpha 0.05 --beta 0.05 --sprt-min-pairs 100 \
  --event fase7-B-cribado --out 2026-09-18_fase7-B1b-cscale2.0

# B2 — normalise_q
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,normalise_q=true" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 600 --seed 24117248 --opening-plies 8 \
  --tc nodes=1000 --threads 12 --sprt --elo0 0 --elo1 20 \
  --alpha 0.05 --beta 0.05 --sprt-min-pairs 100 \
  --event fase7-B-cribado --out 2026-09-18_fase7-B2-normaliseq

# Las dos redes de B3, entrenadas sobre el mismo dataset
(cd python/az && uv run python train_az.py \
  --dataset ../../experiments/datasets/kazakh/selfplay-p7b.tkds \
  --out ../../experiments/nets/kazakh/az-p7b-base --epochs 16)
(cd python/az && uv run python train_az.py \
  --dataset ../../experiments/datasets/kazakh/selfplay-p7b.tkds \
  --out ../../experiments/nets/kazakh/az-p7b-long \
  --epochs 48 --lr-schedule cosine --patience 48)

# B3a — más épocas, mismos datos
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-p7b-long.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-p7b-base.onnx" \
  --ruleset kazakh --pairs 600 --seed 25165824 --opening-plies 8 \
  --tc nodes=1000 --threads 12 --sprt --elo0 0 --elo1 20 \
  --alpha 0.05 --beta 0.05 --sprt-min-pairs 100 \
  --event fase7-B-cribado --out 2026-09-18_fase7-B3a-long-vs-base

# B3b — más épocas no sustituye a más generaciones
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-p7b-long.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 600 --seed 26214400 --opening-plies 8 \
  --tc nodes=1000 --threads 12 --sprt --elo0 0 --elo1 20 \
  --alpha 0.05 --beta 0.05 --sprt-min-pairs 100 \
  --event fase7-B-cribado --out 2026-09-18_fase7-B3b-long-vs-gen7
```

## Fase 7 — Bloque D: bucle generacional con puerta (2026-09-18)

Windows 11, `--release`, reglamento kazakh. Bucle estilo KataGo (ADR 0019
D7): cada vuelta genera autojuego con la **campeona aceptada** vigente
(`bins/tk-selfplay`, 15.000 partidas, 64 simulaciones, `--opening-plies 4
--temperature 1.0 --temperature-plies 12`), entrena sobre una ventana de
repetición de 2 generaciones (`python/az/train_az.py`, 48 épocas, recocido
coseno, `--patience 48`, la configuración que B3a midió mejor que la de las
12 generaciones anteriores de la campaña) y pasa la candidata por la puerta
de la **etapa 1** del protocolo P7-SPRT (`--tc nodes=1000`, SPRT `[0, 20]`,
`α = β = 0,05`, `--opening-plies 8`, tope 600 pares) contra la campeona
vigente: solo se acepta y releva a la campeona si gana. Registro completo
en `experiments/az-p7-campaign-kazakh.csv`; parámetros exactos en
`experiments/az-p7-campaign-config.json`. Semillas de puerta `1048576 * (100
+ gen)`, disjuntas de las de los Bloques A y B.

**Todo este bloque es cribado de etapa 1, igual que el Bloque B.** Ninguna
cifra de esta sección es publicable como Elo del proyecto (criterio C8): lo
que decide si una generación releva a la campeona es el **veredicto** del
SPRT, no el punto estimado. Las generaciones 1-6 corrieron con 12 hilos de
arena para la puerta y las 7-8 con 9 (el autojuego en sí siempre a 9 hilos,
`experiments/az-p7-campaign-config.json`); eso no contamina ninguna cifra
porque el autojuego es determinista por índice de partida y la puerta se
mide a `nodes=1000`, no a tiempo real — se deja constancia aquí porque
quien lea el CSV directamente verá la diferencia de hilos entre filas.

| gen | pares | veredicto | Elo | IC 95 % | puerta |
| --- | --- | --- | --- | --- | --- |
| 1 | 129 | H1 | +48,8 | [+16,8, +81,6] | aceptada |
| 2 | 100 | H1 | +83,2 | [+46,7, +121,6] | aceptada |
| 3 | 279 | H1 | +29,3 | [+7,4, +51,5] | aceptada |
| 4 | 476 | H1 | +20,8 | [+4,4, +37,3] | aceptada |
| 5 | 600 | sin decidir | +12,5 | [−2,4, +27,4] | rechazada |
| 6 | 370 | H1 | +23,0 | [+4,9, +41,3] | aceptada |
| 7 | 557 | H0 | +0,9 | [−14,2, +16,1] | rechazada |
| 8 | 431 | H0 | −50,7 | [−88,0, −14,6] | rechazada |

Cada fila enfrenta la generación candidata contra la campeona vigente en
ese momento (no siempre `az-gen7`: desde la generación 2 en adelante la
campeona es la generación anterior aceptada). Campeona final del bloque:
**`az-p7-gen6.onnx`**. Sin faltas (`IllegalMove`/`Timeout`/`Crash`) en
ninguna de las ocho puertas (`forfeits` a 0 en los ocho JSON). Tiempo total
de las ocho puertas ≈ 2757 s (~46 min); sumando autojuego y entrenamiento
de las ocho vueltas completas (columna `segundos` del CSV) ≈ 13.513 s
(~3 h 45 min).

Tamaño de los datasets por generación, para que la comparación con el
Bloque B de más abajo sea trazable (`posiciones_ventana` es la suma de la
generación actual y la anterior, ventana de repetición 2; en la generación
1 no hay generación previa, así que coincide con `posiciones_gen`):

| gen | posiciones_gen | posiciones_ventana | val_loss (mejor época) |
| --- | --- | --- | --- |
| 1 | 1.825.742 | 1.825.742 | 3,075221 |
| 2 | 1.801.673 | 3.627.415 | 2,953696 |
| 3 | 1.915.587 | 3.717.260 | 2,768863 |
| 4 | 1.960.926 | 3.876.513 | 2,711262 |
| 5 | 1.945.953 | 3.906.879 | 2,753770 |
| 6 | 1.952.723 | 3.898.676 | 2,781346 |
| 7 | 1.923.381 | 3.876.104 | 2,760652 |
| 8 | 1.924.663 | 3.848.044 | 2,729992 |

Tres cosas que contar, además de la tabla:

1. **Los pares hasta decidir crecen conforme la mejora por vuelta encoge**
   (129, 100, 279, 476, 600...). Es la firma de acercarse al umbral de 20
   Elo del cribado: cuanto más pequeño el efecto real, más partidas hace
   falta para separarlo del ruido bajo el mismo SPRT `[0, 20]`, y esa
   tendencia creciente es lo que anunció el final del bucle generacional
   antes de que ocurriera, no una sorpresa de las generaciones 7-8.
2. **La regla de parada se declaró antes de medir la generación 8: dos
   rechazos seguidos cierran el bloque.** La generación 7 (H0) y la 8 (H0,
   con Elo relativo negativo) fueron esos dos rechazos consecutivos, y el
   bloque se cerró ahí en vez de seguir hasta la generación 12 que estaba
   planificada en `docs/plans/fase-7.md`. Importa decirlo explícitamente
   porque seguir tirando generaciones hasta que una pase por azar es
   exactamente el sesgo de selección que la falsabilidad declarada por
   adelantado del criterio C6 (y ADR 0019 D7) existe para evitar: la regla
   de parada estaba fijada antes de ver el dato que la disparó, no elegida
   después para justificar detenerse aquí.
3. **La comparación con el Bloque B es el hallazgo del bloque.** En el
   Bloque B (fila B3b), una red entrenada de cero sobre una sola
   generación de datos **sin diversidad** (apertura fija, argmax) quedó en
   **−66,8 Elo** contra `az-gen7`. Aquí, la generación 1 del bucle —misma
   arquitectura, mismas 48 épocas con recocido coseno, y de hecho **menos**
   datos (1.825.742 posiciones frente a las 2.165.446 del dataset de
   B)— **ganó** a `az-gen7` por **+48,8 Elo**. La diferencia entre los dos
   experimentos es la diversidad del autojuego (apertura aleatoria y
   temperatura, Bloque C) más la ventana de repetición de 2 generaciones:
   un vuelco de **~115,6 Elo** (48,8 − (−66,8)) atribuible a esas dos
   palancas y no a las épocas, que ya estaban presentes en los dos
   experimentos.

### Veredicto del Bloque D

Bucle cerrado por su propia regla declarada, en la generación 8 de un máximo
planificado de 12, tras dos rechazos consecutivos (7 y 8). Campeona
resultante: **`az-p7-gen6.onnx`**, que pasa al Bloque E como candidata a
medir en etapa 2. Como el resto del bloque es cribado de etapa 1, **ninguna
cifra de esta tabla entra en la escalera de Elo del proyecto** (criterio
C8): eso es lo que hace el Bloque E, a continuación.

Ficheros: `experiments/az-p7-campaign-kazakh.csv`,
`experiments/az-p7-campaign-config.json`,
`experiments/results/2026-09-18_fase7-D-gen{1..8}-vs-campeona.json` (y sus
`.tkn`), `experiments/nets/kazakh/az-p7-gen{1..8}.{onnx,train.json}`.

Comandos de reproducción (una vuelta genérica; `gen` es el número de
generación, `campeona` es la red aceptada en la vuelta anterior o
`az-gen7.onnx` en la generación 1):

```sh
cargo build --release -p tk-selfplay -p tk-arena-cli
(cd python/az && uv run python train_az.py)   # ver train_args

# autojuego con la campeona vigente
./target/release/tk-selfplay --net experiments/nets/kazakh/<campeona>.onnx \
  --ruleset kazakh --games 15000 --threads 9 --simulations 64 \
  --opening-plies 4 --temperature 1.0 --temperature-plies 12 \
  --seed $((20260918 + gen * 7919)) --stats \
  --out experiments/datasets/kazakh/selfplay-az-p7-gen<gen>.tkds

# entrenamiento sobre ventana de 2 generaciones (48 épocas, coseno, sin parada temprana)
(cd python/az && uv run python train_az.py \
  --dataset ../../experiments/datasets/kazakh/selfplay-az-p7-gen<gen-1>.tkds \
             ../../experiments/datasets/kazakh/selfplay-az-p7-gen<gen>.tkds \
  --out ../../experiments/nets/kazakh/az-p7-gen<gen> \
  --epochs 48 --lr-schedule cosine --patience 48)

# puerta: SPRT de cribado contra la campeona vigente
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-p7-gen<gen>.onnx" \
  --agent "az:net=experiments/nets/kazakh/<campeona>.onnx" \
  --ruleset kazakh --pairs 600 --seed $((1048576 * (100 + gen))) \
  --opening-plies 8 --tc nodes=1000 --threads 12 --sprt --elo0 0 --elo1 20 \
  --alpha 0.05 --beta 0.05 --sprt-min-pairs 100 \
  --event fase7-puerta-gen<gen> \
  --out 2026-09-18_fase7-D-gen<gen>-vs-campeona
```

## Fase 7 — Bloque E: las tres mediciones publicables (2026-09-18)

Windows 11, `--release`, reglamento kazakh. Las tres corridas de este
bloque son **etapa 2** del protocolo P7-SPRT: `--pairs 600
--opening-plies 8 --tc movetime=100 --threads 12`, **sin `--sprt`** (N fijo,
sin parada opcional), semillas `1048576*K` con K = 31, 32, 33. Son las
primeras corridas de N fijo de toda la fase, y por tanto las primeras
elegibles para publicarse como Elo del proyecto bajo el criterio C8.

| Medición | Emparejamiento | Elo | IC 95 % | score | pentanomial | pares/min |
| --- | --- | --- | --- | --- | --- | --- |
| E1 | `az:net=…/az-p7-gen6.onnx` vs `az:net=…/az-gen7.onnx` | **+162,28** | [+144,89, +180,47] | 0,7179 | `[10, 8, 281, 51, 250]` | 23,2 |
| E2 | `az:net=…/az-p7-gen6.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors` | **+131,61** | [+112,44, +151,58] | 0,6808 | `[28, 67, 185, 83, 237]` | 26,8 |
| E3 | `az:net=…/az-p7-gen6.onnx,normalise_q=true` vs `az:net=…/az-p7-gen6.onnx` | **−2,32** | [−13,76, +9,12] | 0,4967 | `[46, 26, 461, 24, 43]` | 25,7 |

Sin `IllegalMove` ni `Crash` en ninguna de las tres corridas. Una anomalía
menor: E2 registra **1 `Timeout`** del lado de `ab-nnue` en 1200 partidas
(0,08 %); no invalida el resultado (0 `IllegalMove`/`Crash`, y una partida
adjudicada sobre 1200 no mueve el intervalo de forma apreciable), pero se
deja constancia por transparencia. Tiempo total del bloque ≈ 4297,5 s
(~71,6 min: 1554,7 + 1342,5 + 1400,3 s).

**E1 cumple el criterio C5** de `docs/plans/fase-7.md`
(`elo_ci95[0] > 0`, y con mucho margen: +144,89 frente al mínimo exigido de
`> 0`): la campeona del Bloque D (`az-p7-gen6`) gana a `az-gen7` en la
medición de etapa 2, N fijo.

**E2 es la cifra de coronación**, la que entra en la escalera de Elo del
proyecto: `az-p7-gen6` gana a `ab-nnue:nnue=nnue-v3.safetensors` por
**+131,61 Elo [+112,44, +151,58]**, 600 pares a `movetime=100`, sin
`--sprt`. Frente al **+97,1 Elo** que la Fase 5 midió para `az` (con
`az-gen7`) contra `ab-nnue` (`experiments/ELO.md` §"Fase 5 — Paso 7"): las
dos cifras no son directamente comparables, porque aquella salió de una
corrida con `--sprt` (200 pares, parada opcional) que el criterio C8 y el
ADR 0019 D3 de esta fase señalan como sesgada al alza por parada opcional
— su intervalo no tiene la cobertura que aparenta. E2 es la primera de las
dos que se puede leer tal cual, sin ese descuento pendiente.

**E3 es el resultado más importante del bloque para el método del
proyecto, no solo un dato más.** `normalise_q` **pasó el cribado** en el
Bloque B (B2: H1, +18,0 Elo estimado, 464 de 600 pares) y **no pasa la
decisión** aquí (E3: −2,32 Elo, IC 95 % [−13,76, +9,12], conteniendo el
cero). Se queda **desactivada por defecto** en `tk-search`. Es una
demostración concreta, en este proyecto y con esta opción exacta, de para
qué sirve la segunda etapa del protocolo: con el criterio anterior a esta
fase —un SPRT de cribado y a publicar sin más— hoy estaría activada por
defecto una opción que la medición de N fijo no distingue de cero.

**Matiz obligatorio sobre E3, sin resolverlo de más**: las dos etapas
difieren en **dos** cosas a la vez, no en una sola — el método de parada
(SPRT frente a N fijo) y el control de tiempo (`nodes=1000` en el Bloque B
frente a `movetime=100` aquí). Como `normalise_q` es una reescala
aritmética sobre los valores de Gumbel que no debería costar tiempo
medible por nodo, la explicación más probable del vuelco es el sesgo de
parada opcional del SPRT de cribado, no el cambio de control de tiempo —
pero **no está probado** con lo que hay medido aquí, y separar las dos
causas exigiría otra corrida (por ejemplo, el mismo SPRT de cribado B2
repetido a `movetime=100`, o la decisión E3 repetida a `nodes=1000`) que
esta fase no ha lanzado.

**Sobre los ritmos de E1 y E2**: 23,2 frente a 26,8 pares/min difieren un
15,5 %, pero **E1 y E2 no son corridas que deban ser comparables entre
sí** — emparejamientos distintos, y `ab-nnue` mueve mucho más rápido por
jugada que `az` (que paga inferencia de red en cada simulación). La regla
del 15 % del plan de la fase se aplica a corridas que sí deberían coincidir.
El punto de comparación correcto es el suelo de ruido del Bloque A: A4
midió 24,9 pares/min con `az` contra sí misma a `movetime=100`. E1 (misma
familia de agente en las dos posiciones del emparejamiento, `az` contra
`az`) queda a 23,2, un 6,8 % por debajo de A4 — dentro de tolerancia, sin
señal de contaminación del cronómetro en esta corrida.

### Veredicto del Bloque E

**Criterio C5 cumplido** (E1). **Cifra de coronación de la fase**: `az`
con la campeona `az-p7-gen6` gana a `ab-nnue:nnue=nnue-v3.safetensors` por
**+131,61 Elo [+112,44, +151,58]**, 600 pares, `movetime=100`, N fijo, sin
`--sprt` (E2) — la primera medición de esta magnitud en el proyecto que
cumple el criterio de publicación C8 desde el primer partido, sin
comparación heredada de una corrida con `--sprt`. `normalise_q` queda
**desactivada por defecto**: pasó el cribado de etapa 1 pero no la
decisión de etapa 2 (E3), y el motivo más probable —sesgo de parada
opcional del SPRT, no el cambio de control de tiempo— queda anotado como
hipótesis sin zanjar, no como conclusión. Cero `IllegalMove`/`Crash` en
las tres corridas; un `Timeout` aislado en E2 (0,08 % de las partidas de
esa corrida) que no invalida el resultado.

Ficheros: `experiments/results/2026-09-18_fase7-E1-gen6-vs-gen7.json`,
`experiments/results/2026-09-18_fase7-E2-gen6-vs-abnnue.json`,
`experiments/results/2026-09-18_fase7-E3-normaliseq.json` (y sus `.tkn`).

Comandos de reproducción:

```sh
cargo build --release -p tk-arena-cli

# E1 — criterio C5: campeona del Bloque D contra az-gen7
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 600 --seed 32505856 --opening-plies 8 \
  --tc movetime=100 --threads 12 --event fase7-E1 \
  --out 2026-09-18_fase7-E1-gen6-vs-gen7

# E2 — coronación: campeona del Bloque D contra ab-nnue
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx" \
  --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --ruleset kazakh --pairs 600 --seed 33554432 --opening-plies 8 \
  --tc movetime=100 --threads 12 --event fase7-E2 \
  --out 2026-09-18_fase7-E2-gen6-vs-abnnue

# E3 — decisión de etapa 2 sobre normalise_q
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx,normalise_q=true" \
  --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx" \
  --ruleset kazakh --pairs 600 --seed 34603008 --opening-plies 8 \
  --tc movetime=100 --threads 12 --event fase7-E3 \
  --out 2026-09-18_fase7-E3-normaliseq
```

## Fase 7 — F: la parada por saturación, medida bajo reloj (2026-09-18)

Posterior al cierre de la fase. Sale de una observación de Gonza jugando: al
final de la partida, con la posición ya decidida, el motor seguía gastando sus
10 s por jugada. El análisis de la partida contra TogyzQumalaq Pro lo confirmó
con número: el valor de la búsqueda estaba saturado (|valor| ≥ 161 sobre 162)
desde el ply 63, el **44 %** de la partida.

**El control de tiempo correcto para esto no es `movetime=`.** Bajo tiempo por
jugada, parar antes no puede dar Elo por construcción: se gasta menos de lo
concedido y se juega la misma jugada. El ahorro solo puede convertirse en
fuerza **bajo reloj**, donde el tiempo no gastado en una posición decidida
queda para las demás. Por eso esta celda se mide con `--tc clock=10000+100` y
no con el control de la etapa 2.

`az:net=…/az-p7-gen6.onnx,early_stop_rounds=3` contra la misma red sin la
opción, SPRT de cribado, semilla `1048576*34`.

| Pares jugados | Veredicto | LLR | Elo | IC 95 % | pares/min |
| --- | --- | --- | --- | --- | --- |
| 122 (de 600) | **H0** | −3,12 | −11,4 | [−34,4, +11,5] | 10,5 |

Pentanomial `[10, 2, 102, 2, 6]`, cero faltas en las 244 partidas.

**Veredicto: la parada se queda apagada, y ahora eso es una decisión medida y
no una precaución.** La hipótesis que se pone a prueba —que el tiempo gastado
de más en posiciones decididas le estaba costando fuerza al motor— queda
falsada en este control: recuperarlo no se convierte en Elo, y el punto
estimado se inclina en contra, coherente con el riesgo que su propio doc
comment declara (el *sequential halving* puede voltear el ganador en una ronda
que la heurística ya no llega a correr).

Lo que el resultado **no** dice: que el ahorro de tiempo no sirva para nada. El
motor sí devuelve antes, y para una persona analizando en el tablero eso es
mejor aunque valgan lo mismo en Elo. La opción sigue existiendo para ese uso,
con su coste ya acotado en [−34,4, +11,5] Elo bajo este reloj.

Cifra de cribado, con `--sprt` activo: no entra en la escalera de Elo del
proyecto (criterio C8).

Fichero: `experiments/results/2026-09-18_fase7-F-earlystop-clock.json`.

```sh
./target/release/tk-arena-cli match   --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx,early_stop_rounds=3"   --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx"   --ruleset kazakh --pairs 600 --seed 35651584 --opening-plies 8   --tc clock=10000+100 --threads 12 --sprt --elo0 0 --elo1 20   --alpha 0.05 --beta 0.05 --sprt-min-pairs 100   --event fase7-F-parada-heuristica --out 2026-09-18_fase7-F-earlystop-clock
```

## Cierre del ítem 2.1 de la hoja de ruta — la anomalía del `+62,0` Elo no se reproduce, 2026-09-19

Windows 11, `--release`, commit `afa0f6f`. Repite **exactamente** los parámetros
de la corrida "buena" de Fase 6 Paso 1 (reglamento kazakh, aperturas
aleatorias de 4 semijugadas, `movetime=100`, semilla `1`, red
`experiments/nets/kazakh/az-gen7.onnx` en los dos lados, 150 pares), con una
diferencia: ahora el JSON del match lleva atribución de tiempo/nodos/
semijugadas por lado (`totals.a` / `totals.b`, commit `794cc2a`), que en
Fase 6 no existía. Máquina comprobada libre de `cargo`/`rustc`/`tk-*`/
`python`/`uv` antes de cada corrida.

- A: `tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh`
- B: `az:net=experiments/nets/kazakh/az-gen7.onnx`

Dos corridas, en este orden:

1. **`--threads 1` (la decisiva)**: a un solo hilo la arena lleva una sola
   partida a la vez, y dentro de una partida los dos agentes alternan — nunca
   piensan a la vez. No puede haber contención de CPU entre los dos canales,
   ni siquiera en principio.
2. **`--threads 2` (la réplica del número histórico)**: mismos parámetros
   que la corrida "buena" de Fase 6 Paso 1, que midió `+62,0` Elo.

### Resultado por corrida

| Hilos | Pares | Partidas | Marcador | Score (A) | Elo (A) | IC 95 % | Faltas `timeout` (A/B) | `illegal-move` (A/B) | `crash` (A/B) | Tiempo total | Fichero |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 150 | 300 | +158 =16 −126 | 0,553 | **+37,2** | [+8,4, +66,5] | 0 / 0 | 0 / 0 | 0 / 0 | 4307,4 s | `experiments/results/2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t1.json` |
| 2 | 150 | 300 | +146 =13 −141 | 0,508 | **+5,8** | [−24,9, +36,6] | 0 / 0 | 0 / 0 | 0 / 0 | 2243,1 s | `experiments/results/2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t2.json` |

Cero faltas de cualquier tipo (`illegal-move`, `timeout`, `crash`) en las 600
partidas de las dos corridas. Sin `--sprt` en ninguna de las dos: es una
medición a N fijo (ADR 0019) y entra en la escalera de Elo del proyecto.

Tabla final tal como la imprime `tk-arena-cli` (`summary_table`):

```
tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh vs az:net=experiments/nets/kazakh/az-gen7.onnx: +158 =16 -126  score 0.553  elo +37.2 [+8.4, +66.5]  pentanomial [12, 5, 98, 9, 26]  sprt n/a   # --threads 1
tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh vs az:net=experiments/nets/kazakh/az-gen7.onnx: +146 =13 -141  score 0.508  elo +5.8 [-24.9, +36.6]  pentanomial [21, 4, 96, 7, 22]  sprt n/a   # --threads 2
```

Comparación con la medición histórica de Fase 6 Paso 1 (misma configuración,
`--threads 2`, commit `092efa4`):

| Corrida | Commit | Hilos | Elo (A) | IC 95 % | Fichero |
| --- | --- | --- | --- | --- | --- |
| Fase 6 Paso 1 (histórica) | `092efa4` | 2 | **+62,0** | [+33,3, +91,6] | `experiments/results/2026-09-17_fase6-paso1_tkp-vs-az-inproc-t2-clean.json` |
| Cierre 2.1 (esta sección) | `afa0f6f` | 1 | **+37,2** | [+8,4, +66,5] | `experiments/results/2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t1.json` |
| Cierre 2.1 (esta sección) | `afa0f6f` | 2 | **+5,8** | [−24,9, +36,6] | `experiments/results/2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t2.json` |

**El `+62,0` histórico no se reproduce con los mismos parámetros.** A
`--threads 2`, la réplica exacta de la medición de Fase 6, el intervalo pasa
a `[−24,9, +36,6]` — incluye el cero, y su límite superior (`+36,6`) queda
por debajo del punto estimado histórico (`+62,0`). A `--threads 1`, donde la
contención de CPU entre los dos canales queda excluida por construcción, el
intervalo sigue sin tocar el cero (`+37,2` [`+8,4`, `+66,5`]) pero también
por debajo del histórico, y con solapamiento parcial con el intervalo de
Fase 6 (`[+33,3, +66,5]` en común). Con muestras de 150 pares los intervalos
son anchos; los tres puntos (`+62,0`, `+37,2`, `+5,8`) son compatibles con
alta varianza de corrida a corrida más que con un sesgo fijo de magnitud
estable — pero eso es una lectura de varianza, no una explicación de causa.

### Atribución por lado (`totals.a` / `totals.b`)

| Corrida | Lado | Agente | ms/semijugada | nodos/semijugada | nodos/s |
| --- | --- | --- | --- | --- | --- |
| `--threads 1` | A | tkp (proceso `tk-engine`) | 98,39 | 23.065,3 | 234.437 |
| `--threads 1` | B | az (en proceso) | 97,08 | 21.925,5 | 225.859 |
| `--threads 2` | A | tkp (proceso `tk-engine`) | 98,03 | 27.515,9 | 280.694 |
| `--threads 2` | B | az (en proceso) | 97,20 | 26.763,7 | 275.358 |

Las dos lecturas posibles del diseño del experimento, evaluadas:

- **Reparto de tiempo asimétrico** (A gasta más ms/semijugada que B): **no
  aparece de forma relevante.** La diferencia es de 1,3 ms (1,3 %) a 1 hilo y
  de 0,8 ms (0,85 %) a 2 hilos; los dos lados rondan los ~100 ms del
  `movetime` concedido, como se esperaba, sin desviación sistemática que
  pudiera explicar 37–62 Elo.
- **Rendimiento del camino en proceso** (mismo tiempo, A saca más nodos/s):
  **sí aparece, en las dos corridas**, aunque de magnitud modesta: A saca un
  3,8 % más nodos/s que B a 1 hilo y un 1,9 % más a 2 hilos (nodos/semijugada:
  +5,2 % y +2,8 % respectivamente). Es el patrón que se observa con
  consistencia, pero su magnitud (2–5 % más rendimiento) es pequeña frente al
  tamaño del efecto en Elo que se busca explicar (37–62 puntos) — no basta
  por sí sola como explicación completa.

Ninguna de las dos lecturas, sola, da cuenta del tamaño completo del efecto
histórico; la que sí aparece de forma consistente en ambas corridas es la
segunda (rendimiento de nodos/s), no la primera (reparto de reloj). No se
interpreta más allá de esto: la causa raíz queda para que la decida el
coordinador con estos números.

Comandos de reproducción (literales, ambas corridas):

```sh
./target/release/tk-arena-cli match \
  --agent "tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 150 --seed 1 --tc movetime=100 --threads 1 \
  --event roadmap-2.1-anomalia-62elo \
  --out 2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t1

./target/release/tk-arena-cli match \
  --agent "tkp:cmd=./target/release/tk-engine,NetFile=experiments/nets/kazakh/az-gen7.onnx,Ruleset=kazakh" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 150 --seed 1 --tc movetime=100 --threads 2 \
  --event roadmap-2.1-anomalia-62elo \
  --out 2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t2
```

## Roadmap ítem 1.6, Paso 0: gestor de reloj adaptativo a un control largo, 2026-09-19

Windows 11, 12 hilos, `--release`, commit `996c649`. Reglamento **kazakh**.
Máquina comprobada libre de `cargo`/`rustc`/`tk-*`/`python`/`uv` antes de
lanzar. Binarios de release al día, no se recompiló nada.

**Qué se mide.** Si el gestor de reloj adaptativo (`ClockManager::Adaptive`,
ADR 0017 D5, que estima jugadas restantes a partir de las piedras en el
tablero) juega mejor que el trivial (`remaining/20 + inc/2`, el defecto
actual) a un control de tiempo **largo**, no al control corto donde se
midió antes. Mismo agente en los dos lados —la red campeona pelada,
`az:net=experiments/nets/kazakh/az-p7-gen6.onnx`, sin libro ni tablas de
finales a propósito, para dejar que el gestor gobierne el mayor número de
decisiones y no reventar la máquina con los 5,75 GiB de `kazakh`—, gestor
atado al agente con `manager=adaptive:trivial` (A = adaptativo, B =
trivial), igual diseño que la comparación directa de Fase 6 Paso 2.

**Cifra de cribado, no entra en la escalera de Elo del proyecto**: la
corrida lleva `--sprt` (ADR 0019, criterio C8).

**Cambio de alcance decidido por Gonza durante la ejecución**: la Corrida 2
del diseño original (`clock=300000+2000`, el control exacto del bot,
estimada en 4-6 h) **queda sin medir, por decisión y no por olvido**. El
ítem de gestión de tiempo baja de prioridad por debajo del de inferencia
por lotes, y la Corrida 1 (`clock=60000+600`) ya responde la única decisión
que quedaba pendiente: si el gestor adaptativo pasa a ser el defecto, un
cambio de una línea. Gastar ~5 h más de máquina en afinar esa misma
decisión no se justificó. Ver `docs/roadmap.md` §1.6 ("Step 0, and it is
now the whole item" / "`clock=300000+2000` stays unmeasured, by decision").

| Comparación | `--tc` | Pares | Marcador (A=adaptativo) | Score (A) | Elo (A) | IC 95 % | Pentanomial | LLR | Veredicto SPRT | Faltas `timeout`/`illegal-move`/`crash` (A / B) | Tiempo | Fichero |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| A: **adaptativo** vs B: **trivial** (mismo agente `az`, red pelada, gestor atado al agente) | `clock=60000+600,manager=adaptive:trivial` | 200 | +194 =22 -184 | 0,5125 | **+8,7** | [−9,0, +26,4] | [9, 9, 158, 11, 13] | 0,38 | `continue` (sin decisión) | 0/0/0 — 0/0/0 | 6778,3 s (~113,0 min) | `experiments/results/2026-09-19_roadmap-1.6-paso0_adaptive-vs-trivial-clock60000.json` |

Tabla final tal como la imprime `tk-arena-cli` (`summary_table`):

```
az:net=experiments/nets/kazakh/az-p7-gen6.onnx vs az:net=experiments/nets/kazakh/az-p7-gen6.onnx: +194 =22 -184  score 0.512  elo +8.7 [-9.0, +26.4]  pentanomial [9, 9, 158, 11, 13]  sprt continue (llr 0.38)
```

**Cero faltas de cualquier tipo** (`illegal-move`/`timeout`/`crash` = 0 en
A y en B) en las 400 partidas. Bajo un control de 60 s + 600 ms de
incremento, ni el gestor adaptativo ni el trivial se quedaron sin tiempo ni
produjeron una jugada ilegal.

**SPRT no decide** tras los 200 pares completos (los 200 se jugaron
íntegros; el LLR nunca tocó ninguno de los dos límites, `±2,9444`, en su
trayectoria — terminó en 0,38, del lado H1 pero muy lejos del límite
superior). El marcador es casi 50 % (0,5125), Elo +8,7 [−9,0, +26,4]: el
intervalo de confianza al 95 % contiene el cero.

**Comparación explícita con el resultado nulo previo a `clock=8000+80`**
(Fase 6 Paso 2, `experiments/results/2026-09-17_fase6-paso2-manager-direct-adaptive-vs-trivial-ab.json`,
mismo diseño, agente `ab` en vez de `az`, 400 pares):

| Corrida | `--tc` | Base de reloj | Agente | Pares | Elo (A) | IC 95 % | LLR | Veredicto |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Fase 6 Paso 2 (histórica) | `clock=8000+80` | 8 s (~440 ms/jugada de presupuesto) | `ab` | 400 | −2,2 | [−23,0, +18,6] | −0,21 | `continue` |
| Roadmap 1.6 Paso 0 (esta sección) | `clock=60000+600` | 60 s, 7,5× más base y 7,5× más incremento | `az` (red pelada) | 200 | **+8,7** | [−9,0, +26,4] | 0,38 | `continue` |

El punto estimado se mueve de negativo (−2,2) a positivo (+8,7) al alargar
la base de reloj, y el signo del LLR también cruza (−0,21 a +0,38), pero
ninguna de las dos corridas decide: los dos intervalos de confianza
contienen el cero y se solapan ampliamente (`[−23,0, +18,6]` y
`[−9,0, +26,4]` comparten casi todo su rango). Con 200 pares el intervalo
de esta corrida sigue siendo ancho (35,4 Elo de punta a punta); no hay
evidencia suficiente para distinguir "el efecto aparece a controles largos"
de "es la misma varianza de corrida a corrida que ya se vio en la
repetición de la anomalía de +62 Elo". No se interpreta más allá de esto.

### Atribución por lado (`totals.a` / `totals.b`)

| Lado | Agente/gestor | Tiempo total (s) | Nodos totales | Semijugadas | ms/semijugada | nodos/semijugada | nodos/s |
| --- | --- | --- | --- | --- | --- | --- | --- |
| A | adaptativo | 39.511,8 | 5.332.596.364 | 30.663 | 1.288,6 | 173.909,8 | 134.962,2 |
| B | trivial | 38.640,2 | 4.039.470.812 | 30.649 | 1.260,7 | 131.797,8 | 104.540,7 |

El adaptativo gasta un 2,2 % más de tiempo por semijugada que el trivial
(1.288,6 ms frente a 1.260,7 ms) y con ese tiempo saca un 27,9 % más de
nodos/s (134.962 frente a 104.541), un 31,9 % más de nodos por
semijugada. Ambos lados jugaron prácticamente el mismo número de
semijugadas (30.663 frente a 30.649), consistente con cero adjudicaciones
por tiempo en ningún lado. La diferencia de rendimiento en nodos/s es
mayor que la de Elo observada y va en la misma dirección que la ventaja de
puntos del adaptativo, pero con un intervalo de confianza que cubre el
cero no se puede afirmar que explique el resultado; es la misma lectura de
cautela que en la sección de Cierre 2.1 más arriba.

Comando de reproducción (literal):

```sh
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-p7-gen6.onnx" \
  --ruleset kazakh --pairs 200 --seed 606060 --opening-plies 8 \
  --tc "clock=60000+600,manager=adaptive:trivial" --threads 12 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 --sprt-min-pairs 100 \
  --event roadmap-1.6-paso0-60s \
  --out 2026-09-19_roadmap-1.6-paso0_adaptive-vs-trivial-clock60000
```

La Corrida 2 del diseño original (`clock=300000+2000`, 100 pares, semilla
`707070`, evento `roadmap-1.6-paso0-300s`) **no se lanzó, por la decisión
de alcance descrita arriba**; no hay fichero de resultados para ella.
