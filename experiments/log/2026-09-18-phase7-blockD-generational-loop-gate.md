# Phase 7 — Block D: generational loop with a gate (2026-09-18)

Windows 11, `--release`, kazakh ruleset. KataGo-style loop (ADR 0019 D7):
each round generates self-play with the current **accepted champion**
(`bins/tk-selfplay`, 15,000 games, 64 simulations, `--opening-plies 4
--temperature 1.0 --temperature-plies 12`), trains over a 2-generation
repetition window (`python/az/train_az.py`, 48 epochs, cosine annealing,
`--patience 48`, the setup B3a measured as better than the campaign's
previous 12 generations), and runs the candidate through the P7-SPRT
protocol's **stage-1** gate (`--tc nodes=1000`, SPRT `[0, 20]`, `α = β =
0.05`, `--opening-plies 8`, cap 600 pairs) against the current champion:
it's only accepted and replaces the champion if it wins. Full log in
`experiments/az-p7-campaign-kazakh.csv`; exact parameters in
`experiments/az-p7-campaign-config.json`. Gate seeds `1048576 * (100 +
gen)`, disjoint from Blocks A and B's.

**This whole block is stage-1 screening, same as Block B.** No figure in
this section is publishable as project Elo (criterion C8): what decides
whether a generation replaces the champion is the SPRT's **verdict**, not
the point estimate. Generations 1-6 ran with 12 arena threads for the
gate and 7-8 with 9 (self-play itself always at 9 threads,
`experiments/az-p7-campaign-config.json`); that doesn't contaminate any
figure because self-play is deterministic by game index and the gate is
measured at `nodes=1000`, not real time — noted here because anyone
reading the CSV directly will see the thread difference between rows.

| gen | pairs | verdict | Elo | 95% CI | gate |
| --- | --- | --- | --- | --- | --- |
| 1 | 129 | H1 | +48.8 | [+16.8, +81.6] | accepted |
| 2 | 100 | H1 | +83.2 | [+46.7, +121.6] | accepted |
| 3 | 279 | H1 | +29.3 | [+7.4, +51.5] | accepted |
| 4 | 476 | H1 | +20.8 | [+4.4, +37.3] | accepted |
| 5 | 600 | undecided | +12.5 | [-2.4, +27.4] | rejected |
| 6 | 370 | H1 | +23.0 | [+4.9, +41.3] | accepted |
| 7 | 557 | H0 | +0.9 | [-14.2, +16.1] | rejected |
| 8 | 100 | H0 | -50.7 | [-88.0, -14.6] | rejected |

Each row pits the candidate generation against whichever champion was
current at that point (not always `az-gen7`: from generation 2 onward the
champion is the previous accepted generation). Block's final champion:
**`az-p7-gen6.onnx`**. No faults (`IllegalMove`/`Timeout`/`Crash`) at any
of the eight gates (`forfeits` at 0 across the eight JSON files). Total
time for the eight gates ≈ 2757 s (~46 min); adding self-play and
training for the eight full rounds (the CSV's `segundos` column) ≈
13,513 s (~3 h 45 min).

Dataset size per generation, so the comparison with Block B below is
traceable (`posiciones_ventana` is the sum of the current and previous
generation, repetition window 2; generation 1 has no previous generation,
so it matches `posiciones_gen`):

| gen | posiciones_gen | posiciones_ventana | val_loss (best epoch) |
| --- | --- | --- | --- |
| 1 | 1,825,742 | 1,825,742 | 3.075221 |
| 2 | 1,801,673 | 3,627,415 | 2.953696 |
| 3 | 1,915,587 | 3,717,260 | 2.768863 |
| 4 | 1,960,926 | 3,876,513 | 2.711262 |
| 5 | 1,945,953 | 3,906,879 | 2.753770 |
| 6 | 1,952,723 | 3,898,676 | 2.781346 |
| 7 | 1,923,381 | 3,876,104 | 2.760652 |
| 8 | 1,924,663 | 3,848,044 | 2.729992 |

Three things worth noting, besides the table:

1. **Pairs to decide grow as the improvement per round shrinks** (129,
   100, 279, 476, 600...). It's the signature of approaching the
   screening's 20 Elo threshold: the smaller the real effect, the more
   games it takes to separate it from noise under the same SPRT
   `[0, 20]`, and that growing trend is what announced the generational
   loop's end before it happened, not a surprise from generations 7-8.
2. **The stopping rule was declared before measuring generation 8: two
   rejections in a row close the block.** Generation 7 (H0) and 8 (H0,
   with negative relative Elo) were those two consecutive rejections, and
   the block closed there instead of continuing to the generation 12
   planned in `docs/history/fase-7.md`. Worth stating explicitly because
   continuing to throw generations until one passes by chance is exactly
   the selection bias that criterion C6's declared-in-advance
   falsifiability (and ADR 0019 D7) exists to avoid: the stopping rule was
   fixed before seeing the data that triggered it, not chosen afterward to
   justify stopping here.
3. **The comparison with Block B is the block's finding.** In Block B
   (row B3b), a network trained from scratch on a single generation of
   data **with no diversity** (fixed opening, argmax) came out at
   **-66.8 Elo** against `az-gen7`. Here, the loop's generation 1 — same
   architecture, the same 48 epochs with cosine annealing, and in fact
   **less** data (1,825,742 positions versus B's dataset's 2,165,446) —
   **beat** `az-gen7` by **+48.8 Elo**. The difference between the two
   experiments is self-play diversity (random openings and temperature,
   Block C) plus the 2-generation repetition window: a swing of
   **~115.6 Elo** (48.8 - (-66.8)) attributable to those two levers and
   not to the epochs, which were already present in both experiments.

### Block D's verdict

Loop closed by its own declared rule, at generation 8 of a planned maximum
of 12, after two consecutive rejections (7 and 8). Resulting champion:
**`az-p7-gen6.onnx`**, which moves to Block E as the candidate to be
measured at stage 2. Since the rest of the block is stage-1 screening,
**no figure in this table enters the project's Elo ladder** (criterion
C8): that's what Block E does, next.

Files: `experiments/az-p7-campaign-kazakh.csv`,
`experiments/az-p7-campaign-config.json`,
`experiments/results/2026-09-18_fase7-D-gen{1..8}-vs-campeona.json` (and
their `.tkn`), `experiments/nets/kazakh/az-p7-gen{1..8}.{onnx,train.json}`.

Reproduction commands (a generic round; `gen` is the generation number,
`campeona` is the network accepted in the previous round or
`az-gen7.onnx` at generation 1):

```sh
cargo build --release -p tk-selfplay -p tk-arena-cli
(cd python/az && uv run python train_az.py)   # ver train_args

