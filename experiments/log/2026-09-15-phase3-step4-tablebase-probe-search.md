# Phase 3 — Step 4: tablebase probe in the search (SPRT at fixed nodes), 2026-09-15

Windows 11, 16 logical threads (`--threads 15`), `--release`,
**bestemshi** ruleset (mandatory: it's where generated tablebases exist,
`s = 0..20` in `experiments/tablebases/bestemshi/`, ~3.8 GiB, verified in
Step 3), random openings of 4 half-moves, `--tc nodes=20000` (node-based
control, required by the brief's acceptance criterion for this step, not
clock-based), commit `b7a984d`. SPRT with `elo0=0, elo1=5, α=β=0.05`
(`min_pairs=200`); cap of 2000 pairs per match. Agents compared, identical
except for the probe: `ab` (control, no probe) vs
`ab:tb=experiments/tablebases/bestemshi` (with probe, ADR 0014, Phase 3
plan's Step 4).

Before the real SPRT, a 30-pair test match (no `--sprt`, no `--out`, seed
15) confirmed both agents play legal games, no
`IllegalMove`/`Timeout`/`Crash`, and at a practical pace (~35 s for 60
games, ~0.58 s/game) — no need to lower `nodes=` or `--pairs` from the
starting values the task suggested.

| Question | Spec A vs B | Pairs played | Relative Elo (A) | 95% CI | LLR | SPRT verdict | File |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Does the control improve ≥5 Elo over the probe? (order as the task requested, A = control) | `ab` vs `ab:tb=experiments/tablebases/bestemshi` | 200 | -251.9 | [-292.8, -216.2] | -7.66 | H0 (equivalent to H1 for "the probe improves" when the order is inverted, see note) | `experiments/results/2026-09-15_paso4-tb-probe-vs-control.json` |
| Does the probe improve ≥5 Elo over the control? (confirmation, order inverted, A = probe) | `ab:tb=experiments/tablebases/bestemshi` vs `ab` | 200 | **+263.4** | [+226.8, +305.8] | +7.90 | **H1** | `experiments/results/2026-09-15_paso4-tb-probe-vs-control-confirmacion.json` |

Same reading pattern as Texel's Step 9b (above, Phase 2): the first match
was launched with label A = control exactly as the task specifies, and
the SPRT decided H0 for the literal question "does A improve ≥5 Elo over
B?" — but A's relative Elo is strongly negative with a 95% CI far from
zero (A loses clearly, no tie or ambiguity), so this is exactly equivalent
to H1 for the question that actually matters ("does the probe improve
≥5 Elo?"). The confirmation, launched with the labels inverted (probe = A,
seed 21) so the table reads in the right direction, decides H1 directly
and with a magnitude consistent with the first run (~252-263 Elo, even in
the pentanomial: `[124,0,76,0,0]` in the first run and `[0,0,72,0,128]` in
the confirmation, both fully one-sided). Both matches decided at the
200-pair minimum (`--sprt-min-pairs`) because the real difference is large
and one-sided, the same as other cases already seen in Phase 2
(`eval-tuzdik-arena`, `extend=2`/`extend=10`/`algo=mtdf`).

No faults (`illegal-move`/`timeout`/`crash`) for either agent in either
match (`forfeits` at 0 in both JSON files). Total time: 120.0 s (first
run, 363.2 M nodes) + 112.3 s (confirmation, 348.7 M nodes) ≈ 232 s
(~3.9 min), plus the 30-pair test match (~35 s).

**Brief's acceptance criterion for Step 4 met**: SPRT at fixed nodes,
Bestemshi ruleset, probe enabled against disabled, with positive and
significant Elo favoring the probe (+263.4 [+226.8, +305.8], direct H1
verdict in the confirmation; the run with the task's literal order is
equivalent, H0 with -251.9 Elo for the control). With this evidence,
enabling the probe by default in the Bestemshi ruleset is left to the
coordinator's judgment (this measurement doesn't change code, per the
task's scope).

Reproduction commands:

```sh
cargo build --release -p tk-arena-cli -p tk-agents

# smoke-test match (not saved as a file, only confirms there are no forfeits)
./target/release/tk-arena-cli match \
  --agent ab --agent "ab:tb=experiments/tablebases/bestemshi" \
  --ruleset bestemshi --tc nodes=20000 --pairs 30 --seed 15 --threads 15 --quiet

./target/release/tk-arena-cli match \
  --agent ab --agent "ab:tb=experiments/tablebases/bestemshi" \
  --ruleset bestemshi --tc nodes=20000 --sprt --elo0 0 --elo1 5 \
  --pairs 2000 --seed 20 --threads 15 --quiet \
  --out 2026-09-15_paso4-tb-probe-vs-control

./target/release/tk-arena-cli match \
  --agent "ab:tb=experiments/tablebases/bestemshi" --agent ab \
  --ruleset bestemshi --tc nodes=20000 --sprt --elo0 0 --elo1 5 \
  --pairs 2000 --seed 21 --threads 15 --quiet \
  --out 2026-09-15_paso4-tb-probe-vs-control-confirmacion
```

