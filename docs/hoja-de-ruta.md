# Roadmap: strengthening the AlphaZero agent (`az`)

Rewritten 2026-09-19 on Gonza's direction. Previous version (Spanish,
covering the full post-publication backlog) is in git history
(`git log -- docs/hoja-de-ruta.md`); nothing there was deleted, this
document narrows scope and reprioritizes.

**Scope decision (2026-09-19):** from now on, only two kinds of work get
scheduled here: (a) anything that measurably strengthens `az` (the Gumbel
AlphaZero agent — search, network, training), and (b) repository health
work that doesn't compete with (a) for attention. Improvements that only
help the classic engine (`ab`/`ab-classic`/`ab-nnue`) are out of scope for
now — not deleted, just not worth spending sessions on while `az` is the
target. See §3 for what that excludes explicitly.

File name note: this file keeps its Spanish name (`hoja-de-ruta.md`) for
now to avoid touching the several files that link to it
(`docs/cli.md`, `docs/adr/0013-...md`, `docs/adr/0018-...md`,
`docs/plans/fase-6.md`, `README.md`, `README.en.md`, `CLAUDE.md`,
`THIRD_PARTY_NOTICES.md`, `experiments/results/manual/master-pro-protocolo.md`)
while another change already in flight elsewhere touches several of those
same files. The rename to `roadmap.md` is tracked in §6 and should happen
together with those other pending edits, not as a one-off collision.

Effort convention: **S** = one session, **M** = several sessions, **L** =
big enough to warrant its own plan and closing criteria.

---

## 0. Decisions Gonza made on 2026-09-19

