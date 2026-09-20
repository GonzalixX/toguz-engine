# Phase 6 — Step 4: opening book (ADR 0018), 2026-09-17

Windows 11, 16 logical threads, `--release`, **kazakh** ruleset, champion
network `experiments/nets/kazakh/az-gen7.onnx` (Phase 5). Commit `28b0d80`
(the working tree also had uncommitted changes from an unrelated thread —
`tk-tablebase`/`tk-tbgen`, Phase 6 Step 3 — untouched by this experiment or
by the `az`/book agent binary).

### 1. Building the book

A smoke-test book already existed, `data/books/kazakh-az-gen7-smoke.tkb`
(`--tc nodes=128`, a deliberately minimal budget). Before building the real
book, how cost scales with `--depth` was measured (cheap, `nodes=128`, a
single thread, the `tk-tools book build` tool isn't parallelized) to pick
the depth/budget combination that would fit in ~45 min:

| `--depth` | Positions (`nodes=128`) | Time |
| --- | --- | --- |
| 4 | 40 | 0.7 s |
| 5 | 121 | 2.0 s |
| 6 | 364 | 9.3 s |
| 7 | 1093 | 31.8 s |
| 8 (≈ smoke-test book) | ≈3280 | — |

(Extrapolated "≈3280" matches the smoke-test book's actual 3280
positions, confirming it was built with `--depth 8`, undocumented until
now.) `--tc movetime=300` vs `movetime=800` (same agent, `--depth 6`):
2.48 s/position vs 6.62 s/position — ratio 6.62/2.48 = 2.67 matches the
budget ratio 800/300 = 2.67, so cost scales linearly with `movetime`,
barely with depth. Keeping `--depth 8` would leave only `movetime≈90 ms`
in 45 min; depth lowered to **6** to raise the budget to
**`movetime=800`** (8x the standard `movetime=100`), staying in ~45 min:

```sh
./target/release/tk-tools book build \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" --ruleset kazakh \
  --tc movetime=800 --depth 6 --moves-per-position 3 --seed 1 \
  --out data/books/kazakh-az-gen7-book.tkb
```

364 positions, 1092 entries, maximum depth 5, **2360 s (39.3 min)** —
within the requested time budget.

`tk-tools book stat` for the real book:

```
fichero: data/books/kazakh-az-gen7-book.tkb
reglamento: Kazakh
posiciones: 364
entradas: 1092
profundidad máxima: 5
posición inicial:
  21 peso 3719
  76 peso 1323
  87 peso 621
```

For contrast, the same `book stat` for the smoke-test book:

```
fichero: data/books/kazakh-az-gen7-smoke.tkb
reglamento: Kazakh
posiciones: 3280
entradas: 9840
profundidad máxima: 7
posición inicial:
  21 peso 3719
  76 peso 1323
  87 peso 621
```

**The starting position's order is NOT fixed — weights are literally
identical** between the smoke-test book and the real book despite the
much larger per-position budget: the premise "order fixes itself with
more budget" **isn't confirmed**. The engine still prefers `21` (weight
3719) over `76` (1323) over `87` (621), while brief §5 Phase 2 cites `76`
as the best known first move (`21` only "also strong"). Per ADR 0018 D5,
**documented, not fixed by hand**: the set `{21, 76, 87}` matches three of
the brief's four "also strong" moves (missing `43`) and correctly
excludes `19` ("loses almost immediately") — disagreement is only in
**order**, not in the set. Left for Gonza to decide.

### 2. Checking variability before measuring (ADR 0018 D4)

`--opening-plies 0` (mandatory for the book to take effect, ADR 0018 D4)
removes the usual source of variation between pairs. Before launching the
measurement, it was checked whether this leaves the games repeated:

- **Control without a book** (`az` vs itself, no book, 20 pairs, `--seed
  4242`, `movetime=100`, `--opening-plies 0`): White's first move was
  `87` in all 20 games, Black's reply `87` in 18/20 and `55` in 2/20 —
  **practically deterministic**, Gumbel noise doesn't change the opening
  at this control.
