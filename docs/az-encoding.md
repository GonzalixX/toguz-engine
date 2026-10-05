# AlphaZero input encoding (roadmap 3.8)

Specifies the input vector produced by `tk_nnue::az_encoding::encode_az` from a `(Position, Ruleset)`: a self-contained, `AZ_INPUT_LEN = 407`-value input for the `az` network. It is **not** an extension of the NNUE encoding of `docs/nnue-encoding.md`: that one (`tk_nnue::encoding::encode`, 237 values) stays untouched, is the NNUE's input (`ab-nnue`) and is also what an `az` network whose first layer is 237 wide reads.

```
AZ_INPUT_LEN   = BASE_LEN + MOVE_BLOCK_LEN = 200 + 207 = 407
MOVE_BLOCK_LEN = PITS_PER_ROW * MOVE_FEATURES = 9 * 23 = 207
```

A network is told apart by the input width of its first layer (`trunk.0.weight`): `237` reads `encode`, `407` reads `encode_az`, anything else is a load error in `tk-net`.

## Canonicalisation

Everything is relative to the side to move ("us" = `pos.side()`, "rival" its opponent). Canonical pits `0..9` are our row, `9..18` the rival's, in the sowing order `tk-core` uses within a row (same mapping as `docs/nnue-encoding.md` §Fixed width). There is **no turn or colour input**: a position and its colour-swapped twin (rows, kazans and tuzdik slots swapped, side flipped) give the identical 407-value vector.

## Base block (200 values)

| Offset | Values | Meaning |
|---|---|---|
| `10 * c`, `c = 0..18` | 10 per pit | per canonical pit `c`, see below |
| `180..189` | 9 | one-hot of the local index `k` (`0..9`) of **our** tuzdik. It always sits in the rival's row. All zero if we have none |
| `189..198` | 9 | one-hot of the local index of the **rival's** tuzdik, in our row. All zero if none |
| `198` | 1 | our distance to victory `clamp((W - kazan_us) / W, 0, 1)` |
| `199` | 1 | the rival's, same formula |

`W = rs.total_stones() / 2 + 1` is the winning kazan (`rs.win_threshold()`: 82 in kazakh).

Per pit `c` (`n` = stones in it), offsets relative to `10 * c`:

| Offset | Meaning |
|---|---|
| `0` | `n / rs.initial_stones` |
| `1..9` | one-hot of `min(n, 7)`: counts `0..=6` exact, bucket `7` means "7 or more" |
| `9` | parity: `1.0` if `n` is odd |

A pit the rule set does not have (local index `>= pits_per_side`, Kozdatu and Bestemshi) is all ten values zero. A real empty pit has bucket `0` set, so absence stays distinguishable and no `in_row` plane is needed.

## Move block (207 values)

Block `i` (`i = 0..9`, our canonical pit `i`) starts at offset `200 + 23 * i` and describes the move that sows from that pit. The whole block is zero when that pit has no legal move: pits past `rs.pits_per_side`, empty pits and the rival's tuzdik. Hence a move is legal exactly when the block's landing one-hot sums to `1`; there is no separate `legal` value. When a rule set makes tuzdik creation optional (`tuzdik_mandatory = false`, ADR 0006) the block describes the non-declining move.

| Offset | Values | Meaning |
|---|---|---|
| `0..18` | 18 | landing pit, one-hot over the 18 canonical pits: where the last stone falls (`Position::sow_preview`). Our own row or the rival's, possibly a tuzdik |
| `18` | 1 | `captures`, see below |
| `19` | 1 | our kazan after the move minus before, divided by `rs.initial_stones` |
| `20` | 1 | the rival's kazan after minus before, divided by `rs.initial_stones` |
| `21` | 1 | `creates_tuzdik`: `1.0` if we have a tuzdik after the move and did not before |
| `22` | 1 | `ends_game`: `1.0` if `Position::is_terminal` reports the position after the move as over (win threshold, atsyrau, empty board, `max_plies`). No game history is consulted, so a threefold repetition is never flagged |

The kazan deltas are read from the position after `make_move`, so they include a capture, the stones taken when a tuzdik is created, stones sown into a tuzdik (ours raises our delta, the rival's raises theirs) and, when the move leaves the rival with nothing to play, the atsyrau sweep. They are non-negative; dividing by `initial_stones` (9 in kazakh) rather than by the total keeps a typical value near `1`.

### Captures

The `captures` flag **restates the even-count rule; it is not read back from `make_move`**. It is `1.0` when all of these hold: the landing pit is on the rival's row, was not a tuzdik, the move does not create a tuzdik (creation takes precedence over capture), and `sow_preview` says the landing pit would then hold an even number of stones, at least 2. Everything else in the move block comes from the rules themselves (`sow_preview`, then `make_move` on a local copy of the `Copy` position).

Under `capture_leaves_one` the flag is still `1.0`, but the kazan delta is the count minus one and the captured pit keeps one stone. The flag also stays `1.0` when the capture is followed by an atsyrau sweep, in which case the delta includes the swept stones.

## Where it is used

- `tk-net`: a 407-wide network is evaluated on `encode_az`, a 237-wide one on `encode`; `PolicyValueNet::input_len` reports which.
- `tk-selfplay`: every `.tksp` record stores `encode_az`'s 407 values whichever network plays: a model trained on these files is 407 wide, and 237-wide training only uses the pre-3.8 files already on disk. The header's `input_len` is 237 (older files) or 407; version 2 is unchanged and older 237-wide files stay readable.

## Verification

`crates/tk-nnue/src/az_encoding.rs` tests compare every block against a stone-by-stone oracle written in the test module (its own sowing, capture, tuzdik and atsyrau logic, calling neither `make_move` nor `sow_preview`) over seeded playouts and random `Position::from_parts` positions (tuzdiks, pits of 18 stones or more) on kazakh, kozdatu, bestemshi and the variants `capture_leaves_one`, `tuzdik_captures_on_creation = false` and `tuzdik_mandatory = false`; hand-built positions with literal expected values (tuzdik creation, last pit, landing in our own tuzdik, atsyrau sweep, `capture_leaves_one`); the hand-computed base block of the initial and a two-tuzdik position; and the colour-swapped twin.
