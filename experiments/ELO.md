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
cruza la cota casi de inmediato. Pendiente para cuando se use el SPRT en
serio: valorar un mínimo de pares antes de dejar que decida, para no cerrar
un emparejamiento con una muestra que sería demasiado pequeña si la
diferencia real fuera de unos pocos Elo. No se ha tocado la fórmula del ADR
0010 ni el código: es una nota de uso, no un defecto.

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
- La escalera no incluye todavía ningún agente de búsqueda (Fase 2): los
  tres agentes de esta fase juegan a profundidad 1 de mirada (o 0, para
  `random`), así que las cifras de Elo miden sobre todo la calidad de la
  evaluación estática, no de la búsqueda.
