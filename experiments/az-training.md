# Training diary for the Phase 5 network (`az`)

**Status: the diary ends on 2026-09-26** and names `az-p7-gen6` as champion,
which it was then. The later campaigns (3.3 onward: v33 to v35c, `fb38`,
`fb311c`) are recorded in `experiments/log/`, indexed from
`experiments/ELO.md`; the current champion is `fb311c-gen20`.

Lab notebook for the policy/value/margin network of the Gumbel AlphaZero
agent (Phase 5, Steps 6-7; ADR 0016). One entry per round, always with the
same criterion: **hypothesis → configuration → observation → decision**.

Complements, doesn't replace: `experiments/ELO.md` (the formal SPRT runs
and acceptance-criteria results) and `<net>.train.json` next to each
`.pt`/`.onnx` (resolved hyperparameters, device, dataset header/checksum,
per-epoch loss by head, interpretable metrics by game segment). This is
where the reasoning goes — what was tried, observed, and **why** —, which
can't be reconstructed later from the numbers alone.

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

Three things this figure shows: the generational loop **crosses zero on
the first lap and stays above it**; 32-pair confidence intervals are
**very wide** (almost no pair of consecutive generations is
distinguishable); and the campaign's highest mark (`az-gen13`, +190.8)
**deflated when repeated**, while `az-gen7`'s held up — why the champion
is `az-gen7`, not the best isolated figure.

Generations 8 and 12 of `az-campaign-kazakh.csv` share a score (75/128
against `ab-nnue`) and a position count (2,160,709) — both checked, not a
copy-paste error.

## Method rules this campaign follows

1. **The arena decides, not the validation loss** (Phase 4's expensive
   lesson, ADR 0015 addendum "Paso 7": flawless-training networks lost to
   `ab-classic`). Loss is for *diagnosing*, not deciding.
2. **Losses from different configurations aren't comparable**: changing
   `--w-margin` changes the number's scale. Only compare within the same
   loss function.
3. **One variable per experiment**, tested separately and together
   (factorial) when there are two candidates.
4. **Validation split by complete games**, not individual positions —
   random splitting would leak games across the split.
5. **Measured at several time controls, not one**: the brief's criterion
   is "equal real time" but doesn't fix the control, and an expensive
   network amortizes cost with more time. Presenting only the favorable
   control doesn't work.
6. **Equal nodes is diagnostic, not a criterion**: separates network
   *cost* (loses at equal time but not equal nodes → smaller network/
   batching) from network/search *quality* (loses in both → train
   better) — opposite fixes.
7. **A 24-pair match doesn't distinguish anything below ~100 Elo.**
   Added 2026-09-17: round 8 measured two *byte-for-byte identical*
   agents by accident, arena returned **+29.0 Elo [-60.6, +122.8]** —
   the noise floor at zero known truth. 24 pairs are enough to *rule out*
   a change, 60+ to *adopt* one; below ±30 Elo at 24 pairs is noise with
   a sign.
8. **The SPRT decides, an N-fixed match estimates.** Added 2026-09-18
   (Phase 7, ADR 0019 D3): a run stopped by SPRT is biased by optional
   stopping, its CI doesn't have real 95% coverage. Every figure in
   `experiments/ELO.md` from Phase 7 on comes from an N-fixed run without
   `--sprt`.
9. **Seeds separated by high powers of two.** Added 2026-09-18 (Phase 7,
   ADR 0019 D4), same cause as the §Finding below: `pair_seed =
   mix(cfg.seed ^ index)` means two base seeds differing by less than the
   pair count walk the same pairs, permuted. Measured: seeds 8/9 of this
   campaign share **32/32** pair seeds, 301/302 of round 12's playoff
   share **60/60**. From Phase 7 on, sweep seeds separate by `2^20 * K`.

## How the data is generated

