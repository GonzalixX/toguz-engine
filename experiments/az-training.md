# Diario de entrenamiento de la red de Fase 5 (`az`)

Cuaderno de laboratorio de la red de política/valor/margen del agente Gumbel
AlphaZero (Fase 5, Pasos 6-7; ADR 0016). Una entrada por ronda, con el mismo
criterio siempre: **hipótesis → configuración → observación → decisión**.

Complementa, no sustituye, a los otros dos registros:

- `experiments/ELO.md` es la escalera de Elo del proyecto: ahí van los SPRT
  formales y los resultados que deciden criterios de aceptación.
- `<red>.train.json` (junto a cada `.pt`/`.onnx` en `experiments/nets/`) es el
  registro crudo y completo de cada entrenamiento: hiperparámetros resueltos,
  dispositivo real, cabecera y checksum del dataset, serie por época con la
  pérdida desagregada por cabeza, y métricas interpretables (acierto top-1 de
  la política, error del valor y del margen en piedras) por tramo de partida.

Aquí va el razonamiento: qué se probó, qué se observó y **por qué** se decidió
lo siguiente. Nada de esto se puede reconstruir después leyendo solo los
números.

## Reglas de método que sigue esta campaña

1. **Decide la arena, no la pérdida de validación.** Es la lección cara de la
   Fase 4 (ADR 0015 addendum "Paso 7": dos redes con entrenamiento de aspecto
   impecable perdieron contra `ab-classic`). La pérdida sirve para
   *diagnosticar*, no para *decidir*.
2. **Las pérdidas de configuraciones distintas no son comparables entre sí.**
   Cambiar `--w-margin` cambia la escala del número: una `val_loss` más baja
   con otros pesos no significa una red mejor. Solo se comparan pérdidas entre
   rondas con la misma función de pérdida.
3. **Una variable por experimento.** Cuando hay dos candidatas, se prueban por
   separado y también juntas (factorial), no todas de golpe.
4. **La partición de validación es por partidas completas**, no por posiciones
   sueltas (corte contiguo sobre un fichero escrito partida a partida). Si se
   partieran posiciones al azar, posiciones de la misma partida caerían a los
   dos lados y la validación mentiría a nuestro favor.
5. **Se mide a varios controles de tiempo**, no a uno. El criterio del brief es
   "a igualdad de tiempo real" pero no fija el control, y una red cara amortiza
   su coste cuanto más tiempo hay. Medir solo en tiempos cortos es medir en el
   terreno del rival clásico. Lo que no vale es quedarse con el control
   favorable y presentar solo ese.
6. **A igualdad de nodos es diagnóstico, no criterio.** Separa dos hipótesis
   opuestas: si `az` compite a igual número de nodos pero pierde a igual
   tiempo, el problema es el *coste* de la red (red más pequeña, inferencia por
   lotes); si pierde en ambas, el problema es la *calidad* de red y búsqueda
   (entrenar mejor). Son arreglos contrarios, y sin esta medición no se sabe
   cuál toca.

## Cómo se generan los datos

```sh
# Arranque en frío (sin red: evaluación de hojas por rollout aleatorio)
./target/release/tk-selfplay --rollout --ruleset kazakh --games 18000 \
  --threads 12 --seed <s> --simulations 32 --stats \
  --out experiments/datasets/kazakh/selfplay-az-v1.tkds

# Generaciones siguientes (guiadas por la red anterior)
./target/release/tk-selfplay --net experiments/nets/kazakh/az-vN.onnx \
  --ruleset kazakh --games <n> --threads 12 --seed <s> --simulations <k> \
  --stats --out experiments/datasets/kazakh/selfplay-az-vN+1.tkds

# Entrenamiento (GPU) + exportación a ONNX en un solo paso
cd python/az && uv run python train_az.py \
  --dataset ../../experiments/datasets/kazakh/selfplay-az-vN.tkds \
  --out ../../experiments/nets/kazakh/az-vN --epochs 12
```

Los datasets y las redes están en `.gitignore` (pesan GB, son regenerables con
las semillas de arriba). Lo que se versiona es este diario, los `.train.json`
y los resultados de arena.

## Coste real de cada pieza (máquina de referencia: 16 hilos, RTX 4060 Laptop)

