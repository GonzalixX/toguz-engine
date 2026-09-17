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
7. **Un partido de 24 pares no distingue nada por debajo de ~100 Elo.** Añadida
   el 2026-09-17, y no por teoría: la ronda 8 midió por accidente dos agentes
   *byte a byte idénticos* y la arena devolvió **+29,0 Elo [−60,6, +122,8]**.
   Con la verdad conocida en cero, ese es el suelo de ruido. Consecuencias: para
   *descartar* un cambio, 24 pares valen; para *adoptarlo*, hacen falta 60 pares
   como mínimo, y un resultado por debajo de ±30 Elo con 24 pares no es un
   resultado, es ruido con signo.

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

---

## Ronda 6 — Simulaciones de autojuego: 64 contra 128 (la palanca grande satura)

**Hipótesis.** La ronda 5 encontró +373,6 Elo al pasar de 32 a 64 simulaciones
de autojuego, y con ganancias de ese tamaño la pregunta obvia es dónde satura.
Si 64 → 128 vuelve a dar un salto grande, el presupuesto de la campaña se gasta
mejor en simulaciones por posición que en número de partidas.

**Configuración.** Mismo generador (`az-v2.onnx`), misma semilla, mismas
pérdidas y mismo entrenamiento (12 épocas) que la ronda 5; la única variable es
`--simulations`. `selfplay-az-v3-sims128.tkds`: 12.000 partidas a 128
simulaciones, 1.193.589 posiciones (checksum 3415137982), frente a
`selfplay-az-v3-sims64.tkds`: 12.000 partidas a 64 simulaciones, 1.150.739
posiciones (checksum 1041673253).

**Observación.** Dos partidos, semillas distintas, contra `az-v3rm-sims64`:

| Corrida | Pares | Marcador | Elo |
| --- | --- | --- | --- |
| semilla 31 | 24 | +25 =0 −23 | +14,5 [−80,9, +112,1] |
| semilla 32 | 36 | +33 =4 −35 | −9,7 [−85,8, +65,5] |
| **acumulado** | **60** | **+58 =4 −58** | **≈ 0** |

El pentanómico acumulado sale casi perfectamente simétrico ([13, 1, 32, 1, 13]),
que es la forma más clara de decir "no hay efecto": no es que el intervalo
incluya el cero por falta de muestra, es que el marcador está exactamente
equilibrado con 120 partidas.

Merece la pena señalar lo que **sí** cambia entre las dos: con 128 simulaciones
el autojuego produce partidas más cortas (99 posiciones por partida frente a
112), señal de que las partidas se deciden antes — el agente generador juega
mejor. Lo que no mejora es la red que sale de esos datos.

**Decisión.** Fijar 64 simulaciones para toda la campaña. La palanca de la
ronda 5 era real pero satura entre 64 y 128, y 128 cuesta el doble de reloj por
posición generada. No se prueban 256 ni 512: la lista de ideas los tenía
apuntados "si 128 sigue subiendo", y no sube.

**Explicación que encaja con los datos, anotada como hipótesis y no como
hecho.** ADR 0016, addendum "Paso 4", avisa de que el `policy_target` satura a
one-hot exacto en `f32` cuanto mayor es el presupuesto (`c_visit = 50`). Si con
64 simulaciones el objetivo de política ya está cerca de saturar, doblar a 128
mejora el *orden* de las jugadas pero no añade información a la cabeza de
política, que es justo lo que se observa. Eso convierte `c_visit`/`c_scale` —que
D7 dejó explícitamente como valores de partida a ajustar— en la vía natural si
alguna vez hace falta volver a esta palanca.

---

## Ronda 7 — Tamaño de la red, desempate a 60 pares (dos veces)

**Hipótesis.** La ronda 4 dejó 128×128 contra 256×256 sin resolver (+51,0 Elo
[−23,0, +130,1] con 24 pares). El desempate era a 60 pares.

**Configuración.** `az-v2rm-h128` contra `az-v2rm`, 60 pares, semilla 41,
`movetime=100`. Se corrió **dos veces**, por el accidente que cuenta la nota de
método de más abajo: dos procesos distintos lanzaron el mismo partido a la vez.
Con control por reloj las partidas no son deterministas, así que las dos
corridas son dos muestras distintas de la misma pregunta, no una repetición
byte a byte.

**Observación.**

| Corrida | Marcador | Elo |
| --- | --- | --- |
| A | +62 =3 −55 | +20,3 [−40,6, +82,4] |
| B | +62 =4 −54 | +23,2 [−31,0, +78,6] |

