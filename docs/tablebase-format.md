# Tablebase format (`tk-tablebase`, ADR 0014)

This document describes what `crates/tk-tablebase` implements: the
canonical index over stone compositions in pits (`crate::index` /
`crate::decode`, and their tuzdik-aware variants), and the binary format
of a layer file (`crate::format`). It also covers the fixed-point
generator (ADR 0014 D4, `solve_layer`) and the `tk-search` probe
(`crate::probe`).

**There are three formats coexisting, not one**, distinguished solely by
the `version` field of the header when reading:

1. **Plain, no tuzdik** (`FORMAT_VERSION = 1`, struct `Header`,
   `write_layer`/`read_layer`): the original Bestemshi format (Phase 3),
   one file per `(s, kazan_blanco)`. Not a single byte has changed since
   Phase 3.
2. **With tuzdik, both turns** (`TUZDIK_FORMAT_VERSION = 1`, struct
   `TuzdikHeader`, `write_tuzdik_layer`/`read_tuzdik_layer`): one file per
   `(s, kazan_blanco, TuzdikKey)`, body with the entries for both turns
   (Phase 6 Step 3).
3. **With tuzdik, turn symmetry** (`TUZDIK_FORMAT_VERSION_SYMMETRIC = 2`,
   same `TuzdikHeader`, same read/write functions): like (2) but the body
   only stores the "white to move" half (Phase 6 Step 3b). This is the
   format `bins/tk-tbgen` writes today for every ruleset with tuzdik.

`TUZDIK_FORMAT_VERSION` and `TUZDIK_FORMAT_VERSION_SYMMETRIC` live in a
version numbering space **independent** of the plain `FORMAT_VERSION` —
the two tuzdik-aware formats use `TuzdikHeader`, different in size and
`Header` fields, so a `1` from one space is never confused with a `1`
from the other: `read_layer` and `read_tuzdik_layer` are distinct
functions, each with its own `version` field and its own set of accepted
values. `read_tuzdik_layer` accepts either version 1 (both turns) or 2
(symmetric) of the tuzdik space indistinctly; the `TuzdikHeader::version`
value it returns is how `crate::probe::Probe` knows which of the two it
just read.

