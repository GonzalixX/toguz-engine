# `python/tuning` — Texel tuning y SPSA para `tk-eval` (Fase 2, Paso 9b)

Proyecto `uv` (mismo estilo que `python/alphazero-bridge/`) para ajustar
automáticamente los pesos lineales de `tk_eval::Weights`: primero por
regresión logística (Texel tuning) sobre un dataset de posiciones jugadas,
después opcionalmente por SPSA jugando partidas cabeza a cabeza con
`tk-arena-cli`. Ver `docs/plans/fase-2.md` §Step 9b para el plan completo y
`docs/adr/` (ADR 0012) para las decisiones de diseño de la evaluación.

## Instalación

```
cd python/tuning
uv sync
uv run pytest -q
```

Dependencias: `numpy` (álgebra vectorizada) y `scipy` (`scipy.optimize.minimize`
con L-BFGS-B, `minimize_scalar` para `K`). **No se usa `pandas`**: el CSV de
`tk-tools dataset` es puramente numérico, con cabecera fija y como mucho
unas pocas decenas de miles de filas — no hace falta ni el índice ni el
álgebra de `pandas` para eso, así que se lee con el módulo `csv` estándar y
se pasa a `numpy` directamente, evitando una dependencia pesada más en el
árbol (mismo criterio que ya sigue `python/alphazero-bridge`).

## Ficheros

- `weights_io.py`: lee y escribe el formato plano `key: value` que usa
  `crates/tk-eval/src/weights.rs` (`Weights::from_yaml` / `to_yaml`). No es
  YAML real (no hay anidamiento, listas, etc.), así que este módulo replica
  esa gramática concreta en vez de tirar de un parser YAML de verdad.
- `synthetic.py`: generador de un CSV sintético con la misma cabecera que
  `tk-tools dataset` (`game,ply,result,margin,static_eval,search_score,
  kazan,row_stones,tuzdik_pit_1..9,parity,mobility,atsyrau,transit,big_pit`),
  a partir de unos pesos y una `K` de sigmoide conocidos más ruido. Solo se
  usa en los tests (para comprobar que `texel.py` recupera esos pesos) y
  como demo manual; no forma parte del pipeline de ajuste real.
- `texel.py`: el ajuste Texel. Ver su docstring para el algoritmo completo.
  Uso:

  ```
  uv run python texel.py --csv experiments/corpus/algo.csv --out mi-sufijo
  # escribe experiments/configs/eval-texel-mi-sufijo.yaml
  ```

  `--base-weights` (por defecto `experiments/configs/eval-default.yaml`) da
  el punto de partida del ajuste y, sobre todo, los 3 umbrales enteros
  (`atsyrau_threshold`, `transit_pits`, `big_pit_threshold`) que este script
  **nunca** optimiza (D5: no son pesos lineales, definen cómo se calculan
  los rasgos `atsyrau`/`transit`/`big_pit`, y se barren aparte). `kazan`
  tampoco se optimiza: se deja fijo a 100, la escala de la evaluación.