| Paso | Coste |
| --- | --- |
| Autojuego por *rollout*, 18.000 partidas (1,50 M posiciones) | 40 s |
| Autojuego guiado por red, 18.000 partidas a 32 simulaciones (1,65 M posiciones) | 2 min 37 s |
| Entrenamiento, 12 épocas sobre 1,5 M posiciones | 50 s (3,1 s/época) |
| Partido de arena, 24 pares a `movetime=100`, 10 hilos | ≈ 2 min |

El autojuego **no** es el cuello de botella que el brief §6 anticipaba: una
generación completa (datos + entrenamiento) cabe en unos minutos. Esto es lo
que hace viable una campaña de muchas generaciones.

---

## Ronda 1 — `az-v1`: arranque en frío por *rollout*

**Hipótesis.** La única red disponible al empezar el Paso 6 era la de pesos
aleatorios de los tests de `tk-net`. Con ella el valor de hoja es ruido puro y
MCTS no tiene con qué ordenar nada, así que el dataset no tendría señal
aprovechable. Con `UniformRollout` el valor sale de partidas aleatorias jugadas
hasta el final: señal débil pero real. Es el arranque en frío que
`docs/plans/fase-5.md` Paso 6 preveía.

**Configuración.** `selfplay-az-v1.tkds`: kazakh, 18.000 partidas, 32
simulaciones, semilla 20260917, 1.504.817 posiciones (checksum 2405073382).
Entrenamiento: 12 épocas, tronco 256×256 (129.547 parámetros), `--w-policy 1.0
--w-value 1.0 --w-margin 0.1 --w-result 0.0`, GPU.

**Observación.** Funciona de punta a punta: `tk-net` carga el `.onnx`, `az`
juega legal y gana a la línea base `uct`. Pero contra el campeón clásico
`ab-nnue` a `movetime=100` pierde **19-1** (−510,7 Elo, 10 pares). El desglose
por cabeza, que es lo que de verdad explica por qué:

| Cabeza | Pérdida (sin ponderar) | Peso | Aporte al total |
| --- | --- | --- | --- |
| Margen | 216,2 | 0,1 | **21,6 (92 %)** |
| Política | 1,85 | 1,0 | 1,85 (8 %) |
| Valor | **0,0085** | 1,0 | **0,0085 (0,04 %)** |

Tres hallazgos:

1. **La cabeza de valor —la única que el árbol usa para decidir— recibe el
   0,04 % del gradiente.** No es un fallo de código, es de escala: el objetivo
   de valor es el margen normalizado entre las 162 piedras, así que vive en un
   rango minúsculo y su MSE sale ≈ 0,0085; el margen se entrena en piedras
   crudas y su MSE sale ≈ 216. La proporción es de 25.000 a 1 **a favor de la
   cabeza que el árbol no consume** (ADR 0016 D6: el margen es señal auxiliar
   de entrenamiento, la búsqueda no la lee).
2. **No hay sobreentrenamiento; hay estancamiento.** La pérdida de validación
   se aplana en la época 3 (23,6) y no baja en nueve épocas más (23,5), con la
   de entrenamiento bajando despacio (27,6 → 22,3). No sobra entrenamiento:
   falta señal que aprender.
3. **La política está apenas por encima del azar**: 1,85 de entropía cruzada
   frente a 2,197 de una política uniforme sobre 9 jugadas, y 22 % de acierto
   top-1. Esperable en esta ronda: sus objetivos salieron de búsquedas guiadas
   por *rollouts*, donde los *priors* son uniformes por construcción y el
   objetivo de política solo lleva la señal de `completedQ`.

**Perfil por fase de partida** (la vigilancia que el plan exige desde la
primera ronda, y que la Fase 4 aplazó):

| Tramo | n | Entropía cruzada política | Top-1 | Error valor (piedras) |
| --- | --- | --- | --- | --- |
| Apertura (`ply < 10`) | 18.190 | 2,057 | 0,194 | 22,8 |
| Medio juego (`10 ≤ ply < 30`) | 36.062 | 2,037 | 0,184 | 14,7 |
| Final (`ply ≥ 30`) | 96.230 | 1,743 | 0,249 | 6,4 |

