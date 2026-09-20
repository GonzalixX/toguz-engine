# Phase 7 Plan — Measure well, then improve the network

Reference: `docs/history/project-brief.md` §5 defines no phase after 6
(`docs/history/fase-6.md` §Closing). As Phase 6 already did on reaching
the end of the brief, this phase sets its own criteria.

## Context

The champion network `az-gen7` beats `ab-nnue` by 73-142 Elo at equal
real time (`experiments/az-training.md` Ronda 15). It's a real but
modest margin, produced by a campaign of a few hours of laptop GPU
over a network of 129,547 parameters: there's no sign of being close
to a ceiling.

The diagnostic that opens this phase found four things, all measured
before writing this plan:

1. The network is **undertrained**: 12 of 12 generations exhausted
   their 16 epochs without early stopping ever triggering, in 6 of 12
   the validation minimum falls on the last epoch, and the train/val
   gap is 2-6%.
2. The policy target **saturates to an exact one-hot** in `f32`
   (`docs/adr/0016-mcts-gumbel-alphazero.md`, addendum 2026-09-18 §1).
3. Self-play **has no diversity**: every game starts from the same
   initial position, always with argmax (no temperature, no random
   opening).
4. What conditions everything else: **every decision in the previous
   campaign was made with matches of 24-60 pairs**, whose noise floor,
   measured by its own null control (Phase 5, round 8, two
   byte-for-byte identical networks), is **~±91 Elo**.

## Objective

Two-fold, and in this strict order: **build a measurement instrument
that distinguishes 20 Elo, and only then use it** to test improvements
on points 1-3 of the diagnostic. This phase's deliverable isn't
necessarily a better network — it's a validated measurement protocol,
plus the honest verdict of whatever fits within the available budget.

**Budget: 6-8 h of machine time.** The self-play `.tkds` format (ADR
0016 D5) is authorized to move up to version 2 within this phase.

## The P7-SPRT protocol

Two stages, in the style of Fishtest's mandatory STC→LTC procedure
(ADR 0019 D1), with the second at fixed N so the published number is
honest (ADR 0019 D3):

| | Stage 1 — screening | Stage 2 — decision |
| --- | --- | --- |
| Control | `--tc nodes=1000` (deterministic, immune to machine load) | `--tc movetime=100` |
| Method | **SPRT**, `--elo0 0 --elo1 20`, `--alpha 0.05 --beta 0.05` | **Fixed N, without `--sprt`** |
| `--pairs` | 600 (cap) | 600 |
| `--sprt-min-pairs` | 100 | n/a |
| Criterion | `H1` verdict | `elo_ci95[0] > 0` |
| Measured cost (Block A) | 1.3-8 min per run | ~25 min per run at 400 pairs |
| Does it enter `experiments/ELO.md`? | No, it's internal *bookkeeping* | Yes |

`elo0 = 0`, `elo1 = 20` in stage 1 (justified with the variance
measured in ADR 0019 D2): the project's usual default (`elo1 = 5`)
would need ~7,280 pairs just to accept the null, more than 4 h;
`[0, 20]` decides in 66-456 pairs across the whole range of interest
measured in Block A, and it's what OpenBench recommends for
low/medium strength engines. Its dead zone at +10 real Elo is
deliberate: screening must discard improvements too small to be worth
it within this budget, not just null improvements.

### Non-negotiable rules

- **A seed is never reused between stages of the same candidate.**
  That's what makes it legitimate to multiply the two stages'
  significance levels (`0.05 × 0.025 = 0.00125` per candidate that
  reaches publication).
- **Relaunching the same match with more `--pairs` to see if it now
  decides is forbidden.** With `pair_seed = mix(cfg.seed ^ index)`
  (`crates/tk-arena`), raising `--pairs` with the same seed
  **reproduces the previous pairs exactly** and only adds new pairs at
  the end: it's a sequential test with no alpha control, not an
  independent repeat. If more data is needed, a new seed is run and
  the two runs' pentanomials are aggregated (as A1 of this same block
  does).
- **Every `movetime=` measurement is done with the machine
  dedicated.** If two runs that should be comparable differ by more
  than 15% in `games_per_s`, they aren't comparable to each other and
  don't get combined or contrasted as if they were.
