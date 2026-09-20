# Phase 5 — Step 7: `az` (gen7) vs `ab-nnue` (SPRT at equal clock), 2026-09-17

Windows 11, 16 logical threads (`--threads 10`), `--release`, **kazakh**
ruleset (`tk-arena-cli`'s default), random openings of 4 half-moves
(default), control **movetime=100** (declared before measuring the curve,
so it wasn't picked after the fact — it's the same control the whole
generational campaign was measured with, `experiments/az-training.md`),
commit `fd46d8e`. SPRT with `elo0=0, elo1=20, α=β=0.05`,
`--sprt-min-pairs 200` (the same bar as Phase 4's acceptance criterion,
not the `elo1=5` of the generic SPRT used in other phases); cap of 400
pairs per match. Agents compared: `az:net=experiments/nets/kazakh/az-gen7.onnx`
(champion network of a 15-generation self-play campaign, chosen for its
record against `ab-nnue` — rounds 10 and 14 of the journal, +124.5 Elo
with 32 pairs in the campaign, +164.8 [+106.5, +233.4] with 60 pairs in
the playoff) vs `ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors`
(best classical agent, Phase 4 Step 7).

| Question | Spec A vs B | Pairs played | Relative Elo (A) | 95% CI | LLR | SPRT verdict | File |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Does the network improve ≥20 Elo over the control? (main match, A = network, order requested in the task) | `az:net=…/az-gen7.onnx` vs `ab-nnue:nnue=…/nnue-v3.safetensors` | 200 | **+97.1** | [+65.2, +130.8] | +7.11 | **H1** | `experiments/results/2026-09-17_fase5-paso7-az-vs-abnnue.json` |
| Does the control improve ≥20 Elo over the network? (confirmation, order inverted, A = control) | `ab-nnue:nnue=…/nnue-v3.safetensors` vs `az:net=…/az-gen7.onnx` | 200 | -110.4 | [-142.9, -79.6] | -11.00 | H0 (equivalent to H1 for "the network improves" when the order is inverted) | `experiments/results/2026-09-17_fase5-paso7-abnnue-vs-az-confirmacion.json` |

Same reading pattern as Phase 4's Step 7: the main match (network = A)
decides H1 directly (+97.1 [+65.2, +130.8]). The confirmation (control =
A, seed 502) decides H0 for "does the control improve?", but A's Elo is
strongly negative (-110.4, CI off zero, same direction/magnitude) —
equivalent to H1 for "does `az` improve?". Both decided at the 200-pair
minimum, same pattern as Phase 3 Step 4 and Phase 4 Step 7.

Full curve at equal wall-clock time of `az-gen7` against `ab-nnue` (the
campaign's seeds and openings, not this SPRT's; measured before the SPRT
so the control wasn't picked after the fact), no faults in any of the
eight measurements:

| Control | Pairs | Score | Elo | 95% CI |
| --- | --- | --- | --- | --- |
| `movetime=50` | 60 | +80 =6 -34 | +140.4 | [+83.1, +206.0] |
| `movetime=100` | 60 | +69 =7 -44 | +73.5 | [+15.5, +135.8] |
| `movetime=250` | 40 | +52 =7 -21 | +142.1 | [+76.3, +219.3] |
| `movetime=500` | 32 | +34 =10 -20 | +77.2 | [-3.5, +167.4] |
| `movetime=1000` | 24 | +28 =6 -14 | +104.4 | [+1.2, +230.1] |
| `movetime=2000` | 16 | +20 =3 -9 | +124.5 | [-7.3, +307.1] |

All six central estimates are positive; **four** of the six intervals
exclude zero (50, 100, 250, 1000 ms), **two include it** (500 ms,
[-3.5, +167.4]; 2000 ms, [-7.3, +307.1]) — a sample-size effect (60 down
to 16 pairs at longer controls), not fading advantage: those central
estimates are still +77.2 and +124.5. No control shows `ab-nnue` regaining
the lead, nor a trend toward it. The SPRT's `movetime=100` (+73.5 in the
60-pair curve, +97.1 in the SPRT's 200 pairs) falls within the curve's
range.

Diagnostic at equal nodes (not the brief's criterion, context only):
`nodes=5000`, 40 pairs, +53 =10 -17, **+168.4** [+100.3, +251.3];
`nodes=20000`, 24 pairs, +30 =8 -10, **+154.1** [+58.6, +279.3]. `az`
wins by a wider margin at equal nodes (inference cost not charged), but
its advantage doesn't depend on that, since it also wins at equal clock
across all six controls.

No faults in any of the ten matches in this section. Total time for the
two SPRT matches: 581.6 s (main, 909.7 M nodes) + 577.3 s (confirmation)
≈ 1159 s (~19.3 min).

**Brief's acceptance criterion for Phase 5 met**: the formal SPRT at
`movetime=100` (+97.1 [+65.2, +130.8], direct H1) plus the inverted
confirmation. `az` beats `ab-nnue` at equal wall-clock time, inference
cost included.

The criterion holds across the whole measured range (50-2000 ms, all six
estimates positive, no control favors `ab-nnue`); with individual
statistical rigor it holds strongly at four of the six controls (50, 100,
250, 1000 ms) and the 500/2000 ms samples (32/16 pairs) aren't large
enough to claim separately, though their central estimates (+77.2,
+124.5) are also positive.

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli -p tk-agents -p tk-net

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --pairs 400 --seed 501 --tc movetime=100 --threads 10 \
  --sprt --elo0 0 --elo1 20 --sprt-min-pairs 200 \
  --out 2026-09-17_fase5-paso7-az-vs-abnnue

./target/release/tk-arena-cli match \
  --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --pairs 400 --seed 502 --tc movetime=100 --threads 10 \
  --sprt --elo0 0 --elo1 20 --sprt-min-pairs 200 \
  --out 2026-09-17_fase5-paso7-abnnue-vs-az-confirmacion
```