Dos estimaciones casi idénticas, las dos con el intervalo cruzando el cero. Con
los 120 pares juntos el intervalo seguiría incluyendo el cero.

**Decisión.** Se queda 256×256, que es la configuración vigente. La regla de
método es no adoptar un cambio cuyo intervalo incluya el cero, y aquí no hay
nada que adoptar: el efecto, si existe, es pequeño. Importa además que el
partido se juega **a igualdad de reloj**, así que la ventaja de velocidad de la
red pequeña ya está contada dentro de ese resultado — no es un efecto que quede
fuera de la medición y haya que sumar aparte.

**Qué dejaría de valer esta decisión.** Si el autojuego pasara a ser el cuello
de botella de la campaña (hoy una generación completa son ~9 minutos), la red
pequeña volvería a la mesa por su coste de generación, no por su fuerza. No es
el caso ahora.

---

## Ronda 8 — Épocas: una no-palanca, y el control nulo que salió de ella

**Hipótesis.** Las curvas de validación de las rondas 5 y 6 seguían bajando en
la época 12, que era el `--epochs` heredado de la configuración vieja. Si el
entrenamiento se cortaba antes de tiempo, subir las épocas sería una mejora
gratis (3,5 s por época).

**Configuración.** Mismo dataset (`selfplay-az-v3-sims64.tkds`), misma semilla,
mismas pérdidas, `--epochs 30` en vez de 12.

**Observación.** El entrenamiento paró solo en la época 17 por la parada
temprana (`--patience 5`) y **la mejor época fue la 12**, con la misma
`val_loss` (3,8516) que la corrida de 12 épocas. Las épocas 13-17 empeoran la
validación mientras la de entrenamiento sigue bajando: de la 12 en adelante lo
que hay es sobreajuste, no margen sin explotar. El `.onnx` resultante es
**byte a byte idéntico** al de 12 épocas (mismo MD5, `95f13329…`).

**Decisión.** Las épocas no son una palanca: la parada temprana ya estaba
haciendo su trabajo y 12 era casualmente el óptimo. Se deja como está. La idea
queda tachada de la lista.

**El regalo de esta ronda: un control nulo.** El partido de arena entre las dos
redes estaba ya lanzado cuando se descubrió que eran el mismo fichero, así que
en vez de tirarlo se leyó como lo que es — **dos agentes idénticos jugando 24
pares**, donde la verdad conocida es exactamente 0 Elo:

> `az-v3rm-sims64-e30` vs `az-v3rm-sims64` (ficheros idénticos): +24 =4 −20,
> **+29,0 Elo [−60,6, +122,8]**.

Es la medición más útil de la sesión y no estaba planeada. Dice, con la verdad
conocida delante, que **un partido de 24 pares a `movetime=100` produce
rutinariamente ±30 Elo de puro ruido**, con un intervalo del 95 % de casi ±90.
Eso recalifica hacia atrás dos rondas: el +51,0 de la ronda 4 y el +14,5 de la
ronda 6 son indistinguibles de este cero. Pasa a ser la regla de método 7.

---

## Ronda 9 — Calibración: ¿a qué distancia está `az` de `ab-nnue`?

**Hipótesis.** Antes de gastar horas de campaña conviene saber cuánto falta.
Hasta ahora todas las mediciones eran relativas (`az` contra `az`), y una cadena
de "+X Elo por vuelta" no dice dónde está el agente respecto al rival que fija
el criterio de la fase. Además, el plan supone que `az` amortiza su coste de
inferencia cuanto más tiempo hay, así que el hueco debería estrecharse al subir
el control.

**Configuración.** `az:net=az-v3rm-sims64.onnx` contra
`ab-nnue:nnue=nnue-v3.safetensors`, kazakh, a dos controles de reloj, con la
máquina dedicada.

**Observación.**

| Control | Pares | Marcador | Elo de `az` |
| --- | --- | --- | --- |
| `movetime=100` | 24 | +13 =2 −33 | **−154,1** [−303,7, −45,4] |
| `movetime=1000` | 12 | +4 =5 −15 | **−172,0** [−357,6, −49,9] |

Dos lecturas, las dos importantes:

1. **El hueco se ha reducido muchísimo.** La ronda 1 perdía 19-1 (−510,7 Elo) al
   mismo control. Quedan ~154 Elo, del orden de **una sola vuelta** del bucle
   generacional (+126,9 Elo medidos en la ronda 2). Por primera vez el criterio
   de la fase está a tiro y no es una apuesta.
