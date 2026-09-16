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
`--w-margin` (0.1, menor a propósito para no dominar sobre las dos cabezas
que sí usa la búsqueda), y `--w-result` (0.0, ver más abajo).

**`--w-result` importa mucho, no lo subas sin medir.** La Fase 4 aprendió
por las malas (ADR 0015 addendum "Paso 7") que pesar el resultado puro de la
partida igual que la señal principal puede empeorar la red jugada real pese
a que la pérdida de validación mejore. El valor por defecto de esta fase
(`0.0`) no está medido todavía por SPRT — es el punto de partida documentado
en el propio `--help`, no un óptimo. Antes de confiar en él (o en cualquier
otro valor), barrerlo con unos cientos de pares de `tk-arena-cli match`
antes de invertir en un SPRT completo, mismo criterio que `python/nnue`.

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

Escribe `<out>.pt` (state_dict + config) y `<out>.onnx` (ADR 0016 D3-D4).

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
