# Phase 6 Plan — Competitive consolidation

Reference: `docs/history/project-brief.md` §5 Phase 6 and §7 (methodology). Phase 5
closed in `docs/history/fase-5.md` §Closing. It's the brief's last phase:
what enters here is what turns the engine into something playable and
defensible outside the lab.

## Objective

That the project's strongest agent (`az` with the champion network) be
(1) **reachable from outside** — today it only exists inside
`tk-arena-cli` —, (2) **competent under a real clock**, not just fixed
`movetime`, (3) backed by **endgame tablebases for the real game**,
which is the project's declared competitive edge and today only exists
for Bestemshi, and (4) usable by Gonza to play and analyze his own
games.

## Gonza's decisions that fix the scope (2026-09-17)

Made while reviewing Phase 5's closing, before writing this plan:

- **The ruleset stays as is.** The whole project is trained and
  measured under `Ruleset::kazakh()`, and `kyrgyz()` is today identical
  except for `capture_leaves_one`. If the Kyrgyz federation ends up
  resolving Q6 (`docs/rules-open-questions.md`) against the default
  value, the cost is changing one configuration parameter and repeating
  the self-play campaign, not redesigning anything: a full generation
  is 642-741 s (`experiments/az-training.md` §"Real cost of each piece"), so redoing
  the campaign's seven rounds is a couple of days of machine work, not
  a structural risk. **Risk explicitly accepted.** No phase is blocked
  waiting on the federations.
- **Real-game endgame tablebases do get computed, without
  overreaching:** a few layers, first taking advantage of the
  efficiencies already identified (turn symmetry and reading from
  disk) so that "a few" means all that fit, not fewer. Solving the
  game, or getting close to it, is not the goal.

## Scope

**In:**

- `bins/tk-engine`: `NetFile` option and Gumbel AlphaZero agent inside
  the TKP engine, so the binary that speaks the protocol plays with
  the project's real strength, not just alpha-beta.
- Time management under a clock (base + increment) worthy of an
  official control, replacing the trivial manager
  `remaining / 20 + inc / 2` in `crates/tk-arena/src/referee.rs:54`,
  and `mcts`'s clock-check cadence, which already produced measured
  time losses.
- `crates/tk-tablebase` / `bins/tk-tbgen`: a binomial bound sufficient
  for 9×9, turn symmetry in the index, reading lower layers from disk,
  and real generation of whichever `kazakh` layers fit.
- Endgame tablebase probe in the champion agent (`tb=` on `az`, today
  only on `ab`).
- Opening book: format, construction with the strongest engine, and
  probe.
- Minimal interface to play against the engine and analyze one's own
  games.
- Documented manual external anchor (`experiments/results/manual/`,
  brief §7.5).
- `pytest` in CI (brief §8 requires it and today CI only runs
  `cargo`).

**Out:**

- Any scraper or automated access to PlayOK / igGameCenter /
  playstrategy.org **without asking Gonza first** (brief §5 Phase 6
  marks this explicitly, and §8 repeats it). Step 5 is a question, not
  a task.
- Solving the game, or coming close: `kazakh`'s upper layers are of
  order 10²⁵ (ADR 0014) and don't fit on any machine in this project.
- Retraining the self-play campaign over the ruleset change (see the
  decision above).
- Reopening the already generated and verified Bestemshi index: turn
  symmetry enters as a **new format version**, coexisting with the 21
  existing layers, not silently invalidating them.

## Prerequisites

No new dependency planned. `bins/tk-engine` will start depending on
`tk-net` and `tk-agents` (today it uses `tk-search` directly), which
drags `ort` into the engine binary: it's the first time the heavy
native dependency moves from `tk-net` into a binary, and it's
justified because without it the engine can't play with the network.
Noted in ADR 0017 as a consequence, not a side effect.

## Preliminary hygiene (done before opening the phase)

Three defects found in Phase 5's closing review, fixed before starting
because all three bite whoever picks the work back up:

