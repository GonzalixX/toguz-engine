# Index of `experiments/results/`

**Status: this index covers the files up to 2026-09-20.** Newer results are
indexed through `experiments/ELO.md` and the logs in `experiments/log/`,
which name the result file of each measurement.

One file per `tk-arena-cli` run (or other project measurement tool), raw,
exactly as the tool wrote it. This index doesn't substitute for
`experiments/ELO.md` or `experiments/az-training.md`: the interpretation
and the decision live there; here there's only the location of each raw
file, so nobody has to open 129 JSON files by hand to know what's inside.

## Schema of `tk-arena-cli`'s JSON files

The vast majority of files are `tk-arena-cli match|round-robin|gauntlet
--out <name>`'s direct output, with this shape (deduced from
`fase2-ladder-d2-vs-d1.json`, `2026-09-17_fase5-paso7-az-vs-abnnue.json`
and `2026-09-18_fase6-cierre-gauntlet-campeon-vs-panel.json`):

```jsonc
{
  "version": 1,
  "config": {
    "tournament": "match",        // "match" | "round-robin" | "gauntlet"
    "agents": ["az:net=…", "ab-nnue:nnue=…"],  // order = A, B (match); challenger first (gauntlet)
    "ruleset": "kazakh",
    "time_control": "movetime=100",            // or "nodes=…", "depth=…", "clock=<base>+<inc>", "unlimited"
    "pairs": 400,                              // pairs requested (cap if --sprt)
    "opening_plies": 4,
    "seed": 501,
    "threads": 10,
    "sprt": { "elo0": 0, "elo1": 20, "alpha": 0.05, "beta": 0.05, "min_pairs": 200 },  // or null if no --sprt
    "event": "tk-arena"
  },
  "matches": [                    // one element for "match", one per rival for "gauntlet", one per pair for "round-robin"
    {
      "a": "az:net=…", "b": "ab-nnue:nnue=…",
      "pairs": 400, "games": 800,
      "pentanomial": [3, 0, 68, 10, 419],       // [--,--,=,-,+ ] from A's perspective, per pair
      "wins": 916, "draws": 10, "losses": 74,
      "score": 0.92, "elo": 426.6, "elo_ci95": [390.8, 470.1], "elo_infinite": false,
      "forfeits": { "a": {"illegal-move": 0, "timeout": 0, "crash": 0}, "b": {...} },
      "sprt": { "llr": 3.32, "lower": -2.9, "upper": 2.9, "decision": "H1" },  // or null without --sprt
      "nodes": 2564644, "elapsed_s": 469.9, "games_per_s": 1.7
    }
  ],
  "games_file": "…",   // path to the .tkn with the games, if requested
  "elapsed_s": 469.9,
  "games_per_s": 1.7
}
```

Three files don't follow this schema because they don't come out of
`tk-arena-cli`:

- `fase2-bestemshi-solve.json`: `tk-tools solve`'s output (exhaustive
  retrograde search, not the arena).
- `2026-09-18_fase7-B0-diagnostico.json`: `python/az/diagnose.py`'s
  output (statistics of a self-play dataset, not a game).
- `spsa-paso9b-trace.csv`: `python/tuning`'s trace (SPSA), not JSON.

And `manual/` has prose reports (`.md`), a game notation (`.tkn`) and
session metadata (`.session.json`) from games Gonza played by hand
against external rivals with no TKP protocol — there's no arena
involved.

## Naming convention

Two styles coexist:

- **Dated, `YYYY-MM-DD_topic`** (e.g.
  `2026-09-18_fase7-F-earlystop-clock.json`): the bulk of measurements
  from Phase 6 onward, and all of `manual/`. **This is the recommended
  convention for new files**: it sorts chronologically in a directory
  listing and doesn't require remembering which phase generated
  something to find it.
