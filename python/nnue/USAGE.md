# `python/nnue` — Entrenamiento de la red NNUE (Fase 4, cerrada, ADR 0015)

Proyecto `uv` (mismo estilo que `python/tuning/`) para entrenar la red NNUE
de `tk-nnue` con PyTorch a partir de los datasets `.tkds` generados por
`tk-tools nnue-dataset`, y exportar los pesos a `.safetensors` (ADR 0015
D4) para `crates/tk-nnue::quant` (Paso 4, ya implementado).

Lee primero `docs/adr/0015-nnue.md` y `docs/nnue-encoding.md` (formato
exacto del vector de entrada, 237 valores) antes de tocar nada de este
directorio.

## Instalación

```
cd python/nnue
uv sync
uv run pytest -q
```

`uv sync` instala PyTorch con CUDA 12.6 (`[tool.uv.sources]`/`[[tool.uv.index]]`
en `pyproject.toml`, no el índice de PyPI por defecto, que en Windows solo
publica la build CPU) — comprueba con `torch.cuda.is_available()` tras
instalar; si tu GPU/driver no soporta CUDA 12.6, ajusta el índice
(`cu124`, `cu128`, ...) según lo que reporte `nvidia-smi`. **El
entrenamiento en GPU solo es rápido si el dataset entero cabe en su
memoria** (`train_nnue.py` lo mueve entero una vez al arrancar y recorta
los lotes ahí mismo, sin `DataLoader` de por medio — ver el docstring de
`iter_batches`; con un dataset que no cupiera, cae solo a transferir lote
a lote, más lento pero sin fallar). Medido con el dataset de Kazakh de
1,96M filas en una RTX 4060 (8 GB): **~3,4 s/época, frente a ~30 s/época
en CPU** (≈9×) — la primera vez que se hizo GPU=CUDA sin este cambio, el
entrenamiento no era más rápido que en CPU (el cuello de botella era la
transferencia por lote, no el cómputo, con una red tan pequeña).

**`--device auto` (el valor por defecto) exige GPU, no "usa la que
haya".** Si `torch.cuda.is_available()` da `False`, `train_nnue.py` para
con un error explicando por qué, en vez de entrenar en CPU en silencio
(que es exactamente lo que pasó en las tres primeras rondas de esta fase
antes de que alguien se fijara). Si de verdad quieres entrenar sin GPU
(una máquina sin una, una prueba rápida), pide `--device cpu`
explícitamente.

**La inferencia en Rust (`crates/tk-nnue::quant`, la que usa `tk-search`)
no usa GPU, y es a propósito, no un descuido:** evalúa una posición a la
vez dentro de una búsqueda alfa-beta secuencial, sin nada que agrupar en
lotes, así que el despacho a GPU saldría más lento que los ~24 µs que ya
tarda hoy en CPU. Detalle completo en `docs/adr/0015-nnue.md`, addendum
"GPU siempre para entrenar".

## 1. Generar un dataset

Con el binario `tk-tools` compilado (`cargo build --release -p tk-tools`):

```
tk-tools nnue-dataset --ruleset bestemshi --games 2000 --play-depth 6 \
    --label-depth 6 --skip-plies 8 --seed 1 \
    --tablebase experiments/tablebases/bestemshi \
    --out experiments/datasets/bestemshi/selfplay-v1.tkds
```

`--tablebase` es opcional pero recomendado cuando existan tablas de
finales para el reglamento (Bestemshi las tiene, `s = 0..20`): sustituye
`tablebase_value` por el margen exacto donde la sonda cubra la posición.

## 2. Entrenar

```
uv run python train_nnue.py \
    --dataset ../../experiments/datasets/bestemshi/selfplay-v1.tkds \
    --out ../../experiments/nets/bestemshi/nnue-v1
```

Entrena una MLP 512-32-32-1 (`model.py`) con pérdida mixta sobre los tres
objetivos del dataset (`eval_score`, `game_result`, `tablebase_value`
donde exista), `AdamW`, parada anticipada por `val_loss` (`--patience`).
El split entrenamiento/validación es por **bloque contiguo de índice**, no
barajado aleatorio de registros (ver el docstring de `train_val_split` en
`dataset.py`): evita fuga de información entre posiciones de la misma
partida.

Al final de cada época se imprime train/val loss y, si el split de
validación tiene alguna fila con tabla de finales, el error medio absoluto
contra `tablebase_value` en esas filas -- es la métrica más fiable
disponible para saber si el entrenamiento converge de verdad (Bestemshi es
el "banco de pruebas de oro": la mayoría de sus filas tienen valor exacto
de tabla de finales).

Escribe `<out>.pt` (mejor checkpoint por `val_loss`, no el último) y
`<out>.safetensors`.

**`--w-result` importa mucho, no lo subas sin medir.** El valor por
defecto (`0.2`) viene de un hallazgo del cierre de la Fase 4 (Paso 7,
`docs/adr/0015-nnue.md` addendum "Paso 7"): con `--w-result 1.0` (peso
igual que `eval_score`) sobre un dataset de autojuego a una sola
profundidad fija, la red entrenada jugaba **peor** que `ab-classic`
(−47,6 Elo) pese a que `val_loss` mejoraba con más datos/épocas — el
resultado final de la partida es una señal más ruidosa que la evaluación
de búsqueda que la generó, y pesarla igual empujaba la red en la
dirección equivocada. Bajar a `0.2` dio +194,3 Elo por SPRT
(`experiments/ELO.md` "Fase 4 — Paso 7"). Si cambias la metodología de
autojuego (profundidad variable, distintos agentes, más partidas por
posición) esta cifra podría dejar de ser la mejor — vuelve a medir con
una comprobación rápida (unos cientos de pares de `tk-arena-cli match`
antes de invertir en un SPRT completo) antes de confiar en el valor por
defecto a ciegas.

## 3. Exportar un checkpoint ya entrenado

`train_nnue.py` ya exporta el `.safetensors` al final, pero si hace falta
re-exportar un `.pt` existente:

```
uv run python export.py --checkpoint out.pt --out out.safetensors
```

El `.safetensors` lleva metadata (`input_len`, `hidden`, `ruleset_tag`)
para que el futuro lector en Rust pueda rechazar un fichero con una forma
inesperada en vez de fallar en silencio.

## Tests

`uv run pytest -q`. `test_dataset.py` genera un `.tkds` pequeño invocando
`tk-tools nnue-dataset` real (se salta con un mensaje claro si el binario
no está compilado); `test_model.py` no depende de ningún binario.
