# Protocol: measuring against Toguz Kumalak Master Pro by hand

Master Pro is the program of the team that won the togyzkumalak programs'
World Championship (`docs/external-contenders.md` §3.1 and §3.2). It is a
closed Android app: no API, no protocol, no tournament binary. The only way to
measure against it is **for Gonza to act as the transport layer**: he types
into `tk-play` the moves the app makes, and copies into the app the moves our
engine answers with.

This is not an automatable measurement and does not replace an SPRT. It is the
only possible contrast against the strongest rival that could be identified,
which is why it is worth doing well.

**Status: protocol written, not run.** Results are recorded in §5 of this same
file as they are played.

## 0. Before starting: get the right app

- The package is **`com.yernar.master2`** (Toguz Kumalak Master Pro); the
  non-Pro version is `com.yernar.mastertk`. Author: Yernar Shambayev.
- **There is only evidence of an Android version.** No App Store listing was
  found, so an iPhone is not enough: an Android device or an emulator on the PC
  is needed.
- **There is no APK from an official source**: the ones in circulation are
  third-party mirrors (`docs/external-contenders.md` §3.2). The clean route is
  Google Play on a real Android. No mirror is recommended.
- Write down at the start: app version, chosen difficulty level and whether it
  has a switchable opening book (its listing says it does, and that changes the
  character of the first moves).

## 1. Phase A: verify the rulebook BEFORE measuring

This comes first and is not optional. If the app plays with different rules,
the score does not measure strength: it measures rules disagreement. It is the
same thing that was done with the AlphaZero bridge in Phase 2.

Each point below is one of the open doubts of `docs/rules-open-questions.md`.
The app is **evidence about what a champion program does**, not a resolution:
per brief §8, a rules doubt is closed with a federation rulebook, never by our
own observation. What is observed is recorded as data in the corresponding
entry, without changing the default value.

| Doubt | What to observe in the app | Our default |
| --- | --- | --- |
| **Q1** | When the last stone leaves a rival pit at 3 and the pit is eligible, does the app **always** create a tuzdik, or does it sometimes go on without creating it? | `tuzdik_mandatory = true` (mandatory) |
| **Q2** | When the tuzdik is created, does its kazan rise by 3 at that very instant, or do the 3 stones stay in the pit? | `tuzdik_captures_on_creation = true` (they rise) |
| **Q4** | If a move reaches 82 and at the same time leaves the rival without stones, which score does it record? | threshold first, without collecting the rest |
| **Q5** | Does it declare draws by repetition? Does it cut the game by number of moves? | `max_plies = 500`, no repetition rule |
| **Q6** | When capturing an even pit, does it take **all** the stones or leave one? | `capture_leaves_one = false` (takes all) |
| **Q7** | With 18+ stones sown (a full lap), does the pit's final state count for the tuzdik? | yes, the final state counts |
| **Q8** | Only if its Bestemshi app (`com.yernar.bestemsh`) is also tested: does it forbid the tuzdik on the last pit of the row? | `forbid_last_pit_tuzdik = true` |

Additional checks that are not open doubts but may differ:

- **Victory threshold**: that it is 82 and not another number.
- **Ninth-pit prohibition**: that it does not allow a tuzdik on pit 9.
- **Symmetric tuzdik**: that it does not allow a tuzdik on the mirror pit of
  the one the rival already has.
- **A single tuzdik per player and game.**

**How to check it without spending serious games**: play 2 or 3 informal games
with the sole aim of provoking these situations, and compare each position with
the one `tk-play` shows. If `tk-play` rejects as illegal a move the app has just
made, or if the kazans diverge, **that is the discrepancy**: record it and stop
until it is understood.

If a rules discrepancy appears, **the strength measurement does not start**
until it is resolved: there is no point in measuring two engines that play
different games.

## 2. Phase B: set up our side in its strongest version

