# Training diary for the Phase 5 network (`az`)

Lab notebook for the policy/value/margin network of the Gumbel AlphaZero
agent (Phase 5, Steps 6-7; ADR 0016). One entry per round, always with the
same criterion: **hypothesis → configuration → observation → decision**.

This complements, and does not replace, the other two records:

- `experiments/ELO.md` is the project's Elo ladder: that's where the formal
  SPRT runs and the results that decide acceptance criteria go.
- `<net>.train.json` (next to each `.pt`/`.onnx` in `experiments/nets/`) is
  the raw, complete record of each training run: resolved hyperparameters,
  actual device, dataset header and checksum, per-epoch series with the
  loss broken down by head, and interpretable metrics (policy top-1
  accuracy, value and margin error in stones) by game segment.

This is where the reasoning goes: what was tried, what was observed, and
**why** the following was decided. None of this can be reconstructed later
by reading only the numbers.

## Table of contents

- [The campaign at a glance](#the-campaign-at-a-glance)
- [Method rules this campaign follows](#method-rules-this-campaign-follows)
- [How the data is generated](#how-the-data-is-generated)
- [Real cost of each piece (reference machine: 16 threads, RTX 4060 Laptop)](#real-cost-of-each-piece-reference-machine-16-threads-rtx-4060-laptop)
- [Round 1 — `az-v1`: cold start via *rollout*](#round-1--az-v1-cold-start-via-rollout)
- [Round 2 — `az-v2`: first network-guided iteration](#round-2--az-v2-first-network-guided-iteration)
- [Round 3 — Factorial experiment on gradient allocation](#round-3--factorial-experiment-on-gradient-allocation)
- [Round 4 — Network size: 128×128 versus 256×256](#round-4--network-size-128128-versus-256256)
- [Round 5 — Self-play simulations: 32 versus 64](#round-5--self-play-simulations-32-versus-64)
- [Round 6 — Self-play simulations: 64 versus 128 (the big lever saturates)](#round-6--self-play-simulations-64-versus-128-the-big-lever-saturates)
- [Round 7 — Network size, tiebreak at 60 pairs (twice)](#round-7--network-size-tiebreak-at-60-pairs-twice)
- [Round 8 — Epochs: a non-lever, and the null control that came out of it](#round-8--epochs-a-non-lever-and-the-null-control-that-came-out-of-it)
- [Round 9 — Calibration: how far is `az` from `ab-nnue`?](#round-9--calibration-how-far-is-az-from-ab-nnue)
- [Method note — two processes measuring at the same time](#method-note--two-processes-measuring-at-the-same-time)
- [Round 10 — Generational campaign against a fixed anchor (generations 4 to 11)](#round-10--generational-campaign-against-a-fixed-anchor-generations-4-to-11)
- [Round 11 — Replay window (*replay buffer*)](#round-11--replay-window-replay-buffer)
- [Round 12 — Playoff: choosing the champion without falling into selection bias](#round-12--playoff-choosing-the-champion-without-falling-into-selection-bias)
- [Round 13 — Second campaign, with replay window, from the same starting network](#round-13--second-campaign-with-replay-window-from-the-same-starting-network)
- [Round 14 — Final: `az-gen7` versus `az-gen13`](#round-14--final-az-gen7-versus-az-gen13)
- [Round 15 — The full curve at equal real time, and the diagnostic at equal nodes](#round-15--the-full-curve-at-equal-real-time-and-the-diagnostic-at-equal-nodes)
- [Finding — `--seed` in `tk-selfplay` does not generate independent data, it only shuffles it](#finding----seed-in-tk-selfplay-does-not-generate-independent-data-it-only-shuffles-it)
- [Round 16 — The instrument before the candidates](#round-16--the-instrument-before-the-candidates)
- [Campaign status and next steps](#campaign-status-and-next-steps)

## The campaign at a glance

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../docs/img/az-campana-elo-dark.svg">
  <img alt="Elo of each generation of the self-play campaign against the fixed anchor ab-nnue, with 95% confidence interval. The starting network is at -154.1; the loop crosses zero on the first lap and stays above it. az-gen7, the champion, rises from +124.5 to +164.8 when the measurement is repeated with new data, while az-gen13 falls from +190.8 to +46.6." src="../docs/img/az-campana-elo-light.svg">
</picture>

The blue series is the `elo_vs_ancla` column of
[`az-campaign-kazakh.csv`](az-campaign-kazakh.csv) (32 pairs per
generation); the orange one is the two reruns with 60 pairs and new data
from rounds 12 and 14, and the starting point comes from round 9. It is
regenerated with `cd python/plots && uv run python az_campaign.py` (see
[`docs/img/graphs.md`](../docs/img/graphs.md)).

The three things this figure shows, and that the rest of the notebook
develops: the generational loop **crosses zero on the first lap and stays
above it**; the confidence intervals of 32 pairs are **very wide**, so
wide that almost no pair of consecutive generations is distinguishable
from each other; and the highest mark of the whole campaign (`az-gen13`,
+190.8) **deflated when repeated**, while `az-gen7`'s held up, which is
exactly why the champion is `az-gen7` and not the best isolated figure.

Note on the rows for generations 8 and 12 of `az-campaign-kazakh.csv`:
they share a score (75/128 against `ab-nnue`, with different
pentanomials, `experiments/results/az-gen8-vs-abnnue.json` and
`az-gen12-vs-abnnue.json`) and a position count from their own
generational dataset (2,160,709, verified by arithmetic against
`az-gen11.train.json` and `az-gen12.train.json`, which for generation 12
record the total for the two-generation replay window, not the standalone
dataset). Both coincidences are checked, not a copy-paste error.

## Method rules this campaign follows

1. **The arena decides, not the validation loss.** This is the expensive
   lesson from Phase 4 (ADR 0015 addendum "Paso 7": two networks with
   seemingly flawless training lost to `ab-classic`). The loss is for
   *diagnosing*, not for *deciding*.
2. **Losses from different configurations are not comparable to each
   other.** Changing `--w-margin` changes the number's scale: a lower
   `val_loss` with other weights doesn't mean a better network. Losses are
   only compared between rounds with the same loss function.
3. **One variable per experiment.** When there are two candidates, they
   are tested separately and also together (factorial), not all at once.
4. **The validation split is by complete games**, not by individual
   positions (a contiguous cut over a file written game by game). If
   positions were split at random, positions from the same game would fall
   on both sides and the validation would lie in our favor.
5. **Measured at several time controls**, not one. The brief's criterion
   is "at equal real time" but it does not fix the control, and an
   expensive network amortizes its cost the more time there is. Measuring
   only at short times is measuring on the classical rival's home turf.
   What doesn't work is keeping the favorable control and presenting only
   that one.
6. **At equal nodes is diagnostic, not a criterion.** It separates two
   opposing hypotheses: if `az` competes at an equal node count but loses
   at equal time, the problem is the network's *cost* (smaller network,
   batched inference); if it loses in both, the problem is network and
   search *quality* (train better). These are opposite fixes, and without
   this measurement there's no way to know which one applies.
7. **A 24-pair match doesn't distinguish anything below ~100 Elo.** Added
   on 2026-09-17, and not out of theory: round 8 measured, by accident,
   two *byte-for-byte identical* agents, and the arena returned **+29.0
   Elo [-60.6, +122.8]**. With the known truth at zero, that's the noise
   floor. Consequences: to *rule out* a change, 24 pairs are enough; to
   *adopt* it, at least 60 pairs are needed, and a result below ±30 Elo
   with 24 pairs is not a result, it's noise with a sign.
8. **The SPRT decides, an N-fixed match estimates.** Added on 2026-09-18
   (Phase 7, ADR 0019 D3): the Elo of a run that stops because the SPRT
   hit its boundary is biased by optional stopping, and the confidence
   interval computed as if it were N-fixed doesn't have the 95% coverage
   it appears to. Every figure that goes into `experiments/ELO.md` from
   Phase 7 onward comes from an N-fixed run without `--sprt`; the SPRT is
   used to decide (accept/reject a candidate), never to produce the number
   that gets published.
9. **Seeds separated by high powers of two.** Added on 2026-09-18 (Phase
   7, ADR 0019 D4), for the same reason the §Finding below already
   documented for `tk-selfplay`: `pair_seed = mix(cfg.seed ^ index)` means
   two base seeds that differ by less than the number of pairs walk the
   same set of pairs, just permuted. Measured in real project runs: seeds
   8 and 9 of this campaign share **32/32** pair seeds, and 301 and 302 of
   round 12's playoff, **60/60**. From Phase 7 onward, the seeds of a
   sweep are separated by `2^20 * K` (`K = 1, 2, 3, …`), well above any
   number of pairs used in the project so far.

## How the data is generated

```sh
# Cold start (no network: leaf evaluation via random rollout)
./target/release/tk-selfplay --rollout --ruleset kazakh --games 18000 \
  --threads 12 --seed <s> --simulations 32 --stats \
  --out experiments/datasets/kazakh/selfplay-az-v1.tkds

# Following generations (guided by the previous network)
./target/release/tk-selfplay --net experiments/nets/kazakh/az-vN.onnx \
  --ruleset kazakh --games <n> --threads 12 --seed <s> --simulations <k> \
  --stats --out experiments/datasets/kazakh/selfplay-az-vN+1.tkds

# Training (GPU) + export to ONNX in a single step
cd python/az && uv run python train_az.py \
  --dataset ../../experiments/datasets/kazakh/selfplay-az-vN.tkds \
  --out ../../experiments/nets/kazakh/az-vN --epochs 12
```

The datasets are in `.gitignore` (they weigh GBs, and are regenerable with
the seeds above). Since Phase 6, the networks of the generational line
(`az-gen4.onnx` to `az-gen15.onnx`) are versioned, so a clone can play and
reproduce the Elo curve without training; the campaign's starting
network, `az-v3rm-sims64.onnx`, is still not versioned. What was always
versioned is this diary, the `.train.json` files, and the arena results.

## Real cost of each piece (reference machine: 16 threads, RTX 4060 Laptop)

| Step | Cost |
| --- | --- |
| Rollout self-play, 18,000 games (1.50 M positions) | 40 s |
| Network-guided self-play, 18,000 games at 32 simulations (1.65 M positions) | 2 min 37 s |
| Training, 12 epochs over 1.5 M positions | ≈50 s¹ |
| Arena match, 24 pairs at `movetime=100`, 10 threads | ≈ 2 min |

¹ Approximate figure from Round 1: 12 epochs × 3.1 s/epoch ≈ 37 s of pure
compute plus dataset loading and ONNX export. The exact breakdown is not
available (`az-v1.train.json` wasn't versioned, see "Versioned models" in
`CLAUDE.md`), but the fixed-overhead pattern (7-9 s per training run,
outside the epochs) repeats in the `.train.json` files that are versioned
(`az-gen4` to `az-gen7`), which makes the total of ≈50 s plausible.

Self-play **is not** the bottleneck that brief §6 anticipated: a full
generation (data + training) fits in a few minutes. This is what makes a
campaign of many generations viable.

---

## Round 1 — `az-v1`: cold start via *rollout*

**Hypothesis.** The only network available at the start of Step 6 was the
randomly-weighted one from `tk-net`'s tests. With it, the leaf value is
pure noise and MCTS has nothing to order anything by, so the dataset
wouldn't have usable signal. With `UniformRollout` the value comes from
random games played to completion: weak but real signal. This is the cold
start that `docs/history/fase-5.md` Step 6 anticipated.

**Configuration.** `selfplay-az-v1.tkds`: kazakh, 18,000 games, 32
simulations, seed 20260917, 1,504,817 positions (checksum 2405073382).
Training: 12 epochs, 256×256 trunk (129,547 parameters), `--w-policy 1.0
--w-value 1.0 --w-margin 0.1 --w-result 0.0`, GPU.

**Observation.** It works end to end: `tk-net` loads the `.onnx`, `az`
plays legally and beats the `uct` baseline. But against the classical
champion `ab-nnue` at `movetime=100` it loses **19-1** (-510.7 Elo, 10
pairs). The breakdown by head, which is what really explains why:

| Head | Loss (unweighted) | Weight | Contribution to total |
| --- | --- | --- | --- |
| Margin | 216.2 | 0.1 | **21.6 (92%)** |
| Policy | 1.85 | 1.0 | 1.85 (8%) |
| Value | **0.0085** | 1.0 | **0.0085 (0.04%)** |

Three findings:

1. **The value head —the only one the tree uses to decide— gets 0.04% of
   the gradient.** This isn't a code bug, it's a scale issue: the value
   target is the margin normalized across the 162 stones, so it lives in
   a tiny range and its MSE comes out ≈ 0.0085; the margin is trained in
   raw stones and its MSE comes out ≈ 216. The ratio is 25,000 to 1 **in
   favor of the head the tree doesn't consume** (ADR 0016 D6: the margin
   is auxiliary training signal, the search doesn't read it).
2. **There's no overfitting; there's stagnation.** Validation loss
   flattens at epoch 3 (23.6) and doesn't drop over nine more epochs
   (23.5), while training loss keeps slowly dropping (27.6 → 22.3). There
   isn't too much training: there's a lack of signal to learn from.
3. **The policy is barely above random**: 1.85 cross-entropy against
   2.197 for a uniform policy over 9 moves, and 22% top-1 accuracy.
   Expected at this stage: its targets came from searches guided by
   *rollouts*, where the *priors* are uniform by construction and the
   policy target only carries the `completedQ` signal.

**Profile by game stage** (the monitoring the plan requires from the
first round on, and that Phase 4 postponed):

| Segment | n | Policy cross-entropy | Top-1 | Value error (stones) |
| --- | --- | --- | --- | --- |
| Opening (`ply < 10`) | 18,190 | 2.057 | 0.194 | 22.8 |
| Midgame (`10 ≤ ply < 30`) | 36,062 | 2.037 | 0.184 | 14.7 |
| Endgame (`ply ≥ 30`) | 96,230 | 1.743 | 0.249 | 6.4 |

This is the bias toward endgames the Oware literature (Neumann and Gros)
anticipated, and that the brief warned to watch for: the network does
noticeably better where few stones remain, and in the opening the policy
is *worse than useful uniform*. Noted, not yet fixed: first the gradient
split has to be fixed, which is a more basic cause.

**Decision.** Keep the loop going (a network, however bad, generates
better data than *rollouts*) and, in parallel, tackle the loss imbalance
with a factorial experiment.

---

## Round 2 — `az-v2`: first network-guided iteration

**Hypothesis.** The AlphaZero loop climbs: data generated by `az-v1`
should produce a network better than `az-v1`.

**Configuration.** `selfplay-az-v2.tkds`: kazakh, 18,000 games guided by
`az-v1.onnx`, 32 simulations, seed 20260918, 1,647,018 positions. Training
identical to round 1's.

**Observation.** `az-v2` beats `az-v1` **+126.9 Elo** [+22.0, +261.4]
(27-13 in 40 games, `movetime=100`). The loop works. `val_loss` drops
from 23.5 to 15.7, comparable this time since the loss function didn't
change.

Measured cost of network-guided self-play: 34.3 µs per leaf evaluation
(the real network, versus 4.6 µs for the *rollout*), 87.7% of the time
spent inside the network.

**Decision.** The loop stays, but before spending generations on a
configuration known to be imbalanced, first fix the gradient split
(round 3).

---

## Round 3 — Factorial experiment on gradient allocation

**Hypothesis.** Round 1's diagnosis yields two independent levers:

- `--w-margin 0.1 → 0.01`: so the auxiliary head stops hogging 92% of the
  gradient.
- `--w-result 0.0 → 1.0`: value target = actual game result `{-1, 0, 1}`
  instead of the normalized margin. It has ~100 times more variance, so
  the value head would go from getting 0.04% of the gradient to getting
  something real.

They are tested separately and together, on the **same** dataset
(`selfplay-az-v2.tkds`) so the only variable is the loss function.

**Configuration.** Three networks from the same dataset and the same
seed: `az-v2r` (`--w-result 1.0`), `az-v2m` (`--w-margin 0.01`), `az-v2rm`
(both). Each faces `az-v2` in the arena, 24 pairs, `movetime=100`.

**Observation.** The three cells, 24 pairs each at `movetime=100` against
`az-v2`:

| Variant | Change | Elo vs `az-v2` | Score |
| --- | --- | --- | --- |
| `az-v2r` | `--w-result 1.0` | +120.4 [+24.6, +238.6] | +30 =4 -14 |
| `az-v2m` | `--w-margin 0.01` | +81.0 [+4.6, +166.3] | +29 =1 -18 |
| **`az-v2rm`** | **both** | **+221.1 [+124.6, +364.1]** | **+34 =7 -7** |

Both levers work separately and **their effects are nearly additive**
(120 + 81 ≈ 221), which confirms they were two independent bottlenecks and
not two ways of describing the same one: one was the auxiliary head
hogging the gradient, the other that the value target didn't have enough
variance to produce one.

> **Method reminder**: the `val_loss` values of these three networks
> (16.16 / 3.04 / 3.54) are **not comparable** either to each other or to
> `az-v2`'s (15.67). Lowering `--w-margin` lowers the number by
> definition: it's the same network with the loss measured on another
> scale. The arena decides, and in fact the network with the lowest
> `val_loss` (`az-v2m`, 3.04) is **not** the best of the three.

**Decision.** `--w-result 1.0 --w-margin 0.01` becomes this campaign's
configuration.

**A consequence that has to be written down.** With `--w-result 1.0` the
value head's target stops being the normalized final margin and becomes
the game's result. ADR 0016 D2 defines the semantics of `LeafEval::value`
as "normalized margin", so this is a deviation from the ADR and needs its
addendum. The type contract doesn't change (it's still a scalar in
`[-1, 1]` from the mover's point of view, which is all the tree needs),
but what the number *means* does change: `AzAgent`'s conversion to
`Score` (`root_value × total_stones × Score::PER_STONE`) can no longer be
read as "stones of advantage". Checked that this is purely cosmetic: the
arena doesn't use `AgentReport::score` for anything decisive — it doesn't
adjudicate, doesn't rank, doesn't feed it into statistics (every `score`
in `tk-arena` is its own pentanomial scoreboard). It only affects what
shows up in logs and in TKP's `info score`.

---

## Round 4 — Network size: 128×128 versus 256×256

**Hypothesis.** The phase's criterion is measured **at equal real time**,
so network size isn't a neutral variable: a smaller network evaluates
faster and, with the same clock, allows more simulations. The question
isn't "which predicts better?" but "which plays better per millisecond?".
Besides, size affects the cost of everything that comes after: the
network guides the next generation's self-play, so a cheaper network
means more data per hour.

**Configuration.** Same dataset (`selfplay-az-v2.tkds`), same winning loss
configuration (`--w-result 1.0 --w-margin 0.01`), same seed; the only
variable is `--hidden 128 128` versus `--hidden 256 256` (129,547
parameters).

**Observation.** 24 pairs at `movetime=100`: **+51.0 Elo [-23.0,
+130.1]** favoring the small network, +27 =1 -20. The interval crosses
zero: **not conclusive**. Repeated with 60 pairs (see below) before
deciding anything.

**Decision.** Don't decide yet with 24 pairs — that's precisely the error
method rule 1 wants to avoid, in its statistical variant: making a
decision with an interval that includes "no effect".

---

## Round 5 — Self-play simulations: 32 versus 64

**Hypothesis.** The policy target stored in the dataset comes from the
Gumbel search at that position (ADR 0016 D7). With 32 simulations split
among up to 9 candidates, that target is noisy: each move gets only a few
simulations, and the `completedQ` that ranks it is an average over very
little evidence. More simulations should produce cleaner targets, at the
cost of generating fewer positions per hour.

**Configuration.** Same generator (`az-v2.onnx`), same loss
configuration, same training. `selfplay-az-v3-sims64.tkds`: 12,000 games
at 64 simulations (1.35 M positions) versus `selfplay-az-v2.tkds`: 18,000
games at 32 simulations (1.65 M positions).

**Observation.** **+373.6 Elo [+257.0, +651.6]**, 43-5 in 48 games. It
is, by far, the biggest lever found in the whole campaign.

What makes this conclusive and not a sample-size fluke: the
64-simulation network won **with fewer training positions** (1.35 M
versus 1.65 M). If the effect were "more data, better network", the
result would have gone the other way. What improves isn't the amount of
data but **label quality**: a policy target built with 64 simulations
ranks the moves with twice the evidence per candidate.

**Decision.** Raise simulations and measure again (64 → 128). If the
effect is still large, the campaign's budget is better spent on
simulations per position than on number of games.

---

## Round 6 — Self-play simulations: 64 versus 128 (the big lever saturates)

**Hypothesis.** Round 5 found +373.6 Elo going from 32 to 64 self-play
simulations, and with gains of that size the obvious question is where it
saturates. If 64 → 128 gives another big jump, the campaign's budget is
better spent on simulations per position than on number of games.

**Configuration.** Same generator (`az-v2.onnx`), same seed, same losses
and same training (12 epochs) as round 5; the only variable is
`--simulations`. `selfplay-az-v3-sims128.tkds`: 12,000 games at 128
simulations, 1,193,589 positions (checksum 3415137982), versus
`selfplay-az-v3-sims64.tkds`: 12,000 games at 64 simulations, 1,150,739
positions (checksum 1041673253).

**Observation.** Two matches, different seeds, against `az-v3rm-sims64`:

| Run | Pairs | Score | Elo |
| --- | --- | --- | --- |
| seed 31 | 24 | +25 =0 -23 | +14.5 [-80.9, +112.1] |
| seed 32 | 36 | +33 =4 -35 | -9.7 [-85.8, +65.5] |
| **cumulative** | **60** | **+58 =4 -58** | **≈ 0** |

The cumulative pentanomial comes out almost perfectly symmetric ([13, 1,
32, 1, 13]), which is the clearest way to say "there's no effect": it's
not that the interval includes zero for lack of sample, it's that the
score is exactly balanced after 120 games.

Worth noting what **does** change between the two: with 128 simulations
self-play produces shorter games (99 positions per game versus 112), a
sign that games are decided sooner — the generating agent plays better.
What doesn't improve is the network that comes out of that data.

**Decision.** Fix simulations at 64 for the whole campaign. Round 5's
lever was real but saturates between 64 and 128, and 128 costs twice the
clock time per position generated. 256 or 512 aren't tried: the idea list
had them noted "if 128 keeps rising", and it doesn't.

**An explanation that fits the data, noted as a hypothesis and not a
fact.** ADR 0016, addendum "Paso 4", warns that the `policy_target`
saturates to an exact one-hot in `f32` the larger the budget (`c_visit =
50`). If with 64 simulations the policy target is already close to
saturating, doubling to 128 improves the *ordering* of moves but doesn't
add information to the policy head, which is exactly what's observed.
That turns `c_visit`/`c_scale` —which D7 explicitly left as starting
values to tune— into the natural route if this lever is ever revisited.

---

## Round 7 — Network size, tiebreak at 60 pairs (twice)

**Hypothesis.** Round 4 left 128×128 versus 256×256 unresolved (+51.0 Elo
[-23.0, +130.1] with 24 pairs). The tiebreak was at 60 pairs.

**Configuration.** `az-v2rm-h128` versus `az-v2rm`, 60 pairs, seed 41,
`movetime=100`. It was run **twice**, because of the accident the method
note below tells: two different processes launched the same match at the
same time. With clock-based control the games aren't deterministic, so
the two runs are two different samples of the same question, not a
byte-for-byte repeat.

**Observation.**

| Run | Score | Elo |
| --- | --- | --- |
| A | +62 =3 -55 | +20.3 [-40.6, +82.4] |
| B | +62 =4 -54 | +23.2 [-31.0, +78.6] |

Two nearly identical estimates, both with the interval crossing zero.
With all 120 pairs together the interval would still include zero.

**Decision.** 256×256 stays, the current configuration. The method rule
is not to adopt a change whose interval includes zero, and here there's
nothing to adopt: the effect, if it exists, is small. It also matters
that the match is played **at equal clock time**, so the small network's
speed advantage is already accounted for inside that result — it's not an
effect left outside the measurement that needs adding separately.

**What would make this decision stop holding.** If self-play became the
campaign's bottleneck (today a full generation is ~9 minutes), the small
network would come back to the table for its generation cost, not its
strength. That's not the case now.

---

## Round 8 — Epochs: a non-lever, and the null control that came out of it

**Hypothesis.** Rounds 5 and 6's validation curves were still dropping at
epoch 12, which was the `--epochs` inherited from the old configuration.
If training was being cut off too early, raising epochs would be a free
improvement (3.5 s per epoch).

**Configuration.** Same dataset (`selfplay-az-v3-sims64.tkds`), same
seed, same losses, `--epochs 30` instead of 12.

**Observation.** Training only stopped at epoch 17 via early stopping
(`--patience 5`), and **the best epoch was 12**, with the same
`val_loss` (3.8516) as the 12-epoch run. Epochs 13-17 worsen validation
while training loss keeps dropping: from epoch 12 onward it's
overfitting, not untapped margin. The resulting `.onnx` is
**byte-for-byte identical** to the 12-epoch one (same MD5, `95f13329…`).

**Decision.** Epochs aren't a lever: early stopping was already doing its
job and 12 happened to be the optimum. Left as is. The idea is crossed
off the list.

**This round's gift: a null control.** The arena match between the two
networks was already launched when it was discovered they were the same
file, so instead of discarding it, it was read for what it is — **two
identical agents playing 24 pairs**, where the known truth is exactly 0
Elo:

> `az-v3rm-sims64-e30` vs `az-v3rm-sims64` (identical files): +24 =4 -20,
> **+29.0 Elo [-60.6, +122.8]**.

This is the session's most useful measurement, and it wasn't planned.
With the known truth right there, it says that **a 24-pair match at
`movetime=100` routinely produces ±30 Elo of pure noise**, with a 95%
interval of nearly ±90. This retroactively recalibrates two rounds: round
4's +51.0 and round 6's +14.5 are indistinguishable from this zero. It
becomes method rule 7.

---

## Round 9 — Calibration: how far is `az` from `ab-nnue`?

**Hypothesis.** Before spending hours of campaign it's worth knowing how
much is left. Until now every measurement was relative (`az` versus
`az`), and a chain of "+X Elo per lap" doesn't say where the agent stands
relative to the rival that sets the phase's criterion. Besides, the plan
assumes `az` amortizes its inference cost the more time there is, so the
gap should narrow as the control rises.

**Configuration.** `az:net=az-v3rm-sims64.onnx` versus
`ab-nnue:nnue=nnue-v3.safetensors`, kazakh, at two clock controls, on the
dedicated machine.

**Observation.**

| Control | Pairs | Score | Elo of `az` |
| --- | --- | --- | --- |
| `movetime=100` | 24 | +13 =2 -33 | **-154.1** [-303.7, -45.4] |
| `movetime=1000` | 12 | +4 =5 -15 | **-172.0** [-357.6, -49.9] |

Two readings, both important:

1. **The gap has shrunk enormously.** Round 1 lost 19-1 (-510.7 Elo) at
   the same control. Only ~154 Elo remain, on the order of **a single
   lap** of the generational loop (+126.9 Elo measured in round 2). For
   the first time the phase's criterion is within reach and not a gamble.
2. **The time hypothesis isn't confirmed.** At 1000 ms the gap doesn't
   narrow; if anything it's equal or somewhat worse, with the two
   intervals overlapping plenty. The idea that "the expensive network
   amortizes with more clock" assumes the rival doesn't scale as well,
   and `ab-nnue` is alpha-beta with iterative deepening, which scales
   **very** well with time. This doesn't close the question —the whole
   curve has to be measured at the end, as the plan requires— but it
   warns against counting on long controls to hand the phase over for
   free.

**Decision.** Spend the session's budget on the lever that's still alive
—the generational loop— instead of on more hyperparameter sweeps, and
measure each generation **directly against `ab-nnue`** (round 10).

---

## Method note — two processes measuring at the same time

When this session opened, a background process from the previous session
**was still alive** and running exactly the two measurements the diary
counted as "launched but not collected". Since there was no way to know
that from reading the diary, they were relaunched in parallel by mistake:
for a few minutes there were two self-play runs, one training run, and
two timed matches sharing 16 threads.

Real consequences, so no one reads those numbers without the warning:

- Round 7's two runs and round 6's first run were played with the machine
  loaded. Since these are `az` versus `az` matches at the same
  `movetime`, contention penalizes both sides equally and doesn't bias
  the comparison in a particular direction, but it adds noise. The
  figures that decide something (round 6's cumulative, round 8, round 9)
  were taken with the machine already dedicated.
- The two processes were writing to the **same** dataset and network
  paths. There was no corruption, by pure luck: the new chain aborted
  before reaching self-play, due to a path error in `--out`
  (`tk-arena-cli` already prepends `--results-dir`, so `--out` takes a
  bare name, not a path). That same error was in
  `experiments/az-campaign.sh`, where it has been fixed.

**What to do differently**: before relaunching an "in-flight" measurement,
check that no processes from the previous session are still alive, and
log the task in the diary, not just the command. And never two writers on
the same dataset path.

## Round 10 — Generational campaign against a fixed anchor (generations 4 to 11)

**Hypothesis.** With the gap measured at ~154 Elo (round 9) and the
generational loop worth +126.9 Elo per lap (round 2), an eight-generation
campaign should cross zero against `ab-nnue` and keep rising until it
flattens.

**Method change, adopted before starting.** Up to here each generation
was measured against the previous one. That answers "has it gone up?" but
not "how much is left?", and a chain of relative comparisons can't be
summed: each link carries its own error, of the size of method rule 7's
noise floor. `experiments/az-campaign.sh` is changed so each generation
plays against a **fixed anchor**, `ab-nnue:nnue=nnue-v3.safetensors`,
exactly the rival from the phase's criterion. The CSV column can then be
read directly: when it crosses zero, the criterion is met. It costs the
same.

**Configuration.** Eight generations, initial seed network
`az-v3rm-sims64.onnx`. Each one: 18,000 self-play games guided by the
previous network at 64 simulations (~2.2 M positions), 16-epoch training
with early stopping and `--w-result 1.0 --w-margin 0.01`, 256×256 trunk,
and 32 pairs against the anchor at `movetime=100`. Full log in
`experiments/az-campaign-kazakh.csv` and an arena JSON per generation in
`experiments/results/az-genN-vs-abnnue.json`. Measured cost: 642-715 s
per generation, 1 h 32 min for all eight.

**Observation.**

| Gen | Positions | `val_loss` | Score vs `ab-nnue` | Elo vs `ab-nnue` | 95% CI |
| --- | --- | --- | --- | --- | --- |
| (starting) | — | — | +13 =2 -33 | -154.1 | [-303.7, -45.4] |
| 4 | 2,181,802 | 2.868 | +31 =4 -29 | +10.9 | [-75.3, +98.4] |
| 5 | 2,230,463 | 3.098 | +36 =7 -21 | +83.0 | [+1.8, +174.3] |
| 6 | 2,487,847 | 2.600 | +40 =2 -22 | +100.4 | [+5.0, +213.9] |
| **7** | 2,296,610 | 2.658 | **+42 =2 -20** | **+124.5** | **[+35.2, +233.6]** |
| 8 | 2,160,709 | 2.767 | +35 =5 -24 | +60.3 | [-11.8, +138.1] |
| 9 | 2,297,235 | 3.049 | +32 =6 -26 | +32.7 | [-56.2, +126.1] |
| 10 | 2,270,549 | 2.996 | +32 =3 -29 | +16.3 | [-66.0, +100.5] |
| 11 | 2,207,324 | 2.713 | +36 =5 -23 | +71.6 | [+7.0, +141.5] |

Four of the eight generations (5, 6, 7, and 11) have the whole interval
above zero: they beat the anchor with their own significance, each one on
its own.

Two things, and the second matters more than the first:

1. **The loop crosses zero on the first lap and stays above.** From
   -154.1 to +10.9 in a single generation (~165 Elo), and all eight
   generations end up above the anchor. None loses.
2. **From generation 7 on it doesn't rise: it oscillates.** +124.5 →
   +60.3 → +32.7 → +16.3 → +71.6. Part of that is noise (32 pairs are
   ±75 Elo by method rule 7), but the 108-Elo swing between 7 and 10 is
   more than noise comfortably explains, and the order isn't random: it
   drops three times in a row and then bounces back.

**Reading the oscillation.** Each generation is trained **from scratch
and only with its own dataset**, and that dataset is generated by the
previous network. It's the classic closed loop: if one generation turns
out a bit worse, it generates slightly worse data, and the next one
inherits the dip. AlphaZero doesn't train like this — it trains over a
window of the last few generations, precisely to dampen this. The replay
window was second on the diary's list of untested ideas by interest; this
round promotes it to first, with a concrete symptom to explain and not
just by analogy with the literature.

**Decision.**

- Stop the campaign at generation 11: the improvement signal ran out at
  7, and adding more laps of the same loop only buys more oscillation.
- Don't pick "the best" by reading the column's maximum. With ±75 of
  noise, keeping generation 7 because it scored +124.5 is exactly the
  selection bias method rule 7 warns about: the maximum of eight noisy
  estimates is inflated by construction. The candidates go to a separate
  playoff, with more pairs and independent data (round 12).
- Try the replay window as its own round (round 11), which is the only
  hypothesis this pattern has a fix for.

---

## Round 11 — Replay window (*replay buffer*)

**Hypothesis.** Round 10 left a concrete symptom: the loop rises up to
generation 7 and then oscillates. The candidate explanation is that each
generation is trained **from scratch and only with its own dataset**, so
a dip is inherited by the next dataset and the loop feeds back on itself.
AlphaZero trains over a window of the last few generations precisely to
dampen this.

**What it took.** `train_az.py` only accepted a single `--dataset`. The
window requires reading several `.tkds` files, with two conditions that
aren't cosmetic:

- **The validation split is cut per file, not over the total.** If
  everything were concatenated and the end cut off, validation would
  fall entirely inside the window's last dataset and stop measuring what
  is being trained. Cutting the end of each file also preserves method
  rule 4's property (split by complete games).
- **Each file is read only once.** The first version read twice (once
  for the split and once for the shared validation), and with a
  two-generation window that's ~9 GB of live arrays at once on a machine
  with 15.3 GB and ~7 GB free: training wouldn't start. This is the
  difference between the window working or not, not a micro-optimization.

**Configuration.** A single experiment, one variable, the cleanest the
available material allows: two training runs on **the same generation**
(11), identical in everything except the window.

| Network | Training data |
| --- | --- |
| `az-gen11` (control) | `selfplay-az-gen11.tkds` |
| `az-gen11-replay` | `selfplay-az-gen10.tkds` + `selfplay-az-gen11.tkds` |

**Observation.** Against the anchor `ab-nnue`, 60 pairs each:

| Network | Score | Elo vs `ab-nnue` |
| --- | --- | --- |
| `az-gen11` | +63 =11 -46 | +49.6 [-9.8, +112.0] |
| `az-gen11-replay` | +65 =14 -41 | +70.4 [+16.8, +127.7] |

The two measurements against the anchor suggest the direction but don't
settle it: the difference between two ±60 intervals isn't significant.
The powerful form of the question is the direct comparison, which is the
one that decides:

> `az-gen11-replay` vs `az-gen11`, 60 pairs, `movetime=100`: +64 =11 -45,
> **+55.5 Elo [+7.9, +105.2]**, pentanomial [5, 2, 33, 9, 11].

The whole interval above zero.

**Decision.** **Adopted**: the two-generation replay window becomes the
campaign's configuration (`WINDOW=2` in `experiments/az-campaign.sh`).
It's the first new lever to enter since round 3's loss rebalancing.

**What this round doesn't say.** That a window of 2 is better than 1
says nothing about 3, 4, or 8, which is what reference implementations
use; that hasn't been tested, and the practical limit here is the
machine's memory, not the criterion. Nor does it say the oscillation from
round 10 is cured: that only shows by running a whole campaign with the
window on, which is round 12.

---

## Round 12 — Playoff: choosing the champion without falling into selection bias

**Hypothesis.** The campaign leaves eight generations with Elos ranging
from +16.3 to +124.5 against the anchor, each measured with 32 pairs.
Keeping the maximum of that column would be the error method rule 7
warns about: the maximum of eight noisy estimates is inflated by
construction, because the one that benefits most from the noise is the
one that gets picked. What's needed is **new data** on the candidates.

**Configuration.** Four candidates, 60 pairs each against the anchor
`ab-nnue`, `movetime=100`, new seeds (301-304), dedicated machine. The
candidates are the campaign's two best (generations 7 and 6), the last
one (11, to see whether the end of the loop adds anything) and the
network with round 11's replay window.

**Observation.**

| Candidate | Campaign (32 pairs) | Playoff (60 pairs) | Score |
| --- | --- | --- | --- |
| **`az-gen7`** | +124.5 | **+164.8 [+106.5, +233.4]** | +81 =11 -28 |
| `az-gen6` | +100.4 | +104.4 [+45.8, +169.4] | +74 =7 -39 |
| `az-gen11-replay` | — | +70.4 [+16.8, +127.7] | +65 =14 -41 |
| `az-gen11` | +71.6 | +49.6 [-9.8, +112.0] | +63 =11 -46 |

The campaign's ranking is confirmed with independent data, and
generation 7 doesn't just hold its mark: it improves it (+124.5 →
+164.8). There was no regression to the mean, which is the outcome that
had to be ruled out before trusting it.

**Decision.** `az-gen7` is the champion and the network that goes on to
the time-control curve measurement and the phase criterion's SPRT. The
four measurements are in
`experiments/results/2026-09-17_playoff-*.json`.

**What has to be said when using this number.** The +164.8 Elo are data
independent of what chose the candidate, so they don't carry the
campaign column's bias; but `az-gen7` is still *the best of four*
candidates measured, so the honest number for the phase's criterion is
the SPRT that follows, not this one. This one is for choosing; that one,
for deciding.

---

## Round 13 — Second campaign, with replay window, from the same starting network

**Hypothesis.** Round 11 measured the replay window on *one* isolated
generation (+55.5 Elo). What wasn't known is whether it also cures round
10's **oscillation**, which is the reason it was being tried. That only
shows by running a whole campaign with the window on.

**Configuration.** The design that makes the comparison clean: start the
new campaign from **the same network** the old one had at that point,
`az-gen7`, with everything identical except `WINDOW=2`. So there are two
four-lap trajectories with the same origin and a single variable.

**Observation.**

| Lap from `az-gen7` | Without window (gens 8-11) | With window (gens 12-15) |
| --- | --- | --- |
| 1st | +60.3 | +60.3 |
| 2nd | +32.7 | **+190.8** |
| 3rd | +16.3 | +38.2 |
| 4th | +71.6 | +83.0 |
| **average** | **+45.2** | **+93.1** |

Three readings:

1. **The trajectory with the window runs ~48 Elo above average**,
   consistent with the +55.5 measured directly in round 11. Two
   independent ways of asking the same thing give the same answer.
2. **The first lap gives exactly the same result in both (+60.3), and
   it's not a coincidence**: because of the seed defect documented below,
   generation 12 was trained with practically the same games as
   generation 8. The window couldn't change much when the new dataset
   was the same.
3. **But it still oscillates** (+190.8 → +38.2 → +83.0). The window of 2
   raises the average level; it doesn't flatten the curve. That probably
   needs a longer window, which is what reference implementations use,
   and the limit here is the machine's memory.

**Decision.** The window stays adopted (it already was, by round 11;
this round adds that the effect holds throughout a campaign). It isn't
extended to 3 or more in this session: it doesn't fit in memory with the
current datasets, and that's the next session's work.

---

## Round 14 — Final: `az-gen7` versus `az-gen13`

**Hypothesis.** Generation 13 scored +190.8 Elo against the anchor, the
best figure of the whole campaign, above `az-gen7`'s +164.8. Before
crowning it, the same filter applied to the others has to apply to it
too: new data, and more pairs.

**Observation.**

| Measurement | `az-gen7` | `az-gen13` |
| --- | --- | --- |
| Campaign (32 pairs) | +124.5 | **+190.8** |
| Rerun against the anchor (60 pairs) | **+164.8** | **+46.6** [-16.8, +113.3] |
| Cumulative (92 pairs) | **≈ +150** | ≈ +93 |

`az-gen13` **did** regress to the mean, and hard: from +190.8 to +46.6
when rerun with 60 new pairs. `az-gen7` did the opposite (+124.5 →
+164.8). That difference in behavior between the two is, by itself, the
argument: a high mark that doesn't hold up on repeat was noise.

The direct comparison between the two, 60 pairs, comes out **+23.2 Elo
[-26.7, +74.0]** favoring `az-gen13`: not significant, and also
inconsistent with the ~118 Elo difference their two marks against the
anchor would suggest. It's a reminder that strength isn't transitive
between different styles, and that 60 pairs is still few.

**Decision.** **`az-gen7` is the champion**, and it's the network that
goes on to the time-control curve and the criterion's SPRT. The choice
criterion is its track record against the anchor, which is literally the
phase's question, and it's the more consistent of the two (two
measurements that reinforce each other instead of contradicting). The
direct comparison, being non-significant, doesn't contradict this.

**Declared before measuring the curve**, so there's no doubt the control
wasn't chosen after the fact: the criterion's SPRT goes at
`movetime=100`, the control the whole campaign has been measured with.

---

## Round 15 — The full curve at equal real time, and the diagnostic at equal nodes

**Hypothesis.** The brief's criterion is "at equal real time" but it
doesn't fix the control, and method rule 5 requires measuring the whole
curve instead of picking one point. Round 9 already gave a warning
against the starting intuition: the gap did **not** narrow as the clock
rose, because `ab-nnue` is alpha-beta with iterative deepening and scales
very well with time.

**Configuration.** `az:net=az-gen7.onnx` versus
`ab-nnue:nnue=nnue-v3.safetensors`, kazakh, dedicated machine, six clock
controls. Pairs drop as the control rises because the cost per game
grows linearly; that's why the intervals widen toward the right of the
table, and they have to be read with that in mind.

**Observation — at equal real time (this is the criterion).**

| Control | Pairs | Score | Elo of `az` | 95% CI |
| --- | --- | --- | --- | --- |
| `movetime=50` | 60 | +80 =6 -34 | **+140.4** | [+83.1, +206.0] |
| `movetime=100` | 60 | +69 =7 -44 | **+73.5** | [+15.5, +135.8] |
| `movetime=250` | 40 | +52 =7 -21 | **+142.1** | [+76.3, +219.3] |
| `movetime=500` | 32 | +34 =10 -20 | **+77.2** | [-3.5, +167.4] |
| `movetime=1000` | 24 | +28 =6 -14 | **+104.4** | [+1.2, +230.1] |
| `movetime=2000` | 16 | +20 =3 -9 | **+124.5** | [-7.3, +307.1] |

No faults (`illegal-move`/`timeout`/`crash`) in any of the six.

**What the curve says, and what it doesn't.**

- **All six points are positive**, from the shortest to the longest.
  There is no control where `ab-nnue` retakes the lead, not even a trend
  toward it: the 2000 ms point (+124.5) is above the 100 ms one (+73.5).
- **The curve is flat, not rising or falling.** The range between +73.5
  and +142.1 doesn't describe a trend: it describes the noise of samples
  of 16 to 60 pairs, which by method rule 7 is exactly that size. The
  honest reading is "`az` wins between 70 and 140 Elo across the whole
  range measured", not "wins more at short times" or "amortizes with the
  clock".
- **Three points have the interval touching zero** (500 ms by -3.5; 2000
  ms by -7.3; 1000 ms lands at +1.2 by a hair). This is a direct
  consequence of the few pairs that fit at those controls, not of the
  advantage fading — all three have a solidly positive central estimate.
  This has to be said plainly and the curve shouldn't be presented as six
  significant wins, because they aren't.
- **Round 9's intuition is buried, twice over.** Neither did the gap
  narrow with the clock when `az` was losing, nor does the advantage
  grow with the clock now that it's winning. Time, over the range
  measured, simply isn't the variable that decides this matchup.

**Observation — at equal nodes (diagnostic, not criterion).**

| Control | Pairs | Score | Elo of `az` | 95% CI |
| --- | --- | --- | --- | --- |
| `nodes=5000` | 40 | +53 =10 -17 | +168.4 | [+100.3, +251.3] |
| `nodes=20000` | 24 | +30 =8 -10 | +154.1 | [+58.6, +279.3] |

Method rule 6 set up this diagnostic to separate two opposing hypotheses,
and with `az` winning in both regimes the answer is the good one of the
two possible ones: it wins **more** at equal nodes (+154 to +168) than
at equal clock (+73 to +142), which is the expected direction —at equal
node count it isn't charged the cost of inference, which is ~31 µs per
leaf evaluation— but it **doesn't depend** on that advantage to win.
Translated into decisions: batched inference and a smaller network are
still available improvements, with a ceiling on the order of 50-80 Elo,
but they're no longer a requirement to meet the phase's criterion. That
makes them Phase 6 work, not this one's debt.

**Decision.** With the whole curve measured and positive, run the
criterion's formal SPRT at `movetime=100`, the control declared before
any of this was measured.

---

## Finding — `--seed` in `tk-selfplay` does not generate independent data, it only shuffles it

**How it showed up.** Generation 12 came out with **exactly** 2,160,709
positions, the same number as generation 8, down to the unit. The two
were generated with the same network (`az-gen7`) but with different seeds
(20260928 and 20260932). An exact coincidence in a total of over two
million, summed over 18,000 games of varying length, isn't a coincidence
that can be let slide.

**Check.** Three 400-game self-play runs with the same network and seeds
778, 779, and 780:

- The three files measure **exactly the same bytes** (46,593,389).
- The three have the same 400 games, the same average length (117.66),
  the same minimum (32) and the same maximum (274).
- The contents **do** differ (different MD5s, different inputs, different
  results).
- Seed 779's game-length vector is an **exact permutation** of seed
  778's, with adjacent pairs swapped: `[145, 69, 106, 138, …]` versus
  `[69, 145, 138, 106, …]`.

**Cause.** `bins/tk-selfplay/src/selfplay.rs:203` derives game `i`'s seed
as `mix(cfg.seed ^ i)`. XOR is a bijection: if two base seeds differ by
`d`, then `base' ^ i = base ^ (d ^ i)`, and as long as `d` is smaller than
the number of games, `d ^ i` sweeps the same range of indices. The set of
per-game seeds —and therefore the set of games— is the same; the only
thing that changes is which index each one lands on. With `d = 1` the
effect is literally swapping games two by two, which is exactly what's
observed.

**What it implies.**

- **A second independent self-play batch can't be generated with the
  same network by changing the seed.** For a given network and a given
  number of games, the dataset is essentially unique.
- Generation 12 was therefore trained on practically the same data as
  generation 8. Both scoring +60.3 Elo against the anchor stops being a
  coincidence and becomes a consequence.
- It doesn't invalidate the campaign: each generation uses a different
  **network**, which is the source of variation that matters. What it
  invalidates is the idea of "rerunning with another seed" as a way to
  get more data or an independent replica.

**What it does NOT affect: the arena.** The first reflex was to fear the
same pattern in `tk-arena`, which also has a `mix(cfg.seed ^ index)`
(`tournament.rs:261`). It doesn't apply: there, the XOR only derives the
agents' seeds, and the **openings**, which are a match's source of
variation, come from `random_openings` (`openings.rs:14`), which consumes
a single RNG stream seeded with `mix(seed)` and draws the `count`
openings in sequence. Two different seeds give genuinely different
openings. Round 6's two runs (seeds 31 and 32) accumulating is
legitimate; what wasn't independent were round 7's two runs, which
shared seed 41 and therefore the openings.

**Decision.** Fix the derivation in `tk-selfplay` so different base seeds
give disjoint streams (mix the base seed **before** combining it with the
index, instead of after). Not touched during this campaign: changing it
midway would break comparability between generations of the same batch.
It stays as the first pending fix, with the obvious regression check
—two base seeds, same parameters, different sets of games— and without
touching the invariant that does matter and does hold today (same file
with 1 thread as with 12).

**`tk-arena` is not touched**: its behavior is correct, and even if it
weren't, changing the arena's seed derivation would change the
reproduction of every experiment already logged in `experiments/ELO.md`,
which is a decision for Gonza, not for a work session.

**Addendum (2026-09-17) — fixed when Phase 6 opened.** The campaign
ended, so the reason not to touch it (not breaking comparability
mid-batch) stopped applying. The derivation becomes
`mix(mix(cfg.seed) ^ i as u64)`: the base seed is mixed **before**
combining it with the index, and index `i` enters exactly as before,
which is what keeps the file byte-for-byte identical with 1 thread and
with N. There's a regression test
(`different_base_seeds_produce_independent_games_not_a_reshuffle`) that
checks what a bare `!=` doesn't distinguish: that the multiset of game
lengths also changes, not just the order. **Consequence for anyone
comparing data:** datasets generated before this fix and datasets
generated after it **are not comparable at equal seed** — all fifteen
generations of this campaign predate it.

---

## Round 16 — The instrument before the candidates

**Hypothesis.** This isn't a training round: it's the round the previous
campaign never did. The fifteen rounds above spent **0%** of the budget
characterizing the measuring instrument's own noise, and the result was
exactly what measuring with a ±91 Elo floor would predict: a column of
twelve Elo figures with half-widths of up to ±61
(`az-campaign-kazakh.csv`), from which the point maximum was picked
(`az-gen13`, +190.8), and that maximum deflated to +46.6 as soon as it
was repeated with new data (Round 12). Phase 7 (`docs/history/fase-7.md`)
inverts the order on purpose: first validate that the instrument
distinguishes what it's meant to measure, and only then use it against
real candidates. Full detail, figures, and commands in
`experiments/log/2026-09-18-phase7-blockA-validating-instrument.md` §"Phase 7 — Block A: validating the instrument";
here goes only the reasoning.

**Why a null control isn't enough, and a power control is also needed.**
An A/A (two identical copies of the same agent) proves one thing and only
one: that the instrument doesn't invent a difference where there isn't
one (A1, A2 of Block A). It doesn't prove the complementary half, which
is what really matters for the rest of the phase: that the instrument
**does** detect a real difference when there is one, at the effect size
the phase wants to be able to claim. Without that second control, passing
the null would only say "the instrument doesn't lie upward", not "the
instrument is good for deciding anything" — an instrument with zero
statistical power would pass an A/A just as easily as a well-calibrated
one, with nothing to tell them apart. That's why A3 uses a synthetic
contender with a guaranteed real difference (`simulations=64` versus
`simulations=56` of the same network, without training anything new)
instead of waiting for a real candidate that, if the instrument failed,
would leave no way to know whether it lost for being bad or for not
being seen.

**A3's extrapolation correction, and why it isn't a control failure.**
The plan expected ~+70 Elo for the jump from 56 to 64 simulations,
extrapolating log-linearly from the +373.6 this same notebook's Round 5
measured for the jump from 32 to 64. What was measured was +37.5 Elo
[+10.8, +64.7]. The difference doesn't invalidate the control — it still
decides `H1` with margin, in fewer pairs than required —, and in fact it
makes it more useful for this phase's real purpose: +37.5 Elo is right in
the band where the improvements the rest of the phase wants to measure
live (Blocks B-E), not a difference so big any instrument would see it.
That the extrapolation was off is, in itself, information: it confirms
what Round 6 already hinted (saturation between 64 and 128 simulations)
with an independent data point at a different scale (56 versus 64, not
64 versus 128).

**Why 22% of the budget, and not less.** The whole Block A cost ~67 min
of the ~480-540 min available (a budget of 6-8 h). That's expensive in
relative terms, but the cost of not doing it is already measured: twelve
generations of this same campaign, without it, didn't allow knowing with
confidence which of the two candidate champion networks (`az-gen7` or
`az-gen13`) was better without spending 60 extra pairs per candidate —
in hindsight, not by design. Spending the time upfront characterizing
the noise is cheaper than discovering it mid-campaign.

**Decision.** Block A closes with criteria C1-C4 of `docs/history/fase-7.md`
met. The rest of the phase (Blocks B-E) measures against `az-gen7` and
between candidates using the two-stage P7-SPRT protocol (ADR 0019), with
`--opening-plies 8` (decided in A5, not the project's default of 4) and
seeds separated by `2^20 * K` (method rule 9, above).

---

## Campaign status and next steps

Summary for whoever picks this up. **Everything below is measured, not
assumed.**

### Where the agent stands

`az` **beats `ab-nnue` at equal real time** across the whole range of
controls measured (50 to 2000 ms), between +73 and +142 Elo depending on
the point, and also at equal nodes (+154 to +168). The brief §5 Phase 5
acceptance criterion is decided by the SPRT logged in
`experiments/ELO.md`.

- **Champion network: `experiments/nets/kazakh/az-gen7.onnx`.** Generation
  7 of the first generational campaign, 256×256 trunk, trained with
  `--w-result 1.0 --w-margin 0.01`, 16 epochs with early stopping.
- Starting point of this session, to scale the journey: the best network
  was losing **-154.1 Elo** against `ab-nnue` at the same control, and
  the very first one was losing -510.7.

### What was learned, by effect size

| Lever | Effect | Status |
| --- | --- | --- |
| Self-play simulations, 32 → 64 | +373.6 Elo [+257.0, +651.6] | Adopted (round 5) |
| Loss rebalancing (`--w-result 1.0 --w-margin 0.01`) | +221.1 Elo [+124.6, +364.1] | Adopted (round 3) |
| Generational loop, first lap | ~+165 Elo (-154.1 → +10.9) | Adopted (round 10) |
| Generational loop, laps 2 to 4 (gen 5 to 7) | up to +124.5 against the anchor, then oscillates | Exhausted by the 4th |
| Two-generation replay window | **+55.5 Elo [+7.9, +105.2]** | **Adopted** (rounds 11 and 13) |
| Self-play simulations, 64 → 128 | ≈ 0 (60 pairs, +58 =4 -58) | **Discarded** (round 6) |
| 128×128 network versus 256×256 | +20 to +23, CI crossing zero twice | **Discarded** (round 7) |
| Epochs, 12 → 30 | exactly 0 (early stopping already picked 12) | **Not a lever** (round 8) |

### Current configuration

- **Self-play**: kazakh, 18,000 games per generation, **64 simulations**,
  12 threads.
- **Training**: **256×256** trunk, `--epochs 16` with early stopping
  (`--patience 5`), `--w-policy 1.0 --w-value 1.0 --w-margin 0.01
  --w-result 1.0`, **two-dataset replay window**.
- **Campaign**: `experiments/az-campaign.sh`, which measures each
  generation against the **fixed anchor** `ab-nnue` (not the previous
  generation) with 32 pairs at `movetime=100`. Logged in
  `experiments/az-campaign-kazakh.csv`.
- **Agent in play**: ADR 0016's starting values, untouched
  (`simulations=32` for the first round, `m=16`, `c_visit=50`,
  `c_scale=1`, `c_puct=1.5`). None has been swept yet.

### Known technical debt, and why

1. **`tk-selfplay`'s `--seed` doesn't generate independent data**
   (§Finding above): `mix(cfg.seed ^ i)` means different base seeds
   sweep the same set of games in another order. Not touched in this
   session so as not to break comparability of a campaign running
   mid-course. **Fixed when Phase 6 opened** (§Finding's addendum): this
   campaign's datasets all predate the fix.
2. **The replay window is limited by memory**, not by criterion: two
   generations are ~4.5 GB of decoded arrays on a 15.3 GB machine.
   Reference implementations use longer windows, and round 13 shows the
   window of 2 raises the average level but **doesn't flatten the
   oscillation**. Extending it requires loading in batches from disk
   instead of keeping it all in RAM.
3. **The policy is still worse in the opening than in the endgame**
   across every round measured (the bias from the Oware literature the
   plan required watching for). Still noted and untouched: weighting
   opening positions in the loss is cheap to try and hasn't been tried.

### Untested ideas, by order of interest

- **A longer replay window** (3-8 generations), which is what AlphaZero
  actually does, once the memory problem is solved. It's the natural
  continuation of the only new lever that worked.
- **Gumbel's `c_visit`/`c_scale` and `c_puct`**: ADR 0016 D7 explicitly
  leaves them as starting values to be tuned by SPRT, and no one has
  touched them. Round 6 also gives a concrete reason to suspect
  `c_visit`: if the policy target saturates to one-hot, raising
  simulations stops adding information, which is exactly what was
  observed from 64 to 128.
- **Batched inference and a smaller network**: round 15's equal-nodes
  diagnostic bounds what's there at around 50-80 Elo. It's no longer a
  requirement for the criterion, but it's still real Elo on the table.
- **Weighting the opening in the loss**, for the bias in point 3.
- **The playing agent's simulations** (`simulations=`, currently 32)
  against the clock budget: with a clock, the agent uses doubled rounds,
  so this parameter only fixes the first one.

Phase 7 (`docs/history/fase-7.md`) measured that the policy target only
saturates to one-hot in 2.38% of the dataset (0.00% in the opening and
midgame), so the Round 6 "one-hot saturation" point in this diary is
qualified, not confirmed as a general cause. The project's current
champion is no longer `az-gen7` but `az-p7-gen6`
(`experiments/log/2026-09-18-phase7-blockE-three-publishable-measurements.md` §"Phase 7 — Block E: the three publishable measurements").