1. `python/az/train_az.py`'s default values were the configuration the
   campaign measured as the **losing** one (`--w-result 0.0
   --w-margin 0.1` against the adopted `1.0` / `0.01`, +221.1 Elo),
   and the documented command passed neither flag: reproducing the
   documented recipe trained the bad network without a single warning.
   It's the same trap Phase 4 already stepped on with `--w-result` in
   `python/nnue`.
2. `bins/tk-selfplay` didn't validate `--m >= 2` or `--simulations >
   0`, unlike the `az` agent. With `--m 1` not a single simulation
   runs and the resulting dataset is pure self-distillation of the
   policy, with no warning and after hours of compute.
3. `tk-selfplay`'s `--seed` didn't generate independent data, it only
   shuffled it (`mix(cfg.seed ^ i)`): it was the first pending fix
   declared in Phase 5's closing, and Phase 6 needs independent
   batches for the opening book.

## Bounded debt from Phase 5 that this phase picks up

Found in the closing review, not blocking, so it doesn't get lost.
Each one enters at the step where it belongs, not as loose work:

- **Gumbel round discarded by the clock:** only `best_move` reverts to
  the last completed round; `policy_target` and `visits` are computed
  over the final tree, which includes the aborted round and its
  asymmetric split of simulations (`crates/tk-search/src/mcts.rs:699-
  754`). ADR 0016's "Paso 4 (corrección)" addendum says all three
  should revert. It doesn't contaminate any dataset (self-play
  searches with unlimited budget, a single round), so it's a
  spec/implementation divergence: either all three freeze at the end
  of each round, or the ADR gets an addendum explaining why only one
  does. Goes with Step 2.
- **Busy-waiting with a forced move:** with only clock budget and a
  single candidate, `search_gumbel` doesn't simulate anything and the
  round loop burns the entire `movetime` spinning idle
  (`mcts.rs:681-716`). Frequent in endgames, exactly where the clock
  matters. Goes with Step 2.
- **No test crosses the Rust↔Python `.tkds` boundary:** each side is
  tested against its own packer, so swapping two `i16` fields in the
  record (`result` and `margin`) would leave both sides green and the
  only symptom would be a network trained with swapped labels. A small
  fixture really generated by `tk-selfplay`, versioned, read from
  `python/az`, is needed. Goes with Step 0.
- **`NetworkEvaluator` has no direct test** of its
  masking/renormalization (`crates/tk-agents/src/net_eval.rs:88-138`):
  it's the exact point where `tk-net`'s and `tk-search`'s contracts
  cross, and today it's only checked indirectly through the search
  returning a legal move. Goes with Step 1, which is what takes that
  path out of the lab.

## Steps

Each step ends with fmt, clippy `-D warnings`, green tests and a
conventional commit. No strength improvement goes in without SPRT
(brief §7.1).

### Step 0 — Plan, ADRs and CI (`docs:`, `chore(ci):`)

- This plan.
- **ADR 0017 — Competitive engine**: the neural agent inside
  `tk-engine` (`NetFile` option, relationship with
  `EvalFile`/`NnueFile`/`TbPath`, which agent the engine builds and
  with what criterion), and the clock-based time management model.
- **ADR 0018 — Opening book**: file format, how it's built, how it's
  queried, and how its contribution is measured.
- **Addendum to ADR 0014** for the tablebase track's three changes
  (binomial bound, turn symmetry with a new format version, reading
  from disk). The last two are already designed and quantified in
  that same ADR's 2026-09-15 and 2026-09-16 addenda; the new addendum
  moves them from "future work" to "decided, with its verification
  plan".
- `pytest` in `.github/workflows/ci.yml` for the four `python/`
  projects.

### Step 1 — `tk-engine` plays with the champion network (`feat(engine):`)

Today `bins/tk-engine/src/main.rs` builds a `Searcher` (alpha-beta)
and exposes `EvalFile`, `TbPath` and `NnueFile`, but there's **no**
way for the TKP engine to play with the network: the project's
strongest agent only exists inside `tk-arena-cli`. Everything else in
this phase (book, interface, analysis, external anchors) goes through
this binary, so it comes first.

- `NetFile` option (string, like `NnueFile`): with a value, the engine
  responds with the Gumbel AlphaZero agent; without one, it behaves
  exactly as it does today.
- The mapping of `go` to `Budget` already exists and works as is
  (`crates/tk-protocol/src/server.rs:69-86`, including the clock via
  `wtime`/`btime`/`winc`/`binc` through `clock_budget`): the only
  thing missing is which agent sits on the other side. Any improvement
  from Step 2 over `clock_budget` reaches the engine without touching
  anything else.
- `info` during the search: at least the current move and value, so
  an interface can show something.

**Criterion:** an arena control match between
`tkp:cmd=tk-engine,NetFile=…` and `az:net=…` (the same network file,
same clock control) shows no significant strength difference: the
engine over protocol plays as strong as the in-process agent. If a
difference shows up, it's protocol overhead and it has to be explained
before moving on.

### Step 2 — Time management under official controls (`feat(search,arena):`)

Official controls run up to 3 h per player and blitz at 7 min (brief
§2.1). Two known, measured problems:

- The time manager is a placeholder: `remaining / 20 + inc / 2`
  (`crates/tk-arena/src/referee.rs:54`, ADR 0013). It has never been
  measured.
- `mcts` checks the clock **every 32 simulations** (`CHECK_EVERY`,
  `crates/tk-search/src/mcts.rs:370`, and the same cadence in
  `search_gumbel`, `:827`). The cost of a block of 32 grows with the
  tree, and that already caused **19 `uct` time losses out of 24
  games at `movetime=1000`** (`experiments/log/2026-09-17-champion-network-duel-whole-panel.md` §Anomaly). With
  long controls the risk is bigger, not smaller, and it also affects
  `az`, even though it doesn't trigger today.

**Criterion:** (1) zero time losses in a full gauntlet at `clock=`
with one blitz control and one long control, with the default grace
margin, and (2) the new time manager beats the trivial one by SPRT at
`clock=` (`elo1 = 5`).

### Step 3 — Endgame tablebases for the real game (`feat(tablebase):`)

The project's declared competitive edge ("nobody has published
endgame tablebases for this game", brief §5 Phase 3) today doesn't
contribute a single Elo in the real game: only Bestemshi layers exist,
and the probe's +263.4 Elo was measured on Bestemshi. This track fixes
that without chasing a solve of anything.

**3a — The bound is broken for 9×9; measure before generating (the
brief's gate).** `tk-tools tablebase-stats --ruleset kazakh` today
responds `not representable` and `DOESN'T FIT` **on every layer,
including `s = 0`**, which is trivially small. It isn't a
combinatorics problem: `MAX_K = 15` in
`crates/tk-tablebase/src/canonical_index.rs:76`, and 18 pits need
`k = 17`, so `binomial()` returns `None` for any layer of the full
game. The command's own help message attributes the `not
representable` to "the large layers are of order 10²⁵", which is true
for the large layers and false for `s = 0`. Raising `MAX_K` to 17 (and
reviewing `MAX_N` accordingly; the coefficients stay far from
`u64::MAX`) restores the measurement, which is the mandatory step
before generating anything. **Until 3a is done, any number about how
many layers fit in the real game is a guess.**

**3b — Turn symmetry in the index.** Already designed in ADR 0014's
2026-09-15 addendum and quantified in the 2026-09-16 one: a position
with black to move is the same as its mirror with white to move, and
since the stored value is "net stones of the side to move", the
mirror's value is **identical, not the opposite**. It removes almost
the entire ×2 factor for turn. On Kozdatu the measured effect was
`s = 9` from 5.48 to ~2.74 GiB and `s = 10` from 12.22 to ~6.11 GiB:
one more layer. Non-negotiable requirements, given this ADR's history
(several rounds lost to subtle index bugs): exhaustive bijection test,
cross-check against brute force on a toy ruleset, and the
**fixed-point case** (compositions that are their own mirror) counted
separately, not ignored. It enters as a **new file format version**:
the 21 already-verified Bestemshi layers keep being read, not
invalidated.

**3c — Reading lower layers from disk.** Today `tk-tbgen` never frees
any already-solved subgraph, so the ceiling is RAM (8 GiB by default)
and not disk (50 GiB), even though the real per-layer cost on disk is
half that or less. The 2026-09-16 addendum already points out the
shortcut that makes it cheap: within a descent from
`(s, kazan_blanco)` every reachable lower layer has
`kazan_blanco' >= kazan_blanco`, so there's no need to reread the
whole layer, just a range.