```sh
# Cold start (no network: leaf evaluation via random rollout)
./target/release/tk-selfplay --rollout --ruleset kazakh --games 18000 \
  --threads 12 --seed <s> --simulations 32 --stats \
  --out data/datasets/kazakh/selfplay-az-v1.tkds

# Following generations (guided by the previous network)
./target/release/tk-selfplay --net data/nets/kazakh/az-vN.onnx \
  --ruleset kazakh --games <n> --threads 12 --seed <s> --simulations <k> \
  --stats --out data/datasets/kazakh/selfplay-az-vN+1.tkds

# Training (GPU) + export to ONNX in a single step
cd python/az && uv run python train_az.py \
  --dataset ../../data/datasets/kazakh/selfplay-az-vN.tkds \
  --out ../../data/nets/kazakh/az-vN --epochs 12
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

¹ From Round 1: 12 epochs × 3.1 s/epoch ≈ 37 s compute plus dataset
loading/ONNX export. Exact breakdown unavailable (`az-v1.train.json`
wasn't versioned), but the 7-9 s fixed-overhead pattern in versioned
`.train.json` files (`az-gen4` to `az-gen7`) makes ≈50 s plausible.

Self-play **is not** the bottleneck brief §6 anticipated: a full
generation fits in a few minutes, making a many-generation campaign
viable.

---

## Round 1 — `az-v1`: cold start via *rollout*

**Hypothesis.** The only network available was randomly-weighted
(`tk-net`'s tests): pure noise, no usable MCTS signal. `UniformRollout`
gives weak but real signal from random games played to completion — the
cold start `docs/history/fase-5.md` Step 6 anticipated.

**Configuration.** `selfplay-az-v1.tkds`: kazakh, 18,000 games, 32
simulations, seed 20260917, 1,504,817 positions (checksum 2405073382).
Training: 12 epochs, 256×256 trunk (129,547 parameters), `--w-policy 1.0
--w-value 1.0 --w-margin 0.1 --w-result 0.0`, GPU.

**Observation.** Works end to end: `tk-net` loads the `.onnx`, `az` plays
legally and beats `uct`. Against `ab-nnue` at `movetime=100` it loses
**19-1** (-510.7 Elo, 10 pairs). The breakdown by head explains why:

| Head | Loss (unweighted) | Weight | Contribution to total |
| --- | --- | --- | --- |
| Margin | 216.2 | 0.1 | **21.6 (92%)** |
| Policy | 1.85 | 1.0 | 1.85 (8%) |
| Value | **0.0085** | 1.0 | **0.0085 (0.04%)** |

1. **The value head —the only one the tree uses— gets 0.04% of the
   gradient**: a scale issue, not a bug. Value target (margin normalized
   over 162 stones) has MSE ≈ 0.0085; margin (raw stones) has MSE ≈ 216 —
   a 25,000:1 ratio favoring the head the tree doesn't consume (ADR 0016
   D6: margin is auxiliary, search doesn't read it).
2. **No overfitting, stagnation**: validation loss flattens at epoch 3
   (23.6), stays at 23.5 nine epochs later, while training loss keeps
   slowly dropping (27.6 → 22.3) — lack of signal, not too much training.
3. **Policy barely above random**: 1.85 cross-entropy vs 2.197 uniform
   over 9 moves, 22% top-1 — expected, targets came from *rollout*-guided
   searches with uniform priors.

**Profile by game stage** (the monitoring the plan requires from the
first round on, and that Phase 4 postponed):

| Segment | n | Policy cross-entropy | Top-1 | Value error (stones) |
| --- | --- | --- | --- | --- |
| Opening (`ply < 10`) | 18,190 | 2.057 | 0.194 | 22.8 |
| Midgame (`10 ≤ ply < 30`) | 36,062 | 2.037 | 0.184 | 14.7 |
| Endgame (`ply ≥ 30`) | 96,230 | 1.743 | 0.249 | 6.4 |

The endgame bias the Oware literature (Neumann and Gros) anticipated: the
network does better with few stones remaining, and the opening policy is
*worse than uniform*. Not yet fixed: the gradient split is the more basic
cause.

**Decision.** Keep the loop going (any network beats *rollouts*'s data)
and tackle the loss imbalance with a factorial experiment in parallel.

---

## Round 2 — `az-v2`: first network-guided iteration

**Hypothesis.** The AlphaZero loop climbs: data generated by `az-v1`
should produce a network better than `az-v1`.

**Configuration.** `selfplay-az-v2.tkds`: kazakh, 18,000 games guided by
`az-v1.onnx`, 32 simulations, seed 20260918, 1,647,018 positions. Training
identical to round 1's.

**Observation.** `az-v2` beats `az-v1` **+126.9 Elo** [+22.0, +261.4]
(27-13/40, `movetime=100`). The loop works. `val_loss` drops 23.5 → 15.7
(comparable, same loss function). Cost: 34.3 µs/leaf eval (vs 4.6 µs for
*rollout*), 87.7% of time inside the network.

**Decision.** Loop stays, but fix the gradient split (round 3) before
spending generations on a known-imbalanced configuration.

---

## Round 3 — Factorial experiment on gradient allocation

**Hypothesis.** Round 1's diagnosis yields two independent levers:
`--w-margin 0.1 → 0.01` (stop the auxiliary head hogging 92% of the
gradient) and `--w-result 0.0 → 1.0` (value target = game result
`{-1,0,1}` instead of normalized margin, ~100x more variance). Tested
separately and together on the **same** dataset (`selfplay-az-v2.tkds`).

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
(120 + 81 ≈ 221) — two independent bottlenecks, not two descriptions of
the same one.

> **Method reminder**: `val_loss` for these three networks (16.16 / 3.04
> / 3.54) is **not comparable** to each other or to `az-v2`'s (15.67) —
> different scale by construction. The arena decides: the lowest
> `val_loss` (`az-v2m`, 3.04) is **not** the best of the three.

**Decision.** `--w-result 1.0 --w-margin 0.01` becomes this campaign's
configuration.

**Consequence to record**: with `--w-result 1.0` the value target becomes
game result, not normalized margin, deviating from ADR 0016 D2's
semantics (needs its addendum). Type contract unchanged (`[-1,1]` scalar,
all the tree needs), but `AzAgent`'s `Score` conversion no longer reads as
"stones of advantage". Purely cosmetic: `AgentReport::score` isn't used
for anything decisive in the arena (every `score` is its own pentanomial
scoreboard) — only affects logs and TKP's `info score`.

---

## Round 4 — Network size: 128×128 versus 256×256

**Hypothesis.** The phase's criterion is measured **at equal real time**,
so network size isn't neutral: a smaller network allows more simulations
at the same clock. The question is "which plays better per millisecond?",
and size also affects self-play cost for the next generation.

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

**Hypothesis.** The stored policy target comes from Gumbel search (ADR
0016 D7); with 32 simulations over up to 9 candidates it's noisy (few
sims/move, `completedQ` averaged over little evidence). More simulations
→ cleaner targets, at the cost of fewer positions/hour.

**Configuration.** Same generator (`az-v2.onnx`), same loss
configuration, same training. `selfplay-az-v3-sims64.tkds`: 12,000 games
at 64 simulations (1.35 M positions) versus `selfplay-az-v2.tkds`: 18,000
games at 32 simulations (1.65 M positions).

**Observation.** **+373.6 Elo [+257.0, +651.6]**, 43-5/48 games — by far
the campaign's biggest lever.

The 64-simulation network won **with fewer training positions** (1.35 M
vs 1.65 M) — rules out "more data, better network"; what improves is
**label quality**, moves ranked with twice the evidence per candidate.

**Decision.** Raise simulations and measure again (64 → 128). If the
effect is still large, the campaign's budget is better spent on
simulations per position than on number of games.

---

## Round 6 — Self-play simulations: 64 versus 128 (the big lever saturates)

**Hypothesis.** Round 5 found +373.6 Elo going 32 → 64; the obvious
question is where it saturates. Another big jump at 64 → 128 would mean
the budget is better spent on simulations than on games.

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

The cumulative pentanomial is almost perfectly symmetric ([13, 1, 32, 1,
13]) — not an interval-too-wide case, the score is exactly balanced after
120 games.

What **does** change: 128 simulations produce shorter self-play games (99
positions/game vs 112) — the generating agent plays better, but the
resulting network doesn't improve.

**Decision.** Fix simulations at 64 for the campaign. Round 5's lever
saturates between 64 and 128, and 128 costs twice the clock time per
position. 256/512 not tried (noted "if 128 keeps rising", and it doesn't).

**Hypothesis, not fact**: ADR 0016 addendum "Paso 4" warns `policy_target`
saturates to an exact one-hot in `f32` at larger budgets (`c_visit = 50`).
If 64 simulations already nears saturation, 128 improves move *ordering*
without adding policy-head information — matching what's observed, and
pointing to `c_visit`/`c_scale` (D7's untuned starting values) if this
lever is revisited.

---

## Round 7 — Network size, tiebreak at 60 pairs (twice)

**Hypothesis.** Round 4 left 128×128 versus 256×256 unresolved (+51.0 Elo
[-23.0, +130.1] with 24 pairs). The tiebreak was at 60 pairs.

**Configuration.** `az-v2rm-h128` vs `az-v2rm`, 60 pairs, seed 41,
`movetime=100`. Run **twice** by accident (two processes launched the
same match, see method note below); clock-based control isn't
deterministic, so the two runs are independent samples, not a repeat.

**Observation.**

| Run | Score | Elo |
| --- | --- | --- |
| A | +62 =3 -55 | +20.3 [-40.6, +82.4] |
| B | +62 =4 -54 | +23.2 [-31.0, +78.6] |

Two nearly identical estimates, both crossing zero; combined 120 pairs
still would.

**Decision.** 256×256 stays. Method rule: don't adopt a change whose
interval includes zero. Played **at equal clock time**, so the small
network's speed advantage is already inside this result, nothing to add
separately.

If self-play ever became the bottleneck (today ~9 min/generation), the
small network would return for generation cost, not strength — not the
case now.

---

## Round 8 — Epochs: a non-lever, and the null control that came out of it

**Hypothesis.** Rounds 5/6's validation curves were still dropping at
epoch 12 (inherited `--epochs`). If cut off too early, raising epochs
would be a free improvement (3.5 s/epoch).

**Configuration.** Same dataset (`selfplay-az-v3-sims64.tkds`), same
seed, same losses, `--epochs 30` instead of 12.

**Observation.** Training stopped at epoch 17 via early stopping
(`--patience 5`); **best epoch was 12**, same `val_loss` (3.8516) as the
12-epoch run. Epochs 13-17 worsen validation while training loss keeps
dropping — overfitting past 12, not untapped margin. Resulting `.onnx` is
**byte-for-byte identical** (same MD5, `95f13329…`).

**Decision.** Epochs aren't a lever: early stopping already found 12 as
the optimum. Left as is.

**This round's gift: a null control.** The already-launched arena match
turned out to be **two identical agents playing 24 pairs** (known truth
0 Elo):

> `az-v3rm-sims64-e30` vs `az-v3rm-sims64` (identical files): +24 =4 -20,
> **+29.0 Elo [-60.6, +122.8]**.

Unplanned but the session's most useful measurement: **a 24-pair match
at `movetime=100` routinely produces ±30 Elo of pure noise**, 95%
interval near ±90. Retroactively recalibrates round 4's +51.0 and round
6's +14.5 as indistinguishable from zero. Becomes method rule 7.

---

## Round 9 — Calibration: how far is `az` from `ab-nnue`?

**Hypothesis.** Every measurement so far was relative (`az` vs `az`); a
chain of "+X Elo per lap" doesn't say where the agent stands against the
phase's criterion rival. The plan assumes `az` amortizes inference cost
with more time, so the gap should narrow as the control rises.

**Configuration.** `az:net=az-v3rm-sims64.onnx` versus
`ab-nnue:nnue=nnue-v3.safetensors`, kazakh, at two clock controls, on the
dedicated machine.

**Observation.**

| Control | Pairs | Score | Elo of `az` |
| --- | --- | --- | --- |
| `movetime=100` | 24 | +13 =2 -33 | **-154.1** [-303.7, -45.4] |
| `movetime=1000` | 12 | +4 =5 -15 | **-172.0** [-357.6, -49.9] |

1. **The gap has shrunk enormously**: Round 1 lost 19-1 (-510.7 Elo) at
   the same control; only ~154 Elo remain, on the order of **a single
   lap** (+126.9 Elo, round 2). The phase's criterion is within reach.
2. **The time hypothesis isn't confirmed**: at 1000 ms the gap doesn't
   narrow (equal or worse, intervals overlap). `ab-nnue`'s
   iterative-deepening alpha-beta scales very well with time too — a
   warning against counting on long controls, not a closed question (the
   whole curve is still measured at the end).

**Decision.** Spend the budget on the generational loop, not more
hyperparameter sweeps, measuring each generation **directly against
`ab-nnue`** (round 10).

---

## Method note — two processes measuring at the same time

A background process from the previous session **was still alive**,
running the two measurements the diary counted as "launched but not
collected", relaunched in parallel by mistake: for a few minutes, two
self-play runs, one training run, and two timed matches shared 16
threads.

- Round 7's two runs and round 6's first run played with the machine
  loaded — contention penalizes both `az`-vs-`az` sides equally (adds
  noise, no bias). Deciding figures (round 6's cumulative, round 8,
  round 9) were taken with the machine dedicated.
- The two processes wrote to the **same** dataset/network paths; no
  corruption by luck (the new chain aborted on a `--out` path error,
  also fixed in `experiments/az-campaign.sh`).

**Differently next time**: check no processes from the previous session
are alive before relaunching, log the task not just the command, never
two writers on the same dataset path.

## Round 10 — Generational campaign against a fixed anchor (generations 4 to 11)

**Hypothesis.** With the gap at ~154 Elo (round 9) and the loop worth
+126.9 Elo/lap (round 2), an eight-generation campaign should cross zero
against `ab-nnue` and keep rising until it flattens.

**Method change**: each generation now plays against a **fixed anchor**
(`ab-nnue:nnue=nnue-v3.safetensors`, the phase's criterion rival) instead
of the previous generation — relative comparisons can't be summed (each
link carries method rule 7's noise). `experiments/az-campaign.sh` changed
accordingly; the CSV column reads directly against zero, same cost.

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

Four of the eight generations (5, 6, 7, 11) have the whole interval above
zero.

1. **The loop crosses zero on the first lap and stays above**: -154.1 to
   +10.9 in one generation (~165 Elo), all eight end up above the anchor.
2. **From generation 7 on it doesn't rise, it oscillates**: +124.5 →
   +60.3 → +32.7 → +16.3 → +71.6. Partly noise (±75 Elo, method rule 7),
   but the 108-Elo swing (7→10) is more than noise explains, and not
   random (drops three times, bounces back).

**Reading**: each generation trains **from scratch, only its own
dataset**, generated by the previous network — a closed loop where a
dip propagates. AlphaZero trains over a window of recent generations to
dampen this; the replay window moves from second to first on the idea
list, now with a concrete symptom.

**Decision**: stop at generation 11 (signal ran out at 7); don't pick
"the best" by column maximum (exactly the selection bias method rule 7
warns about) — candidates go to a separate playoff (round 12); try the
replay window (round 11), the only hypothesis with a fix for this.

---

## Round 11 — Replay window (*replay buffer*)

**Hypothesis.** Round 10's symptom: the loop rises to generation 7, then
oscillates. Candidate cause: each generation trains **from scratch, only
its own dataset**, so a dip propagates through the loop. AlphaZero trains
over a window of recent generations to dampen this.

**What it took**: `train_az.py` only accepted one `--dataset`. Two
non-cosmetic conditions for reading several `.tkds` files: **validation
split cut per file**, not over the total (else it would fall entirely in
the window's last dataset, and lose method rule 4's per-game property);
**each file read only once** (reading twice would need ~9 GB live arrays
for a two-generation window on a 15.3 GB machine with ~7 GB free —
training wouldn't start).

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

The two measurements against the anchor suggest the direction but two
±60 intervals aren't significant against each other; the decisive form is
the direct comparison:

> `az-gen11-replay` vs `az-gen11`, 60 pairs, `movetime=100`: +64 =11 -45,
> **+55.5 Elo [+7.9, +105.2]**, pentanomial [5, 2, 33, 9, 11].

Whole interval above zero.

**Decision. Adopted**: two-generation replay window becomes the
campaign's configuration (`WINDOW=2`), the first new lever since round
3's loss rebalancing.

**Doesn't say**: whether 3, 4, or 8 (reference-implementation windows) do
better — untested, limited by memory not criterion — nor whether round
10's oscillation is cured (that's round 12).

---

## Round 12 — Playoff: choosing the champion without falling into selection bias

**Hypothesis.** Eight generations range +16.3 to +124.5 against the
anchor (32 pairs each). Picking the column maximum is exactly method
rule 7's error (inflated by construction) — what's needed is **new
data** on the candidates.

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

Campaign ranking confirmed with independent data; generation 7 improves
its mark (+124.5 → +164.8), no regression to the mean.

**Decision.** `az-gen7` is the champion, moves to the time-control curve
and the phase criterion's SPRT. Four measurements in
`experiments/results/2026-09-17_playoff-*.json`.

**Caveat**: +164.8 Elo is independent data (no campaign-column bias), but
`az-gen7` is still *the best of four* measured — the honest number for
the phase's criterion is the SPRT that follows, not this one. This one is
for choosing, that one for deciding.

---

## Round 13 — Second campaign, with replay window, from the same starting network

**Hypothesis.** Round 11 measured the replay window on one isolated
generation (+55.5 Elo); unknown whether it cures round 10's
**oscillation** — only a whole campaign with the window on shows that.

**Configuration.** New campaign starts from **the same network**
(`az-gen7`), everything identical except `WINDOW=2` — two four-lap
trajectories, same origin, single variable.

**Observation.**

| Lap from `az-gen7` | Without window (gens 8-11) | With window (gens 12-15) |
| --- | --- | --- |
| 1st | +60.3 | +60.3 |
| 2nd | +32.7 | **+190.8** |
| 3rd | +16.3 | +38.2 |
| 4th | +71.6 | +83.0 |
| **average** | **+45.2** | **+93.1** |

1. **Trajectory with the window runs ~48 Elo above average**, consistent
   with round 11's +55.5 — two independent methods agree.
2. **First lap identical in both (+60.3), not a coincidence**: the seed
   defect documented below meant generation 12 trained on practically the
   same games as generation 8.
3. **Still oscillates** (+190.8 → +38.2 → +83.0): window of 2 raises the
   average, doesn't flatten the curve — probably needs a longer window,
   limited by memory here.

**Decision.** Window stays adopted (effect holds throughout a campaign).
Not extended to 3+ this session (doesn't fit in memory with current
datasets).

---

## Round 14 — Final: `az-gen7` versus `az-gen13`

**Hypothesis.** Generation 13 scored +190.8 against the anchor, the
campaign's best, above `az-gen7`'s +164.8. Same filter as the others must
apply: new data, more pairs.

**Observation.**

| Measurement | `az-gen7` | `az-gen13` |
| --- | --- | --- |
| Campaign (32 pairs) | +124.5 | **+190.8** |
| Rerun against the anchor (60 pairs) | **+164.8** | **+46.6** [-16.8, +113.3] |
| Cumulative (92 pairs) | **≈ +150** | ≈ +93 |

`az-gen13` **did** regress hard: +190.8 → +46.6 on rerun. `az-gen7` did
the opposite (+124.5 → +164.8) — the behavior difference is itself the
argument that a non-repeating high mark was noise.

Direct comparison, 60 pairs: **+23.2 Elo [-26.7, +74.0]** favoring
`az-gen13` — not significant, and inconsistent with the ~118 Elo their
anchor marks suggest; a reminder strength isn't transitive between
styles, and 60 pairs is still few.

**Decision. `az-gen7` is the champion**, going to the time-control curve
and the criterion's SPRT — more consistent track record against the
anchor (the phase's actual question); the non-significant direct
comparison doesn't contradict this.

**Declared before measuring the curve**: the criterion's SPRT goes at
`movetime=100`, the campaign's control throughout.

---

## Round 15 — The full curve at equal real time, and the diagnostic at equal nodes

**Hypothesis.** The brief's criterion is "equal real time" without a
fixed control; method rule 5 requires the whole curve. Round 9 already
warned the gap did **not** narrow with the clock (`ab-nnue` scales well
with time too).

**Configuration.** `az:net=az-gen7.onnx` vs
`ab-nnue:nnue=nnue-v3.safetensors`, kazakh, dedicated machine, six clock
controls. Pairs drop as the control rises (linear cost/game), widening
intervals rightward.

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

- **All six points positive**, no control where `ab-nnue` retakes the
  lead or trends toward it (2000 ms's +124.5 above 100 ms's +73.5).
- **Flat, not rising or falling**: the +73.5 to +142.1 range is
  method-rule-7 noise at 16-60 pairs, not a trend. Honest reading: "`az`
  wins 70-140 Elo across the range", not "wins more short" or "amortizes
  with clock".
- **Three points touch zero** (500 ms -3.5, 2000 ms -7.3, 1000 ms +1.2) —
  a consequence of fewer pairs at those controls, not fading advantage
  (all three central estimates solidly positive); not six significant
  wins.
- **Round 9's intuition buried twice**: gap didn't narrow while losing,
  advantage doesn't grow while winning. Time isn't the decisive variable
  here.

**Observation — at equal nodes (diagnostic, not criterion).**

| Control | Pairs | Score | Elo of `az` | 95% CI |
| --- | --- | --- | --- | --- |
| `nodes=5000` | 40 | +53 =10 -17 | +168.4 | [+100.3, +251.3] |
| `nodes=20000` | 24 | +30 =8 -10 | +154.1 | [+58.6, +279.3] |

Method rule 6 separates two hypotheses; winning in both regimes is the
good answer: wins **more** at equal nodes (+154-168) than equal clock
(+73-142), expected (inference cost, ~31 µs/leaf, not charged), but
**doesn't depend** on that advantage. Batched inference and a smaller
network remain available (ceiling ~50-80 Elo) but aren't required to meet
the criterion — Phase 6 work, not this one's debt.

**Decision.** Whole curve positive: run the criterion's formal SPRT at
`movetime=100`, declared before measuring.

---

## Finding — `--seed` in `tk-selfplay` does not generate independent data, it only shuffles it

**How it showed up.** Generation 12 came out with **exactly** 2,160,709
positions, matching generation 8 to the unit — same network (`az-gen7`),
different seeds (20260928, 20260932). An exact coincidence over 18,000
games of varying length isn't one that can be let slide.

**Check.** Three 400-game self-play runs, same network, seeds 778, 779,
780:

- The three files measure **exactly the same bytes** (46,593,389).
- The three have the same 400 games, the same average length (117.66),
  the same minimum (32) and the same maximum (274).
- The contents **do** differ (different MD5s, different inputs, different
  results).
- Seed 779's game-length vector is an **exact permutation** of seed
  778's, with adjacent pairs swapped: `[145, 69, 106, 138, …]` versus
  `[69, 145, 138, 106, …]`.

**Cause.** `bins/tk-selfplay/src/selfplay.rs:203` derives game `i`'s seed
as `mix(cfg.seed ^ i)`. XOR is a bijection: for base seeds differing by
`d` smaller than the game count, `d ^ i` sweeps the same index range —
same set of games, different index assignment. `d = 1` literally swaps
games two by two, matching what's observed.

**Implications**: a second independent self-play batch can't be
generated from the same network by changing the seed (the dataset is
essentially unique per network/game-count). Generation 12 trained on
practically the same data as generation 8 — their shared +60.3 Elo is a
consequence, not a coincidence. Doesn't invalidate the campaign (each
generation uses a different **network**, the variation that matters),
but invalidates "rerun with another seed" as a way to get independent
data.

**Does NOT affect the arena**: `tk-arena` also has `mix(cfg.seed ^
index)` (`tournament.rs:261`), but there it only derives agent seeds —
**openings** (the match's real variation) come from `random_openings`
(`openings.rs:14`), a single RNG stream seeded with `mix(seed)`. Two
seeds give genuinely different openings. Round 6's two runs (seeds 31/32)
accumulating is legitimate; round 7's two runs (shared seed 41) weren't
independent.

**Decision.** Fix `tk-selfplay`'s derivation so different base seeds give
disjoint streams (mix the base seed before combining with the index).
Not touched mid-campaign (would break comparability); first pending fix,
with the obvious regression check (two base seeds, same parameters,
different game sets), preserving the invariant that holds today (same
file with 1 thread as with 12).

**`tk-arena` not touched**: correct behavior, and changing its seed
derivation would break reproduction of every experiment already logged in
`experiments/ELO.md` — a decision for Gonza, not a work session.

**Addendum (2026-09-17) — fixed when Phase 6 opened.** Campaign ended,
so the mid-batch comparability reason stopped applying. Derivation
becomes `mix(mix(cfg.seed) ^ i as u64)`: base seed mixed **before**
combining with the index, index enters as before (keeps 1-thread/N-thread
byte-for-byte identity). Regression test
(`different_base_seeds_produce_independent_games_not_a_reshuffle`) checks
the multiset of game lengths changes, not just the order. **Consequence**:
datasets before/after this fix aren't comparable at equal seed — all
fifteen generations of this campaign predate it.

---

## Round 16 — The instrument before the candidates

**Hypothesis.** Not a training round: the one the previous campaign never
did. The fifteen rounds above spent **0%** of budget characterizing the
instrument's own noise — predictable result at a ±91 Elo floor: a column
of twelve Elo figures with half-widths up to ±61
(`az-campaign-kazakh.csv`), point maximum picked (`az-gen13`, +190.8),
deflated to +46.6 on repeat (Round 12). Phase 7
(`docs/history/fase-7.md`) inverts the order: validate the instrument
first, then use it. Full detail in
`experiments/log/2026-09-18-phase7-blockA-validating-instrument.md`
§"Phase 7 — Block A: validating the instrument"; here only the reasoning.

**Why a power control too**: an A/A only proves the instrument doesn't
invent a difference (A1, A2). It doesn't prove the complementary half —
that it **detects** a real difference at the effect size that matters —
an instrument with zero power passes an A/A just as easily as a
well-calibrated one. A3 uses a synthetic contender with a guaranteed real
difference (`simulations=64` vs `simulations=56`, same network, nothing
new trained), so a failure can't be confused with "no real candidate
seen".

**A3's extrapolation correction**: plan expected ~+70 Elo (log-linear
from Round 5's +373.6 for 32→64); measured **+37.5 [+10.8, +64.7]** —
doesn't invalidate the control (still decides H1 with margin, fewer pairs
than required), and puts it right in the band this phase's real
improvements live in. Confirms Round 6's saturation hint (64→128) with an
independent data point at a different scale.

**Why 22% of the budget**: Block A cost ~67 min of ~480-540 available.
Cost of not doing it: twelve generations of this campaign couldn't
confidently pick between `az-gen7`/`az-gen13` without 60 extra pairs per
candidate, in hindsight. Cheaper to characterize noise upfront.

**Decision.** Block A closes, criteria C1-C4 met. Rest of the phase
(Blocks B-E) uses the two-stage P7-SPRT protocol (ADR 0019),
`--opening-plies 8` (A5), seeds separated by `2^20 * K` (method rule 9).

---

## Campaign status and next steps

Summary for whoever picks this up. **Everything below is measured, not
assumed.**

### Where the agent stands

`az` **beats `ab-nnue` at equal real time** across 50-2000 ms (+73 to
+142 Elo) and at equal nodes (+154 to +168). Brief §5 Phase 5's
acceptance criterion is decided by the SPRT logged in
`experiments/ELO.md`.

- **Champion network: `data/nets/kazakh/az-gen7.onnx`** — generation 7,
  256×256 trunk, `--w-result 1.0 --w-margin 0.01`, 16 epochs early
  stopping.
- Starting point: the best network was losing **-154.1 Elo** against
  `ab-nnue`, the very first one -510.7.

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
   (§Finding above), not touched mid-campaign. **Fixed when Phase 6
   opened**: this campaign's datasets all predate the fix.
2. **Replay window limited by memory**, not criterion: two generations
   are ~4.5 GB on a 15.3 GB machine. Round 13: window of 2 raises the
   average but **doesn't flatten the oscillation**; extending needs
   batch loading from disk.
3. **Policy still worse in the opening than the endgame** (Oware
   literature bias), untouched: weighting opening positions in the loss
   is cheap and hasn't been tried.

### Untested ideas, by order of interest

- **A longer replay window** (3-8 generations), once memory allows —
  natural continuation of the only new lever that worked.
- **Gumbel's `c_visit`/`c_scale`/`c_puct`**: ADR 0016 D7 leaves them
  untuned; Round 6 suspects `c_visit` (one-hot saturation would explain
  64→128's null effect).
- **Batched inference and a smaller network**: round 15 bounds this at
  ~50-80 Elo, no longer required for the criterion but still on the
  table.
- **Weighting the opening in the loss**, for point 3's bias.
- **Playing agent's `simulations=`** (currently 32) against the clock
  budget: with a clock, doubled rounds mean this only fixes the first
  one.

Phase 7 (`docs/history/fase-7.md`) measured that the policy target only
saturates to one-hot in 2.38% of the dataset (0.00% in the opening and
midgame), so the Round 6 "one-hot saturation" point in this diary is
qualified, not confirmed as a general cause. The project's current
champion is no longer `az-gen7` but `az-p7-gen6`
(`experiments/log/2026-09-18-phase7-blockE-three-publishable-measurements.md` §"Phase 7 — Block E: the three publishable measurements").

## 2026-09-25 — Roadmap 3.1: mixing the search value into the value target

Full detail: `experiments/log/2026-09-25-roadmap-3.1-value-mix.md`,
`experiments/v31-value-mix-kazakh.csv`. Branch
`roadmap-3.1-value-mix`, commit `d29f204` adds `train_az.py --value-mix
λ` (`value_target = (1-λ)·z + λ·root_value`, `.tksp` v2's `root_value`).

**Hypothesis.** The champion's original 2-generation training window is
gone from disk; regenerating it with the champion (`az-p7-gen6`,
same self-play config as the P7 campaign) and training three
otherwise-identical candidates that only differ in `--value-mix` (0.0
control, 0.5, 0.75) tells us whether mixing the search's own root value
into the value target helps at fixed everything else.

**Configuration.** Two fresh `.tksp` v2 datasets (15,000 games each, 64
simulations, `--opening-plies 4`, `--temperature 1.0
--temperature-plies 12`, champion net), trained from scratch (the
campaign never fine-tunes from the champion — confirmed by reading
`train_az.py` and `az-campaign.sh`: no init/resume flag exists), same
`train_args` as the campaign (`--epochs 48 --lr-schedule cosine
--patience 48`).

**Observation.** Stage-1 screening (`--tc nodes=1000`, SPRT `[0, 20]`):
control `H0` (-7.1 Elo, expected — same target, new data, no reason to
beat the champion); λ=0.5 **H1** (+20.5 Elo [+4.1, +37.0], 441 pairs);
λ=0.75 **H1** (+20.2 Elo [+4.1, +36.4], 482 pairs). Both non-control
candidates clear screening. `val_loss` fell monotonically with λ
(3.3848 → 3.1024 → 3.0307), but that comparison is **not evidence of
strength**: `--value-mix` changes the value head's own target
(`root_value` is lower-variance than the ±1 result at `w_result=1.0`),
so the loss shrinking is partly mechanical — only the gate outcome
speaks to playing strength.

**Decision.** Pending: stage 2 (fixed N at `--tc movetime=100`, the
number that would actually enter `experiments/ELO.md`) has **not**
been run for λ=0.5 or λ=0.75. ADR 0019 requires the machine dedicated
for a `movetime=` measurement; a sibling `roadmap-1.1-az-movetime`
experiment was still active when stage 1 finished, and the coordinator's
authorization to share the machine covered only the deterministic
`nodes=`-based steps of this round, not stage 2. The coordinator decides
when to run stage 2 and, from its result, whether either candidate
becomes the published champion.

## 2026-09-26 — Roadmap 3.2: recording the opening

Full detail: `experiments/log/2026-09-26-roadmap-3.2-record-opening.md`,
`experiments/v32-opening-kazakh.csv`. Worktrees `.claude/worktrees/opening`
(branch `roadmap-3.2-record-opening`, adds `tk-selfplay --opening-fraction`)
and `.claude/worktrees/training` (branch `roadmap-3.1-value-mix`,
`--value-mix`). Ran under the same kind of shared-machine authorization as
3.1 (a concurrent 12-thread fixed-node match); no `movetime=` stage-2 run.

**Hypothesis.** Half the self-play games from 3.1's window regenerated with
`--opening-fraction 0.5` (the rest unchanged: random 4-ply opening,
unrecorded), training one candidate at the same λ=0.75 value-mix that
cleared 3.1's screening, tells us whether recording the opening fixes the
two "done when" criteria the roadmap names: the opening-bin loss should
drop, and the bare-vs-book Elo gap should narrow.

**Configuration.** Two fresh `.tksp` v2 datasets (`v32-window-a/-b`, same
seeds as 3.1's window-a/-b, `--opening-fraction 0.5` added), one candidate
`v32-open05-mix075` trained identically to 3.1's λ=0.75 run. A third,
separate self-play set (`v32-heldout-opening`, `--opening-fraction 0.0`,
fresh seed) for a like-for-like validation comparison against `v31-mix075`.

**Observation.**

- Opening-bin loss (held-out set, both networks scored with
  `train_az.py`'s own `evaluate()`): `v31-mix075` 9.264 -> `v32-open05-mix075`
  3.717 (policy top-1 accuracy 0.29 -> 0.95). **Criterion met.**
- Stage-1 screening vs champion `az-p7-gen6` (`--tc nodes=1000`, SPRT
  `[0, 20]`): **H1**, +18.1 Elo [+3.6, +32.7], 600 pairs.
- Stage-1 vs `v31-mix075` directly (isolates the opening-recording effect
  from the shared λ=0.75 value-mix): **H0**, +0.0 Elo [-16.0, +16.0], 446
  pairs — no measurable head-to-head effect on top of value-mix alone.
- Bare `az` vs `az`+book at `--opening-plies 0`, `--tc nodes=1000`, 200
  pairs fixed N: champion's book gap -112.3 Elo (unchanged order of
  magnitude from before); candidate's book gap **-474.1 Elo — wider, not
  narrower**. **Criterion not met — the opposite happened.** No
  crash/forfeit found; not explained further this round (see the log's
  "Anomalies" section for a speculative, unconfirmed reading).

**Decision.** `v32-open05-mix075` clears stage-1 screening exactly like
3.1's candidates; no stage-2 run, no figure enters `experiments/ELO.md`.
The book-gap result is flagged for the coordinator: recording the opening
fixed the aggregate opening-bin loss but made the network's blind spot at
the literal starting position measurably worse, not better — the roadmap's
premise for 3.2 needs revisiting before any follow-on item builds on "the
book should now be worth less".
