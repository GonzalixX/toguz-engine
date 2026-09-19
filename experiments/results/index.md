# Índice de `experiments/results/`

Un fichero por corrida de `tk-arena-cli` (o de otra herramienta de medición del
proyecto), en bruto, tal como los escribió la herramienta. Este índice no
sustituye a `experiments/ELO.md` ni a `experiments/az-training.md`: ahí está
la interpretación y la decisión; aquí solo la localización de cada fichero
crudo, para no tener que abrir 129 JSON a mano para saber qué hay dentro.

## Esquema de los ficheros JSON de `tk-arena-cli`

La inmensa mayoría de los ficheros son la salida directa de `tk-arena-cli
match|round-robin|gauntlet --out <nombre>`, con esta forma (deducida de
`fase2-ladder-d2-vs-d1.json`, `2026-09-17_fase5-paso7-az-vs-abnnue.json` y
`2026-09-18_fase6-cierre-gauntlet-campeon-vs-panel.json`):

```jsonc
{
  "version": 1,
  "config": {
    "tournament": "match",        // "match" | "round-robin" | "gauntlet"
    "agents": ["az:net=…", "ab-nnue:nnue=…"],  // orden = A, B (match); challenger primero (gauntlet)
    "ruleset": "kazakh",
    "time_control": "movetime=100",            // o "nodes=…", "depth=…", "clock=<base>+<inc>", "unlimited"
    "pairs": 400,                              // pares pedidos (tope si hay --sprt)
    "opening_plies": 4,
    "seed": 501,
    "threads": 10,
    "sprt": { "elo0": 0, "elo1": 20, "alpha": 0.05, "beta": 0.05, "min_pairs": 200 },  // o null si no hubo --sprt
    "event": "tk-arena"
  },
  "matches": [                    // un elemento en "match", uno por rival en "gauntlet", uno por par en "round-robin"
    {
      "a": "az:net=…", "b": "ab-nnue:nnue=…",
      "pairs": 400, "games": 800,
      "pentanomial": [3, 0, 68, 10, 419],       // [--,--,=,-,+ ] desde la perspectiva de A, por par
      "wins": 916, "draws": 10, "losses": 74,
      "score": 0.92, "elo": 426.6, "elo_ci95": [390.8, 470.1], "elo_infinite": false,
      "forfeits": { "a": {"illegal-move": 0, "timeout": 0, "crash": 0}, "b": {...} },
      "sprt": { "llr": 3.32, "lower": -2.9, "upper": 2.9, "decision": "H1" },  // o null sin --sprt
      "nodes": 2564644, "elapsed_s": 469.9, "games_per_s": 1.7
    }
  ],
  "games_file": "…",   // ruta al .tkn con las partidas, si se pidió
  "elapsed_s": 469.9,
  "games_per_s": 1.7
}
```

Tres ficheros no siguen este esquema porque no salen de `tk-arena-cli`:

- `fase2-bestemshi-solve.json`: salida de `tk-tools solve` (búsqueda
  retrógrada exhaustiva, no arena).
- `2026-09-18_fase7-B0-diagnostico.json`: salida de `python/az/diagnose.py`
  (estadística de un dataset de autojuego, no una partida).
- `spsa-paso9b-trace.csv`: traza de `python/tuning` (SPSA), no JSON.

Y `manual/` tiene informes en prosa (`.md`), una notación de partida (`.tkn`)
y metadatos de sesión (`.session.json`) de partidas jugadas a mano por Gonza
contra rivales externos sin protocolo TKP — no hay arena de por medio.

## Convención de nombres

Dos estilos conviven:

- **Con fecha, `YYYY-MM-DD_tema`** (p. ej.
  `2026-09-18_fase7-F-earlystop-clock.json`): el grueso de las mediciones
  desde la Fase 6 en adelante, y todo `manual/`. **Es la convención
  recomendada para ficheros nuevos**: ordena cronológicamente en un listado
  de directorio y no obliga a acordarse de en qué fase se generó algo para
  encontrarlo.
- **Sin fecha, `faseN-*` o `az-genN-vs-abnnue`** (p. ej.
  `fase2-sprt-mtdf.json`, `az-gen7-vs-abnnue.json`): el grueso de las Fases 1,
  2 y de la campaña de autojuego de la Fase 5. Se mantienen tal cual están
  (no se renombran ficheros ya citados por ruta exacta en `experiments/ELO.md`
  o `experiments/az-training.md`), pero no es el estilo a imitar en ficheros
  nuevos.

## Cómo leer la columna "Dónde se interpreta"

Se obtuvo con `grep` de la ruta `experiments/results/<fichero>` (con
expansión de patrones `{a,b,c}` y `{1..8}` cuando el documento cita varios
ficheros de una vez) sobre `experiments/ELO.md`, `experiments/az-training.md`,
`docs/plans/*.md` y `docs/adr/*.md`. Cuando el documento se refiere al
resultado por ronda o por sección en vez de por ruta literal (frecuente en
`experiments/az-training.md`, que narra por ronda), se anota la ronda o
sección entre paréntesis en vez de dejarlo como "sin cita". `sin cita en la
documentación` significa exactamente eso: el fichero existe en disco pero
ningún documento del proyecto lo señala por nombre ni por contenido — no que
no haya pasado nada con él.