Es el sesgo hacia finales que la literatura de Oware (Neumann y Gros)
anticipaba y que el brief avisaba de vigilar: la red acierta bastante mejor
donde quedan pocas piedras, y en la apertura la política es *peor que uniforme
en acierto útil*. Anotado, no resuelto todavía: primero hay que arreglar el
reparto de gradiente, que es una causa más básica.

**Decisión.** Seguir con el bucle (una red, por mala que sea, genera mejores
datos que los *rollouts*) y, en paralelo, atacar el desequilibrio de pérdidas
con un experimento factorial.

---

## Ronda 2 — `az-v2`: primera iteración guiada por red

**Hipótesis.** El bucle de AlphaZero sube: datos generados por `az-v1` deberían
producir una red mejor que `az-v1`.

**Configuración.** `selfplay-az-v2.tkds`: kazakh, 18.000 partidas guiadas por
`az-v1.onnx`, 32 simulaciones, semilla 20260918, 1.647.018 posiciones.
Entrenamiento idéntico al de la ronda 1.

**Observación.** `az-v2` gana a `az-v1` **+126,9 Elo** [+22,0, +261,4] (27-13 en
40 partidas, `movetime=100`). El bucle funciona. La `val_loss` baja de 23,5 a
15,7, comparable esta vez porque la función de pérdida no cambió.

Coste medido del autojuego guiado por red: 34,3 µs por evaluación de hoja (la
red real, frente a 4,6 µs del *rollout*), 87,7 % del tiempo dentro de la red.

**Decisión.** El bucle se mantiene, pero antes de gastar generaciones con una
configuración que sabemos desequilibrada, resolver primero el reparto de
gradiente (ronda 3).

---

## Ronda 3 — Experimento factorial sobre el reparto de gradiente

**Hipótesis.** Del diagnóstico de la ronda 1 salen dos palancas independientes:

- `--w-margin 0.1 → 0.01`: que la cabeza auxiliar deje de acaparar el 92 % del
  gradiente.
- `--w-result 0.0 → 1.0`: objetivo de valor = resultado real `{-1, 0, 1}` en
  vez del margen normalizado. Tiene ~100 veces más varianza, así que la cabeza
  de valor pasaría de recibir el 0,04 % del gradiente a recibir algo real.

Se prueban por separado y juntas, sobre el **mismo** dataset
(`selfplay-az-v2.tkds`) para que la única variable sea la función de pérdida.

**Configuración.** Tres redes desde el mismo dataset y la misma semilla:
`az-v2r` (`--w-result 1.0`), `az-v2m` (`--w-margin 0.01`), `az-v2rm` (ambas).
Cada una se enfrenta a `az-v2` en la arena, 24 pares, `movetime=100`.

**Observación.** Las tres celdas, 24 pares cada una a `movetime=100` contra
`az-v2`:

| Variante | Cambio | Elo vs `az-v2` | Marcador |
| --- | --- | --- | --- |
| `az-v2r` | `--w-result 1.0` | +120,4 [+24,6, +238,6] | +30 =4 −14 |
| `az-v2m` | `--w-margin 0.01` | +81,0 [+4,6, +166,3] | +29 =1 −18 |
| **`az-v2rm`** | **ambos** | **+221,1 [+124,6, +364,1]** | **+34 =7 −7** |

Las dos palancas funcionan por separado y **sus efectos son casi aditivos**
(120 + 81 ≈ 221), lo que confirma que eran dos cuellos de botella
independientes y no dos formas de describir el mismo: uno era que la cabeza
auxiliar acaparaba el gradiente, el otro que el objetivo de valor no tenía
varianza suficiente para producirlo.

> **Recordatorio de método**: las `val_loss` de estas tres redes (16,16 / 3,04 /
> 3,54) **no son comparables** ni entre sí ni con la de `az-v2` (15,67). Bajar
> `--w-margin` baja el número por definición: es la misma red con la pérdida
> medida en otra escala. Quien decide es la arena, y de hecho la red con la
> `val_loss` más baja (`az-v2m`, 3,04) **no** es la mejor de las tres.

**Decisión.** `--w-result 1.0 --w-margin 0.01` pasa a ser la configuración de
esta campaña.

