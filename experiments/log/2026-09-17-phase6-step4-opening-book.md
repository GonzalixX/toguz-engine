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

(The match between the extrapolated "≈3280" and the smoke-test book's
actual 3280 positions confirms it was built with `--depth 8`, even though
that had gone undocumented.) With `--tc movetime=300` measured separately
(same agent, `--depth 6`): 2.48 s/position; with `movetime=800`:
6.62 s/position — the ratio 6.62/2.48 = 2.67 matches the budget ratio
800/300 = 2.67, so the cost scales linearly with `movetime` and barely
depends on the depth already reached. Keeping `--depth 8` (like the
smoke-test book) would have only left budget for `movetime≈90 ms` in
45 min — barely more than the smoke-test book's `nodes=128`. Following the
requested criterion (budget per position before depth), the depth was
lowered to **6** to raise the budget to **`movetime=800`** (8x the
project's standard clock control, `movetime=100`), staying within the
~45 min:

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

**The starting position's order was NOT fixed — the weights are literally
identical** between the smoke-test book (`nodes=128`, `--depth 8`) and the
real book (`movetime=800`, `--depth 6`, a much larger per-position budget,
8x the project's standard clock control). The premise's hypothesis ("the
order fixes itself with more budget") **isn't confirmed**: with far more
budget, the engine still prefers `21` (weight 3719) over `76` (weight
1323) over `87` (weight 621), while brief §5 Phase 2 cites `76` as the
best known first move, with `21` only among the "also strong" ones. Per
ADR 0018 D5, this discrepancy **is documented and not fixed by hand**: the
set of moves the book considers strong for the starting position
({`21`, `76`, `87`}) does match three of the brief's four "also strong"
moves (missing `43`, which doesn't make the saved
`moves-per-position=3`) and correctly excludes `19` (the one the brief
says "loses almost immediately") — the disagreement with masters'
knowledge is only in the **internal order**, not in the set. Left noted
for Gonza to decide what to do with it; nothing in the book or the agent
has been touched to "fix" it.

### 2. Checking variability before measuring (ADR 0018 D4)

`--opening-plies 0` (mandatory for the book to take effect, ADR 0018 D4)
removes the usual source of variation between pairs. Before launching the
measurement, it was checked whether this leaves the games repeated:

- **Control without a book, `az` against itself** (same network on both
  sides, no book, 20 pairs, `--seed 4242`, `movetime=100`,
  `--opening-plies 0`): White's first move was **`87` in all 20 games**
  (20/20, no other move), and Black's reply was `87` in 18/20 and `55` in
  2/20. In other words, **without a book the agent is practically
  deterministic in the starting position**, with different seeds per
  game: Gumbel noise isn't enough to change the opening move at this
  clock control.
- **Side with a book (smoke-test book, 20 pairs, `--seed 999`)**: White's
  first move when it's the book side's turn was `21` in 17/20 and `76` in
  3/20 — **it does vary**, from the book's randomly weighted choice (ADR
  0018 D3).

**Reading**: the measurement isn't "empty" — the book side does generate
different openings between pairs (concentrated on 2 of the starting
position's 3 candidates, in the proportion the weights set) — but **all of
the pairing's opening variation comes from the book, not from the
control**: the no-book side repeats the same first move in practically
every game. This is noted as a limitation of this particular measurement,
not as a failure: since there is real (if concentrated) variation, the
measurement proceeded.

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

Both matches decided at the 200-pair minimum because the real difference
is large: the LLR had already crossed the decision bound well before 200
pairs (for example, -2.94 at 90 pairs in the main match) and was only
waiting for the `--sprt-min-pairs` floor. The two measurements are
consistent with each other (with the labels inverted, the relative Elo
flips sign and is of the same order of magnitude: -272.4 and +242.2).

**Phase 6 Step 4's acceptance criterion ("the engine with a book has to
beat the engine without a book by SPRT") is NOT met. On the contrary, the
book loses clearly**, both in the main match (H0 for "the book improves" —
and with a strongly negative relative Elo, not just "no evidence") and in
the confirmation (direct H1 for "the engine without a book improves
≥5 Elo over the book"). It isn't an undecided result: the SPRT decided
clearly in both directions, at the minimum allowed number of pairs.

Without interpreting beyond the numbers (outside this report's scope):
the book chose `21` as the dominant move for the starting position with a
construction budget substantially larger than the game's
(`movetime=800` per evaluated position versus the measurement's
`movetime=100`), and yet the engine that plays without a book — picking
its own move with the same budget as the real game — comfortably beats
the one that follows the book.

**Faults**: a single `timeout` (side B, without book) in 400 games of the
main match; zero in the other 399 and zero across the 400 of the
confirmation. No `illegal-move` or `crash` in either match — the
experiment isn't invalidated on that criterion. Time: 481.6 s (main match,
658.4 M nodes) + 495.6 s (confirmation, 584.2 M nodes) ≈ 977.2 s
(~16.3 min).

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

