# 2026-10-05 — Review of the `az` network, its inputs and its training

Scope: the champion `data/nets/kazakh/v35b-gen75.safetensors` (MLP
237 → 256 → 256 → {policy 9, value 1, margin 1}, 129,547 parameters), the
input encoding it reads (`crates/tk-nnue/src/encoding.rs`,
`docs/nnue-encoding.md`), and the recipe that trained it
(`python/az/train_az.py`, `python/az/dataset.py`, the v35b campaign). The
numbers come from `data/nets/kazakh/v35b-gen75.train.json` (the training
record of the champion itself) and from reading the code. Nothing here was
measured for Elo; every recommendation names the measurement that would
decide it. Gonza waived backward compatibility for this review: a finding
is ranked by what it costs the network, not by what changing it would
break.

**Status (2026-10-05, same day).** The findings are in the roadmap:

- finding 1 is item 3.14;
- findings 2-4 went into 3.8's 407-wide input (ADR 0016 addendum
  2026-10-05; the "How this interacts with 3.8" order below was adopted);
- findings 5 and 6 are 3.15 and 3.16;
- findings 7 and 8 are 3.17 and 3.18;
- finding 10 is in §6;
- finding 9 needs no action.

**Verdict.** The pipeline is sound in the places that usually go wrong
(validation split by game, canonical side-to-move encoding, soft policy
targets with a stable log-softmax, EMA, warm start with a growing window),
so this is not a broken recipe. Two things are clearly wrong and cheap to
fix: an auxiliary loss that dominates the objective, and a block of inputs
that carry no information yet cost a quarter of the first layer's work at
play time. The rest are second-order (scaling, phase balance, replay ratio,
the value head's loss), each worth one measurement.

## Ranked findings

### 1. HIGH — The auxiliary margin loss dominates the objective

The margin head regresses the final stone margin with an **unnormalised**
MSE in stones² (`train_az.py`, `per_row_losses`), weighted `w_margin = 0.01`.
In the champion's own last epoch, on validation:

| Term | Raw value | Weight | Contribution | Share of total |
| --- | ---: | ---: | ---: | ---: |
| policy (cross-entropy) | 1.195 | 1.0 | 1.195 | 43 % |
| value (MSE on `[-1, 1]`) | 0.041 | 1.0 | 0.041 | 1.5 % |
| margin (MSE, stones²) | 151.1 | 0.01 | 1.511 | **55 %** |

A head the search never reads (ADR 0016 D6) is more than half of the loss,
and its gradient flows through the shared trunk. The value head, which the
search reads at every leaf, is 1.5 % of it. The same total is what picks
the "best epoch" and drives early stopping, so model selection is also
mostly a margin-regression contest. The margin MSE is heavy-tailed (opening
positions: 405 stones²), so its gradient is driven by the most uncertain,
least useful positions.

`w_margin = 0.01` was adopted in Phase 5 from a 24-pair, non-SPRT factorial
on a different network and data (`experiments/az-training.md` round 3);
that is not evidence for today's lineage.

**Change.** Normalise the margin target (divide by 81, the winning
threshold, or by its standard deviation, ≈ 12 stones) and use a Huber loss,
then pick `w_margin` so the term is ≈ 5-10 % of the total. Select the best
epoch on `policy + value` only. **Measure:** one warm-started generation
with and without, fixed-N screen at `nodes=1000` on the balanced suite. It
changes training only, not the encoding or the engine.

### 2. HIGH — Dead inputs: no information, a quarter of the play-time first layer

For `kazakh`, the only ruleset trained or measured (ADR 0021 D6):

- **`in_row`** (18 inputs): always 1, because kazakh has all 9 pits on
  each side. Zero variance, zero information. The Rust forward pass gathers
  only active (non-zero) inputs (`crates/tk-net/src/mlp.rs`), and a kazakh
  position has ≈ 70 active inputs (4 per pit at the start: count, one-hot
  bucket, parity, `in_row`). **18 of those ≈ 70 are `in_row`**, so about
  25 % of the first-layer work of every leaf evaluation is spent adding
  the same constant vector. That is pure time-to-depth at a clock.
- **Impossible tuzdik slots** (20 of the 36 mask inputs): your tuzdik can
  only sit in the rival's row and never on its last pit, and the same holds
  for the rival's in your row. So 9 + 1 slots per mask are structurally
  always 0. They cost no compute (never active) but are dead weights.
- **`is_white_to_move`** (1 input): the rules are colour-symmetric and the
  encoding is already canonicalised to the side to move, so the value of a
  position cannot depend on colour. This input can only fit spurious
  colour correlations of the self-play data. Remove it, or prove it
  harmless by flipping it at evaluation and checking the outputs do not
  move.

**Change.** A clean `az` encoding without these 39 inputs. That is a format
break, which Gonza has already authorised for 3.8 and waived in general
today, so it should ride on 3.8's encoding rather than be a second break
later (see "How this interacts with 3.8" below). **Measure:** bench
evaluations/s first (expected ≈ +15-25 % first-layer throughput), then
equal-time Elo at `movetime=100`.

### 3. HIGH (already in flight as 3.8) — The count representation hides the tactics

Exact counts are one-hot only up to 6, and "7 or more" is one bucket. But
where a sowing lands (`src + n − 1 mod 18`), and therefore every capture
and tuzdik, depends on the exact count, often well above 7. The only exact
signal above 6 is the scalar `count / 162`, from which a 256-wide ReLU MLP
would have to learn a modular function. 3.8 step 0 measured the symptom:
top-1 0.48 vs 0.78 when the target move sows from a pit above 6 stones.
The champion's record shows the same pattern by phase: policy top-1 0.46
in the opening and middlegame against 0.73 in the endgame.

3.8 is the right fix, and the principled one: give the network the
consequences of each move (landing pit, capture, kazan deltas, tuzdik,
game end) instead of a longer one-hot. Two refinements from this review:

- **Drop `legal`** from each move block: it equals the sum of that block's
  landing one-hot exactly (the 3.8 fixture test asserts it). It is a
  perfectly collinear feature.
- Keep `captures` and the kazan deltas both. They overlap (a capture moves
  your kazan) but differ in the tuzdik and atsyrau cases, and a flag plus a
  magnitude is a reasonable pair for an MLP.

### 4. MEDIUM — Scalar inputs on a tiny scale, under weight decay

The scalars are divided by the total stone count, 162: pit counts land in
≈ [0, 0.2] and kazans in [0, 0.5], while one-hot inputs are 0/1. AdamW
adapts the step size per parameter, so the scale alone does not stall
learning. But decoupled weight decay (0.01) shrinks every weight equally,
and a weight that must be ≈ 10× larger to use a 0.1-scale input is
penalised 100× more in the L2 sense. The recipe therefore quietly
regularises away exactly the count-magnitude signal that finding 3 says is
scarce.

The kazans also carry the game's real non-linearity, the distance to 82
(the win threshold), only implicitly.

**Change.** Scale pit counts so that typical values are O(1) (for example
`count / 9`, the starting count, or `log1p(count)`). Encode each kazan as
the distance to victory, `(82 − kazan) / 82`, clamped to `[0, 1]`. The
constant total (`Σ pits + kazans = 162`) makes one of the scalars a linear
combination of the others; that is harmless for a network with weight
decay and needs no action beyond not adding more of it.

### 5. MEDIUM — Endgame positions dominate the gradient

75 % of training positions are at ply ≥ 30 (574,968 of 761,627 in the
champion's validation split), where the policy is easy (top-1 0.73). The
opening and middlegame, where the loss is ≈ 1.5 nats and top-1 ≈ 0.46,
supply a quarter of the gradient. The 2026-10-05 tablebase-reach count
also shows these late positions are not solved endgames (only 0.14 % sit
in the tablebases); they are simply numerous because games are long.

**Change.** Subsample late positions when recording (KataGo-style: keep
every position up to ply 30, a fraction after it), or weight the loss by
phase. **Measure:** same machine time, fixed-N screen.

### 6. MEDIUM — Replay ratio ≈ 24

Each generation trains 6 epochs over a 4-generation window. A position is
therefore seen ≈ 6 × 4 = 24 times over its life in the window, warm-started
every time. AlphaZero and KataGo train each sample a handful of times;
high reuse of stale, self-correlated data (about 105 positions per game,
one result label per game) favours memorising old games over tracking the
current policy. The train/val gap is small (2.698 vs 2.748), but the
validation games come from the same window, so the gap cannot reveal
staleness.

**Change.** Express the training budget as samples per new row (for
example 4-8), not as epochs over the window. This is the natural companion
of 3.11's growing window, and should be measured in the same campaign.

### 7. MEDIUM-LOW — The value head: tanh + MSE

The value is a `tanh` regression on `0.25 · z + 0.75 · root_value` (the
measured `--value-mix 0.75`). MSE on a bounded target is acceptable, but a
three-way win/draw/loss head trained with cross-entropy gives calibrated
probabilities, better-conditioned gradients near ±1 (where `tanh`
saturates), and an explicit draw class: 81-81 draws and repetition draws
(ADR 0023) both exist. The 1.5 % loss share in finding 1 is partly a
consequence of the MSE scale. This is lower priority than findings 1-6 and
changes `tk-net`'s output contract, so it should go after them.

### 8. LOW — Policy loss over illegal pits

Training applies the softmax over all 9 logits, with zero targets on
illegal pits, while inference masks to legal moves
(`crates/tk-agents/src/net_eval.rs`). Capacity goes into pushing illegal
logits down, which play never uses. With 3.8 the legal mask is in the input
(or derivable from it), so mask the logits in the loss too.

### 9. LOW — Residual collinearity, and why it mostly does not matter here

- The count one-hot sums to 1 in every pit (the dummy-variable trap with
  the bias).
- Parity is a function of the one-hot for counts ≤ 6.
- The 162-stone conservation ties the scalars together.

In ordinary least squares this would make coefficients unidentifiable. In a
network trained by SGD with weight decay it only spreads weight across
equivalent inputs; it does not destabilise training. No action is needed
beyond findings 2-4, which remove the costly part (constants and
mis-scaling).

### 10. LOW — Metrics that mislead

`value_mae_stones` multiplies the value error by 162 as if the value were a
stone margin, but with `w_result = 1` the value predicts the result, so the
figure (18 "stones") means nothing. Report value MSE (or WDL accuracy after
finding 7) and the policy-target entropy. The policy-target entropy is
worth logging anyway: the Gumbel target `softmax(logits + (50 + max_n) · q)`
with unnormalised `q` can be close to one-hot, and how close it is to
one-hot sets how much a soft target adds over the played move.

## What is already right

- Validation split cuts at game boundaries (`dataset.py`,
  `_file_split_point`): there is no leakage of correlated positions from
  one game into both sides.
- The encoding is canonical to the side to move, so one network serves
  both colours without learning the board twice.
- The policy loss is a soft-target cross-entropy computed with logsumexp,
  which is numerically stable.
- EMA of the weights (3.7, measured +14.5) and warm start with cosine
  restarts (3.4, measured) are both measured and both standard.
- The shuffle buffer (8 chunks of 65,536 rows) mixes thousands of games
  per batch, so batches are not dominated by consecutive positions of one
  game.
- The model is deliberately small for time-to-depth at play, and the Rust
  forward pass exploits input sparsity. Findings 2 and 4 make that
  sparsity cheaper rather than fighting it.

## How this interacts with 3.8 (code in review, not merged)

3.8 currently extends the old 237 inputs (prefix design), so that the
champion still loads and the old-input control can be trained by slicing
the same data. With backward compatibility waived, the cleaner order is:

1. **Finding 1 first.** It is training-only and a single generation
   measures it; every later comparison then runs on the corrected loss.
2. **One new `az` encoding** that combines 3.8's move block (without
   `legal`) with findings 2 and 4: no `in_row`, no turn input, tuzdik masks
   reduced to the 9 legal slots each, rescaled counts, kazans as distance
   to victory. The old 237 encoding stays only until the new one wins the
   3.8 measurement; then it is deleted (ADR 0021 D7), including the
   prefix plumbing in `tk-net` and `.tksp`. Trade-off: the control can no
   longer be trained by slicing the same dataset, so it is trained on the
   v35b data already on disk at equal data budget. That is a weaker "same
   data" than slicing, but it measures the whole change at once.
3. Findings 5 and 6 go with 3.11's campaign (same machine-time
   comparison), and findings 7 and 8 come after.

If the order above is adopted, 3.8's in-review code changes in scope rather
than starting over: `encode_az` gets a different base block, and the rest
(width-keyed loading, variable-width `.tksp`, `--input`, warm start with
zero columns) carries over. The zero-column warm start only applies while
the new input is a strict extension of the old, so under the clean
encoding the first new-input generation starts cold or from a short
distillation.
