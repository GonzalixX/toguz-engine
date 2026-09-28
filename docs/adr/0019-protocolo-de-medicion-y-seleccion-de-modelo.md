# ADR 0019 — Measurement protocol and model selection

- **Status:** Accepted
- **Date:** 2026-09-18
- **Phase:** 7

## Current status (2026-09-20)

D1-D7 stand as the project's measurement protocol: two-stage SPRT
screening (`nodes=1000`, `elo0=0`/`elo1=20`) then a fixed-N decision at
`movetime=100` without `--sprt`, `--opening-plies 8`, power-of-two seed
separation, no arena opening book, gated champion selection. It
validated itself in production (2026-09-18): `normalise_q` passed
screening and failed decision, which the single-stage protocol it
replaced would have missed. Four 2026-09-20 addenda extend it without
changing D1-D7: aggregate nodes/s over games is not a speed measure
except under `movetime=`; search quality, search speed, and playing
strength are three separate quantities, each measured a different way
(fixed nodes / `benches/mcts.rs` / clock); a speedup buys Elo under
`movetime=`/`clock=` or wall-clock under `nodes=`, never both; and
"machine idle" must be checked by load, not process name. A
transcription error in Block D's generation-8 pair count (431 → 100)
was corrected the same day. A fifth 2026-09-20 addendum (later)
changes D7 point (3): the per-generation campaign gate is now
asymmetric, rejecting a candidate only when the screening SPRT shows
it is clearly worse (`elo0=-20, elo1=0`, reject on H0), instead of
requiring it to prove +20 to advance; the published-champion decision
at fixed N every ten generations, D7's own guard against crowning the
maximum of noisy estimates, is unchanged. Open, per the ADR's own
§"What this ADR does not resolve": the A1 dispersion anomaly.

## Context

`docs/history/fase-7.md` diagnoses that every strength decision made by
Phase 5's self-play campaign (`experiments/az-training.md`) relied on
matches of 24-60 pairs, whose own null control (Phase 5, Ronda 8, two
byte-for-byte identical networks) measured a noise floor of **~±91 Elo**.
With that floor, no difference below that magnitude is distinguishable
from noise, and the campaign itself already documented the symptom:
`az-gen13` scored +190.8 Elo with 32 pairs and deflated to +46.6 when the
measurement was repeated with 60 new pairs (`experiments/az-training.md`
Ronda 12).

Before spending machine budget on improving the network (Blocks B-E of
`docs/history/fase-7.md`), a measurement protocol is needed that resolves a
reasonable threshold — the brief and the rest of the project already use
`elo1 = 20` as the reference for "an improvement that matters" (ADR 0010,
gauntlets from Phases 4-6) — with a sample that fits the phase's machine
budget (6-8 h).

## Options

- **A single measurement stage, directly at `movetime=`.** This is what
  the project has done so far. Discarded: at `movetime=100` the measured
  noise floor (`experiments/log/2026-09-18-phase7-blockA-validating-instrument.md`
  §"Phase 7 — Block A", A4) is
  ±15.45 Elo with 400 pairs and ±12.61 with 600 — usable for deciding,
  but each run costs ~25 min at 400 pairs, and screening out bad
  candidates at that cost would exhaust the phase's budget before
  reaching anything that matters.
- **Two stages, cheap screening + expensive decision**, in the style of
  Fishtest's mandatory STC→LTC procedure (Stockfish's testing engine).
  Chosen: the screening stage uses a much cheaper control (`nodes=1000`
  measures at 66.8 pairs/min versus 24.9 for `movetime=100`,
  `experiments/log/2026-09-18-phase7-blockA-validating-instrument.md`
  A0/A4) to discard candidates with no effect before
  spending the expensive control on them.
- **Screening control by time (short `movetime=`) or by nodes
  (`nodes=`).** `nodes=` is chosen for the screening stage: it is
  deterministic (same number of nodes on any machine, any load) and
  immune to contention — exactly the kind of confounding variable that
  already produced the +62.0 Elo anomaly of the TKP engine in Phase 6
  (`docs/history/fase-6.md` §Closing, finding 3), where CPU sharing between
  processes was never instrumented. A time-based control for screening
  would inherit the same risk needlessly.
- **What each stage does: SPRT in both, fixed N in both, or one of
  each.** Chosen: SPRT in screening (stop as soon as there is enough
  evidence, optimizing the use of the cheap budget), **fixed N in the
  decision** (so the Elo published in `experiments/ELO.md` has the
  coverage of a real confidence interval, see D3).