**3d — Generate.** With 3a/3b/3c done: measure `kazakh`'s layers,
document the size table **before** launching anything (brief §5 Phase
3, "if a layer doesn't fit, stop and report it"), generate whichever
fit and verify them with the two methods Phase 3 already used
(cross-check against `tk-tools solve` and inter-layer consistency
against `tk-core`).

**3e — Make it worth something: probe in the champion agent.** Today
`tb=` is only accepted by `ab` (`crates/tk-agents/src/spec.rs:361`).
Without this, the real game's layers never touch the strongest agent
and the work doesn't turn into Elo. It enters `az` as an exact leaf
evaluator when the position falls within what's loaded.

**Criterion:** it isn't a layer count fixed in advance. It's:
`kazakh`'s measurement published before generating, whichever layers
fit generated and verified by the two methods, and the probe in `az`
measuring gain by SPRT in the full game. If after 3b/3c it turns out
only two or three layers fit and SPRT doesn't distinguish anything,
that negative result gets recorded all the same (brief §7.1) and the
track closes there.

### Step 4 — Opening book (`feat(book):`)

Built with the strongest engine (Step 1) and with the tablebase
wherever it reaches. Watch the data dependency: the brief says
"checked against master games" and **we have none** (`data/games/` is
empty; `experiments/corpus/` is a self-generated corpus for Texel
tuning). Either the book gets built with self-analysis alone and says
so, or it depends on Step 5.