**Why the three coexist instead of being unified into one.** The 21
layers of Bestemshi generated and verified in Phase 3 (`s = 0..20`, plain
format 1) are not invalidated: changing their format to take advantage of
turn symmetry would require regenerating all of them, and Phase 3
explicitly decided not to do so (ADR 0014, 2026-09-15 addendum "turn
symmetry not exploited"). Rulesets with tuzdik are a different problem
(Phase 6): there, generation started from scratch with symmetry already
built in, so there is nothing to invalidate. Format 2 (tuzdik, both
turns) was an intermediate step of Phase 6 Step 3 before symmetry was
added; `read_tuzdik_layer` still accepts it in case any such file
remains on disk, but `tk-tbgen` no longer writes it.

## The canonical index

A tablebase layer groups every position with exactly `s` stones in play
(ADR 0014 D3). Discarding the kazans (ADR 0014 D2: the score is stored
separately from the index), a position within a layer is a
**composition** of `s` indistinguishable stones into `N = 2 ·
pits_per_side` distinguishable pits — each pit holding `0..=s` stones —
crossed with the turn (2 values). `index`/`decode` are a bijection
between those compositions and `0 .. layer_len(pits_per_side, s)`,
computed in `O(N)` with a table of binomial coefficients, without
enumerating the layer.

### The formula

Fixing `s` stones and `k` pits still to fill, let `x` be the value chosen
for the next pit. The number of compositions of the remaining `s − v`
stones (for a fixed `v`) into the other `k − 1` pits is the "stars and
bars" count `C((s − v) + (k − 2), k − 2)`. Summing that count over every
`v` strictly less than `x` gives how many compositions precede those
starting with `x` (the first pit is the most significant digit). Naively
that sum has `x` terms; the "hockey-stick" identity `Σ_{i=m}^{n} C(i, m)
= C(n + 1, m + 1)` turns it into the difference of two binomials:

```
Σ_{v=0}^{x−1} C((s − v) + m, m) = C(s + m + 1, m + 1) − C(s − x + m + 1, m + 1),   m = k − 2
```

`index` accumulates this term pit by pit (the last pit contributes
nothing: it absorbs whatever stones remain, `x = s` remaining). `decode`
inverts the same closed-form formula pit by pit with a binary search over
`x` (the accumulated count is monotonic in `x`), instead of trying each
value one by one.

The turn is crossed by multiplication: `index = composition_index · 2 +
turno.index()` (white = 0, black = 1); `layer_len(pits_per_side, s) = 2 ·
C(s + N − 1, N − 1)`.

Binomial table: precomputed once (Pascal) up to `MAX_N = 64` rows and
`MAX_K = 17` columns (raised from `15` in Phase 6 Step 3a, see below) —
it covers Bestemshi (`s` up to 50, `N = 10`, so the largest binomial that
appears is `C(59, 9)`), Kozdatu, whose "no tuzdik yet" key needs up to
`14` free pits (`m + 1 <= 13`), and the real-world 9x9-per-side game
(kazakh/kyrgyz), whose "no tuzdik yet" key needs `2 · 9 = 18` free pits
(`m + 1 <= 17`) — the largest coefficient the table ever stores in that
column, with `MAX_N` at `64`, is `C(64, 17) = 1,379,370,175,283,520 ≈
1.379×10¹⁵`, still four orders of magnitude below `u64::MAX`
(`≈1.845×10¹⁹`).

With `MAX_K = 15` (the original Phase 3 value), **every** kazakh/kyrgyz
layer, including `s = 0` (a single position), reported "not
representable": the widest key of those layers always overflowed the
column, regardless of `s`. The bug was found while measuring `kazakh`
with `tablebase-stats` for the first time (Phase 6 Step 3a) and fixed by
raising `MAX_K` to `17`. `kazakh` `s = 0..7` is generated and verified
with this fix (below, §What is actually generated today). `MAX_N = 64`
has not been touched: it covers with margin the range of `s` a real
generator ever reaches today (`bins/tk-tools tablebase-stats` cuts off
earlier due to RAM/disk budget, not this limit); raising it further would
require its own overflow check, just as was done here for `MAX_K`.

### Worked example: `s = 2`, `pits_per_side = 1` (`N = 2` pits)

The compositions of 2 stones into 2 pits are `(0,2)`, `(1,1)`, `(2,0)`
(`C(3,1) = 3`). Applying the formula (`m = 0` at the first pit):

| Composition | First-pit calculation (`x`, `m=0`) | Composition index |
| --- | --- | --- |
| `(0,2)` | `C(3,1) − C(3,1) = 3 − 3 = 0` | 0 |
| `(1,1)` | `C(3,1) − C(2,1) = 3 − 2 = 1` | 1 |
| `(2,0)` | `C(3,1) − C(1,1) = 3 − 1 = 2` | 2 |

Crossing with the turn (`index = composition · 2 + turn`, white=0,
black=1):

| Pits | Turn | Final index |
| --- | --- | --- |
| `(0,2)` | white | 0 |
| `(0,2)` | black | 1 |
| `(1,1)` | white | 2 |
| `(1,1)` | black | 3 |
| `(2,0)` | white | 4 |
| `(2,0)` | black | 5 |

`layer_len(1, 2) = 2 · 3 = 6`, with no gaps or repeats — checked by the
test `layer_len_matches_the_worked_example` and, exhaustively for small
Bestemshi layers (`s` from 0 to 6), by
`exhaustive_bijection_on_small_layers` in
`crates/tk-tablebase/src/canonical_index.rs`.
`random_bijection_on_large_layers` covers large layers (`s` up to 50) by
random sampling with a fixed seed, since enumerating them in full is not
feasible (layer `s = 50` has `C(59, 9) = 12,565,671,261 ≈ 1.26 · 10¹⁰`
compositions, ADR 0014 §Context).

## The layer file

A move without a capture never touches the kazans, so within a layer
`s`, the sub-graphs with different `kazan_blanco` (`kazan_negro` is
determined as `total_stones(rs) - s - kazan_blanco`) are completely
independent of each other — no edge connects them (ADR 0014, 2026-09-15
addendum, "the real solution is simpler"). That's why the file is keyed
by `(ruleset, s, kazan_blanco)`, not just `(ruleset, s)`: path
`experiments/tablebases/<ruleset>/<s>/<kazan_blanco>.tbz` (not versioned,
like `experiments/corpus/`; regenerated with `bins/tk-tbgen`).
`kazan_blanco` ranges over `0..=total_stones(rs) - s`, i.e.
`total_stones(rs) - s + 1` files per layer (most of them trivial: see
"Trivial sub-graphs by threshold" below).

Fixed-length header followed by the body: a flat vector of little-endian
`i16`, indexed by `index`/`decode` (the index does **not** encode
`kazan_blanco` — each file is already a single sub-graph, so pits + turn
is enough, same as before this addendum). `canonical_index.rs` also
exposes `index_with_kazan_blanco`/`decode_with_kazan_blanco`, which
prepend `kazan_blanco` as one more factor (`final_index = kazan_blanco ·
layer_len(pits_per_side, s) + current_index`) to give a single dense
address for a whole layer `s` at once (useful for tools and cross-
checking), but no file on disk uses that extended indexing — each
sub-graph is stored with the usual indexing. The stored value is the
relative stone margin from ADR 0014 D2 (not a `Score`: the conversion to
`Score` lives at the boundary with `tk-search`, adding the real kazans).

### Trivial sub-graphs by threshold

When `kazan_blanco >= rs.win_threshold()` or `kazan_negro >=
rs.win_threshold()`, the whole sub-graph is terminal by threshold for
**any** board composition and turn (ADR 0005: the threshold is checked
before looking at the board) — the table value (stones still to be won
from here) is `0` at every position, without building any graph.
`bins/tk-tbgen` still writes the file for these trivial sub-graphs (all
zeros) so that resolution stays uniform and summarizable, but it does not
run the fixed-point engine to generate them.

**Historical note.** Before this fix, `experiments/tablebases/` could
contain `.tbz` files (`s = 0..20` of Bestemshi, gitignored, not
committed) generated with a synthetic single kazan split per layer that
did not match the real game from `s = 3` onward (ADR 0014, 2026-09-14/15
addenda). Those files used the old naming scheme (`<s>.tbz`, without
`kazan_blanco`) and are no longer compatible or valid: everything must be
regenerated with the current `tk-tbgen`.

### Plain format header, byte by byte (21 bytes, all integers little-endian)

| Offset | Size | Field | Description |
| --- | --- | --- | --- |
| 0 | 4 | `version` (`u32`) | Format version. `FORMAT_VERSION = 1`. `read_layer` rejects any other value. |
| 4 | 1 | `ruleset` (`u8`) | Ruleset of the layer. `0` = Bestemshi, `1` = kazakh, `2` = kyrgyz, `3` = Kozdatu (`RulesetTag`; any other byte is an `UnknownRuleset` error). No file for a tuzdik-aware ruleset uses this format (see below), but the byte recognizes all four tags alike. |
| 5 | 4 | `s` (`u32`) | Stones in play in this layer (ADR 0014 D3). |
| 9 | 8 | `entries` (`u64`) | Number of `i16` entries in the body (must match `layer_len(pits_per_side, s)` for a complete layer; the format itself does not enforce that equality, only that the body has exactly `entries · 2` bytes). |
| 17 | 4 | `checksum` (`u32`) | CRC-32 (IEEE 802.3, the same as `zip`/`gzip`) of the body as written. |
| 21 | — | (body) | `entries` `i16` values, little-endian, 2 bytes each, in the same order `index` produces. |

`write_layer` always recomputes `checksum` from `values`; the `checksum`
field passed in the input `Header` is ignored. `read_layer` recomputes
the CRC-32 of the body read and compares it against the header's: if
they don't match, it returns `TablebaseError::ChecksumMismatch` instead
of silently handing back corrupted data (checked by the test
`a_flipped_byte_in_the_body_is_detected`, which flips a bit in an
already-written file).

## The tuzdik-aware file (Phase 6 Step 3)

With tuzdik enabled (kazakh, kyrgyz, Kozdatu) splitting by `kazan_blanco`
is no longer enough to isolate independent sub-graphs: a move can sow
through the opponent's tuzdik pit and credit stones to a kazan without
being a classic capture move (`crates/tk-tablebase/src/lib.rs`, ADR 0014
2026-09-15 addendum "`TuzdikKey` not trivial"). That's why the
independent sub-graph is `(s, kazan_blanco, TuzdikKey)`, one more
dimension than the plain format, and it needs its own header
(`TuzdikHeader`) because the file must be self-describing: if it only
carried the plain `Header`'s five fields, a reader would have to trust
that the path where it found the file
(`<s>/<kazan_blanco>/<tuzdik_key_ordinal>.tbz`) matches what it actually
contains — and the order in which `valid_tuzdik_keys` enumerates a
ruleset's keys is an implementation detail of `tk-tablebase`, not
something an on-disk file should take for granted will never change. By
carrying `kazan_blanco`/`tuzdik_white`/`tuzdik_black` explicitly in the
header, a reader (`Probe`, `tk-tbgen` when resuming) can validate what it
reads against what it asked for, not against the path
(`crates/tk-tablebase/src/probe.rs`, `Probe::tuzdik_layer`; and the tests
in `format.rs` and `tk-tbgen` that detect a mismatched
`kazan_blanco`/`TuzdikKey` without touching the path).

### Tuzdik-aware header, byte by byte (25 bytes, all integers little-endian)

| Offset | Size | Field | Description |
| --- | --- | --- | --- |
| 0 | 4 | `version` (`u32`) | `TUZDIK_FORMAT_VERSION = 1` (both turns stored) or `TUZDIK_FORMAT_VERSION_SYMMETRIC = 2` (only the "white to move" half, see below). `read_tuzdik_layer` accepts both; any other value is an error. |
| 4 | 1 | `ruleset` (`u8`) | Same as the plain header (`RulesetTag`): `0` Bestemshi, `1` kazakh, `2` kyrgyz, `3` Kozdatu. |
| 5 | 4 | `s` (`u32`) | Stones in play in this layer. |
| 9 | 8 | `entries` (`u64`) | Number of `i16` entries in the body: the total for both turns if `version = 1`, half (white only) if `version = 2`. |
| 17 | 4 | `checksum` (`u32`) | CRC-32 of the body, same as the plain header. |
| 21 | 2 | `kazan_blanco` (`u16`) | White's kazan for this whole sub-graph. |
| 23 | 1 | `tuzdik_white` (`u8`) | White's tuzdik pit in the black row (`1..=pits_per_side`), or `0` if white has not created it yet — same convention as `tk_core::Position::tuzdik`. |
| 24 | 1 | `tuzdik_black` (`u8`) | Analogous for black's tuzdik in the white row. |
| 25 | — | (body) | `entries` `i16` values, little-endian. |

`kazan_blanco`/`tuzdik_white`/`tuzdik_black` are the same triple that
makes up the sub-graph key (`(s, kazan_blanco, TuzdikKey(tuzdik_white,
tuzdik_black))`, with `0` mapped to `None`); carrying them in the header,
instead of deriving them only from the path ordinal, is what lets a
reader detect a moved or badly generated file without having to trust
the order in which `tk-tablebase` enumerates tuzdik keys.

### CRC-32

A ~30-line homegrown implementation (`crates/tk-tablebase/src/format.rs`,
function `crc32`): a precomputed 256-entry table, reflected polynomial
`0xEDB88320`, standard initialization and final complement (the same
algorithm used by `zip`/`gzip`/Ethernet). No new dependency was added:
`Cargo.lock` was checked first and no crate in the workspace's dependency
tree already exposes a CRC-32 (CLAUDE.md). Standard test vectors:
`crc32(b"") == 0`, `crc32(b"123456789") == 0xCBF43926` (test
`crc32_matches_known_vectors`).

## The directory layout

Two levels for a ruleset without tuzdik (Bestemshi, plain format):

```
experiments/tablebases/<ruleset>/<s>/<kazan_blanco>.tbz
```

Three levels for a ruleset with tuzdik (kazakh, kyrgyz, Kozdatu): one
more directory, indexed by the `TuzdikKey`'s ordinal within
`valid_tuzdik_keys(rs)`:

```
experiments/tablebases/<ruleset>/<s>/<kazan_blanco>/<tuzdik_key_ordinal>.tbz
```

`crate::layer_file_path` builds the first path, `crate::
layer_file_path_with_tuzdik_key` the second; they are the sole source of
truth for the layout, shared between `tk-tbgen` (which writes) and
`Probe` (which reads). Neither directory is versioned (`.gitignore`,
like `experiments/corpus/`); they are regenerated with `bins/tk-tbgen`.

## Turn symmetry (Phase 6 Step 3b)

The value stored in any format is "net stones the side **to move**
gains" (ADR 0014 D2), not "net stones for white". That's why a position
with black to move is worth exactly the same as its mirror with white to
move — pit rows swapped (`crate::mirror_hoyos`), tuzdik keys swapped
(`TuzdikKey(tw, tb) → TuzdikKey(tb, tw)`, `crate::mirror_tuzdik_key`) and
white's kazan complemented (`kazan_blanco' = total_stones - s -
kazan_blanco`, which is exactly the original `kazan_negro` — the side
that becomes white in the mirror) — **the same value, with no sign
change**. The `TUZDIK_FORMAT_VERSION_SYMMETRIC` format exploits this by
storing on disk only the "white to move" half of each sub-graph
(`layer_len_for_tuzdik_key_symmetric`, exactly half of
`layer_len_for_tuzdik_key`): a query with black to move is never served
from its own file, it is translated into the equivalent query with white
to move in the **mirror** sub-graph's file
(`crate::probe::Probe::margin_with_tuzdik`) — which can be a different
file on disk (if `kazan_blanco ≠ kazan_negro` or the `TuzdikKey` is not
symmetric) or the same file (if the sub-graph is its own mirror).

**The point that took a round to clarify** (ADR 0014, 2026-09-17
addendum): there is no "fixed point" case to handle separately, unlike
what this symmetry's original design (2026-09-15 addendum) anticipated
as a Burnside-style risk. The full involution is `(pits, turn,
tuzdik_key, kazan_blanco) → (mirror_pits, turn.opponent(),
mirror_tuzdik_key, total_stones - s - kazan_blanco)`, and `turn.
opponent()` is never equal to `turn` — so no entry can be its own mirror,
not even when the board is palindromic under row swapping or the
`TuzdikKey` is symmetric (`tw == tb`): the turn always changes, and that
alone is enough for the involution to pair up two disjoint sets ("white
to move" and "black to move") with no element left unpaired. This is
what
`crates/tk-tablebase/src/canonical_index.rs::tests::a_self_mirroring_board_is_still_not_a_fixed_point_because_turn_always_flips`
verifies. Practical consequence: `layer_len_for_tuzdik_key_symmetric` is
exactly half of `layer_len_for_tuzdik_key`, with no correction term or
extra entry for any edge case.

A query whose mirror file is missing, has a version other than the one
expected, or fails its own header validation, is answered as "not
covered" — never guessed or panicked (`Probe::margin_with_tuzdik` and
its tests in `probe.rs`).

## What is actually generated today

- **Bestemshi**: `s = 0..20`, plain format (`FORMAT_VERSION = 1`), no
  changes since Phase 3 closed.
- **kazakh** (real-world game, 9 pits per side): `s = 0..7`, tuzdik-aware
  format with turn symmetry (`TUZDIK_FORMAT_VERSION_SYMMETRIC = 2`).
  Measured, not estimated: **5.75 GiB on disk**, **7.65 GiB peak RAM**
  (layer 7), **~10 minutes of compute** to generate the full `0..=7`
  range.
- kyrgyz and Kozdatu: not generated yet (same generator, same format,
  different ruleset — a matter of running `tk-tbgen`, not pending code).

## Two real limitations

- **Resuming across invocations (`--from-layer`) does not work with data
  already on disk in symmetric format.** `tk-tbgen` always compares a
  candidate file's entry count against the count for **both turns**
  (`layer_len_for_tuzdik_key`), because that's what `solve_layer` needs
  in memory as a dependency for higher layers. A file already written in
  symmetric format only has half those entries, so that check always
  fails and the layer is regenerated from scratch instead of resumed —
  explicitly and loudly (`tk-tbgen` stops with an error message), never
  silently or with corrupted data. The way out today is a single
  invocation covering the whole range from `s = 0` (the ~10 minutes
  measured above for `kazakh 0..=7`), not chaining `--from-layer` on top
  of a directory already generated in this format.
- **`tk-tools tablebase-stats` underestimates peak RAM for symmetric
  formats.** Its cost model does not account for turn symmetry: for
  `kazakh`'s layer 7 it predicted ~5.8 GiB, and the real measurement was
  7.65 GiB. The cause is that the generator caches every lower layer
  already solved, cumulatively (`bins/tk-tbgen`, "Peak memory is *not*
  bounded to one sub-graph" in its module doc), and that accumulation
  weighs more than `tablebase-stats`'s model accounts for. Its figures
  for tuzdik-aware rulesets are approximations pending an improved model,
  not measurements — unlike this section's figures, which are.

## The probe in `tk-search` (Phase 3 Step 4; tuzdik added in Phase 6 Step 3e)

`tk_tablebase::Probe` (`crates/tk-tablebase/src/probe.rs`) is the
mechanism: lazy loading from a ruleset directory (the same path
`tk-tbgen` writes — the sole source of truth for the layout), with an
in-memory cache per format (a `HashMap` for the plain one keyed by `(s,
kazan_blanco)`, another independent `HashMap` for the tuzdik-aware one
keyed by `(s, kazan_blanco, TuzdikKey)`) that never evicts anything.
`Probe::probe` branches on `rs.tuzdik_enabled`: Bestemshi uses the usual
plain path; kazakh/kyrgyz/Kozdatu derive the `TuzdikKey` from
`pos.tuzdik(..)` and follow the tuzdik-aware path, which in turn branches
on the `version` of the file read (both turns, or only the symmetric
half, see above). In every case the margin read is converted into a full
`Score` with the same formula: `Score::from_stones(own_kazan -
opponent_kazan + table_value)` (ADR 0014 D2).

The probe is protected against a file loaded for a `Ruleset` with a
different `pits_per_side` than the one that generated the data (e.g.
`TbPath` pointing at Bestemshi while playing Kozdatu): it checks the
expected length against the file's actual length before indexing, and in
the tuzdik-aware case it also cross-checks `kazan_blanco`/
`tuzdik_white`/`tuzdik_black` from the header against what the query
expects. If anything doesn't match, or if `pits_per_side` doesn't even
fit the crate's precomputed binomial table, the probe answers "not
covered" instead of panicking or reading with the wrong index.

Entry points, same pattern as `EvalFile`/`Weights::load`:

- `tb=<path>` on the `ab`/`ab-classic` **and** `az`/`gumbel-az` agents
  (`crates/tk-agents/src/spec.rs`, the latter since Phase 6 Step 3e):
  validates at agent-construction time that `<path>` is an existing
  directory — fails fast, unlike the probe's own lazy loading.
- The TKP option `TbPath` of `bins/tk-engine` (`string`, empty by
  default): validates the same as `tb=`, and reloads if the `Searcher`
  is recreated (e.g. when `Hash` changes).

### Known probe limitations (distinct from the two in the "Two real limitations" section above, which are about the generator)

- Neither in-memory cache (plain, tuzdik) has a limit or eviction: a long
  game or gauntlet that visits many distinct sub-graphs keeps them all
  loaded for the `Searcher`'s lifetime. At the current scale (Bestemshi
  `s <= 20`, kazakh `s = 0..7`) this is not a problem; revisit if that
  changes.
- The table value assumes unlimited search depth, so it can disagree
  with the actual outcome of a game that only ended because of
  `max_plies` instead of threshold/atsyrau/empty board (an inescapable
  cycle is scored `0` by convention, D4, but a `max_plies` cutoff splits
  the game between each side according to its own kazan) — an
  astronomically unlikely case in practice for a `max_plies` in the
  hundreds and a covered layer this small, but this module does not
  check for it.

## What this document leaves out

- The actual generation of kyrgyz and Kozdatu (same generator, same
  tuzdik-aware format, ruleset not generated yet by a scope decision, not
  pending code — see "What is actually generated today").
- Reading lower layers from disk on demand instead of caching all of
  them in RAM during generation (ADR 0014, 2026-09-17 addendum,
  "adopted" as a design decision, but `bins/tk-tbgen` does not implement
  it yet — its own module doc marks it as explicit future work, not a
  contradiction resolved in this document).