- **Measurement always happens in-process, with `az:net=…`, never
  through `tkp:cmd=tk-engine`**, for as long as the +62.0 Elo anomaly
  of the TKP engine against the in-process agent
  (`docs/history/fase-6.md` §Closing, finding 3, with the same network
  and the same control) stays without a confirmed code explanation.
  That anomaly is a live threat to any measurement made through the
  protocol.

## The eight acceptance criteria (C1-C8)

- **C1** — The aggregated A/A null (1600 pairs, four runs of 400)
  gives `|Elo| ≤ 10` with the confidence interval containing zero and
  a half-width ≤ 12.
- **C2** — The same null, run through stage 1's decision rule, returns
  an `H0` verdict.
- **C3** — A synthetic power control with a known real difference
  decides `H1` in under 400 pairs.
- **C4** — `--opening-plies` is chosen with the measured table
  `(P, var, central cell, expected N)`, not left at the project's
  default value unchecked.
- **C5** — The phase's resulting champion beats `az-gen7` in
  measurement E1 (stage 2, fixed N) with `elo_ci95[0] > 0`.
- **C6 — Falsifiability, declared in advance.** If no candidate clears
  the Block D loop's two gates, the phase closes all the same with
  the champion unchanged, and the negative result gets published with
  its confidence interval. The phase's deliverable is the validated
  protocol (C1-C4), not a new network at any cost.
- **C7** — The campaign script (`az-campaign.sh`) reads
  Elo/CI/pentanomial/verdict directly from each run's JSON, not from a
  text trace parsed with `sed`; no cell of the campaign CSV comes out
  empty in a two-generation test run.
- **C8 — Publication rule.** No Elo figure entering
  `experiments/ELO.md` from now on comes from a run with `--sprt`
  active (see ADR 0019 D3).

## Block A — Validate the instrument before using it (closed, 2026-09-18)

No candidate gets measured until the instrument is validated. It's
the investment the previous campaign didn't make (0% of the budget
spent validating the instrument, result: a column of twelve Elo
figures with half-widths of up to ±61, from which the maximum was
picked — `experiments/az-training.md`, table "The campaign at a glance"). Here, 22% of the phase's budget goes into that.

Exact figures, reproduction commands and the full detail of each step
(A0-A5) are in `experiments/log/2026-09-18-phase7-blockA-validating-instrument.md` §"Phase 7 — Block A: validating
the instrument". Summary:

- **A0 — cost calibration**: 66.8 pairs/min at `nodes=1000`, below the
  extrapolated 75-85 but well above the abort threshold (50).
- **A1 — null A/A control**, aggregated over 1600 pairs: **Elo -0.11,
  95% CI [-8.19, +7.98]**. The project's noise floor goes from ±91 Elo
  (Phase 5, 24 pairs) to ±8.09 Elo — an 11× factor. Unexplained
  anomaly: the spread across the four runs is ~4.6× smaller than what
  its own individual CI predicts (open debt, doesn't invalidate the
  criterion).
- **A2 — the null under stage 1's decision rule**: `H0` verdict at
  330 of 600 possible pairs.
- **A3 — synthetic power control** (`simulations=64` against
  `simulations=56`, same network): `H1` verdict at 223 of 600 pairs,
  **+37.5 Elo [+10.8, +64.7]** — below the ~+70 Elo a naive
  extrapolation predicted, an honest correction documented in
  `ELO.md`.
- **A4 — noise floor under stage-2 conditions** (`movetime=100`): Elo
  -2.17 [-17.6, +13.3], variance per pair 0.05140 (the plan's
  prediction was 0.051, dead on). Derived half-widths: ±15.45 (400
  pairs), ±12.61 (600), ±10.92 (800).
- **A5 — `--opening-plies` sweep** ∈ {4, 6, 8}: the project's default
  (`P = 4`) turns out to be the **worst** of the three by pairs
  expected until decision (116 versus 98 and 103). Decision:
  `--opening-plies 8`, by the tie-break rule declared before measuring
  (tie within noise → the larger `P` wins), even though `P = 6` has
  the best point estimate — indistinguishable from `P = 8` with this
  cell's sample size.