2. **La hipótesis del tiempo no se confirma.** A 1000 ms el hueco no se
   estrecha; si acaso es igual o algo peor, con los dos intervalos solapando de
   sobra. La idea de que "la red cara amortiza con más reloj" da por supuesto
   que el rival no escala igual de bien, y `ab-nnue` es alfa-beta con
   profundización iterativa, que escala **muy** bien con el tiempo. Esto no
   cierra la pregunta —hay que medir la curva entera al final, que es lo que
   exige el plan— pero avisa de que no hay que contar con que los controles
   largos regalen la fase.

**Decisión.** Gastar el presupuesto de la sesión en la palanca que sigue viva
—el bucle generacional— en vez de en más barridos de hiperparámetros, y medir
cada generación **contra `ab-nnue` directamente** (ronda 10).

---

## Nota de método — dos procesos midiendo a la vez

Al abrir esta sesión, un proceso en segundo plano de la sesión anterior **seguía
vivo** y estaba ejecutando justamente las dos mediciones que el diario daba por
"lanzadas pero sin recoger". Como no había forma de saberlo leyendo el diario,
se relanzaron en paralelo sin querer: durante unos minutos hubo dos autojuegos,
un entrenamiento y dos partidos cronometrados compartiendo 16 hilos.

Consecuencias reales, para que nadie lea esos números sin la advertencia:

- Las dos corridas de la ronda 7 y la primera de la ronda 6 se jugaron con la
  máquina cargada. Al ser partidos de `az` contra `az` al mismo `movetime`, la
  contención penaliza a los dos bandos por igual y no sesga la comparación en
  una dirección concreta, pero añade ruido. Las cifras que deciden algo (ronda 6
  acumulada, ronda 8, ronda 9) se tomaron ya con la máquina dedicada.
- Los dos procesos escribían en las **mismas rutas** de dataset y de red. No
  hubo corrupción por pura suerte: la cadena nueva abortó antes de llegar al
  autojuego, por un error de ruta en `--out` (`tk-arena-cli` ya antepone
  `--results-dir`, así que `--out` va con nombre pelado, no con ruta). Ese mismo
  error estaba en `experiments/az-campaign.sh`, donde se ha corregido.

**Qué hacer distinto**: antes de relanzar una medición "en vuelo", comprobar que
no quedan procesos vivos de la sesión anterior, y anotar en el diario la tarea,
no solo el comando. Y nunca dos escritores sobre la misma ruta de dataset.

## Ronda 10 — Campaña generacional contra un ancla fija (generaciones 4 a 11)

**Hipótesis.** Con el hueco medido en ~154 Elo (ronda 9) y el bucle generacional
valorado en +126,9 Elo por vuelta (ronda 2), una campaña de ocho generaciones
debería cruzar el cero contra `ab-nnue` y seguir subiendo hasta aplanarse.

**Cambio de método, adoptado antes de empezar.** Hasta aquí cada generación se
medía contra la anterior. Eso responde a "¿ha subido?" pero no a "¿cuánto
falta?", y una cadena de comparaciones relativas no se puede sumar: cada eslabón
trae su propio error, del tamaño del suelo de ruido de la regla 7. Se cambia
`experiments/az-campaign.sh` para que cada generación juegue contra un **ancla
fija**, `ab-nnue:nnue=nnue-v3.safetensors`, que es exactamente el rival del
criterio de la fase. La columna del CSV se lee entonces directa: cuando cruza el
cero, el criterio está cumplido. Cuesta lo mismo.

**Configuración.** Ocho generaciones, semilla inicial `az-v3rm-sims64.onnx`.
Cada una: 18.000 partidas de autojuego guiadas por la red anterior a 64
simulaciones (~2,2 M posiciones), entrenamiento de 16 épocas con parada temprana
y `--w-result 1.0 --w-margin 0.01`, tronco 256×256, y 32 pares contra el ancla a
`movetime=100`. Registro completo en `experiments/az-campaign-kazakh.csv` y un
JSON de arena por generación en `experiments/results/az-genN-vs-abnnue.json`.
Coste medido: 642-715 s por generación, 1 h 32 min las ocho.

**Observación.**