**Consecuencia que hay que dejar escrita.** Con `--w-result 1.0` el objetivo de
la cabeza de valor deja de ser el margen final normalizado y pasa a ser el
resultado de la partida. ADR 0016 D2 define la semántica de `LeafEval::value`
como "margen normalizado", así que esto es una desviación del ADR y necesita su
addendum. El contrato de tipos no cambia (sigue siendo un escalar en `[-1, 1]`
desde el punto de vista de quien mueve, que es lo único que el árbol necesita),
pero sí cambia lo que el número *significa*: la conversión a `Score` de
`AzAgent` (`root_value × total_stones × Score::PER_STONE`) ya no puede leerse
como "piedras de ventaja". Comprobado que eso es solo cosmético: la arena no
usa `AgentReport::score` para nada decisivo — ni adjudica, ni ordena, ni lo mete
en la estadística (todos los `score` de `tk-arena` son su propio marcador
pentanómico). Afecta solo a lo que se ve en los registros y en `info score` de
TKP.

---

## Ronda 4 — Tamaño de la red: 128×128 contra 256×256

**Hipótesis.** El criterio de la fase se mide **a igualdad de tiempo real**, así
que el tamaño de la red no es una variable neutra: una red más pequeña evalúa
más rápido y, con el mismo reloj, permite más simulaciones. La pregunta no es
"¿cuál predice mejor?" sino "¿cuál juega mejor por milisegundo?". Además, el
tamaño afecta al coste de todo lo que viene después: la red guía el autojuego
de la generación siguiente, así que una red más barata significa más datos por
hora.

**Configuración.** Mismo dataset (`selfplay-az-v2.tkds`), misma configuración de
pérdidas ganadora (`--w-result 1.0 --w-margin 0.01`), misma semilla; la única
variable es `--hidden 128 128` contra `--hidden 256 256` (129.547 parámetros).

**Observación.** 24 pares a `movetime=100`: **+51,0 Elo [−23,0, +130,1]** a favor
de la red pequeña, +27 =1 −20. El intervalo cruza cero: **no concluyente**. Con
24 pares no se puede distinguir un efecto de esta magnitud del ruido. Repetido
con 60 pares (ver más abajo) antes de decidir nada.

**Decisión.** No decidir todavía con 24 pares — ese es precisamente el error que
la regla de método 1 quiere evitar, en su variante estadística: tomar una
decisión con un intervalo que incluye "no hay efecto".

---

## Ronda 5 — Simulaciones de autojuego: 32 contra 64

**Hipótesis.** El objetivo de política que se guarda en el dataset sale de la
búsqueda Gumbel de esa posición (ADR 0016 D7). Con 32 simulaciones repartidas
entre hasta 9 candidatas, ese objetivo es ruidoso: cada jugada recibe apenas
unas pocas simulaciones y la `completedQ` que la ordena es una media sobre muy
poca evidencia. Más simulaciones deberían producir objetivos más limpios, a
cambio de generar menos posiciones por hora.

**Configuración.** Mismo generador (`az-v2.onnx`), misma configuración de
pérdidas, mismo entrenamiento. `selfplay-az-v3-sims64.tkds`: 12.000 partidas a
64 simulaciones (1,35 M posiciones) frente a `selfplay-az-v2.tkds`: 18.000
partidas a 32 simulaciones (1,65 M posiciones).

**Observación.** **+373,6 Elo [+257,0, +651,6]**, 43-5 en 48 partidas. Es, con
diferencia, la palanca más grande encontrada en toda la campaña.

Lo que lo hace concluyente y no una casualidad de tamaño de muestra: la red de
64 simulaciones ganó **con menos posiciones de entrenamiento** (1,35 M frente a
1,65 M). Si el efecto fuera "más datos, mejor red", el resultado habría ido en
la dirección contraria. Lo que mejora no es la cantidad de datos sino la
**calidad de las etiquetas**: un objetivo de política construido con 64
simulaciones ordena las jugadas con el doble de evidencia por candidata.

**Decisión.** Subir simulaciones y volver a medir (64 → 128). Si el efecto
sigue siendo grande, el presupuesto de la campaña se gasta mejor en
simulaciones por posición que en número de partidas.