- **Side with a book** (smoke-test book, 20 pairs, `--seed 999`): White's
  first move `21` in 17/20, `76` in 3/20 — **it does vary** (ADR 0018 D3's
  weighted choice).

All the pairing's opening variation comes from the book (concentrated on
2 of 3 candidates), none from the no-book side — a limitation of this
measurement, not a failure; the measurement proceeded since real
variation exists.

### 3. SPRT (`elo0=0, elo1=5, α=β=0.05`, `--sprt-min-pairs 200`)

Control **movetime=100** (the one used across the whole project's ladder),
kazakh ruleset, **`--opening-plies 0`** (mandatory, ADR 0018 D4). Agents:
`az:net=experiments/nets/kazakh/az-gen7.onnx,book=data/books/kazakh-az-gen7-book.tkb`
(A = with book) against `az:net=experiments/nets/kazakh/az-gen7.onnx`
(B = without book).

| Question | Spec A vs B | Pairs played | Record | Relative Elo (A) | 95% CI | LLR | SPRT verdict | File |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Does the book improve ≥5 Elo over the engine without a book? (main match, A = with book) | `az:…,book=…/kazakh-az-gen7-book.tkb` vs `az:net=…/az-gen7.onnx` | 200 | +63 =12 -325 | **-272.4** | [-316.2, -234.8] | -8.34 | **H0** | `experiments/results/2026-09-17_fase6-paso4-az-book-vs-az-nobook.json` |
| Does the engine without a book improve ≥5 Elo over the book? (confirmation, order inverted, A = without book) | `az:net=…/az-gen7.onnx` vs `az:…,book=…/kazakh-az-gen7-book.tkb` | 200 | +315 =11 -74 | **+242.2** | [+206.5, +282.9] | +6.83 | **H1** | `experiments/results/2026-09-17_fase6-paso4-az-nobook-vs-az-book-confirmacion.json` |

Both matches decided at the 200-pair minimum (LLR already crossed the
bound well before, e.g. -2.94 at 90 pairs); consistent with each other
(-272.4 and +242.2, sign flips with labels).

**Phase 6 Step 4's acceptance criterion is NOT met. The book loses
clearly**, both in the main match (H0, strongly negative Elo, not just
"no evidence") and the confirmation (direct H1). Not undecided: the SPRT
decided clearly in both directions at the minimum pairs. The book chose
`21` for the starting position with a far larger construction budget
(`movetime=800` per position vs the game's `movetime=100`), yet the
engine playing without a book comfortably beats the one following it.

**Faults**: 1 `timeout` (side B) in 400 games of the main match, zero in
the other 399 and zero across the confirmation's 400; no
`illegal-move`/`crash`. Time: 481.6 s (main, 658.4 M nodes) + 495.6 s
(confirmation, 584.2 M nodes) ≈ 977.2 s (~16.3 min).

Reproduction commands:

```sh
cargo build --release -p tk-tools -p tk-arena-cli

./target/release/tk-tools book build \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" --ruleset kazakh \
  --tc movetime=800 --depth 6 --moves-per-position 3 --seed 1 \
  --out data/books/kazakh-az-gen7-book.tkb

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,book=data/books/kazakh-az-gen7-book.tkb" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --ruleset kazakh --pairs 2000 --seed 8001 --tc movetime=100 --opening-plies 0 --threads 12 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso4-az-book-vs-az-nobook

./target/release/tk-arena-cli match \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx" \
  --agent "az:net=experiments/nets/kazakh/az-gen7.onnx,book=data/books/kazakh-az-gen7-book.tkb" \
  --ruleset kazakh --pairs 2000 --seed 8002 --tc movetime=100 --opening-plies 0 --threads 12 \
  --sprt --elo0 0 --elo1 5 --alpha 0.05 --beta 0.05 \
  --out 2026-09-17_fase6-paso4-az-nobook-vs-az-book-confirmacion
```

