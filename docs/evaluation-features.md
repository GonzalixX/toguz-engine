# Evaluation features (`tk-eval`, ADR 0012)

Exact definition of each feature in `tk_eval::evaluate`, its range, and its default weight. Weights are in **hundredths of a stone per unit** (`Score`, ADR 0009), except for thresholds and pit counts, which are stones or pits. Every feature is computed as `f(us) − f(rival)` with "us" = the side to move, so the evaluation is antisymmetric: the same position with the turn swapped gives the opposite value, and the mirrored position (rows, kazans, tuzdiks, and turn swapped) gives the same value. `tests/eval.rs` checks this on random positions across the four rulesets.

The evaluation **does not** check whether the position is terminal: the search calls `is_terminal` beforehand and, if it is, uses `terminal_score(outcome, side)` = stone margin from `Outcome` (kazans as-is when the threshold is reached; Q3 closed for Phase 2 in ADR 0012).

## Weights file

Flat `key: value` format, one key per line, comments with `#`, blank lines and `---` ignored. It is a subset of YAML: any YAML tool can read it. Missing keys keep their default value; an unknown key or an out-of-range value is an error. `experiments/configs/eval-default.yaml` contains exactly `Weights::default()` (test `default_weights_file_matches_default`). API: `Weights::from_yaml`, `Weights::load(path)`, `Weights::to_yaml`, `Weights::set(key, value)` (also accepts the aliases `row` = `row_stones` and `tuzdik` = all nine `tuzdik_pit_*` at once), `Weights::get`.

From the arena: `greedy-eval:kazan=120,mobility=0` accepts any of these keys; the `ab` agent also accepts `eval=<path>` to load a full file.

## Features

| Key | Feature | Definition (`f`) | Range of `f(us) − f(rival)` | Default |
| --- | --- | --- | --- | --- |
| `kazan` | Kazan difference | Stones in our own kazan | −162 … +162 | 100 |
| `row_stones` | Stones in play | Stones in our own row | −162 … +162 | 33 |
| `tuzdik_pit_1` … `tuzdik_pit_9` | Tuzdik per pit | Weight of pit `k` (1..9, numbered as the rival row, same numbering as in move notation and TK-FEN) if we have a tuzdik there; 0 otherwise | ±max(weight) | 1088, 1359, 518, 189, 22, 276, 412, 32, 280 |
| `parity` | Parity | Number of **rival** pits with an odd count minus our own odd pits (an odd rival pit is a capture target: our last stone leaves it even) | −9 … +9 | 65 |
| `mobility` | Mobility / tempo | Our own playable pits (non-empty and not the rival's tuzdik) minus the rival's playable pits, evaluating the rival as if it were their turn to move. With mandatory tuzdik this matches the number of legal moves | −9 … +9 | 380 |
| `atsyrau` | Proximity to the rival's atsyrau | `max(0, atsyrau_threshold − stones in the rival's row)` minus the symmetric term for our own row | −threshold … +threshold | 91 |
| `atsyrau_threshold` | (threshold, stones) | Row stone count at which the previous term starts counting | 0 … | 12 |
| `transit` | Stones in transit | Stones in the last `transit_pits` pits of our own row (the ones that will sow onto the rival's side) minus the rival's | −162 … +162 | −11 |
| `transit_pits` | (count, pits) | How many end pits count as "in transit" | 0 … 9 | 3 |
| `big_pit` | Large pits | Our own pits with ≥ `big_pit_threshold` stones minus the rival's large pits. With a positive weight, a large pit of our own is an asset (threat to empty it onto the rival's side); with a negative weight, a liability. The sign is decided by measurement (Phase 2 plan §Step 9) | −9 … +9 | −335 |
| `big_pit_threshold` | (threshold, stones) | Stone count from which a pit is "large" | 0 … | 12 |

Notes:

- **Tuzdik per pit.** The brief records the masters' hierarchy (5-6-7 > 3-4 > 2-8 > 1) and Toguz Arena's discrepancy (pit 3 is optimal for "traffic"). Pit 9 can never be a tuzdik under the default rulesets (`forbid_last_pit_tuzdik`), its weight is only used with rulesets that allow it. Step 9 measured (SPRT) the uniform weight as the winner against the masters' hierarchy; since Step 9b the nine weights are Texel-tuned (`experiments/log/2026-09-13-phase2-ab-classical-search.md` §Step 9b) and are no longer uniform among themselves. The previous weight sets remain in `experiments/configs/eval-tuzdik-*.yaml` and `experiments/configs/eval-pre-paso9b.yaml`.
- **Parity** has its weight Texel-tuned in Step 9b (`experiments/log/2026-09-13-phase2-ab-classical-search.md` §Step 9b); before the tuning it had been disabled (weight 0) since Step 9 due to lack of SPRT-proven improvement.
- **Mobility** is the brief's tempo feature ("whoever runs out of useful moves loses stones"). It is counted by playable pits, without generating moves: same value with mandatory tuzdik and O(9) per side.
- **Atsyrau.** When the rival's row falls below the threshold, each missing stone is worth `atsyrau` hundredths: it brings the rival closer to running out of moves (atsyrau, ADR 0005) and reflects that the stones it still has will largely end up on our side.
- The result is **saturated** at `±Score::MAX_MARGIN` (±162 stones), so no weight set produces a value outside the range of real margins.

## Cost

Two passes over 9 pits (one per side), with no move generation or allocation: `benches/eval.rs` (group `evaluate`) measures the cost per position; results in `benches/RESULTS.md`.