| Gen | Posiciones | `val_loss` | Marcador vs `ab-nnue` | Elo vs `ab-nnue` | IC 95 % |
| --- | --- | --- | --- | --- | --- |
| (partida) | — | — | +13 =2 −33 | −154,1 | [−303,7, −45,4] |
| 4 | 2.181.802 | 2,868 | +31 =4 −29 | +10,9 | [−75,3, +98,4] |
| 5 | 2.230.463 | 3,098 | +36 =7 −21 | +83,0 | [+1,8, +174,3] |
| 6 | 2.487.847 | 2,600 | +40 =2 −22 | +100,4 | [+5,0, +213,9] |
| **7** | 2.296.610 | 2,658 | **+42 =2 −20** | **+124,5** | **[+35,2, +233,6]** |
| 8 | 2.160.709 | 2,767 | +35 =5 −24 | +60,3 | [−11,8, +138,1] |
| 9 | 2.297.235 | 3,049 | +32 =6 −26 | +32,7 | [−56,2, +126,1] |
| 10 | 2.270.549 | 2,996 | +32 =3 −29 | +16,3 | [−66,0, +100,5] |
| 11 | 2.207.324 | 2,713 | +36 =5 −23 | +71,6 | [+7,0, +141,5] |

Cuatro de las ocho generaciones (5, 6, 7 y 11) tienen el intervalo entero por
encima de cero: ganan al ancla con significación propia, cada una por separado.

Dos cosas, y la segunda importa más que la primera:

1. **El bucle cruza el cero en la primera vuelta y se queda arriba.** De −154,1
   a +10,9 en una sola generación (~165 Elo), y las ocho generaciones acaban por
   encima del ancla. Ninguna pierde.
2. **A partir de la generación 7 no sube: oscila.** +124,5 → +60,3 → +32,7 →
   +16,3 → +71,6. Parte de eso es ruido (32 pares son ±75 Elo por la regla 7),
   pero el recorrido de 108 Elo entre la 7 y la 10 es más de lo que el ruido
   explica cómodamente, y el orden no es aleatorio: baja tres veces seguidas y
   luego rebota.

**Lectura de la oscilación.** Cada generación se entrena **desde cero y solo con
su propio dataset**, y ese dataset lo genera la red anterior. Es el bucle
cerrado clásico: si una generación sale algo peor, genera datos algo peores, y
la siguiente hereda el bache. AlphaZero no entrena así — entrena sobre una
ventana de las últimas generaciones, precisamente para amortiguar esto. La
ventana de repetición estaba en la lista de ideas no probadas del diario como
segunda por interés; esta ronda la asciende a la primera, con un síntoma
concreto que explicar y no solo por analogía con la literatura.

**Decisión.**

- Parar la campaña en la generación 11: la señal de mejora se agotó en la 7 y
  seguir añadiendo vueltas del mismo bucle solo compra más oscilación.
- No elegir "la mejor" leyendo el máximo de la columna. Con ±75 de ruido,
  quedarse con la generación 7 porque marcó +124,5 es exactamente el sesgo de
  selección que la regla 7 avisa: el máximo de ocho estimaciones ruidosas está
  inflado por construcción. Las candidatas van a una eliminatoria aparte, con
  más pares y datos independientes (ronda 12).
- Probar la ventana de repetición como ronda propia (ronda 11), que es la única
  hipótesis con la que este patrón tiene arreglo.

---

## Estado de la campaña y siguientes pasos

Resumen para quien retome esto. **Todo lo de abajo está medido, no supuesto.**

### Lo aprendido, por tamaño de efecto

| Palanca | Efecto | Estado |
| --- | --- | --- |
| Simulaciones de autojuego, 32 → 64 | **+373,6 Elo** [+257,0, +651,6] | Confirmado |
| Reequilibrio de pérdidas (`--w-result 1.0 --w-margin 0.01`) | **+221,1 Elo** [+124,6, +364,1] | Adoptado |
| Iteración generacional (una vuelta del bucle) | +126,9 Elo [+22,0, +261,4] | Confirmado |
| Red 128×128 frente a 256×256 | +51,0 [−23,0, +130,1] | **Sin resolver** |

### Configuración vigente

- Dataset: kazakh, autojuego guiado por la mejor red, **64 simulaciones o más**.
- Entrenamiento: `--epochs 12` (la validación se aplana pronto; con la pérdida
  reequilibrada conviene revisarlo), tronco 256×256, `--w-policy 1.0
  --w-value 1.0 --w-margin 0.01 --w-result 1.0`.
- Mejor red al cerrar la sesión: `experiments/nets/kazakh/az-v3rm-sims64.onnx`.

