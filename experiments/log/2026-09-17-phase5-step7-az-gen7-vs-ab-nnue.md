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

Same reading pattern as Phase 4's Step 7: the main match, with the network
as A exactly as the task requests, decides H1 directly (+97.1 Elo [+65.2,
+130.8]). The confirmation, with the labels inverted (control = A, seed
502), decides H0 for the literal question "does the control improve
≥20 Elo?" — but A's relative Elo is strongly negative (-110.4, 95% CI far
from zero, in the same direction and of the same order of magnitude as the
main match), so it is exactly equivalent to H1 for the question that
actually matters ("does `az` improve ≥20 Elo?"). Both matches decided at
the 200-pair minimum (`--sprt-min-pairs`) because the real difference is
large and one-sided, the same as other cases already seen in earlier
phases (Phase 3 Step 4, Phase 4 Step 7).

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

All six central estimates are positive, but they must be read with their
precision in front of them and not presented as six significant wins:
**four** of the six intervals exclude zero (50, 100, 250 and 1000 ms) and
**two include it** (500 ms, [-3.5, +167.4]; 2000 ms, [-7.3, +307.1]).
That's a consequence of the few pairs that fit in the longer controls —
the cost per game rises linearly with the control, so the sample drops
from 60 to 16 pairs — not of the advantage fading: the two affected
central estimates are +77.2 and +124.5. What can be stated is that
**there is no control at which `ab-nnue` regains the lead**, nor a trend
toward it: the 2000 ms point is above the 100 ms one. The spread between
+73.5 and +142.1 doesn't describe a trend but the noise proper to samples
of this size. The SPRT's `movetime=100` (+73.5 Elo in the 60-pair curve,
+97.1 in the SPRT's 200 pairs) falls within the curve's range, neither the
best point nor the worst.

Diagnostic at equal nodes (this is **not** the brief's criterion, just
context): `nodes=5000`, 40 pairs, +53 =10 -17, **+168.4** [+100.3,
+251.3]; `nodes=20000`, 24 pairs, +30 =8 -10, **+154.1** [+58.6, +279.3].
`az` also wins at equal nodes, and by a wider margin than at equal clock —
an expected reading because at an equal node count the network's
inference cost isn't charged — but `az`'s advantage **doesn't depend** on
that cost difference, because it wins equally at equal clock across the
six controls measured.

No faults (`illegal-move`/`timeout`/`crash`) for either agent in any of
the ten matches in this section (`forfeits` at 0 in the ten JSON files:
the two from the SPRT and the eight from the curve/diagnostic). Total
time for the two SPRT matches: 581.6 s (main, 909.7 M nodes) + 577.3 s
(confirmation) ≈ 1159 s (~19.3 min).

**Brief's acceptance criterion for Phase 5 met.** What decides it is the
formal SPRT at `movetime=100`: +97.1 Elo [+65.2, +130.8], direct H1, and
the confirmation with inverted labels in the same direction. `az` beats
`ab-nnue` **at equal wall-clock time**, with the network's inference cost
included, which is exactly what the brief requires.

On "starting from which control": the criterion is met **across the whole
measured range**, from 50 to 2000 ms, in the sense that the six estimates
are positive and no control favors `ab-nnue`. With individual statistical
rigor, the strong claim holds at **four** of the six controls (50, 100,
250 and 1000 ms), where the interval excludes zero; at 500 and 2000 ms the
sample (32 and 16 pairs) isn't enough to claim it separately, even though
the central estimates are +77.2 and +124.5. Stated as conservatively as
possible: there is no evidence of any control where the classical agent
is still the best, and there is significant evidence favoring `az` at
four of the six points measured beyond the SPRT.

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