Domain references the brief already gives, useful as a sanity check:
the best first move is `1.76`; also strong `1.43`, `1.87`, `1.21`;
`1.19` loses almost immediately.

**Criterion:** the engine with the book beats the engine without it
by SPRT at an official clock control, and the book agrees with master
knowledge on the first move, or the discrepancy is documented and
explained.

### Step 5 — Human data: ask first (`docs:`)

The brief marks this as a **mandatory question to Gonza before writing
anything**. This phase's task is to analyze what PlayOK's,
igGameCenter's and playstrategy.org's terms of use allow, present him
the options, and wait. If there's a legitimate API or export, it's
used; if not, it isn't done. Without an answer, Step 4 closes without
human comparison, and the closing says so.

### Step 6 — Minimal interface (`feat(ui):`)

So Gonza can play against the engine and analyze his own games.
Genuinely minimal: a board, playing one game against the engine with
a clock control, loading a `.tkn` and stepping through it while
seeing the engine's evaluation and preferred move at each position. It
leans on Step 1 over TKP, with no duplicated game logic of its own.

### Step 7 — External anchors and closing (`docs:`)

- Manual sessions against Shambayev's engine (Android) and Toguz Arena
  (web), documented in `experiments/results/manual/`, which brief
  §7.5 has been requesting since Phase 1 and which doesn't exist yet.
- Final duel of the full ladder and phase closing with the same
  format as previous ones.

### Bank of already-bounded-Elo improvements (optional, by SPRT, budget permitting)

From Phase 5, with their bound already known; they go in only if they
pass SPRT, in this order of interest:

1. A longer repetition window (3-8 generations) — the only new lever
   that worked, today limited by RAM, not by criterion.
2. Sweeping `c_visit` / `c_scale` / `c_puct` / `m` — ADR 0016 D7 left
   them as starting values to tune by SPRT and nobody has touched
   them.
3. Batched inference against GPU in self-play — bounded at 50-80 Elo
   by the equal-nodes diagnostic.
4. Weighting opening positions in the loss — the opening/endgame bias
   is confirmed in every round measured and left unaddressed.

## Acceptance criteria for the phase

Brief §5 Phase 6 lists deliverables, not measurable criteria. They're
fixed here:

| # | Criterion | Where it's checked |
| --- | --- | --- |
| 1 | The TKP engine plays with the champion network and with no measurable strength loss against the in-process agent | Step 1 |
| 2 | Zero time losses under official clock controls, and the new manager beats the trivial one by SPRT | Step 2 |
| 3 | Measurement of `kazakh`'s layers published before generating; generated layers verified by two methods; probe in `az` measured by SPRT (positive or negative, but measured) | Step 3 |
| 4 | Engine with book beats engine without book by SPRT at an official control | Step 4 |
| 5 | Gonza can play a full game against the engine and step through his own `.tkn` with evaluation | Step 6 |
| 6 | At least one documented manual session against a non-automatable external engine | Step 7 |

## Risks

- **A subtle index bug in turn symmetry.** It's the risk with a real
  track record: ADR 0014 has accumulated five correction addenda on
  the index and the algorithm. Mitigation: exhaustive bijection,
  brute force on a toy ruleset, the fixed-point case counted
  explicitly, and a versioned format so an error doesn't contaminate
  what's already verified.
- **That the `kazakh` layers that fit are so few the probe measures
  nothing.** It's a possible and acceptable outcome: it's recorded as
  a negative result and the track closes. What isn't acceptable is
  generating without having measured first.
- **`ort` in the engine binary.** It complicates building `tk-engine`
  for whoever only wanted alpha-beta. Mitigation: `NetFile` without a
  value leaves the engine working exactly as it does today; if
  building becomes a practical problem, the way out is a Cargo
  *feature*, not reverting the step.
- **Human data blocked.** Step 5 may end in "it can't be done
  legally". Then Step 4's book gets built with self-analysis alone and
  the closing says so. It's not a reason to skip the book.
- **Q6 and the Kyrgyz ruleset.** Risk accepted by Gonza (see above).
  What is needed is for the phase's closing to write down, with its
  cost measured, what would need to be redone if Q6 resolves against
  the default.

## Closing (2026-09-18)

Phase 6 closed. It's **the brief's last phase** (`docs/history/project-brief.md` §5
defines no later phase). Of the six acceptance criteria fixed above,
four are met with margin, one is measured and not met (with an
anomaly and a root-cause finding in the middle), and one isn't met
because of the external platform's limits, not the project's. All six
are measured, not assumed, with figures in `experiments/ELO.md`.