### Mediciones lanzadas pero sin recoger

Dos partidos quedaron en curso al cerrar la sesión. Si no aparecen sus
resultados más arriba, hay que repetirlos:

```sh
# 128 simulaciones contra 64 (¿sigue subiendo la palanca grande?)
./target/release/tk-selfplay --net experiments/nets/kazakh/az-v2.onnx \
  --ruleset kazakh --games 12000 --threads 12 --seed 20260921 --simulations 128 \
  --out experiments/datasets/kazakh/selfplay-az-v3-sims128.tkds
cd python/az && uv run python train_az.py \
  --dataset ../../experiments/datasets/kazakh/selfplay-az-v3-sims128.tkds \
  --out ../../experiments/nets/kazakh/az-v3rm-sims128 --epochs 12 \
  --w-result 1.0 --w-margin 0.01
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-v3rm-sims128.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-v3rm-sims64.onnx" \
  --pairs 24 --seed 31 --tc movetime=100 --threads 10 --out /tmp/exp-sims128

# Tamaño de red, desempate con 60 pares
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-v2rm-h128.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-v2rm.onnx" \
  --pairs 60 --seed 41 --tc movetime=100 --threads 10 --out /tmp/exp-h128-big
```

**Los partidos a `movetime` no pueden correr a la vez que el autojuego ni que un
entrenamiento**: el control es de tiempo real, así que medir con la máquina
ocupada por otra cosa falsea el resultado. Encadenarlos en serie, siempre.

### Lo que falta para cerrar la fase

1. **Resolver las dos mediciones de arriba** y fijar simulaciones y tamaño de
   red.
2. **Campaña generacional** con la configuración ganadora
   (`experiments/az-campaign.sh`), hasta que el Elo entre generaciones deje de
   subir de forma significativa. Vigilar en cada generación, con el
   `<red>.train.json`, que la política siga mejorando (entropía cruzada por
   debajo de 2,197, que es la política uniforme, y acierto top-1 al alza) y que
   el perfil por fase de partida no se degrade más hacia los finales.
3. **Curva de Elo contra `ab-nnue` a varios controles de tiempo** (50, 100, 250,
   500, 1000, 2000 ms), no a uno solo: la red es cara y amortiza su coste cuanto
   más tiempo hay, así que medir solo en tiempos cortos es medir en el terreno
   del rival. Reportar la curva entera y decir a partir de qué control se cumple
   el criterio, sin quedarse con el punto favorable.
4. **Medición a igualdad de nodos**, como diagnóstico y no como criterio:
   separa "la red es mala" (pierde también a igual número de nodos) de "la red
   es cara" (compite a igual nodos, pierde a igual tiempo). Los arreglos son
   opuestos: entrenar mejor, o red más pequeña e inferencia por lotes.
5. **SPRT formal** de la mejor red contra `ab-nnue`, registrado en
   `experiments/ELO.md`, que es el criterio de aceptación del brief §5 Fase 5.
6. **Addendum a ADR 0016** con las decisiones de esta campaña, en particular la
   desviación de D2 (el objetivo de la cabeza de valor pasa de margen
   normalizado a resultado de la partida) y el aplazamiento de la inferencia por
   lotes.

### Ideas no probadas, por orden de interés

- **Más simulaciones todavía** (256, 512), si 128 sigue subiendo. Es la palanca
  grande y no sabemos dónde satura.
- **Ventana de repetición** (*replay buffer*): hoy cada generación se entrena
  solo con su propio dataset. Entrenar con las últimas dos o tres generaciones
  juntas es lo que hace AlphaZero y estabiliza el bucle. Requiere que
  `train_az.py` acepte varios `--dataset`.
- **Épocas y parada temprana**: con la pérdida reequilibrada no se ha vuelto a
  mirar dónde se aplana la validación; 12 épocas era el número de la
  configuración vieja.
- **`c_visit`/`c_scale` de Gumbel** (ADR 0016 addendum "Paso 4" los deja
  explícitamente como valores de partida a ajustar por SPRT) y `c_puct`.
- **Simulaciones del agente en juego** (`simulations=`, hoy 32 por defecto)
  frente al presupuesto de reloj: con presupuesto de tiempo el agente usa rondas
  dobladas, así que este parámetro solo fija la primera ronda.
- **El sesgo hacia finales**: la política es peor en apertura que en final en
  todas las rondas medidas. Un libro de aperturas es Fase 6, pero ponderar las
  posiciones de apertura en la pérdida es barato de probar.