These resolve the open questions that used to live in old §4 ("decisiones
que solo puede tomar Gonza") and the rules section (old §5). Recorded here
as the source of truth for now; a couple of them still need a short ADR
addendum once the concurrent `readme-cleanup` work lands (see §6) so they
don't get lost — this file is not a substitute for that, just the record
of what was decided and why.

- **Language of documentation.** English from now on, and no document
  gets maintained in two languages at once (this retires the
  `README.md` (Spanish) / `README.en.md` (English) split — see §6; a
  parallel in-flight change already touches both files, so this roadmap
  doesn't duplicate that edit). Existing Spanish docs (ADRs 0001-0019,
  `PROJECT_BRIEF.md`, `docs/architecture.md`, `docs/plans/fase-*.md`,
  `docs/rules-*.md`, etc.) migrate opportunistically — see §6 — never by
  keeping both a Spanish and an English copy of the same file.
- **File names.** English going forward. `docs/aperturas-fuentes.md` →
  `opening-sources.md`, `docs/contendientes-externos.md` →
  `external-contenders.md`, this file → `roadmap.md`. Batched into §6,
  `git mv` + translation in the same commit so blame/history stays
  attached to content, not to a rename.
- **`tk-play` interface.** Moves to English (frontend labels and the
  Markdown report `session.rs` generates). Bundled into §6 since it's UI
  copy, not engine logic, and touches the same "no bilingual docs" call.
- **`.claude/` published.** Confirmed as-is; no change. The commit-author
  hook stays in the committed `settings.json` rather than moving to
  `settings.local.json` — publishing it is the point (it documents how
  the project was built).
- **Binaries in git (`.onnx`/`.safetensors`).** Left as-is for now (still
  a handful of files). Revisit GitHub Releases/LFS only before a campaign
  that would add meaningfully more permanent weight than the current two
  campaigns.
- **ADR format.** A concise "Current status" section at the top is
  allowed for long, addended ADRs (precedent: ADR 0014), kept up to date
  on each new addendum. The rest of the existing rule stands: addenda are
  dated and appended, a decision is never rewritten in place.
- **Rules.** No outreach to federations (drops old §5 option 1
  entirely). Public regulations get searched online instead (old §5
  option 2) — see §4 for what that turned up. Going forward, training and
  measurement target **only the most widely played variant** in `az`;
  no selfplay/training investment in alternate rulesets (`kyrgyz`, etc.)
  until there's a concrete reason it would pay off. `Ruleset::kyrgyz()`
  stays available for perft/testing purposes but is not a training target.

---

## 1. Priority queue — strengthens `az` directly

Ordered by dependency, not by document order. Effort estimates and "done
when" criteria are unchanged from the previous version of this document
(only the ordering and the framing changed) unless noted.

### 1.1 Threads for `search_gumbel` only (L)

Scope narrowed from the old item: **only** the Gumbel/AlphaZero side.
Lazy SMP for plain alpha-beta (shared TT, atomic entries) is classic-engine
work and is out of scope (§3).

- **What.** `search_gumbel` is a sequential loop; the reference machine
  has 16 threads and uses 1.
- **Why first.** Old §1.2 (batching) explicitly works better designed
  after this: "the thread design conditions how leaves get collected."
  Doing this first avoids redesigning leaf collection twice.
- **Minimal design.** Root-parallel Gumbel (each thread a candidate of
  the sequential-halving round) or virtual loss over the arena tree with a
  per-node `Mutex`; measure which wins at equal time.
- **Done when.** `Threads=N` reachable through TKP for the `az` agent;
  nodes/s scaling measured with `criterion` for 1, 2, 4, 8, 16 threads;
  SPRT at equal wall-clock time for `Threads=8` vs `Threads=1`
  (`elo1 = 20`); reproducibility note added to ADR 0010 addendum if
  multi-threaded `az` breaks the arena's identical-games invariant.
- **Depends on.** Nothing.

### 1.2 Batched inference in `search_gumbel` (M)

- **What.** `tk_net::PolicyValueNet::evaluate_batch` exists and is
  tested; nothing calls it. Every simulation pays a batch-of-1
  `Session::run` behind a `Mutex<Session>`
  (`crates/tk-net/src/lib.rs`, `crates/tk-agents/src/net_eval.rs`).
- **Why.** ADR 0016 measured 94-98% of selfplay time inside the network.
  Batching 8-32 leaves per call multiplies simulations/second directly —
  this is the single biggest lever for making every future `az`
  generation (training or match play) cheaper.
- **Minimal design.** Collect pending leaves with virtual loss, evaluate
  as a batch, backpropagate. `LeafEvaluator` gains `evaluate_batch` with a
  default impl that just iterates, so `UniformRollout` keeps working
  unchanged.
- **Done when.** Simulations/s measured before/after in `benches/mcts.rs`;
  SPRT at equal time for `az` with batching vs without; `tk-selfplay
  --stats` shows the simulation/inference time split.
- **Depends on.** 1.1 (design leaf collection once, not twice).

### 1.3 Gumbel hyperparameters: `c_visit`, `c_puct`, `m`, simulations (M)

- **What.** Phase 7 swept `c_scale` and `normalise_q`; `c_visit = 50`,
  `c_puct = 1.5`, `m = 16` and `simulations = 32` are still the paper's
  defaults, never swept for this game.
- **Why.** Cheap relative to a full training campaign, and a bad default
  here silently caps every future generation regardless of network size.
- **Done when.** Each parameter gets a stage-1 screen and, if it passes,
  a stage-2 measurement, both logged in `ELO.md` under ADR 0019's
  protocol.
- **Depends on.** Benefits from 1.1+1.2 (cheaper to sweep once search is
  faster) but doesn't strictly require them.

### 1.4 Bigger network and training at scale (L)

- **What.** The champion `az-p7-gen6` is a 237→256→256 perceptron with
  three heads (~130k parameters). Phase 7 closed noting "the data levers
  are running out" and that the next step is "a bigger network," shelved
  for budget and for lack of a PyTorch↔Rust numerical safety net
  (ADR 0016 addendum "Block A").
- **Why.** The external state of the art the brief criticizes was trained
  with the same order of magnitude of data we use. There's no reason to
  expect to be "the strongest" at the current network size and budget.
- **Minimal design.**
  (a) PyTorch↔`ort` numerical equivalence test on a fixture (same
      `input`, `1e-5` tolerance) so the architecture can change without
      fear of a silent export bug.
  (b) Width/depth sweep (512×512, 4 layers, residual blocks) under
      ADR 0019's two-stage protocol.
  (c) Replay window of 4-8 generations loaded from disk in batches
      (`python/az/dataset.py`), currently capped at 2 by 15.3 GB of RAM.
  (d) Mix result/search in the value target: the `.tkds` v2 `root_value`
      field is already written and nothing reads it (ADR 0016 addendum
      "Block C") — Phase 7's closeout called this "the most promising
      untried lever."
- **Done when.** New champion by ADR 0019's stage-2 criterion
  (`elo_ci95[0] > 0` vs `az-p7-gen6`), Elo-by-generation curve regenerated
  via `python/plots`.
- **Depends on.** 1.2 makes every generation cheaper; not a hard
  dependency, just makes this affordable sooner.

### 1.5 Pondering for `az` match play (S-M)

- **What.** Neither `tk-engine` nor the TKP protocol
  (`crates/tk-protocol/src/message.rs`) have `ponder`/`ponderhit`.
- **Why.** Up to half the available compute time against a clocked
  opponent, for `az` specifically (this is scoped to match play, not the
  classic engine).
- **Done when.** ADR 0013 addendum with the command; `tk-play` and
  `tk-arena` use it under `clock=`; a real-clock match (not `movetime`)
  measures the gain for `az`.
- **Depends on.** 1.1 (thinking on the opponent's turn only helps if
  there are free threads, or the immediate-reply loss is accepted).

---

## 2. Priority queue — measurement credibility for `az`

A strength claim about `az` is only as good as the measurement under it.
These come before or alongside §1 rather than after, because 2.2 in
particular undermines trust in every existing `az` number.

### 2.1 The +62 Elo anomaly (S-M) — do this first

- **What.** The TKP engine beats the same in-process agent with the same
  network and the same time control (`docs/plans/fase-6.md` §Cierre).
  Still open after Phase 7.
- **Why.** This affects confidence in every measurement of `az`: either
  there's a bug in the in-process agent, or the arena isn't splitting
  time the way it thinks it is.
- **Done when.** The arena records time and nodes **per color** in every
  game; the experiment repeats; the cause is found and closed with an
  ADR 0017 addendum. Phase 7 already unified `tk_agents::build_az` so
  there's a single construction path — that's the starting point.
- **Depends on.** Nothing. Should happen before trusting any new `az`
  measurement from §1.

### 2.2 Long time controls for `az` (M)

- **What.** Every rung of `ELO.md` is at `movetime=100` except the Phase
  5 curve (up to 2000ms) and the time manager (3s/8s base). Real
  competitive controls are hours per player or 7-minute blitz.
- **Why.** A deep-search engine and a 32-simulation one swap rankings as
  time changes; the current ladder doesn't extrapolate. This matters more
  for `az` than for the classic engine since `az`'s per-simulation cost
  profile is the one changing under §1.
- **Done when.** At least `movetime=5000` and `clock=420000+0` (7-minute
  blitz) for `az` (full pipeline) vs `ab-nnue`/`ab-classic`, ADR 0019
  protocol, even at 100 pairs with high `--threads`. Then a small series
  at `clock=3600000` just to confirm no timeouts or degradation.
- **Depends on.** 1.1 and 1.5 change the result; measure before and
  after.

### 2.3 YAML reproducibility (M)

- **What.** Brief §7.6: "every experiment is a versioned YAML file." Only
  10 Phase-2 YAMLs exist in `experiments/configs/`; everything else lives
  as commands inside `ELO.md` and `experiments/az-campaign.sh`.
- **Why.** Cheap, mechanical, and makes every `az` campaign in §1
  reproducible without hunting through `ELO.md` prose.
- **Done when.** `tk-arena-cli run --config experiments/configs/<x>.yaml`
  reproduces any `ELO.md` row from Phase 3 onward, and
  `experiments/results/README.md`'s index links each JSON to its YAML.
- **Depends on.** Nothing; mechanical work, good filler between the
  bigger items above.

### 2.4 Tablebase probe hit-rate for `az` (S to decide, only if cheap)

- **What.** `kazakh s=0..7` (5.75 GiB). The probe gave `az` +6.5 and
  +16.5 Elo without significance. There's no hit-rate statistic from real
  games.
- **Why.** Low priority: even a good hit rate mostly informs whether to
  expand tablebase coverage (classic-engine-adjacent, expensive, §3), not
  whether `az` itself gets stronger. Worth an S-sized instrumentation pass
  only if it falls out cheaply from other work; not worth scheduling on
  its own.
- **Done when.** Probe/hit counters in `AgentReport` and the arena
  report; decision written as an ADR 0014 addendum (expand, publish
  separately, or freeze).
- **Depends on.** Nothing, but deliberately low priority.

---

## 3. Explicitly out of scope for now

Kept here so it isn't silently forgotten, but none of this gets scheduled
while `az` is the focus:

- Lazy SMP / shared, atomic transposition table for plain alpha-beta —
  classic-engine-only benefit.
- Any `ab`/`ab-classic`/`ab-nnue`-only tuning or verification (e.g.
  re-verifying `uct` at `movetime=1000`).
- Tablebase expansion beyond `s=7` (disk-backed lower-layer reads,
  Kozdatu/kyrgyz generation) — no ROI shown yet, and depends on §2.4
  first.
- Any `kyrgyz` (or other secondary ruleset) selfplay/training campaign —
  explicit decision in §0: only the most widely played variant, for now.
- The old §3 code-quality backlog (`ort`/`tk-net` feature-gating, merging
  the two `TimeControl` implementations, magic numbers in `.tkb`/`.tkds`/
  `.tbz`, `.tksp` extension split, `missing_docs` lint, splitting
  `tk-tools`/`mcts.rs`, `tk-play` as its own crate, `python/common`,
  `python/plots` tests, CPU-only Torch in CI, `tablebase-stats` RAM
  model, missing MCTS/Gumbel benchmarks) — all real, none of it moves
  `az`'s strength. Revisit opportunistically (e.g. as a warm-up task in a
  session that's blocked on something else), never as a scheduled item
  here.
- External anchors and the human-scale bridge (old §2.3/§2.4) — need
  Gonza's time and external contact/accounts either way; unaffected by
  this reprioritization, just not something to plan sessions around.

---

## 4. Rules: research findings and decision (2026-09-19)

Researched online per §0 (no federation outreach), full findings and
sources recorded as dated addenda in `docs/rules-open-questions.md`
(Q1, Q2, Q4, Q5, Q6, Q9). Summary:

- **Most widely played variant.** No primary regulation text from the
  Kazakh federation, the World Togyzqumalaq Federation (WTF) or the
  Kyrgyz federation was reachable (their own domains returned
  404/403). The best available evidence — the WTF's biennial World
  Championship since 2010 (14 countries in the first edition, a signed
  2023 Almaty competition regulation that defers to the WTF as the
  rules authority) and the fact that prior computational work on this
  game (Shambayev's perft/engine work, already the project's own
  reference) targeted the Kazakh variant — **corroborates, doesn't
  contradict**, the project's existing choice of `kazakh` as the
  reference ruleset. No player-count evidence was found to say it's
  "the most played" in a demographic sense, only that it has the more
  developed international competitive record. This confirms §0's
  decision: `kazakh` stays the only training/measurement target.
- **Q1 (tuzdik mandatory), Q2 (3 stones captured on creation), Q4
  (threshold-before-atsyrau order):** secondary/tertiary sources
  (Mind Sports Olympiad's published rules PDF, a Kyrgyz diaspora club's
  ruleset) line up with the engine's current defaults. None is a
  federation's primary text, so all three questions **stay open**, just
  with stronger evidence behind the status quo. No code changes.
- **Q6 (Kyrgyz "one stone remains" on capture):** reasonable
  counter-evidence found (English Wikipedia's own detailed rule text
  contradicts its summary sentence; a Kyrgyz-focused source describes
  ordinary capture identically to Kazakh). Reinforces that
  `capture_leaves_one = false` is right — and moot either way now that
  only `kazakh` is a training target.
- **Q5 (repetition/draw rule) — flagged, not acted on.** Two sources
  (Mind Sports Olympiad §1.5.5, a Kazakh-oriented beginner's guide)
  describe a **claimable threefold-repetition draw**, chess-style, that
  the engine does not implement at all (`max_plies = 500` has no
  repetition rule of any kind). This is secondary/tertiary evidence, not
  a federation's primary text, so **nothing was implemented** — per
  CLAUDE.md, a genuine rules question is recorded, never resolved
  unilaterally. This is the one finding worth Gonza's explicit call:
  whether it's worth implementing (touches the search's terminal
  detection, the arena, and potentially the tablebase's cycle
  convention from ADR 0014 D4) or worth waiting for a primary source
  first. Not scheduled in §1/§2 either way until that call is made.
- **Q9 (time-forfeit stone handling):** no new evidence either way;
  unchanged.

---

## 5. Repository decisions log

- **README duplication (`README.md` es / `README.en.md` en).** Not
  touched in this document's edit — a concurrent, uncommitted change
  already in another workspace (`worktree-readme-cleanup`) modifies both
  `README.md` and `CLAUDE.md`. Resolving the duplication (single English
  `README.md`, drop `README.en.md`, fix the cross-link) belongs with that
  work or right after it lands, not as a second independent edit to the
  same files.
- **Everything else in old §4** is resolved by §0 above.

---

## 6. Documentation & interface migration to English (background workstream)

Explicitly **not** an `az`-strength item — repo hygiene, scheduled around
§1/§2, never ahead of them.

- **Scope.** ADRs 0001-0019 content, `PROJECT_BRIEF.md`,
  `docs/architecture.md`, `docs/plans/fase-*.md`, `docs/rules-*.md`,
  `docs/tablebase-format.md`, `docs/tkp-protocol.md`, `docs/notation.md`,
  `docs/cli.md`, `docs/aperturas-fuentes.md` (→ `opening-sources.md`),
  `docs/contendientes-externos.md` (→ `external-contenders.md`), this
  file (→ `roadmap.md`), `docs/evaluation-features.md`,
  `docs/nnue-encoding.md`, the `README.md`/`README.en.md` merge, and
  `tk-play`'s frontend copy + `session.rs`'s generated Markdown report.
- **Approach.** One file (or a small batch of related ones) per session
  via `docs-writer`, `git mv` and translation in the same commit so
  history stays attached to content, reviewed for fidelity against the
  current Spanish text before it's replaced — never leaves two language
  copies of the same document even mid-migration (translate and replace
  in one commit, don't add an English copy alongside the Spanish one).
- **Non-goal.** No rule, number, or technical claim changes as part of
  this — pure translation. If a translation pass surfaces an actual
  inconsistency, that's a separate fix, flagged and done on its own.
- **Coordination note.** `worktree-readme-cleanup` is already mid-flight
  renaming several nested `README.md` files (to `index.md`/`USAGE.md`/
  `NOTES.md`) and editing `README.md`, `CLAUDE.md`, `PROJECT_BRIEF.md`,
  `docs/architecture.md`, `docs/cli.md`, `docs/rules-kyrgyz.md`,
  `experiments/az-training.md`. Merge that first; don't redo it.

---

## 7. Suggested order

1. §4 rules write-up + `docs/rules-open-questions.md` addendum — cheap,
   resolves a standing decision, no code risk.
2. 2.1 (the +62 Elo anomaly) — establishes trust before any new `az`
   number gets produced.
3. 1.1 (threads for `search_gumbel`) → 1.2 (batched inference) — the
   search-speed foundation everything else in §1 rides on.
4. 1.3 (Gumbel hyperparameter sweep) — cheap relative to §1.4, benefits
   from the speedup in step 3.
5. 1.4 (bigger network, `root_value` mixing, replay window from disk) —
   the next training campaign proper.
6. 2.2 (long time controls) to validate the new campaign under realistic
   clocks; 1.5 (pondering) once match play under a real clock matters.
7. 2.3 (YAML reproducibility) interleaved opportunistically — cheap,
   mechanical, never blocks the above.
8. §6 (documentation/interface migration to English), interleaved
   whenever a session has slack, coordinated with (not duplicating)
   `worktree-readme-cleanup`.
9. 2.4 (tablebase hit-rate) only if it falls out cheaply from other work.