| # | Criterion | Result |
| --- | --- | --- |
| 1 | TKP engine with the network, no strength loss against the in-process agent | **Ruled out that it loses strength, but not "no difference".** The clean run (2 threads, machine checked idle) gives **+62.0 Elo [+33.3, +91.6]** in favor of the engine over protocol, with the same network and the same control. The protocol can't explain a gain (it can only cost time), so it stays as an **open anomaly** with an asymmetric-CPU-sharing hypothesis that is **neither confirmed nor ruled out** — the arena doesn't break down time/nodes by color, and generating that data requires new instrumentation not done in this phase. |
| 2 | Zero time losses under the clock, and the new manager wins by SPRT | **The first, yes** (zero losses in 800 games of the indirect design and in the 800 of the direct one, 1600 total, at 3 s and 8 s base controls). **The second, no**: the direct manager-vs-manager comparison (the only one with real power) gives **-2.2 Elo [-23.0, +18.6]**, SPRT without a decision (`elo1 = 5`). The adaptive manager reverts to the trivial one by default (brief §7.1: without SPRT it doesn't go in); it stays implemented and selectable, not discarded. Measured at `clock=8000+80`; official controls run in hours, and this measurement can't speak to them. |
| 3 | Real-game tablebases measured before generating, verified, probe measured | **Met on all three counts.** `tablebase-stats --ruleset kazakh` became measurable after raising `MAX_K` from 15 to 17 (a new defect found while preparing the measurement, not a combinatorics one). `kazakh` `s = 0..7` generated (turn symmetry adopted and implemented; reading from disk adopted, not implemented, see below) and verified by exhaustive bijection, brute force on a toy ruleset with the fixed-point case counted explicitly, and position-by-position equivalence against the already-existing data. Probe in `az`: **+16.5 [-0.7, +33.9]** at `nodes=1000` and **+6.5 [-8.9, +22.0]** at `movetime=100`, both **without an SPRT decision** — a small effect, exactly as the task itself warned, recorded all the same (brief §7.1). |
| 4 | Engine with book beats engine without book by SPRT at an official clock control | **Met, with a reversal along the way.** The first measurement gave **-272.4 Elo** (a flat H0) from a root cause unrelated to the book (see findings); once fixed, the repeat with the same book and the same procedure gives **+372.2 Elo [+326.9, +429.4]**, a direct H1 in both directions of the comparison. Measured at `movetime=100`, not at an hours-long control (see Deviations). |
| 5 | Gonza can play and analyze | **Met and beyond what was asked.** `bins/tk-play` (`play`, `analyse`, `serve`) plus a playable board in the browser, with history, marked pits and a book explorer. |
| 6 | At least one documented manual session against a non-automatable external engine | **Not met.** A single accessible platform (Toguz Arena), and no game finished: high-level play isn't accessible without an account and the site pretends otherwise, the guest AI comes from a cache with no independent games, and games can't be resumed. Full report in `experiments/results/manual/2026-09-18_external-anchor-toguz-arena.md`. There's no session against Shambayev's Android engine; it wasn't attempted. |

**Closing measurement, full champion (network + tablebases + book)
against the whole panel and the external anchor**,
`experiments/log/2026-09-18-phase6-closing-final-strength-portrait.md` §"Phase 6 — Closing": beats the project's seven
agents and the third-party AlphaZero engine by SPRT (`elo1 = 20`)
without exception — **+350.3 Elo [+307.6, +402.8]** over the bare
network (`az` without tablebases or book) and **+707.5 Elo** over the
external anchor, **zero losses in the gauntlet's 2800 games** (a
single time loss, on the champion's side, in the 60 games against the
external anchor, without invalidating the result). The effect of
tablebase + book together against the bare network is the same order
of magnitude as what the book alone measured (+372.2 Elo, Step 4),
consistent with the book doing almost all the work and the tablebase
probe contributing, at most, a small margin on top — this measurement
doesn't separate the two contributions, that wasn't its design.

### What you need to know to touch this code later

The four findings that weren't in the plan and that matter more than
the numbers in the criteria table:

1. **The `Score` `az` reported was the network's static value before
   searching, not the search's** (`AgentReport::score` came out of the
   value prior to `search_gumbel`, not out of `best_value`; fixed in
   commit `092efa4`, now it comes from the real search). It didn't
   affect `az`'s playing strength itself — the chosen move didn't
   depend on that number — but it poisoned everything that consumed
   `AgentReport::score` as if it were a reliable evaluation, and that
   was exactly the reason for the book's -272.4 Elo in its first
   measurement: the book builder scores each candidate move with that
   value. **The method that caught it deserves to be written down**:
   build two books with construction budgets that differ 30-fold
   (`movetime=50` versus `movetime=1500` on the same position) and
   check whether the weight ranking changes. With the bug, nothing
   changed — a static value always gives the same number no matter how
   much you search —, which was already the signal that something
   didn't depend on the search before touching a single line of code.