# autojuego con la campeona vigente
./target/release/tk-selfplay --net experiments/nets/kazakh/<campeona>.onnx \
  --ruleset kazakh --games 15000 --threads 9 --simulations 64 \
  --opening-plies 4 --temperature 1.0 --temperature-plies 12 \
  --seed $((20260918 + gen * 7919)) --stats \
  --out experiments/datasets/kazakh/selfplay-az-p7-gen<gen>.tkds

# entrenamiento sobre ventana de 2 generaciones (48 épocas, coseno, sin parada temprana)
(cd python/az && uv run python train_az.py \
  --dataset ../../experiments/datasets/kazakh/selfplay-az-p7-gen<gen-1>.tkds \
             ../../experiments/datasets/kazakh/selfplay-az-p7-gen<gen>.tkds \
  --out ../../experiments/nets/kazakh/az-p7-gen<gen> \
  --epochs 48 --lr-schedule cosine --patience 48)

# puerta: SPRT de cribado contra la campeona vigente
./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-p7-gen<gen>.onnx" \
  --agent "az:net=experiments/nets/kazakh/<campeona>.onnx" \
  --ruleset kazakh --pairs 600 --seed $((1048576 * (100 + gen))) \
  --opening-plies 8 --tc nodes=1000 --threads 12 --sprt --elo0 0 --elo1 20 \
  --alpha 0.05 --beta 0.05 --sprt-min-pairs 100 \
  --event fase7-puerta-gen<gen> \
  --out 2026-09-18_fase7-D-gen<gen>-vs-campeona
```