## Decision

- **D1 — Two stages: screening by nodes, decision by real time.** Stage
  1, `--tc nodes=1000`, SPRT `--elo0 0 --elo1 20 --alpha 0.05 --beta 0.05
  --sprt-min-pairs 100`, cap 600 pairs. Stage 2, `--tc movetime=100`,
  **fixed N, without `--sprt`**, 600 pairs. Only candidates that pass
  stage 1 get to spend stage-2 time. Full detail, with reproduction
  commands, in `docs/history/fase-7.md` §"The P7-SPRT protocol".

- **D2 — `elo0 = 0`, `elo1 = 20` in the screening stage.** Justified with
  the variance measured in Phase 7's Block A
  (`experiments/log/2026-09-18-phase7-blockA-validating-instrument.md`
  §"Phase 7 — Block A", var/pair ≈ 0.056-0.064 at
  `nodes=1000`): the project's usual SPRT default (`elo1 = 5`, used in
  most of the repository's previous measurements) would need
  **~7,280 pairs just to accept the null with that variance** — more
  than 4 h at the ~67 pairs/min measured, incompatible with the phase's
  budget. `[0, 20]` decides in 66-456 pairs across the whole measured
  range of interest (A2: 330 pairs for `H0`; A3: 223 pairs for `H1` with
  an effect of +37.5 Elo) and matches what OpenBench recommends for
  low-to-medium strength engines. Its dead zone at +10 Elo real is
  **deliberate**: screening should discard improvements too small to be
  worth it under this budget, not only null improvements — that is
  exactly what separates a screening from a final measurement.