2. **`mcts`'s clock overrun (19 `uct` `timeout`s out of 24 games at
   `movetime=1000`, Phase 5) wasn't the clock-check cadence.** ADR
   0017 D6 assumed `CHECK_EVERY = 32` simulations was the cause;
   measured with `criterion` before touching anything (as D6 itself
   required), the real cause was that dropping the ~850,000-node tree
   at the end of the search — each one with its child list on the
   heap — cost ~16 ms of individual deallocations, **inside** the
   already-timed call. Lowering `CHECK_EVERY` to 1 cost nothing but
   also didn't fix anything by itself (16.6 ms → 13.8 ms, not
   significant); putting the children in a fixed-capacity array so
   `Node` doesn't need `Drop` did fix it (16.6 ms → 5.7 ms with
   *rollout*, 4.3 ms with the network). The plausible explanation and
   the measured cause didn't match — it's ADR 0017's "D6 measured"
   addendum.
3. **`NetFile` silently overrode `TbPath`/`BookFile` in the engine.**
   The engine applied `TbPath`/`BookFile` only to the classical
   `Searcher`, which with `NetFile` active isn't used for anything:
   asking the engine over TKP for "network + endgame tablebases"
   produced exactly the same thing as asking for the network alone,
   with no warning or error. It was discovered **while building the
   web board, not while measuring**: no measurement was capable of
   catching it, because the two configurations played the same. Fixed
   (ADR 0017 addendum "D2 referred to evaluators, not to
   complements"): `EvalFile`/`NnueFile`/`NetFile` are alternatives to
   each other, `TbPath`/`BookFile` are complements to any of them.
4. **The discrepancy in openings against the literature, and that the
   unit isn't stones.** The book (with `net=az-gen7`) prefers
   `43`/`21`/`54`, and the only public source on this game's openings
   (an article by Yernar Shambayev, author of the world champion
   engine, with no independent second source) gives `76` as "the
   best" and `54` as part of the weak group. Investigated in depth in
   `docs/opening-sources.md`: it isn't a notation problem (explicitly
   checked), the source is weaker than the brief made it look (a
   hedged opinion — "apparently" — on a personal blog, not a
   published analysis or a consensus), and the discrepancy is
   partial: it agrees that `19` is the worst and that `43`/`21`/`87`
   rank high, it only differs on `76`/`54`. By ADR 0018 D5, **the
   book doesn't get touched** to fit the source. And there's a unit
   warning that conditions any future reading of these numbers: the
   values the book stores **aren't stones**, even though the scale
   makes it look that way — `az`'s value head learns the game's
   result, not the margin (a deviation from ADR 0016 D2 already
   documented in Phase 5), so a weight of `-28.40` reads as "worse
   expected result", not as stones of disadvantage.

### Debt that stays open, and why

- **Reading lower layers from disk** (`tk-tbgen`): decided, not
  implemented. Turn symmetry alone was enough for this phase's
  declared goal ("a few layers, without overreaching" — `kazakh`'s
  `s = 7` fit with a 7.65 GiB peak against an 8 GiB budget);
  *streaming* would have opened up `s = 8`, maybe `s = 9`, with a
  compute cost that grows ×3-4.4 per layer and the same kind of index
  risk this ADR has spent seven addenda paying for. Explicit
  reopening criterion: the day someone wants to go past `s = 7`, this
  is the first thing to do (ADR 0014, "Phase 6 closeout" addendum).