Master Pro is not a research engine: it is a product with levels. There is no
way to match thinking time, so we do not pretend there is. Our engine is put in
its strongest configuration, given a generous budget, and **it is noted
honestly that the comparison is not at equal time**.

```sh
cargo build --release -p tk-play -p tk-engine
```

```sh
./target/release/tk-play play \
  --engine target/release/tk-engine \
  --opt NetFile=data/nets/kazakh/az-gen7.onnx \
  --opt BookFile=experiments/books/kazakh/az-gen7.tkbk \
  --ruleset kazakh \
  --tc movetime=2000 \
  --color white \
  --name "Master Pro nivel expert" \
  --out experiments/results/manual/master-pro-01.tkn
```

What to understand about this command, because the roles are reversed with
respect to the normal use of `tk-play`:

- **`--color` is the side Master Pro plays**, not yours. You only type its
  moves.
- **`--name` is the name that goes into the `.tkn` header.** Put the difficulty
  level in it, because it is the datum that tells one batch from another.
- `--opt NetFile=` loads Phase 5's champion network. Without that option,
  `tk-engine` plays with classical alpha-beta and you are measuring something
  else.
- `--opt TbPath=` can be added if you want the tablebase probe.
- `--tc movetime=2000` is a proposal, not a dogma: choose a budget and **keep
  it fixed throughout the batch**. Changing it midway invalidates the
  comparison.

At the end of each game, validate the file:

```sh
./target/release/tk-tools tkn check --quiet experiments/results/manual/master-pro-01.tkn
```

And for later analysis, to see where it was lost or won:

```sh
./target/release/tk-play analyse --tkn experiments/results/manual/master-pro-01.tkn \
  --engine target/release/tk-engine \
  --opt NetFile=data/nets/kazakh/az-gen7.onnx \
  --tc movetime=2000 --threshold 1.0
```

## 3. Batch discipline

- **The unit is the pair, not the game.** The same opening played twice with
  the colours swapped. It is the arena's invariant (`CLAUDE.md`, "Non-negotiable
  invariants") and it is respected here too: without it, a short batch mostly
  measures who started.
- **A single difficulty level per batch.** To try several levels, use separate
  batches with separate files.
- **Write down how long the app takes to answer**, even by eye
  ("instant", "~2 s", "~10 s"). Without that datum the comparison cannot be
  interpreted afterwards.
- **Transcription errors** are the real risk of this method. If you make a
  mistake copying a move, the game stops being valid as a measurement. Note it
  and discard it; that is preferable to a contaminated batch.

## 4. What this measurement can and cannot show

Worth being clear about before playing, so as not to draw more from the result
than it gives:

- Phase 5 measured, with a null control of two byte-for-byte identical
  networks, that **a 24-pair match distinguishes nothing below ~100 Elo**
  (`experiments/az-training.md`). By hand, far fewer will be played.
- So this **will not give an Elo**. It gives a coarse binary answer: either we
  sweep it, or we do not.
- **A 16-0 or a 12-0 is conclusive** in the sense that matters: it means the
  documented champion program is no match for us.
- **A 10-6 means almost nothing** with that sample, and should be recorded as
  such, without rounding it up to a conclusion.
- None of this goes into `experiments/ELO.md`, which is for measurements
  reproducible by SPRT. The results here stay here, marked as what they are: a
  manual contrast against a closed rival.

## 5. Results

Pending play. Template per batch:

### Batch N: <difficulty level>, <date>

- App version, level, opening book enabled yes/no:
- Our configuration (`NetFile`, `BookFile`, `TbPath`, `--tc`):
- Observed response time of the app:
- Rulebook: verified in Phase A yes/no, discrepancies found:

| Pair | Master Pro colour | Result | Score | `.tkn` file | Notes |
| --- | --- | --- | --- | --- | --- |
| 1 | White |  |  |  |  |
| 1 | Black |  |  |  |  |

Reading of the batch:
