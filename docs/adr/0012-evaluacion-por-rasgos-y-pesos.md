# ADR 0012 — Linear-feature evaluation, file-based weights, and terminal-position value

- **Status:** Accepted
- **Date:** 2026-09-13
- **Phase:** 2

## Current status (2026-09-20)

The feature set, the weights-file format, and the terminal-value
convention (kazans as-is, closing Q3 for Phase 2) stand. The default
weights are no longer Step 9's hand-set/SPRT-tuned values: the
2026-09-14 addendum replaces them with Texel-tuned weights (joint
logistic regression on self-play data), validated by SPRT and
fixed-time confirmation. A follow-up SPSA pass (2026-09-15 addendum)
found no improvement with the default gain constants and left
`Weights::default()` unchanged; relaunching with larger constants is
undecided and not tracked in `docs/roadmap.md` as of this session.

## Context

Phase 1's evaluation (`tk-eval`, material + tuzdik) was a minimum for
`greedy-eval`. Brief §5, Phase 2 lists the initial features, requires
documenting them in `docs/evaluation-features.md` with weights
adjustable from a file, and points out two domain facts: the tuzdik's
value depends on the pit (masters: 5-6-7 > 3-4 > 2-8 > 1; Toguz Arena:
3 is optimal) and the endgame is a *zugzwang* one, with tempo as a
first-order feature. It also remains to be decided how the search
should value stones still on the board when a game ends by threshold
(open question Q3 in `docs/rules-open-questions.md`). Brief §7.6
requires every experiment configuration to be a versioned YAML file;
ADR 0010 D3 avoided `serde` while only JSON needed to be written.

## Options

Features: (1) linear with integer weights, (2) a value table per pit
and phase, (3) automatic tuning from the start (Texel/SPSA). Weights
file: (a) `serde` + `serde_yaml`/`toml`, (b) a flat `key: value` YAML
subset with an in-house parser, (c) command-line arguments. Terminal
value on threshold: (i) kazans as-is (what the core and the arena
record), (ii) distribute each row to its owner, (iii) distribute
everything to the winner.

## Decision

- **Linear features**, all from the mover's point of view,
  antisymmetric (`evaluate(p) == -evaluate(mirror of p)`), computed in
  a single pass over the 18 pits with no memory allocation. `i16`
  weights in hundredths of a stone. Initial list (exact definitions in
  `docs/evaluation-features.md`):
  - kazan difference; own-row stone difference;
  - tuzdik: **one weight per pit** (`tuzdik_pit_1..9`) applied to one's
    own and subtracted for the opponent's, so as to measure the
    hierarchy from masters against Toguz Arena's;
  - parity: number of opponent pits with an odd count (capture target)
    minus own odd pits;
  - mobility: own legal moves minus the opponent's (the opponent
    evaluated as if it were their turn);
  - proximity to the opponent's atsyrau: growing bonus as stones in the
    opponent's row fall below a threshold;
  - stones in transit: stones in the last `k` own pits (those about to
    sow into the opponent's side);
  - large opponent pits: opponent pits with ≥ `t` stones (threat of
    emptying onto our side), and its mirror.
- The thresholds (`k`, `t`, atsyrau threshold) are also weights in the
  file. Initial weights set by hand; tuned by SPRT. Texel/SPSA is not
  part of this phase.
- **Weights file**: flat `key: value` format (integers), comments with
  `#`, blank lines allowed; unknown keys or out-of-range values are an
  error. It is a subset of YAML, so `experiments/configs/*.yaml` files
  are readable by any tool and satisfy brief §7.6 without adding
  `serde`. `Weights::default()` and `experiments/configs/eval-default.yaml`
  must match (test). If a later phase needs nested YAML, `serde` is
  added with its own ADR.
- **Terminal value (closes Q3 for Phase 2)**: `terminal_score(outcome, side)`
  = the core's `Outcome::margin`. On ending by threshold, kazans
  **as-is**, with no distribution of the board. Reason: it is exactly
  the score the arena records and on which Elo is computed; valuing
  terminal positions with a different split would misalign the search
  from what is being optimized. Adjudication by `max_plies` and
  atsyrau already distribute in the core (ADR 0005). Phase 3 may reopen
  Q3 if the endgame tables need to separate score and position.
- Evaluation does **not** check whether the position is terminal: the
  search calls `is_terminal` first (same contract as in Phase 1).

## Consequences

- `tk-eval` goes from 3 weights to ~25, all documented and versioned
  with the experiment configuration that used them.
- Antisymmetry lets a single `evaluate` serve both colors and enables an
  automatic mirror test on random positions.
- Measuring mobility requires generating the opponent's legal moves: ≈
  two generations per evaluation. If Step 4's benchmark flags it as a
  bottleneck, it is replaced with a count of non-empty pits
  (approximation) and the Elo loss is measured.
- Q3 is **closed for Phase 2** with option (i); the
  `docs/rules-open-questions.md` entry is updated, not deleted.

## Addendum (2026-09-14) — weights tuned via Texel (Step 9b)

The "SPRT tuning, unless time allows" from the Decision section was
indeed carried out: plan Step 9b (`docs/history/fase-2.md`), approved by
Gonza on 2026-09-13. Component-by-component SPRT tuning (Step 9) tunes
one weight at a time and does not see interactions between features;
for this iteration it is replaced with a joint tuning of the 15 free
weights (`kazan` fixed at 100 as the scale) via logistic regression on
self-play data (Texel tuning).

**Methodology.** `tk-tools dataset` generates a CSV from self-play TKN
games: for every position after the opening, a short search is run and
the **PV leaf** is taken (the "quiet" position whose static evaluation
matches the value returned by the search), together with the game's
result and the exportable features from `tk_eval::features`
(`features(pos, rs, &Weights) -> Features`, with
`evaluate == Σ weight·feature` exactly). `python/tuning/texel.py`
first fits the sigmoid scale `K` with the current weights and then the
15 free weights via L-BFGS-B, minimizing the log-loss of `σ(K·eval)`
against the result. Validation: fixed-node SPRT plus fixed-time
confirmation against the current weights, as the plan requires before
touching `Weights::default()`.

**Data and tuning result.** Corpus
`experiments/corpus/texel-{a,b,c}.tkn` (~512k positions), log-loss
0.4949 → 0.4267 (`experiments/configs/eval-texel-paso9b.yaml`).
Validation recorded in
`experiments/log/2026-09-13-phase2-ab-classical-search.md` §Step 9b: fixed-node SPRT
(LLR +2.95, H1-equivalent after correcting the match orientation) and
fixed-time confirmation (+36.6 Elo, 95% CI [+21.6, +51.7], 839 pairs,
H1 direct) of the Texel candidate over Step 9's weights. Both controls
favor the candidate: it meets the plan's validation criterion.

New default values (`Weights::default()` in
`crates/tk-eval/src/weights.rs` and
`experiments/configs/eval-default.yaml`; identical, aside from `i16`
rounding, to those in
`experiments/configs/eval-texel-paso9b.yaml`)[^paso9b-pendiente]:

| Weight | Step 9 (previous) | Step 9b (Texel) |
| --- | --- | --- |
| `row_stones` | 10 | 33 |
| `tuzdik_pit_1` | 280 | 1088 |
| `tuzdik_pit_2` | 280 | 1359 |
| `tuzdik_pit_3` | 280 | 518 |
| `tuzdik_pit_4` | 280 | 189 |
| `tuzdik_pit_5` | 280 | 22 |
| `tuzdik_pit_6` | 280 | 276 |
| `tuzdik_pit_7` | 280 | 412 |
| `tuzdik_pit_8` | 280 | 32 |
| `tuzdik_pit_9` | 280 | 280 (unchanged, see note) |
| `parity` | 0 | 65 |
| `mobility` | 20 | 380 |
| `atsyrau` | 30 | 91 |
| `atsyrau_threshold` | 12 | 12 (unchanged) |
| `transit` | 5 | **−11** |
| `transit_pits` | 3 | 3 (unchanged) |
| `big_pit` | 10 | **−335** |
| `big_pit_threshold` | 12 | 12 (unchanged) |

Step 9 had left the tuzdik uniform (280 across all nine pits) and
parity disabled (weight 0) for lack of SPRT evidence of an improvement
on activating it; Texel does find signal to differentiate the tuzdik
per pit and to activate `parity`, `mobility`, `atsyrau`, `transit`, and
`big_pit` with non-trivial values, all tuned jointly.

Two observations about the result, not about the methodology:

- **`transit` and `big_pit` come out negative**, in the opposite
  direction from what this ADR's Decision section describes (stones in
  transit and own large pits as an asset, with a positive weight) and
  from what Step 9 set by SPRT (both positive, 5 and 10). The joint
  tuning finds that, given the rest of the features already in the
  evaluation, having stones concentrated in one's last pits or a large
  own pit correlates with a worse outcome in the self-play data,
  probably because both are also the signal the opponent uses to
  direct their captures against us. SPRT and fixed-time validation
  confirm the Elo improvement of the weight vector as a whole; there is
  not, for now, an isolated reading of why each individual sign helps.