- **The adaptive time manager, not adopted.** Implemented, measured
  twice, not winning by SPRT either time (see criterion 2). It stays
  selectable by name (`manager=adaptive`/`manager=trivial` in
  `--tc clock=`). Hygiene note found while writing this closing: at
  the time, `bins/tk-play` (`tc.rs`) was still calling the adaptive
  estimator (`clock_budget`) directly for the per-move budget under a
  clock, while `crates/tk-arena` and `bins/tk-engine` had already gone
  back to the trivial default. **Now aligned** (2026-09-18): `tc.rs`
  uses `clock_budget_trivial`, see ADR 0017 §"Closing note".
- **The +62 Elo anomaly from Step 1**, without a confirmed code
  explanation (see findings; what's missing to instrument is
  time/nodes per color, not per game).
- **`uct`'s defect at long controls** (Phase 5, 19 `timeout`s out of
  24 games at `movetime=1000`). The root-cause diagnostic (finding 2
  above) gives well-founded reasons to believe it's resolved — the
  overrun measured with `criterion` dropped from 16.6 ms to 5.7 ms,
  seven times below the default grace margin —, and this phase's
  closing gauntlet confirms zero `uct` losses at `movetime=100`. But
  **the original measurement at `movetime=1000` hasn't been
  repeated** to confirm it directly on the control where it appeared.
- **`tk-tools tablebase-stats` underestimates the RAM peak for
  formats with turn symmetry.** For `kazakh` `s = 7` it predicted
  ~5.8 GiB and the real measurement gave 7.65 GiB because its model
  doesn't account for symmetry. Its figures for symmetric formats are
  approximations, not measurements (`docs/tablebase-format.md`).

### Deviations from the original plan

- **Step 2 called for the new manager to win by SPRT.** It didn't win
  (see criterion 2); it reverts to the trivial one by the plan's own
  acceptance rule, not by design choice. The first measurement
  (indirect, two series against a fixed opponent) also lacked the
  power to decide anything — the arena needed a per-side manager added
  to allow a direct comparison, work not foreseen in this step's
  original plan.
- **Step 3c (reading lower layers from disk) stays decided and not
  implemented** (see debt above) — the plan treated it as part of
  this phase's scope without conditioning it on whether it was needed
  for the declared goal.
- **Step 4 (book) was measured twice because of a root cause not
  foreseen in the plan**: `az`'s static `Score` (finding 1). The
  first measurement recorded, with the full reversal, stays in
  `experiments/ELO.md` as part of the history, not erased.
- **Step 5 (human data) ended in a question, exactly as the brief
  required, and still without an answer within this phase's scope.**
  Step 4's book was built with self-analysis alone and checked
  against already-published master knowledge
  (`docs/opening-sources.md`), as this same plan's risk section
  foresaw.
- **Step 7 only covered one platform (Toguz Arena), not two** (the
  plan also mentioned Shambayev's Android engine). It wasn't attempted
  for lack of time budget, not by a decision that it was unnecessary.
- **No measurement in this phase used a real official clock control**
  (up to 3 h per player, blitz at 7 min, brief §2.1): criterion 2 was
  measured at seconds of base time, criterion 4 (book) at
  `movetime=100`. It's an explicit limitation, not a silent
  shortfall: every measurement says so in its own section of
  `experiments/ELO.md`.

### Project status as this phase closes

With Phase 6 closed, the brief's six phases (`docs/history/project-brief.md` §5)
are closed. The project has a complete chain: rules core verified by
*perft* (Phase 0), arena and baseline agents (Phase 1), classical
engine with the TKP protocol (Phase 2), endgame tablebases by
retrograde analysis (Phase 3, full Bestemshi and `kazakh` `s = 0..7`),
NNUE (Phase 4), neural agents by self-play with Gumbel AlphaZero
(Phase 5) and, in this phase, that agent consolidated into an engine
playable over protocol, with a measured opening book and an interface
for Gonza to play and analyze. The brief defines no later phase; what
to do with the standing debt above (tablebase streaming, time
manager, the Step 1 anomaly, `uct`'s defect, human data) and with
Phase 5's bounded-Elo improvement bank (see above) is Gonza's
decision, not this document's.
