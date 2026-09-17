# `python/az` — Entrenamiento de la red de política/valor/margen (Fase 5, Paso 6, ADR 0016)

Proyecto `uv` (mismo estilo que `python/nnue/`) para entrenar la red de
política/valor/margen del agente Gumbel AlphaZero (`az`/`gumbel-az` en
`tk-agents`) con PyTorch, a partir de los datasets de autojuego `.tkds`
generados por `bins/tk-selfplay`, y exportar los pesos a ONNX (ADR 0016
D3-D4) para `crates/tk-net::PolicyValueNet`.

Lee primero `docs/adr/0016-mcts-gumbel-alphazero.md` (bloques D2, D4, D5,
D6, y los addenda del 2026-09-17) antes de tocar nada de este directorio.

## Instalación

```
cd python/az
uv sync
uv run pytest -q
```

`uv sync` instala PyTorch con CUDA 12.6 (`[tool.uv.sources]`/`[[tool.uv.index]]`
en `pyproject.toml`, mismo índice que `python/nnue/pyproject.toml`) — comprueba
con `torch.cuda.is_available()` tras instalar; si tu GPU/driver no soporta
CUDA 12.6, ajusta el índice (`cu124`, `cu128`, ...) según lo que reporte
`nvidia-smi`.

**`--device auto` (el valor por defecto) diverge a propósito de
`python/nnue`.** Si `torch.cuda.is_available()` da `False`, `train_az.py`
avisa de forma bien visible (varias líneas, no una de log perdida) y
**continúa en CPU**, en vez de parar con error como hace
`python/nnue/train_nnue.py`. Es una decisión explícita de esta fase (ADR
0016, addendum 2026-09-17, `docs/plans/fase-5.md` "Stack de entrenamiento en
GPU"): lo que no se tolera es el *silencio* (las tres primeras rondas de la
Fase 4 entrenaron en CPU sin que nadie se enterara), no el *fallback* en sí.
Si quieres exigir GPU y fallar si no hay, pide `--device cuda`
explícitamente; `--device cpu` fuerza CPU sin avisos.

## 1. Generar un dataset de autojuego

Con el binario `tk-selfplay` compilado (`cargo build --release -p
tk-selfplay`) y una red ONNX cualquiera para jugar las partidas de autojuego
(al principio puede ser la red mínima de pesos aleatorios de
`crates/tk-net/tests/fixtures/dummy.onnx`, o una red ya entrenada en una
ronda anterior para *bootstrap* iterativo):

```
tk-selfplay --ruleset bestemshi --net crates/tk-net/tests/fixtures/dummy.onnx \
    --games 2000 --threads 4 --seed 1 \
    --out experiments/datasets/bestemshi/selfplay-az-v1.tkds
```

Formato exacto del fichero resultante: `dataset.py` (cabecera de 29 bytes con
magia `TKSP`, registros de 990 bytes con entrada codificada + política
objetivo de Gumbel + resultado + margen + ply) — la fuente de verdad es
`bins/tk-selfplay/src/dataset.rs`.

## 2. Entrenar

```
uv run python train_az.py \
    --dataset ../../experiments/datasets/bestemshi/selfplay-az-v1.tkds \
    --out ../../experiments/nets/bestemshi/az-v1
```

Entrena `PolicyValueMarginNet` (`model.py`, tronco MLP de dos capas ocultas
de 256 por defecto, ver su doc comment sobre por qué el tronco por defecto es
pequeño: el criterio de aceptación de esta fase se mide a igualdad de tiempo
real, con el coste de inferencia de la red incluido) con pérdida mixta sobre
las tres cabezas:

- **política**: entropía cruzada estable (log-softmax + suma de `target *
  log_prob`, no una KL) contra el objetivo blando de Gumbel del dataset —
  necesario porque ese objetivo satura a one-hot exacto en `f32` con
  presupuestos de simulación grandes (ADR 0016 addendum 2026-09-17 "Paso 4").
- **valor**: MSE contra `(1 - w_result) * margen_normalizado + w_result *
  result`, donde `margen_normalizado = margin / total_stones` acotado a
  `[-1, 1]` (la semántica que ADR 0016 D2 fija para `LeafEval::value`).
  `total_stones` sale de la tabla derivada de `Ruleset::total_stones()`
  (kazakh/kyrgyz 162, kozdatu 98, bestemshi 50), no de una constante
  cableada al reglamento por defecto.
- **margen**: MSE contra `margin` en piedras, sin normalizar (señal auxiliar,
  D6 — el árbol de búsqueda no la consume).

Pesos de las tres pérdidas por CLI: `--w-policy` (1.0), `--w-value` (1.0),
`--w-margin` (0.01), y `--w-result` (1.0, ver más abajo).