**Verdict: criteria C1-C4 met.** No candidate in the phase has been
measured with the instrument yet, which was the order this plan
requires.

Code work that got ahead alongside Block A (not part of it, but done
in the same commit for convenience — see `crates/tk-search/src/mcts.rs`,
commit `d326257`): the `GumbelOptions::normalise_q` option (Block C,
sub-step C4 below) and exposing `GumbelReport::policy_logits` (Block
C, sub-step C1). Both are *opt-in*, with default behavior
bit-for-bit identical to before this phase — they don't affect any
Block A figure.

## Budget breakdown and what's still pending

| Block | Budget | Status |
| --- | --- | --- |
| Build + A0 (with a decision point) | 15 min | Done |
| **A — Instrument (A1-A5)** | 62 min | **Done, closed 2026-09-18** |
| C1-C4 checkpoint | 8 min | Done |
| B — Epochs, `weight_decay`, `c_scale` (no code touched) | 80 min | Pending |
| C — Code changes (`.tkds` v2, temperature + random opening in self-play, *scheduler*) | development time | C1 and C4 done (see above); **C2, C3, C5 pending** |
| D — KataGo-style gated loop, 6-9 rounds | 90-135 min | Pending |
| E — The two measurements that get published (E1 phase criterion, E2 coronation) | 45 min | Pending |
| Reserve | 40 min | — |
| Documentation closing | 40 min | In progress (this documentation batch) |

What's left to do, in order:

- **Block B**: cheap offline diagnostics before spending GPU
  (policy-target entropy, support, `KL(target‖prior)` at different
  `--c-scale` values, so as not to measure a cell already known to be
  degenerate); retrain with more epochs and contrast by SPRT against
  `az-gen15`; expose `weight_decay` as an explicit flag (today it
  uses `AdamW`'s 1e-2 default with no flag documenting it); repeat the
  `--c-scale` experiment (already available as a flag, see ADR 0019
  D-normalization) from `az-gen15.onnx` with a repetition window of 1.
- **Block C, pending sub-steps**: C2 (real temperature + random
  opening in `bins/tk-selfplay`, with three per-game RNG streams
  derived with `mix`/`mix∘mix` so as not to reintroduce the
  seed-independence bug Phase 5 already paid for); C3 (`.tkds` version
  2: `game_id` for train/val partitioning by whole game, `root_value`
  for a future result/search mix of the value target, `flags` with
  bit 0 reserved for *playout cap randomization*); C5 (learning-rate
  *scheduler*, and having `az-campaign.sh` read from the JSON instead
  of parsing text, criterion C7).
- **Block D**: a gated generational loop (screening SPRT on every
  round, the champion only changes if the challenger wins; self-play
  always with the best accepted network, not the last one trained) —
  fixes the most likely cause of `az-gen13`'s +190.8 → +46.6 swing
  (`experiments/az-training.md` Ronda 12) documented in ADR 0019 D7.
- **Block E**: E1 (criterion C5, final champion against `az-gen7`,
  stage 2 at fixed N) and E2 (coronation against `ab-nnue`, the figure
  that enters `experiments/ELO.md`, not E1 — E1 is conditioned on
  having passed the gate and therefore slightly inflated).

## Out of scope, and why

| Out | Reason |
| --- | --- |
| **PCR (*playout cap randomization*)** | 1.37× measured in KataGo, a technique portable as-is, but it's an **efficiency gain across many generations**: with the 6-9 rounds that fit this phase's budget it's unmeasurable. Bit 0 of `flags` in `.tkds` v2 (Block C, C3) is reserved on purpose so adopting it later doesn't cost another format bump. |
| **Forced playouts + policy target pruning** | Out **because it doesn't apply**, not for budget reasons: both techniques correct visits inflated by Dirichlet noise at the root, and Gumbel top-*k* + *sequential halving* doesn't use Dirichlet noise by design (ADR 0016 D7) — there's nothing to prune. |
| **Batched inference against GPU in self-play** | Bounded at 50-80 Elo, real but no longer critical (ADR 0016 addendum "Pasos 6 y 7"); it is a `tk-net`/`MctsSearcher` redesign that can't be measured without implementing it whole, incompatible with this phase's budget. |
| **Repetition window > 2 generations** | +55.5 Elo measured for the window of 2 (`experiments/az-training.md` Ronda 11), but the limit is the machine's RAM (~4.5 GB of decoded arrays), not the criterion. Extending it requires a batched loader from disk. |
| **Bigger network / `LayerNorm`** | 128 versus 256 was measured twice in the previous campaign and both times the interval crossed zero. With a small budget, the literature (Jones 2021) recommends investing in data and search before parameters. `LayerNorm` also touches the exported ONNX graph, and there's still no PyTorch↔Rust numerical safety net for `tk-net` (ADR 0016 addendum 2026-09-18 §2). |
| **`c_visit`, `c_puct`, `m`** | `m` is **inert** in practice: `min(16, legal_moves)` with ~9 typical legal moves never prunes anything. `c_visit` is almost redundant with `c_scale` when `max_n ≈ 17` (`sigma(q) = (c_visit + max_n) · c_scale · q`: raising or lowering either of the product's two factors has the same effect in that range). `c_puct` has no directed hypothesis behind it, unlike `c_scale` (see ADR 0019 and ADR 0016's addendum). |
| **Mixed result/search value target** | The most promising lever still untouched, but it requires the `.tkds` v2 `root_value` field (Block C, C3, still pending) so as not to lose another format bump later on. |

## Honesty note on the order of the criteria

The eight criteria C1-C8 above, and the tie-break rules that appear in
Block A (for instance A5's: "tie within noise → the larger `P`
wins"), were **declared before measuring** — but in a plan file
approved by Gonza that lives outside this repository
(`~/.claude/plans/`), not in the repository itself. What appears in
`docs/history/fase-7.md` (this file) and in `experiments/ELO.md` is a
**transcription made after the measurements**, even though the
transcribed content is identical to the previous external file's.

This matters to say clearly because whoever reads this plan a year
from now, without having seen the external file, **can't tell by
themselves** "this was decided before seeing the numbers" from "this
was written afterward to fit the numbers" — the repository, by
itself, doesn't prove the real temporal order. In this specific case
there really was a prior declaration (and Block A respects it to the
letter, including A5's decision, which *doesn't* favor the cleanest
point estimate), but that guarantee rests on the word of whoever
wrote it, not on a verifiable artifact of the repository itself.

**Proposal going forward:** that any future phase's acceptance
criteria and tie-break rules get committed to the repository (even in
a still-incomplete plan, before the corresponding Block A) instead of
living only in an external file until closing. A timestamped commit
in git's own history is a verifiable proof of order; a file outside
the repository is not.

## Verification

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
  --message-format=short -- -D warnings`, `cargo test --workspace --quiet`.
- `QScale`/`normalise_q` and `policy_logits` tests in
  `crates/tk-search/src/mcts.rs` (see ADR 0016 addendum 2026-09-18 and
  the commit `d326257`).
- `bins/tk-selfplay`'s determinism tests (`--threads 1` identical to
  `--threads N` byte for byte) stay green; once Block C2 (temperature
  + random opening) lands they'll have to be duplicated with both
  pieces active, not just with the default behavior.

## Closing (2026-09-18)

Phase 7 closed. Of the eight acceptance criteria (C1-C8), all eight
are met and measured, not assumed — with figures in
`experiments/ELO.md` and in `experiments/az-p7-campaign-kazakh.csv`.

| # | Criterion | Result |
| --- | --- | --- |
| C1 | Aggregated A/A null, `\|Elo\| ≤ 10`, CI containing zero, half-width ≤ 12 | **Met.** -0.11 Elo, 95% CI [-8.19, +7.98], half-width 8.09 (Block A, A1). |
| C2 | The same null, under stage 1's decision rule, gives `H0` | **Met.** `H0` at 330 of 600 pairs (Block A, A2). |
| C3 | Synthetic power control decides `H1` in under 400 pairs | **Met.** `H1` at 223 of 600 pairs, +37.5 Elo [+10.8, +64.7] (Block A, A3). |
| C4 | `--opening-plies` chosen with the measured table, not with the unchecked default | **Met.** `P = 8` adopted; the project's default (`P = 4`) turned out to be the worst of the three swept (Block A, A5). |
| C5 | The phase's champion beats `az-gen7` in stage 2 with `elo_ci95[0] > 0` | **Met.** E1: `az-p7-gen6` beats `az-gen7` by **+162.28 Elo [+144.89, +180.47]**, 600 pairs, `movetime=100`, fixed N (Block E). |
| C6 | Falsifiability declared in advance | **Met, without triggering in its literal form.** The phase did produce a new champion, so the loop's negative-result clause never fired — but the falsifiability mechanism **worked for real somewhere else**: `normalise_q` passed stage-1 screening (Block B, B2, H1) and failed the stage-2 decision (Block E, E3), and it stays disabled by default. And Block D's own loop stopped by a stopping rule declared before measuring generation 8, not by exhausting the twelve planned. |
| C7 | The campaign script reads from the JSON, no empty cell | **Met.** `experiments/az-p7-campaign-kazakh.csv`, 8 generations, 17 columns, no cell empty or misplaced. A two-generation smoke run, before launching the full campaign, caught a real bug: an infinite Elo (a pentanomial with some bucket at zero) left `elo_ci95` as `null` in the JSON and broke the script's parsing — found and fixed **before** spending the ~3 h 45 min the eight real rounds ended up costing. |
| C8 | No `ELO.md` figure comes from a run with `--sprt` | **Met.** Blocks A (except A3/A5, calibration controls declared as such), B and D are explicitly marked as non-publishable screening; only the three Block E figures (E1, E2, E3), all three at fixed N and without `--sprt`, enter the project's Elo ladder. |

**Phase coronation figure**: `az` with the champion `az-p7-gen6` beats
`ab-nnue:nnue=nnue-v3.safetensors` by **+131.61 Elo [+112.44,
+151.58]**, 600 pairs, `movetime=100`, fixed N, without `--sprt`
(Block E, E2) — the first measurement of this magnitude in the
project that meets publication criterion C8 from the first match,
with no comparison inherited from a run with `--sprt` (ADR 0019 D3).

### What you need to know to touch this code later

1. **Self-play diversity was the lever, not network size or training
   epochs.** The contrast between B3b and Block D's generation 1 is
   the phase's central finding: `az-p7b-long` (48 epochs, cosine
   annealing, trained from scratch on a **single** generation of data
   **with no diversity** — fixed opening, argmax) lost to `az-gen7`
   by **-66.8 Elo** (Block B, B3b). Block D loop's generation 1 —
   **same architecture, same 48 epochs with cosine annealing**, and in
   fact **less** data (1,825,742 positions versus 2,165,446) —
   **beat** `az-gen7` by **+48.8 Elo**. The only thing that changed
   between the two experiments was self-play diversity (real random
   opening and temperature, Block C) plus the 2-generation repetition
   window: a **~115.6 Elo** swing (48.8 - (-66.8)) attributable to
   those two levers, not to the epochs, which were equally present in
   both experiments.
2. **The policy target doesn't saturate the way the phase's opening
   diagnostic said.** The diagnostic that opens this plan (context
   point 2) claimed "the policy target saturates to an exact
   *one-hot*" with no further nuance. Measured over 2,165,446 real
   positions from Block B's dataset: **2.38%** exact *one-hot* across
   the whole dataset, **0.00%** in the opening and midgame — an
   endgame phenomenon, not the general degeneration the phase assumed
   at the start. The phase itself corrected its own starting premise
   with data, before spending budget on a fix for a problem of the
   wrong size. This explains why `c_scale` gave `H0` in both
   directions measured (0.5 and 2.0, Block B, B1a/B1b): without mass
   already concentrated on a single point in the vast majority of
   positions, there's nothing for `c_scale`'s scaling to spread out or
   compress.
3. **The undertraining was real.** 48 epochs with cosine annealing
   beat the usual 16 on the same data (Block B, B3a: `H1`, +29.0 Elo
   [+6.7, +51.5]), confirming point 1 of the opening diagnostic. But
   **the best epoch is still the last one even with 48** (minimum
   `val_loss` at epoch 48 of 48; not even with cosine annealing does
   the network reach overfitting on this dataset, Block B). The
   problem is eased, not solved: the campaign still doesn't know how
   many epochs are enough, only that 16 weren't.
4. **The generational loop's plateau.** Pairs needed to decide grow
   as the per-round improvement shrinks (129, 100, 279, 476, 600, 370,
   557 — Block D, generations 1-7), the signature of approaching
   screening's 20-Elo threshold. Generation 8's **100** pairs (not 431,
   corrected 2026-09-20) breaks that growth pattern: it is an early SPRT
   stop at `--sprt-min-pairs`, not a plateau data point — the effect was
   large and negative (-50.7 Elo), decided fast, not a close call near
   the threshold. The two-consecutive-rejections stopping rule
   (generations 7 and 8, both `H0`) was declared **before** measuring
   generation 8, not after seeing it, and it closed the loop at round
   8 of a planned maximum of 12 (see ADR 0019, Phase 7 closing
   addendum).
5. **Standing debt.** Block A's dispersion anomaly (A1: the four
   null-control runs are ~4.6× more consistent with each other than
   the width of their own individual intervals predicts) is still
   unexplained. The **+62.0 Elo** anomaly of the TKP engine against
   the in-process agent, inherited from Phase 6
   (`docs/history/fase-6.md` §Closing, finding 3), **stays open** — and
   this phase added a new reason not to make it worse by accident, not
   an explanation: `tk_agents::build_az` (ADR 0016, Phase 7 closing
   addendum) unifies `az` agent construction between the `build()`
   factory and `bins/tk-engine` precisely so a second, diverging
   construction path isn't where the anomaly grows unnoticed (verified
   with an integration test that plays **six** moves through both
   paths and compares report to report, `crates/tk-agents/src/spec.rs`).
   Data levers are running out (diversity already exploited,
   repetition window already at its memory limit, epochs already
   raised and with the last one still winning): the next thing worth
   measuring is a **bigger network** — dropped from this phase for
   budget reasons and for lack of a PyTorch↔Rust numerical safety net
   (ADR 0016, addendum of 2026-09-18, §2), and with more justification
   now than before, precisely because the cheaper levers are already
   running out. And there remains the **result/search mix of the
   value target**, the most promising lever still untouched, with its
   `.tkds` v2 `root_value` field already waiting on disk with nothing
   reading it yet (ADR 0016, addendum "Bloque C").
6. **Real budget per block**, against the budget planned above:

   | Block | Budget | Real cost |
   | --- | --- | --- |
   | Build + A0 | 15 min | included in A's figure below |
   | A — Instrument (A0-A5) | 62 min | **~67 min** (`experiments/log/2026-09-18-phase7-blockA-validating-instrument.md` §"Phase 7 — Block A", A0) |
   | C1-C4 checkpoint | 8 min | — |
   | B — Epochs, `weight_decay`, `c_scale` | 80 min | no aggregate figure of its own in `ELO.md` (six arena runs at `nodes=1000` plus two network trainings; see the section's reproduction commands) |
   | C — Code changes | development time | completed: C1-C5, plus the unbudgeted `bins/tk-play`/`tk-protocol` work (non-blocking search, `Info::policy`) done in the same stretch of the phase |
   | D — Gated loop, 8 of 12 planned rounds | 90-135 min (gate) | gate alone: **≈2757 s (~46 min)**, eight gates; self-play + training + gate for all eight full rounds: **≈13,513 s (~3 h 45 min)** (`experiments/az-p7-campaign-kazakh.csv`, column `segundos`) |
   | E — The three publishable measurements | 45 min | **≈4297.5 s (~71.6 min)**: 1554.7 s (E1) + 1342.5 s (E2) + 1400.3 s (E3) (`experiments/log/2026-09-18-phase7-blockE-three-publishable-measurements.md` §"Phase 7 — Block E") |
   | Reserve | 40 min | — |
   | Documentation closing | 40 min | this batch |

   With just A + D + E already measured, the real cost (~67 min +
   ~225 min + ~71.6 min ≈ **6 h 04 min**) matches the lower end of the
   6-8 h machine budget fixed in the context, without counting Block B
   (no aggregate time figure in `ELO.md`) nor Block C's development
   time (which included
   interface work not explicitly budgeted in this plan). The phase
   closed within range, but with no idle margin.
