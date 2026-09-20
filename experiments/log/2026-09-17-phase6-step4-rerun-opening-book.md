# Phase 6 — Step 4 (rerun): opening book after the fix to `az`'s `Score`, 2026-09-17

Windows 11, `--release`, **kazakh** ruleset, champion network
`experiments/nets/kazakh/az-gen7.onnx`, commit `25eb52b` (includes the
`092efa4` fix: the `Score` `az` reports now comes from the search's
`best_value`, not from the static value before searching). Repeats exactly
the measurement from the "Phase 6 — Step 4" section above, which with the
old binary had given **-272.4 Elo** for the book. Machine confirmed free
of `tk-*` processes before each launch; `--threads 4` in both SPRTs (few
threads, no external engines involved, same criterion as the rest of this
session).

### 1. Sanity check: do the weights change with the budget?

Tiny book, depth 1 (only the starting position's 9 moves),
`--moves-per-position 9` to see the full ranking, at two very different
budgets (30x):

```sh
./target/release/tk-tools book build --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --tc movetime=50 --depth 1 --moves-per-position 9 --seed 1 \
  --out data/books/sanity-fast.tkb
./target/release/tk-tools book build --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --tc movetime=1500 --depth 1 --moves-per-position 9 --seed 1 \
  --out data/books/sanity-slow.tkb
```

| `movetime=50` | `movetime=1500` |
| --- | --- |
| 43 weight 2390 | 21 weight 3341 |
| 21 weight 1601 | 43 weight 2082 |
| 54 weight 224 | 54 weight 495 |
| 98 weight 212 | 87 weight -624 |
| 76 weight 132 | 98 weight -1567 |
| 87 weight -964 | 65 weight -2097 |
| 65 weight -3565 | 32 weight -3370 |
| 19 weight -3853 | 76 weight -4107 |
| 32 weight -6840 | 19 weight -5067 |

**The weights are no longer identical between budgets** (before the fix,
two books with budgets orders of magnitude apart came out digit-for-digit
equal) — this check's stopping criterion wasn't triggered, so it went
ahead.

Contrast with the masters' knowledge from brief §5 Phase 2 (`76` the
best, also strong `43`/`87`/`21`, `19` loses almost immediately), using
the larger budget (`movetime=1500`, more reliable): `19` correctly ends
up **last** (most negative weight, -5067). `21` and `43` come 1st and
2nd, within the "also strong" group. But `87` (4th, already negative
weight) and above all `76` — the move the brief marks as the **best** —
ends up **8th of 9, with a very negative weight (-4107)**, almost as
poorly rated as `19`. The fix really does change the weights, but doesn't
fix `76`'s disagreement with the masters' knowledge; noted, nothing
touched to "fix" it.

### 2. The real book

Same recipe as last time (`--depth 6 --tc movetime=800`, same order of
magnitude, ~39 min):

```sh
./target/release/tk-tools book build \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" --ruleset kazakh \
  --tc movetime=800 --depth 6 --moves-per-position 3 --seed 1 \
  --out data/books/kazakh-az-gen7-book-fixed.tkb
```

364 positions, 1092 entries, maximum depth 5, **2365.6 s (39.4 min)**.

```
fichero: data/books/kazakh-az-gen7-book-fixed.tkb
reglamento: Kazakh
posiciones: 364
entradas: 1092
profundidad máxima: 5
posición inicial:
  43 peso 2082
  21 peso 1768
  54 peso 1113
```

For contrast, the old book (unfixed binary) had, for the starting
position, `21` (3719), `76` (1323), `87` (621) — a completely different
set and order from the new one (`43`, `21`, `54`). `76` and `87`, which
used to be in the top 3, no longer appear; `54` does. `76` (the brief's
best move) still doesn't appear in any top 3, neither before nor now.

### 3. SPRT (`elo0=0, elo1=5, α=β=0.05`, `--sprt-min-pairs 200`, `--opening-plies 0`, `movetime=100`)

| Question | Spec A vs B | Pairs | Record | Relative Elo (A) | 95% CI | LLR | Verdict | Faults | Time | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Does the (fixed) book improve >=5 Elo over no book? (A = with book) | `az:…,book=…/kazakh-az-gen7-book-fixed.tkb` vs `az:net=…/az-gen7.onnx` | 200 | +349 =18 -33 | **+372.2** | [+326.9, +429.4] | +14.68 | **H1** | 0/0/0 | 1400.2 s | `experiments/results/2026-09-17_fase6-paso1-med1-az-book-fixed-vs-az-nobook.json` |
| Does no book improve >=5 Elo over the book? (confirmation, order inverted, A = no book) | `az:net=…/az-gen7.onnx` vs `az:…,book=…/kazakh-az-gen7-book-fixed.tkb` | 200 | +29 =14 -357 | **-401.9** | [-463.1, -354.5] | -18.29 | **H0** (equivalent to H1 for "the book improves") | 0/0/0 | 1456.2 s | `experiments/results/2026-09-17_fase6-paso1-med1-az-nobook-vs-az-book-fixed-confirmacion.json` |

Zero `illegal-move`/`timeout`/`crash` in the 800 games across the two
runs. Total time for the measurement (sanity check + book + two SPRTs):
14.1 s + 2365.6 s + 1400.2 s + 1456.2 s ≈ **5236.1 s (~87.3 min)**.

**Complete reversal from the earlier measurement with the unfixed
binary**: where the book used to lose -272.4 Elo (direct H0, confirmation
+242.2 favoring playing without a book), now the book **wins with the
same force in the opposite direction**: +372.2 Elo in the main match
(direct H1) and -401.9 Elo for "no book improves" in the confirmation
(H0, equivalent to H1 for the book). Both matches decided at the 200-pair
minimum for the same reason as always: the real difference is large and
one-sided (pentanomial `[1, 0, 31, 18, 150]` in the main one, fully
skewed toward the book).

**Phase 6 Step 4's acceptance criterion MET** with the fixed binary: the
engine with a book clearly beats the engine without one by SPRT, in both
directions of the comparison. The root cause that invalidated the earlier
measurement (static `Score` instead of the search's `best_value`, commit
`092efa4`) is confirmed as the explanation: with the same kind of book,
built with the same procedure and budget, the only change is the binary,
and the result flips completely.

The specific disagreement with masters' knowledge about `76` (documented
in section 1 above) remains unresolved: the fixed book doesn't pick it
either, and yet it still clearly beats playing without a book — the
comparison that matters for the acceptance criterion (book vs. no book)
is independent of whether the book agrees with masters' theory on the
detail of exactly which move is best.

Reproduction commands:

```sh
cargo build --release -p tk-tools -p tk-arena-cli

./target/release/tk-tools book build \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" --ruleset kazakh \
  --tc movetime=800 --depth 6 --moves-per-position 3 --seed 1 \
  --out data/books/kazakh-az-gen7-book-fixed.tkb

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,book=data/books/kazakh-az-gen7-book-fixed.tkb" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 2000 --seed 9001 --tc movetime=100 --opening-plies 0 --threads 4 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso1-med1-az-book-fixed-vs-az-nobook

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,book=data/books/kazakh-az-gen7-book-fixed.tkb" \
  --ruleset kazakh --pairs 2000 --seed 9002 --tc movetime=100 --opening-plies 0 --threads 4 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso1-med1-az-nobook-vs-az-book-fixed-confirmacion
```

