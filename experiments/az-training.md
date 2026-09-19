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

## Índice

- [La campaña de un vistazo](#la-campaña-de-un-vistazo)
- [Reglas de método que sigue esta campaña](#reglas-de-método-que-sigue-esta-campaña)
- [Cómo se generan los datos](#cómo-se-generan-los-datos)
- [Coste real de cada pieza (máquina de referencia: 16 hilos, RTX 4060 Laptop)](#coste-real-de-cada-pieza-máquina-de-referencia-16-hilos-rtx-4060-laptop)
- [Ronda 1 — `az-v1`: arranque en frío por *rollout*](#ronda-1--az-v1-arranque-en-frío-por-rollout)
- [Ronda 2 — `az-v2`: primera iteración guiada por red](#ronda-2--az-v2-primera-iteración-guiada-por-red)
- [Ronda 3 — Experimento factorial sobre el reparto de gradiente](#ronda-3--experimento-factorial-sobre-el-reparto-de-gradiente)
- [Ronda 4 — Tamaño de la red: 128×128 contra 256×256](#ronda-4--tamaño-de-la-red-128128-contra-256256)
- [Ronda 5 — Simulaciones de autojuego: 32 contra 64](#ronda-5--simulaciones-de-autojuego-32-contra-64)
- [Ronda 6 — Simulaciones de autojuego: 64 contra 128 (la palanca grande satura)](#ronda-6--simulaciones-de-autojuego-64-contra-128-la-palanca-grande-satura)
- [Ronda 7 — Tamaño de la red, desempate a 60 pares (dos veces)](#ronda-7--tamaño-de-la-red-desempate-a-60-pares-dos-veces)
- [Ronda 8 — Épocas: una no-palanca, y el control nulo que salió de ella](#ronda-8--épocas-una-no-palanca-y-el-control-nulo-que-salió-de-ella)
- [Ronda 9 — Calibración: ¿a qué distancia está `az` de `ab-nnue`?](#ronda-9--calibración-a-qué-distancia-está-az-de-ab-nnue)
- [Nota de método — dos procesos midiendo a la vez](#nota-de-método--dos-procesos-midiendo-a-la-vez)
- [Ronda 10 — Campaña generacional contra un ancla fija (generaciones 4 a 11)](#ronda-10--campaña-generacional-contra-un-ancla-fija-generaciones-4-a-11)
- [Ronda 11 — Ventana de repetición (*replay buffer*)](#ronda-11--ventana-de-repetición-replay-buffer)
- [Ronda 12 — Eliminatoria: elegir la campeona sin caer en el sesgo de selección](#ronda-12--eliminatoria-elegir-la-campeona-sin-caer-en-el-sesgo-de-selección)
- [Ronda 13 — Segunda campaña, con ventana de repetición, desde la misma red de partida](#ronda-13--segunda-campaña-con-ventana-de-repetición-desde-la-misma-red-de-partida)
- [Ronda 14 — Final: `az-gen7` contra `az-gen13`](#ronda-14--final-az-gen7-contra-az-gen13)
- [Ronda 15 — La curva completa a igualdad de tiempo real, y el diagnóstico a igualdad de nodos](#ronda-15--la-curva-completa-a-igualdad-de-tiempo-real-y-el-diagnóstico-a-igualdad-de-nodos)
- [Hallazgo — `--seed` de `tk-selfplay` no genera datos independientes, solo los baraja](#hallazgo----seed-de-tk-selfplay-no-genera-datos-independientes-solo-los-baraja)
- [Ronda 16 — El instrumento antes que las candidatas](#ronda-16--el-instrumento-antes-que-las-candidatas)
- [Estado de la campaña y siguientes pasos](#estado-de-la-campaña-y-siguientes-pasos)

## La campaña de un vistazo

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../docs/img/az-campana-elo-dark.svg">
  <img alt="Elo de cada generación de la campaña de autojuego contra el ancla fija ab-nnue, con intervalo de confianza del 95 %. La red de partida está en -154,1; el bucle cruza el cero en la primera vuelta y se queda arriba. az-gen7, la campeona, sube de +124,5 a +164,8 al repetir la medición con datos nuevos, mientras que az-gen13 cae de +190,8 a +46,6." src="../docs/img/az-campana-elo-light.svg">
</picture>

La serie azul es la columna `elo_vs_ancla` de
[`az-campaign-kazakh.csv`](az-campaign-kazakh.csv) (32 pares por generación); la
naranja son las dos repeticiones con 60 pares y datos nuevos de las rondas 12 y
14, y el punto de partida sale de la ronda 9. Se regenera con
`cd python/plots && uv run python az_campaign.py` (ver
[`docs/img/README.md`](../docs/img/README.md)).

Las tres cosas que esta figura enseña y que el resto del cuaderno desarrolla:
el bucle generacional **cruza el cero en la primera vuelta y se queda arriba**;
los intervalos de confianza de 32 pares son **anchísimos**, tanto que casi
ningún par de generaciones consecutivas es distinguible entre sí; y la marca
más alta de toda la campaña (`az-gen13`, +190,8) **se desinfló al repetirla**
mientras que la de `az-gen7` se reforzó, que es exactamente por qué la campeona
es `az-gen7` y no la mejor cifra suelta.

Nota sobre las filas de las generaciones 8 y 12 de `az-campaign-kazakh.csv`:
comparten marcador (75/128 contra `ab-nnue`, con pentanomiales distintos,
`experiments/results/az-gen8-vs-abnnue.json` y `az-gen12-vs-abnnue.json`) y
recuento de posiciones de su propio dataset generacional (2.160.709, verificado
por aritmética contra `az-gen11.train.json` y `az-gen12.train.json`, que para
la generación 12 registran el total de la ventana de repetición de dos
generaciones, no el dataset propio por separado). Las dos coincidencias están
comprobadas, no son un error de copiado.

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
8. **El SPRT decide, un partido de N fijo estima.** Añadida el 2026-09-18
   (Fase 7, ADR 0019 D3): el Elo de una corrida que para porque el SPRT llegó
   a su frontera está sesgado por parada opcional, y el intervalo de
   confianza calculado como si fuera N fijo no tiene la cobertura del 95 %
   que aparenta. Toda cifra que entra en `experiments/ELO.md` desde la Fase 7
   sale de una corrida de N fijo sin `--sprt`; el SPRT se usa para decidir
   (aceptar/rechazar una candidata), nunca para producir el número que se
   publica.
9. **Semillas separadas por potencias de dos altas.** Añadida el 2026-09-18
   (Fase 7, ADR 0019 D4), por el mismo motivo que el §Hallazgo de más abajo
   ya documentó para `tk-selfplay`: `pair_seed = mix(cfg.seed ^ index)` hace
   que dos semillas base que difieran en menos que el número de pares
   recorran el mismo conjunto de pares, solo permutado. Medido en corridas
   reales del proyecto: las semillas 8 y 9 de esta campaña comparten
   **32/32** semillas de par, y las 301 y 302 de la eliminatoria de la ronda
   12, **60/60**. Desde la Fase 7, las semillas de un barrido se separan por
   `2^20 * K` (`K = 1, 2, 3, …`), muy por encima de cualquier número de pares
   usado en el proyecto hasta ahora.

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

Los datasets están en `.gitignore` (pesan GB, son regenerables con las
semillas de arriba). Desde la Fase 6, las redes de la línea generacional
(`az-gen4.onnx` a `az-gen15.onnx`) sí se versionan, para que un clon pueda
jugar y reproducir la curva de Elo sin entrenar; la red de partida de la
campaña, `az-v3rm-sims64.onnx`, sigue sin versionarse. Lo que siempre se
versionó es este diario, los `.train.json` y los resultados de arena.

## Coste real de cada pieza (máquina de referencia: 16 hilos, RTX 4060 Laptop)

| Paso | Coste |
| --- | --- |
| Autojuego por *rollout*, 18.000 partidas (1,50 M posiciones) | 40 s |
| Autojuego guiado por red, 18.000 partidas a 32 simulaciones (1,65 M posiciones) | 2 min 37 s |
| Entrenamiento, 12 épocas sobre 1,5 M posiciones | ≈50 s¹ |
| Partido de arena, 24 pares a `movetime=100`, 10 hilos | ≈ 2 min |

¹ Cifra aproximada de la Ronda 1: 12 épocas × 3,1 s/época ≈ 37 s de cómputo
puro más carga del dataset y exportación a ONNX. El desglose exacto no está
disponible (`az-v1.train.json` no se versionó, ver "Modelos versionados" en
`CLAUDE.md`), pero el patrón de sobrecoste fijo (7-9 s por entrenamiento,
fuera de las épocas) se repite en los `.train.json` sí versionados
(`az-gen4` a `az-gen7`), lo que hace plausible el total de ≈50 s.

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

## Ronda 11 — Ventana de repetición (*replay buffer*)

**Hipótesis.** La ronda 10 dejó un síntoma concreto: el bucle sube hasta la
generación 7 y a partir de ahí oscila. La explicación candidata es que cada
generación se entrena **desde cero y solo con su propio dataset**, así que un
bache se hereda al dataset siguiente y el bucle se realimenta. AlphaZero entrena
sobre una ventana de las últimas generaciones justamente para amortiguar esto.

**Qué hizo falta.** `train_az.py` solo aceptaba un `--dataset`. La ventana
obliga a leer varios ficheros `.tkds`, y con dos condiciones que no son
cosméticas:

- **La partición de validación se corta por fichero, no sobre el total.** Si se
  concatenara todo y se cortara el final, la validación caería entera dentro del
  último dataset de la ventana y dejaría de medir lo que se está entrenando.
  Cortar el final de cada fichero conserva además la propiedad de la regla de
  método 4 (partición por partidas completas).
- **Cada fichero se lee una sola vez.** La primera versión leía dos veces (una
  para la partición y otra para la validación común), y con una ventana de dos
  generaciones eso son ~9 GB de arrays vivos a la vez en una máquina con 15,3 GB
  y ~7 GB libres: el entrenamiento no arrancaba. Es la diferencia entre que la
  ventana funcione o no, no una micro-optimización.

**Configuración.** Un solo experimento, una sola variable, la más limpia que
permite el material disponible: dos entrenamientos sobre **la misma generación**
(la 11), idénticos en todo salvo la ventana.

| Red | Datos de entrenamiento |
| --- | --- |
| `az-gen11` (control) | `selfplay-az-gen11.tkds` |
| `az-gen11-replay` | `selfplay-az-gen10.tkds` + `selfplay-az-gen11.tkds` |

**Observación.** Contra el ancla `ab-nnue`, 60 pares cada una:

| Red | Marcador | Elo vs `ab-nnue` |
| --- | --- | --- |
| `az-gen11` | +63 =11 −46 | +49,6 [−9,8, +112,0] |
| `az-gen11-replay` | +65 =14 −41 | +70,4 [+16,8, +127,7] |

Las dos medidas contra el ancla sugieren la dirección pero no la resuelven: la
diferencia entre dos intervalos de ±60 no es significativa. La forma potente de
la pregunta es la comparación directa, que es la que decide:

> `az-gen11-replay` vs `az-gen11`, 60 pares, `movetime=100`: +64 =11 −45,
> **+55,5 Elo [+7,9, +105,2]**, pentanómico [5, 2, 33, 9, 11].

Intervalo entero por encima de cero.

**Decisión.** **Adoptada**: la ventana de repetición de dos generaciones pasa a
ser la configuración de la campaña (`WINDOW=2` en `experiments/az-campaign.sh`).
Es la primera palanca nueva que entra desde el reequilibrio de pérdidas de la
ronda 3.

**Lo que esta ronda no dice.** Que la ventana de 2 sea mejor que la de 1 no dice
nada sobre 3, 4 u 8, que es lo que usan las implementaciones de referencia; no
se ha probado, y el límite práctico aquí es la memoria de la máquina, no el
criterio. Tampoco dice que la oscilación de la ronda 10 quede curada: eso solo
se ve corriendo una campaña entera con la ventana puesta, que es la ronda 12.

---

## Ronda 12 — Eliminatoria: elegir la campeona sin caer en el sesgo de selección

**Hipótesis.** La campaña deja ocho generaciones con Elos que van de +16,3 a
+124,5 contra el ancla, medidos con 32 pares cada uno. Quedarse con el máximo de
esa columna sería el error que la regla 7 avisa: el máximo de ocho estimaciones
ruidosas está inflado por construcción, porque la que más se beneficia del ruido
es la que sale elegida. Lo que hace falta es **datos nuevos** sobre las
candidatas.

**Configuración.** Cuatro candidatas, 60 pares cada una contra el ancla
`ab-nnue`, `movetime=100`, semillas nuevas (301-304), máquina dedicada. Las
candidatas son las dos mejores de la campaña (generaciones 7 y 6), la última
(11, por ver si el final del bucle aporta algo) y la red con ventana de
repetición de la ronda 11.

**Observación.**

| Candidata | Campaña (32 pares) | Eliminatoria (60 pares) | Marcador |
| --- | --- | --- | --- |
| **`az-gen7`** | +124,5 | **+164,8 [+106,5, +233,4]** | +81 =11 −28 |
| `az-gen6` | +100,4 | +104,4 [+45,8, +169,4] | +74 =7 −39 |
| `az-gen11-replay` | — | +70,4 [+16,8, +127,7] | +65 =14 −41 |
| `az-gen11` | +71,6 | +49,6 [−9,8, +112,0] | +63 =11 −46 |

El orden de la campaña se confirma con datos independientes, y la generación 7
no solo aguanta su marca: la mejora (+124,5 → +164,8). No hubo regresión a la
media, que es el resultado que había que descartar antes de fiarse.

**Decisión.** `az-gen7` es la campeona y la red que va a la medición de la
curva de controles de tiempo y al SPRT del criterio de la fase. Las cuatro
mediciones quedan en `experiments/results/2026-09-17_playoff-*.json`.

**Lo que hay que dejar dicho al usar este número.** Los +164,8 Elo son datos
independientes de los que eligieron la candidata, así que no arrastran el sesgo
de la columna de la campaña; pero `az-gen7` sigue siendo *la mejor de cuatro*
candidatas medidas, así que el número honesto para el criterio de la fase es el
del SPRT posterior, no este. Este sirve para elegir; aquel, para decidir.

---

## Ronda 13 — Segunda campaña, con ventana de repetición, desde la misma red de partida

**Hipótesis.** La ronda 11 midió la ventana de repetición en *una* generación
suelta (+55,5 Elo). Lo que no se sabía es si además cura la **oscilación** de la
ronda 10, que es el motivo por el que se buscaba. Eso solo se ve corriendo una
campaña entera con la ventana puesta.

**Configuración.** El diseño que hace la comparación limpia: arrancar la campaña
nueva desde **la misma red** que la vieja tenía en ese punto, `az-gen7`, con
todo idéntico salvo `WINDOW=2`. Así hay dos trayectorias de cuatro vueltas cada
una, con el mismo origen y una sola variable.

**Observación.**

| Vuelta desde `az-gen7` | Sin ventana (gens 8-11) | Con ventana (gens 12-15) |
| --- | --- | --- |
| 1ª | +60,3 | +60,3 |
| 2ª | +32,7 | **+190,8** |
| 3ª | +16,3 | +38,2 |
| 4ª | +71,6 | +83,0 |
| **media** | **+45,2** | **+93,1** |

Tres lecturas:

1. **La trayectoria con ventana va ~48 Elo por encima de media**, coherente con
   los +55,5 medidos directamente en la ronda 11. Dos formas independientes de
   preguntar lo mismo dan la misma respuesta.
2. **La primera vuelta da exactamente lo mismo en las dos (+60,3), y no es
   casualidad**: por el defecto de semilla documentado más abajo, la generación
   12 se entrenó con prácticamente las mismas partidas que la 8. La ventana no
   podía cambiar mucho cuando el dataset nuevo era el mismo.
3. **Pero sigue oscilando** (+190,8 → +38,2 → +83,0). La ventana de 2 sube el
   nivel medio; no aplana la curva. Para eso probablemente haga falta una
   ventana más larga, que es lo que usan las implementaciones de referencia, y
   aquí el límite es la memoria de la máquina.

**Decisión.** La ventana queda adoptada (ya lo estaba por la ronda 11; esta
ronda añade que el efecto se sostiene a lo largo de una campaña). No se alarga a
3 o más en esta sesión: no cabe en memoria con los datasets actuales y es
trabajo de la siguiente.

---

## Ronda 14 — Final: `az-gen7` contra `az-gen13`

**Hipótesis.** La generación 13 marcó +190,8 Elo contra el ancla, la mejor cifra
de toda la campaña, por encima de los +164,8 de `az-gen7`. Antes de coronarla
hay que aplicarle exactamente el mismo filtro que a las demás: datos nuevos, y
más pares.

**Observación.**

| Medición | `az-gen7` | `az-gen13` |
| --- | --- | --- |
| Campaña (32 pares) | +124,5 | **+190,8** |
| Repetición contra el ancla (60 pares) | **+164,8** | **+46,6** [−16,8, +113,3] |
| Acumulado (92 pares) | **≈ +150** | ≈ +93 |

`az-gen13` **sí** regresó a la media, y con ganas: de +190,8 a +46,6 al
repetirla con 60 pares nuevos. `az-gen7` hizo lo contrario (+124,5 → +164,8).
Esa diferencia de comportamiento entre las dos es, en sí misma, el argumento:
una marca alta que no se sostiene al repetirla era ruido.

La comparación directa entre ambas, 60 pares, sale **+23,2 Elo [−26,7, +74,0]**
a favor de `az-gen13`: no significativa, y además incompatible con la diferencia
de ~118 Elo que sugerirían sus dos marcas contra el ancla. Es un recordatorio de
que la fuerza no es transitiva entre estilos distintos y de que 60 pares siguen
siendo pocos.

**Decisión.** **`az-gen7` es la campeona** y es la red que va a la curva de
controles de tiempo y al SPRT del criterio. El criterio de elección es su
historial contra el ancla, que es literalmente la pregunta de la fase, y es el
más consistente de los dos (dos mediciones que se refuerzan en vez de
contradecirse). La comparación directa, al no ser significativa, no lo
contradice.

**Declarado antes de medir la curva**, para que no haya duda de que el control
no se eligió a posteriori: el SPRT del criterio va a `movetime=100`, que es el
control con el que se ha medido toda la campaña.

---

## Ronda 15 — La curva completa a igualdad de tiempo real, y el diagnóstico a igualdad de nodos

**Hipótesis.** El criterio del brief es "a igualdad de tiempo real" pero no fija
el control, y la regla de método 5 obliga a medir la curva entera en vez de
elegir un punto. La ronda 9 ya había dado un aviso contra la intuición de
partida: el hueco **no** se estrechaba al subir el reloj, porque `ab-nnue` es
alfa-beta con profundización iterativa y escala muy bien con el tiempo.

**Configuración.** `az:net=az-gen7.onnx` contra
`ab-nnue:nnue=nnue-v3.safetensors`, kazakh, máquina dedicada, seis controles de
reloj. Los pares bajan al subir el control porque el coste por partida sube
linealmente; esa es la razón de que los intervalos se ensanchen hacia la derecha
de la tabla, y hay que leerlos con eso delante.

**Observación — a igualdad de tiempo real (esto es el criterio).**

| Control | Pares | Marcador | Elo de `az` | IC 95 % |
| --- | --- | --- | --- | --- |
| `movetime=50` | 60 | +80 =6 −34 | **+140,4** | [+83,1, +206,0] |
| `movetime=100` | 60 | +69 =7 −44 | **+73,5** | [+15,5, +135,8] |
| `movetime=250` | 40 | +52 =7 −21 | **+142,1** | [+76,3, +219,3] |
| `movetime=500` | 32 | +34 =10 −20 | **+77,2** | [−3,5, +167,4] |
| `movetime=1000` | 24 | +28 =6 −14 | **+104,4** | [+1,2, +230,1] |
| `movetime=2000` | 16 | +20 =3 −9 | **+124,5** | [−7,3, +307,1] |

Sin faltas (`illegal-move`/`timeout`/`crash`) en ninguno de los seis.

**Lo que dice la curva, y lo que no.**

- **Los seis puntos son positivos**, del más corto al más largo. No hay ningún
  control en el que `ab-nnue` recupere la delantera, ni siquiera tendencia a
  ello: el punto de 2000 ms (+124,5) está por encima del de 100 ms (+73,5).
- **La curva es plana, no creciente ni decreciente.** El recorrido entre +73,5 y
  +142,1 no describe una tendencia: describe el ruido de muestras de 16 a 60
  pares, que por la regla 7 es exactamente de ese tamaño. La lectura honesta es
  "`az` gana entre 70 y 140 Elo en todo el rango medido", no "gana más en
  tiempos cortos" ni "amortiza con el reloj".
- **Tres puntos tienen el intervalo tocando el cero** (500 ms por −3,5; 2000 ms
  por −7,3; 1000 ms se queda en +1,2 por poco). Es consecuencia directa de los
  pocos pares que caben en esos controles, no de que la ventaja se desvanezca:
  los tres tienen la estimación central bien positiva. Hay que decirlo así y no
  presentar la curva como seis victorias significativas, porque no lo son.
- **La intuición de la ronda 9 queda enterrada por partida doble.** Ni el hueco
  se estrechaba con el reloj cuando `az` perdía, ni la ventaja crece con el
  reloj ahora que gana. El tiempo, en el rango medido, simplemente no es la
  variable que decide este enfrentamiento.

**Observación — a igualdad de nodos (diagnóstico, no criterio).**

| Control | Pares | Marcador | Elo de `az` | IC 95 % |
| --- | --- | --- | --- | --- |
| `nodes=5000` | 40 | +53 =10 −17 | +168,4 | [+100,3, +251,3] |
| `nodes=20000` | 24 | +30 =8 −10 | +154,1 | [+58,6, +279,3] |

La regla de método 6 planteaba este diagnóstico para separar dos diagnósticos
opuestos, y con `az` ganando en los dos regímenes la respuesta es la buena de
las posibles: gana **más** a igualdad de nodos (+154 a +168) que a igualdad de
reloj (+73 a +142), que es la dirección esperada —a igual número de nodos no se
le cobra el coste de la inferencia, que son ~31 µs por evaluación de hoja— pero
**no depende** de esa ventaja para ganar. Traducido a decisiones: la inferencia
por lotes y una red más pequeña siguen siendo mejoras disponibles, con un techo
del orden de 50-80 Elo, pero ya no son un requisito para cumplir el criterio de
la fase. Eso las convierte en trabajo de la Fase 6, no en deuda de esta.

**Decisión.** Con la curva entera medida y positiva, ejecutar el SPRT formal del
criterio a `movetime=100`, el control declarado antes de medir nada de esto.

---

## Hallazgo — `--seed` de `tk-selfplay` no genera datos independientes, solo los baraja

**Cómo apareció.** La generación 12 salió con **exactamente** 2.160.709
posiciones, el mismo número que la generación 8, hasta la unidad. Las dos se
generaron con la misma red (`az-gen7`) pero con semillas distintas (20260928 y
20260932). Una coincidencia exacta en un total de más de dos millones, sumado
sobre 18.000 partidas de longitud variable, no es una casualidad que se pueda
dejar pasar.

**Comprobación.** Tres autojuegos de 400 partidas con la misma red y semillas
778, 779 y 780:

- Los tres ficheros miden **exactamente los mismos bytes** (46.593.389).
- Los tres tienen las mismas 400 partidas, la misma longitud media (117,66), el
  mismo mínimo (32) y el mismo máximo (274).
- Los contenidos **sí** difieren (MD5 distintos, entradas distintas, resultados
  distintos).
- El vector de longitudes de partida de la semilla 779 es una **permutación
  exacta** del de la 778, con los pares adyacentes intercambiados:
  `[145, 69, 106, 138, …]` frente a `[69, 145, 138, 106, …]`.

**Causa.** `bins/tk-selfplay/src/selfplay.rs:203` deriva la semilla de la
partida `i` como `mix(cfg.seed ^ i)`. El XOR es una biyección: si dos semillas
base difieren en `d`, entonces `base' ^ i = base ^ (d ^ i)`, y mientras `d` sea
menor que el número de partidas, `d ^ i` recorre el mismo rango de índices. El
conjunto de semillas por partida —y por tanto el conjunto de partidas— es el
mismo; lo único que cambia es a qué índice le toca cada una. Con `d = 1` el
efecto es literalmente intercambiar partidas de dos en dos, que es exactamente
lo que se observa.

**Qué implica.**

- **No se puede generar un segundo lote independiente de autojuego con la misma
  red cambiando la semilla.** Para una red dada y un número de partidas dado,
  el dataset es esencialmente único.
- La generación 12 se entrenó, por tanto, con prácticamente los mismos datos que
  la 8. Que las dos midan +60,3 Elo contra el ancla deja de ser una coincidencia
  y pasa a ser una consecuencia.
- No invalida la campaña: cada generación usa una **red** distinta, que es la
  fuente de variación que importa. Lo que invalida es la idea de "repetir con
  otra semilla" como forma de conseguir más datos o una réplica independiente.

**Lo que NO afecta: la arena.** El primer reflejo fue temer el mismo patrón en
`tk-arena`, que también tiene un `mix(cfg.seed ^ index)`
(`tournament.rs:261`). No aplica: ahí el XOR solo deriva las semillas de los
agentes, y las **aperturas**, que son la fuente de variación de un partido,
salen de `random_openings` (`openings.rs:14`), que consume un único flujo de
RNG sembrado con `mix(seed)` y saca las `count` aperturas en secuencia. Dos
semillas distintas dan aperturas genuinamente distintas. La acumulación de las
dos corridas de la ronda 6 (semillas 31 y 32) es legítima; lo que no eran
independientes eran las dos corridas de la ronda 7, que compartían la semilla
41 y por tanto las aperturas.

**Decisión.** Arreglar la derivación en `tk-selfplay` para que semillas base
distintas den flujos disjuntos (mezclar la semilla base **antes** de combinarla
con el índice, en vez de después). No se toca durante esta campaña: cambiarlo a
mitad rompería la comparabilidad entre generaciones de la misma tanda. Queda
como el primer arreglo pendiente, con la comprobación de regresión evidente —
dos semillas base, mismos parámetros, conjuntos de partidas distintos— y sin
tocar el invariante que sí importa y hoy se cumple (mismo fichero con 1 hilo que
con 12).

**No se toca `tk-arena`**: su comportamiento es correcto, y aunque no lo fuera,
cambiar la derivación de semillas de la arena cambiaría la reproducción de todos
los experimentos ya registrados en `experiments/ELO.md`, que es una decisión de
Gonza y no de una sesión de trabajo.

**Addendum (2026-09-17) — arreglado al abrir la Fase 6.** La campaña terminó, así
que el motivo para no tocarlo (no romper la comparabilidad a mitad de tanda)
dejó de aplicar. La derivación pasa a ser
`mix(mix(cfg.seed) ^ i as u64)`: la semilla base se mezcla **antes** de
combinarla con el índice, y el índice `i` entra exactamente igual que antes, que
es lo que mantiene el fichero byte a byte idéntico con 1 hilo y con N. Hay test
de regresión (`different_base_seeds_produce_independent_games_not_a_reshuffle`)
que comprueba lo que un `!=` a secas no distingue: que el multiconjunto de
longitudes de partida también cambia, no solo el orden. **Consecuencia para
quien compare datos:** los datasets generados antes de este arreglo y los
generados después **no son comparables a igualdad de semilla** — las quince
generaciones de esta campaña son todas anteriores.

---

## Ronda 16 — El instrumento antes que las candidatas

**Hipótesis.** Esta no es una ronda de entrenamiento: es la ronda que la
campaña anterior nunca hizo. Las quince rondas de arriba gastaron el **0 %**
del presupuesto en caracterizar el ruido del propio instrumento de medida, y
el resultado fue exactamente lo que cabía esperar de medir con un suelo de
±91 Elo: una columna de doce cifras de Elo con semianchos de hasta ±61
(`az-campaign-kazakh.csv`), de la que se eligió el máximo puntual
(`az-gen13`, +190,8) y ese máximo se desinfló a +46,6 en cuanto se repitió
con datos nuevos (Ronda 12). La Fase 7 (`docs/plans/fase-7.md`) invierte el
orden a propósito: primero validar que el instrumento distingue lo que se
quiere medir, y solo entonces usarlo contra candidatas reales. Detalle
completo, cifras y comandos en `experiments/ELO.md` §"Fase 7 — Bloque A:
validación del instrumento"; aquí va solo el razonamiento.

**Por qué un control nulo no basta, y hace falta además un control de
potencia.** Un A/A (dos copias idénticas del mismo agente) prueba una cosa
y solo una: que el instrumento no inventa una diferencia donde no la hay
(A1, A2 del Bloque A). No prueba la mitad complementaria, que es la que de
verdad importa para el resto de la fase: que el instrumento **sí** detecta
una diferencia real cuando la hay, en el tamaño de efecto que la fase quiere
poder afirmar. Sin ese segundo control, pasar el nulo diría solo "el
instrumento no miente hacia arriba", no "el instrumento sirve para decidir
nada" — un instrumento con potencia estadística nula pasaría un A/A con la
misma facilidad que uno bien calibrado, sin que nada lo distinguiera. Por
eso A3 usa un contendiente sintético con diferencia real garantizada
(`simulations=64` contra `simulations=56` de la misma red, sin entrenar
nada nuevo) en vez de esperar a tener una candidata real que, si el
instrumento fallara, no habría forma de saber si perdió por ser mala o por
no verse.

**La corrección de la extrapolación de A3, y por qué no es un fracaso del
control.** El plan esperaba ~+70 Elo para el salto de 56 a 64 simulaciones,
extrapolando log-linealmente desde el +373,6 que la Ronda 5 de este mismo
cuaderno midió para el salto de 32 a 64. Lo medido fue +37,5 Elo
[+10,8, +64,7]. La diferencia no invalida el control — sigue decidiendo `H1`
con margen, en menos pares de los exigidos —, y de hecho lo hace más útil
para el propósito real de esta fase: +37,5 Elo es justo la banda donde
viven las mejoras que el resto de la fase quiere medir (Bloques B-E), no una
diferencia tan grande que cualquier instrumento la vería. Que la
extrapolación fallara es, en sí, información: confirma lo que la Ronda 6 ya
insinuaba (saturación entre 64 y 128 simulaciones) con un punto de datos
independiente y a una escala distinta (56 frente a 64, no 64 frente a 128).

**Por qué el 22 % del presupuesto, y no menos.** El Bloque A completo costó
~67 min de los ~480-540 min disponibles (presupuesto de 6-8 h). Es caro en
términos relativos, pero el coste de no hacerlo ya está medido: doce
generaciones de esta misma campaña, sin él, no permitieron saber con
confianza cuál de las dos redes candidatas a campeona (`az-gen7` o
`az-gen13`) era mejor sin gastar 60 pares adicionales por candidata — a
posteriori, no por diseño. Gastar el tiempo por adelantado en caracterizar
el ruido es más barato que descubrirlo a mitad de campaña.

**Decisión.** El Bloque A queda cerrado con los criterios C1-C4 de
`docs/plans/fase-7.md` cumplidos. El resto de la fase (Bloques B-E) mide
contra `az-gen7` y entre candidatas usando el protocolo P7-SPRT de dos
etapas (ADR 0019), con `--opening-plies 8` (decidido en A5, no el 4 por
defecto del proyecto) y semillas separadas por `2^20 * K` (regla de método 9,
arriba).

---

## Estado de la campaña y siguientes pasos

Resumen para quien retome esto. **Todo lo de abajo está medido, no supuesto.**

### Dónde está el agente

`az` **gana a `ab-nnue` a igualdad de tiempo real** en todo el rango de
controles medido (50 a 2000 ms), entre +73 y +142 Elo según el punto, y también
a igualdad de nodos (+154 a +168). El criterio de aceptación del brief §5 Fase 5
queda decidido por el SPRT registrado en `experiments/ELO.md`.

- **Red campeona: `experiments/nets/kazakh/az-gen7.onnx`.** Generación 7 de la
  primera campaña generacional, tronco 256×256, entrenada con `--w-result 1.0
  --w-margin 0.01`, 16 épocas con parada temprana.
- Punto de partida de esta sesión, para dimensionar el recorrido: la mejor red
  perdía **−154,1 Elo** contra `ab-nnue` al mismo control, y la primera de todas
  perdía −510,7.

### Lo aprendido, por tamaño de efecto

| Palanca | Efecto | Estado |
| --- | --- | --- |
| Simulaciones de autojuego, 32 → 64 | +373,6 Elo [+257,0, +651,6] | Adoptado (ronda 5) |
| Reequilibrio de pérdidas (`--w-result 1.0 --w-margin 0.01`) | +221,1 Elo [+124,6, +364,1] | Adoptado (ronda 3) |
| Bucle generacional, primera vuelta | ~+165 Elo (−154,1 → +10,9) | Adoptado (ronda 10) |
| Bucle generacional, vueltas 2ª a 4ª (gen 5 a 7) | hasta +124,5 contra el ancla, luego oscila | Agotado en la 4ª |
| Ventana de repetición de 2 generaciones | **+55,5 Elo [+7,9, +105,2]** | **Adoptado** (rondas 11 y 13) |
| Simulaciones de autojuego, 64 → 128 | ≈ 0 (60 pares, +58 =4 −58) | **Descartado** (ronda 6) |
| Red 128×128 frente a 256×256 | +20 a +23, IC cruzando cero dos veces | **Descartado** (ronda 7) |
| Épocas, 12 → 30 | exactamente 0 (la parada temprana ya elegía la 12) | **No es palanca** (ronda 8) |

### Configuración vigente

- **Autojuego**: kazakh, 18.000 partidas por generación, **64 simulaciones**,
  12 hilos.
- **Entrenamiento**: tronco **256×256**, `--epochs 16` con parada temprana
  (`--patience 5`), `--w-policy 1.0 --w-value 1.0 --w-margin 0.01
  --w-result 1.0`, **ventana de repetición de 2 datasets**.
- **Campaña**: `experiments/az-campaign.sh`, que mide cada generación contra el
  **ancla fija** `ab-nnue` (no contra la generación anterior) con 32 pares a
  `movetime=100`. Registro en `experiments/az-campaign-kazakh.csv`.
- **Agente en juego**: valores de partida de ADR 0016 sin tocar
  (`simulations=32` para la primera ronda, `m=16`, `c_visit=50`, `c_scale=1`,
  `c_puct=1.5`). Ninguno se ha barrido todavía.

### Deuda técnica conocida, con su porqué

1. **`--seed` de `tk-selfplay` no genera datos independientes** (§Hallazgo más
   arriba): `mix(cfg.seed ^ i)` hace que semillas base distintas recorran el
   mismo conjunto de partidas en otro orden. No se tocó en esta sesión para no
   romper la comparabilidad de una campaña a medio correr. **Arreglado al abrir
   la Fase 6** (addendum del §Hallazgo): los datasets de esta campaña son todos
   anteriores al arreglo.
2. **La ventana de repetición está limitada por memoria**, no por criterio: dos
   generaciones son ~4,5 GB de arrays decodificados en una máquina de 15,3 GB.
   Las implementaciones de referencia usan ventanas más largas, y la ronda 13
   muestra que la de 2 sube el nivel medio pero **no aplana la oscilación**.
   Para alargarla hay que cargar por lotes desde disco en vez de tenerlo todo en
   RAM.
3. **La política sigue siendo peor en apertura que en final** en todas las
   rondas medidas (el sesgo de la literatura de Oware que el plan mandaba
   vigilar). Sigue anotado y sin atacar: ponderar las posiciones de apertura en
   la pérdida es barato de probar y no se ha probado.

### Ideas no probadas, por orden de interés

- **Ventana de repetición más larga** (3-8 generaciones), que es lo que de
  verdad hace AlphaZero, una vez resuelto el problema de memoria. Es la
  continuación natural de la única palanca nueva que funcionó.
- **`c_visit`/`c_scale` de Gumbel y `c_puct`**: ADR 0016 D7 los deja
  explícitamente como valores de partida a ajustar por SPRT, y nadie los ha
  tocado. La ronda 6 da además un motivo concreto para sospechar de `c_visit`:
  si el objetivo de política satura a one-hot, subir simulaciones deja de
  aportar información, que es exactamente lo que se observó de 64 a 128.
- **Inferencia por lotes y red más pequeña**: el diagnóstico a igualdad de nodos
  de la ronda 15 acota lo que hay ahí en unos 50-80 Elo. Ya no es requisito para
  el criterio, pero sigue siendo Elo real sobre la mesa.
- **Ponderar la apertura en la pérdida**, por el sesgo del punto 3.
- **Simulaciones del agente en juego** (`simulations=`, hoy 32) frente al
  presupuesto de reloj: con reloj el agente usa rondas dobladas, así que este
  parámetro solo fija la primera.

La Fase 7 (`docs/plans/fase-7.md`) midió que el objetivo de política solo
satura a one-hot en el 2,38 % del dataset (0,00 % en apertura y en medio
juego), así que el punto de "saturación a one-hot" de la Ronda 6 de este
diario queda matizado, no confirmado como causa general. La campeona vigente
del proyecto ya no es `az-gen7` sino `az-p7-gen6`
(`experiments/ELO.md` §"Fase 7 — Bloque E: las tres mediciones publicables").