- **`tuzdik_pit_9` did not move from the reference value (280).**
  `Ruleset::kazakh()` sets `forbid_last_pit_tuzdik: true`
  (`crates/tk-core/src/ruleset.rs`), so pit 9 is never a tuzdik in any
  position of the Kazakh ruleset: the `tuzdik_pit_9` feature is always
  zero throughout the self-play corpus, and tuning has no information
  from which to estimate it. This is a limitation of the data (the
  ruleset makes that weight unobservable), not a substantive result: it
  should not be read as pit 9 "not mattering" for the tuzdik, only that
  this methodology can say nothing about it under `kazakh()`.

Step 9's values (the ones this iteration replaces) are preserved in
`experiments/configs/eval-pre-paso9b.yaml`.

**Work in progress, no result yet.** The plan (Step 9b) foresees a
later iteration with SPSA (`python/tuning/spsa.py`) that starts from
these same Texel weights and optimizes Elo directly via
`tk-arena-cli match` at fixed nodes (θ⁺ against θ⁻ per iteration),
instead of log-loss on self-play. It has not been run yet; its result,
if it improves on these weights, will be another addendum to this same
ADR.

[^paso9b-pendiente]: When writing this addendum, `experiments/configs/eval-default.yaml` and `crates/tk-eval/src/weights.rs` were being updated in parallel; the table uses the values from `experiments/configs/eval-texel-paso9b.yaml`, which are the ones that must also end up as the default values.

## Addendum (2026-09-15) — SPSA on the Texel weights: negative result

The "work in progress" from the previous addendum was run (commit
`9a6f943`): `python/tuning/spsa.py` starting from Step 9b's Texel
weights, 40 iterations × 150 pairs (`--nodes 20000 --threads 6 --seed 21`,
the script's default gain constants `a=2.0, c=10.0`). The final
candidate, after rounding to integers, turned out **exactly equal** to
the starting weights across all 19 keys — the default gain constants
are too conservative for the magnitude range of these weights (from 11
for `transit` to 1359 for `tuzdik_pit_2`) relative to the noise of a
head-to-head game at 150 pairs per iteration. The validation SPRT
(equivalence test A=A, `elo0=0, elo1=5`) decides H0 (very extreme LLR
at the 200-pair minimum).

Per the step's criterion (D5): **`Weights::default()` and
`eval-default.yaml` are not touched**; the current weights remain
Step 9b's Texel ones. This is not evidence that SPSA "loses" to Texel
in a strong sense — it never got to explore the weight space with this
budget — but rather that the experiment, as launched, had no room to
move. The attempt's YAML is kept at
`experiments/configs/eval-spsa-paso9b.yaml` as a record of the negative
experiment, brief §8. Relaunching with larger `a`/`c` constants remains
pending the coordinator's decision on whether it is worth it; it has
not been done in this session. Full detail, convergence trace, and
reproduction commands in
`experiments/log/2026-09-13-phase2-ab-classical-search.md` §"Step 9b — SPSA on the
Texel weights".