**`--w-result` importa mucho, y ya se midió.** La Fase 4 aprendió por las
malas (ADR 0015 addendum "Paso 7") que pesar el resultado puro de la partida
igual que la señal principal puede empeorar la red jugada real pese a que la
pérdida de validación mejore. Esta fase lo midió con un experimento factorial
de tres celdas, 24 pares a `movetime=100` contra la red de control
(`experiments/az-training.md` ronda 3, no un SPRT): repartir el gradiente
entre cabezas con `--w-result 1.0 --w-margin 0.01` (resultado puro de la
partida como objetivo de valor, no el margen normalizado) dio **+221,1 Elo
[+124,6, +364,1]** frente al reparto de partida (`w_result=0.0,
w_margin=0.1`) — el resultado contrario al que cabría esperar por analogía
con la Fase 4. El diario fija (regla de método 7) que un partido de 24 pares
a `movetime=100` produce rutinariamente hasta ~100 Elo de puro ruido (control
nulo con dos redes idénticas: +29,0 Elo [−60,6, +122,8]); el intervalo de
esta celda combinada excluye ese suelo con holgura, y las dos palancas por
separado son casi aditivas (`--w-result 1.0` solo: +120,4 Elo
[+24,6, +238,6]; `--w-margin 0.01` solo: +81,0 Elo [+4,6, +166,3]). Son los
valores por defecto adoptados, y los que entrenó la red campeona `az-gen7`.
Antes de desviarte de ellos, vuelve a medir con unos
cientos de pares de `tk-arena-cli match` antes de invertir en un SPRT
completo, mismo criterio que `python/nnue`.

**Vigilancia de la pérdida por fase de partida.** Al final de cada época se
imprime, además del `train_loss`/`val_loss` agregados, la pérdida de
validación desagregada por tramos de `ply` (`PLY_BINS` en `train_az.py`:
apertura `< 10`, medio juego `10-29`, final `>= 30`) — el pendiente que la
Fase 4 aplazó (`docs/plans/fase-5.md` §Riesgos) y que esta fase se
comprometió a comprobar desde la primera ronda, no al cierre.

El split entrenamiento/validación es por **bloque contiguo de índice**, no
barajado aleatorio de registros (ver el docstring de `train_val_split` en
`dataset.py`): evita fuga de información entre posiciones de la misma
partida. Semilla fija (`--seed`), parada anticipada por `val_loss`
(`--patience`), se guarda el mejor checkpoint, no el último.

Escribe `<out>.pt` (state_dict + config), `<out>.onnx` (ADR 0016 D3-D4) y
`<out>.train.json` (ruta configurable con `--stats`).

### Ventana de repetición: varios datasets a la vez

`--dataset` acepta varias rutas para entrenar sobre una ventana de
repetición (*replay buffer*) de varias generaciones de autojuego, no solo la
última:

```
uv run python train_az.py \
    --dataset ../../experiments/datasets/bestemshi/selfplay-az-gen1.tkds \
              ../../experiments/datasets/bestemshi/selfplay-az-gen2.tkds \
    --out ../../experiments/nets/bestemshi/az-gen2
```

`train()` lee cada fichero **una sola vez** (`dataset.read_tksp`, misma
validación de cabecera/checksum que siempre) y valida que todos compartan
`ruleset_tag` con `dataset.require_matching_ruleset_tag` directamente sobre
esa única lectura -- deliberadamente *no* pasa por `dataset.read_tksp_many`
(que también lee y concatena, pero en un paso aparte): con una ventana de
varias generaciones, leer los ficheros una vez para validar/concatenar y
otra vez para partir en entrenamiento/validación pidió ~9 GB simultáneos y
no arrancó en la máquina de referencia (~7 GB libres, ventana de ~4,5 GB
decodificados). `read_tksp_many` sigue existiendo para otros llamadores sin
esa restricción de memoria; no la reintroduzcas en `train()`. Los ficheros
se concatenan en el orden dado. El corte entrenamiento/validación
(`dataset.train_val_split_many`) se hace **por fichero antes de
concatenar**: cada generación de la ventana aporta su propio bloque
contiguo final como validación, y luego se concatenan los trozos de
entrenamiento por un lado y los de validación por otro. Si se concatenara
todo primero y se cortara el final del conjunto unido, la validación caería
entera dentro del último dataset de la ventana (el más reciente) y dejaría
de medir lo que se está entrenando de verdad. Con una sola ruta, el
comportamiento (partición, semillas, resultado) es idéntico al de antes de
que existiera esta opción.

`metadata.dataset` en `<out>.train.json` registra los datasets de la
ventana: `files` (lista con `path`, `record_count` y `checksum` de cada
uno) y `record_count` con el total agregado, además de `ruleset_tag`/
`ruleset_name`/`input_len`/`policy_len` (comunes a todos, ya validados
iguales).

