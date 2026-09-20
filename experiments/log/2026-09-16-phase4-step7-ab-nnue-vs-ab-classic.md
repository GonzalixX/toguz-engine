# Phase 4 — Step 7: `ab-nnue` vs `ab-classic` (SPRT at fixed nodes), 2026-09-16

Windows 11, 16 logical threads (`--threads 15`), `--release`, **kazakh**
ruleset, random openings of 4 half-moves, `--tc nodes=5000` (node-based
control, not clock-based: NNUE inference is ~145x slower per node than
classical evaluation — `docs/adr/0015-nnue.md`, addendum "Paso 6" — so a
fixed `movetime` would mostly measure that implementation speed
difference, not the network's quality; at 5000 nodes an `ab-nnue` move
takes ≈70 ms), commit `826f066`. SPRT with `elo0=0, elo1=20, α=β=0.05`
(`min_pairs=200`, required by Phase 4's acceptance criterion, not the
`elo1=5` of the generic SPRT used in other phases); cap of 2000 pairs per
match. Agents compared: `ab-classic` (control) vs
`ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors` (the third
training round's network, the one that gave +70.0 Elo [+48.6, +91.9] in
the earlier quick check at 400 pairs/`depth=4`, no SPRT).

Before the real SPRT, a 30-pair test match (no `--sprt`, no `--out` in the
record, seed 15, `experiments/results/` temporary and outside the
repository for inspection) confirmed both agents play legal games, no
`illegal-move`/`timeout`/`crash` (`forfeits` at 0 on both sides), at a
practical pace (~28.7 s for 60 games, ~0.48 s/game).

| Question | Spec A vs B | Pairs played | Relative Elo (A) | 95% CI | LLR | SPRT verdict | File |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Does the control improve ≥20 Elo over the network? (order as the task requested, A = control) | `ab-classic` vs `ab-nnue:nnue=…/nnue-v3.safetensors` | 200 | -223.7 | [-262.5, -189.3] | -26.20 | H0 (equivalent to H1 for "the network improves" when the order is inverted, see note) | `experiments/results/2026-09-16_paso7-ab-nnue-vs-ab-classic.json` |
| Does the network improve ≥20 Elo over the control? (confirmation, order inverted, A = network) | `ab-nnue:nnue=…/nnue-v3.safetensors` vs `ab-classic` | 200 | **+194.3** | [+160.9, +231.4] | +18.91 | **H1** | `experiments/results/2026-09-16_paso7-ab-nnue-vs-ab-classic-confirmacion.json` |

Same reading pattern as Phase 3's Step 4: the first match (A = control as
requested) decided H0 for "does A improve ≥20 Elo?", but A's Elo is
strongly negative (-223.7, CI off zero) — equivalent to H1 for "does
`ab-nnue` improve?". The confirmation (network = A, seed 21) decides H1
directly (+194.3 [+160.9, +231.4]), consistent with the first run
(~194-224 Elo) and with the earlier quick check (+70.0 Elo at `depth=4`;
the margin widens at fixed nodes vs fixed depth). Both decided at the
200-pair minimum, same pattern as Phase 3 Step 4 and Phase 2's
`eval-tuzdik-arena`/`extend=2`/`extend=10`.

No faults for either agent in either match. Total time: 28.7 s (test
match, 30 pairs) + 171.0 s (first run, 266.7 M nodes) + 178.1 s
(confirmation, 278.4 M nodes) ≈ 378 s (~6.3 min).

**Brief's acceptance criterion for Phase 4 met**: the confirmation
decides H1 directly (+194.3 [+160.9, +231.4]), the literal-order run is
equivalent (H0, -223.7 for the control). Closing Phase 4 and making
`ab-nnue` the default agent is left to the coordinator's judgment; this
measurement doesn't change code.

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli -p tk-agents

# smoke-test match (not saved as a file, only confirms there are no forfeits)
./target/release/tk-arena-cli match \
  --agent ab-classic --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --ruleset kazakh --tc nodes=5000 --pairs 30 --seed 15 --threads 15 --quiet

./target/release/tk-arena-cli match \
  --agent ab-classic --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" \
  --ruleset kazakh --tc nodes=5000 --sprt --elo0 0 --elo1 20 \
  --pairs 2000 --seed 20 --threads 15 --quiet \
  --out 2026-09-16_paso7-ab-nnue-vs-ab-classic

./target/release/tk-arena-cli match \
  --agent "ab-nnue:nnue=experiments/nets/kazakh/nnue-v3.safetensors" --agent ab-classic \
  --ruleset kazakh --tc nodes=5000 --sprt --elo0 0 --elo1 20 \
  --pairs 2000 --seed 21 --threads 15 --quiet \
  --out 2026-09-16_paso7-ab-nnue-vs-ab-classic-confirmacion
```

