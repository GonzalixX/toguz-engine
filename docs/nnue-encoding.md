# NNUE input encoding (Phase 4, Step 2)

Specifies the input vector produced by `tk_nnue::encoding` from a `(Position, Ruleset)`. Single implementation (ADR 0015 D1): used both by the dataset generator (`bins/tk-tools nnue-dataset`, Step 1) and by inference (`tk_nnue::quant::QuantizedNetwork`, Step 4). Python never reimplements it — the dataset already carries these precomputed vectors.

## Canonicalization: relative to the side to move, not absolute white/black

All rows, kazans, and tuzdiks are ordered **"us" (`pos.side()`) first, "rival" second**, just as `tk_eval::evaluate` computes each feature as `f(us) − f(rival)` (antisymmetric, `docs/architecture.md` §`tk-eval`). This avoids duplicating the input space per color (a position and its reflection with the turn swapped produce the vector with the two halves crossed, not two distinct vectors the network would have to learn separately) and makes the network's output match directly the `Score` that `tk-search::negamax` expects (margin from the point of view of the side to move, with no sign conversion at the boundary).

## Fixed width, independent of the ruleset

The vector always uses `P = tk_core::MAX_PITS_PER_SIDE = 9` pits per row (18 total), just as `tk-core` reserves `MAX_PITS` in `Position` and leaves at zero the pits a reduced ruleset doesn't use. Bestemshi (`P_real = 5`) and Kozdatu (`P_real = 7`) leave their `P_real..9` pits at zero **and marked as non-existent** (`in_row` plane, below) — so a single network architecture serves all four rulesets with no ambiguity between "genuinely empty pit" and "pit that doesn't exist in this ruleset".

Order of the 18 canonical pits: indices `0..9` = our own row (`row_base(rs, us) + 0..P_real`, rest at zero), indices `9..18` = the rival row, in the same sowing direction `tk-core` uses (nothing is reversed within a row — there is no valid mirror symmetry, see ADR 0014 addendum "turn symmetry not exploited").

## Per-pit features (11 per canonical pit, 18 pits → 198 values)

For each canonical pit `i` (with `n = pits(i)` stones, `0` if `i` is outside `0..P_real` of its row):

1. **Normalized count** (1 value): `n as f32 / rs.total_stones() as f32`.
2. **One-hot by bucket** (8 values): index `bin(n) = min(n, 7)` set to `1.0`, rest to `0.0`. `bin = 7` means "7 stones or more". The low buckets are exact (not grouped) because that's where parity decides captures.
3. **Explicit parity** (1 value): `1.0` if `n` is odd, `0.0` if even (includes `n = 0`, even). Deliberately redundant with the one-hot — the brief asks to hand it over "pre-chewed", not to trust the network to infer it from the buckets.
4. **`in_row`** (1 value): `1.0` if the pit exists in this ruleset (`i mod 9 < rs.pits_per_side`), `0.0` if it is padding from a reduced ruleset.

## Tuzdiks (2 × 18 = 36 values)

Two masks over the same 18 canonical pits: `us_tuzdik_mask[i] = 1.0` if pit `i` is "our" tuzdik (always falls in the `9..18` half, the rival row); `rival_tuzdik_mask[i] = 1.0` if it is the rival's tuzdik (always in `0..9`). At most one `1.0` per mask (a player creates at most one tuzdik in an entire game). Both masks are all zeros in Bestemshi (`tuzdik_enabled = false`).

## Kazans (2 values)

`us_kazan = pos.kazan(us) as f32 / rs.total_stones() as f32`, `rival_kazan` analogous.

## Turn (1 value)

`is_white_to_move = 1.0` if `pos.side() == Color::White`, `0.0` otherwise. The brief explicitly asks for a turn plane; with the canonicalization above the network doesn't need it to know whose advantage it is (that's already encoded in which row is "us"), but it is included anyway in case there is some tempo asymmetry tied to absolute color worth leaving available.

## Total

`198 (pits) + 36 (tuzdiks) + 2 (kazans) + 1 (turn) = 237` `f32` values, fixed order: pits (pit 0 → its 11 features, pit 1 → its 11 features, ..., pit 17), then `us_tuzdik_mask` (18), then `rival_tuzdik_mask` (18), then `us_kazan`, `rival_kazan`, `is_white_to_move`.

## Required verification (Step 2)

- Round-trip test: for a set of hand-picked positions (initial position of each ruleset, positions with a tuzdik, positions near the atsyrau), the vector must reproduce by hand the expected values component by component — not just "doesn't crash".
- Invariant: the sum of normalized counts of a row plus the normalized kazan of that side is consistent with `Position::conserves_stones`.
- Bestemshi: the 36 tuzdik positions and the `in_row` of pits `5..9`/`14..18` must always come out at zero.
- Turn reflection: encoding the same physical position once with white to move and once with black to move (two distinct `Position`s, not a mutation) must give the vector with the two halves of pits, tuzdiks, and kazans exactly swapped, and only the `is_white_to_move` value different.