### Registro estructurado (`<out>.train.json`)

Además de lo que imprime por consola, cada ronda escribe un JSON pensado
para analizarse después (comparar rondas, ver qué cabeza no está
aprendiendo, decidir el siguiente barrido de hiperparámetros) sin tener que
releer el log de consola. Tres bloques:

- **`metadata`**: todo lo necesario para reproducir la ronda y saber qué se
  comparó con qué -- marca de tiempo y duración total, todos los
  hiperparámetros resueltos (`args`, incluidos los valores por defecto no
  escritos explícitamente), dispositivo real (`cuda`/`cpu`, con
  `cuda_fallback` y `gpu_name` para distinguir "pedí auto y entrené en GPU"
  de "pedí auto y cayó a CPU"), la procedencia exacta del dataset (ruta y la
  cabecera leída del propio fichero `.tkds`: reglamento, `record_count`,
  `input_len`, `policy_len`, y el **checksum**, que es lo único que permite
  afirmar sin dudas que dos rondas se entrenaron sobre los mismos datos),
  tamaños del split y semilla, arquitectura (anchos ocultos y número de
  parámetros) y el commit de git si se pudo obtener.
- **`epochs`**: una entrada por época *realmente ejecutada* (si hay parada
  anticipada por `--patience`, solo las que corrieron), con duración,
  pérdida total de entrenamiento y de validación, y **la pérdida
  desagregada por cabeza (política, valor, margen), sin multiplicar por su
  peso**, en entrenamiento y en validación -- esto es lo más importante que
  faltaba antes: la pérdida total la domina el margen (su MSE en piedras al
  cuadrado es mucho mayor que la entropía cruzada de política o el MSE de
  valor en `[-1, 1]`) y sin desagregar no se puede ver qué cabeza está
  aprendiendo de verdad y cuál no. La pérdida de validación además se
  desglosa por tramo de `ply` (`val.bins`, mismos tramos que ya se
  imprimían), también por cabeza.
- **Métricas interpretables de validación** (dentro de `epochs[i].val.total`
  y `epochs[i].val.bins[tramo]`, junto a la pérdida): un MSE crudo no dice
  nada a simple vista, así que cada época también trae `policy_top1_acc`
  (con qué frecuencia el `argmax` de la política predicha coincide con el
  `argmax` del objetivo), `value_mae_stones` y `margin_mae_stones` (error
  absoluto medio, ya deshecha la normalización por `total_stones` --
  piedras, no `[-1, 1]`).

`best_epoch` marca cuál fue la época con menor `val_loss` (la que se guardó
como *checkpoint*), y `outputs` las tres rutas de salida (`checkpoint`,
`onnx`, `stats`). Un tramo de `ply` sin ninguna fila en el split de
validación tiene `"n": 0` y el resto de campos a `null` (no `NaN`: el JSON
escrito es JSON estándar, sin la extensión no estándar que acepta el módulo
`json` de Python).

## 3. Exportar un checkpoint ya entrenado

`train_az.py` ya exporta el `.onnx` al final, pero si hace falta
re-exportar un `.pt` existente:

```
uv run python export.py --checkpoint out.pt --out out.onnx
```

El `.onnx` resultante tiene una entrada `"input"` `[batch, 237]` y tres
salidas `"policy"` `[batch, 9]`, `"value"` `[batch, 1]`, `"margin"` `[batch,
1]`, todas con lote dinámico — el contrato exacto que valida
`tk_net::PolicyValueNet::load` (mismas opciones de exportación que
`crates/tk-net/tests/fixtures/gen_dummy_onnx.py`).

## 4. Usar la red con el agente

```
./target/release/tk-arena-cli match --agent "az:net=experiments/nets/bestemshi/az-v1.onnx" \
    --agent ab-nnue --pairs 200 --seed 1 --out az-vs-ab-nnue
```

## Tests

`uv run pytest -q`. `test_dataset.py` genera un `.tkds` de autojuego
sintético a mano (mismo layout exacto que `bins/tk-selfplay/src/dataset.rs`
escribe) sin depender de ningún binario compilado, y comprueba también que
la detección de checksum/magia/versión incorrectos falla ruidosamente.
`test_model.py` comprueba las formas de las tres salidas. `test_export.py`
exporta un checkpoint diminuto a ONNX y comprueba con la librería `onnx` que
el grafo resultante tiene los nombres, formas y ejes dinámicos exigidos.
`test_train_stats.py` entrena unas pocas épocas en CPU sobre un dataset
sintético diminuto (mismo patrón de `.tkds` escrito a mano que
`test_dataset.py`) y comprueba que `<out>.train.json` se escribe con una
entrada por época ejecutada, los tres bloques completos, y que `best_epoch`
coincide con la época de menor `val_loss`.