- `spsa.py`: implementación de SPSA clásico (Spall 1998) sobre partidas
  `tk-arena-cli match` cabeza a cabeza (θ⁺ contra θ⁻), con la variante que
  usan los tuners SPSA de motores de ajedrez (p. ej. fishtest de
  Stockfish): en vez de evaluar un objetivo absoluto en θ⁺ y θ⁻ por
  separado, se enfrentan directamente y se usa el resultado relativo como
  proxy del gradiente. Uso (una iteración real tarda lo que tarde
  `tk-arena-cli match` con `--pairs-per-iter` pares a `--nodes` nodos por
  jugada, multiplicado por `--iterations`):

  ```
  uv run python spsa.py --start-weights experiments/configs/eval-texel-mi-sufijo.yaml \
      --iterations 200 --pairs-per-iter 300 --nodes 20000 --threads 6 --out mi-sufijo
  # escribe experiments/configs/eval-spsa-mi-sufijo.yaml
  # y experiments/results/spsa-mi-sufijo-trace.csv (traza de convergencia)
  ```

  `--threads` (opcional, por defecto todos los núcleos disponibles) se
  reenvía a `tk-arena-cli match` (`spsa.py:169`) para no competir con otros
  procesos en la misma máquina.

  **Se ejecutó de verdad sobre los pesos Texel del Paso 9b** (commit
  `9a6f943`, 40 iteraciones × 150 pares, `--nodes 20000 --threads 6`):
  resultado negativo — con las constantes de ganancia por defecto
  (`a=2.0, c=10.0`), el paso efectivo por iteración fue demasiado pequeño
  frente al ruido de una partida cabeza a cabeza a 150 pares, y el candidato
  final resultó idéntico a los pesos de partida tras redondear. No se toca
  `Weights::default()`. `tests/test_spsa.py` cubre la regla de actualización
  y los calendarios de `a_k`/`c_k` con un `run_match` simulado, no con un
  subproceso real. Las constantes de paso (`a`, `c`, `alpha=0.602`,
  `gamma=0.101`) están documentadas en el docstring del módulo — los
  exponentes son los recomendados por Spall, pero `a` y `c` son solo un
  orden de magnitud plausible relativo a la escala de `Weights::default()`
  y, según este resultado, demasiado conservadoras: necesitan ajuste real
  contra SPRT/Elo antes de otra tanda. Detalle completo en
  `experiments/ELO.md` §"Paso 9b — SPSA sobre los pesos Texel" y ADR 0012,
  addendum 2026-09-15.

## Limitación conocida: barrido de umbrales (`--grid-*`)

`texel.py` acepta `--grid-atsyrau-threshold`, `--grid-big-pit-threshold` y
`--grid-transit-pits`, pero **no hacen un barrido real sobre un único CSV**:
las columnas `atsyrau`, `transit` y `big_pit` del CSV ya vienen calculadas
por `tk-tools dataset` con un umbral fijo (son rasgos derivados del tablero,
no estado crudo — D5), así que no hay forma de recalcularlas para otro
umbral sin volver a generar el dataset. Pasar cualquiera de estos flags hace
que el script imprima esta misma explicación por `stderr` y termine con
código 2, en vez de fingir un barrido reutilizando las mismas columnas bajo
una etiqueta de umbral distinta. Para barrer de verdad:

1. Para cada combinación candidata de umbrales, regenerar el CSV:
   `tk-tools dataset --tkn <partidas.tkn> --out <csv-N> --atsyrau-threshold N ...`
2. Ejecutar `texel.py --csv <csv-N> --out <sufijo-N>` una vez por CSV.
3. Comparar a mano la log-loss final que imprime cada ejecución.

## Tests

`uv run pytest -q` desde este directorio. Cubren:

- `test_weights_io.py`: ida y vuelta del formato de pesos (tipos `int`,
  claves desconocidas o valores fuera de rango rechazados, comentarios y
  líneas en blanco ignorados, y que el `eval-default.yaml` real del
  repositorio se parsea igual que en Rust).
- `test_texel.py`: sobre un CSV sintético de `synthetic.py`, que `fit_k`
  recupera el orden de magnitud correcto de `K`, que `fit_weights` recupera
  los pesos usados para generar los datos dentro de una tolerancia amplia
  (es un ajuste con ruido, no una solución exacta), que el YAML de salida
  tiene el formato esperado y deja los umbrales intactos, y que los flags
  `--grid-*` rechazan ejecutar en vez de fingir un barrido.
- `test_spsa.py`: la regla de actualización SPSA y los calendarios de
  ganancia, más una prueba de convergencia sobre un objetivo cuadrático
  sintético (sin subprocesos, ver el docstring del test para las
  constantes usadas y por qué no son las del CLI real).