- **D3 — SPRT decides, a fixed-N match estimates.** The Elo of a run
  that ends because SPRT hit its boundary is biased by *optional
  stopping*: the sample point is inflated towards the hypothesis that
  caused the stop, and the confidence interval computed as if the sample
  were of fixed size **does not have the 95% coverage it appears to
  have**. That's why stage 2 of this protocol, the only one whose number
  is published in `experiments/ELO.md`, always runs at **fixed N,
  without `--sprt`**.

  **Retroactive consequence that has to be written down.** Every
  headline figure in `experiments/ELO.md` prior to this phase that comes
  from a run with `--sprt` — the +194.3 Elo from Phase 4 (`ab-nnue`
  versus `ab-classic`), the +97.1 Elo from Phase 5 (`az` versus
  `ab-nnue`), the +372.2 Elo from the opening book and the +350.3 Elo
  from Phase 6's closing — are **correct decisions with optimistic
  estimates**. The binary decision (H1, the improvement is real and at
  least of `elo1`'s order) holds: that is exactly what SPRT is designed
  to decide well. The exact number that comes with it, not: it is
  probably inflated by the same mechanism that A2/A3 of this phase's
  Block A exist to quantify. **They are not corrected retroactively** —
  recalculating them would require replaying every match at fixed N,
  outside this phase's scope — but the rule is fixed going forward
  (criterion C8 of `docs/history/fase-7.md`): no new Elo figure enters
  `experiments/ELO.md` from a run with `--sprt` active.

- **D4 — Seeds separated by high powers of two
  (`1048576*K` = `2^20*K`).** A measured reason, not abstract caution:
  with `pair_seed = mix(cfg.seed ^ index)`
  (`crates/tk-arena/src/tournament.rs`), two base seeds that differ by
  less than the run's number of pairs traverse **the same set of
  pairs**, just permuted — the same mechanism, the same shape of bug,
  already found in `bins/tk-selfplay`
  (`experiments/az-training.md` §"Finding — `--seed` in `tk-selfplay`
  does not generate independent data, it only shuffles it"). Measured
  in practice on previous project runs: seeds 8 and 9 of the self-play
  campaign share **32/32**
  pair seeds, and 301 and 302 of Ronda 12's playoff, **60/60**. That
  playoff's "new seeds" were less new than their number suggested.
  `2^20` is larger than any pair count used in the project so far, so
  distinct `K` values cannot overlap this way.

- **D5 — No arena opening book is built for this phase's measurements.**
  The argument that justified Stockfish/Fishtest's opening books is
  inverted here: there, the goal is to reduce the draw ratio (games that
  end in a draw and contribute no signal), which in Toguz Korgool is
  2-6% and therefore irrelevant. What actually governs the cost of a
  measurement here is the **central cell of the pentanomial** (the
  probability that a pair ends "one win for each color"), which in `az`
  versus `az` sits at 0.68-0.74
  (`experiments/log/2026-09-18-phase7-blockA-validating-instrument.md`
  §"Phase 7 — Block A", A1 and A4) and is full of **crossed decisives**:
  the color decides which side wins, the pair cancels out that effect and
  leaves only the real signal. That alone already buys a **2.3×** factor
  of effective sample without needing any book. The degenerate mode that
  an overly-unbalanced book would trigger is already documented with real
  data from the repository:
  `experiments/results/fase2-sprt-spsa-paso9b.json` has a pentanomial
  `[0, 0, 200, 0, 0]` (zero variance, SPRT structurally blocked, neither
  H0 nor H1 ever reachable).

- **D6 — `--opening-plies 8` as this phase's policy**, decided by
  measurement A5 of Block A
  (`experiments/log/2026-09-18-phase7-blockA-validating-instrument.md`
  §"Phase 7 — Block A"):
  with a fixed real difference between two known networks, `P = 8` needs
  fewer expected pairs to decision (103) than the project's default,
  `P = 4` (116). `P = 6` measures a slightly better point (98), but the
  difference between 98 and 103 is 5% with a typical variance error of
  ~9% at 250 pairs per cell — indistinguishable with this sample. The
  tie-break rule ("a tie within noise → the larger `P` wins") was
  declared before measuring, precisely so as not to pick the nicer-
  looking number after seeing it.

- **D7 — Champion selection through a gated loop, KataGo-style, never
  by the maximum of N noisy estimates.** Cites the precedent that
  motivates this decision: `az-gen13` scored +190.8 Elo against the
  anchor with 32 pairs and dropped to +46.6 when the measurement was
  repeated with 60 new pairs (`experiments/az-training.md` Ronda 12) —
  the campaign's real champion, `az-gen7`, was not the highest figure in
  the column, it was the one that held up on repeat. Block D of
  `docs/history/fase-7.md` adopts a loop where (1) there is no prefixed
  maximum of N generations (avoiding the structural selection bias of
  "take the best of N"), (2) the next generation's self-play always runs
  with the **best already-accepted network**, not the last one trained
  — the simplest explanation for why the previous campaign oscillated
  +190.8 → +38.2 → +83.0 is that it trained generation *g* with data
  generated by a network *g−1* that in some cases was already worse than
  the reigning champion — and (3) each candidate only replaces the
  champion if it wins the gate (stage 1 of this same protocol, SPRT
  `[0, 20]`).

## Consequences

- Every measurement in this phase that decides something (criteria C1-C8
  of `docs/history/fase-7.md`) follows the two-stage protocol; the
  instrument's own calibration measurements (Block A) don't need it
  because they don't decide between candidates, they only characterize
  the noise of the instrument itself.
- Criterion C8 (no `experiments/ELO.md` figure comes from a run with
  `--sprt`) applies from this phase onward; it does not reopen or
  recalculate any previous figure (D3).
- Any future phase that wants to reuse this protocol also inherits D4
  (power-of-two seeds) without needing to repeat its justification.

## What this ADR does not resolve

- **A1's dispersion anomaly**
  (`experiments/log/2026-09-18-phase7-blockA-validating-instrument.md`
  §"Phase 7 — Block A"): the four runs of the aggregate null control have a standard
  deviation among themselves (1.79 Elo) much smaller than what the
  width of their own individual intervals predicts (~8.2 Elo expected).
  It is ~4.6× more consistent than pure chance would give (p ≈ 1.4%
  with 3 degrees of freedom). The seeds are disjoint by construction
  (D4), so the explanation isn't pair reuse. Two possible readings,
  neither ruled out: it's coincidence with a sample of only four points,
  or the runs are correlated by some unidentified mechanism (execution
  order on the machine? shared state between arena threads? something
  in the opening generator itself?), in which case the aggregate's
  confidence interval would be more optimistic than it appears. It does
  not invalidate criterion C1, which is evaluated on the aggregate as
  is, but it remains an open question for whoever reuses this figure as
  a noise-floor reference in a later phase.
- **The +62.0 Elo anomaly of the TKP engine** (Phase 6) still lacks a
  confirmed code explanation; this ADR only sidesteps it (rule "always
  measure in-process", `docs/history/fase-7.md`), it does not resolve it.
- The starting values of `c_visit`/`c_puct`/`m` from ADR 0016 D7 still
  haven't been swept by SPRT under this protocol; only `c_scale` has a
  directed hypothesis and a CLI flag ready to be measured (ADR 0016,
  addendum 2026-09-18).

## Addendum (2026-09-18) — Phase 7 closing: the protocol validated itself in production

Two confirmations, neither foreseen in this ADR's original text, both
with figures in
`experiments/log/2026-09-18-phase7-blockB-offline-diagnosis-retraining.md`
("Phase 7 — Block B"),
`experiments/log/2026-09-18-phase7-blockD-generational-loop-gate.md`
("Block D") and
`experiments/log/2026-09-18-phase7-blockE-three-publishable-measurements.md`
("Block E"), and with full detail in `docs/history/fase-7.md` §Closing.

**1. `normalise_q` is the real case that D1 and D3 predicted in the
abstract, now with this project's own numbers.** It passes screening
stage 1
(`experiments/log/2026-09-18-phase7-blockB-offline-diagnosis-retraining.md`
§"Phase 7 — Block B", B2: H1, +18.0 Elo
[+3.6, +32.4], 464 of 600 pairs) and fails decision stage 2
(`experiments/log/2026-09-18-phase7-blockE-three-publishable-measurements.md`
§"Phase 7 — Block E", E3: -2.32 Elo, 95% CI
[-13.76, +9.12], zero inside it). Under the single-stage criterion that
governed the project before this phase — screen by SPRT and publish
without more — `normalise_q` would be **enabled by default today**,
silently changing every `az` Elo figure measured from here on, without
having delivered any improvement the second stage can confirm. It is
the best possible justification of D1 (two stages) and D3 (SPRT
decides, a fixed-N match estimates) one could ask for: it is not a
hypothetical argument about the variance measured in Block A, it is a
concrete case, with an option name and a commit number, where the old
protocol would have published something the new protocol says isn't
there. Full detail (including the caveat that the two stages change
both method *and* time control at once, so the optional-stopping bias
explanation is the most likely one but is not proven by what was
measured here) in `docs/adr/0016-mcts-gumbel-alphazero.md`, addendum
"Phase 7 closing".

**2. Block D's stopping rule (two consecutive rejections close the
loop) was declared before measuring generation 8, consistent with D7
and with `docs/history/fase-7.md` §"Honesty note on the order of the
criteria".** The generational loop ran eight rounds out of a
planned maximum of twelve
(`experiments/az-p7-campaign-kazakh.csv`); generations 7 and 8 gave H0
at the stage-1 gate, and the block closed there, not at generation 12.
The pairs needed to decide grew monotonically across the eight rounds
(129, 100, 279, 476, 600, 370, 557, 431) — the signature of approaching
the 20-Elo screening threshold, which announced the loop's end before
it happened. Continuing to run generations until one passed by chance
would have been exactly the structural selection bias D7 already
identified in the Phase 5 campaign (taking the best of N noisy
estimates); the two-rejection stopping rule, fixed before seeing the
data point that triggered it, is the direct application of D7 to this
phase's real loop, not a new decision.

## Addendum (2026-09-20) — aggregate nodes/s over games does not measure this engine's speed

The arena reports nodes per agent (`MatchResult::{totals_a, totals_b}`,
added 2026-09-19). It is tempting to read `nodes / time_s` from it as a
throughput figure and compare two configurations by it. **Do not**, except
under one condition spelled out below.

What prompted this: comparing the two clock managers at `clock=60000+600`,
the same agent with the same network reported **134,962 vs 104,541
nodes/s** — a 29% gap between two sides running identical code. Benchmarked
directly (`benches/RESULTS.md`, 2026-09-20), the simulation rate turns out
not to depend on the time budget at all — flat within 3% from 0.25 s to
4 s — but to depend on the *position* by three orders of magnitude:

| Position | Stones in play | sim/s at a 1 s budget |
| --- | --- | --- |
| `startpos` | 162 | 42,202 |
| `ply090` | 30 | 42,925 |
| `ply150` | 20 | 333,849 |
| `ply130` | 31 | **14,191,301** |

The mechanism is not branching factor. A simulation that ends on an
already-expanded **terminal** node never calls the network: it costs a
descent through the tree and nothing else, about 70 ns. At `ply130` the
tree freezes at 70,342 nodes and a 4-second search declares 63M simulations
over it without adding one.

A game's average is therefore dominated by however many plies fell in that
cheap regime, and two clock managers that allocate their time differently
across the game land in it differently. The 29% was composition of the
average, not speed. The same arithmetic exposes the figure as impossible on
its face: the match declares 1.383M sim/s of machine, while 12 concurrent
`az` searches measure ~260,000 aggregate — 5.3x less.

**The rule.** Aggregate nodes/s from a match is comparable only when both
sides played the same positions with the same per-move budget. That holds
under `movetime=`, where each side gets an identical budget on an identical
position sequence, and it is why the per-side figures in ADR 0017's
2026-09-19 addendum are sound. It does not hold under `clock=`, where each
manager chooses how much of the game it spends in each regime.

To measure a search-speed change, use `benches/mcts.rs`'s
`mcts_gumbel_time_budget`: simulations/s at a fixed budget on fixed
positions, with the regimes reported separately. Arena totals stay what
they are for — attributing time and detecting forfeits — not benchmarking.

## Addendum (2026-09-20) — separate what the engine is from how fast it runs and how it spends a clock

Gonza's framing, 2026-09-20: the engine and the clock manager are separate
concerns, and the engine has to be measurable **objectively, without time
management being part of the answer**. This ADR's protocol did not make
that separation, and almost every rung of `experiments/ELO.md` is measured
at `movetime=100`, which silently mixes three different things.

**The three quantities, and what measures each.**

| Quantity | Measured by | Depends on the machine? | Depends on clock policy? |
| --- | --- | --- | --- |
| **Search quality** — how good a move is per simulation | a match at `--tc nodes=N` | no | no |
| **Search speed** — simulations per second | `benches/mcts.rs`, `mcts_gumbel_time_budget` | yes | no |
| **Playing strength** — what wins games | a match at `--tc clock=…` | yes | yes |

Strength is the product of the first two, spent by the third. Reporting
only the third, as the ladder does today, cannot say which of them moved.

**Consequences for how things get measured from here.**

- A change that claims to make the engine *better* is measured at fixed
  nodes. There the search is deterministic (`Budget::nodes` sets
  `single_round`, no clock-dependent round schedule), so the comparison is
  reproducible and carries over to any machine. Hyperparameter work — the
  roadmap's `c_visit`/`c_puct`/`m`/`simulations` sweep — belongs here.
- A change that claims to make the engine *faster* is measured by the
  bench, not by a match, and not by nodes/s aggregated over games (see this
  ADR's earlier 2026-09-20 addendum for why that figure is invalid).
  Batched inference is the worked example: it produced byte-identical
  self-play datasets — same SHA-256 over 3,307 positions — so its search
  quality change is *exactly zero* by construction, and an SPRT at fixed
  nodes would measure nothing. Its whole value is 2.0-2.2x more
  simulations per second.
- A speed change is therefore validated by an SPRT at **equal time**, and
  what that SPRT measures is not the change itself but *what the extra
  search is worth in Elo* — the nodes-to-Elo slope for this engine, which
  the project has never measured directly. (`2026-09-17_az-sims128-vs-sims64`
  looks like it measured it and does not: under a time budget both
  configurations converge on the same round schedule and run the same
  number of simulations.)
- Clock managers are compared only against each other, at a real control,
  with the engine held fixed. That is the roadmap's 1.6 and it is
  deliberately downstream of engine work.

**What this does not change.** The two-stage protocol of this ADR's D-series
— cheap screening by SPRT, decision at fixed N without `--sprt` — applies
unchanged to whichever of the three quantities is being measured. Only the
choice of time control, and the claim the measurement is allowed to
support, are constrained here.

## Addendum (2026-09-20, second) — a speedup becomes Elo under `movetime=` and wall-clock under `nodes=`, never both

Two speedups landed on 2026-09-20 — batched inference and one intra-op ONNX
thread per session — each worth about **+59.6 Elo** at equal time, together
about 4.4x more simulations per second with the search bit-identical. While
measuring the second, an obvious-in-hindsight fact surfaced that this ADR
should have stated from the start.

**Pairs per minute did not improve.** The two matches, both 300 pairs at
`movetime=100` with `--threads 4`, ran at 8.68 and 8.14 pairs/min — the
faster engine's run was 6.6% *slower*. Nothing was wrong: under
`movetime=N` every half-move costs N milliseconds of wall clock whatever
the engine does with them, so a run's duration tracks the number of
half-moves played, and that varies with the opening seed. The second run's
games were 7.0% longer.

**The rule.** A search speedup can be spent in exactly one of two ways, and
the time control chooses which:

| Time control | A 2x faster engine gives you | It does **not** give you |
| --- | --- | --- |
| `movetime=`, `clock=` | 2x the simulations per move — **strength** | any wall-clock back |
| `nodes=`, self-play | half the wall clock — **throughput** | any strength |

So "pairs per minute" is not a measure of engine speed under `movetime=`;
it measures how long the games happened to be. Do not quote it as one — the
mistake was in this session's own experiment brief.

**And the two goals point at the same control.** This ADR's earlier
2026-09-20 addendum already argued that *search quality* must be measured
at fixed nodes, so that the number does not depend on the machine or the
clock. This addendum adds the practical half: fixed nodes is also the only
control where making the engine faster makes the **experiments** faster.
Measuring at `nodes=` therefore serves both of the project's stated goals
at once — a stronger engine and a quicker bench — while `movetime=` serves
only the first. The ladder's historical `movetime=100` rungs stay where
they are and stay comparable to each other; new search-quality work should
prefer fixed nodes.

## Addendum (2026-09-20, third) — "machine verified idle" has to mean load, not a list of names

Every measurement protocol in this project, and every experiment brief
written in this session, checks the machine is idle by looking for
processes named `cargo`, `rustc`, `tk-*`, `python` or `uv`. On 2026-09-20 a
benchmark run found **eight orphaned `yes.exe` processes**, started
2026-09-19 at 01:44, each with roughly 65,000 seconds of CPU — a load
generator with dead parents that had been burning eight logical threads
continuously for about eighteen hours. Killing them took system load from
~87% to 3-18%.

**A fixed list of process names cannot detect this, and did not.** Every
check passed the whole time.

**The rule from now on: verify *load*, not names.** Before any measurement,
confirm total CPU utilisation is low and look at the top consumers by CPU
time, whatever they are called. Naming the usual suspects is a convenience,
not the check.

**What it invalidates, and what it does not.** The two benchmark entries of
2026-09-20 — batched inference and the ONNX thread configuration — were
taken under that load with half the machine gone:

- **The ratios stand.** Both were measured interleaved, so both sides saw
  the same contention, and the interleaved control runs agreed within the
  noise. 2.0-2.2x and 2.1x are real.
- **The absolute rates are understated by roughly 20%.** A single
  `startpos` search that measured 146,397 simulations/s under the load
  gives 150,000-184,000 on the clean machine. Anyone using those numbers
  as a baseline should re-take them; anyone using the ratios should not.
- **The Elo measurements are unaffected.** Contention was symmetric — same
  channel, alternating colours, interleaved games — and a match measures a
  difference, not a rate.

**And a note on grid design, from the same measurement.** The brief asked
for six budgets spaced by octaves. The quantity being measured turned out
to be periodic with a period of exactly one octave, so those six points all
sampled nearly the same phase and would have reported 20.4% where the true
average is 28.2%. When a schedule doubles, do not sample it in doublings.

## Addendum (2026-09-20) — Block D generation 8 was 100 pairs, not 431

The "Phase 7 closing" addendum above lists the pairs needed to decide
across Block D's eight generations as "(129, 100, 279, 476, 600, 370,
557, 431)". The last figure is wrong: generation 8 is recorded with
**100** pairs in `experiments/az-p7-campaign-kazakh.csv` and its JSON,
not 431. The 431 figure belongs to no generation in the campaign data;
it was carried over from a transcription error, caught during the
2026-09-20 repository review (`docs/reviews/2026-09-20-engine-review.md`
§5) and already corrected in `docs/history/fase-7.md` §"Honesty note on
the order of the criteria" the same day. This addendum makes the fix
here too, per ADR practice, without editing the paragraph above: read
"129, 100, 279, 476, 600, 370, 557, 100" for that sequence. It does not
change the addendum's point — generation 8's early SPRT stop breaks the
growth pattern regardless of which of the two numbers is used, since
both are far below the trend the first seven generations set.

## Addendum (2026-09-20, later) — the per-generation campaign gate becomes asymmetric: reject only if clearly worse

Gonza's decision, closing the item `docs/roadmap.md` §7 listed for
roadmap 3.3 as an ADR 0019 D7 addendum, Gonza's call.

D7's point (3) gated each generation on "wins the gate (stage 1 of
this same protocol, SPRT `[0, 20]`)" — the screening SPRT had to prove
the candidate at least +20 Elo over the reigning champion before it
could replace it and seed the next generation's self-play. That is now
asymmetric:

- **A candidate is rejected only when the screening SPRT decides it is
  clearly worse**: `elo0 = -20`, `elo1 = 0`, reject on H0.
- **On H1, or undecided at the pair cap, the candidate replaces the
  self-play network.** It no longer has to prove +20 to advance the
  campaign; it only has to fail to prove it is worse.

This changes D7 point (3) only. The rest of D7 stands exactly as
written: no prefixed maximum of N generations, and self-play always
runs with the best already-accepted network, never the last one
trained. In particular, D7's own reason for existing — never crown the
maximum of N noisy estimates, `az-gen13`'s +190.8-Elo-to-+46.6 collapse
is the precedent — is kept where it matters: **the published champion
is still chosen at a stage-2 fixed-N decision against the previous
published champion, every ten generations**, not by which
self-play-network swap looked best along the way. The per-generation
gate and the published-champion gate are two different questions with
two different answers now: the first tolerates "not proven worse" to
keep the campaign moving cheaply generation to generation; the second
still requires a proper fixed-N decision before a network is called
the champion.

Rationale on record (`docs/reviews/2026-09-20-engine-review.md` §2,
cited by `docs/roadmap.md` 3.3): the symmetric +20 gate rejects on the
order of +10 Elo/generation candidates by design, and the "plateau"
observed at generation 7-8 of Block D was never demonstrated to be a
real plateau rather than an artifact of that gate.

## Addendum (2026-09-28) — decisions play the balanced opening suite

Roadmap 1.10. Random `--opening-plies 8` openings are mostly decided
before the engines play: scored by `v34-gen60` at 20,000 nodes, 23,275 of
30,000 random 6-10-ply openings have a search value above 0.4 in
absolute terms (≈ 70 % expected score for one side), and only 1,488 lie
within ±0.10. The pentanomial showed it: 436 of 600 pairs in the middle
bin.

`data/openings/kazakh-balanced-600.txt` holds the first 600 of those
candidates with `|value| ≤ 0.10` (`tk-tools opening-suite generate
--nodes 20000 --candidates 30000 --seed 1048576`, then `select
--max-abs 0.10 --count 600`). The same pairing (`v34-gen60` vs
`v33-gen30`, `nodes=1000`, 600 pairs, seed `1048576·4111`):

| Openings | Elo [95 % CI] | CI width | Middle bin | Elo / width |
| --- | --- | --- | --- | --- |
| random, 8 plies | +62.6 [+49.3, +76.2] | 26.9 | 436 | 2.33 |
| balanced suite | +150.3 [+130.5, +171.1] | 40.6 | 245 | **3.70** |
| moderate, `0.15 ≤ |v| ≤ 0.40` | +128.6 [+110.2, +147.7] | 37.5 | 277 | 3.43 |

Roadmap 1.10 asked for a CI at least 1.5× narrower. That criterion
compared widths across two different Elo scales and was the wrong
yardstick: balanced openings stop diluting the difference, so the Elo
itself grows (+62.6 → +150.3) and so does its interval in Elo units. The
quantity that decides how many pairs a decision needs is the
signal-to-noise ratio, Elo divided by CI width, and the balanced suite
raises it 1.59× (worth ≈ 2.5× as many pairs of random openings). The
moderately unbalanced band (the UHO idea from chess, where draws dominate)
is worse than balanced here: this game has few draws, so an unbalanced
opening only hands the pair to its favoured colour.

**Decision:**

1. From this date, decisions (fixed N, no `--sprt`) and the campaign
   gate play `--openings data/openings/kazakh-balanced-600.txt`; `--pairs`
   defaults to the suite size, 600.
2. **Elo on the suite and Elo on random openings are different scales
   and are never chained or compared.** A ladder comparison across the
   switch is re-measured on the suite. `experiments/ELO.md` marks every
   figure with its opening set.
3. The suite was scored by `v34-gen60`. When a champion is ≈ +100 on the
   suite above it, regenerate the suite with the new champion (the
   header records the net and its SHA-256).

Record: `experiments/log/2026-09-28-roadmap-1.10-opening-suite.md`.