## Índice completo

| Fichero | Qué mide | Dónde se interpreta |
| --- | --- | --- |
| `2026-09-14_fase2-criterio5-kazakh-100ms.json` | Match `ab:hash=16` vs `tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=…/training_steps_4800.ckpt,Rules=kazakh,timeout=15000`. Reglamento kazakh, `--tc movetime=100`, 200 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-14_fase2-criterio5-kazakh-500ms.json` | Match `ab:hash=16` vs `tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=…/training_steps_4800.ckpt,Rules=kazakh,timeout=15000`. Reglamento kazakh, `--tc movetime=500`, 200 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-15_paso4-tb-probe-vs-control-confirmacion.json` | Match `ab:tb=experiments/tablebases/bestemshi` vs `ab`. Reglamento bestemshi, `--tc nodes=20000`, 2000 pares, `--opening-plies 4`, SPRT [0, 5] (min 200 pares). | `experiments/ELO.md` |
| `2026-09-15_paso4-tb-probe-vs-control.json` | Match `ab` vs `ab:tb=experiments/tablebases/bestemshi`. Reglamento bestemshi, `--tc nodes=20000`, 2000 pares, `--opening-plies 4`, SPRT [0, 5] (min 200 pares). | `experiments/ELO.md` |
| `2026-09-16_paso7-ab-nnue-vs-ab-classic-confirmacion.json` | Match `ab-nnue:nnue=…/nnue-v3.safetensors` vs `ab-classic`. Reglamento kazakh, `--tc nodes=5000`, 2000 pares, `--opening-plies 4`, SPRT [0, 20] (min 200 pares). | `experiments/ELO.md` |
| `2026-09-16_paso7-ab-nnue-vs-ab-classic.json` | Match `ab-classic` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc nodes=5000`, 2000 pares, `--opening-plies 4`, SPRT [0, 20] (min 200 pares). | `experiments/ELO.md` |
| `2026-09-17_az-e30-vs-e12.json` | Match `az:net=…/az-v3rm-sims64-e30.onnx` vs `az:net=…/az-v3rm-sims64.onnx`. Reglamento kazakh, `--tc movetime=100`, 24 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 8) |
| `2026-09-17_az-sims128-vs-sims64-36pares.json` | Match `az:net=…/az-v3rm-sims128.onnx` vs `az:net=…/az-v3rm-sims64.onnx`. Reglamento kazakh, `--tc movetime=100`, 36 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 6) |
| `2026-09-17_az-sims64-vs-abnnue-1000ms.json` | Match `az:net=…/az-v3rm-sims64.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=1000`, 12 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 9) |
| `2026-09-17_az-sims64-vs-abnnue-100ms.json` | Match `az:net=…/az-v3rm-sims64.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 24 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 9) |
| `2026-09-17_curva-gen7-movetime-100.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 60 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 15) |
| `2026-09-17_curva-gen7-movetime-1000.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=1000`, 24 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 15) |
| `2026-09-17_curva-gen7-movetime-2000.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=2000`, 16 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 15) |
| `2026-09-17_curva-gen7-movetime-250.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=250`, 40 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 15) |
| `2026-09-17_curva-gen7-movetime-50.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=50`, 60 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 15) |
| `2026-09-17_curva-gen7-movetime-500.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=500`, 32 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 15) |
| `2026-09-17_curva-gen7-nodes-20000.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc nodes=20000`, 24 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 15) |
| `2026-09-17_curva-gen7-nodes-5000.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc nodes=5000`, 40 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 15) |
| `2026-09-17_duelo-externo-1000ms.json` | Match `az:net=…/az-gen7.onnx` vs `tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=…/training_steps_4800.ckpt,Rules=kazakh,timeout=30000`. Reglamento kazakh, `--tc movetime=1000`, 8 pares, `--opening-plies 4`. | `experiments/ELO.md` ("Duelo de la red campeona contra todo el panel") |
| `2026-09-17_duelo-externo-100ms.json` | Match `az:net=…/az-gen7.onnx` vs `tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=…/training_steps_4800.ckpt,Rules=kazakh,timeout=30000`. Reglamento kazakh, `--tc movetime=100`, 8 pares, `--opening-plies 4`. | `experiments/ELO.md` ("Duelo de la red campeona contra todo el panel") |
| `2026-09-17_duelo-externo-500ms.json` | Match `az:net=…/az-gen7.onnx` vs `tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=…/training_steps_4800.ckpt,Rules=kazakh,timeout=30000`. Reglamento kazakh, `--tc movetime=500`, 8 pares, `--opening-plies 4`. | `experiments/ELO.md` ("Duelo de la red campeona contra todo el panel") |
| `2026-09-17_duelo-gauntlet-1000ms.json` | Gauntlet `az:net=…/az-gen7.onnx` (challenger) vs `uct`, `ab-classic`, `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=1000`, 12 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-17_duelo-gauntlet-100ms.json` | Gauntlet `az:net=…/az-gen7.onnx` (challenger) vs `random`, `greedy-capture`, `greedy-eval`, `uct`, `ab-classic`, `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 24 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-17_duelo-gauntlet-500ms.json` | Gauntlet `az:net=…/az-gen7.onnx` (challenger) vs `greedy-eval`, `uct`, `ab-classic`, `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=500`, 16 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-17_duelo-uct-1000ms-gracia.json` | Match `az:net=…/az-gen7.onnx` vs `uct`. Reglamento kazakh, `--tc movetime=1000+3000`, 8 pares, `--opening-plies 4`. | `experiments/ELO.md` ("Duelo de la red campeona contra todo el panel") |
| `2026-09-17_fase5-paso7-abnnue-vs-az-confirmacion.json` | Match `ab-nnue:nnue=…/nnue-v3.safetensors` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc movetime=100`, 400 pares, `--opening-plies 4`, SPRT [0, 20] (min 200 pares). | `experiments/ELO.md` |
| `2026-09-17_fase5-paso7-az-vs-abnnue.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 400 pares, `--opening-plies 4`, SPRT [0, 20] (min 200 pares). | `experiments/ELO.md` |
| `2026-09-17_fase6-paso1-med1-az-book-fixed-vs-az-nobook.json` | Match `az:net=…/az-gen7.onnx,book=…/kazakh-az-gen7-book-fixed.tkb` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc movetime=100`, 2000 pares, `--opening-plies 0`, SPRT [0, 5] (min 200 pares). | `experiments/ELO.md` |
| `2026-09-17_fase6-paso1-med1-az-nobook-vs-az-book-fixed-confirmacion.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen7.onnx,book=…/kazakh-az-gen7-book-fixed.tkb`. Reglamento kazakh, `--tc movetime=100`, 2000 pares, `--opening-plies 0`, SPRT [0, 5] (min 200 pares). | `experiments/ELO.md` |
| `2026-09-17_fase6-paso1_tkp-vs-az-inproc-t2-clean.json` | Match `tkp:cmd=./target/release/tk-engine,NetFile=…/az-gen7.onnx,Ruleset=kazakh` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc movetime=100`, 150 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-17_fase6-paso1_tkp-vs-az-inproc-t4.json` | Match `tkp:cmd=./target/release/tk-engine,NetFile=…/az-gen7.onnx,Ruleset=kazakh` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc movetime=100`, 200 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-17_fase6-paso1_tkp-vs-az-inproc.json` | Match `tkp:cmd=./target/release/tk-engine,NetFile=…/az-gen7.onnx,Ruleset=kazakh` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc movetime=100`, 300 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-17_fase6-paso2-manager-adaptive-ab-vs-ab-depth8.json` | Match `ab` vs `ab:depth=8`. Reglamento kazakh, `--tc clock=3000+30`, 400 pares, `--opening-plies 4`, SPRT [0, 5] (min 200 pares). | `experiments/ELO.md` |
| `2026-09-17_fase6-paso2-manager-direct-adaptive-vs-trivial-ab.json` | Match `ab` vs `ab`. Reglamento kazakh, `--tc clock=8000+80,manager=adaptive:trivial`, 400 pares, `--opening-plies 4`, SPRT [0, 5] (min 200 pares). | `experiments/ELO.md` |
| `2026-09-17_fase6-paso2-manager-trivial-ab-vs-ab-depth8.json` | Match `ab` vs `ab:depth=8`. Reglamento kazakh, `--tc clock=3000+30,manager=trivial`, 400 pares, `--opening-plies 4`, SPRT [0, 5] (min 200 pares). | `experiments/ELO.md` |
| `2026-09-17_fase6-paso3e-az-tb-vs-az-noctrl-movetime100.json` | Match `az:net=…/az-gen7.onnx,tb=experiments/tablebases/kazakh` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc movetime=100`, 400 pares, `--opening-plies 4`, SPRT [0, 5] (min 200 pares). | `experiments/ELO.md` |
| `2026-09-17_fase6-paso3e-az-tb-vs-az-noctrl-nodes1000.json` | Match `az:net=…/az-gen7.onnx,tb=experiments/tablebases/kazakh` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc nodes=1000`, 400 pares, `--opening-plies 4`, SPRT [0, 5] (min 200 pares). | `experiments/ELO.md` |
| `2026-09-17_fase6-paso4-az-book-vs-az-nobook.json` | Match `az:net=…/az-gen7.onnx,book=…/kazakh-az-gen7-book.tkb` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc movetime=100`, 2000 pares, `--opening-plies 0`, SPRT [0, 5] (min 200 pares). | `experiments/ELO.md` |
| `2026-09-17_fase6-paso4-az-nobook-vs-az-book-confirmacion.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen7.onnx,book=…/kazakh-az-gen7-book.tkb`. Reglamento kazakh, `--tc movetime=100`, 2000 pares, `--opening-plies 0`, SPRT [0, 5] (min 200 pares). | `experiments/ELO.md` |
| `2026-09-17_final-gen13-vs-gen7.json` | Match `az:net=…/az-gen13.onnx` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc movetime=100`, 60 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 14) |
| `2026-09-17_playoff-az-gen11-replay-vs-abnnue.json` | Match `az:net=…/az-gen11-replay.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 60 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 12) |
| `2026-09-17_playoff-az-gen11-vs-abnnue.json` | Match `az:net=…/az-gen11.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 60 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 12) |
| `2026-09-17_playoff-az-gen13-vs-abnnue.json` | Match `az:net=…/az-gen13.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 60 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 14) |
| `2026-09-17_playoff-az-gen6-vs-abnnue.json` | Match `az:net=…/az-gen6.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 60 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 12) |
| `2026-09-17_playoff-az-gen7-vs-abnnue.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 60 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 12) |
| `2026-09-17_replay-vs-control.json` | Match `az:net=…/az-gen11-replay.onnx` vs `az:net=…/az-gen11.onnx`. Reglamento kazakh, `--tc movetime=100`, 60 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 11) |
| `2026-09-18_fase6-cierre-ancla-externa.json` | Match `az:net=…/az-gen7.onnx,tb=experiments/tablebases/kazakh,book=…/kazakh-az-gen7-book-fixed.tkb` vs `tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=…/training_steps_4800.ckpt,Rules=kazakh,timeout=30000`. Reglamento kazakh, `--tc movetime=100`, 30 pares, `--opening-plies 0`. | `experiments/ELO.md` |
| `2026-09-18_fase6-cierre-gauntlet-campeon-vs-panel.json` | Gauntlet `az:net=…/az-gen7.onnx,tb=experiments/tablebases/kazakh,book=…/kazakh-az-gen7-book-fixed.tkb` (challenger) vs `az:net=…/az-gen7.onnx`, `ab-nnue:nnue=…/nnue-v3.safetensors`, `ab-classic`, `uct`, `greedy-eval`, `greedy-capture`, `random`. Reglamento kazakh, `--tc movetime=100`, 300 pares, `--opening-plies 0`, SPRT [0, 20] (min 200 pares). | `experiments/ELO.md` |
| `2026-09-18_fase7-A0-calibracion.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc nodes=1000`, 100 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-18_fase7-A1-aa-nodes1000-k1.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc nodes=1000`, 400 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-18_fase7-A1-aa-nodes1000-k2.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc nodes=1000`, 400 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-18_fase7-A1-aa-nodes1000-k3.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc nodes=1000`, 400 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-18_fase7-A1-aa-nodes1000-k4.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc nodes=1000`, 400 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-18_fase7-A2-aa-sprt.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc nodes=1000`, 600 pares, `--opening-plies 4`, SPRT [0, 20] (min 100 pares). | `experiments/ELO.md` |
| `2026-09-18_fase7-A3b-sims64-vs-56.json` | Match `az:net=…/az-gen7.onnx,simulations=64` vs `az:net=…/az-gen7.onnx,simulations=56`. Reglamento kazakh, `--tc unlimited`, 600 pares, `--opening-plies 4`, SPRT [0, 20] (min 100 pares). | `experiments/ELO.md` |
| `2026-09-18_fase7-A4-aa-movetime100.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc movetime=100`, 400 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-18_fase7-A5-plies4.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen11.onnx`. Reglamento kazakh, `--tc nodes=1000`, 250 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-18_fase7-A5-plies6.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen11.onnx`. Reglamento kazakh, `--tc nodes=1000`, 250 pares, `--opening-plies 6`. | `experiments/ELO.md` |
| `2026-09-18_fase7-A5-plies8.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen11.onnx`. Reglamento kazakh, `--tc nodes=1000`, 250 pares, `--opening-plies 8`. | `experiments/ELO.md` |
| `2026-09-18_fase7-B0-diagnostico.json` | Diagnóstico offline de `python/az/diagnose.py` sobre el dataset `selfplay-p7b.tkds` (2.165.446 registros): entropía y soporte del objetivo de política, y porcentaje de saturación a one-hot, total y por tramo de partida. No lanza ninguna partida. | `experiments/ELO.md` |
| `2026-09-18_fase7-B1a-cscale0.5.json` | Match `az:net=…/az-gen7.onnx,c_scale=0.5` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc nodes=1000`, 600 pares, `--opening-plies 8`, SPRT [0, 20] (min 100 pares). | `experiments/ELO.md` |
| `2026-09-18_fase7-B1b-cscale2.0.json` | Match `az:net=…/az-gen7.onnx,c_scale=2.0` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc nodes=1000`, 600 pares, `--opening-plies 8`, SPRT [0, 20] (min 100 pares). | `experiments/ELO.md` |
| `2026-09-18_fase7-B2-normaliseq.json` | Match `az:net=…/az-gen7.onnx,normalise_q=true` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc nodes=1000`, 600 pares, `--opening-plies 8`, SPRT [0, 20] (min 100 pares). | `experiments/ELO.md` |
| `2026-09-18_fase7-B3a-long-vs-base.json` | Match `az:net=…/az-p7b-long.onnx` vs `az:net=…/az-p7b-base.onnx`. Reglamento kazakh, `--tc nodes=1000`, 600 pares, `--opening-plies 8`, SPRT [0, 20] (min 100 pares). | `experiments/ELO.md` |
| `2026-09-18_fase7-B3b-long-vs-gen7.json` | Match `az:net=…/az-p7b-long.onnx` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc nodes=1000`, 600 pares, `--opening-plies 8`, SPRT [0, 20] (min 100 pares). | `experiments/ELO.md` |
| `2026-09-18_fase7-D-gen1-vs-campeona.json` | Match `az:net=…/az-p7-gen1.onnx` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc nodes=1000`, 600 pares, `--opening-plies 8`, SPRT [0, 20] (min 100 pares). | `experiments/ELO.md` |
| `2026-09-18_fase7-D-gen2-vs-campeona.json` | Match `az:net=…/az-p7-gen2.onnx` vs `az:net=…/az-p7-gen1.onnx`. Reglamento kazakh, `--tc nodes=1000`, 600 pares, `--opening-plies 8`, SPRT [0, 20] (min 100 pares). | `experiments/ELO.md` |
| `2026-09-18_fase7-D-gen3-vs-campeona.json` | Match `az:net=…/az-p7-gen3.onnx` vs `az:net=…/az-p7-gen2.onnx`. Reglamento kazakh, `--tc nodes=1000`, 600 pares, `--opening-plies 8`, SPRT [0, 20] (min 100 pares). | `experiments/ELO.md` |
| `2026-09-18_fase7-D-gen4-vs-campeona.json` | Match `az:net=…/az-p7-gen4.onnx` vs `az:net=…/az-p7-gen3.onnx`. Reglamento kazakh, `--tc nodes=1000`, 600 pares, `--opening-plies 8`, SPRT [0, 20] (min 100 pares). | `experiments/ELO.md` |
| `2026-09-18_fase7-D-gen5-vs-campeona.json` | Match `az:net=…/az-p7-gen5.onnx` vs `az:net=…/az-p7-gen4.onnx`. Reglamento kazakh, `--tc nodes=1000`, 600 pares, `--opening-plies 8`, SPRT [0, 20] (min 100 pares). | `experiments/ELO.md` |
| `2026-09-18_fase7-D-gen6-vs-campeona.json` | Match `az:net=…/az-p7-gen6.onnx` vs `az:net=…/az-p7-gen4.onnx`. Reglamento kazakh, `--tc nodes=1000`, 600 pares, `--opening-plies 8`, SPRT [0, 20] (min 100 pares). | `experiments/ELO.md` |
| `2026-09-18_fase7-D-gen7-vs-campeona.json` | Match `az:net=…/az-p7-gen7.onnx` vs `az:net=…/az-p7-gen6.onnx`. Reglamento kazakh, `--tc nodes=1000`, 600 pares, `--opening-plies 8`, SPRT [0, 20] (min 100 pares). | `experiments/ELO.md` |
| `2026-09-18_fase7-D-gen8-vs-campeona.json` | Match `az:net=…/az-p7-gen8.onnx` vs `az:net=…/az-p7-gen6.onnx`. Reglamento kazakh, `--tc nodes=1000`, 600 pares, `--opening-plies 8`, SPRT [0, 20] (min 100 pares). | `experiments/ELO.md` |
| `2026-09-18_fase7-E1-gen6-vs-gen7.json` | Match `az:net=…/az-p7-gen6.onnx` vs `az:net=…/az-gen7.onnx`. Reglamento kazakh, `--tc movetime=100`, 600 pares, `--opening-plies 8`. | `experiments/ELO.md` |
| `2026-09-18_fase7-E2-gen6-vs-abnnue.json` | Match `az:net=…/az-p7-gen6.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 600 pares, `--opening-plies 8`. | `experiments/ELO.md` |
| `2026-09-18_fase7-E3-normaliseq.json` | Match `az:net=…/az-p7-gen6.onnx,normalise_q=true` vs `az:net=…/az-p7-gen6.onnx`. Reglamento kazakh, `--tc movetime=100`, 600 pares, `--opening-plies 8`. | `experiments/ELO.md` |
| `2026-09-18_fase7-F-earlystop-clock.json` | Match `az:net=…/az-p7-gen6.onnx,early_stop_rounds=3` vs `az:net=…/az-p7-gen6.onnx`. Reglamento kazakh, `--tc clock=10000+100`, 600 pares, `--opening-plies 8`, SPRT [0, 20] (min 100 pares). | `experiments/ELO.md` |
| `2026-09-19_roadmap-1.6-paso0_adaptive-vs-trivial-clock60000.json` | Match `az:net=…/az-p7-gen6.onnx` vs sí misma, `manager=adaptive:trivial` (A = adaptativo, B = trivial), ítem 1.6 Paso 0 de la hoja de ruta a un control largo. Reglamento kazakh, `--tc clock=60000+600`, 200 pares, `--opening-plies 8`, SPRT [0, 5] (min 100 pares, sin decisión). | `experiments/ELO.md` |
| `2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t1.json` | Match `tkp:cmd=./target/release/tk-engine,NetFile=…/az-gen7.onnx,Ruleset=kazakh` vs `az:net=…/az-gen7.onnx`, `--threads 1` (réplica decisiva del ítem 2.1 de la hoja de ruta, sin contención de CPU posible en principio). Reglamento kazakh, `--tc movetime=100`, 150 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t2.json` | Match `tkp:cmd=./target/release/tk-engine,NetFile=…/az-gen7.onnx,Ruleset=kazakh` vs `az:net=…/az-gen7.onnx`, `--threads 2` (réplica de la medición de Fase 6 que dio `+62,0` Elo). Reglamento kazakh, `--tc movetime=100`, 150 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `az-gen10-vs-abnnue.json` | Match `az:net=…/az-gen10.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 32 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 10 si gen 4-11 / Ronda 13 si gen 12-15, plantilla `az-genN-vs-abnnue.json`) |
| `az-gen11-vs-abnnue.json` | Match `az:net=…/az-gen11.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 32 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 10 si gen 4-11 / Ronda 13 si gen 12-15, plantilla `az-genN-vs-abnnue.json`) |
| `az-gen12-vs-abnnue.json` | Match `az:net=…/az-gen12.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 32 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 13, plantilla `az-genN-vs-abnnue.json`; y cita explícita en "La campaña de un vistazo", nota de coincidencia con gen8) |
| `az-gen13-vs-abnnue.json` | Match `az:net=…/az-gen13.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 32 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 10 si gen 4-11 / Ronda 13 si gen 12-15, plantilla `az-genN-vs-abnnue.json`) |
| `az-gen14-vs-abnnue.json` | Match `az:net=…/az-gen14.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 32 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 10 si gen 4-11 / Ronda 13 si gen 12-15, plantilla `az-genN-vs-abnnue.json`) |
| `az-gen15-vs-abnnue.json` | Match `az:net=…/az-gen15.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 32 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 10 si gen 4-11 / Ronda 13 si gen 12-15, plantilla `az-genN-vs-abnnue.json`) |
| `az-gen4-vs-abnnue.json` | Match `az:net=…/az-gen4.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 32 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 10 si gen 4-11 / Ronda 13 si gen 12-15, plantilla `az-genN-vs-abnnue.json`) |
| `az-gen5-vs-abnnue.json` | Match `az:net=…/az-gen5.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 32 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 10 si gen 4-11 / Ronda 13 si gen 12-15, plantilla `az-genN-vs-abnnue.json`) |
| `az-gen6-vs-abnnue.json` | Match `az:net=…/az-gen6.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 32 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 10 si gen 4-11 / Ronda 13 si gen 12-15, plantilla `az-genN-vs-abnnue.json`) |
| `az-gen7-vs-abnnue.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 32 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 10 si gen 4-11 / Ronda 13 si gen 12-15, plantilla `az-genN-vs-abnnue.json`) |
| `az-gen8-vs-abnnue.json` | Match `az:net=…/az-gen8.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 32 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 10, plantilla `az-genN-vs-abnnue.json`; y cita explícita en "La campaña de un vistazo", nota de coincidencia con gen12) |
| `az-gen9-vs-abnnue.json` | Match `az:net=…/az-gen9.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. Reglamento kazakh, `--tc movetime=100`, 32 pares, `--opening-plies 4`. | `experiments/az-training.md` (Ronda 10 si gen 4-11 / Ronda 13 si gen 12-15, plantilla `az-genN-vs-abnnue.json`) |
| `fase1-10k-random.json` | Match `random` vs `random`. Reglamento kazakh, `--tc depth=1`, 5000 pares, `--opening-plies 4`. | `docs/plans/fase-1.md` |
| `fase1-greedy-capture-vs-random.json` | Match `greedy-capture` vs `random`. Reglamento kazakh, `--tc depth=1`, 2000 pares, `--opening-plies 4`. | `docs/plans/fase-1.md`, `experiments/ELO.md` |
| `fase1-round-robin.json` | Round-robin entre `random`, `greedy-capture`, `greedy-eval`. Reglamento kazakh, `--tc depth=1`, 1000 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `fase1-sprt-greedy-capture-vs-random.json` | Match `greedy-capture` vs `random`. Reglamento kazakh, `--tc depth=1`, 2000 pares, `--opening-plies 4`, SPRT [0, 5] (sin mínimo de pares fijado). | `docs/plans/fase-1.md` |
| `fase2-ab-d4-vs-greedy-eval.json` | Match `ab:hash=16` vs `greedy-eval`. Reglamento kazakh, `--tc depth=4`, 1000 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `fase2-bestemshi-solve.json` | Resolución retrógrada de Bestemshi con `tk-tools solve` (búsqueda exhaustiva de referencia, no arena): tablero 5,5,5,5,5/5,5,5,5,5, `hash=1024`, valor 155 (1,55 piedras), profundidad 31, sin resolver del todo (`solved: false`). | `docs/plans/fase-2.md` |
| `fase2-eval-tuzdik-arena-1000.json` | Match `ab:hash=16,eval=…/eval-tuzdik-arena.yaml` vs `ab:hash=16`. Reglamento kazakh, `--tc nodes=20000`, 1000 pares, `--opening-plies 4`. | `docs/adr/0010-arena-emparejamiento-y-estadistica.md`, `experiments/ELO.md` |
| `fase2-ladder-d2-vs-d1.json` | Match `ab:hash=16,depth=2` vs `ab:hash=16,depth=1`. Reglamento kazakh, `--tc unlimited`, 500 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `fase2-ladder-d3-vs-d2.json` | Match `ab:hash=16,depth=3` vs `ab:hash=16,depth=2`. Reglamento kazakh, `--tc unlimited`, 500 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `fase2-ladder-d4-vs-d3.json` | Match `ab:hash=16,depth=4` vs `ab:hash=16,depth=3`. Reglamento kazakh, `--tc unlimited`, 500 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `fase2-ladder-d5-vs-d4.json` | Match `ab:hash=16,depth=5` vs `ab:hash=16,depth=4`. Reglamento kazakh, `--tc unlimited`, 500 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `fase2-ladder-d6-vs-d5.json` | Match `ab:hash=16,depth=6` vs `ab:hash=16,depth=5`. Reglamento kazakh, `--tc unlimited`, 500 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `fase2-ladder-d7-vs-d6.json` | Match `ab:hash=16,depth=7` vs `ab:hash=16,depth=6`. Reglamento kazakh, `--tc unlimited`, 500 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `fase2-ladder-d8-vs-d7.json` | Match `ab:hash=16,depth=8` vs `ab:hash=16,depth=7`. Reglamento kazakh, `--tc unlimited`, 500 pares, `--opening-plies 4`. | `experiments/ELO.md` |
| `fase2-sprt-eval-mobility.json` | Match `ab:hash=16` vs `ab:hash=16,eval=…/eval-no-mobility.yaml`. Reglamento kazakh, `--tc nodes=20000`, 20000 pares, `--opening-plies 4`, SPRT [0, 5] (sin mínimo de pares fijado). | `experiments/ELO.md` |
| `fase2-sprt-eval-parity.json` | Match `ab:hash=16` vs `ab:hash=16,eval=…/eval-no-parity.yaml`. Reglamento kazakh, `--tc nodes=20000`, 20000 pares, `--opening-plies 4`, SPRT [0, 5] (sin mínimo de pares fijado). | `experiments/ELO.md` |
| `fase2-sprt-eval-tuzdik-arena.json` | Match `ab:hash=16,eval=…/eval-tuzdik-arena.yaml` vs `ab:hash=16`. Reglamento kazakh, `--tc nodes=20000`, 20000 pares, `--opening-plies 4`, SPRT [0, 5] (sin mínimo de pares fijado). | `experiments/ELO.md` |
| `fase2-sprt-eval-tuzdik-desempate.json` | Match `ab:hash=16,eval=…/eval-tuzdik-arena.yaml` vs `ab:hash=16,eval=…/eval-tuzdik-uniform.yaml`. Reglamento kazakh, `--tc nodes=20000`, 20000 pares, `--opening-plies 4`, SPRT [0, 5] (sin mínimo de pares fijado). | `experiments/ELO.md` |
| `fase2-sprt-eval-tuzdik-uniform.json` | Match `ab:hash=16,eval=…/eval-tuzdik-uniform.yaml` vs `ab:hash=16`. Reglamento kazakh, `--tc nodes=20000`, 20000 pares, `--opening-plies 4`, SPRT [0, 5] (sin mínimo de pares fijado). | `experiments/ELO.md` |
| `fase2-sprt-extend10.json` | Match `ab:hash=16,extend=10` vs `ab:hash=16`. Reglamento kazakh, `--tc nodes=20000`, 20000 pares, `--opening-plies 4`, SPRT [0, 5] (sin mínimo de pares fijado). | `experiments/ELO.md` |
| `fase2-sprt-extend2.json` | Match `ab:hash=16,extend=2` vs `ab:hash=16`. Reglamento kazakh, `--tc nodes=20000`, 20000 pares, `--opening-plies 4`, SPRT [0, 5] (sin mínimo de pares fijado). | `experiments/ELO.md` |
| `fase2-sprt-mtdf.json` | Match `ab:hash=16,algo=mtdf` vs `ab:hash=16`. Reglamento kazakh, `--tc nodes=20000`, 20000 pares, `--opening-plies 4`, SPRT [0, 5] (sin mínimo de pares fijado). | `experiments/ELO.md` |
| `fase2-sprt-no-history.json` | Match `ab:hash=16,history=0` vs `ab:hash=16`. Reglamento kazakh, `--tc nodes=20000`, 20000 pares, `--opening-plies 4`, SPRT [0, 5] (sin mínimo de pares fijado). | `experiments/ELO.md` |
| `fase2-sprt-no-killers.json` | Match `ab:hash=16,killers=0` vs `ab:hash=16`. Reglamento kazakh, `--tc nodes=20000`, 20000 pares, `--opening-plies 4`, SPRT [0, 5] (sin mínimo de pares fijado). | `experiments/ELO.md` |
| `fase2-sprt-spsa-paso9b.json` | Match `ab:hash=16` vs `ab:hash=16,eval=…/eval-spsa-paso9b.yaml`. Reglamento kazakh, `--tc nodes=20000`, 20000 pares, `--opening-plies 4`, SPRT [0, 5] (min 200 pares). | `docs/adr/0019-protocolo-de-medicion-y-seleccion-de-modelo.md`, `experiments/ELO.md` |
| `fase2-sprt-t-eval-mobility.json` | Match `ab:hash=16` vs `ab:hash=16,eval=…/eval-no-mobility.yaml`. Reglamento kazakh, `--tc movetime=5+100`, 20000 pares, `--opening-plies 4`, SPRT [0, 5] (sin mínimo de pares fijado). | `experiments/ELO.md` |
| `fase2-sprt-t-history.json` | Match `ab:hash=16` vs `ab:hash=16,history=0`. Reglamento kazakh, `--tc movetime=5+100`, 15000 pares, `--opening-plies 4`, SPRT [0, 5] (sin mínimo de pares fijado). | `experiments/ELO.md` |
| `fase2-sprt-t-killers.json` | Match `ab:hash=16` vs `ab:hash=16,killers=0`. Reglamento kazakh, `--tc movetime=5+100`, 15000 pares, `--opening-plies 4`, SPRT [0, 5] (sin mínimo de pares fijado). | `experiments/ELO.md` |
| `fase2-sprt-t-no-static.json` | Match `ab:hash=16,static_order=0` vs `ab:hash=16`. Reglamento kazakh, `--tc movetime=5+100`, 15000 pares, `--opening-plies 4`, SPRT [0, 5] (sin mínimo de pares fijado). | `experiments/ELO.md` |
| `fase2-sprt-t-static-min4-vs-off.json` | Match `ab:hash=16,static_min_depth=4` vs `ab:hash=16,static_order=0`. Reglamento kazakh, `--tc movetime=5+100`, 15000 pares, `--opening-plies 4`, SPRT [0, 5] (sin mínimo de pares fijado). | `experiments/ELO.md` |
| `fase2-sprt-t-static-min4.json` | Match `ab:hash=16,static_min_depth=4` vs `ab:hash=16`. Reglamento kazakh, `--tc movetime=5+100`, 15000 pares, `--opening-plies 4`, SPRT [0, 5] (sin mínimo de pares fijado). | `experiments/ELO.md` |
| `fase2-sprt-t-texel-paso9b.json` | Match `ab:hash=16,eval=…/eval-texel-paso9b.yaml` vs `ab:hash=16`. Reglamento kazakh, `--tc movetime=5+100`, 20000 pares, `--opening-plies 4`, SPRT [0, 5] (min 200 pares). | `experiments/ELO.md` |
| `fase2-sprt-texel-paso9b.json` | Match `ab:hash=16` vs `ab:hash=16,eval=…/eval-texel-paso9b.yaml`. Reglamento kazakh, `--tc nodes=20000`, 20000 pares, `--opening-plies 4`, SPRT [0, 5] (min 200 pares). | `experiments/ELO.md` |
| `manual/2026-09-18_ancla-externa-toguz-arena.md` | Informe manual: intento de usar Toguz Arena (toguzkumalak.com) como ancla externa de la Fase 6. Conclusión: sin resultado utilizable (rival débil, acceso limitado, partidas no reanudables); registra tres hallazgos de método para quien lo intente de nuevo. | `docs/plans/fase-6.md` |
| `manual/2026-09-18_victoria-vs-togyzqumalaq-pro.md` | Informe manual: una partida (no una medición) del motor propio (`az-gen7` + libro), jugado de forma autónoma vía `tk-play`, contra el bot de nivel más alto de la app comercial TogyzQumalaq Pro, transcrita a mano por Gonza. Resultado: victoria 91:71 por umbral. | sin cita en la documentación |
| `manual/2026-09-18_vs-togyzqumalaq-pro.session.json` | Metadatos de la sesión de la partida manual contra TogyzQumalaq Pro: rival (`hard bot`), plataforma y color de Gonza. Complementa al `.md` y al `.tkn` de la misma partida. | sin cita en la documentación |
| `manual/2026-09-18_vs-togyzqumalaq-pro.tkn` | Notación `.tkn` completa de la partida manual contra TogyzQumalaq Pro (resultado 1-0, marcador 91:71, terminación por umbral). | sin cita en la documentación |
| `manual/adquisicion-datos-humanos.md` | Nota de Fase 6 Paso 5: caracteriza qué exigiría adquirir datos de partidas humanas de PlayOK, igGameCenter y playstrategy.org, sin ejecutar ni probar ningún acceso automatizado (pendiente de decisión de Gonza sobre terceros). | sin cita en la documentación |
| `manual/master-pro-protocolo.md` | Protocolo para medirse a mano, jugada a jugada vía `tk-play`, contra Toguz Kumalak Master Pro (app Android cerrada, sin API ni protocolo). | sin cita en la documentación |
| `spsa-paso9b-trace.csv` | Traza cruda de la corrida SPSA del Paso 9b de la Fase 2: por iteración, `a_k`/`c_k`, score y Elo del par de evaluaciones perturbadas, y los pesos de rasgos (`row_stones`, `tuzdik_pit_1..9`, `parity`, `mobility`, `atsyrau`, `transit`, `big_pit`) en esa iteración. | `experiments/ELO.md` |

## Notas

- Los agentes largos (rutas a `.onnx`/`.safetensors`/`.yaml`/`.tkb`/`.ckpt`) se
  acortan a `…/nombre-de-archivo` en la columna "Qué mide", igual que hace
  `experiments/ELO.md`; la especificación completa del agente está siempre en
  el propio JSON, campo `config.agents`.
- El campo `time_control` de algunos ficheros de la Fase 7 dice `unlimited`
  aunque el emparejamiento sí tiene un límite (p. ej. `simulations=` fijado en
  la especificación del agente): así lo registró la herramienta, no es un
  error de este índice.
- Los tres `logs/criterio5-kazakh-1000ms.attempt*.log` citados en
  `experiments/ELO.md` (intentos fallidos del criterio 5 de la Fase 2) no
  están en el árbol de trabajo — no se generó un directorio `logs/` en este
  clon — así que no aparecen en la tabla de arriba.