- **Undated, `faseN-*` or `az-genN-vs-abnnue`** (e.g.
  `fase2-sprt-mtdf.json`, `az-gen7-vs-abnnue.json`): the bulk of Phases 1
  and 2, and Phase 5's self-play campaign. These are kept as they are
  (files already cited by exact path in `experiments/ELO.md` or
  `experiments/az-training.md` aren't renamed), but it isn't the style to
  imitate for new files.

## How to read the "Where it's interpreted" column

Obtained with `grep` on the path `experiments/results/<file>` (with
`{a,b,c}` and `{1..8}` pattern expansion when the document cites several
files at once) over `experiments/ELO.md`, `experiments/az-training.md`,
`docs/plans/*.md` and `docs/adr/*.md`. When the document refers to the
result by round or by section instead of by literal path (common in
`experiments/az-training.md`, which narrates by round), the round or
section is noted in parentheses instead of leaving it as "not cited". `not
cited in the documentation` means exactly that: the file exists on disk
but no project document points to it by name or by content — not that
nothing happened with it.

## Full index

| File | What it measures | Where it's interpreted |
| --- | --- | --- |
| `2026-09-14_fase2-criterio5-kazakh-100ms.json` | Match `ab:hash=16` vs `tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=…/training_steps_4800.ckpt,Rules=kazakh,timeout=15000`. kazakh ruleset, `--tc movetime=100`, 200 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-14_fase2-criterio5-kazakh-500ms.json` | Match `ab:hash=16` vs `tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=…/training_steps_4800.ckpt,Rules=kazakh,timeout=15000`. kazakh ruleset, `--tc movetime=500`, 200 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-15_paso4-tb-probe-vs-control-confirmacion.json` | Match `ab:tb=data/tablebases/bestemshi` vs `ab`. bestemshi ruleset, `--tc nodes=20000`, 2000 pairs, `--opening-plies 4`, SPRT [0, 5] (min 200 pairs). | `experiments/ELO.md` |
| `2026-09-15_paso4-tb-probe-vs-control.json` | Match `ab` vs `ab:tb=data/tablebases/bestemshi`. bestemshi ruleset, `--tc nodes=20000`, 2000 pairs, `--opening-plies 4`, SPRT [0, 5] (min 200 pairs). | `experiments/ELO.md` |
| `2026-09-16_paso7-ab-nnue-vs-ab-classic-confirmacion.json` | Match `ab-nnue:nnue=…/nnue-v3.safetensors` vs `ab-classic`. kazakh ruleset, `--tc nodes=5000`, 2000 pairs, `--opening-plies 4`, SPRT [0, 20] (min 200 pairs). | `experiments/ELO.md` |
| `2026-09-16_paso7-ab-nnue-vs-ab-classic.json` | Match `ab-classic` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc nodes=5000`, 2000 pairs, `--opening-plies 4`, SPRT [0, 20] (min 200 pairs). | `experiments/ELO.md` |
| `2026-09-17_az-e30-vs-e12.json` | Match `az:net=…/az-v3rm-sims64-e30.onnx` vs `az:net=…/az-v3rm-sims64.onnx`. kazakh ruleset, `--tc movetime=100`, 24 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 8) |
| `2026-09-17_az-sims128-vs-sims64-36pares.json` | Match `az:net=…/az-v3rm-sims128.onnx` vs `az:net=…/az-v3rm-sims64.onnx`. kazakh ruleset, `--tc movetime=100`, 36 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 6) |
| `2026-09-17_az-sims64-vs-abnnue-1000ms.json` | Match `az:net=…/az-v3rm-sims64.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=1000`, 12 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 9) |
| `2026-09-17_az-sims64-vs-abnnue-100ms.json` | Match `az:net=…/az-v3rm-sims64.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 24 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 9) |
| `2026-09-17_curva-gen7-movetime-100.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 60 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 15) |
| `2026-09-17_curva-gen7-movetime-1000.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=1000`, 24 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 15) |
| `2026-09-17_curva-gen7-movetime-2000.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=2000`, 16 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 15) |
| `2026-09-17_curva-gen7-movetime-250.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=250`, 40 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 15) |
| `2026-09-17_curva-gen7-movetime-50.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=50`, 60 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 15) |
| `2026-09-17_curva-gen7-movetime-500.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=500`, 32 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 15) |
| `2026-09-17_curva-gen7-nodes-20000.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc nodes=20000`, 24 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 15) |
| `2026-09-17_curva-gen7-nodes-5000.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc nodes=5000`, 40 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 15) |
| `2026-09-17_duelo-externo-1000ms.json` | Match `az:net=…/az-gen7.onnx` vs `tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=…/training_steps_4800.ckpt,Rules=kazakh,timeout=30000`. kazakh ruleset, `--tc movetime=1000`, 8 pairs, `--opening-plies 4`. | `experiments/log/2026-09-17-champion-network-duel-whole-panel.md` ("Champion network's duel against the whole panel") |
| `2026-09-17_duelo-externo-100ms.json` | Match `az:net=…/az-gen7.onnx` vs `tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=…/training_steps_4800.ckpt,Rules=kazakh,timeout=30000`. kazakh ruleset, `--tc movetime=100`, 8 pairs, `--opening-plies 4`. | `experiments/log/2026-09-17-champion-network-duel-whole-panel.md` ("Champion network's duel against the whole panel") |
| `2026-09-17_duelo-externo-500ms.json` | Match `az:net=…/az-gen7.onnx` vs `tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=…/training_steps_4800.ckpt,Rules=kazakh,timeout=30000`. kazakh ruleset, `--tc movetime=500`, 8 pairs, `--opening-plies 4`. | `experiments/log/2026-09-17-champion-network-duel-whole-panel.md` ("Champion network's duel against the whole panel") |
| `2026-09-17_duelo-gauntlet-1000ms.json` | Gauntlet `az:net=…/az-gen7.onnx` (challenger) vs `uct`, `ab-classic`, `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=1000`, 12 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-17_duelo-gauntlet-100ms.json` | Gauntlet `az:net=…/az-gen7.onnx` (challenger) vs `random`, `greedy-capture`, `greedy-eval`, `uct`, `ab-classic`, `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 24 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-17_duelo-gauntlet-500ms.json` | Gauntlet `az:net=…/az-gen7.onnx` (challenger) vs `greedy-eval`, `uct`, `ab-classic`, `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=500`, 16 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-17_duelo-uct-1000ms-gracia.json` | Match `az:net=…/az-gen7.onnx` vs `uct`. kazakh ruleset, `--tc movetime=1000+3000`, 8 pairs, `--opening-plies 4`. | `experiments/log/2026-09-17-champion-network-duel-whole-panel.md` ("Champion network's duel against the whole panel") |
| `2026-09-17_fase5-paso7-abnnue-vs-az-confirmacion.json` | Match `ab-nnue:nnue=…/nnue-v3.safetensors` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc movetime=100`, 400 pairs, `--opening-plies 4`, SPRT [0, 20] (min 200 pairs). | `experiments/ELO.md` |
| `2026-09-17_fase5-paso7-az-vs-abnnue.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 400 pairs, `--opening-plies 4`, SPRT [0, 20] (min 200 pairs). | `experiments/ELO.md` |
| `2026-09-17_fase6-paso1-med1-az-book-fixed-vs-az-nobook.json` | Match `az:net=…/az-gen7.onnx,book=…/kazakh-az-gen7-book-fixed.tkb` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc movetime=100`, 2000 pairs, `--opening-plies 0`, SPRT [0, 5] (min 200 pairs). | `experiments/ELO.md` |
| `2026-09-17_fase6-paso1-med1-az-nobook-vs-az-book-fixed-confirmacion.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen7.onnx,book=…/kazakh-az-gen7-book-fixed.tkb`. kazakh ruleset, `--tc movetime=100`, 2000 pairs, `--opening-plies 0`, SPRT [0, 5] (min 200 pairs). | `experiments/ELO.md` |
| `2026-09-17_fase6-paso1_tkp-vs-az-inproc-t2-clean.json` | Match `tkp:cmd=./target/release/tk-engine,NetFile=…/az-gen7.onnx,Ruleset=kazakh` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc movetime=100`, 150 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-17_fase6-paso1_tkp-vs-az-inproc-t4.json` | Match `tkp:cmd=./target/release/tk-engine,NetFile=…/az-gen7.onnx,Ruleset=kazakh` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc movetime=100`, 200 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-17_fase6-paso1_tkp-vs-az-inproc.json` | Match `tkp:cmd=./target/release/tk-engine,NetFile=…/az-gen7.onnx,Ruleset=kazakh` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc movetime=100`, 300 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-17_fase6-paso2-manager-adaptive-ab-vs-ab-depth8.json` | Match `ab` vs `ab:depth=8`. kazakh ruleset, `--tc clock=3000+30`, 400 pairs, `--opening-plies 4`, SPRT [0, 5] (min 200 pairs). | `experiments/ELO.md` |
| `2026-09-17_fase6-paso2-manager-direct-adaptive-vs-trivial-ab.json` | Match `ab` vs `ab`. kazakh ruleset, `--tc clock=8000+80,manager=adaptive:trivial`, 400 pairs, `--opening-plies 4`, SPRT [0, 5] (min 200 pairs). | `experiments/ELO.md` |
| `2026-09-17_fase6-paso2-manager-trivial-ab-vs-ab-depth8.json` | Match `ab` vs `ab:depth=8`. kazakh ruleset, `--tc clock=3000+30,manager=trivial`, 400 pairs, `--opening-plies 4`, SPRT [0, 5] (min 200 pairs). | `experiments/ELO.md` |
| `2026-09-17_fase6-paso3e-az-tb-vs-az-noctrl-movetime100.json` | Match `az:net=…/az-gen7.onnx,tb=data/tablebases/kazakh` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc movetime=100`, 400 pairs, `--opening-plies 4`, SPRT [0, 5] (min 200 pairs). | `experiments/ELO.md` |
| `2026-09-17_fase6-paso3e-az-tb-vs-az-noctrl-nodes1000.json` | Match `az:net=…/az-gen7.onnx,tb=data/tablebases/kazakh` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc nodes=1000`, 400 pairs, `--opening-plies 4`, SPRT [0, 5] (min 200 pairs). | `experiments/ELO.md` |
| `2026-09-17_fase6-paso4-az-book-vs-az-nobook.json` | Match `az:net=…/az-gen7.onnx,book=…/kazakh-az-gen7-book.tkb` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc movetime=100`, 2000 pairs, `--opening-plies 0`, SPRT [0, 5] (min 200 pairs). | `experiments/ELO.md` |
| `2026-09-17_fase6-paso4-az-nobook-vs-az-book-confirmacion.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen7.onnx,book=…/kazakh-az-gen7-book.tkb`. kazakh ruleset, `--tc movetime=100`, 2000 pairs, `--opening-plies 0`, SPRT [0, 5] (min 200 pairs). | `experiments/ELO.md` |
| `2026-09-17_final-gen13-vs-gen7.json` | Match `az:net=…/az-gen13.onnx` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc movetime=100`, 60 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 14) |
| `2026-09-17_playoff-az-gen11-replay-vs-abnnue.json` | Match `az:net=…/az-gen11-replay.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 60 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 12) |
| `2026-09-17_playoff-az-gen11-vs-abnnue.json` | Match `az:net=…/az-gen11.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 60 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 12) |
| `2026-09-17_playoff-az-gen13-vs-abnnue.json` | Match `az:net=…/az-gen13.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 60 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 14) |
| `2026-09-17_playoff-az-gen6-vs-abnnue.json` | Match `az:net=…/az-gen6.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 60 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 12) |
| `2026-09-17_playoff-az-gen7-vs-abnnue.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 60 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 12) |
| `2026-09-17_replay-vs-control.json` | Match `az:net=…/az-gen11-replay.onnx` vs `az:net=…/az-gen11.onnx`. kazakh ruleset, `--tc movetime=100`, 60 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 11) |
| `2026-09-18_fase6-cierre-ancla-externa.json` | Match `az:net=…/az-gen7.onnx,tb=data/tablebases/kazakh,book=…/kazakh-az-gen7-book-fixed.tkb` vs `tkp:cmd=uv,args=run;--project;python/alphazero-bridge;python;python/alphazero-bridge/tkp_bridge.py,Checkpoint=…/training_steps_4800.ckpt,Rules=kazakh,timeout=30000`. kazakh ruleset, `--tc movetime=100`, 30 pairs, `--opening-plies 0`. | `experiments/ELO.md` |
| `2026-09-18_fase6-cierre-gauntlet-campeon-vs-panel.json` | Gauntlet `az:net=…/az-gen7.onnx,tb=data/tablebases/kazakh,book=…/kazakh-az-gen7-book-fixed.tkb` (challenger) vs `az:net=…/az-gen7.onnx`, `ab-nnue:nnue=…/nnue-v3.safetensors`, `ab-classic`, `uct`, `greedy-eval`, `greedy-capture`, `random`. kazakh ruleset, `--tc movetime=100`, 300 pairs, `--opening-plies 0`, SPRT [0, 20] (min 200 pairs). | `experiments/ELO.md` |
| `2026-09-18_fase7-A0-calibracion.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc nodes=1000`, 100 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-18_fase7-A1-aa-nodes1000-k1.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc nodes=1000`, 400 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-18_fase7-A1-aa-nodes1000-k2.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc nodes=1000`, 400 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-18_fase7-A1-aa-nodes1000-k3.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc nodes=1000`, 400 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-18_fase7-A1-aa-nodes1000-k4.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc nodes=1000`, 400 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-18_fase7-A2-aa-sprt.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc nodes=1000`, 600 pairs, `--opening-plies 4`, SPRT [0, 20] (min 100 pairs). | `experiments/ELO.md` |
| `2026-09-18_fase7-A3b-sims64-vs-56.json` | Match `az:net=…/az-gen7.onnx,simulations=64` vs `az:net=…/az-gen7.onnx,simulations=56`. kazakh ruleset, `--tc unlimited`, 600 pairs, `--opening-plies 4`, SPRT [0, 20] (min 100 pairs). | `experiments/ELO.md` |
| `2026-09-18_fase7-A4-aa-movetime100.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc movetime=100`, 400 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-18_fase7-A5-plies4.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen11.onnx`. kazakh ruleset, `--tc nodes=1000`, 250 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-18_fase7-A5-plies6.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen11.onnx`. kazakh ruleset, `--tc nodes=1000`, 250 pairs, `--opening-plies 6`. | `experiments/ELO.md` |
| `2026-09-18_fase7-A5-plies8.json` | Match `az:net=…/az-gen7.onnx` vs `az:net=…/az-gen11.onnx`. kazakh ruleset, `--tc nodes=1000`, 250 pairs, `--opening-plies 8`. | `experiments/ELO.md` |
| `2026-09-18_fase7-B0-diagnostico.json` | Offline diagnosis by `python/az/diagnose.py` over the `selfplay-p7b.tkds` dataset (2,165,446 records): entropy and support of the policy target, and percentage of saturation to one-hot, total and by game segment. Doesn't launch any game. | `experiments/ELO.md` |
| `2026-09-18_fase7-B1a-cscale0.5.json` | Match `az:net=…/az-gen7.onnx,c_scale=0.5` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc nodes=1000`, 600 pairs, `--opening-plies 8`, SPRT [0, 20] (min 100 pairs). | `experiments/ELO.md` |
| `2026-09-18_fase7-B1b-cscale2.0.json` | Match `az:net=…/az-gen7.onnx,c_scale=2.0` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc nodes=1000`, 600 pairs, `--opening-plies 8`, SPRT [0, 20] (min 100 pairs). | `experiments/ELO.md` |
| `2026-09-18_fase7-B2-normaliseq.json` | Match `az:net=…/az-gen7.onnx,normalise_q=true` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc nodes=1000`, 600 pairs, `--opening-plies 8`, SPRT [0, 20] (min 100 pairs). | `experiments/ELO.md` |
| `2026-09-18_fase7-B3a-long-vs-base.json` | Match `az:net=…/az-p7b-long.onnx` vs `az:net=…/az-p7b-base.onnx`. kazakh ruleset, `--tc nodes=1000`, 600 pairs, `--opening-plies 8`, SPRT [0, 20] (min 100 pairs). | `experiments/ELO.md` |
| `2026-09-18_fase7-B3b-long-vs-gen7.json` | Match `az:net=…/az-p7b-long.onnx` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc nodes=1000`, 600 pairs, `--opening-plies 8`, SPRT [0, 20] (min 100 pairs). | `experiments/ELO.md` |
| `2026-09-18_fase7-D-gen1-vs-campeona.json` | Match `az:net=…/az-p7-gen1.onnx` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc nodes=1000`, 600 pairs, `--opening-plies 8`, SPRT [0, 20] (min 100 pairs). | `experiments/ELO.md` |
| `2026-09-18_fase7-D-gen2-vs-campeona.json` | Match `az:net=…/az-p7-gen2.onnx` vs `az:net=…/az-p7-gen1.onnx`. kazakh ruleset, `--tc nodes=1000`, 600 pairs, `--opening-plies 8`, SPRT [0, 20] (min 100 pairs). | `experiments/ELO.md` |
| `2026-09-18_fase7-D-gen3-vs-campeona.json` | Match `az:net=…/az-p7-gen3.onnx` vs `az:net=…/az-p7-gen2.onnx`. kazakh ruleset, `--tc nodes=1000`, 600 pairs, `--opening-plies 8`, SPRT [0, 20] (min 100 pairs). | `experiments/ELO.md` |
| `2026-09-18_fase7-D-gen4-vs-campeona.json` | Match `az:net=…/az-p7-gen4.onnx` vs `az:net=…/az-p7-gen3.onnx`. kazakh ruleset, `--tc nodes=1000`, 600 pairs, `--opening-plies 8`, SPRT [0, 20] (min 100 pairs). | `experiments/ELO.md` |
| `2026-09-18_fase7-D-gen5-vs-campeona.json` | Match `az:net=…/az-p7-gen5.onnx` vs `az:net=…/az-p7-gen4.onnx`. kazakh ruleset, `--tc nodes=1000`, 600 pairs, `--opening-plies 8`, SPRT [0, 20] (min 100 pairs). | `experiments/ELO.md` |
| `2026-09-18_fase7-D-gen6-vs-campeona.json` | Match `az:net=…/az-p7-gen6.onnx` vs `az:net=…/az-p7-gen4.onnx`. kazakh ruleset, `--tc nodes=1000`, 600 pairs, `--opening-plies 8`, SPRT [0, 20] (min 100 pairs). | `experiments/ELO.md` |
| `2026-09-18_fase7-D-gen7-vs-campeona.json` | Match `az:net=…/az-p7-gen7.onnx` vs `az:net=…/az-p7-gen6.onnx`. kazakh ruleset, `--tc nodes=1000`, 600 pairs, `--opening-plies 8`, SPRT [0, 20] (min 100 pairs). | `experiments/ELO.md` |
| `2026-09-18_fase7-D-gen8-vs-campeona.json` | Match `az:net=…/az-p7-gen8.onnx` vs `az:net=…/az-p7-gen6.onnx`. kazakh ruleset, `--tc nodes=1000`, 600 pairs, `--opening-plies 8`, SPRT [0, 20] (min 100 pairs). | `experiments/ELO.md` |
| `2026-09-18_fase7-E1-gen6-vs-gen7.json` | Match `az:net=…/az-p7-gen6.onnx` vs `az:net=…/az-gen7.onnx`. kazakh ruleset, `--tc movetime=100`, 600 pairs, `--opening-plies 8`. | `experiments/ELO.md` |
| `2026-09-18_fase7-E2-gen6-vs-abnnue.json` | Match `az:net=…/az-p7-gen6.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 600 pairs, `--opening-plies 8`. | `experiments/ELO.md` |
| `2026-09-18_fase7-E3-normaliseq.json` | Match `az:net=…/az-p7-gen6.onnx,normalise_q=true` vs `az:net=…/az-p7-gen6.onnx`. kazakh ruleset, `--tc movetime=100`, 600 pairs, `--opening-plies 8`. | `experiments/ELO.md` |
| `2026-09-18_fase7-F-earlystop-clock.json` | Match `az:net=…/az-p7-gen6.onnx,early_stop_rounds=3` vs `az:net=…/az-p7-gen6.onnx`. kazakh ruleset, `--tc clock=10000+100`, 600 pairs, `--opening-plies 8`, SPRT [0, 20] (min 100 pairs). | `experiments/ELO.md` |
| `2026-09-19_roadmap-1.6-paso0_adaptive-vs-trivial-clock60000.json` | Match `az:net=…/az-p7-gen6.onnx` against itself, `manager=adaptive:trivial` (A = adaptive, B = trivial), roadmap item 1.6 Step 0 at a long control. kazakh ruleset, `--tc clock=60000+600`, 200 pairs, `--opening-plies 8`, SPRT [0, 5] (min 100 pairs, no decision). | `experiments/ELO.md` |
| `2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t1.json` | Match `tkp:cmd=./target/release/tk-engine,NetFile=…/az-gen7.onnx,Ruleset=kazakh` vs `az:net=…/az-gen7.onnx`, `--threads 1` (decisive replica of roadmap item 2.1, with CPU contention impossible in principle). kazakh ruleset, `--tc movetime=100`, 150 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-19_roadmap-2.1_tkp-vs-az-inproc-t2.json` | Match `tkp:cmd=./target/release/tk-engine,NetFile=…/az-gen7.onnx,Ruleset=kazakh` vs `az:net=…/az-gen7.onnx`, `--threads 2` (replica of the Phase 6 measurement that gave `+62.0` Elo). kazakh ruleset, `--tc movetime=100`, 150 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `2026-09-20_ort-threads_single-vs-default-movetime100.json` | Match A = `tkp:cmd=<HEAD tk-engine>,NetFile=…/az-p7-gen6.onnx,Ruleset=kazakh` (`intra_op=1` ONNX Runtime threading, commit `6782856`) vs B = same command with `tk-engine` built from commit `8be9920` (default threading, pre-change), roadmap item 1.2 follow-up measuring the thread-count change's Elo at equal time. kazakh ruleset, `--tc movetime=100`, 300 pairs, `--opening-plies 8`, no `--sprt` (fixed-N per ADR 0019). | `experiments/ELO.md` |
| `2026-09-20_roadmap-1.2_batched-vs-unbatched-movetime100.json` | Match A = `tkp:cmd=<HEAD tk-engine>,NetFile=…/az-p7-gen6.onnx,Ruleset=kazakh` (batched inference, this project's `az` agent) vs B = same command with `tk-engine` built from commit `4ea62ac` (pre-batching), roadmap item 1.2's closing measurement and an estimate of the nodes→Elo slope at equal time. kazakh ruleset, `--tc movetime=100`, 300 pairs, `--opening-plies 8`, no `--sprt` (fixed-N per ADR 0019). | `experiments/ELO.md` |
| `2026-09-20_roadmap-1.3_cpuct-0.75-vs-default.json` | Match A = `az:net=…/az-p7-gen6.onnx,c_puct=0.75` vs B = `az:net=…/az-p7-gen6.onnx` (default `c_puct=1.5`), roadmap item 1.3's Gumbel `c_puct` screening sweep. kazakh ruleset, `--tc nodes=8000`, 200 pairs, `--opening-plies 8`, SPRT [0, 10] (min 80 pairs, no decision at 200/200). | `experiments/ELO.md` |
| `2026-09-20_roadmap-1.3_cpuct-1.0-vs-default.json` | Match A = `az:net=…/az-p7-gen6.onnx,c_puct=1.0` vs B = `az:net=…/az-p7-gen6.onnx` (default `c_puct=1.5`), roadmap item 1.3's Gumbel `c_puct` screening sweep. kazakh ruleset, `--tc nodes=8000`, 200 pairs, `--opening-plies 8`, SPRT [0, 10] (min 80 pairs, no decision at 200/200). | `experiments/ELO.md` |
| `2026-09-20_roadmap-1.3_cpuct-2.5-vs-default.json` | Match A = `az:net=…/az-p7-gen6.onnx,c_puct=2.5` vs B = `az:net=…/az-p7-gen6.onnx` (default `c_puct=1.5`), roadmap item 1.3's Gumbel `c_puct` screening sweep. kazakh ruleset, `--tc nodes=8000`, 200 pairs, `--opening-plies 8`, SPRT [0, 10] (min 80 pairs, no decision at 200/200). | `experiments/ELO.md` |
| `2026-09-20_roadmap-1.3_cpuct-4.0-vs-default.json` | Match A = `az:net=…/az-p7-gen6.onnx,c_puct=4.0` vs B = `az:net=…/az-p7-gen6.onnx` (default `c_puct=1.5`), roadmap item 1.3's Gumbel `c_puct` screening sweep, closing the Gumbel-constants sweep started in roadmap items 1.3/1.4 (`c_scale`, `m`, `c_visit`). kazakh ruleset, `--tc nodes=8000`, 95/200 pairs (SPRT stopped early), SPRT [0, 10] (min 80 pairs, decision H0 at llr -2.95). | `experiments/ELO.md` |
| `2026-09-20_roadmap-1.7_round-sizing-vs-doubling-movetime100.json` | Match A = `tkp:cmd=<HEAD tk-engine>,NetFile=…/az-p7-gen6.onnx,Ruleset=kazakh` (round-sized last round, commit `d6d24cf`) vs B = same command with `tk-engine` built from commit `4c584ba` (pre-change, discards a short last round), roadmap item 1.7's strength measurement at a short control. kazakh ruleset, `--tc movetime=100`, 300 pairs, `--opening-plies 8`, no `--sprt` (fixed-N per ADR 0019). | `experiments/ELO.md` |
| `2026-09-20_roadmap-1.7_round-sizing-vs-doubling-movetime1600.json` | Same match as above, redesigned after the `movetime=100` result to test which of two mechanisms (recovered round-cut waste vs one extra completed halving round) explains it, at a long control where round-cut waste is much larger. kazakh ruleset, `--tc movetime=1600`, 60 pairs (deliberately undersized for precision — sized only to distinguish "much bigger" from "similar" against the `movetime=100` run), `--opening-plies 8`, no `--sprt` (fixed-N per ADR 0019). | `experiments/ELO.md` |
| `az-gen10-vs-abnnue.json` | Match `az:net=…/az-gen10.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 32 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 10 if gen 4-11 / Round 13 if gen 12-15, template `az-genN-vs-abnnue.json`) |
| `az-gen11-vs-abnnue.json` | Match `az:net=…/az-gen11.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 32 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 10 if gen 4-11 / Round 13 if gen 12-15, template `az-genN-vs-abnnue.json`) |
| `az-gen12-vs-abnnue.json` | Match `az:net=…/az-gen12.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 32 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 13, template `az-genN-vs-abnnue.json`; and explicit citation in "The campaign at a glance", note on the coincidence with gen8) |
| `az-gen13-vs-abnnue.json` | Match `az:net=…/az-gen13.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 32 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 10 if gen 4-11 / Round 13 if gen 12-15, template `az-genN-vs-abnnue.json`) |
| `az-gen14-vs-abnnue.json` | Match `az:net=…/az-gen14.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 32 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 10 if gen 4-11 / Round 13 if gen 12-15, template `az-genN-vs-abnnue.json`) |
| `az-gen15-vs-abnnue.json` | Match `az:net=…/az-gen15.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 32 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 10 if gen 4-11 / Round 13 if gen 12-15, template `az-genN-vs-abnnue.json`) |
| `az-gen4-vs-abnnue.json` | Match `az:net=…/az-gen4.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 32 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 10 if gen 4-11 / Round 13 if gen 12-15, template `az-genN-vs-abnnue.json`) |
| `az-gen5-vs-abnnue.json` | Match `az:net=…/az-gen5.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 32 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 10 if gen 4-11 / Round 13 if gen 12-15, template `az-genN-vs-abnnue.json`) |
| `az-gen6-vs-abnnue.json` | Match `az:net=…/az-gen6.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 32 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 10 if gen 4-11 / Round 13 if gen 12-15, template `az-genN-vs-abnnue.json`) |
| `az-gen7-vs-abnnue.json` | Match `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 32 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 10 if gen 4-11 / Round 13 if gen 12-15, template `az-genN-vs-abnnue.json`) |
| `az-gen8-vs-abnnue.json` | Match `az:net=…/az-gen8.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 32 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 10, template `az-genN-vs-abnnue.json`; and explicit citation in "The campaign at a glance", note on the coincidence with gen12) |
| `az-gen9-vs-abnnue.json` | Match `az:net=…/az-gen9.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors`. kazakh ruleset, `--tc movetime=100`, 32 pairs, `--opening-plies 4`. | `experiments/az-training.md` (Round 10 if gen 4-11 / Round 13 if gen 12-15, template `az-genN-vs-abnnue.json`) |
| `fase1-10k-random.json` | Match `random` vs `random`. kazakh ruleset, `--tc depth=1`, 5000 pairs, `--opening-plies 4`. | `docs/history/fase-1.md` |
| `fase1-greedy-capture-vs-random.json` | Match `greedy-capture` vs `random`. kazakh ruleset, `--tc depth=1`, 2000 pairs, `--opening-plies 4`. | `docs/history/fase-1.md`, `experiments/ELO.md` |
| `fase1-round-robin.json` | Round-robin between `random`, `greedy-capture`, `greedy-eval`. kazakh ruleset, `--tc depth=1`, 1000 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `fase1-sprt-greedy-capture-vs-random.json` | Match `greedy-capture` vs `random`. kazakh ruleset, `--tc depth=1`, 2000 pairs, `--opening-plies 4`, SPRT [0, 5] (no minimum pairs set). | `docs/history/fase-1.md` |
| `fase2-ab-d4-vs-greedy-eval.json` | Match `ab:hash=16` vs `greedy-eval`. kazakh ruleset, `--tc depth=4`, 1000 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `fase2-bestemshi-solve.json` | Retrograde resolution of Bestemshi with `tk-tools solve` (exhaustive reference search, not the arena): board 5,5,5,5,5/5,5,5,5,5, `hash=1024`, value 155 (1.55 stones), depth 31, not fully solved (`solved: false`). | `docs/history/fase-2.md` |
| `fase2-eval-tuzdik-arena-1000.json` | Match `ab:hash=16,eval=…/eval-tuzdik-arena.yaml` vs `ab:hash=16`. kazakh ruleset, `--tc nodes=20000`, 1000 pairs, `--opening-plies 4`. | `docs/adr/0010-arena-emparejamiento-y-estadistica.md`, `experiments/ELO.md` |
| `fase2-ladder-d2-vs-d1.json` | Match `ab:hash=16,depth=2` vs `ab:hash=16,depth=1`. kazakh ruleset, `--tc unlimited`, 500 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `fase2-ladder-d3-vs-d2.json` | Match `ab:hash=16,depth=3` vs `ab:hash=16,depth=2`. kazakh ruleset, `--tc unlimited`, 500 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `fase2-ladder-d4-vs-d3.json` | Match `ab:hash=16,depth=4` vs `ab:hash=16,depth=3`. kazakh ruleset, `--tc unlimited`, 500 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `fase2-ladder-d5-vs-d4.json` | Match `ab:hash=16,depth=5` vs `ab:hash=16,depth=4`. kazakh ruleset, `--tc unlimited`, 500 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `fase2-ladder-d6-vs-d5.json` | Match `ab:hash=16,depth=6` vs `ab:hash=16,depth=5`. kazakh ruleset, `--tc unlimited`, 500 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `fase2-ladder-d7-vs-d6.json` | Match `ab:hash=16,depth=7` vs `ab:hash=16,depth=6`. kazakh ruleset, `--tc unlimited`, 500 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `fase2-ladder-d8-vs-d7.json` | Match `ab:hash=16,depth=8` vs `ab:hash=16,depth=7`. kazakh ruleset, `--tc unlimited`, 500 pairs, `--opening-plies 4`. | `experiments/ELO.md` |
| `fase2-sprt-eval-mobility.json` | Match `ab:hash=16` vs `ab:hash=16,eval=…/eval-no-mobility.yaml`. kazakh ruleset, `--tc nodes=20000`, 20000 pairs, `--opening-plies 4`, SPRT [0, 5] (no minimum pairs set). | `experiments/ELO.md` |
| `fase2-sprt-eval-parity.json` | Match `ab:hash=16` vs `ab:hash=16,eval=…/eval-no-parity.yaml`. kazakh ruleset, `--tc nodes=20000`, 20000 pairs, `--opening-plies 4`, SPRT [0, 5] (no minimum pairs set). | `experiments/ELO.md` |
| `fase2-sprt-eval-tuzdik-arena.json` | Match `ab:hash=16,eval=…/eval-tuzdik-arena.yaml` vs `ab:hash=16`. kazakh ruleset, `--tc nodes=20000`, 20000 pairs, `--opening-plies 4`, SPRT [0, 5] (no minimum pairs set). | `experiments/ELO.md` |
| `fase2-sprt-eval-tuzdik-desempate.json` | Match `ab:hash=16,eval=…/eval-tuzdik-arena.yaml` vs `ab:hash=16,eval=…/eval-tuzdik-uniform.yaml`. kazakh ruleset, `--tc nodes=20000`, 20000 pairs, `--opening-plies 4`, SPRT [0, 5] (no minimum pairs set). | `experiments/ELO.md` |
| `fase2-sprt-eval-tuzdik-uniform.json` | Match `ab:hash=16,eval=…/eval-tuzdik-uniform.yaml` vs `ab:hash=16`. kazakh ruleset, `--tc nodes=20000`, 20000 pairs, `--opening-plies 4`, SPRT [0, 5] (no minimum pairs set). | `experiments/ELO.md` |
| `fase2-sprt-extend10.json` | Match `ab:hash=16,extend=10` vs `ab:hash=16`. kazakh ruleset, `--tc nodes=20000`, 20000 pairs, `--opening-plies 4`, SPRT [0, 5] (no minimum pairs set). | `experiments/ELO.md` |
| `fase2-sprt-extend2.json` | Match `ab:hash=16,extend=2` vs `ab:hash=16`. kazakh ruleset, `--tc nodes=20000`, 20000 pairs, `--opening-plies 4`, SPRT [0, 5] (no minimum pairs set). | `experiments/ELO.md` |
| `fase2-sprt-mtdf.json` | Match `ab:hash=16,algo=mtdf` vs `ab:hash=16`. kazakh ruleset, `--tc nodes=20000`, 20000 pairs, `--opening-plies 4`, SPRT [0, 5] (no minimum pairs set). | `experiments/ELO.md` |
| `fase2-sprt-no-history.json` | Match `ab:hash=16,history=0` vs `ab:hash=16`. kazakh ruleset, `--tc nodes=20000`, 20000 pairs, `--opening-plies 4`, SPRT [0, 5] (no minimum pairs set). | `experiments/ELO.md` |
| `fase2-sprt-no-killers.json` | Match `ab:hash=16,killers=0` vs `ab:hash=16`. kazakh ruleset, `--tc nodes=20000`, 20000 pairs, `--opening-plies 4`, SPRT [0, 5] (no minimum pairs set). | `experiments/ELO.md` |
| `fase2-sprt-spsa-paso9b.json` | Match `ab:hash=16` vs `ab:hash=16,eval=…/eval-spsa-paso9b.yaml`. kazakh ruleset, `--tc nodes=20000`, 20000 pairs, `--opening-plies 4`, SPRT [0, 5] (min 200 pairs). | `docs/adr/0019-protocolo-de-medicion-y-seleccion-de-modelo.md`, `experiments/ELO.md` |
| `fase2-sprt-t-eval-mobility.json` | Match `ab:hash=16` vs `ab:hash=16,eval=…/eval-no-mobility.yaml`. kazakh ruleset, `--tc movetime=5+100`, 20000 pairs, `--opening-plies 4`, SPRT [0, 5] (no minimum pairs set). | `experiments/ELO.md` |
| `fase2-sprt-t-history.json` | Match `ab:hash=16` vs `ab:hash=16,history=0`. kazakh ruleset, `--tc movetime=5+100`, 15000 pairs, `--opening-plies 4`, SPRT [0, 5] (no minimum pairs set). | `experiments/ELO.md` |
| `fase2-sprt-t-killers.json` | Match `ab:hash=16` vs `ab:hash=16,killers=0`. kazakh ruleset, `--tc movetime=5+100`, 15000 pairs, `--opening-plies 4`, SPRT [0, 5] (no minimum pairs set). | `experiments/ELO.md` |
| `fase2-sprt-t-no-static.json` | Match `ab:hash=16,static_order=0` vs `ab:hash=16`. kazakh ruleset, `--tc movetime=5+100`, 15000 pairs, `--opening-plies 4`, SPRT [0, 5] (no minimum pairs set). | `experiments/ELO.md` |
| `fase2-sprt-t-static-min4-vs-off.json` | Match `ab:hash=16,static_min_depth=4` vs `ab:hash=16,static_order=0`. kazakh ruleset, `--tc movetime=5+100`, 15000 pairs, `--opening-plies 4`, SPRT [0, 5] (no minimum pairs set). | `experiments/ELO.md` |
| `fase2-sprt-t-static-min4.json` | Match `ab:hash=16,static_min_depth=4` vs `ab:hash=16`. kazakh ruleset, `--tc movetime=5+100`, 15000 pairs, `--opening-plies 4`, SPRT [0, 5] (no minimum pairs set). | `experiments/ELO.md` |
| `fase2-sprt-t-texel-paso9b.json` | Match `ab:hash=16,eval=…/eval-texel-paso9b.yaml` vs `ab:hash=16`. kazakh ruleset, `--tc movetime=5+100`, 20000 pairs, `--opening-plies 4`, SPRT [0, 5] (min 200 pairs). | `experiments/ELO.md` |
| `fase2-sprt-texel-paso9b.json` | Match `ab:hash=16` vs `ab:hash=16,eval=…/eval-texel-paso9b.yaml`. kazakh ruleset, `--tc nodes=20000`, 20000 pairs, `--opening-plies 4`, SPRT [0, 5] (min 200 pairs). | `experiments/ELO.md` |
| `manual/2026-09-18_ancla-externa-toguz-arena.md` | Manual report: attempt to use Toguz Arena (toguzkumalak.com) as Phase 6's external anchor. Conclusion: no usable result (weak rival, limited access, non-resumable games); records three methodology findings for whoever tries it again. | `docs/history/fase-6.md` |
| `manual/2026-09-18_victoria-vs-togyzqumalaq-pro.md` | Manual report: one game (not a measurement) of the project's own engine (`az-gen7` + book), played autonomously via `tk-play`, against the highest-level bot of the commercial app TogyzQumalaq Pro, transcribed by hand by Gonza. Result: win 91:71 by threshold. | not cited in the documentation |
| `manual/2026-09-18_vs-togyzqumalaq-pro.session.json` | Session metadata for the manual game against TogyzQumalaq Pro: rival (`hard bot`), platform, and Gonza's color. Complements the `.md` and the `.tkn` of the same game. | not cited in the documentation |
| `manual/2026-09-18_vs-togyzqumalaq-pro.tkn` | Full `.tkn` notation of the manual game against TogyzQumalaq Pro (result 1-0, score 91:71, termination by threshold). | not cited in the documentation |
| `manual/adquisicion-datos-humanos.md` | Phase 6 Step 5 note: characterizes what acquiring human-game data from PlayOK, igGameCenter and playstrategy.org would require, without running or testing any automated access (pending Gonza's decision on third parties). | not cited in the documentation |
| `manual/master-pro-protocolo.md` | Protocol for measuring by hand, move by move via `tk-play`, against Toguz Kumalak Master Pro (closed Android app, no API or protocol). | not cited in the documentation |
| `spsa-paso9b-trace.csv` | Raw trace of Phase 2 Step 9b's SPSA run: per iteration, `a_k`/`c_k`, score and Elo of the perturbed evaluation pair, and the feature weights (`row_stones`, `tuzdik_pit_1..9`, `parity`, `mobility`, `atsyrau`, `transit`, `big_pit`) at that iteration. | `experiments/ELO.md` |

## Notes

- Long agent specs (paths to `.onnx`/`.safetensors`/`.yaml`/`.tkb`/`.ckpt`)
  are shortened to `…/file-name` in the "What it measures" column, the
  same as `experiments/ELO.md` does; the agent's full spec is always in
  the JSON itself, `config.agents` field.
- The `time_control` field of some Phase 7 files says `unlimited` even
  though the pairing does have a limit (e.g. `simulations=` fixed in the
  agent's spec): that's how the tool recorded it, it isn't an error in
  this index.
- The three `logs/criterio5-kazakh-1000ms.attempt*.log` cited in
  `experiments/ELO.md` (Phase 2 criterion 5's failed attempts) aren't in
  the working tree — no `logs/` directory was generated in this clone —
  so they don't appear in the table above.
